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
    BleWriter, FlowError, StatusFn, PAIR_MODEL_PRIMARY,
};
use crate::cred::{self, WifiCredentials};
use std::collections::BTreeMap;
use std::future::IntoFuture as _;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use windows::core::GUID;
use windows::Devices::Bluetooth::Advertisement::BluetoothLEAdvertisementWatcher;
use windows::Devices::Bluetooth::GenericAttributeProfile::{
    GattCharacteristic, GattClientCharacteristicConfigurationDescriptorValue,
    GattCommunicationStatus, GattSession, GattValueChangedEventArgs, GattWriteOption,
};
use windows::Devices::Bluetooth::{BluetoothConnectionStatus, BluetoothLEDevice};
use windows::Foundation::TypedEventHandler;
use windows::Storage::Streams::{DataReader, DataWriter};

const UUID_FFF4: GUID = GUID::from_u128(0x0000fff4_0000_1000_8000_00805f9b34fb);
const UUID_FFF5: GUID = GUID::from_u128(0x0000fff5_0000_1000_8000_00805f9b34fb);

fn err(e: &windows::core::Error) -> String {
    let hres = e.code().0 as u32;
    format!("{e} (0x{hres:08x})")
}

/// (nombre, dirección mac u64) de cada DJI Neo visible. Scan ACTIVO con
/// BluetoothLEAdvertisementWatcher (la enumeración en caché no descubre Neos
/// recién encendidos) durante ~el timeout pedido.
pub async fn scan_neos(timeout: Duration) -> Result<Vec<(String, u64)>, String> {
    let watcher =
        BluetoothLEAdvertisementWatcher::new().map_err(|e| format!("BLE: watcher: {}", err(&e)))?;
    // Modo activo: pide scan response (el nombre completo del Neo vive ahí).
    let _ = watcher.SetScanningMode(
        windows::Devices::Bluetooth::Advertisement::BluetoothLEScanningMode::Active,
    );
    let found: Arc<std::sync::Mutex<BTreeMap<u64, String>>> =
        Arc::new(std::sync::Mutex::new(BTreeMap::new()));
    let found2 = found.clone();
    let token = watcher
        .Received(&TypedEventHandler::<
            BluetoothLEAdvertisementWatcher,
            windows::Devices::Bluetooth::Advertisement::BluetoothLEAdvertisementReceivedEventArgs,
        >::new(move |_w, args| {
            let Ok(args) = args.ok() else { return Ok(()) };
            let Ok(addr) = args.BluetoothAddress() else {
                return Ok(());
            };
            let name = args
                .Advertisement()
                .ok()
                .and_then(|a| a.LocalName().ok())
                .map(|n| n.to_string())
                .unwrap_or_default();
            let name_up = name.to_uppercase();
            if name_up.contains("DJI") || name_up.contains("NEO") {
                if let Ok(mut m) = found2.lock() {
                    let e = m.entry(addr).or_default();
                    if e.is_empty() {
                        *e = name;
                    }
                }
            }
            Ok(())
        }))
        .map_err(|e| format!("BLE: watcher.received: {}", err(&e)))?;
    watcher
        .Start()
        .map_err(|e| format!("BLE: watcher.start: {}", err(&e)))?;
    tokio::time::sleep(timeout.max(Duration::from_secs(4))).await;
    let _ = watcher.Stop();
    let _ = watcher.RemoveReceived(token);
    let mut out = Vec::new();
    if let Ok(m) = found.lock() {
        for (addr, name) in m.iter() {
            out.push((name.clone(), *addr));
        }
    }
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
        if services.Status().map_err(|e| err(&e))? != GattCommunicationStatus::Success {
            return Err(format!(
                "BLE: servicios no accesibles ({:?}) — ¿el dron sigue despierto?",
                services.Status().map_err(|e| err(&e))
            ));
        }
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
        // Cola de candidatos: dirección fija o los del scan, NEO primero y hasta 3
        // (btleplug hacía lo mismo en ble.rs; un "DJI Mic" cacheado no debe bloquear).
        let candidates: Vec<u64> = match &opts.address {
            Some(addr_str) => {
                let hex = addr_str.replace(':', "");
                u64::from_str_radix(&hex, 16).into_iter().collect()
            }
            None => {
                emit(&on_status, "ble_scan", "BLE: buscando DJI Neo...");
                let mut list = scan_neos(opts.scan_timeout).await?;
                list.sort_by_key(|(name, _)| (!name.to_uppercase().contains("NEO"), name.clone()));
                list.into_iter().map(|(_, a)| a).take(3).collect()
            }
        };
        if candidates.is_empty() {
            return Err(
                "No se encontró ningún DJI Neo por Bluetooth. Enciéndelo y acerca la Legion Go."
                    .to_string(),
            );
        }

        let mut out: Result<WifiCredentials, String> = Err("BLE: sin intento de conexión".into());
        let mut link_holder: Option<Arc<Mutex<WinRtLink>>> = None;
        for (idx, addr) in candidates.iter().enumerate() {
            if cancel.load(Ordering::SeqCst) {
                return Err("Emparejamiento BLE cancelado".into());
            }
            emit(
                &on_status,
                "ble_connect",
                &format!("BLE: conectando a DJI ({addr:012x})..."),
            );
            let (link, sys_rx) = match WinRtLink::connect_and_subscribe(*addr).await {
                Ok(x) => x,
                Err(e) => {
                    out = Err(e);
                    continue;
                }
            };
            let link = Arc::new(Mutex::new(link));
            let rx = bridge_to_tokio(sys_rx);
            let shared = Arc::new(WinRtShared { link: link.clone() });
            let writer = WinRtWriter { shared };
            let mut ex = BleExchange::with_notifications(writer, Duration::from_secs(4), rx);
            let attempt = async {
                pair_and_read(&mut ex, &ident, PAIR_MODEL_PRIMARY, opts, &on_status).await
            };
            // Sondeo de cancelación mientras corre el flujo (el botón puede esperar 35 s).
            let result = tokio::select! {
                r = attempt => r,
                _ = wait_cancel(cancel) => {
                    Err(FlowError::from("Emparejamiento BLE cancelado".to_string()))
                }
            };
            link_holder = Some(link);
            match result {
                Ok(creds) => {
                    let _ = cred::save_credentials(&creds, None);
                    emit(
                        &on_status,
                        "ble_done",
                        &format!("BLE OK: SSID={} (guardado en caché).", creds.ssid),
                    );
                    out = Ok(creds);
                    break;
                }
                Err(e) => {
                    out = Err(e.msg().to_string());
                    if idx + 1 < candidates.len() {
                        emit(&on_status, "ble_retry", "BLE: probando otro candidato...");
                    }
                }
            }
        }
        if let Some(l) = &link_holder {
            if let Ok(l) = l.lock() {
                l.stop();
            }
        }
        out
    })
}

async fn wait_cancel(cancel: &AtomicBool) {
    loop {
        if cancel.load(Ordering::SeqCst) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

fn emit(on_status: &Option<StatusFn>, stage: &str, msg: &str) {
    if let Some(f) = on_status {
        f(stage, msg);
    }
}
