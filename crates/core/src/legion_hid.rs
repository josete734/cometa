//! Diagnóstico del mando de la Legion Go por su interfaz HID de fabricante (solo lectura).
//!
//! Port de `ally_neo/legion_hid.py`. El mando de la Legion llega a Windows dos veces:
//! como mando XInput (lo que usa Cometa para volar) y por una interfaz propia de Lenovo
//! (usage page 0xFFA0, VID 17EF, PID 61Ex) que informa siempre de los sticks, también
//! cuando Legion Space o el firmware los tienen haciendo de ratón/teclado y XInput llega
//! a cero. Comparar las dos dice si el mando está roto o «mudo» (MANDO MUDO).
//!
//! Mapa de bytes: observación de un informe en reposo + proyecto hhd. NUNCA es entrada
//! de vuelo.

#[cfg(windows)]
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

#[cfg(windows)]
use hidapi::HidApi;
/// Desviación del centro (0x80) que cuenta como «lo está moviendo»: un 31 %.
pub const MOVE_THRESHOLD: u8 = 0x28;
/// Movimiento sostenido con XInput a cero antes de avisar (s).
pub const MUTE_AFTER_S: f64 = 0.5;
/// El aviso sigue este rato tras soltar: da tiempo a leerlo (s).
pub const MUTE_HOLD_S: f64 = 10.0;

/// ID de informe → byte de ls_x (siguen ls_y, rs_x, rs_y).
const STICKS_AT: &[(u8, usize)] = &[(0x04, 12), (0x74, 14)];

/// `(ls_x, ls_y, rs_x, rs_y)` en crudo, centro 0x80; `None` si no es un informe conocido.
pub fn parse_sticks(data: &[u8]) -> Option<[u8; 4]> {
    let at = STICKS_AT
        .iter()
        .find(|(id, _)| data.first() == Some(id))
        .map(|&(_, at)| at)?;
    let s = data.get(at..at + 4)?;
    Some([s[0], s[1], s[2], s[3]])
}

/// Página de uso de la interfaz de fabricante de Lenovo.
#[cfg(windows)]
const VENDOR_PAGE: u16 = 0xFFA0;
/// ¿Algún stick desviado más que el umbral? (la deriva no cuenta).
pub fn sticks_moved(data: &[u8]) -> bool {
    parse_sticks(data).is_some_and(|s| s.iter().any(|&v| v.abs_diff(0x80) > MOVE_THRESHOLD))
}

/// «Mudo»: los sticks se mueven según el HID y XInput sigue a cero.
#[derive(Default)]
pub struct MuteWatch {
    since: Option<Instant>,
    until: Option<Instant>,
}

impl MuteWatch {
    pub fn update(&mut self, hid_moved: bool, xinput_idle: bool, now: Instant) -> bool {
        if !xinput_idle {
            self.since = None;
            self.until = None;
            return false;
        }
        if hid_moved {
            let since = *self.since.get_or_insert(now);
            if now.duration_since(since).as_secs_f64() >= MUTE_AFTER_S {
                self.until = Some(now + std::time::Duration::from_secs_f64(MUTE_HOLD_S));
            }
        } else {
            self.since = None;
        }
        self.until.is_some_and(|t| now < t)
    }
}

/// Última vez (ms monotónicos) que el HID vio un stick movido; 0 = nunca.
/// Solo se toca desde el hilo lector (Windows) y se lee desde la UI.
#[cfg(windows)]
static LAST_MOVE_MONO: AtomicU64 = AtomicU64::new(0);

#[cfg(windows)]
fn note_move(ms: u64) {
    LAST_MOVE_MONO.store(ms.max(1), Ordering::Relaxed);
}

/// ¿Se movió algún stick en los últimos `window_s` segundos?
/// Sin hilo HID disponible devuelve siempre `false` (igual que el original).
#[cfg(windows)]
pub fn moved_recently(window_s: f64) -> bool {
    let ms = LAST_MOVE_MONO.load(Ordering::Relaxed);
    if ms == 0 {
        return false;
    }
    let now = mono_ms();
    now.saturating_sub(ms) <= (window_s * 1000.0) as u64
}

#[cfg(not(windows))]
pub fn moved_recently(_window_s: f64) -> bool {
    false
}

#[cfg(windows)]
fn mono_ms() -> u64 {
    use std::sync::OnceLock;
    static BASE: OnceLock<Instant> = OnceLock::new();
    let base = BASE.get_or_init(Instant::now);
    base.elapsed().as_millis() as u64
}

/// Estado para `--selftest` y MENÚ → MANDO (se abre y se cierra, sin leer).
pub fn status_line() -> String {
    #[cfg(windows)]
    {
        match open_vendor_interface() {
            Ok(Some((device, size))) => {
                drop(device);
                format!("HID Legion: interfaz de {size} bytes")
            }
            Ok(None) => "HID Legion: sin interfaz".into(),
            Err(e) => format!("HID Legion: error {e}"),
        }
    }
    #[cfg(not(windows))]
    {
        "HID Legion: n/d".into()
    }
}

/// Arranca el hilo lector de la interfaz de fabricante (solo Windows).
#[cfg(windows)]
pub fn spawn_reader() -> std::thread::JoinHandle<()> {
    std::thread::Builder::new()
        .name("legion-hid".into())
        .spawn(|| loop {
            match read_until_gone() {
                Ok(()) => {}
                Err(e) => log_status(&format!("error: {e}")),
            }
            std::thread::sleep(std::time::Duration::from_secs(5));
        })
        .expect("hilo HID")
}

// Estado textual del lector, sin dependencias: el hilo escribe y la UI lee.
#[cfg(windows)]
mod reader_status {
    use std::sync::Mutex;

    static TEXT: Mutex<Vec<u8>> = Mutex::new(Vec::new());

    pub fn set(s: &str) {
        if let Ok(mut t) = TEXT.lock() {
            t.clear();
            t.extend_from_slice(s.as_bytes());
        }
    }

    pub fn get() -> String {
        TEXT.lock()
            .map(|t| String::from_utf8_lossy(&t).into_owned())
            .unwrap_or_default()
    }
}

#[cfg(windows)]
fn log_status(s: &str) {
    reader_status::set(s);
}

/// Estado textual actual (para MENÚ → MANDO).
#[cfg(windows)]
pub fn status_text() -> String {
    reader_status::get()
}

#[cfg(not(windows))]
pub fn status_text() -> String {
    "no disponible".into()
}

/// Lee informes hasta que la interfaz desaparece (mando desconectado o suspensión).
#[cfg(windows)]
fn read_until_gone() -> Result<(), String> {
    let Some((device, _size)) = open_vendor_interface()? else {
        log_status("sin interfaz");
        return Ok(());
    };
    let mut buf = [0u8; 256];
    loop {
        match device.read_timeout(&mut buf, 2000) {
            Ok(0) => {
                // Sin informe en 2 s: seguir esperando, la interfaz sigue abierta.
                continue;
            }
            Ok(n) => {
                let data = &buf[..n];
                if parse_sticks(data).is_some() {
                    log_status(&format!("leyendo (informe 0x{:02X})", data[0]));
                } else {
                    log_status("informe desconocido");
                }
                if sticks_moved(data) {
                    note_move(mono_ms());
                }
            }
            Err(hidapi::HidError::HidApiError { .. }) => {
                // ReadFile falló: p. ej. el mando se fue. Reabrir.
                log_status("lectura interrumpida");
                return Ok(());
            }
            Err(e) => return Err(e.to_string()),
        }
    }
}

/// Abre la interfaz 0xFFA0 de un mando Lenovo 17EF:61Ex.
/// Devuelve `(dispositivo, tamaño del informe)`, o `None` si no existe (otro PC).
#[cfg(windows)]
fn open_vendor_interface() -> Result<Option<(hidapi::HidDevice, usize)>, String> {
    let api = HidApi::new().map_err(|e| e.to_string())?;
    for device in api.device_list() {
        if device.vendor_id() != 0x17EF || device.product_id() & 0xFFF0 != 0x61E0 {
            continue;
        }
        let Ok(handle) = device.open_device(&api) else {
            continue;
        };
        let Ok(info) = handle.get_device_info() else {
            continue;
        };
        if info.usage_page() == VENDOR_PAGE && info.max_input_report_size() > 0 {
            let size = info.max_input_report_size() as usize;
            return Ok(Some((handle, size)));
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    // Informe real en reposo (Legion Go, PID 61EB, firmware con ID 0x04), 64 bytes.
    fn rest_04() -> Vec<u8> {
        let mut v = Vec::from([
            0x04, 0x00, 0xa1, 0x64, 0x04, 0x64, 0x04, 0x01, 0x01, 0x01, 0x02, 0x02, 0x7f, 0x80,
            0x81, 0x80, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01, 0x80,
        ]);
        v.resize(64, 0);
        v
    }

    fn with(base: &[u8], at: usize, value: u8) -> Vec<u8> {
        let mut v = base.to_vec();
        v[at] = value;
        v
    }

    #[test]
    fn rest_report_parses_to_centered_sticks() {
        assert_eq!(parse_sticks(&rest_04()), Some([0x7F, 0x80, 0x81, 0x80]));
        assert!(!sticks_moved(&rest_04()));
    }

    #[test]
    fn a_deflected_stick_counts_as_movement_but_drift_does_not() {
        let base = rest_04();
        assert!(sticks_moved(&with(&base, 12, 0xFF))); // izquierdo a tope en X
        assert!(sticks_moved(&with(&base, 15, 0x10))); // derecho a tope en Y
        assert!(!sticks_moved(&with(&base, 13, 0x80 + MOVE_THRESHOLD))); // en el umbral
    }

    #[test]
    fn old_firmware_report_0x74_carries_the_sticks_two_bytes_later() {
        let mut old = vec![
            0x74, 0, 0, 0, 0, 100, 0, 100, 0, 0, 0, 0, 0, 0, 0x80, 0x80, 0xFF, 0x80,
        ];
        old.resize(64, 0);
        assert_eq!(parse_sticks(&old), Some([0x80, 0x80, 0xFF, 0x80]));
        assert!(sticks_moved(&old));
    }

    #[test]
    fn unknown_or_short_reports_are_ignored() {
        assert_eq!(parse_sticks(&[]), None);
        assert_eq!(parse_sticks(&[0x04, 0, 0]), None);
        let u = [0x09]
            .iter()
            .chain(&vec![0xFFu8; 63])
            .cloned()
            .collect::<Vec<_>>();
        assert_eq!(parse_sticks(&u), None);
        assert!(!sticks_moved(&u));
    }

    #[test]
    fn mute_needs_half_a_second_of_hid_movement_with_xinput_at_zero() {
        let mut w = MuteWatch::default();
        assert!(!w.update(true, true, Instant::now()));
        let t = Instant::now();
        assert!(!w.update(true, true, t + Duration::from_millis(400)));
        assert!(w.update(true, true, t + Duration::from_millis(500)));
    }

    #[test]
    fn mute_never_triggers_while_xinput_follows_the_sticks() {
        let mut w = MuteWatch::default();
        let t = Instant::now();
        for i in 0..40 {
            assert!(!w.update(true, false, t + Duration::from_millis(100 * i)));
        }
    }

    #[test]
    fn mute_stays_readable_after_release_and_clears_when_xinput_moves() {
        let mut w = MuteWatch::default();
        let t0 = Instant::now();
        w.update(true, true, t0);
        assert!(w.update(true, true, t0 + Duration::from_secs(1)));
        assert!(w.update(false, true, t0 + Duration::from_secs(5))); // suelta: el aviso sigue
        assert!(!w.update(
            false,
            true,
            t0 + Duration::from_secs_f64(1.0 + MUTE_HOLD_S + 0.1)
        ));
        let t30 = Instant::now();
        w.update(true, true, t30);
        assert!(w.update(true, true, t30 + Duration::from_secs(1)));
        assert!(!w.update(true, false, t30 + Duration::from_millis(31_100)));
    }
}
