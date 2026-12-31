//! Almacenamiento de credenciales Wi-Fi, identidad BLE persistente y carpetas de datos.
//! Port de `ally_neo/cred.py` (sin la extracción USB, que era opcional con pyusb).
//!
//! El clon usa sus propias carpetas (`cometa-rs`) para no pisar las del original;
//! al primer arranque importa las credenciales Wi-Fi ya guardadas por Cometa (solo lectura).

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

const CREDS_FILENAME: &str = "wifi_creds.json";
const IDENTITY_FILENAME: &str = "ble_identity.json";

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WifiCredentials {
    pub ssid: String,
    pub passphrase: String,
    #[serde(default)]
    pub mac: String,
}

impl std::fmt::Debug for WifiCredentials {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("WifiCredentials([redacted])")
    }
}

impl WifiCredentials {
    pub fn safe_repr(&self) -> String {
        format!("{self:?}")
    }
}

pub fn atomic_write_text(path: &Path, text: &str) -> std::io::Result<()> {
    atomic_write(path, text.as_bytes())
}

/// Keep `<file>.bak` with the bytes of a file that exists but cannot be parsed,
/// so the next save of an empty store does not destroy the only copy. One that
/// cannot be copied, for lack of permission or of space, is moved there.
pub fn keep_unreadable_copy(path: &Path) {
    let mut bak = path.as_os_str().to_owned();
    bak.push(".bak");
    if std::fs::copy(path, &bak).is_err() && path.is_file() {
        let _ = std::fs::rename(path, bak);
    }
}

/// Publish a new export in the chosen directory. Never replace a file or
/// recreate a missing directory (e.g. after unplugging a removable disk).
pub fn create_text_exclusive(path: &Path, text: &str) -> std::io::Result<()> {
    staged_file(path, text.as_bytes())?.persist_noclobber(path)?;
    Ok(())
}

/// Free bytes on the filesystem that holds `dir` (or its nearest existing parent).
pub fn available_space(dir: &Path) -> Option<u64> {
    dir.ancestors().find_map(|p| fs2::available_space(p).ok())
}

/// Replace the destination atomically using a private, synced temporary file in its directory.
pub fn atomic_write(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    std::fs::create_dir_all(parent_dir(path))?;
    staged_file(path, bytes)?.persist(path)?;
    Ok(())
}

fn parent_dir(path: &Path) -> &Path {
    path.parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
}

fn staged_file(path: &Path, bytes: &[u8]) -> std::io::Result<tempfile::TempPath> {
    use std::io::Write;
    let parent = parent_dir(path);
    // Exclusive creation in the destination directory also protects against
    // stale predictable .tmp files and concurrent writers.
    let mut tmp = tempfile::NamedTempFile::new_in(parent)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        tmp.as_file()
            .set_permissions(std::fs::Permissions::from_mode(0o600))?;
    }
    tmp.write_all(bytes)?;
    tmp.as_file().sync_all()?;
    // MoveFileEx on Windows must not race an open source handle.
    Ok(tmp.into_temp_path())
}

#[cfg(windows)]
fn dpapi(input: &[u8], protect: bool) -> std::io::Result<Vec<u8>> {
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{
        CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };
    let data = CRYPT_INTEGER_BLOB {
        cbData: input
            .len()
            .try_into()
            .map_err(|_| std::io::ErrorKind::InvalidInput)?,
        pbData: input.as_ptr().cast_mut(),
    };
    let mut out = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: null_mut(),
    };
    // SAFETY: DPAPI reads the input synchronously. Its output belongs to the
    // caller and must be released with LocalFree after copying.
    unsafe {
        let ok = if protect {
            CryptProtectData(
                &data,
                null(),
                null(),
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        } else {
            CryptUnprotectData(
                &data,
                null_mut(),
                null(),
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        };
        if ok == 0 || out.pbData.is_null() {
            return Err(std::io::Error::last_os_error());
        }
        let bytes = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        LocalFree(out.pbData.cast());
        Ok(bytes)
    }
}

#[cfg(windows)]
const PROTECTED: &[u8] = b"COMETA-DPAPI-1\0";

pub(crate) fn write_private(path: &Path, text: &str) -> std::io::Result<()> {
    #[cfg(windows)]
    {
        let mut bytes = PROTECTED.to_vec();
        bytes.extend(dpapi(text.as_bytes(), true)?);
        atomic_write(path, &bytes)
    }
    #[cfg(not(windows))]
    atomic_write_text(path, text)
}

pub(crate) fn read_private(path: &Path) -> Option<String> {
    if !path.symlink_metadata().ok()?.is_file() {
        return None;
    }
    let mut file = std::fs::File::open(path).ok()?;
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if file.metadata().ok()?.permissions().mode() & 0o077 != 0 {
            file.set_permissions(std::fs::Permissions::from_mode(0o600))
                .ok()?;
        }
    }
    let mut bytes = Vec::new();
    std::io::Read::read_to_end(&mut file, &mut bytes).ok()?;
    // Close the destination before replacing legacy files on Windows.
    drop(file);
    #[cfg(windows)]
    if let Some(data) = bytes.strip_prefix(PROTECTED) {
        return String::from_utf8(dpapi(data, false).ok()?).ok();
    }
    let text = String::from_utf8(bytes).ok()?;
    #[cfg(windows)]
    if path.extension().is_some_and(|e| e == "key")
        || serde_json::from_str::<serde_json::Value>(&text).is_ok()
    {
        // Preserve the original on failure. Never write a plaintext fallback.
        if let Err(error) = write_private(path, &text) {
            eprintln!("Credential migration failed: {:?}", error.kind());
            #[cfg(test)]
            panic!("Could not migrate test credential: {error}");
        }
    }
    Some(text)
}

/// `COMETA_HOME`, or a throwaway folder when this process is a cargo test
/// binary: tests never write reports, logs or settings into the user's profile.
fn home_override() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("COMETA_HOME") {
        return Some(PathBuf::from(dir));
    }
    static TEST_HOME: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
    TEST_HOME
        .get_or_init(|| {
            let exe = std::env::current_exe().ok()?;
            is_cargo_test_exe(&exe).then(|| {
                std::env::temp_dir().join(format!("cometa-test-home-{}", std::process::id()))
            })
        })
        .clone()
}

/// Cargo puts test binaries in `<target>/<profile>/deps/` or, with the newer
/// build layout, `<target>/<profile>/build/<crate>/<hash>/out/`. The app never runs from there.
fn is_cargo_test_exe(exe: &Path) -> bool {
    let name = |p: Option<&Path>| p.and_then(Path::file_name).map(|n| n.to_owned());
    let mut up = exe.ancestors().skip(1);
    let dir = name(up.next());
    dir.as_deref() == Some("deps".as_ref())
        || (dir.as_deref() == Some("out".as_ref())
            && name(up.nth(2)).as_deref() == Some("build".as_ref()))
}

/// Datos internos: %LOCALAPPDATA%\cometa-rs en Windows, ~/.cometa-rs en el resto.
/// La carpeta se mantiene como alias de compatibilidad de la v0.1/v0.2 ("Cometa RS")
/// para no perder datos de campo ya guardados; COMETA_HOME lo sustituye todo (tests).
pub fn config_dir() -> PathBuf {
    let base = if let Some(override_dir) = home_override() {
        override_dir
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
    // Explicit, portable and test homes must not inherit personal Wi-Fi keys.
    if home_override().is_none() {
        import_legacy_credentials(&base);
    }
    base
}

/// Fotos, vídeos, CSV y diagnósticos: Documentos\cometa-rs en Windows.
pub fn user_dir() -> PathBuf {
    let base = if let Some(override_dir) = home_override() {
        override_dir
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
    let mut cached = crate::sync::lock(&FLIGHTS);
    if let Some(dir) = &*cached {
        return dir.clone();
    }
    let mut chosen = match crate::sync::lock(&FLIGHTS_OVERRIDE).clone() {
        Some(dir) => dir,
        // COMETA_FLIGHTS fuerza la carpeta (capturas, demos y pruebas de campo
        // con la unidad real desconectada).
        None => match std::env::var_os("COMETA_FLIGHTS") {
            Some(dir) => PathBuf::from(dir),
            // A test process must not pick up a memory card either.
            None if std::env::var_os("COMETA_HOME").is_none() && home_override().is_some() => {
                fallback_flights_dir()
            }
            None => pick_flights_root(&removable_candidates(), &fallback_flights_dir()),
        },
    };
    // Empty card reader, write-protected card or a stale override: use the local folder.
    if std::fs::create_dir_all(&chosen).is_err() {
        chosen = fallback_flights_dir();
        let _ = std::fs::create_dir_all(&chosen);
    }
    *cached = Some(chosen.clone());
    chosen
}

static FLIGHTS: std::sync::Mutex<Option<PathBuf>> = std::sync::Mutex::new(None);
static FLIGHTS_OVERRIDE: std::sync::Mutex<Option<PathBuf>> = std::sync::Mutex::new(None);

/// Para el log de arranque: true si la carpeta elegida vive en una unidad extraíble.
pub fn flights_dir_on_removable() -> bool {
    let dir = crate::sync::lock(&FLIGHTS).clone();
    let Some(dir) = dir else { return false };
    // En Unix los components no separan la raíz del volumen: comparar por ancestros.
    removable_candidates()
        .iter()
        .any(|(root_c, rem)| *rem && dir.starts_with(root_c))
}

/// Override manual de la carpeta de vuelo (settings.flights_dir_override).
/// Revoca la cache: la siguiente `flights_dir()` vuelve a elegir.
pub fn set_flights_dir_override(dir: Option<PathBuf>) {
    *crate::sync::lock(&FLIGHTS_OVERRIDE) = dir;
    *crate::sync::lock(&FLIGHTS) = None;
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

/// A network share hangs from `/Volumes` like a card does, but a flight cannot
/// be saved over the Wi-Fi that is busy with the drone.
#[cfg(target_os = "macos")]
fn is_local(volume: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    let Ok(volume) = std::ffi::CString::new(volume.as_os_str().as_bytes()) else {
        return false;
    };
    // SAFETY: `statfs` is plain data, valid when zeroed, and the call only fills it.
    unsafe {
        let mut stat: libc::statfs = std::mem::zeroed();
        libc::statfs(volume.as_ptr(), &mut stat) == 0 && stat.f_flags & libc::MNT_LOCAL as u32 != 0
    }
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
            let removable = md.dev() != system_dev;
            #[cfg(target_os = "macos")]
            let removable = removable && is_local(&path);
            out.push((path, removable));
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
            let _ = write_private(&target, &text);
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
    write_private(&target, &text)?;
    Ok(target)
}

pub fn load_credentials(path: Option<&Path>) -> Option<WifiCredentials> {
    let target = path.map(PathBuf::from).unwrap_or_else(credentials_path);
    let text = read_private(&target)?;
    let creds: WifiCredentials = serde_json::from_str(&text).ok()?;
    let ssid = creds.ssid.trim().to_string();
    // Wi-Fi passphrases may legitimately start or end with a space.
    let psk = creds.passphrase;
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
    load_or_create_ble_identity_checked(path).0
}

/// Como `load_or_create_ble_identity`, y devuelve el error de guardado si lo hubo:
/// sin guardar, la próxima vez habrá otra identidad y tocará emparejar de nuevo.
pub fn load_or_create_ble_identity_checked(path: Option<&Path>) -> (String, Option<String>) {
    let target = path.map(PathBuf::from).unwrap_or_else(identity_path);
    if let Some(text) = read_private(&target) {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) {
            if let Some(ident) = v.get("identification_id").and_then(|x| x.as_str()) {
                let ident = ident.trim();
                if ident.len() == 32 && ident.is_ascii() {
                    return (ident.to_string(), None);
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
    let saved = write_private(
        &target,
        &(serde_json::to_string_pretty(&serde_json::json!({ "identification_id": ident }))
            .unwrap()
            + "\n"),
    );
    let failure = saved.err().map(|e| {
        crate::logbuf::warn("ble", &format!("identity_save_failed err=\"{e}\""));
        e.to_string()
    });
    (ident, failure)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cargo_test_binaries_are_told_apart_from_the_app() {
        assert!(is_cargo_test_exe(Path::new(
            "/w/target/debug/deps/cometa_core-1a2b3c"
        )));
        assert!(is_cargo_test_exe(Path::new(
            "/w/target/debug/build/cometa/ab12/out/cometa-ab12"
        )));
        assert!(!is_cargo_test_exe(Path::new("/w/target/debug/cometa")));
        assert!(!is_cargo_test_exe(Path::new("/Applications/Cometa/cometa")));
    }

    /// Without COMETA_HOME a test process must not resolve to the real profile.
    #[test]
    fn test_processes_default_to_a_temporary_home() {
        if std::env::var_os("COMETA_HOME").is_none() {
            let home = home_override().expect("running from target/*/deps");
            assert!(home.starts_with(std::env::temp_dir()), "{home:?}");
            assert_eq!(config_dir(), home);
        }
    }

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

    #[cfg(target_os = "macos")]
    #[test]
    fn only_a_volume_of_this_computer_is_local() {
        assert!(is_local(Path::new("/")));
        assert!(!is_local(Path::new("/Volumes/there is no such card")));
        // The automounter is not a disk either, and nearly every Mac has it.
        use std::os::unix::fs::MetadataExt;
        let dev = |path: &str| std::fs::metadata(path).map(|m| m.dev()).ok();
        let auto = "/System/Volumes/Data/home";
        if dev(auto) != dev("/System/Volumes/Data") {
            assert!(!is_local(Path::new(auto)));
        }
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
        if let Some(path) = std::env::var_os("COMETA_FLIGHTS") {
            let requested = PathBuf::from(path);
            let expected = if requested.is_dir() {
                requested
            } else {
                fallback_flights_dir()
            };
            assert_eq!(dir, expected, "se respeta la carpeta del perfil aislado");
            return;
        }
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
        let previous = flights_dir();
        let tmp = tempfile::tempdir().unwrap();
        let fake = tmp.path().join("cometa");
        set_flights_dir_override(Some(fake.clone()));
        assert_eq!(flights_dir(), fake);
        assert!(fake.exists(), "el override se crea si no existe");
        // Restaurar también la carpeta elegida por COMETA_FLIGHTS, si existe.
        set_flights_dir_override(None);
        assert_eq!(flights_dir(), previous);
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
        assert_eq!(creds.safe_repr(), "WifiCredentials([redacted])");
        std::fs::write(&p, serde_json::to_string(&creds).unwrap()).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o644)).unwrap();
            assert_eq!(load_credentials(Some(&p)), Some(creds.clone()));
            assert_eq!(
                std::fs::metadata(&p).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
        #[cfg(windows)]
        {
            assert_eq!(load_credentials(Some(&p)), Some(creds.clone()));
            assert!(std::fs::read(&p).unwrap().starts_with(PROTECTED));
            assert_eq!(load_credentials(Some(&p)), Some(creds));
        }
        let spaced = WifiCredentials {
            ssid: "DJI-NEO-TEST".into(),
            passphrase: " pass phrase ".into(),
            mac: String::new(),
        };
        save_credentials(&spaced, Some(&p)).unwrap();
        assert_eq!(load_credentials(Some(&p)), Some(spaced));
        std::fs::write(&p, r#"{"ssid": "", "passphrase": "x"}"#).unwrap();
        assert!(load_credentials(Some(&p)).is_none());
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn private_text_migrates_legacy_keys_and_roundtrips() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.key");
        std::fs::write(&path, "legacy-example").unwrap();
        assert_eq!(read_private(&path).as_deref(), Some("legacy-example"));
        #[cfg(windows)]
        assert!(std::fs::read(&path).unwrap().starts_with(PROTECTED));
        write_private(&path, "replacement").unwrap();
        assert_eq!(read_private(&path).as_deref(), Some("replacement"));
        #[cfg(windows)]
        assert!(std::fs::read(&path).unwrap().starts_with(PROTECTED));
    }

    #[test]
    fn exclusive_export_never_creates_a_missing_folder() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("unmounted").join("export.json");
        assert!(create_text_exclusive(&path, "report").is_err());
        assert!(!path.parent().unwrap().exists());
        // Ordinary app-owned settings must still support first-time setup.
        atomic_write_text(&path, "settings").unwrap();
        assert_eq!(std::fs::read_to_string(path).unwrap(), "settings");
    }

    #[test]
    fn concurrent_exports_leave_one_complete_file_and_no_temporary_files() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("review.json");
        let barrier = std::sync::Barrier::new(4);
        let winners = std::thread::scope(|scope| {
            let jobs: Vec<_> = (0..4)
                .map(|id| {
                    let text = id.to_string().repeat(32_768);
                    let path = &path;
                    let barrier = &barrier;
                    scope.spawn(move || {
                        barrier.wait();
                        create_text_exclusive(path, &text).ok().map(|()| text)
                    })
                })
                .collect();
            jobs.into_iter()
                .filter_map(|j| j.join().unwrap())
                .collect::<Vec<_>>()
        });
        assert_eq!(winners.len(), 1);
        assert_eq!(std::fs::read_to_string(path).unwrap(), winners[0]);
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn exclusive_export_cannot_overwrite_a_concurrent_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("review.json");
        create_text_exclusive(&path, "first").unwrap();
        assert!(create_text_exclusive(&path, "second").is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "first");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn identity_save_failure_is_reported() {
        let d = tmp_dir("ident-fail");
        let blocker = d.join("file");
        std::fs::write(&blocker, "x").unwrap();
        let (id, failure) = load_or_create_ble_identity_checked(Some(&blocker.join("id.json")));
        assert_eq!(id.len(), 32);
        assert!(failure.is_some(), "an unsaved identity must be reported");
        let ok = d.join("id.json");
        assert!(load_or_create_ble_identity_checked(Some(&ok)).1.is_none());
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
