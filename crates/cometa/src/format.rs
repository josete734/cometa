//! Lógica pura de la interfaz (sin dibujar): estado del enlace, checklist, tamaño del
//! vídeo, ejes del teclado y vista de sticks. Portado de `display.py` y testeable.

use std::collections::HashSet;

use cometa_core::flight::CH_CENTER;
use cometa_core::session::{Snapshot, Stage};
use cometa_core::settings::Settings;
use cometa_core::sticks::GamepadReading;
use egui::Key;

use crate::theme::Tone;

pub const LINK_STAGES: [Stage; 4] = [Stage::Connecting, Stage::Init, Stage::Engaging, Stage::Live];

pub const FLOW_STAGES: [&str; 11] = [
    "ble_scan",
    "ble_connect",
    "ble_pair",
    "ble_retry",
    "ble_button",
    "ble_approved",
    "ble_creds",
    "ble_done",
    "wifi",
    "connecting",
    "retry",
];

pub fn in_link(stage: Stage) -> bool {
    LINK_STAGES.contains(&stage)
}

pub fn driver_badge(method: &str, simulated: bool) -> &'static str {
    if simulated {
        return "DEMO";
    }

    match method {
        "ble" | "wifi" | "udp" => "DJI NEO",
        "crsf" => "ELRS",
        "msp" => "BETAFLIGHT",
        "mavlink" => "MAVLINK",
        "" => "SIN DRON",
        _ => "ENLACE",
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckState {
    Ok,
    Info,
    Warn,
    Pending,
}

impl CheckState {
    pub fn color(self) -> egui::Color32 {
        use crate::theme::*;
        match self {
            CheckState::Ok => GRN,
            CheckState::Info => ACCENT,
            CheckState::Warn => AMB,
            CheckState::Pending => MUT,
        }
    }
}

/// (título, tono, texto) del estado del enlace, en lenguaje de piloto.
pub fn connection_summary(
    snap: Option<&Snapshot>,
    banner_stage: &str,
    banner_text: &str,
    video_live: bool,
    fps: f32,
) -> (String, Tone, String) {
    if banner_stage == "demo" {
        return (
            "DEMO · SIN DRON".into(),
            Tone::Info,
            "Sesión simulada, sin dron real".into(),
        );
    }
    if let Some(s) = snap {
        if s.stage == Stage::Error {
            let text = if s.error.is_empty() {
                s.status_text.clone()
            } else {
                s.error.clone()
            };
            return ("ERROR".into(), Tone::Danger, text);
        }
        // CRSF no usa Wi-Fi, ni negocia vídeo o autoridad de control.
        if s.method == "crsf" {
            return match s.stage {
                Stage::Live => ("ELRS · DATOS".into(), Tone::Ok, s.status_text.clone()),
                Stage::Disconnected => ("SIN ENLACE".into(), Tone::Quiet, s.status_text.clone()),
                _ => (
                    "ESPERANDO ELRS".into(),
                    Tone::Info,
                    "Esperando datos del módulo serie".into(),
                ),
            };
        }
        if s.stage == Stage::Live {
            let age = s.link_age_s.unwrap_or(0.0);
            if age > 4.0 {
                return (
                    "ENLACE PERDIDO".into(),
                    Tone::Danger,
                    format!("Sin datos {age:.0} s · sticks a neutro"),
                );
            }
            if !s.control_ready() {
                return (
                    "DRON NO LISTO".into(),
                    Tone::Warn,
                    "Hay transporte, pero falta el enlace Wi-Fi del dron o datos. Reempareja si persiste."
                        .into(),
                );
            }
            if video_live {
                return (
                    "EN VIVO".into(),
                    Tone::Ok,
                    format!("Enlace {:.0} ms · vídeo {fps:.0} fps", age * 1000.0),
                );
            }
            return (
                "CONTROL LISTO".into(),
                Tone::Info,
                "Telemetría recibida; esperando vídeo".into(),
            );
        }
    }
    if let Some(s) = snap {
        if in_link(s.stage) {
            return ("CONECTANDO".into(), Tone::Info, s.status_text.clone());
        }
    }
    if banner_stage == "ble_button" {
        return (
            "PULSA EL BOTÓN DEL NEO".into(),
            Tone::Warn,
            "Mantenlo pulsado 2-3 s, hasta que parpadeen sus LED.\n\
             Cometa espera hasta 35 s y sigue sola en cuanto el dron lo confirme."
                .into(),
        );
    }
    if FLOW_STAGES.contains(&banner_stage) {
        return ("CONECTANDO".into(), Tone::Info, banner_text.to_string());
    }
    if banner_stage == "error" {
        return ("ERROR".into(), Tone::Danger, banner_text.to_string());
    }
    (
        "SIN ENLACE".into(),
        Tone::Quiet,
        "Elige el dron y pulsa CONECTAR".into(),
    )
}

/// Versión corta para el chip de la barra superior.
pub fn chip_summary(title: &str, snap: Option<&Snapshot>, banner_stage: &str, fps: f32) -> String {
    let age = snap.and_then(|s| s.link_age_s).unwrap_or(0.0);
    match title {
        "PULSA EL BOTÓN DEL NEO" => "PULSA EL BOTÓN".into(),
        "CONECTANDO" => {
            let stage = if FLOW_STAGES.contains(&banner_stage) {
                banner_stage
            } else {
                "connecting"
            };
            match stage {
                "ble_scan" => "Buscando por Bluetooth",
                "ble_connect" => "Conectando Bluetooth",
                "ble_pair" => "Emparejando",
                "ble_retry" => "Reintentando Bluetooth",
                "ble_button" => "En el Neo, ahora",
                "ble_approved" => "Emparejado",
                "ble_creds" => "Leyendo su Wi-Fi",
                "ble_done" => "Bluetooth listo",
                "wifi" => "Entrando en su Wi-Fi",
                "retry" => "Reintentando",
                _ => "Abriendo el enlace",
            }
            .to_string()
        }
        "DEMO · SIN DRON" => "Sesión simulada".into(),
        "ELRS · DATOS" => "Telemetría ELRS".into(),
        "ESPERANDO ELRS" => "Esperando ELRS".into(),
        "ERROR" => "Toca para ver el detalle".into(),
        "ENLACE PERDIDO" => format!("Sin datos hace {age:.0} s"),
        "DRON NO LISTO" => "Faltan enlace o datos".into(),
        "EN VIVO" => format!("{:.0} ms · {fps:.0} fps", age * 1000.0),
        "CONTROL LISTO" => "Esperando el vídeo".into(),
        "SIN ENLACE" => "Toca para conectar".into(),
        other => other.to_string(),
    }
}

/// Etapas del enlace: BLE → WI-FI → UDP → WLM → VÍDEO.
pub fn pipeline_states(
    snap: Option<&Snapshot>,
    banner_stage: &str,
    video_live: bool,
) -> [(&'static str, bool); 5] {
    let in_linkage = snap.map(|s| in_link(s.stage)).unwrap_or(false);
    let after_udp = snap
        .map(|s| matches!(s.stage, Stage::Init | Stage::Engaging | Stage::Live))
        .unwrap_or(false);
    let method = snap.map(|s| s.method.as_str()).unwrap_or("");
    let ble_ready = matches!(banner_stage, "ble_approved" | "ble_creds" | "ble_done")
        || (method == "ble" && in_linkage);
    let wifi = matches!(banner_stage, "wifi" | "connecting") || after_udp;
    let wlm = snap.map(|s| !s.serial_hex.is_empty()).unwrap_or(false);
    [
        ("BLE", ble_ready),
        ("WI-FI", wifi),
        ("UDP", after_udp),
        ("WLM", wlm),
        ("VÍDEO", video_live),
    ]
}

/// Antes del primer paso no hay índice anterior. Cuando todos han terminado,
/// no queda ningún paso activo. Wi-Fi y UDP pueden saltarse Bluetooth.
pub fn next_link_step(stages: &[(&str, bool)]) -> Option<usize> {
    let next = stages.iter().rposition(|(_, ok)| *ok).map_or(0, |i| i + 1);
    (next < stages.len()).then_some(next)
}

#[cfg(test)]
#[test]
fn link_progress_starts_empty_and_can_skip_bluetooth() {
    let mut stages = pipeline_states(None, "idle", false);
    assert_eq!(next_link_step(&stages), Some(0));
    stages[1].1 = true;
    assert_eq!(next_link_step(&stages), Some(2));
    stages[4].1 = true;
    assert_eq!(next_link_step(&stages), None);
}

/// Checklist de prevuelo en vivo (8 filas) con su estado.
pub fn checklist_items(snap: Option<&Snapshot>, banner_stage: &str) -> Vec<(String, CheckState)> {
    let states = pipeline_states(snap, banner_stage, false);
    let auth = snap.and_then(|s| s.authority);
    let video_ok = snap.map(|s| s.video_synced).unwrap_or(false);
    let out = vec![
        (
            "Enciende el Neo y espera el autochequeo".to_string(),
            CheckState::Info,
        ),
        (
            "Bluetooth autorizado".to_string(),
            if states[0].1 {
                CheckState::Ok
            } else {
                CheckState::Pending
            },
        ),
        (
            "Wi-Fi del dron unido".to_string(),
            if states[1].1 {
                CheckState::Ok
            } else {
                CheckState::Pending
            },
        ),
        (
            "Enlace de datos (UDP) abierto".to_string(),
            if states[2].1 {
                CheckState::Ok
            } else {
                CheckState::Pending
            },
        ),
        (
            "Telemetría recibida".to_string(),
            if states[3].1 {
                CheckState::Ok
            } else {
                CheckState::Pending
            },
        ),
        (
            "Control concedido".to_string(),
            match auth {
                Some(cometa_core::flight::LinkState::Granted) => CheckState::Ok,
                Some(cometa_core::flight::LinkState::Denied) => CheckState::Warn,
                None => CheckState::Pending,
            },
        ),
        (
            "Vídeo HEVC en vivo".to_string(),
            if video_ok {
                CheckState::Ok
            } else {
                CheckState::Pending
            },
        ),
    ];
    out
}

/// Guía de recuperación de arranque en frío (a los 6 s sin control).
pub fn cold_recovery_required(snap: Option<&Snapshot>) -> bool {
    let Some(s) = snap else { return false };
    s.method != "crsf"
        && s.stage == Stage::Live
        && !s.control_ready()
        && !s.flew_this_session
        && s.session_age_s.unwrap_or(0.0) >= 6.0
}

pub fn cold_recovery_steps(no_ip: bool) -> Vec<(String, CheckState)> {
    if no_ip {
        // «No se obtuvo IP»: la Wi-Fi del dron no da dirección → receta SOLO UDP.
        return vec![
            (
                "1. El equipo ya está en la Wi-Fi del dron".to_string(),
                CheckState::Info,
            ),
            (
                "2. Pulsa SOLO UDP (no reintentes Bluetooth)".to_string(),
                CheckState::Warn,
            ),
            (
                "3. Si no hay IP 192.168.2.x: olvida la red del Neo y vuelve a unirte".to_string(),
                CheckState::Info,
            ),
            (
                "4. Apaga Wi-Fi y Bluetooth del móvil".to_string(),
                CheckState::Info,
            ),
            (
                "5. Si sigue sin IP, reinicia el Neo y espera 20 s".to_string(),
                CheckState::Info,
            ),
        ];
    }
    vec![
        (
            "1. Apaga Wi-Fi y Bluetooth del móvil".to_string(),
            CheckState::Info,
        ),
        (
            "2. Pulsa REINTENTAR BLUETOOTH".to_string(),
            CheckState::Warn,
        ),
        (
            "3. Mantén el botón del Neo 2-3 s si lo pide".to_string(),
            CheckState::Info,
        ),
        (
            "4. Si vuelve a fallar, reinicia el Neo y espera 20 s".to_string(),
            CheckState::Info,
        ),
    ]
}

/// Aviso central del HUD por prioridad: (texto, tono, ¿enlace perdido?).
pub fn warning_message(snap: Option<&Snapshot>, batt_land_soc: u8) -> (String, Tone, bool) {
    let Some(s) = snap else {
        return (String::new(), Tone::Danger, false);
    };
    let soc = s.batt.map(|b| b.soc).unwrap_or(100);
    let flying = s.osd.as_ref().map(|o| o.motors_running()).unwrap_or(false);
    let sats = s.osd.as_ref().map(|o| o.sats as i32);
    let lost = s.stage == Stage::Live && s.link_age_s.unwrap_or(0.0) > 4.0;
    if !lost {
        if let Some(osd) = &s.osd {
            if osd.start_fail_reason != 0 {
                return (
                    format!("PREVUELO: {}", osd.start_fail_text()),
                    Tone::Danger,
                    false,
                );
            }
        }
    }
    if s.landing_active {
        if s.awaiting_neutral {
            return (
                "ATERRIZANDO — centra sticks 0,25 s; después, gas arriba cancela".into(),
                Tone::Warn,
                false,
            );
        }
        return (
            "ATERRIZANDO — throttle arriba para cancelar".into(),
            Tone::Warn,
            false,
        );
    }
    if lost {
        return (
            format!(
                "ENLACE PERDIDO · sin datos {:.0} s — el dron aplicará su propia acción (sin verificar)",
                s.link_age_s.unwrap_or(0.0)
            ),
            Tone::Danger,
            true,
        );
    }
    let mode = s.osd.as_ref().map(|o| o.flyc_state_name());
    let asked = s.pilot_descent_age_s.map(|a| a < 5.0).unwrap_or(false);
    if let Some(mode) = &mode {
        if ["AutoLanding", "AttiLanding", "FORCE_LANDING"].contains(&mode.as_str()) && !asked {
            return (format!("DRON ATERRIZANDO (modo {mode})"), Tone::Warn, false);
        }
        if mode == "GoHome" && !asked {
            return ("DRON VOLVIENDO A CASA".into(), Tone::Warn, false);
        }
    }
    if flying {
        if let Some(timeout) = s.descent_timeout_age_s {
            if timeout < 10.0 {
                return (
                    "DESCENSO SIN TERMINAR — motores en marcha: baja con el stick".into(),
                    Tone::Warn,
                    false,
                );
            }
        }
    }
    if s.awaiting_neutral && !s.dry {
        let culprit = &s.neutral_culprit;
        if !culprit.is_empty() {
            return (
                format!(
                    "{} — 0,25 s en neutro para activar los controles",
                    culprit.to_uppercase()
                ),
                Tone::Warn,
                false,
            );
        }
        return (
            "CENTRA STICKS Y SUELTA BOTONES — 0,25 s para activar los controles".into(),
            Tone::Warn,
            false,
        );
    }
    if s.batt.is_some() && soc <= batt_land_soc.saturating_add(5) {
        return (
            format!(
                "BATERÍA BAJA {soc}% — {}",
                if flying {
                    "aterriza"
                } else {
                    "carga antes de volar"
                }
            ),
            Tone::Danger,
            false,
        );
    }
    if flying && s.batt.is_some() && soc <= batt_land_soc.saturating_add(15) {
        return (
            format!("BATERÍA {soc}% — ve pensando en volver"),
            Tone::Warn,
            false,
        );
    }
    if flying {
        if let Some(sats) = sats {
            if sats < 6 {
                return (
                    format!("GPS DÉBIL · {sats} sat — sin posición fija, RTH puede fallar"),
                    Tone::Warn,
                    false,
                );
            }
        }
    }
    if s.stage == Stage::Live && !s.dry && !s.pad_connected {
        return (
            "SIN MANDO — sticks a neutro (teclado activo)".into(),
            Tone::Warn,
            false,
        );
    }
    if s.dry && flying {
        return (
            "SEGURO ACTIVO CON MOTORES EN MARCHA — pulsa ATERRIZAR".into(),
            Tone::Warn,
            false,
        );
    }
    (String::new(), Tone::Danger, false)
}

/// Tamaño al que pedir el frame al decodificador: una sola pasada de escalado.
/// `None` = se queda al tamaño nativo.
pub fn video_target_size(w: u32, h: u32, cw: u32, ch: u32, fill: bool) -> Option<(u32, u32)> {
    if w == 0 || h == 0 || cw == 0 || ch == 0 {
        return None;
    }
    let scale = if fill {
        (cw as f64 / w as f64).max(ch as f64 / h as f64)
    } else {
        (cw as f64 / w as f64).min(ch as f64 / h as f64)
    };
    let scale = scale.min(2.0);
    let tw = ((w as f64 * scale).round() as u32).max(1);
    let th = ((h as f64 * scale).round() as u32).max(1);
    if tw.abs_diff(w) <= 2 && th.abs_diff(h) <= 2 {
        return None;
    }
    Some((tw, th))
}

/// Ejes del teclado de respaldo [lx, ly, rx, ry, gimbal] (Modo 2).
pub fn keyboard_axes(keys: &HashSet<Key>) -> [f64; 5] {
    let on = |k: Key| keys.contains(&k);
    let lx = f64::from(on(Key::D)) - f64::from(on(Key::A));
    let ly = f64::from(on(Key::W)) - f64::from(on(Key::S));
    let rx = f64::from(on(Key::ArrowRight)) - f64::from(on(Key::ArrowLeft));
    let ry = f64::from(on(Key::ArrowUp)) - f64::from(on(Key::ArrowDown));
    let gimbal = f64::from(on(Key::E)) - f64::from(on(Key::Q));
    [lx, ly, rx, ry, gimbal]
}

/// Qué pinta el bloque MANDO: (lx, ly, rx, ry), (título, tono) y (detalle, tono).
pub fn sticks_view(
    snap: Option<&Snapshot>,
    pad: Option<&GamepadReading>,
    keys: [f64; 5],
    mute: bool,
) -> ([f64; 4], (String, Tone), (String, Tone)) {
    let phys = match pad {
        Some(p) => [p.lx, p.ly, p.rx, p.ry],
        None => [keys[0], keys[1], keys[2], keys[3]],
    };
    if mute {
        return (
            phys,
            ("MANDO MUDO".into(), Tone::Warn),
            ("mira MENÚ → MANDO".into(), Tone::Warn),
        );
    }
    let head = if pad.is_some() {
        ("MANDO".to_string(), Tone::Quiet)
    } else {
        ("SIN MANDO".to_string(), Tone::Warn)
    };
    if let Some(s) = snap {
        if in_link(s.stage) {
            if s.dry {
                return (phys, head, ("no van al dron".into(), Tone::Info));
            }
            if s.awaiting_neutral {
                return (phys, head, ("centra los sticks".into(), Tone::Warn));
            }
            let [roll, pitch, throttle, yaw] = s.last_sticks;
            let sent = [yaw, throttle, roll, pitch].map(|v| (v as f64 - CH_CENTER as f64) / 660.0);
            return (sent, head, ("sticks al dron".into(), Tone::Quiet));
        }
    }
    (
        phys,
        head,
        if pad.is_some() {
            ("sticks del mando".into(), Tone::Quiet)
        } else {
            ("teclado".into(), Tone::Quiet)
        },
    )
}

/// Texto de una celda de telemetría: sin dato es «—», nunca un cero inventado.
pub fn format_cell(value: Option<&str>) -> String {
    match value {
        None => "—".into(),
        Some(v) => v.to_string(),
    }
}

/// Línea de diagnóstico del mando (ranura, otras ranuras, quién lo retiene).
pub fn pad_diagnostics(slot: Option<u8>, others: &[u8], hogs: &[String]) -> String {
    let mut parts = vec![match slot {
        Some(s) => format!("conectado (ranura XInput {s})"),
        None => "no detectado".into(),
    }];
    if !others.is_empty() {
        parts.push(format!(
            "otras ranuras: {}",
            others
                .iter()
                .map(|s| s.to_string())
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    if !hogs.is_empty() {
        parts.push(format!("lo retiene: {}", hogs.join(", ")));
    }
    parts.join(" · ")
}

/// Modo de vuelo acortado para el chip de la barra.
pub fn mode_chip(snap: Option<&Snapshot>) -> String {
    let Some(s) = snap else {
        return "NORMAL · 60%".into();
    };
    let gain = (s.gain * 100.0).round() as i64;
    format!(
        "{} · {gain}%",
        if s.sport_mode { "SPORT" } else { "NORMAL" }
    )
}

// ---------------------------------------------------------------------------
// Tanda A: salud del enlace y prevuelo bloqueante
// ---------------------------------------------------------------------------

/// Motivo por el que NO se debe despegar (None = prevuelo OK).
/// Solo información disponible: si falta un dato, no se inventa un OK.
/// Prevuelo con los ajustes por defecto (tests y llamantes sin Settings).
#[cfg_attr(not(test), allow(dead_code))]
pub fn preflight_block(snap: &Snapshot) -> Option<String> {
    preflight_block_with_options(snap, false, &Settings::default())
}

/// Variante con el modo explícito VUELO SIN GPS. Solo se saltan los requisitos
/// de posición: batería, enlace, neutral, SEGURO y mando siguen bloqueando.
/// Los umbrales salen de Settings, igual que en el driver (no constantes locales).
pub fn preflight_block_with_options(
    snap: &Snapshot,
    allow_no_gps: bool,
    settings: &Settings,
) -> Option<String> {
    if snap.dry {
        return Some("SEGURO activo: quítalo para despegar".into());
    }
    if snap.awaiting_neutral {
        return Some("Centra sticks y suelta botones (0,25 s de neutro)".into());
    }
    if !snap.control_ready() {
        return Some("Falta enlace Wi-Fi del dron o telemetría reciente".into());
    }
    let osd = snap.osd.as_ref()?;
    let need = settings.gps_takeoff_min;
    let stable_s = settings.gps_stable_s.ceil() as u32;
    if let Some(b) = &snap.batt {
        if b.soc <= settings.batt_land_soc {
            return Some(format!("Batería {}% demasiado baja para despegar", b.soc));
        }
    }
    // Home point y GPS son requisitos del Neo (RTH por GPS). Un FC MSP/MAVLink
    // vuela en acro/angle sin GPS: exigírselos dejaba DESPEGAR bloqueado para
    // siempre.
    let gps_dron = !allow_no_gps && !matches!(snap.method.as_str(), "msp" | "mavlink");
    if gps_dron {
        if let Some(home) = &snap.home {
            if !home.homepoint_set {
                return Some("Sin home point: despega solo si no necesitas RTH".into());
            }
        } else {
            return Some("Sin home point: despega solo si no necesitas RTH".into());
        }
    }
    // Los gates de GPS solo aplican a un dron que depende de GPS para volver.
    if gps_dron && osd.sats < 6 {
        return Some(format!(
            "GPS débil ({} satélites): el RTH puede fallar",
            osd.sats
        ));
    }
    if gps_dron && osd.sats < need {
        return Some(format!(
            "GPS débil · {} de {need} satélites · {stable_s} s de estabilidad",
            osd.sats
        ));
    }
    if gps_dron && snap.gps_streak_s < stable_s {
        return Some(format!(
            "GPS inestable · {} de {stable_s} s",
            snap.gps_streak_s
        ));
    }
    if let Some(h) = &snap.link_health {
        if h.quality == cometa_core::link_health::LinkQuality::Poor {
            return Some("Enlace degradado: espera a que se estabilice".into());
        }
    }
    if !snap.pad_connected {
        return Some("Sin mando · Necesitas un mando XInput para despegar".into());
    }
    None
}

/// `true` si lo único que impide despegar es GPS/home, de modo que la UI pueda
/// ofrecer activar VUELO SIN GPS en vez de un callejón sin salida.
/// Qué hace DESPEGAR con este estado.
#[derive(Debug, PartialEq)]
pub enum TakeoffGate {
    Go,
    /// Solo falta GPS/home: se ofrece despegar sin GPS, siempre con confirmación.
    ConfirmNoGps,
    Blocked(String),
}

/// No mira `settings.allow_no_gps_flight` a propósito: con el modo ya activo en
/// la sesión, cada despegue sin GPS vuelve a pedir confirmación.
pub fn takeoff_gate(snap: &Snapshot, settings: &Settings) -> TakeoffGate {
    match preflight_block_with_options(snap, false, settings) {
        None => TakeoffGate::Go,
        Some(_) if needs_no_gps_mode(snap, settings) => TakeoffGate::ConfirmNoGps,
        Some(why) => TakeoffGate::Blocked(why),
    }
}

pub fn needs_no_gps_mode(snap: &Snapshot, settings: &Settings) -> bool {
    preflight_block_with_options(snap, false, settings).is_some()
        && preflight_block_with_options(snap, true, settings).is_none()
}

/// Salud del enlace en lenguaje de piloto, para chip/panel.
pub fn link_health_line(
    health: Option<&cometa_core::link_health::LinkHealth>,
    fps: f32,
) -> (String, Tone) {
    use cometa_core::link_health::LinkQuality;
    let Some(h) = health else {
        return ("—".into(), Tone::Quiet);
    };
    let tone = match h.quality {
        LinkQuality::Good => Tone::Ok,
        LinkQuality::Fair => Tone::Warn,
        LinkQuality::Poor => Tone::Danger,
        LinkQuality::Unknown => Tone::Quiet,
    };
    let mut text = h.chip_es(fps);
    if let Some(stall) = h.video_stall_s {
        if stall > 1.0 {
            text.push_str(&format!(" · sin frames {stall:.1} s"));
        }
    }
    if h.queue_drops > 0 {
        text.push_str(&format!(" · {} cuadros tirados", h.queue_drops));
    }
    (text, tone)
}

/// ¿El vídeo muestra signos de degradación (para un aviso ámbar preventivo)?
pub fn video_unstable(health: Option<&cometa_core::link_health::LinkHealth>) -> bool {
    let Some(h) = health else { return false };
    h.queue_drops > 0
        || h.video_stall_s.map(|s| s > 1.0).unwrap_or(false)
        || h.keyframe_age_s.map(|s| s < 2.0).unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use cometa_core::demo::demo_snapshot;
    use cometa_core::flight::decode_osd;

    #[test]
    fn driver_badge_describes_active_session() {
        assert_eq!(driver_badge("ble", true), "DEMO");
        assert_eq!(driver_badge("crsf", false), "ELRS");
        assert_eq!(driver_badge("unknown", false), "ENLACE");
        assert_eq!(driver_badge("", false), "SIN DRON");
        assert_eq!(driver_badge("ble", false), "DJI NEO");
        assert_eq!(driver_badge("msp", false), "BETAFLIGHT");
        assert_eq!(driver_badge("mavlink", false), "MAVLINK");
    }
    fn keys(list: &[Key]) -> HashSet<Key> {
        list.iter().copied().collect()
    }

    #[test]
    fn keyboard_axes_wasd_arrows_qe() {
        assert_eq!(keyboard_axes(&keys(&[])), [0.0; 5]);
        assert_eq!(
            keyboard_axes(&keys(&[Key::W, Key::D, Key::ArrowUp, Key::E])),
            [1.0, 1.0, 0.0, 1.0, 1.0]
        );
        assert_eq!(
            keyboard_axes(&keys(&[
                Key::S,
                Key::A,
                Key::ArrowDown,
                Key::ArrowLeft,
                Key::Q
            ])),
            [-1.0, -1.0, -1.0, -1.0, -1.0]
        );
    }

    #[test]
    fn video_target_fits_and_caps_upscale() {
        // Frame pequeño a ventana grande: se amplía como mucho 2x.
        assert_eq!(
            video_target_size(640, 360, 2000, 1000, false),
            Some((1280, 720))
        );
        // Frame grande a ventana pequeña: reduce manteniendo aspecto.
        assert_eq!(
            video_target_size(1920, 1080, 960, 540, false),
            Some((960, 540))
        );
        // Fill recorta: usa el mayor factor.
        assert_eq!(
            video_target_size(1920, 1080, 960, 720, true),
            Some((1280, 720))
        );
        // Mismo tamaño (±2): no se pide escalado.
        assert_eq!(video_target_size(1920, 1080, 1920, 1080, false), None);
        assert_eq!(video_target_size(0, 1080, 960, 540, false), None);
    }

    #[test]
    fn pipeline_and_checklist_with_demo() {
        let snap = demo_snapshot();
        let states = pipeline_states(Some(&snap), "demo", true);
        assert!(states.iter().all(|(_, ok)| *ok), "{states:?}");
        let items = checklist_items(Some(&snap), "demo");
        assert_eq!(items.len(), 7, "la fila de DJI Fly salió del checklist");
        assert_eq!(items[6].1, CheckState::Ok); // vídeo sincronizado
        assert!(!cold_recovery_required(Some(&snap)));
    }

    #[test]
    fn cold_recovery_needs_six_seconds_without_control() {
        let mut snap = demo_snapshot();
        snap.session_age_s = Some(6.5);
        snap.authority = Some(cometa_core::flight::LinkState::Denied);
        assert!(cold_recovery_required(Some(&snap)));
        snap.flew_this_session = true;
        assert!(!cold_recovery_required(Some(&snap)));
        assert_eq!(cold_recovery_steps(false).len(), 4);
        assert!(cold_recovery_steps(true)[1].0.contains("SOLO UDP"));
    }

    #[test]
    fn connection_summary_states() {
        assert_eq!(
            connection_summary(None, "idle", "", false, 0.0).0,
            "SIN ENLACE"
        );
        assert_eq!(
            connection_summary(Some(&demo_snapshot()), "demo", "", true, 30.0).0,
            "DEMO · SIN DRON"
        );
        let mut snap = demo_snapshot();
        snap.link_age_s = Some(5.2);
        let (title, tone, text) = connection_summary(Some(&snap), "", "", false, 0.0);
        assert_eq!(title, "ENLACE PERDIDO");
        assert_eq!(tone, Tone::Danger);
        assert!(text.contains("5 s"));
        snap.link_age_s = Some(0.01);
        snap.authority = None;
        assert_eq!(
            connection_summary(Some(&snap), "", "", false, 0.0).0,
            "DRON NO LISTO"
        );
        snap.authority = Some(cometa_core::flight::LinkState::Granted);
        assert_eq!(
            connection_summary(Some(&snap), "", "", false, 0.0).0,
            "CONTROL LISTO"
        );
        assert_eq!(
            connection_summary(Some(&snap), "", "", true, 29.0).0,
            "EN VIVO"
        );
    }

    #[test]
    fn warning_priority_takeoff_first() {
        let mut snap = demo_snapshot();
        let mut payload = [0u8; 39];
        payload[38] = 0x2D; // GPS desconectado
        snap.osd = decode_osd(&payload);
        let (msg, tone, lost) = warning_message(Some(&snap), 12);
        assert!(msg.starts_with("PREVUELO: GPS desconectado"), "{msg}");
        assert_eq!(tone, Tone::Danger);
        assert!(!lost);
        // Sin enlace manda el aviso de enlace perdido.
        let mut lost_snap = demo_snapshot();
        lost_snap.link_age_s = Some(9.0);
        let (msg, _, lost) = warning_message(Some(&lost_snap), 12);
        assert!(msg.contains("ENLACE PERDIDO"));
        assert!(lost);
        // Interbloqueo de neutral nombra lo que hay que soltar.
        let mut neutral = demo_snapshot();
        neutral.awaiting_neutral = true;
        neutral.neutral_culprit = "suelta B".into();
        let (msg, _, _) = warning_message(Some(&neutral), 12);
        assert!(msg.starts_with("SUELTA B"));
        assert!(msg.contains("0,25 s"));
    }

    #[test]
    fn warning_battery_and_gps() {
        let mut snap = demo_snapshot();
        snap.batt.as_mut().unwrap().soc = 20;
        snap.osd.as_mut().unwrap().sats = 3;
        let (msg, tone, _) = warning_message(Some(&snap), 12);
        assert!(msg.contains("BATERÍA"), "{msg}");
        assert_eq!(tone, Tone::Warn);
        snap.batt.as_mut().unwrap().soc = 16;
        let (msg, tone, _) = warning_message(Some(&snap), 12);
        assert!(msg.contains("BATERÍA BAJA"));
        assert_eq!(tone, Tone::Danger);
        snap.batt.as_mut().unwrap().soc = 80;
        let (msg, _, _) = warning_message(Some(&snap), 12);
        assert!(msg.contains("GPS DÉBIL"), "{msg}");
    }

    #[test]
    fn sticks_view_sent_channels_when_linked() {
        let snap = demo_snapshot();
        let (vals, (_head, _), (detail, _)) = sticks_view(Some(&snap), None, [0.0; 5], false);
        // Demo: last_sticks [1100, 1024, 1150, 950] = roll, pitch, throttle, yaw.
        // Se pintan en orden yaw, throttle, roll, pitch normalizados.
        assert!((vals[0] - (950.0 - 1024.0) / 660.0).abs() < 1e-9);
        assert!((vals[1] - (1150.0 - 1024.0) / 660.0).abs() < 1e-9);
        assert!((vals[2] - (1100.0 - 1024.0) / 660.0).abs() < 1e-9);
        assert!((vals[3] - 0.0).abs() < 1e-9);
        assert_eq!(detail, "sticks al dron");
    }

    #[test]
    fn chip_and_mode_texts() {
        assert_eq!(
            chip_summary("EN VIVO", Some(&demo_snapshot()), "", 29.0),
            "12 ms · 29 fps"
        );
        assert_eq!(
            chip_summary("CONECTANDO", None, "wifi", 0.0),
            "Entrando en su Wi-Fi"
        );
        assert_eq!(mode_chip(Some(&demo_snapshot())), "NORMAL · 60%");
        assert_eq!(format_cell(None), "—");
        assert_eq!(format_cell(Some("12.4")), "12.4");
        assert_eq!(
            pad_diagnostics(Some(0), &[1], &["steam.exe".into()]),
            "conectado (ranura XInput 0) · otras ranuras: 1 · lo retiene: steam.exe"
        );
    }

    #[test]
    fn elrs_status_never_advertises_wifi_recovery() {
        let mut s = Snapshot {
            method: "crsf".into(),
            stage: Stage::Connecting,
            session_age_s: Some(12.0),
            ..Default::default()
        };
        let status = |s: &Snapshot| connection_summary(Some(s), "connecting", "", false, 0.0);
        assert_eq!(status(&s).0, "ESPERANDO ELRS");
        s.stage = Stage::Live;
        s.status_text = "ELRS 85 %".into();
        assert_eq!(status(&s).2, s.status_text);
        assert!(!cold_recovery_required(Some(&s)));
        s.stage = Stage::Error;
        s.error = "Sin datos".into();
        assert_eq!(status(&s).2, "Sin datos");
    }

    #[test]
    fn gps_message_uses_the_configured_window() {
        let mut s = demo_snapshot();
        s.osd.as_mut().unwrap().sats = 8;
        let settings = Settings {
            gps_stable_s: 27.0,
            ..Default::default()
        };
        assert!(preflight_block_with_options(&s, false, &settings)
            .unwrap()
            .contains("27 s"));
    }

    #[test]
    fn preflight_blocks_without_essentials() {
        let mut s = demo_snapshot();
        assert_eq!(preflight_block(&s), None);
        s.dry = true;
        assert!(preflight_block(&s).unwrap().contains("SEGURO"));
        s.dry = false;
        s.awaiting_neutral = true;
        assert!(preflight_block(&s).unwrap().contains("neutro"));
        s.awaiting_neutral = false;
        s.home = None;
        assert!(preflight_block(&s).unwrap().contains("home point"));
        s.home = demo_snapshot().home;
        s.osd.as_mut().unwrap().sats = 3;
        assert!(preflight_block(&s).unwrap().contains("GPS"));
        s.osd.as_mut().unwrap().sats = 8;
        assert!(
            preflight_block(&s)
                .unwrap()
                .contains("8 de 12 satélites · 10 s de estabilidad"),
            "el mensaje de prevuelo debe reflejar los requisitos configurados"
        );
        s.osd.as_mut().unwrap().sats = 14;
        s.gps_streak_s = 4;
        assert!(
            preflight_block(&s)
                .unwrap()
                .contains("GPS inestable · 4 de 10 s"),
            "F1.9: 14 sats con racha corta también avisan en el prevuelo"
        );
        s.gps_streak_s = 12;
        s.batt.as_mut().unwrap().soc = 11; // por debajo del batt_land_soc por defecto (12)
        assert!(preflight_block(&s).unwrap().contains("Batería"));
        s.batt.as_mut().unwrap().soc = 62;
        s.pad_connected = false;
        assert!(preflight_block(&s).unwrap().contains("mando"));
    }

    #[test]
    fn no_gps_mode_skips_only_position_gates() {
        let mut s = demo_snapshot();
        s.home = None;
        s.osd.as_mut().unwrap().sats = 0;
        s.gps_streak_s = 0;
        assert!(
            preflight_block(&s).is_some(),
            "sin GPS debe bloquear por defecto"
        );
        assert_eq!(
            preflight_block_with_options(&s, true, &Settings::default()),
            None,
            "el modo explícito sí permite despegar"
        );
        assert!(needs_no_gps_mode(&s, &Settings::default()));
        s.batt.as_mut().unwrap().soc = 12;
        assert!(
            preflight_block_with_options(&s, true, &Settings::default())
                .unwrap()
                .contains("Batería"),
            "la batería NO se puede saltar"
        );
        assert!(
            !needs_no_gps_mode(&s, &Settings::default()),
            "no es solo GPS: no ofrecer el bypass"
        );
    }

    #[test]
    fn takeoff_without_gps_always_asks_even_with_the_mode_on() {
        let mut s = demo_snapshot();
        s.home = None;
        s.osd.as_mut().unwrap().sats = 0;
        s.gps_streak_s = 0;
        let mut st = Settings::default();
        assert_eq!(takeoff_gate(&s, &st), TakeoffGate::ConfirmNoGps);
        st.allow_no_gps_flight = true;
        assert_eq!(
            takeoff_gate(&s, &st),
            TakeoffGate::ConfirmNoGps,
            "con el modo activo también se confirma"
        );
        s.batt.as_mut().unwrap().soc = 12;
        assert!(matches!(takeoff_gate(&s, &st), TakeoffGate::Blocked(w) if w.contains("Batería")));
        assert_eq!(takeoff_gate(&demo_snapshot(), &st), TakeoffGate::Go);
    }

    #[test]
    fn link_health_and_unstable_video() {
        use cometa_core::link_health::{LinkHealth, LinkQuality};
        let good = LinkHealth::evaluate(
            Some(0.02),
            Some(50.0),
            Some(20.0),
            100,
            0,
            0,
            0,
            0,
            Some(0.02),
            Some(5.0),
        );
        assert_eq!(good.quality, LinkQuality::Good);
        let (text, tone) = link_health_line(Some(&good), 30.0);
        assert_eq!(text, "20 ms · 50 Hz · 30 fps");
        assert_eq!(tone, Tone::Ok);
        assert!(!video_unstable(Some(&good)));
        let bad = LinkHealth::evaluate(
            Some(0.02),
            Some(50.0),
            Some(20.0),
            100,
            2,
            2,
            0,
            0,
            Some(1.5),
            Some(0.5),
        );
        assert!(video_unstable(Some(&bad)));
        assert_eq!(link_health_line(Some(&bad), 30.0).1, Tone::Danger);
        assert_eq!(link_health_line(None, 0.0), ("—".into(), Tone::Quiet));
    }
}
