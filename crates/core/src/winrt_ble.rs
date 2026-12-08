//! Backend BLE de Windows con WinRT directo (`windows` crate).
//!
//! Por qué existe: btleplug hardcodea MTU=20 en Windows y trocea los frames de
//! 54 B del pairing en 3 writes que el Neo 1 descarta en silencio (CRC de trama
//! incompleta). bleak (WinRT) negocia MTU 510 y el mismo frame responde al
//! instante (verificado 8-dic-2026 con bleak_probe.py: respuesta `00 02`
//! inmediata en fff4). En Windows este módulo sustituye a btleplug para el
//! flujo QuickConnect; macOS y Linux siguen con btleplug.

use crate::ble::{pair_and_read, BleExchange, BleOptions, BleWriter, FlowError, StatusFn};
use crate::cred::{self, WifiCredentials};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc as std_mpsc;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use windows::core::Guid;
use windows::Devices::Bluetooth::GenericAttributeProfile::{
    GattCharacteristic, GattClientCharacteristicConfigurationDescriptorValue,
    GattCommunicationStatus, GattSession, GattValueChangedEventArgs,
};
use windows::Devices::Bluetooth::{BluetoothConnectionStatus, BluetoothLEDevice};
use windows::Devices::Enumeration::DeviceInformation;
use windows::Foundation::TypedEventHandler;
use windows::Storage::Streams::{DataReader, DataWriter};

const UUID_FFF4: Guid = Guid::from_u128(0x0000fff4_0000_1000_8000_00805f9b34fb);
const UUID_FFF5: Guid = Guid::from_u128(0x0000fff5_0000_1000_8000_00805f9b34fb);

fn err(e: &windows::core::Error) -> String {
    let hres = e.code().0 as u32;
    format!("{e} (0x{hres:08x})")
}

/// (nombre, dirección mac u64) de cada candidato DJI Neo visible.
pub fn scan_neos(timeout: Duration) -> Result<Vec<(String, u64)>, String> {
    let devs = DeviceInformation::FindAllAsync()
        .map_err(|e| format!("BLE: escaneo: {}", err(&e)))?
        .get()
        .map_err(|e| format!("BLE: escaneo.get: {}", err(&e)))?;
    let mut out = Vec::new();
    let size = devs.Size().map_err(|e| err(&e))?;
    for i in 0..size {
        let d = devs.GetAt(i).map_err(|e| err(&e))?;
        let name = d.Name().map(|n| n.to_string()).unwrap_or_default();
        if !(name.contains("DJI") || name.contains("NEO")) {
            continue;
        }
        let id = d.Id().map(|s| s.to_string()).unwrap_or_default();
        // id de BLE: "BluetoothLE#BluetoothLE04:a8:5a:23:38:9f-…" — tomamos el primer MAC.
        let mac = id
            .split(&['-', ':'][..])
            .find(|s| s.len() == 12 && s.chars().all(|c| c.is_ascii_hexdigit()))
            .and_then(|s| u64::from_str_radix(s, 16).ok());
        if let Some(addr) = mac {
            out.push((name, addr));
        }
    }
    out.sort();
    out.dedup();
    let _ = timeout; // FindAllAsync usa la caché del sistema ya actualizada; el scan en vivo lo hace el watcher de btleplug si hace falta.
    Ok(out)
}

pub struct WinRtLink {
    #[allow(dead_code)]
    device: BluetoothLEDevice,
    #[allow(dead_code)]
    session: GattSession,
    writer: GattCharacteristic,
    notifier: GattCharacteristic,
    /// MTU negociada menos los 3 B de cabecera ATT (mínimo 20).
    pub max_write: usize,
    tokens: Vec<i64>,
}

impl WinRtLink {
    pub async fn connect(addr: u64) -> Result<Self, String> {
        let device = BluetoothLEDevice::FromBluetoothAddressAsync(addr)
            .map_err(|e| format!("BLE: apertura: {}", err(&e)))?
            .get()
            .map_err(|e| format!("BLE: apertura.get: {}", err(&e)))?;
        let session =
            GattSession::FromDeviceIdAsync(&device.BluetoothDeviceId().map_err(|e| err(&e))?)
                .map_err(|e| format!("BLE: sesión: {}", err(&e)))?
                .get()
                .map_err(|e| format!("BLE: sesión.get: {}", err(&e)))?;
        let _ = session.MaintainConnection(true);
        // Espera a connnected (máx 12 s)
        let t0 = tokio::time::Instant::now();
        loop {
            if device.ConnectionStatus().map_err(|e| err(&e))?
                == BluetoothConnectionStatus::Connected
            {
                break;
            }
            if t0.elapsed() > Duration::from_secs(12) {
                return Err("BLE: conexión WinRT timeout".into());
            }
            tokio::time::sleep(Duration::from_millis(150)).await;
        }
        // Servicios: pedir directamente por el servicio 0xFFF0 es más fiable.
        let mut writer = None;
        let mut notifier = None;
        let services = device
            .GetGattServicesAsync()
            .map_err(|e| format!("BLE: servicios: {}", err(&e)))?
            .get()
            .map_err(|e| format!("BLE: servicios.get: {}", err(&e)))?;
        let svc_list = services
            .Services()
            .map_err(|e| format!("BLE: servicios.list: {}", err(&e)))?;
        let n = svc_list.Size().map_err(|e| err(&e))?;
        for i in 0..n {
            let svc = svc_list.GetAt(i).map_err(|e| err(&e))?;
            let chars = match svc.GetCharacteristicsAsync().map_err(|e| err(&e))?.get() {
                Ok(c) => c,
                Err(_) => continue,
            };
            let cn = chars.Size().map_err(|e| err(&e))?;
            for j in 0..cn {
                let c = chars.GetAt(j).map_err(|e| err(&e))?;
                let u = c.Uuid().map_err(|e| err(&e))?;
                if u == UUID_FFF5 {
                    writer = Some(c);
                } else if u == UUID_FFF4 {
                    notifier = Some(c);
                }
            }
        }
        let writer = writer.ok_or_else(|| "BLE: el dron no expone fff5".to_string())?;
        let notifier = notifier.ok_or_else(|| "BLE: el dron no expone fff4".to_string())?;
        let mtu = session
            .MaxPduSize()
            .map_err(|e| format!("BLE: MTU: {}", err(&e)))? as usize;
        Ok(Self {
            device,
            session,
            writer,
            notifier,
            max_write: mtu.saturating_sub(3).max(20),
            tokens: Vec::new(),
        })
    }

    /// Suscribe notify en fff4 y devuelve el receptor de bytes crudos.
    pub fn subscribe(&mut self) -> Result<std_mpsc::Receiver<Vec<u8>>, String> {
        let (tx, rx) = std_mpsc::channel::<Vec<u8>>();
        let tx = Arc::new(tx);
        let tx2 = tx.clone();
        let token = self
            .notifier
            .ValueChanged(&TypedEventHandler::<
                GattCharacteristic,
                GattValueChangedEventArgs,
            >::new(move |_c, args| {
                let Some(args) = args else { return Ok(()) };
                let v = args
                    .CharacteristicValue()
                    .map_err(|e| windows::core::Error::from(e))?;
                let len = v.Length().map_err(|e| windows::core::Error::from(e))? as usize;
                let reader =
                    DataReader::FromBuffer(&v).map_err(|e| windows::core::Error::from(e))?;
                let mut out = vec![0u8; len];
                reader
                    .ReadBytes(&mut out)
                    .map_err(|e| windows::core::Error::from(e))?;
                let _ = tx2.send(out);
                Ok(())
            }))
            .map_err(|e| format!("BLE: subscribe: {}", err(&e)))?;
        self.tokens.push(token);
        let status = self
            .notifier
            .WriteClientCharacteristicConfigurationDescriptorAsync(
                GattClientCharacteristicConfigurationDescriptorValue::Notify,
            )
            .map_err(|e| format!("BLE: CCCD notify: {}", err(&e)))?
            .get()
            .map_err(|e| format!("BLE: CCCD.get: {}", err(&e)))?;
        if status != GattCommunicationStatus::Success {
            return Err(format!("BLE: CCCD status {status:?}"));
        }
        std::thread::sleep(Duration::from_millis(300));
        Ok(rx)
    }
}

impl Drop for WinRtLink {
    fn drop(&mut self) {
        for t in self.tokens.drain(..) {
            let _ = self.notifier.RemoveValueChanged(t);
        }
    }
}

/// Escritor WinRT: pide el frame completo en un solo write-without-response.
pub struct WinRtWriter {
    link: Arc<Mutex<WinRtLink>>,
}

impl WinRtWriter {
    pub fn new(link: Arc<Mutex<WinRtLink>>) -> Self {
        Self { link }
    }
}

impl BleWriter for WinRtWriter {
    fn max_write_without_response_size(&self) -> usize {
        self.link.lock().map(|l| l.max_write).unwrap_or(20)
    }

    fn write_without_response<'a>(
        &'a mut self,
        data: &'a [u8],
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<(), FlowError>> + Send + 'a>>
    {
        let link = self.link.clone();
        let data = data.to_vec();
        Box::pin(async move {
            let writer = {
                let l = link
                    .lock()
                    .map_err(|e| FlowError::from(format!("lock: {e}")))?;
                l.writer.clone()
            };
            let dw = DataWriter::new()
                .map_err(|e| FlowError::from(format!("BLE: writer: {}", err(&e))))?;
            dw.WriteBytes(&data)
                .map_err(|e| FlowError::from(format!("BLE: writer.write: {}", err(&e))))?;
            let buf = dw
                .DetachBuffer()
                .map_err(|e| FlowError::from(format!("BLE: writer.buffer: {}", err(&e))))?;
            let status = writer
                .WriteValueWithResultAsync(&buf)
                .map_err(|e| FlowError::from(format!("BLE: write fff5: {}", err(&e))))?
                .get()
                .map_err(|e| FlowError::from(format!("BLE: write fff5.get: {}", err(&e))))?;
            if status != GattCommunicationStatus::Success {
                return Err(FlowError::from(format!(
                    "BLE: write fff5 status {status:?}"
                )));
            }
            Ok(())
        })
    }
}

/// Flujo completo de pairing en Windows por WinRT. Misma forma que `ble::pair_and_get_wifi`.
pub fn pair_and_get_wifi(
    opts: &BleOptions,
    on_status: Option<StatusFn>,
    cancel: &AtomicBool,
) -> Result<WifiCredentials, String> {
    if cancel.load(Ordering::SeqCst) {
        return Err("Emparejamiento BLE cancelado".into());
    }
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|e| format!("BLE: runtime tokio no disponible: {e}"))?;
    let ident = cred::load_or_create_ble_identity(opts.identity_file.as_deref());

    runtime.block_on(async {
        // candidato: address fija o scan
        let target = if let Some(addr_str) = &opts.address {
            let hex = addr_str.replace(':', "");
            u64::from_str_radix(&hex, 16).ok()
        } else {
            emit(&on_status, "ble_scan", "BLE: buscando DJI Neo...");
            let list = scan_neos(opts.scan_timeout)?;
            if list.is_empty() {
                return Err(
                    "No se encontró ningún DJI Neo por Bluetooth. Enciéndelo y acerca la Legion Go."
                        .to_string(),
                );
            }
            list.first().map(|(_, a)| *a)
        };
        let Some(addr) = target else {
            return Err("BLE: dirección del dron no válida".to_string());
        };

        let label = format!("{addr:012x}");
        emit(
            &on_status,
            "ble_connect",
            &format!("BLE: conectando a DJI ({label})..."),
        );
        let mut link = WinRtLink::connect(addr).await?;
        let rx = link.subscribe()?;
        let link_arc = Arc::new(Mutex::new(link));
        let writer = WinRtWriter::new(link_arc);
        let mut ex = BleExchange::with_notifications(writer, Duration::from_secs(4), rx);

        let flow = async {
            let creds = pair_and_read(&mut ex, &ident, crate::ble::PAIR_MODEL_PRIMARY, &on_status)
                .await
                .map_err(|e| e.msg)?;
            // BSSID,SSID,PSK (mismo orden que ble.rs)
            let bssid = ex
                .request(&crate::ble::build_get_bssid_request(ex.next_seq()), None)
                .await
                .map_err(|e| e.msg)?;
            let mac = parse_bssid_reply(&bssid.payload).map_err(|e| FlowError::from(e))?;
            let ssid_rep = ex
                .request(&crate::ble::build_get_ssid_request(ex.next_seq()), None)
                .await
                .map_err(|e| e.msg)?;
            let ssid = parse_counted_string_reply(&ssid_rep.payload, "SSID")
                .map_err(|e| FlowError::from(e))?;
            let psk_rep = ex
                .request(&crate::ble::build_get_psk_request(ex.next_seq()), None)
                .await
                .map_err(|e| e.msg)?;
            let psk = parse_counted_string_reply(&psk_rep.payload, "PSK")
                .map_err(|e| FlowError::from(e))?;
            emit(&on_status, "ble_ok", &format!("BLE OK: SSID={ssid}"));
            Ok(WifiCredentials {
                ssid,
                passphrase: psk,
                mac,
            })
        };
        let out = flow.await;
        // desconectar: soltar GattSession
        if let Ok(mut l) = link_arc.lock() {
            let _ = l.session.MaintainConnection(false);
        }
        drop(link_arc);
        out
    })
}

fn emit(on_status: &Option<StatusFn>, stage: &str, msg: &str) {
    if let Some(f) = on_status {
        f(stage, msg);
    }
}
