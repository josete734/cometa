//! Línea de comandos de Cometa (parseo a mano, sin clap), como el argparse original.

use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct Args {
    pub demo: bool,
    /// Banco de failsafes en seco (--firefight): motor real sin dron.
    pub firefight: bool,
    /// Decodificación HEVC por software (A/B del hwaccel D3D11VA de Windows).
    pub sw_decode: bool,
    pub ble: bool,
    pub ble_address: Option<String>,
    pub wake_ap: bool,
    pub ssid: String,
    pub psk: String,
    pub no_wifi: bool,
    pub dry: bool,
    pub gain: Option<f64>,
    pub record: Option<PathBuf>,
    pub ip: String,
    pub port: u16,
    pub headless: bool,
    pub selftest: bool,
    /// Lee credenciales Wi-Fi del dron por USB-C (VID 0x2CA3) y sale.
    pub usb: bool,
}

impl Default for Args {
    fn default() -> Self {
        Self {
            demo: false,
            firefight: false,
            sw_decode: false,
            ble: false,
            ble_address: None,
            wake_ap: false,
            ssid: String::new(),
            psk: String::new(),
            no_wifi: false,
            dry: false,
            gain: None,
            record: None,
            ip: "192.168.2.1".into(),
            port: 9003,
            headless: false,
            selftest: false,
            usb: false,
        }
    }
}

pub const HELP: &str = "\
Cometa — controla el DJI Neo 1 y ve vídeo HEVC 1080p en vivo (Legion Go / macOS).

USO: cometa [opciones]

  --ble                 emparejar y obtener SSID/PSK por BLE al arrancar
  --ble-address <dir>   dirección BLE explícita (MAC/UUID)
  --wake-ap             enviar 0x07/0x47 por BLE para despertar el AP
  --ssid <ssid>         SSID del dron (DJI-NEO-XXXX)
  --psk <clave>         contraseña Wi-Fi del dron
  --no-wifi             no tocar la Wi-Fi del SO (ya conectado al dron)
  --dry                 sin efecto: Cometa siempre arranca en SEGURO (se mantiene por compatibilidad)
  --gain <0.1-1.0>      ganancia de sticks (por defecto 0.60 o settings.json)
  --record <fichero>    guardar el stream HEVC crudo en un .hevc
  --ip <ip>             IP del dron (por defecto 192.168.2.1)
  --port <puerto>       puerto UDP (por defecto 9003)
  --demo                HUD con una sesión simulada (sin dron ni Wi-Fi)
  --firefight           banco de failsafes en seco: 5 casos simulados con PASS/FAIL \
                        (sin dron, sin Wi-Fi, sin ventana)
  --sw-decode           decodificación HEVC por software (A/B contra la GPU D3D11VA)
  --headless            sin ventana: sesión y registro por stdout (diagnóstico)
  --selftest            comprueba UDP/vídeo/WLAN y sale
  --usb                 lee credenciales Wi-Fi del dron por USB-C y sale
  --version             versión y sale
  --help                esta ayuda

Variables: COMETA_DEMO_CLOSE=<s> cierra la demo sola; COMETA_SCREENSHOT=<ruta.png>
guarda una captura de la ventana a los ~2 s.";

/// Parsea argv (sin el nombre del programa). Devuelve Err con un mensaje en español.
pub fn parse(args: Vec<String>) -> Result<Args, String> {
    let mut out = Args::default();
    let mut it = args.into_iter();
    while let Some(arg) = it.next() {
        let (name, inline) = match arg.split_once('=') {
            Some((n, v)) if n.starts_with("--") => (n.to_string(), Some(v.to_string())),
            _ => (arg.clone(), None),
        };
        let value = |it: &mut std::vec::IntoIter<String>| -> Result<String, String> {
            if let Some(v) = inline.clone() {
                return Ok(v);
            }
            it.next().ok_or_else(|| format!("falta el valor de {name}"))
        };
        match name.as_str() {
            "--demo" => out.demo = true,
            "--firefight" => out.firefight = true,
            "--sw-decode" => out.sw_decode = true,
            "--ble" => out.ble = true,
            "--ble-address" => out.ble_address = Some(value(&mut it)?),
            "--wake-ap" => out.wake_ap = true,
            "--ssid" => out.ssid = value(&mut it)?,
            "--psk" => out.psk = value(&mut it)?,
            "--no-wifi" => out.no_wifi = true,
            "--dry" => out.dry = true,
            "--gain" => {
                let raw = value(&mut it)?;
                let g: f64 = raw
                    .parse()
                    .map_err(|_| format!("--gain no es un número: {raw}"))?;
                if !g.is_finite() {
                    return Err("--gain debe ser un número finito".into());
                }
                out.gain = Some(g.clamp(0.1, 1.0));
            }
            "--record" => out.record = Some(PathBuf::from(value(&mut it)?)),
            "--ip" => out.ip = value(&mut it)?,
            "--port" => {
                let raw = value(&mut it)?;
                out.port = raw
                    .parse()
                    .map_err(|_| format!("--port no es un puerto válido: {raw}"))?;
            }
            "--headless" => out.headless = true,
            "--selftest" => out.selftest = true,
            "--usb" => out.usb = true,
            other => return Err(format!("opción desconocida: {other} (mira --help)")),
        }
    }
    Ok(out)
}

/// Para tests: separa una línea de comandos en palabras.
#[cfg(test)]
pub fn split(line: &str) -> Vec<String> {
    line.split_whitespace().map(|s| s.to_string()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_flags_and_values() {
        let a = parse(split(
            "--ble --dry --ssid DJI-NEO-1234 --psk secreta --gain 0.9 --port 9100",
        ))
        .unwrap();
        assert!(a.ble && a.dry);
        assert_eq!(a.ssid, "DJI-NEO-1234");
        assert_eq!(a.psk, "secreta");
        assert_eq!(a.gain, Some(0.9));
        assert_eq!(a.port, 9100);
    }

    #[test]
    fn parses_inline_value_and_clamps_gain() {
        let a = parse(split("--ip=10.0.0.2 --gain=5")).unwrap();
        assert_eq!(a.ip, "10.0.0.2");
        assert_eq!(a.gain, Some(1.0));
    }

    #[test]
    fn parses_sw_decode_flag() {
        assert!(!parse(split("--dry")).unwrap().sw_decode);
        assert!(parse(split("--dry --sw-decode")).unwrap().sw_decode);
    }

    #[test]
    fn rejects_unknown_and_missing_values() {
        assert!(parse(split("--nope")).is_err());
        assert!(parse(split("--ssid")).is_err());
        assert!(parse(split("--gain abc")).is_err());
    }
}
