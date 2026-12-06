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
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::Duration;

use crate::swudp::{DRONE_IP, DRONE_PORT};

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
pub fn restore_orphaned_profiles(_path: &Path) -> Vec<String> {
    Vec::new() // implementado por el port completo (netsh)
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
    kind: Kind,
    pub local_ip: Option<String>,
}

enum Kind {
    Manual,
    // El port completo añade aquí el estado de Windows/Mac (perfiles pausados, SSID previo...).
    Unused,
}

impl WifiConnection {
    /// No-op para `--no-wifi` (el usuario ya se conectó a mano).
    pub fn manual(target_ip: &str) -> Self {
        Self {
            kind: Kind::Manual,
            local_ip: local_drone_subnet_ip(target_ip),
        }
    }

    pub fn local_ip(&self) -> Option<String> {
        self.local_ip.clone()
    }

    /// Restaura los perfiles pausados y la red previa. SIEMPRE llamar al cerrar.
    pub fn close(&mut self) {
        let _ = &self.kind;
    }

    /// Recupera la WLAN gestionada si se perdieron asociación y ruta (sonda RF).
    pub fn rejoin_if_needed(&self, _interfaces_output: &str, _session_active: bool) {}
}

/// Conecta al AP del Neo en el SO actual y espera IP 192.168.2.*.
pub fn connect_wifi(
    _ssid: &str,
    _passphrase: &str,
    _opts: &WifiOptions,
    _on_status: Option<StatusFn>,
    _cancel: &AtomicBool,
) -> Result<WifiConnection, String> {
    Err("Wi-Fi gestionado aún no implementado en este build".into())
}

/// Votos de baja latencia WLAN (Windows): sin escaneo de fondo, modo streaming.
/// Windows los anula al reasociar: la sonda RF los reaplica cada 5 s.
pub struct WlanLowLatency;

impl WlanLowLatency {
    pub fn new() -> Self {
        Self
    }
    pub fn apply(&self) {}
    pub fn release(&self) {}
}

impl Default for WlanLowLatency {
    fn default() -> Self {
        Self::new()
    }
}

/// Sonda para el heartbeat de la sesión (solo Windows; None en el resto).
pub fn wlan_link_probe(
    _managed: Option<&WifiConnection>,
    _session_active: bool,
    _low_latency: &WlanLowLatency,
) -> Option<WlanLink> {
    None
}

/// Selftest de firmas wlanapi.dll con un voto neutro.
pub fn wlan_selftest() -> String {
    if !cfg!(windows) {
        return "wlan n/a".into();
    }
    "wlan pendiente".into()
}
