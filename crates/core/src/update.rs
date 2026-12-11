//! Actualizaciones desde las releases de GitHub.
//!
//! Cada release publica `cometa.exe` y `cometa.exe.sha256` (los sube el CI al
//! etiquetar `vX.Y.Z`). Solo se sustituye el exe: las DLL de ffmpeg y ONNX
//! Runtime y el modelo se quedan en la carpeta instalada.
//! shortcut: si una versión cambia las DLL, hay que reinstalar a mano; entonces
//! publicar también un zip completo y descargarlo aquí.
//! shortcut: el .sha256 viene de la misma release: protege la descarga, no una
//! cuenta de GitHub comprometida; para eso, firmar el exe y verificar la firma aquí.

use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

pub const REPO: &str = "josete734/cometa";
pub const ASSET: &str = "cometa.exe";
/// Techo de descarga: el exe pesa ~17 MB; algo mucho mayor no es nuestro exe.
const MAX_BYTES: u64 = 150 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub version: String,
    pub exe_url: String,
    pub sha_url: String,
    /// Notas de la release (Markdown tal cual). Texto externo: solo se pinta como texto.
    pub notes: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum UpdateState {
    #[default]
    Idle,
    Checking,
    UpToDate,
    Available(Release),
    Installing(String),
    /// Exe nuevo en su sitio: falta reiniciar.
    Installed(String),
    Failed(String),
}

/// "v0.4.0" o "0.4.0" → (0, 4, 0). Sufijos tipo "-rc1" no se aceptan.
pub fn parse_version(s: &str) -> Option<(u64, u64, u64)> {
    let mut it = s.trim().trim_start_matches('v').split('.');
    let v = (
        it.next()?.parse().ok()?,
        it.next()?.parse().ok()?,
        it.next()?.parse().ok()?,
    );
    it.next().is_none().then_some(v)
}

pub fn is_newer(latest: &str, current: &str) -> bool {
    matches!((parse_version(latest), parse_version(current)), (Some(l), Some(c)) if l > c)
}

/// Las descargas solo pueden venir de las releases de este repo.
fn trusted(url: &str) -> bool {
    url.starts_with(&format!("https://github.com/{REPO}/releases/download/"))
}

/// Respuesta de `GET /repos/{REPO}/releases/latest` → Release.
pub fn parse_release(json: &serde_json::Value) -> Result<Release, String> {
    let tag = json["tag_name"].as_str().ok_or("release sin tag_name")?;
    if parse_version(tag).is_none() {
        return Err(format!("versión no válida: {tag}"));
    }
    let url_of = |name: &str| {
        json["assets"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|a| a["name"].as_str() == Some(name))
            .and_then(|a| a["browser_download_url"].as_str())
            .map(str::to_string)
    };
    let exe_url = url_of(ASSET).ok_or_else(|| format!("la release {tag} no trae {ASSET}"))?;
    let sha_url = url_of(&format!("{ASSET}.sha256"))
        .ok_or_else(|| format!("la release {tag} no trae {ASSET}.sha256"))?;
    if !trusted(&exe_url) || !trusted(&sha_url) {
        return Err("enlace de descarga fuera del repo de Cometa".into());
    }
    let notes: String = json["body"]
        .as_str()
        .unwrap_or("")
        .chars()
        .take(4000)
        .collect();
    Ok(Release {
        version: tag.trim_start_matches('v').to_string(),
        exe_url,
        sha_url,
        notes,
    })
}

/// "<64 hex>  cometa.exe" → hex en minúsculas.
pub fn parse_sha_line(text: &str) -> Option<String> {
    let hex = text.split_whitespace().next()?.to_ascii_lowercase();
    (hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit())).then_some(hex)
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn sibling(exe: &Path, suffix: &str) -> PathBuf {
    let name = exe.file_name().map(|n| n.to_string_lossy().into_owned());
    exe.with_file_name(format!("{}{suffix}", name.unwrap_or_else(|| ASSET.into())))
}

/// El antivirus abre el exe recién escrito unos instantes y Windows niega el
/// renombrado (error 32/5): se reintenta ~3 s antes de rendirse.
fn rename_retry(from: &Path, to: &Path) -> std::io::Result<()> {
    let mut last = std::fs::rename(from, to);
    for _ in 0..15 {
        if last.is_ok() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
        last = std::fs::rename(from, to);
    }
    last
}

/// Deja `bytes` como el exe. Windows deja renombrar un exe en marcha, no
/// sobrescribirlo: el actual pasa a `.old` y se borra en el siguiente arranque.
pub fn swap_in(exe: &Path, bytes: &[u8]) -> Result<(), String> {
    use std::io::Write;
    let new = sibling(exe, ".new");
    let old = sibling(exe, ".old");
    // sync_all: un apagón justo tras el cambio no debe dejar un exe vacío.
    let written = std::fs::File::create(&new).and_then(|mut f| {
        f.write_all(bytes)?;
        f.sync_all()
    });
    if let Err(e) = written {
        let _ = std::fs::remove_file(&new);
        return Err(format!("no pude escribir {}: {e}", new.display()));
    }
    let _ = std::fs::remove_file(&old);
    if let Err(e) = rename_retry(exe, &old) {
        let _ = std::fs::remove_file(&new);
        return Err(format!("no pude apartar el exe actual: {e}"));
    }
    if let Err(e) = rename_retry(&new, exe) {
        // Sin esto el acceso directo apuntaría a un exe que ya no existe.
        let back = match rename_retry(&old, exe) {
            Ok(()) => String::new(),
            Err(r) => format!(
                " (y al revertir: {r}; el original está en {})",
                old.display()
            ),
        };
        let _ = std::fs::remove_file(&new);
        return Err(format!("no pude colocar el exe nuevo: {e}{back}"));
    }
    Ok(())
}

/// Borra el `.old` que deja una actualización (al arrancar ya no está en uso).
pub fn cleanup_old(exe: &Path) {
    let _ = std::fs::remove_file(sibling(exe, ".old"));
}

fn client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .user_agent(concat!("cometa/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(std::time::Duration::from_secs(8))
        .timeout(std::time::Duration::from_secs(180))
        .build()
        .map_err(|e| format!("cliente HTTP: {e}"))
}

/// GitHub limita a 60 consultas por hora sin cuenta: ese 403 no es un fallo de Cometa.
fn http_error(code: u16) -> String {
    match code {
        403 | 429 => "GitHub limita las consultas: prueba de nuevo dentro de un rato".into(),
        404 => "GitHub no tiene esa versión publicada".into(),
        _ => format!("GitHub respondió {code}"),
    }
}

async fn get_bytes(c: &reqwest::Client, url: &str) -> Result<Vec<u8>, String> {
    let resp = c.get(url).send().await.map_err(|e| {
        if e.is_connect() || e.is_timeout() {
            "sin conexión con GitHub".to_string()
        } else {
            format!("GitHub no respondió: {e}")
        }
    })?;
    if !resp.status().is_success() {
        return Err(http_error(resp.status().as_u16()));
    }
    if resp.content_length().is_some_and(|n| n > MAX_BYTES) {
        return Err("la descarga es demasiado grande".into());
    }
    let bytes = resp
        .bytes()
        .await
        .map_err(|e| format!("descarga cortada: {e}"))?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err("la descarga es demasiado grande".into());
    }
    Ok(bytes.to_vec())
}

pub async fn latest() -> Result<Release, String> {
    let c = client()?;
    let body = get_bytes(
        &c,
        &format!("https://api.github.com/repos/{REPO}/releases/latest"),
    )
    .await?;
    let json: serde_json::Value =
        serde_json::from_slice(&body).map_err(|e| format!("respuesta no válida: {e}"))?;
    parse_release(&json)
}

pub async fn install(rel: &Release, exe: &Path) -> Result<(), String> {
    let c = client()?;
    let sha_text = get_bytes(&c, &rel.sha_url).await?;
    let want = parse_sha_line(&String::from_utf8_lossy(&sha_text))
        .ok_or("el fichero .sha256 no es válido")?;
    let bytes = get_bytes(&c, &rel.exe_url).await?;
    let got = sha256_hex(&bytes);
    if got != want {
        return Err(format!(
            "el exe descargado no coincide con su sha256 ({}… ≠ {}…)",
            &got[..12],
            &want[..12]
        ));
    }
    swap_in(exe, &bytes)
}

/// Estado compartido con la UI; el trabajo de red va en un hilo propio.
#[derive(Clone, Default)]
pub struct Updater {
    state: Arc<Mutex<UpdateState>>,
}

impl Updater {
    pub fn state(&self) -> UpdateState {
        self.state.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn set(&self, s: UpdateState) {
        *self.state.lock().unwrap_or_else(|e| e.into_inner()) = s;
    }

    /// Ocupado, o ya instalado: el exe en marcha sigue siendo el viejo, así que
    /// otra búsqueda ofrecería la misma versión y una segunda instalación fallaría.
    fn busy(&self) -> bool {
        matches!(
            self.state(),
            UpdateState::Checking | UpdateState::Installing(_) | UpdateState::Installed(_)
        )
    }

    fn spawn(&self, name: &str, job: impl FnOnce(&Updater) + Send + 'static) {
        let me = self.clone();
        let fail = self.clone();
        if std::thread::Builder::new()
            .name(name.into())
            .spawn(move || job(&me))
            .is_err()
        {
            fail.set(UpdateState::Failed("no pude arrancar el hilo".into()));
        }
    }

    pub fn check(&self) {
        if self.busy() {
            return;
        }
        self.set(UpdateState::Checking);
        self.spawn("cometa-update-check", |me| {
            let res = runtime().and_then(|rt| rt.block_on(latest()));
            // Para probar el flujo entero con la release vigente (COMETA_FAKE_VERSION=0.0.0).
            let current = std::env::var("COMETA_FAKE_VERSION")
                .unwrap_or_else(|_| env!("CARGO_PKG_VERSION").to_string());
            me.set(match res {
                Ok(r) if is_newer(&r.version, &current) => UpdateState::Available(r),
                Ok(_) => UpdateState::UpToDate,
                Err(e) => UpdateState::Failed(e),
            });
        });
    }

    pub fn install(&self, rel: Release) {
        if self.busy() {
            return;
        }
        let exe = match std::env::current_exe() {
            Ok(p) => p,
            Err(e) => return self.set(UpdateState::Failed(format!("ruta del exe: {e}"))),
        };
        self.set(UpdateState::Installing(rel.version.clone()));
        self.spawn("cometa-update-install", move |me| {
            let res = runtime().and_then(|rt| rt.block_on(install(&rel, &exe)));
            me.set(match res {
                Ok(()) => UpdateState::Installed(rel.version),
                Err(e) => UpdateState::Failed(e),
            });
        });
    }
}

fn runtime() -> Result<tokio::runtime::Runtime, String> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| format!("runtime: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rate_limit_is_explained() {
        assert!(http_error(403).contains("limita"));
        assert!(http_error(500).contains("500"));
    }

    #[test]
    fn versions_compare_numerically() {
        assert_eq!(parse_version("v0.4.0"), Some((0, 4, 0)));
        assert_eq!(parse_version("0.10.2"), Some((0, 10, 2)));
        assert_eq!(parse_version("v1.0"), None);
        assert_eq!(parse_version("1.0.0-rc1"), None);
        assert_eq!(parse_version("1.0.0.1"), None);
        assert!(is_newer("0.10.0", "0.9.9"));
        assert!(!is_newer("0.4.0", "0.4.0"));
        assert!(!is_newer("0.3.9", "0.4.0"));
        assert!(!is_newer("basura", "0.1.0"));
    }

    fn release_json(exe_url: &str) -> serde_json::Value {
        serde_json::json!({
            "tag_name": "v0.5.0",
            "assets": [
                {"name": "cometa.exe", "browser_download_url": exe_url},
                {"name": "cometa.exe.sha256",
                 "browser_download_url": "https://github.com/josete734/cometa/releases/download/v0.5.0/cometa.exe.sha256"},
            ]
        })
    }

    #[test]
    fn release_parses_and_rejects_foreign_urls() {
        let ok = "https://github.com/josete734/cometa/releases/download/v0.5.0/cometa.exe";
        let r = parse_release(&release_json(ok)).unwrap();
        assert_eq!(r.version, "0.5.0");
        assert_eq!(r.exe_url, ok);
        for bad in [
            "https://evil.example/cometa.exe",
            "http://github.com/josete734/cometa/releases/download/v0.5.0/cometa.exe",
            "https://github.com/otro/cometa/releases/download/v0.5.0/cometa.exe",
        ] {
            assert!(parse_release(&release_json(bad)).is_err(), "{bad}");
        }
        assert_eq!(r.notes, "", "sin body, notas vacías");
        let mut with_body = release_json(ok);
        with_body["body"] = "### Añadido\n- Acerca de".repeat(1000).into();
        let r = parse_release(&with_body).unwrap();
        assert!(r.notes.starts_with("### Añadido"));
        assert_eq!(r.notes.chars().count(), 4000, "las notas se recortan");
        let mut no_sha = release_json(ok);
        no_sha["assets"].as_array_mut().unwrap().pop();
        assert!(parse_release(&no_sha).is_err());
    }

    #[test]
    fn sha_line_and_digest() {
        let hex = sha256_hex(b"abc");
        assert_eq!(
            hex,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            parse_sha_line(&format!("{}  cometa.exe\n", hex.to_uppercase())),
            Some(hex)
        );
        assert_eq!(parse_sha_line("abc  cometa.exe"), None);
        assert_eq!(parse_sha_line(""), None);
    }

    #[test]
    fn swap_replaces_exe_and_keeps_old_until_cleanup() {
        let dir = std::env::temp_dir().join(format!("cometa-swap-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("cometa.exe");
        std::fs::write(&exe, b"viejo").unwrap();
        swap_in(&exe, b"nuevo").unwrap();
        assert_eq!(std::fs::read(&exe).unwrap(), b"nuevo");
        assert_eq!(std::fs::read(dir.join("cometa.exe.old")).unwrap(), b"viejo");
        assert!(!dir.join("cometa.exe.new").exists());
        swap_in(&exe, b"otra").unwrap();
        assert_eq!(std::fs::read(dir.join("cometa.exe.old")).unwrap(), b"nuevo");
        cleanup_old(&exe);
        assert!(!dir.join("cometa.exe.old").exists());
        // Sin exe que apartar, falla sin dejar el .new suelto.
        let missing = dir.join("no-existe.exe");
        assert!(swap_in(&missing, b"x").is_err());
        assert!(!dir.join("no-existe.exe.new").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
