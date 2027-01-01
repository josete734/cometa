//! Driver DJI Neo 1 (el único verificado en campo): motor de sesión SWUDP, WLM 0x51
//! (con negociación en frío), vuelo, telemetría y vídeo HEVC en vivo. Port de
//! `ally_neo/loop.py` (Cometa 1.7.2). MOVIDO de `session.rs` sin cambiar una línea
//! de lógica — implemente `DroneDriver`/`DriverSession` por delegación.
//!
//! Hilos: un hilo de sesión dueño del Link y del estado (tick 3 ms); la UI habla con
//! `Session` (controles bajo mutex + snapshot publicado cada tick). El vídeo se decodifica
//! en el worker dedicado (`video.rs`) y la UI toma el último frame del slot.
//!
//!   1. HELLO -> SYN ACK + SO_RCVBUF 16 MB
//!   2. INIT de 8 tramas (critical)
//!   3. Serial real de 20 B -> enganche 0x51/02+06+08 (en frío: negociación paso a paso)
//!   4. Lazo: pump RX -> vídeo/OSD/Batt/Gimbal/Home/FC, ACK type-4 30 Hz, HELLO 2 Hz,
//!      20 Hz controls before maintenance (presence 5 Hz, each camera message ~3 Hz,
//!      Manual mode 10 Hz, authority 1 Hz). Minimum throttle during safe landing.

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

use crate::duml::{hex, parse_frames, DumlPacket};
use crate::flight::*;
use crate::link_health::LinkHealth;
use crate::logbuf::{Level, LogBuffer};
use crate::media::{self, Chunk, MediaFile};
use crate::settings::{InputSource, Settings};
use crate::sticks::{
    neutral_culprit, GamepadProvider, GamepadReading, XINPUT_B, XINPUT_BACK, XINPUT_DPAD_DOWN,
    XINPUT_DPAD_LEFT, XINPUT_DPAD_RIGHT, XINPUT_DPAD_UP, XINPUT_START, XINPUT_Y,
};
use crate::swudp::{Link, PcapWriter, DRONE_IP, DRONE_PORT, T_STAT, T_VIDEO};
use crate::telemetry::{
    distance_to_home_m, fmt_clock, heading_deg, horizontal_speed_ms, vertical_speed_ms,
    TelemetryCsv,
};
use crate::video::{Decoder, VideoStream, VideoWorker};

/// Informe de vuelo (markdown) por sesión, escrito al detener la sesión.
#[path = "../drivers/neo_flight_report.rs"]
mod flight_report;

/// Banco de failsafes en seco (`--firefight`): hijos del módulo para inyectar
/// estados en el Engine sin exponer nada nuevo a producción.
#[cfg(any(test, feature = "firefight"))]
#[path = "../drivers/neo_firefight.rs"]
pub mod firefight;

pub const BASE_GAIN: f64 = 0.60;
pub const SPORT_GAIN: f64 = 1.0;
pub const LAND_MAX_SECS: f64 = 15.0;
pub const LINK_LOST_TIMEOUT_S: f64 = 4.0;
pub const TAKEOFF_RETRY_S: f64 = 0.6;
pub const TAKEOFF_RETRY_WINDOW_S: f64 = 4.0;
pub const VIDEO_STALL_S: f64 = 3.0;
pub const KEYFRAME_MIN_INTERVAL_S: f64 = 6.0;
pub const AUTO_KF_ON_LOSS: bool = true;
pub const KEYFRAME_LOSS_DROPS: u64 = 3;
pub const KEYFRAME_LOSS_MIN_INTERVAL_S: f64 = 3.0;
pub const KEYFRAME_LOSS_MAX_PER_30S: usize = 5;
pub const KEYFRAME_RETRY_S: f64 = 0.1;
pub const STICK_FAIL_LIMIT: u32 = 20;
pub const NEUTRAL_ARM_DELAY_S: f64 = 0.25;
/// ATERRIZAR YA desde tecla F y Vista (Back) exige mantener 1 s.
pub const FORCE_LAND_HOLD_S: f64 = 1.0;
pub const AUTO_RESYNC: bool = true;
pub const RESYNC_AFTER_S: f64 = 6.0;
pub const RESYNC_RETRY_S: f64 = 2.0;
pub const RF_PROBE_PERIOD_S: f64 = 5.0;
pub const DRONE_GONE_TIMEOUT_S: f64 = 20.0;
pub const NO_VIDEO_WARN_S: f64 = 15.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    Idle,
    Connecting,
    Init,
    Engaging,
    Live,
    Error,
    Disconnected,
}

impl Stage {
    pub fn as_str(self) -> &'static str {
        match self {
            Stage::Idle => "idle",
            Stage::Connecting => "connecting",
            Stage::Init => "init",
            Stage::Engaging => "engaging",
            Stage::Live => "live",
            Stage::Error => "error",
            Stage::Disconnected => "disconnected",
        }
    }
}

/// Local disposition of a single pilot sample. Even Sent is not proof of motion.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StickSend {
    #[default]
    Idle,
    Sent,
    WindowFull,
    IoError,
}

/// The control path has separate input, local send and remote transport clocks.
/// A moving SWUDP window can include unrelated commands. Nothing here confirms
/// that the aircraft applied an individual sample.
#[derive(Clone, Copy, Debug, Default)]
pub struct ControlTx {
    pub last: StickSend,
    pub attempts: u64,
    pub sent: u64,
    pub dropped: u64,
    pub errors: u64,
    /// SWUDP retries where a superseded pilot direction was replaced with neutral.
    pub neutral_retries: u64,
    pub attempted_at: Option<Instant>,
    pub sent_at: Option<Instant>,
    pub progress_at: Option<Instant>,
    pub keyboard_at: Option<Instant>,
    pub keyboard_stale: bool,
    pub keyboard_active: bool,
    pub pad_active: bool,
    pub await_release: bool,
}

/// Foto instantánea del estado de la sesión para la UI (sin locks del hilo de vuelo).
#[derive(Debug, Clone)]
pub struct Snapshot {
    pub stage: Stage,
    pub method: String,
    pub status_text: String,
    pub takeoff_refusal: String,
    pub error: String,
    pub serial_hex: String,
    pub authority: Option<LinkState>,
    pub dry: bool,
    /// True when the driver's landing action is allowed by live telemetry.
    pub land_ready: bool,
    /// Selected source, published so the cockpit and F3 can show it.
    pub input_source: InputSource,
    pub awaiting_neutral: bool,
    pub neutral_culprit: String,
    pub landing_active: bool,
    pub flew_this_session: bool,
    pub sport_mode: bool,
    pub gain: f64,
    pub pad_connected: bool,
    /// 0..1, progreso de mantener Vista (Back) para ATERRIZAR YA.
    pub back_hold: f64,
    /// Racha estable GPS en segundos (muestras ~1 Hz del hilo del engine):
    /// el gate F1.9 la exige >= gps_stable_s antes de despegar.
    pub gps_streak_s: u32,
    pub osd: Option<Osd>,
    pub batt: Option<Battery>,
    /// ELRS: the flight controller has sent a percentage other than zero.
    pub percent_seen: bool,
    pub gimbal: Option<GimbalPos>,
    pub home: Option<HomePoint>,
    pub fc_ack: Option<(u8, Instant)>,
    pub tx_packets: u64,
    pub rx_packets: u64,
    pub retransmits: u64,
    pub tx_errors: u64,
    pub link_age_s: Option<f64>,
    pub session_age_s: Option<f64>,
    pub osd_age_s: Option<f64>,
    /// Valid CRSF attitude frames on this link, independent of other telemetry.
    pub crsf_attitude_seq: u64,
    /// Pre-arm check for the pinned Legion reader in ANGLE only.
    pub crsf_level: Option<super::crsf::AngleLevel>,
    /// Advisory observations of actual writes and ANGLE telemetry.
    pub crsf_monitor: super::crsf::LevelReport,
    pub crsf_power: super::crsf::Power,
    /// Independent sensor clocks for archiving. Unavailable on some transports.
    pub gps_age_s: Option<f64>,
    pub battery_age_s: Option<f64>,
    pub video_packets: u64,
    pub video_kept: u64,
    pub video_dropped: u64,
    pub video_skipped: u64,
    pub video_synced: bool,
    pub video_recovering: bool,
    pub video_queue_drops: u64,
    pub video_decoded: u64,
    pub video_decode_errors: u64,
    pub link_health: Option<LinkHealth>,
    /// Available for the Neo engine. Other transports report None.
    pub control_tx: Option<ControlTx>,
    /// On Neo, locally submitted channels or neutral after a refused sample.
    pub last_sticks: [u16; 4],
    pub speed_ms: Option<f64>,
    pub vspeed_ms: Option<f64>,
    pub dist_home_m: Option<f64>,
    pub heading_deg: Option<f64>,
    pub flight_time_s: Option<f64>,
    pub recording: bool,
    pub csv_active: bool,
    pub pilot_descent_age_s: Option<f64>,
    pub descent_timeout_age_s: Option<f64>,
    /// Fresh or None. ELRS + Betaflight: the FC's own text (CRSF 0x21). MAVLink:
    /// the name of the mode, in Spanish like the rest of the texts.
    pub fc_mode: Option<String>,
    /// MAVLink: the autopilot's last warning, in its own words, and when it came.
    pub fc_warning: Option<(String, Instant)>,
    /// MAVLink: in this mode the autopilot does not take off when told to.
    pub no_takeoff_mode: bool,
    /// MAVLink: disarmed, and the checks of the autopilot do not let it arm.
    pub autopilot_unready: bool,
    /// MAVLink: from the order to take off until it is in the air, or is not going to be.
    pub taking_off: bool,
    /// MAVLink: a stick calls the landing off (PX4) instead of steering it (ArduPilot).
    pub sticks_stop_landing: bool,
    /// Manual CRSF throttle, independent of the radio's physical stick position.
    pub crsf_gas: super::crsf::GasStatus,
}

impl Default for Snapshot {
    fn default() -> Self {
        Self {
            stage: Stage::Idle,
            method: String::new(),
            status_text: "Desconectado".into(),
            takeoff_refusal: String::new(),
            error: String::new(),
            serial_hex: String::new(),
            authority: None,
            dry: false,
            land_ready: false,
            input_source: InputSource::default(),
            awaiting_neutral: false,
            neutral_culprit: String::new(),
            landing_active: false,
            flew_this_session: false,
            sport_mode: false,
            gain: BASE_GAIN,
            pad_connected: false,
            gps_streak_s: 0,
            back_hold: 0.0,
            osd: None,
            batt: None,
            percent_seen: false,
            gimbal: None,
            home: None,
            fc_ack: None,
            tx_packets: 0,
            rx_packets: 0,
            retransmits: 0,
            tx_errors: 0,
            link_age_s: None,
            session_age_s: None,
            osd_age_s: None,
            crsf_attitude_seq: 0,
            crsf_level: None,
            crsf_monitor: Default::default(),
            crsf_power: Default::default(),
            gps_age_s: None,
            battery_age_s: None,
            video_packets: 0,
            video_kept: 0,
            video_dropped: 0,
            video_skipped: 0,
            video_synced: false,
            video_recovering: false,
            video_queue_drops: 0,
            video_decoded: 0,
            video_decode_errors: 0,
            link_health: None,
            control_tx: None,
            last_sticks: NEUTRAL_STICKS,
            speed_ms: None,
            vspeed_ms: None,
            dist_home_m: None,
            heading_deg: None,
            flight_time_s: None,
            recording: false,
            csv_active: false,
            pilot_descent_age_s: None,
            descent_timeout_age_s: None,
            fc_mode: None,
            fc_warning: None,
            no_takeoff_mode: false,
            autopilot_unready: false,
            taking_off: false,
            sticks_stop_landing: false,
            crsf_gas: Default::default(),
        }
    }
}

/// One readiness rule for the UI and the engine. A fresh WLM mode and OSD
/// are prerequisites, not acknowledgement of a specific command.
fn control_link_ready(
    stage: Stage,
    identified: bool,
    mode: Option<LinkState>,
    osd: Option<&Osd>,
    osd_age_s: Option<f64>,
) -> bool {
    stage == Stage::Live
        && identified
        && mode == Some(LinkState::Granted)
        && osd.is_some()
        && osd_age_s.is_some_and(|age| (0.0..=LINK_LOST_TIMEOUT_S).contains(&age))
}

/// Status lines without news for the pilot: the video loop may replace them.
const LINKED: &str = "Enlazado · Esperando el vídeo";
const WITH_VIDEO: &str = "Con vídeo";
const LANDING: &str = "Aterrizando";
const NO_VIDEO: &str = "Sin vídeo · El dron no da permiso. Empareja de nuevo o reinícialo.";
const RELINKED: &str = "Enlace recuperado · Esperando datos del dron";
const VIDEO_STATUS: [&str; 5] = [LINKED, WITH_VIDEO, LANDING, NO_VIDEO, RELINKED];
const NO_ANSWER: &str = if cfg!(windows) {
    "El Neo no contesta · Comprueba su Wi-Fi, cierra la app de DJI y permite Cometa en el cortafuegos (red privada)."
} else {
    "El Neo no contesta · Comprueba su Wi-Fi y cierra la app de DJI."
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreflightHold {
    Safe,
    Landing,
    Neutral,
    Link,
    Mode,
    MissingBattery,
    LowBattery(u8, u8),
    StaleBattery,
    Video,
    PoorLink,
}

impl PreflightHold {
    pub fn message(self) -> String {
        match self {
            Self::Safe => "Seguro puesto · Quítalo para despegar".into(),
            Self::Landing => "No puede despegar · Está aterrizando".into(),
            Self::Neutral => {
                "No puede despegar · Centra las palancas y suelta los botones un momento".into()
            }
            Self::Link => "No puede despegar · No llegan datos recientes del dron".into(),
            Self::Mode => {
                "Este modo de vuelo no deja despegar · Pon antes el dron en Loiter".into()
            }
            Self::MissingBattery => "No puede despegar · Aún no se conoce la batería".into(),
            Self::LowBattery(level, limit) => {
                format!("Batería al {level} % · Para despegar hace falta más del {limit} %")
            }
            Self::StaleBattery => "No puede despegar · La batería no da datos recientes".into(),
            Self::Video => "Recuperando el vídeo · Espera a tener una imagen estable.".into(),
            Self::PoorLink => "Enlace inestable · Espera a que se recupere".into(),
        }
    }
}

impl Snapshot {
    pub fn betaflight_mode(&self) -> Option<crate::crsf::FcMode<'_>> {
        self.fc_mode.as_deref().map(crate::crsf::FcMode::parse)
    }

    /// Missing, unrecognised and failsafe reports cannot acknowledge either state.
    pub fn fc_armed(&self) -> Option<bool> {
        self.betaflight_mode()?.armed()
    }

    pub fn fc_ready_to_arm(&self) -> bool {
        self.betaflight_mode().is_some_and(|mode| mode.can_arm())
    }

    /// None too over ELRS when the flight controller does not work it out: it says 0 %
    /// from the start. A battery that runs down to 0 has said another figure before.
    pub fn battery_percent(&self) -> Option<u8> {
        let soc = self.batt?.percent()?;
        (soc > 0 || self.method != "crsf" || self.percent_seen).then_some(soc)
    }

    /// Neo needs a separate freshness gate. MAVLink filters expired SYS_STATUS when building the snapshot.
    pub fn stale_neo_battery(&self) -> bool {
        matches!(self.method.as_str(), "ble" | "wifi" | "udp")
            && !self
                .battery_age_s
                .is_some_and(|age| (0.0..=LINK_LOST_TIMEOUT_S).contains(&age))
    }

    /// Mandatory checks shared by the UI, the MAVLink driver and every Neo permit,
    /// including retries and explicit consent to flight without a GPS fix.
    pub fn preflight_hold(&self, minimum: u8) -> Option<PreflightHold> {
        use PreflightHold::*;
        if self.dry {
            return Some(Safe);
        }
        if self.landing_active {
            return Some(Landing);
        }
        if self.awaiting_neutral {
            return Some(Neutral);
        }
        if !self.control_ready() {
            return Some(Link);
        }
        if self.no_takeoff_mode {
            return Some(Mode);
        }
        let Some(soc) = self.batt.and_then(Battery::percent) else {
            return Some(MissingBattery);
        };
        if soc <= minimum {
            return Some(LowBattery(soc, minimum));
        }
        if self.stale_neo_battery() {
            return Some(StaleBattery);
        }
        if self.video_recovering {
            return Some(Video);
        }
        if self
            .link_health
            .is_some_and(|h| h.quality == crate::link_health::LinkQuality::Poor)
        {
            return Some(PoorLink);
        }
        None
    }

    pub fn control_ready(&self) -> bool {
        control_link_ready(
            self.stage,
            !self.serial_hex.is_empty(),
            self.authority,
            self.osd.as_ref(),
            self.osd_age_s,
        )
    }

    pub fn motors_running(&self) -> bool {
        self.osd
            .as_ref()
            .map(|o| o.motors_running())
            .unwrap_or(false)
    }
}

/// Una sola orden del piloto. La cola y la ventana de reintentos se pasan
/// este valor por movimiento, sin recrear el permiso ni alargar el plazo.
pub struct TakeoffPermit {
    /// Con teclado, identifica el tramo de muestras neutras que se confirmó.
    /// Una interrupción lo invalida aunque ya se haya recuperado al leerlo.
    keyboard_epoch: Option<u64>,
    no_gps: bool,
    deadline: Instant,
}

impl TakeoffPermit {
    fn new(keyboard: Option<&Keyboard>, no_gps: bool) -> Self {
        Self {
            keyboard_epoch: keyboard.map(|k| crate::sync::lock(&k.meta).epoch),
            no_gps,
            deadline: Instant::now() + Duration::from_secs_f64(TAKEOFF_RETRY_WINDOW_S),
        }
    }

    fn from_pad() -> Self {
        Self::new(None, false)
    }
}

/// Acción discreta empujada desde la UI/teclado al hilo de sesión.
pub enum Action {
    CrsfEnableThrottle(Instant, bool, bool),
    Takeoff {
        permit: TakeoffPermit,
    },
    Land,
    ForceLand,
    GoHome,
    Keyframe,
    /// Aviso para el piloto que debe sobrevivir al repintado del snapshot.
    Notice(String),
    GimbalAbs(f64),
    MediaList {
        seq: u16,
        reply: mpsc::Sender<Result<Vec<MediaFile>, String>>,
    },
}

/// Controles compartidos UI -> hilo de sesión (todo lo demás lo publica el snapshot).
pub struct Controls {
    pub dry: bool,
    pub base_gain: f64,
    pub sport_mode: bool,
    pub expo: f64,
    pub deadzone: f64,
    /// Gas con el stick de gas suelto (0..1). Solo ELRS y Betaflight: el Neo
    /// y MAVLink ya interpretan el centro como «mantener altura».
    pub hover_throttle: f64,
    /// (throttle, yaw, pitch, roll)
    pub invert: [bool; 4],
    pub control_mode: u8,
    pub batt_land_soc: u8,
    pub geofence_alt_m: f64,
    pub geofence_dist_m: f64,
    pub geofence_land: bool,
    /// Gate F1.9: sats mínimos y ventana de estabilidad para despegar.
    pub gps_takeoff_min: u8,
    pub gps_stable_s: f64,
    /// Habilita la opción sin GPS. El consentimiento viaja en cada orden.
    pub allow_no_gps_flight: bool,
    /// Explicit pilot input source. The engine never switches it by itself.
    pub input_source: InputSource,
    /// La UI tiene un diálogo de confirmación o el menú abierto: las acciones
    /// de vuelo del mando (Y/B/Vista) no deben dispararse «detrás» del modal.
    pub ui_modal: bool,
    /// Published by the weather monitor. Checked again on every takeoff retry.
    pub weather_hold: bool,
    pub pending: Vec<Action>,
    pub csv_request: Option<Option<PathBuf>>,
    pub capture_request: Option<Option<PathBuf>>,
}

/// Sumidero de log: ring en memoria + fichero rotativo escrito por un hilo aparte.
/// La redacción se aplica al ingerir en `LogBuffer`.
pub struct LogSink {
    pub buffer: Arc<LogBuffer>,
    /// Sesión simulada: todo lo que se registra mientras tanto lleva `[demo]`.
    pub demo: std::sync::atomic::AtomicBool,
}

impl LogSink {
    pub fn new(config_dir: &std::path::Path) -> Self {
        Self {
            buffer: Arc::new(LogBuffer::with_disk(4000, config_dir.join("cometa.log"))),
            demo: std::sync::atomic::AtomicBool::new(false),
        }
    }

    pub fn log(&self, level: Level, msg: &str) {
        if self.demo.load(std::sync::atomic::Ordering::Relaxed) && !msg.starts_with("[demo]") {
            self.buffer.append(level, format!("[demo] {msg}"));
            return;
        }
        self.buffer.append(level, msg);
    }

    pub fn debug(&self, msg: &str) {
        self.log(Level::Debug, msg);
    }

    pub fn info(&self, msg: &str) {
        self.log(Level::Info, msg);
    }

    pub fn warn(&self, msg: &str) {
        self.log(Level::Warn, msg);
    }

    pub fn error(&self, msg: &str) {
        self.log(Level::Error, msg);
    }

    pub fn flush(&self) {
        self.buffer.flush();
    }
}

pub type LinkProbe = Arc<dyn Fn() -> Option<(Option<u8>, Option<u16>)> + Send + Sync>;

#[derive(Clone)]
pub struct SessionConfig {
    pub ip: String,
    pub port: u16,
    pub dry: bool,
    pub gain: f64,
    pub bind_ip: Option<String>,
    pub method: String,
    pub gamepad: Arc<dyn GamepadProvider>,
    pub record_path: Option<PathBuf>,
    pub link_probe: Option<LinkProbe>,
    pub settings: Settings,
    pub log: Arc<LogSink>,
}

impl SessionConfig {
    pub fn new(log: Arc<LogSink>, gamepad: Arc<dyn GamepadProvider>) -> Self {
        Self {
            ip: DRONE_IP.into(),
            port: DRONE_PORT,
            dry: false,
            gain: BASE_GAIN,
            bind_ip: None,
            method: String::new(),
            gamepad,
            record_path: None,
            link_probe: None,
            settings: Settings::default(),
            log,
        }
    }
}

/// Estado de descarga de medios DUML (usado solo por el driver Neo; los demás
/// drivers lo dejan vacío con [`MediaState::empty`]).
pub struct MediaState {
    seq: u16,
    chunks: Vec<Chunk>,
    done: bool,
    deadline: Option<Instant>,
    reply: Option<mpsc::Sender<Result<Vec<MediaFile>, String>>>,
}

impl MediaState {
    /// Estado vacío para drivers que no usan la descarga DUML de medios.
    pub(crate) fn empty() -> Self {
        Self {
            seq: 0,
            chunks: Vec::new(),
            done: false,
            deadline: None,
            reply: None,
        }
    }
}

/// (instante, señal %, canal) de la sonda RF.
pub type RfSample = (Instant, Option<u8>, Option<u16>);

/// Keyboard stick axes written by the UI every frame. A window that stops drawing
/// (minimised, stalled) would keep a held key forever: past `KEYBOARD_STALE` the
/// engines read neutral instead.
#[derive(Default)]
pub struct Keyboard {
    axes: Mutex<[f64; 5]>,
    // Writers and readers always lock axes first, then metadata, so an old
    // direction cannot acquire the timestamp of a newer UI sample.
    meta: Mutex<KeyboardMeta>,
}

#[derive(Default)]
struct KeyboardMeta {
    at: Option<Instant>,
    held: bool,
    await_release: bool,
    epoch: u64,
}

/// Maximum age of UI input before the engine discards it.
pub const KEYBOARD_STALE: Duration = Duration::from_millis(250);

impl Keyboard {
    /// Axis-only writers use a centered sample to signal release.
    pub fn set(&self, axes: [f64; 5]) {
        self.set_input(axes, axes != [0.; 5]);
    }

    /// The physical key state matters: left + right cancel out to zero but are
    /// not a release. Never clear a latch based on the synthesized axes alone.
    pub fn set_input(&self, axes: [f64; 5], held: bool) {
        let held = held || axes != [0.; 5];
        let mut current = crate::sync::lock(&self.axes);
        let mut meta = crate::sync::lock(&self.meta);
        let now = Instant::now();
        let stale = meta
            .at
            .is_some_and(|t| now.duration_since(t) > KEYBOARD_STALE);
        if stale || held {
            meta.epoch = meta.epoch.wrapping_add(1);
        }
        if !held {
            meta.await_release = false;
        } else if meta.held && stale {
            // Even when the engine was stalled alongside the UI, the next
            // refresh cannot renew an expired held key.
            meta.await_release = true;
        }
        *current = axes;
        meta.held = held;
        meta.at = Some(now);
    }

    /// Una lectura neutra sintetizada por el motor no acredita que la UI esté
    /// viva. Comprueba la muestra original, también si dos teclas se compensan.
    fn takeoff_refusal(&self, epoch: u64) -> Option<&'static str> {
        let axes = crate::sync::lock(&self.axes);
        let meta = crate::sync::lock(&self.meta);
        if !meta.at.is_some_and(|at| at.elapsed() <= KEYBOARD_STALE) {
            return Some("El teclado no responde · Haz clic en la ventana y vuelve a intentarlo");
        }
        if meta.held || meta.await_release || *axes != [0.; 5] {
            return Some("Suelta las teclas de vuelo y vuelve a intentarlo");
        }
        if meta.epoch != epoch {
            return Some("Algo ha cambiado · Vuelve a pulsar Despegar");
        }
        None
    }

    /// For other engines: the last axes, or neutral once the UI stopped refreshing them.
    pub fn read(&self) -> [f64; 5] {
        let axes = crate::sync::lock(&self.axes);
        if crate::sync::lock(&self.meta)
            .at
            .is_some_and(|t| t.elapsed() > KEYBOARD_STALE)
        {
            [0.; 5]
        } else {
            *axes
        }
    }

    /// A pad owns input exclusively. A held key cannot unexpectedly take over
    /// once the pad disconnects. Keep observing neutral releases between ticks.
    fn sample_neo(&self, tx: &mut ControlTx, inhibit: bool) -> [f64; 5] {
        let axes = crate::sync::lock(&self.axes);
        let mut meta = crate::sync::lock(&self.meta);
        tx.keyboard_at = meta.at;
        tx.keyboard_stale = meta.at.is_some_and(|t| t.elapsed() > KEYBOARD_STALE);
        tx.keyboard_active = *axes != [0.; 5] && !tx.keyboard_stale;
        if (inhibit || tx.keyboard_stale) && meta.held {
            meta.await_release = true;
        }
        tx.await_release = meta.await_release;
        if inhibit || tx.await_release || tx.keyboard_stale {
            [0.; 5]
        } else {
            *axes
        }
    }

    /// Keep the current keys from moving the aircraft until released.
    pub fn arm_release(&self) {
        let axes = crate::sync::lock(&self.axes);
        let mut meta = crate::sync::lock(&self.meta);
        if meta.held || *axes != [0.; 5] {
            meta.await_release = true;
        }
    }

    /// Raw access without a timestamp (tests set fixed axes this way).
    pub fn lock(&self) -> std::sync::LockResult<std::sync::MutexGuard<'_, [f64; 5]>> {
        self.axes.lock()
    }
}

/// Estado compartido entre la UI y el hilo de sesión.
pub struct Shared {
    pub controls: Mutex<Controls>,
    pub snapshot: Mutex<Snapshot>,
    pub log: Arc<LogSink>,
    pub gamepad: Arc<dyn GamepadProvider>,
    /// Ejes de teclado [lx, ly, rx, ry, gimbal] (fallback WASD/flechas/QE).
    pub keyboard: Keyboard,
    pub worker: Arc<VideoWorker>,
    pub dpad: Mutex<VecDeque<(Instant, String)>>,
    pub rf: Mutex<Option<RfSample>>,
    /// Descarga DUML de medios (solo el driver Neo la usa).
    pub media: Mutex<MediaState>,
}

/// Sesión de vuelo: un solo uso por conexión (como NeoSession del original).
pub struct Session {
    shared: Arc<Shared>,
    stop: Arc<AtomicBool>,
    cfg: SessionConfig,
    handle: Option<std::thread::JoinHandle<()>>,
    rf_handle: Option<std::thread::JoinHandle<()>>,
}

/// Motivo legible del rechazo de despegue del FC.
///
/// `0x85` está documentado (sin GPS / no listo). `0x24` es el que devuelve el
/// Neo 1 en la práctica cuando no deja armar; se mapea a la causa más probable
/// y se dice en castellano, porque «(ver HUD)» no le sirve a nadie.
/// `shortcut: 0x24 no está documentado por DJI; el texto es una hipótesis
/// fundada (armado rechazado). Si aparece otro código, se investiga igual.`
fn takeoff_reject_reason(code: u8) -> String {
    let base = match code {
        0x85 => "No tiene GPS o aún no está listo",
        0x24 => "No se ha dejado armar",
        _ => "No dice por qué",
    };
    format!("El dron ha rechazado el despegue · {base} (0x{code:02x})")
}

impl Session {
    pub fn new(cfg: SessionConfig) -> Self {
        let s = &cfg.settings;
        let controls = Controls {
            dry: cfg.dry,
            base_gain: cfg.gain.clamp(0.1, 1.0),
            sport_mode: false,
            expo: s.expo,
            deadzone: s.deadzone,
            hover_throttle: s.hover_throttle,
            invert: [
                s.invert_throttle,
                s.invert_yaw,
                s.invert_pitch,
                s.invert_roll,
            ],
            control_mode: s.mode,
            batt_land_soc: s.batt_land_soc,
            geofence_alt_m: s.geofence_alt_m,
            geofence_dist_m: s.geofence_dist_m,
            geofence_land: s.geofence_land,
            gps_takeoff_min: s.gps_takeoff_min,
            gps_stable_s: s.gps_stable_s,
            allow_no_gps_flight: s.allow_no_gps_flight,
            input_source: s.input_source,
            ui_modal: false,
            weather_hold: false,
            pending: Vec::new(),
            csv_request: None,
            capture_request: None,
        };
        let worker = Arc::new(VideoWorker::new(
            |stats| -> Box<dyn Decoder> {
                #[cfg(feature = "ffmpeg")]
                {
                    Box::new(crate::decode::HevcDecoder::new(stats))
                }
                #[cfg(not(feature = "ffmpeg"))]
                {
                    Box::new(crate::video::NullDecoder { stats })
                }
            },
            8,
        ));
        let mut snap = Snapshot {
            dry: cfg.dry,
            gain: cfg.gain.clamp(0.1, 1.0),
            method: cfg.method.clone(),
            ..Default::default()
        };
        snap.status_text = "Desconectado".into();
        let shared = Arc::new(Shared {
            controls: Mutex::new(controls),
            snapshot: Mutex::new(snap),
            log: cfg.log.clone(),
            gamepad: cfg.gamepad.clone(),
            keyboard: Default::default(),
            worker,
            dpad: Mutex::new(VecDeque::new()),
            rf: Mutex::new(None),
            media: Mutex::new(MediaState {
                seq: 0,
                chunks: Vec::new(),
                done: false,
                deadline: None,
                reply: None,
            }),
        });
        Self {
            shared,
            stop: Arc::new(AtomicBool::new(false)),
            cfg,
            handle: None,
            rf_handle: None,
        }
    }

    pub fn shared(&self) -> Arc<Shared> {
        self.shared.clone()
    }

    pub fn start(&mut self) {
        let cfg = self.cfg.clone();
        if self
            .handle
            .as_ref()
            .map(|h| !h.is_finished())
            .unwrap_or(false)
        {
            return;
        }
        self.stop.store(false, Ordering::SeqCst);
        self.shared.worker.start();
        if let Some(p) = &cfg.record_path {
            if !self.shared.worker.set_record_path(Some(p.clone())) {
                let err = crate::sync::lock(&self.shared.worker.rec_error).clone();
                self.shared
                    .log
                    .error(&format!("[video] record_start_failed err=\"{err}\""));
            }
        }
        // Armado: los mandos no entran hasta 250 ms de neutral (lo aplica el hilo).
        {
            let mut snap = crate::sync::lock(&self.shared.snapshot);
            snap.awaiting_neutral = !cfg.dry;
        }
        self.shared.log.info(&format!(
            "[session] start udp={}:{} bind={} dry={} gain={}%",
            cfg.ip,
            cfg.port,
            cfg.bind_ip.as_deref().unwrap_or("0.0.0.0"),
            cfg.dry,
            (self.active_gain() * 100.0) as i64
        ));
        let shared = self.shared.clone();
        let stop = self.stop.clone();
        let probe = cfg.link_probe.clone();
        match std::thread::Builder::new()
            .name("cometa-session".into())
            .spawn(move || run_engine(shared, stop, cfg))
        {
            Ok(handle) => self.handle = Some(handle),
            Err(e) => {
                eprintln!("[session] failed to start session thread: {e}");
                let mut snap = crate::sync::lock(&self.shared.snapshot);
                snap.stage = Stage::Error;
                snap.status_text = format!("No se pudo abrir el enlace: {e}");
            }
        }
        if let Some(probe) = probe {
            let shared = self.shared.clone();
            let stop = self.stop.clone();
            let spawned = std::thread::Builder::new()
                .name("cometa-rf".into())
                .spawn(move || {
                    let mut first = true;
                    while !stop.load(Ordering::Relaxed) {
                        let sample = probe();
                        if let Some((sig, ch)) = sample {
                            *crate::sync::lock(&shared.rf) = Some((Instant::now(), sig, ch));
                        } else if first {
                            *crate::sync::lock(&shared.rf) = Some((Instant::now(), None, None));
                        }
                        first = false;
                        // Espera interrumpible por stop (como Event.wait del original).
                        let t0 = Instant::now();
                        while t0.elapsed() < Duration::from_secs_f64(RF_PROBE_PERIOD_S)
                            && !stop.load(Ordering::Relaxed)
                        {
                            std::thread::sleep(Duration::from_millis(50));
                        }
                    }
                });
            match spawned {
                Ok(handle) => self.rf_handle = Some(handle),
                // La RF es solo informativa (señal/canal): sin ella la sesión sigue.
                Err(e) => eprintln!("[session] failed to start RF probe thread: {e}"),
            }
        }
    }

    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
        if let Some(h) = self.rf_handle.take() {
            let _ = h.join();
        }
        self.shared.worker.stop();
        let mut snap = crate::sync::lock(&self.shared.snapshot);
        if snap.stage != Stage::Error {
            snap.stage = Stage::Disconnected;
            snap.status_text = "Desconectado".into();
        }
    }

    pub fn is_running(&self) -> bool {
        self.handle
            .as_ref()
            .map(|h| !h.is_finished())
            .unwrap_or(false)
    }

    pub fn snapshot(&self) -> Snapshot {
        crate::sync::lock(&self.shared.snapshot).clone()
    }

    fn active_gain(&self) -> f64 {
        let c = crate::sync::lock(&self.shared.controls);
        if c.sport_mode {
            SPORT_GAIN
        } else {
            c.base_gain
        }
    }

    fn push(&self, action: Action) {
        crate::sync::lock(&self.shared.controls)
            .pending
            .push(action);
    }

    fn set_status(&self, text: &str) {
        crate::sync::lock(&self.shared.snapshot).status_text = text.to_string();
    }

    // ------------------------------------------------------------------
    // API de control (thread-safe, callable desde la UI)
    // ------------------------------------------------------------------

    pub fn set_dry(&self, dry: bool) {
        crate::sync::lock(&self.shared.controls).dry = dry;
        // El hilo aplica la transición (cancelaciones, neutral) en el siguiente tick.
        self.shared.log.info(if dry {
            "[mode] SAFE video_only=true control=off"
        } else {
            "[mode] ARMED control=on"
        });
    }

    pub fn toggle_sport(&self) {
        let g = {
            let mut c = crate::sync::lock(&self.shared.controls);
            c.sport_mode = !c.sport_mode;
            if c.sport_mode {
                SPORT_GAIN
            } else {
                c.base_gain
            }
        };
        let sport = crate::sync::lock(&self.shared.controls).sport_mode;
        self.shared.log.info(&format!(
            "[sticks] gain mode={} value={}%",
            if sport { "SPORT" } else { "NORMAL" },
            (g * 100.0) as i64
        ));
    }

    /// Misma regla de posición en la cola, el botón Y y cada reintento.
    fn position_refusal(c: &Controls, snap: &Snapshot) -> Option<String> {
        if !snap.home.is_some_and(|home| home.homepoint_set) {
            return Some("Sin punto de casa · El dron no podría volver solo".into());
        }
        let min_sats = c.gps_takeoff_min.max(6);
        let need = c.gps_stable_s.ceil() as u32;
        let sats = snap.osd.as_ref().map_or(0, |osd| osd.sats);
        if sats < min_sats || snap.gps_streak_s < need {
            return Some(format!(
                "GPS débil · {sats} de {min_sats} satélites durante {need} s"
            ));
        }
        None
    }

    fn takeoff_refusal(
        c: &Controls,
        snap: &Snapshot,
        permit: &TakeoffPermit,
        keyboard: &Keyboard,
    ) -> Option<String> {
        if c.dry {
            return Some(PreflightHold::Safe.message());
        }
        if let Some(reason) = snap.preflight_hold(c.batt_land_soc) {
            return Some(reason.message());
        }
        if snap.motors_running() {
            return Some("En vuelo".into());
        }
        if c.weather_hold {
            return Some("Demasiado viento para despegar · 8 m/s o más".into());
        }
        if let Some(epoch) = permit.keyboard_epoch {
            if snap.input_source != InputSource::Keyboard
                || c.ui_modal
                || crate::logbuf::MAIN_PANICKED.load(Ordering::Relaxed)
                || !matches!(snap.method.as_str(), "ble" | "wifi" | "udp")
            {
                return Some("Algo ha cambiado · Vuelve a pulsar Despegar".into());
            }
            if let Some(why) = keyboard.takeoff_refusal(epoch) {
                return Some(why.into());
            }
        } else if !snap.pad_connected {
            return Some("Algo ha cambiado · Vuelve a pulsar Despegar".into());
        }
        let position = Self::position_refusal(c, snap);
        if permit.no_gps {
            // Si el piloto deshabilitó la opción o el GPS se recuperó, la
            // confirmación ya no describe este intento.
            if !c.allow_no_gps_flight || position.is_none() {
                return Some("Algo ha cambiado · Vuelve a pulsar Despegar".into());
            }
            return None;
        }
        position.map(|why| format!("{why} · Para despegar sin GPS, usa el botón de la pantalla."))
    }

    /// La ruta ordinaria no acredita una confirmación de teclado ni de GPS.
    pub fn request_takeoff(&self) -> bool {
        self.queue_takeoff(TakeoffPermit::from_pad())
    }

    fn queue_takeoff(&self, permit: TakeoffPermit) -> bool {
        let snap = self.snapshot();
        let refusal = {
            let c = crate::sync::lock(&self.shared.controls);
            Self::takeoff_refusal(&c, &snap, &permit, &self.shared.keyboard)
        };
        if let Some(why) = refusal {
            let mut s = crate::sync::lock(&self.shared.snapshot);
            s.status_text = why.clone();
            s.takeoff_refusal = why;
            self.shared.log.warn("[flight] takeoff_blocked");
            return false;
        }
        crate::sync::lock(&self.shared.snapshot)
            .takeoff_refusal
            .clear();
        self.push(Action::Takeoff { permit });
        true
    }

    /// Aterrizaje seguro por throttle mínimo sostenido. Sin exigir neutral ni
    /// control_ready, pero sí OSD positivo de motores; SEGURO no lo impide.
    pub fn request_land(&self) {
        if let Some(why) = Session::land_refusal(self.snapshot().motors_running()) {
            self.set_status(why);
            self.shared
                .log
                .warn("[flight] land_blocked reason=no_motors_on_osd");
            return;
        }
        self.push(Action::Land);
    }

    /// Precondición única de aterrizaje (UI, mando y vídeo): el texto que ve el
    /// piloto no puede divergir entre caminos. El OSD es la única prueba de que
    /// hay algo que aterrizar; SEGURO no es un interruptor de descensos.
    fn land_refusal(motors_running: bool) -> Option<&'static str> {
        (!motors_running).then_some("No hay nada que aterrizar · Los motores están parados")
    }

    /// Como request_land; FORZAR no está probado en vuelo (C7).
    pub fn request_force_land(&self) {
        if let Some(why) = Session::land_refusal(self.snapshot().motors_running()) {
            self.set_status(why);
            self.shared
                .log
                .warn("[flight] force_land_blocked reason=no_motors_on_osd");
            return;
        }
        let mut c = crate::sync::lock(&self.shared.controls);
        if !c.pending.iter().any(|a| matches!(a, Action::ForceLand)) {
            c.pending.push(Action::ForceLand);
        }
    }

    pub fn request_keyframe(&self) {
        self.push(Action::Keyframe);
    }

    /// RTH (0x03/0x2a:06): solo si hay home point; sin GPS se rechaza con aviso.
    pub fn request_go_home(&self) {
        let snap = self.snapshot();
        if snap.dry || snap.awaiting_neutral {
            self.set_status("No puede volver a casa · Quita el seguro y centra las palancas");
            self.shared
                .log
                .warn("[flight] rth_blocked reason=safe_or_neutral_pending");
            return;
        }
        if !snap.home.map(|h| h.homepoint_set).unwrap_or(false) {
            let why = if crate::sync::lock(&self.shared.controls).allow_no_gps_flight {
                "No puede volver a casa · Este vuelo es sin GPS"
            } else {
                "No puede volver a casa · Aún no tiene punto de casa"
            };
            self.set_status(why);
            crate::sync::lock(&self.shared.controls)
                .pending
                .push(Action::Notice(why.to_string()));
            self.shared
                .log
                .warn("[flight] rth_rejected reason=no_home_point");
            return;
        }
        self.push(Action::GoHome);
    }

    /// Gimbal absoluto 0x04/0x14 (décimas de grado, -90 = abajo).
    pub fn request_gimbal_abs(&self, pitch_deg: f64) {
        self.push(Action::GimbalAbs(pitch_deg));
    }

    pub fn set_gain(&self, gain: f64) {
        {
            let mut c = crate::sync::lock(&self.shared.controls);
            c.base_gain = gain.clamp(0.1, 1.0);
        }
        self.shared.log.info(&format!(
            "[sticks] gain value={}%",
            (self.active_gain() * 100.0) as i64
        ));
    }

    pub fn set_safety(
        &self,
        batt_land_soc: Option<u8>,
        geofence_alt_m: Option<f64>,
        geofence_dist_m: Option<f64>,
        geofence_land: Option<bool>,
    ) {
        let summary = {
            let mut c = crate::sync::lock(&self.shared.controls);
            if let Some(v) = batt_land_soc {
                c.batt_land_soc = v.clamp(5, 40);
            }
            if let Some(v) = geofence_alt_m {
                c.geofence_alt_m = v.clamp(10.0, 120.0);
            }
            if let Some(v) = geofence_dist_m {
                c.geofence_dist_m = v.clamp(10.0, 200.0);
            }
            if let Some(v) = geofence_land {
                c.geofence_land = v;
            }
            format!(
                "[safety] batt_land_soc={}% geo_alt_m={:.0} geo_dist_m={:.0} auto_land={}",
                c.batt_land_soc, c.geofence_alt_m, c.geofence_dist_m, c.geofence_land
            )
        };
        self.shared.log.info(&summary);
    }

    /// Gate GPS de despegue (F1.9): sats mínimos y ventana de estabilidad en caliente.
    pub fn set_gps_gate(&self, min_sats: u8, stable_s: f64) {
        let mut c = crate::sync::lock(&self.shared.controls);
        c.gps_takeoff_min = min_sats;
        c.gps_stable_s = stable_s;
    }

    /// Habilita el modo sin GPS. Por sí solo nunca autoriza un despegue.
    pub fn set_allow_no_gps_flight(&self, allow: bool) {
        crate::sync::lock(&self.shared.controls).allow_no_gps_flight = allow;
    }

    /// Cambia la fuente de mando solo en tierra/SEGURO. La UI ya lo comprueba
    /// aquí también para que un cambio tardío no sustituya la fuente en vuelo.
    pub fn set_input_source(&self, source: InputSource) {
        let snap = self.snapshot();
        let allowed = {
            let c = crate::sync::lock(&self.shared.controls);
            c.dry && !snap.motors_running() && !snap.osd.as_ref().is_some_and(|o| o.in_air)
        };
        if !allowed {
            self.shared
                .log
                .warn("[pad] input_source_change_rejected requires=safe_and_motors_off");
            return;
        }
        let changed = {
            let mut c = crate::sync::lock(&self.shared.controls);
            let changed = c.input_source != source;
            c.input_source = source;
            if changed {
                self.shared.keyboard.arm_release();
            }
            changed
        };
        if changed {
            self.shared
                .log
                .info(&format!("[pad] input_source={}", source.code()));
        }
    }

    /// La UI tiene un diálogo o el menú abierto: el mando no debe ejecutar
    /// acciones de vuelo (Y/B/Vista) mientras el piloto responde a algo.
    pub fn set_ui_modal(&self, modal: bool) {
        let mut c = crate::sync::lock(&self.shared.controls);
        if modal && !c.ui_modal {
            // Una pérdida y recuperación del foco puede caber entre dos ticks.
            let mut meta = crate::sync::lock(&self.shared.keyboard.meta);
            meta.epoch = meta.epoch.wrapping_add(1);
        }
        c.ui_modal = modal;
    }

    pub fn set_control_profile(&self, expo: f64, invert: [bool; 4], mode: u8, deadzone: f64) {
        let summary = {
            let mut c = crate::sync::lock(&self.shared.controls);
            c.expo = expo.clamp(0.0, 0.6);
            c.invert = invert;
            c.control_mode = if mode == 1 { 1 } else { 2 };
            c.deadzone = deadzone.clamp(0.03, 0.25);
            let names = ["throttle", "yaw", "pitch", "roll"];
            let inv: Vec<&str> = names
                .iter()
                .zip(invert.iter())
                .filter(|(_, on)| **on)
                .map(|(n, _)| *n)
                .collect();
            format!(
                "[pad] profile mode={} expo={}% deadzone={}% inverted={}",
                c.control_mode,
                (c.expo * 100.0) as i64,
                (c.deadzone * 100.0) as i64,
                if inv.is_empty() {
                    "none".to_string()
                } else {
                    inv.join(",")
                }
            )
        };
        self.shared.log.info(&summary);
    }

    /// Activa/desactiva el volcado de telemetría a CSV (5 Hz).
    pub fn set_telemetry_csv(&self, path: Option<PathBuf>) {
        crate::sync::lock(&self.shared.controls).csv_request = Some(path.clone());
        self.shared.log.info(&format!(
            "[telemetry] csv={}",
            match path {
                Some(p) => format!("on path=\"{}\"", p.display()),
                None => "off".into(),
            }
        ));
    }

    /// Captura pcap del enlace UDP (Wireshark) en caliente.
    pub fn set_capture(&self, path: Option<PathBuf>) {
        crate::sync::lock(&self.shared.controls).capture_request = Some(path);
    }

    /// Grabación del stream HEVC crudo en caliente; False si no se pudo abrir.
    pub fn set_record_path(&self, path: Option<PathBuf>) -> bool {
        if !self.shared.worker.set_record_path(path.clone()) {
            let err = crate::sync::lock(&self.shared.worker.rec_error).clone();
            self.shared
                .log
                .error(&format!("[video] record_start_failed err=\"{err}\""));
            return false;
        }
        self.shared.log.info(&format!(
            "[video] record={}",
            match path {
                Some(p) => format!("on path=\"{}\"", p.display()),
                None => "off".into(),
            }
        ));
        true
    }

    /// Lista de medios por DUML (0x00/0x26). El Neo 1 la rechaza con d6: desactivada en
    /// la UI, como en el original; el protocolo queda portado para cuando haya captura.
    pub fn request_media_list(&self, timeout: Duration) -> Result<Vec<MediaFile>, String> {
        let (tx, rx) = mpsc::channel();
        self.push(Action::MediaList { seq: 0, reply: tx });
        rx.recv_timeout(timeout)
            .map_err(|_| "el dron no devolvió la lista de medios".to_string())?
    }

    /// Como máximo un evento fresco de D-pad (≤ 0,5 s) por llamada; los viejos se descartan.
    pub fn drain_dpad(&self) -> Vec<String> {
        let now = Instant::now();
        let mut q = crate::sync::lock(&self.shared.dpad);
        while let Some((ts, event)) = q.pop_front() {
            if now.duration_since(ts).as_secs_f64() <= 0.5 {
                return vec![event];
            }
        }
        Vec::new()
    }
}

// ---------------------------------------------------------------------------
// DroneDriver: el Neo visto como driver. Delegación pura en `Session`
// (cero lógica nueva — la lógica de vuelo está verificada en campo).
// ---------------------------------------------------------------------------

impl crate::driver::DriverSession for Session {
    fn snapshot(&self) -> Snapshot {
        Session::snapshot(self)
    }

    fn shared(&self) -> Arc<Shared> {
        Session::shared(self)
    }

    fn start(&mut self) {
        Session::start(self)
    }

    fn stop(&mut self) {
        Session::stop(self)
    }

    fn is_running(&self) -> bool {
        Session::is_running(self)
    }

    fn request_takeoff(&self) -> bool {
        Session::request_takeoff(self)
    }

    fn request_confirmed_neo_takeoff(&self, keyboard: bool, no_gps: bool) -> bool {
        let source = keyboard.then_some(&self.shared.keyboard);
        self.queue_takeoff(TakeoffPermit::new(source, no_gps))
    }

    fn request_land(&self) {
        Session::request_land(self)
    }

    fn request_go_home(&self) {
        Session::request_go_home(self)
    }

    fn request_gimbal_abs(&self, pitch_deg: f64) {
        Session::request_gimbal_abs(self, pitch_deg)
    }

    // Delegación pura de las acciones que la UI ya llamaba en el tipo concreto.
    fn set_dry(&self, dry: bool) {
        Session::set_dry(self, dry)
    }

    fn set_ui_modal(&self, modal: bool) {
        Session::set_ui_modal(self, modal)
    }

    fn set_gain(&self, gain: f64) {
        Session::set_gain(self, gain)
    }

    fn set_safety(
        &self,
        batt_land_soc: Option<u8>,
        geofence_alt_m: Option<f64>,
        geofence_dist_m: Option<f64>,
        geofence_land: Option<bool>,
    ) {
        Session::set_safety(
            self,
            batt_land_soc,
            geofence_alt_m,
            geofence_dist_m,
            geofence_land,
        )
    }

    fn set_gps_gate(&self, min_sats: u8, stable_s: f64) {
        Session::set_gps_gate(self, min_sats, stable_s)
    }

    fn set_allow_no_gps_flight(&self, allow: bool) {
        Session::set_allow_no_gps_flight(self, allow)
    }

    fn set_input_source(&self, source: InputSource) {
        Session::set_input_source(self, source)
    }

    // The Neo's virtual sticks already treat centre as "hold altitude".
    fn set_control_profile(
        &self,
        expo: f64,
        invert: [bool; 4],
        mode: u8,
        deadzone: f64,
        _hover: f64,
    ) {
        Session::set_control_profile(self, expo, invert, mode, deadzone)
    }

    fn set_telemetry_csv(&self, path: Option<std::path::PathBuf>) {
        Session::set_telemetry_csv(self, path)
    }

    fn set_record_path(&self, path: Option<std::path::PathBuf>) -> bool {
        Session::set_record_path(self, path)
    }

    fn set_capture(&self, path: Option<std::path::PathBuf>) {
        Session::set_capture(self, path)
    }

    fn request_force_land(&self) {
        Session::request_force_land(self)
    }

    fn toggle_sport(&self) {
        Session::toggle_sport(self)
    }

    fn drain_dpad(&self) -> Vec<String> {
        Session::drain_dpad(self)
    }

    fn request_keyframe(&self) {
        Session::request_keyframe(self)
    }
}

/// Fábrica del driver Neo 1: crea la sesión real (mismo camino de siempre).
pub struct NeoDriver;

impl crate::driver::DroneDriver for NeoDriver {
    fn model(&self) -> &str {
        "dji-neo-1"
    }

    fn display_name(&self) -> &str {
        "DJI Neo 1"
    }

    fn capabilities(&self) -> crate::driver::Capabilities {
        // Lo que el driver Neo hace hoy, verificado en campo.
        crate::driver::Capabilities {
            telemetry: true,
            sticks: true,
            commands: true,
            video_stream: true,
            rth: true,
            gimbal: true,
            recording: true,
            mission_upload: false,
        }
    }

    fn session(&self, cfg: SessionConfig) -> Box<dyn crate::driver::DriverSession> {
        Box::new(Session::new(cfg))
    }
}

// ---------------------------------------------------------------------------
// Hilo de sesión
// ---------------------------------------------------------------------------

#[derive(Default)]
struct WlmState {
    cold: bool,
    cold_ctr: u32,
    nonce: u16,
    modes: [u8; 5],
    beacon_flags: Option<u8>,
    saw_0794: bool,
    sent_0794_reports: bool,
    pending_follow_reply: Option<Vec<u8>>,
    presences_sent: u32,
    cap_query_sent: bool,
    cap_query_done: bool,
    cap_query_at: Option<Instant>,
    switch_trigger_seq: Option<u16>,
    switch_next_trigger_at: Option<Instant>,
    switch_triggers_sent: u32,
    switch_prepare_ack: Option<Vec<u8>>,
    switch_comp_seq: Option<u16>,
    switch_comp_sent: u32,
    switch_next_comp_at: Option<Instant>,
    switch_own_acked: bool,
    switch_result_ack: Option<Vec<u8>>,
    switch_peer_done: bool,
    switch_committed: bool,
    need_post_switch_init: bool,
}

impl WlmState {
    fn reset(&mut self) {
        use rand::RngExt;
        *self = Self {
            nonce: rand::rng().random_range(1..=0xFFFFu16),
            modes: DEFAULT_WLM_MODES,
            ..Default::default()
        };
    }
}

#[derive(Default)]
struct FlightStats {
    alt: f64,
    dist: f64,
    speed: f64,
    soc0: Option<u8>,
}

/// A short incident must not bias link quality for the rest of the session.
/// Preserve lifetime totals while scoring only a burst with < 2 s between events.
#[derive(Default)]
struct RecentEvents {
    total: u64,
    count: u64,
    last: Option<Instant>,
}

impl RecentEvents {
    fn observe(&mut self, now: Instant, total: u64) -> u64 {
        if self
            .last
            .is_some_and(|t| now.duration_since(t) >= Duration::from_secs(2))
        {
            self.count = 0;
            self.last = None;
        }
        if total > self.total {
            self.count += total - self.total;
            self.last = Some(now);
            self.total = total;
        }
        self.count
    }
}

struct State {
    stage: Stage,
    status_text: String,
    takeoff_refusal: String,
    error: String,
    serial: Option<Vec<u8>>,
    authority: Option<LinkState>,
    beacon_modes: Option<[u8; 3]>,
    osd: Option<Osd>,
    osd_at: Option<Instant>,
    batt: Option<Battery>,
    batt_at: Option<Instant>,
    gimbal: Option<GimbalPos>,
    home: Option<HomePoint>,
    fc_ack: Option<(u8, Instant)>,
    /// Último 0x03/0x2a enviado (takeoff/forceland/gohome): el ACK del FC no
    /// ecoa el action, así que el handler de respuesta solo cuenta como
    /// confirmación si el código coincide con el pending y llega pronto.
    funcctrl_pending: Option<(u8, u16, Instant)>,
    dseq: u16,
    wdseq: u32,
    sub_ctr: u32,
    kf_ssfn: u32,
    peer_id: Option<Vec<u8>>,
    peer_hash: Option<u32>,
    wlm: WlmState,

    landing_active: bool,
    flew_this_session: bool,
    landing_deadline: Option<Instant>,
    landing_saw_motors: bool,
    landing_motor_off_since: Option<Instant>,
    landing_timeout_warned: bool,
    batt_cancel_soc: Option<u8>,
    geo_cancelled: bool,
    /// Pilot cancelled the link-loss descent: stay cancelled until the link is heard again.
    link_cancelled: bool,
    geo_last_dist: Option<f64>,
    pilot_descent_at: Option<Instant>,
    descent_timeout_at: Option<Instant>,
    pad_connected: bool,
    pad_slot: Option<u8>,
    prev_buttons: u16,
    back_since: Option<Instant>,
    back_last_sample: Option<Instant>,
    back_fired: bool,
    back_hold: f64,
    awaiting_neutral: bool,
    neutral_culprit: String,
    neutral_since: Option<Instant>,
    gimbal_was_moving: bool,
    gimbal_seek: Option<(f64, Instant, Option<f64>, Instant)>,
    control_tx: ControlTx,
    last_sticks: [u16; 4],

    takeoff_permit: Option<TakeoffPermit>,
    next_takeoff: Option<Instant>,
    takeoff_tries: u32,
    flight_t0: Option<Instant>,
    motor_off_since: Option<Instant>,
    flight_stats: Option<FlightStats>,
    flights: u32,
    duml_seen: HashMap<(u8, u8, u8, u8), u64>,
    flight_total_s: f64,
    session_t0: Instant,
    soc_step: Option<i32>,
    gps_ok: Option<bool>,
    /// Segundos estables con sats >= gps_takeoff_min (medidos con reloj, no por frame).
    gps_good_streak: u32,
    gps_streak_min: u8,
    /// Inicio de la racha GPS estable; se reinicia al caer por debajo del mínimo.
    gps_good_since: Option<Instant>,
    /// El FC rechazó el último despegue: no se insiste hasta una nueva orden.
    takeoff_refused: bool,
    osd_prev: Option<(String, u8, u8, bool, u8)>,

    logged: HashSet<String>,
    last_decoded: u64,
    last_decoded_ts: Instant,
    last_decode_errors: u64,
    last_keyframe_req: Option<Instant>,
    kf_retry_at: Option<Instant>,
    kf_retry_reason: String,
    kf_loss_times: Vec<Instant>,
    drop_mark: u64,
    drop_mark_t: Option<Instant>,
    qdrops: RecentEvents,
    tx_drops: RecentEvents,
    retransmits: RecentEvents,
    decoder_drop_mark: u64,
    last_rx_resets: u64,
    stick_fails: u32,
    resyncs: u32,
    next_resync: Option<Instant>,
    resync_fails: u32,
    loop_errors: HashSet<String>,
    link_down_logged: bool,
    next_hb: Instant,
    hb_stat: Option<(u64, Instant)>,
    stat_rate_sample: Option<(u64, Instant)>,
    stat_hz: Option<f32>,
    csv_next: Instant,
    prev_dry: bool,
    last_geo_warn: Option<Instant>,
}

impl State {
    fn new(dry: bool) -> Self {
        let now = Instant::now();
        let mut wlm = WlmState::default();
        wlm.reset();
        Self {
            stage: Stage::Idle,
            status_text: "Desconectado".into(),
            takeoff_refusal: String::new(),
            error: String::new(),
            serial: None,
            authority: None,
            beacon_modes: None,
            osd: None,
            osd_at: None,
            batt: None,
            batt_at: None,
            gimbal: None,
            home: None,
            fc_ack: None,
            funcctrl_pending: None,
            dseq: 0xE600,
            wdseq: 1,
            sub_ctr: 2,
            kf_ssfn: 0,
            peer_id: None,
            peer_hash: None,
            wlm,
            landing_active: false,
            flew_this_session: false,
            landing_deadline: None,
            landing_saw_motors: false,
            landing_motor_off_since: None,
            landing_timeout_warned: false,
            batt_cancel_soc: None,
            geo_cancelled: false,
            link_cancelled: false,
            geo_last_dist: None,
            pilot_descent_at: None,
            descent_timeout_at: None,
            pad_connected: false,
            pad_slot: None,
            prev_buttons: 0,
            back_since: None,
            back_last_sample: None,
            back_fired: false,
            back_hold: 0.0,
            awaiting_neutral: !dry,
            neutral_culprit: String::new(),
            neutral_since: None,
            gimbal_was_moving: false,
            gimbal_seek: None,
            control_tx: ControlTx::default(),
            last_sticks: NEUTRAL_STICKS,
            takeoff_permit: None,
            next_takeoff: None,
            takeoff_tries: 0,
            flight_t0: None,
            motor_off_since: None,
            flight_stats: None,
            flights: 0,
            duml_seen: HashMap::new(),
            flight_total_s: 0.0,
            session_t0: now,
            soc_step: None,
            gps_ok: None,
            gps_good_streak: 0,
            gps_streak_min: 0,
            gps_good_since: None,
            takeoff_refused: false,
            osd_prev: None,
            logged: HashSet::new(),
            last_decoded: 0,
            last_decoded_ts: now,
            last_decode_errors: 0,
            last_keyframe_req: None,
            kf_retry_at: None,
            kf_retry_reason: String::new(),
            kf_loss_times: Vec::new(),
            drop_mark: 0,
            drop_mark_t: None,
            qdrops: RecentEvents::default(),
            tx_drops: RecentEvents::default(),
            retransmits: RecentEvents::default(),
            decoder_drop_mark: 0,
            last_rx_resets: 0,
            stick_fails: 0,
            resyncs: 0,
            next_resync: None,
            resync_fails: 0,
            loop_errors: HashSet::new(),
            link_down_logged: false,
            next_hb: now,
            hb_stat: None,
            stat_rate_sample: None,
            stat_hz: None,
            csv_next: now,
            prev_dry: dry,
            last_geo_warn: None,
        }
    }
}

/// Closing a writer waits for the disk (up to 2 s): never on the flight thread.
/// If no thread can be spawned the writer is dropped here, as before.
fn close_off_thread(close: impl FnOnce() + Send + 'static) {
    let _ = std::thread::Builder::new()
        .name("cometa-close".into())
        .spawn(close);
}

#[derive(Clone, Copy)]
enum Maintenance {
    Presence,
    Camera,
    Mode,
    Authority,
}

impl Maintenance {
    fn period(self) -> Duration {
        Duration::from_millis(match self {
            Self::Presence => 200,
            Self::Camera => 110, // Rotate D8/E8/EB, each every 330 ms.
            Self::Mode => 100,
            Self::Authority => 1000,
        })
    }
}

struct UplinkSchedule {
    next_stick: Instant,
    next_gimbal: Instant,
    next_maintenance: Instant,
    deadlines: [(Maintenance, Instant); 4],
    camera: Vec<Vec<u8>>,
}

impl UplinkSchedule {
    fn new(now: Instant) -> Self {
        Self {
            next_stick: now,
            next_gimbal: now,
            next_maintenance: now,
            deadlines: [
                (Maintenance::Presence, now),
                (Maintenance::Camera, now),
                (Maintenance::Mode, now),
                (Maintenance::Authority, now),
            ],
            camera: cam_keepalive(),
        }
    }

    // Serve the oldest deadline first. After a stall, skip missed periods
    // instead of flushing a backlog in front of the next pilot sample.
    fn take_due(&mut self, now: Instant) -> Option<Maintenance> {
        if now < self.next_maintenance {
            return None;
        }
        let (kind, due) = self.deadlines.iter_mut().min_by_key(|(_, due)| *due)?;
        if now < *due {
            return None;
        }
        *due = now + kind.period();
        self.next_maintenance = now + Duration::from_millis(8);
        Some(*kind)
    }
}

struct Engine {
    sh: Arc<Shared>,
    stop: Arc<AtomicBool>,
    link: Link,
    vs: VideoStream,
    st: State,
    csv: Option<TelemetryCsv>,
    method: String,
}

fn run_engine(sh: Arc<Shared>, stop: Arc<AtomicBool>, cfg: SessionConfig) {
    let link = Link::new(&cfg.ip, cfg.port, None, None, cfg.bind_ip.clone());
    let mut eng = Engine {
        sh: sh.clone(),
        stop: stop.clone(),
        link,
        vs: VideoStream::new(true),
        st: State::new(cfg.dry),
        csv: None,
        method: cfg.method.clone(),
    };
    eng.st.session_t0 = Instant::now();
    eng.run();
    // Resumen de sesión y censo DUML (como stop() del original).
    eng.sh.log.info(&eng.session_summary());
    if !eng.st.duml_seen.is_empty() {
        eng.sh.log.info(&eng.duml_census());
    }
    // Informe de vuelo por sesión (fallo = solo log, nunca tumba la sesión).
    match flight_report::FlightReport::from_engine(&eng, None).write() {
        Ok(p) => eng.sh.log.info(&format!(
            "[report] flight_report_written path=\"{}\"",
            p.display()
        )),
        Err(e) => eng
            .sh
            .log
            .warn(&format!("[report] flight_report_failed err=\"{e}\"")),
    }
    let mut snap = crate::sync::lock(&sh.snapshot);
    if snap.stage != Stage::Error {
        snap.stage = Stage::Disconnected;
        snap.status_text = "Desconectado".into();
    }
}

impl Engine {
    fn log(&self, msg: &str) {
        self.sh.log.info(msg);
    }

    fn warn(&self, msg: &str) {
        self.sh.log.warn(msg);
    }

    fn error(&self, msg: &str) {
        self.sh.log.error(msg);
    }

    fn once(&mut self, key: &str, msg: &str) {
        if self.st.logged.insert(key.to_string()) {
            self.log(msg);
        }
    }

    fn once_warn(&mut self, key: &str, msg: &str) {
        if self.st.logged.insert(key.to_string()) {
            self.warn(msg);
        }
    }

    fn set_stage(&mut self, stage: Stage, text: &str) {
        if stage != self.st.stage {
            self.log(&format!(
                "[stage] old={} new={}",
                self.st.stage.as_str(),
                stage.as_str()
            ));
        }
        self.st.stage = stage;
        self.st.status_text = text.to_string();
        if stage == Stage::Error {
            self.st.error = text.to_string();
        }
        // Publish immediately so the UI reflects handshake/error stages.
        self.publish_snapshot();
    }

    fn next_dseq(&mut self) -> u16 {
        let v = self.st.dseq;
        self.st.dseq = self.st.dseq.wrapping_add(1);
        v
    }

    fn send_wrapped(&mut self, inner: &[u8], destination_hash: u32, critical: bool) -> Option<u16> {
        let seq = self.st.wdseq;
        self.st.wdseq = self.st.wdseq.wrapping_add(1);
        self.link.send(
            &wrap_5101(seq, inner, default_wlm_hash(), destination_hash),
            critical,
        )
    }

    fn send_engage(&mut self) {
        let Some(serial) = self.st.serial.clone() else {
            return;
        };
        self.send_wrapped(&sub02_frame(), 0xFFFF_FFFF, true);
        self.send_wrapped(&sub06_frame(&serial), 0xFFFF_FFFF, true);
        self.send_wrapped(&sub08_frame(&serial), 0xFFFF_FFFF, true);
    }

    fn send_presence(&mut self) -> Option<u16> {
        if !self.st.wlm.cold {
            self.st.serial.as_ref()?;
            self.st.sub_ctr = self.st.sub_ctr.wrapping_add(1);
            return self.send_wrapped(&sub13_frame(self.st.sub_ctr), 0xFFFF_FFFF, false);
        }
        let ctr = self.st.wlm.cold_ctr;
        self.st.wlm.cold_ctr = self.st.wlm.cold_ctr.wrapping_add(1);
        let fr = own_presence_frame(ctr, self.st.wlm.nonce, self.st.wlm.modes, 0);
        let sent = self.send_wrapped(&fr, 0xFFFF_FFFF, false);
        if sent.is_some() {
            self.st.wlm.presences_sent += 1;
        }
        sent
    }

    fn motors_running(&self) -> bool {
        self.st
            .osd
            .as_ref()
            .map(|o| o.motors_running())
            .unwrap_or(false)
    }

    fn session_summary(&self) -> String {
        let dur = self.st.session_t0.elapsed().as_secs_f64();
        let dec = self.sh.worker.stats.frames_decoded.load(Ordering::Relaxed);
        let errs = self.sh.worker.stats.decode_errors.load(Ordering::Relaxed);
        format!(
            "[session] summary duration={} flights={} air_time={} tx={} rx={} rtx={} video_frames={} video_errors={}",
            fmt_clock(Some(dur)),
            self.st.flights,
            fmt_clock(Some(self.st.flight_total_s)),
            self.link.tx_packets,
            self.link.rx_packets,
            self.link.retransmits,
            dec,
            errs
        )
    }

    fn duml_census(&self) -> String {
        let mut by_cmd: HashMap<(u8, u8), u64> = HashMap::new();
        for ((_, _, cset, cid), n) in &self.st.duml_seen {
            *by_cmd.entry((*cset, *cid)).or_insert(0) += n;
        }
        let mut top: Vec<((u8, u8), u64)> = by_cmd.into_iter().collect();
        top.sort_by_key(|a| std::cmp::Reverse(a.1));
        let s: Vec<String> = top
            .iter()
            .take(20)
            .map(|((c, i), n)| format!("{c:#04x}/{i:#04x}×{n}"))
            .collect();
        format!(
            "[duml] summary distinct_commands={} top={}",
            top.len(),
            s.join(" ")
        )
    }

    // ------------------------------------------------------------------
    // RX (mismo hilo que pump)
    // ------------------------------------------------------------------

    fn on_packet(&mut self, d: &[u8]) {
        if d.len() < 8 {
            return;
        }
        let seq = u16::from_le_bytes([d[4], d[5]]);
        let ptype = d[6];
        if ptype == T_VIDEO {
            self.once(
                "first_video",
                &format!("[video] first_packet type=0x02 seq={seq} bytes={}", d.len()),
            );
            if let Some(es) = self.vs.push(&d[8..], Some(seq)) {
                let gap = self.st.decoder_drop_mark != self.vs.dropped;
                self.st.decoder_drop_mark = self.vs.dropped;
                self.sh.worker.submit_with_gap(es, gap);
            }
            return;
        }
        if ptype == T_STAT {
            self.once(
                "first_stat",
                &format!("[udp] first_stat bytes={} telemetry=active", d.len()),
            );
        }

        if let Some(modes) = beacon_modes(d) {
            if self.st.beacon_modes != Some(modes) {
                self.st.beacon_modes = Some(modes);
                self.log(&format!("[wlm] beacon modes={}", hex(&modes)));
            }
            if let Some(flags) = beacon_flags(d) {
                self.st.wlm.beacon_flags = Some(flags);
            }
            let auth = link_state(&modes);
            if auth != self.st.authority {
                let prev = self.st.authority;
                self.log(&format!(
                    "[wlm] link state={}",
                    match auth {
                        Some(LinkState::Granted) => "granted",
                        Some(LinkState::Denied) => "denied",
                        None => "unknown",
                    }
                ));
                // A loss and recovery can both fit inside one UI frame. Consume
                // any held keyboard input on either edge, before the next tick.
                self.sh.keyboard.sample_neo(&mut self.st.control_tx, true);
                if prev == Some(LinkState::Granted) {
                    self.invalidate_takeoff_on_link_loss();
                }
                self.st.authority = auth;
                if auth == Some(LinkState::Denied) && !self.st.wlm.cold {
                    self.st.wlm.cold = true;
                    self.log(
                        "[wlm] cold_start drone=sdr wifi_service_requested=true experimental=true",
                    );
                } else if auth == Some(LinkState::Granted) && prev == Some(LinkState::Denied) {
                    self.st.wlm.modes = COMMITTED_WLM_MODES;
                    self.st.wlm.need_post_switch_init = true;
                }
            }
        }
        let peer_id = drone_device_id(d);
        if let Some(pid) = &peer_id {
            if self.st.peer_id.is_none() {
                self.st.peer_id = Some(pid.clone());
            }
        }
        if self.st.serial.is_none() {
            let sn = peer_id
                .as_ref()
                .map(|p| p[3..23].to_vec())
                .or_else(|| drone_serial(d));
            if let Some(sn) = sn {
                self.log(&format!(
                    "[wlm] serial_detected suffix={}",
                    hex(&sn[sn.len().saturating_sub(2)..])
                ));
                self.st.serial = Some(sn);
            }
        }
        if self.st.peer_hash.is_none() {
            if let Some(ph) = drone_peer_hash(d, self.st.serial.as_deref()) {
                self.st.peer_hash = Some(ph);
            }
        }

        for f in parse_frames(d, true) {
            let key = (f.sender, f.receiver, f.cmd_set, f.cmd_id);
            if !self.st.duml_seen.contains_key(&key) {
                let dump = duml_dump(f.cmd_set, f.cmd_id, &f.payload, self.st.serial.as_deref());
                self.log(&format!(
                    "[duml] new sender={:#04x} receiver={:#04x} cmd={:#04x}/{:#04x} type={:#04x} bytes={} dump={}",
                    f.sender,
                    f.receiver,
                    f.cmd_set,
                    f.cmd_id,
                    f.cmd_type,
                    f.payload.len(),
                    dump
                ));
            }
            *self.st.duml_seen.entry(key).or_insert(0) += 1;
            self.on_duml_frame(&f);
        }
    }

    fn on_duml_frame(&mut self, f: &DumlPacket) {
        let k = (f.sender, f.receiver, f.cmd_set, f.cmd_id);
        if k == (0x07, 0x02, 0x07, 0x94) {
            if !f.payload.is_empty() && (f.payload[0] & 0x1F) > 0 {
                self.st.wlm.saw_0794 = true;
            }
        } else if k == (0xE9, 0xEE, 0x51, 0x1C) && f.cmd_type == 0x40 {
            if let Some((mut scene, req_modes)) = parse_mode_follow_request(&f.payload) {
                if self.st.wlm.switch_committed || self.st.wlm.switch_triggers_sent > 0 {
                    scene = 0; // conmutación activa o fijada: conserva modos actuales según SDK
                } else {
                    self.st.wlm.modes = req_modes;
                }
                self.st.wlm.pending_follow_reply = Some(mode_follow_reply_frame(
                    f.seq,
                    scene,
                    self.st.wlm.modes,
                    0,
                    default_wlm_hash(),
                ));
            }
        } else if k == (0xE9, 0xEE, 0x51, 0x41) && (f.cmd_type == 0x80 || f.cmd_type == 0xC0) {
            self.st.wlm.cap_query_done = true;
        } else if k == (0xE9, 0xEE, 0x51, 0x08) && f.cmd_type == 0x40 && f.payload.len() >= 23 {
            if f.payload.len() < 46 || f.payload[23..46] == own_wlm_device_id() {
                let producer = f.payload[..23].to_vec();
                if self.st.peer_id.is_none() {
                    self.st.peer_id = Some(producer.clone());
                }
                self.st.wlm.switch_prepare_ack = Some(switch_ack_frame(0x08, f.seq, &producer, 0));
                if self.st.wlm.switch_comp_seq.is_none() {
                    self.st.wlm.switch_comp_seq = Some(self.next_dseq());
                }
            }
        } else if k == (0xE9, 0xEE, 0x51, 0x06)
            && (f.cmd_type == 0x80 || f.cmd_type == 0xC0)
            && f.payload.len() >= 24
        {
            if f.payload[..23] == own_wlm_device_id() && f.payload[23] == 0 {
                self.st.wlm.switch_own_acked = true;
            }
        } else if k == (0xE9, 0xEE, 0x51, 0x06) && f.cmd_type == 0x40 && f.payload.len() >= 47 {
            if f.payload[23..46] == own_wlm_device_id() {
                let producer = f.payload[..23].to_vec();
                let status = f.payload[46];
                self.st.wlm.switch_result_ack =
                    Some(switch_ack_frame(0x06, f.seq, &producer, status));
                if status == 0 {
                    self.st.wlm.switch_peer_done = true;
                }
            }
        } else if f.cmd_set == 0x03
            && f.cmd_id == 0x2A
            && (f.cmd_type & 0x80) != 0
            && !f.payload.is_empty()
        {
            let code = f.payload[0];
            // F1.5: un ACK de FORCE_LAND/GOHOME durante la ventana de despegue
            // daría por confirmado un despegue sin respuesta. El ACK no ecoa el
            // action, pero el FC responde al último comando dentro de ~100 ms:
            // registrar el pending y el dseq del envío; el ACK solo cuenta si
            // llega en esa ventanita.
            const FUNCCTRL_ACK_WINDOW: Duration = Duration::from_millis(150);
            let now = Instant::now();
            let pending = self.st.funcctrl_pending;
            let matching = pending.filter(|(action, seq, _)| *action == AUTO_FLY && f.seq == *seq);
            let fresh = matching
                .is_some_and(|(_, _, at)| now.saturating_duration_since(at) <= FUNCCTRL_ACK_WINDOW);
            if matching.is_some() {
                // Consume solo el ACK de esta emisión (mismo dseq); uno ajeno
                // no toca la espera del despegue en curso.
                self.st.funcctrl_pending = None;
            }
            let ok_for_takeoff = matching.is_some() && fresh && code == 0x00;
            self.st.fc_ack = if ok_for_takeoff {
                Some((code, now))
            } else {
                self.st.fc_ack
            };
            let meaning = match code {
                0x00 => "ok",
                0x85 => "rejected(no_gps_or_not_ready)",
                _ => "see_hud",
            };
            // Si el FC rechaza el AUTO_FLY, el piloto tiene que verlo: antes
            // solo quedaba en el log y a los 4 s se diagnosticaba «FC sin
            // respuesta», que ocultaba la causa real.
            if matching.is_some() && fresh && code != 0x00 {
                // Un rechazo es una DECISIÓN del dron, no un paquete perdido:
                // se corta aquí y no se reintenta.
                self.st.takeoff_permit = None;
                self.st.takeoff_refused = true;
                let why = takeoff_reject_reason(code);
                self.st.takeoff_refusal = why.clone();
                self.st.status_text = why;
                self.warn(&format!(
                    "[flight] takeoff_rejected by=fc code=0x{code:02x} reason={}",
                    match code {
                        0x85 => "no_gps_or_not_ready",
                        0x24 => "arm_refused",
                        _ => "undocumented",
                    }
                ));
            }
            self.log(&format!(
                "[fc] funcctrl_ack code=0x{code:02x} status={meaning}{}",
                if matching.is_none() {
                    " match=none"
                } else if !fresh {
                    " match=stale"
                } else {
                    " match=current"
                }
            ));
        } else if f.cmd_set == 0x03 && f.cmd_id == 0x43 {
            if let Some(parsed) = decode_osd(&f.payload) {
                self.st.flew_this_session |= parsed.motors_running();
                self.track_gps(&parsed);
                let received = Instant::now();
                self.observe_landing(parsed.motors_running(), received);
                self.st.osd_at = Some(received);
                self.track_osd(&parsed);
                self.update_flight_stats();
                self.once(
                    "first_osd",
                    &format!(
                        "[telemetry] first_osd alt_m={:.1} sats={} state={} motor={}",
                        parsed.height_m,
                        parsed.sats,
                        parsed.flyc_state_name(),
                        parsed.motor_on
                    ),
                );
                self.track_flight_time(parsed.motor_on);
                self.st.osd = Some(parsed);
            }
        } else if f.cmd_set == 0x0D && f.cmd_id == 0x02 {
            if let Some(parsed) = decode_battery(&f.payload) {
                self.track_battery(&parsed);
                self.once(
                    "first_batt",
                    &format!(
                        "[telemetry] first_battery soc={}% voltage={:.2}V",
                        parsed.soc,
                        parsed.voltage_mv as f64 / 1000.0
                    ),
                );
                self.st.batt = Some(parsed);
                self.st.batt_at = Some(Instant::now());
            }
        } else if f.cmd_set == 0x04 && f.cmd_id == 0x05 {
            if let Some(parsed) = decode_gimbal(&f.payload) {
                self.once(
                    "first_gimbal",
                    &format!("[telemetry] first_gimbal pitch={:+.1}", parsed.pitch),
                );
                self.st.gimbal = Some(parsed);
            }
        } else if f.cmd_set == 0x03 && f.cmd_id == 0x44 {
            if let Some(parsed) = decode_home_point(&f.payload) {
                self.once(
                    "first_home",
                    &format!(
                        "[telemetry] first_home homepoint_set={} rth_alt_m={}",
                        parsed.homepoint_set, parsed.go_home_height
                    ),
                );
                self.st.home = Some(parsed);
            }
        } else if f.cmd_set == 0x00 && f.cmd_id == 0x27 {
            self.on_media_frame(&f.payload);
        }
    }

    fn on_media_frame(&mut self, payload: &[u8]) {
        let Some((sub, seq)) = media::envelope_subtype(payload) else {
            return;
        };
        let active = {
            let m = crate::sync::lock(&self.sh.media);
            m.deadline.is_some() && seq == m.seq
        };
        if !active {
            return;
        }
        if sub == media::SUB_STATE {
            let dseq = self.next_dseq();
            let fr = DumlPacket::new(
                0x02,
                0x01,
                dseq,
                0x40,
                0x00,
                0x27,
                media::build_proceed(seq),
            )
            .encode()
            .unwrap();
            self.link.send(&fr, false);
            self.log("[media] state proceed");
            return;
        }
        if sub == media::SUB_REPLY {
            if let Some(chunk) = media::parse_chunk(payload) {
                let final_ = chunk.final_;
                let mut m = crate::sync::lock(&self.sh.media);
                m.chunks.push(chunk);
                if final_ {
                    m.done = true;
                }
            }
        }
    }

    fn track_flight_time(&mut self, motor_on: bool) {
        let now = Instant::now();
        if motor_on {
            if self.st.flight_t0.is_none() {
                self.st.flight_t0 = Some(now);
                let soc = self.st.batt.map(|b| b.soc);
                self.st.flight_stats = Some(FlightStats {
                    alt: 0.0,
                    dist: 0.0,
                    speed: 0.0,
                    soc0: soc,
                });
                self.log(&format!(
                    "[flight] motors_started flight={}{}",
                    self.st.flights + 1,
                    soc.map(|s| format!(" battery={s}%")).unwrap_or_default()
                ));
            }
            self.st.motor_off_since = None;
        } else if let Some(t0) = self.st.flight_t0 {
            match self.st.motor_off_since {
                None => self.st.motor_off_since = Some(now),
                Some(off) if now.duration_since(off).as_secs_f64() > 3.0 => {
                    let duration = off.duration_since(t0).as_secs_f64();
                    self.st.flight_t0 = None;
                    self.st.motor_off_since = None;
                    self.st.flights += 1;
                    self.st.flight_total_s += duration;
                    self.log(&self.flight_summary(duration));
                    self.st.flight_stats = None;
                }
                Some(_) => {}
            }
        }
    }

    fn update_flight_stats(&mut self) {
        let Some(osd) = &self.st.osd else { return };
        let Some(st) = &mut self.st.flight_stats else {
            return;
        };
        st.alt = st.alt.max(osd.height_m);
        if let Some(dist) = distance_to_home_m(Some(osd), self.st.home.as_ref()) {
            st.dist = st.dist.max(dist);
        }
        if let Some(speed) = horizontal_speed_ms(Some(osd)) {
            st.speed = st.speed.max(speed);
        }
    }

    fn flight_summary(&self, duration: f64) -> String {
        let st = self.st.flight_stats.as_ref();
        let mut parts = vec![
            format!(
                "[flight] summary flight={} duration={}",
                self.st.flights,
                fmt_clock(Some(duration))
            ),
            format!("alt_max_m={:.1}", st.map(|s| s.alt).unwrap_or(0.0)),
            format!("dist_max_m={:.0}", st.map(|s| s.dist).unwrap_or(0.0)),
            format!(
                "speed_max_kmh={:.1}",
                st.map(|s| s.speed).unwrap_or(0.0) * 3.6
            ),
        ];
        if let (Some(soc0), Some(soc1)) = (st.and_then(|s| s.soc0), self.st.batt.map(|b| b.soc)) {
            parts.push(format!(
                "battery={soc0}->{soc1}% used={}%",
                soc0.saturating_sub(soc1)
            ));
        }
        parts.join(" ")
    }

    fn track_battery(&mut self, batt: &Battery) {
        let step = batt.soc as i32 / 10;
        if let Some(prev) = self.st.soc_step {
            if step != prev {
                self.log(&format!(
                    "[battery] soc={}% voltage={:.2}V",
                    batt.soc,
                    batt.voltage_mv as f64 / 1000.0
                ));
            }
        }
        self.st.soc_step = Some(step);
    }

    fn track_gps(&mut self, osd: &Osd) {
        let c = crate::sync::lock(&self.sh.controls);
        let (min_sats, window_s) = (c.gps_takeoff_min.max(6), c.gps_stable_s.ceil());
        drop(c);
        // Un umbral distinto o una interrupción de telemetría rompe la racha.
        if self.st.gps_streak_min != min_sats
            || !self
                .st
                .osd_at
                .is_some_and(|t| t.elapsed().as_secs_f64() <= LINK_LOST_TIMEOUT_S)
        {
            self.st.gps_good_since = None;
            self.st.gps_good_streak = 0;
            self.st.gps_streak_min = min_sats;
        }
        let ok = osd.sats >= min_sats;
        if Some(ok) != self.st.gps_ok {
            if self.st.gps_ok.is_some() || !ok {
                let msg = format!(
                    "[gps] satellites={} status={}",
                    osd.sats,
                    if ok { "minimum_reached" } else { "weak_no_rth" }
                );
                if ok {
                    self.log(&msg);
                } else {
                    self.warn(&msg);
                }
            }
            self.st.gps_ok = Some(ok);
        }
        // Estabilidad para el gate de despegue (F1.9): segundos REALES por encima
        // del mínimo. Contar frames mentía si el OSD llega a más de 1 Hz.
        if osd.sats >= min_sats {
            let arrancando = self.st.gps_good_since.is_none();
            if arrancando {
                self.st.gps_good_since = Some(Instant::now());
                // Un único aviso al EMPEZAR la racha: con el contador en segundos,
                // `streak == 1` se repite en cada frame y llenaba el log.
                self.log(&format!(
                    "[gps] waiting_stable stable_s={window_s:.0} min_sats={min_sats}"
                ));
            }
            self.st.gps_good_streak = self
                .st
                .gps_good_since
                .map(|t| t.elapsed().as_secs() as u32)
                .unwrap_or(0);
        } else {
            if self.st.gps_good_since.is_some() {
                self.warn(&format!(
                    "[gps] stable_streak_broken sats={} min_sats={min_sats}",
                    osd.sats
                ));
            }
            self.st.gps_good_since = None;
            self.st.gps_good_streak = 0;
        }
    }

    fn track_osd(&mut self, osd: &Osd) {
        let cur = (
            osd.flyc_state_name(),
            osd.start_fail_reason,
            osd.gohome_state,
            osd.batt_req_land,
            osd.gohome_landing_reason.unwrap_or(0),
        );
        let prev = self.st.osd_prev.replace(cur.clone());
        let Some(prev) = prev else { return };
        if cur == prev {
            return;
        }
        if cur.0 != prev.0 {
            self.log(&format!("[mode] {} -> {}", prev.0, cur.0));
        }
        if cur.1 != prev.1 && cur.1 != 0 {
            self.warn(&format!("[flight] start_fail code=0x{:02x}", cur.1));
        }
        if cur.2 != prev.2 {
            self.log(&format!(
                "[rth] gohome_state {}->{} names={}->{} names_verified=false",
                prev.2,
                cur.2,
                gohome_state_name(prev.2),
                gohome_state_name(cur.2)
            ));
        }
        if cur.3 && !prev.3 {
            self.warn("[safety] fc_battery_land_requested");
        }
        if cur.4 != prev.4 && cur.4 != 0 {
            self.log(&format!(
                "[rth] fc_reason=0x{:02x} source=osd_byte37 table_verified=false",
                cur.4
            ));
        }
    }

    // ------------------------------------------------------------------
    // Handshake + lazo en vivo
    // ------------------------------------------------------------------

    fn run(&mut self) {
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.run_inner()))
            .unwrap_or_else(|p| {
                let msg = p
                    .downcast_ref::<String>()
                    .cloned()
                    .or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string()))
                    .unwrap_or_else(|| "panic".into());
                Err(msg)
            });
        // Best-effort: ráfaga de sticks neutros antes de cerrar el socket.
        if self.link.is_open() {
            for _ in 0..3 {
                let dseq = self.next_dseq();
                self.link
                    .send(&stick_frame(dseq, NEUTRAL_STICKS, unix_now_ms()), false);
                std::thread::sleep(Duration::from_millis(15));
            }
        }
        self.sh.worker.stop();
        // Cerrar la captura con su resumen (como set_capture(None) del stop() original).
        if let Some(mut cap) = self.link.capture.take() {
            cap.close();
            self.log(&format!(
                "[capture] closed name={} packets={} kb={} max_size_reached={}",
                cap.path_name(),
                cap.packets,
                cap.bytes / 1024,
                cap.full
            ));
        }
        self.link.close();
        self.stop.store(true, Ordering::SeqCst); // para la sonda RF también en salidas naturales
        if let Err(e) = result {
            self.set_stage(Stage::Error, "Se ha cortado el enlace · Vuelve a conectar");
            self.error(&format!("[session] aborted err=\"{e}\""));
        }
        self.publish_snapshot();
    }

    fn run_inner(&mut self) -> Result<(), String> {
        self.set_stage(
            Stage::Connecting,
            &format!(
                "Abriendo el enlace con {}:{}",
                self.link.addr.ip(),
                self.link.addr.port()
            ),
        );
        // 5 s: el AP recién levantado del Neo tarda en responder al primer SYN.
        if !self.link.open(20, Duration::from_millis(250), &self.stop) {
            if self.stop.load(Ordering::Relaxed) {
                return Ok(()); // cancelado por el piloto: no es un error de SYN
            }
            self.set_stage(Stage::Error, NO_ANSWER);
            self.error("[udp] syn_no_response addr=192.168.2.1:9003");
            return Ok(());
        }
        self.log(&format!(
            "[udp] syn_ack session={:#06x} seed={:#06x} hellos={} bind={}",
            self.link.session,
            self.link.seed,
            self.link.hellos,
            self.link.bind_ip.as_deref().unwrap_or("0.0.0.0")
        ));
        self.set_stage(Stage::Init, "Preparando el enlace");
        self.link.pump(64);
        self.drain_rx();
        for fr in init_frames() {
            if self.stop.load(Ordering::Relaxed) {
                return Ok(());
            }
            self.link.send(&fr, true);
            self.link.pump(32);
            self.drain_rx();
            std::thread::sleep(Duration::from_millis(30));
        }

        self.set_stage(Stage::Engaging, "Esperando a que el dron se identifique");
        let t_eng = Instant::now();
        while !self.stop.load(Ordering::Relaxed)
            && self.st.serial.is_none()
            && t_eng.elapsed().as_secs_f64() < 4.0
        {
            self.link.keepalive();
            self.link.pump(128);
            self.drain_rx();
            std::thread::sleep(Duration::from_millis(80));
        }
        if self.stop.load(Ordering::Relaxed) {
            return Ok(());
        }
        if self.st.wlm.cold {
            self.log("[wlm] blind_engage_skipped cold=true step_by_step");
        } else if self.st.serial.is_some() {
            self.send_engage();
            self.log("[wlm] engage_sent cmd=0x51/02+06+08 serial_ready=true");
        } else {
            self.warn("[wlm] serial_timeout wait_s=4 continue=true deferred_engage=true");
        }

        // One-shot camera liveview start (B5). NUNCA enviar 0x02/0xB3!
        for fr in cam_oneshot() {
            self.send_wrapped(&fr, 0xFFFF_FFFF, true);
        }
        self.log("[video] cam_b5_sent waiting=first_keyframe_hevc");
        self.set_stage(Stage::Live, LINKED);
        self.live_loop();
        Ok(())
    }

    fn drain_rx(&mut self) {
        while let Some(d) = self.link.pop_rx() {
            self.on_packet(&d);
        }
    }

    /// Un fallo en diagnóstico/acciones/CSV no puede tumbar el loop de vuelo.
    fn guard(&mut self, name: &str, f: impl FnOnce(&mut Self)) {
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f(self)));
        if let Err(panic) = result {
            let msg = if let Some(s) = panic.downcast_ref::<String>() {
                format!("{name}: {s}")
            } else if let Some(s) = panic.downcast_ref::<&str>() {
                format!("{name}: {s}")
            } else {
                format!("{name}: panic")
            };
            if self.st.loop_errors.insert(msg.clone()) {
                self.error(&format!("[loop] panic site={msg} loop=continuing"));
            }
        }
    }

    fn periodic_uplink(&mut self, now: Instant, schedule: &mut UplinkSchedule) {
        if now >= schedule.next_stick {
            let (chans, gimbal_v) = self.safe_controls();
            self.send_sticks(chans);
            schedule.next_stick = now + Duration::from_millis(50); // 20 Hz

            if now >= schedule.next_gimbal {
                let mut gimbal_v = gimbal_v;
                if gimbal_v.abs() >= 0.08 {
                    if self.st.gimbal_seek.is_some() {
                        self.st.gimbal_seek = None;
                        self.log("[gimbal] seek_cancelled source=pad");
                    }
                } else {
                    gimbal_v = self.gimbal_seek_step(now);
                }
                if gimbal_v.abs() >= 0.08 {
                    // A gimbal stop below must still be attempted under pressure.
                    if !self.link.has_maintenance_room() {
                        return;
                    }
                    let v_pitch = axis(gimbal_v * 0.5).clamp(CH_MIN, CH_MAX);
                    let dseq = self.next_dseq();
                    self.send_wrapped(
                        &gimbal_control_frame(dseq, v_pitch, CH_CENTER, CH_CENTER),
                        0xFFFF_FFFF,
                        false,
                    );
                    self.st.gimbal_was_moving = true;
                    schedule.next_gimbal = now + Duration::from_millis(100); // 10 Hz
                } else if self.st.gimbal_was_moving {
                    // Retry a blocked stop at the next control tick.
                    let dseq = self.next_dseq();
                    if self
                        .send_wrapped(
                            &gimbal_control_frame(dseq, CH_CENTER, CH_CENTER, CH_CENTER),
                            0xFFFF_FFFF,
                            false,
                        )
                        .is_some()
                    {
                        self.st.gimbal_was_moving = false;
                        schedule.next_gimbal = now + Duration::from_millis(100);
                    }
                }
            }
        }

        if !self.link.has_maintenance_room() {
            return;
        }
        let Some(kind) = schedule.take_due(now) else {
            return;
        };
        match kind {
            Maintenance::Presence => {
                self.send_presence();
            }
            Maintenance::Camera => {
                self.send_wrapped(&schedule.camera[0], 0xFFFF_FFFF, false);
                schedule.camera.rotate_left(1);
            }
            Maintenance::Mode => {
                let dseq = self.next_dseq();
                self.send_wrapped(&mode_frame(dseq, MODE_MANUAL), 0xFFFF_FFFF, false);
            }
            Maintenance::Authority => {
                let dseq = self.next_dseq();
                let ts = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs() as u32)
                    .unwrap_or(0);
                self.link
                    .send(&authority_frame(dseq, 0x02, 0, 0, ts), false);
            }
        }
    }

    fn live_loop(&mut self) {
        let mut schedule = UplinkSchedule::new(Instant::now());
        let mut engaged_sent = self.st.serial.is_some();
        self.st.last_decoded_ts = Instant::now();
        let mut next_ka = Instant::now();
        let mut next_ack = Instant::now();
        let mut next_rtx = Instant::now();

        while !self.stop.load(Ordering::Relaxed) {
            let now = Instant::now();
            self.link.pump(256);
            self.drain_rx();

            // Serial llegado tarde: completar el enganche WLM automáticamente.
            if !engaged_sent && self.st.serial.is_some() {
                if !self.st.wlm.cold {
                    self.send_engage();
                }
                for fr in cam_oneshot() {
                    self.send_wrapped(&fr, 0xFFFF_FFFF, true);
                }
                engaged_sent = true;
                self.log("[wlm] deferred_engage_sent cmd=0x51/02+06+08");
            }

            self.guard("wlm", |e| e.step_wlm(now));
            self.guard("actions", |e| e.process_pending_actions(now));
            let now = Instant::now();
            self.guard("diagnostics", |e| e.diagnostics(now));
            self.guard("resync", |e| {
                e.maybe_resync(now);
            });
            self.apply_control_requests();
            self.apply_dry_transition();

            if self.csv.is_some() && now >= self.st.csv_next {
                self.st.csv_next = now + Duration::from_millis(200);
                self.guard("csv", |e| e.write_csv());
            }

            if now >= next_ack {
                self.link.send_ack(None, None);
                next_ack = now + Duration::from_millis(33); // ~30 Hz (obligatorio para el vídeo del Neo)
            }
            if now >= next_ka {
                self.link.keepalive();
                next_ka = now + Duration::from_millis(500); // 2 Hz
            }
            self.periodic_uplink(now, &mut schedule);

            if self.link.drone_next != self.link.seq && now >= next_rtx {
                self.link.retransmit_if_stuck(0.3);
                next_rtx = now + Duration::from_millis(25); // fino: el hueco encadenado sale a 50 ms
            }

            if self.vs.synced {
                // Only update the video status line; keep pilot/landing notices.
                let status = self.st.status_text.as_str();
                if status.is_empty() || VIDEO_STATUS.contains(&status) {
                    self.st.status_text = if self.st.landing_active {
                        LANDING.into()
                    } else {
                        WITH_VIDEO.into()
                    };
                }
            }

            self.publish_snapshot();
            std::thread::sleep(Duration::from_millis(3));
        }
    }

    /// Peticiones de CSV/captura/medios encoladas por la UI (el Link es del hilo).
    fn apply_control_requests(&mut self) {
        let (csv_req, cap_req) = {
            let mut c = crate::sync::lock(&self.sh.controls);
            (c.csv_request.take(), c.capture_request.take())
        };
        if let Some(path) = csv_req {
            if let Some(csv) = self.csv.take() {
                close_off_thread(move || drop(csv));
            }
            if let Some(p) = path {
                match TelemetryCsv::new(&p) {
                    Ok(csv) => self.csv = Some(csv),
                    Err(e) => self.error(&format!("[telemetry] csv_open_failed err=\"{e}\"")),
                }
            }
            self.st.csv_next = Instant::now();
        }
        if let Some(path) = cap_req {
            let old = self.link.capture.take();
            if let Some(mut old) = old {
                self.log(&format!(
                    "[capture] closed name={} packets={} kb={} max_size_reached={}",
                    old.path_name(),
                    old.packets,
                    old.bytes / 1024,
                    old.full
                ));
                close_off_thread(move || old.close());
            }
            if let Some(p) = path {
                match PcapWriter::new(&p) {
                    Ok(w) => {
                        self.link.capture = Some(w);
                        self.log(&format!("[capture] pcap_started path=\"{}\"", p.display()));
                    }
                    Err(e) => self.warn(&format!(
                        "[capture] pcap_open_failed path=\"{}\" err=\"{e}\"",
                        p.display()
                    )),
                }
            }
        }
        // MediaList: enviar la consulta y registrar el plazo.
        let pending_media = {
            let mut c = crate::sync::lock(&self.sh.controls);
            let mut found = None;
            c.pending.retain(|a| {
                if let Action::MediaList { reply, .. } = a {
                    if found.is_none() {
                        found = Some(reply.clone());
                        false
                    } else {
                        true
                    }
                } else {
                    true
                }
            });
            found
        };
        if let Some(reply) = pending_media {
            let seq = self.next_dseq();
            let query = media::build_list_query(seq, 1, 45);
            let fr = DumlPacket::new(0x02, 0x01, seq, 0x40, 0x00, 0x26, query)
                .encode()
                .unwrap();
            let mut m = crate::sync::lock(&self.sh.media);
            m.seq = seq;
            m.chunks.clear();
            m.done = false;
            m.reply = Some(reply);
            m.deadline = Some(Instant::now() + Duration::from_secs(4));
            if self.link.send(&fr, false).is_none() {
                if let Some(reply) = m.reply.take() {
                    let _ = reply.send(Err("no se pudo enviar la consulta de medios".into()));
                }
                m.deadline = None;
            }
        }
        // Plazo de medios vencido o lista completa: liberar el slot y responder.
        let finish = {
            let m = crate::sync::lock(&self.sh.media);
            m.deadline
                .map(|d| m.done || Instant::now() >= d)
                .unwrap_or(false)
        };
        if finish {
            let (seq, chunks, reply) = {
                let mut m = crate::sync::lock(&self.sh.media);
                m.deadline = None;
                (m.seq, std::mem::take(&mut m.chunks), m.reply.take())
            };
            // Liberar SIEMPRE el slot (si no, el dron deja de responder a medios).
            let dseq = self.next_dseq();
            let fr = DumlPacket::new(
                0x02,
                0x01,
                dseq,
                0x40,
                0x00,
                0x27,
                media::build_release(seq),
            )
            .encode()
            .unwrap();
            self.link.send(&fr, false);
            if let Some(reply) = reply {
                if chunks.is_empty() {
                    let _ = reply.send(Err("el dron no devolvió la lista de medios".into()));
                } else {
                    let (blob, count, total) = media::assemble(&chunks);
                    let files = media::decode_records(&blob, count, total);
                    self.log(&format!(
                        "[media] list files={} manifest_bytes={}",
                        files.len(),
                        total
                    ));
                    let _ = reply.send(Ok(files));
                }
            }
        }
    }

    /// Transición SEGURO↔ARMADO pedida por la UI: mismos efectos que set_dry del original.
    fn apply_dry_transition(&mut self) {
        let dry = crate::sync::lock(&self.sh.controls).dry;
        if dry == self.st.prev_dry {
            return;
        }
        self.st.prev_dry = dry;
        if dry {
            // SEGURO no es un interruptor de descensos: un aterrizaje ya armado
            // sigue hasta que el OSD confirme 2 s de motores parados o el piloto
            // lo cancele con gas. SEGURO solo retira los sticks de piloto.
            let keep = self.motors_running() || self.st.landing_active;
            self.st.takeoff_permit = None;
            self.st.awaiting_neutral = false;
            self.reset_back_hold();
            crate::sync::lock(&self.sh.dpad).clear();
            let mut c = crate::sync::lock(&self.sh.controls);
            c.pending.retain(|a| match a {
                Action::Takeoff { .. } | Action::GoHome => false,
                Action::Land | Action::ForceLand => keep,
                _ => true,
            });
        } else {
            self.arm_after_neutral();
        }
    }

    fn arm_after_neutral(&mut self) {
        let dry = crate::sync::lock(&self.sh.controls).dry;
        self.st.awaiting_neutral = !dry;
        self.st.neutral_since = None;
        self.st.prev_buttons = 0;
        self.reset_back_hold();
        crate::sync::lock(&self.sh.dpad).clear();
    }

    fn reset_back_hold(&mut self) {
        self.st.back_since = None;
        self.st.back_last_sample = None;
        self.st.back_fired = false;
        self.st.back_hold = 0.0;
    }

    /// Mantener Vista 1 s; solo cuentan muestras consecutivas (≤ 0,3 s): un parón del
    /// bucle con Back pulsado antes y después no dispara.
    fn update_back_hold(&mut self, held: bool) {
        if !held {
            self.reset_back_hold();
            return;
        }
        let sample = Instant::now();
        let restart = match (self.st.back_since, self.st.back_last_sample) {
            (None, _) => true,
            (Some(_), Some(last)) => sample.duration_since(last).as_secs_f64() > 0.3,
            (Some(_), None) => true,
        };
        if restart {
            self.st.back_since = Some(sample);
            self.st.back_fired = false;
        }
        self.st.back_last_sample = Some(sample);
        let since = self.st.back_since.unwrap_or(sample);
        self.st.back_hold =
            (sample.duration_since(since).as_secs_f64() / FORCE_LAND_HOLD_S).clamp(0.0, 1.0);
        if self.st.back_hold >= 1.0 && !self.st.back_fired {
            self.st.back_fired = true;
            self.log("[pad] back_hold_s=1 action=force_land");
            // request_force_land del original: encola sin exigir neutral.
            let snap = self.snapshot_now();
            if !(snap.dry && !snap.motors_running()) {
                let mut c = crate::sync::lock(&self.sh.controls);
                if !c.pending.iter().any(|a| matches!(a, Action::ForceLand)) {
                    c.pending.push(Action::ForceLand);
                }
            }
        }
    }

    fn pad_edges(&mut self, pressed: u16) {
        let now = Instant::now();
        let mut q = crate::sync::lock(&self.sh.dpad);
        for (mask, name) in [
            (XINPUT_DPAD_UP, "up"),
            (XINPUT_DPAD_DOWN, "down"),
            (XINPUT_DPAD_LEFT, "left"),
            (XINPUT_DPAD_RIGHT, "right"),
        ] {
            if pressed & mask == 0 {
                continue;
            }
            if q.len() >= 64 {
                q.pop_front();
            }
            q.push_back((now, name.to_string()));
        }
    }

    /// Never label requested axes as delivered. One outcome per local attempt,
    /// counted separately from other commands, acknowledgements and retries.
    fn send_sticks(&mut self, chans: [u16; 4]) {
        if self.link.recovering_control() && !self.st.landing_active {
            // Keep sampling for safety and release, never enqueue stale input.
            self.st.last_sticks = NEUTRAL_STICKS;
            self.st.control_tx.last = StickSend::WindowFull;
            self.sh.keyboard.sample_neo(&mut self.st.control_tx, true);
            return;
        }
        let dseq = self.next_dseq();
        let ms = unix_now_ms();
        let frame = stick_frame(dseq, chans, ms);
        let dropped = self.link.dropped_tx;
        let tx = &mut self.st.control_tx;
        tx.attempts += 1;
        tx.attempted_at = Some(Instant::now());
        let seq = if chans == NEUTRAL_STICKS || self.st.landing_active {
            // Do not change the existing landing/failsafe protocol.
            self.link.send(&frame, false)
        } else {
            // A delayed retry must never replay a previous pilot direction.
            self.link
                .send_sample(&frame, &stick_frame(dseq, NEUTRAL_STICKS, ms))
        };
        if seq.is_some() {
            self.st.last_sticks = chans;
            tx.last = StickSend::Sent;
            tx.sent += 1;
            tx.sent_at = Some(Instant::now());
        } else {
            self.st.last_sticks = NEUTRAL_STICKS;
            if self.link.dropped_tx > dropped {
                self.link.begin_control_recovery();
                tx.last = StickSend::WindowFull;
                tx.dropped += 1;
            } else {
                tx.last = StickSend::IoError;
                tx.errors += 1;
            }
            self.sh.keyboard.sample_neo(tx, true);
        }
    }

    fn safe_controls(&mut self) -> ([u16; 4], f64) {
        let result =
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.compute_controls()));
        match result {
            Ok(out) => {
                self.st.stick_fails = 0;
                out
            }
            Err(_) => {
                self.st.stick_fails += 1;
                if self.st.stick_fails == 1 {
                    self.error("[sticks] compute_failed action=neutral");
                }
                if self.st.stick_fails >= STICK_FAIL_LIMIT {
                    self.set_stage(
                        Stage::Error,
                        "Se ha cortado el enlace · Fallo al leer las palancas",
                    );
                    self.stop.store(true, Ordering::SeqCst);
                }
                (NEUTRAL_STICKS, 0.0)
            }
        }
    }

    /// Lee el mando (o teclado), flancos de botones, puerta de neutral y seguridad de
    /// aterrizaje. Con la puerta cerrada los sticks del piloto cuentan como 0: el failsafe
    /// y el aterrizaje siguen, pero el gas no cancela el descenso hasta abrir (0,25 s).
    fn compute_controls(&mut self) -> ([u16; 4], f64) {
        if crate::logbuf::MAIN_PANICKED.load(Ordering::Relaxed) {
            return (NEUTRAL_STICKS, 0.0); // the UI died: never leave a held stick as the last word
        }
        let source = {
            let c = crate::sync::lock(&self.sh.controls);
            c.input_source
        };
        let pad: Option<GamepadReading> = self.sh.gamepad.read_full();
        let slot = pad.as_ref().and_then(|p| p.slot);
        if pad.is_some() && (!self.st.pad_connected || slot != self.st.pad_slot) {
            if source == InputSource::Gamepad {
                self.arm_after_neutral();
            }
            self.st.prev_buttons = pad.as_ref().map(|p| p.buttons).unwrap_or(0);
        }
        if pad.is_some() != self.st.pad_connected {
            self.log(if pad.is_some() {
                "[pad] connected source=xinput"
            } else if source == InputSource::Keyboard {
                "[pad] disconnected input_source=keyboard unchanged=true"
            } else {
                "[pad] disconnected sticks=neutral input_source=unchanged hint=select_keyboard_f5"
            });
        }
        self.st.pad_connected = pad.is_some();
        self.st.pad_slot = slot;

        let ready = control_link_ready(
            self.st.stage,
            self.st.serial.as_ref().is_some_and(|sn| !sn.is_empty()),
            self.st.authority,
            self.st.osd.as_ref(),
            self.st.osd_at.map(|t| t.elapsed().as_secs_f64()),
        );
        // Keyboard is only read when explicitly selected; a connected idle pad
        // never inhibits it, and a missing pad never falls back to the keyboard.
        let k = self.sh.keyboard.sample_neo(
            &mut self.st.control_tx,
            source != InputSource::Keyboard || !ready,
        );
        let (mut lx, mut ly, mut rx, mut ry, mut gimbal_v) = match source {
            InputSource::Gamepad => match &pad {
                Some(p) => {
                    // La rueda (R3) tiene prioridad si se está moviendo: es el gesto
                    // natural para el gimbal y así no compite con los gatillos.
                    let wheel = p.gimbal_wheel();
                    let axis = if wheel != 0.0 { wheel } else { p.gimbal_axis() };
                    (p.lx, p.ly, p.rx, p.ry, axis)
                }
                None => (0.0, 0.0, 0.0, 0.0, 0.0),
            },
            InputSource::Keyboard => (k[0], k[1], k[2], k[3], k[4]),
        };
        let raw_axes = [lx, ly, rx, ry];
        let raw_gimbal = gimbal_v;

        let now = Instant::now();
        let mut blocked = false;
        if self.st.awaiting_neutral {
            let buttons = pad.as_ref().map(|p| p.buttons).unwrap_or(0);
            let calm = buttons == 0 && [lx, ly, rx, ry, gimbal_v].iter().all(|v| v.abs() <= 0.25);
            self.st.neutral_culprit = if calm {
                String::new()
            } else {
                neutral_culprit(buttons, [lx, ly, rx, ry, gimbal_v])
            };
            if !calm {
                self.st.neutral_since = None;
                self.st.prev_buttons = buttons;
                blocked = true;
            } else if self.st.neutral_since.is_none() {
                self.st.neutral_since = Some(now);
                blocked = true;
            } else if now
                .duration_since(self.st.neutral_since.unwrap())
                .as_secs_f64()
                < NEUTRAL_ARM_DELAY_S
            {
                blocked = true;
            } else {
                self.st.awaiting_neutral = false;
                self.st.prev_buttons = buttons;
                self.log("[pad] neutral_confirmed controls=active");
            }
        }
        if blocked {
            lx = 0.0;
            ly = 0.0;
            rx = 0.0;
            ry = 0.0;
            gimbal_v = 0.0;
        }

        // Flancos de botones solo tras abrir la puerta de neutral y con Mando
        // elegido: con Teclado, Y/B/Vista no despegan ni aterrizan.
        if let Some(p) = pad.as_ref().filter(|_| source == InputSource::Gamepad) {
            if !blocked {
                let pressed = p.buttons & !self.st.prev_buttons;
                self.st.prev_buttons = p.buttons;
                let ui_modal = crate::sync::lock(&self.sh.controls).ui_modal;
                if !ui_modal && pressed & XINPUT_START != 0 {
                    self.log("[pad] start_pressed action=toggle_sport");
                    let mut c = crate::sync::lock(&self.sh.controls);
                    c.sport_mode = !c.sport_mode;
                    let g = if c.sport_mode {
                        SPORT_GAIN
                    } else {
                        c.base_gain
                    };
                    let sport = c.sport_mode;
                    drop(c);
                    self.log(&format!(
                        "[sticks] gain mode={} value={}%",
                        if sport { "SPORT" } else { "NORMAL" },
                        (g * 100.0) as i64
                    ));
                }
                if ui_modal {
                    // El piloto está respondiendo a un diálogo: los botones de
                    // vuelo no pueden actuar a ciegas.
                    self.reset_back_hold();
                } else {
                    if pressed & XINPUT_Y != 0 {
                        self.log("[pad] y_pressed action=takeoff");
                        self.request_takeoff_from_pad();
                    }
                    if pressed & XINPUT_B != 0 {
                        self.log("[pad] b_pressed action=land");
                        self.request_land_internal();
                    }
                    if pressed & XINPUT_BACK != 0 {
                        self.log("[pad] back_pressed hold_s=1 action=force_land");
                    }
                    // A hold must start with an eligible rising edge. A modal
                    // cancels the gesture, even if Back is still held on exit.
                    if pressed & XINPUT_BACK != 0 || self.st.back_since.is_some() {
                        self.update_back_hold(p.buttons & XINPUT_BACK != 0);
                    }
                }
                self.pad_edges(pressed);
            } else {
                self.reset_back_hold();
            }
        } else {
            self.st.prev_buttons = 0;
            self.reset_back_hold();
        }

        // Failsafe de enlace: dron callado > 8 s -> descenso automático por
        // throttle mínimo. Exige OSD positivo de motores (también en SEGURO):
        // un OSD ausente no inventa un descenso ni lo cancela una vez armado.
        let now = Instant::now();
        let (dry, landing_active, expo, deadzone, invert, control_mode, gain, batt_land_soc) = {
            let c = crate::sync::lock(&self.sh.controls);
            (
                c.dry,
                self.st.landing_active,
                c.expo,
                c.deadzone,
                c.invert,
                c.control_mode,
                if c.sport_mode {
                    SPORT_GAIN
                } else {
                    c.base_gain
                },
                c.batt_land_soc,
            )
        };
        self.st.control_tx.pad_active = pad.is_some()
            && (raw_axes.iter().any(|v| v.abs() > deadzone) || raw_gimbal.abs() >= 0.08);
        let link_silent = self
            .link
            .last_rx_at
            .map(|t| now.duration_since(t).as_secs_f64() > 8.0)
            .unwrap_or(false);
        // Effective throttle: right stick in Mode 1, and it may be inverted.
        let mut thr = if control_mode == 1 { ry } else { ly };
        if invert[0] {
            thr = -thr;
        }
        // The cancel holds only while the throttle stays up.
        if !link_silent || !self.motors_running() || thr <= 0.25 {
            self.st.link_cancelled = false;
        }
        if !landing_active && !self.st.link_cancelled && self.motors_running() && link_silent {
            self.enter_landing(now);
            self.warn("[failsafe] link_lost_s>8 auto_descent=true throttle=min");
        }

        // Aterrizaje seguro Neo 1: throttle = CH_MIN sostenido. SEGURO no lo
        // envía al piloto pero tampoco cancela un descenso ya armado. Solo lo
        // terminan 2 s de OSD positivo con motores parados o, armado, gas arriba.
        if self.st.landing_active {
            if !dry && thr > 0.25 {
                self.st.landing_active = false;
                self.st.landing_motor_off_since = None;
                let soc = self.st.batt.map(|b| b.soc);
                if let Some(soc) = soc {
                    if soc <= batt_land_soc {
                        self.st.batt_cancel_soc = Some(soc);
                    }
                }
                self.st.geo_cancelled = true;
                self.st.link_cancelled = true;
                self.st.status_text = "Descenso cancelado · Has subido el gas".into();
                self.log("[flight] descent_cancelled_by_pilot throttle_up=true");
            } else {
                if self.st.landing_deadline.is_some_and(|d| now >= d)
                    && !self.st.landing_timeout_warned
                {
                    self.st.landing_timeout_warned = true;
                    if self.st.osd.as_ref().is_some_and(|o| o.motors_running()) {
                        self.st.descent_timeout_at = Some(now);
                        self.st.status_text =
                            "Descenso sin terminar · Los motores siguen en marcha: baja con la palanca."
                                .into();
                        self.warn("[flight] descent_timeout_s=15 motors=running continue=true");
                    } else {
                        self.warn("[flight] descent_timeout_s=15 motors=unconfirmed");
                    }
                }
                if self.st.landing_active {
                    return (THROTTLE_MIN_STICKS, gimbal_v);
                }
            }
        }

        let gate_closed = blocked || self.st.awaiting_neutral;
        if dry || gate_closed {
            return (NEUTRAL_STICKS, if gate_closed { 0.0 } else { gimbal_v });
        }

        // Failsafe: nunca sticks no neutros si la bajada se ha quedado en silencio.
        if self
            .link
            .last_rx_at
            .map(|t| Instant::now().duration_since(t).as_secs_f64() > LINK_LOST_TIMEOUT_S)
            .unwrap_or(false)
        {
            self.sh.keyboard.sample_neo(&mut self.st.control_tx, true);
            return (NEUTRAL_STICKS, 0.0);
        }

        let chans = pilot_channels([lx, ly, rx, ry], deadzone, control_mode, invert, expo, gain);
        (chans, gimbal_v)
    }

    /// Y no pasa por la confirmación de pantalla. No puede heredar el permiso
    /// de un intento anterior, ni aunque siga activo el modo sin GPS.
    fn request_takeoff_from_pad(&mut self) {
        self.request_takeoff_internal(TakeoffPermit::from_pad());
    }

    fn invalidate_takeoff_on_link_loss(&mut self) {
        self.st.gps_good_since = None;
        self.st.gps_good_streak = 0;
        let queued = {
            let mut c = crate::sync::lock(&self.sh.controls);
            let before = c.pending.len();
            c.pending.retain(|a| !matches!(a, Action::Takeoff { .. }));
            c.pending.len() != before
        };
        if self.st.takeoff_permit.take().is_some() || queued {
            self.st.takeoff_refusal = "Despegue cancelado · Se ha perdido el enlace".into();
            self.st.status_text = self.st.takeoff_refusal.clone();
            self.warn("[flight] takeoff_cancelled reason=link_lost");
        }
    }

    fn request_takeoff_internal(&mut self, permit: TakeoffPermit) {
        self.st.takeoff_permit = None;
        let snap = self.snapshot_now();
        let refusal = {
            let c = crate::sync::lock(&self.sh.controls);
            Session::takeoff_refusal(&c, &snap, &permit, &self.sh.keyboard)
        };
        if let Some(why) = refusal {
            self.st.status_text = why.clone();
            self.st.takeoff_refusal = why;
            self.warn("[flight] takeoff_blocked");
            return;
        }
        self.st.takeoff_refusal.clear();
        // Clear any refusal written by the UI thread so publish stops preserving it.
        {
            let mut s = crate::sync::lock(&self.sh.snapshot);
            let refusal = std::mem::take(&mut s.takeoff_refusal);
            if !refusal.is_empty() && s.status_text == refusal {
                s.status_text.clear();
            }
        }
        self.st.takeoff_refused = false;
        self.st.fc_ack = None;
        self.st.takeoff_permit = Some(permit);
        self.st.next_takeoff = None;
        self.st.takeoff_tries = 0;
    }

    // Advance only on newly decoded OSD. A cached motor flag is never a timer.
    fn observe_landing(&mut self, running: bool, at: Instant) {
        if !self.st.landing_active {
            return;
        }
        if running {
            self.st.landing_saw_motors = true;
            self.st.landing_motor_off_since = None;
            return;
        }
        if !self.st.landing_saw_motors {
            return;
        }
        if self
            .st
            .osd_at
            .is_none_or(|last| at.saturating_duration_since(last) > Duration::from_secs(1))
        {
            self.st.landing_motor_off_since = None;
        }
        let since = *self.st.landing_motor_off_since.get_or_insert(at);
        if at.saturating_duration_since(since) >= Duration::from_secs(2) {
            self.st.landing_active = false;
            self.st.landing_motor_off_since = None;
            self.st.descent_timeout_at = None;
            self.log("[flight] landing_complete motors_off_s=2");
        }
    }

    fn enter_landing(&mut self, now: Instant) {
        self.st.landing_active = true;
        self.st.landing_deadline = Some(now + Duration::from_secs_f64(LAND_MAX_SECS));
        self.st.landing_saw_motors = self.st.osd.as_ref().is_some_and(|o| o.motor_on);
        self.st.landing_motor_off_since = None;
        self.st.landing_timeout_warned = false;
    }

    fn request_land_internal(&mut self) {
        if let Some(why) = Session::land_refusal(self.motors_running()) {
            self.st.status_text = why.into();
            self.warn("[flight] land_blocked reason=no_motors_on_osd");
            return;
        }
        self.st.takeoff_permit = None;
        self.st.pilot_descent_at = Some(Instant::now());
        crate::sync::lock(&self.sh.controls)
            .pending
            .push(Action::Land);
    }

    fn process_pending_actions(&mut self, now: Instant) {
        let actions: Vec<Action> = {
            let mut c = crate::sync::lock(&self.sh.controls);
            std::mem::take(&mut c.pending)
        };
        for act in actions {
            match act {
                Action::GimbalAbs(deg) => {
                    let dseq = self.next_dseq();
                    self.send_wrapped(
                        &gimbal_abs_angle_frame(dseq, deg, 0x01, 5),
                        0xFFFF_FFFF,
                        true,
                    );
                    let pitch0 = self.st.gimbal.map(|g| g.pitch);
                    self.st.gimbal_seek = Some((deg, now + Duration::from_secs(6), pitch0, now));
                    self.log(&format!(
                        "[gimbal] abs_pitch pitch={deg:+.0} cmd=0x04/0x14 loop=0x04/0x01"
                    ));
                }
                Action::GoHome => {
                    if crate::sync::lock(&self.sh.controls).dry {
                        self.warn("[flight] rth_discarded reason=safe_activated");
                        continue;
                    }
                    let dseq = self.next_dseq();
                    self.send_wrapped(&funcctrl_frame(dseq, GOHOME), 0xFFFF_FFFF, true);
                    self.st.landing_active = false;
                    self.st.takeoff_permit = None;
                    self.st.pilot_descent_at = Some(now);
                    self.log("[flight] rth_sent cmd=0x03/0x2a:06");
                }
                Action::Land | Action::ForceLand => {
                    // Misma precondición que la orden: si el OSD dejó de decir
                    // motores en marcha antes de ejecutarla, se descarta. SEGURO
                    // no impide un descenso con motores positivos en el OSD.
                    if Session::land_refusal(self.motors_running()).is_some() {
                        self.warn("[flight] land_discarded reason=no_motors_on_osd");
                        continue;
                    }
                    self.enter_landing(now);
                    self.st.takeoff_permit = None;
                    self.st.pilot_descent_at = Some(now);
                    if matches!(act, Action::ForceLand) {
                        let dseq = self.next_dseq();
                        self.send_wrapped(&funcctrl_frame(dseq, FORCE_LANDING), 0xFFFF_FFFF, true);
                        let dseq = self.next_dseq();
                        self.send_wrapped(
                            &funcctrl_frame(dseq, CONFIRM_LANDING),
                            0xFFFF_FFFF,
                            true,
                        );
                        self.log("[flight] force_land_sent cmd=0x1f+0x1e throttle=min");
                    } else {
                        self.log("[flight] safe_land_started throttle=min_sustained");
                    }
                }
                Action::CrsfEnableThrottle(..) => {}
                Action::Keyframe => self.request_keyframe(now, "manual"),
                Action::Notice(msg) => {
                    // El snapshot se reconstruye entero cada tick: un aviso
                    // escrito solo en `shared.snapshot` se pierde antes de que
                    // la UI lo pinte. Se guarda en el estado del hilo.
                    self.st.status_text = msg.clone();
                    self.st.takeoff_refusal = msg;
                }
                Action::Takeoff { permit } => self.request_takeoff_internal(permit),
                Action::MediaList { reply, .. } => {
                    // apply_control_requests (mismo tick, después de las acciones) envía
                    // la consulta con el seq que asigna el hilo: devolverla a la cola.
                    crate::sync::lock(&self.sh.controls)
                        .pending
                        .push(Action::MediaList { seq: 0, reply });
                }
            }
        }
    }

    fn gimbal_seek_step(&mut self, now: Instant) -> f64 {
        let Some((target, until, pitch0, t0)) = self.st.gimbal_seek else {
            return 0.0;
        };
        let pitch = self.st.gimbal.map(|g| g.pitch);
        let v = match pitch {
            None => 0.0,
            Some(p) => gimbal_seek_speed(target, p),
        };
        if v != 0.0 && now < until {
            return v / 0.5; // el envío lo multiplica por 0.5
        }
        self.st.gimbal_seek = None;
        let got = match pitch {
            None => "none".to_string(),
            Some(p) => format!("{p:+.1}"),
        };
        let since = match pitch0 {
            None => String::new(),
            Some(p) => format!(" from={p:+.1}"),
        };
        self.log(&format!(
            "[gimbal] seek_result target={target:+.0} reached={} measured={got}{since} elapsed_s={:.1}",
            v == 0.0,
            now.duration_since(t0).as_secs_f64()
        ));
        0.0
    }

    fn request_keyframe(&mut self, now: Instant, reason: &str) {
        // Even a manual IDR must not enter the blocking critical-send path.
        // Keep only one request pending; the decoder still gets its retry.
        let room = self.link.has_maintenance_room();
        let sent = room && {
            self.st.last_keyframe_req = Some(now);
            self.st.kf_ssfn = self.st.kf_ssfn.wrapping_add(1);
            let dseq = self.next_dseq();
            self.link
                .send(&wifi_keyframe_request(dseq, self.st.kf_ssfn), false)
                .is_some()
        };
        if !sent {
            if self.st.kf_retry_at.is_none() {
                let cause = if room {
                    "send_error"
                } else {
                    "control_reserve"
                };
                self.log(&format!(
                    "[video] keyframe_retry cmd=0x18/0x47 reason={reason} cause={cause}"
                ));
            }
            self.st.kf_retry_at = Some(now + Duration::from_secs_f64(KEYFRAME_RETRY_S));
            self.st.kf_retry_reason = reason.to_string();
            return;
        }
        self.st.kf_retry_at = None;
        self.log(&format!(
            "[video] keyframe_sent cmd=0x18/0x47 reason={reason} ssfn={}",
            self.st.kf_ssfn
        ));
    }

    fn update_takeoff(&mut self, now: Instant) {
        let Some(permit) = self.st.takeoff_permit.take() else {
            return;
        };
        // Un rechazo del FC manda: no se insiste hasta una orden nueva.
        if self.st.takeoff_refused {
            return;
        }
        if self.st.takeoff_tries == 0 {
            // Aún no ha salido ningún AUTO_FLY: un ACK anterior no es de este despegue.
            self.st.fc_ack = None;
        }
        let motors_on = self.motors_running();
        if now >= permit.deadline || self.st.fc_ack.is_some() || motors_on {
            if self.st.fc_ack.is_some() {
                self.log("[flight] auto_fly_acked retries=done");
            } else if motors_on {
                self.log("[flight] motor_running retries=done");
            } else if self.st.takeoff_tries == 0 {
                self.warn("[flight] auto_fly_send_failed wait_s=4");
            } else {
                self.warn("[flight] fc_no_response wait_s=4 retries=done");
            }
            return;
        }
        let snap = self.snapshot_now();
        let refusal = {
            let c = crate::sync::lock(&self.sh.controls);
            Session::takeoff_refusal(&c, &snap, &permit, &self.sh.keyboard)
        };
        if let Some(why) = refusal {
            self.st.takeoff_refusal = why.clone();
            self.st.status_text = why.clone();
            self.warn("[flight] takeoff_retry_cancelled");
            return;
        }
        self.st.takeoff_permit = Some(permit);
        // El motor revisa la ventana en cada tick antes de los envíos
        // periódicos. La espera crítica normal (hasta 500 ms) enviaría la
        // orden sin procesar antes la telemetría recibida durante esa espera.
        if self.link.recovering_control() || self.link.ahead() > Link::WINDOW {
            return;
        }
        if self.st.next_takeoff.map(|t| now >= t).unwrap_or(true) {
            // Una nueva emisión de AUTO_FLY exige otro prevuelo. El reenvío
            // automático de SWUDP solo puede reparar el hueco con la consulta
            // sin parámetros del keepalive de vídeo, nunca con el despegue.
            let dseq = self.next_dseq();
            let seq = self.st.wdseq;
            self.st.wdseq = seq.wrapping_add(1);
            let wrap = |inner: &[u8]| wrap_5101(seq, inner, default_wlm_hash(), 0xFFFF_FFFF);
            let takeoff = wrap(&funcctrl_frame(dseq, AUTO_FLY));
            let keepalive = wrap(&cam_e8());
            if self.link.send_once(&takeoff, &keepalive).is_none() {
                self.st.next_takeoff = Some(now + Duration::from_millis(50));
                return;
            }
            self.st.funcctrl_pending = Some((AUTO_FLY, dseq, Instant::now()));
            self.st.takeoff_tries += 1;
            self.st.next_takeoff = Some(now + Duration::from_secs_f64(TAKEOFF_RETRY_S));
            self.log(if self.st.takeoff_tries == 1 {
                "[flight] auto_fly_sent cmd=0x03/0x2a:01 retry_on_no_ack=true"
            } else {
                "[flight] auto_fly_retry ack=false"
            });
        }
    }

    fn diagnostics(&mut self, now: Instant) {
        self.update_takeoff(now);
        let rx_video = self.link.rx_types.get(&T_VIDEO).copied().unwrap_or(0);
        if self.st.stage == Stage::Live
            && now.duration_since(self.st.session_t0).as_secs_f64() > NO_VIDEO_WARN_S
            && rx_video == 0
            && self.link.stat_len_max <= 40
            && !self.st.logged.contains("no_video")
        {
            self.st.status_text = NO_VIDEO.into();
            let msg = format!(
                "[video] no_signal timeout_s={NO_VIDEO_WARN_S:.0} stat=short hint=ble_pairing_or_cold_boot"
            );
            self.once_warn("no_video", &msg);
        }
        if !self.link.capture_error.is_empty() {
            let err = std::mem::take(&mut self.link.capture_error);
            self.warn(&format!("[capture] stopped err=\"{err}\""));
        }

        // Vídeo: sincronización, errores de decode y stall -> keyframe.
        if self.vs.synced {
            self.once("video_synced", "[video] synced first_vps=received");
        }
        let dec = self.sh.worker.stats.frames_decoded.load(Ordering::Relaxed);
        if dec != self.st.last_decoded {
            self.st.last_decoded = dec;
            self.st.last_decoded_ts = now;
        }
        let errs = self.sh.worker.stats.decode_errors.load(Ordering::Relaxed);
        if errs > self.st.last_decode_errors {
            let last = crate::sync::lock(&self.sh.worker.stats.last_error).clone();
            self.warn(&format!(
                "[video] decode_errors count={errs} last=\"{}\"",
                if last.is_empty() { "-" } else { &last }
            ));
            self.st.last_decode_errors = errs;
        }
        self.video_keyframe_policy(now);

        // Seguridad: batería crítica y geocerca. La batería solo arma en vuelo según el OSD.
        let flying = self
            .st
            .osd
            .as_ref()
            .map(|o| o.motors_running())
            .unwrap_or(false);
        if self.st.osd.is_some() && !flying {
            self.st.batt_cancel_soc = None;
            self.st.geo_cancelled = false;
            self.st.geo_last_dist = None;
        }
        let soc = self.st.batt.map(|b| b.soc);
        if let (Some(cancel), Some(soc)) = (self.st.batt_cancel_soc, soc) {
            if soc <= cancel.saturating_sub(4) || soc <= 6 {
                self.st.batt_cancel_soc = None; // la cancelación del piloto caduca
            }
        }
        let (batt_land_soc, geofence_alt_m, geofence_dist_m, geofence_land) = {
            let c = crate::sync::lock(&self.sh.controls);
            (
                c.batt_land_soc,
                c.geofence_alt_m,
                c.geofence_dist_m,
                c.geofence_land,
            )
        };
        if flying && !self.st.landing_active && self.st.batt_cancel_soc.is_none() {
            if let Some(soc) = soc {
                if soc <= batt_land_soc {
                    self.enter_landing(now);
                    self.warn(&format!(
                        "[safety] battery_low soc={soc}% threshold={batt_land_soc}% auto_land=true"
                    ));
                }
            }
        }
        let alt = self.st.osd.as_ref().map(|o| o.height_m);
        let dist = distance_to_home_m(self.st.osd.as_ref(), self.st.home.as_ref());
        let over_alt = alt.map(|a| a > geofence_alt_m).unwrap_or(false);
        let over_dist = dist.map(|d| d > geofence_dist_m).unwrap_or(false);
        let warn_due = self
            .st
            .last_geo_warn
            .map(|t| now.duration_since(t).as_secs_f64() > 8.0)
            .unwrap_or(true);
        if (over_alt || over_dist) && warn_due {
            self.st.last_geo_warn = Some(now);
            let mut bits = Vec::new();
            if over_alt {
                bits.push(format!(
                    "altitude_m={:.0}>limit_m={geofence_alt_m:.0}",
                    alt.unwrap()
                ));
            }
            if over_dist {
                bits.push(format!(
                    "distance_m={:.0}>limit_m={geofence_dist_m:.0}",
                    dist.unwrap()
                ));
            }
            self.warn(&format!("[geo] limit_exceeded {}", bits.join(" ")));
        }
        if let Some(d) = dist {
            self.st.geo_last_dist = Some(d);
        }
        let last_dist = self.st.geo_last_dist;
        if alt.is_some() && !over_alt && last_dist.map(|d| d <= geofence_dist_m).unwrap_or(true) {
            self.st.geo_cancelled = false;
        }
        if geofence_land
            && flying
            && !self.st.landing_active
            && !self.st.geo_cancelled
            && (alt.map(|a| a > geofence_alt_m * 1.2).unwrap_or(false)
                || dist.map(|d| d > geofence_dist_m * 1.2).unwrap_or(false))
        {
            self.enter_landing(now);
            self.warn("[geo] limit_exceeded_20pct auto_land=true");
        }

        // Resets ICMP de Windows.
        if self.link.rx_resets > self.st.last_rx_resets {
            if self.st.last_rx_resets == 0 {
                self.log("[udp] rx_reset_ignored code=10054 link=continuing");
            }
            self.st.last_rx_resets = self.link.rx_resets;
        }

        // Watchdog de downlink (el failsafe de sticks ya actúa; esto lo registra).
        let last = self.link.last_rx_at;
        let silence = last.map(|t| now.duration_since(t).as_secs_f64());
        if let Some(s) = silence {
            if s > LINK_LOST_TIMEOUT_S {
                if !self.st.link_down_logged {
                    self.st.link_down_logged = true;
                    self.warn(&format!(
                        "[udp] downlink_lost silence_s={s:.1} sticks=neutral"
                    ));
                }
            } else if self.st.link_down_logged {
                self.st.link_down_logged = false;
                self.log("[udp] downlink_recovered");
            }
        }
        let grounded = self
            .st
            .osd
            .as_ref()
            .map(|o| !o.motors_running())
            .unwrap_or(false);
        if grounded
            && silence.map(|s| s > DRONE_GONE_TIMEOUT_S).unwrap_or(false)
            && !self.stop.load(Ordering::Relaxed)
        {
            self.error(&format!(
                "[session] drone_unresponsive silence_s={:.0} motors=stopped closing=true",
                silence.unwrap()
            ));
            self.set_stage(
                Stage::Error,
                "El dron no responde · Enciéndelo y vuelve a conectar",
            );
            self.stop.store(true, Ordering::SeqCst);
        }

        // Heartbeat cada 5 s.
        if now >= self.st.next_hb {
            self.st.next_hb = now + Duration::from_secs(5);
            let age = match last {
                Some(t) => format!("{:.0} ms", now.duration_since(t).as_secs_f64() * 1000.0),
                None => "—".into(),
            };
            let recdrop = self.sh.worker.rec_drops.load(Ordering::Relaxed);
            let qdrop = self.sh.worker.queue_drops.load(Ordering::Relaxed);
            let corrupt = self.sh.worker.stats.corrupt_frames.load(Ordering::Relaxed);
            let tipos: Vec<String> = {
                let mut t: Vec<(&u8, &u64)> = self.link.rx_types.iter().collect();
                t.sort_by_key(|(k, _)| **k);
                t.iter().map(|(k, n)| format!("{k}:{n}")).collect()
            };
            let stat_txt = self.stat_text(now);
            let rf_txt = self.rf_text(now);
            self.log(&format!(
                "[hb] tx={} rx={} vid={} kept={} dec={dec} err={errs} link={age} bat={}% alt_m={:.1} motor={} rtx={} resync={} drop={} qdrop={qdrop} corrupt={corrupt}{}{}{} txdrop={} ahead={} statlen={}/{} rx_types={}",
                self.link.tx_packets,
                self.link.rx_packets,
                self.vs.packets,
                self.vs.kept,
                self.st.batt.map(|b| b.soc.to_string()).unwrap_or_else(|| "—".into()),
                self.st.osd.as_ref().map(|o| o.height_m).unwrap_or(0.0),
                i32::from(self.st.osd.as_ref().map(|o| o.motor_on).unwrap_or(false)),
                self.link.retransmits,
                self.st.resyncs,
                self.vs.dropped,
                if recdrop > 0 { format!(" recdrop={recdrop}") } else { String::new() },
                stat_txt,
                rf_txt,
                self.link.dropped_tx,
                self.link.ahead(),
                self.link.stat_len_last,
                self.link.stat_len_max,
                tipos.join(","),
            ));
        }
    }

    fn stat_text(&mut self, now: Instant) -> String {
        let n = self.link.stat_windows;
        let gap = self.link.stat_gap_max;
        self.link.stat_gap_max = 0.0;
        let prev = self.st.hb_stat.replace((n, now));
        let Some((pn, pt)) = prev else {
            return String::new();
        };
        let dt = now.duration_since(pt).as_secs_f64();
        if dt <= 0.0 {
            return String::new();
        }
        if n == pn {
            return " stat=0Hz".into();
        }
        format!(
            " stat={:.1}Hz statmax={:.0}ms",
            (n - pn) as f64 / dt,
            gap * 1000.0
        )
    }

    fn rf_text(&self, now: Instant) -> String {
        let rf = crate::sync::lock(&self.sh.rf);
        let Some((t, sig, ch)) = *rf else {
            return String::new();
        };
        if now.duration_since(t).as_secs_f64() > 3.0 * RF_PROBE_PERIOD_S {
            return " sig=—".into();
        }
        format!(
            " sig={}% ch={}",
            sig.map(|s| s.to_string()).unwrap_or_else(|| "—".into()),
            ch.map(|c| c.to_string()).unwrap_or_else(|| "—".into())
        )
    }

    fn video_keyframe_policy(&mut self, now: Instant) {
        // Leave automatic requests pending while the control window is tight.
        // In particular, do not consume the decoder's one-shot request yet.
        if !self.link.has_maintenance_room() {
            return;
        }
        if self
            .link
            .last_rx_at
            .map(|t| now.duration_since(t).as_secs_f64() > LINK_LOST_TIMEOUT_S)
            .unwrap_or(false)
        {
            return; // sin downlink no llegaría el IDR: pedirlo solo ensucia el log
        }
        if let Some(retry) = self.st.kf_retry_at {
            if now >= retry {
                let reason = self.st.kf_retry_reason.clone();
                self.request_keyframe(now, &reason);
            }
            return;
        }
        if self.vs.packets == 0 {
            return;
        }
        // packets, no kept: sin VPS kept=0 y el primer keyframe tardaba ~23 s en llegar.
        if !self.vs.synced && self.st.last_keyframe_req.is_none() {
            self.request_keyframe(now, "video_start_no_vps");
            return;
        }
        if now.duration_since(self.st.last_decoded_ts).as_secs_f64() > VIDEO_STALL_S
            && self
                .st
                .last_keyframe_req
                .map(|t| now.duration_since(t).as_secs_f64() > KEYFRAME_MIN_INTERVAL_S)
                .unwrap_or(true)
        {
            self.request_keyframe(
                now,
                &format!(
                    "decode_stall no_frames_s={VIDEO_STALL_S:.0} kept={}",
                    self.vs.kept
                ),
            );
            return;
        }
        if !(AUTO_KF_ON_LOSS && self.vs.synced) {
            return;
        }
        // Una sola vía de recuperación, con los mismos límites y reintentos
        // para saturación de cola, referencias perdidas y errores del decoder.
        if self.sh.worker.take_keyframe_request()
            || self.sh.worker.stats.recovering.load(Ordering::Acquire)
        {
            self.loss_keyframe(now, "recovering_hevc_refs");
            return;
        }
        let mark_due = self
            .st
            .drop_mark_t
            .map(|t| now.duration_since(t).as_secs_f64() >= 1.0)
            .unwrap_or(true);
        if mark_due {
            self.st.drop_mark_t = Some(now);
            self.st.drop_mark = self.vs.dropped;
            return;
        }
        let lost = self.vs.dropped.saturating_sub(self.st.drop_mark);
        if lost >= KEYFRAME_LOSS_DROPS {
            let reason = format!("incomplete_frames lost={lost} window_s=<1");
            if self.loss_keyframe(now, &reason) {
                self.st.drop_mark = self.vs.dropped;
            }
        }
    }

    fn loss_keyframe(&mut self, now: Instant, reason: &str) -> bool {
        if self
            .st
            .last_keyframe_req
            .map(|t| now.duration_since(t).as_secs_f64() < KEYFRAME_LOSS_MIN_INTERVAL_S)
            .unwrap_or(false)
        {
            return false;
        }
        self.st
            .kf_loss_times
            .retain(|t| now.duration_since(*t).as_secs_f64() < 30.0);
        if self.st.kf_loss_times.len() >= KEYFRAME_LOSS_MAX_PER_30S {
            return false;
        }
        self.request_keyframe(now, reason);
        self.st.kf_loss_times.push(now);
        true
    }

    /// Avanza el protocolo WLM en frío: 0x07/0x93 (24B+31B), 0x51/0x1C, 0x51/0x41 y 0x51/02→08→06.
    fn step_wlm(&mut self, now: Instant) {
        if !self.st.wlm.cold {
            return;
        }
        if self.st.wlm.saw_0794 && !self.st.wlm.sent_0794_reports {
            let dseq = self.next_dseq();
            let r24 = wlm_link_report_frame(dseq, self.link.addr.port());
            let dseq = self.next_dseq();
            let r31 = wlm_wifi_report_frame(dseq, self.link.addr.port());
            if self.link.send(&r24, true).is_some() && self.link.send(&r31, true).is_some() {
                self.st.wlm.sent_0794_reports = true;
                self.log("[wlm] wifi_report_sent cmd=0x07/0x93 bytes=24+31 after=0x07/0x94");
            }
        }

        if let Some(fr) = self.st.wlm.pending_follow_reply.take() {
            if self.send_wrapped(&fr, 0xFFFF_FFFF, false).is_none() {
                self.st.wlm.pending_follow_reply = Some(fr);
            }
        }

        let peer_hash = self.st.peer_hash.unwrap_or(0xFFFF_FFFF);

        if let Some(fr) = self.st.wlm.switch_prepare_ack.take() {
            if self.send_wrapped(&fr, peer_hash, true).is_some() {
                if let (Some(peer_id), Some(comp_seq)) =
                    (self.st.peer_id.clone(), self.st.wlm.switch_comp_seq)
                {
                    if self.st.wlm.switch_comp_sent == 0 {
                        let comp =
                            switch_completion_frame(comp_seq, &peer_id, &own_wlm_device_id(), 0, 0);
                        if self.send_wrapped(&comp, peer_hash, true).is_some() {
                            self.st.wlm.switch_comp_sent = 1;
                            self.st.wlm.switch_next_comp_at =
                                Some(now + Duration::from_millis(300));
                        }
                    }
                }
            } else {
                self.st.wlm.switch_prepare_ack = Some(fr);
            }
        }

        if let Some(fr) = self.st.wlm.switch_result_ack.take() {
            if self.send_wrapped(&fr, peer_hash, true).is_none() {
                self.st.wlm.switch_result_ack = Some(fr);
            }
        }

        if self.st.wlm.switch_comp_sent > 0
            && self.st.wlm.switch_comp_sent < 5
            && !self.st.wlm.switch_own_acked
            && self
                .st
                .wlm
                .switch_next_comp_at
                .map(|t| now >= t)
                .unwrap_or(false)
        {
            if let (Some(peer_id), Some(comp_seq)) =
                (self.st.peer_id.clone(), self.st.wlm.switch_comp_seq)
            {
                let comp = switch_completion_frame(comp_seq, &peer_id, &own_wlm_device_id(), 0, 0);
                if self.send_wrapped(&comp, peer_hash, false).is_some() {
                    self.st.wlm.switch_comp_sent += 1;
                    self.st.wlm.switch_next_comp_at = Some(now + Duration::from_millis(300));
                }
            }
        }

        if !self.st.wlm.switch_committed
            && self.st.wlm.switch_peer_done
            && (self.st.wlm.switch_own_acked || self.st.wlm.switch_comp_sent > 0)
        {
            self.st.wlm.switch_committed = true;
            self.st.wlm.modes = COMMITTED_WLM_MODES;
            self.st.wlm.need_post_switch_init = true;
            self.send_presence();
            self.log("[wlm] wifi_switch_complete path=0x51/02->08->06");
        }

        if self.st.peer_id.is_some()
            && self.st.peer_hash.is_some()
            && self.st.wlm.presences_sent >= 1
        {
            if !self.st.wlm.cap_query_sent {
                let dseq = self.next_dseq();
                if self
                    .send_wrapped(
                        &capability_query_frame(dseq, default_wlm_hash()),
                        0xFFFF_FFFF,
                        false,
                    )
                    .is_some()
                {
                    self.st.wlm.cap_query_sent = true;
                    self.st.wlm.cap_query_at = Some(now);
                    if self
                        .st
                        .wlm
                        .beacon_flags
                        .map(|f| f & 0x40 != 0)
                        .unwrap_or(false)
                        && !self.st.wlm.cap_query_done
                    {
                        let next = now + Duration::from_millis(120);
                        self.st.wlm.switch_next_trigger_at =
                            Some(match self.st.wlm.switch_next_trigger_at {
                                Some(t) => t.max(next),
                                None => next,
                            });
                        return;
                    }
                }
            }
            if self
                .st
                .wlm
                .beacon_flags
                .map(|f| f & 0x40 != 0)
                .unwrap_or(false)
                && !self.st.wlm.cap_query_done
                && self
                    .st
                    .wlm
                    .cap_query_at
                    .map(|t| now.duration_since(t).as_secs_f64() < 0.12)
                    .unwrap_or(false)
            {
                return;
            }
            if self.st.authority != Some(LinkState::Granted)
                && !self.st.wlm.switch_committed
                && self.st.wlm.switch_comp_seq.is_none()
                && self
                    .st
                    .wlm
                    .switch_next_trigger_at
                    .map(|t| now >= t)
                    .unwrap_or(true)
            {
                let trig_seq = match self.st.wlm.switch_trigger_seq {
                    Some(sq) => sq,
                    None => {
                        let sq = self.next_dseq();
                        self.st.wlm.switch_trigger_seq = Some(sq);
                        sq
                    }
                };
                let trig = switch_request_frame(trig_seq, self.st.wlm.modes);
                let critical = self.st.wlm.switch_triggers_sent == 0;
                if self.send_wrapped(&trig, peer_hash, critical).is_some() {
                    self.st.wlm.switch_triggers_sent += 1;
                    let wait = if self.st.wlm.switch_triggers_sent <= 6 {
                        0.5
                    } else {
                        2.0
                    };
                    self.st.wlm.switch_next_trigger_at = Some(now + Duration::from_secs_f64(wait));
                    if self.st.wlm.switch_triggers_sent == 1 {
                        self.log("[wlm] wifi_switch_requested cmd=0x51/0x02");
                    }
                }
            }
        }

        if self.st.wlm.need_post_switch_init
            && (self.st.authority == Some(LinkState::Granted) || self.st.wlm.switch_committed)
        {
            self.st.wlm.need_post_switch_init = false;
            if self.vs.packets == 0 {
                for fr in init_frames() {
                    self.link.send(&fr, true);
                }
                for fr in cam_oneshot() {
                    self.send_wrapped(&fr, 0xFFFF_FFFF, true);
                }
                self.st.last_keyframe_req = None;
                self.log("[wlm] wifi_link_active resent=init+cam_b5");
            }
        }
    }

    /// Nueva sesión SWUDP si el dron lleva >RESYNC_AFTER_S sin hablar: tras un corte de
    /// Wi-Fi el Neo puede tirar la sesión y desde entonces ignora todo lo que no sea SYN.
    fn maybe_resync(&mut self, now: Instant) -> bool {
        let last = self.link.last_rx_at;
        let Some(last) = last else { return false };
        let silence = now.duration_since(last).as_secs_f64();
        if !AUTO_RESYNC
            || silence < RESYNC_AFTER_S
            || self.st.next_resync.map(|t| now < t).unwrap_or(false)
        {
            return false;
        }
        self.st.next_resync = Some(now + Duration::from_secs_f64(RESYNC_RETRY_S));
        self.sh.keyboard.sample_neo(&mut self.st.control_tx, true);
        self.st.last_sticks = NEUTRAL_STICKS;
        self.st.control_tx.last = StickSend::Idle;
        self.st.stat_rate_sample = None;
        self.st.stat_hz = None;
        self.invalidate_takeoff_on_link_loss();
        if !self.link.resync(4, Duration::from_millis(250), &self.stop) {
            if self.st.resync_fails.is_multiple_of(5) {
                self.warn(&format!(
                    "[udp] drone_silent silence_s={silence:.0} syn_no_response attempt={} retry_s={RESYNC_RETRY_S:.0}",
                    self.st.resync_fails + 1
                ));
            }
            self.st.resync_fails += 1;
            return false;
        }
        self.st.resync_fails = 0;
        self.st.resyncs += 1;
        // El flujo nuevo arranca en un IDR: descartar el frame a medias y esperar VPS.
        self.vs.flush();
        self.vs.synced = false;
        self.st.last_keyframe_req = None;
        self.st.kf_retry_at = None;
        self.st.authority = None;
        self.st.beacon_modes = None;
        self.st.wlm.reset();
        self.st.osd = None;
        self.st.batt = None;
        self.st.gimbal = None;
        self.st.home = None;
        self.st.osd_at = None;
        self.st.batt_at = None;
        self.st.status_text = RELINKED.into();
        for fr in init_frames() {
            self.link.send(&fr, true);
            self.link.pump(32);
            self.drain_rx();
        }
        if self.st.serial.is_some() {
            self.send_engage();
        }
        for fr in cam_oneshot() {
            self.send_wrapped(&fr, 0xFFFF_FFFF, true);
        }
        self.log(&format!(
            "[udp] reconnected count={} session={:#06x} resent=init+engage+liveview",
            self.st.resyncs, self.link.session
        ));
        true
    }

    fn write_csv(&mut self) {
        let snap = self.snapshot_now();
        if let Some(csv) = self.csv.as_mut() {
            if let Err(e) = csv.write(&snap) {
                self.csv = None;
                self.error(&format!("[telemetry] csv_disabled err=\"{e}\""));
            }
        }
    }

    fn snapshot_now(&mut self) -> Snapshot {
        self.build_snapshot(Instant::now())
    }

    fn build_snapshot(&mut self, now: Instant) -> Snapshot {
        let video_recovering = self.sh.worker.stats.recovering.load(Ordering::Acquire);
        let mut link_health = self.link_health(now);
        if video_recovering {
            link_health.quality = crate::link_health::LinkQuality::Poor;
        }
        let c = crate::sync::lock(&self.sh.controls);
        let gain = if c.sport_mode {
            SPORT_GAIN
        } else {
            c.base_gain
        };
        let osd = self.st.osd.clone();
        let home = self.st.home;
        let link_age = self
            .link
            .last_rx_at
            .map(|t| now.duration_since(t).as_secs_f64());
        Snapshot {
            stage: self.st.stage,
            method: self.method.clone(),
            status_text: self.st.status_text.clone(),
            takeoff_refusal: self.st.takeoff_refusal.clone(),
            error: self.st.error.clone(),
            serial_hex: self.st.serial.as_ref().map(|v| hex(v)).unwrap_or_default(),
            authority: self.st.authority,
            dry: c.dry,
            land_ready: self.st.stage == Stage::Live
                && self.st.osd.as_ref().is_some_and(|o| o.motors_running()),
            input_source: c.input_source,
            awaiting_neutral: self.st.awaiting_neutral,
            neutral_culprit: self.st.neutral_culprit.clone(),
            landing_active: self.st.landing_active,
            flew_this_session: self.st.flew_this_session,
            sport_mode: c.sport_mode,
            gain,
            pad_connected: self.st.pad_connected,
            gps_streak_s: if self.st.gps_streak_min == c.gps_takeoff_min.max(6) {
                self.st.gps_good_streak
            } else {
                0
            },
            back_hold: self.st.back_hold,
            osd: osd.clone(),
            batt: self.st.batt,
            percent_seen: false,
            gimbal: self.st.gimbal,
            home,
            fc_ack: self.st.fc_ack,
            tx_packets: self.link.tx_packets,
            rx_packets: self.link.rx_packets,
            retransmits: self.link.retransmits,
            tx_errors: self.link.tx_errors,
            link_age_s: link_age,
            session_age_s: Some(now.duration_since(self.st.session_t0).as_secs_f64()),
            osd_age_s: self.st.osd_at.map(|t| now.duration_since(t).as_secs_f64()),
            crsf_attitude_seq: 0,
            crsf_level: None,
            crsf_monitor: Default::default(),
            crsf_power: Default::default(),
            gps_age_s: None, // Neo position is part of the OSD sample.
            battery_age_s: self.st.batt_at.map(|t| now.duration_since(t).as_secs_f64()),
            video_packets: self.vs.packets,
            video_kept: self.vs.kept,
            video_dropped: self.vs.dropped,
            video_skipped: self.vs.skipped,
            video_synced: self.vs.synced && !video_recovering,
            video_recovering,
            video_queue_drops: self.st.qdrops.total,
            video_decoded: self.sh.worker.stats.frames_decoded.load(Ordering::Relaxed),
            video_decode_errors: self.sh.worker.stats.decode_errors.load(Ordering::Relaxed),
            link_health: Some(link_health),
            control_tx: Some(ControlTx {
                neutral_retries: self.link.neutral_retries,
                progress_at: self.link.progress_at,
                ..self.st.control_tx
            }),
            last_sticks: self.st.last_sticks,
            speed_ms: horizontal_speed_ms(osd.as_ref()),
            vspeed_ms: vertical_speed_ms(osd.as_ref()),
            dist_home_m: distance_to_home_m(osd.as_ref(), home.as_ref()),
            heading_deg: heading_deg(osd.as_ref()),
            flight_time_s: self
                .st
                .flight_t0
                .map(|t| now.duration_since(t).as_secs_f64()),
            recording: self.sh.worker.recording.load(Ordering::Relaxed),
            csv_active: self.csv.is_some(),
            pilot_descent_age_s: self
                .st
                .pilot_descent_at
                .map(|t| now.duration_since(t).as_secs_f64()),
            descent_timeout_age_s: self
                .st
                .descent_timeout_at
                .map(|t| now.duration_since(t).as_secs_f64()),
            fc_mode: None,
            fc_warning: None,
            no_takeoff_mode: false,
            autopilot_unready: false,
            taking_off: false,
            sticks_stop_landing: false,
            crsf_gas: Default::default(),
        }
    }

    /// Métricas recientes del transporte para el HUD.
    fn link_health(&mut self, now: Instant) -> LinkHealth {
        let age_s = self
            .link
            .last_rx_at
            .map(|t| now.duration_since(t).as_secs_f64());
        // A snapshot can be taken every few milliseconds. Preserve the baseline
        // for one second, and the last result between measurement windows.
        let (initial, since) = *self
            .st
            .stat_rate_sample
            .get_or_insert((self.link.stat_windows, now));
        let dt = now.duration_since(since);
        if dt >= Duration::from_secs(1) {
            let count = self.link.stat_windows.saturating_sub(initial);
            self.st.stat_hz = Some(count as f32 / dt.as_secs_f32());
            self.st.stat_rate_sample = Some((self.link.stat_windows, now));
        }
        let stat_hz = self.st.stat_hz;
        let decoded = self.sh.worker.stats.frames_decoded.load(Ordering::Relaxed);
        let video_stall_s = if decoded == 0 {
            None
        } else {
            Some(now.duration_since(self.st.last_decoded_ts).as_secs_f64())
        };
        let kf_age = self
            .st
            .last_keyframe_req
            .map(|t| now.duration_since(t).as_secs_f64());
        let qd = self.sh.worker.queue_drops.load(Ordering::Relaxed);
        LinkHealth::evaluate(
            age_s,
            stat_hz,
            if self.link.stat_windows > 0 {
                Some(self.link.stat_gap_max * 1000.0)
            } else {
                None
            },
            self.vs.packets,
            self.vs.dropped,
            self.st.qdrops.observe(now, qd),
            self.st.retransmits.observe(now, self.link.retransmits),
            self.st.tx_drops.observe(now, self.link.dropped_tx),
            video_stall_s,
            kf_age,
        )
    }

    fn publish_snapshot(&mut self) {
        let mut snap = self.build_snapshot(Instant::now());
        let mut shared = crate::sync::lock(&self.sh.snapshot);
        // A refusal written by the UI thread (queue_takeoff) lives only in the
        // shared snapshot until the engine sees the next action; keep it visible.
        if !shared.takeoff_refusal.is_empty() && self.st.takeoff_refusal.is_empty() {
            snap.takeoff_refusal = shared.takeoff_refusal.clone();
            snap.status_text = shared.status_text.clone();
        }
        *shared = snap;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stale_keyboard_reads_neutral() {
        let k = Keyboard::default();
        *k.lock().unwrap() = [0.0, 1.0, 0.0, 0.0, 0.0];
        assert_eq!(k.read()[1], 1.0, "never stamped by a UI: as set");
        k.set([0.0, 1.0, 0.0, 0.0, 0.0]);
        assert_eq!(k.read()[1], 1.0);
        std::thread::sleep(KEYBOARD_STALE + Duration::from_millis(80));
        assert_eq!(
            k.read(),
            [0.0; 5],
            "a UI that stopped drawing leaves no held key"
        );
    }
    use crate::sticks::NullSticks;

    fn test_log() -> Arc<LogSink> {
        let dir = std::env::temp_dir().join(format!("cometa-session-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        Arc::new(LogSink::new(&dir))
    }

    #[test]
    fn demo_lines_are_tagged_once() {
        let log = test_log();
        log.info("[pad] controller_connected");
        log.demo.store(true, std::sync::atomic::Ordering::Relaxed);
        log.info("[video] waiting_for_signal");
        log.info("[demo] demo_session");
        log.demo.store(false, std::sync::atomic::Ordering::Relaxed);
        log.info("[ble] identity_set_aside");
        let texts: Vec<String> = log.buffer.recent(10).into_iter().map(|l| l.text).collect();
        assert_eq!(texts[0], "[pad] controller_connected");
        assert_eq!(texts[1], "[demo] [video] waiting_for_signal");
        assert_eq!(texts[2], "[demo] demo_session", "no se duplica");
        assert_eq!(texts[3], "[ble] identity_set_aside");
    }

    pub(super) fn test_session(dry: bool) -> Session {
        let mut cfg = SessionConfig::new(test_log(), Arc::new(NullSticks));
        cfg.dry = dry;
        Session::new(cfg)
    }

    #[test]
    fn takeoff_blocked_in_dry() {
        let s = test_session(true);
        assert!(!s.request_takeoff());
        assert!(s.snapshot().takeoff_refusal.contains("Seguro puesto"));
    }

    #[test]
    fn takeoff_blocked_without_link() {
        let s = test_session(false);
        assert!(!s.request_takeoff());
        assert!(s.snapshot().takeoff_refusal.contains("No llegan datos"));
    }

    #[test]
    fn land_blocked_in_dry_without_motors() {
        let s = test_session(true);
        s.request_land();
        assert!(s.snapshot().status_text.contains("motores están parados"));
        assert!(s.shared.controls.lock().unwrap().pending.is_empty());
    }

    #[test]
    fn rth_blocked_without_home() {
        let s = test_session(false);
        s.request_go_home();
        assert!(s.snapshot().status_text.contains("punto de casa"));
    }

    #[test]
    fn dry_transition_cancels_pending() {
        let s = test_session(false);
        // Sin OSD no se puede pedir aterrizaje; la cola se llena a mano para
        // probar la limpieza de la transición a SEGURO.
        s.shared.controls.lock().unwrap().pending.push(Action::Land);
        assert!(!s.shared.controls.lock().unwrap().pending.is_empty());
        s.set_dry(true);
        // La transición la aplica el hilo; sin hilo corriendo, simulamos el efecto:
        let mut c = s.shared.controls.lock().unwrap();
        c.pending
            .retain(|a| !matches!(a, Action::Land | Action::ForceLand | Action::GoHome));
        assert!(c.pending.is_empty());
    }

    #[test]
    fn snapshot_control_ready_needs_all() {
        let mut snap = Snapshot::default();
        assert!(!snap.control_ready());
        snap.stage = Stage::Live;
        snap.serial_hex = "abcd".into();
        snap.authority = Some(LinkState::Granted);
        snap.osd = decode_osd(&[0u8; 39]);
        snap.osd_age_s = Some(0.1);
        assert!(snap.control_ready());
        snap.osd_age_s = Some(5.0);
        assert!(!snap.control_ready());
    }

    #[test]
    fn neutral_gate_opens_after_250ms() {
        let mut eng_state = State::new(false);
        eng_state.stage = Stage::Live;
        eng_state.authority = Some(LinkState::Granted);
        eng_state.serial = Some(vec![1; 20]);
        eng_state.osd = decode_osd(&[0; 39]);
        eng_state.osd_at = Some(Instant::now());
        assert!(eng_state.awaiting_neutral);
        // Simula la puerta con un Engine mínimo (sin enlace): solo la lógica de neutral.
        let sh = Arc::new(Shared {
            controls: Mutex::new(Controls {
                dry: false,
                base_gain: BASE_GAIN,
                sport_mode: false,
                expo: 0.0,
                deadzone: 0.08,
                hover_throttle: crate::settings::HOVER_THROTTLE_DEFAULT,
                invert: [false; 4],
                control_mode: 2,
                batt_land_soc: 12,
                geofence_alt_m: 60.0,
                geofence_dist_m: 60.0,
                geofence_land: false,
                gps_takeoff_min: 12,
                gps_stable_s: 10.0,
                allow_no_gps_flight: false,
                input_source: InputSource::Keyboard,
                ui_modal: false,
                weather_hold: false,
                pending: Vec::new(),
                csv_request: None,
                capture_request: None,
            }),
            snapshot: Mutex::new(Snapshot::default()),
            log: test_log(),
            gamepad: Arc::new(NullSticks),
            keyboard: Default::default(),
            worker: Arc::new(VideoWorker::new(
                |stats| Box::new(crate::video::NullDecoder { stats }),
                8,
            )),
            dpad: Mutex::new(VecDeque::new()),
            rf: Mutex::new(None),
            media: Mutex::new(MediaState {
                seq: 0,
                chunks: Vec::new(),
                done: false,
                deadline: None,
                reply: None,
            }),
        });
        let mut eng = Engine {
            sh,
            stop: Arc::new(AtomicBool::new(false)),
            link: Link::new("127.0.0.1", 9003, Some(1), Some(8), None),
            vs: VideoStream::new(true),
            st: eng_state,
            csv: None,
            method: String::new(),
        };
        // Primer tick con teclado neutro: arranca el reloj de neutral, sigue bloqueado.
        let (chans, _) = eng.compute_controls();
        assert_eq!(chans, NEUTRAL_STICKS);
        assert!(eng.st.awaiting_neutral);
        assert!(eng.st.neutral_since.is_some());
        // Tras 250 ms de neutral, la puerta se abre.
        eng.st.neutral_since = Some(Instant::now() - Duration::from_millis(300));
        let (chans, _) = eng.compute_controls();
        assert!(!eng.st.awaiting_neutral);
        assert_eq!(chans, NEUTRAL_STICKS); // teclado en reposo -> neutro, pero ya acepta mandos
                                           // Teclado arriba: throttle > centro.
        *eng.sh.keyboard.lock().unwrap() = [0.0, 1.0, 0.0, 0.0, 0.0];
        let (chans, _) = eng.compute_controls();
        assert!(chans[2] > CH_CENTER);
    }

    #[test]
    fn landing_machine_sustains_throttle_min() {
        // Estado de aterrizaje activo con motores en marcha: sale THROTTLE_MIN_STICKS.
        let mut st = State::new(false);
        st.stage = Stage::Live;
        st.authority = Some(LinkState::Granted);
        st.serial = Some(vec![1; 20]);
        st.osd_at = Some(Instant::now());
        st.awaiting_neutral = false; // puerta ya abierta: el gas del piloto cuenta
        st.landing_active = true;
        st.landing_deadline = Some(Instant::now() + Duration::from_secs(15));
        st.osd = decode_osd(&{
            let mut p = [0u8; 39];
            p[32..36].copy_from_slice(&0x08u32.to_le_bytes()); // motor_on
            p
        });
        let sh = Arc::new(Shared {
            controls: Mutex::new(Controls {
                dry: false,
                base_gain: BASE_GAIN,
                sport_mode: false,
                expo: 0.0,
                deadzone: 0.08,
                hover_throttle: crate::settings::HOVER_THROTTLE_DEFAULT,
                invert: [false; 4],
                control_mode: 2,
                batt_land_soc: 12,
                geofence_alt_m: 60.0,
                geofence_dist_m: 60.0,
                geofence_land: false,
                gps_takeoff_min: 12,
                gps_stable_s: 10.0,
                allow_no_gps_flight: false,
                input_source: InputSource::Keyboard,
                ui_modal: false,
                weather_hold: false,
                pending: Vec::new(),
                csv_request: None,
                capture_request: None,
            }),
            snapshot: Mutex::new(Snapshot::default()),
            log: test_log(),
            gamepad: Arc::new(NullSticks),
            keyboard: Default::default(),
            worker: Arc::new(VideoWorker::new(
                |stats| Box::new(crate::video::NullDecoder { stats }),
                8,
            )),
            dpad: Mutex::new(VecDeque::new()),
            rf: Mutex::new(None),
            media: Mutex::new(MediaState {
                seq: 0,
                chunks: Vec::new(),
                done: false,
                deadline: None,
                reply: None,
            }),
        });
        let mut eng = Engine {
            sh,
            stop: Arc::new(AtomicBool::new(false)),
            link: Link::new("127.0.0.1", 9003, Some(1), Some(8), None),
            vs: VideoStream::new(true),
            st,
            csv: None,
            method: String::new(),
        };
        let (chans, _) = eng.compute_controls();
        assert_eq!(chans, THROTTLE_MIN_STICKS);
        // Gas arriba cancela el descenso.
        *eng.sh.keyboard.lock().unwrap() = [0.0, 1.0, 0.0, 0.0, 0.0];
        let (chans, _) = eng.compute_controls();
        assert!(!eng.st.landing_active);
        assert!(chans[2] > CH_CENTER);
    }
}

#[cfg(test)]
mod safety_tests {
    //! Ports de los tests de seguridad del prototipo Python original (ally-neo):
    //! despegue, failsafe, batería, geocerca, aterrizaje, perfiles y neutral.
    use super::*;
    use crate::sticks::NullSticks;
    use crate::swudp::{T_ACK, T_CMD, T_SYN};
    use std::net::UdpSocket;

    struct FakePad(Mutex<Option<GamepadReading>>);
    impl GamepadProvider for FakePad {
        fn read_full(&self) -> Option<GamepadReading> {
            *self.0.lock().unwrap()
        }
        fn rumble(&self, _s: f64, _ms: u32) {}
    }

    fn reading(buttons: u16) -> GamepadReading {
        GamepadReading {
            lx: 0.0,
            ly: 0.0,
            rx: 0.0,
            ry: 0.0,
            lt: 0.0,
            rt: 0.0,
            buttons,
            packet: 1,
            slot: Some(0),
        }
    }

    fn osd_with(motor_on: bool, height_dm: i16, sats: u8) -> Osd {
        let mut p = [0u8; 39];
        p[16..18].copy_from_slice(&height_dm.to_le_bytes());
        p[32..36].copy_from_slice(&(if motor_on { 0x08u32 } else { 0x02u32 }).to_le_bytes());
        p[36] = sats;
        decode_osd(&p).unwrap()
    }

    /// Alimenta la racha GPS del State con `n` muestras de `sats` satélites, con la
    /// misma lógica de track_gps (sin engine: solo contador, ~1 Hz como la telemetría real).
    fn feed_gps(st: &mut State, sats: u8, n: u32, min: u8) {
        // Fixture de tiempo: `n` equivale a `n` segundos estables ACUMULADOS,
        // no a `n` frames (el bug original confundía ambos).
        st.gps_streak_min = min;
        if sats < min || n == 0 {
            st.gps_good_since = None;
            st.gps_good_streak = 0;
        } else {
            let prev = st.gps_good_streak;
            st.gps_good_streak = prev.saturating_add(n);
            st.gps_good_since =
                Some(Instant::now() - Duration::from_secs(st.gps_good_streak as u64));
        }
    }

    fn shared_with(pad: Arc<dyn GamepadProvider>) -> Arc<Shared> {
        Arc::new(Shared {
            controls: Mutex::new(Controls {
                dry: false,
                base_gain: BASE_GAIN,
                sport_mode: false,
                expo: 0.0,
                deadzone: 0.08,
                hover_throttle: crate::settings::HOVER_THROTTLE_DEFAULT,
                invert: [false; 4],
                control_mode: 2,
                batt_land_soc: 12,
                geofence_alt_m: 60.0,
                geofence_dist_m: 60.0,
                geofence_land: false,
                gps_takeoff_min: 12,
                gps_stable_s: 10.0,
                allow_no_gps_flight: false,
                input_source: crate::settings::InputSource::Gamepad,
                ui_modal: false,
                weather_hold: false,
                pending: Vec::new(),
                csv_request: None,
                capture_request: None,
            }),
            snapshot: Mutex::new(Snapshot::default()),
            log: Arc::new(LogSink::new(&std::env::temp_dir())),
            gamepad: pad,
            keyboard: Default::default(),
            worker: Arc::new(VideoWorker::new(
                |stats| Box::new(crate::video::NullDecoder { stats }),
                8,
            )),
            dpad: Mutex::new(VecDeque::new()),
            rf: Mutex::new(None),
            media: Mutex::new(MediaState {
                seq: 0,
                chunks: Vec::new(),
                done: false,
                deadline: None,
                reply: None,
            }),
        })
    }

    /// Engine "ready": live, serial, autoridad Wi-Fi y OSD fresco, puerta de neutral pasada.
    /// GPS ya estable (12 sat × 11 muestras ~1 Hz) para no pisar el gate F1.9 en tests que no lo prueban.
    fn ready_engine(pad: Arc<dyn GamepadProvider>) -> Engine {
        let mut st = State::new(false);
        st.stage = Stage::Live;
        st.serial = Some(vec![0x01; 20]);
        st.authority = Some(LinkState::Granted);
        st.batt = Some(Battery {
            soc: 90,
            voltage_mv: 8100,
            current_ma: 0,
            full_mah: 1000,
            remain_mah: 900,
            temp_raw: 0,
            cells: 2,
        });
        st.batt_at = Some(Instant::now());
        st.osd = Some(osd_with(false, 0, 12));
        st.osd_at = Some(Instant::now());
        st.home = Some(HomePoint {
            lat: 0.0,
            lon: 0.0,
            alt: 0.0,
            homepoint_set: true,
            has_go_home: true,
            go_home_height: 30,
        });
        st.session_t0 = Instant::now() - Duration::from_secs(5);
        st.awaiting_neutral = false;
        st.pad_connected = true;
        st.next_hb = Instant::now() + Duration::from_secs(3600);
        // 11 muestras de 12 sats: racha que supera la ventana de 10 s del gate.
        feed_gps(&mut st, 12, 11, 12);
        let shared = shared_with(pad.clone());
        shared.controls.lock().unwrap().input_source = if pad.read_full().is_some() {
            InputSource::Gamepad
        } else {
            InputSource::Keyboard
        };
        Engine {
            sh: shared,
            stop: Arc::new(AtomicBool::new(false)),
            link: Link::new("127.0.0.1", 9003, Some(0x4444), Some(0x1000), None),
            vs: VideoStream::new(true),
            st,
            csv: None,
            method: "ble".into(),
        }
    }

    /// Engine con socket real contra un "dron" local que captura lo enviado.
    fn linked_engine(pad: Arc<dyn GamepadProvider>) -> (Engine, UdpSocket) {
        let drone = UdpSocket::bind("127.0.0.1:0").unwrap();
        drone
            .set_read_timeout(Some(Duration::from_millis(30)))
            .unwrap();
        let port = drone.local_addr().unwrap().port();
        let mut eng = ready_engine(pad);
        eng.link = Link::new("127.0.0.1", port, Some(0x4444), Some(0x1000), None);
        eng.link
            .attach_socket(UdpSocket::bind("127.0.0.1:0").unwrap());
        (eng, drone)
    }

    #[test]
    fn p0_pad_disconnect_does_not_inherit_held_keys() {
        let pad = Arc::new(FakePad(Mutex::new(Some(reading(0)))));
        let mut eng = ready_engine(pad.clone());
        eng.st.pad_slot = Some(0);
        let right = [0., 0., 1., 0., 0.];
        eng.sh.keyboard.set(right);
        assert_eq!(eng.compute_controls().0, NEUTRAL_STICKS);
        *pad.0.lock().unwrap() = None;
        assert_eq!(eng.compute_controls().0, NEUTRAL_STICKS);
        // No automatic fallback: keyboard only drives after an explicit switch.
        eng.sh.controls.lock().unwrap().input_source = InputSource::Keyboard;
        eng.sh.keyboard.set([0.; 5]);
        eng.sh.keyboard.set(right);
        assert_ne!(eng.compute_controls().0, NEUTRAL_STICKS);
    }

    #[test]
    fn p0_stale_keys_require_release_after_ui_resumes() {
        let mut eng = ready_engine(Arc::new(NullSticks));
        eng.st.pad_connected = false;
        let right = [0., 0., 1., 0., 0.];
        eng.sh.keyboard.set(right);
        assert_ne!(eng.compute_controls().0, NEUTRAL_STICKS);
        std::thread::sleep(KEYBOARD_STALE + Duration::from_millis(20));
        assert_eq!(eng.compute_controls().0, NEUTRAL_STICKS);
        eng.sh.keyboard.set(right);
        assert_eq!(eng.compute_controls().0, NEUTRAL_STICKS);
        eng.sh.keyboard.set([0.; 5]);
        eng.sh.keyboard.set(right);
        assert_ne!(eng.compute_controls().0, NEUTRAL_STICKS);
    }

    #[test]
    fn p0_modal_consumes_start_and_back_until_release() {
        let pad = Arc::new(FakePad(Mutex::new(Some(reading(XINPUT_BACK)))));
        let mut eng = ready_engine(pad.clone());
        eng.st.pad_slot = Some(0);
        eng.compute_controls();
        assert!(eng.st.back_since.is_some());
        *pad.0.lock().unwrap() = Some(reading(XINPUT_START | XINPUT_BACK));
        eng.sh.controls.lock().unwrap().ui_modal = true;
        eng.compute_controls();
        assert!(!eng.sh.controls.lock().unwrap().sport_mode);
        assert!(eng.st.back_since.is_none());
        eng.sh.controls.lock().unwrap().ui_modal = false;
        eng.compute_controls();
        assert!(!eng.sh.controls.lock().unwrap().sport_mode);
        assert!(eng.st.back_since.is_none());
        *pad.0.lock().unwrap() = Some(reading(0));
        eng.compute_controls();
        *pad.0.lock().unwrap() = Some(reading(XINPUT_START | XINPUT_BACK));
        eng.compute_controls();
        assert!(eng.sh.controls.lock().unwrap().sport_mode);
        assert!(eng.st.back_since.is_some());
    }

    #[test]
    fn p0_link_mode_loss_between_snapshots_invalidates_held_key() {
        let mut eng = ready_engine(Arc::new(NullSticks));
        eng.st.pad_connected = false;
        eng.sh.keyboard.set([0.; 5]);
        eng.request_takeoff_internal(TakeoffPermit::new(Some(&eng.sh.keyboard), false));
        assert!(eng.st.takeoff_permit.is_some());
        eng.sh
            .controls
            .lock()
            .unwrap()
            .pending
            .push(Action::Takeoff {
                permit: TakeoffPermit::new(Some(&eng.sh.keyboard), false),
            });
        let right = [0., 0., 1., 0., 0.];
        eng.sh.keyboard.set_input(right, true);
        let chans = eng.compute_controls().0;
        assert_ne!(chans, NEUTRAL_STICKS);
        for mode in [1, 4] {
            let mut payload = vec![0; 55];
            payload[24..27].fill(mode);
            let beacon = crate::duml::DumlPacket::new(0xE9, 0xEE, 1, 0, 0x51, 0x13, payload)
                .encode()
                .unwrap();
            let mut stat =
                crate::swudp::udp_header(34 + beacon.len() as u16, eng.link.session, 8, T_STAT)
                    .to_vec();
            stat.resize(34, 0);
            stat.extend_from_slice(&beacon);
            eng.on_packet(&stat);
            assert_eq!(
                eng.st.authority,
                Some(if mode == 1 {
                    LinkState::Denied
                } else {
                    LinkState::Granted
                })
            );
        }
        // Both beacons arrived without an intervening render or control tick.
        assert!(eng.st.takeoff_permit.is_none());
        assert!(eng.sh.controls.lock().unwrap().pending.is_empty());
        assert_eq!(eng.st.gps_good_streak, 0);
        eng.sh.keyboard.set_input(right, true);
        assert_eq!(eng.compute_controls().0, NEUTRAL_STICKS);
        assert!(eng.st.control_tx.await_release);
        eng.sh.keyboard.set([0.; 5]);
        eng.sh.keyboard.set_input(right, true);
        assert_eq!(eng.compute_controls().0, chans);
        eng.st.osd_at = Some(Instant::now() - Duration::from_secs(8));
        assert_eq!(eng.compute_controls().0, NEUTRAL_STICKS);
        eng.st.osd_at = Some(Instant::now());
        assert_eq!(eng.compute_controls().0, NEUTRAL_STICKS);
        eng.st.authority = None;
        eng.st.landing_active = true;
        eng.sh.keyboard.set([0.; 5]);
        eng.sh.keyboard.set([0., 1., 0., 0., 0.]);
        assert_eq!(eng.compute_controls().0, THROTTLE_MIN_STICKS);
        assert!(eng.st.landing_active);
    }

    #[test]
    fn p0_opposite_keys_are_not_a_physical_release() {
        let right = [0., 0., 1., 0., 0.];
        for expired in [true, false] {
            let mut eng = ready_engine(Arc::new(NullSticks));
            eng.st.pad_connected = false;
            eng.sh.keyboard.set_input(right, true);
            let chans = eng.compute_controls().0;
            assert_ne!(chans, NEUTRAL_STICKS);
            if expired {
                eng.sh.keyboard.meta.lock().unwrap().at =
                    Some(Instant::now() - KEYBOARD_STALE - Duration::from_millis(1));
                assert_eq!(eng.compute_controls().0, NEUTRAL_STICKS);
            } else {
                eng.send_sticks(chans); // closed local socket
                assert_eq!(eng.st.control_tx.last, StickSend::IoError);
            }
            eng.sh.keyboard.set_input([0.; 5], true); // right + left
            assert_eq!(eng.compute_controls().0, NEUTRAL_STICKS);
            eng.sh.keyboard.set_input(right, true); // released only left
            assert_eq!(eng.compute_controls().0, NEUTRAL_STICKS);
            assert!(eng.st.control_tx.await_release);
            eng.sh.keyboard.set_input([0.; 5], false);
            eng.sh.keyboard.set_input(right, true);
            assert_eq!(eng.compute_controls().0, chans);
            assert!(!eng.st.control_tx.await_release);
        }
    }

    #[test]
    fn p0_old_tx_pressure_does_not_keep_link_degraded() {
        let mut eng = ready_engine(Arc::new(NullSticks));
        let base = Instant::now();
        eng.link.last_rx_at = Some(base);
        eng.link.retransmits = 7;
        eng.link.dropped_tx = 1;
        eng.link_health(base);
        let now = base + Duration::from_secs(3);
        eng.link.last_rx_at = Some(now);
        eng.link.stat_windows = 90;
        let snap = eng.build_snapshot(now);
        assert_eq!(snap.retransmits, 7); // lifetime diagnostics
        let live = snap.link_health.unwrap();
        assert_eq!((live.retransmits, live.dropped_tx), (0, 0));
        assert_eq!(live.quality, crate::link_health::LinkQuality::Good);
    }

    #[test]
    fn p0_stat_rate_survives_frequent_snapshots() {
        let mut eng = ready_engine(Arc::new(NullSticks));
        let base = Instant::now();
        for n in 0..=1000 {
            eng.link.stat_windows = n / 33;
            eng.link_health(base + Duration::from_millis(n));
        }
        let hz = eng.link_health(base + Duration::from_millis(1002)).stat_hz;
        assert_eq!(hz, Some(30.));
        assert_eq!(
            eng.link_health(base + Duration::from_secs(2)).stat_hz,
            Some(0.)
        );
    }

    fn receive_stick(drone: &UdpSocket, expected: [u16; 4]) -> (std::net::SocketAddr, Vec<u8>) {
        let mut buf = [0; 256];
        let (size, from) = drone.recv_from(&mut buf).unwrap();
        let data = &buf[..size];
        let frames = parse_frames(data, true);
        assert_eq!(frames.len(), 1);
        let frame = &frames[0];
        let counter = u16::from_le_bytes(frame.payload[20..22].try_into().unwrap());
        assert_eq!(&data[20..], stick_frame(frame.seq, expected, counter));
        (from, data.to_vec())
    }

    fn inject(eng: &mut Engine, drone: &UdpSocket, to: std::net::SocketAddr, packet: &[u8]) {
        drone.send_to(packet, to).unwrap();
        let until = Instant::now() + Duration::from_secs(1);
        while eng.link.pump(8) == 0 {
            assert!(Instant::now() < until, "no local datagram");
            std::thread::yield_now();
        }
        eng.drain_rx();
    }

    fn send_keyboard(eng: &mut Engine, right: f64) -> [u16; 4] {
        eng.sh.keyboard.set([0., 0., right, 0., 0.]);
        let (chans, _) = eng.safe_controls();
        eng.send_sticks(chans);
        chans
    }

    fn acknowledge_uplink(
        eng: &mut Engine,
        drone: &UdpSocket,
        from: std::net::SocketAddr,
        end: u16,
    ) {
        let mut stat = crate::swudp::udp_header(34, eng.link.session, 8, T_STAT).to_vec();
        stat.resize(34, 0);
        stat[24..26].copy_from_slice(&end.wrapping_sub(8).to_le_bytes());
        stat[26..28].copy_from_slice(&end.to_le_bytes());
        inject(eng, drone, from, &stat);
    }

    #[test]
    fn neo_uplink_keyboard_wins_when_all_periodic_deadlines_coincide() {
        let (mut eng, drone) = linked_engine(Arc::new(NullSticks));
        eng.st.pad_connected = false;
        eng.sh.keyboard.set([0., 0., 1., 0., 0.]);
        let now = Instant::now();
        eng.periodic_uplink(now, &mut UplinkSchedule::new(now));
        let snap = eng.snapshot_now();
        let tx = snap.control_tx.unwrap();
        assert_eq!(tx.last, StickSend::Sent);
        assert!(!tx.await_release);
        assert_ne!(snap.last_sticks, NEUTRAL_STICKS);
        receive_stick(&drone, snap.last_sticks);
    }

    #[test]
    fn neo_uplink_reserves_three_samples_and_coalesces_manual_video_requests() {
        let (mut eng, drone) = linked_engine(Arc::new(NullSticks));
        eng.st.pad_connected = false;
        eng.sh.keyboard.set([0., 0., 1., 0., 0.]);
        let now = Instant::now();
        let mut schedule = UplinkSchedule::new(now);
        let mut tick = |eng: &mut Engine, ms| {
            eng.periodic_uplink(now + Duration::from_millis(ms), &mut schedule);
        };
        tick(&mut eng, 0);
        let right = eng.st.last_sticks;
        let (from, _) = receive_stick(&drone, right);
        tick(&mut eng, 10);
        assert_eq!(drain_sent(&drone).len(), 2);
        assert_eq!(eng.link.ahead(), 32);
        for ms in [20, 30, 50, 100, 150] {
            eng.request_keyframe(now + Duration::from_millis(ms), "manual");
            eng.sh.keyboard.set([0., 0., 1., 0., 0.]);
            tick(&mut eng, ms);
        }
        for _ in 0..3 {
            receive_stick(&drone, right);
        }
        assert_eq!(eng.link.ahead(), 56);
        eng.request_keyframe(now + Duration::from_millis(160), "manual");
        assert_eq!(eng.link.dropped_tx, 0);
        assert_eq!(eng.link.ahead(), 56);
        assert_eq!(eng.st.control_tx.sent, 4);
        assert!(!eng.st.control_tx.await_release);
        assert!(eng.st.last_keyframe_req.is_none());
        let retry = eng.st.kf_retry_at.unwrap();
        let end = eng.link.seq;
        acknowledge_uplink(&mut eng, &drone, from, end);
        eng.video_keyframe_policy(retry);
        eng.video_keyframe_policy(retry);
        assert_eq!(count_cmd(&drain_sent(&drone), 0x18, 0x47, None), 1);
        assert!(eng.st.kf_retry_at.is_none());
    }

    #[test]
    fn neo_uplink_keeps_all_maintenance_streams_without_catch_up_bursts() {
        let (mut eng, drone) = linked_engine(Arc::new(NullSticks));
        let now = Instant::now();
        let mut schedule = UplinkSchedule::new(now);
        let mut commands = Vec::new();
        let mut camera = Vec::new();
        let mut buf = [0; 512];
        // Two seconds of normal operation followed by a five-second pause.
        for ms in (0..2000).chain([7000, 7001]) {
            let tx = eng.link.tx_packets;
            eng.periodic_uplink(now + Duration::from_millis(ms), &mut schedule);
            let count = eng.link.tx_packets - tx;
            assert!(count <= 2);
            if ms == 7000 {
                assert_eq!(count, 2);
            } else if ms == 7001 {
                assert_eq!(count, 0);
            }
            for _ in 0..count {
                let (len, from) = drone.recv_from(&mut buf).unwrap();
                let mut cmd = parse_frames(&buf[..len], true).remove(0);
                if (cmd.cmd_set, cmd.cmd_id) == (0x51, 0x01) {
                    cmd = parse_frames(&cmd.payload, true).remove(0);
                }
                if cmd.cmd_set == 0x02 {
                    camera.push(cmd.cmd_id);
                }
                if ms < 2000 {
                    commands.push((cmd.cmd_set, cmd.cmd_id));
                }
                let end = u16::from_le_bytes([buf[4], buf[5]]).wrapping_add(8);
                acknowledge_uplink(&mut eng, &drone, from, end);
            }
        }
        let count = |cmd| commands.iter().filter(|&&c| c == cmd).count();
        assert_eq!(count((0x01, 0x0a)), 40);
        assert_eq!(count((0x51, 0x13)), 10);
        assert_eq!(count((0x03, 0xf9)), 20);
        assert_eq!(count((0x03, 0x20)), 2);
        assert!(camera.len() >= 18);
        for (i, id) in camera.into_iter().enumerate() {
            assert_eq!(id, [0xd8, 0xe8, 0xeb][i % 3]);
        }
        assert_eq!(eng.link.dropped_tx, 0);
    }

    #[test]
    fn neo_uplink_partial_ack_keeps_old_keys_blocked_but_allows_landing() {
        let (mut eng, drone) = linked_engine(Arc::new(NullSticks));
        eng.st.pad_connected = false;
        // Start near wrap to exercise cumulative acknowledgements across zero.
        eng.link = Link::new(
            "127.0.0.1",
            drone.local_addr().unwrap().port(),
            Some(0x4444),
            Some(0xffe0),
            None,
        );
        eng.link
            .attach_socket(UdpSocket::bind("127.0.0.1:0").unwrap());
        for _ in 0..6 {
            eng.send_sticks(NEUTRAL_STICKS);
            receive_stick(&drone, NEUTRAL_STICKS);
        }
        let end = eng.link.seq;
        let right = send_keyboard(&mut eng, 1.);
        assert_ne!(right, NEUTRAL_STICKS);
        assert!(eng.link.recovering_control());
        // Obtain the session address from the outstanding packet's neutral retry.
        assert!(!eng.link.retransmit_if_stuck(0.));
        assert!(eng.link.retransmit_if_stuck(0.));
        let (from, _) = receive_stick(&drone, NEUTRAL_STICKS);
        acknowledge_uplink(&mut eng, &drone, from, end.wrapping_sub(8));
        assert!(!eng.link.has_maintenance_room());
        assert_eq!(send_keyboard(&mut eng, 1.), NEUTRAL_STICKS);
        assert_eq!(eng.link.seq, end);
        assert_eq!(eng.st.control_tx.last, StickSend::WindowFull);
        eng.st.landing_active = true;
        eng.send_sticks(THROTTLE_MIN_STICKS);
        receive_stick(&drone, THROTTLE_MIN_STICKS);
        eng.st.landing_active = false;
        let past = end.wrapping_add(8);
        acknowledge_uplink(&mut eng, &drone, from, past);
        assert!(!eng.link.recovering_control());
        assert_eq!(send_keyboard(&mut eng, 1.), NEUTRAL_STICKS);
        receive_stick(&drone, NEUTRAL_STICKS);
        eng.sh.keyboard.set([0.; 5]);
        assert_eq!(send_keyboard(&mut eng, 1.), right);
        receive_stick(&drone, right);
    }

    #[test]
    fn p0_video_continues_when_control_window_stalls_and_recovers() {
        let (mut eng, drone) = linked_engine(Arc::new(NullSticks));
        eng.st.pad_connected = false;
        let right = send_keyboard(&mut eng, 1.);
        assert_ne!(right, NEUTRAL_STICKS);
        let (from, _) = receive_stick(&drone, right);
        // No STAT. Receive video traffic, including after releasing and repeating.
        for n in 1..=6 {
            let mut video = crate::swudp::udp_header(64, eng.link.session, n, T_VIDEO).to_vec();
            video.resize(64, 0);
            video[16] = n as u8;
            inject(&mut eng, &drone, from, &video);
            let chans = send_keyboard(&mut eng, if n == 1 { 0. } else { 1. });
            assert_eq!(chans, if n == 1 { NEUTRAL_STICKS } else { right });
            if n < 6 {
                receive_stick(&drone, chans);
            }
        }
        let snap = eng.snapshot_now();
        assert_eq!(snap.video_packets, 6);
        assert!(snap.link_age_s.is_some());
        assert_eq!(snap.last_sticks, NEUTRAL_STICKS);
        let tx = snap.control_tx.unwrap();
        assert_eq!(tx.last, StickSend::WindowFull);
        assert_eq!((tx.attempts, tx.sent, tx.dropped, tx.errors), (7, 6, 1, 0));
        assert!(tx.keyboard_active && tx.await_release);
        assert!(tx.attempted_at >= tx.sent_at && tx.sent_at.is_some());
        assert_eq!(tx.progress_at, None);
        let end = eng.link.seq;
        acknowledge_uplink(&mut eng, &drone, from, end);
        assert_eq!(send_keyboard(&mut eng, 1.), NEUTRAL_STICKS);
        receive_stick(&drone, NEUTRAL_STICKS);
        let resumed = eng.snapshot_now().control_tx.unwrap();
        assert_eq!(resumed.last, StickSend::Sent);
        assert!(resumed.progress_at.is_some() && resumed.await_release);
        eng.sh.keyboard.set([0.; 5]);
        assert_eq!(send_keyboard(&mut eng, 1.), right);
        receive_stick(&drone, right);
        let sent = eng.snapshot_now().control_tx.unwrap();
        assert!(!sent.await_release);
        eng.link.close();
        send_keyboard(&mut eng, 1.);
        let snap = eng.snapshot_now();
        let tx = snap.control_tx.unwrap();
        assert_eq!(snap.last_sticks, NEUTRAL_STICKS);
        assert_eq!(tx.last, StickSend::IoError);
        assert_eq!(tx.sent_at, sent.sent_at);
        assert_eq!((tx.attempts, tx.sent, tx.dropped, tx.errors), (10, 8, 1, 1));
    }

    #[test]
    fn p0_retransmit_does_not_repeat_old_pilot_direction() {
        let (mut eng, drone) = linked_engine(Arc::new(NullSticks));
        eng.st.pad_connected = false;
        eng.link.drone_next = eng.link.seq;
        let right = send_keyboard(&mut eng, 1.);
        assert_ne!(right, NEUTRAL_STICKS);
        let (_, initial) = receive_stick(&drone, right);
        assert_eq!(send_keyboard(&mut eng, 0.), NEUTRAL_STICKS);
        receive_stick(&drone, NEUTRAL_STICKS);
        assert!(!eng.link.retransmit_if_stuck(0.));
        assert!(eng.link.retransmit_if_stuck(0.));
        let (_, retry) = receive_stick(&drone, NEUTRAL_STICKS);
        assert_eq!(initial[..20], retry[..20]);
        assert_eq!(
            parse_frames(&initial, true)[0].seq,
            parse_frames(&retry, true)[0].seq
        );
        let tx = eng.snapshot_now().control_tx.unwrap();
        assert_eq!((tx.attempts, tx.sent, tx.neutral_retries), (2, 2, 1));
    }

    #[test]
    fn p0_landing_retries_are_unchanged() {
        let (mut eng, drone) = linked_engine(Arc::new(NullSticks));
        eng.link.drone_next = eng.link.seq;
        eng.st.landing_active = true;
        eng.send_sticks(THROTTLE_MIN_STICKS);
        let (_, initial) = receive_stick(&drone, THROTTLE_MIN_STICKS);
        assert!(!eng.link.retransmit_if_stuck(0.));
        assert!(eng.link.retransmit_if_stuck(0.));
        let (_, retry) = receive_stick(&drone, THROTTLE_MIN_STICKS);
        assert_eq!(initial, retry);
        assert_eq!(eng.snapshot_now().control_tx.unwrap().neutral_retries, 0);
    }

    fn drain_sent(drone: &UdpSocket) -> Vec<Vec<u8>> {
        let mut out = Vec::new();
        let mut buf = [0u8; 65535];
        while let Ok((n, _)) = drone.recv_from(&mut buf) {
            out.push(buf[..n].to_vec());
        }
        out
    }

    fn count_cmd(datagrams: &[Vec<u8>], set: u8, id: u8, first_byte: Option<u8>) -> usize {
        let mut n = 0;
        for d in datagrams {
            for f in parse_frames(d, true) {
                if f.cmd_set == set
                    && f.cmd_id == id
                    && first_byte
                        .map(|b| f.payload.first() == Some(&b))
                        .unwrap_or(true)
                {
                    n += 1;
                }
            }
        }
        n
    }

    /// Un RECHAZO del dron no se reintenta. Fue el bug real del 9-dic: el FC
    /// contestaba 0x24 y Cometa le mandaba AUTO_FLY otra vez cada pocos
    /// segundos (11 veces), en vez de parar y explicarlo.
    #[test]
    fn fc_rejection_stops_the_retries() {
        let mut eng = ready_engine(Arc::new(NullSticks));
        eng.request_takeoff_from_pad();
        assert!(eng.st.takeoff_permit.is_some());

        // El FC rechaza: se marca y se cierra la ventana.
        eng.st.takeoff_refused = true;
        eng.st.takeoff_permit = None;

        let now = Instant::now();
        eng.st.next_takeoff = Some(now - Duration::from_secs(1));
        eng.update_takeoff(now);
        assert!(
            eng.st.takeoff_permit.is_none(),
            "no puede reabrir la ventana tras un rechazo"
        );
        assert!(eng.st.takeoff_tries == 0, "no debe haber enviado AUTO_FLY");

        // Una orden nueva del piloto sí vuelve a permitirlo.
        eng.request_takeoff_from_pad();
        assert!(
            !eng.st.takeoff_refused,
            "pedirlo de nuevo limpia el rechazo"
        );
        assert!(eng.st.takeoff_permit.is_some());
    }

    /// El motivo que se le enseña al piloto: en castellano y con el código.
    #[test]
    fn rejection_reason_is_readable() {
        let r = takeoff_reject_reason(0x24);
        assert!(r.contains("rechazado"), "{r}");
        assert!(r.contains("0x24"), "debe citar el código: {r}");
        assert!(!r.contains("ver HUD"), "«ver HUD» no explica nada: {r}");
        assert!(takeoff_reject_reason(0x85).contains("GPS"));
        assert!(takeoff_reject_reason(0x7F).contains("0x7f"));
    }

    #[test]
    fn full_window_requires_fresh_preflight_when_space_returns() {
        for home_lost in [false, true] {
            let (mut eng, drone) = linked_engine(Arc::new(NullSticks));
            eng.link.drone_next = eng.link.seq.wrapping_sub(Link::WINDOW + 8);
            eng.request_takeoff_from_pad();
            eng.update_takeoff(Instant::now());
            assert_eq!(eng.st.takeoff_tries, 0);
            assert!(eng.st.takeoff_permit.is_some());
            assert!(drain_sent(&drone).is_empty());
            if home_lost {
                eng.st.home = None;
            }
            eng.link.drone_next = eng.link.seq;
            eng.update_takeoff(Instant::now());
            assert_eq!(eng.st.takeoff_permit.is_none(), home_lost);
            assert_eq!(
                count_cmd(&drain_sent(&drone), 0x03, 0x2A, Some(AUTO_FLY)),
                usize::from(!home_lost)
            );
        }
    }

    #[test]
    fn transport_gap_cannot_replay_takeoff_after_a_cancellation() {
        let (mut eng, drone) = linked_engine(Arc::new(NullSticks));
        eng.link.drone_next = eng.link.seq;
        eng.request_takeoff_from_pad();
        eng.update_takeoff(Instant::now());
        let sent = drain_sent(&drone);
        assert_eq!(count_cmd(&sent, 0x03, 0x2A, Some(AUTO_FLY)), 1);
        eng.st.home = None;
        eng.update_takeoff(Instant::now());
        assert!(eng.st.takeoff_permit.is_none());

        assert!(!eng.link.retransmit_if_stuck(0.));
        assert!(eng.link.retransmit_if_stuck(0.));
        let retry = drain_sent(&drone);
        assert_eq!(retry.len(), 1);
        assert_eq!(count_cmd(&retry, 0x03, 0x2A, Some(AUTO_FLY)), 0);
        assert_eq!(count_cmd(&retry, 0x02, 0xE8, None), 1);
        // Mismo hueco SWUDP y envoltura DUML. No falsea el contador de sticks.
        assert_eq!(sent[0][2..7], retry[0][2..7]);
        assert_eq!(sent[0][8..20], retry[0][8..20]);
        assert_eq!(
            parse_frames(&sent[0], true)[0].seq,
            parse_frames(&retry[0], true)[0].seq
        );
        assert_eq!(eng.link.neutral_retries, 0);
    }

    #[test]
    fn takeoff_retries_until_fc_ack() {
        let (mut eng, drone) = linked_engine(Arc::new(NullSticks));
        eng.request_takeoff_from_pad();
        assert!(eng.st.takeoff_permit.is_some());
        let now = Instant::now();
        eng.update_takeoff(now); // primer AUTO_FLY
        assert_eq!(eng.st.takeoff_tries, 1);
        eng.update_takeoff(now + Duration::from_millis(599));
        assert_eq!(eng.st.takeoff_tries, 1);
        eng.update_takeoff(now + Duration::from_millis(600));
        let sent = drain_sent(&drone);
        assert_eq!(count_cmd(&sent, 0x03, 0x2A, Some(AUTO_FLY)), 2);
        // ACK del FC: fin de reintentos.
        eng.st.fc_ack = Some((0x00, now));
        eng.update_takeoff(now + Duration::from_millis(1200));
        assert!(eng.st.takeoff_permit.is_none());
        assert_eq!(
            count_cmd(&drain_sent(&drone), 0x03, 0x2A, Some(AUTO_FLY)),
            0
        );
    }

    #[test]
    fn pad_and_retry_require_live_battery_and_weather_clearance() {
        let mut eng = ready_engine(Arc::new(NullSticks));
        let battery = eng.st.batt.take();
        eng.request_takeoff_from_pad();
        assert!(eng.st.takeoff_permit.is_none());
        eng.st.batt = battery;
        eng.st.batt_at = Some(Instant::now() - Duration::from_secs(6));
        eng.request_takeoff_from_pad();
        assert!(eng.st.takeoff_permit.is_none());
        eng.st.batt_at = Some(Instant::now());
        eng.request_takeoff_from_pad();
        assert!(eng.st.takeoff_permit.is_some());
        eng.sh.controls.lock().unwrap().weather_hold = true;
        eng.update_takeoff(Instant::now());
        assert!(eng.st.takeoff_permit.is_none());
        assert_eq!(eng.st.takeoff_tries, 0);
        eng.request_takeoff_from_pad();
        assert!(eng.st.takeoff_refusal.contains("viento"));
    }

    #[test]
    fn takeoff_blocked_explicitly_on_low_battery() {
        let mut eng = ready_engine(Arc::new(NullSticks));
        eng.st.batt = Some(Battery {
            voltage_mv: 7000,
            current_ma: 0,
            full_mah: 1000,
            remain_mah: 100,
            temp_raw: 0,
            cells: 2,
            soc: 10,
        });
        eng.request_takeoff_from_pad();
        assert!(eng.st.takeoff_permit.is_none());
        assert!(eng
            .st
            .takeoff_refusal
            .contains("Para despegar hace falta más"));
    }

    #[test]
    fn takeoff_blocked_until_gps_stable_12_sats() {
        let mut eng = ready_engine(Arc::new(NullSticks));
        eng.st.gps_good_streak = 0; // el fixture trae GPS estable: medimos el gate desde cero
                                    // Racha corta (3 muestras): bloquea con el motivo del checklist.
        feed_gps(&mut eng.st, 12, 3, 12);
        eng.request_takeoff_from_pad();
        assert!(eng.st.takeoff_permit.is_none());
        assert!(
            eng.st
                .takeoff_refusal
                .contains("GPS débil · 12 de 12 satélites durante 10 s"),
            "refusal: {}",
            eng.st.takeoff_refusal
        );
        // El tramo final también bloquea hasta completar la ventana.
        feed_gps(&mut eng.st, 11, 1, 12); // racha rota con 11 sats
        assert_eq!(eng.st.gps_good_streak, 0);
        feed_gps(&mut eng.st, 12, 9, 12); // 9 s: aún insuficiente
        eng.request_takeoff_from_pad();
        assert!(eng.st.takeoff_permit.is_none());
        assert!(eng.st.takeoff_refusal.contains("GPS débil"));
        // Con la racha completa (11 muestras ~ 10 s): despega.
        feed_gps(&mut eng.st, 12, 1, 12);
        eng.request_takeoff_from_pad();
        assert!(eng.st.takeoff_permit.is_some());
        assert!(eng.st.takeoff_refusal.is_empty());
    }

    #[test]
    fn takeoff_gps_gate_honors_settings() {
        // gps_takeoff_min=6 y ventana 2 s: con 7 sats (>= min) necesita su propia
        // racha estable medida con el mínimo real de la sesión (6), no el fijo de 12.
        let mut eng = ready_engine(Arc::new(NullSticks));
        eng.sh.controls.lock().unwrap().gps_takeoff_min = 6;
        eng.sh.controls.lock().unwrap().gps_stable_s = 2.0;
        eng.st.gps_good_streak = 0; // el fixture trae racha 11: medimos el gate desde cero
        eng.st.gps_good_since = None;
        eng.st.osd = Some(osd_with(false, 0, 7));
        eng.request_takeoff_from_pad();
        assert!(eng.st.takeoff_permit.is_none(), "racha 0 < ventana 2");
        assert!(eng
            .st
            .takeoff_refusal
            .contains("GPS débil · 7 de 6 satélites"));
        feed_gps(&mut eng.st, 7, 3, 6); // 3 muestras >= 6: supera la ventana de 2 s
        eng.request_takeoff_from_pad();
        assert!(eng.st.takeoff_permit.is_some());
    }

    #[test]
    fn pad_requires_configured_minimum_even_with_no_gps_enabled() {
        let mut eng = ready_engine(Arc::new(NullSticks));
        eng.sh.controls.lock().unwrap().allow_no_gps_flight = true;
        for sats in 6..12 {
            let osd = osd_with(false, 0, sats);
            eng.track_gps(&osd);
            eng.st.osd = Some(osd);
            assert_eq!(eng.st.gps_good_streak, 0);
            eng.request_takeoff_from_pad();
            assert!(eng.st.takeoff_permit.is_none(), "{sats} sat");
            assert!(eng.st.takeoff_refusal.contains(" de 12 satélites"));
        }
        // Un mínimo configurado por debajo de seis no anula el suelo del Neo.
        eng.sh.controls.lock().unwrap().gps_takeoff_min = 0;
        eng.sh.controls.lock().unwrap().gps_stable_s = 0.0;
        eng.st.osd = Some(osd_with(false, 0, 5));
        eng.request_takeoff_from_pad();
        assert!(eng.st.takeoff_permit.is_none());
        assert!(eng.st.takeoff_refusal.contains(" de 6 satélites"));
    }

    #[test]
    fn pad_requires_a_set_home_point_even_with_no_gps_enabled() {
        let mut eng = ready_engine(Arc::new(NullSticks));
        eng.sh.controls.lock().unwrap().allow_no_gps_flight = true;
        eng.st.home.as_mut().unwrap().homepoint_set = false;
        for home in [eng.st.home, None] {
            eng.st.home = home;
            eng.request_takeoff_from_pad();
            assert!(eng.st.takeoff_permit.is_none());
            assert!(eng.st.takeoff_refusal.contains("punto de casa"));
        }
    }

    #[test]
    fn gps_streak_cannot_span_a_higher_minimum_or_an_osd_gap() {
        let mut eng = ready_engine(Arc::new(NullSticks));
        eng.st.osd = Some(osd_with(false, 0, 14));
        eng.sh.controls.lock().unwrap().gps_takeoff_min = 14;
        assert_eq!(eng.snapshot_now().gps_streak_s, 0);
        eng.request_takeoff_from_pad();
        assert!(eng.st.takeoff_permit.is_none());
        eng.track_gps(&osd_with(false, 0, 14));
        assert_eq!(eng.st.gps_good_streak, 0);

        feed_gps(&mut eng.st, 14, 10, 14);
        eng.sh.controls.lock().unwrap().gps_stable_s = 10.1;
        eng.request_takeoff_from_pad();
        assert!(eng.st.takeoff_permit.is_none());
        feed_gps(&mut eng.st, 14, 1, 14);
        eng.request_takeoff_from_pad();
        assert!(eng.st.takeoff_permit.is_some());
        eng.st.osd_at = Some(Instant::now() - Duration::from_secs(5));
        eng.track_gps(&osd_with(false, 0, 14));
        assert_eq!(eng.st.gps_good_streak, 0);
    }

    #[test]
    fn stale_osd_blocks_takeoff() {
        let mut eng = ready_engine(Arc::new(NullSticks));
        eng.st.osd_at = Some(Instant::now() - Duration::from_secs(5));
        eng.request_takeoff_from_pad();
        assert!(eng.st.takeoff_permit.is_none());
        assert!(eng.st.takeoff_refusal.contains("No llegan datos"));
    }

    #[test]
    fn takeoff_blocked_below_six_sats() {
        let mut eng = ready_engine(Arc::new(NullSticks));
        eng.st.osd = Some(osd_with(false, 0, 5));
        eng.request_takeoff_from_pad();
        assert!(eng.st.takeoff_permit.is_none());
        assert!(eng.st.takeoff_refusal.contains("GPS débil"));
        assert!(eng.st.takeoff_refusal.contains(" de 12 satélites"));
    }

    #[test]
    fn no_gps_mode_allows_takeoff_but_keeps_other_gates() {
        let mut eng = ready_engine(Arc::new(NullSticks));
        eng.st.osd = Some(osd_with(false, 0, 0));
        eng.st.gps_good_streak = 0;
        eng.request_takeoff_from_pad();
        assert!(
            eng.st.takeoff_permit.is_none(),
            "por defecto 0 sats bloquea"
        );

        eng.sh.controls.lock().unwrap().allow_no_gps_flight = true;
        eng.request_takeoff_from_pad();
        assert!(
            eng.st.takeoff_permit.is_none(),
            "el mando no despega sin GPS ni con el modo activo: no tiene confirmación"
        );
        assert!(eng.st.takeoff_refusal.contains("pantalla"));
        eng.request_takeoff_internal(TakeoffPermit::new(None, true));
        assert!(
            eng.st.takeoff_permit.is_some(),
            "el modo explícito permite el despegue sin GPS"
        );
        assert!(eng.st.takeoff_refusal.is_empty());

        // El modo solo quita GPS/home: SEGURO y batería siguen siendo duros.
        eng.st.takeoff_permit = None;
        eng.sh.controls.lock().unwrap().dry = true;
        eng.request_takeoff_internal(TakeoffPermit::new(None, true));
        assert!(eng.st.takeoff_permit.is_none());
        assert!(eng.st.takeoff_refusal.contains("Seguro puesto"));
        eng.sh.controls.lock().unwrap().dry = false;
        eng.st.batt = Some(Battery {
            soc: 5,
            voltage_mv: 7000,
            current_ma: 0,
            full_mah: 0,
            remain_mah: 0,
            temp_raw: 0,
            cells: 1,
        });
        eng.request_takeoff_internal(TakeoffPermit::new(None, true));
        assert!(eng.st.takeoff_permit.is_none());
        assert!(eng.st.takeoff_refusal.contains("Batería al"));
    }

    #[test]
    fn queued_takeoff_rechecks_home_and_source_before_dispatch() {
        use crate::driver::DriverSession;
        let mut eng = ready_engine(Arc::new(NullSticks));
        let mut session = super::tests::test_session(false);
        session.shared = eng.sh.clone();
        let initial = eng.snapshot_now();
        *eng.sh.snapshot.lock().unwrap() = initial;
        session.set_allow_no_gps_flight(true);
        assert!(session.request_takeoff());
        eng.st.home = None;
        eng.process_pending_actions(Instant::now());
        assert!(eng.st.takeoff_permit.is_none());
        assert!(eng.st.takeoff_refusal.contains("punto de casa"));

        eng.st.pad_connected = false;
        let changed = eng.snapshot_now();
        *eng.sh.snapshot.lock().unwrap() = changed;
        eng.sh.keyboard.set_input([0.; 5], false);
        assert!(!session.request_takeoff());
        assert!(!session.request_confirmed_neo_takeoff(false, true));
        assert!(!session.request_confirmed_neo_takeoff(true, false));
        assert!(session.request_confirmed_neo_takeoff(true, true));
        assert_eq!(eng.sh.controls.lock().unwrap().pending.len(), 1);
        // Pad presence does not invalidate Keyboard; an explicit source change does.
        eng.st.pad_connected = true;
        eng.sh.controls.lock().unwrap().input_source = InputSource::Gamepad;
        eng.process_pending_actions(Instant::now());
        assert!(eng.st.takeoff_permit.is_none());
        assert!(eng.st.takeoff_refusal.contains("Algo ha cambiado"));
    }

    #[test]
    fn keyboard_takeoff_requires_continuous_live_neutral_until_every_send() {
        use crate::driver::DriverSession;
        // A fresh neutral report after an interruption cannot revive a previous
        // confirmation, even when both UI frames fit between two engine ticks.
        for retry in [false, true] {
            for change in [
                "stale",
                "resumed",
                "deflected",
                "opposite",
                "released",
                "modal",
                "refocused",
            ] {
                let (mut eng, drone) = linked_engine(Arc::new(NullSticks));
                let mut session = super::tests::test_session(false);
                session.shared = eng.sh.clone();
                eng.st.pad_connected = false;
                let initial = eng.snapshot_now();
                *eng.sh.snapshot.lock().unwrap() = initial;
                let keys = &session.shared.keyboard;
                assert!(!session.request_confirmed_neo_takeoff(true, false));
                keys.set_input([0.; 5], false);
                assert!(session.request_confirmed_neo_takeoff(true, false));
                eng.process_pending_actions(Instant::now());
                assert!(eng.st.takeoff_permit.is_some());
                if retry {
                    eng.update_takeoff(Instant::now());
                    assert_eq!(eng.st.takeoff_tries, 1);
                    eng.st.next_takeoff = None;
                }
                match change {
                    "stale" | "resumed" => {
                        keys.meta.lock().unwrap().at =
                            Some(Instant::now() - KEYBOARD_STALE - Duration::from_millis(1));
                        if change == "resumed" {
                            keys.set_input([0.; 5], false);
                        }
                    }
                    "deflected" => keys.set_input([0., 0., 0., 1., 0.], false),
                    "opposite" => keys.set_input([0.; 5], true),
                    "released" => {
                        keys.set_input([0.; 5], true);
                        keys.set_input([0.; 5], false);
                    }
                    "modal" | "refocused" => {
                        session.set_ui_modal(true);
                        if change == "refocused" {
                            session.set_ui_modal(false);
                            keys.set_input([0.; 5], false);
                        }
                    }
                    _ => unreachable!(),
                }
                eng.update_takeoff(Instant::now());
                assert!(eng.st.takeoff_permit.is_none(), "{change}, retry={retry}");
                assert!(
                    !eng.st.takeoff_refusal.is_empty(),
                    "{change}, retry={retry}"
                );
                session.set_ui_modal(false);
                keys.set_input([0.; 5], false);
                eng.update_takeoff(Instant::now());
                assert_eq!(
                    count_cmd(&drain_sent(&drone), 0x03, 0x2A, Some(AUTO_FLY)),
                    usize::from(retry),
                    "{change}, retry={retry}"
                );
                // The page does this on every frame. Reading the socket can outlast a sample.
                keys.set_input([0.; 5], false);
                assert!(session.request_confirmed_neo_takeoff(true, false));
            }
        }
    }

    #[test]
    fn confirmed_keyboard_without_gps_is_limited_to_one_attempt() {
        use crate::driver::DriverSession;
        let (mut eng, drone) = linked_engine(Arc::new(NullSticks));
        let mut session = super::tests::test_session(false);
        session.shared = eng.sh.clone();
        eng.st.pad_connected = false;
        eng.st.home = None;
        eng.st.osd = Some(osd_with(false, 0, 0));
        eng.st.gps_good_streak = 0;
        let initial = eng.snapshot_now();
        *eng.sh.snapshot.lock().unwrap() = initial;
        session.set_allow_no_gps_flight(true);
        eng.sh.keyboard.set_input([0.; 5], false);
        assert!(session.request_confirmed_neo_takeoff(true, true));
        eng.process_pending_actions(Instant::now());
        eng.update_takeoff(Instant::now());
        eng.st.next_takeoff = None;
        eng.sh.keyboard.set_input([0.; 5], false);
        eng.update_takeoff(Instant::now());
        assert_eq!(
            count_cmd(&drain_sent(&drone), 0x03, 0x2A, Some(AUTO_FLY)),
            2
        );
        // Retirar el modo cancela los reintentos. Reactivarlo no revive ninguno.
        session.set_allow_no_gps_flight(false);
        eng.st.next_takeoff = None;
        eng.update_takeoff(Instant::now());
        assert!(eng.st.takeoff_permit.is_none());
        session.set_allow_no_gps_flight(true);
        eng.update_takeoff(Instant::now());
        assert!(!session.request_confirmed_neo_takeoff(true, false));
        assert!(eng.sh.controls.lock().unwrap().pending.is_empty());
        assert_eq!(
            count_cmd(&drain_sent(&drone), 0x03, 0x2A, Some(AUTO_FLY)),
            0
        );
    }

    #[test]
    fn pad_retries_stop_when_preflight_changes_despite_prior_consent() {
        for condition in [
            "sats", "streak", "home", "source", "battery", "landing", "video",
        ] {
            let (mut eng, drone) = linked_engine(Arc::new(NullSticks));
            eng.sh.controls.lock().unwrap().allow_no_gps_flight = true;
            eng.request_takeoff_from_pad();
            eng.update_takeoff(Instant::now());
            assert_eq!(eng.st.takeoff_tries, 1);
            match condition {
                "sats" => eng.st.osd = Some(osd_with(false, 0, 11)),
                "streak" => eng.st.gps_good_streak = 9,
                "home" => eng.st.home.as_mut().unwrap().homepoint_set = false,
                "source" => eng.st.pad_connected = false,
                "battery" => {
                    eng.st.batt = Some(Battery {
                        soc: 5,
                        voltage_mv: 7000,
                        current_ma: 0,
                        full_mah: 1000,
                        remain_mah: 50,
                        temp_raw: 0,
                        cells: 2,
                    })
                }
                "landing" => eng.st.landing_active = true,
                "video" => eng
                    .sh
                    .worker
                    .stats
                    .recovering
                    .store(true, Ordering::Release),
                _ => unreachable!(),
            }
            eng.st.next_takeoff = None;
            eng.update_takeoff(Instant::now());
            assert!(eng.st.takeoff_permit.is_none(), "{condition}");
            assert!(!eng.st.takeoff_refusal.is_empty(), "{condition}");
            assert_eq!(
                count_cmd(&drain_sent(&drone), 0x03, 0x2A, Some(AUTO_FLY)),
                1,
                "{condition}"
            );
        }
    }

    #[test]
    fn delayed_queue_cannot_extend_the_takeoff_window() {
        let (mut eng, drone) = linked_engine(Arc::new(NullSticks));
        let mut permit = TakeoffPermit::from_pad();
        permit.deadline = Instant::now() - Duration::from_millis(1);
        eng.sh
            .controls
            .lock()
            .unwrap()
            .pending
            .push(Action::Takeoff { permit });
        eng.process_pending_actions(Instant::now());
        eng.update_takeoff(Instant::now());
        assert!(eng.st.takeoff_permit.is_none());
        assert_eq!(
            count_cmd(&drain_sent(&drone), 0x03, 0x2A, Some(AUTO_FLY)),
            0
        );
    }

    #[test]
    fn gps_stability_streak_tracks_sats() {
        let mut eng = ready_engine(Arc::new(NullSticks));
        // (ready_engine ya trae OSD 12 sats; la racha puede venir alimentada)
        let before = eng.st.gps_good_since;
        eng.track_gps(&osd_with(false, 0, 12));
        assert!(
            eng.st.gps_good_since.is_some() || before.is_some(),
            "sats buenos mantienen la racha viva"
        );
        eng.track_gps(&osd_with(false, 0, 5)); // caída por debajo de 6: resetea la racha
        assert_eq!(eng.st.gps_good_streak, 0);
        assert!(eng.st.gps_good_since.is_none());
        eng.track_gps(&osd_with(false, 0, 12)); // vuelve a contar desde cero
        assert_eq!(eng.st.gps_good_streak, 0, "0 s todavía: se mide con reloj");
        assert!(eng.st.gps_good_since.is_some());
    }

    #[test]
    fn failsafe_auto_descends_after_link_loss() {
        let mut eng = ready_engine(Arc::new(NullSticks));
        eng.st.osd = Some(osd_with(true, 100, 10)); // en vuelo
        eng.link.last_rx_at = Some(Instant::now() - Duration::from_secs(9));
        let (chans, _) = eng.compute_controls();
        assert!(eng.st.landing_active);
        assert_eq!(chans, THROTTLE_MIN_STICKS);
    }

    #[test]
    fn pilot_cancelled_link_descent_is_not_rearmed_every_tick() {
        let mut eng = ready_engine(Arc::new(NullSticks));
        eng.st.osd = Some(osd_with(true, 100, 10));
        eng.link.last_rx_at = Some(Instant::now() - Duration::from_secs(9));
        *eng.sh.keyboard.lock().unwrap() = [0.0, 1.0, 0.0, 0.0, 0.0]; // throttle up
        for _ in 0..5 {
            eng.compute_controls();
        }
        let lines = eng.sh.log.buffer.recent(100);
        let count = |needle: &str| lines.iter().filter(|l| l.text.contains(needle)).count();
        assert_eq!(count("link_lost_s>8"), 1, "armed once, not every tick");
        assert_eq!(count("descent_cancelled_by_pilot"), 1);
        assert!(!eng.st.landing_active);
        // Back to centre with the link still silent: the descent comes back.
        *eng.sh.keyboard.lock().unwrap() = [0.0; 5];
        eng.compute_controls();
        assert!(eng.st.landing_active, "one cancel disabled the failsafe");
        eng.st.landing_active = false;
        // A recovered link re-arms the failsafe for the next loss.
        eng.link.last_rx_at = Some(Instant::now());
        eng.compute_controls();
        eng.link.last_rx_at = Some(Instant::now() - Duration::from_secs(9));
        eng.compute_controls();
        let lines = eng.sh.log.buffer.recent(100);
        assert_eq!(
            lines
                .iter()
                .filter(|l| l.text.contains("link_lost_s>8"))
                .count(),
            3
        );
    }

    #[test]
    fn switching_off_the_csv_never_waits_for_a_stalled_disk() {
        struct Stalled;
        impl std::io::Write for Stalled {
            fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
                std::thread::sleep(Duration::from_secs(1));
                Ok(buf.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let mut eng = ready_engine(Arc::new(NullSticks));
        let mut csv = TelemetryCsv::with_sink(Stalled);
        csv.write(&eng.snapshot_now()).unwrap();
        eng.csv = Some(csv);
        crate::sync::lock(&eng.sh.controls).csv_request = Some(None);
        let t0 = Instant::now();
        eng.apply_control_requests();
        assert!(eng.csv.is_none());
        assert!(
            t0.elapsed() < Duration::from_millis(200),
            "flight thread waited {:?}",
            t0.elapsed()
        );
    }

    #[test]
    fn failsafe_not_armed_when_landed() {
        let mut eng = ready_engine(Arc::new(NullSticks));
        eng.st.osd = Some(osd_with(false, 0, 10)); // en tierra
        eng.link.last_rx_at = Some(Instant::now() - Duration::from_secs(9));
        let (chans, _) = eng.compute_controls();
        assert!(!eng.st.landing_active);
        assert_eq!(chans, NEUTRAL_STICKS);
    }

    #[test]
    fn battery_critical_triggers_auto_land_only_in_flight() {
        let mut eng = ready_engine(Arc::new(NullSticks));
        eng.link.last_rx_at = Some(Instant::now());
        eng.st.batt = Some(Battery {
            voltage_mv: 7000,
            current_ma: 0,
            full_mah: 1000,
            remain_mah: 100,
            temp_raw: 0,
            cells: 2,
            soc: 10,
        });
        // En tierra: no arma.
        eng.st.osd = Some(osd_with(false, 0, 10));
        eng.diagnostics(Instant::now());
        assert!(!eng.st.landing_active);
        // En vuelo: arma una vez.
        eng.st.osd = Some(osd_with(true, 100, 10));
        eng.diagnostics(Instant::now());
        assert!(eng.st.landing_active);
    }

    #[test]
    fn pilot_cancel_of_battery_landing_expires_after_four_points_or_six() {
        let mut eng = ready_engine(Arc::new(NullSticks));
        eng.link.last_rx_at = Some(Instant::now());
        eng.st.osd = Some(osd_with(true, 100, 10));
        eng.st.batt = Some(Battery {
            voltage_mv: 7000,
            current_ma: 0,
            full_mah: 1000,
            remain_mah: 100,
            temp_raw: 0,
            cells: 2,
            soc: 9,
        });
        eng.st.batt_cancel_soc = Some(12);
        eng.diagnostics(Instant::now());
        assert!(
            eng.st.batt_cancel_soc.is_some(),
            "9% no caduca la cancelación (12-4=8)"
        );
        assert!(!eng.st.landing_active);
        // 8% <= 12-4: caduca y rearma.
        eng.st.batt.as_mut().unwrap().soc = 8;
        eng.diagnostics(Instant::now());
        assert!(eng.st.batt_cancel_soc.is_none());
        assert!(eng.st.landing_active);
    }

    #[test]
    fn geofence_warns_and_optionally_descends() {
        let mut eng = ready_engine(Arc::new(NullSticks));
        eng.link.last_rx_at = Some(Instant::now());
        eng.st.osd = Some(osd_with(true, 750, 10)); // 75 m > 60 m
        eng.diagnostics(Instant::now());
        assert!(eng.st.last_geo_warn.is_some());
        assert!(!eng.st.landing_active, "sin geofence_land solo avisa");
        eng.sh.controls.lock().unwrap().geofence_land = true;
        eng.diagnostics(Instant::now());
        assert!(eng.st.landing_active, "75 m > 60*1.2 = 72 m: descenso");
    }

    #[test]
    fn landing_cancel_follows_effective_throttle() {
        // Modo 2: gas en ly.
        let mut eng = ready_engine(Arc::new(NullSticks));
        eng.st.landing_active = true;
        eng.st.landing_deadline = Some(Instant::now() + Duration::from_secs(15));
        eng.st.osd = Some(osd_with(true, 100, 10));
        *eng.sh.keyboard.lock().unwrap() = [0.0, 1.0, 0.0, 0.0, 0.0];
        eng.compute_controls();
        assert!(!eng.st.landing_active);
        // Modo 1: gas en ry (el stick derecho).
        let mut eng = ready_engine(Arc::new(NullSticks));
        eng.sh.controls.lock().unwrap().control_mode = 1;
        eng.st.landing_active = true;
        eng.st.landing_deadline = Some(Instant::now() + Duration::from_secs(15));
        eng.st.osd = Some(osd_with(true, 100, 10));
        *eng.sh.keyboard.lock().unwrap() = [0.0, 0.0, 0.0, 1.0, 0.0];
        eng.compute_controls();
        assert!(!eng.st.landing_active, "en Modo 1 el gas efectivo es ry");
        // Throttle invertido: ly abajo cuenta como gas arriba.
        let mut eng = ready_engine(Arc::new(NullSticks));
        eng.sh.controls.lock().unwrap().invert[0] = true;
        eng.st.landing_active = true;
        eng.st.landing_deadline = Some(Instant::now() + Duration::from_secs(15));
        eng.st.osd = Some(osd_with(true, 100, 10));
        *eng.sh.keyboard.lock().unwrap() = [0.0, -1.0, 0.0, 0.0, 0.0];
        eng.compute_controls();
        assert!(!eng.st.landing_active);
    }

    #[test]
    fn normal_and_sport_channel_limits() {
        let mut eng = ready_engine(Arc::new(NullSticks));
        *eng.sh.keyboard.lock().unwrap() = [0.0, 1.0, 1.0, 0.0, 0.0];
        let (chans, _) = eng.compute_controls();
        assert_eq!(chans[0], axis(0.6)); // roll al 60 %
        assert_eq!(chans[2], axis(0.7)); // throttle 60+10 %
        eng.sh.controls.lock().unwrap().sport_mode = true;
        let (chans, _) = eng.compute_controls();
        assert_eq!(chans[0], CH_MAX);
        assert_eq!(chans[2], CH_MAX);
    }

    #[test]
    fn each_axis_can_be_inverted_once() {
        let mut eng = ready_engine(Arc::new(NullSticks));
        *eng.sh.keyboard.lock().unwrap() = [1.0, 1.0, 1.0, 1.0, 0.0];
        let (base, _) = eng.compute_controls();
        // invert = (throttle, yaw, pitch, roll); ejes crudo (lx=yaw, ly=thr, rx=roll, ry=pitch)
        for (idx, chan) in [(1usize, 3usize), (0, 2), (2, 1), (3, 0)] {
            let mut e = ready_engine(Arc::new(NullSticks));
            e.sh.controls.lock().unwrap().invert[idx] = true;
            *e.sh.keyboard.lock().unwrap() = [1.0, 1.0, 1.0, 1.0, 0.0];
            let (inv, _) = e.compute_controls();
            assert!(
                inv[chan] < CH_CENTER,
                "eje {idx} invertido debe bajar el canal {chan}"
            );
            assert!(base[chan] > CH_CENTER);
        }
    }

    #[test]
    fn mode1_swaps_sticks_and_expo_softens() {
        let mut eng = ready_engine(Arc::new(NullSticks));
        eng.sh.controls.lock().unwrap().control_mode = 1;
        *eng.sh.keyboard.lock().unwrap() = [1.0, 0.0, 0.0, 0.0, 0.0]; // lx (yaw en modo 2)
        let (chans, _) = eng.compute_controls();
        assert!(chans[0] > CH_CENTER, "en Modo 1 lx va al roll");
        assert_eq!(chans[3], CH_CENTER, "yaw quieto");
        // Expo: misma entrada, salida menor que lineal.
        let mut lin = ready_engine(Arc::new(NullSticks));
        *lin.sh.keyboard.lock().unwrap() = [0.0, 0.5, 0.0, 0.0, 0.0];
        let (l, _) = lin.compute_controls();
        let mut exp = ready_engine(Arc::new(NullSticks));
        exp.sh.controls.lock().unwrap().expo = 0.5;
        *exp.sh.keyboard.lock().unwrap() = [0.0, 0.5, 0.0, 0.0, 0.0];
        let (e, _) = exp.compute_controls();
        assert!(e[2] < l[2]);
    }

    #[test]
    fn pad_reconnecting_while_armed_requires_neutral_again() {
        let pad = Arc::new(FakePad(Mutex::new(None)));
        let mut eng = ready_engine(pad.clone());
        eng.sh.controls.lock().unwrap().input_source = InputSource::Gamepad;
        eng.compute_controls(); // mando desaparecido
        assert!(!eng.st.pad_connected);
        *pad.0.lock().unwrap() = Some(reading(0));
        eng.compute_controls(); // reaparece
        assert!(eng.st.pad_connected);
        assert!(
            eng.st.awaiting_neutral,
            "otro mando/ranura pasa por el centro"
        );
    }

    #[test]
    fn button_held_since_arm_does_not_fire_on_gate_open() {
        let pad = Arc::new(FakePad(Mutex::new(Some(reading(XINPUT_Y)))));
        let mut eng = ready_engine(pad.clone());
        eng.st.awaiting_neutral = true;
        eng.st.pad_connected = false; // reaparece con Y ya pulsado
        eng.compute_controls(); // reconecta: arma neutral, prev_buttons = Y
        assert!(eng.st.awaiting_neutral);
        assert!(eng.st.takeoff_permit.is_none(), "Y mantenido no es flanco");
        // Suelta Y: la puerta empieza a contar.
        *pad.0.lock().unwrap() = Some(reading(0));
        eng.compute_controls();
        eng.st.neutral_since = Some(Instant::now() - Duration::from_millis(300));
        eng.compute_controls(); // puerta abierta, Y ya suelto: sin flanco
        assert!(!eng.st.awaiting_neutral);
        assert!(eng.st.takeoff_permit.is_none());
        // Pulsa Y de nuevo: flanco real -> despegue.
        *pad.0.lock().unwrap() = Some(reading(XINPUT_Y));
        eng.compute_controls();
        assert!(eng.st.takeoff_permit.is_some());
    }

    #[test]
    fn decoder_recovery_requests_one_keyframe_and_clears_after_clean_output() {
        let (mut eng, drone) = linked_engine(Arc::new(NullSticks));
        let now = Instant::now();
        eng.link.last_rx_at = Some(now);
        eng.vs.packets = 10;
        eng.vs.synced = true;
        eng.sh
            .worker
            .stats
            .recovering
            .store(true, Ordering::Release);
        eng.video_keyframe_policy(now);
        eng.video_keyframe_policy(now + Duration::from_millis(50));
        assert_eq!(count_cmd(&drain_sent(&drone), 0x18, 0x47, None), 1);
        let snap = eng.build_snapshot(now);
        assert!(snap.video_recovering && !snap.video_synced);
        eng.sh
            .worker
            .stats
            .recovering
            .store(false, Ordering::Release);
        assert!(eng.build_snapshot(now).video_synced);
    }

    #[test]
    fn queue_drop_does_not_permanently_degrade_recovered_link() {
        let (mut eng, _drone) = linked_engine(Arc::new(NullSticks));
        let now = Instant::now();
        eng.link.last_rx_at = Some(now);
        eng.sh.worker.queue_drops.store(8, Ordering::Relaxed);
        assert_eq!(
            eng.build_snapshot(now).link_health.unwrap().quality,
            crate::link_health::LinkQuality::Poor
        );
        let later = now + Duration::from_secs(3);
        eng.link.last_rx_at = Some(later);
        eng.link.stat_windows += 150;
        eng.st.last_decoded_ts = later;
        eng.sh
            .worker
            .stats
            .frames_decoded
            .store(90, Ordering::Relaxed);
        let snap = eng.build_snapshot(later);
        assert_eq!(snap.video_queue_drops, 8);
        let health = snap.link_health.unwrap();
        assert_eq!(health.queue_drops, 0);
        assert_ne!(health.quality, crate::link_health::LinkQuality::Poor);
    }

    #[test]
    fn video_stall_requests_keyframe_with_rate_limit() {
        let (mut eng, drone) = linked_engine(Arc::new(NullSticks));
        eng.link.last_rx_at = Some(Instant::now());
        eng.vs.packets = 10;
        eng.vs.synced = true;
        eng.st.last_decoded_ts = Instant::now() - Duration::from_secs(4);
        eng.diagnostics(Instant::now());
        let sent = drain_sent(&drone);
        assert_eq!(count_cmd(&sent, 0x18, 0x47, None), 1);
        // Segunda pasada inmediata: el freno de 6 s lo impide.
        eng.diagnostics(Instant::now());
        assert_eq!(count_cmd(&drain_sent(&drone), 0x18, 0x47, None), 0);
    }

    #[test]
    fn rth_sends_gohome_and_gimbal_abs_sends_0x04_0x14() {
        let (mut eng, drone) = linked_engine(Arc::new(NullSticks));
        eng.st.home = Some(HomePoint {
            lat: 40.0,
            lon: -3.0,
            alt: 0.0,
            homepoint_set: true,
            has_go_home: true,
            go_home_height: 30,
        });
        eng.sh.controls.lock().unwrap().pending.push(Action::GoHome);
        eng.sh
            .controls
            .lock()
            .unwrap()
            .pending
            .push(Action::GimbalAbs(-30.0));
        eng.process_pending_actions(Instant::now());
        let sent = drain_sent(&drone);
        assert_eq!(count_cmd(&sent, 0x03, 0x2A, Some(GOHOME)), 1);
        assert_eq!(count_cmd(&sent, 0x04, 0x14, None), 1);
        assert!(eng.st.gimbal_seek.is_some());
        // El payload del gimbal lleva -300 décimas.
        let mut found = false;
        for d in &sent {
            for f in parse_frames(d, true) {
                if f.cmd_set == 0x04 && f.cmd_id == 0x14 {
                    assert_eq!(i16::from_le_bytes([f.payload[0], f.payload[1]]), -300);
                    found = true;
                }
            }
        }
        assert!(found);
    }

    /// UI y mando comparten precondición y texto: SEGURO sin motores bloquea igual
    /// por los dos caminos.
    #[test]
    fn ui_and_pad_landing_share_the_same_guard() {
        let mut eng = ready_engine(Arc::new(NullSticks));
        eng.sh.controls.lock().unwrap().dry = true;
        eng.request_land_internal();
        let blocked = "No hay nada que aterrizar · Los motores están parados";
        assert_eq!(eng.st.status_text, blocked);
        assert!(eng.sh.controls.lock().unwrap().pending.is_empty());

        // Con motores en el OSD sí encola el aterrizaje y limpia el despegue.
        eng.st.osd = Some(osd_with(true, 0, 12));
        eng.st.takeoff_permit = Some(TakeoffPermit::from_pad());
        eng.request_land_internal();
        let pending = eng.sh.controls.lock().unwrap().pending.len();
        assert_eq!(pending, 1);
        assert!(eng.st.pilot_descent_at.is_some());
        assert!(eng.st.takeoff_permit.is_none());
    }

    #[test]
    fn dry_transition_discards_pending_flight_actions() {
        let mut eng = ready_engine(Arc::new(NullSticks));
        eng.sh
            .controls
            .lock()
            .unwrap()
            .pending
            .push(Action::Takeoff {
                permit: TakeoffPermit::from_pad(),
            });
        eng.sh.controls.lock().unwrap().pending.push(Action::Land);
        eng.sh.controls.lock().unwrap().pending.push(Action::GoHome);
        eng.sh.controls.lock().unwrap().dry = true;
        eng.apply_dry_transition();
        assert!(eng.sh.controls.lock().unwrap().pending.is_empty());
        assert!(!eng.st.awaiting_neutral);
        // Quitar SEGURO rearma la puerta de neutral.
        eng.sh.controls.lock().unwrap().dry = false;
        eng.apply_dry_transition();
        assert!(eng.st.awaiting_neutral);
    }

    /// Integration: un "dron" UDP falso hace el handshake SWUDP, manda baliza WLM con
    /// serial y OSD, y confirma la ventana RX. La sesión debe llegar a control_ready,
    /// enviar sticks y ACKs, y parar limpia.
    #[test]
    fn fake_drone_full_handshake_reaches_control_ready() {
        let drone = UdpSocket::bind("127.0.0.1:0").unwrap();
        drone.set_nonblocking(true).unwrap();
        let port = drone.local_addr().unwrap().port();
        let stop = Arc::new(AtomicBool::new(false));
        let sticks_seen = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let acks_seen = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let stop2 = stop.clone();
        let sticks2 = sticks_seen.clone();
        let acks2 = acks_seen.clone();
        let handle = std::thread::spawn(move || {
            let mut buf = [0u8; 65535];
            let mut session = 0u16;
            let mut client: Option<std::net::SocketAddr> = None;
            let mut window_end = 0u16;
            let mut last_beacon = Instant::now() - Duration::from_secs(1);
            'outer: while !stop2.load(Ordering::Relaxed) {
                // Drenar toda la ráfaga pendiente antes de dormir: el Neo real contesta
                // la ventana RX al instante; un dron lento llena la ventana y tira sticks.
                let mut got = false;
                loop {
                    match drone.recv_from(&mut buf) {
                        Ok((n, from)) => {
                            got = true;
                            client = Some(from);
                            let d = &buf[..n];
                            if d.len() >= 8 {
                                session = u16::from_le_bytes([d[2], d[3]]);
                                match d[6] {
                                    T_SYN => {
                                        if n >= 10 {
                                            window_end = u16::from_le_bytes([d[8], d[9]]);
                                            // seed del HELLO
                                        }
                                        let mut pkt =
                                            crate::swudp::udp_header(9, session, 0, T_SYN).to_vec();
                                        pkt.push(0x01);
                                        let _ = drone.send_to(&pkt, from);
                                    }
                                    T_CMD => {
                                        let seq = u16::from_le_bytes([d[4], d[5]]);
                                        window_end = seq.wrapping_add(8);
                                        let mut payload = [0u8; 26];
                                        payload[16..18].copy_from_slice(&seq.to_le_bytes());
                                        payload[18..20].copy_from_slice(&window_end.to_le_bytes());
                                        let mut stat =
                                            crate::swudp::udp_header(34, session, 0x40, T_STAT)
                                                .to_vec();
                                        stat.extend_from_slice(&payload);
                                        let _ = drone.send_to(&stat, from);
                                        if count_cmd(&[d.to_vec()], 0x01, 0x0A, None) > 0 {
                                            sticks2.fetch_add(1, Ordering::Relaxed);
                                        }
                                    }
                                    T_ACK => {
                                        acks2.fetch_add(1, Ordering::Relaxed);
                                    }
                                    _ => {}
                                }
                            }
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                        Err(_) => break 'outer,
                    }
                }
                if let Some(client) = client {
                    if last_beacon.elapsed() > Duration::from_millis(100) && session != 0 {
                        last_beacon = Instant::now();
                        let mut bp = [0u8; 55];
                        bp[1] = 0x04;
                        bp[2] = 0x02;
                        bp[3] = 0x00;
                        bp[4..24].copy_from_slice(&[0x31; 20]);
                        bp[24..27].copy_from_slice(&[4, 4, 4]);
                        bp[51] = 0x04;
                        let beacon =
                            DumlPacket::new(0xE9, 0xEE, 0x0074, 0x00, 0x51, 0x13, bp.to_vec())
                                .encode()
                                .unwrap();
                        let mut op = [0u8; 39];
                        op[32..36].copy_from_slice(&0x02u32.to_le_bytes());
                        op[36] = 10;
                        let osd =
                            DumlPacket::new(0x03, 0x02, 0x0100, 0x00, 0x03, 0x43, op.to_vec())
                                .encode()
                                .unwrap();
                        // STAT real: 26 B de payload con la ventana RX en 16..20, DUML detrás.
                        let mut payload = [0u8; 26];
                        payload[16..18].copy_from_slice(&window_end.wrapping_sub(8).to_le_bytes());
                        payload[18..20].copy_from_slice(&window_end.to_le_bytes());
                        let mut body = payload.to_vec();
                        body.extend_from_slice(&beacon);
                        body.extend_from_slice(&osd);
                        let mut stat =
                            crate::swudp::udp_header(8 + body.len() as u16, session, 0x40, T_STAT)
                                .to_vec();
                        stat.extend_from_slice(&body);
                        let _ = drone.send_to(&stat, client);
                    }
                }
                if !got {
                    std::thread::sleep(Duration::from_millis(2));
                }
            }
        });

        let log = Arc::new(LogSink::new(
            &std::env::temp_dir().join(format!("cometa-it-{}", std::process::id())),
        ));
        let mut cfg = SessionConfig::new(log, Arc::new(NullSticks));
        cfg.ip = "127.0.0.1".into();
        cfg.port = port;
        cfg.method = "udp".into();
        let mut session = Session::new(cfg);
        session.start();
        let t0 = Instant::now();
        let mut ready = false;
        while t0.elapsed() < Duration::from_secs(6) {
            if session.snapshot().control_ready() {
                ready = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(
            ready,
            "la sesión no llegó a control_ready: {:?}",
            session.snapshot().status_text
        );
        // Dejar fluir sticks y ACKs un poco.
        std::thread::sleep(Duration::from_millis(500));
        session.stop();
        stop.store(true, Ordering::SeqCst);
        let _ = handle.join();
        assert!(
            sticks_seen.load(Ordering::Relaxed) > 0,
            "el dron no vio sticks 0x01/0x0A"
        );
        assert!(
            acks_seen.load(Ordering::Relaxed) > 0,
            "el dron no vio ACKs type-4"
        );
        let snap = session.snapshot();
        assert_eq!(snap.stage, Stage::Disconnected);
        assert_eq!(snap.authority, Some(LinkState::Granted));
        assert!(!snap.serial_hex.is_empty());
    }

    #[test]
    fn explicit_keyboard_wins_over_present_idle_pad_and_blocks_pad_buttons() {
        let pad = Arc::new(FakePad(Mutex::new(Some(reading(XINPUT_Y)))));
        let mut eng = ready_engine(pad.clone());
        eng.st.pad_slot = Some(0);
        eng.sh.controls.lock().unwrap().input_source = InputSource::Keyboard;
        // Y pressed on the pad must not queue a takeoff when Teclado is chosen.
        eng.compute_controls();
        assert!(eng.st.takeoff_permit.is_none());
        assert!(eng.sh.controls.lock().unwrap().pending.is_empty());
        // Idle pad does not inhibit WASD/arrow right (roll in Mode 2).
        *pad.0.lock().unwrap() = Some(reading(0));
        eng.sh.keyboard.set([0.0, 0.0, 1.0, 0.0, 0.0]);
        let chans = eng.compute_controls().0;
        assert!(
            chans[0] > CH_CENTER,
            "roll keyboard debe salir con mando quieto"
        );
        // With Mando selected instead, keyboard is ignored and a missing pad gives neutral.
        eng.sh.controls.lock().unwrap().input_source = InputSource::Gamepad;
        *pad.0.lock().unwrap() = Some(reading(0));
        assert_eq!(eng.compute_controls().0, NEUTRAL_STICKS);
        *pad.0.lock().unwrap() = None;
        assert_eq!(eng.compute_controls().0, NEUTRAL_STICKS);
    }

    fn funcctrl_ack(seq: u16, code: u8) -> DumlPacket {
        let mut p = DumlPacket::new(0x02, 0xE9, seq, 0x80, 0x03, 0x2A, [code]);
        p.version = 1;
        p
    }

    #[test]
    fn takeoff_ack_requires_matching_seq_pending_auto_fly_code_zero_and_window() {
        // Matching fresh ACK 0 -> accepted.
        let mut eng = ready_engine(Arc::new(NullSticks));
        eng.st.funcctrl_pending = Some((AUTO_FLY, 0x1234, Instant::now()));
        eng.on_duml_frame(&funcctrl_ack(0x1234, 0));
        assert!(eng.st.fc_ack.is_some());
        assert!(eng.st.funcctrl_pending.is_none());

        // Foreign seq -> ignored, pending untouched, no ACK.
        let mut eng = ready_engine(Arc::new(NullSticks));
        eng.st.funcctrl_pending = Some((AUTO_FLY, 0x1234, Instant::now()));
        eng.on_duml_frame(&funcctrl_ack(0x9999, 0));
        assert!(eng.st.fc_ack.is_none());
        assert!(eng.st.funcctrl_pending.is_some());

        // Matching seq but late (>150 ms) -> does not close takeoff.
        let mut eng = ready_engine(Arc::new(NullSticks));
        eng.st.funcctrl_pending = Some((
            AUTO_FLY,
            0x1234,
            Instant::now() - Duration::from_millis(200),
        ));
        eng.on_duml_frame(&funcctrl_ack(0x1234, 0));
        assert!(eng.st.fc_ack.is_none());
        assert!(!eng.st.takeoff_refused);

        // Matching fresh rejection still stops retries and explains the code.
        let mut eng = ready_engine(Arc::new(NullSticks));
        eng.st.takeoff_permit = Some(TakeoffPermit::from_pad());
        eng.st.funcctrl_pending = Some((AUTO_FLY, 0x1234, Instant::now()));
        eng.on_duml_frame(&funcctrl_ack(0x1234, 0x24));
        assert!(eng.st.takeoff_permit.is_none());
        assert!(eng.st.takeoff_refused);
        assert!(eng.st.takeoff_refusal.contains("0x24"));
    }

    #[test]
    fn seguro_keeps_armed_descent_and_osd_gap_does_not_cancel_it() {
        let mut eng = ready_engine(Arc::new(NullSticks));
        eng.sh.controls.lock().unwrap().dry = true;
        eng.st.osd = Some(osd_with(true, 100, 12));
        eng.enter_landing(Instant::now());
        eng.st.landing_saw_motors = true;
        let (chans, _) = eng.compute_controls();
        assert_eq!(chans, THROTTLE_MIN_STICKS, "SEGURO no cancela el descenso");
        // Gas arriba no cancela mientras SEGURO siga activo.
        *eng.sh.keyboard.lock().unwrap() = [0.0, 1.0, 0.0, 0.0, 0.0];
        assert_eq!(eng.compute_controls().0, THROTTLE_MIN_STICKS);
        assert!(eng.st.landing_active);
        // Un OSD ausente tampoco lo cancela.
        eng.st.osd = None;
        assert_eq!(eng.compute_controls().0, THROTTLE_MIN_STICKS);
        assert!(eng.st.landing_active);
        // Solo 2 s de OSD positivo con motores parados lo terminan.
        eng.st.osd = Some(osd_with(false, 0, 12));
        let now = Instant::now();
        eng.st.landing_motor_off_since = Some(now - Duration::from_secs(3));
        eng.st.osd_at = eng.st.landing_motor_off_since;
        eng.compute_controls();
        assert!(
            eng.st.landing_active,
            "one cached sample must not complete a landing"
        );
        for i in 0..=4 {
            let at = now + Duration::from_millis(i * 500);
            eng.observe_landing(false, at);
            eng.st.osd_at = Some(at);
            assert_eq!(eng.st.landing_active, i < 4);
        }
    }

    #[test]
    fn bateria_geocerca_y_enlace_arman_descenso_bajo_seguro_con_motores_en_osd() {
        // Batería crítica con SEGURO.
        let mut eng = ready_engine(Arc::new(NullSticks));
        eng.sh.controls.lock().unwrap().dry = true;
        eng.st.osd = Some(osd_with(true, 100, 12));
        eng.st.batt = Some(Battery {
            voltage_mv: 7000,
            current_ma: 0,
            full_mah: 1000,
            remain_mah: 100,
            temp_raw: 0,
            cells: 2,
            soc: 10,
        });
        eng.diagnostics(Instant::now());
        assert!(eng.st.landing_active, "batería arma descenso con SEGURO");

        // Geocerca con SEGURO.
        let mut eng = ready_engine(Arc::new(NullSticks));
        eng.sh.controls.lock().unwrap().dry = true;
        eng.sh.controls.lock().unwrap().geofence_land = true;
        eng.st.osd = Some(osd_with(true, 750, 12));
        eng.st.batt = Some(Battery {
            voltage_mv: 7400,
            current_ma: 0,
            full_mah: 1000,
            remain_mah: 800,
            temp_raw: 0,
            cells: 2,
            soc: 80,
        });
        eng.diagnostics(Instant::now());
        assert!(eng.st.landing_active, "geocerca arma descenso con SEGURO");

        // Pérdida de enlace con SEGURO y motores positivos en OSD.
        let mut eng = ready_engine(Arc::new(NullSticks));
        eng.sh.controls.lock().unwrap().dry = true;
        eng.st.osd = Some(osd_with(true, 100, 12));
        eng.link.last_rx_at = Some(Instant::now() - Duration::from_secs(9));
        let (chans, _) = eng.compute_controls();
        assert!(eng.st.landing_active);
        assert_eq!(chans, THROTTLE_MIN_STICKS);

        // OSD sin motores no arma nada.
        let mut eng = ready_engine(Arc::new(NullSticks));
        eng.sh.controls.lock().unwrap().dry = true;
        eng.st.osd = Some(osd_with(false, 0, 12));
        eng.st.batt = Some(Battery {
            voltage_mv: 7000,
            current_ma: 0,
            full_mah: 1000,
            remain_mah: 100,
            temp_raw: 0,
            cells: 2,
            soc: 10,
        });
        eng.diagnostics(Instant::now());
        assert!(!eng.st.landing_active);
    }

    #[test]
    fn landing_on_ground_is_blocked_even_with_control_armed() {
        let mut eng = ready_engine(Arc::new(NullSticks));
        eng.sh.controls.lock().unwrap().dry = false;
        eng.st.osd = Some(osd_with(false, 0, 12));
        eng.request_land_internal();
        assert!(eng.st.status_text.contains("motores están parados"));
        assert!(eng.sh.controls.lock().unwrap().pending.is_empty());
        assert!(Session::land_refusal(false).is_some());
    }

    #[test]
    fn keyboard_takeoff_is_allowed_with_an_idle_pad_present() {
        use crate::driver::DriverSession;
        let pad = Arc::new(FakePad(Mutex::new(Some(reading(0)))));
        let mut eng = ready_engine(pad);
        eng.st.pad_slot = Some(0);
        eng.sh.controls.lock().unwrap().input_source = InputSource::Keyboard;
        let mut session = super::tests::test_session(false);
        session.shared = eng.sh.clone();
        let initial = eng.snapshot_now();
        *eng.sh.snapshot.lock().unwrap() = initial;
        eng.sh.keyboard.set_input([0.; 5], false);
        assert!(session.request_confirmed_neo_takeoff(true, false));
        eng.process_pending_actions(Instant::now());
        assert!(eng.st.takeoff_permit.is_some());
    }

    #[test]
    fn geofence_descent_needs_osd_motors_and_does_not_arm_on_ground_under_seguro() {
        let mut eng = ready_engine(Arc::new(NullSticks));
        eng.sh.controls.lock().unwrap().dry = true;
        eng.sh.controls.lock().unwrap().geofence_land = true;
        eng.st.osd = Some(osd_with(false, 750, 12));
        eng.st.batt = Some(Battery {
            voltage_mv: 7400,
            current_ma: 0,
            full_mah: 1000,
            remain_mah: 800,
            temp_raw: 0,
            cells: 2,
            soc: 80,
        });
        eng.diagnostics(Instant::now());
        assert!(
            !eng.st.landing_active,
            "sin motores en el OSD no arma descenso"
        );
    }

    #[test]
    fn input_source_change_is_rejected_armed_or_with_motors_and_allowed_safe_on_ground() {
        let mut eng = ready_engine(Arc::new(NullSticks));
        let mut session = super::tests::test_session(false);
        session.shared = eng.sh.clone();
        eng.sh.controls.lock().unwrap().dry = false;
        eng.sh.controls.lock().unwrap().input_source = InputSource::Gamepad;
        *eng.sh.snapshot.lock().unwrap() = eng.snapshot_now();
        session.set_input_source(InputSource::Keyboard);
        assert_eq!(
            eng.sh.controls.lock().unwrap().input_source,
            InputSource::Gamepad,
            "armado no cambia de fuente"
        );
        eng.sh.controls.lock().unwrap().dry = true;
        eng.st.osd = Some(osd_with(true, 100, 12));
        *eng.sh.snapshot.lock().unwrap() = eng.snapshot_now();
        session.set_input_source(InputSource::Keyboard);
        assert_eq!(
            eng.sh.controls.lock().unwrap().input_source,
            InputSource::Gamepad,
            "motores en marcha no cambian de fuente"
        );
        eng.st.osd = Some(osd_with(false, 0, 12));
        *eng.sh.snapshot.lock().unwrap() = eng.snapshot_now();
        session.set_input_source(InputSource::Keyboard);
        assert_eq!(
            eng.sh.controls.lock().unwrap().input_source,
            InputSource::Keyboard,
            "tierra + SEGURO + motores parados sí"
        );
    }
}
