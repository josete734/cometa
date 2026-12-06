//! Almacenamiento de credenciales Wi-Fi, identidad BLE persistente y carpetas de datos.
//! Port de `ally_neo/cred.py` (sin la extracción USB, que era opcional con pyusb).
//!
//! El clon usa sus propias carpetas (`cometa-rs`) para no pisar las del original;
//! al primer arranque importa las credenciales Wi-Fi ya guardadas por Cometa (solo lectura).

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

const CREDS_FILENAME: &str = "wifi_creds.json";
const IDENTITY_FILENAME: &str = "ble_identity.json";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WifiCredentials {
    pub ssid: String,
    pub passphrase: String,
    #[serde(default)]
    pub mac: String,
}

impl WifiCredentials {
    /// Nunca la contraseña en el log (el log se comparte para depurar).
    pub fn safe_repr(&self) -> String {
        format!(
            "WifiCredentials(ssid={:?}, passphrase='***', mac={:?})",
            self.ssid, self.mac
        )
    }
}

/// Escritura atómica: tmp + rename (nunca un settings.json a medias).
pub fn atomic_write_text(path: &Path, text: &str) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, path)
}

/// Datos internos: %LOCALAPPDATA%\cometa-rs en Windows, ~/.cometa-rs en el resto.
/// COMETA_HOME lo sustituye todo (tests y pruebas aisladas).
pub fn config_dir() -> PathBuf {
    let base = if let Ok(override_dir) = std::env::var("COMETA_HOME") {
        PathBuf::from(override_dir)
    } else if cfg!(windows) {
        let local = std::env::var("LOCALAPPDATA").unwrap_or_else(|_| {
            home()
                .join("AppData")
                .join("Local")
                .to_string_lossy()
                .into_owned()
        });
        PathBuf::from(local).join("cometa-rs")
    } else {
        home().join(".cometa-rs")
    };
    let _ = std::fs::create_dir_all(&base);
    import_legacy_credentials(&base);
    base
}

/// Fotos, vídeos, CSV y diagnósticos: Documentos\cometa-rs en Windows.
pub fn user_dir() -> PathBuf {
    let base = if let Ok(override_dir) = std::env::var("COMETA_HOME") {
        PathBuf::from(override_dir)
    } else if cfg!(windows) {
        windows_documents().join("cometa-rs")
    } else {
        home().join(".cometa-rs")
    };
    let _ = std::fs::create_dir_all(&base);
    base
}

fn home() -> PathBuf {
    std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."))
}

#[cfg(windows)]
fn windows_documents() -> PathBuf {
    // CSIDL_PERSONAL=5: respeta la redirección de Documentos a OneDrive.
    use windows_sys::Win32::UI::Shell::SHGetFolderPathW;
    let mut buf = [0u16; 260];
    let rc = unsafe {
        SHGetFolderPathW(
            std::ptr::null_mut(),
            5,
            std::ptr::null_mut(),
            0,
            buf.as_mut_ptr(),
        )
    };
    if rc == 0 {
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        if len > 0 {
            return PathBuf::from(String::from_utf16_lossy(&buf[..len]));
        }
    }
    home().join("Documents")
}

#[cfg(not(windows))]
fn windows_documents() -> PathBuf {
    home().join("Documents")
}

/// Importa (copia, nunca mueve) las credenciales del Cometa original si aún no hay propias.
fn import_legacy_credentials(base: &Path) {
    let target = base.join(CREDS_FILENAME);
    if target.exists() {
        return;
    }
    let legacy = if cfg!(windows) {
        let local = std::env::var("LOCALAPPDATA").unwrap_or_default();
        PathBuf::from(local).join("ally-neo").join(CREDS_FILENAME)
    } else {
        home().join(".ally-neo").join(CREDS_FILENAME)
    };
    if let Ok(text) = std::fs::read_to_string(&legacy) {
        if serde_json::from_str::<WifiCredentials>(&text).is_ok() {
            let _ = std::fs::write(&target, text);
        }
    }
}

pub fn credentials_path() -> PathBuf {
    config_dir().join(CREDS_FILENAME)
}

pub fn identity_path() -> PathBuf {
    config_dir().join(IDENTITY_FILENAME)
}

pub fn save_credentials(creds: &WifiCredentials, path: Option<&Path>) -> std::io::Result<PathBuf> {
    let target = path.map(PathBuf::from).unwrap_or_else(credentials_path);
    let text = serde_json::to_string_pretty(creds).unwrap_or_default() + "\n";
    atomic_write_text(&target, &text)?;
    Ok(target)
}

pub fn load_credentials(path: Option<&Path>) -> Option<WifiCredentials> {
    let target = path.map(PathBuf::from).unwrap_or_else(credentials_path);
    let text = std::fs::read_to_string(target).ok()?;
    let creds: WifiCredentials = serde_json::from_str(&text).ok()?;
    let ssid = creds.ssid.trim().to_string();
    let psk = creds.passphrase.trim().to_string();
    if ssid.is_empty() || psk.is_empty() {
        return None;
    }
    Some(WifiCredentials {
        ssid,
        passphrase: psk,
        mac: creds.mac.trim().to_string(),
    })
}

/// Aparta la identidad BLE a `.old`: el próximo emparejamiento pide el botón del Neo.
pub fn forget_ble_identity(path: Option<&Path>) -> bool {
    let target = path.map(PathBuf::from).unwrap_or_else(identity_path);
    let old = target.with_file_name(format!(
        "{}.old",
        target
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
    ));
    std::fs::rename(&target, old).is_ok()
}

/// ID de cliente persistente de 32 caracteres hex en mayúsculas para BLE 0x07/0x45.
pub fn load_or_create_ble_identity(path: Option<&Path>) -> String {
    let target = path.map(PathBuf::from).unwrap_or_else(identity_path);
    if let Ok(text) = std::fs::read_to_string(&target) {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) {
            if let Some(ident) = v.get("identification_id").and_then(|x| x.as_str()) {
                let ident = ident.trim();
                if ident.len() == 32 && ident.is_ascii() {
                    return ident.to_string();
                }
            }
        }
    }
    let ident: String = (0..32)
        .map(|_| {
            use rand::RngExt;
            let n = rand::rng().random_range(0..16u8);
            char::from_digit(n as u32, 16).unwrap().to_ascii_uppercase()
        })
        .collect();
    if let Some(parent) = target.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = atomic_write_text(
        &target,
        &(serde_json::to_string_pretty(&serde_json::json!({ "identification_id": ident }))
            .unwrap()
            + "\n"),
    );
    ident
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp_dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("cometa-cred-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn credentials_roundtrip_and_validation() {
        let d = tmp_dir("creds");
        let p = d.join("wifi_creds.json");
        let creds = WifiCredentials {
            ssid: "DJI-NEO-TEST".into(),
            passphrase: "secret123".into(),
            mac: "AA:BB:CC:DD:EE:FF".into(),
        };
        save_credentials(&creds, Some(&p)).unwrap();
        assert_eq!(load_credentials(Some(&p)), Some(creds.clone()));
        assert!(!creds.safe_repr().contains("secret123"));
        std::fs::write(&p, r#"{"ssid": "", "passphrase": "x"}"#).unwrap();
        assert!(load_credentials(Some(&p)).is_none());
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn identity_persistent_and_forget() {
        let d = tmp_dir("ident");
        let p = d.join("ble_identity.json");
        let id1 = load_or_create_ble_identity(Some(&p));
        assert_eq!(id1.len(), 32);
        assert!(id1
            .chars()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_lowercase()));
        let id2 = load_or_create_ble_identity(Some(&p));
        assert_eq!(id1, id2);
        assert!(forget_ble_identity(Some(&p)));
        let id3 = load_or_create_ble_identity(Some(&p));
        assert_ne!(id1, id3);
        std::fs::remove_dir_all(&d).ok();
    }
}
