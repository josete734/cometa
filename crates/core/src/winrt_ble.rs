//! Backend BLE de Windows con WinRT directo (`windows` crate).
//!
//! Por qué existe: btleplug hardcodea MTU=20 en Windows y trocea los frames de
//! 54 B del pairing en 3 writes que el Neo 1 descarta en silencio (CRC de trama
//! incompleta). bleak (WinRT) negocia MTU 510 y el mismo frame responde al
//! instante (verificado 8-dic-2026 con bleak_probe.py: respuesta `00 02`
//! inmediata en fff4 — `00 02` = verificación con botón físico).
//!
//! Estructura:
//! - `WinRtLink`: conexión GATT + suscripción fff4 (ValueChanged → canal sistema).
//! - `WinRtWriter`: implementación de `BleWriter` con MTU real (hasta 510).
//! - `pair_and_get_wifi`: flujo completo reutilizando el exchange de `ble.rs`.
//!
//! macOS y Linux siguen con btleplug.

use crate::ble::{
    pair_and_read, parse_bssid_reply, parse_counted_string_reply, BleExchange, BleOptions,
    BleWriter, StatusFn, PAIR_MODEL_PRIMARY,
};
use crate::cred::{self, WifiCredentials};
use std::future::IntoFuture as _;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use windows::core::GUID;
use windows::Devices::Bluetooth::GenericAttributeProfile::{
    GattCharacteristic, GattClientCharacteristicConfigurationDescriptorValue,
    GattCommunicationStatus, GattSession, GattValueChangedEventArgs,
};
use windows::Devices::Bluetooth::{BluetoothConnectionStatus, BluetoothLEDevice};
use windows::Devices::Enumeration::DeviceInformation;
use windows::Foundation::TypedEventHandler;
use windows::Storage::Streams::{DataReader, DataWriter};

const UUID_FFF4: GUID = GUID::from_u128(0x0000fff4_0000_1000_8000_00805f9b34fb);
const UUID_FFF5: GUID = GUID::from_u128(0x0000fff5_0000_1000_8000_00805f9b34fb);

fn err(e: &windows::core::Error) -> String {
    let hres = e.code().0 as u32;
    format!("{e} (0x{hres:08x})")
}

/// (nombre, dirección mac u64) de cada DJI Neo visible en la caché de
/// enumeración del sistema.
pub async fn scan_neos() -> Result<Vec<(String, u64)>, String> {
    let devs = DeviceInformation::FindAllAsync()
        .map_err(|e| format!("BLE: escaneo: {}", err(&e)))?
        .await
        .map_err(|e| format!("BLE: escaneo.await: {}", err(&e)))?;
    let mut out = Vec::new();
    let size = devs.Size().map_err(|e| err(&e))?;
    for i in 0..size {
        let d = devs.GetAt(i).map_err(|e| err(&e))?;
        let name = d.Name().map(|n| n.to_string()).unwrap_or_default();
        if !(name.contains("DJI") || name.contains("NEO")) {
            continue;
        }
        let id = d.Id().map(|s| s.to_string()).unwrap_or_default();
        // id de BLE: "BluetoothLE#BluetoothLE04:a8:5a:23:38:9f-…" — primer MAC de 12 hex.
        let mac = id
            .split(['-', ':'])
            .find(|s| s.len() == 12 && s.chars().all(|c| c.is_ascii_hexdigit()))
            .and_then(|s| u64::from_str_radix(s, 16).ok());
        if let Some(addr) = mac {
            out.push((name, addr));
        }
    }
    out.sort();
    out.dedup();
    Ok(out)
}

pub struct WinRtLink {
    pub writer: GattCharacteristic,
    pub notifier: GattCharacteristic,
    /// MTU negociada menos los 3 B de cabecera ATT (mínimo 20).
    pub max_write: usize,
    tokens: Vec<i64>,
    session: GattSession,
}

fn channel_bytes_from_value(
    v: &windows::Storage::Streams::IBuffer,
    tx: &Arc<std::sync::mpsc::SyncSender<Vec<u8>>>,
) {
    let len = match v.Length() {
        Ok(l) => l as usize,
        Err(_) => return,
    };
    let Ok(reader) = DataReader::FromBuffer(v) else {
        return;
    };
    let mut out = vec![0u8; len];
    if reader.ReadBytes(&mut out).is_ok() {
        let _ = tx.try_send(out);
    }
}

impl WinRtLink {
    /// Conecta, suscribe fff4 (ValueChanged → receptor de sistema) y da MTU real.
    pub async fn connect_and_subscribe(
        addr: u64,
    ) -> Result<(Self, std::sync::mpsc::Receiver<Vec<u8>>), String> {
        let device = BluetoothLEDevice::FromBluetoothAddressAsync(addr)
            .map_err(|e| format!("BLE: apertura: {}", err(&e)))?
            .await
            .map_err(|e| format!("BLE: apertura.await: {}", err(&e)))?;
        let session =
            GattSession::FromDeviceIdAsync(&device.BluetoothDeviceId().map_err(|e| err(&e))?)
                .map_err(|e| format!("BLE: sesión: {}", err(&e)))?
                .await
                .map_err(|e| format!("BLE: sesión.await: {}", err(&e)))?;
        let _ = session.SetMaintainConnection(true);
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
        let mut writer = None;
        let mut notifier = None;
        let services = device
            .GetGattServicesAsync()
            .map_err(|e| format!("BLE: servicios: {}", err(&e)))?
            .await
            .map_err(|e| format!("BLE: servicios.await: {}", err(&e)))?;
        let svc_list = services
            .Services()
            .map_err(|e| format!("BLE: servicios.list: {}", err(&e)))?;
        let n = svc_list.Size().map_err(|e| err(&e))?;
        for i in 0..n {
            let svc = svc_list.GetAt(i).map_err(|e| err(&e))?;
            let chars = match svc.GetCharacteristicsAsync().map_err(|e| err(&e)) {
                Ok(op) => match op.await {
                    Ok(c) => c,
                    Err(_) => continue,
                },
                Err(_) => continue,
            };
            let view = chars.Characteristics().map_err(|e| err(&e))?;
            let cn = view.Size().map_err(|e| err(&e))?;
            for j in 0..cn {
                let c = view.GetAt(j).map_err(|e| err(&e))?;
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

        // Suscripción: ValueChanged → canal sistema (bounded, try_send en el callback COM).
        let (sys_tx, sys_rx) = std::sync::mpsc::sync_channel::<Vec<u8>>(512);
        let sys_tx = Arc::new(sys_tx);
        let tx2 = sys_tx.clone();
        let token = notifier
            .ValueChanged(&TypedEventHandler::<
                GattCharacteristic,
                GattValueChangedEventArgs,
            >::new(move |_c, args| {
                let Ok(args) = args.ok() else { return Ok(()) };
                let v = args
                    .CharacteristicValue()
                    .map_err(windows::core::Error::from)?;
                channel_bytes_from_value(&v, &tx2);
                Ok(())
            }))
            .map_err(|e| format!("BLE: subscribe: {}", err(&e)))?;
        let status = notifier
            .WriteClientCharacteristicConfigurationDescriptorAsync(
                GattClientCharacteristicConfigurationDescriptorValue::Notify,
            )
            .map_err(|e| format!("BLE: CCCD notify: {}", err(&e)))?
            .await
            .map_err(|e| format!("BLE: CCCD.await: {}", err(&e)))?;
        if status != GattCommunicationStatus::Success {
            return Err(format!("BLE: CCCD status {status:?}"));
        }
        let mtu = session
            .MaxPduSize()
            .map_err(|e| format!("BLE: MTU: {}", err(&e)))? as usize;
        let _ = session.SetMaintainConnection(true);
        std::thread::sleep(Duration::from_millis(300));
        Ok((
            Self {
                writer,
                notifier,
                max_write: mtu.saturating_sub(3).max(20),
                tokens: vec![token],
                session,
            },
            sys_rx,
        ))
    }

    fn stop(&self) {
        let _ = self.session.SetMaintainConnection(false);
    }
}

impl Drop for WinRtLink {
    fn drop(&mut self) {
        for t in self.tokens.drain(..) {
            let _ = self.notifier.RemoveValueChanged(t);
        }
    }
}

/// El shared entre writer y el flujo: link con mutex.
pub struct WinRtShared {
    pub link: Arc<Mutex<WinRtLink>>,
}

/// Escritor WinRT: el frame COMPLETO por write-without-response (1 write).
pub struct WinRtWriter {
    pub shared: Arc<WinRtShared>,
}

impl BleWriter for WinRtWriter {
    fn max_write_without_response_size(&self) -> usize {
        self.shared.link.lock().map(|l| l.max_write).unwrap_or(20)
    }

    fn write_without_response<'a>(
        &'a mut self,
        data: &'a [u8],
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<(), String>> + Send + 'a>> {
        let shared = self.shared.clone();
        let data = data.to_vec();
        // El guard del mutex NO cruza el await (WinRT objects no Send): se clona la
        // característica síncronamente y se suelta antes del await.
        let writer = match shared.link.lock() {
            Ok(l) => l.writer.clone(),
            Err(_) => return Box::pin(std::future::ready(Err("BLE: lock envenenado".into()))),
        };
        Box::pin(async move {
            // join() es síncrono: el write dura < 20 ms, tolerable, y evita cruzar
            // un await con IBuffer/MutexGuard que no son Send.
            std::thread::spawn(move || {
                let dw = DataWriter::new().map_err(|e| format!("BLE: writer: {}", err(&e)))?;
                dw.WriteBytes(&data)
                    .map_err(|e| format!("BLE: writer.write: {}", err(&e)))?;
                let buf = dw
                    .DetachBuffer()
                    .map_err(|e| format!("BLE: writer.buffer: {}", err(&e)))?;
                let result = writer
                    .WriteValueWithResultAsync(&buf)
                    .map_err(|e| format!("BLE: write fff5: {}", err(&e)))?
                    .join()
                    .map_err(|e| format!("BLE: write fff5.join: {}", err(&e)))?;
                if result.Status().map_err(|e| err(&e))? != GattCommunicationStatus::Success {
                    return Err(format!("BLE: write fff5 status {:?}", result.Status()));
                }
                Ok(())
            })
            .join()
            .unwrap_or_else(|_| Err("BLE: hilo de escritura murió".into()))
        })
    }
}

/// Convierte el receptor de sistema (bloqueante) en uno tokio con hilo puente.
fn bridge_to_tokio(
    mut sys_rx: std::sync::mpsc::Receiver<Vec<u8>>,
) -> tokio::sync::mpsc::Receiver<Vec<u8>> {
    let (tx, rx) = tokio::sync::mpsc::channel::<Vec<u8>>(256);
    std::thread::spawn(move || {
        while let Ok(data) = sys_rx.recv() {
            if tx.blocking_send(data).is_err() {
                break;
            }
        }
    });
    rx
}

/// Flujo completo de pairing en Windows por WinRT (misma forma que ble.rs).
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

    runtime.block_on(async move {
        let target = if let Some(addr_str) = &opts.address {
            let hex = addr_str.replace(':', "");
            u64::from_str_radix(&hex, 16).ok()
        } else {
            emit(&on_status, "ble_scan", "BLE: buscando DJI Neo...");
            let list = scan_neos().await?;
            if list.is_empty() {
                return Err(
                    "No se encontró ningún DJI Neo por Bluetooth. Enciéndelo y acerca la Legion Go."
                        .to_string(),
                );
            }
            list.first().map(|(_, a)| *a)
        };
        let Some(addr) = target else {
            return Err("BLE: dirección del dron no válida".into());
        };
        emit(
            &on_status,
            "ble_connect",
            &format!("BLE: conectando a DJI ({addr:012x})..."),
        );

        let (link, sys_rx) = WinRtLink::connect_and_subscribe(addr).await?;
        let link = Arc::new(Mutex::new(link));
        let rx = bridge_to_tokio(sys_rx);
        let shared = Arc::new(WinRtShared { link: link.clone() });
        let writer = WinRtWriter { shared };
        let mut ex = BleExchange::with_notifications(writer, Duration::from_secs(4), rx);
        let out: Result<WifiCredentials, String> = {
            let flow = async {
                pair_and_read(&mut ex, &ident, PAIR_MODEL_PRIMARY, opts, &on_status).await
            };
            flow.await.map_err(|e| e.msg().to_string())
        };
        if let Ok(l) = link.lock() {
            l.stop();
        }
        out
    })
}

fn emit(on_status: &Option<StatusFn>, stage: &str, msg: &str) {
    if let Some(f) = on_status {
        f(stage, msg);
    }
}
