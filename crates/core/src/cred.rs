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
/// La carpeta se mantiene como alias de compatibilidad de la v0.1/v0.2 ("Cometa RS")
/// para no perder datos de campo ya guardados; COMETA_HOME lo sustituye todo (tests).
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

// ---------------------------------------------------------------------------
// Carpeta de datos de vuelo: unidad extraíble si la hay, fallback local si no.
// ---------------------------------------------------------------------------

/// Carpeta de datos de vuelo (REC, CSV, fotos, pcap, avistamientos, informes).
/// Si hay una unidad extraíble conectada (la primera detectada), `<unidad>\cometa\`
/// en Windows o `/Volumes/<u>/cometa` en Unix; si no, la carpeta de siempre
/// (Documentos\cometa-rs / ~/.cometa-rs). Gana el override manual
/// (settings.flights_dir_override → set_flights_dir_override). Se elige UNA vez
/// por proceso: una tarjeta que se desconecta a mitad de vuelo es problema del
/// usuario y el error de disco llega por los avisos de REC igual que siempre.
pub fn flights_dir() -> PathBuf {
    let mut cached = FLIGHTS.lock().unwrap();
    if let Some(dir) = &*cached {
        return dir.clone();
    }
    let chosen = match FLIGHTS_OVERRIDE.lock().unwrap().clone() {
        Some(dir) => dir,
        // COMETA_FLIGHTS fuerza la carpeta (capturas, demos y pruebas de campo
        // con la unidad real desconectada).
        None => match std::env::var_os("COMETA_FLIGHTS") {
            Some(dir) => PathBuf::from(dir),
            None => pick_flights_root(&removable_candidates(), &fallback_flights_dir()),
        },
    };
    let _ = std::fs::create_dir_all(&chosen);
    *cached = Some(chosen.clone());
    chosen
}

static FLIGHTS: std::sync::Mutex<Option<PathBuf>> = std::sync::Mutex::new(None);
static FLIGHTS_OVERRIDE: std::sync::Mutex<Option<PathBuf>> = std::sync::Mutex::new(None);

/// Para el log de arranque: true si la carpeta elegida vive en una unidad extraíble.
pub fn flights_dir_on_removable() -> bool {
    let dir = FLIGHTS.lock().unwrap().clone();
    let Some(dir) = dir else { return false };
    // En Unix los components no separan la raíz del volumen: comparar por ancestros.
    removable_candidates()
        .iter()
        .any(|(root_c, rem)| *rem && dir.starts_with(root_c))
}

/// Override manual de la carpeta de vuelo (settings.flights_dir_override).
/// Revoca la cache: la siguiente `flights_dir()` vuelve a elegir.
pub fn set_flights_dir_override(dir: Option<PathBuf>) {
    *FLIGHTS_OVERRIDE.lock().unwrap() = dir;
    *FLIGHTS.lock().unwrap() = None;
}

/// Fallback exactamente como hoy: Documentos\cometa-rs / ~/.cometa-rs.
fn fallback_flights_dir() -> PathBuf {
    user_dir()
}

/// Elección pura (testeable): la primera unidad extraíble de la lista, saltando
/// nombres de volumen del sistema/Time Machine; fallback si no hay ninguna.
/// `candidates`: (raíz de la unidad, es extraíble).
fn pick_flights_root(candidates: &[(PathBuf, bool)], fallback: &Path) -> PathBuf {
    candidates
        .iter()
        .filter(|(_, removable)| *removable)
        .map(|(root, _)| root)
        .find(|root| !is_system_volume(root))
        .map(|root| root.join("cometa"))
        .unwrap_or_else(|| fallback.to_path_buf())
}

/// Un volumen llamado así es sistema o backup, nunca destino de datos de vuelo.
fn is_system_volume(root: &Path) -> bool {
    // En Windows la raíz de unidad ("D:\\") no tiene file_name: NO es sistema.
    #[cfg(windows)]
    if root.file_name().is_none() && root.components().count() <= 2 {
        return false; // raíz de letra (D:\): destino válido
    }
    let name = root
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if name.is_empty() {
        return true; // raíz sin nombre restante
    }
    [
        "timemachine",
        "time machine",
        "macintosh",
        "preboot",
        "recovery",
    ]
    .iter()
    .any(|bad| name.contains(bad))
}

/// Candidatas por plataforma: (raíz, es extraíble).
#[cfg(windows)]
fn removable_candidates() -> Vec<(PathBuf, bool)> {
    use windows_sys::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives};
    let mask = unsafe { GetLogicalDrives() };
    let mut out = Vec::new();
    for i in 0..26u32 {
        if mask & (1 << i) == 0 {
            continue;
        }
        let letter = (b'A' + i as u8) as char;
        let root = PathBuf::from(format!("{letter}:\\"));
        let query: Vec<u16> = format!("{letter}:\\\0").encode_utf16().collect();
        // DRIVE_REMOVABLE = 2 (no está en windows-sys 0.101; 3 es DRIVE_FIXED)
        let removable = unsafe { GetDriveTypeW(query.as_ptr()) } == 2;
        out.push((root, removable));
    }
    out
}

/// Unix: /Volumes/<volumen> (macOS) o /run/media y /media (Linux). Extraíble = punto
/// de montaje en un dispositivo distinto del raíz (st_dev).
#[cfg(unix)]
fn removable_candidates() -> Vec<(PathBuf, bool)> {
    use std::os::unix::fs::MetadataExt;
    let bases: Vec<PathBuf> = if cfg!(target_os = "macos") {
        vec![PathBuf::from("/Volumes")]
    } else {
        let user = std::env::var("USER").unwrap_or_default();
        vec![
            PathBuf::from(format!("/run/media/{user}")),
            PathBuf::from(format!("/media/{user}")),
            PathBuf::from("/media"),
        ]
    };
    let system_dev = std::fs::metadata("/").map(|m| m.dev()).unwrap_or(0);
    let mut out = Vec::new();
    for base in bases {
        let Ok(entries) = std::fs::read_dir(&base) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(md) = std::fs::metadata(&path) else {
                continue;
            };
            out.push((path, md.dev() != system_dev));
        }
    }
    out
}

#[cfg(not(any(windows, unix)))]
fn removable_candidates() -> Vec<(PathBuf, bool)> {
    Vec::new()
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

    /// Los overrides de carpeta son estado global: un test que lo pone rompe a
    /// otro que lee `flights_dir()` en paralelo (fallo intermitente real).
    static CARPETA_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn tmp_dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("cometa-cred-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn pick_flights_root_prefers_first_removable() {
        let fallback = PathBuf::from("/fallback");
        let cands = vec![
            (PathBuf::from("/Volumes/DiscSistema"), false),
            (PathBuf::from("/Volumes/TARJETA"), true),
            (PathBuf::from("/Volumes/OTRA"), true),
        ];
        assert_eq!(
            pick_flights_root(&cands, &fallback),
            PathBuf::from("/Volumes/TARJETA/cometa")
        );
    }

    #[cfg(windows)]
    #[test]
    fn pick_flights_root_windows_drive_root_is_valid() {
        let fallback = PathBuf::from("C:\\OneDrive\\cometa-rs");
        let cands = vec![
            (PathBuf::from("C:\\"), false),
            (PathBuf::from("D:\\"), true),
        ];
        assert_eq!(
            pick_flights_root(&cands, &fallback),
            PathBuf::from("D:\\cometa")
        );
    }

    #[test]
    fn pick_flights_root_skips_system_names_and_falls_back() {
        let fallback = PathBuf::from("/fallback");
        // Una extraíble pero con nombre de sistema/backup no vale.
        let cands = vec![
            (PathBuf::from("/Volumes/TimeMachine"), true),
            (PathBuf::from("/Macintosh HD"), true),
        ];
        assert_eq!(pick_flights_root(&cands, &fallback), fallback);
        // Sin ninguna extraíble: fallback.
        let none = vec![(PathBuf::from("/Volumes/X"), false)];
        assert_eq!(pick_flights_root(&none, &fallback), fallback);
        // Lista vacía: fallback.
        assert_eq!(pick_flights_root(&[], &fallback), fallback);
    }

    #[test]
    fn debug_removable_candidates_print() {
        for (root, rem) in removable_candidates() {
            println!("cand {} removable={}", root.display(), rem);
        }
        println!("flights_dir elegido: {}", flights_dir().display());
    }

    #[test]
    fn flights_dir_falls_back_or_uses_removable_and_caches() {
        // Depende de hardware: si el test que corre en paralelo deja un override
        // puesto (set_flights_dir_override es global), el resultado cambia. Se
        // toma el candado de la cartera de tests antes de mirar el estado real.
        let _guard = CARPETA_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir = flights_dir();
        assert_eq!(flights_dir(), dir, "cacheada una vez por proceso");
        let on_removable = flights_dir_on_removable();
        let fallback = fallback_flights_dir();
        if on_removable {
            assert_ne!(dir, fallback, "extraíble: {dir:?}");
        } else {
            assert_eq!(dir, fallback);
        }
    }

    #[test]
    fn flights_dir_override_wins_and_revives_cache() {
        let _guard = CARPETA_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let fake = tmp_dir("override").join("cometa");
        set_flights_dir_override(Some(fake.clone()));
        assert_eq!(flights_dir(), fake);
        assert!(fake.exists(), "el override se crea si no existe");
        // Quitarlo revoca la cache y vuelve a elegir.
        set_flights_dir_override(None);
        let dir = flights_dir();
        assert!(dir == fallback_flights_dir() || flights_dir_on_removable());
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
