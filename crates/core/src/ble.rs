//! BLE QuickConnect para DJI Neo 1/2 vía GATT 0xFFF0 (btleplug: WinRT en Windows 11,
//! CoreBluetooth en macOS, BlueZ en Linux).
//!
//! Port de `ally_neo/ble.py` — ver port-base/ally_neo/ble.py y tests/test_ble.py.
//! Protocolo: conectar sin bonding, suscribir 0xFFF4, escribir DUML en 0xFFF5
//! (write-without-response, ritmo >= 80 ms, chunks <= 240 B):
//!   0x07/0x45 SetPairingPIN (identidad 32 B + "DJI FLY"), respuesta 00 01 = autorizado,
//!   00 02 = mantener botón del Neo 2-3 s; el dron empuja 0x07/0x46 y hay que ACK al
//!   instante con 0xC0 0x07 0x46 0x00 usando el seq EXACTO del push.
//!   0x07/0x93 informe WLM, 0x07/0x0C BSSID, 0x07/0x07 SSID, 0x07/0x0E PSK,
//!   0x07/0x47 ConnectToWiFi opcional (despertar AP).
//! Las respuestas se emparejan por cmd_id (el dron no ecoa el seq de forma fiable).

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::Duration;

use crate::cred::WifiCredentials;

pub const SERVICE_UUID: &str = "0000fff0-0000-1000-8000-00805f9b34fb";
pub const NOTIFY_UUID: &str = "0000fff4-0000-1000-8000-00805f9b34fb";
pub const WRITE_UUID: &str = "0000fff5-0000-1000-8000-00805f9b34fb";
pub const DJI_COMPANY_ID: u16 = 0x08AA;

/// "iPhone"/"osmo" no reciben credenciales; el token verificado es "DJI FLY".
pub const PAIR_MODEL_PRIMARY: &str = "DJI FLY";
pub const PAIR_MODEL_FALLBACK: &str = "DJI Fly";
pub const WRITE_PACE_S: f64 = 0.08;
pub const MAX_WRITE_CHUNK: usize = 240;

#[derive(Debug, Clone)]
pub struct BleCandidate {
    pub address: String,
    pub name: String,
    pub rssi: i32,
    pub has_fff0: bool,
    pub has_dji_mfr: bool,
}

pub type StatusFn = Arc<dyn Fn(&str, &str) + Send + Sync>;

#[derive(Debug, Clone)]
pub struct BleOptions {
    pub address: Option<String>,
    pub scan_timeout: Duration,
    pub button_timeout: Duration,
    pub wake_ap: bool,
    pub identity_file: Option<PathBuf>,
}

impl Default for BleOptions {
    fn default() -> Self {
        Self {
            address: None,
            scan_timeout: Duration::from_secs(8),
            button_timeout: Duration::from_secs(35),
            wake_ap: false,
            identity_file: None,
        }
    }
}

/// Escaneo BLE de candidatos Neo, ordenados por calidad de match y RSSI.
/// Bloqueante (runtime tokio interno); termina antes del timeout en cuanto ve un
/// NEO claro (nombre NEO + servicio FFF0 o fabricante DJI) tras 0,8 s de margen.
pub fn scan_neo(_timeout: Duration) -> Result<Vec<BleCandidate>, String> {
    Err("BLE aún no implementado en este build".into())
}

/// Descubre, empareja (con guía de botón si hace falta) y lee las credenciales Wi-Fi.
/// `cancel` aborta en <100 ms (bleak desconectaba en los finally; aquí igual: desconectar
/// siempre, o el Neo queda retenido hasta 35 s). Guarda las credenciales en caché.
pub fn pair_and_get_wifi(
    _opts: &BleOptions,
    _on_status: Option<StatusFn>,
    _cancel: &AtomicBool,
) -> Result<WifiCredentials, String> {
    Err("BLE aún no implementado en este build".into())
}
