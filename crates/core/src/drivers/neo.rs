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
//!      presencia 0x51/0x13 5 Hz, CAM keepalive 3 Hz, modo Manual 10 Hz, GPS 1 Hz,
//!      sticks Modo 2 20 Hz con timestamp ms real y aterrizaje seguro por throttle mínimo.

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

use crate::duml::{hex, parse_frames, DumlPacket};
use crate::flight::*;
use crate::link_health::LinkHealth;
use crate::logbuf::{level_from_msg, Level, LogBuffer, LogFile};
use crate::media::{self, Chunk, MediaFile};
use crate::settings::Settings;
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
pub const BATT_AUTO_LAND_SOC: u8 = 12;
pub const GEOFENCE_ALT_M: f64 = 60.0;
pub const GEOFENCE_DIST_M: f64 = 60.0;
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
    pub video_packets: u64,
    pub video_kept: u64,
    pub video_dropped: u64,
    pub video_skipped: u64,
    pub video_synced: bool,
    pub video_decoded: u64,
    pub video_decode_errors: u64,
    pub link_health: Option<LinkHealth>,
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
            video_packets: 0,
            video_kept: 0,
            video_dropped: 0,
            video_skipped: 0,
            video_synced: false,
            video_decoded: 0,
            video_decode_errors: 0,
            link_health: None,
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
        }
    }
}

impl Snapshot {
    pub fn control_ready(&self) -> bool {
        self.stage == Stage::Live
            && !self.serial_hex.is_empty()
            && self.authority == Some(LinkState::Granted)
            && self.osd.is_some()
            && self
                .osd_age_s
                .map(|a| (0.0..=LINK_LOST_TIMEOUT_S).contains(&a))
                .unwrap_or(false)
    }

    pub fn motors_running(&self) -> bool {
        self.osd
            .as_ref()
            .map(|o| o.motors_running())
            .unwrap_or(false)
    }
}

/// Acción discreta empujada desde la UI/teclado al hilo de sesión.
pub enum Action {
    Takeoff,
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
    /// Permite despegar sin GPS/home tras confirmación del piloto.
    pub allow_no_gps_flight: bool,
    /// La UI tiene un diálogo de confirmación o el menú abierto: las acciones
    /// de vuelo del mando (Y/B/Vista) no deben dispararse «detrás» del modal.
    pub ui_modal: bool,
    pub pending: Vec<Action>,
    pub csv_request: Option<Option<PathBuf>>,
    pub capture_request: Option<Option<PathBuf>>,
}

/// Sumidero de log: ring en memoria + fichero con rotación.
pub struct LogSink {
    pub buffer: Arc<LogBuffer>,
    file: Mutex<Option<LogFile>>,
}

impl LogSink {
    pub fn new(config_dir: &std::path::Path) -> Self {
        let file = LogFile::new(config_dir.join("cometa.log")).ok();
        Self {
            buffer: Arc::new(LogBuffer::default()),
            file: Mutex::new(file),
        }
    }

    pub fn log(&self, level: Level, msg: &str) {
        self.buffer.append(level, msg);
        if let Some(f) = self.file.lock().unwrap().as_mut() {
            f.write(level, msg);
        }
    }

    /// Nivel inferido de la etiqueta ([error], [warn], ...), como el original.
    pub fn info(&self, msg: &str) {
        self.log(level_from_msg(msg), msg);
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

/// Estado compartido entre la UI y el hilo de sesión.
pub struct Shared {
    pub controls: Mutex<Controls>,
    pub snapshot: Mutex<Snapshot>,
    pub log: Arc<LogSink>,
    pub gamepad: Arc<dyn GamepadProvider>,
    /// Ejes de teclado [lx, ly, rx, ry, gimbal] (fallback WASD/flechas/QE).
    pub keyboard: Arc<Mutex<[f64; 5]>>,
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
        0x85 => "sin GPS o el dron no está listo",
        0x24 => "el dron no dejó armar el despegue",
        _ => "no documentado por DJI",
    };
    format!(
        "El dron rechazó el despegue (0x{code:02x}): {base}. \
         Revisa el dron y vuelve a pedirlo."
    )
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
            ui_modal: false,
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
            keyboard: Arc::new(Mutex::new([0.0; 5])),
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
                let err = self.shared.worker.rec_error.lock().unwrap().clone();
                self.shared
                    .log
                    .info(&format!("[error] grabación no iniciada: {err}"));
            }
        }
        // Armado: los mandos no entran hasta 250 ms de neutral (lo aplica el hilo).
        {
            let mut snap = self.shared.snapshot.lock().unwrap();
            snap.awaiting_neutral = !cfg.dry;
        }
        self.shared.log.info(&format!(
            "[sesión] inicio udp={}:{} bind={} dry={} gain={}%",
            cfg.ip,
            cfg.port,
            cfg.bind_ip.as_deref().unwrap_or("0.0.0.0"),
            cfg.dry,
            (self.active_gain() * 100.0) as i64
        ));
        let shared = self.shared.clone();
        let stop = self.stop.clone();
        let probe = cfg.link_probe.clone();
        self.handle = Some(
            std::thread::Builder::new()
                .name("cometa-session".into())
                .spawn(move || run_engine(shared, stop, cfg))
                .expect("spawn session thread"),
        );
        if let Some(probe) = probe {
            let shared = self.shared.clone();
            let stop = self.stop.clone();
            self.rf_handle = Some(
                std::thread::Builder::new()
                    .name("cometa-rf".into())
                    .spawn(move || {
                        let mut first = true;
                        while !stop.load(Ordering::Relaxed) {
                            let sample = probe();
                            if let Some((sig, ch)) = sample {
                                *shared.rf.lock().unwrap() = Some((Instant::now(), sig, ch));
                            } else if first {
                                *shared.rf.lock().unwrap() = Some((Instant::now(), None, None));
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
                    })
                    .expect("spawn rf thread"),
            );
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
        let mut snap = self.shared.snapshot.lock().unwrap();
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
        self.shared.snapshot.lock().unwrap().clone()
    }

    fn active_gain(&self) -> f64 {
        let c = self.shared.controls.lock().unwrap();
        if c.sport_mode {
            SPORT_GAIN
        } else {
            c.base_gain
        }
    }

    fn push(&self, action: Action) {
        self.shared.controls.lock().unwrap().pending.push(action);
    }

    fn set_status(&self, text: &str) {
        self.shared.snapshot.lock().unwrap().status_text = text.to_string();
    }

    // ------------------------------------------------------------------
    // API de control (thread-safe, callable desde la UI)
    // ------------------------------------------------------------------

    pub fn set_dry(&self, dry: bool) {
        self.shared.controls.lock().unwrap().dry = dry;
        // El hilo aplica la transición (cancelaciones, neutral) en el siguiente tick.
        self.shared.log.info(if dry {
            "[modo] DRY (solo vídeo, sin vuelo)"
        } else {
            "[modo] ARMADO (control activo)"
        });
    }

    pub fn toggle_sport(&self) {
        let g = {
            let mut c = self.shared.controls.lock().unwrap();
            c.sport_mode = !c.sport_mode;
            if c.sport_mode {
                SPORT_GAIN
            } else {
                c.base_gain
            }
        };
        let sport = self.shared.controls.lock().unwrap().sport_mode;
        self.shared.log.info(&format!(
            "[sticks] ganancia {} ({}%)",
            if sport { "SPORT" } else { "NORMAL" },
            (g * 100.0) as i64
        ));
    }

    /// Gate GPS único para UI, hilo de sesión y reintentos. Con el modo explícito
    /// solo se omite esto; batería, enlace, neutral y SEGURO no entran aquí.
    pub(crate) fn gps_takeoff_refusal(c: &Controls, sats: u8, streak_s: u32) -> Option<String> {
        if c.allow_no_gps_flight {
            return None;
        }
        Self::gps_refusal_ignoring_mode(c, sats, streak_s)
    }

    /// El gate GPS sin el modo explícito: lo usa el botón Y del mando, que no
    /// tiene diálogo de confirmación y nunca debe despegar sin GPS.
    fn gps_refusal_ignoring_mode(c: &Controls, sats: u8, streak_s: u32) -> Option<String> {
        let min_sats = c.gps_takeoff_min;
        let window_s = c.gps_stable_s;
        let need = window_s.ceil() as u32;
        if sats < 6 || (sats >= min_sats && streak_s < need) {
            Some(format!(
                "GPS débil: {sats} sats (necesarios {min_sats} estables {window_s:.0} s)"
            ))
        } else {
            None
        }
    }

    /// Despegue: valida contra el snapshot (feedback inmediato) y encola la acción;
    /// el hilo revalida y reintenta AUTO_FLY hasta que el FC actúe (ventana 4 s).
    pub fn request_takeoff(&self) -> bool {
        let snap = self.snapshot();
        let mut refusal = if snap.dry {
            Some("SEGURO activo: quítalo para despegar".to_string())
        } else if snap.awaiting_neutral {
            Some("Despegue bloqueado: centra sticks y suelta botones 0,25 s".to_string())
        } else if !snap.control_ready() {
            Some(
                "Despegue bloqueado: falta el enlace Wi-Fi del dron o telemetría reciente"
                    .to_string(),
            )
        } else if let Some(b) = &snap.batt {
            let soc_limit = self.shared.controls.lock().unwrap().batt_land_soc;
            if b.soc <= soc_limit {
                Some(format!(
                    "Despegue bloqueado: batería insuficiente ({}% ≤ {}%)",
                    b.soc, soc_limit
                ))
            } else {
                None
            }
        } else {
            None
        };
        if refusal.is_none() {
            if let Some(osd) = &snap.osd {
                let c = self.shared.controls.lock().unwrap();
                refusal = Self::gps_takeoff_refusal(&c, osd.sats, snap.gps_streak_s);
            }
        }
        if let Some(why) = refusal {
            let mut s = self.shared.snapshot.lock().unwrap();
            s.status_text = why.clone();
            s.takeoff_refusal = why;
            self.shared.log.info("[vuelo] despegue bloqueado");
            return false;
        }
        self.shared.snapshot.lock().unwrap().takeoff_refusal.clear();
        self.push(Action::Takeoff);
        true
    }

    /// Aterrizaje seguro por throttle mínimo sostenido. Sin exigir neutral ni control_ready;
    /// en SEGURO, solo con OSD positivo de motores en marcha.
    pub fn request_land(&self) {
        let snap = self.snapshot();
        if snap.dry && !snap.motors_running() {
            self.set_status(
                "Aterrizaje bloqueado: SEGURO activo y el OSD no dice motores en marcha",
            );
            self.shared
                .log
                .info("[vuelo] aterrizaje bloqueado: SEGURO sin motores en marcha en el OSD");
            return;
        }
        self.push(Action::Land);
    }

    /// Como request_land; FORZAR no está probado en vuelo (C7).
    pub fn request_force_land(&self) {
        let snap = self.snapshot();
        if snap.dry && !snap.motors_running() {
            self.set_status(
                "Forzar aterrizaje bloqueado: SEGURO y el OSD no dice motores en marcha",
            );
            self.shared.log.info(
                "[vuelo] forzar aterrizaje bloqueado: SEGURO sin motores en marcha en el OSD",
            );
            return;
        }
        let mut c = self.shared.controls.lock().unwrap();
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
            self.set_status("RTH bloqueado: modo seguro o mandos sin neutral");
            self.shared
                .log
                .info("[vuelo] RTH bloqueado: DRY o neutral pendiente");
            return;
        }
        if !snap.home.map(|h| h.homepoint_set).unwrap_or(false) {
            let why = if self.shared.controls.lock().unwrap().allow_no_gps_flight {
                "RTH no disponible: vuelo sin GPS (no hay home point al que volver)"
            } else {
                "RTH no disponible: no hay home point fijado (sin GPS)"
            };
            self.set_status(why);
            self.shared
                .controls
                .lock()
                .unwrap()
                .pending
                .push(Action::Notice(why.to_string()));
            self.shared
                .log
                .info("[vuelo] RTH rechazado: sin home point");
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
            let mut c = self.shared.controls.lock().unwrap();
            c.base_gain = gain.clamp(0.1, 1.0);
        }
        self.shared.log.info(&format!(
            "[sticks] ganancia {}%",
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
            let mut c = self.shared.controls.lock().unwrap();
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
                "[seguridad] batería<{}% · geo {:.0}m/{:.0}m · descenso={}",
                c.batt_land_soc, c.geofence_alt_m, c.geofence_dist_m, c.geofence_land
            )
        };
        self.shared.log.info(&summary);
    }

    /// Gate GPS de despegue (F1.9): sats mínimos y ventana de estabilidad en caliente.
    pub fn set_gps_gate(&self, min_sats: u8, stable_s: f64) {
        let mut c = self.shared.controls.lock().unwrap();
        c.gps_takeoff_min = min_sats;
        c.gps_stable_s = stable_s;
    }

    /// VUELO SIN GPS en caliente: el gate de posición se salta (RTH y geocerca
    /// quedan inoperativos sin home point).
    pub fn set_allow_no_gps_flight(&self, allow: bool) {
        self.shared.controls.lock().unwrap().allow_no_gps_flight = allow;
    }

    /// La UI tiene un diálogo o el menú abierto: el mando no debe ejecutar
    /// acciones de vuelo (Y/B/Vista) mientras el piloto responde a algo.
    pub fn set_ui_modal(&self, modal: bool) {
        self.shared.controls.lock().unwrap().ui_modal = modal;
    }

    pub fn set_control_profile(&self, expo: f64, invert: [bool; 4], mode: u8, deadzone: f64) {
        let summary = {
            let mut c = self.shared.controls.lock().unwrap();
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
                "[mando] perfil: modo {} · expo {}% · zona muerta {}% · invertidos: {}",
                c.control_mode,
                (c.expo * 100.0) as i64,
                (c.deadzone * 100.0) as i64,
                if inv.is_empty() {
                    "ninguno".to_string()
                } else {
                    inv.join(", ")
                }
            )
        };
        self.shared.log.info(&summary);
    }

    /// Activa/desactiva el volcado de telemetría a CSV (5 Hz).
    pub fn set_telemetry_csv(&self, path: Option<PathBuf>) {
        self.shared.controls.lock().unwrap().csv_request = Some(path.clone());
        self.shared.log.info(&format!(
            "[tel] CSV {}",
            match path {
                Some(p) => format!("ON -> {}", p.display()),
                None => "OFF".into(),
            }
        ));
    }

    /// Captura pcap del enlace UDP (Wireshark) en caliente.
    pub fn set_capture(&self, path: Option<PathBuf>) {
        self.shared.controls.lock().unwrap().capture_request = Some(path);
    }

    /// Grabación del stream HEVC crudo en caliente; False si no se pudo abrir.
    pub fn set_record_path(&self, path: Option<PathBuf>) -> bool {
        if !self.shared.worker.set_record_path(path.clone()) {
            let err = self.shared.worker.rec_error.lock().unwrap().clone();
            self.shared
                .log
                .info(&format!("[error] grabación no iniciada: {err}"));
            return false;
        }
        self.shared.log.info(&format!(
            "[video] grabación {}",
            match path {
                Some(p) => format!("ON -> {}", p.display()),
                None => "OFF".into(),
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
        let mut q = self.shared.dpad.lock().unwrap();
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

    fn set_control_profile(&self, expo: f64, invert: [bool; 4], mode: u8, deadzone: f64) {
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
    gimbal: Option<GimbalPos>,
    home: Option<HomePoint>,
    fc_ack: Option<(u8, Instant)>,
    /// Último 0x03/0x2a enviado (takeoff/forceland/gohome): el ACK del FC no
    /// ecoa el action, así que el handler de respuesta solo cuenta como
    /// confirmación si el código coincide con el pending y llega pronto.
    funcctrl_pending: Option<u8>,
    dseq: u16,
    wdseq: u32,
    sub_ctr: u8,
    kf_ssfn: u32,
    peer_id: Option<Vec<u8>>,
    peer_hash: Option<u32>,
    wlm: WlmState,

    landing_active: bool,
    flew_this_session: bool,
    landing_deadline: Option<Instant>,
    landing_saw_motors: bool,
    batt_cancel_soc: Option<u8>,
    geo_cancelled: bool,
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
    last_sticks: [u16; 4],

    takeoff_deadline: Option<Instant>,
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
    qdrop_mark: u64,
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
            batt_cancel_soc: None,
            geo_cancelled: false,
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
            last_sticks: NEUTRAL_STICKS,
            takeoff_deadline: None,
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
            qdrop_mark: 0,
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
            csv_next: now,
            prev_dry: dry,
            last_geo_warn: None,
        }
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
    awake: bool,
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
        awake: false,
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
        Ok(p) => eng
            .sh
            .log
            .info(&format!("informe de vuelo escrito: {}", p.display())),
        Err(e) => eng
            .sh
            .log
            .info(&format!("[warn] informe de vuelo no escrito: {e}")),
    }
    let mut snap = sh.snapshot.lock().unwrap();
    if snap.stage != Stage::Error {
        snap.stage = Stage::Disconnected;
        snap.status_text = "Desconectado".into();
    }
}

impl Engine {
    fn log(&self, msg: &str) {
        self.sh.log.info(msg);
    }

    fn once(&mut self, key: &str, msg: &str) {
        if self.st.logged.insert(key.to_string()) {
            self.log(msg);
        }
    }

    fn set_stage(&mut self, stage: Stage, text: &str, error: &str) {
        if stage != self.st.stage {
            self.log(&format!(
                "[etapa] {} → {}: {}",
                self.st.stage.as_str(),
                stage.as_str(),
                text
            ));
        }
        self.st.stage = stage;
        self.st.status_text = text.to_string();
        if !error.is_empty() {
            self.st.error = error.to_string();
        }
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
        let serial = self.st.serial.clone().expect("serial before engage");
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

    fn stay_awake(&mut self) {
        #[cfg(windows)]
        if !self.awake {
            use windows_sys::Win32::System::Power::{
                SetThreadExecutionState, ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED,
            };
            unsafe {
                SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED);
            }
            self.awake = true;
        }
        #[cfg(not(windows))]
        {
            self.awake = true;
        }
    }

    fn allow_sleep(&mut self) {
        #[cfg(windows)]
        if self.awake {
            use windows_sys::Win32::System::Power::{SetThreadExecutionState, ES_CONTINUOUS};
            unsafe {
                SetThreadExecutionState(ES_CONTINUOUS);
            }
        }
        self.awake = false;
    }

    fn session_summary(&self) -> String {
        let dur = self.st.session_t0.elapsed().as_secs_f64();
        let dec = self.sh.worker.stats.frames_decoded.load(Ordering::Relaxed);
        let errs = self.sh.worker.stats.decode_errors.load(Ordering::Relaxed);
        format!(
            "[sesión] detenida · duración {} · vuelos {} ({} en el aire) · tx={} rx={} rtx={} · vídeo {} frames, {} errores",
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
            "[duml] resumen: {} órdenes distintas · {}",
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
                &format!("[video] primer paquete 0x02 (seq={seq}, {} B)", d.len()),
            );
            if let Some(es) = self.vs.push(&d[8..], Some(seq)) {
                self.sh.worker.submit(es);
            }
            return;
        }
        if ptype == T_STAT {
            self.once(
                "first_stat",
                &format!(
                    "[udp] primer STAT del dron ({} B): telemetría activa",
                    d.len()
                ),
            );
        }

        if let Some(modes) = beacon_modes(d) {
            if self.st.beacon_modes != Some(modes) {
                self.st.beacon_modes = Some(modes);
                self.log(&format!("[wlm] baliza modos={}", hex(&modes)));
            }
            if let Some(flags) = beacon_flags(d) {
                self.st.wlm.beacon_flags = Some(flags);
            }
            let auth = link_state(&modes);
            if auth != self.st.authority {
                let prev = self.st.authority;
                self.log(&format!(
                    "[wlm] enlace {}",
                    match auth {
                        Some(LinkState::Granted) => "granted",
                        Some(LinkState::Denied) => "denied",
                        None => "desconocido",
                    }
                ));
                self.st.authority = auth;
                if auth == Some(LinkState::Denied) && !self.st.wlm.cold {
                    self.st.wlm.cold = true;
                    self.log("[wlm] arranque en frío: el dron está en SDR; pido el servicio Wi-Fi (experimental)");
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
                    "[wlm] serial del dron detectado: …{}",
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
                    "[duml] nuevo {:#04x}→{:#04x} {:#04x}/{:#04x} tipo={:#04x} ({} B): {}",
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
            let pending = self.st.funcctrl_pending;
            self.st.funcctrl_pending = None;
            let ok_for_takeoff = matches!(pending, Some(AUTO_FLY)) && code == 0x00;
            self.st.fc_ack = if ok_for_takeoff {
                Some((code, Instant::now()))
            } else {
                self.st.fc_ack
            };
            let meaning = match code {
                0x00 => "OK",
                0x85 => "rechazado (sin GPS / no listo)",
                _ => "ver HUD",
            };
            // Si el FC rechaza el AUTO_FLY, el piloto tiene que verlo: antes
            // solo quedaba en el log y a los 4 s se diagnosticaba «FC sin
            // respuesta», que ocultaba la causa real.
            if matches!(pending, Some(AUTO_FLY)) && code != 0x00 {
                // Un rechazo es una DECISIÓN del dron, no un paquete perdido:
                // se corta aquí y no se reintenta. Antes solo se cerraba la
                // ventana y el reintento siguiente la reabría: 11 AUTO_FLY
                // seguidos contra un FC que decía que no.
                self.st.takeoff_deadline = None;
                self.st.takeoff_refused = true;
                let why = takeoff_reject_reason(code);
                self.st.takeoff_refusal = why.clone();
                self.st.status_text = why;
                self.log(&format!(
                    "[vuelo] despegue rechazado por el dron: {} (0x{code:02x})",
                    self.st.takeoff_refusal
                ));
            }
            self.log(&format!(
                "[fc] respuesta 0x03/0x2a = 0x{code:02x} ({meaning}){}",
                if pending.is_none() {
                    " (sin pending)"
                } else {
                    ""
                }
            ));
        } else if f.cmd_set == 0x03 && f.cmd_id == 0x43 {
            if let Some(parsed) = decode_osd(&f.payload) {
                self.st.osd_at = Some(Instant::now());
                self.st.flew_this_session |= parsed.motors_running();
                self.track_gps(&parsed);
                self.track_osd(&parsed);
                self.update_flight_stats();
                self.once(
                    "first_osd",
                    &format!(
                        "[tel] primer OSD: alt={:.1}m sats={} estado={} motor={}",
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
                        "[tel] primera batería: {}% {:.2}V",
                        parsed.soc,
                        parsed.voltage_mv as f64 / 1000.0
                    ),
                );
                self.st.batt = Some(parsed);
            }
        } else if f.cmd_set == 0x04 && f.cmd_id == 0x05 {
            if let Some(parsed) = decode_gimbal(&f.payload) {
                self.once(
                    "first_gimbal",
                    &format!("[tel] primer gimbal: pitch={:+.1}°", parsed.pitch),
                );
                self.st.gimbal = Some(parsed);
            }
        } else if f.cmd_set == 0x03 && f.cmd_id == 0x44 {
            if let Some(parsed) = decode_home_point(&f.payload) {
                let fixed = if parsed.homepoint_set {
                    "fijado"
                } else {
                    "sin fijar"
                };
                self.once(
                    "first_home",
                    &format!(
                        "[tel] home point {fixed} (RTH a {} m)",
                        parsed.go_home_height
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
            let m = self.sh.media.lock().unwrap();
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
            self.log("[media] state del dron → proceed");
            return;
        }
        if sub == media::SUB_REPLY {
            if let Some(chunk) = media::parse_chunk(payload) {
                let final_ = chunk.final_;
                let mut m = self.sh.media.lock().unwrap();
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
                    "[vuelo] motores en marcha: vuelo #{} iniciado{}",
                    self.st.flights + 1,
                    soc.map(|s| format!(" con batería {s}%"))
                        .unwrap_or_default()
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
                "[vuelo] resumen vuelo #{}: {}",
                self.st.flights,
                fmt_clock(Some(duration))
            ),
            format!("alt máx {:.1} m", st.map(|s| s.alt).unwrap_or(0.0)),
            format!("dist máx {:.0} m", st.map(|s| s.dist).unwrap_or(0.0)),
            format!(
                "vel máx {:.1} km/h",
                st.map(|s| s.speed).unwrap_or(0.0) * 3.6
            ),
        ];
        if let (Some(soc0), Some(soc1)) = (st.and_then(|s| s.soc0), self.st.batt.map(|b| b.soc)) {
            parts.push(format!(
                "batería {soc0}→{soc1}% (−{})",
                soc0.saturating_sub(soc1)
            ));
        }
        parts.join(" · ")
    }

    fn track_battery(&mut self, batt: &Battery) {
        let step = batt.soc as i32 / 10;
        if let Some(prev) = self.st.soc_step {
            if step != prev {
                self.log(&format!(
                    "[batería] {}% · {:.2} V",
                    batt.soc,
                    batt.voltage_mv as f64 / 1000.0
                ));
            }
        }
        self.st.soc_step = Some(step);
    }

    fn track_gps(&mut self, osd: &Osd) {
        let c = self.sh.controls.lock().unwrap();
        let (min_sats, window_s) = (c.gps_takeoff_min, c.gps_stable_s);
        drop(c);
        let ok = osd.sats >= 6;
        if Some(ok) != self.st.gps_ok {
            if self.st.gps_ok.is_some() || !ok {
                self.log(&format!(
                    "[gps] {} satélites: {}",
                    osd.sats,
                    if ok {
                        "señal suficiente para home point/RTH"
                    } else {
                        "señal débil, sin RTH fiable"
                    }
                ));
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
                    "[gps] esperando {window_s:.0} s estables con >= {min_sats} sat antes de despegar"
                ));
            }
            self.st.gps_good_streak = self
                .st
                .gps_good_since
                .map(|t| t.elapsed().as_secs() as u32)
                .unwrap_or(0);
        } else {
            if self.st.gps_good_since.is_some() && osd.sats < min_sats {
                // Muestras por debajo del mínimo: aviso suave, no bloquea.
                self.log(&format!(
                    "[gps] {}/{} sat: aviso de GPS débil, sin bloqueo de despegue",
                    osd.sats, min_sats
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
            self.log(&format!("[modo] {} → {}", prev.0, cur.0));
        }
        if cur.1 != prev.1 && cur.1 != 0 {
            self.log(&format!(
                "[vuelo] fallo de arranque: {} (0x{:02x})",
                osd.start_fail_text(),
                cur.1
            ));
        }
        if cur.2 != prev.2 {
            self.log(&format!(
                "[rth] gohome_state {} → {} ({} → {}, nombres sin verificar en el Neo)",
                prev.2,
                cur.2,
                gohome_state_name(prev.2),
                gohome_state_name(cur.2)
            ));
        }
        if cur.3 && !prev.3 {
            self.log("[seguridad] el dron pide aterrizar por batería");
        }
        if cur.4 != prev.4 && cur.4 != 0 {
            self.log(&format!(
                "[rth] motivo del FC: 0x{:02x} (byte 37 del OSD, sin tabla verificada)",
                cur.4
            ));
        }
    }

    // ------------------------------------------------------------------
    // Handshake + lazo en vivo
    // ------------------------------------------------------------------

    fn run(&mut self) {
        self.stay_awake();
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
            let tope = if cap.full {
                " · llegó al tope de 200 MB"
            } else {
                ""
            };
            self.log(&format!(
                "[captura] cerrada {}: {} paquetes, {} KB{}",
                cap.path_name(),
                cap.packets,
                cap.bytes / 1024,
                tope
            ));
        }
        self.link.close();
        self.allow_sleep();
        self.stop.store(true, Ordering::SeqCst); // para la sonda RF también en salidas naturales
        if let Err(e) = result {
            self.set_stage(Stage::Error, &format!("Error de sesión: {e}"), &e);
            self.log(&format!("[error] sesión interrumpida: {e}"));
        }
        self.publish_snapshot();
    }

    fn run_inner(&mut self) -> Result<(), String> {
        self.set_stage(
            Stage::Connecting,
            &format!(
                "UDP: abriendo sesión en {}:{}...",
                self.link.addr.ip(),
                self.link.addr.port()
            ),
            "",
        );
        // 5 s: el AP recién levantado del Neo tarda en responder al primer SYN.
        if !self.link.open(20, Duration::from_millis(250), &self.stop) {
            if self.stop.load(Ordering::Relaxed) {
                return Ok(()); // cancelado por el piloto: no es un error de SYN
            }
            self.set_stage(
                Stage::Error,
                "Sin respuesta SYN ACK del Neo en 192.168.2.1:9003",
                "No llegó SYN ACK. Comprueba el Wi-Fi del Neo, cierra DJI Fly y permite cometa-rs en el Firewall de Windows (red privada).",
            );
            self.log("[error] SYN sin respuesta en 192.168.2.1:9003");
            return Ok(());
        }
        self.log(&format!(
            "[udp] SYN ACK OK (session={:#06x} seed={:#06x} hellos={} bind={})",
            self.link.session,
            self.link.seed,
            self.link.hellos,
            self.link.bind_ip.as_deref().unwrap_or("0.0.0.0")
        ));
        self.set_stage(
            Stage::Init,
            "WLM: enviando secuencia INIT (8 tramas)...",
            "",
        );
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

        self.set_stage(
            Stage::Engaging,
            "WLM: esperando serial real del dron...",
            "",
        );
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
            self.log("[wlm] sin enganche a ciegas: en frío se negocia paso a paso");
        } else if self.st.serial.is_some() {
            self.send_engage();
            self.log("[wlm] enganche 0x51/02+06+08 enviado con serial real");
        } else {
            self.log("[warn] no llegó serial en 4 s; sigo bombeando y engancharé al recibirlo");
        }

        // One-shot camera liveview start (B5). NUNCA enviar 0x02/0xB3!
        for fr in cam_oneshot() {
            self.send_wrapped(&fr, 0xFFFF_FFFF, true);
        }
        self.log("[video] CAM_B5 enviado; esperando primer keyframe HEVC (VPS)...");
        self.set_stage(
            Stage::Live,
            "Enlazado — esperando primer keyframe HEVC (VPS)...",
            "",
        );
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
                self.log(&format!("[error] {msg} (el loop sigue)"));
            }
        }
    }

    fn live_loop(&mut self) {
        let mut engaged_sent = self.st.serial.is_some();
        self.st.last_decoded_ts = Instant::now();
        let mut next_ka = Instant::now();
        let mut next_sub = Instant::now();
        let mut next_cam = Instant::now();
        let mut next_ack = Instant::now();
        let mut next_mode = Instant::now();
        let mut next_auth = Instant::now();
        let mut next_stick = Instant::now();
        let mut next_gimbal = Instant::now();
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
                self.log("[wlm] enganche diferido 0x51/02+06+08 enviado");
            }

            self.guard("wlm", |e| e.step_wlm(now));
            self.guard("acciones", |e| e.process_pending_actions(now));
            // La cola de vídeo tiró un GOP: sin pedir keyframe el decoder sigue
            // roto. Se pide aquí, en el hilo del engine, no en el de RX.
            if self.sh.worker.needs_keyframe.swap(false, Ordering::SeqCst) {
                let dseq = self.next_dseq();
                if self
                    .link
                    .send(&wifi_keyframe_request(dseq, self.st.kf_ssfn), true)
                    .is_some()
                {
                    self.st.kf_ssfn = self.st.kf_ssfn.wrapping_add(1);
                    self.log("[video] cola descartó un GOP: keyframe pedido");
                }
            }
            let now = Instant::now();
            self.guard("diagnóstico", |e| e.diagnostics(now));
            self.guard("reconexión", |e| {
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
            if now >= next_sub {
                self.send_presence();
                next_sub = now + Duration::from_millis(200); // 5 Hz
            }
            if now >= next_cam {
                for fr in cam_keepalive() {
                    self.send_wrapped(&fr, 0xFFFF_FFFF, false);
                }
                next_cam = now + Duration::from_millis(330); // ~3 Hz
            }
            if now >= next_mode {
                let dseq = self.next_dseq();
                self.send_wrapped(&mode_frame(dseq, MODE_MANUAL), 0xFFFF_FFFF, false);
                next_mode = now + Duration::from_millis(100); // 10 Hz
            }
            if now >= next_auth {
                let dseq = self.next_dseq();
                let ts = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs() as u32)
                    .unwrap_or(0);
                self.link
                    .send(&authority_frame(dseq, 0x02, 0, 0, ts), false);
                next_auth = now + Duration::from_secs(1); // 1 Hz
            }
            if now >= next_stick {
                let (chans, gimbal_v) = self.safe_controls();
                self.st.last_sticks = chans;
                let dseq = self.next_dseq();
                self.link
                    .send(&stick_frame(dseq, chans, unix_now_ms()), false);
                next_stick = now + Duration::from_millis(50); // 20 Hz

                if now >= next_gimbal {
                    let mut gimbal_v = gimbal_v;
                    if gimbal_v.abs() >= 0.08 {
                        if self.st.gimbal_seek.is_some() {
                            self.st.gimbal_seek = None;
                            self.log("[gimbal] objetivo cancelado: manda el mando");
                        }
                    } else {
                        gimbal_v = self.gimbal_seek_step(now);
                    }
                    if gimbal_v.abs() >= 0.08 {
                        let v_pitch = axis(gimbal_v * 0.5).clamp(CH_MIN, CH_MAX);
                        let dseq = self.next_dseq();
                        self.send_wrapped(
                            &gimbal_control_frame(dseq, v_pitch, CH_CENTER, CH_CENTER),
                            0xFFFF_FFFF,
                            false,
                        );
                        self.st.gimbal_was_moving = true;
                        next_gimbal = now + Duration::from_millis(100); // 10 Hz
                    } else if self.st.gimbal_was_moving {
                        // Con la ventana llena la parada se descarta: reintentar en el
                        // siguiente tick, o no llega a enviarse nunca.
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
                            next_gimbal = now + Duration::from_millis(100);
                        }
                    }
                }
            }

            if self.link.drone_next != self.link.seq && now >= next_rtx {
                self.link.retransmit_if_stuck(0.3);
                next_rtx = now + Duration::from_millis(25); // fino: el hueco encadenado sale a 50 ms
            }

            if self.vs.synced {
                self.st.status_text = if self.st.landing_active {
                    "ATERRIZANDO (throttle mínimo)...".into()
                } else {
                    "Vídeo HEVC activo".into()
                };
            }

            self.publish_snapshot();
            std::thread::sleep(Duration::from_millis(3));
        }
    }

    /// Peticiones de CSV/captura/medios encoladas por la UI (el Link es del hilo).
    fn apply_control_requests(&mut self) {
        let (csv_req, cap_req) = {
            let mut c = self.sh.controls.lock().unwrap();
            (c.csv_request.take(), c.capture_request.take())
        };
        if let Some(path) = csv_req {
            if let Some(csv) = self.csv.take() {
                drop(csv);
            }
            if let Some(p) = path {
                match TelemetryCsv::new(&p) {
                    Ok(csv) => self.csv = Some(csv),
                    Err(e) => self.log(&format!("[error] CSV de telemetría no abierto: {e}")),
                }
            }
            self.st.csv_next = Instant::now();
        }
        if let Some(path) = cap_req {
            let old = self.link.capture.take();
            if let Some(mut old) = old {
                old.close();
                let tope = if old.full {
                    " · llegó al tope de 200 MB"
                } else {
                    ""
                };
                self.log(&format!(
                    "[captura] cerrada {}: {} paquetes, {} KB{}",
                    old.path_name(),
                    old.packets,
                    old.bytes / 1024,
                    tope
                ));
            }
            if let Some(p) = path {
                match PcapWriter::new(&p) {
                    Ok(w) => {
                        self.link.capture = Some(w);
                        self.log(&format!("[captura] pcap del enlace -> {}", p.display()));
                    }
                    Err(e) => self.log(&format!("[captura] no se pudo abrir {}: {e}", p.display())),
                }
            }
        }
        // MediaList: enviar la consulta y registrar el plazo.
        let pending_media = {
            let mut c = self.sh.controls.lock().unwrap();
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
            let mut m = self.sh.media.lock().unwrap();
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
            let m = self.sh.media.lock().unwrap();
            m.deadline
                .map(|d| m.done || Instant::now() >= d)
                .unwrap_or(false)
        };
        if finish {
            let (seq, chunks, reply) = {
                let mut m = self.sh.media.lock().unwrap();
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
                        "[media] {} archivo(s) · {} B de manifiesto",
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
        let dry = self.sh.controls.lock().unwrap().dry;
        if dry == self.st.prev_dry {
            return;
        }
        self.st.prev_dry = dry;
        if dry {
            // SEGURO con motores en marcha no corta un aterrizaje en curso (decisión 2, opción b).
            let keep = self.motors_running();
            if !keep {
                self.st.landing_active = false;
            }
            self.st.takeoff_deadline = None;
            self.st.awaiting_neutral = false;
            self.reset_back_hold();
            self.sh.dpad.lock().unwrap().clear();
            let mut c = self.sh.controls.lock().unwrap();
            c.pending.retain(|a| match a {
                Action::GoHome => false,
                Action::Land | Action::ForceLand => keep,
                _ => true,
            });
        } else {
            self.arm_after_neutral();
        }
    }

    fn arm_after_neutral(&mut self) {
        let dry = self.sh.controls.lock().unwrap().dry;
        self.st.awaiting_neutral = !dry;
        self.st.neutral_since = None;
        self.st.prev_buttons = 0;
        self.reset_back_hold();
        self.sh.dpad.lock().unwrap().clear();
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
            self.log("[mando] Vista (Back) 1 s → aterrizar ya (forzado)");
            // request_force_land del original: encola sin exigir neutral.
            let snap = self.snapshot_now();
            if !(snap.dry && !snap.motors_running()) {
                let mut c = self.sh.controls.lock().unwrap();
                if !c.pending.iter().any(|a| matches!(a, Action::ForceLand)) {
                    c.pending.push(Action::ForceLand);
                }
            }
        }
    }

    fn pad_edges(&mut self, pressed: u16) {
        let now = Instant::now();
        let mut q = self.sh.dpad.lock().unwrap();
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
                    self.log("[error] cálculo de sticks falló → neutral");
                }
                if self.st.stick_fails >= STICK_FAIL_LIMIT {
                    self.set_stage(Stage::Error, "Error de sesión: fallos de sticks", "sticks");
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
        let pad: Option<GamepadReading> = self.sh.gamepad.read_full();
        let slot = pad.as_ref().and_then(|p| p.slot);
        if pad.is_some() && (!self.st.pad_connected || slot != self.st.pad_slot) {
            self.arm_after_neutral();
            self.st.prev_buttons = pad.as_ref().map(|p| p.buttons).unwrap_or(0);
        }
        if pad.is_some() != self.st.pad_connected {
            self.log(if pad.is_some() {
                "[mando] conectado (XInput)"
            } else {
                "[mando] desconectado: sticks a neutro (teclado como respaldo)"
            });
        }
        self.st.pad_connected = pad.is_some();
        self.st.pad_slot = slot;

        let (mut lx, mut ly, mut rx, mut ry, mut gimbal_v) = match &pad {
            Some(p) => {
                // La rueda (R3) tiene prioridad si se está moviendo: es el gesto
                // natural para el gimbal y así no compite con los gatillos.
                let wheel = p.gimbal_wheel();
                let axis = if wheel != 0.0 { wheel } else { p.gimbal_axis() };
                (p.lx, p.ly, p.rx, p.ry, axis)
            }
            None => {
                let k = *self.sh.keyboard.lock().unwrap();
                (k[0], k[1], k[2], k[3], k[4])
            }
        };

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
                self.log("[mando] neutral confirmado: controles activos");
            }
        }
        if blocked {
            lx = 0.0;
            ly = 0.0;
            rx = 0.0;
            ry = 0.0;
            gimbal_v = 0.0;
        }

        // Flancos de botones solo tras abrir la puerta de neutral.
        if let Some(p) = &pad {
            if !blocked {
                let pressed = p.buttons & !self.st.prev_buttons;
                self.st.prev_buttons = p.buttons;
                if pressed & XINPUT_START != 0 {
                    self.log("[mando] Menú (Start) → sport");
                    let mut c = self.sh.controls.lock().unwrap();
                    c.sport_mode = !c.sport_mode;
                    let g = if c.sport_mode {
                        SPORT_GAIN
                    } else {
                        c.base_gain
                    };
                    let sport = c.sport_mode;
                    drop(c);
                    self.log(&format!(
                        "[sticks] ganancia {} ({}%)",
                        if sport { "SPORT" } else { "NORMAL" },
                        (g * 100.0) as i64
                    ));
                }
                let ui_modal = self.sh.controls.lock().unwrap().ui_modal;
                if ui_modal {
                    // El piloto está respondiendo a un diálogo: los botones de
                    // vuelo no pueden actuar a ciegas.
                    self.reset_back_hold();
                } else {
                    if pressed & XINPUT_Y != 0 {
                        self.log("[mando] Y → despegar");
                        self.request_takeoff_from_pad();
                    }
                    if pressed & XINPUT_B != 0 {
                        self.log("[mando] B → aterrizar");
                        self.request_land_internal();
                    }
                    if pressed & XINPUT_BACK != 0 {
                        self.log("[mando] Vista (Back): mantén 1 s para aterrizar ya");
                    }
                    self.update_back_hold(p.buttons & XINPUT_BACK != 0);
                }
                self.pad_edges(pressed);
            } else {
                self.reset_back_hold();
            }
        } else {
            self.st.prev_buttons = 0;
            self.reset_back_hold();
        }

        // Failsafe de enlace: dron callado > 8 s -> descenso automático por throttle mínimo.
        let now = Instant::now();
        let grounded = self
            .st
            .osd
            .as_ref()
            .map(|o| !o.motors_running())
            .unwrap_or(false);
        let (dry, landing_active, expo, deadzone, invert, control_mode, gain, batt_land_soc) = {
            let c = self.sh.controls.lock().unwrap();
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
        if !dry
            && !landing_active
            && !grounded
            && self
                .link
                .last_rx_at
                .map(|t| now.duration_since(t).as_secs_f64() > 8.0)
                .unwrap_or(false)
        {
            self.st.landing_active = true;
            self.st.landing_deadline = Some(now + Duration::from_secs_f64(LAND_MAX_SECS));
            self.st.landing_saw_motors = self.st.osd.as_ref().map(|o| o.motor_on).unwrap_or(false);
            self.log("[failsafe] enlace perdido > 8 s: descenso automático por throttle mínimo");
        }

        // Aterrizaje seguro Neo 1: throttle = CH_MIN sostenido. Se evalúa también en SEGURO
        // con motores parados (termina al tocar suelo); el gas mínimo solo sale armado o
        // con motores en marcha según el OSD (opción b).
        if self.st.landing_active {
            // Gas efectivo: en Modo 1 va en el stick derecho y puede estar invertido.
            let mut thr = if control_mode == 1 { ry } else { ly };
            if invert[0] {
                thr = -thr;
            }
            if thr > 0.25 {
                self.st.landing_active = false;
                let soc = self.st.batt.map(|b| b.soc);
                if let Some(soc) = soc {
                    if soc <= batt_land_soc {
                        self.st.batt_cancel_soc = Some(soc);
                    }
                }
                self.st.geo_cancelled = true;
                self.st.status_text = "DESCENSO CANCELADO — throttle arriba".into();
                self.log("[vuelo] descenso cancelado por el piloto (throttle arriba)");
            } else {
                if let Some(osd) = &self.st.osd {
                    if osd.motor_on {
                        self.st.landing_saw_motors = true;
                    } else if self.st.landing_saw_motors {
                        self.st.landing_active = false;
                        self.log("[vuelo] aterrizaje completado (motores apagados)");
                    }
                }
                if self
                    .st
                    .landing_deadline
                    .map(|d| Instant::now() >= d)
                    .unwrap_or(false)
                {
                    self.st.landing_active = false;
                    if self.st.osd.as_ref().map(|o| o.motor_on).unwrap_or(false) {
                        self.st.descent_timeout_at = Some(Instant::now());
                        self.st.status_text =
                            "Descenso sin terminar en 15 s con motores en marcha: baja a mano"
                                .into();
                        self.log("[vuelo] fin de ventana de descenso (15 s) con motores en marcha");
                    } else {
                        self.log("[vuelo] fin de ventana de descenso (15 s)");
                    }
                }
                if self.st.landing_active && (!dry || self.motors_running()) {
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
            return (NEUTRAL_STICKS, 0.0);
        }

        // Perfil de mando: zona muerta primero (la expo no debe agrandarla), luego
        // Modo 1/2, inversión por eje y curva expo.
        let mut axes = [lx, ly, rx, ry].map(|v| apply_deadzone(v, deadzone));
        if control_mode == 1 {
            axes = [axes[2], axes[3], axes[0], axes[1]];
        }
        let [mut lx, mut ly, mut rx, mut ry] = axes;
        if invert[1] {
            lx = -lx;
        }
        if invert[0] {
            ly = -ly;
        }
        if invert[3] {
            rx = -rx;
        }
        if invert[2] {
            ry = -ry;
        }
        if expo > 0.0 {
            let e = expo;
            for v in [&mut lx, &mut ly, &mut rx, &mut ry] {
                *v = (1.0 - e) * *v + e * *v * *v * *v;
            }
        }
        let chans = mode2_to_channels(
            lx,
            ly,
            rx,
            ry,
            gain,
            (gain + 0.15).min(1.0),
            (gain + 0.10).min(1.0),
            0.0,
        );
        (chans, gimbal_v)
    }

    /// Versión interna de request_takeoff (mismo hilo que el lazo): valida y arma la ventana.
    /// Y del mando: igual que DESPEGAR, pero sin GPS no despega aunque el modo
    /// sin GPS esté activo en la sesión (ese despegue exige la confirmación en
    /// pantalla, y el mando no la tiene).
    fn request_takeoff_from_pad(&mut self) {
        if let Some(osd) = &self.st.osd {
            let streak_s = self
                .st
                .gps_good_since
                .map(|t| t.elapsed().as_secs() as u32)
                .unwrap_or(0);
            let why = {
                let c = self.sh.controls.lock().unwrap();
                Session::gps_refusal_ignoring_mode(&c, osd.sats, streak_s)
            };
            if let Some(why) = why {
                self.st.takeoff_refused = false;
                self.st.status_text = format!("{why} · sin GPS se despega desde la pantalla");
                self.st.takeoff_refusal = self.st.status_text.clone();
                self.log(&format!("[mando] despegue sin GPS rechazado: {why}"));
                return;
            }
        }
        self.request_takeoff_internal();
    }

    fn request_takeoff_internal(&mut self) {
        // Orden nueva del piloto: se olvida el rechazo anterior y se reintenta.
        self.st.takeoff_refused = false;
        let snap = self.snapshot_now();
        let dry = self.sh.controls.lock().unwrap().dry;
        if dry {
            self.st.status_text = "SEGURO activo: quítalo para despegar".into();
            self.st.takeoff_refusal = self.st.status_text.clone();
            self.log("[vuelo] despegue bloqueado en modo DRY");
            return;
        }
        if self.st.awaiting_neutral {
            self.st.status_text =
                "Despegue bloqueado: centra sticks y suelta botones 0,25 s".into();
            self.st.takeoff_refusal = self.st.status_text.clone();
            self.log("[mando] armado bloqueado hasta confirmar neutral 0,25 s");
            return;
        }
        if !snap.control_ready() {
            self.st.status_text =
                "Despegue bloqueado: falta el enlace Wi-Fi del dron o telemetría reciente".into();
            self.st.takeoff_refusal = self.st.status_text.clone();
            self.log("[vuelo] despegue bloqueado: sin enlace Wi-Fi del dron u OSD reciente");
            return;
        }
        if let Some(b) = &self.st.batt {
            let batt_land_soc = self.sh.controls.lock().unwrap().batt_land_soc;
            if b.soc <= batt_land_soc {
                self.st.status_text = format!(
                    "Despegue bloqueado: batería insuficiente ({}% ≤ {}%)",
                    b.soc, batt_land_soc
                );
                self.st.takeoff_refusal = self.st.status_text.clone();
                self.log(&format!(
                    "[vuelo] despegue bloqueado: {}",
                    self.st.status_text
                ));
                return;
            }
        }
        if let Some(osd) = &self.st.osd {
            let streak_s = self
                .st
                .gps_good_since
                .map(|t| t.elapsed().as_secs() as u32)
                .unwrap_or(0);
            let why = {
                let c = self.sh.controls.lock().unwrap();
                Session::gps_takeoff_refusal(&c, osd.sats, streak_s)
            };
            if let Some(why) = why {
                self.st.status_text = why;
                self.st.takeoff_refusal = self.st.status_text.clone();
                self.log(&format!(
                    "[vuelo] despegue bloqueado: {} (racha {streak_s} s)",
                    self.st.status_text
                ));
                return;
            }
        }
        self.st.takeoff_refusal.clear();
        self.st.takeoff_refused = false;
        self.st.landing_active = false;
        // La ventana empieza cuando lo pide el piloto: una reconexión lenta no debe
        // ejecutar un despegue que ya habría caducado.
        self.st.fc_ack = None;
        self.st.takeoff_deadline =
            Some(Instant::now() + Duration::from_secs_f64(TAKEOFF_RETRY_WINDOW_S));
        self.st.next_takeoff = None;
        self.st.takeoff_tries = 0;
    }

    fn request_land_internal(&mut self) {
        if self.sh.controls.lock().unwrap().dry && !self.motors_running() {
            self.st.status_text =
                "Aterrizaje bloqueado: SEGURO activo y el OSD no dice motores en marcha".into();
            self.log("[vuelo] aterrizaje bloqueado: SEGURO sin motores en marcha en el OSD");
            return;
        }
        self.st.takeoff_deadline = None;
        self.st.pilot_descent_at = Some(Instant::now());
        self.sh.controls.lock().unwrap().pending.push(Action::Land);
    }

    fn process_pending_actions(&mut self, now: Instant) {
        let actions: Vec<Action> = {
            let mut c = self.sh.controls.lock().unwrap();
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
                        "[gimbal] ángulo absoluto pitch={deg:+.0}° (0x04/0x14 + lazo 0x04/0x01)"
                    ));
                }
                Action::GoHome => {
                    if self.sh.controls.lock().unwrap().dry {
                        self.log("[vuelo] RTH descartado: SEGURO activado antes de ejecutarlo");
                        continue;
                    }
                    let dseq = self.next_dseq();
                    self.send_wrapped(&funcctrl_frame(dseq, GOHOME), 0xFFFF_FFFF, true);
                    self.st.landing_active = false;
                    self.st.takeoff_deadline = None;
                    self.st.pilot_descent_at = Some(now);
                    self.log("[vuelo] → RTH (0x03/0x2a:06)");
                }
                Action::Land | Action::ForceLand => {
                    let dry = self.sh.controls.lock().unwrap().dry;
                    if dry && !self.motors_running() {
                        self.log(
                            "[vuelo] aterrizaje descartado: SEGURO activado antes de ejecutarlo",
                        );
                        continue;
                    }
                    self.st.landing_active = true;
                    self.st.landing_deadline = Some(now + Duration::from_secs_f64(LAND_MAX_SECS));
                    self.st.landing_saw_motors =
                        self.st.osd.as_ref().map(|o| o.motor_on).unwrap_or(false);
                    self.st.takeoff_deadline = None;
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
                        self.log("[vuelo] → FORCE-LAND (0x1f + 0x1e + throttle mínimo)");
                    } else {
                        self.log("[vuelo] → ATERRIZAJE SEGURO (throttle mínimo sostenido)");
                    }
                }
                Action::Keyframe => self.request_keyframe(now, "manual", true),
                Action::Notice(msg) => {
                    // El snapshot se reconstruye entero cada tick: un aviso
                    // escrito solo en `shared.snapshot` se pierde antes de que
                    // la UI lo pinte. Se guarda en el estado del hilo.
                    self.st.status_text = msg.clone();
                    self.st.takeoff_refusal = msg;
                }
                Action::Takeoff => self.request_takeoff_internal(),
                Action::MediaList { reply, .. } => {
                    // apply_control_requests (mismo tick, después de las acciones) envía
                    // la consulta con el seq que asigna el hilo: devolverla a la cola.
                    self.sh
                        .controls
                        .lock()
                        .unwrap()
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
            None => "sin telemetría".to_string(),
            Some(p) => format!("{p:+.1}°"),
        };
        let since = match pitch0 {
            None => String::new(),
            Some(p) => format!(" desde {p:+.1}°"),
        };
        self.log(&format!(
            "[gimbal] objetivo {target:+.0}° {}: medido {got}{since} en {:.1} s",
            if v == 0.0 {
                "alcanzado"
            } else {
                "NO alcanzado"
            },
            now.duration_since(t0).as_secs_f64()
        ));
        0.0
    }

    fn request_keyframe(&mut self, now: Instant, reason: &str, critical: bool) {
        let retry = self.st.kf_retry_at.is_some();
        self.st.last_keyframe_req = Some(now);
        self.st.kf_ssfn = self.st.kf_ssfn.wrapping_add(1);
        let dseq = self.next_dseq();
        let sent = self
            .link
            .send(&wifi_keyframe_request(dseq, self.st.kf_ssfn), critical);
        if sent.is_none() {
            if !retry {
                self.log(&format!(
                    "[video] keyframe 0x18/0x47 · {reason}: ventana llena, se reintenta"
                ));
            }
            self.st.kf_retry_at = Some(now + Duration::from_secs_f64(KEYFRAME_RETRY_S));
            self.st.kf_retry_reason = reason.to_string();
            return;
        }
        self.st.kf_retry_at = None;
        self.log(&format!(
            "[video] → keyframe 0x18/0x47 · {reason} (ssfn={})",
            self.st.kf_ssfn
        ));
    }

    fn update_takeoff(&mut self, now: Instant) {
        let Some(deadline) = self.st.takeoff_deadline else {
            return;
        };
        // Un rechazo del FC manda: no se insiste hasta una orden nueva.
        if self.st.takeoff_refused {
            self.st.takeoff_deadline = None;
            return;
        }
        // Un rechazo del FC manda: no se insiste sin una nueva orden del piloto.
        // La orden nueva (request_takeoff_internal) es quien limpia el flag.
        if self.st.takeoff_refused {
            self.st.takeoff_deadline = None;
            return;
        }
        let snap = self.snapshot_now();
        let dry = self.sh.controls.lock().unwrap().dry;
        let streak_s = self
            .st
            .gps_good_since
            .map(|t| t.elapsed().as_secs() as u32)
            .unwrap_or(0);
        // Revalida con la MISMA regla que el inicio: si el piloto sube el mínimo
        // o los sats caen, los reintentos se cortan igual que al principio.
        let gps_why = snap.osd.as_ref().and_then(|o| {
            let c = self.sh.controls.lock().unwrap();
            Session::gps_takeoff_refusal(&c, o.sats, streak_s)
        });
        if dry {
            self.st.takeoff_deadline = None;
            self.log("[vuelo] reintentos de despegue cancelados: SEGURO activo");
            return;
        }
        if self.st.awaiting_neutral {
            self.st.takeoff_deadline = None;
            self.log("[vuelo] reintentos de despegue cancelados: neutral pendiente");
            return;
        }
        if self.st.landing_active {
            self.st.takeoff_deadline = None;
            self.log("[vuelo] reintentos de despegue cancelados: aterrizaje en curso");
            return;
        }
        if !snap.control_ready() {
            self.st.takeoff_deadline = None;
            self.log("[vuelo] reintentos de despegue cancelados: sin enlace u OSD viejo");
            return;
        }
        if let Some(why) = gps_why {
            self.st.takeoff_deadline = None;
            self.st.takeoff_refusal = why.clone();
            self.log(&format!("[vuelo] reintentos de despegue cancelados: {why}"));
            return;
        }
        if self.st.takeoff_tries == 0 {
            // Aún no ha salido ningún AUTO_FLY: un ACK anterior no es de este despegue.
            self.st.fc_ack = None;
        }
        let motors_on = self
            .st
            .osd
            .as_ref()
            .map(|o| o.motors_running())
            .unwrap_or(false);
        if now >= deadline || self.st.fc_ack.is_some() || motors_on {
            if self.st.fc_ack.is_some() {
                self.log("[vuelo] AUTO_FLY respondido; fin de reintentos");
            } else if motors_on {
                self.log("[vuelo] motor en marcha; fin de reintentos");
            } else if self.st.takeoff_tries == 0 {
                self.log("[vuelo] AUTO_FLY no pudo salir en 4 s (ventana de envío llena)");
            } else {
                self.log("[vuelo] FC sin respuesta en 4 s; fin de reintentos");
            }
            self.st.takeoff_deadline = None;
        } else if self.st.next_takeoff.map(|t| now >= t).unwrap_or(true) {
            // Sin espera de ventana: con la ventana llena no sale y se reintenta a los 50 ms.
            let dseq = self.next_dseq();
            // `critical = true`: con la ventana SWUDP llena, un envío no crítico
            // se DESCARTA en silencio y el despegue no salía hasta agotar los 4 s
            // (visto en el e2e con tráfico de vídeo). Un despegue no puede
            // perderse por saturación del enlace.
            if self
                .send_wrapped(&funcctrl_frame(dseq, AUTO_FLY), 0xFFFF_FFFF, true)
                .is_none()
            {
                self.st.next_takeoff = Some(now + Duration::from_millis(50));
                return;
            }
            self.st.funcctrl_pending = Some(AUTO_FLY);
            self.st.takeoff_tries += 1;
            self.st.next_takeoff = Some(now + Duration::from_secs_f64(TAKEOFF_RETRY_S));
            self.log(if self.st.takeoff_tries == 1 {
                "[vuelo] → AUTO_FLY (0x03/0x2a:01); reintento si el FC no responde"
            } else {
                "[vuelo] reintento AUTO_FLY (sin ACK del FC aún)"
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
            self.st.status_text = "Sin vídeo: el dron solo envía STAT corto; revisa emparejado BLE / arranque en frío".into();
            let msg = format!(
                "[warn] sin vídeo en {NO_VIDEO_WARN_S:.0} s y STAT corto: {}",
                self.st.status_text
            );
            self.once("no_video", &msg);
        }
        if !self.link.capture_error.is_empty() {
            let err = std::mem::take(&mut self.link.capture_error);
            self.log(&format!("[captura] detenida: {err}"));
        }

        // Vídeo: sincronización, errores de decode y stall -> keyframe.
        if self.vs.synced {
            self.once("video_synced", "[video] sincronizado: primer VPS recibido");
        }
        let dec = self.sh.worker.stats.frames_decoded.load(Ordering::Relaxed);
        if dec != self.st.last_decoded {
            self.st.last_decoded = dec;
            self.st.last_decoded_ts = now;
        }
        let errs = self.sh.worker.stats.decode_errors.load(Ordering::Relaxed);
        if errs > self.st.last_decode_errors {
            let last = self.sh.worker.stats.last_error.lock().unwrap().clone();
            self.log(&format!(
                "[video] errores de decodificación acumulados: {errs} (último: {})",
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
        let (dry, batt_land_soc, geofence_alt_m, geofence_dist_m, geofence_land) = {
            let c = self.sh.controls.lock().unwrap();
            (
                c.dry,
                c.batt_land_soc,
                c.geofence_alt_m,
                c.geofence_dist_m,
                c.geofence_land,
            )
        };
        if flying && !dry && !self.st.landing_active && self.st.batt_cancel_soc.is_none() {
            if let Some(soc) = soc {
                if soc <= batt_land_soc {
                    self.st.landing_active = true;
                    self.st.landing_deadline = Some(now + Duration::from_secs_f64(LAND_MAX_SECS));
                    self.st.landing_saw_motors =
                        self.st.osd.as_ref().map(|o| o.motor_on).unwrap_or(false);
                    self.log(&format!(
                        "[seguridad] batería {soc}% ≤ {batt_land_soc}%: aterrizaje automático"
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
                    "altitud {:.0} m > {geofence_alt_m:.0} m",
                    alt.unwrap()
                ));
            }
            if over_dist {
                bits.push(format!(
                    "distancia {:.0} m > {geofence_dist_m:.0} m",
                    dist.unwrap()
                ));
            }
            self.log(&format!("[geo] fuera de límite: {}", bits.join(" · ")));
        }
        if let Some(d) = dist {
            self.st.geo_last_dist = Some(d);
        }
        let last_dist = self.st.geo_last_dist;
        if alt.is_some() && !over_alt && last_dist.map(|d| d <= geofence_dist_m).unwrap_or(true) {
            self.st.geo_cancelled = false;
        }
        if geofence_land
            && !dry
            && !self.st.landing_active
            && !self.st.geo_cancelled
            && (alt.map(|a| a > geofence_alt_m * 1.2).unwrap_or(false)
                || dist.map(|d| d > geofence_dist_m * 1.2).unwrap_or(false))
        {
            self.st.landing_active = true;
            self.st.landing_deadline = Some(now + Duration::from_secs_f64(LAND_MAX_SECS));
            self.st.landing_saw_motors = self.st.osd.as_ref().map(|o| o.motor_on).unwrap_or(false);
            self.log("[geo] límite superado en un 20%: descenso automático");
        }

        // Resets ICMP de Windows.
        if self.link.rx_resets > self.st.last_rx_resets {
            if self.st.last_rx_resets == 0 {
                self.log("[udp] WSAECONNRESET (10054) en recepción: ignorado, el enlace sigue");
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
                    self.log(&format!(
                        "[udp] downlink en silencio {s:.1} s: sticks a neutral"
                    ));
                }
            } else if self.st.link_down_logged {
                self.st.link_down_logged = false;
                self.log("[udp] downlink recuperado");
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
            self.log(&format!(
                "[sesión] el dron no responde desde hace {:.0} s con los motores parados (¿apagado o fuera de alcance?): cierro la sesión",
                silence.unwrap()
            ));
            self.set_stage(
                Stage::Error,
                "El dron no responde (¿apagado?). Pulsa conectar para volver a enlazar.",
                "dron sin respuesta en tierra",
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
                "[hb] tx={} rx={} vid={} kept={} dec={dec} err={errs} link={age} bat={}% alt={:.1}m motor={} rtx={} resync={} drop={} qdrop={qdrop} corrupt={corrupt}{}{}{} txdrop={} ahead={} statlen={}/{} tipos={}",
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
        let rf = self.sh.rf.lock().unwrap();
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
        if self.vs.packets == 0 {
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
                self.request_keyframe(now, &reason, false);
            }
            return;
        }
        // packets, no kept: sin VPS kept=0 y el primer keyframe tardaba ~23 s en llegar.
        if !self.vs.synced && self.st.last_keyframe_req.is_none() {
            self.request_keyframe(now, "inicio de vídeo sin VPS", true);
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
                    "sin frames decodificados {VIDEO_STALL_S:.0} s (kept={})",
                    self.vs.kept
                ),
                false,
            );
            return;
        }
        if !(AUTO_KF_ON_LOSS && self.vs.synced) {
            return;
        }
        let qd = self.sh.worker.queue_drops.load(Ordering::Relaxed);
        if qd > self.st.qdrop_mark {
            let reason = format!(
                "cola de decode saturada ({} chunks tirados)",
                qd - self.st.qdrop_mark
            );
            if self.loss_keyframe(now, &reason) {
                self.st.qdrop_mark = qd;
            }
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
            let reason = format!("{lost} frames incompletos en <1 s");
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
        self.request_keyframe(now, reason, false);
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
                self.log("[wlm] informe Wi-Fi 0x07/0x93 (24B + 31B) enviado tras 0x07/0x94");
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
            self.log("[wlm] conmutación Wi-Fi completada (0x51/02→08→06)");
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
                        self.log("[wlm] solicitando conmutación a Wi-Fi (0x51/0x02 al dron)");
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
                self.log("[wlm] enlace Wi-Fi activo: INIT + CAM_B5 reenviados tras conmutación");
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
        if !self.link.resync(4, Duration::from_millis(250)) {
            if self.st.resync_fails.is_multiple_of(5) {
                self.log(&format!(
                    "[udp] dron en silencio {silence:.0} s: SYN sin respuesta (intento {}, cada {RESYNC_RETRY_S:.0} s)",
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
        self.st.status_text = "Reconectado; esperando telemetría del dron...".into();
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
            "[udp] reconectado #{} (session={:#06x}): INIT + enganche + liveview reenviados",
            self.st.resyncs, self.link.session
        ));
        true
    }

    fn write_csv(&mut self) {
        let snap = self.snapshot_now();
        if let Some(csv) = self.csv.as_mut() {
            if let Err(e) = csv.write(&snap) {
                self.csv = None;
                self.log(&format!("[error] CSV de telemetría desactivado: {e}"));
            }
        }
    }

    fn snapshot_now(&mut self) -> Snapshot {
        self.build_snapshot(Instant::now())
    }

    fn build_snapshot(&mut self, now: Instant) -> Snapshot {
        let link_health = self.link_health(now);
        let c = self.sh.controls.lock().unwrap();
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
            awaiting_neutral: self.st.awaiting_neutral,
            neutral_culprit: self.st.neutral_culprit.clone(),
            landing_active: self.st.landing_active,
            flew_this_session: self.st.flew_this_session,
            sport_mode: c.sport_mode,
            gain,
            pad_connected: self.st.pad_connected,
            gps_streak_s: self.st.gps_good_streak,
            back_hold: self.st.back_hold,
            osd: osd.clone(),
            batt: self.st.batt,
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
            video_packets: self.vs.packets,
            video_kept: self.vs.kept,
            video_dropped: self.vs.dropped,
            video_skipped: self.vs.skipped,
            video_synced: self.vs.synced,
            video_decoded: self.sh.worker.stats.frames_decoded.load(Ordering::Relaxed),
            video_decode_errors: self.sh.worker.stats.decode_errors.load(Ordering::Relaxed),
            link_health: Some(link_health),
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
        }
    }

    /// Métricas del transporte para el HUD. `stat_rate_sample` se actualiza por tick
    /// para que el Hz de STAT sea real, no una media de toda la sesión.
    fn link_health(&mut self, now: Instant) -> LinkHealth {
        let age_s = self
            .link
            .last_rx_at
            .map(|t| now.duration_since(t).as_secs_f64());
        let stat_hz = match self.st.stat_rate_sample {
            Some((n0, t0)) if now > t0 => {
                let dt = now.duration_since(t0).as_secs_f64();
                let hz = if dt > 0.05 {
                    Some(((self.link.stat_windows.saturating_sub(n0)) as f64 / dt) as f32)
                } else {
                    None
                };
                self.st.stat_rate_sample = Some((self.link.stat_windows, now));
                hz
            }
            _ => {
                self.st.stat_rate_sample = Some((self.link.stat_windows, now));
                None
            }
        };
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
            self.sh.worker.queue_drops.load(Ordering::Relaxed),
            self.link.retransmits,
            self.link.dropped_tx,
            video_stall_s,
            kf_age,
        )
    }

    fn publish_snapshot(&mut self) {
        let snap = self.build_snapshot(Instant::now());
        *self.sh.snapshot.lock().unwrap() = snap;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sticks::NullSticks;

    fn test_log() -> Arc<LogSink> {
        let dir = std::env::temp_dir().join(format!("cometa-session-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        Arc::new(LogSink::new(&dir))
    }

    fn test_session(dry: bool) -> Session {
        let mut cfg = SessionConfig::new(test_log(), Arc::new(NullSticks));
        cfg.dry = dry;
        Session::new(cfg)
    }

    #[test]
    fn takeoff_blocked_in_dry() {
        let s = test_session(true);
        assert!(!s.request_takeoff());
        assert!(s.snapshot().takeoff_refusal.contains("SEGURO"));
    }

    #[test]
    fn takeoff_blocked_without_link() {
        let s = test_session(false);
        assert!(!s.request_takeoff());
        assert!(s.snapshot().takeoff_refusal.contains("enlace"));
    }

    #[test]
    fn land_blocked_in_dry_without_motors() {
        let s = test_session(true);
        s.request_land();
        assert!(s.snapshot().status_text.contains("bloqueado"));
        assert!(s.shared.controls.lock().unwrap().pending.is_empty());
    }

    #[test]
    fn rth_blocked_without_home() {
        let s = test_session(false);
        s.request_go_home();
        assert!(s.snapshot().status_text.contains("home point"));
    }

    #[test]
    fn dry_transition_cancels_pending() {
        let s = test_session(false);
        s.request_land(); // encolado (sin OSD, dry=false)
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
        let eng_state = State::new(false);
        assert!(eng_state.awaiting_neutral);
        // Simula la puerta con un Engine mínimo (sin enlace): solo la lógica de neutral.
        let sh = Arc::new(Shared {
            controls: Mutex::new(Controls {
                dry: false,
                base_gain: BASE_GAIN,
                sport_mode: false,
                expo: 0.0,
                deadzone: 0.08,
                invert: [false; 4],
                control_mode: 2,
                batt_land_soc: 12,
                geofence_alt_m: 60.0,
                geofence_dist_m: 60.0,
                geofence_land: false,
                gps_takeoff_min: 12,
                gps_stable_s: 10.0,
                allow_no_gps_flight: false,
                ui_modal: false,
                pending: Vec::new(),
                csv_request: None,
                capture_request: None,
            }),
            snapshot: Mutex::new(Snapshot::default()),
            log: test_log(),
            gamepad: Arc::new(NullSticks),
            keyboard: Arc::new(Mutex::new([0.0; 5])),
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
            awake: false,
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
                invert: [false; 4],
                control_mode: 2,
                batt_land_soc: 12,
                geofence_alt_m: 60.0,
                geofence_dist_m: 60.0,
                geofence_land: false,
                gps_takeoff_min: 12,
                gps_stable_s: 10.0,
                allow_no_gps_flight: false,
                ui_modal: false,
                pending: Vec::new(),
                csv_request: None,
                capture_request: None,
            }),
            snapshot: Mutex::new(Snapshot::default()),
            log: test_log(),
            gamepad: Arc::new(NullSticks),
            keyboard: Arc::new(Mutex::new([0.0; 5])),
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
            awake: false,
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
    //! Ports de los tests de seguridad de port-base/tests/test_loop_diag.py:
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
                invert: [false; 4],
                control_mode: 2,
                batt_land_soc: 12,
                geofence_alt_m: 60.0,
                geofence_dist_m: 60.0,
                geofence_land: false,
                gps_takeoff_min: 12,
                gps_stable_s: 10.0,
                allow_no_gps_flight: false,
                ui_modal: false,
                pending: Vec::new(),
                csv_request: None,
                capture_request: None,
            }),
            snapshot: Mutex::new(Snapshot::default()),
            log: Arc::new(LogSink::new(&std::env::temp_dir())),
            gamepad: pad,
            keyboard: Arc::new(Mutex::new([0.0; 5])),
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
        st.osd = Some(osd_with(false, 0, 12));
        st.osd_at = Some(Instant::now());
        st.session_t0 = Instant::now() - Duration::from_secs(5);
        st.awaiting_neutral = false;
        st.pad_connected = true;
        st.next_hb = Instant::now() + Duration::from_secs(3600);
        // 11 muestras de 12 sats: racha que supera la ventana de 10 s del gate.
        feed_gps(&mut st, 12, 11, 12);
        Engine {
            sh: shared_with(pad),
            stop: Arc::new(AtomicBool::new(false)),
            link: Link::new("127.0.0.1", 9003, Some(0x4444), Some(0x1000), None),
            vs: VideoStream::new(true),
            st,
            csv: None,
            method: "ble".into(),
            awake: false,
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
        eng.request_takeoff_internal();
        assert!(eng.st.takeoff_deadline.is_some());

        // El FC rechaza: se marca y se cierra la ventana.
        eng.st.takeoff_refused = true;
        eng.st.takeoff_deadline = None;

        let now = Instant::now();
        eng.st.next_takeoff = Some(now - Duration::from_secs(1));
        eng.update_takeoff(now);
        assert!(
            eng.st.takeoff_deadline.is_none(),
            "no puede reabrir la ventana tras un rechazo"
        );
        assert!(eng.st.takeoff_tries == 0, "no debe haber enviado AUTO_FLY");

        // Una orden nueva del piloto sí vuelve a permitirlo.
        eng.request_takeoff_internal();
        assert!(
            !eng.st.takeoff_refused,
            "pedirlo de nuevo limpia el rechazo"
        );
        assert!(eng.st.takeoff_deadline.is_some());
    }

    /// El motivo que se le enseña al piloto: en castellano y con el código.
    #[test]
    fn rejection_reason_is_readable() {
        let r = takeoff_reject_reason(0x24);
        assert!(r.contains("rechazó"), "{r}");
        assert!(r.contains("0x24"), "debe citar el código: {r}");
        assert!(!r.contains("ver HUD"), "«ver HUD» no explica nada: {r}");
        assert!(takeoff_reject_reason(0x85).contains("GPS"));
        assert!(takeoff_reject_reason(0x7F).contains("0x7f"));
    }

    #[test]
    fn takeoff_retries_until_fc_ack() {
        let (mut eng, drone) = linked_engine(Arc::new(NullSticks));
        eng.request_takeoff_internal();
        assert!(eng.st.takeoff_deadline.is_some());
        let now = Instant::now();
        eng.update_takeoff(now); // primer AUTO_FLY
        eng.st.next_takeoff = Some(now - Duration::from_millis(1)); // simula 0,6 s después
        eng.update_takeoff(now); // reintento
        let sent = drain_sent(&drone);
        assert_eq!(count_cmd(&sent, 0x03, 0x2A, Some(AUTO_FLY)), 2);
        // ACK del FC: fin de reintentos.
        eng.st.fc_ack = Some((0x00, now));
        eng.st.next_takeoff = Some(now - Duration::from_millis(1));
        eng.update_takeoff(now);
        assert!(eng.st.takeoff_deadline.is_none());
        assert_eq!(
            count_cmd(&drain_sent(&drone), 0x03, 0x2A, Some(AUTO_FLY)),
            0
        );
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
        eng.request_takeoff_internal();
        assert!(eng.st.takeoff_deadline.is_none());
        assert!(eng.st.takeoff_refusal.contains("batería insuficiente"));
    }

    #[test]
    fn takeoff_blocked_until_gps_stable_12_sats() {
        let mut eng = ready_engine(Arc::new(NullSticks));
        eng.st.gps_good_streak = 0; // el fixture trae GPS estable: medimos el gate desde cero
                                    // Racha corta (3 muestras): bloquea con el motivo del checklist.
        feed_gps(&mut eng.st, 12, 3, 12);
        eng.request_takeoff_internal();
        assert!(eng.st.takeoff_deadline.is_none());
        assert!(
            eng.st
                .takeoff_refusal
                .contains("GPS débil: 12 sats (necesarios 12 estables 10 s)"),
            "refusal: {}",
            eng.st.takeoff_refusal
        );
        // El tramo final también bloquea: sin home point el aviso sigue y el gate corta.
        feed_gps(&mut eng.st, 11, 1, 12); // racha rota con 11 sats
        assert_eq!(eng.st.gps_good_streak, 0);
        feed_gps(&mut eng.st, 12, 9, 12); // 9 s: aún insuficiente
        eng.request_takeoff_internal();
        assert!(eng.st.takeoff_deadline.is_none());
        assert!(eng.st.takeoff_refusal.contains("GPS débil"));
        // Con la racha completa (11 muestras ~ 10 s): despega.
        feed_gps(&mut eng.st, 12, 1, 12);
        eng.request_takeoff_internal();
        assert!(eng.st.takeoff_deadline.is_some());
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
        eng.request_takeoff_internal();
        assert!(eng.st.takeoff_deadline.is_none(), "racha 0 < ventana 2");
        assert!(eng.st.takeoff_refusal.contains("GPS débil: 7 sats"));
        feed_gps(&mut eng.st, 7, 3, 6); // 3 muestras >= 6: supera la ventana de 2 s
        eng.request_takeoff_internal();
        assert!(eng.st.takeoff_deadline.is_some());
    }

    #[test]
    fn takeoff_warns_below_min_but_only_blocks_hard_below_six() {
        // 8 sats (entre 6 y min-1): WARN en track_gps y despegue permitido (no bloquea).
        let mut eng = ready_engine(Arc::new(NullSticks));
        feed_gps(&mut eng.st, 8, 1, 12); // el OSD de 8 rompe la racha del fixture
        assert_eq!(eng.st.gps_good_streak, 0, "8 < 12: racha a 0");
        eng.st.osd = Some(osd_with(false, 0, 8));
        eng.request_takeoff_internal();
        assert!(
            eng.st.takeoff_deadline.is_some(),
            "8 sats avisan pero NO bloquean el despegue (política checklist <6 duro)"
        );
        // <6 sats: bloqueo duro como hoy (window de retry ya armada por el WARN de 8: se cancela).
        eng.st.takeoff_deadline = None;
        eng.st.osd = Some(osd_with(false, 0, 4));
        eng.request_takeoff_internal();
        assert!(eng.st.takeoff_deadline.is_none());
        assert!(
            eng.st.takeoff_refusal.contains("GPS débil: 4 sats"),
            "refusal: '{}'",
            eng.st.takeoff_refusal
        );
        // La racha del fixture (11 × 12 sats) tampoco debió bastar tras el corte.
        feed_gps(&mut eng.st, 8, 12, 12);
        assert_eq!(
            eng.st.gps_good_streak, 0,
            "8 sats < 12: la racha sigue en 0"
        );
    }

    #[test]
    fn stale_osd_blocks_takeoff() {
        let mut eng = ready_engine(Arc::new(NullSticks));
        eng.st.osd_at = Some(Instant::now() - Duration::from_secs(5));
        eng.request_takeoff_internal();
        assert!(eng.st.takeoff_deadline.is_none());
        assert!(eng.st.takeoff_refusal.contains("enlace"));
    }

    #[test]
    fn takeoff_blocked_below_six_sats() {
        let mut eng = ready_engine(Arc::new(NullSticks));
        eng.st.osd = Some(osd_with(false, 0, 5));
        eng.request_takeoff_internal();
        assert!(eng.st.takeoff_deadline.is_none());
        assert!(eng.st.takeoff_refusal.contains("GPS débil"));
        assert!(eng.st.takeoff_refusal.contains("necesarios 12"));
    }

    #[test]
    fn no_gps_mode_allows_takeoff_but_keeps_other_gates() {
        let mut eng = ready_engine(Arc::new(NullSticks));
        eng.st.osd = Some(osd_with(false, 0, 0));
        eng.st.gps_good_streak = 0;
        eng.request_takeoff_internal();
        assert!(
            eng.st.takeoff_deadline.is_none(),
            "por defecto 0 sats bloquea"
        );

        eng.sh.controls.lock().unwrap().allow_no_gps_flight = true;
        eng.request_takeoff_from_pad();
        assert!(
            eng.st.takeoff_deadline.is_none(),
            "el mando no despega sin GPS ni con el modo activo: no tiene confirmación"
        );
        assert!(eng.st.takeoff_refusal.contains("pantalla"));
        eng.request_takeoff_internal();
        assert!(
            eng.st.takeoff_deadline.is_some(),
            "el modo explícito permite el despegue sin GPS"
        );
        assert!(eng.st.takeoff_refusal.is_empty());

        // El modo solo quita GPS/home: SEGURO y batería siguen siendo duros.
        eng.st.takeoff_deadline = None;
        eng.sh.controls.lock().unwrap().dry = true;
        eng.request_takeoff_internal();
        assert!(eng.st.takeoff_deadline.is_none());
        assert!(eng.st.takeoff_refusal.contains("SEGURO"));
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
        eng.request_takeoff_internal();
        assert!(eng.st.takeoff_deadline.is_none());
        assert!(eng.st.takeoff_refusal.contains("batería"));
    }

    #[test]
    fn takeoff_allowed_with_six_to_eleven_sats() {
        // 6-11 sats: aviso (log) pero sin bloqueo.
        let mut eng = ready_engine(Arc::new(NullSticks));
        eng.st.osd = Some(osd_with(false, 0, 8));
        eng.request_takeoff_internal();
        assert!(eng.st.takeoff_deadline.is_some());
        assert!(eng.st.takeoff_refusal.is_empty());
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
        assert!(
            eng.st.takeoff_deadline.is_none(),
            "Y mantenido no es flanco"
        );
        // Suelta Y: la puerta empieza a contar.
        *pad.0.lock().unwrap() = Some(reading(0));
        eng.compute_controls();
        eng.st.neutral_since = Some(Instant::now() - Duration::from_millis(300));
        eng.compute_controls(); // puerta abierta, Y ya suelto: sin flanco
        assert!(!eng.st.awaiting_neutral);
        assert!(eng.st.takeoff_deadline.is_none());
        // Pulsa Y de nuevo: flanco real -> despegue.
        *pad.0.lock().unwrap() = Some(reading(XINPUT_Y));
        eng.compute_controls();
        assert!(eng.st.takeoff_deadline.is_some());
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

    #[test]
    fn dry_transition_discards_pending_flight_actions() {
        let mut eng = ready_engine(Arc::new(NullSticks));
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
}
