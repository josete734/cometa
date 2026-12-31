//! Lógica pura de la interfaz: estado del enlace, avisos de vuelo, puerta de despegue,
//! ejes del teclado y vista de sticks.

use std::collections::BTreeSet;

use crate::keys::Key;
use cometa_core::driver::Capabilities;
use cometa_core::flight::CH_CENTER;
use cometa_core::session::{Snapshot, Stage, StickSend, KEYBOARD_STALE};
use cometa_core::settings::{InputSource, Settings};
use cometa_core::sticks::GamepadReading;

use crate::i18n::{fill, t};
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

/// A measurement as the pilot's language writes it, or a dash without one.
pub(crate) fn quantity(v: Option<f64>, decimals: usize, unit: &str) -> String {
    let Some(v) = v.filter(|n| n.is_finite()) else {
        return "—".into();
    };
    let mut s = format!("{v:.decimals$}");
    if !matches!(crate::i18n::language_code(), "en" | "zh") {
        s = s.replace('.', ",");
    }
    format!("{s} {unit}")
}

pub fn in_link(stage: Stage) -> bool {
    LINK_STAGES.contains(&stage)
}

/// ELRS and MAVLink bring no picture. With one of them, HDMI shows that same aircraft.
pub fn needs_hdmi(s: &Snapshot) -> bool {
    matches!(s.method.as_str(), "crsf" | "mavlink")
}

/// The motors run. A MAVLink vehicle lost in flight sends nothing to say so:
/// it flies until it is heard again.
pub fn flying(s: &Snapshot) -> bool {
    s.motors_running() || (s.method == "mavlink" && s.flew_this_session)
}

/// An ELRS aircraft under control that has stopped answering.
pub fn elrs_lost(s: &Snapshot) -> bool {
    s.method == "crsf"
        && (!s.dry || s.crsf_gas.awaiting_disarm)
        && (s.stage != Stage::Live || s.link_health.is_none())
}

/// What brings it back inside the geofence, once past one of its limits. ELRS says neither
/// its height over the take-off nor where home is. In MAVLink safe mode the pilot may
/// be watching a mission, so report the limit without suggesting the sticks work.
pub fn back_inside(s: &Snapshot, settings: &Settings) -> Option<String> {
    let osd = s.osd.as_ref()?;
    let returns =
        osd.flyc_state_name() == "GoHome" || s.fc_mode.as_deref() == Some("Volviendo a casa");
    if !flying(s)
        || s.method == "crsf"
        || (returns && !s.dry)
        || (s.dry && (s.method != "mavlink" || s.stage != Stage::Live))
    {
        return None;
    }
    let (far, high) = (settings.geofence_dist_m, settings.geofence_alt_m);
    if s.dist_home_m.is_some_and(|d| d > far) {
        return Some(if s.dry {
            fill("Seguro puesto · A más de ~ m de casa.", &[&far])
        } else {
            fill("Vuelve a menos de ~ m de casa.", &[&far])
        });
    }
    (osd.height_m > high).then(|| {
        if s.dry {
            fill("Seguro puesto · A más de ~ m de altura.", &[&high])
        } else {
            fill("Baja a menos de ~ m.", &[&high])
        }
    })
}

/// Guía de recuperación de arranque en frío (a los 6 s sin control).
pub fn cold_recovery_required(snap: Option<&Snapshot>) -> bool {
    let Some(s) = snap else { return false };
    // CRSF and MAVLink have no Wi-Fi or Bluetooth pairing to recover.
    !matches!(s.method.as_str(), "crsf" | "mavlink")
        && s.stage == Stage::Live
        && !s.control_ready()
        && !s.flew_this_session
        && s.session_age_s.unwrap_or(0.0) >= 6.0
}

/// The one thing the pilot has to know now. The texts are already translated.
#[derive(Debug, Clone, PartialEq)]
pub struct Warning {
    pub title: String,
    pub detail: String,
    /// `Info` is only a reminder: any other notice may take its place.
    pub tone: Tone,
    /// No news from the aircraft: its last known position helps.
    pub lost: bool,
}

impl Warning {
    fn new(tone: Tone, title: impl Into<String>, detail: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            detail: detail.into(),
            tone,
            lost: false,
        }
    }

    fn lost(self) -> Self {
        Self { lost: true, ..self }
    }
}

/// Central notice, by priority.
pub fn warning_message(snap: Option<&Snapshot>, settings: &Settings) -> Option<Warning> {
    let s = snap?;
    let warn = |title: &str, detail: &str| Some(Warning::new(Tone::Warn, title, detail));
    if elrs_lost(s) {
        let detail = if s.dry || matches!(s.stage, Stage::Error | Stage::Disconnected) {
            t("Esperando confirmación de desarmado")
        } else {
            t("El control sigue activo, pero no llega confirmación.")
        };
        return Some(Warning::new(Tone::Danger, t("Sin telemetría del dron"), detail).lost());
    }
    let flying = flying(s);
    let sats = s.osd.as_ref().map(|o| o.sats as i32);
    let age = s.link_age_s.unwrap_or(0.0);
    if s.stage == Stage::Live && age > 4.0 {
        let title = fill("Sin datos desde hace ~ s", &[&format!("{age:.0}")]);
        let detail = t("El dron aplicará su propia maniobra; no la podemos comprobar.");
        return Some(Warning::new(Tone::Danger, title, detail).lost());
    }
    if let Some(osd) = s.osd.as_ref().filter(|osd| osd.start_fail_reason != 0) {
        let why = crate::i18n::text(osd.start_fail_text());
        return Some(Warning::new(Tone::Danger, t("No puede despegar"), why));
    }
    if flying && s.descent_timeout_age_s.is_some_and(|age| age < 10.0) {
        return warn(
            t("Descenso sin terminar"),
            t("Los motores siguen en marcha: baja con la palanca."),
        );
    }
    if s.landing_active {
        return warn(
            t("Aterrizando"),
            if s.awaiting_neutral {
                t("Centra las palancas un momento. Después, subir el gas cancela.")
            } else {
                t("Sube el gas para cancelar.")
            },
        );
    }
    // A MAVLink autopilot lands by itself, with the sticks centred until they move again.
    if !s.dry && s.fc_mode.as_deref() == Some("Aterrizando") {
        return warn(
            t("Aterrizando"),
            match (s.sticks_stop_landing, s.awaiting_neutral) {
                (false, true) => t("Suelta las palancas y vuelve a moverlas para dirigirlo."),
                (false, false) => t("Mueve una palanca para dirigirlo."),
                (true, true) => {
                    t("Para que no aterrice, suelta las palancas y vuelve a mover una.")
                }
                (true, false) => t("Si mueves una palanca, deja de aterrizar."),
            },
        );
    }
    let mode = s.osd.as_ref().map(|o| o.flyc_state_name());
    let asked = s.pilot_descent_age_s.is_some_and(|age| age < 5.0);
    if let Some(mode) = mode.filter(|_| !asked) {
        if ["AutoLanding", "AttiLanding", "FORCE_LANDING"].contains(&mode.as_str()) {
            return warn(t("El dron está aterrizando"), "");
        }
        if mode == "GoHome" {
            let detail = back_inside(s, settings).unwrap_or_default();
            return warn(t("El dron vuelve a casa"), &detail);
        }
    }
    if s.awaiting_neutral && !s.dry {
        if s.neutral_culprit.is_empty() {
            return warn(
                t("Centra las palancas y suelta los botones"),
                t("Un cuarto de segundo así activa los mandos."),
            );
        }
        return Some(Warning::new(
            Tone::Warn,
            sentence(&crate::i18n::text(&s.neutral_culprit)),
            t("Déjalo en neutro un momento para activar los mandos."),
        ));
    }
    let near = |soc: u8, margin| soc <= settings.batt_land_soc.saturating_add(margin);
    let soc = s.battery_percent();
    let urgent = soc.is_some_and(|soc| near(soc, 5));
    let low = soc.filter(|&soc| near(soc, if flying { 15 } else { 5 }));
    let battery = low.map(|soc| {
        Warning::new(
            if urgent { Tone::Danger } else { Tone::Warn },
            fill("Batería al ~ %", &[&soc]),
            match (flying, urgent) {
                (false, _) => t("Carga antes de volar."),
                (true, true) => t("Aterriza ya."),
                (true, false) => t("Ve pensando en volver."),
            },
        )
    });
    let outside = back_inside(s, settings)
        .map(|way| Warning::new(Tone::Warn, t("Fuera de la geocerca"), way));
    // Only a battery about to run out matters more than the way back.
    let first = if urgent { battery } else { outside.or(battery) };
    if first.is_some() {
        return first;
    }
    if let Some(sats) = sats.filter(|&sats| flying && sats < 6) {
        return Some(Warning::new(
            Tone::Warn,
            fill("GPS débil: ~ satélites", &[&sats]),
            t("Sin posición fija, la vuelta a casa puede fallar."),
        ));
    }
    if s.stage == Stage::Live && s.video_recovering {
        return warn(
            t("Recuperando el vídeo"),
            t("Espera a tener una imagen estable."),
        );
    }
    if s.taking_off {
        let detail = t("Arranca los motores y sube a 2 m. Aterrizar lo cancela.");
        return Some(Warning::new(Tone::Info, t("Despegando"), detail));
    }
    if s.autopilot_unready && !flying {
        // ArduPilot repeats the reason every 30 s: an older one may be solved.
        let why = (s.fc_warning.as_ref())
            .filter(|(_, at)| at.elapsed().as_secs() < 40)
            .map_or("", |(why, _)| why.strip_prefix("PreArm: ").unwrap_or(why));
        let title = t("El autopiloto no está listo");
        return Some(Warning::new(Tone::Info, title, why));
    }
    if flying && !s.dry && s.fc_mode.as_deref() == Some("Guiado") {
        let detail = t("En este modo las palancas no lo llevan. Cambia de modo para pilotar.");
        return Some(Warning::new(Tone::Info, t("Guiado"), detail));
    }
    if s.stage == Stage::Live && !s.dry && !s.pad_connected {
        if manual_keyboard(s) {
            let detail = t("WASD y flechas. L aterriza.");
            return Some(Warning::new(Tone::Info, t("Vuelas con el teclado"), detail));
        }
        return warn(t("Sin mando"), t("Conecta uno y compruébalo con F5."));
    }
    // A MAVLink vehicle has its own radio or mission: Cometa may be there to watch.
    if s.dry && flying && s.method != "mavlink" {
        return warn(
            t("Seguro activo con los motores en marcha"),
            t("Pulsa Aterrizar."),
        );
    }
    None
}

/// First letter in upper case, for a wording that starts a sentence here.
pub fn sentence(text: &str) -> String {
    let mut letters = text.chars();
    letters.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(letters).collect()
    })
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
    // The page scales up on the graphics card. More pixels would only travel.
    let scale = scale.min(1.0);
    // And it shrinks them too: up to half, one pixel out of four never blurs nor jags.
    if scale >= 0.5 && w <= 1920 && h <= 1080 {
        return None;
    }
    let tw = ((w as f64 * scale).round() as u32).max(1);
    let th = ((h as f64 * scale).round() as u32).max(1);
    if tw.abs_diff(w) <= 2 && th.abs_diff(h) <= 2 {
        return None;
    }
    Some((tw, th))
}

/// Ejes del teclado de respaldo [lx, ly, rx, ry, gimbal] (Modo 2).
pub fn keyboard_axes(keys: &BTreeSet<Key>) -> [f64; 5] {
    let on = |k: Key| keys.contains(&k);
    let lx = f64::from(on(Key::D)) - f64::from(on(Key::A));
    let ly = f64::from(on(Key::W)) - f64::from(on(Key::S));
    let rx = f64::from(on(Key::ArrowRight)) - f64::from(on(Key::ArrowLeft));
    let ry = f64::from(on(Key::ArrowUp)) - f64::from(on(Key::ArrowDown));
    let gimbal = f64::from(on(Key::E)) - f64::from(on(Key::Q));
    [lx, ly, rx, ry, gimbal]
}

/// A key is all or nothing: it stands for a thumb that takes a while to reach
/// the end of the stick. A tap nudges, a held key gets there.
#[derive(Default)]
pub struct KeyTravel([f64; 4]);

impl KeyTravel {
    pub fn push(&mut self, [a, b, c, d, gimbal]: [f64; 5], dt: f64) -> [f64; 5] {
        const START: f64 = 0.35;
        const FULL_S: f64 = 0.8;
        let mut out = [a, b, c, d, gimbal];
        for (held, key) in self.0.iter_mut().zip(&mut out) {
            // Letting go, or the opposite key, starts again from the centre.
            *held = if *key * *held < 0. { 0. } else { *held } + *key * dt / FULL_S;
            *held = held.clamp(-1., 1.) * key.abs();
            *key *= START + (1. - START) * held.abs();
        }
        out
    }
}

/// The cockpit and full-screen visor must agree about the last local send.
/// A healthy video feed cannot make a rejected or expired sample fresh.
pub(crate) fn send_problem(s: &Snapshot) -> Option<&'static str> {
    let tx = s.control_tx?;
    match tx.last {
        StickSend::IoError => Some("Error de envío"),
        StickSend::WindowFull => Some("Cola de envío llena"),
        _ if !s.control_ready()
            || tx.sent_at.is_some_and(|at| at.elapsed() > KEYBOARD_STALE)
            || (tx.last == StickSend::Sent && tx.sent_at.is_none()) =>
        {
            Some("Control sin confirmar")
        }
        _ => None,
    }
}

/// The four axes the cockpit draws (lx, ly, rx, ry): what is really being sent
/// while Cometa controls the aircraft, the pilot's own hands the rest of the time.
pub fn sticks_view(
    s: &Snapshot,
    pad: Option<&GamepadReading>,
    keys: [f64; 5],
    mute: bool,
) -> [f64; 4] {
    let hands = if s.input_source == InputSource::Keyboard {
        [keys[0], keys[1], keys[2], keys[3]]
    } else {
        pad.map_or([0.0; 4], |p| [p.lx, p.ly, p.rx, p.ry])
    };
    if mute || !in_link(s.stage) || s.dry || s.awaiting_neutral {
        return hands;
    }
    if send_problem(s).is_some() || s.control_tx.is_some_and(|tx| tx.last == StickSend::Idle) {
        return [0.; 4];
    }
    let [roll, pitch, throttle, yaw] = s.last_sticks;
    [yaw, throttle, roll, pitch].map(|v| (v as f64 - CH_CENTER as f64) / 660.0)
}

// ---------------------------------------------------------------------------
// Prevuelo bloqueante
// ---------------------------------------------------------------------------

/// The keyboard flies the Neo and MAVLink. Taking off with it always asks, and wants a T:
/// a click does not prove that the keyboard answers.
pub fn manual_keyboard(snap: &Snapshot) -> bool {
    snap.input_source == cometa_core::settings::InputSource::Keyboard
        && matches!(snap.method.as_str(), "ble" | "wifi" | "udp" | "mavlink")
}

/// Variante con el modo explícito VUELO SIN GPS. Solo se saltan los requisitos
/// de posición: batería, enlace, neutral, SEGURO y fuente de control siguen bloqueando.
/// Los umbrales salen de Settings, igual que en el driver (no constantes locales).
pub fn preflight_block_with_options(
    snap: &Snapshot,
    allow_no_gps: bool,
    settings: &Settings,
) -> Option<String> {
    use cometa_core::session::PreflightHold;
    if let Some(hold) = snap.preflight_hold(settings.batt_land_soc) {
        return Some(match hold {
            PreflightHold::Neutral => "Centra las palancas y suelta los botones un momento".into(),
            PreflightHold::Link => "No llegan datos recientes del dron".into(),
            PreflightHold::LowBattery(level, _) => {
                format!("Batería al {level} % · Demasiado baja para despegar")
            }
            _ => hold.message(),
        });
    }
    let osd = snap.osd.as_ref()?;
    let need = settings.gps_takeoff_min;
    let stable_s = settings.gps_stable_s.ceil() as u32;
    if !snap.pad_connected && !manual_keyboard(snap) {
        return Some("Sin mando · Conecta uno y compruébalo con F5.".into());
    }
    if snap.method == "mavlink" {
        return cometa_core::drivers::betaflight::gps_refusal(Some(osd.sats), need);
    }
    // Home point y GPS son requisitos del Neo (RTH por GPS). Un FC MSP vuela en
    // acro/angle sin GPS: exigírselos dejaba DESPEGAR bloqueado para siempre.
    let gps_dron = !allow_no_gps && snap.method != "msp";
    if gps_dron && !snap.home.as_ref().is_some_and(|home| home.homepoint_set) {
        return Some("Sin punto de casa · El dron no podría volver solo".into());
    }
    // Los gates de GPS solo aplican a un dron que depende de GPS para volver.
    if gps_dron && osd.sats < 6 {
        return Some(format!(
            "GPS débil: {} satélites · La vuelta a casa puede fallar",
            osd.sats
        ));
    }
    if gps_dron && osd.sats < need {
        return Some(format!(
            "GPS débil · {} de {need} satélites durante {stable_s} s",
            osd.sats
        ));
    }
    if gps_dron && snap.gps_streak_s < stable_s {
        return Some(format!(
            "GPS aún sin asentar · Lleva {} de {stable_s} s",
            snap.gps_streak_s
        ));
    }
    None
}

/// El permiso se limita al método de control y al estado de posición mostrados.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TakeoffConsent {
    pub keyboard: bool,
    pub no_gps: bool,
}

#[derive(Debug, PartialEq)]
pub enum TakeoffGate {
    Go,
    Confirm(TakeoffConsent),
    Blocked(String),
}

pub fn takeoff_gate(snap: &Snapshot, settings: &Settings) -> TakeoffGate {
    let no_gps = match preflight_block_with_options(snap, false, settings) {
        None => false,
        Some(_) if preflight_block_with_options(snap, true, settings).is_none() => true,
        Some(why) => return TakeoffGate::Blocked(why),
    };
    let keyboard = manual_keyboard(snap);
    if keyboard || no_gps {
        TakeoffGate::Confirm(TakeoffConsent { keyboard, no_gps })
    } else {
        TakeoffGate::Go
    }
}

pub fn needs_no_gps_mode(snap: &Snapshot, settings: &Settings) -> bool {
    preflight_block_with_options(snap, false, settings).is_some()
        && preflight_block_with_options(snap, true, settings).is_none()
}

/// Perfil de enlace MAVLink elegido por el endpoint. `serial:` no es un perfil.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MavlinkProfile {
    /// Endpoint vacío, serie, o un UDP que no es el preset ni SITL.
    Unvalidated,
    /// `udpout:<ip>:14550`. El GCS transmite primero. El componente 68 no es el vehículo.
    DroneBridge,
    /// `udpin:<host>:<puerto>` para SITL y uso avanzado.
    Sitl,
}

/// Motivo por el que el piloto no sale de SEGURO o no puede mandar despegue.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MavlinkHold {
    UnvalidatedProfile,
    NoVehicle,
    /// It answers, but does not say where it is.
    NoPosition,
    NoStickCapability,
    NoCommandCapability,
}

impl MavlinkHold {
    /// Clave de `ui.tsv`. La UI la traduce; el registro usa `log_reason`.
    pub fn message(self) -> &'static str {
        match self {
            Self::UnvalidatedProfile => "Perfil sin probar · Solo se leen datos, no se pilota.",
            Self::NoVehicle => "No llegan datos recientes del dron · Los mandos siguen bloqueados.",
            Self::NoPosition => "Aún no envía su posición · Los mandos siguen bloqueados.",
            Self::NoStickCapability => "Este enlace no deja pilotar con las palancas",
            Self::NoCommandCapability => "Este enlace no admite la orden de despegar",
        }
    }

    pub fn log_reason(self) -> &'static str {
        match self {
            Self::UnvalidatedProfile => "unvalidated_profile",
            Self::NoVehicle => "no_vehicle",
            Self::NoPosition => "no_position",
            Self::NoStickCapability => "no_stick_capability",
            Self::NoCommandCapability => "no_command_capability",
        }
    }
}

/// Host del preset DroneBridge: unicast, sin puerto y sin `0.0.0.0`.
pub fn bridge_host_ok(host: &str) -> bool {
    let host = host.trim();
    host_token(host) && host != "0.0.0.0" && host != "255.255.255.255" && host != "::"
}

/// `udpout:<host>:14550` usando el puerto que publica el driver.
pub fn dronebridge_endpoint(host: &str) -> Option<String> {
    let host = host.trim();
    bridge_host_ok(host).then(|| cometa_core::drivers::mavlink::dronebridge_preset(host))
}

pub fn mavlink_profile(endpoint: &str) -> MavlinkProfile {
    let endpoint = endpoint.trim();
    if let Some(rest) = endpoint.strip_prefix("udpout:") {
        if let Some((host, port)) = split_host_port(rest) {
            if port == cometa_core::drivers::mavlink::DRONEBRIDGE_UDP_PORT && bridge_host_ok(host) {
                return MavlinkProfile::DroneBridge;
            }
        }
        return MavlinkProfile::Unvalidated;
    }
    if let Some(rest) = endpoint.strip_prefix("udpin:") {
        if split_host_port(rest).is_some_and(|(host, _)| host_token(host)) {
            return MavlinkProfile::Sitl;
        }
    }
    MavlinkProfile::Unvalidated
}

fn host_token(host: &str) -> bool {
    !host.is_empty()
        && host.len() <= 253
        && !host.starts_with(['.', '-'])
        && !host.ends_with(['.', '-'])
        && !host.contains("..")
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
}

fn split_host_port(rest: &str) -> Option<(&str, u16)> {
    let (host, port) = rest.rsplit_once(':')?;
    let port = port.parse().ok()?;
    (port != 0).then_some((host, port))
}

/// Hay un vehículo, no solo el heartbeat del puente. Exige telemetría fresca.
pub fn mavlink_vehicle_live(snap: &Snapshot) -> bool {
    snap.stage == Stage::Live
        && snap.link_health.is_some()
        && snap.control_ready()
        && snap.osd.is_some()
}

/// Salir de SEGURO: perfil DroneBridge o SITL, telemetría de vehículo y `Capabilities.sticks`.
/// No arma ni despega. Sin perfil o sin vehículo, se queda en SEGURO.
pub fn mavlink_leave_safe(
    endpoint: &str,
    caps: Capabilities,
    snap: &Snapshot,
) -> Result<(), MavlinkHold> {
    if !matches!(
        mavlink_profile(endpoint),
        MavlinkProfile::DroneBridge | MavlinkProfile::Sitl
    ) {
        return Err(MavlinkHold::UnvalidatedProfile);
    }
    if !caps.telemetry || !mavlink_vehicle_live(snap) {
        // The driver only names the vehicle while it hears it.
        let heard = snap.stage == Stage::Live && !snap.serial_hex.is_empty();
        return Err(if heard && snap.osd.is_none() {
            MavlinkHold::NoPosition
        } else {
            MavlinkHold::NoVehicle
        });
    }
    if !caps.sticks {
        return Err(MavlinkHold::NoStickCapability);
    }
    Ok(())
}

/// Despegue explícito. Las capabilities mandan: sin `commands` no hay orden.
pub fn mavlink_commands(
    endpoint: &str,
    caps: Capabilities,
    snap: &Snapshot,
) -> Result<(), MavlinkHold> {
    mavlink_leave_safe(endpoint, caps, snap)?;
    if !caps.commands {
        return Err(MavlinkHold::NoCommandCapability);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use cometa_core::demo::demo_snapshot;
    use cometa_core::flight::decode_osd;
    use std::time::{Duration, Instant};

    fn keys(list: &[Key]) -> BTreeSet<Key> {
        list.iter().copied().collect()
    }

    /// The central notice with the settings of a fresh install.
    fn notice(s: &Snapshot) -> Option<Warning> {
        warning_message(Some(s), &Settings::default())
    }

    /// What stops a takeoff with the settings of a fresh install.
    fn preflight_block(s: &Snapshot) -> Option<String> {
        preflight_block_with_options(s, false, &Settings::default())
    }

    #[test]
    fn a_tapped_key_nudges_and_a_held_one_reaches_the_end_of_the_stick() {
        let mut thumbs = KeyTravel::default();
        let mut hold = |key: f64, s: f64| {
            let mut out = [0.; 5];
            for _ in 0..(s * 60.) as u32 {
                out = thumbs.push([0., 0., 0., key, -1.], 1. / 60.);
            }
            assert_eq!(out[4], -1., "the camera has its own speed");
            out[3]
        };
        assert!((0.35..0.45).contains(&hold(1., 0.1)));
        assert_eq!(hold(1., 0.8), 1.);
        // The opposite key and a new press both start from the centre.
        assert!((-0.45..-0.35).contains(&hold(-1., 0.1)));
        assert_eq!(hold(0., 0.1), 0.);
        assert!((0.35..0.45).contains(&hold(1., 0.1)));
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
    fn video_target_fits_and_never_enlarges() {
        // Ampliar es cosa de la página.
        assert_eq!(video_target_size(640, 360, 2000, 1000, false), None);
        // Reducir hasta la mitad, también.
        assert_eq!(video_target_size(1920, 1080, 960, 540, false), None);
        // Más pequeña: reduce manteniendo aspecto.
        assert_eq!(
            video_target_size(1920, 1080, 640, 360, false),
            Some((640, 360))
        );
        // Fill recorta: usa el mayor factor.
        assert_eq!(
            video_target_size(1920, 1080, 640, 480, true),
            Some((853, 480))
        );
        // Por encima de 1080p la página recibe una reducción.
        assert_eq!(
            video_target_size(3840, 2160, 1920, 1080, false),
            Some((1920, 1080))
        );
        // Mismo tamaño (±2): no se pide escalado.
        assert_eq!(video_target_size(1920, 1080, 1920, 1080, false), None);
        assert_eq!(video_target_size(0, 1080, 960, 540, false), None);
    }

    #[test]
    fn cold_recovery_needs_six_seconds_without_control() {
        let mut snap = demo_snapshot();
        assert!(!cold_recovery_required(Some(&snap)));
        snap.session_age_s = Some(6.5);
        snap.authority = Some(cometa_core::flight::LinkState::Denied);
        assert!(cold_recovery_required(Some(&snap)));
        snap.flew_this_session = true;
        assert!(!cold_recovery_required(Some(&snap)));
    }

    #[test]
    fn warning_priority_takeoff_first() {
        let mut snap = demo_snapshot();
        let mut payload = [0u8; 39];
        payload[38] = 0x2D; // GPS desconectado
        snap.osd = decode_osd(&payload);
        let warning = notice(&snap).unwrap();
        assert_eq!(warning.title, "No puede despegar");
        assert!(
            warning.detail.starts_with("GPS desconectado"),
            "{warning:?}"
        );
        assert_eq!((warning.tone, warning.lost), (Tone::Danger, false));
        // Sin enlace manda el aviso de enlace perdido.
        let mut lost_snap = snap;
        lost_snap.link_age_s = Some(9.0);
        let warning = notice(&lost_snap).unwrap();
        assert_eq!(warning.title, "Sin datos desde hace 9 s");
        assert!(warning.lost);
        // Interbloqueo de neutral nombra lo que hay que soltar.
        let mut neutral = demo_snapshot();
        neutral.awaiting_neutral = true;
        neutral.neutral_culprit = "suelta B".into();
        let warning = notice(&neutral).unwrap();
        assert_eq!(warning.title, "Suelta B");
    }

    #[test]
    fn warning_battery_and_gps() {
        let mut snap = demo_snapshot();
        snap.batt.as_mut().unwrap().soc = 20;
        snap.osd.as_mut().unwrap().sats = 3;
        let warning = |snap: &Snapshot| {
            let found = notice(snap).unwrap();
            (found.title, found.detail, found.tone)
        };
        let expected = |title: &str, detail: &str, tone| (title.into(), detail.into(), tone);
        assert_eq!(
            warning(&snap),
            expected("Batería al 20 %", "Ve pensando en volver.", Tone::Warn)
        );
        snap.batt.as_mut().unwrap().soc = 16;
        assert_eq!(
            warning(&snap),
            expected("Batería al 16 %", "Aterriza ya.", Tone::Danger)
        );
        // On the ground the same battery only matters once it is nearly empty.
        let osd = snap.osd.as_mut().unwrap();
        (osd.motor_on, osd.in_air) = (false, false);
        assert_eq!(
            warning(&snap),
            expected("Batería al 16 %", "Carga antes de volar.", Tone::Danger)
        );
        snap.batt.as_mut().unwrap().soc = 20;
        assert!(notice(&snap).is_none_or(|w| !w.title.contains("Batería")));
        snap.osd.as_mut().unwrap().motor_on = true;
        snap.batt.as_mut().unwrap().soc = 80;
        assert_eq!(warning(&snap).0, "GPS débil: 3 satélites");
    }

    #[test]
    fn the_sticks_drawn_are_the_ones_sent_while_linked() {
        let mut snap = demo_snapshot();
        assert_eq!(snap.last_sticks, cometa_core::flight::NEUTRAL_STICKS);
        let pushed = [1.0; 5];
        snap.input_source = InputSource::Keyboard;
        assert!(sticks_view(&snap, None, pushed, false)
            .iter()
            .all(|v| v.abs() < 1e-9));
        // With the safety on nothing is sent: the pilot sees their own hands.
        snap.dry = true;
        assert_eq!(sticks_view(&snap, None, pushed, false), [1.0; 4]);
    }

    #[test]
    fn watching_a_mavlink_vehicle_fly_is_no_reason_to_land_it() {
        let mut s = demo_snapshot();
        s.dry = true;
        let title = notice(&s).unwrap().title;
        assert_eq!(title, "Seguro activo con los motores en marcha");
        s.method = "mavlink".into();
        assert_eq!(notice(&s), None);
    }

    #[test]
    fn a_mavlink_pilot_is_told_what_the_sticks_do_and_when_the_battery_is_low() {
        let mut s = demo_snapshot();
        s.method = "mavlink".into();
        let told = |s: &Snapshot| notice(s).map(|w| (w.title, w.detail));
        assert_eq!(told(&s), None);
        (s.taking_off, s.pad_connected) = (true, false);
        assert_eq!(told(&s).unwrap().0, "Despegando");
        (s.taking_off, s.pad_connected) = (false, true);
        s.fc_mode = Some("Guiado".into());
        assert_eq!(told(&s).unwrap().0, "Guiado");
        // Nor do the keys: the reminder of what they do would not be true.
        (s.input_source, s.pad_connected) = (InputSource::Keyboard, false);
        assert_eq!(told(&s).unwrap().0, "Guiado");
        (s.input_source, s.pad_connected) = (InputSource::Gamepad, true);
        s.fc_mode = Some("Aterrizando".into());
        assert_eq!(told(&s).unwrap().1, "Mueve una palanca para dirigirlo.");
        s.awaiting_neutral = true;
        assert!(told(&s).unwrap().1.starts_with("Suelta las palancas"));
        // In PX4 a stick does not steer it: it stops landing.
        s.sticks_stop_landing = true;
        assert!(told(&s).unwrap().1.starts_with("Para que no aterrice"));
        s.awaiting_neutral = false;
        assert!(told(&s).unwrap().1.ends_with("deja de aterrizar."));
        // With the safe on it lands without Cometa.
        (s.dry, s.awaiting_neutral) = (true, false);
        assert_eq!(told(&s), None);
        // It may fly without saying where.
        (s.fc_mode, s.osd, s.flew_this_session) = (None, None, true);
        s.batt.as_mut().unwrap().soc = 25;
        assert_eq!(told(&s).unwrap().1, "Ve pensando en volver.");
    }

    #[test]
    fn outside_the_geofence_the_way_back_is_said_until_the_battery_presses() {
        let mut s = demo_snapshot();
        let told = |s: &Snapshot| notice(s).map(|w| (w.title, w.detail));
        assert_eq!(told(&s), None);
        s.osd.as_mut().unwrap().height_m = 61.;
        let (title, way) = told(&s).unwrap();
        assert_eq!(
            (&title[..], &way[..]),
            ("Fuera de la geocerca", "Baja a menos de 60 m.")
        );
        // From far away the first thing is to come back, and it needs a point of home.
        s.dist_home_m = Some(61.);
        assert_eq!(told(&s).unwrap().1, "Vuelve a menos de 60 m de casa.");
        s.batt.as_mut().unwrap().soc = 25;
        assert_eq!(told(&s).unwrap().0, title);
        s.batt.as_mut().unwrap().soc = 17;
        assert_eq!(told(&s).unwrap().0, "Batería al 17 %");
        s.batt = demo_snapshot().batt;
        // The return takes precedence. Safe mode still reports a breach on MAVLink.
        let outside = |s: &Snapshot| back_inside(s, &Settings::default()).is_some();
        s.method = "mavlink".into();
        assert!(outside(&s));
        s.fc_mode = Some("Volviendo a casa".into());
        assert!(!outside(&s));
        s.dry = true;
        s.osd.as_mut().unwrap().flyc_state = 0x0F;
        assert_eq!(
            told(&s),
            Some((
                "El dron vuelve a casa".into(),
                "Seguro puesto · A más de 60 m de casa.".into()
            ))
        );
        s.osd.as_mut().unwrap().flyc_state = 1;
        (s.fc_mode, s.dry) = (None, true);
        assert_eq!(
            told(&s).unwrap().1,
            "Seguro puesto · A más de 60 m de casa."
        );
        s.dist_home_m = None;
        assert_eq!(
            told(&s).unwrap().1,
            "Seguro puesto · A más de 60 m de altura."
        );
        s.stage = Stage::Disconnected;
        assert!(!outside(&s));
        s.stage = Stage::Live;
        s.method = "ble".into();
        assert!(!outside(&s));
        // Over ELRS that height is the one over the sea.
        (s.method, s.dry) = ("crsf".into(), false);
        assert!(!outside(&s));
    }

    #[test]
    fn a_battery_with_no_percentage_is_not_an_empty_one() {
        let mut s = demo_snapshot();
        s.method = "crsf".into();
        s.link_health = Some(cometa_core::link_health::LinkHealth::evaluate(
            Some(0.1),
            None,
            None,
            0,
            0,
            0,
            0,
            0,
            None,
            None,
        ));
        s.batt.as_mut().unwrap().soc = 0;
        assert_eq!(notice(&s), None);
        s.percent_seen = true;
        assert_eq!(notice(&s).unwrap().title, "Batería al 0 %");
    }

    #[test]
    fn loss_while_waiting_for_disarm_is_not_a_confirmed_stop() {
        let mut s = Snapshot {
            method: "crsf".into(),
            stage: Stage::Connecting,
            dry: true,
            ..Default::default()
        };
        s.crsf_gas.awaiting_disarm = true;
        for stage in [Stage::Connecting, Stage::Live, Stage::Error] {
            s.stage = stage;
            let w = notice(&s).expect("pending disarm without telemetry");
            assert!(w.lost);
            assert_eq!(w.detail, t("Esperando confirmación de desarmado"));
        }
        s.crsf_gas.awaiting_disarm = false;
        assert!(!elrs_lost(&s));
        s.dry = false;
        assert!(elrs_lost(&s));
        assert_eq!(
            notice(&s).unwrap().detail,
            t("Esperando confirmación de desarmado")
        );
        s.method = "mavlink".into();
        assert!(!elrs_lost(&s));
    }

    #[test]
    fn elrs_status_never_advertises_wifi_recovery() {
        let mut s = Snapshot {
            method: "crsf".into(),
            stage: Stage::Connecting,
            session_age_s: Some(12.0),
            ..Default::default()
        };
        s.dry = false;
        assert!(notice(&s).unwrap().lost);
        s.dry = true;
        assert!(notice(&s).is_none_or(|w| !w.lost));
        s.stage = Stage::Live;
        assert!(!cold_recovery_required(Some(&s)));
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
        s.landing_active = true;
        assert!(
            matches!(takeoff_gate(&s,&Settings::default()), TakeoffGate::Blocked(why) if why.contains("aterrizando"))
        );
        s.landing_active = false;
        s.dry = true;
        assert!(preflight_block(&s).unwrap().contains("Seguro puesto"));
        s.dry = false;
        s.awaiting_neutral = true;
        assert!(preflight_block(&s).unwrap().contains("Centra las palancas"));
        s.awaiting_neutral = false;
        s.home = None;
        assert!(preflight_block(&s).unwrap().contains("punto de casa"));
        s.home = demo_snapshot().home;
        s.osd.as_mut().unwrap().sats = 3;
        assert!(preflight_block(&s).unwrap().contains("GPS"));
        s.osd.as_mut().unwrap().sats = 8;
        assert!(
            preflight_block(&s)
                .unwrap()
                .contains("8 de 12 satélites durante 10 s"),
            "el mensaje de prevuelo debe reflejar los requisitos configurados"
        );
        s.osd.as_mut().unwrap().sats = 14;
        s.gps_streak_s = 4;
        assert!(
            preflight_block(&s)
                .unwrap()
                .contains("GPS aún sin asentar · Lleva 4 de 10 s"),
            "F1.9: 14 sats con racha corta también avisan en el prevuelo"
        );
        s.gps_streak_s = 12;
        s.batt.as_mut().unwrap().soc = 11; // por debajo del batt_land_soc por defecto (12)
        assert!(preflight_block(&s).unwrap().contains("Batería"));
        s.batt.as_mut().unwrap().soc = 62;
        s.pad_connected = false;
        s.input_source = InputSource::Keyboard;
        for method in ["ble", "wifi", "udp", "mavlink"] {
            s.method = method.into();
            assert_eq!(
                takeoff_gate(&s, &Settings::default()),
                TakeoffGate::Confirm(TakeoffConsent {
                    keyboard: true,
                    no_gps: false
                })
            );
        }
        s.input_source = InputSource::Gamepad;
        for method in ["msp", "mavlink", "crsf", ""] {
            s.method = method.into();
            assert!(preflight_block(&s).unwrap().contains("mando"));
        }
    }

    #[test]
    fn an_autopilot_that_would_not_arm_says_why_before_it_is_asked() {
        let mut s = demo_snapshot();
        s.method = "mavlink".into();
        let osd = s.osd.as_mut().unwrap();
        (osd.motor_on, osd.in_air) = (false, false);
        let ago = |secs| {
            Instant::now()
                .checked_sub(Duration::from_secs(secs))
                .unwrap()
        };
        s.fc_warning = Some(("PreArm: GPS 1: Bad fix".into(), ago(29)));
        assert_eq!(notice(&s), None);
        s.autopilot_unready = true;
        let told = |s: &Snapshot| {
            let told = notice(s).unwrap();
            assert_eq!(told.title, "El autopiloto no está listo");
            assert_eq!(told.tone, Tone::Info, "it holds nothing by itself");
            told.detail
        };
        assert_eq!(told(&s), "GPS 1: Bad fix");
        s.fc_warning.as_mut().unwrap().1 = ago(60);
        assert_eq!(told(&s), "");
    }

    #[test]
    fn a_mavlink_vehicle_that_cannot_take_off_is_said_before_asking() {
        let mut s = demo_snapshot();
        (s.method, s.home, s.gps_streak_s) = ("mavlink".into(), None, 0);
        s.input_source = InputSource::Keyboard;
        let gate = |s: &Snapshot| takeoff_gate(s, &Settings::default());
        s.osd.as_mut().unwrap().sats = 6;
        assert!(matches!(gate(&s), TakeoffGate::Confirm(_)));
        s.osd.as_mut().unwrap().sats = 5;
        assert!(matches!(gate(&s), TakeoffGate::Blocked(why) if why.contains("Hacen falta 6")));
        s.no_takeoff_mode = true;
        assert!(matches!(gate(&s), TakeoffGate::Blocked(why) if why.contains("Loiter")));
    }

    #[test]
    fn damaged_video_takes_priority_over_keyboard_and_missing_home() {
        let mut s = demo_snapshot();
        s.home = None;
        s.pad_connected = false;
        s.input_source = InputSource::Keyboard;
        s.video_recovering = true;
        let st = Settings::default();
        assert!(
            matches!(takeoff_gate(&s, &st), TakeoffGate::Blocked(why) if why.contains("vídeo"))
        );
        s.video_recovering = false;
        assert_eq!(
            takeoff_gate(&s, &st),
            TakeoffGate::Confirm(TakeoffConsent {
                keyboard: true,
                no_gps: true
            })
        );
    }

    #[test]
    fn poor_link_is_not_hidden_by_missing_home_or_controller() {
        let mut s = demo_snapshot();
        s.home = None;
        s.pad_connected = false;
        s.link_health = Some(cometa_core::link_health::LinkHealth::evaluate(
            Some(5.0),
            None,
            None,
            0,
            0,
            0,
            0,
            0,
            None,
            None,
        ));
        assert!(matches!(
            takeoff_gate(&s, &Settings::default()),
            TakeoffGate::Blocked(why) if why.contains("Enlace inestable")
        ));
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
        assert_eq!(
            takeoff_gate(&s, &st),
            TakeoffGate::Confirm(TakeoffConsent {
                keyboard: false,
                no_gps: true
            })
        );
        st.allow_no_gps_flight = true;
        assert_eq!(
            takeoff_gate(&s, &st),
            TakeoffGate::Confirm(TakeoffConsent {
                keyboard: false,
                no_gps: true
            }),
            "con el modo activo también se confirma"
        );
        s.batt.as_mut().unwrap().soc = 12;
        assert!(matches!(takeoff_gate(&s, &st), TakeoffGate::Blocked(w) if w.contains("Batería")));
        assert_eq!(takeoff_gate(&demo_snapshot(), &st), TakeoffGate::Go);
    }

    fn live_mavlink() -> Snapshot {
        use cometa_core::link_health::LinkHealth;
        let mut s = demo_snapshot();
        s.method = "mavlink".into();
        s.dry = true;
        s.serial_hex = "sys1".into();
        // What the driver publishes in SEGURO: the vehicle link grants the authority.
        s.authority = cometa_core::drivers::mavlink::vehicle_authority(true, true);
        s.link_health = Some(LinkHealth::evaluate(
            Some(0.1),
            None,
            None,
            0,
            0,
            0,
            0,
            0,
            None,
            None,
        ));
        if let Some(osd) = s.osd.as_mut() {
            osd.motor_on = false;
            osd.in_air = false;
            osd.on_ground = true;
        }
        s
    }

    fn stick_caps(commands: bool) -> cometa_core::driver::Capabilities {
        cometa_core::driver::Capabilities {
            telemetry: true,
            sticks: true,
            commands,
            ..cometa_core::driver::Capabilities::default()
        }
    }

    #[test]
    fn dronebridge_preset_is_udpout_14550_and_udpin_stays_sitl() {
        assert_eq!(
            dronebridge_endpoint("10.0.0.8").as_deref(),
            Some("udpout:10.0.0.8:14550")
        );
        assert_eq!(
            dronebridge_endpoint("  10.0.0.8  ").as_deref(),
            Some("udpout:10.0.0.8:14550")
        );
        assert_eq!(
            mavlink_profile("udpout:10.0.0.8:14550"),
            MavlinkProfile::DroneBridge
        );
        assert_eq!(mavlink_profile("udpin:0.0.0.0:14550"), MavlinkProfile::Sitl);
        assert_eq!(
            mavlink_profile("udpin:127.0.0.1:14550"),
            MavlinkProfile::Sitl
        );
        assert_eq!(
            mavlink_profile("serial:COM4:57600"),
            MavlinkProfile::Unvalidated
        );
        assert_eq!(
            mavlink_profile("udpout:10.0.0.8:14551"),
            MavlinkProfile::Unvalidated
        );
        assert_eq!(
            mavlink_profile("udpout:0.0.0.0:14550"),
            MavlinkProfile::Unvalidated
        );
        assert_eq!(
            mavlink_profile("udpout::14550"),
            MavlinkProfile::Unvalidated
        );
        assert_eq!(mavlink_profile(""), MavlinkProfile::Unvalidated);
        assert!(dronebridge_endpoint("0.0.0.0").is_none());
        assert!(dronebridge_endpoint("").is_none());
        assert!(dronebridge_endpoint("10.0.0.8:14550").is_none());
    }

    #[test]
    fn a_live_mavlink_vehicle_can_leave_safe_and_never_asks_for_wifi_recovery() {
        let mut snap = live_mavlink();
        assert!(snap.dry && snap.control_ready());
        assert_eq!(
            mavlink_leave_safe("udpout:10.0.0.8:14550", stick_caps(true), &snap),
            Ok(())
        );
        // Linked but without a position yet: wait for the vehicle, never re-pair.
        snap.osd = None;
        snap.authority = None;
        snap.session_age_s = Some(30.0);
        assert!(!cold_recovery_required(Some(&snap)));
        assert_eq!(
            mavlink_leave_safe("udpout:10.0.0.8:14550", stick_caps(true), &snap),
            Err(MavlinkHold::NoPosition)
        );
    }

    #[test]
    fn safe_stays_on_without_a_validated_profile_or_vehicle() {
        let snap = live_mavlink();
        let caps = stick_caps(true);
        assert_eq!(
            mavlink_leave_safe("serial:/dev/ttyUSB0:57600", caps, &snap),
            Err(MavlinkHold::UnvalidatedProfile)
        );
        assert_eq!(
            mavlink_leave_safe("udpout:10.0.0.8:14540", caps, &snap),
            Err(MavlinkHold::UnvalidatedProfile)
        );
        let mut blind = snap.clone();
        blind.osd = None;
        blind.link_health = None;
        blind.stage = Stage::Connecting;
        assert_eq!(
            mavlink_leave_safe("udpout:10.0.0.8:14550", caps, &blind),
            Err(MavlinkHold::NoVehicle)
        );
    }

    #[test]
    fn capabilities_gate_sticks_and_takeoff() {
        let endpoint = "udpout:10.0.0.8:14550";
        let snap = live_mavlink();
        let mut caps = stick_caps(true);
        caps.sticks = false;
        assert_eq!(
            mavlink_leave_safe(endpoint, caps, &snap),
            Err(MavlinkHold::NoStickCapability)
        );
        caps.sticks = true;
        caps.commands = false;
        assert_eq!(mavlink_leave_safe(endpoint, caps, &snap), Ok(()));
        assert_eq!(
            mavlink_commands(endpoint, caps, &snap),
            Err(MavlinkHold::NoCommandCapability)
        );
        caps.commands = true;
        assert_eq!(mavlink_commands(endpoint, caps, &snap), Ok(()));
    }
}
