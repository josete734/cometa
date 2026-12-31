//! State of Cometa and what moves it on: `turn` runs once per screen refresh, takes what
//! the drone, the camera, the keys and the page have sent, and leaves the picture ready.
//! Each screen lives in its own module below, with what it publishes and what it accepts.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use cometa_core::cred;
use cometa_core::demo_sim::{Command as SimCommand, Feed, Note, Pose, Sim, SimConfig, SimInput};
use cometa_core::demo_world::Landscape;
use cometa_core::logbuf::{Level, LogLine};
use cometa_core::session::{Snapshot, Stage};
use cometa_core::settings::{InputSource, Settings};
use cometa_core::sticks::{
    GamepadReading, XINPUT_A, XINPUT_B, XINPUT_BACK, XINPUT_DPAD_DOWN, XINPUT_DPAD_LEFT,
    XINPUT_DPAD_RIGHT, XINPUT_DPAD_UP, XINPUT_START, XINPUT_X, XINPUT_Y,
};
use cometa_core::telemetry::battery_state;
use cometa_core::video::{RgbFrame, VideoWorker};

use crate::bridge::{INSET, MAIN};
use crate::cli::Args;
use crate::controller::{ConnectEvent, ConnectKind, Controller};
use crate::format;
use crate::i18n::{fill, t};
use crate::keys::{Key, Keys, Modifiers};
use crate::menu::{self, Tab};
use crate::shell::ShellEvent;
use crate::theme::{self, Tone};
use cometa_core::sync::lock;

pub(crate) mod airspace;
pub(crate) mod alerts;
pub(crate) mod assistant;
pub(crate) mod bench;
pub(crate) mod broadcast;
mod challenge;
pub(crate) mod cockpit;
pub(crate) mod connect;
mod control;
pub(crate) mod film;
mod flight_deck;
pub(crate) mod flights;
mod hover;
pub(crate) mod lab;
#[cfg(any(windows, test))]
pub(crate) mod legion_pad;
mod legion_space;
mod lesson;
pub(crate) mod log;
pub(crate) mod maps;
pub(crate) mod models;
mod p1;
pub(crate) mod pad;
pub(crate) mod panel;
pub(crate) mod plan;
mod power;
pub(crate) mod settings;
pub(crate) mod system;
mod trace;
pub(crate) mod training;
pub(crate) mod vision;
mod visual;
mod walker;
mod wind_trial;
pub(crate) mod world;
use cometa_core::demo_guide::End as LessonEnd;

fn elrs_control_label(s: &Snapshot) -> &'static str {
    if s.crsf_gas.holding_cut {
        "Cortando"
    } else if s.stage != Stage::Live {
        "Sin confirmar"
    } else if s.crsf_gas.awaiting_disarm || (s.dry && s.fc_armed() == Some(true)) {
        "Desarmando"
    } else if s.dry && s.fc_armed() == Some(false) {
        "Desarmado"
    } else if !s.dry && s.crsf_gas.confirmed && s.fc_armed() == Some(true) {
        "Armado"
    } else {
        "Sin confirmar"
    }
}

#[derive(Debug, Clone)]
pub enum ConfirmAction {
    Calibrate {
        ticket: u64,
        opened: Instant,
    },
    GoHome,
    ArmInFlight,
    InspectElrs,
    ChangeElrsControl {
        enable: bool,
    },
    DisconnectInFlight,
    Reconnect(ConnectKind),
    RepairBle,
    ExitInFlight,
    ExitUnsaved,
    Steam,
    Takeoff {
        consent: format::TakeoffConsent,
        keyboard_verified: bool,
    },
}

#[derive(Debug, Clone)]
pub struct Confirm {
    pub title: String,
    pub text: String,
    pub ok: String,
    pub danger: bool,
    pub action: ConfirmAction,
}

/// Redacted diagnostic package ready to open the GitHub issue form.
pub struct SendDialog {
    pub preview: String,
    pub url: String,
    /// File saved under the flights folder when the URL would be too long.
    pub saved_file: Option<String>,
}

#[derive(Clone)]
pub struct Toast {
    pub text: String,
    pub tone: Tone,
    pub until: Instant,
    pub born: Instant,
    /// Said by a flight of the simulator: the next one starts without it.
    pub flight: bool,
}

/// Who paints the simulator's camera: a thread of the core, or the page.
pub enum DemoFeed {
    /// Mantiene vivo el hilo de pintado CPU hasta que se suelta.
    Cpu(#[allow(dead_code)] Feed),
    Page,
}

mod demo_bench;
mod demo_xinput;
mod pip;
mod pipeline_bench;
mod update_prompt;
use demo_bench::DemoBench;

pub struct DemoState {
    direct_pad: Option<demo_xinput::Reader>,
    /// Session-local starting charge for the next outdoor manual reset.
    meteor_charge: u8,
    hover_history: hover::History,
    lesson: lesson::Lesson,
    challenge: challenge::Challenges,
    pub builtin: bool,
    pub guide: bool,
    pub snapshot: Snapshot,
    pub worker: Arc<VideoWorker>,
    /// Reproduce un vídeo de verdad (o patrón si no hay) en el frame_slot.
    pub video: Option<cometa_core::demo_video::DemoVideo>,
    /// The simulated flight: the pilot's sticks fly it and its camera is the video.
    pub sim: Sim,
    pose: Arc<Mutex<Pose>>,
    /// Synthetic FPV camera (the default picture; a clip replaces it).
    pub fpv: Option<DemoFeed>,
    sim_at: Instant,
    pending: Duration,
    /// What flew the last step, to look `pending` ahead with.
    input: SimInput,
    thumbs: format::KeyTravel,
    frozen: bool,
    /// Pilot's view from the launch site, for practice without a target.
    observer: bool,
    visual_open: bool,
    visual_brake: bool,
    /// Pilot axes before any lesson or simulated assistance.
    visual_centered: bool,
    // Discontinuities (scene, profile, reset) must not be interpolated.
    epoch: u32,
    seq: u64,
    /// Visual phase before the pilot takes control. Never added to physics,
    /// the task clock, battery usage, or the phase of a wind gust.
    preflight: Duration,
    idle: bool,
    gesture: Option<(u64, Instant)>,
    /// Since when Back (View) is held: one second lands now, as with the drone.
    back_since: Option<Instant>,
}

/// The FPV view is painted at the Neo's own 16:9 size.
const FPV_SIZE: (u32, u32) = (960, 540);

fn camera(
    page: bool,
    pose: &Arc<Mutex<Pose>>,
    worker: &Arc<VideoWorker>,
    landscape: Landscape,
) -> DemoFeed {
    if page {
        return DemoFeed::Page;
    }
    DemoFeed::Cpu(Feed::start(
        pose.clone(),
        worker.clone(),
        FPV_SIZE,
        Some(landscape.world()),
    ))
}

impl DemoState {
    fn free_brake_profile(&self) -> bool {
        use cometa_core::demo_sim::SimProfile;
        self.fpv.is_some()
            && self.video.is_none()
            && !self.challenge.active()
            && !self.challenge.finished()
            && !self.lesson.active()
            && !self.lesson.has_drill()
            && matches!(
                self.sim.profile(),
                SimProfile::MeteorElrs | SimProfile::WhoopAngle
            )
    }

    fn camera(&self, page: bool) -> DemoFeed {
        camera(page, &self.pose, &self.worker, self.sim.world().landscape())
    }

    fn new(page: bool, settings: &Settings, site: Landscape) -> Self {
        let worker = VideoWorker::new(
            |stats| Box::new(cometa_core::video::NullDecoder { stats }),
            8,
        );
        worker.start();
        let worker = Arc::new(worker);
        let mut snap = cometa_core::demo::demo_snapshot();
        snap.dry = false;
        snap.recording = false;
        let mut sim = Sim::with_world(&snap, site.world());
        sim.meteor_soft_gas = true;
        // Arranque en vuelo estacionario a 3 m sobre el claro de HOME.
        sim.reset_free_flight(false, false);
        sim.write(&mut snap, &Self::sim_config(settings));
        let pose = Arc::new(Mutex::new(sim.pose()));
        let fpv = Some(camera(page, &pose, &worker, site));
        Self {
            direct_pad: None,
            snapshot: snap,
            worker,
            video: None,
            builtin: true,
            guide: true,
            lesson: Default::default(),
            challenge: Default::default(),
            sim,
            pose,
            fpv,
            meteor_charge: 100,
            hover_history: Default::default(),
            sim_at: Instant::now(),
            pending: Duration::ZERO,
            input: SimInput::neutral(),
            thumbs: Default::default(),
            frozen: false,
            observer: false,
            visual_open: false,
            visual_brake: false,
            visual_centered: false,
            epoch: 0,
            seq: 0,
            preflight: Duration::ZERO,
            idle: true,
            gesture: None,
            back_since: None,
        }
    }

    /// A challenge brings its own weather; leaving it gives back the pilot's.
    fn leave_challenge(&mut self, wind: [bool; 2]) {
        if !(self.challenge.active() || self.challenge.finished()) {
            return;
        }
        self.challenge.reset();
        // The Meteor keeps its own wind setting, which no challenge touches.
        if self.sim.profile() != cometa_core::demo_sim::SimProfile::MeteorElrs {
            self.sim.set_wind(wind[0]);
        }
    }

    fn cut(&mut self) {
        // The next interpolated picture must not reuse a stick command
        // from the previous attempt before the first full physics step.
        self.input = SimInput::neutral();
        self.hover_history = Default::default();
        self.visual_brake = false;
        self.visual_open = false;
        self.visual_centered = false;
        self.epoch = self.epoch.wrapping_add(1);
        self.seq = 0;
        self.preflight = Duration::ZERO;
        self.sim_at = Instant::now();
        self.pending = Duration::ZERO;
        self.gesture = None;
        self.idle = true;
        self.back_since = None;
        *lock(&self.pose) = self.sim.pose();
    }

    /// Sim settings from the pilot's own (the same ones the engine applies).
    fn sim_config(settings: &Settings) -> SimConfig {
        SimConfig {
            gain: settings.gain,
            batt_land_soc: settings.batt_land_soc,
            geofence_alt_m: settings.geofence_alt_m,
            geofence_dist_m: settings.geofence_dist_m,
            geofence_land: settings.geofence_land,
        }
    }
}
impl Drop for DemoState {
    fn drop(&mut self) {
        self.fpv = None;
        if let Some(mut v) = self.video.take() {
            v.stop();
        }
        self.worker.stop();
    }
}

pub struct AppOptions {
    pub args: Args,
    pub settings: Settings,
    pub controller: Controller,
    pub demo_close_s: Option<f64>,
    pub settings_path: PathBuf,
    /// The stored settings could not be read: these are the factory ones.
    pub settings_lost: bool,
}

/// Estado del hold antiparpadeo de cajas (v. F1.2a en el plan).
type HoldState = (
    Vec<cometa_core::encounters::Box>,
    std::collections::BTreeSet<usize>,
    Instant,
    (u32, u32),
);

/// Boxes, which of them are confirmed, and the size of their picture.
type HeldBoxes = (
    Vec<cometa_core::encounters::Box>,
    std::collections::BTreeSet<usize>,
    u32,
    u32,
);

/// A queued HEVC chunk can contain several frames. These independent session
/// counters must not be added into a single loss total.
pub(crate) struct HevcCounters {
    pub original: u64,
    pub queue: u64,
    pub waiting: u64,
    pub replaced: u64,
    corrupt: u64,
    frames_gpu: u64,
}

const FLIGHT_UNRESOLVED: &str =
    "Simulador bloqueado tras un corte en vuelo. Falta confirmar que el dron está en tierra y desarmado.";

/// Drivers drop the system id or the FC mode when telemetry expires.
/// Remember what this session has actually reported. These values can
/// prolong a hold but are never evidence of a landing.
#[derive(Default)]
struct LinkEvidence {
    method: String,
    serial: String,
    elrs_armed: bool,
}

fn recent_link_reading(age: Option<f64>) -> bool {
    age.is_some_and(|age| (0.0..=cometa_core::session::LINK_LOST_TIMEOUT_S).contains(&age))
}

impl LinkEvidence {
    fn observe(&mut self, s: &Snapshot) {
        if self.method != s.method {
            self.method.clone_from(&s.method);
            self.serial.clear();
            self.elrs_armed = false;
        }
        if !s.serial_hex.is_empty() && s.serial_hex != self.serial {
            self.serial.clone_from(&s.serial_hex);
        }
        if s.method == "crsf" {
            match s.fc_armed() {
                Some(true) => self.elrs_armed = true,
                Some(false) if s.stage == Stage::Live && recent_link_reading(s.link_age_s) => {
                    self.elrs_armed = false;
                }
                _ => {}
            }
        }
    }

    fn serial_for<'a>(&'a self, s: &'a Snapshot) -> &'a str {
        if s.serial_hex.is_empty() && self.method == s.method {
            &self.serial
        } else {
            &s.serial_hex
        }
    }
}

/// A connection attempt can clear both the banner and the last snapshot.
/// Remember each interrupted link until its own live ground disconnect.
struct InterruptedFlight {
    method: String,
    serial: String,
}

impl InterruptedFlight {
    fn identifies(&self, method: &str, serial: &str) -> bool {
        let neo = |method: &str| matches!(method, "ble" | "wifi" | "udp");
        !self.serial.is_empty()
            && self.serial == serial
            && (self.method == method || (neo(&self.method) && neo(method)))
    }

    fn grounded(&self, s: &Snapshot) -> bool {
        // A transport change needs a positive Neo serial match. Without
        // an identity the original transport is the only one we can use.
        let same_link = if self.serial.is_empty() {
            self.method == s.method
        } else {
            self.identifies(&s.method, &s.serial_hex)
        };
        if s.stage != Stage::Live
            || self.method.is_empty()
            || !same_link
            || !recent_link_reading(s.link_age_s)
            || s.landing_active
            || s.taking_off
            || s.motors_running()
        {
            return false;
        }
        if s.method == "crsf" {
            // The driver expires the mode report independently of attitude.
            return s.dry && !s.crsf_gas.awaiting_disarm && s.fc_armed() == Some(false);
        }
        // As in the Neo driver, use recent motor and in-air flags (checked
        // above). The separate on_ground bit is unreliable on the Neo 1.
        recent_link_reading(s.osd_age_s)
            && s.osd.as_ref().is_some_and(|osd| {
                matches!(s.method.as_str(), "ble" | "wifi" | "udp")
                    || (s.method == "mavlink" && osd.on_ground)
            })
    }
}

pub struct CometaApp {
    pub controller: Controller,
    pub settings: Settings,
    pub settings_path: PathBuf,
    settings_lost: bool,
    pub snapshot: Snapshot,
    pub(crate) snapshot_at: Option<Instant>,
    pub banner_stage: String,
    pub banner_text: String,
    /// Only a normal ground disconnect can make a disconnected banner
    /// eligible for practice. Losing the link does not establish a landing.
    ground_disconnect: bool,
    link_evidence: LinkEvidence,
    interrupted_flights: Vec<InterruptedFlight>,
    pub video_live: bool,
    pub fps: f32,
    last_frame_at: Option<Instant>,
    fps_counter: u32,
    fps_t0: Instant,
    /// Textura nativa registrada una sola vez para el renderizador 3D GPU de la demo.
    pub(crate) renderer: world::Renderer,
    /// Escala de calidad del renderizador 3D GPU (0.50 / 0.75 / 1.00; solo sesión demo).
    pub gpu_quality_scale: f32,
    bench: Option<DemoBench>,
    /// Último frame mostrado, para el fallback de la foto (Arc: sin copias por frame).
    pub last_rgb: Option<Arc<RgbFrame>>,
    visual: visual::Feed,
    power: power::Ledger,
    thermal: p1::Reader,
    // Telemetría al recibir la imagen, antes de que el piloto pulse MARCAR.
    frame_position: Option<(f64, f64)>,
    frame_height: Option<f64>,
    /// FAUNA: detección YOLO + avistamientos (experimental).
    pub library: crate::models::Library,
    pub detection: Option<Arc<cometa_core::detect::DetectionService>>,
    pub sightings: Option<Arc<cometa_core::sightings::SightingStore>>,
    // Only confirmed writes can be updated by a later merge. Pending IDs
    // are scoped to this source, even if a disk write outlives the camera.
    pending_sightings: std::collections::HashMap<u64, u64>,
    encounter_saved: std::collections::HashMap<u64, u64>,
    detect_frame: cometa_core::detect::FrameSlot,
    /// ASISTENTE: chat LLM (historial, borrador, streaming en curso).
    pub chat: crate::chat::ChatState,
    /// Voz local F12. El audio no sale de este estado en RAM.
    pub voice: crate::voice::VoiceUi,
    /// Panel web local de solo lectura (HTTP en loopback/LAN/tailnet).
    pub web_panel: crate::web_panel::WebPanel,
    /// Panel persistente en Cometapp Cloud (sincronización opcional).
    pub cloud_panel: crate::web_panel::CloudPanel,
    /// What the assistant page knows: key, models of the provider and voice.
    pub assistant: assistant::Desk,
    /// Actualizaciones desde las releases de GitHub (AJUSTES · Actualizaciones).
    pub updater: cometa_core::update::Updater,
    /// Hold antiparpadeo de cajas. La inferencia va a 12 Hz y la UI a 60:
    /// sin hold, las cajas parpadean. (cajas, confirmadas, instante, tamaño).
    hold_state: Mutex<Option<HoldState>>,
    /// Resolución nativa del stream (la primera que llega, nunca la ya escalada).
    pub video_src: Option<(u32, u32)>,
    pub menu_open: bool,
    pub autopilot: crate::autopilot::Autopilot,
    pub stream: crate::stream::Stream,
    /// METEOROLOGÍA opt-in: consulta Open-Meteo solo si el piloto lo activa.
    pub weather: crate::weather::Weather,
    /// ADS-B opt-in: sin red hasta que el piloto lo activa.
    pub traffic: crate::traffic::Traffic,
    /// Endpoint MAVLink del panel de conexión (udpin/udpout).
    pub mavlink_endpoint: String,
    /// Host del preset DroneBridge. El endpoint resultante es `udpout:<host>:14550`.
    pub dronebridge_host: String,
    pub menu_tab: Tab,
    pub settings_page: menu::SettingsPage,
    pub(crate) panel: settings::State,
    pub log_lines: Vec<LogLine>,
    log_seq: u64,
    pub log_counts: (u64, u64),
    errs_seen: u64,
    pub ssid: String,
    pub psk: String,
    pub journal: crate::mission::Journal,
    pub missions: crate::atlas_ui::Center,
    pub map_studio: crate::map_studio::MapStudio,
    maps_page: maps::State,
    lab: lab::State,
    pub player: crate::player::MissionPlayer,
    pub batteries: cometa_core::batteries::BatteryStore,
    prev_airborne: bool,
    pub(crate) alerts: alerts::AlertManager,
    controls: control::ManualControl,
    real_flight_started: Option<Instant>,
    real_flight_min_cell_mv: Option<u32>,
    flight_pack: Option<(String, u8)>,
    retry_battery_save: Option<Instant>,
    pub recorder: crate::record::Recorder,
    pub recovery: crate::recovery::Recovery,
    pub(crate) flights: flights::Flights,
    pub layout: crate::layout::Editor,
    /// Pilot position, the drone's last known one and the HUD minimap.
    pub tracker: crate::minimap::Tracker,
    /// Banco USB de solo lectura (CONEXIÓN → Betaflight).
    pub banco: crate::banco::Banco,
    pub crsf_ports: crate::devices::DevicePicker,
    pub crsf_baud: u32,
    pub crsf_arm_channel: u8,
    pub(crate) crsf_angle_curve: bool,
    pub(crate) crsf_soft_gas: bool,
    /// Marca elegida en CONEXIÓN: cada una lleva a su propio panel.
    pub connect_brand: String,
    /// Capturadora HDMI-USB (vídeo de un VRX externo) y su lista de dispositivos.
    pub capture: Option<cometa_core::drivers::capture::CaptureSource>,
    pub capture_devices: crate::devices::DevicePicker,
    pub capture_worker: Option<Arc<cometa_core::video::VideoWorker>>,
    pip: pip::Pip,
    pipeline: pipeline_bench::Monitor,
    pub dry: bool,
    /// ELRS: driver frames counted at the last SEGURO/ARMADO request. The UI
    /// follows the driver's own `dry` only once frames built after it went out.
    elrs_sync_tx: u64,
    pub gimbal_target: f64,
    pub confirm: Option<Confirm>,
    /// Which question `confirm` is: an answer to an older one is ignored.
    confirm_id: u64,
    pub send_diag: Option<SendDialog>,
    pub toasts: VecDeque<Toast>,
    force_btn_hold: Option<Instant>,
    /// The button is still held, but that press no longer counts.
    force_btn_spent: bool,
    f_hold: Option<Instant>,
    f_fired: bool,
    pub rec_since: Option<Instant>,
    was_recording: bool,
    pub pad_check: Option<PadCheck>,
    pub pad_reading: Option<GamepadReading>,
    #[cfg(any(windows, test))]
    legion: legion_pad::Input,
    pad_seen: Option<bool>,
    pad_slot: Option<u8>,
    pad_buttons: u16,
    pad_unfocused: bool,
    accept_after: Option<Instant>,
    other_slots_seen: Vec<u8>,
    other_moving_warned: bool,
    /// ¿El mando está «mudo»? (los sticks se mueven por HID y XInput llega a cero)
    pub pad_mute: bool,
    /// Only populated on a fresh silent-controller warning at Home.
    legion_space_hint: Option<bool>,
    pad_mute_watch: cometa_core::legion_hid::MuteWatch,
    dry_hint_since: Option<Instant>,
    dry_hint_next: Option<Instant>,
    pub pad_hogs: Vec<String>,
    /// The controller wizard, open in the controller tab.
    pub pad_wizard: Option<crate::pad_wizard::Wizard>,
    pad_hogs_shown: Vec<String>,
    pad_hogs_shared: Arc<Mutex<Vec<String>>>,
    pad_hogs_polling: Arc<AtomicBool>,
    pad_hogs_at: Instant,
    pub demo: Option<DemoState>,
    /// The aircraft the simulator flies, now or the next time it opens.
    pub(crate) sim_craft: cometa_core::demo_sim::SimProfile,
    /// Local simulator choices only. Never copied into the real pilot settings.
    demo_site: Landscape,
    demo_workshop: bool,
    demo_interior: cometa_core::interiors::Interior,
    demo_sound: bool,
    demo_wind: [bool; 2],
    /// Challenge marks while the simulator is closed.
    demo_marks: challenge::Challenges,
    /// Pausa de la demo: mientras está abierta la simulación no avanza.
    pub demo_paused: bool,
    /// Ajustes reales guardados al entrar en la demo: al salir se restauran.
    real_settings: Option<Settings>,
    /// Suelta los sticks hasta que vuelvan al centro (menú, diálogo, clip, foco).
    sticks_hold: bool,
    /// Un cambio o desconexión de mando fuerza neutro en el siguiente tick.
    pad_hold_frame: bool,
    /// Keyboard and focus of the window in this turn.
    pub(crate) keys: Keys,

    started: Instant,
    demo_close_s: Option<f64>,
    pub fullscreen: bool,
    /// F8 amplía el vídeo y recuerda si F11 ya estaba activo.
    pub immersive: bool,
    restore_window: bool,
    fullscreen_applied: bool,
    pub ip: String,
    pub port: u16,
    record_path: Option<PathBuf>,
    /// MAVLink endpoint of this session, saved once telemetry proves it.
    pending_mavlink: Option<String>,
    /// The app has decided to close: nothing is flying, or the pilot said yes.
    pub(crate) leaving: bool,
    auto_connect: Option<AutoConnect>,
    pub key_axes: [f64; 5],
    /// Since when pad and keyboard are both neutral, for safe source changes.
    input_neutral_since: Option<Instant>,
    /// The window and the page server, as seen from here.
    pub(crate) host: crate::bridge::Host,
    pub(crate) basemap: Arc<crate::basemap::Shelf>,
    pub(crate) page: crate::bridge::Page,
    /// Size of the picture on screen, frozen or not.
    pub(crate) shown: Option<(u32, u32)>,
    /// The flight so far, for the line under the picture and the small map.
    trace: trace::Trace,
    /// Steps of the connection behind us: a failure forgets where it stopped.
    link_steps: usize,
}

/// Fecha YYYY-MM-DD del fichero de vuelo más reciente, si el nombre la trae.
/// El nombre completo no sale: puede no ser un dato que la voz deba repetir.
fn latest_flight_day() -> (bool, Option<String>) {
    let Ok(entries) = std::fs::read_dir(cred::flights_dir()) else {
        return (false, None);
    };
    let mut best: Option<(std::time::SystemTime, Option<String>)> = None;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let keep = (name.starts_with("telemetria-") && name.ends_with(".csv"))
            || name.starts_with("informe-")
            || name.ends_with(".mp4");
        if !keep {
            continue;
        }
        let modified = entry
            .metadata()
            .ok()
            .and_then(|meta| meta.modified().ok())
            .unwrap_or(std::time::SystemTime::UNIX_EPOCH);
        let replace = best.as_ref().is_none_or(|(when, _)| modified >= *when);
        if replace {
            best = Some((modified, calendar_day_in(&name)));
        }
    }
    match best {
        None => (false, None),
        Some((_, day)) => (true, day),
    }
}

fn calendar_day_in(name: &str) -> Option<String> {
    let bytes = name.as_bytes();
    if bytes.len() < 10 {
        return None;
    }
    for i in 0..=bytes.len() - 10 {
        let raw = &bytes[i..i + 10];
        if raw[4] != b'-' || raw[7] != b'-' {
            continue;
        }
        if !raw[..4].iter().all(u8::is_ascii_digit)
            || !raw[5..7].iter().all(u8::is_ascii_digit)
            || !raw[8..10].iter().all(u8::is_ascii_digit)
        {
            continue;
        }
        let month: u8 = std::str::from_utf8(&raw[5..7])
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(0);
        let day: u8 = std::str::from_utf8(&raw[8..10])
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(0);
        if (1..=12).contains(&month) && (1..=31).contains(&day) {
            return std::str::from_utf8(raw).ok().map(str::to_string);
        }
    }
    None
}

#[derive(Debug, Clone, Copy)]
enum AutoConnect {
    Ble,
    Udp,
    Wifi,
}

#[derive(Default)]
pub(crate) struct PadCheck {
    #[cfg(any(windows, test))]
    probe: Option<legion_pad::Probe>,
    pub axes: u16,
    pub buttons: u16,
    pub neutral: bool,
    started: bool,
}
impl PadCheck {
    fn observe(&mut self, p: GamepadReading) {
        let axes = [p.lx, p.ly, p.rx, p.ry];
        self.neutral =
            axes.iter().all(|v| v.abs() < 0.1) && p.lt < 0.1 && p.rt < 0.1 && p.buttons == 0;
        #[cfg(any(windows, test))]
        if self.probe.is_some() {
            self.neutral = legion_pad::released(p);
        }
        self.started |= self.neutral;
        if !self.started {
            return;
        }
        self.buttons |= p.buttons;
        for (i, x) in axes.into_iter().enumerate() {
            if x.abs() > 0.75 {
                self.axes |= 1 << (2 * i + usize::from(x > 0.));
            }
        }
        if p.lt > 0.75 {
            self.axes |= 256;
        }
        if p.rt > 0.75 {
            self.axes |= 512;
        }
    }
    pub fn complete(&self) -> bool {
        self.neutral && self.axes == 1023 && self.buttons & 0xf3ff == 0xf3ff
    }
}

impl CometaApp {
    pub fn new(opts: AppOptions) -> Self {
        // Siempre arranca en SEGURO (decisión de José, 11-dic-2026): ningún mando
        // llega al dron hasta que el piloto lo quite a mano en esta sesión.
        // El modo demo no tiene dron: arrancar en SEGURO solo pintaría el aviso
        // de «motores en marcha» en todas las capturas.
        let dry = !opts.args.demo;
        let mut snapshot = Snapshot {
            dry,
            ..Default::default()
        };
        let mut settings = opts.settings;
        // A demo or a direct connection must not start a network check.
        let check_updates = settings.check_updates && !opts.args.demo;
        if let Some(g) = opts.args.gain {
            settings.gain = g.clamp(0.1, 1.0);
        }
        let cached = cred::load_credentials(None);
        let ssid = if opts.args.ssid.is_empty() {
            cached.as_ref().map(|c| c.ssid.clone()).unwrap_or_default()
        } else {
            opts.args.ssid.clone()
        };
        let psk = if opts.args.psk.is_empty() {
            cached
                .as_ref()
                .map(|c| c.passphrase.clone())
                .unwrap_or_default()
        } else {
            opts.args.psk.clone()
        };
        let bench = opts.args.demo_bench.map(DemoBench::new);
        let demo = opts.args.demo.then(|| {
            let mut demo = DemoState::new(false, &settings, Landscape::Encinar);
            if opts.args.demo_xinput {
                demo.direct_pad = Some(demo_xinput::Reader::start());
                opts.controller.log.info("[demo] input=direct_xinput");
            }
            demo
        });
        if let Some(d) = &demo {
            snapshot = d.snapshot.clone();
        }
        // Remembered connection data (endpoint, bridge IP, ELRS baud and channel).
        let link = (
            settings.mavlink_endpoint.clone(),
            settings.dronebridge_host.clone(),
            settings.crsf_baud,
            settings.crsf_arm_channel,
        );
        let last_transport = settings.last_transport.clone();
        let now = Instant::now();
        let auto_connect = if opts.args.demo {
            None
        } else if opts.args.ble {
            Some(AutoConnect::Ble)
        } else if opts.args.no_wifi {
            Some(AutoConnect::Udp)
        } else if !opts.args.ssid.is_empty() && !opts.args.psk.is_empty() {
            Some(AutoConnect::Wifi)
        } else {
            None
        };
        let check_updates = check_updates && auto_connect.is_none();
        let mut tracker_settings = settings.clone();
        if opts.args.demo {
            tracker_settings.pilot_ip_location = false;
        }
        let tracker = crate::minimap::Tracker::new(&tracker_settings);
        let mut app = Self {
            controller: opts.controller,
            settings,
            settings_path: opts.settings_path.clone(),
            settings_lost: opts.settings_lost,
            snapshot,
            snapshot_at: None,
            ground_disconnect: false,
            link_evidence: LinkEvidence::default(),
            interrupted_flights: Vec::new(),
            banner_stage: if opts.args.demo {
                "demo".into()
            } else {
                "idle".into()
            },
            banner_text: if opts.args.demo {
                "Simulador · Sin dron".into()
            } else {
                "Enciende el dron y pulsa Conectar".into()
            },
            video_live: false,
            fps: 0.0,
            last_frame_at: None,
            fps_counter: 0,
            fps_t0: now,
            renderer: Default::default(),
            gpu_quality_scale: world::default_quality_scale(),
            bench,
            last_rgb: None,
            visual: visual::Feed::default(),
            power: power::Ledger::default(),
            thermal: p1::Reader::default(),
            frame_position: None,
            frame_height: None,
            library: crate::models::Library::new(),
            detection: None,
            sightings: None,
            pending_sightings: std::collections::HashMap::new(),
            encounter_saved: std::collections::HashMap::new(),
            detect_frame: Arc::new(Mutex::new(None)),
            chat: crate::chat::ChatState::default(),
            voice: crate::voice::VoiceUi::default(),
            web_panel: crate::web_panel::WebPanel::default(),
            cloud_panel: crate::web_panel::CloudPanel::default(),
            assistant: Default::default(),
            updater: {
                let u = cometa_core::update::Updater::default();
                if check_updates {
                    u.check();
                }
                u
            },
            hold_state: Mutex::new(None),
            video_src: None,
            menu_open: false,
            autopilot: Default::default(),
            stream: Default::default(),
            weather: Default::default(),
            traffic: Default::default(),
            mavlink_endpoint: link.0,
            dronebridge_host: link.1,
            menu_tab: Tab::Connection,
            settings_page: Default::default(),
            panel: settings::State::new(&opts.settings_path),
            log_lines: Vec::new(),
            log_seq: 0,
            log_counts: (0, 0),
            errs_seen: 0,
            ssid,
            psk,
            crsf_baud: link.2,
            crsf_arm_channel: link.3,
            crsf_angle_curve: false,
            crsf_soft_gas: true,
            journal: crate::mission::Journal::new(),
            missions: crate::atlas_ui::Center::new(),
            map_studio: crate::map_studio::MapStudio::default(),
            maps_page: Default::default(),
            lab: Default::default(),
            player: crate::player::MissionPlayer::default(),
            batteries: cometa_core::batteries::BatteryStore::load(&cometa_core::cred::config_dir()),
            prev_airborne: false,
            alerts: Default::default(),
            controls: Default::default(),
            real_flight_started: None,
            real_flight_min_cell_mv: None,
            flight_pack: None,
            retry_battery_save: None,
            recorder: crate::record::Recorder::default(),
            recovery: crate::recovery::Recovery::default(),
            flights: Default::default(),
            layout: crate::layout::Editor::load(),
            tracker,
            banco: Default::default(),
            crsf_ports: crate::devices::DevicePicker::default(),
            connect_brand: connect::brand_for(&last_transport).into(),
            capture: None,
            capture_devices: crate::devices::DevicePicker::default(),
            capture_worker: None,
            pip: pip::Pip::default(),
            pipeline: pipeline_bench::Monitor::from_env(),
            dry,
            elrs_sync_tx: 0,
            pending_mavlink: None,
            gimbal_target: -15.0,
            confirm: None,
            confirm_id: 0,
            send_diag: None,
            toasts: VecDeque::new(),
            force_btn_hold: None,
            force_btn_spent: false,
            f_hold: None,
            f_fired: false,
            rec_since: None,
            was_recording: false,
            pad_check: None,
            pad_reading: None,
            #[cfg(any(windows, test))]
            legion: Default::default(),
            pad_seen: None,
            pad_slot: None,
            pad_buttons: 0,
            pad_unfocused: false,
            accept_after: None,
            other_slots_seen: Vec::new(),
            other_moving_warned: false,
            pad_wizard: None,
            pad_mute: false,
            legion_space_hint: None,
            pad_mute_watch: cometa_core::legion_hid::MuteWatch::default(),
            dry_hint_since: None,
            dry_hint_next: None,
            pad_hogs: Vec::new(),
            pad_hogs_shown: Vec::new(),
            pad_hogs_shared: Arc::new(Mutex::new(Vec::new())),
            pad_hogs_polling: Arc::new(AtomicBool::new(false)),
            pad_hogs_at: now - Duration::from_secs(5),
            demo,
            demo_site: Landscape::Encinar,
            demo_workshop: false,
            demo_interior: Default::default(),
            demo_sound: true,
            demo_wind: [true, false],
            demo_marks: Default::default(),
            demo_paused: false,
            real_settings: None,
            sticks_hold: false,
            pad_hold_frame: false,
            keys: Keys::default(),

            started: now,
            demo_close_s: opts.demo_close_s,
            fullscreen: cfg!(windows),
            immersive: false,
            restore_window: false,
            fullscreen_applied: false,
            ip: opts.args.ip,
            port: opts.args.port,
            record_path: opts.args.record,
            leaving: false,
            auto_connect: None,
            key_axes: [0.0; 5],
            input_neutral_since: None,
            host: crate::bridge::Host::idle(),
            basemap: crate::basemap::Shelf::new(cometa_core::cred::config_dir().join("maps")),
            page: Default::default(),
            shown: None,
            trace: Default::default(),
            link_steps: 0,
            sim_craft: Default::default(),
        };
        if auto_connect.is_some() {
            app.auto_connect = auto_connect;
        }
        if app.demo.is_some() {
            app.real_settings = Some(app.settings.clone());
            app.controller
                .log
                .demo
                .store(true, std::sync::atomic::Ordering::Relaxed);
            app.controller
                .log
                .info("[demo] session simulated=true drone=off wifi=off ble=off");
            app.controller.set_banner("demo", "Simulador · Sin dron");
        }
        app.init_detection();
        app
    }

    // ------------------------------------------------------------------
    // Estado por frame
    // ------------------------------------------------------------------

    /// Feed the web panel's read-only live card (battery, link, wind, ENAIRE).
    /// No control data leaves the app: the browser stays read-only.
    fn publish_panel_live(&mut self) {
        let local_due = self.web_panel.live_due();
        let cloud_due = self.cloud_panel.live_due(&self.settings);
        if !local_due && !cloud_due {
            return;
        }
        let demo = self.demo.is_some();
        let in_link = format::in_link(self.snapshot.stage);
        let stage = if demo {
            "demo"
        } else if in_link {
            "live"
        } else {
            "ground"
        };
        let method = self.snapshot.method.clone();
        let battery = self
            .snapshot
            .battery_percent()
            .filter(|_| demo || (in_link && !self.snapshot.stale_neo_battery()));
        let (link, link_age_s) = match &self.snapshot.link_health {
            Some(lh) => {
                let quality = match lh.quality {
                    cometa_core::link_health::LinkQuality::Good => "good",
                    cometa_core::link_health::LinkQuality::Fair => "fair",
                    cometa_core::link_health::LinkQuality::Poor => "poor",
                    cometa_core::link_health::LinkQuality::Unknown => "unknown",
                };
                (quality, lh.age_s)
            }
            None if in_link => ("unknown", None),
            None => ("off", None),
        };
        let now = chrono::Utc::now().timestamp();
        let weather_state = self
            .weather
            .status(demo, self.settings.weather_enabled, now);
        let (weather, wind_ms) = match weather_state {
            cometa_core::weather::WeatherState::Fresh
            | cometa_core::weather::WeatherState::Stale => {
                if let Some(data) = self.weather.data.as_ref() {
                    let assessed = cometa_core::weather::assess(data);
                    let code = if assessed.limit {
                        "limit"
                    } else if assessed.warning {
                        "advisory"
                    } else {
                        "calm"
                    };
                    let wind = assessed.mean_ms.round().clamp(0.0, 200.0) as u16;
                    (code, Some(wind))
                } else {
                    ("nodata", None)
                }
            }
            cometa_core::weather::WeatherState::Off | cometa_core::weather::WeatherState::Demo => {
                ("off", None)
            }
            _ => ("nodata", None),
        };
        let (enaire, enaire_label) = if !self.settings.enaire_show {
            ("off".to_string(), String::new())
        } else {
            let zone = crate::enaire::cabin_status(self);
            (
                zone.log_token().to_string(),
                crate::enaire::state_label(zone).to_string(),
            )
        };
        let view = crate::web_panel::LiveView {
            updated: now.max(0) as u64,
            stage: stage.into(),
            method,
            demo,
            battery,
            link: link.into(),
            link_age_s,
            wind_ms,
            weather: weather.into(),
            enaire,
            enaire_label,
        };
        if cloud_due {
            self.cloud_panel.publish_live(&self.settings, &view);
        }
        if local_due {
            self.web_panel.publish_live(view);
        }
    }

    fn pre_frame(&mut self) {
        if self.pipeline.active(self.bench.is_some()) {
            let (queued, drops) = self.pipeline_counters();
            self.pipeline.observe(
                self.bench.is_some(),
                self.demo.is_some(),
                queued,
                drops,
                &self.settings_path.with_file_name("pipeline-p95.json"),
            );
        }
        self.sync_modal();
        self.web_panel.sync(&self.settings);
        if let Some((message, ok)) = self.cloud_panel.tick(&self.settings) {
            self.toast(message, if ok { Tone::Ok } else { Tone::Warn });
        }
        self.publish_panel_live();
        // En la Legion, asegurar pantalla completa en el primer tick: el builder a
        // veces llega a Windows como ventana normal (recuerdo del estado anterior).
        if self.fullscreen && !self.fullscreen_applied {
            self.fullscreen_applied = true;
            self.host.window(ShellEvent::Fullscreen(true));
        }
        // The engine of the graphics card is not tried beside an aircraft, however it connected.
        if matches!(self.library.job(), Some(crate::models::Kind::Gpu)) && models::blocked(self) {
            self.library.cancel();
        }
        if let Some(result) = self.library.poll() {
            match result {
                Ok((selected, note)) => {
                    let usable =
                        selected.filter(|id| {
                            self.library.catalog.by_id(id).is_some_and(|d| {
                                crate::models::supports(d, self.settings.detect_mode)
                            }) && (self.demo.is_some() || !self.update_blocked())
                        });
                    // A new weight keeps its id: the engine must reload either way.
                    // One that already runs with others does not push them out.
                    if let Some(id) =
                        usable.filter(|id| !crate::models::selected(self).contains(id))
                    {
                        self.set_vision_models(&[id]);
                    } else {
                        self.reload_vision();
                    }
                    self.toast(
                        note,
                        if note == crate::models::INTEGRITY_ERROR {
                            Tone::Warn
                        } else {
                            Tone::Info
                        },
                    );
                }
                Err(reason) => self.toast(reason, Tone::Warn),
            }
        }
        // Banner del hilo de conexión.
        let (stage, text) = self.controller.banner();
        if stage != self.banner_stage || text != self.banner_text {
            self.banner_stage = stage;
            self.banner_text = text.clone();
            // The other steps are already on the cockpit and on Connection.
            match self.banner_stage.as_str() {
                "error" => self.toast(text, Tone::Danger),
                "ble_button" | "retry" => self.toast(text, Tone::Warn),
                _ => {}
            }
        }
        // Resultado de la conexión.
        for event in self.controller.poll_connect() {
            match event {
                ConnectEvent::Done(ok) => {
                    let creds = ok.creds.clone();
                    let settings = self.settings.clone();
                    if let Some((port, baud, arm)) = ok.crsf.clone() {
                        self.edit_settings(|s| s.remember_crsf(baud, arm));
                        // Enlace por módulo ELRS: sesión CRSF, sin Wi-Fi ni UDP.
                        self.dry = true;
                        // A new session counts its frames from zero again.
                        self.elrs_sync_tx = 0;
                        self.crsf_angle_curve = false;
                        self.crsf_soft_gas = true;
                        self.controller.start_crsf_session(
                            port,
                            baud,
                            arm,
                            self.settings.gain,
                            &settings,
                        );
                        continue;
                    }
                    if let Some(endpoint) = ok.mavlink.clone() {
                        self.pending_mavlink = Some(endpoint.clone());
                        // Vehículo MAVLink: el endpoint es todo el enlace.
                        self.dry = true;
                        self.controller.start_mavlink_session(
                            endpoint,
                            self.settings.gain,
                            &settings,
                        );
                        continue;
                    }
                    self.controller.start_session(
                        *ok,
                        &self.ip,
                        self.port,
                        self.dry,
                        self.settings.gain,
                        &settings,
                        self.record_path.clone(),
                    );
                    if let Some(c) = creds {
                        self.ssid = c.ssid;
                        self.psk = c.passphrase;
                    }
                }
                ConnectEvent::Failed(msg) => self.toast(msg, Tone::Danger),
            }
        }
        self.controller.poll_retry();
        self.controller.poll();
        for (tone, msg) in self.controller.drain_notices() {
            self.toast(msg, tone);
        }
        // Auto-conexión pedida por la línea de comandos.
        if let Some(kind) = self.auto_connect {
            if self.started.elapsed() >= Duration::from_millis(150) {
                self.auto_connect = None;
                match kind {
                    AutoConnect::Ble => self.connect(ConnectKind::Ble),
                    AutoConnect::Udp => self.connect(ConnectKind::Udp),
                    AutoConnect::Wifi => self.connect(ConnectKind::Wifi {
                        ssid: self.ssid.clone(),
                        psk: self.psk.clone(),
                    }),
                }
            }
        }
        // Poll once, before the simulated vehicle moves. Keep the driver's
        // own sampling and the order of its UI work unchanged in live flight.
        let demo_input = self.demo.is_some();
        if demo_input {
            self.key_axes = if self.keys.focused
                && self.keys.modifiers.is_none()
                && !self.page.typing
                && self.send_diag.is_none()
                && !self.voice.busy()
            {
                format::keyboard_axes(&self.keys.down)
            } else {
                [0.; 5]
            };
            self.poll_gamepad(self.page.typing);
        }
        // Intervene before the simulator consumes this frame, including a
        // keyboard gesture when a different input device is connected.
        if self.guiding()
            && (self.keys.hit(Key::Space)
                || format::keyboard_axes(&self.keys.down)
                    .iter()
                    .any(|a| *a != 0.))
        {
            self.stop_lesson(LessonEnd::Manual);
        }
        // Snapshot de la sesión (o de la demo).
        self.tick_demo();
        self.snapshot_at = Some(Instant::now());
        if let Some(d) = &self.demo {
            self.snapshot = d.snapshot.clone();
            self.snapshot.input_source = self.settings.input_source;
            d.sim
                .write(&mut self.snapshot, &DemoState::sim_config(&self.settings));
            // Un clip no trae telemetría sincronizada: altitud, RTH, batería y GPS
            // serían los del dron virtual, no los de la imagen.
            if d.video.is_some() {
                self.snapshot.osd = None;
                self.snapshot.batt = None;
                self.snapshot.home = None;
                self.snapshot.speed_ms = None;
                self.snapshot.vspeed_ms = None;
                self.snapshot.dist_home_m = None;
                self.snapshot.heading_deg = None;
                self.snapshot.gimbal = None;
                self.snapshot.flight_time_s = d
                    .video
                    .as_ref()
                    .filter(|v| !v.fallback())
                    .map(|v| v.seconds());
            }
            self.snapshot.back_hold = d.back_since.map_or(0.0, |t| {
                t.elapsed().as_secs_f64() / cometa_core::session::FORCE_LAND_HOLD_S
            });
        } else if let Some(snap) = self.controller.snapshot() {
            if snap.stage == Stage::Live
                && snap.method != self.settings.last_transport
                && matches!(
                    snap.method.as_str(),
                    "ble" | "wifi" | "udp" | "crsf" | "mavlink" | "msp"
                )
            {
                self.edit_settings(|s| s.last_transport = snap.method.clone());
            }
            self.link_evidence.observe(&snap);
            let before = std::mem::replace(&mut self.snapshot, snap);
            self.tell_autopilot_warning(before.fc_warning);
            self.tell_takeoff_called_off(before.taking_off);
            self.remember_live_mavlink();
            // ELRS and MAVLink drivers drop to SEGURO by themselves (pad or link
            // lost, arm refused): ARMADO on screen must never outlive it.
            // MAVLink publishes a change at once, so it needs no frame sync.
            if format::in_link(self.snapshot.stage)
                && (self.is_mavlink()
                    || (self.is_elrs() && self.snapshot.tx_packets >= self.elrs_sync_tx))
            {
                self.dry = self.snapshot.dry;
            }
        } else {
            // Every connection starts in SEGURO: an ELRS/MAVLink arm must not
            // leak into the next session (a Neo would start ARMADO).
            if matches!(self.snapshot.method.as_str(), "crsf" | "mavlink") {
                self.dry = true;
            }
            self.link_evidence = LinkEvidence::default();
            self.snapshot = Snapshot::default();
            self.snapshot.dry = self.dry;
        }
        self.sync_pip();
        self.stream.tick(self.demo.is_some(), self.maybe_flying());
        // A question about taking off does not outlive a change of window.
        if (!self.keys.focused || !self.snapshot.control_ready())
            && matches!(
                self.confirm.as_ref().map(|c| &c.action),
                Some(ConfirmAction::Takeoff { .. })
            )
        {
            self.confirm = None;
        }
        crate::mission::prepare_source(self);
        // An overdue paint says nothing about whether fresh network frames are
        // waiting in the decoder.
        if self.recorder.active() {
            if self
                .recorder
                .network_worker()
                .is_some_and(|source| !self.file_worker().is_some_and(|w| Arc::ptr_eq(source, &w)))
            {
                self.stop_pair();
            } else if self.map_studio.open || !self.recent_frame() {
                self.take_frame();
            }
        }
        self.refresh_video_status();
        self.tick_detection();
        self.drain_log();
        if !demo_input {
            self.poll_gamepad(self.page.typing);
        }
        crate::lab::discover(self);
        self::bench::tick(self);
        crate::mission::tick(self);
        crate::minimap::track(self);
        crate::weather::tick(self);
        if let Some(shared) = self.controller.shared() {
            let held = self.weather_takeoff_block().is_some();
            cometa_core::sync::lock(&shared.controls).weather_hold = held;
        }
        crate::traffic::tick(self);
        crate::enaire::tick(self);
        maps::tick(self);
        lab::invalidate(self);
        if let Some(result) = self.journal.poll() {
            match result {
                Ok(Some(mut report)) => {
                    // A late export must never steal the pilot's controls or an open review.
                    if self.at_start()
                        && !self.menu_open
                        && self.confirm.is_none()
                        && !self.map_studio.open
                        && self.journal.live.is_none()
                        && !self.maybe_flying()
                    {
                        if let Some(mission) = report.completed.take() {
                            self.missions.choose(mission);
                            self.flights.open = true;
                            self.show_tab(Tab::Replay);
                        }
                    }
                    report.apply(&mut self.missions);
                    self.flights.exporting = None;
                    self.toast("Informe guardado en PDF y GeoJSON", Tone::Info);
                }
                Ok(None) => {}
                Err(e) => {
                    self.flights.exporting = None;
                    cometa_core::logbuf::warn("report", &format!("failed err=\"{e}\""));
                    let why = crate::i18n::readable(&e, "mira el registro");
                    self.toast(format!("No se pudo guardar el informe: {why}"), Tone::Warn);
                }
            }
        }
        if self.recorder.active() && !self.video_live && self.capture.is_none() {
            self.stop_pair();
        }
        if let Some(result) = self.recorder.poll() {
            self.stop_pair();
            match result {
                Ok((_, 0)) => self.toast("Vídeos guardados · Con y sin instrumentos", Tone::Info),
                Ok((_, lost)) => self.toast(
                    format!("Vídeos guardados · Faltan {lost} fotogramas"),
                    Tone::Warn,
                ),
                Err(e) if e == crate::record::RESIZED => self.toast(e, Tone::Warn),
                Err(e) => {
                    cometa_core::logbuf::warn("video", &format!("save_failed err=\"{e}\""));
                    let why = crate::i18n::readable(&e, "mira el registro");
                    self.toast(
                        format!("No se pudo guardar la grabación: {why}"),
                        Tone::Warn,
                    );
                }
            }
        }
        let recording = self.snapshot.recording || self.recorder.active();
        if recording && !self.was_recording {
            self.rec_since = Some(Instant::now());
        }
        if !recording {
            self.rec_since = None;
        }
        self.was_recording = recording;
        let power_changed = self.tick_power();
        let cycle_logged = self.tick_flight_alerts_and_batteries();
        if power_changed
            || cycle_logged
            || (self
                .retry_battery_save
                .is_some_and(|at| Instant::now() >= at)
                && !self.maybe_flying())
        {
            self.persist_battery_history();
        }
        if let Some(secs) = self.demo_close_s {
            if self.demo.is_some() && self.started.elapsed() >= Duration::from_secs_f64(secs) {
                self.demo_close_s = None;
                self.leaving = true; // cierre automático de pruebas: no pide confirmación
            }
        }
    }

    fn persist_battery_history(&mut self) {
        match self.batteries.save(&cometa_core::cred::config_dir()) {
            Ok(()) => self.retry_battery_save = None,
            Err(e) => {
                if self.retry_battery_save.is_none() {
                    self.toast(
                        fill("No se pudo guardar la batería: ~", &[&e]),
                        Tone::Danger,
                    );
                }
                // Retry the same store, never the action that incremented its cycle.
                self.retry_battery_save = Some(Instant::now() + Duration::from_secs(30));
            }
        }
    }

    fn battery_locked(&self) -> bool {
        self.real_flight_started.is_some() || self.maybe_flying()
    }

    /// Dispara alertas sonoras por flanco (sin repetir) y anota automáticamente
    /// un ciclo de batería (con mínima por celda) al terminar cada vuelo real.
    fn tick_flight_alerts_and_batteries(&mut self) -> bool {
        let mut cycle_logged = false;
        let airborne = self.flying();
        let is_real = self.demo.is_none() && !self.dry && !self.is_elrs();
        self.alerts.tick(
            Instant::now(),
            &self.snapshot,
            &self.settings,
            airborne,
            self.demo.is_some(),
            !self.map_studio.profile.warnings.is_empty(),
        );
        let now = Instant::now();
        let high = self.demo.is_none() && self.is_elrs() && self.snapshot.crsf_power.high(now);
        let hot = self.temperature(now).is_some_and(|c| c >= p1::WARN_C);
        if self.alerts.power(now, &self.settings, high, hot) {
            // Short and fast: a lost controller shakes slowly.
            let pulse = [(1.0, 80), (0.0, 60)];
            self.controller.gamepad.rumble_pattern(&pulse.repeat(5));
        }
        if airborne && !self.prev_airborne && is_real {
            self.real_flight_started = Some(now);
            self.real_flight_min_cell_mv = None;
            self.flight_pack = self.batteries.active().map(|p| (p.id.clone(), p.cells));
        }
        if airborne && is_real {
            if let (Some((_, cells)), Some(mv)) = (
                &self.flight_pack,
                self.snapshot
                    .batt
                    .filter(|_| {
                        cometa_core::telemetry::current_measurement(self.snapshot.battery_age_s)
                    })
                    .and_then(|b| b.measured_voltage_mv()),
            ) {
                if let Some(cell) = mv
                    .checked_div(u32::from(*cells))
                    .filter(|v| (1501..4600).contains(v))
                {
                    self.real_flight_min_cell_mv = Some(
                        self.real_flight_min_cell_mv
                            .map_or(cell, |prev| prev.min(cell)),
                    );
                }
            }
        }
        if !airborne && self.prev_airborne {
            let min = self.real_flight_min_cell_mv.take();
            if let (Some(start), Some((id, _))) =
                (self.real_flight_started.take(), self.flight_pack.take())
            {
                cycle_logged =
                    start.elapsed() >= Duration::from_secs(5) && self.batteries.log_cycle(&id, min);
            }
        }
        self.prev_airborne = airborne;
        cycle_logged
    }

    fn drain_log(&mut self) {
        let (items, seq) = self.controller.log.buffer.drain_since(self.log_seq);
        self.log_seq = seq;
        for line in items {
            match line.level {
                Level::Warn => self.log_counts.0 += 1,
                Level::Error | Level::Crit => self.log_counts.1 += 1,
                _ => {}
            }
            self.log_lines.push(line);
        }
        if self.log_lines.len() > 1500 {
            let drop = self.log_lines.len() - 1500;
            self.log_lines.drain(..drop);
        }
        if self.menu_open && self.menu_tab == Tab::Log {
            self.errs_seen = self.log_counts.1;
        } else {
            // The review of a diagnostic belongs to its page.
            self.send_diag = None;
        }
    }

    fn direct_demo(&self) -> bool {
        self.demo
            .as_ref()
            .is_some_and(|demo| demo.direct_pad.is_some())
    }

    fn poll_gamepad(&mut self, text_focused: bool) {
        // The driver always owns its original provider. Direct input is
        // exclusive to the simulator, including its menus and pad monitor.
        if let Some(reader) = self.demo.as_mut().and_then(|d| d.direct_pad.as_mut()) {
            let focused = self.keys.focused && self.controller.idle_for_demo();
            let reading = reader.read(focused, Instant::now());
            self.apply_pad_reading(reading, text_focused);
            return;
        }
        self.tick_pad_wizard();
        let sample = self.controller.gamepad.read_sample();
        let pad = sample.map(|s| s.reading);
        #[cfg(windows)]
        let pad = self.legion_reading(pad);
        let at = sample.map(|s| s.at);
        #[cfg(windows)]
        let at = if self.legion.active() {
            self.legion.poll_time
        } else {
            at
        };
        self.apply_pad_reading_at(pad, text_focused, at);
    }

    fn rumble_pad_loss(&self) {
        self.controller.gamepad.rumble_pattern(&[
            (0.9, 300),
            (0.0, 150),
            (0.9, 300),
            (0.0, 150),
            (0.9, 300),
        ]);
    }

    fn pad_source(&self) -> &'static str {
        if self.direct_demo() {
            return "direct_xinput";
        }
        #[cfg(any(windows, test))]
        if self.legion.active() {
            return "xinput";
        }
        "gilrs"
    }

    /// Procesa una lectura del mando (o su ausencia): botones, cruceta y
    /// retención de sticks al cambiar o desconectar el mando en la demo.
    fn apply_pad_reading(&mut self, pad: Option<GamepadReading>, text_focused: bool) {
        self.apply_pad_reading_at(pad, text_focused, Some(Instant::now()));
    }

    fn apply_pad_reading_at(
        &mut self,
        pad: Option<GamepadReading>,
        text_focused: bool,
        polled: Option<Instant>,
    ) {
        self.pad_reading = pad;
        let now = Instant::now();
        self.track_input_neutral(now, self.key_axes, self.controls.held);
        self.hint_dry_sticks(now, pad);
        // The wizard reads the sticks raw while the pad reads neutral: that is no mute pad.
        if self.pad_wizard.is_none() {
            self.update_pad_mute(pad);
        }

        let connected = pad.is_some();
        let slot = pad.and_then(|p| p.slot);
        let was_connected = self.pad_seen.unwrap_or(false);
        let fresh = connected && (!was_connected || slot != self.pad_slot);
        let lost_pad = self.pad_seen == Some(true) && !connected;
        if self.demo.is_some() && (fresh || lost_pad) {
            // Al cambiar o desconectar el mando en la demo, neutro hasta
            // soltar los sticks al centro (sin sacudida al recuperar el control).
            self.sticks_hold = true;
            self.pad_hold_frame = true;
            if lost_pad
                && self.settings.input_source == InputSource::Gamepad
                && self
                    .demo
                    .as_ref()
                    .is_some_and(|d| d.sim.engaged() && d.video.is_none())
            {
                self.demo_paused = true;
            }
        }
        self.pad_slot = slot;
        if self.pad_seen != Some(connected) {
            // Still listed as the active pad, so still plugged in: a radio whose throttle
            // without a spring has not moved yet gives no reading (PadMap::read).
            let waiting = if connected || self.direct_demo() {
                None
            } else {
                let pads = self.controller.gamepad.pads();
                pads.into_iter().find(|p| p.active).map(|p| p.name)
            };
            // A pinned session has its own prompts for centre and loss.
            #[cfg(any(windows, test))]
            let explained = self.legion.in_flight_session() && !connected;
            #[cfg(not(any(windows, test)))]
            let explained = false;
            if let (Some(true), Some(name), false) = (self.pad_seen, &waiting, explained) {
                self.toast(
                    format!("Mueve las palancas: aún no se sabe dónde están · {name}"),
                    Tone::Warn,
                );
            } else if self.pad_seen == Some(true) && !connected && !explained {
                // F1.1: si es desconexión en vuelo, no basta el log — toast crítico
                // + rumble: el piloto mueve sticks con el dron a neutral y no sabe por qué.
                let (elrs, flies) = (self.is_elrs(), self.maybe_flying());
                let (told, tone) = if !(flies || self.link_up() && !elrs) {
                    ("Mando desconectado", Tone::Warn)
                } else if elrs {
                    ("Mando desconectado · Se ha pedido desarmar", Tone::Danger)
                } else if self.settings.input_source == InputSource::Keyboard {
                    ("Mando desconectado · Sigues con el teclado", Tone::Info)
                } else if self.is_mavlink() {
                    (
                        "Mando desconectado · El dron ya no recibe las palancas: lo lleva tu emisora o el autopiloto",
                        Tone::Danger,
                    )
                } else {
                    (
                        "Mando desconectado · El dron recibe las palancas centradas",
                        Tone::Danger,
                    )
                };
                self.toast(told, tone);
                if !self.direct_demo() {
                    self.rumble_pad_loss();
                }
            }
            let in_session = format::in_link(self.snapshot.stage);
            if !in_session && (self.pad_seen.is_some() || connected) {
                if connected {
                    self.controller
                        .log
                        .info(&format!("[pad] connected source={}", self.pad_source()));
                } else if waiting.is_some() {
                    self.controller.log.info("[pad] waiting_sticks_movement");
                } else {
                    self.controller.log.warn("[pad] disconnected");
                }
            }
            self.pad_seen = Some(connected);
        }

        // Otras ranuras conectadas (p. ej. ranura fantasma XInput 0 en Windows mientras el mando real está en 1).
        let others = if self.direct_demo() {
            Vec::new()
        } else {
            self.controller.gamepad.other_slots()
        };
        let other_ids: Vec<u8> = others.iter().map(|&(s, _)| s).collect();
        if other_ids != self.other_slots_seen {
            self.other_slots_seen = other_ids.clone();
            if other_ids.is_empty() {
                self.other_moving_warned = false;
            } else {
                let list = other_ids
                    .iter()
                    .map(|s| format!("#{s}"))
                    .collect::<Vec<_>>()
                    .join(", ");
                self.controller.log.info(&format!(
                    "[pad] multiple_controllers active_slot={} other_slots={list}",
                    slot.map(|s| format!("#{s}")).unwrap_or_else(|| "-".into())
                ));
            }
        }
        let active_idle = pad
            .map(|p| {
                p.lx.abs().max(p.ly.abs()).max(p.rx.abs()).max(p.ry.abs()) < 0.1
                    && p.lt < 0.1
                    && p.rt < 0.1
                    && p.buttons == 0
            })
            .unwrap_or(true);
        if !self.other_moving_warned
            && active_idle
            && others.iter().any(|&(_, moving)| moving)
            && !(self.menu_open && self.menu_tab == Tab::Pad)
        {
            self.other_moving_warned = true;
            self.toast(
                "Se mueve otro mando, no el elegido · Cámbialo en Ajustes › Mando",
                Tone::Warn,
            );
        }

        let buttons = pad.map(|p| p.buttons).unwrap_or(0);
        let mut pressed = pad_button_edges(buttons, self.pad_buttons, fresh);
        // A held while switching windows must never confirm the focused action.
        if self.pad_unfocused && self.keys.focused {
            self.accept_after = Some(now);
        }
        self.pad_unfocused = !self.keys.focused;
        if let Some(after) = self.accept_after {
            pressed &= !XINPUT_A;
            if connected && buttons & XINPUT_A == 0 && polled.is_some_and(|at| at > after) {
                self.accept_after = None;
            }
        }
        self.pad_buttons = buttons;
        if self.pad_check.is_some() {
            if self.menu_open
                && self.menu_tab == Tab::Pad
                && (self.at_start() || self.direct_demo())
                && !fresh
                && self.keys.focused
            {
                #[cfg(any(windows, test))]
                if self
                    .pad_check
                    .as_ref()
                    .and_then(|c| c.probe.as_ref())
                    .is_some_and(legion_pad::Probe::dismissed)
                {
                    self.legion.after_check(now);
                    self.pad_check = None;
                    return;
                }
                if let (Some(check), Some(p)) = (self.pad_check.as_mut(), pad) {
                    // A second press of B leaves: with the pad alone there is no other way out.
                    let back = check.buttons & pressed & XINPUT_B != 0;
                    #[cfg(any(windows, test))]
                    let back = back && check.probe.is_none();
                    if back {
                        self.pad_check = None;
                    } else {
                        #[cfg(any(windows, test))]
                        let p = if let Some(probe) = check.probe.as_mut() {
                            let before = probe.status();
                            let reading = probe.poll(&self.settings);
                            if let Some(report) = probe.roll_report() {
                                self.controller.log.info(&report);
                            }
                            if before != probe.status() {
                                self.controller
                                    .log
                                    .info(&format!("[pad] offline_elrs state={}", probe.status()));
                            }
                            let Some(reading) = reading else {
                                check.neutral = false;
                                return;
                            };
                            reading
                        } else {
                            p
                        };
                        check.observe(p);
                    }
                    return;
                }
            }
            self.pad_check = None;
        }
        // A real aircraft on the link reads these buttons too: they never move the map.
        // A question over it does listen to them.
        let map = self.map_studio.open && self.confirm.is_none();
        if (map && self.map_pad_reserved()) || !self.keys.focused {
            let _ = self.controller.drain_dpad();
            return;
        }
        // With something open over the cockpit, A presses what has the focus and
        // B goes back one layer, including nested dialogs opened from pause.
        let covered = self.covered();
        if covered {
            if pressed & XINPUT_A != 0 {
                self.page.nav("ok");
            }
            if pressed & XINPUT_B != 0 {
                self.page.nav("back");
            }
        }
        // Con el banco a la vista o conectado ningún botón de vuelo (foto,
        // grabar, despegar, aterrizar, sport) actúa.
        let banco_visible = crate::banco::visible(self);
        let pressed = crate::banco::flight_buttons(pressed, self.banco.holds_pad(banco_visible));
        if self.prepared_lesson() && pressed & XINPUT_A != 0 && !fresh && !lost_pad {
            self.start_lesson();
        } else if self.guiding()
            && (fresh
                || lost_pad
                || pressed & XINPUT_A != 0
                || pad.is_some_and(|p| [p.lx, p.ly, p.rx, p.ry].iter().any(|v| v.abs() >= 0.06)))
        {
            self.stop_lesson(if fresh || lost_pad {
                LessonEnd::Stopped
            } else {
                LessonEnd::Manual
            });
        }

        // In free flight the crash plate cannot be focused with the pad.
        if pressed & XINPUT_A != 0
            && !covered
            && !text_focused
            && !fresh
            && !lost_pad
            && self.crashed_in_free_flight()
        {
            self.return_to_clearing();
        }

        // Con el menú abierto, A y X son navegación, no cámara: pulsar A para
        // "elegir algo" disparaba una foto sin querer. En la demo tampoco hacen
        // nada: no hay foto ni grabación que guardar.
        if !text_focused && !covered && self.demo.is_none() {
            if pressed & XINPUT_A != 0 {
                self.take_photo();
            }
            if pressed & XINPUT_X != 0 {
                self.toggle_record();
            }
        }

        // Demo: no engine reads the pad, so its flight buttons land here (same rules:
        // a dialog, the menu or Pausa blocks Y and B; Start toggles sport).
        let mut pause_opened = false;
        if self.demo.is_some() {
            if !text_focused && self.confirm.is_none() && !self.menu_open && !self.map_studio.open {
                if self.demo_paused {
                    if pressed & XINPUT_B != 0 && self.page.out.is_none() {
                        self.resume_demo();
                    }
                } else {
                    if pressed & XINPUT_Y != 0 {
                        self.takeoff();
                    }
                    if pressed & XINPUT_B != 0 {
                        self.land();
                    }
                    // La cruceta arriba abre la Pausa en la demo.
                    if pressed & XINPUT_DPAD_UP != 0 {
                        self.demo_paused = true;
                        pause_opened = true;
                    }
                }
            }
            if !covered && !text_focused && !self.demo_paused && pressed & XINPUT_START != 0 {
                self.toggle_sport();
            }
        }

        // Cruceta: con sesión Neo viva viene por su cola; sin sesión, o con ELRS,
        // MAVLink o MSP (que no la tienen), se lee directo del mando para poder
        // navegar el menú (trampa de la 1.7.1).
        let dpad_queue = !matches!(self.snapshot.method.as_str(), "crsf" | "mavlink" | "msp");
        if format::in_link(self.snapshot.stage) && self.demo.is_none() && dpad_queue {
            for ev in self.controller.drain_dpad().into_iter().take(1) {
                self.dispatch_dpad(&ev);
            }
        } else if let Some(dir) = dpad_edge_dir(pressed) {
            // Si ↑ acaba de abrir la Pausa en este fotograma, no mover aún el foco.
            if !pause_opened {
                self.dispatch_dpad(dir);
            }
        }

        // Sonda de Steam (Windows) en hilo de fondo: nunca bloquear los 60 fps con tasklist.
        if cfg!(windows) {
            if let Ok(hogs) = self.pad_hogs_shared.try_lock() {
                if *hogs != self.pad_hogs {
                    self.pad_hogs = hogs.clone();
                }
            }
            if self.pad_hogs != self.pad_hogs_shown {
                self.pad_hogs_shown = self.pad_hogs.clone();
                if !self.pad_hogs.is_empty() && !(self.menu_open && self.menu_tab == Tab::Pad) {
                    self.toast(
                        format!(
                            "{} puede quedarse con el mando · Mira Ajustes › Mando",
                            self.pad_hogs.join(", ")
                        ),
                        Tone::Warn,
                    );
                }
            }
            // A new process every 5 s is noise next to video and vision in flight.
            let every = if format::in_link(self.snapshot.stage) {
                30
            } else {
                5
            };
            if self.pad_hogs_at.elapsed() >= Duration::from_secs(every)
                && !self.pad_hogs_polling.swap(true, Ordering::SeqCst)
            {
                self.pad_hogs_at = now;
                let dst = self.pad_hogs_shared.clone();
                let busy = self.pad_hogs_polling.clone();
                let _ = std::thread::Builder::new()
                    .name("cometa-pad-hogs".into())
                    .spawn(move || {
                        let found = cometa_core::gamepad::running_gamepad_hogs();
                        *lock(&dst) = found;
                        busy.store(false, Ordering::SeqCst);
                    });
            }
        }
    }

    /// The page knows where its controls are: it moves the focus by itself.
    fn dispatch_dpad(&self, dir: &str) {
        if self.covered() {
            self.page.nav(dir);
        }
    }

    /// Something is open over the cockpit: a page, Pausa or a question.
    fn covered(&self) -> bool {
        self.page_shown().is_some() || self.demo_paused || self.confirm.is_some()
    }

    /// Compare the selected input with Lenovo's read-only movement indicator.
    fn update_pad_mute(&mut self, pad: Option<GamepadReading>) {
        if !cfg!(windows) {
            return;
        }
        // Only the Legion's own pad read by the focused window can be mute: an
        // external pad or a window in the background also reads idle while the
        // built-in sticks move (the HID side only sees the Legion's pad).
        let pads = self.controller.gamepad.pads();
        let builtin = pads.iter().any(|p| p.active && p.key.starts_with("17ef:"))
            || (pads.len() == 1 && self.demo.is_none() && self.is_elrs());
        let idle = self.keys.focused
            && builtin
            && pad.is_some_and(|p| {
                p.buttons == 0 && {
                    let a = p.lx.abs().max(p.ly.abs()).max(p.rx.abs()).max(p.ry.abs());
                    a < 0.05
                }
            });
        // A deliberate hold until neutral is not a silent controller.
        #[cfg(any(windows, test))]
        let idle = idle && !self.legion.waiting_for_center();
        let hid_moved = cometa_core::legion_hid::moved_recently(0.3);
        let mute = self.pad_mute_watch.update(hid_moved, idle, Instant::now());
        if !mute {
            self.legion_space_hint = None;
        }
        if mute && !self.pad_mute {
            self.legion_space_hint = (self.pad_source() == "xinput"
                && self.at_start()
                && !self.banco.active()
                && self.controller.shared.is_none())
            .then(legion_space::available);
            let armed_elrs = self.demo.is_none()
                && self.is_elrs()
                && !self.dry
                && format::in_link(self.snapshot.stage);
            self.controller.log.warn(&format!(
                "[pad] mute hid_moves=true source={} reading=idle hint=menu_pad safe={armed_elrs}",
                self.pad_source()
            ));
            if armed_elrs {
                // Like a disconnected pad: no pilot input means no ARM, never a
                // hover nobody controls (centre stick = hover gas).
                self.set_dry(true);
                self.toast("El mando no responde · Se ha pedido desarmar", Tone::Danger);
                self.rumble_pad_loss();
            } else if self.demo.is_some()
                && self.settings.input_source == InputSource::Gamepad
                && self
                    .demo
                    .as_ref()
                    .is_some_and(|d| d.sim.engaged() && d.video.is_none())
            {
                self.demo_paused = true;
                self.sticks_hold = true;
                self.pad_hold_frame = true;
                self.toast(
                    "Simulador en pausa · Comprueba el mando en Ajustes › Mando",
                    Tone::Warn,
                );
            } else if self.legion_space_hint.is_some() {
                self.toast("El mando no responde · Abre Legion Space", Tone::Warn);
            } else if !(self.menu_open && self.menu_tab == Tab::Pad) {
                self.toast("El mando no responde · Mira Ajustes › Mando", Tone::Warn);
            }
        }
        self.pad_mute = mute;
    }

    fn hint_dry_sticks(&mut self, now: Instant, pad: Option<GamepadReading>) {
        let pushing = pad
            .map(|p| {
                format::in_link(self.snapshot.stage)
                    && (self.dry || self.snapshot.dry)
                    && p.lx.abs().max(p.ly.abs()).max(p.rx.abs()).max(p.ry.abs()) > 0.3
            })
            .unwrap_or(false);
        if !pushing {
            self.dry_hint_since = None;
            return;
        }
        let since = *self.dry_hint_since.get_or_insert(now);
        let ready = self.dry_hint_next.map(|t| now >= t).unwrap_or(true);
        if now.duration_since(since) >= Duration::from_secs(1) && ready {
            self.dry_hint_next = Some(now + Duration::from_secs(20));
            self.toast(
                if self.is_elrs() {
                    "Control sin activar · Las palancas no llegan al dron. Pulsa Activar control para volar."
                } else {
                    "Seguro puesto · Las palancas no llegan al dron. Quítalo para volar."
                },
                Tone::Info,
            );
        }
    }

    fn tick_force_hold(&mut self) {
        if self.demo.is_some() && self.demo_paused {
            self.f_hold = None;
            self.force_btn_hold = None;
            return;
        }
        let now = Instant::now();
        let can_land = self.can_land();
        let mut progress = 0.0f64;
        if let Some(t0) = self.force_btn_hold {
            if can_land {
                progress = progress.max((now - t0).as_secs_f64());
            }
        }
        // La tecla F debe pasar por la misma compuerta que el botón: en tierra
        // (o sin dron) mantener F un segundo no puede armar ATERRIZAR YA.
        if let Some(t0) = self.f_hold {
            if can_land {
                progress = progress.max((now - t0).as_secs_f64());
            }
        }
        // The real driver executes Back itself. Only the simulator needs
        // the UI to perform it. The HUD still shows the physical hold.
        if self.demo.is_some() {
            progress = progress.max(self.snapshot.back_hold.clamp(0.0, 1.0));
        }
        if progress >= 1.0 && !self.f_fired {
            self.f_fired = true;
            self.force_btn_hold = None;
            self.f_hold = None;
            self.force_land();
        }
    }

    fn force_progress(&self) -> f64 {
        let now = Instant::now();
        let mut p = self.snapshot.back_hold.clamp(0.0, 1.0);
        if let Some(t0) = self.force_btn_hold {
            p = p.max((now - t0).as_secs_f64().min(1.0));
        }
        if let Some(t0) = self.f_hold {
            p = p.max((now - t0).as_secs_f64().min(1.0));
        }
        p
    }

    /// Refleja la sesión abierta, independientemente de la ficha seleccionada en F1.
    pub fn is_elrs(&self) -> bool {
        self.snapshot.method == "crsf"
    }

    pub fn is_mavlink(&self) -> bool {
        self.snapshot.method == "mavlink"
    }

    /// The aircraft flies with rates of its own: speed and smoothness do nothing.
    pub(crate) fn own_rates(&self) -> bool {
        use cometa_core::demo_sim::SimProfile::{WhoopAcro, WhoopAngle};
        match &self.demo {
            Some(demo) => matches!(demo.sim.profile(), WhoopAngle | WhoopAcro),
            None => self.is_mavlink(),
        }
    }

    pub fn needs_hdmi(&self) -> bool {
        format::needs_hdmi(&self.snapshot)
    }

    /// SEGURO en MAVLink solo se quita con perfil validado, vehículo y capabilities.
    fn mavlink_leave_block(&self) -> Option<format::MavlinkHold> {
        if !self.is_mavlink() {
            return None;
        }
        format::mavlink_leave_safe(
            &self.mavlink_endpoint,
            self.controller.link_capabilities,
            &self.snapshot,
        )
        .err()
    }

    fn safe_toggle_enabled(&self) -> bool {
        if self.demo.is_some() || !self.dry {
            return true;
        }
        self.mavlink_leave_block().is_none()
    }

    pub fn elrs_control_label(&self) -> &'static str {
        elrs_control_label(&self.snapshot)
    }

    fn enable_manual_gas(&mut self) {
        if !self.is_elrs()
            || self.demo.is_some()
            || self.confirm.is_some()
            || self.snapshot.dry
            || !self.snapshot.crsf_gas.ready
            || !self.keys.focused
        {
            return;
        }
        if self.controller.shared.as_deref().is_some_and(|shared| {
            cometa_core::drivers::crsf::request_throttle_options(
                shared,
                self.crsf_angle_curve,
                self.crsf_soft_gas,
            )
        }) {
            self.show_cockpit();
        }
    }

    fn link_up(&self) -> bool {
        format::in_link(self.snapshot.stage) || self.demo.is_some()
    }

    fn flying(&self) -> bool {
        format::flying(&self.snapshot)
    }

    /// Actualizar con el dron enlazado o en vuelo no: el reinicio corta el enlace.
    pub fn update_blocked(&self) -> bool {
        format::in_link(self.snapshot.stage) || self.maybe_flying()
    }

    /// Arranca el exe ya actualizado y cierra este. El nuevo espera a que este
    /// suelte el bloqueo de instancia única (COMETA_AFTER_UPDATE).
    pub fn restart_after_update(&mut self) {
        let started = std::env::current_exe().and_then(|exe| {
            cometa_core::proc::command(exe)
                .args(std::env::args_os().skip(1))
                .env("COMETA_AFTER_UPDATE", "1")
                .spawn()
        });
        match started {
            Ok(_) => self.leaving = true,
            Err(e) => self.toast(
                format!("No se pudo reiniciar: {e}. Cierra Cometa y vuelve a abrirla."),
                Tone::Warn,
            ),
        }
    }

    /// Real flight only: the demo's simulated drone needs no in-flight confirmations.
    pub(crate) fn maybe_flying(&self) -> bool {
        self.demo.is_none()
            && ((self.is_elrs()
                && (!self.snapshot.dry
                    || self.snapshot.crsf_gas.awaiting_disarm
                    || self.link_evidence.elrs_armed
                    || self.snapshot.fc_armed() == Some(true)))
                || self.flying()
                || self.snapshot.landing_active
                || (self.snapshot.flew_this_session
                    && (self.snapshot.osd.is_none()
                        || self.snapshot.osd_age_s.is_none_or(|age| {
                            !(0.0..=cometa_core::session::LINK_LOST_TIMEOUT_S).contains(&age)
                        }))))
    }

    /// Primer motivo por el que no se debe despegar (None = prevuelo OK).
    /// Usa los ajustes reales, no los umbrales por defecto: si el piloto baja
    /// el gate de GPS, la UI debe reflejarlo igual que el driver.
    /// El modo sin GPS NO se aplica aquí: así la falta de GPS siempre bloquea y
    /// `takeoff()` pide la confirmación en cada despegue (antes, con el modo
    /// activo, despegaba sin preguntar).
    fn preflight_block(&self) -> Option<String> {
        if self.snapshot.stage == Stage::Idle && self.demo.is_none() {
            return Some("Sin enlace · Conecta antes el dron".into());
        }
        if let Some(reason) =
            format::preflight_block_with_options(&self.snapshot, false, &self.settings)
        {
            return Some(reason);
        }
        self.weather_takeoff_block()
    }

    /// Viento en el límite con datos frescos: solo bloquea si el segundo
    /// interruptor está activo. Batería, enlace y GPS tienen prioridad.
    fn weather_takeoff_block(&self) -> Option<String> {
        let now = chrono::Utc::now().timestamp();
        self.weather
            .takeoff_blocked(
                &self.settings,
                self.demo.is_some(),
                crate::weather::neo_profile(self),
                now,
            )
            .then(|| "Demasiado viento para despegar · 8 m/s o más".into())
    }

    /// `true` si lo único que bloquea el despegue es GPS/home.
    fn only_gps_blocks(&self) -> bool {
        if self.snapshot.stage == Stage::Idle && self.demo.is_none() {
            return false;
        }
        format::needs_no_gps_mode(&self.snapshot, &self.settings)
    }

    /// En CRSF, actitud y posición llegan por separado. Una trama de
    /// actitud por sí sola no acredita una posición ni una altitud de 0 m.
    fn position_osd(&self) -> Option<&cometa_core::flight::Osd> {
        self.snapshot
            .osd
            .as_ref()
            .filter(|o| !self.is_elrs() || (o.sats > 0 && self.snapshot.stage == Stage::Live))
    }

    /// Over a demo clip there is no synced telemetry: no altitude, RTH, battery
    /// or GPS. The video is one source and its own clock.
    pub(crate) fn clip_hides_instruments(&self) -> bool {
        self.demo.as_ref().is_some_and(|d| d.video.is_some())
    }

    pub(crate) fn can_land(&self) -> bool {
        if self.demo.is_some() {
            return true;
        }
        if self.is_elrs() {
            // CRSF no tiene bit de motor: lo publica el driver tras comprobar
            // control armado, Stage::Live, gas mínimo y resto de ejes centrados.
            return self.snapshot.land_ready;
        }
        // Neo y MAVLink: solo hay algo que aterrizar con motores en marcha o en
        // aire. SEGURO no cancela un descenso con motores positivos. A MAVLink
        // takeoff under way is called off with the same order.
        self.snapshot.stage == Stage::Live && (self.flying() || self.snapshot.land_ready)
    }

    /// Out of reach nothing on the screen would answer the press.
    fn say_if_the_landing_waits(&mut self) {
        if self.is_mavlink() && !self.snapshot.land_ready {
            self.toast(
                "Sin enlace · Si vuelve en menos de 10 s, recibirá la orden de aterrizar",
                Tone::Warn,
            );
        }
    }

    // ------------------------------------------------------------------
    // Acciones
    // ------------------------------------------------------------------

    pub fn toast(&mut self, text: impl Into<String>, tone: Tone) {
        let text = text.into();
        self.controller.log.debug("[ui] toast");
        let now = Instant::now();
        // Merge repeated reports without restarting the entrance animation.
        self.trim_toasts();
        if let Some(existing) = self
            .toasts
            .back_mut()
            .filter(|item| item.text == text && item.tone == tone)
        {
            existing.until = now + Duration::from_secs(5);
            return;
        }
        self.toasts.push_back(Toast {
            text,
            tone,
            until: now + Duration::from_secs(5),
            born: now,
            flight: false,
        });
        while self.toasts.len() > 3 {
            let oldest = self
                .toasts
                .iter()
                .position(|t| t.tone != Tone::Danger)
                .unwrap_or(0);
            self.toasts.remove(oldest);
        }
    }

    /// Once the page can show it: inverted axes and limits are back to factory.
    pub(crate) fn tell_lost_settings(&mut self) {
        if std::mem::take(&mut self.settings_lost) {
            self.toast(
                "No se pudieron leer los ajustes · Cometa usa los de fábrica. Revísalos antes de volar.",
                Tone::Danger,
            );
            if let Some(toast) = self.toasts.back_mut() {
                toast.until += Duration::from_secs(15);
            }
        }
    }

    /// Ajuste, `COMETA_REDUCED_MOTION=1` o la preferencia del sistema.
    pub(crate) fn reduced_motion(&self) -> bool {
        theme::prefers_reduced_motion(
            self.settings.reduced_motion,
            std::env::var("COMETA_REDUCED_MOTION").ok().as_deref(),
            theme::system_prefers_reduced_motion(),
        )
    }

    fn trim_toasts(&mut self) {
        let now = Instant::now();
        self.toasts.retain(|t| t.until > now);
    }

    /// Opening the picker must never change a running link or start a transport.
    pub(crate) fn show_betafpv_equipment(&mut self) {
        self.connect_brand = "betafpv".into();
        self.show_tab(Tab::Connection);
    }

    pub fn show_settings(&mut self, page: menu::SettingsPage) {
        self.settings_page = page;
        self.show_tab(Tab::Settings);
    }

    pub fn connect(&mut self, kind: ConnectKind) {
        if self.demo.is_some() {
            self.toast("Sal del simulador para conectar", Tone::Warn);
            return;
        }
        if self.maybe_flying() {
            self.open_confirm(
                t("¿Reconectar en vuelo?"),
                t("Se corta la sesión y el dron queda sin mando unos segundos. Aterriza antes si puedes."),
                t("Reconectar"),
                true,
                ConfirmAction::Reconnect(kind),
            );
            return;
        }
        self.start_connect(kind);
    }

    fn start_connect(&mut self, kind: ConnectKind) {
        if self.demo.is_some() {
            self.toast("Sal del simulador para conectar", Tone::Warn);
            return;
        }
        self.ground_disconnect = false;
        if !self.controller.busy() {
            self.link_evidence = LinkEvidence::default();
            self.connect_brand = match &kind {
                ConnectKind::Crsf { .. } => "betafpv",
                ConnectKind::Mavlink { .. } => "mavlink",
                _ => "dji",
            }
            .into();
        }
        let kind_name = match &kind {
            ConnectKind::Ble => "ble",
            ConnectKind::Wifi { .. } => "wifi",
            ConnectKind::Udp => "udp",
            ConnectKind::Crsf { .. } => "crsf",
            ConnectKind::Mavlink { .. } => "mavlink",
        };
        #[cfg(target_os = "macos")]
        if matches!(&kind, ConnectKind::Ble | ConnectKind::Wifi { .. }) {
            cometa_core::wifi::request_mac_location_permission();
        }
        self.controller
            .log
            .info(&format!("[ui] connect_requested kind={kind_name}"));
        self.controller.connect(kind, self.ip.clone(), self.port);
        self.reset_detached_video();
        self.show_tab(Tab::Connection);
    }

    pub fn disconnect(&mut self) {
        if self.maybe_flying() {
            self.open_confirm(
                t("¿Desconectar en vuelo?"),
                t("El dron perderá el enlace y aplicará su propia maniobra; no la podemos comprobar. Aterriza antes si puedes."),
                t("Desconectar"),
                true,
                ConfirmAction::DisconnectInFlight,
            );
            return;
        }
        // A cancellation or a second disconnect has no current session.
        // Never treat its empty (or still cached) UI snapshot as a landing.
        if !self.interrupted_flights.is_empty() {
            if let Some(current) = self.controller.snapshot() {
                // One fresh report can settle at most one interruption.
                // Prefer a serial match over an unidentified link.
                let resolved = self
                    .interrupted_flights
                    .iter()
                    .enumerate()
                    .filter(|(_, cut)| cut.grounded(&current))
                    .max_by_key(|(_, cut)| !cut.serial.is_empty());
                if let Some((index, _)) = resolved {
                    self.interrupted_flights.swap_remove(index);
                }
            }
        }
        // The worker may not have posted its first banner when cancelled.
        // Cancelling it cannot release an outstanding flight hold.
        let ground = self.ground_disconnect
            || self.controller.busy()
            || !matches!(
                self.controller.banner().0.as_str(),
                "disconnecting" | "disconnected"
            );
        self.disconnect_controller();
        self.ground_disconnect = ground;
        self.toast("Desconectado", Tone::Quiet);
    }

    fn disconnect_controller(&mut self) {
        self.link_evidence = LinkEvidence::default();
        self.ground_disconnect = false;
        self.controller.log.info("[ui] disconnect_requested");
        // Drain network pictures before stopping the decoder. A standalone
        // capture card can keep recording through a telemetry disconnect.
        if self.recorder.network_worker().is_some() {
            self.stop_pair();
        }
        self.controller.disconnect(true);
        self.reset_detached_video();
    }

    pub fn repair_ble(&mut self) {
        if self.maybe_flying() {
            self.open_confirm(
                t("¿Emparejar de nuevo en vuelo?"),
                t("Se corta el enlace y el dron queda sin mando unos segundos. Aterriza antes si puedes."),
                t("Emparejar de nuevo"),
                true,
                ConfirmAction::RepairBle,
            );
            return;
        }
        self.do_repair_ble();
    }

    fn do_repair_ble(&mut self) {
        if self.controller.busy() || self.demo.is_some() {
            return;
        }
        let moved = cred::forget_ble_identity(None);
        self.controller
            .log
            .info(&format!("[ble] identity_forgotten renamed_old={moved}"));
        self.toast("Emparejamiento olvidado · Conectando de nuevo", Tone::Info);
        self.start_connect(ConnectKind::Ble);
    }

    /// The flight controller and the link accept an arming order now.
    fn elrs_ready(&self) -> bool {
        let s = &self.snapshot;
        s.stage == Stage::Live
            && s.link_health.is_some()
            && !s.crsf_gas.awaiting_disarm
            && s.fc_armed() != Some(true)
            && s.fc_ready_to_arm()
    }

    /// Advisory before the dialog and mandatory again at confirmation.
    /// The driver still validates the actual TX sample independently.
    fn elrs_enable_block(&self) -> Option<&'static str> {
        if self.inspection_needed() {
            return Some(t("Revisa los motores antes de volver a armar"));
        }
        if !self.elrs_ready() {
            let label = self.elrs_control_label();
            let s = &self.snapshot;
            // «Disarmed» is no reason. The flight controller has given one.
            return Some(match s.fc_mode.as_deref() {
                Some(mode) if label == "Desarmado" && !s.fc_ready_to_arm() => {
                    cometa_core::drivers::crsf::mode_refusal(mode)
                }
                _ => label,
            });
        }
        if !self.keys.focused || self.pad_mute || self.pad_wizard.is_some() {
            return Some("Control bloqueado · Comprueba el mando con Cometa en primer plano");
        }
        if let Some(reason) = self
            .snapshot
            .crsf_level
            .and_then(cometa_core::drivers::crsf::AngleLevel::block)
        {
            return Some(reason);
        }
        let sample = self
            .controller
            .shared
            .as_ref()
            .and_then(|s| s.gamepad.read_sample());
        cometa_core::drivers::crsf::input_refusal(
            sample,
            self.settings.mode == 1,
            self.settings.invert_throttle,
        )
    }

    /// Arms or disarms over ELRS, always after a question.
    fn full_travel_descent(&self) -> bool {
        self.controller
            .shared
            .as_ref()
            .is_some_and(|s| s.gamepad.full_travel_descent())
    }

    fn ask_elrs(&mut self, enable: bool) {
        if !self.is_elrs() || enable != self.snapshot.dry {
            return;
        }
        if enable {
            if let Some(reason) = self.elrs_enable_block() {
                self.toast(reason, Tone::Warn);
                return;
            }
        }
        let (title, text, ok) = if enable {
            (
                t("¿Activar el control ELRS?"),
                if self.full_travel_descent() {
                    t("Puede arrancar los motores. Abajo a fondo baja el gas poco a poco. Al soltar se mantiene. «Gas mínimo» exige gas abajo, demás ejes centrados y botones sueltos. LB + RB 0,3 s desarma y el dron cae.")
                } else {
                    t("Puede arrancar los motores. En este mando, bajar a fondo corta el gas de inmediato sin desarmar. Usa «Desarmar» con confirmación o LB + RB 0,3 s si están asignados. En vuelo, el dron cae.")
                },
                t("Activar control"),
            )
        } else {
            (
                t("¿Desarmar?"),
                t("Desarmar puede parar los motores. Hazlo solo con el dron en tierra."),
                t("Desarmar"),
            )
        };
        let mut text = text.to_string();
        if enable && self.full_travel_descent() && self.crsf_soft_gas {
            text.push('\n');
            text.push_str(t(
                "Gas suave · Sube y baja a la misma velocidad. No mantiene la altura.",
            ));
        }
        if enable && self.p1_offline(Instant::now()) {
            text.push('\n');
            text.push_str(t("P1 · Unidad aérea desconectada"));
        } else if enable && self.repeated_hdmi(Instant::now()) {
            text.push('\n');
            text.push_str(t("Imagen sin cambios · Comprueba el vídeo antes de volar."));
        }
        if enable && (!self.settings.alert_sound || self.settings.sound_volume <= 0.01) {
            text.push('\n');
            text.push_str(t("Los sonidos están apagados en Ajustes"));
        }
        self.open_confirm(
            title,
            &text,
            ok,
            true,
            ConfirmAction::ChangeElrsControl { enable },
        );
    }

    pub fn request_dry(&mut self, dry: bool) {
        if self.is_elrs() {
            return;
        }
        if self.is_mavlink() && !dry {
            if let Some(hold) = self.mavlink_leave_block() {
                self.controller.log.info(&format!(
                    "[ui] safe_kept reason={} arm=false takeoff=false",
                    hold.log_reason()
                ));
                self.toast(hold.message(), Tone::Warn);
                return;
            }
            self.controller
                .log
                .info("[ui] safe_release explicit=true arm=false takeoff=false");
        }
        if dry && !self.dry && (self.flying() || self.maybe_flying()) {
            self.open_confirm(
                t("¿Poner el seguro en vuelo?"),
                if self.is_mavlink() {
                    t("Cometa deja de mandarle las palancas. Obedecerá a tu emisora o, si no hay, hará lo que tenga puesto para una pérdida de señal: de fábrica, volver a casa, aunque esté aterrizando.")
                } else {
                    t("El dron recibe las palancas centradas hasta que quites el seguro. Un aterrizaje en curso continúa.")
                },
                t("Poner el seguro"),
                true,
                ConfirmAction::ArmInFlight,
            );
            return;
        }
        self.set_dry(dry);
    }

    /// Frames already counted plus the one the driver may be building now.
    fn hold_elrs_dry_sync(&mut self) {
        self.elrs_sync_tx = self.controller.snapshot().map_or(0, |s| s.tx_packets) + 2;
    }

    fn set_dry(&mut self, dry: bool) {
        self.hold_elrs_dry_sync();
        if self.is_mavlink() && !dry {
            // Stick mode and inversions changed with the controls active wait for this.
            self.controller.apply_settings(&self.settings);
        }
        self.dry = dry;
        self.controller.set_dry(dry);
        // Fuente única: el snapshot DEBE reflejarlo en el mismo frame. Antes en
        // demo el raíl decía SEGURO mientras `preflight_block` leía dry=false y
        // dejaba despegar.
        self.snapshot.dry = dry;
        if self.is_mavlink() {
            // El driver abre sticks solo tras 0,25 s de neutro. Hasta su siguiente
            // publicación, la UI muestra el neutro y no anuncia mando activo.
            self.snapshot.awaiting_neutral = !dry;
        }
        if let Some(d) = &mut self.demo {
            d.snapshot.dry = dry;
        }
        self.controller.log.info(if dry {
            "[ui] safe_enabled video_only=true"
        } else {
            "[ui] safe_disabled arm=false takeoff=false"
        });
    }

    pub fn takeoff(&mut self) {
        if self.confirm.is_none() {
            self.check_takeoff(None);
        }
    }

    // Al aceptar se repite el prevuelo completo con la telemetría del último
    // fotograma. Un cambio de mando o de posición invalida el consentimiento.
    fn check_takeoff(&mut self, approved: Option<format::TakeoffConsent>) {
        if self.is_mavlink() {
            if let Err(hold) = format::mavlink_commands(
                &self.mavlink_endpoint,
                self.controller.link_capabilities,
                &self.snapshot,
            ) {
                self.controller.log.info(&format!(
                    "[ui] takeoff_kept reason={} automatic=false",
                    hold.log_reason()
                ));
                self.toast(hold.message(), Tone::Warn);
                return;
            }
        }
        if !self.keys.focused || self.menu_open || self.map_studio.open {
            return;
        }
        if self.is_elrs() {
            self.toast(
                "Con ELRS no hay despegue automático · Activa el control y pulsa Iniciar subida.",
                Tone::Info,
            );
            return;
        }
        if self.snapshot.taking_off {
            return; // The cockpit is already saying so.
        }
        if self.flying() {
            self.toast("En vuelo", Tone::Info);
            return;
        }
        if !self.link_up() {
            self.toast("Sin enlace · Conecta antes el dron", Tone::Warn);
            return;
        }
        if self.snapshot.awaiting_neutral {
            self.toast(
                "Centra las palancas y suelta los botones un momento",
                Tone::Warn,
            );
            return;
        }
        if self.dry || self.snapshot.dry {
            self.toast(
                "Seguro puesto · Quítalo y vuelve a pulsar Despegar",
                Tone::Warn,
            );
            return;
        }
        if self.snapshot.stage == Stage::Idle && self.demo.is_none() {
            self.toast("Sin enlace · Conecta antes el dron", Tone::Warn);
            return;
        }
        let gate = format::takeoff_gate(&self.snapshot, &self.settings);
        if let format::TakeoffGate::Blocked(why) = gate {
            self.toast(why, Tone::Warn);
            return;
        }
        if let Some(why) = self.weather_takeoff_block() {
            self.toast(why, Tone::Warn);
            return;
        }
        if let Some(consent) = approved {
            if gate != format::TakeoffGate::Confirm(consent) {
                self.toast("Algo ha cambiado · Vuelve a pulsar Despegar", Tone::Warn);
                return;
            }
            if consent.keyboard && (self.controls.held || self.key_axes != [0.0; 5]) {
                self.toast(
                    "Suelta las teclas de vuelo y vuelve a intentarlo",
                    Tone::Warn,
                );
                return;
            }
            self.do_takeoff(Some(consent));
            return;
        }
        let format::TakeoffGate::Confirm(consent) = gate else {
            self.do_takeoff(None);
            return;
        };
        // Without a drone the keyboard has nothing to prove.
        if self.demo.is_some() && !consent.no_gps {
            self.do_takeoff(Some(consent));
            return;
        }
        if self.demo.is_none() {
            self.controller.log.info(&format!(
                "[preflight] confirm_pending pad={} sats={} home={} no_gps={}",
                self.snapshot.pad_connected,
                self.snapshot.osd.as_ref().map_or(0, |o| o.sats),
                self.snapshot.home.as_ref().is_some_and(|h| h.homepoint_set),
                consent.no_gps,
            ));
        }
        let mut lines = Vec::new();
        if consent.no_gps {
            if let Some(reason) = self.preflight_block() {
                lines.push(crate::i18n::text(reason));
            }
            lines.push(t("Sin GPS el dron no vuelve solo ni se vigila la distancia. Tendrás que aterrizarlo tú.").into());
        }
        if consent.keyboard {
            lines.push(t("Vuelas con WASD y flechas. L aterriza.").into());
        }
        self.open_confirm(
            match (consent.keyboard, consent.no_gps) {
                (true, true) => t("¿Despegar con teclado y sin GPS?"),
                (true, false) => t("¿Despegar con teclado?"),
                _ => t("¿Despegar sin GPS?"),
            },
            &lines.join("\n"),
            if consent.no_gps {
                t("Despegar sin GPS")
            } else {
                t("Despegar")
            },
            true,
            ConfirmAction::Takeoff {
                consent,
                keyboard_verified: false,
            },
        );
    }

    /// Despegue ya validado: lo usa el botón y la confirmación sin GPS.
    fn do_takeoff(&mut self, consent: Option<format::TakeoffConsent>) {
        if self.demo.is_some() {
            if self.sim_command(SimCommand::Takeoff) {
                self.controller.gamepad.rumble(0.7, 150);
            }
            return;
        }
        let enable_no_gps = consent.is_some_and(|c| c.no_gps) && !self.settings.allow_no_gps_flight;
        if enable_no_gps {
            self.settings.allow_no_gps_flight = true;
            self.controller.apply_settings(&self.settings);
        }
        let accepted = match consent {
            Some(c) if !self.is_mavlink() => self
                .controller
                .request_confirmed_neo_takeoff(c.keyboard, c.no_gps),
            _ => self.controller.request_takeoff(),
        };
        if accepted != Some(true) {
            if enable_no_gps {
                self.settings.allow_no_gps_flight = false;
                self.controller.apply_settings(&self.settings);
            }
            let why = self
                .controller
                .snapshot()
                .map(|s| s.takeoff_refusal)
                .filter(|t| !t.is_empty())
                .unwrap_or_else(|| "El dron no ha aceptado despegar".into());
            self.toast(why, Tone::Warn);
        } else {
            self.controller.log.info("[preflight] takeoff_queued");
            self.controller.gamepad.rumble(0.7, 150);
        }
    }

    pub fn land(&mut self) {
        if !self.can_land() {
            self.toast(
                if self.is_elrs() {
                    "Gas mínimo no disponible · Hacen falta enlace, control activo, el gas abajo y las demás palancas centradas."
                } else {
                    "No hay nada que aterrizar · Sin enlace o con los motores parados"
                },
                Tone::Warn,
            );
            return;
        }
        if self.demo.is_some() {
            if self.sim_command(SimCommand::Land) {
                self.controller.gamepad.rumble(0.6, 160);
            }
            return;
        }
        self.controller.request_land();
        self.say_if_the_landing_waits();
        self.controller.gamepad.rumble(0.6, 160);
    }

    pub fn force_land(&mut self) {
        if !self.can_land() {
            self.toast(
                if self.is_elrs() {
                    "Gas mínimo no disponible · Hacen falta enlace, control activo, el gas abajo y las demás palancas centradas."
                } else {
                    "No hay nada que aterrizar · Sin enlace o con los motores parados"
                },
                Tone::Warn,
            );
            return;
        }
        if self.demo.is_some() {
            if self.sim_command(SimCommand::ForceLand) {
                self.controller.gamepad.rumble(1.0, 320);
            }
            return;
        }
        self.controller.request_force_land();
        self.say_if_the_landing_waits();
        self.controller.gamepad.rumble(1.0, 320);
    }

    // Use one availability check for the touch target and for keyboard / controller input.
    fn return_block(&self) -> Option<(&'static str, &'static str)> {
        if self.demo.as_ref().is_some_and(|d| d.sim.workshop()) {
            Some((
                "No disponible",
                "La vuelta a casa no está disponible en el taller",
            ))
        } else if self.is_elrs()
            || self
                .demo
                .as_ref()
                .is_some_and(|d| d.sim.profile().is_whoop())
            || (self.is_mavlink() && !self.controller.link_capabilities.rth)
        {
            Some((
                "No disponible",
                "Volver a casa no está disponible con este dron",
            ))
        } else if self.dry || self.snapshot.dry {
            Some((
                "Seguro puesto",
                "Seguro puesto · Quítalo y vuelve a pulsar Volver a casa",
            ))
        } else if !self.link_up() {
            Some((
                "Sin enlace",
                "Sin enlace · No se puede pedir la vuelta a casa",
            ))
        } else if !self.snapshot.home.is_some_and(|h| h.homepoint_set) {
            let why = if self.settings.allow_no_gps_flight {
                "No puede volver a casa · Este vuelo es sin GPS"
            } else {
                "No puede volver a casa · Aún no tiene punto de casa"
            };
            Some(("Sin punto de casa", why))
        } else {
            None
        }
    }

    pub fn go_home(&mut self) {
        if let Some((_, reason)) = self.return_block() {
            if self.is_mavlink() && !self.controller.link_capabilities.rth {
                self.controller
                    .log
                    .info("[ui] rth_kept reason=autopilot_blocked capability=rth");
            }
            self.toast(reason, Tone::Warn);
            return;
        }
        let what = match self.snapshot.dist_home_m {
            Some(d) => fill(
                "El dron volverá a su punto de casa, a ~ m, y aterrizará allí.",
                &[&format!("{d:.0}")],
            ),
            None => t("El dron volverá a su punto de casa y aterrizará allí.").into(),
        };
        self.open_confirm(
            t("¿Volver a casa?"),
            &what,
            t("Volver y aterrizar"),
            false,
            ConfirmAction::GoHome,
        );
    }

    pub fn toggle_sport(&mut self) {
        // Sport would turn the attempt into a rehearsal with no way back.
        if self.demo.as_ref().is_some_and(|d| d.challenge.active()) {
            self.toast(t("Durante un reto no se cambia el modo sport"), Tone::Info);
            return;
        }
        self.stop_lesson(LessonEnd::Stopped);
        if let Some(d) = &mut self.demo {
            d.sim.set_sport(!d.sim.sport);
            return;
        }
        self.controller.toggle_sport();
    }

    /// Demo: the flight buttons drive the simulator. False when it refused (and said why).
    fn sim_command(&mut self, cmd: SimCommand) -> bool {
        self.stop_lesson(LessonEnd::Stopped);
        let cfg = DemoState::sim_config(&self.settings);
        let Some(d) = &mut self.demo else {
            return false;
        };
        let launching = cmd == SimCommand::Takeoff && !d.sim.airborne();
        match d.sim.command(cmd, &cfg) {
            Some(note) => {
                self.sim_note(note);
                false
            }
            None => {
                if launching {
                    d.hover_history = Default::default();
                }
                true
            }
        }
    }

    fn sim_note(&mut self, note: Note) {
        self.toast(note.text, if note.warn { Tone::Warn } else { Tone::Info });
        if let Some(toast) = self.toasts.back_mut().filter(|t| t.text == note.text) {
            toast.flight = true;
        }
    }

    /// Flies the demo drone one frame with the pilot's sticks (pad, or else the keyboard).
    fn tick_demo(&mut self) {
        let touches = |app: &Self| app.demo.as_ref().map_or(0, |d| d.sim.contact_count());
        let before = touches(self);
        self.tick_demo_at(Instant::now());
        if let Some(d) = self.demo.as_ref().filter(|_| touches(self) > before) {
            let hit = d.sim.sound_state()[2];
            let ms = 60 + (140. * hit) as u32;
            self.controller.gamepad.rumble(0.25 + 0.75 * hit, ms);
        }
    }

    fn tick_demo_at(&mut self, now: Instant) {
        const STEP: Duration = Duration::from_millis(10);
        let Some(d) = &mut self.demo else { return };
        let elapsed = now.saturating_duration_since(d.sim_at);
        let mut keys = self.key_axes;
        // The other two soften the keys themselves: speed ramps or a held gas.
        if matches!(
            d.sim.profile(),
            cometa_core::demo_sim::SimProfile::WhoopAngle
                | cometa_core::demo_sim::SimProfile::WhoopAcro
        ) {
            keys = d.thumbs.push(keys, elapsed.as_secs_f64().min(0.1));
        }
        let Some(d) = &self.demo else { return };
        let pad = self.pad_reading;
        let ready = self.scene_ready();
        let use_pad = self.settings.input_source == InputSource::Gamepad && pad.is_some();
        let (raw, gimbal) = match pad.filter(|_| use_pad) {
            Some(p) => {
                // The wheel wins while it moves, as in the engine.
                let wheel = p.gimbal_wheel();
                let axis = if wheel != 0.0 { wheel } else { p.gimbal_axis() };
                ([p.lx, p.ly, p.rx, p.ry], axis)
            }
            None => ([keys[0], keys[1], keys[2], keys[3]], keys[4]),
        };
        let idle = raw.iter().all(|v| v.abs() < 0.06) && gimbal.abs() < 0.06;
        // Pausa, menú, diálogo, clip, ventana sin foco o cambio de mando: los
        // sticks no llegan al simulador. Al volver, se ignoran hasta centrarlos.
        let device_changed = std::mem::take(&mut self.pad_hold_frame);
        let back_held = pad.is_some_and(|p| p.buttons & XINPUT_BACK != 0);
        let missing_focus = !self.keys.focused && self.bench.is_none();
        // Compiling the first shaders can outlast the idle page heartbeat.
        // Freeze during that gap, but a keyboard already at rest on the
        // launch pad has no held command to release. An actual blur, a live
        // manoeuvre or a pending neutral check still requires centring.
        let idle_start = self.keys.idle_timeout
            && !d.sim.engaged()
            && !use_pad
            && idle
            && !back_held
            && !self.sticks_hold;
        let modal = self.map_studio.open
            || self.demo_paused
            || self.page.typing
            || self.menu_open
            || self.confirm.is_some()
            || self.send_diag.is_some()
            || d.video.is_some()
            || self.renderer.hidden
            || (missing_focus && !idle_start)
            || device_changed;
        // Back is a level-triggered emergency command. A hold that started
        // behind a menu must end before a new landing can be requested.
        self.sticks_hold = modal || (self.sticks_hold && (!idle || back_held));
        let s = &self.settings;
        let manual = d.sim.profile() == cometa_core::demo_sim::SimProfile::MeteorElrs;
        // A neutral command is not a pause: in Acro the rotors and attitude
        // would keep evolving. Discard elapsed time instead, in every mode.
        let frozen = missing_focus
            || modal
            || self.sticks_hold
            || (manual && (self.dry || d.snapshot.dry))
            || d.challenge.finished()
            || !ready;
        let input = if self.bench.is_some() || self.sticks_hold || self.dry || d.snapshot.dry {
            SimInput::neutral()
        } else {
            let gain = if d.sim.sport {
                cometa_core::session::SPORT_GAIN
            } else {
                s.gain
            };
            let invert = [
                s.invert_throttle,
                s.invert_yaw,
                s.invert_pitch,
                s.invert_roll,
            ];
            if manual {
                cometa_core::demo_sim::meteor_input(
                    raw,
                    s.deadzone,
                    s.mode,
                    invert,
                    s.expo,
                    gain,
                    d.sim.meteor_angle_curve,
                )
            } else {
                cometa_core::demo_sim::sim_input_for_profile(
                    d.sim.profile(),
                    raw,
                    gimbal,
                    s.deadzone,
                    s.mode,
                    invert,
                    s.expo,
                    gain,
                )
            }
        };
        let cfg = DemoState::sim_config(s);
        // Pausada o con un clip delante, la simulación no avanza: cada
        // experiencia tiene su propia fuente y su propio reloj.
        let back = !frozen && back_held;
        let brake_interrupted = frozen
            || self.dry
            || d.snapshot.dry
            || back_held
            || self.bench.is_some()
            || !d.free_brake_profile()
            || (s.input_source == InputSource::Gamepad && (!use_pad || self.pad_mute));
        let visual_centered =
            !brake_interrupted && input.roll == 0. && input.pitch == 0. && input.yaw == 0.;
        let visual_side = if visual_centered && d.visual_brake {
            self.visual.sim_side(d, now)
        } else {
            None
        };
        let lost_input = d.lesson.active()
            && (!self.lesson_frame_ready() || !d.snapshot.control_ready() || now < d.sim_at);
        let Some(d) = &mut self.demo else { return };
        if lost_input {
            d.lesson.finish(LessonEnd::Unavailable);
        }
        d.visual_centered = visual_centered;
        if brake_interrupted {
            d.sim.cancel_brake();
            d.visual_brake = false;
            self.visual.clear();
        } else if !visual_centered {
            self.visual.clear();
        } else if let Some(side) = visual_side {
            d.try_visual_brake(side);
        }
        d.sim_at = now;
        d.frozen = frozen;
        // Waiting for the first picture stops the physics, not a prepared
        // manoeuvre; one already flying is cut by `lost_input` above.
        let blocked =
            modal || self.dry || d.snapshot.dry || d.reason().is_some() || self.bench.is_some();
        // A manual takeover or stale reading also counts between two steps.
        // Sticks off centre only keep a prepared manoeuvre waiting.
        if blocked || (!idle && !(self.sticks_hold && d.lesson.waiting())) {
            d.lesson.finish(if blocked {
                LessonEnd::Stopped
            } else {
                LessonEnd::Manual
            });
        }
        let before = *lock(&d.pose);
        // The first view of free flight is already alive: it sways and its
        // rotors turn while nobody has touched anything.
        let swaying = matches!(d.fpv, Some(DemoFeed::Page))
            && !d.challenge.active()
            && !d.lesson.active()
            && (d.sim.wind_enabled() || (d.observer && d.sim.airborne()));
        let mut notes = Vec::new();
        if let Some(bench) = &mut self.bench {
            notes = bench.advance(now, frozen, &mut d.sim, &cfg);
        } else if frozen {
            d.pending = Duration::ZERO;
            d.gesture = None;
            d.idle = true;
        } else {
            // Same 100 Hz as the reference route. No large catch-up after a
            // suspended web view or a breakpoint, and no rounding each frame.
            let elapsed = elapsed.min(Duration::from_millis(100));
            d.pending += elapsed;
            let dt = STEP.as_secs_f64();
            while d.pending >= STEP {
                d.pending -= STEP;
                // Waiting on the pad must never start the flight or an exercise.
                if swaying {
                    d.sim.idle(dt);
                }
                d.hover_history.remember(&d.sim);
                d.input = d.lesson.input(&d.sim, dt, input, blocked, idle);
                notes.extend(d.sim.step(dt, &d.input, &cfg));
                d.lesson.after_step(&d.sim, dt);
                d.challenge.tick(&d.sim, dt);
                if d.challenge.finished() {
                    self.demo_paused = true;
                    d.frozen = true;
                    d.pending = Duration::ZERO;
                    break;
                }
            }
            if swaying && !d.sim.engaged() {
                d.preflight += elapsed;
            }
            if let Some(score) = d.lesson.drill_score() {
                self.autopilot.last_drill = Some(score);
            }
        }
        if !d.sim.airborne() || d.sim.in_contact() || d.sim.crashed() || d.sim.automatic_landing() {
            d.visual_brake = false;
        }
        // Turns and 10 ms steps do not divide each other: the picture is of a
        // copy flown through what is left, so it advances evenly. Its notes
        // are dropped and nothing is scored from it.
        let pose = if frozen || self.bench.is_some() || d.pending.is_zero() {
            d.sim.pose()
        } else {
            let mut ahead = d.sim.clone();
            if swaying {
                ahead.idle(d.pending.as_secs_f64());
            }
            ahead.step(d.pending.as_secs_f64(), &d.input, &cfg);
            ahead.pose()
        };
        if before != pose {
            d.seq = d.seq.wrapping_add(1);
            if !frozen {
                if d.idle && !idle && matches!(d.fpv, Some(DemoFeed::Page)) {
                    d.gesture = Some((d.seq, now));
                }
                d.idle = idle;
            }
        }
        *lock(&d.pose) = pose;
        d.back_since = back.then(|| d.back_since.unwrap_or(now));
        for note in notes {
            self.sim_note(note);
        }
    }

    fn stop_pair(&mut self) {
        self.recorder.stop();
        if let Some(path) = self.recorder.native.take() {
            if self.controller.record_path.as_ref() == Some(&path) {
                self.controller.toggle_record(false);
            }
        }
    }

    pub fn toggle_record(&mut self) {
        let on = !self.snapshot.recording;
        if self.demo.is_some() {
            // No hay archivo detrás: el botón informa y no enciende un REC falso.
            self.toast(
                "Grabación simulada · No se guarda ningún archivo",
                Tone::Info,
            );
            return;
        }
        if self.recorder.active() {
            self.stop_pair();
            self.toast("Terminando de guardar los vídeos", Tone::Info);
            return;
        }
        if on && (self.capture.is_some() || self.layout.dual || self.needs_hdmi()) {
            if !self.video_live {
                self.toast("Sin señal", Tone::Warn);
                return;
            }
            match self.recorder.start(cred::flights_dir(), self.journal.clock) {
                Ok(()) => {
                    // Neo exposes the original HEVC packets in addition to RGB.
                    // Keep them even if the bounded display encoder drops frames.
                    if self.records_neo_packets()
                        && !self.needs_hdmi()
                        && self.controller.session.is_some()
                    {
                        if let Some(worker) = self.file_worker() {
                            self.recorder.buffer_network(
                                &worker,
                                self.snapshot.method == "test",
                                self.journal.live.as_ref().map(|m| m.id.clone()),
                                Self::FRAME_MAX_AGE,
                            );
                        }
                        let notice = self.controller.toggle_record(true);
                        self.recorder.native = self.controller.record_path.clone();
                        if self.recorder.native.is_none() {
                            self.toast(notice, Tone::Warn);
                            return;
                        }
                    }
                    self.toast("Grabando dos vídeos · Con y sin instrumentos", Tone::Info);
                    if crate::capture::low_space_warning() {
                        self.toast(crate::capture::low_space_text(), Tone::Warn);
                    }
                }
                Err(e) => self.toast(e, Tone::Warn),
            }
            return;
        }
        let msg = self.controller.toggle_record(on);
        let tone = match (on, self.controller.record_path.is_some()) {
            (true, false) => Tone::Warn,
            (true, true) => Tone::Danger,
            (false, _) => Tone::Neutral,
        };
        self.toast(msg, tone);
    }

    pub fn toggle_csv(&mut self) {
        let on = !self.snapshot.csv_active;
        let msg = self.controller.toggle_csv(on);
        self.toast(msg, if on { Tone::Info } else { Tone::Neutral });
    }

    pub fn request_keyframe(&mut self) {
        if self.demo.is_some() {
            return; // Its picture is not made of keyframes.
        }
        if self.needs_hdmi() {
            self.toast(
                "Este enlace no lleva vídeo · Conecta una capturadora HDMI",
                Tone::Quiet,
            );
            return;
        }
        if !self.link_up() {
            self.toast(
                "Sin enlace · No se puede pedir una imagen nueva",
                Tone::Warn,
            );
            return;
        }
        if let Some(s) = &self.controller.session {
            s.request_keyframe();
        }
        self.toast("Se ha pedido al dron una imagen nueva", Tone::Info);
    }

    pub fn take_photo(&mut self) {
        // The demo's frames are not the pilot's: nothing lands in the flights folder.
        if self.demo.is_some() {
            self.toast("El simulador no guarda fotos", Tone::Info);
            return;
        }
        let frame = self.camera_frame().cloned();
        match self.controller.take_photo(frame, self.capture.is_some()) {
            Ok(msg) => {
                self.trace.photo();
                self.toast(msg, Tone::Ok);
            }
            Err(why) => self.toast(why, Tone::Warn),
        }
    }

    fn gimbal_set(&mut self, value: f64) {
        self.gimbal_target = value.clamp(-90.0, 10.0);
        if !self.link_up() {
            self.toast("Sin enlace · La cámara no se ha movido", Tone::Warn);
            return;
        }
        if self.snapshot.osd.is_some() && !self.flying() {
            self.toast("El Neo solo mueve la cámara en vuelo", Tone::Warn);
            return;
        }
        if let Some(d) = &mut self.demo {
            d.sim.aim_gimbal(self.gimbal_target);
            return;
        }
        self.controller.request_gimbal(self.gimbal_target);
    }

    /// The autopilot's own words: Cometa does not know what each one means. One that
    /// keeps coming is said once.
    fn tell_autopilot_warning(&mut self, before: Option<(String, Instant)>) {
        let Some((text, at)) = &self.snapshot.fc_warning else {
            return;
        };
        let again = before.is_some_and(|(last, then)| {
            last == *text && at.duration_since(then) < Duration::from_secs(20)
        });
        if !again && self.flying() {
            self.toast(format!("El autopiloto avisa · {text}"), Tone::Warn);
        }
    }

    /// It ended without leaving the ground, and nobody has said why.
    fn tell_takeoff_called_off(&mut self, before: bool) {
        let s = &self.snapshot;
        let ended = before && !s.taking_off;
        // Without a link there is no knowing: it may be on its way up.
        let grounded = s.osd.as_ref().is_some_and(|osd| !osd.in_air);
        if ended && grounded && s.takeoff_refusal.is_empty() {
            self.toast("Despegue cancelado", Tone::Info);
        }
    }

    /// Opening a UDP endpoint proves nothing: a mistyped bridge IP must not
    /// replace the good one, so it is saved with the first telemetry.
    fn remember_live_mavlink(&mut self) {
        if self.snapshot.method == "mavlink" && self.snapshot.stage == Stage::Live {
            if let Some(endpoint) = self.pending_mavlink.take() {
                self.edit_settings(|s| s.remember_mavlink(&endpoint));
            }
        }
    }

    pub fn edit_settings(&mut self, edit: impl FnOnce(&mut Settings)) {
        let before = self.settings.clone();
        edit(&mut self.settings);
        if before.llm_provider != self.settings.llm_provider
            || before.llm_api_key_env != self.settings.llm_api_key_env
            || before.llm_model != self.settings.llm_model
        {
            self.chat.reset_sharing();
        }
        if self.demo.is_some() {
            // La demo trabaja sobre una copia: el archivo real no cambia. El
            // idioma sí se conserva, pero vive aparte (menu i18n::picker).
            return;
        }
        if let Err(e) = self.settings.save(&self.settings_path) {
            self.toast(
                format!("No se pudieron guardar los ajustes: {e}"),
                Tone::Danger,
            );
        }
        self.controller.apply_edits(&before, &self.settings);
        self.controller.log.info(&format!(
            "[ui] settings_changed {}",
            self.settings.summary()
        ));
        // En vuelo, un cambio de límites o de respuesta se aplica al momento:
        // el piloto tiene que saberlo, no descubrirlo por el comportamiento.
        if self.menu_open && self.flying() && !self.is_elrs() {
            let vuelo = [
                ("gain", "Velocidad máxima"),
                ("expo", "Suavidad en el centro"),
                ("deadzone", "Zona muerta"),
                ("batt_land_soc", "Aterrizar con batería baja"),
                ("geofence_dist_m", "Distancia máxima"),
                ("geofence_alt_m", "Altura máxima"),
            ];
            let cambiado = vuelo.iter().find_map(|(campo, nombre)| {
                // Comparación directa, sin serializar: settings ya está en memoria.
                let igual = match *campo {
                    // A MAVLink autopilot has its own.
                    "gain" => self.is_mavlink() || before.gain == self.settings.gain,
                    "expo" => self.is_mavlink() || before.expo == self.settings.expo,
                    "deadzone" => before.deadzone == self.settings.deadzone,
                    "batt_land_soc" => before.batt_land_soc == self.settings.batt_land_soc,
                    "geofence_dist_m" => before.geofence_dist_m == self.settings.geofence_dist_m,
                    _ => before.geofence_alt_m == self.settings.geofence_alt_m,
                };
                (!igual).then_some(*nombre)
            });
            if let Some(nombre) = cambiado {
                let name = crate::i18n::text(nombre);
                self.toast(fill("Aplicado en vuelo · ~", &[&name]), Tone::Warn);
            }
        }
    }

    fn track_input_neutral(&mut self, now: Instant, axes: [f64; 5], held: bool) {
        let pad_neutral = self.pad_reading.is_none_or(|p| {
            p.lx.abs().max(p.ly.abs()).max(p.rx.abs()).max(p.ry.abs()) <= 0.1
                && p.lt <= 0.1
                && p.rt <= 0.1
                && p.buttons == 0
        });
        let keys_neutral = !held && axes.iter().all(|a| a.abs() <= 0.1);
        if pad_neutral && keys_neutral && self.pad_wizard.is_none() {
            self.input_neutral_since.get_or_insert(now);
        } else {
            self.input_neutral_since = None;
        }
    }

    /// Why the input source cannot be changed right now, if it cannot.
    pub fn input_switch_block(&self) -> Option<String> {
        if self.is_elrs() {
            return Some("Con ELRS se vuela con el mando".into());
        }
        let flying = self.flying() || self.snapshot.motors_running() || !self.dry;
        if self.demo.is_some() {
            if flying {
                return Some("Pon el seguro y aterriza antes de cambiar de control".into());
            }
        } else {
            if !self.snapshot.dry {
                return Some("Pon el seguro antes de cambiar de control".into());
            }
            if self.snapshot.motors_running()
                || self.snapshot.osd.as_ref().is_some_and(|o| o.in_air)
            {
                return Some("Aterriza y para los motores antes de cambiar de control".into());
            }
            if format::in_link(self.snapshot.stage) {
                match self.snapshot.osd.as_ref() {
                    Some(o) if !o.motors_running() && !o.in_air => {}
                    Some(_) => {
                        return Some(
                            "Aterriza y para los motores antes de cambiar de control".into(),
                        )
                    }
                    None => {
                        return Some(
                            "Sin datos del dron en tierra no se puede cambiar de control".into(),
                        )
                    }
                }
            }
        }
        if self
            .input_neutral_since
            .is_none_or(|t| t.elapsed() < Duration::from_millis(250))
        {
            return Some("Suelta las palancas y las teclas un momento".into());
        }
        None
    }

    /// Changes the explicit control source. Never called automatically in flight.
    pub fn set_input_source(&mut self, source: InputSource) {
        if self.settings.input_source == source {
            return;
        }
        if let Some(why) = self.input_switch_block() {
            self.toast(why, Tone::Warn);
            return;
        }
        self.edit_settings(|s| s.input_source = source);
        if self.demo.is_some() {
            if let Some(d) = &mut self.demo {
                d.snapshot.input_source = source;
            }
        } else {
            self.controller.set_input_source(source);
        }
        self.snapshot.input_source = source;
        self.input_neutral_since = None;
        if let Some(shared) = self.controller.shared() {
            shared.keyboard.set([0.; 5]);
        }
        self.key_axes = [0.; 5];
        self.toast(
            format!("Ahora vuelas con: {}", crate::i18n::t(source.label_es())),
            Tone::Info,
        );
    }

    pub fn copy_log(&mut self) {
        let text = self.diagnostic_package();
        if crate::clipboard::copy_text(&text) {
            self.toast("Diagnóstico copiado", Tone::Ok);
        } else {
            self.toast("No se pudo copiar el diagnóstico", Tone::Danger);
        }
    }

    fn write_diagnostic_file(&self, text: &str) -> Result<PathBuf, String> {
        let target = cometa_core::cred::flights_dir().join(format!(
            "cometa-diagnostic-{}.txt",
            chrono::Utc::now().format("%Y%m%d-%H%M%S")
        ));
        cred::atomic_write_text(&target, &(text.to_string() + "\n")).map_err(|e| e.to_string())?;
        Ok(target)
    }

    pub fn save_diagnostics(&mut self) {
        let text = self.diagnostic_package();
        match self.write_diagnostic_file(&text) {
            Ok(target) => self.toast(
                format!(
                    "Diagnóstico guardado · {}",
                    target
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default()
                ),
                Tone::Ok,
            ),
            Err(e) => self.toast(
                format!("No se pudo guardar el diagnóstico: {e}"),
                Tone::Danger,
            ),
        }
    }

    /// Summary plus the redacted session log. This is what Copy, Save and Send share.
    pub(crate) fn diagnostic_package(&self) -> String {
        let mut out = self.diagnostics_text();
        out.push_str("\n\nlogs:\n");
        let mut rows: Vec<String> = Vec::new();
        let mut used = 0usize;
        for line in self.log_lines.iter().rev() {
            let text = cometa_core::logbuf::redact(&redact_home(&line.text));
            let row = format!("{} {:5} {}\n", line.stamp, line.level.name(), text);
            if used + row.len() > 200_000 {
                break;
            }
            used += row.len();
            rows.push(row);
        }
        rows.reverse();
        for row in rows {
            out.push_str(&row);
        }
        out
    }

    /// Opens the mandatory preview dialog. Long packages are saved as a file
    /// and the issue form opens without the diagnostic body so the pilot can
    /// attach the file (GitHub rejects very long prefilled URLs).
    pub fn open_send_diagnostics(&mut self) {
        let package = self.diagnostic_package();
        let os = format!("{} {}", std::env::consts::OS, std::env::consts::ARCH);
        let full = issue_url(cometa_core::VERSION, &os, Some(&package));
        let (url, saved_file) = if full.len() <= MAX_ISSUE_URL {
            (full, None)
        } else {
            match self.write_diagnostic_file(&package) {
                Ok(path) => (
                    issue_url(cometa_core::VERSION, &os, None),
                    path.file_name().map(|n| n.to_string_lossy().into_owned()),
                ),
                Err(e) => {
                    self.toast(
                        format!("No se pudo guardar el diagnóstico: {e}"),
                        Tone::Danger,
                    );
                    return;
                }
            }
        };
        self.controller.log.info(&format!(
            "[ui] diagnostics_send_preview chars={} saved_file={}",
            package.len(),
            saved_file.is_some()
        ));
        self.send_diag = Some(SendDialog {
            preview: package,
            url,
            saved_file,
        });
    }

    pub fn confirm_send_diagnostics(&mut self) {
        let Some(dialog) = self.send_diag.take() else {
            return;
        };
        if open_url(&dialog.url) {
            self.controller.log.info(&format!(
                "[ui] diagnostics_issue_opened saved_file={}",
                dialog.saved_file.is_some()
            ));
            self.toast("Incidencia abierta en el navegador", Tone::Ok);
        } else {
            self.toast("No se pudo abrir el navegador.", Tone::Danger);
        }
    }

    pub(crate) fn hevc_drops(&self) -> Option<HevcCounters> {
        if self.demo.is_some()
            || self.capture.is_some()
            || self.capture_worker.is_some()
            || !matches!(self.snapshot.method.as_str(), "ble" | "wifi" | "udp")
            || self.snapshot.video_packets == 0
        {
            return None;
        }
        let w = &self.controller.shared.as_ref()?.worker;
        Some(HevcCounters {
            original: w.rec_drops.load(Ordering::Relaxed),
            queue: w.queue_drops.load(Ordering::Relaxed),
            waiting: w.stats.skipped_until_irap.load(Ordering::Relaxed),
            replaced: w.stats.frames_replaced.load(Ordering::Relaxed),
            corrupt: w.stats.corrupt_frames.load(Ordering::Relaxed),
            frames_gpu: w.stats.frames_gpu.load(Ordering::Relaxed),
        })
    }

    fn diagnostics_text(&self) -> String {
        let s = &self.snapshot;
        // Treat all free text (including paths, notices, filenames, driver errors
        // and pasted configuration) as private. Export only typed counters and
        // stage names from a fixed vocabulary, even for older log entries.
        let stage = |value: &str| {
            format::FLOW_STAGES
                .iter()
                .copied()
                .chain(["idle", "error", "disconnected", "crsf", "mavlink"])
                .find(|&known| known == value)
        };
        let mut out = vec![
            format!(
                "{} {} · {} {}",
                cometa_core::APP_NAME,
                cometa_core::VERSION,
                std::env::consts::OS,
                std::env::consts::ARCH
            ),
            format!(
                "stage={} session={:?} link={:?}",
                stage(&self.banner_stage).unwrap_or("other"),
                s.stage,
                s.authority
            ),
            format!(
                "warnings={} errors={} fps={:.0}",
                self.log_counts.0, self.log_counts.1, self.fps
            ),
            format!(
                "dry={} sport={} input={} pad={} gain={:.0}% recording={}",
                s.dry,
                s.sport_mode,
                s.input_source.code(),
                s.pad_connected,
                s.gain * 100.0,
                s.recording || self.recorder.active()
            ),
            match &s.osd {
                Some(o) => format!(
                    "alt_m={:.1} alt_ref={} amsl_m={}",
                    o.height_m,
                    o.height_ref.code(),
                    o.amsl_m.map_or_else(|| "-".into(), |v| format!("{v:.1}"))
                ),
                None => "alt_ref=none".into(),
            },
            match &self.capture {
                Some(src) => {
                    let (gaps, last_gap_ms, _) = src.gap_stats();
                    format!(
                        "capture=external phase={} frames={} errors={} gaps={gaps} last_gap_ms={last_gap_ms} mode={} low_space={}",
                        src.phase().code(), src.frames(), src.errors(), src.negotiated(),
                        crate::capture::low_space_warning()
                    )
                }
                None => "capture=off".into(),
            },
            crate::weather::diagnostic_line(self, chrono::Utc::now().timestamp()),
            {
                let method = match s.method.as_str() {
                    "ble" | "wifi" | "udp" | "crsf" | "mavlink" | "msp" => s.method.as_str(),
                    _ => "other",
                };
                let managed = self
                    .controller
                    .wifi
                    .lock()
                    .ok()
                    .is_some_and(|w| w.is_some());
                format!(
                    "network: method={} managed_wifi={} creds_saved={} endpoint=redacted",
                    method,
                    managed,
                    cred::load_credentials(None).is_some()
                )
            },
            format!(
                "tx={} rx={} rtx={} txerr={}",
                s.tx_packets, s.rx_packets, s.retransmits, s.tx_errors
            ),
        ];
        if let Some(drops) = self.hevc_drops() {
            out.push(format!(
                "video: pkts={} kept={} dec={} err={} dropped={} skipped={} synced={} recovering={}",
                s.video_packets,
                s.video_kept,
                s.video_decoded,
                s.video_decode_errors,
                s.video_dropped,
                s.video_skipped,
                s.video_synced,
                s.video_recovering,
            ));
            out.push(format!(
                "hevc_session: original_rec_drops={} queue_drops={} skipped_until_irap={} replaced_before_ui={} corrupt={} frames_gpu={}",
                drops.original, drops.queue, drops.waiting, drops.replaced, drops.corrupt, drops.frames_gpu
            ));
        }
        for line in self
            .log_lines
            .iter()
            .rev()
            .take(800)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
        {
            if let Some((tag, _)) = line.text.strip_prefix('[').and_then(|t| t.split_once(']')) {
                if let Some(known) = stage(tag) {
                    out.push(format!("#{} {} {known}", line.seq, line.level.name()));
                }
            }
        }
        if let Some(tx) = s.control_tx {
            out.push(format!("manual_now local={:?} attempts={} sent={} dropped={} errors={} neutral_retries={} execution=unknown",
                tx.last,tx.attempts,tx.sent,tx.dropped,tx.errors,tx.neutral_retries));
        }
        out.extend(self.controls.diagnostics(self.started));
        out.extend(self.alerts.diagnostics(self.started));
        out.join("\n")
    }

    pub fn clear_log(&mut self) {
        self.controls.clear_history();
        self.alerts.clear_history();
        self.controller.log.buffer.clear();
        self.log_lines.clear();
        self.log_counts = (0, 0);
        self.log_seq = 0;
        self.errs_seen = 0;
        self.controller
            .log
            .info("[ui] screen_log_cleared file=kept");
    }

    pub fn open_config_dir(&mut self) {
        open_path(&cred::config_dir());
    }

    pub fn confirm_steam(&mut self) {
        self.open_confirm(
            t("¿Cerrar Steam?"),
            t("Se cierra del todo, con sus juegos y descargas. Cometa recupera el mando en unos segundos."),
            t("Cerrar Steam"),
            false,
            ConfirmAction::Steam,
        );
    }

    /// Cerrar la app: en vuelo, o con un plan sin guardar, pide confirmación.
    pub fn request_exit(&mut self) {
        self.controller.log.info("[ui] exit_requested");
        let flying = self.maybe_flying();
        let unsaved = self.map_studio.edited().then(|| {
            let plan = &self.map_studio.active_plan.name;
            fill("Los cambios sin guardar del plan «~» se pierden.", &[plan])
        });
        if !flying && unsaved.is_none() {
            self.leaving = true;
        } else if self.confirm.is_some() {
            // The question on screen goes first.
        } else if flying {
            let mut lines =
                vec![
                    t("Al salir se corta el control. Si estás volando, aterriza antes.")
                        .to_string(),
                ];
            lines.extend(unsaved);
            self.open_confirm(
                t("¿Salir con el dron en vuelo?"),
                &lines.join("\n"),
                t("Salir"),
                true,
                ConfirmAction::ExitInFlight,
            );
        } else {
            self.open_confirm(
                t("¿Salir sin guardar el plan?"),
                &unsaved.unwrap_or_default(),
                t("Salir sin guardar"),
                true,
                ConfirmAction::ExitUnsaved,
            );
        }
    }

    fn open_confirm(
        &mut self,
        title: &str,
        text: &str,
        ok: &str,
        danger: bool,
        action: ConfirmAction,
    ) {
        self.f_hold = None;
        self.force_btn_hold = None;
        self.confirm_id += 1;
        self.confirm = Some(Confirm {
            title: title.into(),
            text: text.into(),
            ok: ok.into(),
            danger,
            action,
        });
    }

    /// A question is on screen: it owns every key and every order.
    pub(crate) fn asking(&self) -> bool {
        self.confirm.is_some()
    }

    /// The page answers the question it was shown, never a later one.
    fn answer_confirm(&mut self, id: u64, yes: bool) {
        let unproved = |ask: &Confirm| matches!(&ask.action, ConfirmAction::Takeoff { consent, keyboard_verified: false } if consent.keyboard);
        if id != self.confirm_id || yes && self.confirm.as_ref().is_some_and(unproved) {
            return;
        }
        if let Some(ask) = self.confirm.take() {
            if yes {
                self.run_confirm(ask.action);
            } else if let ConfirmAction::Calibrate { ticket, .. } = ask.action {
                self.banco.bench.answer_calibration(ticket, false);
            }
        }
    }

    fn run_confirm(&mut self, action: ConfirmAction) {
        if matches!(
            action,
            ConfirmAction::DisconnectInFlight
                | ConfirmAction::Reconnect(_)
                | ConfirmAction::RepairBle
                | ConfirmAction::ExitInFlight
        ) {
            let method = &self.snapshot.method;
            let serial = self.link_evidence.serial_for(&self.snapshot);
            if !self
                .interrupted_flights
                .iter()
                .any(|cut| cut.identifies(method, serial))
            {
                self.interrupted_flights.push(InterruptedFlight {
                    method: method.clone(),
                    serial: serial.to_owned(),
                });
            }
        }
        match action {
            ConfirmAction::Calibrate { ticket, opened } => {
                bench::answer_calibration(self, ticket, opened)
            }
            ConfirmAction::GoHome if self.demo.is_some() => {
                self.sim_command(SimCommand::GoHome);
            }
            ConfirmAction::GoHome => self.controller.request_go_home(),
            ConfirmAction::Takeoff {
                consent,
                keyboard_verified,
            } => {
                if !consent.keyboard || keyboard_verified {
                    // The dialog has just closed. Sample the actual window and
                    // physical keys before the engine validates this attempt.
                    self.write_keyboard();
                    if !self.keys.focused || consent.keyboard && !self.keys.modifiers.is_none() {
                        self.toast("Algo ha cambiado · Vuelve a pulsar Despegar", Tone::Warn);
                        return;
                    }
                    self.check_takeoff(Some(consent));
                }
            }
            ConfirmAction::ArmInFlight => self.set_dry(true),
            ConfirmAction::InspectElrs => self.confirm_inspection(),
            ConfirmAction::ChangeElrsControl { enable } => {
                if self.is_elrs() {
                    if enable {
                        if let Some(reason) = self.elrs_enable_block() {
                            self.toast(reason, Tone::Warn);
                            return;
                        }
                        // Stick mode and inversions changed while armed wait for this.
                        self.controller.apply_settings(&self.settings);
                    }
                    self.hold_elrs_dry_sync();
                    self.controller.set_dry(!enable);
                    self.dry = !enable;
                    self.show_cockpit();
                    self.toast(
                        if enable {
                            "Control pedido · Espera la confirmación del dron"
                        } else {
                            "Desarmado pedido · Espera la confirmación del dron"
                        },
                        Tone::Info,
                    );
                }
            }
            // The landing may have finished while the question was open.
            // disconnect() still requires a fresh reading from the driver
            // before releasing the practice hold.
            ConfirmAction::DisconnectInFlight if !self.maybe_flying() => self.disconnect(),
            ConfirmAction::DisconnectInFlight => {
                self.disconnect_controller();
                self.toast("Desconectado", Tone::Quiet);
            }
            ConfirmAction::Reconnect(kind) => self.start_connect(kind),
            ConfirmAction::RepairBle => self.do_repair_ble(),
            ConfirmAction::ExitInFlight => {
                self.disconnect_controller();
                self.leaving = true;
            }
            ConfirmAction::ExitUnsaved => self.leaving = true,
            ConfirmAction::Steam => {
                // The background probe's last answer: tasklist here would freeze the frame.
                if self.pad_hogs.is_empty() {
                    self.toast("Steam ya está cerrado", Tone::Neutral);
                } else if cometa_core::gamepad::shutdown_steam() {
                    self.toast(
                        "Cerrando Steam · El mando vuelve en unos segundos",
                        Tone::Info,
                    );
                } else {
                    self.toast(
                        "No se pudo cerrar Steam · Ciérralo desde su icono",
                        Tone::Warn,
                    );
                }
            }
        }
    }

    // ------------------------------------------------------------------
    // Teclado
    // ------------------------------------------------------------------

    fn in_stream_settings(&self) -> bool {
        self.menu_open
            && self.menu_tab == Tab::Settings
            && self.settings_page == menu::SettingsPage::Stream
            && !self.map_studio.open
    }

    fn toggle_window_fullscreen(&mut self) {
        self.restore_window = false;
        self.fullscreen = !self.fullscreen;
        self.host.window(ShellEvent::Fullscreen(self.fullscreen));
    }

    fn handle_keys(&mut self) {
        self.sample_keys();
        // A press belongs to one turn, used or not.
        let pressed = std::mem::take(&mut self.keys.pressed);
        let fresh = |key, mods| pressed.contains(&(key, mods));
        let alone = |key| fresh(key, Modifiers::NONE);
        let escape = pressed.iter().any(|(key, _)| *key == Key::Escape);
        if !self.keys.focused {
            if self.voice.busy() {
                self.voice.reset();
            }
            self.key_axes = [0.; 5];
            return;
        }
        // F12 es push-to-talk solo en el asistente. Esc durante la captura
        // se come aquí, antes de la pausa, el cierre o el diálogo de salida.
        if crate::voice::assistant_surface(self) {
            let path = cometa_core::voice::model_path(&self.settings.whisper_model);
            let f12 = self.keys.down.contains(&Key::F12) || self.assistant.holding();
            let block = crate::voice::gates(self, true);
            if self.voice.on_keys(f12, escape, block, &path) {
                self.key_axes = [0.; 5];
                return;
            }
        } else if self.voice.busy() {
            self.voice.reset();
        }
        if let Some(done) = self.voice.take_text() {
            match done {
                Ok(text) => self.accept_transcript(text),
                Err(status) => {
                    let line = crate::voice::status_text(status);
                    if !line.is_empty() {
                        self.chat.last_error = Some(line.to_string());
                    }
                }
            }
        }
        if self.send_diag.is_some() {
            self.key_axes = [0.0; 5];
            self.f_hold = None;
            self.force_btn_hold = None;
            if escape {
                self.controller.log.info("[ui] diagnostics_send_cancelled");
                self.send_diag = None;
            }
            return;
        }
        // The pause panel owns input, including Tab for focus traversal.
        // Handle its shortcuts even if a button already has keyboard focus.
        if self.demo.is_some() && self.demo_paused && !self.menu_open && self.confirm.is_none() {
            self.key_axes = [0.0; 5];
            self.f_hold = None;
            self.force_btn_hold = None;
            if alone(Key::Escape) {
                self.resume_demo();
            } else if alone(Key::F9) {
                self.toggle_demo();
            } else if alone(Key::F11) {
                self.toggle_window_fullscreen();
            } else if alone(Key::C) {
                if let Some(from_ground) = self.observer_view() {
                    self.set_observer_view(!from_ground);
                }
            }
            return;
        }
        if self.confirm.is_none() && self.in_stream_settings() && self.stream.confirming() {
            self.key_axes = [0.0; 5];
            if alone(Key::Escape) {
                self.stream.cancel_confirmation();
            }
            return;
        }
        // El diálogo de despegue no tiene campos de texto. Un botón con
        // foco no debe impedir verificar el teclado ni cancelar con Esc.
        let typing = self.page.typing
            && !matches!(
                self.confirm.as_ref().map(|c| &c.action),
                Some(ConfirmAction::Takeoff { .. })
            );
        if typing {
            self.key_axes = [0.0; 5];
            return;
        }
        // A dismissal owns this turn. An action delivered alongside Escape
        // belongs to the old layer, even when it came before Escape.
        if alone(Key::Escape) {
            self.key_axes = [0.; 5];
            self.f_hold = None;
            self.force_btn_hold = None;
            if self.confirm.is_some() {
                self.confirm = None;
            } else if self.map_studio.open {
                self.map_studio.open = false;
            } else if self.menu_open {
                self.menu_open = false;
            } else if self.demo_paused {
                self.resume_demo();
            } else if self.immersive {
                self.set_immersive(false);
            } else if self.demo.is_some() {
                // En la demo Esc abre la Pausa: cerrar Cometa tiraría la partida.
                self.demo_paused = true;
            } else if self.maybe_flying() {
                self.request_exit();
            } else if !self.at_start() {
                // On the ground it goes back to the menu. It never closes
                // Cometa: from the settings, two presses would be enough.
                self.show_start();
            }
            return;
        }
        let cockpit_at_start = !self.menu_open && self.confirm.is_none() && !self.map_studio.open;
        if cockpit_at_start && self.crashed_in_free_flight() && alone(Key::Enter) {
            self.return_to_clearing();
            return;
        }
        if self.prepared_lesson() && alone(Key::Enter) {
            self.start_lesson();
            return;
        }
        // In this order, whatever the order they were pressed in.
        let actions = [
            Key::C,
            Key::T,
            Key::L,
            Key::R,
            Key::V,
            Key::P,
            Key::K,
            Key::H,
            Key::M,
            Key::Home,
            Key::F1,
            Key::F2,
            Key::F3,
            Key::F4,
            Key::F5,
            Key::F6,
            Key::F7,
            Key::Tab,
            Key::F8,
            Key::F9,
            Key::F10,
            Key::F11,
            Key::Space,
            Key::Num1,
            Key::Num2,
            Key::Num3,
        ];
        self.key_axes = if self.keys.modifiers.is_none() {
            format::keyboard_axes(&self.keys.down)
        } else {
            [0.; 5]
        };
        for key in actions.into_iter().filter(|key| alone(*key)) {
            match key {
                Key::C if cockpit_at_start && self.demo.is_some() => {
                    if let Some(from_ground) = self.observer_view() {
                        self.set_observer_view(!from_ground);
                    }
                }
                // Con el menú abierto, T y Tab no actúan: se navega o se escribe
                // ahí, y un despegue o un cambio de SPORT no deben salir de un
                // toque perdido. L y mantener F (aterrizar) siguen activas.
                Key::T if self.keys.focused && !self.menu_open && !self.map_studio.open => {
                    if self.confirm.is_none() {
                        self.takeoff();
                    }
                    if let Some(Confirm {
                        action:
                            ConfirmAction::Takeoff {
                                consent,
                                keyboard_verified,
                            },
                        ..
                    }) = &mut self.confirm
                    {
                        if consent.keyboard && !self.controls.held && self.key_axes == [0.0; 5] {
                            *keyboard_verified = true;
                        }
                    }
                }
                // Con un diálogo de confirmación abierto NINGUNA tecla de vuelo
                // actúa: antes L aterrizaba «detrás» del modal y el piloto
                // respondía a una pregunta sin ver lo que estaba pasando.
                Key::L if self.confirm.is_none() => self.land(),
                Key::R if self.confirm.is_none() => self.toggle_record(),
                Key::V
                    if self.confirm.is_none()
                        && !self.menu_open
                        && !self.map_studio.open
                        && self.pip.armed() =>
                {
                    self.swap_views();
                }
                Key::P if self.confirm.is_none() => self.take_photo(),
                Key::K if self.confirm.is_none() => self.request_keyframe(),
                Key::H if self.confirm.is_none() => self.edit_settings(|s| s.hud = !s.hud),
                Key::M if self.confirm.is_none() => self.toggle_menu(),
                Key::F10 if self.confirm.is_none() => self.show_tab(Tab::Autopilot),
                // Only from the cockpit: in a page or a field it moves the cursor.
                Key::Home if cockpit_at_start && !self.demo_paused => self.go_home(),
                // Capítulos: Espacio pausa y 1/2/3 eligen escena, sin menú ni Pausa.
                Key::Space if self.guiding() => self.stop_lesson(LessonEnd::Manual),
                Key::Space if self.confirm.is_none() && !self.menu_open && !self.demo_paused => {
                    if let Some(v) = self.demo.as_ref().and_then(|d| d.video.as_ref()) {
                        v.pause(!v.paused());
                    }
                }
                Key::Num1 | Key::Num2 | Key::Num3
                    if self.confirm.is_none() && !self.menu_open && !self.demo_paused =>
                {
                    let chapter = match key {
                        Key::Num1 => 0,
                        Key::Num2 => 1,
                        _ => 2,
                    };
                    if let Some(d) = &self.demo {
                        if let Some(v) = d.video.as_ref().filter(|_| d.builtin) {
                            v.seek(chapter * 10_000);
                        } else {
                            // Vídeo propio: 1/2/3 no apuntan a escenas concretas.
                            self.toast("Tu vídeo no tiene capítulos", Tone::Info);
                        }
                    }
                }
                Key::F4
                    if self.confirm.is_none()
                        && self.lesson_visible()
                        && !self.prepared_lesson() =>
                {
                    self.stop_lesson(LessonEnd::Stopped);
                    self.open_lesson_review();
                }
                Key::F1 | Key::F2 | Key::F3 | Key::F4 | Key::F5 | Key::F6 | Key::F7
                    if self.confirm.is_none() =>
                {
                    let idx = match key {
                        Key::F1 => 1,
                        Key::F2 => 2,
                        Key::F3 => 3,
                        Key::F4 => 4,
                        Key::F5 => 5,
                        Key::F6 => 6,
                        _ => 7,
                    };
                    self.show_tab(Tab::from_fkey(idx));
                    self.controller
                        .log
                        .info(&format!("[ui] menu_open tab=F{idx}"));
                    if self.menu_tab == Tab::Settings && self.demo.is_some() {
                        self.settings_page = menu::SettingsPage::Practice;
                    }
                }
                Key::Tab
                    if cockpit_at_start
                        && self.confirm.is_none()
                        && !self.menu_open
                        && !self.map_studio.open =>
                {
                    self.toggle_sport()
                }
                Key::F9 if self.confirm.is_none() => self.toggle_demo(),
                Key::F8 if self.confirm.is_none() => {
                    self.set_immersive(!self.immersive || self.page_open());
                }
                Key::F11 => self.toggle_window_fullscreen(),
                _ => {}
            }
        }
        if self.confirm.is_none() && fresh(Key::E, Modifiers::SHIFT) {
            self.show_settings(menu::SettingsPage::Stream);
            self.key_axes = [0.; 5];
        }
        // Shift+M abre/cierra el Estudio de Mapas a pantalla completa.
        if !typing && self.confirm.is_none() && fresh(Key::M, Modifiers::SHIFT) {
            self.map_studio.toggle();
        }
        // ATERRIZAR YA con F: mantener 1 s.
        if self.keys.down.contains(&Key::F)
            && self.confirm.is_none()
            && self.can_land()
            && self.keys.modifiers.is_none()
        {
            if !self.f_fired && alone(Key::F) {
                self.f_hold = Some(Instant::now());
            }
        } else {
            if self.f_hold.is_some() && !self.f_fired {
                self.toast("Mantén F un segundo para aterrizar ya", Tone::Warn);
            }
            self.f_hold = None;
            // Back or the on-screen button still held after firing: firing again each
            // frame would repeat ATERRIZAR YA (and its rumble) until released.
            if self.snapshot.back_hold <= 0.0 && !self.page.force {
                self.f_fired = false;
            }
        }
    }

    // ------------------------------------------------------------------
    // Vídeo
    // ------------------------------------------------------------------

    /// FAUNA: servicio de detección + almacén de avistamientos (experimental, apagado por defecto).
    fn init_detection(&mut self) {
        let svc = Arc::new(cometa_core::detect::DetectionService::with_frame_slot(
            self.frame_slot(),
            crate::models::engines(self),
        ));
        // Loading a disabled default here can block the user's first selection
        // behind an unrelated GPU compilation. The active worker loads on start.
        // Fotos FAUNA con la misma carpeta de vuelo (unidad extraíble si la hay).
        self.sightings = cometa_core::sightings::SightingStore::new(
            Some(&cometa_core::cred::flights_dir()),
            None,
        )
        .ok();
        self.detection = Some(svc);
        self.apply_vision();
    }

    /// Starts, stops or paces vision as the settings say.
    pub(crate) fn apply_vision(&self) {
        let Some(det) = &self.detection else { return };
        let s = &self.settings;
        det.set_rate(s.performance.vision_hz(s.detect_mode));
        det.apply(s.detect, s.detect_conf);
    }

    pub fn set_vision_models(&mut self, ids: &[String]) {
        let first = ids.first().cloned().unwrap_or_default();
        // El enum solo se sincroniza cuando el id coincide (JSON histórico).
        let kind = cometa_core::detect::FaunaModel::ALL
            .into_iter()
            .find(|k| k.full_label() == first);
        self.edit_settings(|s| {
            s.vision_models = ids.to_vec();
            s.fauna_model_id = first.clone();
            if let Some(k) = kind {
                s.fauna_model = k;
            }
        });
        self.reload_vision();
        // An explicit choice can warm up while the pilot finishes setup.
        // A running detector already loads from its own worker.
        if !self.settings.detect && !ids.is_empty() {
            if let Some(service) = &self.detection {
                service.preload();
            }
        }
    }

    pub fn reload_vision(&mut self) {
        let Some(det) = self.detection.clone() else {
            return;
        };
        det.apply(false, 0.0);
        det.drain_events();
        self.pending_sightings.clear();
        self.encounter_saved.clear();
        *lock(&self.hold_state) = None;
        // `engines(self)` consulta la app: con el servicio clonado (Arc) el
        // préstamo flexible ya no se pisa.
        let detectors = crate::models::engines(self);
        det.set_detectors(detectors);
        self.apply_vision();
    }

    pub(crate) fn voice_alert(&self) -> bool {
        matches!(
            self.alerts.recent(Instant::now()),
            Some(
                "Batería baja"
                    | "Fuera de la geocerca"
                    | "Aviso de terreno"
                    | "Sin respuesta del enlace"
                    | "Enlace degradado"
            )
        )
    }

    /// Pregunta del asistente: primero las consultas locales; el proveedor solo
    /// entra si no hay una herramienta de lectura. Una orden de vuelo no sale
    /// de aquí.
    pub(crate) fn submit_assistant(&mut self) {
        let text = self.chat.draft.trim().to_string();
        if text.is_empty() || self.chat.streaming() {
            return;
        }
        if cometa_core::voice::has_precise_decimal(&text)
            && self.settings.llm_provider.uses_network()
        {
            self.chat.draft.clear();
            self.chat.preview = None;
            let line = crate::i18n::t(
                "Esa pregunta lleva una cifra demasiado precisa para enviarla. Escríbela sin coordenadas.",
            );
            self.chat.last_error = Some(line.to_string());
            return;
        }
        let preview = self.chat.preview.take();
        let facts = self.voice_facts();
        let turn = cometa_core::voice::interpret(&text, &facts);
        let configured = crate::chat::ChatState::configured(
            self.settings.llm_provider,
            &self.settings.llm_api_key_env,
        );
        let has_model = !self.settings.llm_model.trim().is_empty();
        self.assistant.needs = matches!(turn, cometa_core::voice::Turn::NoMatch);
        if self.assistant.needs && configured && has_model {
            self.assistant.needs = false;
            let prompt = preview
                .map(|(system, _)| system)
                .unwrap_or_else(|| self.build_assistant_system_prompt());
            self.chat.send(
                prompt,
                self.settings.llm_provider,
                &self.settings.llm_model,
                &self.settings.llm_api_key_env,
            );
            return;
        }
        if matches!(turn, cometa_core::voice::Turn::NoMatch) && configured {
            self.chat.draft.clear();
            let line = crate::i18n::t("Elige un modelo para el asistente.");
            self.chat.push_exchange(text, line.to_string());
            return;
        }
        let spoken = crate::voice::reply_template(&turn);
        self.chat.draft.clear();
        self.chat.push_exchange(text, spoken.clone());
        // Nothing talks until the pilot has turned the voice on.
        if self.settings.voice_enabled {
            crate::voice::speak_template(&spoken);
        }
    }

    pub(crate) fn accept_transcript(&mut self, text: String) {
        if crate::voice::gates(self, true).is_some() {
            self.voice.reset();
            return;
        }
        let text = text.trim().to_string();
        if text.is_empty() {
            return;
        }
        self.chat.preview = None;
        self.chat.draft = text;
        self.submit_assistant();
    }

    fn voice_facts(&mut self) -> cometa_core::voice::Facts {
        let demo = self.demo.is_some();
        let enaire = if !self.settings.enaire_show {
            "off"
        } else {
            match crate::enaire::cabin_status(self).log_token() {
                "review" => "review",
                "published" => "published",
                "incomplete" => "incomplete",
                _ => "unchecked",
            }
        };
        let now = chrono::Utc::now().timestamp();
        let weather_state = self
            .weather
            .status(demo, self.settings.weather_enabled, now);
        let (weather, wind_ms) = match weather_state {
            cometa_core::weather::WeatherState::Off | cometa_core::weather::WeatherState::Demo => {
                ("off", None)
            }
            cometa_core::weather::WeatherState::Fresh
            | cometa_core::weather::WeatherState::Stale => {
                if let Some(data) = self.weather.data.as_ref() {
                    let assessed = cometa_core::weather::assess(data);
                    let code = if assessed.limit {
                        "limit"
                    } else if assessed.warning {
                        "advisory"
                    } else {
                        "calm"
                    };
                    let wind = assessed.mean_ms.round().clamp(0.0, 200.0) as u16;
                    (code, Some(wind))
                } else {
                    ("nodata", None)
                }
            }
            _ => ("nodata", None),
        };
        let (flight_saved, flight_day) = if demo {
            (false, None)
        } else {
            latest_flight_day()
        };
        let provider = if self.settings.llm_provider == cometa_core::settings::LlmProvider::None {
            "none"
        } else if self.settings.llm_provider.uses_network() {
            "network"
        } else {
            "local"
        };
        cometa_core::voice::Facts {
            demo,
            enaire: enaire.into(),
            weather: weather.into(),
            wind_ms,
            adsb_off: demo || !self.settings.traffic_enabled,
            adsb_count: if demo || !self.settings.traffic_enabled {
                None
            } else {
                Some(self.traffic.snapshot.contacts.len().min(999) as u16)
            },
            flight_saved,
            flight_day,
            gain_pct: (self.settings.gain * 100.0).round().clamp(0.0, 100.0) as u8,
            provider: provider.into(),
            voice_on: self.settings.voice_enabled,
            model_ready: self.voice.model_ready(),
        }
    }

    /// System prompt del ASISTENTE: prompt restrictivo + snapshot de sesión,
    /// último informe de vuelo y últimos avistamientos (valores, no órdenes).
    pub fn build_assistant_system_prompt(&self) -> String {
        if self.demo.is_some() {
            // Simulated numbers must not reach the provider as if they were a flight.
            return cometa_core::llm::build_system_prompt(&cometa_core::llm::SessionContext {
                telemetry: "Simulador: sesión simulada, sin dron ni telemetría real\n".into(),
                flight_report: None,
                sightings: Vec::new(),
            });
        }
        let s = &self.snapshot;
        // ELRS says nothing of its vertical speed, the ground or the motors.
        let elrs = self.is_elrs();
        let mut tele = String::new();
        if s.dry {
            tele.push_str(if elrs {
                "control sin activar\n"
            } else {
                "seguro puesto (sin control de vuelo)\n"
            });
        }
        tele.push_str(&format!("etapa: {:?}\n", s.stage));
        let mut has_position = false;
        if let Some(osd) = self.position_osd() {
            tele.push_str(&format!(
                "altitud {:.1} m ({}) · sats {} · vel H {:.1} m/s",
                osd.height_m,
                if elrs {
                    "GPS"
                } else {
                    osd.height_ref.label_es()
                },
                osd.sats,
                cometa_core::telemetry::horizontal_speed_ms(Some(osd)).unwrap_or(0.0),
            ));
            if !elrs {
                let up = cometa_core::telemetry::vertical_speed_ms(Some(osd)).unwrap_or(0.0);
                tele.push_str(&format!(" · V {up:.1} m/s"));
            }
            tele.push('\n');
            if osd.lat.abs() > 1e-6 {
                has_position = true;
                // 3 decimales ≈ 100 m: suficiente para que el asistente hable de
                // «dónde estás» sin entregar la posición exacta (5 decimales ≈ 1 m)
                // a un proveedor externo en cada pregunta.
                tele.push_str(&format!(
                    "posición aprox. {:.3}, {:.3} (redondeada: no se envía la exacta)\n",
                    osd.lat, osd.lon,
                ));
            }
            if !elrs {
                tele.push_str(&format!(
                    "en tierra: {} · motores: {}\n",
                    if osd.on_ground { "sí" } else { "no" },
                    if osd.motor_on {
                        "encendidos"
                    } else {
                        "apagados"
                    },
                ));
            }
        }
        if !has_position {
            if let Some(loc) = crate::minimap::app_location(self) {
                // Misma precisión (~100 m) aunque la fuente sea GPS, Windows o IP.
                tele.push_str(&format!(
                    "posición aprox. {:.3}, {:.3} (ubicación de la app, redondeada)\n",
                    loc.lat, loc.lon
                ));
            }
        }
        if let Some(soc) = s.battery_percent() {
            tele.push_str(&format!("batería {soc} %\n"));
        }
        if let Some(pack_line) = self.batteries.summary_for_assistant() {
            tele.push_str(&pack_line);
            tele.push('\n');
        }
        if let Some(health) = &s.link_health {
            tele.push_str(&format!(
                "enlace: {:.1} s de edad · colas perdidas {}\n",
                health.age_s.unwrap_or(0.0),
                health.queue_drops,
            ));
        }
        let remote = self.settings.llm_provider.uses_network();
        if remote && !self.chat.share_telemetry {
            tele.clear();
        } else if remote {
            tele = tele
                .lines()
                .filter(|line| !cometa_core::voice::has_precise_decimal(line))
                .collect::<Vec<_>>()
                .join("\n");
        }
        let archive = !remote || self.chat.share_archive;
        let flight_report = archive
            .then(Self::flight_report_latest_summary)
            .flatten()
            .map(|report| {
                report
                    .lines()
                    .filter(|line| !remote || !cometa_core::voice::has_precise_decimal(line))
                    .collect::<Vec<_>>()
                    .join("\n")
            });
        let sightings = self
            .sightings
            .as_ref()
            .filter(|_| archive)
            .map(|store| {
                store
                    .list()
                    .iter()
                    .rev()
                    .take(10)
                    .map(|s| {
                        format!(
                            "#{:03} · conf {:.2} · {}{}",
                            s.id,
                            s.conf,
                            s.ts,
                            s.lat
                                .zip(s.lon)
                                .map(|(a, b)| format!(" · GPS aprox. {a:.3},{b:.3}"))
                                .unwrap_or_default()
                        )
                    })
                    .collect()
            })
            .unwrap_or_default();
        let prompt = cometa_core::llm::build_system_prompt(&cometa_core::llm::SessionContext {
            telemetry: tele,
            flight_report,
            sightings,
        });
        if remote {
            prompt
                .lines()
                .filter(|line| !cometa_core::voice::has_precise_decimal(line))
                .collect::<Vec<_>>()
                .join("\n")
        } else {
            prompt
        }
    }

    /// Último informe de vuelo escrito por la sesión (informe-*.md); None si no hay.
    fn flight_report_latest_summary() -> Option<String> {
        let dir = cometa_core::cred::flights_dir();
        let mut reports: Vec<_> = std::fs::read_dir(&dir)
            .ok()?
            .filter_map(|e| e.ok())
            .filter(|e| {
                let n = e.file_name().to_string_lossy().into_owned();
                n.starts_with("informe-") && n.ends_with(".md")
            })
            .map(|e| e.path())
            .collect();
        reports.sort();
        let latest = reports.pop()?;
        std::fs::read_to_string(latest)
            .ok()
            .map(|t| t.lines().take(40).collect::<Vec<_>>().join("\n"))
    }

    fn poll_sighting_saves(&mut self) {
        use cometa_core::sightings::SightingResult;
        let Some(store) = &self.sightings else {
            return;
        };
        let mut failed = false;
        for result in store.drain_results() {
            match result {
                SightingResult::Saved(saved) if saved.source == "manual" => {
                    let detail = if saved.lat.is_some() && saved.lon.is_some() {
                        "Con foto y posición"
                    } else {
                        "Con foto, sin posición"
                    };
                    let saved = format!("Avistamiento {} guardado · {detail}", saved.id);
                    self.toast(saved, Tone::Info);
                }
                SightingResult::Saved(saved) => {
                    if let Some(encounter) = self.pending_sightings.remove(&saved.id) {
                        self.encounter_saved.insert(encounter, saved.id);
                        self.controller.log.info(&format!(
                            "[fauna] sighting_saved id={:03} conf={:.2} gps={}",
                            saved.id,
                            saved.conf,
                            saved.lat.is_some()
                        ));
                    }
                }
                SightingResult::Error(error) => {
                    if let Some(id) = error.id {
                        self.pending_sightings.remove(&id);
                    }
                    // A storage error can contain a private path.
                    failed = true;
                }
            }
        }
        if failed {
            self.toast("No se pudo guardar el avistamiento", Tone::Warn);
        }
    }

    fn tick_detection(&mut self) {
        // The disk queue still completes after the camera or Vision is closed.
        self.poll_sighting_saves();
        if let Some(det) = &self.detection {
            self.process_sightings(det.drain_events());
        }
    }

    fn process_sightings(&mut self, events: Vec<cometa_core::encounters::EncounterEvent>) {
        if events.is_empty() || !self.settings.detect {
            return;
        }
        let Some(frame) = self.camera_frame() else {
            return;
        };
        let size = (frame.width, frame.height);
        let mut new_count = 0usize;
        for event in events {
            if size != (event.w, event.h)
                || !cometa_core::detect::fresh_capture(event.captured_at, Instant::now())
            {
                continue;
            }
            let previous = if event.kind == "new" {
                new_count += 1;
                None
            } else {
                let Some(&sid) = self.encounter_saved.get(&event.encounter_id) else {
                    continue;
                };
                Some(sid)
            };
            let Some(store) = &self.sightings else {
                continue;
            };
            let sid = store.save_event(
                previous,
                &event,
                self.settings.detect_conf,
                &crate::models::active(self).join("+"),
            );
            if previous.is_none() {
                self.pending_sightings.insert(sid, event.encounter_id);
            }
        }
        if new_count > 0 {
            self.alerts.fauna(Instant::now(), &self.settings);
            let mut msg = match new_count {
                1 => "Avistamiento nuevo".to_owned(),
                n => format!("{n} avistamientos nuevos"),
            };
            if self.sightings.is_none() {
                msg.push_str(" · No se guarda: falta la carpeta de avistamientos");
            }
            self.toast(msg, Tone::Warn);
            if self.settings.detect_vibration {
                self.controller
                    .gamepad
                    .rumble_pattern(&[(0.6, 120), (0.0, 80), (0.6, 120)]);
            }
        }
    }

    fn detection_fits(
        sample: &cometa_core::detect::DetectionResult,
        size: (u32, u32),
        now: Instant,
    ) -> bool {
        sample.w > 0
            && sample.h > 0
            && size == (sample.w, sample.h)
            && cometa_core::detect::fresh_capture(sample.sampled_at, now)
    }

    /// One atomic sample per overlay. Rendering the same result a second time
    /// must never extend its lifetime or pair old boxes with a new classification.
    pub(crate) fn current_detection(&self) -> Option<cometa_core::detect::DetectionResult> {
        if !self.settings.detect || !self.video_live || !self.recent_frame() {
            return None;
        }
        let det = self.detection.as_ref()?;
        if !det.unavailable_reason().is_empty() {
            return None;
        }
        let size = self
            .last_rgb
            .as_ref()
            .map(|f| (f.width, f.height))
            .or(self.video_src)?;
        det.latest_result()
            .filter(|sample| Self::detection_fits(sample, size, Instant::now()))
    }

    /// Boxes to draw now, and the size of their picture.
    fn held_detections(&self) -> Option<HeldBoxes> {
        let looks = self
            .settings
            .performance
            .vision_hz(self.settings.detect_mode);
        Self::hold(
            &mut lock(&self.hold_state),
            self.current_detection()?,
            looks,
            Instant::now(),
        )
    }

    /// The last boxes stay for two looks, and the time the second one takes to answer: they
    /// do not flicker when the model misses a frame.
    fn hold(
        held: &mut Option<HoldState>,
        fresh: cometa_core::detect::DetectionResult,
        looks: f64,
        now: Instant,
    ) -> Option<HeldBoxes> {
        let size = (fresh.w, fresh.h);
        if !fresh.boxes.is_empty() {
            *held = Some((fresh.boxes, fresh.confirmed, fresh.sampled_at, size));
        }
        let stay = Duration::from_secs_f64(2. / looks + 0.3);
        let (boxes, confirmed, ..) = held
            .as_ref()
            .filter(|(_, _, at, of)| *of == size && now.duration_since(*at) <= stay)?;
        Some((boxes.clone(), confirmed.clone(), size.0, size.1))
    }

    fn video_worker(&self) -> Option<Arc<VideoWorker>> {
        if let Some(d) = &self.demo {
            Some(d.worker.clone())
        } else if let Some(w) = &self.capture_worker {
            // El visor y la detección consumen el mismo frame_slot que el HUD.
            Some(w.clone())
        } else {
            self.controller.shared().map(|sh| sh.worker.clone())
        }
    }

    fn worker_for(&self, source: pip::Source) -> Option<Arc<VideoWorker>> {
        match source {
            pip::Source::Neo => self.controller.shared().map(|sh| sh.worker.clone()),
            pip::Source::Capture => self.capture_worker.clone(),
        }
    }

    fn file_worker(&self) -> Option<Arc<VideoWorker>> {
        match self.pip.file() {
            Some(source) => self.worker_for(source),
            None => self.video_worker(),
        }
    }

    fn dual_live(&self) -> bool {
        pip::eligible(
            self.demo.is_none()
                && self.controller.shared().is_some()
                && format::in_link(self.snapshot.stage)
                && !self.needs_hdmi(),
            self.capture.is_some() && self.capture_worker.is_some(),
            self.demo.is_some(),
            self.maybe_flying(),
        )
    }

    /// HDMI pixels are the open file only when PiP says so, or when HDMI is
    /// the only picture. A Neo file stays Neo even if the capture card is open.
    pub(crate) fn recorded_external(&self) -> bool {
        match self.pip.file() {
            Some(pip::Source::Neo) => false,
            Some(pip::Source::Capture) => true,
            None => self.capture_worker.is_some(),
        }
    }

    pub(crate) fn recorded_label(&self) -> &'static str {
        if self.recorded_external() {
            "HDMI"
        } else if self.snapshot.method == "test" {
            "TEST"
        } else {
            "LIVE"
        }
    }

    fn records_neo_packets(&self) -> bool {
        match self.pip.file() {
            Some(pip::Source::Neo) => true,
            Some(pip::Source::Capture) => false,
            None => self.capture.is_none(),
        }
    }

    fn sync_pip(&mut self) {
        let file = match self.recorder.bound_source() {
            Some("HDMI") => pip::Source::Capture,
            _ => pip::Source::Neo,
        };
        match self.pip.sync(self.dual_live(), file) {
            pip::Change::Started => self.controller.log.info(&format!(
                "[pip] dual_start file={} archive={} secondary_max={}x{}",
                file.code(),
                file.archive(),
                cometa_core::video::PIP_MAX_W,
                cometa_core::video::PIP_MAX_H
            )),
            pip::Change::Stopped => self.controller.log.info("[pip] dual_stop"),
            pip::Change::None => {}
        }
        let axes = self.key_axes;
        let vision_on = self.settings.detect;
        self.key_axes = self.pip.tick_vision(vision_on, Instant::now(), axes);
    }

    fn swap_views(&mut self) {
        let before = self.pip.file();
        if !self.pip.swap() {
            return;
        }
        self.controller.log.info(&format!(
            "[pip] swap view={} file={}",
            self.pip.view().map(pip::Source::code).unwrap_or("none"),
            before.map(pip::Source::code).unwrap_or("none")
        ));
        self.toast(
            "La grabación sigue con la cámara del principio",
            Tone::Quiet,
        );
    }

    fn pipeline_counters(&self) -> (u64, u64) {
        let worker = self.file_worker();
        let queued = worker.as_ref().map(|w| w.queued() as u64).unwrap_or(0);
        let drops = worker
            .as_ref()
            .map(|w| w.queue_drops.load(Ordering::Relaxed))
            .unwrap_or(0);
        (queued, drops)
    }

    pub(crate) fn fill_video(&self) -> bool {
        self.settings.video_fill || self.demo.as_ref().is_some_and(|demo| demo.fpv.is_some())
    }

    const FRAME_MAX_AGE: Duration = Duration::from_millis(1500);

    fn recent_frame(&self) -> bool {
        self.last_frame_at.is_some_and(|at| {
            Instant::now()
                .checked_duration_since(at)
                .is_some_and(|age| age < Self::FRAME_MAX_AGE)
                && self.file_capture_current(at)
        })
    }

    fn file_capture_current(&self, at: Instant) -> bool {
        if self.pip.file() == Some(pip::Source::Neo) {
            return true;
        }
        self.capture
            .as_ref()
            .is_none_or(|src| src.phase() == cometa_core::drivers::capture::CapturePhase::Live)
            && self
                .capture_worker
                .as_ref()
                .is_none_or(|w| w.capture_frame_current(at))
    }

    /// Una textura congelada puede seguir visible. No debe convertirse en una
    /// foto nueva, tampoco si el botón se pulsa entre dos ticks del visor.
    pub(crate) fn camera_frame(&self) -> Option<&Arc<RgbFrame>> {
        if self.demo.is_some() || !self.video_live || !self.recent_frame() {
            return None;
        }
        if !self.recorded_external() {
            let worker = &self.controller.shared.as_ref()?.worker;
            if self.snapshot.video_recovering || worker.stats.recovering.load(Ordering::Acquire) {
                return None;
            }
        }
        self.last_rgb.as_ref()
    }

    fn reset_detached_video(&mut self) {
        // Desconectar la telemetría no interrumpe una capturadora independiente.
        if self.last_frame_at.is_some() && self.video_worker().is_none() {
            self.reset_video();
        }
    }

    fn refresh_video_status(&mut self) {
        self.reset_detached_video(); // También cubre los reintentos automáticos.
        self.video_live = self.recent_frame()
            || (self.shown.is_some()
                && (self.demo_paused
                    || self
                        .demo
                        .as_ref()
                        .and_then(|d| d.video.as_ref())
                        .is_some_and(|v| v.paused())));
        if !self.video_live || (self.demo.is_none() && self.camera_frame().is_none()) {
            let was_active = lock(&self.detect_frame).take().is_some();
            if was_active {
                self.reset_detection_tracking();
            }
            self.last_rgb = None;
            self.thermal = p1::Reader::default();
            self.visual.clear();
            self.frame_position = None;
            self.frame_height = None;
            // The frozen texture can remain visible during recovery, but
            // its old frame rate must not carry over to the next sample.
            self.fps = 0.0;
            self.fps_counter = 0;
            self.fps_t0 = Instant::now();
            if self.capture.is_some() {
                self.shown = None;
                self.video_src = None;
            }
        }
    }

    /// Al cambiar de fuente, descarta también las inferencias en curso.
    fn reset_video(&mut self) {
        self.visual.clear();
        self.stop_pair();
        self.shown = None;
        self.video_src = None;
        self.last_frame_at = None;
        self.video_live = false;
        self.last_rgb = None;
        self.thermal = p1::Reader::default();
        self.frame_position = None;
        self.frame_height = None;
        self.fps_t0 = Instant::now();
        self.fps = 0.0;
        self.fps_counter = 0;
        *lock(&self.detect_frame) = None;
        self.reset_detection_tracking();
    }

    pub(crate) fn reset_detection_tracking(&mut self) {
        *lock(&self.hold_state) = None;
        self.pending_sightings.clear();
        self.encounter_saved.clear();
        if let Some(det) = &self.detection {
            det.apply(false, 0.0);
            det.drain_events();
        }
        self.apply_vision();
    }

    /// F9 and the offline practice screens must agree, even while the
    /// controller is still releasing a link or has lost its last snapshot.
    fn can_start_demo(&self) -> bool {
        !self.maybe_flying()
            && self.capture.is_none()
            && !self.capture_devices.open_after_scan
            && !self.banco.active()
            && self.controller.idle_for_demo()
            && !self.controller.closing()
            && self.auto_connect.is_none()
            && self.interrupted_flights.is_empty()
            && matches!(
                self.snapshot.stage,
                Stage::Idle | Stage::Error | Stage::Disconnected
            )
            && (matches!(self.banner_stage.as_str(), "idle" | "error")
                || (self.banner_stage == "disconnected" && self.ground_disconnect))
    }

    pub fn toggle_demo(&mut self) {
        if self.confirm.is_some() {
            return;
        }
        // A dedicated simulator launch cannot transition into a live session.
        if self.direct_demo() {
            self.request_exit();
            return;
        }
        if self.demo.is_some() {
            self.set_immersive(false);
            if let Some(mut demo) = self.demo.take() {
                if let Some((site, workshop, interior)) = demo.challenge.previous_field {
                    self.demo_site = site;
                    self.demo_workshop = workshop;
                    self.demo_interior = interior;
                }
                demo.challenge.reset();
                self.demo_marks = std::mem::take(&mut demo.challenge);
            }
            self.stream = Default::default();
            self.demo_paused = false;
            self.sticks_hold = false;
            self.pad_hold_frame = false;
            if self.settings_page == menu::SettingsPage::Practice {
                self.settings_page = menu::SettingsPage::Flight;
            }
            self.controller
                .log
                .demo
                .store(false, std::sync::atomic::Ordering::Relaxed);
            self.set_dry(true);
            self.snapshot = Snapshot {
                dry: true,
                ..Default::default()
            };
            self.controller.set_banner("idle", "");
            self.demo_close_s = None;
            // La demo trabaja sobre una copia: lo que se cambió dentro no queda
            // en el archivo. El idioma vive aparte y sí se conserva.
            if let Some(real) = self.real_settings.take() {
                self.chat.reset_sharing();
                self.settings = real;
                self.controller.apply_settings(&self.settings);
            }
            // Flight without GPS armed in the demo is not armed for the real drone.
            if self.settings.allow_no_gps_flight {
                self.settings.allow_no_gps_flight = false;
                self.controller.apply_settings(&self.settings);
            }
        } else {
            if !self.can_start_demo() {
                self.toast(
                    if !self.interrupted_flights.is_empty() {
                        FLIGHT_UNRESOLVED
                    } else {
                        "Desconecta el dron y la capturadora antes de abrir el simulador"
                    },
                    Tone::Warn,
                );
                return;
            }
            let mut demo = DemoState::new(self.page_wanted(), &self.settings, self.demo_site);
            demo.challenge = std::mem::take(&mut self.demo_marks);
            demo.sim.set_wind(self.demo_wind[0]);
            demo.sim.meteor_wind = self.demo_wind[1];
            self.renderer.cut();
            self.real_settings = Some(self.settings.clone());
            self.dry = false;
            self.snapshot = demo.snapshot.clone();
            self.demo = Some(demo);
            self.demo_paused = false;
            // Suppress controls already down at the transition. A fresh key
            // arriving before the first picture is still the pilot's gesture.
            self.sticks_hold = self.key_axes != [0.; 5]
                || format::keyboard_axes(&self.keys.down) != [0.; 5]
                || self.pad_reading.is_some_and(|p| {
                    p.buttons & XINPUT_BACK != 0
                        || (self.settings.input_source == InputSource::Gamepad
                            && [p.lx, p.ly, p.rx, p.ry, p.gimbal_axis(), p.gimbal_wheel()]
                                .iter()
                                .any(|v| v.abs() >= 0.06))
                });
            self.pad_hold_frame = false;
            self.controller
                .log
                .demo
                .store(true, std::sync::atomic::Ordering::Relaxed);
            self.controller
                .log
                .info("[demo] session simulated=true drone=off wifi=off ble=off");
            self.controller.set_banner("demo", "Simulador · Sin dron");
        }
        // A rejected F9 must leave the current flight's trail and marks intact.
        self.trace = Default::default();
        (self.banner_stage, self.banner_text) = self.controller.banner();
        self.show_cockpit();
        self.reset_video();
        self.set_demo_profile(self.sim_craft);
    }

    fn resume_demo(&mut self) {
        let Some(d) = &mut self.demo else { return };
        // Esc and B must not throw away results that cannot be reopened.
        if d.challenge.finished() {
            return;
        }
        d.pending = Duration::ZERO;
        d.sim_at = Instant::now();
        self.demo_paused = false;
        self.sticks_hold = true;
    }

    fn change_site(&mut self, site: Landscape) {
        self.demo_site = site;
        self.change_workshop(false);
    }

    fn change_workshop(&mut self, workshop: bool) {
        self.select_room(workshop, Default::default());
    }

    fn select_room(&mut self, workshop: bool, interior: cometa_core::interiors::Interior) {
        self.demo_workshop = workshop;
        self.demo_interior = interior;
        if self.demo.as_ref().is_some_and(|d| {
            d.sim.workshop() != workshop
                || d.sim.interior() != interior
                || d.sim.world().landscape() != self.demo_site
        }) {
            let paused = self.demo_paused;
            self.restart_demo(self.sim_craft == cometa_core::demo_sim::SimProfile::MeteorElrs);
            self.demo_paused = paused;
        }
    }

    /// Restart on the same mark, either grounded or at a local hover.
    pub fn restart_demo(&mut self, landed: bool) {
        if self.demo.is_none() {
            return;
        }
        self.trace = Default::default();
        self.toasts.retain(|toast| !toast.flight);
        let cfg = DemoState::sim_config(&self.settings);
        let need_fpv = {
            let Some(demo) = &mut self.demo else { return };
            demo.lesson = Default::default();
            demo.challenge.reset();
            let mut snap = cometa_core::demo::demo_snapshot();
            snap.dry = false;
            self.dry = false;
            snap.recording = false;
            let changed = demo.sim.world().landscape() != self.demo_site
                || demo.sim.interior() != self.demo_interior
                || demo.sim.workshop() != self.demo_workshop;
            let replace_cpu = changed && matches!(demo.fpv, Some(DemoFeed::Cpu(_)));
            if changed {
                self.last_rgb = None;
                // A software camera owns a reference to its field. Stop it
                // before changing pose and clear any frame it just finished.
                if replace_cpu {
                    demo.fpv = None;
                }
                *lock(&demo.worker.frame_slot) = None;
                demo.sim.set_landscape(self.demo_site);
            }
            if self.demo_workshop {
                demo.sim.reset_indoor(landed, self.demo_interior);
            } else {
                demo.sim
                    .reset_free_flight_with_pack(landed, false, demo.meteor_charge);
            }
            // Only assisted courses override the free-flight weather. The
            // Meteor keeps its independent wind and stick curve on reset.
            if demo.sim.profile() != cometa_core::demo_sim::SimProfile::MeteorElrs {
                demo.sim.set_wind(self.demo_wind[0]);
            }
            demo.sim.write(&mut snap, &cfg);
            demo.snapshot = snap.clone();
            demo.cut();
            if replace_cpu {
                // Stay in the planner or pause menu while replacing the camera.
                demo.fpv = Some(demo.camera(false));
            }
            self.snapshot = snap;
            demo.video.is_some() || demo.fpv.is_none()
        };
        // Once the new flight is in place: what the page drew before belongs to the old one.
        self.renderer.cut();
        if need_fpv {
            self.set_demo_fpv();
        }
        self.demo_paused = false;
        self.sticks_hold = true;
        self.controller
            .log
            .info(&format!("[demo] restart landed={landed}"));
    }

    /// Down, with nothing else on screen that says how to go on.
    fn crashed_in_free_flight(&self) -> bool {
        !self.demo_paused
            && self.demo.as_ref().is_some_and(|d| {
                d.sim.crashed() && !d.challenge.active() && !d.challenge.finished()
            })
    }

    /// Recover at the local launch mark without recharging the battery.
    pub fn return_to_clearing(&mut self) {
        self.stop_lesson(LessonEnd::Stopped);
        let cfg = DemoState::sim_config(&self.settings);
        let Some(demo) = &mut self.demo else { return };
        demo.challenge.reset();
        if demo.sim.profile() != cometa_core::demo_sim::SimProfile::MeteorElrs {
            demo.sim.set_wind(self.demo_wind[0]);
        }
        demo.sim.return_to_clearing();
        self.renderer.cut();
        demo.sim.write(&mut demo.snapshot, &cfg);
        demo.cut();
        self.snapshot = demo.snapshot.clone();
        self.demo_paused = false;
        self.sticks_hold = true;
        self.toast(
            if self.demo_workshop {
                t("De vuelta a la H")
            } else {
                t("De vuelta al claro")
            },
            Tone::Info,
        );
    }

    /// The aircraft of the simulator, flying it or not. Never touches a real flight.
    pub fn set_demo_profile(&mut self, profile: cometa_core::demo_sim::SimProfile) {
        self.sim_craft = profile;
        self.stop_lesson(LessonEnd::Stopped);
        let Some(demo) = &mut self.demo else { return };
        if demo.sim.profile() == profile && self.demo_workshop == demo.sim.workshop() {
            return;
        }
        demo.sim.set_profile(profile);
        let paused = self.demo_paused;
        self.restart_demo(profile == cometa_core::demo_sim::SimProfile::MeteorElrs);
        self.demo_paused = paused;
    }

    /// Cambia la inclinación fija de la cámara whoop (solo en sesión demo).
    pub fn set_demo_whoop_tilt(&mut self, deg: f64) {
        let Some(demo) = &mut self.demo else { return };
        demo.sim.set_whoop_cam_tilt(deg);
        *lock(&demo.pose) = demo.sim.pose();
    }

    /// Cambia el FOV horizontal de la cámara whoop (solo en sesión demo).
    pub fn set_demo_whoop_fov(&mut self, deg: f64) {
        let Some(demo) = &mut self.demo else { return };
        demo.sim.set_whoop_fov(deg);
        *lock(&demo.pose) = demo.sim.pose();
    }

    /// Handle to the latest displayed frame (live, HDMI/capture card, or the demo
    /// when its GPU readback is on). Any thread may lock it and clone the `Arc`:
    /// no pixels are copied. Cleared when the source stops.
    pub fn frame_slot(&self) -> cometa_core::detect::FrameSlot {
        self.detect_frame.clone()
    }

    fn publish_rgb(&mut self, frame: impl Into<Arc<RgbFrame>>, now: Instant) {
        let frame = frame.into();
        if self
            .last_rgb
            .as_ref()
            .is_some_and(|prev| (prev.width, prev.height) != (frame.width, frame.height))
        {
            *lock(&self.detect_frame) = None;
            self.reset_detection_tracking();
            self.thermal = p1::Reader::default();
        }
        self.stream.submit(&frame);
        self.last_rgb = Some(frame);
        let reading = crate::record::frame_reading(self, now);
        self.observe_receiver(now);
        self.observe_motion(now, reading);
        self.frame_position = reading.and_then(|r| r.sample.gps).map(|[a, b]| (a, b));
        self.frame_height = reading.and_then(|r| r.sample.altitude);
        crate::record::capture(self, now, reading);
        *lock(&self.detect_frame) = self.last_rgb.clone().map(|frame| {
            let metadata = cometa_core::encounters::FrameMetadata {
                pos: self.frame_position,
                height_m: self.frame_height,
                captured_at: now,
                received_at: std::time::SystemTime::now() - now.elapsed(),
            };
            (frame, metadata)
        });
    }

    fn resume_network_video(&mut self) {
        // El decodificador de red pudo dejar una imagen en espera mientras se
        // veía HDMI. Solo una nueva imagen puede reanudar el visor de red.
        if let Some(shared) = &self.controller.shared {
            shared.worker.resume_viewer();
        }
        self.reset_video();
    }

    /// Abre o cierra la capturadora HDMI-USB del VRX externo.
    pub fn toggle_capture(&mut self, device: String, on: bool) {
        if self.demo.is_some() {
            self.toast("Sal del simulador para conectar", Tone::Warn);
            return;
        }
        if !on {
            if let Some(mut c) = self.capture.take() {
                c.stop();
            }
            if let Some(w) = self.capture_worker.take() {
                w.stop();
            }
            self.resume_network_video();
            self.toast("Capturadora cerrada", Tone::Quiet);
            return;
        }
        if device.trim().is_empty() {
            self.toast("Elige antes una capturadora", Tone::Warn);
            return;
        }
        if let Some(mut c) = self.capture.take() {
            c.stop();
        }
        if let Some(w) = self.capture_worker.take() {
            w.stop();
        }
        let worker = Arc::new(VideoWorker::new(
            |stats| Box::new(cometa_core::video::NullDecoder { stats }),
            4,
        ));
        worker.start();
        match cometa_core::drivers::capture::CaptureSource::start(device.clone(), worker.clone()) {
            Ok(src) => {
                self.capture = Some(src);
                self.capture_worker = Some(worker);
                self.reset_video();
                self.toast("Abriendo la capturadora", Tone::Info);
            }
            Err(e) => {
                worker.stop();
                self.resume_network_video();
                self.toast(
                    format!("No se pudo abrir la capturadora · {e}"),
                    Tone::Danger,
                );
            }
        }
    }

    /// Cambia el vídeo de la demo sin reiniciar la app.
    pub fn set_demo_video(&mut self, path: String) {
        self.stop_lesson(LessonEnd::Stopped);
        let Some(demo) = &mut self.demo else { return };
        demo.leave_challenge(self.demo_wind);
        demo.sim.end_hover();
        demo.cut();
        demo.fpv = None;
        if let Some(mut v) = demo.video.take() {
            v.stop();
        }
        demo.builtin = path.is_empty();
        let src = if demo.builtin {
            crate::field::file().unwrap_or_default()
        } else {
            path
        };
        *lock(&demo.worker.frame_slot) = None;
        demo.video = Some(cometa_core::demo_video::DemoVideo::start(
            src,
            demo.worker.clone(),
        ));
        self.show_cockpit();
        self.reset_video();
    }

    /// Back to the simulator's own camera.
    pub fn set_demo_fpv(&mut self) {
        let page = self.page_wanted();
        let Some(demo) = &mut self.demo else { return };
        if demo.fpv.is_some() {
            return;
        }
        if let Some(mut v) = demo.video.take() {
            v.stop();
        }
        demo.cut();
        self.sticks_hold = true;
        *lock(&demo.worker.frame_slot) = None;
        demo.builtin = true;
        demo.fpv = Some(demo.camera(page));
        self.show_cockpit();
        self.reset_video();
    }

    /// The contract looks at a scene long after it was set: what a clock or a
    /// thread that has just started would change gets its settled value.
    #[cfg(test)]
    pub(crate) fn settle(&mut self) {
        if let Some(at) = &mut self.last_frame_at {
            *at = Instant::now();
        }
        let start = Instant::now();
        while self.tracker.pilot.status().is_empty() && start.elapsed().as_secs() < 5 {
            std::thread::sleep(Duration::from_millis(1));
        }
        // Every new app writes the class names, which all of them share: the ones of the
        // models of this app, as when it was the last one made, just before looking.
        if self.settings.detect {
            crate::models::engines(self);
        }
    }

    fn note_frame(&mut self, w: u32, h: u32, now: Instant) {
        if self.video_src.is_none() || self.demo.is_some() || self.capture.is_some() {
            self.video_src = Some((w, h));
        }
        self.last_frame_at = Some(now);
        self.video_live = true;
        self.fps_counter += 1;
        if self.fps_t0.elapsed() >= Duration::from_millis(500) {
            self.fps = self.fps_counter as f32 / self.fps_t0.elapsed().as_secs_f32();
            self.fps_counter = 0;
            self.fps_t0 = Instant::now();
        }
    }

    fn finish_bench(&mut self, report: demo_bench::BenchReport) {
        let json = report.to_json();
        println!("{json}");
        let out = cometa_core::cred::config_dir().join("demo-bench.json");
        let _ = std::fs::write(out, format!("{json}\n"));
        self.leaving = true;
    }

    fn pull_frame(&mut self, worker: &Arc<VideoWorker>) -> Option<(RgbFrame, Instant)> {
        if self
            .recorder
            .network_worker()
            .is_some_and(|active| Arc::ptr_eq(active, worker))
        {
            self.recorder.take_frame(worker, Self::FRAME_MAX_AGE)
        } else {
            worker.take_recent_frame(Self::FRAME_MAX_AGE)
        }
    }

    /// Pixels worth decoding: what the page shows, and never fewer than a photo
    /// or the vision model need.
    fn view_size(&self) -> (u32, u32) {
        let (w, h) = self
            .page
            .out
            .as_ref()
            .map_or((0, 0), |page| page.looking(MAIN));
        (w.max(960), h.max(540))
    }

    /// Hands a picture over to the page. No pixels are copied.
    fn show(&mut self, channel: usize, frame: &Arc<RgbFrame>) {
        if channel == MAIN {
            self.shown = Some((frame.width, frame.height));
        }
        if let Some(page) = &self.page.out {
            page.picture(channel, frame.clone());
        }
    }

    /// Two workers: the open file stays full size; the other picture is ≤426×240.
    fn take_dual_frames(&mut self) {
        let Some(view) = self.pip.view() else {
            return;
        };
        let Some(inset) = self.pip.inset() else {
            return;
        };
        let Some(file) = self.pip.file() else {
            return;
        };
        let Some(view_w) = self.worker_for(view) else {
            return;
        };
        let Some(inset_w) = self.worker_for(inset) else {
            return;
        };
        let Some(file_w) = self.worker_for(file) else {
            return;
        };
        if let Some((sw, sh)) = self.video_src {
            let (w, h) = self.view_size();
            let target = format::video_target_size(sw, sh, w, h, self.fill_video());
            *lock(&view_w.size_provider) = if self.layout.dual || self.recorder.active() {
                None
            } else {
                target.map(|(w, h)| (w, h, self.settings.fast_render))
            };
        }
        if !Arc::ptr_eq(&inset_w, &view_w) {
            *lock(&inset_w.size_provider) = if Arc::ptr_eq(&inset_w, &file_w) {
                None
            } else {
                Some((
                    cometa_core::video::PIP_MAX_W,
                    cometa_core::video::PIP_MAX_H,
                    self.settings.fast_render,
                ))
            };
        }
        let show_inset = self.pip.inset_visible();
        if Arc::ptr_eq(&view_w, &file_w) {
            let Some((frame, now)) = self.pull_frame(&file_w) else {
                return;
            };
            if self.recorded_external() && !file_w.capture_frame_current(now) {
                return;
            }
            let frame = Arc::new(frame);
            self.show(MAIN, &frame);
            self.note_frame(frame.width, frame.height, now);
            self.publish_rgb(frame, now);
        } else if let Some((frame, _)) = self.pull_frame(&view_w) {
            self.show(MAIN, &Arc::new(frame));
        }
        if !Arc::ptr_eq(&view_w, &file_w) {
            if let Some((frame, now)) = self.pull_frame(&file_w) {
                if !self.recorded_external() || file_w.capture_frame_current(now) {
                    self.note_frame(frame.width, frame.height, now);
                    let frame = Arc::new(frame);
                    if show_inset {
                        // Scale from a borrow: a full copy of the frame (6 MB at 1080p) per tick.
                        let small = cometa_core::video::fit_rgb_ref(
                            &frame,
                            cometa_core::video::PIP_MAX_W,
                            cometa_core::video::PIP_MAX_H,
                        );
                        let small = small.map_or_else(|| frame.clone(), Arc::new);
                        self.show(INSET, &small);
                    }
                    self.publish_rgb(frame, now);
                }
            }
        } else if show_inset {
            if let Some((frame, _)) = self.pull_frame(&inset_w) {
                let small = cometa_core::video::fit_rgb(
                    frame,
                    cometa_core::video::PIP_MAX_W,
                    cometa_core::video::PIP_MAX_H,
                );
                self.show(INSET, &Arc::new(small));
            }
        }
    }

    fn take_frame(&mut self) {
        self.tend_camera();
        if self.page_draws() {
            return;
        }
        if self.pip.armed() {
            self.take_dual_frames();
            return;
        }
        let Some(worker) = self.video_worker() else {
            return;
        };
        if let Some((sw, sh)) = self.video_src {
            let (w, h) = self.view_size();
            let target = format::video_target_size(sw, sh, w, h, self.fill_video());
            *lock(&worker.size_provider) = if self.layout.dual || self.recorder.active() {
                None
            } else {
                target.map(|(w, h)| (w, h, self.settings.fast_render))
            };
        }
        // Preserve reception time across decoding and UI stalls. A delayed
        // read must not turn a stale image into a new sighting or REC pair.
        let Some((frame, now)) = self.recorder.take_frame(&worker, Self::FRAME_MAX_AGE) else {
            return;
        };
        self.note_frame(frame.width, frame.height, now);
        let frame = Arc::new(frame);
        self.show(MAIN, &frame);
        // The driver can disconnect between two frames.
        if self.capture_worker.is_some() && !worker.capture_frame_current(now) {
            return;
        }
        self.publish_rgb(frame, now);
        let bench_done = self.bench.as_mut().and_then(|b| {
            b.frame(Instant::now()).then(|| {
                let (w, h) = self.video_src.unwrap_or(FPV_SIZE);
                let renderer = if world::renders_in_page() {
                    "cpu-fallback"
                } else {
                    "cpu"
                };
                b.report("none".into(), renderer.into(), [w, h])
            })
        });
        if let Some(report) = bench_done {
            self.finish_bench(report);
        }
    }
}

/// Commit de la build: la CI de GitHub define `GITHUB_SHA`; en local no existe.
pub const BUILD_COMMIT: Option<&str> = option_env!("GITHUB_SHA");

/// Versión, ejecutable, DLL y modelos presentes: lo que hace falta saber cuando
/// algo «no va» en la Legion. Solo lee nombres de fichero (barato por frame).
pub fn env_lines() -> Vec<String> {
    let commit = BUILD_COMMIT.map_or(crate::i18n::t("compilado en local").to_string(), |c| {
        format!("commit {}", &c[..c.len().min(7)])
    });
    let exe = std::env::current_exe().ok();
    let names: Vec<String> = exe
        .as_deref()
        .and_then(std::path::Path::parent)
        .and_then(|d| std::fs::read_dir(d).ok())
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().to_lowercase())
        .collect();
    let has = |f: &dyn Fn(&str) -> bool| {
        crate::i18n::t(if names.iter().any(|n| f(n)) {
            "sí"
        } else {
            "no"
        })
    };
    #[cfg(not(target_os = "macos"))]
    let downloaded = {
        use cometa_core::detect::gpu::{state, Gpu};
        state() == Some(Gpu::On)
    };
    let models_dir = cometa_core::detect::manifest::models_dir();
    let mut models: Vec<String> = std::fs::read_dir(&models_dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "onnx"))
        .map(|e| {
            let mb = e.metadata().map(|m| m.len()).unwrap_or(0) as f64 / 1_048_576.0;
            format!("{} ({mb:.0} MB)", e.file_name().to_string_lossy())
        })
        .collect();
    models.sort();
    vec![
        format!(
            "Cometa {} · {commit} · {} {}",
            cometa_core::VERSION,
            std::env::consts::OS,
            std::env::consts::ARCH
        ),
        format!(
            "exe: {}",
            exe.as_deref()
                .map_or("?".into(), |p| p.display().to_string())
        ),
        #[cfg(target_os = "macos")]
        format!(
            "ONNX Runtime {} · FFmpeg CLI {}",
            has(&|n| n == "libonnxruntime.dylib"),
            crate::i18n::t(
                if exe
                    .as_ref()
                    .and_then(|p| p.parent())
                    .is_some_and(|d| d.join("ffmpeg").is_file())
                {
                    "sí"
                } else {
                    "no"
                }
            )
        ),
        #[cfg(not(target_os = "macos"))]
        format!(
            "DLL: onnxruntime {} · DirectML {} · FFmpeg {}",
            has(&|n| n == "onnxruntime.dll"),
            has(&|n| n == "directml.dll" || downloaded),
            has(&|n| n.starts_with("avcodec-") && n.ends_with(".dll"))
        ),
        crate::i18n::text(format!(
            "modelos en {}: {}",
            models_dir.display(),
            if models.is_empty() {
                crate::i18n::t("ninguno").to_string()
            } else {
                models.join(", ")
            }
        )),
        crate::i18n::text(format!(
            "datos: {} · vuelos: {}",
            cred::config_dir().display(),
            cred::flights_dir().display()
        )),
    ]
}

/// Cambia la carpeta del usuario por `%USERPROFILE%` (o `~`).
pub fn redact_home(text: &str) -> String {
    let (var, label) = if cfg!(windows) {
        ("USERPROFILE", "%USERPROFILE%")
    } else {
        ("HOME", "~")
    };
    match std::env::var(var) {
        Ok(home) if home.len() > 3 => text.replace(&home, label),
        _ => text.to_string(),
    }
}

pub fn open_path(path: &std::path::Path) {
    let cmd = if cfg!(windows) {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    let _ = cometa_core::proc::command(cmd).arg(path).spawn();
}

const ISSUES_NEW: &str = "https://github.com/josete734/cometa/issues/new";
const MAX_ISSUE_URL: usize = 6000;

pub(crate) fn percent_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len() * 2);
    for byte in input.as_bytes() {
        if byte.is_ascii_alphanumeric() || matches!(*byte, b'-' | b'_' | b'.' | b'~') {
            out.push(*byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// GitHub issue-form prefill using the field ids from `fallo.yml`.
pub(crate) fn issue_url(version: &str, os: &str, diagnostic: Option<&str>) -> String {
    let mut url = format!(
        "{ISSUES_NEW}?template=fallo.yml&title={}&version={}&os={}",
        percent_encode(&format!("Cometa {version} diagnostic")),
        percent_encode(version),
        percent_encode(os),
    );
    if let Some(body) = diagnostic {
        url.push_str("&diagnostico=");
        url.push_str(&percent_encode(body));
    }
    url
}

/// Only the documentation, update, weather, airspace and model pages the app
/// itself links to may be opened in the browser.
const BROWSER_HOSTS: &[&str] = &[
    "github.com",
    "go.microsoft.com",
    "josete734.github.io",
    "open-meteo.com",
    "drones.enaire.es",
    "aip.enaire.es",
    "huggingface.co",
    "zenodo.org",
    "www.nuget.org",
];

pub(crate) fn browser_url_allowed(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    if host.is_empty()
        || !host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-'))
        || url
            .chars()
            .any(|c| c.is_control() || c.is_whitespace() || matches!(c, '"' | '\\'))
    {
        return false;
    }
    BROWSER_HOSTS.contains(&host.to_ascii_lowercase().as_str())
}

/// Open application-owned HTTPS links with the system browser. Never route
/// a URL through a shell.
pub(crate) fn open_url(url: &str) -> bool {
    if !browser_url_allowed(url) {
        return false;
    }
    #[cfg(windows)]
    {
        use std::ptr::{null, null_mut};
        use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
        let target: Vec<_> = url.encode_utf16().chain([0]).collect();
        // SAFETY: NUL-terminated HTTPS URL, default handler, no extra parameters.
        let status = unsafe {
            ShellExecuteW(
                null_mut(),
                null(),
                target.as_ptr(),
                null(),
                null(),
                SW_SHOWNORMAL,
            )
        };
        status as isize > 32
    }
    #[cfg(not(windows))]
    {
        let command = if cfg!(target_os = "macos") {
            "/usr/bin/open"
        } else {
            "xdg-open"
        };
        let Ok(mut child) = cometa_core::proc::command(command).arg(url).spawn() else {
            return false;
        };
        let _ = std::thread::Builder::new()
            .name("cometa-browser".into())
            .spawn(move || {
                let _ = child.wait();
            });
        true
    }
}

// ---------------------------------------------------------------------------
// Vuelta de la ventana
// ---------------------------------------------------------------------------

impl CometaApp {
    pub fn request_vision(&mut self, on: bool) {
        if on
            && self
                .detection
                .as_ref()
                .is_none_or(|d| d.detector_names().is_empty())
        {
            let installed = self
                .library
                .catalog
                .models
                .iter()
                .any(|d| crate::models::supports(d, self.settings.detect_mode));
            self.show_tab(Tab::Fauna);
            // Models are not bundled: without one, send the user to the catalogue.
            self.library
                .browse(self.settings.detect_mode.default_model());
            self.library.browsing = !installed;
            self.toast(
                if installed {
                    "No hay un modelo activo compatible con este modo."
                } else {
                    "Visión necesita un modelo. Descárgalo en Modelos."
                },
                Tone::Info,
            );
            return;
        }
        self.edit_settings(|s| s.detect = on);
        self.reset_detection_tracking();
        if on {
            self.toast(
                "Visión encendida · Es experimental: revisa cada aviso.",
                Tone::Warn,
            );
        } else {
            self.toast("Visión apagada", Tone::Quiet);
        }
    }

    pub fn set_immersive(&mut self, enabled: bool) {
        if enabled && !self.video_live {
            self.toast("Esperando señal de vídeo", Tone::Info);
            return;
        }
        if enabled && !self.immersive && !self.fullscreen {
            self.restore_window = true;
            self.fullscreen = true;
            self.fullscreen_applied = true;
            self.host.window(ShellEvent::Fullscreen(true));
        } else if !enabled && self.restore_window {
            self.restore_window = false;
            self.fullscreen = false;
            self.host.window(ShellEvent::Fullscreen(false));
        }
        self.show_cockpit();
        self.immersive = enabled;
        self.force_btn_hold = None;
    }
}

impl CometaApp {
    /// A picture that somebody watches with the hands on a controller.
    pub(crate) fn watched(&self) -> bool {
        self.controller.session.is_some()
            || self.capture.is_some()
            || (self.demo.is_some() && !self.demo_paused)
    }

    /// One turn of the app. The page only draws what `bridge` tells it.
    pub(crate) fn web_tick(&mut self) {
        self.pre_frame();
        self.keep_trace();
        connect::tick(self);
        plan::tick(self);
        crate::recovery::tick(self);
        // El mando no debe ejecutar Y/B/Vista mientras haya un diálogo o el
        // menú abierto: el piloto está respondiendo a algo.
        self.sync_modal();
        self.handle_keys();
        self.sync_modal();
        self.stop_covered_lesson();
        if !self.in_stream_settings() && self.stream.leave() {
            self.toast(
                t("La emisión se ha detenido al salir de Emisión."),
                Tone::Info,
            );
        }
        flights::tick(self);
        self.take_frame();
        self.chat.tick();
        self.trim_toasts();
        // Commit once, after every key of this turn. A released F must never
        // fire from the preceding one.
        self.write_keyboard();
        self.hold_force_button();
        self.tick_force_hold();
    }

    fn keep_trace(&mut self) {
        let now = Instant::now();
        if self.demo_paused {
            self.trace.rest(now);
            return;
        }
        let reading = trace::Reading {
            flying: self.flying() && !self.clip_hides_instruments(),
            height: self.position_osd().map(|o| o.height_m),
            fix: crate::record::fix(&self.snapshot),
            recording: self.snapshot.recording || self.recorder.active(),
        };
        self.trace.tick(now, reading);
    }

    /// «Aterrizar ya» on screen: one second held, like the F key.
    fn hold_force_button(&mut self) {
        let can = self.can_land()
            && self.confirm.is_none()
            && !(self.menu_open || self.map_studio.open || self.demo_paused)
            && self.snapshot.osd.as_ref().is_some_and(|o| o.motor_on);
        // Like the key: what interrupts a press ends it, and it takes a new one.
        self.force_btn_spent = self.page.force && (self.force_btn_spent || !can);
        if self.page.force && !self.force_btn_spent {
            if !self.f_fired {
                self.force_btn_hold.get_or_insert_with(Instant::now);
            }
        } else if self.force_btn_hold.take().is_some() && !self.f_fired {
            self.toast(
                "Mantén Aterrizar ya un segundo · Sin probar en vuelo real",
                Tone::Warn,
            );
        }
    }

    /// The window changed by itself, not through F11.
    pub(crate) fn window_is_fullscreen(&mut self, on: bool) {
        // The first request may still be on its way.
        if on || self.fullscreen_applied {
            self.fullscreen = on;
        }
    }

    /// Closes everything in order. Takes seconds: Wi-Fi goes back to the
    /// computer's network and the recordings get their index.
    pub(crate) fn shut_down(&mut self) {
        self.stop_pair();
        self.controller.shutdown();
        self.recorder.close();
        if let Some(store) = &self.sightings {
            store.close();
        }
        self.journal.close();
        self.updater.shutdown();
        self.player.finish_export();
        self.recovery.finish();
    }
}

/// Flancos de subida de botones del mando: al llegar un mando nuevo o cambiar de ranura
/// no se disparan botones ya mantenidos.
fn pad_button_edges(buttons: u16, prev: u16, fresh: bool) -> u16 {
    if fresh {
        0
    } else {
        buttons & !prev
    }
}

fn dpad_edge_dir(pressed: u16) -> Option<&'static str> {
    if pressed & XINPUT_DPAD_UP != 0 {
        Some("up")
    } else if pressed & XINPUT_DPAD_DOWN != 0 {
        Some("down")
    } else if pressed & XINPUT_DPAD_LEFT != 0 {
        Some("left")
    } else if pressed & XINPUT_DPAD_RIGHT != 0 {
        Some("right")
    } else {
        None
    }
}

impl CometaApp {
    /// MARCAR: avistamiento manual con el frame actual y las cajas que haya en pantalla.
    pub fn mark_sighting(&mut self) {
        if self.demo.is_some() {
            self.toast("El simulador no guarda avistamientos", Tone::Info);
            return;
        }
        let Some(store) = &self.sightings else {
            self.toast(
                "No se puede guardar · Falta la carpeta de avistamientos",
                Tone::Warn,
            );
            return;
        };
        let Some(frame) = self.camera_frame() else {
            self.toast("Aún no hay ninguna imagen que guardar", Tone::Warn);
            return;
        };
        // A manual photograph can be newer than the async inference. Never
        // attach boxes from another frame, even within the overlay's hold time.
        let boxes = self
            .current_detection()
            .filter(|result| result.rgb.as_slice() == frame.rgb.as_slice())
            .map(|result| result.boxes)
            .unwrap_or_default();
        let pos = self.frame_position;
        store.save_with_model(
            frame.rgb.to_vec(),
            frame.width,
            frame.height,
            boxes,
            1.0,
            self.settings.detect_conf,
            pos,
            self.frame_height,
            "manual",
            "Manual",
        );
        self.toast("Guardando la foto", Tone::Info);
    }
}

#[cfg(test)]
mod tests {

    use super::*;

    /// El prompt del asistente va a un proveedor externo: no puede llevar la
    /// posición exacta (5 decimales ≈ 1 m). Se redondea a 3 (≈100 m) y esto
    /// impide que alguien la vuelva a subir sin darse cuenta.
    #[test]
    fn diagnostics_hide_the_user_folder() {
        let var = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
        let home = std::env::var(var).unwrap();
        let out = redact_home(&format!("log: {home}/x/cometa.log"));
        assert!(!out.contains(&home), "{out}");
        assert!(env_lines().iter().all(|l| !redact_home(l).contains(&home)));
    }

    #[test]
    fn system_prompt_never_sends_exact_gps() {
        // La función es de CometaApp (necesita snapshot), así que se comprueba
        // la propiedad sobre el código: no puede aparecer el formato {:.5}.
        let src = include_str!("app.rs");
        let start = src.find("pub fn build_assistant_system_prompt").unwrap();
        let end = src[start..]
            .find("\n    pub fn ")
            .map(|i| start + i)
            .unwrap_or(src.len());
        let cuerpo = &src[start..end];
        assert!(
            !cuerpo.contains(":.5}") && !cuerpo.contains(":.4}"),
            "el prompt vuelve a mandar GPS con 4-5 decimales (~1-10 m)"
        );
        assert!(
            cuerpo.matches("{:.3}").count() >= 2
                && cuerpo.contains("{a:.3}")
                && cuerpo.contains("{b:.3}"),
            "telemetría y avistamientos deben quedar redondeados a 3 decimales"
        );
    }

    /// Regresión 8-dic: F7 estaba en el HUD y en Tab::from_fkey pero NO en la
    /// lista de teclas que `handle_keys` captura — el atajo no abría ASISTENTE.
    /// Este test falla si alguien vuelve a desincronizar la lista y el enum Tab.
    #[test]
    fn every_tab_has_its_fkey_captured() {
        let captured: Vec<Key> = vec![
            Key::F1,
            Key::F2,
            Key::F3,
            Key::F4,
            Key::F5,
            Key::F6,
            Key::F7,
        ];
        for (n, tab) in Tab::NAV.iter().enumerate() {
            let expected = match n + 1 {
                1 => Key::F1,
                2 => Key::F2,
                3 => Key::F3,
                4 => Key::F4,
                5 => Key::F5,
                6 => Key::F6,
                _ => Key::F7,
            };
            assert!(captured.contains(&expected), "{tab:?} sin tecla capturada");
            assert_eq!(Tab::from_fkey((n + 1) as u8), *tab);
        }
    }

    #[test]
    fn pad_edges_suppress_held_buttons_on_fresh_connect() {
        assert_eq!(pad_button_edges(XINPUT_A | XINPUT_X, 0, true), 0);
        assert_eq!(pad_button_edges(XINPUT_A, 0, false), XINPUT_A);
        assert_eq!(pad_button_edges(XINPUT_A, XINPUT_A, false), 0);
        assert_eq!(
            pad_button_edges(XINPUT_A | XINPUT_X, XINPUT_A, false),
            XINPUT_X
        );
    }

    #[test]
    fn dpad_edges_and_function_keys_are_named_once() {
        assert_eq!(dpad_edge_dir(XINPUT_DPAD_UP), Some("up"));
        assert_eq!(dpad_edge_dir(XINPUT_DPAD_DOWN), Some("down"));
        assert_eq!(dpad_edge_dir(XINPUT_DPAD_LEFT), Some("left"));
        assert_eq!(dpad_edge_dir(XINPUT_DPAD_RIGHT), Some("right"));
        assert_eq!(dpad_edge_dir(XINPUT_A), None);

        assert_eq!(Tab::from_fkey(1), Tab::Connection);
        assert_eq!(Tab::from_fkey(3), Tab::Log);
        assert_eq!(Tab::from_fkey(6), Tab::Assistant);
        assert_eq!(Tab::from_fkey(7), Tab::Settings);
    }
}

#[cfg(test)]
mod crsf_ui_tests {
    /// El canal AUX de arm tiene que caer dentro de los 16 canales CRSF y no
    /// pisar los sticks (los cuatro primeros son AETR).
    #[test]
    fn arm_channel_is_valid_and_outside_the_sticks() {
        let arm = 5u8;
        assert!((1..=16).contains(&arm));
        assert!(usize::from(arm - 1) >= 4, "no debe pisar los sticks");
    }

    /// El baudios por defecto es el de ELRS, no un número inventado.
    #[test]
    fn default_baud_matches_elrs() {
        // 420 000 es el baud de Crossfire clásico; el firmware ELRS acepta
        // 400k (hasta 250 Hz) y 921k (hasta 500 Hz). Comprobado en su código.
        // 921k primero: el CP2102 clásico convierte 400k en 460 800.
        assert_eq!(cometa_core::crsf::BAUD_DEFAULT, 921_600);
        assert_eq!(cometa_core::crsf::BAUD_ALT, 400_000);
    }
}

#[cfg(test)]
/// Carpetas temporales propias para las pruebas: `cargo test` nunca toca
/// los ajustes, los vuelos ni la última posición reales. Se fijan una sola vez
/// por proceso (las pruebas corren en paralelo y el entorno es global) y antes
/// de crear ninguna app. `COMETA_MODELS_DIR` se respeta si ya viene dado: solo
/// se lee, y la prueba HEVC necesita el modelo RGB.
pub(crate) fn isolated_home() -> PathBuf {
    static HOME: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    HOME.get_or_init(|| {
        let home = std::env::temp_dir().join(format!("cometa-app-test-{}", std::process::id()));
        let models = std::env::var_os("COMETA_MODELS_DIR").filter(|d| !d.is_empty());
        for (var, dir) in [
            ("COMETA_HOME", home.clone()),
            ("COMETA_FLIGHTS", home.join("flights")),
            (
                "COMETA_MODELS_DIR",
                models.map_or_else(|| home.join("models"), PathBuf::from),
            ),
        ] {
            if let Err(e) = std::fs::create_dir_all(&dir) {
                panic!(
                    "no se pudo crear la carpeta de prueba {}: {e}",
                    dir.display()
                );
            }
            std::env::set_var(var, &dir);
        }
        // La carpeta de vuelos se elige una vez por proceso: si otra prueba ya la
        // resolvió (o hay una tarjeta SD montada), esto la vuelve a fijar.
        cometa_core::cred::set_flights_dir_override(Some(home.join("flights")));
        home
    })
    .clone()
}

#[cfg(test)]
pub(crate) mod interaction {
    mod controls;
    mod free_flight;
    mod lessons;
    use super::*;
    use crate::record;

    pub(crate) fn key(app: &mut CometaApp, key: Key) {
        press(app, key, Modifiers::NONE)
    }

    fn press(app: &mut CometaApp, key: Key, modifiers: Modifiers) {
        app.keys.modifiers = modifiers;
        app.keys.press(key);
        app.keys.release(key);
        app.handle_keys();
        app.keys.modifiers = Modifiers::NONE;
    }

    pub(crate) fn isolated_app() -> CometaApp {
        let dir = isolated_home();
        let mut app = CometaApp::new(AppOptions {
            args: Args::default(),
            settings: Settings {
                check_updates: false,
                // Ningún puerto serie, Windows ni IP en las pruebas.
                pilot_gnss_port: String::new(),
                pilot_windows_location: false,
                pilot_ip_location: false,
                ..Default::default()
            },
            controller: Controller::new(Arc::new(cometa_core::session::LogSink::new(&dir))),
            settings_path: dir.join("settings-test.json"),
            settings_lost: false,
            demo_close_s: None,
        });
        app.keys.focused = true;
        // The folder is one for all the tests: another may have left a drone in it.
        app.tracker.previous = None;
        app
    }

    // Only the shared reading is used. Never start the loopback driver.
    pub(super) fn with_reading(app: &mut CometaApp, current: Snapshot) {
        let cfg = cometa_core::session::SessionConfig::new(
            app.controller.log.clone(),
            Arc::new(cometa_core::sticks::NullSticks),
        );
        let session =
            cometa_core::driver::DroneDriver::session(&cometa_core::drivers::TestDriver, cfg);
        *cometa_core::sync::lock(&session.shared().snapshot) = current;
        app.controller.session = Some(session);
        app.controller.set_banner("live", "");
    }

    #[cfg(debug_assertions)]
    #[test]
    fn stream_confirmation_owns_escape_and_never_arms_rec() {
        let (mut app, dir) = demo_app("stream");
        app.show_settings(menu::SettingsPage::Stream);
        app.stream = crate::stream::Stream::asking_to_stop();
        assert!(app.stream.confirming());
        key(&mut app, Key::Escape);
        assert!(app.in_stream_settings() && app.stream.live() && !app.stream.confirming());
        key(&mut app, Key::Escape);
        assert!(!app.menu_open && app.stream.live() && !app.snapshot.recording);
        key(&mut app, Key::F9);
        assert!(!app.stream.live() && !app.stream.interrupted() && app.demo.is_none());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn grafito_shortcuts_open_only_one_destination_and_return_to_start() {
        let mut app = isolated_app();
        assert!(app.at_start());
        press(&mut app, Key::M, Modifiers::SHIFT);
        assert!(app.map_studio.open && !app.menu_open);
        key(&mut app, Key::Escape);
        assert!(!app.map_studio.open && !app.menu_open);
        key(&mut app, Key::F10);
        assert!(app.menu_open && app.menu_tab == Tab::Autopilot);
        press(&mut app, Key::M, Modifiers::SHIFT);
        key(&mut app, Key::Escape);
        assert!(app.menu_open && app.menu_tab == Tab::Autopilot && !app.map_studio.open);
        press(&mut app, Key::E, Modifiers::SHIFT);
        assert!(app.in_stream_settings());
        assert_eq!(app.key_axes, [0.; 5]);
        key(&mut app, Key::Escape);
        assert!(!app.menu_open && app.at_start() && app.confirm.is_none());
    }

    #[test]
    fn f12_does_not_move_axes_or_open_a_flight_dialog() {
        let mut app = isolated_app();
        press(&mut app, Key::F12, Modifiers::NONE);
        assert_eq!(app.key_axes, [0.; 5]);
        assert!(app.confirm.is_none());
        assert!(!app.voice.holding());
        app.menu_open = true;
        app.menu_tab = Tab::Assistant;
        app.settings.voice_enabled = true;
        press(&mut app, Key::F12, Modifiers::NONE);
        assert_eq!(app.key_axes, [0.; 5]);
        assert!(app.confirm.is_none());
        assert!(!app.voice.holding());
    }

    #[test]
    fn escape_during_voice_does_not_open_pause_or_close_the_assistant() {
        let mut app = isolated_app();
        app.menu_open = true;
        app.menu_tab = Tab::Assistant;
        app.settings.voice_enabled = true;
        app.voice.test_hold();
        key(&mut app, Key::Escape);
        assert!(app.menu_open);
        assert!(!app.voice.holding());
        assert!(app.confirm.is_none());
        assert!(!app.demo_paused);
    }

    #[test]
    fn rejected_coordinates_never_join_the_chat() {
        let mut app = isolated_app();
        app.settings.llm_provider = cometa_core::settings::LlmProvider::Openai;
        app.chat.draft = "pos 11.12345".into();
        app.submit_assistant();
        assert!(app.chat.history.is_empty() && app.chat.last_error.is_some());
    }

    #[test]
    fn pending_landing_requires_exit_confirmation() {
        let mut app = isolated_app();
        app.snapshot.landing_active = true;
        app.request_exit();
        assert!(app.confirm.is_some());
        app.snapshot.landing_active = false;
        app.snapshot.flew_this_session = true;
        app.snapshot.osd_age_s = Some(6.);
        assert!(app.maybe_flying());
    }

    #[test]
    fn a_spoken_command_never_arms_takeoff() {
        let mut app = isolated_app();
        app.chat.draft = "despega".into();
        app.submit_assistant();
        assert!(app.confirm.is_none());
        assert_eq!(app.key_axes, [0.; 5]);
        assert!(app
            .chat
            .history
            .iter()
            .any(|line| line.text.contains("Solo leo datos")));
        app.chat.draft = "sí".into();
        app.submit_assistant();
        assert!(app.confirm.is_none());
        app.chat.clear();
        app.voice.reset();
        assert!(app.chat.history.is_empty());
    }

    #[test]
    fn capture_shortcut_returns_to_the_equipment() {
        let mut app = isolated_app();
        app.menu_open = false;
        app.connect_brand = "dji".into();
        app.show_betafpv_equipment();
        assert!(app.menu_open && app.menu_tab == Tab::Connection);
        assert_eq!(app.connect_brand, "betafpv");
        assert!(app.capture.is_none());
    }

    // Solo se inicia el worker de imagen. Sin socket, radio ni dispositivo físico.
    fn attach_camera(app: &mut CometaApp) -> Arc<VideoWorker> {
        use cometa_core::{
            session::{Session, SessionConfig},
            sticks::NullSticks,
        };
        let session = Session::new(SessionConfig::new(
            app.controller.log.clone(),
            Arc::new(NullSticks),
        ));
        let shared = session.shared();
        shared.worker.start();
        app.controller.shared = Some(shared.clone());
        app.controller.session = Some(Box::new(session));
        app.snapshot = cometa_core::demo::demo_snapshot();
        let osd = app.snapshot.osd.as_mut().unwrap();
        osd.motor_on = false;
        osd.lat = 12.0;
        osd.lon = -23.0;
        osd.height_m = 4.0;
        shared.worker.clone()
    }

    fn show_camera_frame(app: &mut CometaApp, value: u8) {
        *lock(&app.video_worker().unwrap().frame_slot) = Some(RgbFrame {
            rgb: vec![value; 16 * 12 * 3].into(),
            width: 16,
            height: 12,
        });
        app.take_frame();
        assert_eq!(app.camera_frame().unwrap().rgb[0], value);
    }

    #[test]
    fn frame_slot_hands_any_thread_the_displayed_frame_without_copying() {
        let mut app = isolated_app();
        let slot = app.frame_slot();
        assert!(cometa_core::detect::latest_frame(&slot).is_none());
        app.publish_rgb(
            RgbFrame {
                rgb: vec![9; 16 * 12 * 3].into(),
                width: 16,
                height: 12,
            },
            Instant::now(),
        );
        let shown = app.last_rgb.clone().unwrap();
        let from_thread = std::thread::spawn(move || cometa_core::detect::latest_frame(&slot))
            .join()
            .unwrap()
            .unwrap();
        assert!(Arc::ptr_eq(&from_thread, &shown));
    }

    #[test]
    fn camera_detection_pairs_the_displayed_frame_with_its_own_measurements() {
        let mut app = isolated_app();
        app.snapshot = cometa_core::demo::demo_snapshot();
        app.snapshot.osd_age_s = Some(0.01);
        let osd = app.snapshot.osd.as_mut().unwrap();
        osd.lat = 12.;
        osd.lon = -23.;
        osd.height_m = 4.;
        let frame = |value| RgbFrame {
            rgb: vec![value; 16 * 12 * 3].into(),
            width: 16,
            height: 12,
        };
        app.publish_rgb(frame(33), Instant::now());
        let (first, original) = lock(&app.detect_frame).clone().unwrap();
        assert!(Arc::ptr_eq(&first, app.last_rgb.as_ref().unwrap()));
        app.snapshot.osd.as_mut().unwrap().height_m = 42.;
        let received = Instant::now() - Duration::from_secs(2);
        let first_possible_processing = std::time::SystemTime::now();
        app.publish_rgb(frame(44), received);
        let (second, delayed) = lock(&app.detect_frame).clone().unwrap();
        assert!(Arc::ptr_eq(&second, app.last_rgb.as_ref().unwrap()));
        assert_eq!((first.rgb[0], second.rgb[0]), (33, 44));
        assert_eq!(original.pos, Some((12., -23.)));
        assert_eq!(original.height_m, Some(4.));
        assert_eq!((delayed.pos, delayed.height_m), (None, None));
        assert!(delayed.received_at + Duration::from_secs(1) < first_possible_processing);
    }

    impl CometaApp {
        /// The notice on top: the same choice the page makes.
        fn current_toast(&self) -> Option<(String, Tone)> {
            let now = Instant::now();
            self.toasts
                .iter()
                .filter(|t| t.until > now)
                .max_by_key(|t| t.tone == Tone::Danger)
                .map(|t| (t.text.clone(), t.tone))
        }
    }

    #[test]
    fn sighting_feedback_waits_for_disk_even_after_video_closes() {
        for failed in [false, true] {
            let mut app = isolated_app();
            attach_camera(&mut app);
            let dir = tempfile::tempdir().unwrap();
            let store = cometa_core::sightings::SightingStore::new(Some(dir.path()), None).unwrap();
            app.sightings = Some(store.clone());
            app.detection = None;
            if failed {
                store.close();
            }
            show_camera_frame(&mut app, 33);
            app.mark_sighting();
            assert_eq!(app.current_toast().unwrap().0, "Guardando la foto");
            store.close();
            app.reset_video();
            app.tick_detection();
            let message = app.current_toast().unwrap().0;
            if failed {
                assert_eq!(message, "No se pudo guardar el avistamiento");
                assert!(store.list().is_empty());
            } else {
                assert!(message.contains("Con foto y posición"));
                assert_eq!(store.list().len(), 1);
            }
        }
    }

    #[test]
    fn sightings_require_fresh_camera_and_separate_notice_from_save_result() {
        use cometa_core::encounters::EncounterTracker;
        let mut app = isolated_app();
        let worker = attach_camera(&mut app);
        app.sightings = None;
        app.settings.detect = true;
        app.settings.detect_sound = false;
        app.settings.detect_vibration = false;
        show_camera_frame(&mut app, 11);
        let mut tracker = EncounterTracker::new();
        let mut events = vec![];
        for seq in 1..=3 {
            events.extend(
                tracker
                    .update(
                        seq,
                        &[[1., 1., 6., 6., 0.9, 0.]],
                        None,
                        Arc::new(vec![11; 16 * 12 * 3]),
                        16,
                        12,
                        seq as f64 / 12.,
                    )
                    .0,
            );
        }
        let event = events.pop().unwrap();
        let mut expired = event.clone();
        expired.captured_at = Instant::now() - Duration::from_secs(2);
        let mut wrong_size = event.clone();
        wrong_size.w = 17;
        let before = app.alerts.history().count();
        app.process_sightings(vec![expired, wrong_size]);
        app.settings.detect = false;
        app.process_sightings(vec![event.clone()]);
        assert_eq!(app.alerts.history().count(), before);
        app.settings.detect = true;
        app.process_sightings(vec![event.clone()]);
        assert_eq!(app.alerts.history().count(), before + 1);
        assert!(app.current_toast().unwrap().0.contains("No se guarda"));
        let dir = tempfile::tempdir().unwrap();
        let store = cometa_core::sightings::SightingStore::new(Some(dir.path()), None).unwrap();
        app.sightings = Some(store.clone());
        app.process_sightings(vec![event.clone()]);
        assert_eq!(app.current_toast().unwrap().0, "Avistamiento nuevo");
        assert!(app.encounter_saved.is_empty());
        assert_eq!(app.pending_sightings.len(), 1);
        store.close();
        app.poll_sighting_saves();
        assert_eq!(app.encounter_saved[&event.encounter_id], 1);
        assert!(app.pending_sightings.is_empty());
        worker.stats.recovering.store(true, Ordering::Release);
        app.refresh_video_status();
        assert!(app.encounter_saved.is_empty());
        worker.stats.recovering.store(false, Ordering::Release);
        show_camera_frame(&mut app, 12);
        let mut next = event;
        next.captured_at = Instant::now();
        app.process_sightings(vec![next]);
        app.poll_sighting_saves();
        assert!(app.encounter_saved.is_empty() && app.pending_sightings.is_empty());
        assert_eq!(
            app.current_toast().unwrap().0,
            "No se pudo guardar el avistamiento"
        );
    }

    #[test]
    fn camera_expired_or_recovering_frame_never_becomes_a_new_photo_or_sighting() {
        let mut app = isolated_app();
        let worker = attach_camera(&mut app);
        let dir = tempfile::tempdir().unwrap();
        let store = cometa_core::sightings::SightingStore::new(Some(dir.path()), None).unwrap();
        app.sightings = Some(store.clone());
        show_camera_frame(&mut app, 11);
        // El decoder conserva una imagen aunque el stream ya no avance.
        app.fps = 30.0;
        worker.stats.recovering.store(true, Ordering::Release);
        key(&mut app, Key::P);
        assert!(app.current_toast().unwrap().0.contains("ninguna imagen"));
        app.mark_sighting();
        app.refresh_video_status();
        assert!(app.last_rgb.is_none() && app.shown.is_some());
        assert_eq!((app.fps, app.fps_counter), (0.0, 0));
        worker.stats.recovering.store(false, Ordering::Release);
        assert!(app.camera_frame().is_none());
        show_camera_frame(&mut app, 22);
        app.snapshot.osd.as_mut().unwrap().lat = 45.0;
        app.last_frame_at = Some(Instant::now() - Duration::from_secs(2));
        // Pulsación entre ticks: video_live aún refleja el tick anterior.
        assert!(app.video_live && app.camera_frame().is_none());
        app.toasts.clear();
        key(&mut app, Key::P);
        assert!(app.current_toast().unwrap().0.contains("ninguna imagen"));
        app.mark_sighting();
        app.refresh_video_status();
        assert!(!app.video_live && app.last_rgb.is_none() && app.shown.is_some());
        assert!(lock(&app.detect_frame).is_none());
        store.close();
        assert!(store.list().is_empty());
    }

    #[test]
    fn camera_fresh_photo_and_sighting_use_the_displayed_frame_and_its_location() {
        let mut app = isolated_app();
        attach_camera(&mut app);
        let dir = tempfile::tempdir().unwrap();
        let store = cometa_core::sightings::SightingStore::new(Some(dir.path()), None).unwrap();
        app.sightings = Some(store.clone());
        show_camera_frame(&mut app, 33);
        let osd = app.snapshot.osd.as_mut().unwrap();
        osd.lat = 45.0;
        osd.height_m = 90.0;
        app.mark_sighting();
        key(&mut app, Key::P);
        assert!(app.current_toast().unwrap().0.contains("Guardando la foto"));
        store.close();
        let saved = store.list();
        assert_eq!(saved.len(), 1);
        assert_eq!(saved[0].lat, Some(12.0));
        assert_eq!(saved[0].lon, Some(-23.0));
        assert_eq!(saved[0].height_m, Some(4.0));
        let start = Instant::now();
        let notice = loop {
            if let Some((_, msg)) = app.controller.drain_notices().pop() {
                break msg;
            }
            assert!(start.elapsed() < Duration::from_secs(5));
            std::thread::sleep(Duration::from_millis(5));
        };
        let name = notice
            .strip_prefix("Foto guardada · ")
            .unwrap()
            .split(" · ")
            .next()
            .unwrap();
        for path in [&saved[0].png, &cred::flights_dir().join(name)] {
            let rgb = image::open(path).unwrap().to_rgb8();
            assert_eq!(rgb.get_pixel(0, 0).0, [33; 3]);
        }
    }

    // Only the image worker runs here. Check the pixel value to know when
    // both images are ready, without opening a device.
    fn queued_network_recording(app: &mut CometaApp, root: &std::path::Path) -> Arc<VideoWorker> {
        use cometa_core::{
            session::{Session, SessionConfig},
            sticks::NullSticks,
            video::Decoder,
        };
        struct Frames;
        impl Decoder for Frames {
            fn decode_latest(
                &mut self,
                es: &[u8],
                _: Option<(u32, u32, bool)>,
            ) -> Option<RgbFrame> {
                Some(RgbFrame {
                    width: 320,
                    height: 180,
                    rgb: vec![es[0]; 320 * 180 * 3].into(),
                })
            }
            fn last_full_frame(&mut self) -> Option<RgbFrame> {
                None
            }
        }
        let worker = Arc::new(VideoWorker::new(|_| Box::new(Frames), 8));
        let mut shared = Session::new(SessionConfig::new(
            app.controller.log.clone(),
            Arc::new(NullSticks),
        ))
        .shared();
        Arc::get_mut(&mut shared).unwrap().worker = worker.clone();
        app.controller.shared = Some(shared);
        worker.start();
        app.recorder
            .start(root.to_owned(), app.journal.clock)
            .unwrap();
        app.recorder
            .buffer_network(&worker, true, None, CometaApp::FRAME_MAX_AGE);
        app.snapshot.method = "test".into();
        app.last_frame_at = Some(Instant::now() - Duration::from_secs(2));
        worker.submit(vec![11]);
        worker.submit(vec![22]);
        let start = Instant::now();
        while lock(&worker.frame_slot)
            .as_ref()
            .is_none_or(|f| f.rgb[0] != 22)
        {
            assert!(start.elapsed() < Duration::from_secs(3));
            std::thread::sleep(Duration::from_millis(1));
        }
        worker
    }

    #[test]
    fn queued_recording_survives_a_slow_display_and_the_map() {
        let mut app = isolated_app();
        let temp = tempfile::tempdir().unwrap();
        let worker = queued_network_recording(&mut app, temp.path());
        let tick = |app: &mut CometaApp| {
            app.pre_frame();
        };
        tick(&mut app);
        assert!(app.recorder.active() && app.video_live);
        assert_eq!(app.last_rgb.as_ref().unwrap().rgb[0], 22);
        app.map_studio.open = true;
        worker.submit(vec![33]);
        let start = Instant::now();
        while lock(&worker.frame_slot).is_none() {
            assert!(start.elapsed() < Duration::from_secs(3));
            std::thread::sleep(Duration::from_millis(1));
        }
        tick(&mut app);
        assert_eq!(app.last_rgb.as_ref().unwrap().rgb[0], 33);
        app.last_frame_at = Some(Instant::now() - Duration::from_secs(2));
        tick(&mut app);
        assert!(!app.recorder.active() && !app.video_live);
        worker.stop();
        app.recorder.close();
    }

    fn finished_recording(app: &mut CometaApp) -> (std::path::PathBuf, u64) {
        let start = Instant::now();
        loop {
            if let Some(result) = app.recorder.poll() {
                return result.unwrap();
            }
            assert!(start.elapsed() < Duration::from_secs(10));
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn recorded_session_reopens_without_expired_readings() {
        let mut app = isolated_app();
        let root = tempfile::tempdir().unwrap();
        app.snapshot = cometa_core::demo::demo_snapshot();
        app.snapshot.link_age_s = Some(0.020);
        app.snapshot.osd_age_s = Some(5.);
        app.snapshot.osd.as_mut().unwrap().height_m = 42.;
        let start = chrono::Utc::now().timestamp_millis() as f64 / 1000.;
        app.journal.enabled = true;
        app.journal.live = Some(crate::mission::Mission {
            id: "flight-offline-pair".into(),
            source: "Wi-Fi".into(),
            samples: vec![crate::mission::Sample {
                time: start - 2.,
                ..Default::default()
            }],
            ..Default::default()
        });
        crate::mission::tick(&mut app);
        app.journal
            .live
            .as_ref()
            .unwrap()
            .save(root.path())
            .unwrap();
        app.recorder
            .start(root.path().to_owned(), app.journal.clock)
            .unwrap();
        let frame = || cometa_core::demo::gradient_frame(320, 180);
        app.publish_rgb(frame(), Instant::now());
        let stale_position = (app.frame_position, app.frame_height);
        app.snapshot.osd_age_s = Some(0.075);
        app.snapshot.osd.as_mut().unwrap().height_m = 77.;
        app.publish_rgb(frame(), Instant::now());
        app.journal.live = None;
        app.recorder.stop();
        let (video, lost) = finished_recording(&mut app);
        assert_eq!(lost, 0);
        let rows: Vec<serde_json::Value> = std::fs::read_to_string(video.join("timeline.jsonl"))
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(rows.len(), 2);
        assert!(
            rows[0]["altitude_m"].is_null(),
            "old height recorded with fresh transport age"
        );
        assert_eq!(rows[0]["rx_age_s"], 0.020);
        assert_eq!(rows[0]["osd_age_s"], 5.);
        assert_eq!(stale_position, (None, None));
        assert_eq!(rows[1]["altitude_m"], 77.);
        let mut history = crate::mission::history(root.path());
        assert_eq!(history.len(), 1);
        let mut mission = history.pop().unwrap();
        mission.attach(root.path());
        assert_eq!(mission.videos.len(), 1);
        let journal = mission.samples.last().unwrap();
        assert_eq!(journal.link_age_ms, Some(5000.));
        assert!(
            journal.gps.is_none()
                && journal.altitude.is_none()
                && journal.speed.is_none()
                && journal.yaw.is_none()
        );
        let first = mission.videos[0].frame_data(0.).unwrap();
        assert_eq!(first.link_age_ms, journal.link_age_ms);
        assert!(first.altitude.is_none() && first.speed.is_none());
        let next = mission.videos[0]
            .frame_data(rows[1]["pts_ms"].as_f64().unwrap() / 1000.)
            .unwrap();
        assert_eq!((next.altitude, next.link_age_ms), (Some(77.), Some(75.)));
    }

    #[test]
    fn delayed_capture_keeps_its_clock_and_never_borrows_a_new_fix() {
        use cometa_core::mp4_reader::VideoReader;
        let mut app = isolated_app();
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let worker = Arc::new(VideoWorker::new(|_| unreachable!(), 1));
        app.capture_worker = Some(worker.clone());
        app.snapshot = cometa_core::demo::demo_snapshot();
        app.snapshot.method = "crsf".into();
        app.snapshot.link_age_s = Some(0.010);
        app.snapshot.osd_age_s = Some(0.020);
        app.snapshot.gps_age_s = Some(0.020);
        app.snapshot.battery_age_s = Some(0.020);
        let clock = record::SessionClock::default();
        app.journal.clock = Some(clock);
        app.recorder
            .start(root.to_owned(), app.journal.clock)
            .unwrap();
        let show = |app: &mut CometaApp, received, intensity| {
            worker.publish_capture_frame(
                RgbFrame {
                    width: 320,
                    height: 180,
                    rgb: vec![intensity; 320 * 180 * 3].into(),
                },
                received,
            );
            app.take_frame();
        };
        let newest = Instant::now();
        let first = newest - Duration::from_millis(800);
        let journal = crate::mission::Mission {
            id: "flight-delayed-hdmi".into(),
            source: "ELRS".into(),
            samples: [0, 800, 6200]
                .map(|ms| crate::mission::Sample {
                    time: clock.at(first + Duration::from_millis(ms)) as f64 / 1000.,
                    battery: Some(90.),
                    ..Default::default()
                })
                .to_vec(),
            ..Default::default()
        };
        journal.save(root).unwrap();
        app.journal.live = Some(journal);
        app.snapshot_at = Some(newest);
        show(&mut app, newest - Duration::from_secs(2), 8);
        assert!(app.last_frame_at.is_none());
        for (lag_ms, value) in [(800, 42), (720, 104)] {
            let at = newest - Duration::from_millis(lag_ms);
            show(&mut app, at, value);
            assert_eq!(app.last_frame_at, Some(at));
            assert_eq!(app.frame_position, None);
            assert_eq!(lock(&app.detect_frame).as_ref().unwrap().1.pos, None);
        }
        show(&mut app, newest, 210);
        assert!(app.frame_position.is_some());
        assert!(app.recent_frame());
        worker.stop();
        assert!(!app.recent_frame());
        app.journal.live = None;
        app.recorder.stop();
        let (video, lost) = finished_recording(&mut app);
        assert_eq!(lost, 0);
        let rows: Vec<serde_json::Value> = std::fs::read_to_string(video.join("timeline.jsonl"))
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(rows.len(), 3);
        for (row, pts) in rows.iter().zip([0, 80, 800]) {
            assert_eq!(row["pts_ms"], pts);
            assert_eq!(row["source"], "HDMI");
            assert_eq!(row["received_unix_ms"], clock.at(first) + pts);
            assert_eq!(row["journal_id"], "flight-delayed-hdmi");
            if pts < 800 {
                assert_eq!(row["recovered_without_snapshot"], true);
                for key in [
                    "gps_lat_lon",
                    "battery",
                    "heading_deg",
                    "roll",
                    "pitch",
                    "rx_age_s",
                ] {
                    assert!(row[key].is_null(), "{key}");
                }
            }
        }
        assert!(rows[2]["gps_lat_lon"].is_array());
        let mut archive = crate::mission::history(root);
        assert_eq!(archive.len(), 1);
        let mut mission = archive.pop().unwrap();
        mission.attach(root);
        assert_eq!(mission.id, "flight-delayed-hdmi");
        assert!(mission.reading_at(6.2_f64.next_down()).is_none());
        assert_eq!(mission.reading_at(6.2).unwrap().battery, Some(90.));
        assert_eq!(mission.videos.len(), 1);
        let clip = &mission.videos[0];
        for track in [&clip.clean, &clip.hud] {
            let mut reader = VideoReader::open(&track.as_ref().unwrap().path).unwrap();
            for (at, expected) in [(0.8, 210u8), (0., 42), (0.08, 104), (0.8, 210)] {
                let frame = reader.frame_at(at).unwrap();
                assert!((frame.time_s - at).abs() < 0.000001);
                assert!(
                    frame.rgb[0].abs_diff(expected) <= 5,
                    "{at}: {}",
                    frame.rgb[0]
                );
                assert_eq!(
                    clip.frame_data(frame.time_s).unwrap().gps.is_some(),
                    at == 0.8
                );
            }
        }
    }

    #[test]
    fn new_frame_after_ui_stall_expires_old_sensor_readings() {
        let mut app = isolated_app();
        app.snapshot = cometa_core::demo::demo_snapshot();
        app.snapshot.method = "crsf".into();
        app.snapshot.link_age_s = Some(0.01);
        app.snapshot.gps_age_s = Some(0.5);
        app.snapshot.battery_age_s = Some(0.01);
        let now = Instant::now();
        app.snapshot_at = Some(now - Duration::from_millis(800));
        let reading = record::frame_reading(&app, now).unwrap().sample;
        assert_eq!(reading.gps, None);
        assert_eq!(reading.battery, Some(100.));
        assert_eq!(app.snapshot.gps_age_s, Some(0.5));
        app.snapshot_at = Some(now - Duration::from_millis(1200));
        assert!(record::frame_reading(&app, now).is_none());
    }

    #[test]
    fn delayed_picture_is_not_assigned_a_later_position() {
        let mut app = isolated_app();
        app.snapshot = cometa_core::demo::demo_snapshot();
        let root = tempfile::tempdir().unwrap();
        app.recorder
            .start(root.path().to_owned(), app.journal.clock)
            .unwrap();
        app.publish_rgb(
            cometa_core::demo::gradient_frame(320, 180),
            Instant::now() - Duration::from_millis(1200),
        );
        app.recorder.stop();
        let (video, lost) = finished_recording(&mut app);
        assert_eq!(lost, 0);
        let row: serde_json::Value =
            serde_json::from_slice(&std::fs::read(video.join("timeline.jsonl")).unwrap()).unwrap();
        assert_eq!(row["recovered_without_snapshot"], true);
        assert!(
            row["gps_lat_lon"].is_null() && row["altitude_m"].is_null() && row["battery"].is_null()
        );
        assert_eq!((app.frame_position, app.frame_height), (None, None));
    }

    #[test]
    fn queued_recording_retains_losses_after_the_session_has_closed() {
        let mut app = isolated_app();
        let temp = tempfile::tempdir().unwrap();
        let worker = queued_network_recording(&mut app, temp.path());
        app.take_frame();
        worker.submit(vec![33]);
        let start = Instant::now();
        while lock(&worker.frame_slot).is_none() {
            assert!(start.elapsed() < Duration::from_secs(3));
            std::thread::sleep(Duration::from_millis(1));
        }
        // Simulate an automatic disconnect, with a final invalidated image.
        worker.stop();
        drop(worker);
        app.controller.shared = None;
        app.refresh_video_status();
        assert_eq!(finished_recording(&mut app).1, 1);
    }

    #[test]
    fn queued_recording_drains_before_manual_disconnect() {
        let mut app = isolated_app();
        let temp = tempfile::tempdir().unwrap();
        let worker = queued_network_recording(&mut app, temp.path());
        // No RGB has been displayed yet. Closing the session must not rely
        // on a previous paint to trigger reset_detached_video.
        app.last_frame_at = None;
        app.disconnect_controller();
        assert!(!app.recorder.active());
        worker.stop();
        let (path, lost) = finished_recording(&mut app);
        assert_eq!(lost, 0);
        let rows = std::fs::read_to_string(path.join("timeline.jsonl")).unwrap();
        assert_eq!(rows.lines().count(), 2);
        assert!(rows
            .lines()
            .all(|l| l.contains("\"recovered_without_snapshot\":true")));
    }

    #[test]
    fn camera_disconnect_and_source_switch_require_a_new_frame() {
        let mut app = isolated_app();
        attach_camera(&mut app);
        show_camera_frame(&mut app, 44);
        app.disconnect();
        assert!(app.controller.shared.is_none());
        assert!(!app.video_live && app.shown.is_none() && app.last_rgb.is_none());
        let worker = attach_camera(&mut app);
        assert!(app.camera_frame().is_none());
        show_camera_frame(&mut app, 55);
        // Al volver de HDMI, el frame que esperaba oculto no cuenta como nuevo.
        *lock(&worker.frame_slot) = Some(cometa_core::demo::gradient_frame(16, 12));
        app.toggle_capture(String::new(), false);
        assert!(lock(&worker.frame_slot).is_none());
        assert!(!app.video_live && app.camera_frame().is_none());
        show_camera_frame(&mut app, 66);
    }

    #[test]
    fn neo_keyboard_takeoff_replays_missing_home_without_a_radio() {
        use cometa_core::{
            session::{Action, Session, SessionConfig},
            sticks::NullSticks,
        };
        let mut app = isolated_app();
        // No worker, network or hardware. Check only what the UI queues.
        let session = Session::new(SessionConfig::new(
            app.controller.log.clone(),
            Arc::new(NullSticks),
        ));
        let shared = session.shared();
        app.controller.shared = Some(shared.clone());
        app.controller.session = Some(Box::new(session));
        app.settings.input_source = cometa_core::settings::InputSource::Keyboard;
        app.snapshot = cometa_core::demo::demo_snapshot();
        app.snapshot.input_source = cometa_core::settings::InputSource::Keyboard;
        app.snapshot.home = None;
        app.snapshot.gps_streak_s = 0;
        app.snapshot.pad_connected = false;
        app.snapshot.batt.as_mut().unwrap().soc = 64;
        let osd = app.snapshot.osd.as_mut().unwrap();
        osd.sats = 0;
        osd.motor_on = false;
        osd.in_air = false;
        app.set_dry(false);
        *shared.snapshot.lock().unwrap() = app.snapshot.clone();
        let pending = || shared.controls.lock().unwrap().pending.len();

        app.takeoff();
        let dialog = app.confirm.take().unwrap();
        assert!(dialog.title.contains("teclado y sin GPS"));
        app.run_confirm(dialog.action);
        assert_eq!(pending(), 0);
        assert!(!app.settings.allow_no_gps_flight);

        key(&mut app, Key::T);
        let dialog = app.confirm.take().unwrap();
        app.snapshot.batt.as_mut().unwrap().soc = 1;
        app.run_confirm(dialog.action);
        assert!(!app.settings.allow_no_gps_flight);
        assert!(app.current_toast().unwrap().0.contains("Batería"));

        app.snapshot.batt.as_mut().unwrap().soc = 64;
        key(&mut app, Key::T);
        let dialog = app.confirm.take().unwrap();
        app.key_axes[1] = 1.0;
        app.run_confirm(dialog.action);
        assert_eq!(pending(), 0);
        assert!(!app.settings.allow_no_gps_flight);

        app.takeoff();
        key(&mut app, Key::T);
        assert_eq!(pending(), 0);
        let dialog = app.confirm.take().unwrap();
        assert!(matches!(
            dialog.action,
            ConfirmAction::Takeoff {
                keyboard_verified: true,
                ..
            }
        ));
        // A click arriving with a modifier cannot approve keyboard control.
        app.keys.modifiers = Modifiers::SHIFT;
        app.run_confirm(dialog.action.clone());
        assert_eq!(pending(), 0);
        assert!(!app.settings.allow_no_gps_flight);
        app.keys.modifiers = Modifiers::NONE;
        app.run_confirm(dialog.action);
        assert!(app.settings.allow_no_gps_flight);
        assert!(matches!(
            shared.controls.lock().unwrap().pending.as_slice(),
            [Action::Takeoff { .. }]
        ));
        key(&mut app, Key::T);
        key(&mut app, Key::Escape);
        assert!(app.confirm.is_none());
        assert_eq!(pending(), 1);
        for (focused, menu, map, active) in [
            (true, false, false, true),
            (false, false, false, false),
            (true, true, false, false),
            (true, false, true, false),
        ] {
            app.keys.focused = focused;
            app.menu_open = menu;
            app.map_studio.open = map;
            app.keys.down.insert(Key::W);
            app.write_keyboard();
            assert_eq!(shared.keyboard.read()[1] != 0.0, active);
        }
    }

    #[test]
    #[ignore = "requires isolated Cometa directories, the RGB model, ORT and FFmpeg with libx265"]
    fn local_hevc_dual_recording_preserves_the_original_and_detects_wildlife() {
        measure_hevc_recording(false);
    }

    #[test]
    #[ignore = "requires isolated Cometa directories, the RGB model, ORT and FFmpeg with libx265"]
    fn local_hevc_dual_recording_with_video_already_flowing() {
        measure_hevc_recording(true);
    }

    fn hevc_test_stream(mut bytes: Vec<u8>, seconds: usize) -> (Vec<u8>, Vec<usize>) {
        let mut offsets: Vec<_> = bytes
            .windows(5)
            .enumerate()
            .filter_map(|(i, v)| (v == [0, 0, 0, 1, 70]).then_some(i))
            .collect();
        assert_eq!(offsets.len(), 80);
        offsets.push(bytes.len());
        if seconds > 4 {
            // Repeat only complete access units. Each cycle needs its own
            // VPS, SPS, PPS and IDR so it can start without old references.
            let first = &bytes[offsets[0]..offsets[1]];
            let has = |kind| {
                first
                    .windows(4)
                    .any(|w| w[..3] == [0, 0, 1] && (w[3] >> 1) & 63 == kind)
            };
            assert!(has(32) && has(33) && has(34) && (has(19) || has(20)));
            for i in 80..seconds * 20 {
                let j = i % 80;
                bytes.extend_from_within(offsets[j]..offsets[j + 1]);
                offsets.push(bytes.len());
            }
        }
        (bytes, offsets)
    }

    #[test]
    fn hevc_test_stream_repeats_byte_exact_full_and_partial_cycles() {
        let mut source = Vec::new();
        for i in 0..80 {
            source.extend([0, 0, 0, 1, 70, 1, i]);
            if i == 0 {
                for kind in [32, 33, 34, 20] {
                    source.extend([0, 0, 1, kind << 1, 1]);
                }
            }
        }
        for seconds in [4, 5, 8, 59, 60] {
            let (bytes, offsets) = hevc_test_stream(source.clone(), seconds);
            assert_eq!(offsets.len(), seconds * 20 + 1);
            assert_eq!(offsets.last(), Some(&bytes.len()));
            let sent = offsets.windows(2).flat_map(|w| &bytes[w[0]..w[1]]);
            assert!(sent.eq(source.iter().cycle().take(bytes.len())));
        }
    }

    fn measure_hevc_recording(warm: bool) {
        use cometa_core::{
            session::{Session, SessionConfig},
            sticks::NullSticks,
        };

        let seconds = std::env::var_os("COMETA_TEST_HEVC_SECONDS")
            .map(|value| {
                value
                    .to_str()
                    .and_then(|s| s.parse::<usize>().ok())
                    .filter(|s| (4..=60).contains(s))
                    .expect("COMETA_TEST_HEVC_SECONDS must be an integer from 4 to 60")
            })
            .unwrap_or(4);
        let prestream_ms = std::env::var_os("COMETA_TEST_PRESTREAM_MS")
            .map(|value| {
                value
                    .to_str()
                    .and_then(|s| s.parse::<u64>().ok())
                    .filter(|&ms| ms <= 5000)
                    .expect("COMETA_TEST_PRESTREAM_MS must be an integer from 0 to 5000")
            })
            .unwrap_or(0);

        // Make one access unit per frame. Never start the radio or network session.
        let source = std::process::Command::new("ffmpeg")
            .args(["-loglevel", "error", "-ss", "11", "-t", "4", "-i"])
            .arg(crate::field::file().unwrap())
            .args([
                "-an",
                "-vf",
                "fps=20,scale=768:432",
                "-c:v",
                "libx265",
                "-preset",
                "ultrafast",
                "-tune",
                "zerolatency",
                "-x265-params",
                "aud=1:bframes=0:keyint=20:log-level=error",
                "-f",
                "hevc",
                "-",
            ])
            .output()
            .unwrap();
        assert!(source.status.success());
        let (bytes, offsets) = hevc_test_stream(source.stdout, seconds);
        let mut app = isolated_app();
        let session = Session::new(SessionConfig::new(
            app.controller.log.clone(),
            Arc::new(NullSticks),
        ));
        let shared = session.shared();
        app.controller.shared = Some(shared.clone());
        app.controller.session = Some(Box::new(session));
        let worker = &shared.worker;
        worker.start();
        if prestream_ms > 0 {
            std::thread::sleep(Duration::from_millis(prestream_ms));
        }
        app.snapshot = cometa_core::demo::demo_snapshot();
        app.snapshot.stage = Stage::Live;
        app.snapshot.method = "test".into();
        app.fps_t0 = Instant::now();
        app.snapshot.osd.as_mut().unwrap().sats = 0;
        app.snapshot.recording = false;
        app.layout.dual = true;
        app.set_vision_models(&[cometa_core::detect::library::RGB.into()]);
        app.request_vision(true);
        assert!(app.settings.detect);

        // Keep the cold control's original one poll per AU. In the warm case
        // an independent 16 ms paint schedule consumes the latest image.
        // Neither path waits for the decoder to finish an individual AU.
        // Exercise a slower display without changing the input cadence.
        let stride: u64 = std::env::var("COMETA_TEST_PAIR_STRIDE")
            .map(|s| s.parse().expect("display stride"))
            .unwrap_or(1);
        assert!((1..=8).contains(&stride));
        let poll_ms = if warm { 16 } else { 50 * stride };
        let feed = |app: &mut CometaApp, units: usize| {
            let previous = app.last_frame_at;
            let mut first = None;
            let start = Instant::now();
            let mut poll_at = start + Duration::from_millis(poll_ms);
            for (i, pair) in offsets.windows(2).take(units).enumerate() {
                // The simulated sensor sample arrives with this access unit.
                // With no radio poll, leaving snapshot_at unset would timestamp
                // it at paint time, 50 ms later in the cold case. That exceeds
                // the 12 ms sample age plus the allowed one-frame skew.
                app.snapshot_at = Some(Instant::now());
                worker.submit(bytes[pair[0]..pair[1]].to_vec());
                let deadline = start + Duration::from_millis(50 * (i as u64 + 1));
                while poll_at <= deadline {
                    std::thread::sleep(poll_at.saturating_duration_since(Instant::now()));
                    app.take_frame();
                    if first.is_none() && app.last_frame_at != previous {
                        // Measure actual UI consumption, not the receive
                        // timestamp carried by the frame.
                        first = Some(start.elapsed().as_millis());
                    }
                    poll_at += Duration::from_millis(poll_ms);
                }
                if warm || stride > 1 {
                    std::thread::sleep(deadline.saturating_duration_since(Instant::now()));
                }
            }
            first
        };
        let warmup_sent = if warm { 20 } else { 0 };
        let warmup_first_ms = if warm {
            // Repeat the first GOP outside REC. The measured stream starts
            // again on its first IDR and contains the same AUs as the cold run.
            let first = feed(&mut app, warmup_sent);
            assert!(
                first.is_some() && app.video_live,
                "no live image in warm-up GOP"
            );
            first
        } else {
            // The cold control deliberately records before the first image.
            app.video_live = true;
            None
        };
        let stats = &worker.stats;
        let counters = || {
            [
                stats.frames_decoded.load(Ordering::Relaxed),
                stats.decode_errors.load(Ordering::Relaxed),
                stats.corrupt_frames.load(Ordering::Relaxed),
                worker.queue_drops.load(Ordering::Relaxed),
                worker.rec_drops.load(Ordering::Relaxed),
                stats.frames_replaced.load(Ordering::Relaxed),
                stats.skipped_until_irap.load(Ordering::Relaxed),
                stats.frames_gpu.load(Ordering::Relaxed),
            ]
        };
        app.toggle_record();
        let original = app.recorder.native.clone().unwrap();
        // REC must accept the first HEVC access unit immediately, including
        // parameter sets and the keyframe. Never wait for the disk worker.
        assert!(worker.recording.load(Ordering::SeqCst));
        let before = counters();
        let [decoded, _, _, dropped, _, _, skipped, _] = before;
        let warmup_unaccounted = (warmup_sent as u64).saturating_sub(decoded + dropped + skipped);
        let sent = offsets.len() - 1;
        assert_eq!(sent, seconds * 20);
        let started = Instant::now();
        let first_image_ms = feed(&mut app, sent);
        let elapsed_ms = started.elapsed().as_millis();
        // Snapshot at stop, before closing the original or waiting for the
        // paired encoder. Frames decoded after the cutoff did not reach REC.
        let after = counters();
        let hw_mode = stats.hw_mode.load(Ordering::Relaxed);
        let [frames_decoded, decode_errors, corrupt_frames, queue_drops, rec_drops, frames_replaced, skipped_until_irap, frames_gpu] =
            std::array::from_fn(|i| after[i].saturating_sub(before[i]));
        app.toggle_record();
        assert!(!app.recorder.active() && app.controller.record_path.is_none());
        // These deadlines only cover finalization, never the timed stream.
        assert!(worker.wait_rec_closed(Duration::from_secs(3)));
        assert_eq!(
            std::fs::read(original).unwrap().as_slice(),
            bytes.as_slice()
        );
        let wait = Instant::now();
        let (pair, lost) = loop {
            if let Some(result) = app.recorder.poll() {
                break result.unwrap();
            }
            assert!(wait.elapsed().as_secs() < 8);
            std::thread::sleep(Duration::from_millis(5));
        };
        worker.stop();
        app.controller.shutdown();
        let meta = std::fs::read_to_string(pair.join("timeline.jsonl")).unwrap();
        let lines: Vec<serde_json::Value> = meta
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        let marked = lines
            .iter()
            .filter(|s| {
                s["marks"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|m| m["label"] == "animal")
            })
            .count();
        assert!(lines
            .windows(2)
            .all(|pair| pair[0]["pts_ms"].as_i64() < pair[1]["pts_ms"].as_i64()));
        let mut recovered = 0;
        for row in lines
            .iter()
            .filter(|row| row["recovered_without_snapshot"] == true)
        {
            assert!(row["battery"].is_null() && row["altitude_m"].is_null());
            assert_eq!(row["hud"], false);
            assert!(row["marks"].as_array().unwrap().is_empty());
            assert!(row["models"].as_array().unwrap().is_empty());
            recovered += 1;
        }
        let report = serde_json::json!({
            "recovered_without_snapshot": recovered,
            "case": if warm { "warm" } else { "cold" },
            "seconds": seconds,
            "elapsed_ms": elapsed_ms,
            "sent": sent,
            "prestream_ms": prestream_ms,
            "poll_ms": poll_ms,
            "warmup_sent": warmup_sent,
            "warmup_unaccounted": warmup_unaccounted,
            "frames_decoded": frames_decoded,
            "frames_gpu": frames_gpu,
            "decode_errors": decode_errors,
            "corrupt_frames": corrupt_frames,
            "queue_drops": queue_drops,
            "rec_drops": rec_drops,
            "frames_replaced": frames_replaced,
            "skipped_until_irap": skipped_until_irap,
            "hw_mode": hw_mode,
            "first_image_ms": first_image_ms,
            "first_stream_image_ms": warmup_first_ms.or(first_image_ms),
            "recorded_pairs": lines.len(),
            "recorder_drops": lost,
            "original_bytes": bytes.len(),
            "marked": marked
        });
        // libtest can leave "test … " on stdout without a trailing newline.
        println!("\nCOMETA_HEVC {report}");
        if !warm && stride == 2 {
            assert!(recovered > 0);
            assert_eq!(lines.len(), sent);
        }
        assert!(marked > 0 && lines.len() > 10);
        assert!(lines
            .iter()
            .all(|s| s["source"] == "TEST" && s["gps_lat_lon"].is_null()));
        assert!(pair.join("clean.mp4").is_file() && pair.join("hud.mp4").is_file());
    }

    #[test]
    fn with_the_menu_open_l_still_lands_but_t_and_tab_do_nothing() {
        let mut app = isolated_app();
        app.toggle_demo();
        let sim = |app: &CometaApp| {
            let d = app.demo.as_ref().expect("la demo no arrancó");
            (d.sim.engaged(), d.sim.sport, d.sim.phase())
        };
        let (_, sport, phase) = sim(&app);
        assert_eq!(phase, cometa_core::demo_sim::Phase::Flying);
        app.menu_open = true;
        let toasts = app.toasts.len();
        key(&mut app, Key::T);
        key(&mut app, Key::Tab);
        assert_eq!(sim(&app), (false, sport, phase));
        assert_eq!(app.toasts.len(), toasts);
        key(&mut app, Key::L);
        assert_eq!(sim(&app).2, cometa_core::demo_sim::Phase::Landing);

        // Con el menú cerrado las mismas teclas sí llegan: la prueba no pasa en vacío.
        key(&mut app, Key::M);
        assert!(!app.menu_open);
        key(&mut app, Key::Tab);
        assert_eq!(sim(&app).1, !sport);
        let toasts = app.toasts.len();
        key(&mut app, Key::T);
        assert!(app.toasts.len() > toasts || app.confirm.is_some());
    }

    #[test]
    fn from_home_to_field_and_back_without_opening_a_link() {
        let mut app = isolated_app();
        assert!(app.dry && app.demo.is_none());
        key(&mut app, Key::F8);
        assert!(!app.immersive);
        app.auto_connect = Some(AutoConnect::Udp);
        key(&mut app, Key::F9);
        assert!(app.demo.is_none());
        app.auto_connect = None;
        key(&mut app, Key::F9);
        assert!(app.demo.is_some());
        app.connect(ConnectKind::Udp);
        app.toggle_capture("no-device".into(), true);
        assert!(app.capture.is_none() && app.controller.idle_for_demo());

        let start = Instant::now();
        while !app.video_live && start.elapsed() < Duration::from_secs(20) {
            app.take_frame();
            std::thread::sleep(Duration::from_millis(12));
        }
        // 20 s y no 8: el primer fotograma de la demo monta el mundo 3D y la
        // ortofoto; en el CI de Windows (más lento que un Mac) 8 s iba justo.
        eprintln!("demo CPU ready after {:?}", start.elapsed());
        assert!(
            app.video_live && app.shown.is_some(),
            "el primer fotograma de la demo no llegó a tiempo (video_live={}, shown={:?})",
            app.video_live,
            app.shown
        );
        for fullscreen in [false, true] {
            app.fullscreen = fullscreen;
            key(&mut app, Key::F8);
            assert!(app.immersive && app.fullscreen);
            key(&mut app, Key::F7);
            assert!(app.menu_open && app.menu_tab == Tab::Settings);
            key(&mut app, Key::Escape);
            assert!(app.immersive && !app.menu_open);
            key(&mut app, Key::Escape);
            assert!(!app.immersive && app.fullscreen == fullscreen);
        }
        key(&mut app, Key::F2);
        assert!(app.menu_open && app.menu_tab == Tab::Fauna);
        key(&mut app, Key::F9);
        assert!(app.demo.is_none() && app.dry && app.controller.idle_for_demo());
        assert!(!app.video_live && app.shown.is_none() && app.last_rgb.is_none());
        assert!(app.snapshot.dry && app.banner_stage == "idle");
    }

    /// Crea una app aislada en un directorio temporal propio (sin depender de
    /// COMETA_HOME ni tocar ajustes reales) y entra en la demo.
    pub(crate) fn demo_app(tag: &str) -> (CometaApp, PathBuf) {
        let dir = std::env::temp_dir().join(format!("cometa-e1-{}-{tag}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let settings_path = dir.join("settings-demo.json");
        let settings = Settings {
            check_updates: false,
            detect: false,
            pilot_gnss_port: String::new(),
            pilot_windows_location: false,
            pilot_ip_location: false,
            ..Default::default()
        };
        settings.save(&settings_path).unwrap();
        let mut app = CometaApp::new(AppOptions {
            args: Args::default(),
            settings,
            controller: Controller::new(Arc::new(cometa_core::session::LogSink::new(&dir))),
            settings_path,
            settings_lost: false,
            demo_close_s: None,
        });
        app.auto_connect = None;
        app.keys.focused = true;
        key(&mut app, Key::F9);
        assert!(app.demo.is_some(), "F9 entra en la demo");
        (app, dir)
    }

    #[test]
    fn pad_check_requires_neutral_before_and_after_full_travel() {
        let mut check = PadCheck::default();
        let neutral = pad_reading(None, 0., 0);
        let full = GamepadReading {
            lx: 1.,
            ly: 1.,
            rx: 1.,
            ry: 1.,
            lt: 1.,
            rt: 1.,
            buttons: 0xf3ff,
            ..neutral
        };
        check.observe(full);
        assert_eq!(check.axes, 0);
        check.observe(neutral);
        check.observe(full);
        check.observe(GamepadReading {
            lx: -1.,
            ly: -1.,
            rx: -1.,
            ry: -1.,
            ..neutral
        });
        assert!(!check.complete());
        check.observe(neutral);
        assert!(check.complete());
    }

    fn pad_reading(slot: Option<u8>, ly: f64, buttons: u16) -> GamepadReading {
        GamepadReading {
            lx: 0.0,
            ly,
            rx: 0.0,
            ry: 0.0,
            lt: 0.0,
            rt: 0.0,
            buttons,
            packet: 1,
            slot,
        }
    }

    fn run_escape(app: &mut CometaApp) -> bool {
        key(app, Key::Escape);
        std::mem::take(&mut app.leaving)
    }

    #[test]
    fn escape_in_the_demo_pauses_instead_of_closing_cometa() {
        let (mut app, _dir) = demo_app("esc");
        assert!(!run_escape(&mut app), "Esc no cierra Cometa en la demo");
        assert!(app.demo_paused, "Esc abre la Pausa");
        assert!(!app.watched(), "en Pausa la pantalla puede apagarse");
        assert!(app.demo.is_some(), "la demo sigue abierta");
        // En F8 con la Pausa abierta, Esc cierra primero la Pausa.
        app.immersive = true;
        assert!(!run_escape(&mut app));
        assert!(!app.demo_paused, "Esc cierra Pausa antes que F8");
        assert!(app.watched(), "volando, no");
        assert!(app.immersive);
        // At the start there is nothing to go back to.
        key(&mut app, Key::F9);
        assert!(app.demo.is_none() && app.at_start());
        assert!(!run_escape(&mut app) && !app.menu_open);
        // On the ground with a link, back is the menu, and back again the cockpit.
        app.snapshot.stage = Stage::Live;
        assert!(!run_escape(&mut app));
        assert!(app.menu_open && app.menu_tab == Tab::Connection);
        assert!(!run_escape(&mut app) && !app.menu_open);
    }

    #[test]
    fn paused_simulator_keeps_keyboard_shortcuts_out_of_the_cockpit() {
        let (mut app, _dir) = demo_app("pause-keys");
        let sim = &app.demo.as_ref().unwrap().sim;
        let (phase, sport, hud) = (sim.phase(), sim.sport, app.settings.hud);
        app.f_hold = Some(Instant::now() - Duration::from_secs(2));
        key(&mut app, Key::Escape);
        app.tick_force_hold();
        assert!(app.f_hold.is_none());
        for k in [Key::Tab, Key::L, Key::T, Key::H, Key::F8, Key::F10] {
            key(&mut app, k);
        }
        press(&mut app, Key::E, Modifiers::SHIFT);
        press(&mut app, Key::M, Modifiers::SHIFT);
        let sim = &app.demo.as_ref().unwrap().sim;
        assert_eq!(
            (sim.phase(), sim.sport, app.settings.hud),
            (phase, sport, hud)
        );
        assert!(app.demo_paused && !app.menu_open && !app.map_studio.open && !app.immersive);
        assert_eq!(app.key_axes, [0.0; 5]);
        key(&mut app, Key::Escape);
        assert!(!app.demo_paused);
        key(&mut app, Key::Escape);
        key(&mut app, Key::F9);
        assert!(app.demo.is_none());
    }

    #[test]
    fn mavlink_keeps_safe_mode_when_the_ui_requests_control() {
        let mut app = isolated_app();
        assert!(app.dry, "SEGURO es el arranque");
        app.snapshot.method = "mavlink".into();
        app.request_dry(false);
        assert!(app.dry && app.snapshot.dry);
        let why = app
            .mavlink_leave_block()
            .expect("sin vehículo no sale de SEGURO");
        assert!(app
            .current_toast()
            .is_some_and(|(text, _)| text == why.message()));
    }

    #[test]
    fn settings_that_could_not_be_read_are_told_once() {
        let mut app = isolated_app();
        app.tell_lost_settings();
        assert!(app.toasts.is_empty());
        app.settings_lost = true;
        app.tell_lost_settings();
        // A page that starts again does not say it twice.
        app.tell_lost_settings();
        assert_eq!(app.toasts.len(), 1);
        let (text, tone) = app.current_toast().unwrap();
        assert!(text.starts_with("No se pudieron leer los ajustes · "));
        assert_eq!(tone, Tone::Danger);
    }

    #[test]
    fn a_mavlink_pilot_is_told_what_the_autopilot_says_and_what_the_safe_does() {
        let mut app = isolated_app();
        app.snapshot = cometa_core::demo::demo_snapshot();
        app.snapshot.method = "mavlink".into();
        let at = Instant::now();
        let warning = |secs| Some(("Radio Failsafe".to_string(), at + Duration::from_secs(secs)));
        let said = |app: &CometaApp| {
            let toasts = app.toasts.iter();
            toasts
                .filter(|toast| toast.text == "El autopiloto avisa · Radio Failsafe")
                .count()
        };
        app.snapshot.fc_warning = warning(0);
        app.tell_autopilot_warning(None);
        assert_eq!(said(&app), 1);
        app.toasts.clear();
        // It repeats itself every few seconds.
        app.snapshot.fc_warning = warning(5);
        app.tell_autopilot_warning(warning(0));
        assert_eq!(said(&app), 0);
        app.snapshot.fc_warning = warning(40);
        app.tell_autopilot_warning(warning(5));
        assert_eq!(said(&app), 1);

        for (method, start) in [("ble", "El dron recibe"), ("mavlink", "Cometa deja de")] {
            app.snapshot.method = method.into();
            app.confirm = None;
            app.dry = false;
            app.request_dry(true);
            let text = &app.confirm.as_ref().unwrap().text;
            assert!(text.starts_with(start), "{text}");
        }
    }

    struct RejectTakeoff {
        inner: Box<dyn cometa_core::driver::DriverSession>,
        takeoff: std::sync::Arc<std::sync::atomic::AtomicUsize>,
    }

    impl cometa_core::driver::DriverSession for RejectTakeoff {
        fn snapshot(&self) -> cometa_core::session::Snapshot {
            self.inner.snapshot()
        }
        fn shared(&self) -> std::sync::Arc<cometa_core::session::Shared> {
            self.inner.shared()
        }
        fn start(&mut self) {
            self.inner.start();
        }
        fn stop(&mut self) {
            self.inner.stop();
        }
        fn is_running(&self) -> bool {
            self.inner.is_running()
        }
        fn request_takeoff(&self) -> bool {
            self.takeoff
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            false
        }
        fn set_dry(&self, dry: bool) {
            self.inner.set_dry(dry);
        }
    }

    /// The driver keeps a new stick mode for later while it flies: it has to be told
    /// again when the controls are enabled, or the drone obeys the old one.
    #[test]
    fn a_stick_mode_changed_in_flight_reaches_mavlink_on_enabling() {
        use cometa_core::drivers::mavlink::MavlinkSession;
        let mut app = isolated_app();
        let cfg = cometa_core::session::SessionConfig::new(
            app.controller.log.clone(),
            std::sync::Arc::new(cometa_core::sticks::NullSticks),
        );
        let session = MavlinkSession::new("udpin:127.0.0.1:0".into(), cfg);
        app.controller.session = Some(Box::new(session));
        app.snapshot.method = "mavlink".into();
        app.settings.mode = 2;
        app.set_dry(false);
        app.edit_settings(|s| {
            s.mode = 1;
            s.invert_yaw = true;
        });
        let given = |app: &CometaApp| {
            let shared = app.controller.session.as_ref().unwrap().shared();
            let controls = shared.controls.lock().unwrap();
            (controls.control_mode, controls.invert[1])
        };
        assert_eq!(given(&app), (2, false));
        app.set_dry(true);
        app.set_dry(false);
        assert_eq!(given(&app), (1, true));
    }

    struct ReportsSafe(Box<dyn cometa_core::driver::DriverSession>);

    impl cometa_core::driver::DriverSession for ReportsSafe {
        fn snapshot(&self) -> cometa_core::session::Snapshot {
            cometa_core::session::Snapshot {
                method: "mavlink".into(),
                stage: cometa_core::session::Stage::Connecting,
                dry: true,
                ..Default::default()
            }
        }
        fn shared(&self) -> std::sync::Arc<cometa_core::session::Shared> {
            self.0.shared()
        }
        fn start(&mut self) {}
        fn stop(&mut self) {}
        fn is_running(&self) -> bool {
            true
        }
        fn request_takeoff(&self) -> bool {
            false
        }
        fn request_confirmed_neo_takeoff(&self, _: bool, _: bool) -> bool {
            false
        }
        fn set_dry(&self, _: bool) {}
    }

    #[test]
    fn mavlink_screen_follows_a_driver_that_fell_back_to_safe() {
        let mut app = isolated_app();
        let cfg = cometa_core::session::SessionConfig::new(
            app.controller.log.clone(),
            std::sync::Arc::new(cometa_core::sticks::NullSticks),
        );
        let inner =
            cometa_core::driver::DroneDriver::session(&cometa_core::drivers::TestDriver, cfg);
        app.controller.session = Some(Box::new(ReportsSafe(inner)));
        app.dry = false;
        app.pre_frame();
        assert!(app.dry, "ARMADO on screen with the driver in SAFE");
    }

    #[test]
    fn flight_history_follows_the_pack_at_takeoff_only() {
        for selected in [true, false] {
            let mut app = isolated_app();
            live_vehicle(&mut app, "mock", true);
            app.batteries = Default::default();
            let a = app.batteries.add_pack("A", 2, 900);
            let b = app.batteries.add_pack("B", 4, 900);
            if !selected {
                app.batteries.active_id = None;
            }
            app.dry = false;
            app.snapshot.dry = false;
            app.snapshot.flew_this_session = true;
            app.snapshot.batt.as_mut().unwrap().voltage_mv = 7400;
            app.snapshot.battery_age_s = Some(0.01);
            assert!(!app.tick_flight_alerts_and_batteries());
            assert!(app.real_flight_started.is_some());
            app.real_flight_started = Some(Instant::now() - Duration::from_secs(8));
            for (cmd, id) in [("battery.use", &b), ("battery.remove", &a)] {
                (super::settings::ZONE.command)(
                    &mut app,
                    cmd,
                    &crate::bridge::Args::of(serde_json::json!({"id":id})),
                )
                .unwrap();
            }
            assert_eq!(app.batteries.packs.len(), 2);
            assert_eq!(app.batteries.active_id.as_ref(), selected.then_some(&a));
            // Even an out-of-band edit cannot transfer a cycle or its cell count.
            app.batteries.active_id = Some(b);
            app.snapshot.battery_age_s = Some(5.);
            app.snapshot.batt.as_mut().unwrap().voltage_mv = 6400;
            assert!(!app.tick_flight_alerts_and_batteries());
            app.snapshot.flew_this_session = false;
            assert_eq!(app.tick_flight_alerts_and_batteries(), selected);
            assert!(!app.tick_flight_alerts_and_batteries());
            assert_eq!(app.batteries.packs[0].cycles, if selected { 1 } else { 0 });
            assert_eq!(app.batteries.packs[0].min_cell_mv, selected.then_some(3700));
            assert_eq!(app.batteries.packs[1].cycles, 0);
            assert!(app.flight_pack.is_none());
        }
    }

    fn live_vehicle(app: &mut CometaApp, endpoint: &str, commands: bool) {
        app.mavlink_endpoint = endpoint.into();
        app.snapshot = cometa_core::demo::demo_snapshot();
        app.snapshot.method = "mavlink".into();
        app.snapshot.dry = true;
        app.snapshot.serial_hex = "sys1".into();
        app.dry = true;
        app.snapshot.link_health = Some(cometa_core::link_health::LinkHealth::evaluate(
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
        if let Some(osd) = app.snapshot.osd.as_mut() {
            osd.motor_on = false;
            osd.in_air = false;
            osd.on_ground = true;
        }
        app.controller.link_capabilities = cometa_core::driver::Capabilities {
            telemetry: true,
            sticks: true,
            commands,
            ..cometa_core::driver::Capabilities::default()
        };
    }

    #[test]
    fn explicit_safe_release_needs_profile_telemetry_and_does_not_arm() {
        use std::sync::atomic::Ordering;
        let mut app = isolated_app();
        let endpoint = cometa_core::drivers::mavlink::dronebridge_preset("10.0.0.8");
        assert_eq!(endpoint, "udpout:10.0.0.8:14550");
        live_vehicle(&mut app, "udpout:10.0.0.8:14551", true);
        app.request_dry(false);
        assert!(app.dry, "puerto distinto de 14550 no es el preset");

        live_vehicle(&mut app, &endpoint, true);
        app.snapshot.osd = None;
        app.request_dry(false);
        assert!(app.dry, "sin vehículo sigue en SEGURO");

        live_vehicle(&mut app, &endpoint, true);
        app.controller.link_capabilities.sticks = false;
        app.request_dry(false);
        assert!(app.dry, "sin capability de sticks no hay mando");

        live_vehicle(&mut app, &endpoint, false);
        let takeoff = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let cfg = cometa_core::session::SessionConfig::new(
            app.controller.log.clone(),
            std::sync::Arc::new(cometa_core::sticks::NullSticks),
        );
        let inner =
            cometa_core::driver::DroneDriver::session(&cometa_core::drivers::TestDriver, cfg);
        app.controller.session = Some(Box::new(RejectTakeoff {
            inner,
            takeoff: takeoff.clone(),
        }));
        app.request_dry(false);
        assert!(!app.dry && !app.snapshot.dry);
        assert!(
            app.snapshot.awaiting_neutral,
            "el neutro de 0,25 s queda visible"
        );
        assert_eq!(takeoff.load(Ordering::SeqCst), 0);
        let pending =
            cometa_core::sync::lock(&app.controller.session.as_ref().unwrap().shared().controls)
                .pending
                .len();
        assert_eq!(pending, 0, "salir de SEGURO no encola arm ni despegue");
        app.takeoff();
        assert_eq!(
            takeoff.load(Ordering::SeqCst),
            0,
            "sin commands no hay despegue"
        );
        assert!(app
            .current_toast()
            .is_some_and(|(text, _)| text.contains("despegar")));

        app.controller.link_capabilities.commands = true;
        app.keys.focused = true;
        app.takeoff();
        assert_eq!(
            takeoff.load(Ordering::SeqCst),
            0,
            "el neutro bloquea el despegue antes de llamar al mock"
        );
        assert_eq!(app.controller.request_takeoff(), Some(false));
        assert_eq!(takeoff.load(Ordering::SeqCst), 1);

        // With the keyboard it asks first, and a click alone does not prove it answers.
        app.snapshot.awaiting_neutral = false;
        app.snapshot.input_source = cometa_core::settings::InputSource::Keyboard;
        for (proved, takeoffs) in [(false, 1), (true, 2)] {
            app.takeoff();
            if proved {
                key(&mut app, Key::T);
            }
            let ask = app.confirm.take().unwrap();
            assert_eq!(ask.title, "¿Despegar con teclado?");
            app.run_confirm(ask.action);
            assert_eq!(takeoff.load(Ordering::SeqCst), takeoffs);
        }
    }

    #[test]
    fn mavlink_endpoint_is_remembered_only_once_telemetry_arrives() {
        let mut app = isolated_app();
        let before = app.settings.mavlink_endpoint.clone();
        app.pending_mavlink = Some("udpout:10.9.9.9:14550".into());
        app.snapshot.method = "mavlink".into();
        app.snapshot.stage = Stage::Connecting;
        app.remember_live_mavlink();
        assert_eq!(app.settings.mavlink_endpoint, before);
        app.snapshot.stage = Stage::Live;
        app.remember_live_mavlink();
        assert_eq!(app.settings.mavlink_endpoint, "udpout:10.9.9.9:14550");
        assert!(app.pending_mavlink.is_none());
    }

    #[test]
    fn f1_only_opens_the_page_even_after_a_dji_session() {
        let mut app = isolated_app();
        app.settings.last_transport = "ble".into();
        key(&mut app, Key::F1);
        assert!(app.menu_open && app.menu_tab == Tab::Connection);
        assert!(app.controller.last_connect_kind.is_none() && !app.controller.busy());
        app.show_betafpv_equipment();
        key(&mut app, Key::F1);
        assert!(app.menu_open && app.menu_tab == Tab::Connection);
        assert!(app.controller.last_connect_kind.is_none() && app.capture.is_none());
    }

    #[test]
    fn the_demo_does_not_write_view_settings_to_disk() {
        let (mut app, dir) = demo_app("disk");
        let path = app.settings_path.clone();
        let before = std::fs::read(&path).unwrap();
        let alt = app.settings.geofence_alt_m;
        let hud = app.settings.hud;
        app.edit_settings(|s| s.geofence_alt_m = alt + 11.0);
        app.edit_settings(|s| s.hud = !hud);
        assert_eq!(std::fs::read(&path).unwrap(), before, "nada a disco");
        assert_eq!(app.settings.geofence_alt_m, alt + 11.0, "en memoria sí");
        // Al salir, los ajustes reales vuelven tal como estaban y vuelve a SEGURO.
        key(&mut app, Key::F9);
        assert!(app.demo.is_none());
        assert!(app.dry);
        assert_eq!(app.settings.geofence_alt_m, alt);
        assert_eq!(app.settings.hud, hud);
        assert_eq!(std::fs::read(&path).unwrap(), before);

        // También cuando se arranca directamente con --demo.
        let cli_settings_path = dir.join("settings-cli-demo.json");
        let cli_settings = Settings {
            check_updates: false,
            detect: false,
            geofence_alt_m: 55.0,
            pilot_gnss_port: String::new(),
            pilot_windows_location: false,
            pilot_ip_location: false,
            ..Default::default()
        };
        cli_settings.save(&cli_settings_path).unwrap();
        let cli_before = std::fs::read(&cli_settings_path).unwrap();
        let cli_args = Args {
            demo: true,
            ..Default::default()
        };
        let mut cli_app = CometaApp::new(AppOptions {
            args: cli_args,
            settings: cli_settings,
            controller: Controller::new(Arc::new(cometa_core::session::LogSink::new(&dir))),
            settings_path: cli_settings_path.clone(),
            settings_lost: false,
            demo_close_s: None,
        });
        cli_app.keys.focused = true;
        cli_app.edit_settings(|s| s.geofence_alt_m = 90.0);
        assert_eq!(std::fs::read(&cli_settings_path).unwrap(), cli_before);
        key(&mut cli_app, Key::F9);
        assert!(cli_app.demo.is_none());
        assert_eq!(cli_app.settings.geofence_alt_m, 55.0);
        assert_eq!(std::fs::read(&cli_settings_path).unwrap(), cli_before);
    }

    #[test]
    fn pause_and_clips_stop_the_simulation_and_neutral_holds_sticks() {
        let (mut app, dir) = demo_app("clips");
        let first = app.demo.as_ref().unwrap().sim.pose();
        // Con la pausa abierta la simulación no avanza aunque haya sticks.
        app.demo_paused = true;
        app.key_axes = [0.9, 0.9, 0.0, 0.9, 0.0];
        app.pad_reading = None;
        std::thread::sleep(Duration::from_millis(30));
        app.tick_demo();
        let held = app.demo.as_ref().unwrap().sim.pose();
        assert_eq!(held.up, first.up, "pausada no se mueve");
        assert_eq!(held.time, first.time);
        app.demo_paused = false;
        // Al volver, los sticks siguen empujados: se ignoran hasta soltarlos.
        std::thread::sleep(Duration::from_millis(30));
        app.tick_demo();
        assert_eq!(
            app.demo.as_ref().unwrap().sim.pose().time,
            held.time,
            "un stick que no se soltó no cuenta"
        );
        app.key_axes = [0.0; 5];
        std::thread::sleep(Duration::from_millis(30));
        app.tick_demo();
        app.key_axes = [0.0, 0.9, 0.0, 0.9, 0.0];
        std::thread::sleep(Duration::from_millis(30));
        app.tick_demo();
        let moved = app.demo.as_ref().unwrap().sim.pose();
        assert!(moved.time > held.time, "al soltar y repetir vuelve a volar");

        // Menú abierto, pérdida de foco o cambio de mando: sticks a neutro hasta centrar.
        app.menu_open = true;
        app.key_axes = [0.0, 1.0, 0.0, 1.0, 0.0];
        std::thread::sleep(Duration::from_millis(25));
        app.tick_demo();
        assert!(app.sticks_hold, "menú retiene los sticks");
        app.menu_open = false;
        std::thread::sleep(Duration::from_millis(25));
        app.tick_demo();
        assert!(app.sticks_hold, "sigue retenido hasta soltar");
        app.key_axes = [0.0; 5];
        std::thread::sleep(Duration::from_millis(25));
        app.tick_demo();
        assert!(!app.sticks_hold, "centrado libera");

        // Pérdida de foco también retiene.
        app.keys.focused = false;
        app.key_axes = [0.0, 0.8, 0.0, 0.0, 0.0];
        std::thread::sleep(Duration::from_millis(25));
        app.tick_demo();
        assert!(app.sticks_hold);
        app.keys.focused = true;
        app.key_axes = [0.0; 5];
        std::thread::sleep(Duration::from_millis(25));
        app.tick_demo();
        assert!(!app.sticks_hold);

        // Cambio o desconexión de mando fuerza neutro hasta soltar.
        let pad0 = pad_reading(Some(0), 0.8, 0);
        app.apply_pad_reading(Some(pad0), false);
        assert!(app.sticks_hold, "nuevo mando retiene si no está centrado");
        std::thread::sleep(Duration::from_millis(25));
        app.tick_demo();
        assert!(
            app.sticks_hold,
            "mantiene neutro mientras el stick no vuelve"
        );
        let pad0_idle = pad_reading(Some(0), 0.0, 0);
        app.apply_pad_reading(Some(pad0_idle), false);
        std::thread::sleep(Duration::from_millis(25));
        app.tick_demo();
        assert!(!app.sticks_hold);
        // Desconexión con teclado empujado retiene hasta soltar.
        app.key_axes = [0.0, 0.8, 0.0, 0.0, 0.0];
        app.apply_pad_reading(None, false);
        assert!(app.sticks_hold);
        std::thread::sleep(Duration::from_millis(25));
        app.tick_demo();
        assert!(app.sticks_hold);

        // Un clip deja la simulación helada: su reloj es el del reproductor.
        app.key_axes = [0.0; 5];
        app.set_demo_video(dir.join("no-es-un-video.mp4").display().to_string());
        let before = app.demo.as_ref().unwrap().sim.pose();
        std::thread::sleep(Duration::from_millis(30));
        app.tick_demo();
        let after = app.demo.as_ref().unwrap().sim.pose();
        assert_eq!(after.e, before.e);
        assert_eq!(after.time, before.time);
    }

    #[test]
    fn network_diagnostics_export_only_typed_video_counters() {
        let mut app = isolated_app();
        let worker = attach_camera(&mut app);
        app.snapshot.method = "wifi".into();
        app.snapshot.video_packets = 0;
        assert!(app.hevc_drops().is_none());
        app.snapshot.video_packets = 1;
        worker.rec_drops.store(1, Ordering::Relaxed);
        worker.queue_drops.store(2, Ordering::Relaxed);
        worker.stats.skipped_until_irap.store(3, Ordering::Relaxed);
        worker.stats.frames_replaced.store(4, Ordering::Relaxed);
        worker.stats.corrupt_frames.store(5, Ordering::Relaxed);
        worker.stats.frames_gpu.store(6, Ordering::Relaxed);
        *lock(&worker.stats.last_error) = "PRIVATE-DECODER-ERROR".into();
        let report = app.diagnostics_text();
        assert!(report.contains("hevc_session: original_rec_drops=1 queue_drops=2 skipped_until_irap=3 replaced_before_ui=4 corrupt=5 frames_gpu=6"));
        assert!(!report.contains("PRIVATE-DECODER-ERROR"));
        app.snapshot.method = "demo".into();
        assert!(!app.diagnostics_text().contains("hevc_session:"));
    }

    #[test]
    fn public_diagnostics_keep_stages_without_free_text() {
        let (mut app, _) = demo_app("diagnostics");
        let private =
            "PRIVATE-NAME (12345678-1234-1234-1234-123456789abc) SSID=Home 192.0.2.1 /Users/pilot API_KEY=sk-secret-123 rtms://user:pass@example.test/live";
        app.banner_text = private.into();
        app.snapshot.status_text = private.into();
        app.snapshot.serial_hex = private.into();
        app.log_lines.push(LogLine {
            seq: 42,
            level: Level::Info,
            stamp: private.into(),
            text: format!("[ble_connect] {private}"),
        });
        app.log_lines.push(LogLine {
            seq: 43,
            level: Level::Info,
            stamp: private.into(),
            text: format!("[{private}] data"),
        });
        let result = app.diagnostics_text();
        assert!(result.contains("#42 INFO ble_connect"));
        for value in [
            "PRIVATE-NAME",
            "12345678",
            "Home",
            "192.0.2.1",
            "pilot",
            "sk-secret-123",
            "rtms://",
            "example.test",
            "#43",
        ] {
            assert!(!result.contains(value), "{result}");
        }
    }

    #[test]
    fn inspection_blocks_new_arming_and_stale_dialogs_but_never_disarming() {
        let mut app = isolated_app();
        live_vehicle(&mut app, "mock", false);
        app.snapshot.method = "crsf".into();
        app.snapshot.stage = Stage::Live;
        app.snapshot.fc_mode = Some("ANGL*".into());
        app.keys.focused = true;
        assert!(app.elrs_ready() && app.dry);
        for from_disk in [false, true] {
            app.batteries.inspect_elrs = from_disk;
            app.snapshot.crsf_power.inspect = !from_disk;
            assert_eq!(
                app.elrs_enable_block(),
                Some(t("Revisa los motores antes de volver a armar"))
            );
            app.ask_elrs(true);
            assert!(app.confirm.is_none());
            app.run_confirm(ConfirmAction::ChangeElrsControl { enable: true });
            assert!(app.dry);
            app.run_confirm(ConfirmAction::InspectElrs);
            assert!(app.inspection_needed());
        }
        app.snapshot.dry = false;
        app.dry = false;
        app.run_confirm(ConfirmAction::ChangeElrsControl { enable: false });
        assert!(app.dry);
    }

    #[test]
    fn what_keeps_betaflight_from_arming_is_told() {
        let mut app = isolated_app();
        live_vehicle(&mut app, "mock", false);
        app.snapshot.method = "crsf".into();
        app.snapshot.stage = Stage::Live;
        for (mode, why) in [
            ("ANGL!", "Betaflight no deja armar"),
            ("ACRO?", "Aún sin rescate por GPS"),
            ("WAIT*", "Sin posición GPS · Cometa no arma"),
            ("RTH*", "Cometa no arma en este modo"),
        ] {
            app.snapshot.fc_mode = Some(mode.into());
            let said = app.elrs_enable_block().unwrap();
            assert!(said.starts_with(why), "{mode}: {said}");
        }
        // With no report there is nothing to explain, only that it is unknown.
        app.snapshot.fc_mode = None;
        assert_eq!(app.elrs_enable_block(), Some("Sin confirmar"));
    }

    /// Arm, land hard, look at the motors and arm again without unplugging the pack.
    #[test]
    fn one_charge_is_followed_across_arms_and_ends_with_the_pack() {
        use cometa_core::batteries::{BatteryStore, Charge};
        let mut app = isolated_app();
        live_vehicle(&mut app, "mock", false);
        app.snapshot.method = "crsf".into();
        app.snapshot.stage = Stage::Live;
        app.batteries = BatteryStore::default();
        app.batteries.add_pack("A", 1, 680);
        app.batteries.add_pack("B", 1, 680);
        app.batteries.packs[0].mark_charge(Charge::Full);
        let start = Instant::now();
        let feed = |app: &mut CometaApp, ms: u64, armed: bool, ma: i32, mah: u32| {
            let s = &mut app.snapshot;
            s.dry = !armed;
            s.fc_mode = Some(if armed { "ANGL" } else { "ANGL*" }.into());
            s.crsf_gas.confirmed = armed;
            s.last_sticks[2] = cometa_core::crsf::axis_to_channel(if armed { 0. } else { -1. });
            let batt = s.batt.as_mut().unwrap();
            (batt.voltage_mv, batt.current_ma) = (4100, ma);
            s.crsf_power.at = Some(start + Duration::from_millis(ms));
            s.crsf_power.drawn_mah = Some(mah);
            app.tick_power()
        };
        assert!(!feed(&mut app, 0, false, 400, 3));
        assert_eq!(app.fuel_at(app.snapshot.crsf_power.at.unwrap()), None);
        assert_eq!(app.armed_s(), None);
        // Written on arming, so a crash in flight cannot leave a used pack as full.
        assert!(feed(&mut app, 200, true, 6000, 3));
        assert!(app.armed_s().is_some());
        assert_eq!(app.batteries.packs[0].charge, Charge::Unknown);
        for i in 2..=60 {
            assert!(!feed(&mut app, 200 * i, true, 6000, 3 + i as u32 / 3));
        }
        let (left, seconds) = app.fuel_at(app.snapshot.crsf_power.at.unwrap()).unwrap();
        assert!(left == 96 && seconds.is_some(), "{left} {seconds:?}");
        assert!(app.fuel_at(start + Duration::from_millis(14000)).is_some());
        assert_eq!(app.fuel_at(start + Duration::from_millis(14001)), None);
        // Losing the telemetry, or the battery reading, is not disarming.
        let live = app.snapshot.clone();
        (app.snapshot.fc_mode, app.snapshot.batt) = (None, None);
        assert!(!app.tick_power() && app.armed_s().is_some());
        app.snapshot = live;
        app.snapshot.crsf_power.inspect = true;
        assert!(feed(&mut app, 12_200, false, 400, 24));
        assert_eq!(app.armed_s(), None);
        let pack = &app.batteries.packs[0];
        assert_eq!(pack.runs.len(), 1);
        assert!(pack.runs[0].incident && pack.runs[0].used_mah == Some(20));
        assert!(app.batteries.inspect_elrs);
        // Checked, and still the same pack: the percentage goes on, without a time.
        app.snapshot.crsf_power.inspect = false;
        app.batteries.inspect_elrs = false;
        feed(&mut app, 12_400, false, 400, 24);
        assert_eq!(
            app.fuel_at(app.snapshot.crsf_power.at.unwrap()),
            Some((96, None))
        );
        feed(&mut app, 12_600, true, 6000, 24);
        assert!(app
            .fuel_at(app.snapshot.crsf_power.at.unwrap())
            .is_some_and(|(left, time)| left == 96 && time.is_some()));
        feed(&mut app, 12_800, false, 400, 25);
        assert_eq!(app.batteries.packs[0].runs.len(), 2);
        assert!(!app.batteries.packs[0].runs[0].incident);
        // Long enough to change it, and a counter that could be a fresh one or not.
        feed(&mut app, 15_000, false, 400, 25);
        assert_eq!(app.fuel_at(app.snapshot.crsf_power.at.unwrap()), None);
        feed(&mut app, 15_200, true, 6000, 26);
        feed(&mut app, 15_400, true, 6000, 30);
        assert_eq!(app.fuel_at(app.snapshot.crsf_power.at.unwrap()), None);
        // Another pack in the list is another charge, even while the counter goes on.
        app.batteries.packs[0].mark_charge(Charge::Full);
        feed(&mut app, 15_600, false, 400, 30);
        app.batteries.packs[0].mark_charge(Charge::Full);
        feed(&mut app, 15_800, true, 6000, 31);
        feed(&mut app, 16_000, true, 6000, 34);
        assert!(app.fuel_at(app.snapshot.crsf_power.at.unwrap()).is_some());
        let ids: Vec<_> = app.batteries.packs.iter().map(|p| p.id.clone()).collect();
        app.batteries.active_id = Some(ids[1].clone());
        feed(&mut app, 16_200, false, 400, 34);
        assert_eq!(app.fuel_at(app.snapshot.crsf_power.at.unwrap()), None);
        // A new note about this charge, and only about this one, ends the count.
        app.batteries.packs[1].mark_charge(Charge::Full);
        feed(&mut app, 16_400, true, 6000, 35);
        feed(&mut app, 16_600, true, 6000, 38);
        app.power.forget(&ids[0]);
        assert!(app.fuel_at(app.snapshot.crsf_power.at.unwrap()).is_some());
        app.power.forget(&ids[1]);
        assert_eq!(app.fuel_at(app.snapshot.crsf_power.at.unwrap()), None);
    }

    #[test]
    fn elrs_cannot_enable_with_a_muted_pad_or_an_unfocused_window() {
        let mut app = isolated_app();
        live_vehicle(&mut app, "mock", false);
        app.snapshot.method = "crsf".into();
        app.snapshot.stage = Stage::Live;
        app.snapshot.fc_mode = Some("ANGL*".into());
        assert!(app.elrs_ready() && app.dry);
        for (focus, mute) in [(true, true), (false, false)] {
            app.keys.focused = focus;
            app.pad_mute = mute;
            app.run_confirm(ConfirmAction::ChangeElrsControl { enable: true });
            assert!(app.dry);
        }
        app.snapshot.dry = false;
        app.dry = false;
        app.run_confirm(ConfirmAction::ChangeElrsControl { enable: false });
        assert!(app.dry);
    }

    #[test]
    fn elrs_uses_fc_confirmation_instead_of_local_safe_or_minimum_gas() {
        let mut app = isolated_app();
        let s = &mut app.snapshot;
        s.method = "crsf".into();
        s.stage = Stage::Live;
        s.dry = true;
        assert_eq!(elrs_control_label(s), "Sin confirmar");
        s.fc_mode = Some("STAB*".into());
        assert_eq!(elrs_control_label(s), "Desarmado");
        s.dry = false;
        s.fc_mode = Some("STAB".into());
        s.crsf_gas.confirmed = true;
        assert_eq!(s.crsf_gas.percent, 0);
        assert_eq!(elrs_control_label(s), "Armado");
        s.fc_mode = Some("ANGL!".into());
        assert_eq!(elrs_control_label(s), "Sin confirmar");
        assert!(!s.fc_ready_to_arm());
        s.fc_mode = Some("ANGL*".into());
        assert!(s.fc_ready_to_arm());
        s.fc_mode = Some("ANGL".into());
        assert_eq!(elrs_control_label(s), "Armado");
        s.crsf_gas.holding_cut = true;
        assert_eq!(elrs_control_label(s), "Cortando");
        s.dry = true;
        s.crsf_gas = Default::default();
        s.crsf_gas.awaiting_disarm = true;
        assert_eq!(elrs_control_label(s), "Desarmando");
        s.fc_mode = None;
        s.stage = Stage::Error;
        assert_ne!(elrs_control_label(s), "Desarmado");
    }

    #[test]
    fn elrs_keeps_exit_and_disconnect_guards_until_the_fc_confirms() {
        let mut app = isolated_app();
        app.snapshot.method = "crsf".into();
        app.snapshot.stage = Stage::Live;
        app.snapshot.dry = true;
        app.snapshot.fc_mode = Some("STAB".into());
        assert!(app.maybe_flying());
        app.snapshot.fc_mode = None;
        app.snapshot.crsf_gas.awaiting_disarm = true;
        app.disconnect();
        assert!(app.confirm.take().is_some());
        app.request_exit();
        assert!(app.confirm.take().is_some());
        app.snapshot.crsf_gas.awaiting_disarm = false;
        app.snapshot.fc_mode = Some("STAB*".into());
        assert!(!app.maybe_flying());
    }

    #[test]
    fn gamepad_dpad_navigates_pause_and_menu_without_tab_and_ignores_a_x() {
        let (mut app, _dir) = demo_app("pad");
        // Primero establecemos mando conectado en reposo.
        let idle = pad_reading(Some(0), 0.0, 0);
        app.apply_pad_reading(Some(idle), false);
        app.toasts.clear();

        // A y X se ignoran dentro de la demo: ni aviso de foto ni REC falso.
        app.apply_pad_reading(Some(pad_reading(Some(0), 0.0, XINPUT_A | XINPUT_X)), false);
        assert!(app.toasts.is_empty(), "A y X no disparan avisos en la demo");
        assert!(!app.snapshot.recording);
        assert!(!app.demo.as_ref().unwrap().snapshot.recording);
        // Tampoco toggle_record enciende un ● REC falso.
        app.toggle_record();
        assert!(!app.snapshot.recording);
        assert!(!app.demo.as_ref().unwrap().snapshot.recording);

        // Soltar botones y pulsar cruceta ↑ abre la Pausa.
        app.apply_pad_reading(Some(idle), false);
        app.apply_pad_reading(Some(pad_reading(Some(0), 0.0, XINPUT_DPAD_UP)), false);
        assert!(app.demo_paused, "cruceta ↑ abre la Pausa");
        let sport_before = app.demo.as_ref().unwrap().sim.sport;

        // En Pausa, cruceta ↓ navega con foco sin inyectar Tab ni tocar SPORT.
        app.apply_pad_reading(Some(idle), false);
        app.apply_pad_reading(Some(pad_reading(Some(0), 0.0, XINPUT_DPAD_DOWN)), false);
        assert!(app.keys.pressed.is_empty(), "nunca se inyecta Tab");
        assert_eq!(app.demo.as_ref().unwrap().sim.sport, sport_before);

        // B en Pausa cierra la Pausa sin aterrizar.
        app.apply_pad_reading(Some(idle), false);
        app.apply_pad_reading(Some(pad_reading(Some(0), 0.0, XINPUT_B)), false);
        assert!(!app.demo_paused);
        assert!(app.demo.as_ref().unwrap().sim.airborne());

        // Con menú abierto, cruceta → tampoco inyecta Tab.
        app.menu_open = true;
        app.apply_pad_reading(Some(idle), false);
        app.apply_pad_reading(Some(pad_reading(Some(0), 0.0, XINPUT_DPAD_RIGHT)), false);
        assert!(
            app.keys.pressed.is_empty(),
            "cruceta en menú nunca inyecta Tab"
        );
    }

    #[test]
    fn space_and_number_keys_control_video_chapters() {
        let (mut app, dir) = demo_app("chapters");
        app.set_demo_video(dir.join("chapter.mp4").display().to_string());
        // Simular que es el vídeo integrado de tres capítulos.
        app.demo.as_mut().unwrap().builtin = true;
        assert!(!app.demo.as_ref().unwrap().video.as_ref().unwrap().paused());
        key(&mut app, Key::Space);
        assert!(
            app.demo.as_ref().unwrap().video.as_ref().unwrap().paused(),
            "Espacio pausa el clip"
        );
        // Con la Pausa abierta, Espacio no cambia el reproductor detrás.
        app.demo_paused = true;
        key(&mut app, Key::Space);
        assert!(app.demo.as_ref().unwrap().video.as_ref().unwrap().paused());
        app.demo_paused = false;
        key(&mut app, Key::Space);
        assert!(!app.demo.as_ref().unwrap().video.as_ref().unwrap().paused());
        // 1/2/3 invocan seek sin fallar.
        for k in [Key::Num1, Key::Num2, Key::Num3] {
            key(&mut app, k);
        }
    }

    #[test]
    fn demo_logs_are_prefixed_with_demo_on_f9_and_startup() {
        let (mut app, dir) = demo_app("logs");
        app.toast("prueba en demo", Tone::Info);
        let lines: Vec<String> = app
            .controller
            .log
            .buffer
            .recent(20)
            .into_iter()
            .map(|l| l.text)
            .collect();
        assert!(
            lines
                .iter()
                .any(|l| l.starts_with("[demo] session simulated=true")),
            "F9 registra inicio de demo: {lines:?}"
        );
        assert!(
            lines.iter().any(|l| l == "[demo] [ui] toast"),
            "los avisos en demo llevan [demo]: {lines:?}"
        );
        key(&mut app, Key::F9);
        app.toast("fuera de demo", Tone::Info);
        let after: Vec<String> = app
            .controller
            .log
            .buffer
            .recent(5)
            .into_iter()
            .map(|l| l.text)
            .collect();
        assert!(
            after.iter().any(|l| l == "[ui] toast"),
            "al salir deja de poner [demo]: {after:?}"
        );

        // También con --demo al arrancar.
        let args = Args {
            demo: true,
            ..Default::default()
        };
        let cli = CometaApp::new(AppOptions {
            args,
            settings: Settings {
                check_updates: false,
                detect: false,
                pilot_gnss_port: String::new(),
                pilot_windows_location: false,
                pilot_ip_location: false,
                ..Default::default()
            },
            controller: Controller::new(Arc::new(cometa_core::session::LogSink::new(&dir))),
            settings_path: dir.join("settings-log-cli.json"),
            settings_lost: false,
            demo_close_s: None,
        });
        cli.controller.log.info("[video] frame");
        let cli_lines: Vec<String> = cli
            .controller
            .log
            .buffer
            .recent(10)
            .into_iter()
            .map(|l| l.text)
            .collect();
        assert!(
            cli_lines.iter().any(|l| l == "[demo] [video] frame"),
            "--demo también etiqueta con [demo]: {cli_lines:?}"
        );
    }

    #[test]
    fn demo_clips_do_not_leak_real_last_seen_into_minimap_marks() {
        let (mut app, dir) = demo_app("marks");
        app.tracker.previous = Some(cometa_core::position::LastSeen {
            lat: 40.4168,
            lon: -3.7038,
            alt_m: 20.0,
            heading_deg: None,
            speed_ms: None,
            battery: Some(50),
            sats: 12,
            home: None,
            pilot: None,
            time: "2026-12-13T10:00:00Z".into(),
        });
        app.set_demo_video(dir.join("clip.mp4").display().to_string());
        app.snapshot.osd = None;
        app.snapshot.home = None;
        let spots = crate::minimap::spots(&mut app);
        assert_eq!(spots["marks"], serde_json::json!([]), "{spots}");
    }

    #[test]
    fn practice_meter_writes_from_normal_frames() {
        let (mut app, dir) = demo_app("meter-no-capture");
        let path = dir.join("pipeline-p95.json");
        app.pipeline = pipeline_bench::Monitor::new(Some(0.001));
        let paint = |app: &mut CometaApp| {
            app.pre_frame();
        };
        paint(&mut app);
        assert!(!path.exists());
        std::thread::sleep(Duration::from_millis(5));
        paint(&mut app);
        let report: serde_json::Value =
            serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        assert_eq!(report["sample_kind"], "ui_frame_interval");
        assert_eq!(report["ui_samples"], 1);
        assert_eq!(report["approved_on_legion"], false);
        assert!(!app.pipeline.active(false));
        assert!(!dir.join("demo-bench.json").exists());
        drop(app);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn demo_bench_without_a_page_uses_the_core_camera_and_starts_hovering_3m_over_ground() {
        let dir = std::env::temp_dir().join(format!("cometa-e3-test-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let app = CometaApp::new(AppOptions {
            args: Args {
                demo: true,
                demo_bench: Some(5.0),
                ..Args::default()
            },
            settings: Settings {
                check_updates: false,
                detect: false,
                pilot_gnss_port: String::new(),
                pilot_windows_location: false,
                pilot_ip_location: false,
                ..Default::default()
            },
            controller: Controller::new(Arc::new(cometa_core::session::LogSink::new(&dir))),
            settings_path: dir.join("settings-test.json"),
            settings_lost: false,
            demo_close_s: None,
        });
        assert!(!app.page_draws());
        assert!(app.scene_ready(), "respaldo CPU siempre listo");
        let demo = app.demo.as_ref().expect("demo activa");
        assert!(matches!(demo.fpv, Some(DemoFeed::Cpu(_))));
        let p = demo.sim.pose();
        assert!((p.up - p.ground - cometa_core::demo_sim::START_AGL).abs() < 1e-6);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn demo_bench_route_is_independent_of_refresh_rate() {
        let run = |hz: u32| {
            let (mut app, dir) = demo_app(&format!("route-{hz}"));
            app.bench = Some(DemoBench::new(30.));
            let start = app.demo.as_ref().unwrap().sim_at;
            assert!(!app.bench.as_mut().unwrap().frame(start));
            for k in 1..=30 * hz {
                app.tick_demo_at(start + Duration::from_secs_f64(f64::from(k) / f64::from(hz)));
            }
            let p = app.demo.as_ref().unwrap().sim.pose();
            let b = app.bench.as_mut().unwrap();
            assert!(b.frame(start + Duration::from_secs(30)));
            let elapsed = b.report(String::new(), String::new(), [1, 1]).simulated_s;
            let result = [elapsed, p.e, p.n, p.up, p.yaw, p.time];
            drop(app);
            let _ = std::fs::remove_dir_all(&dir);
            result
        };
        let slow = run(10);
        let fast = run(60);
        assert_eq!(slow, fast);
        for hz in [5, 20, 30, 144] {
            assert_eq!(run(hz), fast, "{hz} Hz");
        }
        assert_eq!(slow[0], 30.);
    }

    #[test]
    fn f7_in_demo_opens_practice_page_and_changes_stay_out_of_settings_file() {
        let (mut app, dir) = demo_app("practice-f7");
        let path = dir.join("settings.json");
        assert!(app.settings_path == path || !path.exists());
        let before_disk = std::fs::read_to_string(&app.settings_path).ok();

        key(&mut app, Key::F6);
        assert!(app.menu_open && app.menu_tab == Tab::Assistant);
        key(&mut app, Key::F7);
        assert!(app.menu_open && app.menu_tab == Tab::Settings);
        assert_eq!(app.settings_page, menu::SettingsPage::Practice);

        // Cambiar perfil whoop, inclinación, FOV y calidad GPU: todo vive en la demo.
        app.set_demo_profile(cometa_core::demo_sim::SimProfile::WhoopAngle);
        app.set_demo_whoop_tilt(30.0);
        app.set_demo_whoop_fov(120.0);
        app.gpu_quality_scale = 0.75;
        let pose = app.demo.as_ref().unwrap().sim.pose();
        assert_eq!(pose.profile, cometa_core::demo_sim::SimProfile::WhoopAngle);
        assert!((pose.cam_tilt_deg - 30.0).abs() < 1e-6);
        assert!((pose.fov_h_deg - 120.0).abs() < 1e-6);

        app.set_demo_profile(cometa_core::demo_sim::SimProfile::MeteorElrs);
        let sim = &mut app.demo.as_mut().unwrap().sim;
        assert!(!sim.airborne());
        assert_eq!(sim.meteor_throttle(), Some(0));
        assert!(!sim.meteor_wind);
        sim.meteor_angle_curve = true;
        sim.meteor_wind = true;
        app.restart_demo(true);
        assert!(app.sim_command(SimCommand::Takeoff));
        let sim = &app.demo.as_ref().unwrap().sim;
        assert!(sim.meteor_wind && sim.meteor_angle_curve);
        assert_eq!(sim.meteor_throttle(), Some(0));
        // Nothing changed in the simulator is saved to disk.
        assert_eq!(
            std::fs::read_to_string(&app.settings_path).ok(),
            before_disk
        );

        // Al salir de la demo, la página vuelve a Vuelo y no queda rastro del whoop.
        key(&mut app, Key::F9);
        assert!(app.demo.is_none());
        assert_eq!(app.settings_page, menu::SettingsPage::Flight);
    }

    #[test]
    fn gpu_readback_flag_is_off_when_idle_and_on_when_detecting() {
        let (mut app, _dir) = demo_app("pbo-flag");
        assert!(
            !app.need_gpu_readback(),
            "sin grabación ni detección, la página no devuelve imágenes"
        );
        app.settings.detect = true;
        assert!(app.need_gpu_readback());
    }

    #[test]
    fn diagnostics_include_chosen_source_altitude_datum_capture_and_redacted_network() {
        let (mut app, _dir) = demo_app("diag-new");
        app.snapshot.method = "mavlink".into();
        app.snapshot.input_source = InputSource::Keyboard;
        if let Some(osd) = app.snapshot.osd.as_mut() {
            osd.height_m = 44.5;
            osd.height_ref = cometa_core::flight::AltitudeReference::Amsl;
            osd.amsl_m = Some(412.0);
        }
        let report = app.diagnostics_text();
        assert!(report.contains("input=keyboard"), "{report}");
        assert!(report.contains("alt_ref=amsl"), "{report}");
        assert!(report.contains("amsl_m=412.0"), "{report}");
        assert!(report.contains("capture=off"), "{report}");
        assert!(report.contains("network: method=mavlink"), "{report}");
        assert!(report.contains("endpoint=redacted"), "{report}");
    }

    #[test]
    fn input_source_changes_only_in_ground_safe_with_neutral_hold() {
        let (mut app, _dir) = demo_app("source-switch");
        // Demo en vuelo/armado: no se cambia.
        app.dry = false;
        app.snapshot.dry = false;
        app.set_input_source(InputSource::Keyboard);
        assert_eq!(app.settings.input_source, InputSource::Gamepad);

        // En tierra, SEGURO, motores parados pero sin 0,25 s de neutro: tampoco.
        app.dry = true;
        app.snapshot.dry = true;
        if let Some(osd) = app.snapshot.osd.as_mut() {
            osd.motor_on = false;
            osd.in_air = false;
        }
        app.input_neutral_since = Some(Instant::now());
        app.set_input_source(InputSource::Keyboard);
        assert_eq!(app.settings.input_source, InputSource::Gamepad);

        // Con 0,25 s de neutro: cambia y se publica.
        app.input_neutral_since = Some(Instant::now() - Duration::from_millis(300));
        app.set_input_source(InputSource::Keyboard);
        assert_eq!(app.settings.input_source, InputSource::Keyboard);
        assert_eq!(app.snapshot.input_source, InputSource::Keyboard);
    }

    #[test]
    fn diagnostic_url_encodes_and_stays_short() {
        assert_eq!(percent_encode("a b\n&="), "a%20b%0A%26%3D");
        let long = "log line\n".repeat(2000);
        let url = issue_url("1.6.0", "macos arm64", Some(&long));
        assert!(url.contains("template=fallo.yml"));
        assert!(url.contains("&version=1.6.0"));
        assert!(url.contains("&os=macos%20arm64"));
        assert!(!url.contains('\n'));
        assert!(url.len() > 6000);
        let short = issue_url("1.6.0", "macos arm64", None);
        assert!(short.len() < 6000 && short.contains("template=fallo.yml"));
    }

    #[test]
    fn diagnostic_package_has_summary_and_redacted_logs() {
        let (mut app, _dir) = demo_app("pkg");
        app.controller
            .log
            .info("[test] psk=Sup3rSecret ssid=\"HomeNet\" lat=40.123456 lon=-3.654321");
        app.drain_log();
        let package = app.diagnostic_package();
        assert!(package.contains("logs:"), "{package}");
        assert!(package.contains("[test] psk=***"), "{package}");
        assert!(package.contains("lat=40.12"), "{package}");
        for secret in ["Sup3rSecret", "HomeNet", "40.123456", "-3.654321"] {
            assert!(!package.contains(secret), "leaked {secret} in {package}");
        }
    }

    #[test]
    fn the_engine_of_the_graphics_card_is_not_tried_beside_an_aircraft() {
        let mut app = isolated_app();
        let (stop, wait) = std::sync::mpsc::channel::<()>();
        app.library.start(crate::models::Kind::Gpu, move || {
            let _ = wait.recv();
            Err("stop".into())
        });
        let transfer = app.library.transfer.clone();
        app.pre_frame();
        assert!(transfer.check().is_ok(), "on the ground it goes on");
        app.snapshot.stage = Stage::Connecting;
        app.pre_frame();
        assert!(transfer.check().is_err());
        drop(stop);
    }
}
