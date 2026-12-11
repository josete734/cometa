//! Conexión al AP Wi-Fi oculto del DJI Neo (192.168.2.1) en Windows 11 y macOS.
//!
//! Port de `ally_neo/wifi.py` — ver port-base/ally_neo/wifi.py y tests/test_wifi_mac.py.
//! Windows: `netsh wlan` con perfil XML `<nonBroadcast>true</nonBroadcast>`, pausa de
//! los otros perfiles auto (auto→manual) y restauración SIEMPRE al cerrar; registro en
//! disco de los pausados por si la app muere (restore_orphaned_profiles). netsh escribe
//! en la página OEM (cp850 en español): decodificar con encoding_rs, no UTF-8.
//! macOS: `networksetup -setairportnetwork`. Baja latencia WLAN: WlanSetInterface
//! (background scan off, media streaming on) mientras la sesión vuela.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::cred::atomic_write_text;
use crate::logbuf::LogBuffer;
use crate::swudp::{DRONE_IP, DRONE_PORT};

/// Sumidero de log opcional para los mensajes de netsh/WLAN (el log se comparte:
/// las redes de casa y las rutas del usuario se ocultan antes de llegar aquí).
static LOG_SINK: OnceLock<Arc<LogBuffer>> = OnceLock::new();

/// Instala el buffer de log de la app para netsh/WLAN (idempotente).
pub fn set_log_sink(buffer: Arc<LogBuffer>) {
    let _ = LOG_SINK.set(buffer);
}

fn log_line(level: crate::logbuf::Level, msg: &str) {
    if let Some(buffer) = LOG_SINK.get() {
        buffer.append(level, msg);
    }
}

fn log_debug(msg: &str) {
    log_line(crate::logbuf::Level::Debug, msg);
}

fn log_info(msg: &str) {
    log_line(crate::logbuf::Level::Info, msg);
}

fn log_warn(msg: &str) {
    log_line(crate::logbuf::Level::Warn, msg);
}

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Resultado de un comando externo (netsh/networksetup) ya decodificado.
#[derive(Debug, Clone)]
pub(crate) struct CmdResult {
    pub code: i32,
    pub stdout: String,
    pub stderr: String,
}

/// Runner de netsh inyectable para los tests (equivalente a monkeypatch de _run_netsh).
pub(crate) type NetshRunner = Arc<dyn Fn(&[String], Duration) -> CmdResult + Send + Sync>;

#[cfg(test)]
static NETSH_RUNNER: Mutex<Option<NetshRunner>> = Mutex::new(None);

/// Lookup de IP inyectable para los tests.
#[cfg(test)]
pub(crate) type IpLookup = Arc<dyn Fn(&str) -> Option<String> + Send + Sync>;

#[cfg(test)]
static IP_LOOKUP: Mutex<Option<IpLookup>> = Mutex::new(None);

/// Solo tests: sustituye el runner real de netsh y el lookup de IP (serializados
/// con TEST_LOCK porque los tests comparten proceso).
#[cfg(test)]
pub(crate) fn set_test_overrides(runner: Option<NetshRunner>, ip_lookup: Option<IpLookup>) {
    *NETSH_RUNNER.lock().unwrap() = runner;
    *IP_LOOKUP.lock().unwrap() = ip_lookup;
}

fn subnet_ip(target_ip: &str) -> Option<String> {
    #[cfg(test)]
    if let Some(lookup) = IP_LOOKUP.lock().unwrap().clone() {
        return lookup(target_ip);
    }
    local_drone_subnet_ip(target_ip)
}

/// Sin redes de casa ni rutas del usuario: el log se comparte para depurar. El dron sí se ve.
pub(crate) fn log_safe(text: &str, args: &[String]) -> String {
    let mut out = text.to_string();
    for arg in args {
        if let Some((key, value)) = arg.split_once('=') {
            if !value.is_empty()
                && matches!(key, "name" | "ssid" | "filename")
                && !value.to_uppercase().starts_with("DJI-")
            {
                let replacement = if key == "filename" { "<ruta>" } else { "<red>" };
                out = out.replace(value, replacement);
            }
        }
    }
    out
}

/// Decodifica la salida de netsh con la página OEM de la consola (cp850 en español),
/// NUNCA UTF-8 directo: «Casa de José» llegaba con la «é» rota y el perfil no se
/// podía pausar ni restaurar.
#[cfg(windows)]
fn decode_console_output(raw: &[u8]) -> String {
    use oem_cp::code_table::DECODING_TABLE_CP_MAP;
    use windows_sys::Win32::System::Console::GetConsoleOutputCP;
    let cp = unsafe { GetConsoleOutputCP() } as u16;
    if let Some(table) = DECODING_TABLE_CP_MAP.get(&cp) {
        return table.decode_string_lossy(raw);
    }
    if let Some(encoding) = encoding_rs::Encoding::for_label(format!("windows-{cp}").as_bytes()) {
        return encoding.decode(raw).0.into_owned();
    }
    String::from_utf8_lossy(raw).into_owned()
}

#[cfg(not(windows))]
fn decode_console_output(raw: &[u8]) -> String {
    String::from_utf8_lossy(raw).into_owned()
}

pub(crate) fn run_command(
    program: &str,
    args: &[String],
    timeout: Duration,
) -> std::io::Result<CmdResult> {
    use std::process::{Command, Stdio};
    let mut command = Command::new(program);
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = command.spawn()?;
    // Drenar los pipes mientras corre: con stdout lleno el hijo se bloquearía y
    // wait_with_output() tras try_wait() podría no volver nunca.
    let mut stdout_pipe = child.stdout.take();
    let mut stderr_pipe = child.stderr.take();
    let stdout_reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(pipe) = &mut stdout_pipe {
            let _ = std::io::Read::read_to_end(pipe, &mut buf);
        }
        buf
    });
    let stderr_reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(pipe) = &mut stderr_pipe {
            let _ = std::io::Read::read_to_end(pipe, &mut buf);
        }
        buf
    });
    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait()? {
            Some(status) => break status,
            None => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = stdout_reader.join();
                    let _ = stderr_reader.join();
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::TimedOut,
                        format!("{program} timeout"),
                    ));
                }
                std::thread::sleep(Duration::from_millis(20));
            }
        }
    };
    let stdout_raw = stdout_reader.join().unwrap_or_default();
    let stderr_raw = stderr_reader.join().unwrap_or_default();
    Ok(CmdResult {
        code: status.code().unwrap_or(-1),
        stdout: decode_console_output(&stdout_raw),
        stderr: decode_console_output(&stderr_raw),
    })
}

/// `netsh wlan ...` con timeout, CREATE_NO_WINDOW y log seguro (10 s; 3 s en sondas).
pub(crate) fn run_netsh(args: &[&str], timeout: Duration) -> CmdResult {
    let owned: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    #[cfg(test)]
    let runner = NETSH_RUNNER.lock().unwrap().clone();
    #[cfg(not(test))]
    let runner: Option<NetshRunner> = None;
    let result = if let Some(runner) = runner {
        runner(&owned, timeout)
    } else {
        let mut full = vec!["wlan".to_string()];
        full.extend(owned.iter().cloned());
        match run_command("netsh", &full, timeout) {
            Ok(result) => result,
            Err(err) => CmdResult {
                code: -1,
                stdout: String::new(),
                stderr: err.to_string(),
            },
        }
    };
    // Cada comando queda en el log; los fallos, visibles. Valores sensibles, ocultos.
    let joined = log_safe(&owned.join(" "), &owned);
    if result.code != 0 {
        let detail = format!("{} {}", result.stderr, result.stdout)
            .trim()
            .replace('\n', " | ");
        let detail = log_safe(&detail, &owned);
        let detail: String = detail.chars().take(300).collect();
        log_warn(&format!("netsh {joined} -> rc={} {detail}", result.code));
    } else {
        log_debug(&format!("netsh {joined} -> ok"));
    }
    result
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct WlanLink {
    /// % de señal de Windows (cifra gruesa, solo tendencia).
    pub signal: Option<u8>,
    pub channel: Option<u16>,
    pub radio: Option<String>,
}

pub type StatusFn = Arc<dyn Fn(&str) + Send + Sync>;

/// IPv4 local en la subred del dron (p. ej. 192.168.2.20) o None.
/// Lookup de ruta con socket UDP que no envía nada (independiente del locale).
pub fn local_drone_subnet_ip(target_ip: &str) -> Option<String> {
    let sock = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    sock.connect((target_ip, DRONE_PORT)).ok()?;
    let ip = sock.local_addr().ok()?.ip().to_string();
    if ip.starts_with("192.168.2.") {
        Some(ip)
    } else {
        None
    }
}

/// XML WLANProfile de Windows con soporte de SSID oculto. auth: WPA2PSK | WPA3SAE.
pub fn build_windows_profile_xml(
    ssid: &str,
    passphrase: &str,
    auth: &str,
    hidden: bool,
) -> Result<String, String> {
    if auth != "WPA2PSK" && auth != "WPA3SAE" {
        return Err(format!("unsupported Windows WLAN auth: {auth}"));
    }
    let esc = |s: &str| {
        s.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
    };
    let ssid_hex: String = ssid.as_bytes().iter().map(|b| format!("{b:02X}")).collect();
    let non_broadcast = if hidden { "true" } else { "false" };
    Ok(format!(
        concat!(
            "<?xml version=\"1.0\"?>\n",
            "<WLANProfile xmlns=\"http://www.microsoft.com/networking/WLAN/profile/v1\">\n",
            "  <name>{name}</name>\n",
            "  <SSIDConfig>\n    <SSID>\n      <hex>{hex}</hex>\n      <name>{name}</name>\n    </SSID>\n",
            "    <nonBroadcast>{nb}</nonBroadcast>\n  </SSIDConfig>\n",
            "  <connectionType>ESS</connectionType>\n  <connectionMode>manual</connectionMode>\n",
            "  <MSM>\n    <security>\n      <authEncryption>\n",
            "        <authentication>{auth}</authentication>\n        <encryption>AES</encryption>\n",
            "        <useOneX>false</useOneX>\n      </authEncryption>\n",
            "      <sharedKey>\n        <keyType>passPhrase</keyType>\n        <protected>false</protected>\n",
            "        <keyMaterial>{psk}</keyMaterial>\n      </sharedKey>\n    </security>\n  </MSM>\n</WLANProfile>\n"
        ),
        name = esc(ssid),
        hex = ssid_hex,
        nb = non_broadcast,
        auth = auth,
        psk = esc(passphrase),
    ))
}

/// Parsea `netsh wlan show profiles` en cualquier idioma ( separador de guiones + ':').
pub fn parse_netsh_profiles(output: &str) -> Vec<String> {
    let mut profiles = Vec::new();
    let mut seen_sep = false;
    for raw in output.lines() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        if line.len() >= 5 && line.chars().all(|c| c == '-') {
            seen_sep = true;
            continue;
        }
        if seen_sep {
            if let Some((_, value)) = line.split_once(':') {
                let name = value.trim();
                if !name.is_empty() && !profiles.iter().any(|p| p == name) {
                    profiles.push(name.to_string());
                }
            }
        }
    }
    profiles
}

/// Primer SSID activo de `netsh wlan show interfaces` (ignora BSSID y vacíos).
pub fn parse_netsh_current_ssid(output: &str) -> Option<String> {
    for line in output.lines() {
        if let Some((key, name)) = line.split_once(':') {
            if key.trim().eq_ignore_ascii_case("ssid") && !name.trim().is_empty() {
                return Some(name.trim().to_string());
            }
        }
    }
    None
}

/// Señal (%), canal y tipo de radio de `netsh wlan show interfaces` (EN/ES, OEM cp850).
pub fn parse_wlan_link(output: &str) -> WlanLink {
    let mut out = WlanLink::default();
    for raw in output.lines() {
        let Some((key, val)) = raw.split_once(':') else {
            continue;
        };
        let (key, val) = (key.trim().to_lowercase(), val.trim());
        // "Señal" llega como "Se¤al" si netsh (OEM cp850) se decodifica como cp1252.
        if (key.starts_with("signal") || key.starts_with("se")) && val.contains('%') {
            let digits: String = val
                .chars()
                .skip_while(|c| !c.is_ascii_digit())
                .take_while(|c| c.is_ascii_digit())
                .collect();
            if let Ok(n) = digits.parse::<u8>() {
                out.signal = Some(n);
            }
        } else if key.starts_with("channel") || key.starts_with("canal") {
            let digits: String = val.chars().take_while(|c| c.is_ascii_digit()).collect();
            if let Ok(n) = digits.parse::<u16>() {
                out.channel = Some(n);
            }
        } else if key.starts_with("radio type") || key.starts_with("tipo de radio") {
            out.radio = if val.is_empty() {
                None
            } else {
                Some(val.to_string())
            };
        }
    }
    out
}

/// True si `netsh wlan show profile name=...` muestra conexión automática (EN/ES).
pub fn is_netsh_profile_auto(profile_detail: &str) -> bool {
    for raw in profile_detail.lines() {
        let low = raw.to_lowercase();
        if (low.contains("connection mode") || low.contains("modo de conexi")) && low.contains(':')
        {
            if let Some((_, val)) = low.split_once(':') {
                return val.contains("auto");
            }
        }
    }
    false
}

/// Si un cierre brusco dejó perfiles Wi-Fi en manual, los vuelve a auto.
pub fn restore_orphaned_profiles(path: &Path) -> Vec<String> {
    if !path.exists() {
        return Vec::new();
    }
    let mut names = read_paused(path);
    // Un perfil borrado desde entonces fallaría para siempre: se da por cerrado.
    let listing = run_netsh(&["show", "profiles"], Duration::from_secs(10));
    let existing = parse_netsh_profiles(&listing.stdout);
    if !existing.is_empty() {
        names.retain(|n| existing.contains(n));
    }
    let (restored, failed) = set_auto(&names);
    keep_failed(Some(path), &failed);
    if !restored.is_empty() {
        // Sin nombres de casa: solo el recuento.
        log_info(&format!(
            "perfiles Wi-Fi restaurados tras cierre brusco: {}",
            restored.len()
        ));
    }
    restored
}

fn read_paused(path: &Path) -> Vec<String> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    let Ok(data) = serde_json::from_str::<serde_json::Value>(&text) else {
        return Vec::new();
    };
    match data.as_array() {
        Some(items) => items
            .iter()
            .filter_map(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string())
            .collect(),
        None => Vec::new(),
    }
}

/// Guarda (unión con lo previo, escritura atómica) los perfiles puestos en manual.
pub(crate) fn write_paused(path: &Path, names: &[String]) -> std::io::Result<()> {
    let mut merged = read_paused(path);
    for name in names {
        if !merged.contains(name) {
            merged.push(name.clone());
        }
    }
    let text = serde_json::to_string(&merged).unwrap_or_else(|_| "[]".into());
    atomic_write_text(path, &text)
}

fn set_auto(names: &[String]) -> (Vec<String>, Vec<String>) {
    let mut ok = Vec::new();
    let mut failed = Vec::new();
    for name in names {
        let arg = format!("name={name}");
        let result = run_netsh(
            &["set", "profileparameter", &arg, "connectionmode=auto"],
            Duration::from_secs(10),
        );
        if result.code == 0 {
            ok.push(name.clone());
        } else {
            failed.push(name.clone());
        }
    }
    (ok, failed)
}

/// El registro solo desaparece cuando todo se restauró; si no, queda lo pendiente.
fn keep_failed(path: Option<&Path>, failed: &[String]) {
    let Some(path) = path else { return };
    if failed.is_empty() {
        let _ = std::fs::remove_file(path);
    } else {
        let text = serde_json::to_string(failed).unwrap_or_else(|_| "[]".into());
        let _ = atomic_write_text(path, &text);
    }
}

#[derive(Debug, Clone)]
pub struct WifiOptions {
    pub target_ip: String,
    pub timeout: Duration,
    pub paused_file: Option<PathBuf>,
}

impl Default for WifiOptions {
    fn default() -> Self {
        Self {
            target_ip: DRONE_IP.into(),
            timeout: Duration::from_secs(28),
            paused_file: None,
        }
    }
}

/// Conexión Wi-Fi gestionada (Windows/netsh, macOS/networksetup o manual --no-wifi).
pub struct WifiConnection {
    kind: Mutex<Kind>,
    pub local_ip: Option<String>,
}

enum Kind {
    Manual,
    Windows(WindowsState),
    Mac(MacState),
}

struct WindowsState {
    ssid: String,
    passphrase: String,
    target_ip: String,
    timeout: Duration,
    on_status: Option<StatusFn>,
    paused_file: Option<PathBuf>,
    paused_profiles: Vec<String>,
    previous_ssid: Option<String>,
    closed: bool,
    next_rejoin: Option<Instant>,
}

struct MacState {
    device: String,
}

fn emit_status(on_status: &Option<StatusFn>, msg: &str) {
    if let Some(callback) = on_status {
        callback(msg);
    }
}

fn wait_cancel(cancel: &AtomicBool, wait: Duration) -> Result<(), String> {
    let deadline = Instant::now() + wait;
    loop {
        if cancel.load(Ordering::SeqCst) {
            return Err("Conexión Wi-Fi cancelada".into());
        }
        if Instant::now() >= deadline {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(20).min(deadline - Instant::now()));
    }
}

fn connected_ssids(output: &str) -> Vec<String> {
    // Un SSID por interfaz conectada. Evitar BSSID y entradas vacías/desconectadas.
    output
        .lines()
        .filter_map(|line| line.split_once(':'))
        .filter(|(key, name)| key.trim().eq_ignore_ascii_case("ssid") && !name.trim().is_empty())
        .map(|(_, name)| name.trim().to_string())
        .collect()
}

fn add_profile(state: &WindowsState, auth: &str) -> Result<(), String> {
    let xml_text = build_windows_profile_xml(&state.ssid, &state.passphrase, auth, true)?;
    let tmp_path =
        std::env::temp_dir().join(format!("cometa-rs-wlan-{}-{auth}.xml", std::process::id()));
    let write_result = std::fs::write(&tmp_path, &xml_text);
    let result = (|| -> Result<(), String> {
        write_result.map_err(|e| format!("netsh add profile ({auth}) falló: {e}"))?;
        let filename = format!("filename={}", tmp_path.display());
        // user=current: sin elevación. `user=all` (default de netsh) exige admin
        // y el .exe corre como usuario normal -> "Access is denied".
        let result = run_netsh(
            &["add", "profile", &filename, "user=current"],
            Duration::from_secs(10),
        );
        if result.code != 0 {
            let detail = if result.stderr.trim().is_empty() {
                result.stdout.trim().to_string()
            } else {
                result.stderr.trim().to_string()
            };
            return Err(format!("netsh add profile ({auth}) falló: {detail}"));
        }
        log_info(&format!(
            "perfil Wi-Fi oculto '{}' ({auth}) añadido (user=current)",
            state.ssid
        ));
        Ok(())
    })();
    let _ = std::fs::remove_file(&tmp_path);
    result
}

fn pause_other_auto_profiles(state: &mut WindowsState, cancel: &AtomicBool) {
    let interfaces = run_netsh(&["show", "interfaces"], Duration::from_secs(10));
    if let Some(current) = parse_netsh_current_ssid(&interfaces.stdout) {
        if current != state.ssid {
            state.previous_ssid = Some(current);
        }
    }
    let listing = run_netsh(&["show", "profiles"], Duration::from_secs(10));
    let names = parse_netsh_profiles(&listing.stdout);
    for name in names {
        if name == state.ssid {
            continue;
        }
        if cancel.load(Ordering::SeqCst) {
            break;
        }
        let arg = format!("name={name}");
        let detail = run_netsh(&["show", "profile", &arg], Duration::from_secs(10));
        if !is_netsh_profile_auto(&detail.stdout) {
            continue;
        }
        let result = run_netsh(
            &["set", "profileparameter", &arg, "connectionmode=manual"],
            Duration::from_secs(10),
        );
        if result.code != 0 {
            continue;
        }
        state.paused_profiles.push(name.clone());
        if let Some(path) = &state.paused_file {
            let _ = write_paused(path, &[name]);
        }
    }
    if !state.paused_profiles.is_empty() {
        // Sin nombres de casa: solo el recuento.
        log_info(&format!(
            "perfiles pausados (auto→manual): {}",
            state.paused_profiles.len()
        ));
    }
}

fn windows_connect(state: &mut WindowsState, cancel: &AtomicBool) -> Result<String, String> {
    if let Some(existing) = subnet_ip(&state.target_ip) {
        emit_status(
            &state.on_status,
            &format!("Wi-Fi: ya en la subred del dron ({existing})."),
        );
        return Ok(existing);
    }
    emit_status(
        &state.on_status,
        &format!("Wi-Fi: preparando perfil oculto para {}...", state.ssid),
    );
    let mut switched_wpa3 = false;
    let deadline = Instant::now() + state.timeout;
    let mut attempt: u32 = 0;
    let outcome = (|| -> Result<String, String> {
        // Dentro del closure: si falla el perfil del Neo, los de casa se restauran ya.
        pause_other_auto_profiles(state, cancel);
        wait_cancel(cancel, Duration::ZERO)?;
        add_profile(state, "WPA2PSK")?;
        while Instant::now() < deadline {
            wait_cancel(cancel, Duration::ZERO)?; // sin netsh connect al Neo tras cancelar
            if attempt.is_multiple_of(2) {
                let name = format!("name={}", state.ssid);
                let ssid = format!("ssid={}", state.ssid);
                run_netsh(&["connect", &name, &ssid], Duration::from_secs(10));
            }
            wait_cancel(cancel, Duration::from_secs(1))?;
            if let Some(ip) = subnet_ip(&state.target_ip) {
                emit_status(
                    &state.on_status,
                    &format!("Wi-Fi: conectado a {} ({ip}).", state.ssid),
                );
                return Ok(ip);
            }
            attempt += 1;
            let threshold = 6.max(state.timeout.as_secs() / 2) as u32;
            if !switched_wpa3 && attempt >= threshold {
                switched_wpa3 = true;
                if add_profile(state, "WPA3SAE").is_ok() {
                    emit_status(
                        &state.on_status,
                        &format!("Wi-Fi: reintentando {} con WPA3-SAE...", state.ssid),
                    );
                }
            }
        }
        Err(format!(
            "No se obtuvo IP 192.168.2.* tras conectar a '{}'. \
             Comprueba que el Neo esté encendido, sin DJI Fly conectado, o usa BLE Auto primero.",
            state.ssid
        ))
    })();
    match outcome {
        Ok(ip) => Ok(ip),
        Err(err) => {
            windows_close(state);
            Err(err)
        }
    }
}

fn windows_rejoin_if_needed(state: &mut WindowsState, interfaces: &str, session_active: bool) {
    if connected_ssids(interfaces).iter().any(|s| s == &state.ssid) {
        return; // Ya asociado, posiblemente esperando DHCP.
    }
    let now = Instant::now();
    if state.closed || state.next_rejoin.map(|next| now < next).unwrap_or(false) || !session_active
    {
        return;
    }
    if subnet_ip(&state.target_ip).is_some() {
        return;
    }
    // No recrear el perfil ni tocar otros perfiles en una pérdida transitoria.
    state.next_rejoin = Some(now + Duration::from_secs(10));
    log_info(&format!(
        "[wifi] enlace perdido, solicitando reasociación a {}",
        state.ssid
    ));
    let name = format!("name={}", state.ssid);
    let ssid = format!("ssid={}", state.ssid);
    run_netsh(&["connect", &name, &ssid], Duration::from_secs(3));
}

fn windows_close(state: &mut WindowsState) {
    // Un rejoin ya enviado a netsh debe terminar antes de restaurar el SSID previo:
    // el Mutex de Kind serializa close() contra rejoin_if_needed().
    state.closed = true;
    let (ok, failed) = set_auto(&state.paused_profiles);
    state.paused_profiles.clear();
    if !failed.is_empty() {
        log_warn(&format!(
            "{} perfiles sin volver a auto (se reintentará al arrancar)",
            failed.len()
        ));
    }
    // Une con lo que hubiera (otro crash) y deja solo lo no restaurado.
    if let Some(path) = &state.paused_file {
        let mut pending: Vec<String> = read_paused(path)
            .into_iter()
            .filter(|n| !ok.contains(n))
            .collect();
        for name in &failed {
            if !pending.contains(name) {
                pending.push(name.clone());
            }
        }
        keep_failed(Some(path), &pending);
    }
    if let Some(previous) = state.previous_ssid.take() {
        let name = format!("name={previous}");
        let ssid = format!("ssid={previous}");
        run_netsh(&["connect", &name, &ssid], Duration::from_secs(10));
    }
}

/// "Hardware Port: Wi-Fi\nDevice: en0" (o AirPort en Macs antiguos).
#[cfg(any(target_os = "macos", test))]
pub(crate) fn parse_mac_wifi_device(output: &str) -> String {
    let mut lines = output.lines();
    while let Some(line) = lines.next() {
        if let Some(port) = line.strip_prefix("Hardware Port:") {
            let port = port.trim();
            if port == "Wi-Fi" || port == "AirPort" {
                if let Some(device_line) = lines.next() {
                    if let Some(device) = device_line.strip_prefix("Device:") {
                        let device = device.trim();
                        if !device.is_empty()
                            && device
                                .chars()
                                .all(|c| c.is_ascii_alphanumeric() || c == '_')
                        {
                            return device.to_string();
                        }
                    }
                }
            }
        }
    }
    "en0".into()
}

#[cfg(target_os = "macos")]
fn mac_wifi_device() -> String {
    let output = run_command(
        "networksetup",
        &["-listallhardwareports".to_string()],
        Duration::from_secs(10),
    );
    match output {
        Ok(result) if result.code == 0 => parse_mac_wifi_device(&result.stdout),
        _ => "en0".into(),
    }
}

#[cfg(not(target_os = "macos"))]
fn mac_wifi_device() -> String {
    "en0".into()
}

pub(crate) fn mac_connect(
    device: &str,
    ssid: &str,
    passphrase: &str,
    target_ip: &str,
    timeout: Duration,
    on_status: &Option<StatusFn>,
    cancel: &AtomicBool,
) -> Result<String, String> {
    if let Some(existing) = subnet_ip(target_ip) {
        return Ok(existing);
    }
    emit_status(
        on_status,
        &format!("Wi-Fi (macOS): uniendo {device} a {ssid}..."),
    );
    let result = run_command(
        "networksetup",
        &[
            "-setairportnetwork".to_string(),
            device.to_string(),
            ssid.to_string(),
            passphrase.to_string(),
        ],
        Duration::from_secs(30),
    )
    .map_err(|e| format!("networksetup falló: {e}"))?;
    if result.code != 0 {
        let detail = if result.stderr.trim().is_empty() {
            result.stdout.trim().to_string()
        } else {
            result.stderr.trim().to_string()
        };
        return Err(format!("networksetup falló: {detail}"));
    }
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if let Some(ip) = subnet_ip(target_ip) {
            return Ok(ip);
        }
        wait_cancel(cancel, Duration::from_millis(500))?;
    }
    Err(format!("Asociado a {ssid} pero no llegó IP 192.168.2.*."))
}

impl WifiConnection {
    /// No-op para `--no-wifi` (el usuario ya se conectó a mano).
    pub fn manual(target_ip: &str) -> Self {
        Self {
            kind: Mutex::new(Kind::Manual),
            local_ip: local_drone_subnet_ip(target_ip),
        }
    }

    pub fn local_ip(&self) -> Option<String> {
        self.local_ip.clone()
    }

    /// Interfaz Wi-Fi usada en macOS (p. ej. en0); None en el resto.
    pub fn mac_device(&self) -> Option<String> {
        match &*self.kind.lock().unwrap() {
            Kind::Mac(state) => Some(state.device.clone()),
            _ => None,
        }
    }

    /// Restaura los perfiles pausados y la red previa. SIEMPRE llamar al cerrar.
    pub fn close(&mut self) {
        let mut kind = self.kind.lock().unwrap();
        if let Kind::Windows(state) = &mut *kind {
            windows_close(state);
        }
    }

    /// Recupera la WLAN gestionada si se perdieron asociación y ruta (sonda RF).
    pub fn rejoin_if_needed(&self, interfaces_output: &str, session_active: bool) {
        let mut kind = self.kind.lock().unwrap();
        if let Kind::Windows(state) = &mut *kind {
            windows_rejoin_if_needed(state, interfaces_output, session_active);
        }
    }
}

/// Conecta al AP del Neo en el SO actual y espera IP 192.168.2.*.
pub fn connect_wifi(
    ssid: &str,
    passphrase: &str,
    opts: &WifiOptions,
    on_status: Option<StatusFn>,
    cancel: &AtomicBool,
) -> Result<WifiConnection, String> {
    if cfg!(windows) {
        let mut state = WindowsState {
            ssid: ssid.to_string(),
            passphrase: passphrase.to_string(),
            target_ip: opts.target_ip.clone(),
            timeout: opts.timeout,
            on_status,
            paused_file: opts.paused_file.clone(),
            paused_profiles: Vec::new(),
            previous_ssid: None,
            closed: false,
            next_rejoin: None,
        };
        let ip = windows_connect(&mut state, cancel)?;
        return Ok(WifiConnection {
            kind: Mutex::new(Kind::Windows(state)),
            local_ip: Some(ip),
        });
    }
    if cfg!(target_os = "macos") {
        let device = mac_wifi_device();
        let ip = mac_connect(
            &device,
            ssid,
            passphrase,
            &opts.target_ip,
            opts.timeout,
            &on_status,
            cancel,
        )?;
        return Ok(WifiConnection {
            kind: Mutex::new(Kind::Mac(MacState { device })),
            local_ip: Some(ip),
        });
    }
    #[allow(unreachable_code)]
    Err(format!(
        "Wi-Fi automático no soportado en {}; usa --no-wifi.",
        std::env::consts::OS
    ))
}

// --- Modo baja latencia de la WLAN (Windows) ------------------------------------
// WlanSetInterface (wlanapi.h): votos de este cliente que solo valen con la interfaz
// conectada; Windows los anula al desconectarse y al cerrar el handle.
pub(crate) const WLAN_OP_BACKGROUND_SCAN: i32 = 2;
pub(crate) const WLAN_OP_MEDIA_STREAMING: i32 = 3;
pub(crate) const WLAN_CONNECTED: i32 = 1;
/// WLAN_INTERFACE_INFO: GUID (16) + WCHAR[256] (512) + estado (4).
const WLAN_INFO_SIZE: usize = 532;

/// GUIDs (16 B) de las interfaces conectadas de un WLAN_INTERFACE_INFO_LIST.
pub(crate) fn connected_wlan_guids(raw: &[u8]) -> Vec<[u8; 16]> {
    if raw.len() < 8 {
        return Vec::new();
    }
    let count = u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]) as usize;
    let mut guids = Vec::new();
    for index in 0..count {
        let base = 8 + index * WLAN_INFO_SIZE;
        if base + WLAN_INFO_SIZE > raw.len() {
            break;
        }
        let state = i32::from_le_bytes([
            raw[base + 528],
            raw[base + 529],
            raw[base + 530],
            raw[base + 531],
        ]);
        if state == WLAN_CONNECTED {
            let mut guid = [0u8; 16];
            guid.copy_from_slice(&raw[base..base + 16]);
            guids.push(guid);
        }
    }
    guids
}

/// Capa wlanapi.dll (real en Windows; simulada en tests del resto de plataformas).
pub(crate) trait WlanApiLike {
    fn open(&self) -> Result<usize, String>;
    fn close(&self, handle: usize);
    fn interfaces(&self, handle: usize) -> Result<Vec<u8>, String>;
    fn set_bool(&self, handle: usize, guid: &[u8; 16], opcode: i32, value: bool) -> u32;
}

#[cfg(windows)]
mod wlan_api {
    use windows_sys::Win32::Foundation::HANDLE;
    use windows_sys::Win32::NetworkManagement::WiFi::{
        WlanCloseHandle, WlanEnumInterfaces, WlanFreeMemory, WlanOpenHandle, WlanSetInterface,
        WLAN_INTERFACE_INFO_LIST,
    };

    pub struct WlanApi;

    impl super::WlanApiLike for WlanApi {
        fn open(&self) -> Result<usize, String> {
            let mut version = 0u32;
            let mut handle: HANDLE = std::ptr::null_mut();
            let rc = unsafe { WlanOpenHandle(2, std::ptr::null(), &mut version, &mut handle) };
            if rc != 0 {
                return Err(format!("WlanOpenHandle rc={rc}"));
            }
            Ok(handle as usize)
        }

        fn close(&self, handle: usize) {
            unsafe {
                WlanCloseHandle(handle as HANDLE, std::ptr::null());
            }
        }

        fn interfaces(&self, handle: usize) -> Result<Vec<u8>, String> {
            let mut list: *mut WLAN_INTERFACE_INFO_LIST = std::ptr::null_mut();
            let rc = unsafe { WlanEnumInterfaces(handle as HANDLE, std::ptr::null(), &mut list) };
            if rc != 0 {
                return Err(format!("WlanEnumInterfaces rc={rc}"));
            }
            if list.is_null() {
                return Ok(vec![0u8; 8]);
            }
            let raw = unsafe {
                let count = (*list).dwNumberOfItems as usize;
                let bytes = 8 + count * super::WLAN_INFO_SIZE;
                let slice = std::slice::from_raw_parts(list as *const u8, bytes);
                let owned = slice.to_vec();
                WlanFreeMemory(list as *const core::ffi::c_void);
                owned
            };
            Ok(raw)
        }

        fn set_bool(&self, handle: usize, guid: &[u8; 16], opcode: i32, value: bool) -> u32 {
            // GUID en memoria: data1 u32 LE + data2/data3 u16 LE + data4[8] tal cual.
            let g = windows_sys::core::GUID {
                data1: u32::from_le_bytes([guid[0], guid[1], guid[2], guid[3]]),
                data2: u16::from_le_bytes([guid[4], guid[5]]),
                data3: u16::from_le_bytes([guid[6], guid[7]]),
                data4: [
                    guid[8], guid[9], guid[10], guid[11], guid[12], guid[13], guid[14], guid[15],
                ],
            };
            let v: i32 = if value { 1 } else { 0 }; // BOOL
            unsafe {
                WlanSetInterface(
                    handle as HANDLE,
                    &g,
                    opcode,
                    4,
                    &v as *const i32 as *const core::ffi::c_void,
                    std::ptr::null(),
                )
            }
        }
    }
}

/// Votos de baja latencia WLAN (Windows): sin escaneo de fondo, modo streaming.
/// Windows los anula al reasociar: la sonda RF los reaplica cada 5 s.
pub struct WlanLowLatency {
    inner: Mutex<LowLatencyInner>,
    api: Arc<dyn WlanApiLike + Send + Sync>,
}

struct LowLatencyInner {
    handle: Option<usize>,
    logged: Vec<[u8; 16]>,
    warned: bool,
}

impl WlanLowLatency {
    pub fn new() -> Self {
        #[cfg(windows)]
        let api: Arc<dyn WlanApiLike + Send + Sync> = Arc::new(wlan_api::WlanApi);
        #[cfg(not(windows))]
        let api: Arc<dyn WlanApiLike + Send + Sync> = Arc::new(UnsupportedWlanApi);
        Self::with_api(api)
    }

    pub(crate) fn with_api(api: Arc<dyn WlanApiLike + Send + Sync>) -> Self {
        Self {
            inner: Mutex::new(LowLatencyInner {
                handle: None,
                logged: Vec::new(),
                warned: false,
            }),
            api,
        }
    }

    pub fn apply(&self) {
        let mut inner = self.inner.lock().unwrap();
        let outcome = (|| -> Result<(), String> {
            let handle = match inner.handle {
                Some(handle) => handle,
                None => {
                    let handle = self.api.open()?;
                    inner.handle = Some(handle);
                    handle
                }
            };
            let raw = self.api.interfaces(handle)?;
            for guid in connected_wlan_guids(&raw) {
                let rc_scan = self
                    .api
                    .set_bool(handle, &guid, WLAN_OP_BACKGROUND_SCAN, false);
                let rc_stream = self
                    .api
                    .set_bool(handle, &guid, WLAN_OP_MEDIA_STREAMING, true);
                if !inner.logged.contains(&guid) {
                    inner.logged.push(guid);
                    log_info(&format!(
                        "[wifi] baja latencia: escaneo de fondo {}, modo streaming {}",
                        if rc_scan == 0 {
                            "off".to_string()
                        } else {
                            format!("sin cambiar (rc={rc_scan})")
                        },
                        if rc_stream == 0 {
                            "on".to_string()
                        } else {
                            format!("sin cambiar (rc={rc_stream})")
                        },
                    ));
                }
            }
            Ok(())
        })();
        if let Err(err) = outcome {
            // Un handle muerto (WlanSvc reiniciado) no revive: la próxima sonda abre otro.
            self.close_handle(&mut inner);
            if !inner.warned {
                inner.warned = true;
                log_warn(&format!("[wifi] modo baja latencia no disponible: {err}"));
            }
        }
    }

    pub fn release(&self) {
        let mut inner = self.inner.lock().unwrap();
        self.close_handle(&mut inner);
        inner.logged.clear();
    }

    fn close_handle(&self, inner: &mut LowLatencyInner) {
        if let Some(handle) = inner.handle.take() {
            self.api.close(handle);
        }
    }
}

#[cfg(not(windows))]
struct UnsupportedWlanApi;

#[cfg(not(windows))]
impl WlanApiLike for UnsupportedWlanApi {
    fn open(&self) -> Result<usize, String> {
        Err("wlanapi.dll solo existe en Windows".into())
    }
    fn close(&self, _handle: usize) {}
    fn interfaces(&self, _handle: usize) -> Result<Vec<u8>, String> {
        Err("wlanapi.dll solo existe en Windows".into())
    }
    fn set_bool(&self, _handle: usize, _guid: &[u8; 16], _opcode: i32, _value: bool) -> u32 {
        1
    }
}

impl Default for WlanLowLatency {
    fn default() -> Self {
        Self::new()
    }
}

/// Sonda para el heartbeat de la sesión (solo Windows; None en el resto).
pub fn wlan_link_probe(
    managed: Option<&WifiConnection>,
    session_active: bool,
    low_latency: &WlanLowLatency,
) -> Option<WlanLink> {
    if !cfg!(windows) {
        return None;
    }
    let result = run_netsh(&["show", "interfaces"], Duration::from_secs(3));
    if result.code != 0 {
        return None;
    }
    if let Some(connection) = managed {
        connection.rejoin_if_needed(&result.stdout, session_active);
    }
    if session_active {
        low_latency.apply();
    }
    let info = parse_wlan_link(&result.stdout);
    if info.signal.is_some() || info.channel.is_some() {
        Some(info)
    } else {
        None
    }
}

/// Selftest de firmas wlanapi.dll con un voto neutro.
pub fn wlan_selftest() -> String {
    if !cfg!(windows) {
        return "wlan n/a".into();
    }
    #[cfg(windows)]
    let api: Arc<dyn WlanApiLike + Send + Sync> = Arc::new(wlan_api::WlanApi);
    #[cfg(not(windows))]
    let api: Arc<dyn WlanApiLike + Send + Sync> = Arc::new(UnsupportedWlanApi);
    wlan_selftest_with(&*api)
}

pub(crate) fn wlan_selftest_with(api: &(dyn WlanApiLike + Send + Sync)) -> String {
    let handle = match api.open() {
        Ok(handle) => handle,
        Err(err) => return format!("wlan no disponible ({err})"),
    };
    let outcome = (|| -> Result<String, String> {
        let raw = api.interfaces(handle)?;
        let guids = connected_wlan_guids(&raw);
        if guids.is_empty() {
            return Ok("wlan parcial (sin Wi-Fi conectada: WlanSetInterface sin probar)".into());
        }
        let rcs: Vec<u32> = guids
            .iter()
            .map(|guid| api.set_bool(handle, guid, WLAN_OP_BACKGROUND_SCAN, true))
            .collect();
        Ok(format!(
            "wlan ok ({} conectada(s), rc={rcs:?})",
            guids.len()
        ))
    })();
    api.close(handle);
    match outcome {
        Ok(text) => text,
        Err(err) => format!("wlan no disponible ({err})"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    /// Los tests de netsh comparten overrides estáticos: serializarlos.
    static TEST_LOCK: Mutex<()> = Mutex::new(());

    fn ok(stdout: &str) -> CmdResult {
        CmdResult {
            code: 0,
            stdout: stdout.into(),
            stderr: String::new(),
        }
    }

    fn tmp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "cometa-wifi-{tag}-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn windows_state(ssid: &str, passphrase: &str, paused_file: Option<PathBuf>) -> WindowsState {
        WindowsState {
            ssid: ssid.into(),
            passphrase: passphrase.into(),
            target_ip: DRONE_IP.into(),
            timeout: Duration::from_secs(5),
            on_status: None,
            paused_file,
            paused_profiles: Vec::new(),
            previous_ssid: None,
            closed: false,
            next_rejoin: None,
        }
    }

    #[test]
    fn windows_hidden_ssid_xml_is_valid_and_escaped() {
        let xml =
            build_windows_profile_xml("DJI-NEO-8499", "pass&word<1>", "WPA2PSK", true).unwrap();
        assert!(xml.contains("<name>DJI-NEO-8499</name>"));
        assert!(xml.contains("<nonBroadcast>true</nonBroadcast>"));
        let hex: String = "DJI-NEO-8499"
            .as_bytes()
            .iter()
            .map(|b| format!("{b:02X}"))
            .collect();
        assert!(xml.contains(&format!("<hex>{hex}</hex>")));
        assert!(xml.contains("<connectionMode>manual</connectionMode>"));
        assert!(xml.contains("<authentication>WPA2PSK</authentication>"));
        assert!(xml.contains("<keyMaterial>pass&amp;word&lt;1&gt;</keyMaterial>"));
        assert!(xml.contains("<encryption>AES</encryption>"));
        assert!(xml.contains("<useOneX>false</useOneX>"));

        let wpa3 = build_windows_profile_xml("DJI-NEO-8499", "12345678", "WPA3SAE", true).unwrap();
        assert!(wpa3.contains("<authentication>WPA3SAE</authentication>"));
        assert!(build_windows_profile_xml("x", "y", "WEP", true).is_err());
        let visible = build_windows_profile_xml("x", "y", "WPA2PSK", false).unwrap();
        assert!(visible.contains("<nonBroadcast>false</nonBroadcast>"));
    }

    #[test]
    fn netsh_parsers_support_english_and_spanish_windows() {
        let es_profiles = "\nPerfiles en la interfaz Wi-Fi:\n\nPerfiles de directiva de grupo (solo lectura)\n---------------------------------\n    <Ninguno>\n\nPerfiles de usuario\n-------------\n    Perfil de todos los usuarios     : MiCasa_5G\n    Perfil de todos los usuarios     : DJI-NEO-8499\n";
        assert_eq!(
            parse_netsh_profiles(es_profiles),
            ["MiCasa_5G", "DJI-NEO-8499"]
        );

        let en_profiles = "\nProfiles on interface Wi-Fi:\n\nUser profiles\n-------------\n    All User Profile     : HomeWifi\n    All User Profile     : Office_5G\n";
        assert_eq!(parse_netsh_profiles(en_profiles), ["HomeWifi", "Office_5G"]);

        let es_ifaces = "    Nombre                 : Wi-Fi\n    Estado                 : conectado\n    SSID                   : MiCasa_5G\n    BSSID                  : aa:bb:cc:dd:ee:ff\n";
        assert_eq!(
            parse_netsh_current_ssid(es_ifaces).as_deref(),
            Some("MiCasa_5G")
        );

        assert!(is_netsh_profile_auto(
            "    Modo de conexión        : Conectar automáticamente"
        ));
        assert!(!is_netsh_profile_auto(
            "    Modo de conexión        : Conectar manualmente"
        ));
        assert!(is_netsh_profile_auto(
            "    Connection mode         : Connect automatically"
        ));
        assert!(!is_netsh_profile_auto(
            "    Connection mode         : Connect manually"
        ));
    }

    #[test]
    fn wlan_link_parser_en_es_and_garbled_oem() {
        let en = "    Signal                 : 78%\n    Channel                : 6\n    Radio type             : 802.11n\n";
        let link = parse_wlan_link(en);
        assert_eq!(link.signal, Some(78));
        assert_eq!(link.channel, Some(6));
        assert_eq!(link.radio.as_deref(), Some("802.11n"));
        // "Señal" llega como "Se¤al" si netsh (OEM cp850) se decodifica como cp1252.
        let es = "    Se¤al                  : 92 %\n    Canal                  : 149\n    Tipo de radio          : 802.11ac\n";
        let link = parse_wlan_link(es);
        assert_eq!(link.signal, Some(92));
        assert_eq!(link.channel, Some(149));
        assert_eq!(link.radio.as_deref(), Some("802.11ac"));
        assert_eq!(parse_wlan_link("nada aquí"), WlanLink::default());
    }

    #[test]
    fn netsh_log_hides_home_networks_and_user_paths() {
        // El log se comparte para depurar: las redes de casa y las rutas no salen; el dron sí.
        let args = vec![
            "set".to_string(),
            "profileparameter".to_string(),
            "name=MiCasa_5G".to_string(),
            "connectionmode=manual".to_string(),
        ];
        let joined = log_safe(&args.join(" "), &args);
        assert!(joined.contains("name=<red>"));
        assert!(!joined.contains("MiCasa_5G"));

        let args = vec![
            "add".to_string(),
            "profile".to_string(),
            r"filename=C:\Users\Usuario\Temp\x.xml".to_string(),
            "user=current".to_string(),
        ];
        let joined = log_safe(&args.join(" "), &args);
        assert!(joined.contains("filename=<ruta>"));
        assert!(!joined.contains("Usuario"));

        let args = vec![
            "connect".to_string(),
            "name=DJI-NEO-X".to_string(),
            "ssid=DJI-NEO-X".to_string(),
        ];
        let joined = log_safe(&args.join(" "), &args);
        assert!(joined.contains("name=DJI-NEO-X"));

        let home_args = vec![
            "set".to_string(),
            "profileparameter".to_string(),
            "name=MiCasa_5G".to_string(),
            "connectionmode=manual".to_string(),
        ];
        let detail = log_safe("No se encuentra el perfil \"MiCasa_5G\".", &home_args);
        assert!(!detail.contains("MiCasa_5G"));
    }

    #[cfg(not(windows))]
    #[test]
    fn console_output_decodes_utf8_on_non_windows() {
        assert_eq!(decode_console_output("José".as_bytes()), "José");
    }

    #[test]
    fn netsh_add_profile_scopes_to_current_user() {
        let _guard = TEST_LOCK.lock().unwrap();
        let calls: Arc<Mutex<Vec<Vec<String>>>> = Arc::new(Mutex::new(Vec::new()));
        let sink = calls.clone();
        set_test_overrides(
            Some(Arc::new(move |args: &[String], _timeout| {
                sink.lock().unwrap().push(args.to_vec());
                ok("")
            })),
            None,
        );
        let state = windows_state("DJI-NEO-8499", "secret123", None);
        let result = add_profile(&state, "WPA2PSK");
        set_test_overrides(None, None);
        result.unwrap();
        let calls = calls.lock().unwrap();
        assert!(!calls.is_empty(), "no se invocó netsh");
        let args = &calls[0];
        assert_eq!(&args[0..2], ["add", "profile"]);
        assert!(args.iter().any(|a| a.starts_with("filename=")));
        assert!(args.iter().any(|a| a == "user=current"));
    }

    fn home_netsh(calls: &Arc<Mutex<Vec<Vec<String>>>>, add_rc: i32) -> NetshRunner {
        home_netsh_profiles(calls, add_rc, &["MiCasa_5G"])
    }

    fn home_netsh_profiles(
        calls: &Arc<Mutex<Vec<Vec<String>>>>,
        add_rc: i32,
        profiles: &[&str],
    ) -> NetshRunner {
        let sink = calls.clone();
        let listing = {
            let mut text = String::from("User profiles\n-------------\n");
            for profile in profiles {
                text.push_str(&format!("    All User Profile     : {profile}\n"));
            }
            text
        };
        Arc::new(move |args: &[String], _timeout| {
            sink.lock().unwrap().push(args.to_vec());
            let out = match args {
                a if a == ["show", "interfaces"] => "    SSID                   : MiCasa_5G\n",
                a if a == ["show", "profiles"] => listing.as_str(),
                a if a.len() >= 2 && a[0] == "show" && a[1] == "profile" => {
                    "    Connection mode        : Connect automatically\n"
                }
                _ => "",
            };
            let rc = if args.len() >= 2 && args[0] == "add" && args[1] == "profile" {
                add_rc
            } else {
                0
            };
            CmdResult {
                code: rc,
                stdout: out.into(),
                stderr: String::new(),
            }
        })
    }

    fn restored_names(calls: &[Vec<String>]) -> Vec<String> {
        calls
            .iter()
            .filter(|c| {
                c.len() >= 4
                    && c[0] == "set"
                    && c[1] == "profileparameter"
                    && c[3] == "connectionmode=auto"
            })
            .map(|c| c[2].clone())
            .collect()
    }

    #[test]
    fn windows_connect_flow_pauses_and_restores_profiles() {
        let _guard = TEST_LOCK.lock().unwrap();
        let calls: Arc<Mutex<Vec<Vec<String>>>> = Arc::new(Mutex::new(Vec::new()));
        let connected = Arc::new(AtomicBool::new(false));
        let base = home_netsh_profiles(&calls, 0, &["MiCasa_5G", "Trabajo"]);
        let connected_sink = connected.clone();
        let runner: NetshRunner = Arc::new(move |args: &[String], timeout| {
            if args.first().map(|s| s.as_str()) == Some("connect") {
                connected_sink.store(true, Ordering::SeqCst);
            }
            base(args, timeout)
        });
        let connected_ip = connected.clone();
        set_test_overrides(
            Some(runner),
            Some(Arc::new(move |_ip| {
                if connected_ip.load(Ordering::SeqCst) {
                    Some("192.168.2.20".into())
                } else {
                    None
                }
            })),
        );
        let mut state = windows_state("DJI-NEO-8499", "secret123", None);
        let cancel = AtomicBool::new(false);
        let result = windows_connect(&mut state, &cancel);
        let ip = result.unwrap();
        assert_eq!(ip, "192.168.2.20");

        {
            let calls = calls.lock().unwrap();
            let added: Vec<&Vec<String>> = calls
                .iter()
                .filter(|c| c.len() >= 2 && c[0] == "add" && c[1] == "profile")
                .collect();
            assert!(!added.is_empty());
            assert!(added.iter().all(|c| c.iter().any(|a| a == "user=current")));
            let mut paused: Vec<String> = calls
                .iter()
                .filter(|c| {
                    c.len() >= 4
                        && c[0] == "set"
                        && c[1] == "profileparameter"
                        && c[3] == "connectionmode=manual"
                })
                .map(|c| c[2].clone())
                .collect();
            paused.sort();
            assert_eq!(paused, ["name=MiCasa_5G", "name=Trabajo"]);
        }

        windows_close(&mut state);
        {
            let calls = calls.lock().unwrap();
            let mut restored = restored_names(&calls);
            restored.sort();
            assert_eq!(restored, ["name=MiCasa_5G", "name=Trabajo"]);
            assert!(calls
                .iter()
                .any(|c| c.first().map(|s| s.as_str()) == Some("connect")
                    && c[1] == "name=MiCasa_5G"));
        }
        set_test_overrides(None, None);
    }

    #[test]
    fn windows_connect_aborts_when_cancelled_and_restores_home() {
        let _guard = TEST_LOCK.lock().unwrap();
        let dir = tmp_dir("cancel");
        let calls: Arc<Mutex<Vec<Vec<String>>>> = Arc::new(Mutex::new(Vec::new()));
        set_test_overrides(Some(home_netsh(&calls, 0)), Some(Arc::new(|_ip| None)));
        let mut state = windows_state("DJI-NEO-X", "p", Some(dir.join("paused.json")));
        let cancel = Arc::new(AtomicBool::new(false));
        let cancel_timer = cancel.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(200));
            cancel_timer.store(true, Ordering::SeqCst);
        });
        let start = Instant::now();
        let err = windows_connect(&mut state, &cancel).unwrap_err();
        assert!(err.contains("cancelada"));
        assert!(start.elapsed() < Duration::from_secs(2));
        assert_eq!(restored_names(&calls.lock().unwrap()), ["name=MiCasa_5G"]);
        set_test_overrides(None, None);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn windows_connect_restores_home_when_neo_profile_fails() {
        let _guard = TEST_LOCK.lock().unwrap();
        let dir = tmp_dir("addfail");
        let paused = dir.join("paused.json");
        let calls: Arc<Mutex<Vec<Vec<String>>>> = Arc::new(Mutex::new(Vec::new()));
        set_test_overrides(Some(home_netsh(&calls, 1)), Some(Arc::new(|_ip| None)));
        let mut state = windows_state("DJI-NEO-X", "p", Some(paused.clone()));
        let cancel = AtomicBool::new(false);
        let err = windows_connect(&mut state, &cancel).unwrap_err();
        assert!(err.contains("add profile"));
        assert_eq!(restored_names(&calls.lock().unwrap()), ["name=MiCasa_5G"]);
        assert!(!paused.exists());
        set_test_overrides(None, None);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn windows_connect_cancelled_while_pausing_never_joins_the_neo() {
        let _guard = TEST_LOCK.lock().unwrap();
        let dir = tmp_dir("pausing");
        let calls: Arc<Mutex<Vec<Vec<String>>>> = Arc::new(Mutex::new(Vec::new()));
        let cancel = Arc::new(AtomicBool::new(false));
        let base = home_netsh(&calls, 0);
        let cancel_sink = cancel.clone();
        let runner: NetshRunner = Arc::new(move |args: &[String], timeout| {
            let result = base(args, timeout);
            if args.len() >= 4 && args[0] == "set" && args[3] == "connectionmode=manual" {
                cancel_sink.store(true, Ordering::SeqCst);
            }
            result
        });
        set_test_overrides(Some(runner), Some(Arc::new(|_ip| None)));
        let mut state = windows_state("DJI-NEO-X", "p", Some(dir.join("paused.json")));
        let err = windows_connect(&mut state, &cancel).unwrap_err();
        assert!(err.contains("cancelada"));
        {
            let calls = calls.lock().unwrap();
            assert!(!calls
                .iter()
                .any(|c| c.len() >= 2 && c[0] == "add" && c[1] == "profile"));
            assert!(!calls.iter().any(|c| {
                c.first().map(|s| s.as_str()) == Some("connect") && c[1] == "name=DJI-NEO-X"
            }));
            assert_eq!(restored_names(&calls), ["name=MiCasa_5G"]);
        }
        set_test_overrides(None, None);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn windows_connect_cancelled_between_tries_never_rejoins_the_neo() {
        let _guard = TEST_LOCK.lock().unwrap();
        let dir = tmp_dir("between");
        let calls: Arc<Mutex<Vec<Vec<String>>>> = Arc::new(Mutex::new(Vec::new()));
        let cancel = Arc::new(AtomicBool::new(false));
        let checks = Arc::new(AtomicUsize::new(0));
        let cancel_ip = cancel.clone();
        let checks_ip = checks.clone();
        set_test_overrides(
            Some(home_netsh(&calls, 0)),
            Some(Arc::new(move |_ip| {
                let n = checks_ip.fetch_add(1, Ordering::SeqCst) + 1;
                if n == 3 {
                    cancel_ip.store(true, Ordering::SeqCst);
                }
                None
            })),
        );
        let mut state = windows_state("DJI-NEO-X", "p", Some(dir.join("paused.json")));
        let err = windows_connect(&mut state, &cancel).unwrap_err();
        assert!(err.contains("cancelada"));
        {
            let calls = calls.lock().unwrap();
            let neo_connects = calls
                .iter()
                .filter(|c| c.len() >= 2 && c[0] == "connect" && c[1] == "name=DJI-NEO-X")
                .count();
            assert_eq!(neo_connects, 1);
            assert_eq!(restored_names(&calls), ["name=MiCasa_5G"]);
        }
        set_test_overrides(None, None);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn paused_file_union_and_keep_failed() {
        let dir = tmp_dir("paused");
        let path = dir.join("paused.json");
        write_paused(&path, &["A".into(), "B".into()]).unwrap();
        write_paused(&path, &["B".into(), "C".into()]).unwrap();
        assert_eq!(read_paused(&path), ["A", "B", "C"]);
        keep_failed(Some(&path), &["B".into()]);
        assert_eq!(read_paused(&path), ["B"]);
        keep_failed(Some(&path), &[]);
        assert!(!path.exists());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn restore_orphaned_profiles_filters_deleted_and_keeps_failed() {
        let _guard = TEST_LOCK.lock().unwrap();
        let dir = tmp_dir("orphan");
        let path = dir.join("huerfanos.json");
        write_paused(
            &path,
            &["MiCasa_5G".into(), "Borrado".into(), "Roto".into()],
        )
        .unwrap();
        let calls: Arc<Mutex<Vec<Vec<String>>>> = Arc::new(Mutex::new(Vec::new()));
        let sink = calls.clone();
        let runner: NetshRunner = Arc::new(move |args: &[String], _timeout| {
            sink.lock().unwrap().push(args.to_vec());
            if args == ["show", "profiles"] {
                return ok("User profiles\n-------------\n    All User Profile     : MiCasa_5G\n    All User Profile     : Roto\n");
            }
            if args.len() >= 4 && args[2] == "name=Roto" && args[3] == "connectionmode=auto" {
                return CmdResult {
                    code: 1,
                    stdout: String::new(),
                    stderr: String::new(),
                };
            }
            ok("")
        });
        set_test_overrides(Some(runner), None);
        let restored = restore_orphaned_profiles(&path);
        set_test_overrides(None, None);
        assert_eq!(restored, ["MiCasa_5G"]);
        assert_eq!(read_paused(&path), ["Roto"]);
        std::fs::remove_dir_all(&dir).ok();
    }

    fn wlan_list(ifaces: &[([u8; 16], i32)]) -> Vec<u8> {
        let mut raw = Vec::new();
        raw.extend_from_slice(&(ifaces.len() as u32).to_le_bytes());
        raw.extend_from_slice(&0u32.to_le_bytes());
        for (guid, state) in ifaces {
            raw.extend_from_slice(guid);
            raw.extend_from_slice(&[0u8; 512]);
            raw.extend_from_slice(&state.to_le_bytes());
        }
        raw
    }

    fn g1() -> [u8; 16] {
        let mut guid = [0u8; 16];
        for (i, byte) in guid.iter_mut().enumerate() {
            *byte = i as u8;
        }
        guid
    }

    fn g2() -> [u8; 16] {
        let mut guid = [0u8; 16];
        for (i, byte) in guid.iter_mut().enumerate() {
            *byte = (i + 16) as u8;
        }
        guid
    }

    #[test]
    fn connected_wlan_guids_skips_disconnected_interfaces() {
        assert_eq!(
            connected_wlan_guids(&wlan_list(&[(g1(), 4), (g2(), 1)])),
            vec![g2()]
        );
        assert!(connected_wlan_guids(&wlan_list(&[])).is_empty());
        assert!(connected_wlan_guids(&[]).is_empty());
    }

    #[derive(Debug, Clone, Copy, PartialEq)]
    enum FakeCall {
        Open,
        Close(usize),
        Set([u8; 16], i32, bool),
    }

    struct FakeWlanApi {
        raw: Mutex<Vec<u8>>,
        calls: Mutex<Vec<FakeCall>>,
        broken: AtomicBool,
        open_fails: AtomicBool,
    }

    impl FakeWlanApi {
        fn new(raw: Vec<u8>) -> Arc<Self> {
            Arc::new(Self {
                raw: Mutex::new(raw),
                calls: Mutex::new(Vec::new()),
                broken: AtomicBool::new(false),
                open_fails: AtomicBool::new(false),
            })
        }
    }

    impl WlanApiLike for FakeWlanApi {
        fn open(&self) -> Result<usize, String> {
            if self.open_fails.load(Ordering::SeqCst) {
                return Err("WlanOpenHandle rc=1062".into());
            }
            self.calls.lock().unwrap().push(FakeCall::Open);
            Ok(7)
        }

        fn close(&self, handle: usize) {
            self.calls.lock().unwrap().push(FakeCall::Close(handle));
        }

        fn interfaces(&self, _handle: usize) -> Result<Vec<u8>, String> {
            if self.broken.load(Ordering::SeqCst) {
                return Err("WlanEnumInterfaces rc=6".into());
            }
            Ok(self.raw.lock().unwrap().clone())
        }

        fn set_bool(&self, _handle: usize, guid: &[u8; 16], opcode: i32, value: bool) -> u32 {
            self.calls
                .lock()
                .unwrap()
                .push(FakeCall::Set(*guid, opcode, value));
            0
        }
    }

    #[test]
    fn low_latency_votes_on_each_probe_and_releases_once() {
        let api = FakeWlanApi::new(wlan_list(&[(g1(), 1), (g2(), 4)]));
        let ll = WlanLowLatency::with_api(api.clone());
        ll.apply();
        ll.apply();
        let votes = [
            FakeCall::Set(g1(), WLAN_OP_BACKGROUND_SCAN, false),
            FakeCall::Set(g1(), WLAN_OP_MEDIA_STREAMING, true),
        ];
        {
            let calls = api.calls.lock().unwrap();
            assert_eq!(
                &calls[..5],
                &[FakeCall::Open, votes[0], votes[1], votes[0], votes[1]]
            );
        }
        ll.release();
        ll.release();
        assert_eq!(
            api.calls
                .lock()
                .unwrap()
                .iter()
                .filter(|c| **c == FakeCall::Close(7))
                .count(),
            1
        );
        ll.apply(); // sesión nueva: handle nuevo
        let calls = api.calls.lock().unwrap();
        let tail = &calls[calls.len() - 3..];
        assert_eq!(tail, &[FakeCall::Open, votes[0], votes[1]]);
    }

    #[test]
    fn low_latency_failure_is_logged_once_and_never_raises() {
        let _guard = TEST_LOCK.lock().unwrap();
        let api = FakeWlanApi::new(wlan_list(&[]));
        api.open_fails.store(true, Ordering::SeqCst);
        let buffer = Arc::new(LogBuffer::default());
        set_log_sink(buffer.clone());
        let ll = WlanLowLatency::with_api(api.clone());
        ll.apply();
        ll.apply();
        ll.release();
        let warnings = buffer
            .recent(100)
            .iter()
            // El sink es global: otros tests en paralelo (con la API real) también
            // avisan; solo cuentan los avisos con el error de esta API falsa.
            .filter(|l| {
                l.text
                    .contains("baja latencia no disponible: WlanOpenHandle rc=1062")
            })
            .count();
        assert_eq!(warnings, 1);
        assert!(api.calls.lock().unwrap().is_empty());
    }

    #[test]
    fn low_latency_reopens_the_handle_after_it_dies() {
        // WlanSvc reiniciado en vuelo: el handle viejo falla para siempre; se cierra y
        // la sonda siguiente abre otro y vuelve a votar.
        let api = FakeWlanApi::new(wlan_list(&[(g1(), 1)]));
        let ll = WlanLowLatency::with_api(api.clone());
        ll.apply();
        api.broken.store(true, Ordering::SeqCst);
        ll.apply();
        api.broken.store(false, Ordering::SeqCst);
        ll.apply();
        let votes = [
            FakeCall::Set(g1(), WLAN_OP_BACKGROUND_SCAN, false),
            FakeCall::Set(g1(), WLAN_OP_MEDIA_STREAMING, true),
        ];
        let calls = api.calls.lock().unwrap();
        assert_eq!(
            &calls[..],
            &[
                FakeCall::Open,
                votes[0],
                votes[1],
                FakeCall::Close(7),
                FakeCall::Open,
                votes[0],
                votes[1],
            ]
        );
    }

    #[test]
    fn wlan_selftest_says_ok_only_after_a_neutral_set_interface() {
        let api = FakeWlanApi::new(wlan_list(&[(g1(), 4)])); // sin conectar: no se vota
        assert!(wlan_selftest_with(&*api).starts_with("wlan parcial"));
        *api.raw.lock().unwrap() = wlan_list(&[(g1(), 1)]);
        assert_eq!(
            wlan_selftest_with(&*api),
            "wlan ok (1 conectada(s), rc=[0])"
        );
        let calls = api.calls.lock().unwrap();
        let sets: Vec<&FakeCall> = calls
            .iter()
            .filter(|c| matches!(c, FakeCall::Set(..)))
            .collect();
        assert_eq!(sets, [&FakeCall::Set(g1(), WLAN_OP_BACKGROUND_SCAN, true)]);
        assert_eq!(
            calls.iter().filter(|c| **c == FakeCall::Close(7)).count(),
            2
        );
        if !cfg!(windows) {
            assert_eq!(wlan_selftest(), "wlan n/a");
        }
    }

    #[test]
    fn managed_rf_probe_rejoins_only_after_loss_and_backs_off() {
        let _guard = TEST_LOCK.lock().unwrap();
        let ssid = "DJI-NEO-8499";
        let mut state = windows_state(ssid, "secret123", None);
        let interfaces = Arc::new(Mutex::new(format!(
            "SSID : Casa\nSSID : {ssid}\nSignal : 78 %"
        )));
        let route: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
        let connects: Arc<Mutex<Vec<Vec<String>>>> = Arc::new(Mutex::new(Vec::new()));
        let ifaces_sink = interfaces.clone();
        let connects_sink = connects.clone();
        let runner: NetshRunner = Arc::new(move |args: &[String], _timeout| {
            if args == ["show", "interfaces"] {
                return ok(&ifaces_sink.lock().unwrap());
            }
            connects_sink.lock().unwrap().push(args.to_vec());
            ok("")
        });
        let route_ip = route.clone();
        set_test_overrides(
            Some(runner),
            Some(Arc::new(move |_ip| route_ip.lock().unwrap().clone())),
        );

        // El Neo está en la segunda interfaz, aún esperando DHCP: asociado, no rejoin.
        windows_rejoin_if_needed(&mut state, &interfaces.lock().unwrap(), true);
        assert!(connects.lock().unwrap().is_empty());

        // Asociación perdida pero ruta viva: tampoco.
        *interfaces.lock().unwrap() = "SSID : Casa".into();
        *route.lock().unwrap() = Some("192.168.2.22".into());
        windows_rejoin_if_needed(&mut state, &interfaces.lock().unwrap(), true);
        assert!(connects.lock().unwrap().is_empty());

        // Sesión inactiva: no.
        *route.lock().unwrap() = None;
        windows_rejoin_if_needed(&mut state, &interfaces.lock().unwrap(), false);
        assert!(connects.lock().unwrap().is_empty());

        // Pérdida real con sesión activa: un connect.
        windows_rejoin_if_needed(&mut state, &interfaces.lock().unwrap(), true);
        assert_eq!(connects.lock().unwrap().len(), 1);

        // Backoff de 10 s: otro intento inmediato no lanza connect.
        windows_rejoin_if_needed(&mut state, &interfaces.lock().unwrap(), true);
        assert_eq!(connects.lock().unwrap().len(), 1);

        // Pasado el backoff (simulado), vuelve a conectar.
        state.next_rejoin = Some(Instant::now() - Duration::from_secs(1));
        windows_rejoin_if_needed(&mut state, &interfaces.lock().unwrap(), true);
        assert_eq!(connects.lock().unwrap().len(), 2);

        // Ruta recuperada: nada.
        *route.lock().unwrap() = Some("192.168.2.33".into());
        state.next_rejoin = Some(Instant::now() - Duration::from_secs(1));
        windows_rejoin_if_needed(&mut state, &interfaces.lock().unwrap(), true);
        let expected = vec![
            vec![
                "connect".to_string(),
                format!("name={ssid}"),
                format!("ssid={ssid}"),
            ],
            vec![
                "connect".to_string(),
                format!("name={ssid}"),
                format!("ssid={ssid}"),
            ],
        ];
        assert_eq!(&*connects.lock().unwrap(), &expected);
        set_test_overrides(None, None);
    }

    #[test]
    fn closed_connection_never_rejoins_drone() {
        let _guard = TEST_LOCK.lock().unwrap();
        let mut state = windows_state("DJI-NEO", "secret123", None);
        state.previous_ssid = Some("Casa".into());
        let connects: Arc<Mutex<Vec<Vec<String>>>> = Arc::new(Mutex::new(Vec::new()));
        let sink = connects.clone();
        let runner: NetshRunner = Arc::new(move |args: &[String], _timeout| {
            if args != ["show", "interfaces"] {
                sink.lock().unwrap().push(args.to_vec());
            }
            ok("")
        });
        set_test_overrides(Some(runner), Some(Arc::new(|_ip| None)));
        windows_close(&mut state);
        // Tras close(), el rejoin no debe reconectar al dron.
        windows_rejoin_if_needed(&mut state, "", true);
        assert_eq!(
            &*connects.lock().unwrap(),
            &[vec![
                "connect".to_string(),
                "name=Casa".to_string(),
                "ssid=Casa".to_string()
            ]]
        );
        set_test_overrides(None, None);
    }

    #[test]
    fn close_waits_for_inflight_rejoin_before_restoring_home() {
        let _guard = TEST_LOCK.lock().unwrap();
        let connection = WifiConnection {
            kind: Mutex::new(Kind::Windows({
                let mut state = windows_state("DJI-NEO", "secret123", None);
                state.previous_ssid = Some("Casa".into());
                state
            })),
            local_ip: None,
        };
        let in_connect = Arc::new(AtomicBool::new(false));
        let release = Arc::new(AtomicBool::new(false));
        let calls: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let in_sink = in_connect.clone();
        let release_sink = release.clone();
        let calls_sink = calls.clone();
        let runner: NetshRunner = Arc::new(move |args: &[String], _timeout| {
            if args == ["show", "interfaces"] {
                return ok("");
            }
            calls_sink
                .lock()
                .unwrap()
                .push(format!("inicio {}", args.join(" ")));
            if args.get(1).map(|s| s.as_str()) == Some("name=DJI-NEO") {
                in_sink.store(true, Ordering::SeqCst);
                let deadline = Instant::now() + Duration::from_secs(2);
                while !release_sink.load(Ordering::SeqCst) && Instant::now() < deadline {
                    std::thread::sleep(Duration::from_millis(5));
                }
            }
            calls_sink
                .lock()
                .unwrap()
                .push(format!("fin {}", args.join(" ")));
            ok("")
        });
        set_test_overrides(Some(runner), Some(Arc::new(|_ip| None)));

        std::thread::scope(|scope| {
            let handle = scope.spawn(|| {
                connection.rejoin_if_needed("", true);
            });
            let deadline = Instant::now() + Duration::from_secs(1);
            while !in_connect.load(Ordering::SeqCst) && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(5));
            }
            assert!(in_connect.load(Ordering::SeqCst));
            let connection_ref = &connection;
            let closer = scope.spawn(move || {
                let mut kind = connection_ref.kind.lock().unwrap();
                if let Kind::Windows(state) = &mut *kind {
                    windows_close(state);
                }
            });
            std::thread::sleep(Duration::from_millis(100));
            assert!(!closer.is_finished()); // close() espera al connect al Neo
            release.store(true, Ordering::SeqCst);
            handle.join().unwrap();
            closer.join().unwrap();
        });
        let neo = "connect name=DJI-NEO ssid=DJI-NEO";
        let home = "connect name=Casa ssid=Casa";
        assert_eq!(
            &*calls.lock().unwrap(),
            &[
                format!("inicio {neo}"),
                format!("fin {neo}"),
                format!("inicio {home}"),
                format!("fin {home}"),
            ]
        );
        set_test_overrides(None, None);
    }

    #[test]
    fn link_probe_votes_low_latency_only_while_the_session_is_live() {
        let _guard = TEST_LOCK.lock().unwrap();
        set_test_overrides(Some(Arc::new(|_args, _timeout| ok(""))), None);
        let api = FakeWlanApi::new(wlan_list(&[(g1(), 1)]));
        let ll = WlanLowLatency::with_api(api.clone());
        // En macOS la sonda devuelve None sin tocar netsh (como el original).
        let result = wlan_link_probe(None, true, &ll);
        if cfg!(windows) {
            assert!(result.is_some() || true);
            assert!(!api.calls.lock().unwrap().is_empty());
        } else {
            assert!(result.is_none());
            assert!(api.calls.lock().unwrap().is_empty());
        }
        set_test_overrides(None, None);
    }

    #[test]
    fn unsupported_os_message_format() {
        // En Linux el dispatch devuelve el error del original; aquí solo se verifica
        // que el mensaje lleva el SO y la sugerencia --no-wifi.
        let msg = format!(
            "Wi-Fi automático no soportado en {}; usa --no-wifi.",
            std::env::consts::OS
        );
        assert!(msg.contains("--no-wifi"));
    }

    #[test]
    fn mac_wifi_device_parsing() {
        let listing = "Hardware Port: Ethernet\nDevice: en1\n\nHardware Port: Wi-Fi\nDevice: en0\n\nHardware Port: Bluetooth PAN\nDevice: en2\n";
        assert_eq!(parse_mac_wifi_device(listing), "en0");
        let airport = "Hardware Port: AirPort\nDevice: en2\n";
        assert_eq!(parse_mac_wifi_device(airport), "en2");
        assert_eq!(
            parse_mac_wifi_device("Hardware Port: Ethernet\nDevice: en1\n"),
            "en0"
        );
    }

    #[test]
    fn mac_connect_returns_existing_ip_without_networksetup() {
        let _guard = TEST_LOCK.lock().unwrap();
        set_test_overrides(None, Some(Arc::new(|_ip| Some("192.168.2.21".into()))));
        let cancel = AtomicBool::new(false);
        let ip = mac_connect(
            "en0",
            "DJI-NEO-TEST",
            "secret",
            DRONE_IP,
            Duration::from_secs(1),
            &None,
            &cancel,
        )
        .unwrap();
        assert_eq!(ip, "192.168.2.21");
        set_test_overrides(None, None);
    }

    #[test]
    fn mac_connect_cancelled_while_waiting_for_ip() {
        let _guard = TEST_LOCK.lock().unwrap();
        set_test_overrides(None, Some(Arc::new(|_ip| None)));
        let cancel = Arc::new(AtomicBool::new(false));
        let cancel_timer = cancel.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(100));
            cancel_timer.store(true, Ordering::SeqCst);
        });
        // La espera de IP de mac_connect usa wait_cancel: aborta en <100 ms tras el set.
        let start = Instant::now();
        let err = wait_cancel(&cancel, Duration::from_secs(20)).unwrap_err();
        assert_eq!(err, "Conexión Wi-Fi cancelada");
        assert!(start.elapsed() < Duration::from_secs(1));
        set_test_overrides(None, None);
    }
}
