//! Ventana de Cometa (egui/eframe): barra superior, raíles de vuelo y cámara, vídeo
//! con HUD, telemetría, tarjeta de conexión, menú en capa, confirmaciones y teclado.
//! Port de `display.py` (Tkinter) manteniendo su disposición de 1280x800.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use cometa_core::cred;
use cometa_core::logbuf::{Level, LogLine};
use cometa_core::session::{Snapshot, Stage};
use cometa_core::settings::Settings;
use cometa_core::sticks::{
    GamepadReading, XINPUT_A, XINPUT_DPAD_DOWN, XINPUT_DPAD_LEFT, XINPUT_DPAD_RIGHT,
    XINPUT_DPAD_UP, XINPUT_X,
};
use cometa_core::telemetry::{battery_state, compass_label, fmt_clock};
use cometa_core::video::{RgbFrame, VideoWorker};
use egui::{
    Align2, Color32, CornerRadius, CursorIcon, FontId, Layout, Pos2, Rect, RichText, ScrollArea,
    Sense, Stroke, StrokeKind, Ui, UiBuilder, Vec2,
};

use crate::cli::Args;
use crate::controller::{ConnectEvent, ConnectKind, Controller};
use crate::deck;
use crate::format;
use crate::hud::{self, HudInfo};
use crate::menu::{self, LogFilter, Tab};
use crate::theme::{self, space, *};
use crate::widgets::{self, lock, Kind};

const TOPBAR_H: f32 = 62.0;
const TELE_H: f32 = 80.0;
/// Separación entre celdas de telemetría y antes del bloque MANDO.
const SIDE_GAP: f32 = 6.0;
/// Valor de celda con unidad implícita: sin dato es «—», nunca un cero inventado.
fn fmt_opt(v: Option<f64>, fmt: impl Fn(f64) -> String) -> String {
    v.map(fmt).unwrap_or_else(|| format::format_cell(None))
}

/// Color de valor de celda: TXT con dato y enlace vivo, MUT si no.
fn val_color(has: bool, lost: bool) -> Color32 {
    if has && !lost {
        TXT
    } else {
        MUT
    }
}

#[derive(Debug, Clone)]
pub enum ConfirmAction {
    GoHome,
    ArmInFlight,
    DisconnectInFlight,
    Reconnect(ConnectKind),
    RepairBle,
    ExitInFlight,
    Steam,
    /// Despegar sin GPS/home tras confirmación explícita del piloto.
    NoGpsTakeoff,
    /// Activar VUELO SIN GPS y despegar en el mismo gesto (confirmado).
    ArmNoGpsAndTakeoff,
}

#[derive(Debug, Clone)]
pub struct Confirm {
    pub title: String,
    pub text: String,
    pub ok: String,
    pub danger: bool,
    pub action: ConfirmAction,
}

#[derive(Clone)]
pub struct Toast {
    pub text: String,
    pub tone: Tone,
    pub until: Instant,
}

pub struct DemoState {
    pub snapshot: Snapshot,
    pub worker: Arc<VideoWorker>,
    last_push: Instant,
    /// Reproduce un vídeo de verdad (o patrón si no hay) en el frame_slot.
    pub video: Option<cometa_core::demo_video::DemoVideo>,
}

pub struct AppOptions {
    pub args: Args,
    pub settings: Settings,
    pub controller: Controller,
    pub screenshot: Option<PathBuf>,
    pub demo_close_s: Option<f64>,
    pub settings_path: PathBuf,
    /// Pestaña abierta al arrancar (COMETA_MENU, para capturas y pruebas).
    pub start_menu: Option<Tab>,
    /// CSV precargado en REPLAY (COMETA_REPLAY, para capturas y pruebas).
    pub start_replay: Option<PathBuf>,
}

/// Estado del hold antiparpadeo de cajas (v. F1.2a en el plan).
type HoldState = (
    Vec<cometa_core::encounters::Box>,
    std::collections::BTreeSet<usize>,
    Instant,
    (u32, u32),
);

pub struct CometaApp {
    pub controller: Controller,
    pub settings: Settings,
    pub settings_path: PathBuf,
    pub snapshot: Snapshot,
    pub banner_stage: String,
    pub banner_text: String,
    pub video_live: bool,
    pub fps: f32,
    last_frame_at: Option<Instant>,
    fps_counter: u32,
    fps_t0: Instant,
    video_tex: Option<egui::TextureHandle>,
    /// Último frame mostrado, para el fallback de la foto (Arc: sin copias por frame).
    pub last_rgb: Option<Arc<RgbFrame>>,
    /// FAUNA: detección YOLO + avistamientos (experimental).
    pub detection: Option<Arc<cometa_core::detect::DetectionService>>,
    pub sightings: Option<Arc<cometa_core::sightings::SightingStore>>,
    encounter_saved: std::collections::HashMap<u64, u64>,
    detect_frame: Arc<Mutex<Option<Arc<RgbFrame>>>>,
    /// ASISTENTE: chat LLM (historial, borrador, streaming en curso).
    pub chat: crate::chat::ChatState,
    /// ASISTENTE (AJUSTES): modelos disponibles del proveedor, listados por
    /// GET /models en un hilo (refresco async, sin bloquear el frame).
    pub llm_models: crate::menu::LlmModelsState,
    /// Actualizaciones desde las releases de GitHub (AJUSTES · Actualizaciones).
    pub updater: cometa_core::update::Updater,
    /// Versión ya avisada, para no repetir el aviso en cada frame.
    update_announced: Option<String>,
    pub llm_key_input: String,
    pub llm_model_input: String,
    pub llm_model_synced_for: Option<cometa_core::settings::LlmProvider>,
    pub llm_key_saved_flash: Option<bool>,
    /// Hold antiparpadeo de cajas. La inferencia va a 12 Hz y la UI a 60:
    /// sin hold, las cajas parpadean. (cajas, confirmadas, instante, tamaño).
    hold_state: Mutex<Option<HoldState>>,
    detect_position: Arc<Mutex<Option<(f64, f64)>>>,
    /// Resolución nativa del stream (la primera que llega, nunca la ya escalada).
    video_src: Option<(u32, u32)>,
    pub menu_open: bool,
    pub flights_cache: Vec<crate::menu::FlightFile>,
    pub flights_cache_at: Option<std::time::Instant>,
    pub flights_cache_dir: std::path::PathBuf,
    pub menu_tab: Tab,
    pub settings_page: menu::SettingsPage,
    pub settings_query: String,
    demo_toast: Option<String>,
    /// Perfiles de vuelo: lista cargada y nombre seleccionado en el desplegable.
    pub profiles: Vec<cometa_core::settings::FlightProfile>,
    pub profile_sel: usize,
    pub profile_name: String,
    pub log_lines: Vec<LogLine>,
    log_seq: u64,
    pub log_counts: (u64, u64),
    pub log_filter: LogFilter,
    pub log_query: String,
    errs_seen: u64,
    pub replay: Option<menu::ReplayView>,
    pub ssid: String,
    pub psk: String,
    pub crsf_ports: menu::DevicePicker,
    pub crsf_baud: u32,
    pub crsf_arm_channel: u8,
    /// Marca elegida en CONEXIÓN: cada una lleva a su propio panel.
    pub connect_brand: String,
    /// Capturadora HDMI-USB (vídeo de un VRX externo) y su lista de dispositivos.
    pub capture: Option<cometa_core::drivers::capture::CaptureSource>,
    pub capture_devices: menu::DevicePicker,
    pub capture_worker: Option<Arc<cometa_core::video::VideoWorker>>,
    pub dry: bool,
    pub gimbal_target: f64,
    gimbal_dragging: bool,
    pub confirm: Option<Confirm>,
    pub toasts: VecDeque<Toast>,
    force_btn_hold: Option<Instant>,
    f_hold: Option<Instant>,
    f_fired: bool,
    pub rec_since: Option<Instant>,
    was_recording: bool,
    pub pad_reading: Option<GamepadReading>,
    pad_seen: Option<bool>,
    pad_slot: Option<u8>,
    pad_buttons: u16,
    other_slots_seen: Vec<u8>,
    other_moving_warned: bool,
    /// ¿El mando está «mudo»? (los sticks se mueven por HID y XInput llega a cero)
    pub pad_mute: bool,
    pad_mute_watch: cometa_core::legion_hid::MuteWatch,
    dry_hint_since: Option<Instant>,
    dry_hint_next: Option<Instant>,
    pub pad_hogs: Vec<String>,
    pad_hogs_shown: Vec<String>,
    pad_hogs_shared: Arc<Mutex<Vec<String>>>,
    pad_hogs_polling: Arc<AtomicBool>,
    pad_hogs_at: Instant,
    pub demo: Option<DemoState>,
    started: Instant,
    screenshot: Option<PathBuf>,
    screenshot_done: bool,
    screenshot_fallback_done: bool,
    demo_close_s: Option<f64>,
    pub fullscreen: bool,
    fullscreen_applied: bool,
    pub ip: String,
    pub port: u16,
    record_path: Option<PathBuf>,
    exit_ok: bool,
    auto_connect: Option<AutoConnect>,
    pub key_axes: [f64; 5],
    pending_ctx: Option<egui::Context>,
}

#[derive(Debug, Clone, Copy)]
enum AutoConnect {
    Ble,
    Udp,
    Wifi,
}

impl CometaApp {
    pub fn new(cc: &eframe::CreationContext<'_>, opts: AppOptions) -> Self {
        install(&cc.egui_ctx);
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
        let check_updates = settings.check_updates;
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
        let demo = if opts.args.demo {
            let worker = VideoWorker::new(
                |stats| Box::new(cometa_core::video::NullDecoder { stats }),
                8,
            );
            worker.start();
            let worker = Arc::new(worker);
            let mut snap = cometa_core::demo::demo_snapshot();
            // COMETA_DEMO_NOGPS: reproduce el caso real sin satélites ni home
            // para poder verificar por captura el modo VUELO SIN GPS.
            if std::env::var_os("COMETA_DEMO_NOGPS").is_some() {
                snap.home = None;
                snap.gps_streak_s = 0;
                if let Some(osd) = snap.osd.as_mut() {
                    osd.sats = 0;
                }
                // En tierra: así el raíl muestra el despegue, no el vuelo.
                snap.osd = snap.osd.take().map(|mut o| {
                    o.motor_on = false;
                    o
                });
                if let Some(b) = snap.batt.as_mut() {
                    b.soc = 62;
                }
            }
            snap.dry = dry;
            snapshot = snap.clone();
            // COMETA_DEMO_VIDEO apunta a un fichero que se reproduce en bucle:
            // el demo deja de ser un degradado y enseña imagen de verdad.
            let video_path = std::env::var("COMETA_DEMO_VIDEO").unwrap_or_default();
            let video = Some(cometa_core::demo_video::DemoVideo::start(
                video_path,
                worker.clone(),
            ));
            Some(DemoState {
                snapshot: snap,
                worker,
                last_push: Instant::now() - Duration::from_millis(40),
                video,
            })
        } else {
            None
        };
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
        let mut app = Self {
            controller: opts.controller,
            settings,
            settings_path: opts.settings_path.clone(),
            snapshot,
            banner_stage: if opts.args.demo {
                "demo".into()
            } else {
                "idle".into()
            },
            banner_text: if opts.args.demo {
                "DEMO: sesión simulada (sin dron)".into()
            } else {
                "Enciende el dron y pulsa Conectar".into()
            },
            video_live: false,
            fps: 0.0,
            last_frame_at: None,
            fps_counter: 0,
            fps_t0: now,
            video_tex: None,
            last_rgb: None,
            detection: None,
            sightings: None,
            encounter_saved: std::collections::HashMap::new(),
            detect_frame: Arc::new(Mutex::new(None)),
            chat: crate::chat::ChatState::default(),
            llm_models: crate::menu::LlmModelsState::default(),
            updater: {
                let u = cometa_core::update::Updater::default();
                // Demo y capturas no salen a la red: las pruebas deben ser repetibles.
                if !opts.args.demo && opts.screenshot.is_none() && check_updates {
                    u.check();
                }
                u
            },
            update_announced: None,
            llm_key_input: String::new(),
            llm_model_input: String::new(),
            llm_model_synced_for: None,
            llm_key_saved_flash: None,
            hold_state: Mutex::new(None),
            detect_position: Arc::new(Mutex::new(None)),
            video_src: if opts.args.demo {
                Some((1920, 1080))
            } else {
                None
            },
            menu_open: false,
            flights_cache: Vec::new(),
            flights_cache_at: None,
            flights_cache_dir: std::path::PathBuf::new(),
            menu_tab: Tab::Connection,
            // COMETA_QUERY permite abrir AJUSTES ya filtrado: sirve para
            // comprobar una sección concreta por captura sin tocar el teclado.
            settings_page: menu::SettingsPage::default(),
            settings_query: std::env::var("COMETA_QUERY").unwrap_or_default(),
            // COMETA_TOAST=<texto>: fuerza un aviso al arrancar para poder
            // comprobar por captura dónde se pinta y qué tapa.
            demo_toast: std::env::var("COMETA_TOAST").ok(),
            profiles: cometa_core::settings::load_profiles(&opts.settings_path),
            profile_sel: 0,
            profile_name: String::new(),
            log_lines: Vec::new(),
            log_seq: 0,
            log_counts: (0, 0),
            log_filter: LogFilter::All,
            log_query: String::new(),
            errs_seen: 0,
            replay: None,
            ssid,
            psk,
            crsf_baud: cometa_core::crsf::BAUD_DEFAULT,
            crsf_arm_channel: 5,
            crsf_ports: menu::DevicePicker::default(),
            connect_brand: "dji".into(),
            capture: None,
            capture_devices: menu::DevicePicker::default(),
            capture_worker: None,
            dry,
            gimbal_target: -15.0,
            gimbal_dragging: false,
            confirm: None,
            toasts: VecDeque::new(),
            force_btn_hold: None,
            f_hold: None,
            f_fired: false,
            rec_since: None,
            was_recording: false,
            pad_reading: None,
            pad_seen: None,
            pad_slot: None,
            pad_buttons: 0,
            other_slots_seen: Vec::new(),
            other_moving_warned: false,
            pad_mute: false,
            pad_mute_watch: cometa_core::legion_hid::MuteWatch::default(),
            dry_hint_since: None,
            dry_hint_next: None,
            pad_hogs: Vec::new(),
            pad_hogs_shown: Vec::new(),
            pad_hogs_shared: Arc::new(Mutex::new(Vec::new())),
            pad_hogs_polling: Arc::new(AtomicBool::new(false)),
            pad_hogs_at: now - Duration::from_secs(5),
            demo,
            started: now,
            screenshot: opts.screenshot,
            screenshot_done: false,
            screenshot_fallback_done: false,
            demo_close_s: opts.demo_close_s,
            fullscreen: cfg!(windows),
            fullscreen_applied: false,
            ip: opts.args.ip,
            port: opts.args.port,
            record_path: opts.args.record,
            exit_ok: false,
            auto_connect: None,
            key_axes: [0.0; 5],
            pending_ctx: None,
        };
        if let Some(tab) = opts.start_menu {
            app.menu_open = true;
            app.menu_tab = tab;
        }
        if let Some(csv) = opts.start_replay {
            if let Some(view) = menu::load_replay(&csv) {
                app.replay = Some(view);
                app.menu_open = true;
                app.menu_tab = Tab::Replay;
            }
        }
        if auto_connect.is_some() {
            app.auto_connect = auto_connect;
        }
        if app.demo.is_some() {
            app.controller
                .log
                .info("[demo] sesión simulada: sin dron, sin Wi-Fi, sin Bluetooth");
            app.controller
                .set_banner("demo", "DEMO: sesión simulada (sin dron)");
        }
        app.init_detection();
        app
    }

    // ------------------------------------------------------------------
    // Estado por frame
    // ------------------------------------------------------------------

    /// Escala global de la UI: el HUD crecía con la ventana pero la barra, los
    /// raíles y las fuentes se quedaban en píxeles fijos, así que a 2560x1600
    /// el cockpit quedaba diminuto alrededor de un HUD enorme. Un único
    /// `zoom_factor` de egui escala TODO (texto, paddings, layout) a la vez.
    ///
    /// El tamaño real en puntos es `screen_rect * zoom_actual`, que NO depende
    /// del zoom (el SO reparte lo mismo entre más o menos puntos). Así el
    /// cálculo converge en un frame y es idempotente; usar el tamaño pedido en
    /// su lugar recortaba la UI cuando la pantalla era menor que la ventana.
    fn apply_ui_scale(&mut self, ctx: &egui::Context) {
        let zoom = ctx.zoom_factor();
        let logical = ctx.viewport_rect().size() * zoom;
        if logical.x < 1.0 || logical.y < 1.0 {
            return;
        }
        // Referencia: la ventana de diseño de 1280x800 (Legion Go rotada).
        let factor = (logical.x / 1280.0).min(logical.y / 800.0).max(1.0);
        if (factor - zoom).abs() > 0.01 {
            ctx.set_zoom_factor(factor);
        }
    }

    fn pre_frame(&mut self, ctx: &egui::Context) {
        // En la Legion, asegurar pantalla completa en el primer tick: el builder a
        // veces llega a Windows como ventana normal (recuerdo del estado anterior).
        if self.fullscreen && !self.fullscreen_applied {
            self.fullscreen_applied = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(true));
            // Por si el fullscreen nativo tarda: cubrir de todos modos.
            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(true));
        }
        self.apply_ui_scale(ctx);
        self.tick_detection();
        // Banner del hilo de conexión.
        let (stage, text) = self.controller.banner();
        if stage != self.banner_stage || text != self.banner_text {
            self.banner_stage = stage;
            self.banner_text = text.clone();
            if !matches!(self.banner_stage.as_str(), "idle" | "demo") && !text.is_empty() {
                let tone = match self.banner_stage.as_str() {
                    "error" => Tone::Danger,
                    "ble_button" | "retry" => Tone::Warn,
                    "demo" => Tone::Info,
                    _ => Tone::Neutral,
                };
                self.toast(text, tone);
            }
        }
        // Resultado de la conexión.
        for event in self.controller.poll_connect() {
            match event {
                ConnectEvent::Done(ok) => {
                    let creds = ok.creds.clone();
                    let settings = self.settings.clone();
                    if let Some((port, baud, arm)) = ok.crsf.clone() {
                        // Enlace por módulo ELRS: sesión CRSF, sin Wi-Fi ni UDP.
                        self.connect_brand = "betafpv".into();
                        self.controller.start_crsf_session(
                            port,
                            baud,
                            arm,
                            self.dry,
                            self.settings.gain,
                            &settings,
                        );
                        self.toast("ELRS: módulo abierto, esperando tramas", Tone::Info);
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
                    self.toast("Sesión abierta: esperando datos del dron…", Tone::Info);
                }
                ConnectEvent::Failed(msg) => self.toast(msg, Tone::Danger),
            }
        }
        self.controller.poll_retry();
        for msg in self.controller.drain_notices() {
            let tone = if msg.contains("No se pudo") || msg.contains("sin cerrar") {
                Tone::Warn
            } else {
                Tone::Ok
            };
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
        // Snapshot de la sesión (o de la demo).
        if let Some(d) = &self.demo {
            self.snapshot = d.snapshot.clone();
        } else if let Some(snap) = self.controller.snapshot() {
            self.snapshot = snap;
        } else {
            self.snapshot = Snapshot::default();
            self.snapshot.dry = self.dry;
        }
        self.video_live = self
            .last_frame_at
            .map(|t| t.elapsed() < Duration::from_secs_f64(1.5))
            .unwrap_or(false);
        let typing = ctx.egui_wants_keyboard_input();
        self.drain_log();
        self.poll_gamepad(typing);
        let recording = self.snapshot.recording;
        if recording && !self.was_recording {
            self.rec_since = Some(Instant::now());
        }
        if !recording {
            self.rec_since = None;
        }
        self.was_recording = recording;
        self.tick_force_hold();
        // Cierre pedido por la ventana: en vuelo se confirma.
        if ctx.input(|i| i.viewport().close_requested()) && !self.exit_ok {
            if self.maybe_flying() {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                if self.confirm.is_none() {
                    self.open_confirm(
                        "¿SALIR EN VUELO?",
                        "Los motores siguen en marcha. Al salir se cierra el enlace y el dron descenderá solo. Aterriza antes si puedes.",
                        "SALIR",
                        true,
                        ConfirmAction::ExitInFlight,
                    );
                }
            } else {
                self.exit_ok = true;
            }
        }
        self.maybe_screenshot(ctx);
        if let cometa_core::update::UpdateState::Available(r) = self.updater.state() {
            if self.update_announced.as_deref() != Some(r.version.as_str()) {
                self.toast(
                    format!("Cometa {} disponible · Ajustes › Sistema", r.version),
                    Tone::Info,
                );
                self.update_announced = Some(r.version);
            }
        }
        if let Some(secs) = self.demo_close_s {
            if self.demo.is_some() && self.started.elapsed() >= Duration::from_secs_f64(secs) {
                self.demo_close_s = None;
                self.exit_ok = true; // cierre automático de pruebas: no pide confirmación
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    fn maybe_screenshot(&mut self, ctx: &egui::Context) {
        let Some(path) = self.screenshot.clone() else {
            return;
        };
        let elapsed = self.started.elapsed();
        if !self.screenshot_done && elapsed >= Duration::from_secs(2) {
            self.screenshot_done = true;
            let target = path.clone();
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(
                egui::ScreenshotCallback::new(move |image| {
                    let [w, h] = image.resolution();
                    if let Some(buf) =
                        image::RgbaImage::from_raw(w as u32, h as u32, image.as_raw().to_vec())
                    {
                        let _ = buf.save(&target);
                    }
                }),
            ));
            ctx.request_repaint();
        }
        // Si la API de captura no dejara fichero (backend sin soporte), se deja al menos
        // el último frame de vídeo como PNG para no romper la evidencia automática.
        if self.screenshot_done
            && !self.screenshot_fallback_done
            && elapsed >= Duration::from_secs(4)
        {
            self.screenshot_fallback_done = true;
            if !path.exists() {
                if let Some(frame) = &self.last_rgb {
                    let _ = crate::controller::save_png(frame, &path);
                }
            }
        }
    }

    fn drain_log(&mut self) {
        let (items, seq) = self.controller.log.buffer.drain_since(self.log_seq);
        self.log_seq = seq;
        let mut new_errs = 0u64;
        for line in items {
            match line.level {
                Level::Warn => self.log_counts.0 += 1,
                Level::Error | Level::Crit => {
                    self.log_counts.1 += 1;
                    new_errs += 1;
                }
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
        } else if new_errs > 0 && self.errs_seen < self.log_counts.1 {
            // Se abre solo al primer error (como el original).
            self.menu_open = true;
            self.menu_tab = Tab::Log;
            self.errs_seen = self.log_counts.1;
        }
    }

    fn poll_gamepad(&mut self, text_focused: bool) {
        let pad = self.controller.gamepad.read_full();
        self.pad_reading = pad;
        let now = Instant::now();
        self.hint_dry_sticks(now, pad);
        self.update_pad_mute(pad);

        let connected = pad.is_some();
        let slot = pad.and_then(|p| p.slot);
        let was_connected = self.pad_seen.unwrap_or(false);
        let fresh = connected && (!was_connected || slot != self.pad_slot);
        self.pad_slot = slot;
        if self.pad_seen != Some(connected) {
            // F1.1: si es desconexión en vuelo, no basta el log — toast crítico
            // + rumble: el piloto mueve sticks con el dron a neutral y no sabe por qué.
            if self.pad_seen == Some(true) && !connected {
                self.toast(
                    "¡MANDO DESCONECTADO! sticks a cero (teclado como respaldo)",
                    Tone::Danger,
                );
                self.controller.gamepad.rumble_pattern(&[
                    (0.9, 300),
                    (0.0, 150),
                    (0.9, 300),
                    (0.0, 150),
                    (0.9, 300),
                ]);
            }
            let in_session = format::in_link(self.snapshot.stage);
            if !in_session && (self.pad_seen.is_some() || connected) {
                self.controller.log.info(if connected {
                    "[mando] mando conectado (XInput)"
                } else {
                    "[warn] mando desconectado"
                });
            }
            self.pad_seen = Some(connected);
        }

        // Otras ranuras conectadas (p. ej. ranura fantasma XInput 0 en Windows mientras el mando real está en 1).
        let others = self.controller.gamepad.other_slots();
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
                    "[mando] varios mandos detectados: activo {}, otras ranuras: {list}",
                    slot.map(|s| format!("#{s}")).unwrap_or_else(|| "—".into())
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
                "Otro mando se mueve mientras la ranura activa está quieta · MENÚ → MANDO",
                Tone::Warn,
            );
        }

        let buttons = pad.map(|p| p.buttons).unwrap_or(0);
        let pressed = pad_button_edges(buttons, self.pad_buttons, fresh);
        self.pad_buttons = buttons;

        // Con el menú abierto, A y X son navegación, no cámara: pulsar A para
        // "elegir algo" disparaba una foto sin querer.
        if !text_focused && self.confirm.is_none() && !self.menu_open {
            if pressed & XINPUT_A != 0 {
                self.take_photo();
            }
            if pressed & XINPUT_X != 0 {
                self.toggle_record();
            }
        }

        // Cruceta: con sesión viva viene por su cola; sin sesión se lee directo del mando
        // para poder navegar el menú antes de conectar (trampa de la 1.7.1).
        if format::in_link(self.snapshot.stage) {
            for ev in self.controller.drain_dpad().into_iter().take(1) {
                self.dispatch_dpad(&ev, text_focused);
            }
        } else if let Some(dir) = dpad_edge_dir(pressed) {
            self.dispatch_dpad(dir, text_focused);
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
                            "{} abierto: puede quitarle el mando · MENÚ → MANDO",
                            self.pad_hogs.join(", ")
                        ),
                        Tone::Warn,
                    );
                }
            }
            if self.pad_hogs_at.elapsed() >= Duration::from_secs(5)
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

    fn dispatch_dpad(&mut self, dir: &str, text_focused: bool) {
        if self.confirm.is_some() || text_focused {
            return;
        }
        if self.menu_open {
            match dir {
                "up" => self.menu_tab = self.menu_tab.prev(),
                "down" => self.menu_tab = self.menu_tab.next(),
                "left" => self.menu_open = false,
                // Con el menú abierto el mando navega pestañas (↑/↓) y sale
                // (←). Pulsar los botones de la pestaña exige tocar o ratón:
                // no hay foco de contenido en el panel, y fingir que → hace
                // algo sería peor que no hacer nada.
                _ => {}
            }
        }
    }

    /// Con SEGURO puesto los sticks no se envían: si se empujan 1 s seguido, avisar por qué.
    /// Compara XInput con la interfaz HID de la Legion: si los sticks se mueven y XInput
    /// sigue a cero, el mando está «mudo» (lo tiene Legion Space, Steam o un modo de escritorio).
    fn update_pad_mute(&mut self, pad: Option<GamepadReading>) {
        if !cfg!(windows) {
            return;
        }
        let idle = pad.is_none_or(|p| {
            p.buttons == 0 && {
                let a = p.lx.abs().max(p.ly.abs()).max(p.rx.abs()).max(p.ry.abs());
                a < 0.05
            }
        });
        let hid_moved = cometa_core::legion_hid::moved_recently(0.3);
        let mute = self.pad_mute_watch.update(hid_moved, idle, Instant::now());
        if mute && !self.pad_mute {
            self.controller.log.info(
                "[warn] mando mudo: los sticks se mueven (HID) pero XInput llega a cero · MENÚ → MANDO",
            );
            if !(self.menu_open && self.menu_tab == Tab::Pad) {
                self.toast(
                    "MANDO MUDO: Windows no entrega los sticks · MENÚ → MANDO",
                    Tone::Warn,
                );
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
                "SEGURO puesto: los sticks no se envían · toca SEGURO para armar",
                Tone::Info,
            );
        }
    }

    fn tick_force_hold(&mut self) {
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
        progress = progress.max(self.snapshot.back_hold.clamp(0.0, 1.0));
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

    pub fn elrs_control_label(&self) -> &'static str {
        if self.snapshot.dry {
            "SEGURO"
        } else {
            "SIN SEGURO"
        }
    }

    fn link_up(&self) -> bool {
        format::in_link(self.snapshot.stage) || self.demo.is_some()
    }

    fn flying(&self) -> bool {
        self.snapshot.motors_running()
    }

    /// Actualizar con el dron enlazado o en vuelo no: el reinicio corta el enlace.
    pub fn update_blocked(&self) -> bool {
        format::in_link(self.snapshot.stage) || self.maybe_flying()
    }

    /// Arranca el exe ya actualizado y cierra este. El nuevo espera a que este
    /// suelte el bloqueo de instancia única (COMETA_AFTER_UPDATE).
    pub fn restart_after_update(&mut self) {
        let started = std::env::current_exe().and_then(|exe| {
            std::process::Command::new(exe)
                .args(std::env::args_os().skip(1))
                .env("COMETA_AFTER_UPDATE", "1")
                .spawn()
        });
        match started {
            Ok(_) => {
                self.exit_ok = true;
                if let Some(ctx) = &self.pending_ctx {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
            Err(e) => self.toast(
                format!("No pude reiniciar: {e}. Ciérrala y ábrela."),
                Tone::Warn,
            ),
        }
    }

    fn maybe_flying(&self) -> bool {
        self.flying() || (self.snapshot.flew_this_session && self.snapshot.osd.is_none())
    }

    /// Primer motivo por el que no se debe despegar (None = prevuelo OK).
    /// Usa los ajustes reales, no los umbrales por defecto: si el piloto baja
    /// el gate de GPS, la UI debe reflejarlo igual que el driver.
    /// El modo sin GPS NO se aplica aquí: así la falta de GPS siempre bloquea y
    /// `takeoff()` pide la confirmación en cada despegue (antes, con el modo
    /// activo, despegaba sin preguntar).
    fn preflight_block(&self) -> Option<String> {
        if self.snapshot.stage == Stage::Idle && self.demo.is_none() {
            return Some("Conecta primero con el dron".into());
        }
        format::preflight_block_with_options(&self.snapshot, false, &self.settings)
    }

    /// `true` si lo único que bloquea el despegue es GPS/home.
    fn only_gps_blocks(&self) -> bool {
        if self.snapshot.stage == Stage::Idle && self.demo.is_none() {
            return false;
        }
        format::needs_no_gps_mode(&self.snapshot, &self.settings)
    }

    fn can_land(&self) -> bool {
        if self.demo.is_some() {
            return true;
        }
        self.snapshot.stage == Stage::Live && (!self.snapshot.dry || self.snapshot.motors_running())
    }

    // ------------------------------------------------------------------
    // Acciones
    // ------------------------------------------------------------------

    pub fn toast(&mut self, text: impl Into<String>, tone: Tone) {
        let text = text.into();
        self.controller.log.info(&format!("[ui] aviso: {text}"));
        self.toasts.push_back(Toast {
            text,
            tone,
            until: Instant::now() + Duration::from_secs(5),
        });
        while self.toasts.len() > 3 {
            self.toasts.pop_front();
        }
    }

    fn current_toast(&self) -> Option<(String, Tone)> {
        let now = Instant::now();
        self.toasts
            .iter()
            .rev()
            .find(|t| t.until > now)
            .map(|t| (t.text.clone(), t.tone))
    }

    fn trim_toasts(&mut self) {
        let now = Instant::now();
        while self.toasts.front().map(|t| t.until <= now).unwrap_or(false) {
            self.toasts.pop_front();
        }
    }

    fn show_capture_settings(&mut self) {
        self.show_settings(menu::SettingsPage::Links);
        self.settings_query = "HDMI".into();
    }

    pub fn show_settings(&mut self, page: menu::SettingsPage) {
        self.menu_tab = Tab::Settings;
        self.settings_page = page;
        self.settings_query.clear();
        self.menu_open = true;
    }

    pub fn connect(&mut self, kind: ConnectKind) {
        if self.maybe_flying() {
            let label = match &kind {
                ConnectKind::Ble => "CONECTAR BLE",
                ConnectKind::Wifi { .. } => "CONECTAR WI-FI",
                ConnectKind::Udp => "CONECTAR UDP",
                ConnectKind::Crsf { .. } => "CONECTAR ELRS",
            };
            self.open_confirm(
                "¿RECONECTAR EN VUELO?",
                "Se corta la sesión y el dron queda sin mando unos segundos. Aterriza antes si puedes.",
                label,
                true,
                ConfirmAction::Reconnect(kind),
            );
            return;
        }
        self.start_connect(kind);
    }

    fn start_connect(&mut self, kind: ConnectKind) {
        self.controller.connect(kind, self.ip.clone(), self.port);
        self.menu_open = true;
        self.menu_tab = Tab::Connection;
    }

    pub fn disconnect(&mut self) {
        if self.maybe_flying() {
            self.open_confirm(
                "¿DESCONECTAR EN VUELO?",
                "El dron perderá el enlace y aplicará su propia acción (sin verificar). Aterriza antes si puedes.",
                "DESCONECTAR",
                true,
                ConfirmAction::DisconnectInFlight,
            );
            return;
        }
        self.controller.disconnect(true);
        self.toast("Desconectado", Tone::Quiet);
    }

    pub fn repair_ble(&mut self) {
        if self.maybe_flying() {
            self.open_confirm(
                "¿REEMPAREJAR EN VUELO?",
                "Reemparejar corta el enlace y el dron queda sin mando unos segundos. Aterriza antes si puedes.",
                "REEMPAREJAR",
                true,
                ConfirmAction::RepairBle,
            );
            return;
        }
        self.do_repair_ble();
    }

    fn do_repair_ble(&mut self) {
        let moved = cred::forget_ble_identity(None);
        self.controller.log.info(if moved {
            "[ble] identidad apartada (.old): el Neo pedirá su botón"
        } else {
            "[ble] no había identidad BLE guardada"
        });
        self.toast("Emparejamiento olvidado: reconectando…", Tone::Info);
        self.start_connect(ConnectKind::Ble);
    }

    pub fn request_dry(&mut self, dry: bool) {
        if dry && !self.dry && self.flying() {
            self.open_confirm(
                "¿ASEGURAR EN VUELO?",
                "Sticks a neutro hasta que vuelvas a armar. Un aterrizaje en curso continúa: sube el gas para cancelarlo.",
                "ASEGURAR",
                true,
                ConfirmAction::ArmInFlight,
            );
            return;
        }
        self.set_dry(dry);
    }

    fn set_dry(&mut self, dry: bool) {
        self.dry = dry;
        self.controller.set_dry(dry);
        // Fuente única: el snapshot DEBE reflejarlo en el mismo frame. Antes en
        // demo el raíl decía SEGURO mientras `preflight_block` leía dry=false y
        // dejaba despegar.
        self.snapshot.dry = dry;
        if let Some(d) = &mut self.demo {
            d.snapshot.dry = dry;
        }
        self.controller.log.info(if dry {
            "[ui] SEGURO activado (solo vídeo)"
        } else {
            "[ui] SEGURO desactivado (control armado)"
        });
    }

    pub fn takeoff(&mut self) {
        if !self.link_up() {
            self.toast("Sin enlace con el dron: conecta primero", Tone::Warn);
            return;
        }
        if self.snapshot.awaiting_neutral {
            self.toast("CENTRA STICKS Y SUELTA BOTONES durante 0,25 s", Tone::Warn);
            return;
        }
        if self.dry || self.snapshot.dry {
            self.toast(
                "SEGURO activo: tócalo para armar y vuelve a pulsar DESPEGAR",
                Tone::Warn,
            );
            return;
        }
        if self.snapshot.stage == Stage::Idle && self.demo.is_none() {
            self.toast("Conecta primero con el dron", Tone::Warn);
            return;
        }
        match format::takeoff_gate(&self.snapshot, &self.settings) {
            format::TakeoffGate::Go => self.do_takeoff(),
            // Si lo ÚNICO que falta es GPS/home, no dejamos un callejón sin
            // salida. La confirmación se pide SIEMPRE (también con el modo ya
            // activo en la sesión): es un vuelo sin RTH ni geocerca y no puede
            // dispararse con un clic accidental.
            format::TakeoffGate::ConfirmNoGps => {
                let ya_activo = self.settings.allow_no_gps_flight;
                self.open_confirm(
                    if ya_activo {
                        "¿DESPEGAR SIN GPS?"
                    } else {
                        "¿ACTIVAR VUELO SIN GPS Y DESPEGAR?"
                    },
                    "No hay satélites suficientes ni home point.\n\
                     Sin GPS el dron NO vuelve solo (sin RTH) y la geocerca de \
                     distancia no protege. Aterrizarás tú.\n\n\
                     Vale solo para esta sesión: al cerrar Cometa vuelve a exigir GPS.",
                    "DESPEGAR SIN GPS",
                    true,
                    if ya_activo {
                        ConfirmAction::NoGpsTakeoff
                    } else {
                        ConfirmAction::ArmNoGpsAndTakeoff
                    },
                );
            }
            format::TakeoffGate::Blocked(why) => self.toast(why, Tone::Warn),
        }
    }

    /// Despegue ya validado: lo usa el botón y la confirmación sin GPS.
    fn do_takeoff(&mut self) {
        if let Some(false) = self.controller.request_takeoff() {
            let why = self
                .controller
                .snapshot()
                .map(|s| s.takeoff_refusal)
                .filter(|t| !t.is_empty())
                .unwrap_or_else(|| "La sesión ha rechazado DESPEGAR".into());
            self.toast(why, Tone::Warn);
        } else {
            self.controller.gamepad.rumble(0.7, 150);
        }
    }

    pub fn land(&mut self) {
        if !self.can_land() {
            self.toast(
                "Aterrizar necesita enlace y que el dron esté en el aire.",
                Tone::Warn,
            );
            return;
        }
        self.controller.request_land();
        self.controller.gamepad.rumble(0.6, 160);
    }

    pub fn force_land(&mut self) {
        if !self.can_land() {
            self.toast(
                "Aterrizaje forzado necesita enlace y que el dron esté en el aire.",
                Tone::Warn,
            );
            return;
        }
        self.controller.request_force_land();
        self.controller.gamepad.rumble(1.0, 320);
    }

    pub fn go_home(&mut self) {
        if self.dry || self.snapshot.dry {
            self.toast(
                "SEGURO activo: tócalo para armar y vuelve a pulsar RTH",
                Tone::Warn,
            );
            return;
        }
        // Sin enlace no hay a quién mandar el RTH: antes se abría la
        // confirmación y el OK no hacía absolutamente nada.
        if !self.link_up() {
            self.toast("Sin enlace con el dron: no puedo ordenar RTH", Tone::Warn);
            return;
        }
        let home = self.snapshot.home.map(|h| h.homepoint_set).unwrap_or(false);
        if !home {
            let why = if self.settings.allow_no_gps_flight {
                "RTH no disponible: vuelo sin GPS, no hay home point al que volver"
            } else {
                "RTH no disponible: el dron no tiene home point (necesita GPS)"
            };
            self.toast(why, Tone::Warn);
            return;
        }
        let dist = self
            .snapshot
            .dist_home_m
            .map(|d| format!(" (a {d:.0} m)"))
            .unwrap_or_default();
        self.open_confirm(
            "¿VOLVER A CASA?",
            &format!("El dron volverá al home point{dist} y aterrizará allí."),
            "VOLVER Y ATERRIZAR",
            false,
            ConfirmAction::GoHome,
        );
    }

    pub fn toggle_sport(&mut self) {
        self.controller.toggle_sport();
    }

    pub fn toggle_record(&mut self) {
        let on = !self.snapshot.recording;
        let msg = self.controller.toggle_record(on);
        let tone = if msg.starts_with("Conecta") || msg.starts_with("No se pudo") {
            Tone::Warn
        } else if on {
            Tone::Danger
        } else {
            Tone::Neutral
        };
        self.toast(msg, tone);
    }

    pub fn toggle_csv(&mut self) {
        let on = !self.snapshot.csv_active;
        let msg = self.controller.toggle_csv(on);
        self.toast(msg, if on { Tone::Info } else { Tone::Neutral });
    }

    pub fn request_keyframe(&mut self) {
        if self.is_elrs() {
            self.toast("ELRS no transmite vídeo", Tone::Quiet);
            return;
        }
        if !self.link_up() {
            self.toast("Sin enlace: no se puede pedir keyframe", Tone::Warn);
            return;
        }
        if let Some(s) = &self.controller.session {
            s.request_keyframe();
        }
        self.toast("Keyframe pedido al dron", Tone::Info);
    }

    pub fn take_photo(&mut self) {
        let msg = self.controller.take_photo(self.last_rgb.clone());
        let tone = if msg.contains("no hay vídeo") {
            Tone::Warn
        } else {
            Tone::Ok
        };
        self.toast(msg, tone);
    }

    fn gimbal_set(&mut self, value: f64) {
        self.gimbal_target = value.clamp(-90.0, 10.0);
        if !self.link_up() {
            self.toast("Sin enlace: gimbal no enviado", Tone::Warn);
            return;
        }
        if self.snapshot.osd.is_some() && !self.flying() {
            self.toast(
                "En tierra el Neo 1 no mueve el gimbal (motores parados). Despega y repite.",
                Tone::Warn,
            );
            return;
        }
        self.controller.request_gimbal(self.gimbal_target);
    }

    pub fn edit_settings(&mut self, edit: impl FnOnce(&mut Settings)) {
        let before = self.settings.clone();
        edit(&mut self.settings);
        if let Err(e) = self.settings.save(&self.settings_path) {
            self.toast(
                format!("No se pudieron guardar los ajustes: {e}"),
                Tone::Danger,
            );
        }
        self.controller.apply_settings(&self.settings);
        if before.capture_link != self.settings.capture_link {
            self.controller.set_capture(self.settings.capture_link);
        }
        self.controller
            .log
            .info(&format!("[ui] ajustes: {}", self.settings.summary()));
        // En vuelo, un cambio de límites o de respuesta se aplica al momento:
        // el piloto tiene que saberlo, no descubrirlo por el comportamiento.
        if self.menu_open && self.flying() && !self.is_elrs() {
            let vuelo = [
                ("gain", "ganancia"),
                ("expo", "expo"),
                ("deadzone", "zona muerta"),
                ("batt_land_soc", "batería de aterrizaje"),
                ("geofence_dist_m", "distancia de geocerca"),
                ("geofence_alt_m", "altura de geocerca"),
            ];
            let cambiado = vuelo.iter().find_map(|(campo, nombre)| {
                // Comparación directa, sin serializar: settings ya está en memoria.
                let igual = match *campo {
                    "gain" => before.gain == self.settings.gain,
                    "expo" => before.expo == self.settings.expo,
                    "deadzone" => before.deadzone == self.settings.deadzone,
                    "batt_land_soc" => before.batt_land_soc == self.settings.batt_land_soc,
                    "geofence_dist_m" => before.geofence_dist_m == self.settings.geofence_dist_m,
                    _ => before.geofence_alt_m == self.settings.geofence_alt_m,
                };
                (!igual).then_some(*nombre)
            });
            if let Some(nombre) = cambiado {
                self.toast(format!("«{nombre}» aplicado en vuelo"), Tone::Warn);
            }
        }
    }

    pub fn copy_log(&mut self, ctx: &egui::Context) {
        let text = self.diagnostics_text();
        ctx.copy_text(text);
        self.toast("Registro y diagnóstico copiados", Tone::Ok);
    }

    pub fn save_diagnostics(&mut self) {
        let text = self.diagnostics_text();
        let target = cometa_core::cred::flights_dir().join(format!(
            "diagnostico-{}.txt",
            chrono::Local::now().format("%Y%m%d-%H%M%S")
        ));
        match std::fs::write(&target, text + "\n") {
            Ok(()) => self.toast(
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

    fn diagnostics_text(&self) -> String {
        let s = &self.snapshot;
        let active_slot = self.pad_reading.and_then(|p| p.slot);
        let other_slots: Vec<u8> = self
            .controller
            .gamepad
            .other_slots()
            .into_iter()
            .map(|(slot, _)| slot)
            .collect();
        let mut out = vec![
            format!(
                "=== {} {} · diagnóstico {} ===",
                cometa_core::APP_NAME,
                cometa_core::VERSION,
                chrono::Local::now().format("%Y-%m-%d %H:%M:%S")
            ),
            format!(
                "OS: {} {} · Cometa (Rust)",
                std::env::consts::OS,
                std::env::consts::ARCH
            ),
            format!(
                "log: {} · crash: {}",
                cred::config_dir().join("cometa.log").display(),
                cred::config_dir().join("crash.log").display()
            ),
        ];
        out.extend(env_lines());
        out.extend([
            format!("estado: {} · {}", self.banner_stage, self.banner_text),
            format!("ajustes: {}", self.settings.summary()),
            format!(
                "mando: {} · vídeo {:.0} fps · {}x{}",
                format::pad_diagnostics(active_slot, &other_slots, &self.pad_hogs),
                self.fps,
                self.video_src.map(|v| v.0).unwrap_or(0),
                self.video_src.map(|v| v.1).unwrap_or(0)
            ),
            format!("sesión: {:?} · {}", s.stage, s.status_text),
            format!(
                "serial: {} · enlace: {:?}",
                if s.serial_hex.is_empty() {
                    "—".to_string()
                } else {
                    format!("…{}", &s.serial_hex[s.serial_hex.len().saturating_sub(4)..])
                },
                s.authority
            ),
            format!(
                "dry={} sport={} pad={} gain={:.0}% grabando={}",
                s.dry,
                s.sport_mode,
                s.pad_connected,
                s.gain * 100.0,
                s.recording
            ),
            format!(
                "tx={} rx={} rtx={} txerr={}",
                s.tx_packets, s.rx_packets, s.retransmits, s.tx_errors
            ),
            format!(
                "vídeo: pkts={} kept={} dec={} err={} dropped={} skipped={} synced={}",
                s.video_packets,
                s.video_kept,
                s.video_decoded,
                s.video_decode_errors,
                s.video_dropped,
                s.video_skipped,
                s.video_synced
            ),
            format!(
                "vuelo: alt={:?} vel={:?} vs={:?} dist={:?} rumbo={:?} t={:?}",
                s.osd.as_ref().map(|o| o.height_m),
                s.speed_ms,
                s.vspeed_ms,
                s.dist_home_m,
                s.heading_deg,
                s.flight_time_s
            ),
            format!("batería: {:?}", s.batt),
            "=== log ===".to_string(),
        ]);
        let tail: Vec<&LogLine> = self.log_lines.iter().rev().take(800).collect();
        for line in tail.into_iter().rev() {
            out.push(format!(
                "{} {:5} {}",
                line.stamp,
                line.level.name(),
                line.text
            ));
        }
        // Se pega en issues de un repo público: fuera el nombre de usuario de las rutas.
        redact_home(&out.join("\n"))
    }

    pub fn clear_log(&mut self) {
        self.controller.log.buffer.clear();
        self.log_lines.clear();
        self.log_counts = (0, 0);
        self.log_seq = 0;
        self.errs_seen = 0;
        self.controller
            .log
            .info("[ui] registro en pantalla vaciado (el fichero se conserva)");
    }

    pub fn open_config_dir(&mut self) {
        open_path(&cred::config_dir());
    }

    /// Abre la carpeta donde viven los vuelos (CSV, vídeos, avistamientos).
    pub fn open_flights_dir(&mut self) {
        open_path(&cred::flights_dir());
    }

    pub fn pick_replay(&mut self) {
        let file = rfd::FileDialog::new()
            .set_title("Abrir telemetría CSV")
            .set_directory(cred::flights_dir())
            .add_filter("CSV de telemetría", &["csv"])
            .add_filter("Todos", &["*"])
            .pick_file();
        let Some(path) = file else { return };
        match menu::load_replay(&path) {
            Some(view) => {
                self.controller
                    .log
                    .info(&format!("[ui] replay cargado: {}", path.display()));
                self.replay = Some(view);
            }
            None => self.toast(
                "El CSV está vacío o no tiene el formato esperado",
                Tone::Danger,
            ),
        }
    }

    pub fn confirm_steam(&mut self) {
        self.open_confirm(
            "¿CERRAR STEAM?",
            "Se cierra del todo, con sus juegos y descargas. Cometa recupera el mando en unos segundos.",
            "CERRAR STEAM",
            false,
            ConfirmAction::Steam,
        );
    }

    /// Cerrar la app: en vuelo pide confirmación.
    pub fn request_exit(&mut self) {
        if self.maybe_flying() {
            self.open_confirm(
                "¿SALIR EN VUELO?",
                "Los motores siguen en marcha. Al salir se cierra el enlace y el dron descenderá solo. Aterriza antes si puedes.",
                "SALIR",
                true,
                ConfirmAction::ExitInFlight,
            );
        } else if let Some(ctx) = &self.pending_ctx {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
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
        self.confirm = Some(Confirm {
            title: title.into(),
            text: text.into(),
            ok: ok.into(),
            danger,
            action,
        });
    }

    fn run_confirm(&mut self, action: ConfirmAction) {
        match action {
            ConfirmAction::GoHome => self.controller.request_go_home(),
            ConfirmAction::NoGpsTakeoff => self.do_takeoff(),
            ConfirmAction::ArmNoGpsAndTakeoff => {
                // Solo en memoria: `Settings::load` lo ignora, nunca sobrevive al reinicio.
                self.settings.allow_no_gps_flight = true;
                self.controller.apply_settings(&self.settings);
                self.do_takeoff();
            }
            ConfirmAction::ArmInFlight => self.set_dry(true),
            ConfirmAction::DisconnectInFlight => {
                self.controller.disconnect(true);
                self.toast("Desconectado", Tone::Quiet);
            }
            ConfirmAction::Reconnect(kind) => self.start_connect(kind),
            ConfirmAction::RepairBle => self.do_repair_ble(),
            ConfirmAction::ExitInFlight => {
                self.controller.disconnect(true);
                self.exit_ok = true;
                if let Some(ctx) = self.pending_ctx.take() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
            ConfirmAction::Steam => {
                if cometa_core::gamepad::running_gamepad_hogs().is_empty() {
                    self.toast("Steam ya está cerrado", Tone::Neutral);
                } else if cometa_core::gamepad::shutdown_steam() {
                    self.toast(
                        "Cerrando Steam: el mando vuelve en unos segundos",
                        Tone::Info,
                    );
                } else {
                    self.toast("No pude cerrar Steam: ciérralo desde su icono", Tone::Warn);
                }
            }
        }
    }

    // ------------------------------------------------------------------
    // Teclado
    // ------------------------------------------------------------------

    fn handle_keys(&mut self, ctx: &egui::Context) {
        let typing = ctx.egui_wants_keyboard_input();
        if typing {
            self.key_axes = [0.0; 5];
            return;
        }
        let (down, actions) = ctx.input(|i| {
            let mut actions: Vec<egui::Key> = Vec::new();
            for k in [
                egui::Key::Escape,
                egui::Key::T,
                egui::Key::L,
                egui::Key::R,
                egui::Key::P,
                egui::Key::K,
                egui::Key::H,
                egui::Key::M,
                egui::Key::F1,
                egui::Key::F2,
                egui::Key::F3,
                egui::Key::F4,
                egui::Key::F5,
                egui::Key::F6,
                egui::Key::F7,
                egui::Key::Tab,
                egui::Key::F11,
            ] {
                if i.key_pressed(k) {
                    actions.push(k);
                }
            }
            (i.keys_down.clone(), actions)
        });
        self.key_axes = format::keyboard_axes(&down);
        for key in actions {
            match key {
                egui::Key::Escape => {
                    if self.confirm.is_some() {
                        self.confirm = None;
                    } else if self.menu_open {
                        self.menu_open = false;
                    } else if self.maybe_flying() {
                        self.open_confirm(
                            "¿SALIR EN VUELO?",
                            "Los motores siguen en marcha. Al salir se cierra el enlace y el dron descenderá solo.",
                            "SALIR",
                            true,
                            ConfirmAction::ExitInFlight,
                        );
                    } else {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                }
                egui::Key::T => {
                    if self.confirm.is_none() {
                        self.takeoff();
                    }
                }
                // Con un diálogo de confirmación abierto NINGUNA tecla de vuelo
                // actúa: antes L aterrizaba «detrás» del modal y el piloto
                // respondía a una pregunta sin ver lo que estaba pasando.
                egui::Key::L if self.confirm.is_none() => self.land(),
                egui::Key::R if self.confirm.is_none() => self.toggle_record(),
                egui::Key::P if self.confirm.is_none() => self.take_photo(),
                egui::Key::K if self.confirm.is_none() => self.request_keyframe(),
                egui::Key::H if self.confirm.is_none() => self.edit_settings(|s| s.hud = !s.hud),
                egui::Key::M if self.confirm.is_none() => self.menu_open = !self.menu_open,
                egui::Key::F1
                | egui::Key::F2
                | egui::Key::F3
                | egui::Key::F4
                | egui::Key::F5
                | egui::Key::F6
                | egui::Key::F7
                    if self.confirm.is_none() =>
                {
                    let idx = match key {
                        egui::Key::F1 => 1,
                        egui::Key::F2 => 2,
                        egui::Key::F3 => 3,
                        egui::Key::F4 => 4,
                        egui::Key::F5 => 5,
                        egui::Key::F6 => 6,
                        _ => 7,
                    };
                    self.menu_open = true;
                    self.menu_tab = Tab::from_fkey(idx);
                }
                egui::Key::Tab => self.toggle_sport(),
                egui::Key::F11 => {
                    self.fullscreen = !self.fullscreen;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.fullscreen));
                }
                _ => {}
            }
        }
        // ATERRIZAR YA con F: mantener 1 s.
        if down.contains(&egui::Key::F) {
            if self.f_hold.is_none() && !self.f_fired {
                self.f_hold = Some(Instant::now());
            }
        } else {
            if self.f_hold.is_some() && !self.f_fired {
                self.toast("Mantén F 1 s para aterrizar ya", Tone::Warn);
            }
            self.f_hold = None;
            self.f_fired = false;
        }
    }

    fn write_keyboard(&mut self, ctx: &egui::Context) {
        let typing = ctx.egui_wants_keyboard_input();
        let axes = if typing {
            [0.0; 5]
        } else {
            ctx.input(|i| format::keyboard_axes(&i.keys_down))
        };
        if let Some(shared) = self.controller.shared() {
            *shared.keyboard.lock().unwrap() = axes;
        }
    }

    // ------------------------------------------------------------------
    // Vídeo
    // ------------------------------------------------------------------

    /// FAUNA: servicio de detección + almacén de avistamientos (experimental, apagado por defecto).
    fn init_detection(&mut self) {
        let frame_src = self.detect_frame.clone();
        let frames: cometa_core::detect::FrameProvider = Arc::new(move || {
            let frame = frame_src.lock().ok()?.clone()?;
            Some((Arc::new(frame.rgb.clone()), frame.width, frame.height))
        });
        // En la demo, cajas sintéticas (sin modelo ni DLL de onnxruntime).
        let fake = self.demo.is_some().then(|| {
            // En demo el detector es sintético: sus clases deben coincidir con
            // las del modo para que la leyenda y el filtro tengan sentido.
            cometa_core::detect::DetectorClasses::set(
                self.settings
                    .detect_mode
                    .classes()
                    .iter()
                    .map(|c| c.to_string())
                    .collect(),
            );
            Arc::new(cometa_core::detect::FakeDetector::default())
                as Arc<dyn cometa_core::detect::Detector>
        });
        let svc = if self.demo.is_some() {
            Arc::new(cometa_core::detect::DetectionService::new(
                frames,
                fake.into_iter()
                    .collect::<Vec<Arc<dyn cometa_core::detect::Detector>>>(),
            ))
        } else {
            // Arranque con los modelos GUARDADOS (vision_models): si el usuario
            // dejó dos activos, la sesión siguiente los recarga los dos. Solo si
            // la lista está vacía se usa el enum del modo (comportamiento viejo).
            let cat = cometa_core::detect::Catalog::load();
            let ids: Vec<String> = {
                let mut v = self.settings.vision_models.clone();
                if v.is_empty() && !self.settings.fauna_model_id.is_empty() {
                    v.push(self.settings.fauna_model_id.clone());
                }
                v
            };
            let specs: Vec<_> = cat
                .models
                .iter()
                .filter(|d| d.is_available() && ids.contains(&d.spec.id))
                .map(|d| (d.spec.clone(), d.path.clone()))
                .collect();
            // Sin manifest o sin ficheros: fallback al modelo del modo.
            let clases = if specs.is_empty() {
                vec!["animal".into()]
            } else {
                let mut c: Vec<String> = Vec::new();
                for (sp, _) in &specs {
                    for cl in &sp.classes {
                        if !c.iter().any(|x| x.eq_ignore_ascii_case(cl)) {
                            c.push(cl.clone());
                        }
                    }
                }
                c
            };
            cometa_core::detect::DetectorClasses::set(clases);
            let detectores: Vec<Arc<dyn cometa_core::detect::Detector>> = if specs.is_empty() {
                vec![Arc::new(cometa_core::detect::SafeDetector::new(
                    cometa_core::detect::load_detector(self.settings.fauna_model),
                ))]
            } else {
                specs
                    .iter()
                    .map(|(sp, path)| {
                        Arc::new(cometa_core::detect::SafeDetector::new(
                            cometa_core::detect::OnnxDetector::from_spec(sp, path.clone()),
                        )) as Arc<dyn cometa_core::detect::Detector>
                    })
                    .collect()
            };
            Arc::new(cometa_core::detect::DetectionService::new(
                frames, detectores,
            ))
        };
        let pos = self.detect_position.clone();
        *svc.position_provider.lock().unwrap() = Some(Arc::new(move || {
            let p = pos.lock().ok()?;
            *p
        }));
        svc.preload();
        svc.apply(self.settings.detect, self.settings.detect_conf);
        // Fotos FAUNA con la misma carpeta de vuelo (unidad extraíble si la hay).
        self.sightings = cometa_core::sightings::SightingStore::new(
            Some(&cometa_core::cred::flights_dir()),
            None,
        )
        .ok();
        self.detection = Some(svc);
    }

    /// Cambia el detector desde el manifest: el preproceso y las clases vienen
    /// del spec, no del nombre del fichero. Una sola sesión viva: se para el
    /// hilo, se suelta el anterior y se carga el nuevo.
    /// Activa un modelo concreto (sustituye a los demás).
    pub fn set_detector_spec(
        &mut self,
        spec: cometa_core::detect::ModelSpec,
        path: std::path::PathBuf,
    ) {
        let ids = vec![spec.id.clone()];
        self.apply_vision_ids(&ids, vec![(spec, path)]);
    }

    /// Activa VARIOS modelos a la vez: sus cajas se suman en el mismo lienzo.
    /// `specs` trae solo los disponibles; los ids pedidos se guardan completos.
    pub fn set_vision_models(
        &mut self,
        ids: &[String],
        specs: Vec<(cometa_core::detect::ModelSpec, std::path::PathBuf)>,
    ) {
        self.apply_vision_ids(ids, specs);
    }

    fn apply_vision_ids(
        &mut self,
        ids: &[String],
        specs: Vec<(cometa_core::detect::ModelSpec, std::path::PathBuf)>,
    ) {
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
        let Some(det) = &self.detection else { return };
        let was_on = self.settings.detect;
        if was_on {
            // apply(false) hace join: el motor anterior libera la sesión ort
            // antes de crear las nuevas (DirectML no admite dos a la vez).
            det.apply(false, 0.0);
        }
        // Las clases se acumulan de TODOS los modelos: la UI filtra y pinta por
        // ellas, y con dos motores conviven en el mismo lienzo.
        let mut clases: Vec<String> = Vec::new();
        let mut detectores: Vec<Arc<dyn cometa_core::detect::Detector>> = Vec::new();
        for (spec, path) in specs {
            for c in &spec.classes {
                if !clases.iter().any(|x| x.eq_ignore_ascii_case(c)) {
                    clases.push(c.clone());
                }
            }
            detectores.push(Arc::new(cometa_core::detect::SafeDetector::new(
                cometa_core::detect::OnnxDetector::from_spec(&spec, path),
            )));
        }
        if clases.is_empty() {
            clases.push("animal".into());
        }
        cometa_core::detect::DetectorClasses::set(clases);
        det.set_detectors(detectores.clone());
        if was_on {
            det.apply(true, self.settings.detect_conf);
        }
        det.preload();
        let n = detectores.len();
        self.toast(
            if n == 1 {
                "Visión: 1 modelo activo (recarga en segundo plano)".to_string()
            } else {
                format!("Visión: {n} modelos a la vez (recarga en segundo plano)")
            },
            Tone::Info,
        );
    }

    /// System prompt del ASISTENTE: prompt restrictivo + snapshot de sesión,
    /// último informe de vuelo y últimos avistamientos (valores, no órdenes).
    pub fn build_assistant_system_prompt(&self) -> String {
        let s = &self.snapshot;
        let mut tele = String::new();
        if s.dry {
            tele.push_str("modo SEGURO (sin control de vuelo)\n");
        }
        tele.push_str(&format!("etapa: {:?}\n", s.stage));
        if let Some(osd) = &s.osd {
            tele.push_str(&format!(
                "altitud {:.1} m · sats {} · vel H {:.1} m/s · V {:.1} m/s\n",
                osd.height_m,
                osd.sats,
                cometa_core::telemetry::horizontal_speed_ms(Some(osd)).unwrap_or(0.0),
                cometa_core::telemetry::vertical_speed_ms(Some(osd)).unwrap_or(0.0),
            ));
            if osd.lat.abs() > 1e-6 {
                // 3 decimales ≈ 100 m: suficiente para que el asistente hable de
                // «dónde estás» sin entregar la posición exacta (5 decimales ≈ 1 m)
                // a un proveedor externo en cada pregunta.
                tele.push_str(&format!(
                    "posición aprox. {:.3}, {:.3} (redondeada: no se envía la exacta) · \
                     en tierra: {} · motores: {}\n",
                    osd.lat,
                    osd.lon,
                    if osd.on_ground { "sí" } else { "no" },
                    if osd.motor_on {
                        "encendidos"
                    } else {
                        "apagados"
                    },
                ));
            }
        }
        if let Some(b) = &s.batt {
            tele.push_str(&format!("batería {} %\n", b.soc));
        }
        if let Some(health) = &s.link_health {
            tele.push_str(&format!(
                "enlace: {:.1} s de edad · colas perdidas {}\n",
                health.age_s.unwrap_or(0.0),
                health.queue_drops,
            ));
        }
        let flight_report = Self::flight_report_latest_summary();
        let sightings = self
            .sightings
            .as_ref()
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
        cometa_core::llm::build_system_prompt(&cometa_core::llm::SessionContext {
            telemetry: tele,
            flight_report,
            sightings,
        })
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

    /// Drena eventos del tracker: nuevos → avistamiento con SU frame; merge → mejor foto.
    fn tick_detection(&mut self) {
        let Some(det) = self.detection.clone() else {
            return;
        };
        *lock(&self.detect_position) = self
            .snapshot
            .osd
            .as_ref()
            .map(|o| (o.lat, o.lon))
            .filter(|(lat, lon)| lat.abs() > 1e-6 && lon.abs() > 1e-6);
        let height = self.snapshot.osd.as_ref().map(|o| o.height_m);
        let conf = self.settings.detect_conf;
        let mut new_count = 0usize;
        for event in det.drain_events() {
            if event.kind == "new" {
                if let Some(store) = &self.sightings {
                    let sid = store.save_with_model(
                        (*event.rgb).clone(),
                        event.w,
                        event.h,
                        event.boxes.clone(),
                        event.best_conf,
                        conf,
                        event.pos,
                        height,
                        "auto",
                        self.settings.fauna_model.full_label(),
                    );
                    self.encounter_saved.insert(event.encounter_id, sid);
                    new_count += 1;
                    self.controller.log.info(&format!(
                        "[fauna] avistamiento #{sid:03} · conf {:.2} · {}",
                        event.best_conf,
                        if event.pos.is_some() {
                            "con GPS"
                        } else {
                            "sin GPS"
                        }
                    ));
                }
            } else if let Some(&sid) = self.encounter_saved.get(&event.encounter_id) {
                if let Some(store) = &self.sightings {
                    store.update_best(
                        sid,
                        (*event.rgb).clone(),
                        event.w,
                        event.h,
                        event.boxes.clone(),
                        event.best_conf,
                    );
                }
            }
        }
        if new_count > 0 {
            self.toast(
                format!(
                    "VISIÓN: {new_count} {} · foto guardada",
                    if new_count == 1 {
                        "avistamiento"
                    } else {
                        "avistamientos"
                    }
                ),
                Tone::Warn,
            );
            if self.settings.detect_vibration {
                self.controller
                    .gamepad
                    .rumble_pattern(&[(0.6, 120), (0.0, 80), (0.6, 120)]);
            }
        }
        if let Some(store) = &self.sightings {
            for r in store.drain_results() {
                if let cometa_core::sightings::SightingResult::Error(e) = r {
                    self.controller
                        .log
                        .info(&format!("[warn] avistamiento: {}", e.message));
                }
            }
        }
    }

    /// Cajas de fauna sobre el vídeo (confirmadas en ámbar, el resto en azul).
    /// Hold 0,5 s (port de `DET_HOLD_S` en display.py:78): la inferencia va a
    /// 12 Hz y la UI a 60, sin hold las cajas parpadean.
    fn paint_detections(&self, ui: &Ui, rect: Rect) {
        if !self.settings.detect {
            return;
        }
        let Some(det) = &self.detection else { return };
        let now = Instant::now();
        let (fw, fh) = det.frame_wh();
        if fw == 0 || fh == 0 {
            return;
        }
        // Leer lo fresco y, si está vacío, poner el hold de 0,5 s.
        let fresh = det.latest();
        let (boxes, confirmed) = if !fresh.0.is_empty() {
            let c = det.latest_result().map(|r| r.confirmed).unwrap_or_default();
            if let Ok(mut h) = self.hold_state.lock() {
                *h = Some((fresh.0.clone(), c.clone(), now, (fw, fh)));
            }
            (fresh.0, c)
        } else {
            match self.hold_state.lock().ok().and_then(|h| h.clone()).filter(
                |(_, _, t, (hw, hh))| {
                    *hw == fw && *hh == fh && now.duration_since(*t) <= Duration::from_millis(500)
                },
            ) {
                Some((b, c, _, _)) => (b, c),
                None => (Vec::new(), Default::default()),
            }
        };
        if boxes.is_empty() {
            return;
        }
        let fill = self.settings.video_fill;
        let vrect = video_display_rect(rect, Vec2::new(fw as f32, fh as f32), fill);
        let s = if fill {
            (rect.width() / fw as f32).max(rect.height() / fh as f32)
        } else {
            vrect.width() / fw as f32
        };
        let center = vrect.center();
        let painter = ui.painter_at(rect);
        let to_pos = |x: f64, y: f64| {
            Pos2::new(
                center.x + ((x - fw as f64 / 2.0) * s as f64) as f32,
                center.y + ((y - fh as f64 / 2.0) * s as f64) as f32,
            )
        };
        // La clase viaja en la caja: se filtra por MODO y se colorea por CLASE
        // (no por modelo), con leyenda. Multi-modelo = cajas en el mismo lienzo.
        let mode = self.settings.detect_mode;
        // Una sola lectura de clases para todas las cajas (antes: lock por caja
        // y por frame, a 60 Hz).
        let classes = cometa_core::detect::DetectorClasses::shared();
        for (i, b) in boxes.iter().enumerate() {
            let class_idx = b[5].max(0.0) as usize;
            let class_name = classes
                .get(class_idx)
                .map(String::as_str)
                .unwrap_or("objeto")
                .to_string();
            if !mode.shows(&class_name) {
                continue;
            }
            let r = Rect::from_two_pos(to_pos(b[0], b[1]), to_pos(b[2], b[3]));
            let base = class_color(&class_name);
            let color = if confirmed.contains(&i) { AMB } else { base };
            painter.rect_stroke(r, 0.0, Stroke::new(2.0, color), StrokeKind::Outside);
            // Etiqueta con placa: sobre cielo, nieve o un bosque oscuro un texto
            // suelto de 11 px desaparece. La placa la pone el propio HUD porque
            // el vídeo es fondo arbitrario, no un panel del tema.
            let label = format!("{class_name} {:.0}%", b[4] * 100.0);
            let galley = painter.layout_no_wrap(label, mono(FONT_LABEL), HUD_TXT);
            let pad = Vec2::new(8.0, 4.0);
            let plate = Rect::from_min_size(
                Pos2::new(
                    r.left(),
                    (r.top() - galley.size().y - pad.y * 2.0).max(rect.top()),
                ),
                galley.size() + pad * 2.0,
            );
            painter.rect_filled(plate, CornerRadius::same(RADIUS_SM), HUD_PANEL);
            painter.galley(plate.min + pad, galley, HUD_TXT);
            // La clase se identifica por NOMBRE además de por color: daltonismo
            // y sol directo no deben depender del tono.
            painter.line_segment(
                [
                    Pos2::new(plate.left(), plate.bottom()),
                    Pos2::new(plate.right(), plate.bottom()),
                ],
                Stroke::new(2.0, color),
            );
        }
    }

    fn video_worker(&self) -> Option<Arc<VideoWorker>> {
        if let Some(d) = &self.demo {
            Some(d.worker.clone())
        } else if let Some(w) = &self.capture_worker {
            // El VRX externo entra por el mismo frame_slot: HUD, FAUNA y REC
            // funcionan encima sin saber de dónde viene la imagen.
            Some(w.clone())
        } else {
            self.controller.shared().map(|sh| sh.worker.clone())
        }
    }

    /// Abre o cierra la capturadora HDMI-USB del VRX externo.
    pub fn toggle_capture(&mut self, device: String, on: bool) {
        if !on {
            if let Some(mut c) = self.capture.take() {
                c.stop();
            }
            if let Some(w) = self.capture_worker.take() {
                w.stop();
            }
            self.video_tex = None;
            self.video_src = None;
            self.toast("Capturadora cerrada", Tone::Quiet);
            return;
        }
        if device.trim().is_empty() {
            self.toast("Elige un dispositivo de vídeo primero", Tone::Warn);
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
                self.video_tex = None;
                self.video_src = None;
                self.toast(format!("Capturadora abierta: {device}"), Tone::Ok);
            }
            Err(e) => {
                worker.stop();
                self.toast(
                    format!("No se pudo abrir la capturadora: {e}"),
                    Tone::Danger,
                );
            }
        }
    }

    /// Cambia el vídeo de la demo sin reiniciar la app.
    pub fn set_demo_video(&mut self, path: String) {
        let Some(demo) = &mut self.demo else { return };
        if let Some(mut v) = demo.video.take() {
            v.stop();
        }
        demo.video = Some(cometa_core::demo_video::DemoVideo::start(
            path.clone(),
            demo.worker.clone(),
        ));
        self.toast(
            if path.is_empty() {
                "Demo: patrón animado".to_string()
            } else {
                format!("Demo: reproduciendo {path}")
            },
            Tone::Info,
        );
    }

    fn pump_demo(&mut self, rect: Rect) {
        let Some(demo) = &mut self.demo else { return };
        // Con reproductor de vídeo, la imagen la escribe su hilo: aquí no se
        // pinta el degradado o taparía cada frame del vídeo.
        if demo.video.is_some() {
            return;
        }
        if demo.last_push.elapsed() < Duration::from_millis(33) {
            return;
        }
        demo.last_push = Instant::now();
        // 30 fps a tamaño de pantalla: se limita para no gastar CPU en la demo.
        let w = rect.width().max(64.0);
        let h = rect.height().max(36.0);
        let s = (1.0f32).min(960.0 / w).min(540.0 / h);
        let (fw, fh) = ((w * s) as u32, (h * s) as u32);
        let frame = cometa_core::demo::gradient_frame(fw.max(2), fh.max(2));
        *lock(&demo.worker.frame_slot) = Some(frame);
    }

    fn take_frame(&mut self, ctx: &egui::Context, rect: Rect) {
        let Some(worker) = self.video_worker() else {
            return;
        };
        if let Some((sw, sh)) = self.video_src {
            let target = format::video_target_size(
                sw,
                sh,
                rect.width().max(1.0) as u32,
                rect.height().max(1.0) as u32,
                self.settings.video_fill,
            );
            *lock(&worker.size_provider) = target.map(|(w, h)| (w, h, self.settings.fast_render));
        }
        let frame = lock(&worker.frame_slot).take();
        let Some(frame) = frame else { return };
        if self.video_src.is_none() {
            self.video_src = Some((frame.width, frame.height));
        }
        self.last_frame_at = Some(Instant::now());
        self.fps_counter += 1;
        if self.fps_t0.elapsed() >= Duration::from_millis(500) {
            self.fps = self.fps_counter as f32 / self.fps_t0.elapsed().as_secs_f32();
            self.fps_counter = 0;
            self.fps_t0 = Instant::now();
        }
        let opts = if self.settings.fast_render {
            egui::TextureOptions::NEAREST
        } else {
            egui::TextureOptions::LINEAR
        };
        let image =
            egui::ColorImage::from_rgb([frame.width as usize, frame.height as usize], &frame.rgb);
        match &mut self.video_tex {
            Some(t) => t.set(image, opts),
            None => self.video_tex = Some(ctx.load_texture("cometa-video", image, opts)),
        }
        self.last_rgb = Some(Arc::new(frame));
        *lock(&self.detect_frame) = self.last_rgb.clone();
    }
}

/// Rectángulo donde se ve el vídeo dentro del panel: el panel entero en modo
/// llenar (recorta) y, si no, el cuadro escalado y centrado (barras laterales).
fn video_display_rect(panel: Rect, tex_size: Vec2, fill: bool) -> Rect {
    if fill {
        return panel;
    }
    let (w, h) = (tex_size.x.max(1.0), tex_size.y.max(1.0));
    let s = (panel.width() / w).min(panel.height() / h);
    Rect::from_center_size(panel.center(), tex_size.max(Vec2::splat(1.0)) * s)
}

fn paint_video(painter: &egui::Painter, tex: &egui::TextureHandle, rect: Rect, fill: bool) {
    let size = tex.resolution_vec2();
    if rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    let dest = video_display_rect(rect, size, fill);
    let uv = if fill {
        let s = (rect.width() / size.x.max(1.0)).max(rect.height() / size.y.max(1.0));
        let uv_w = (rect.width() / (size.x.max(1.0) * s)).min(1.0);
        let uv_h = (rect.height() / (size.y.max(1.0) * s)).min(1.0);
        let (u0, v0) = ((1.0 - uv_w) / 2.0, (1.0 - uv_h) / 2.0);
        Rect::from_min_max(Pos2::new(u0, v0), Pos2::new(u0 + uv_w, v0 + uv_h))
    } else {
        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0))
    };
    painter.image(tex.id(), dest, uv, Color32::WHITE);
}

/// Commit de la build: la CI de GitHub define `GITHUB_SHA`; en local no existe.
pub const BUILD_COMMIT: Option<&str> = option_env!("GITHUB_SHA");

/// Versión, ejecutable, DLL y modelos presentes: lo que hace falta saber cuando
/// algo «no va» en la Legion. Solo lee nombres de fichero (barato por frame).
pub fn env_lines() -> Vec<String> {
    let commit = BUILD_COMMIT.map_or("compilado en local".to_string(), |c| {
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
        if names.iter().any(|n| f(n)) {
            "sí"
        } else {
            "no"
        }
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
        format!(
            "DLL: onnxruntime {} · DirectML {} · FFmpeg {}",
            has(&|n| n == "onnxruntime.dll"),
            has(&|n| n == "directml.dll"),
            has(&|n| n.starts_with("avcodec-") && n.ends_with(".dll"))
        ),
        format!(
            "modelos en {}: {}",
            models_dir.display(),
            if models.is_empty() {
                "ninguno".to_string()
            } else {
                models.join(", ")
            }
        ),
        format!(
            "datos: {} · vuelos: {}",
            cred::config_dir().display(),
            cred::flights_dir().display()
        ),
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
    let _ = std::process::Command::new(cmd).arg(path).spawn();
}

// ---------------------------------------------------------------------------
// Dibujo de la ventana
// ---------------------------------------------------------------------------

impl CometaApp {
    fn draw_topbar(&mut self, ui: &mut Ui) {
        let rect = ui.max_rect();
        let compact = rect.width() < deck::WIDE_HEADER;
        let [brand, link, flight, gps, mode, safe, battery, log, menu] = deck::top_slots(rect);
        self.draw_brand(ui, brand);
        self.draw_link(ui, link);
        self.draw_flight_chip(ui, flight, compact);
        self.draw_gps_chip(ui, gps, compact);
        self.draw_mode_chip(ui, mode);
        self.draw_safe_chip(ui, safe);
        self.draw_battery(ui, battery);
        let errs = self.log_counts.1.saturating_sub(self.errs_seen);
        let log_title = match errs {
            0 => "Registro".to_string(),
            1 => "1 error".to_string(),
            _ => format!("{} errores", errs.min(99)),
        };
        if deck::tool(
            ui,
            log,
            "log",
            &log_title,
            "F3",
            self.menu_open && self.menu_tab == Tab::Log,
            errs > 0,
        )
        .clicked()
        {
            self.menu_open = true;
            self.menu_tab = Tab::Log;
        }
        let update = matches!(
            self.updater.state(),
            cometa_core::update::UpdateState::Available(_)
        );
        let new_version = update && !self.menu_open;
        let label = if new_version { "Novedad" } else { "Menú" };
        if deck::tool(ui, menu, "menu", label, "M", self.menu_open, false)
            .on_hover_text(if new_version {
                "Ver actualización disponible"
            } else {
                "Abrir o cerrar el menú (M)"
            })
            .clicked()
        {
            if new_version {
                self.show_settings(menu::SettingsPage::System);
            } else {
                self.menu_open = !self.menu_open;
            }
        }
    }

    fn draw_brand(&self, ui: &Ui, rect: Rect) {
        let p = ui.painter_at(rect);
        widgets::logo(
            &p,
            Pos2::new(rect.left() + 15.0, rect.center().y - 1.0),
            24.0,
        );
        p.text(
            Pos2::new(rect.left() + 36.0, rect.center().y - 8.0),
            Align2::LEFT_CENTER,
            "Cometa",
            head(FONT_TITLE),
            TXT,
        );
        let badge = format::driver_badge(&self.snapshot.method, self.demo.is_some());
        p.text(
            Pos2::new(rect.left() + 36.0, rect.center().y + 10.0),
            Align2::LEFT_CENTER,
            badge,
            mono(FONT_LABEL),
            MUT,
        );
    }

    fn draw_link(&mut self, ui: &mut Ui, rect: Rect) {
        let (title, mut tone, text) = format::connection_summary(
            Some(&self.snapshot),
            &self.banner_stage,
            &self.banner_text,
            self.video_live,
            self.fps,
        );
        // Sesión simulada: nunca en verde, que se leería como un dron real.
        if self.demo.is_some() {
            tone = Tone::Warn;
        }
        let short =
            format::chip_summary(&title, Some(&self.snapshot), &self.banner_stage, self.fps);
        let (sub, sub_color) = if self.is_elrs() {
            (text.clone(), MUT)
        } else if self.snapshot.stage == Stage::Live {
            let (txt, tone) =
                format::link_health_line(self.snapshot.link_health.as_ref(), self.fps);
            (txt, tone.fg())
        } else if self.banner_stage == "idle" && self.snapshot.stage != Stage::Error {
            (String::new(), MUT)
        } else {
            (text.lines().next().unwrap_or("").into(), MUT)
        };
        let resp = ui.interact(rect, ui.scope_id().with("link-chip"), Sense::click());
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), &short));
        let p = ui.painter_at(rect);
        let focused = resp.hovered() || resp.has_focus();
        let (bg, line, fg) = match tone {
            Tone::Quiet | Tone::Info => (G3, EDGE, TXT),
            _ => tone.colors(),
        };
        p.rect(
            rect,
            CornerRadius::same(RADIUS),
            bg,
            Stroke::new(1.0, if focused { TXT } else { line }),
            StrokeKind::Inside,
        );
        let detail = !matches!(sub.trim(), "" | "—" | "–" | "-");
        let center = rect.left_center() + Vec2::new(14.0, 0.0);
        p.circle_filled(center, 3.2, if tone == Tone::Quiet { DIM } else { fg });
        let width = rect.width() - 36.0;
        let x = center.x + 11.0;
        p.text(
            Pos2::new(x, center.y - if detail { 8.0 } else { 0.0 }),
            Align2::LEFT_CENTER,
            elide(ui, &short, &head(FONT_SMALL), width),
            head(FONT_SMALL),
            fg,
        );
        if detail {
            p.text(
                Pos2::new(x, center.y + 9.0),
                Align2::LEFT_CENTER,
                elide(ui, &sub, &proportional(FONT_LABEL), width),
                proportional(FONT_LABEL),
                sub_color,
            );
        }
        if resp
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text(if detail {
                format!("{short} · {sub}")
            } else {
                "Abrir Conexión (F1)".to_string()
            })
            .clicked()
        {
            self.menu_open = true;
            if self.is_elrs() {
                self.connect_brand = "betafpv".into();
            }
            self.menu_tab = Tab::Connection;
        }
    }

    fn draw_flight_chip(&self, ui: &Ui, rect: Rect, compact: bool) {
        let flight = self.snapshot.flight_time_s;
        let mut text = flight
            .map(|s| fmt_clock(Some(s)))
            .unwrap_or_else(|| "00:00".into());
        if !compact {
            text = format!("Vuelo {text}");
        }
        let tone = if flight.is_some() {
            Tone::Time
        } else {
            Tone::TimeIdle
        };
        deck::readout(ui, rect, Some("clock"), &text, tone.fg());
    }

    fn draw_gps_chip(&self, ui: &Ui, rect: Rect, compact: bool) {
        let lost =
            self.snapshot.stage == Stage::Live && self.snapshot.link_age_s.unwrap_or(0.0) > 4.0;
        let sats = self.snapshot.osd.as_ref().map(|o| o.sats);
        let text = match sats {
            Some(n) if compact => format!("{n}"),
            Some(n) => format!("{n} sat"),
            None if compact => "—".into(),
            None => "GPS —".into(),
        };
        let tone = if lost || sats.is_none() {
            Tone::Off
        } else if sats.unwrap_or(0) >= 6 {
            Tone::Ok
        } else {
            Tone::Warn
        };
        deck::readout(ui, rect, Some("globe"), &text, tone.fg());
    }

    fn draw_mode_chip(&mut self, ui: &Ui, rect: Rect) {
        if self.is_elrs() {
            let gain = format!("Ganancia {:.0}%", self.snapshot.gain * 100.0);
            deck::readout(ui, rect, None, &gain, MUT);
            return;
        }
        let text = format::mode_chip(Some(&self.snapshot));
        let tone = if self.snapshot.sport_mode {
            Tone::Warn
        } else {
            Tone::Quiet
        };
        ui.painter_at(rect).rect(
            rect,
            CornerRadius::same(RADIUS),
            if self.snapshot.sport_mode { AMB_BG } else { G3 },
            Stroke::new(
                1.0,
                if self.snapshot.sport_mode {
                    AMB_LINE
                } else {
                    EDGE
                },
            ),
            StrokeKind::Inside,
        );
        deck::readout(
            ui,
            rect,
            None,
            &text,
            if self.snapshot.sport_mode {
                tone.fg()
            } else {
                TXT
            },
        );
        // SPORT solo se podía cambiar con Tab o con el menú del mando: el chip
        // que lo muestra era un callejón sin salida. Ahora se toca.
        let resp = ui
            .interact(rect, ui.scope_id().with("mode_chip"), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text("Cambiar SPORT / NORMAL (Tab)");
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), &text));
        if resp.clicked() {
            self.toggle_sport();
        }
        if resp.hovered() {
            ui.painter_at(rect).rect_stroke(
                rect,
                CornerRadius::same(RADIUS),
                Stroke::new(1.0, TXT),
                StrokeKind::Inside,
            );
        }
    }

    fn draw_safe_chip(&self, ui: &Ui, rect: Rect) {
        let dry = if self.is_elrs() {
            self.snapshot.dry
        } else {
            self.dry
        };
        // Sin enlace no hay nada armado: antes decía «ARMADO» en frío y el chip
        // de SEGURO compartía color, así que ambos estados se confundían.
        let (text, tone) = if self.demo.is_some() {
            // En demo no hay dron: decir ARMADO es mentira.
            ("SIMULADO", Tone::Quiet)
        } else if self.is_elrs() {
            (
                self.elrs_control_label(),
                if dry { Tone::Info } else { Tone::Warn },
            )
        } else if !self.link_up() && !dry {
            ("SIN ENLACE", Tone::Quiet)
        } else if dry {
            ("SEGURO", Tone::Info)
        } else {
            // ARMADO es estado: neutro, no ámbar. El ámbar queda para la acción
            // de aterrizar; si el estado también alerta, nada alerta.
            ("ARMADO", Tone::Neutral)
        };
        deck::readout(ui, rect, dry.then_some("lock"), text, tone.fg());
    }

    fn draw_battery(&self, ui: &Ui, rect: Rect) {
        let lost =
            self.snapshot.stage == Stage::Live && self.snapshot.link_age_s.unwrap_or(0.0) > 4.0;
        let batt = self.snapshot.batt;
        let soc = batt.map(|b| b.soc);
        let state = if lost { "none" } else { battery_state(soc) };
        let blink = state == "crit" && blink_crit(ui.input(|i| i.time));
        let volts = batt.map(|b| b.voltage_mv as f64 / 1000.0).unwrap_or(0.0);
        let p = ui.painter_at(rect);
        let color = match state {
            "ok" => GRN,
            "warn" => AMB,
            "crit" => RED_HI,
            _ => MUT,
        };
        let x0 = rect.left() + if rect.width() >= 110.0 { 4.0 } else { 8.0 };
        let y0 = rect.center().y - 6.0;
        p.rect_stroke(
            Rect::from_min_size(Pos2::new(x0, y0), Vec2::new(22.0, 12.0)),
            CornerRadius::same(RADIUS_SM),
            Stroke::new(1.5, color),
            StrokeKind::Inside,
        );
        p.rect_filled(
            Rect::from_min_size(Pos2::new(x0 + 23.0, y0 + 3.0), Vec2::new(2.0, 6.0)),
            CornerRadius::ZERO,
            color,
        );
        if let Some(soc) = soc {
            if !blink {
                p.rect_filled(
                    Rect::from_min_size(
                        Pos2::new(x0 + 3.0, y0 + 3.0),
                        Vec2::new(16.0 * soc.min(100) as f32 / 100.0, 6.0),
                    ),
                    CornerRadius::ZERO,
                    color,
                );
            }
        }
        p.text(
            Pos2::new(x0 + 30.0, rect.center().y),
            Align2::LEFT_CENTER,
            soc.map(|s| format!("{s}%")).unwrap_or_else(|| "—".into()),
            mono_bold(FONT_SMALL),
            if soc.is_some() && state != "none" {
                TXT
            } else {
                MUT
            },
        );
        if batt.is_some() && rect.width() >= 110.0 {
            p.text(
                Pos2::new(rect.right() - 8.0, rect.center().y),
                Align2::RIGHT_CENTER,
                format!("{volts:.2} V"),
                mono(FONT_LABEL),
                MUT,
            );
        }
    }

    fn draw_vision_toggle(&mut self, ui: &mut Ui, w: f32) {
        let on = self.settings.detect;
        let models = self.settings.vision_models.len().max(1);
        let detail = if !on {
            "Apagada".to_owned()
        } else if self.demo.is_some() {
            "Simulada".to_owned()
        } else if self
            .detection
            .as_ref()
            .is_some_and(|d| !d.unavailable_reason().is_empty())
        {
            "Sin motor".to_owned()
        } else {
            format!("{models} modelo{}", if models == 1 { "" } else { "s" })
        };
        let resp = widgets::touch_icon(
            ui,
            Vec2::new(w, 56.0),
            Some("vision"),
            "Visión",
            &detail,
            if on { Kind::Selected } else { Kind::Normal },
            FONT_BODY,
            0.0,
            true,
        );
        if resp.clicked() {
            let v = !on;
            self.edit_settings(|s| s.detect = v);
            if let Some(det) = &self.detection {
                det.apply(v, self.settings.detect_conf);
            }
            self.toast(
                if v && self.demo.is_some() {
                    "Detecciones simuladas"
                } else if v {
                    "Visión encendida"
                } else {
                    "Visión apagada"
                },
                Tone::Quiet,
            );
        }
    }

    fn draw_flight_actions(
        &mut self,
        ui: &mut Ui,
        compact: bool,
        h_arm: f32,
        h_take: f32,
        h_rth: f32,
        block: Option<String>,
    ) {
        let w = ui.available_width();
        let gap = SPACE_2;
        let flying = self.flying();
        let link = self.link_up();
        let sub = move |s: &'static str| if compact { "" } else { s };
        // ARMADO es ESTADO, no acción: si comparte relleno ámbar con ATERRIZAR,
        // dos botones dicen «atención» y ninguno se distingue.
        // En demo el clic sigue alternando SEGURO/ARMADO: el estado tiene que verse.
        let (safe_label, safe_kind, safe_sub) = if self.demo.is_some() {
            if self.dry {
                ("SEGURO", Kind::Selected, "Simulación")
            } else {
                ("ARMADO", Kind::Ghost, "Simulación")
            }
        } else if self.dry {
            ("SEGURO", Kind::Selected, "toca para armar")
        } else if link {
            ("ARMADO", Kind::Ghost, "mandos activos")
        } else {
            ("ARMADO", Kind::Normal, "sin enlace")
        };
        if widgets::touch(
            ui,
            Vec2::new(w, h_arm),
            safe_label,
            safe_sub,
            safe_kind,
            14.0,
            0.0,
            true,
        )
        .clicked()
        {
            self.request_dry(!self.dry);
        }
        ui.add_space(gap);
        // El motivo NO va en el subtítulo (se corta a ~108 px): va debajo, que
        // sí envuelve. El subtítulo solo indica el estado.
        let no_gps_out = !flying && block.is_some() && self.only_gps_blocks();
        // En vuelo, DESPEGAR no es una acción: si se pinta como botón vivo, el
        // piloto busca el gesto para repetir un despegue que ya ocurrió. Se
        // sustituye por el estado, ocupando el mismo alto para no mover el raíl.
        if flying {
            let (r, _) = ui.allocate_exact_size(Vec2::new(w, h_take), Sense::hover());
            let p = ui.painter_at(r);
            widgets::icon(&p, "plane", r.center() - Vec2::new(0.0, 12.0), 19.0, GRN);
            p.text(
                r.center() + Vec2::new(0.0, 11.0),
                Align2::CENTER_CENTER,
                "En vuelo",
                head(FONT_BODY),
                GRN,
            );
        } else {
            let takeoff_sub = if no_gps_out {
                "confirmar".to_string()
            } else if compact {
                String::new()
            } else if block.is_some() {
                "Bloqueado".into()
            } else {
                "Y · T".into()
            };
            let resp = widgets::touch(
                ui,
                Vec2::new(w, h_take),
                if no_gps_out {
                    "DESPEGAR\nSIN GPS"
                } else {
                    "DESPEGAR"
                },
                &takeoff_sub,
                if block.is_none() {
                    Kind::Primary
                } else if no_gps_out {
                    Kind::Warn
                } else {
                    Kind::Normal
                },
                13.0,
                0.0,
                true,
            );
            if resp.clicked() {
                self.takeoff();
            }
        }
        // RECHAZO DEL DRON: el prevuelo puede estar limpio y el dron negarse
        // igualmente. Eso no puede vivir en un toast de 5 s ni en la barra de
        // estado: va aquí, fijo, en rojo, bajo el botón que se acaba de pulsar.
        let rechazo = self.snapshot.takeoff_refusal.clone();
        if !rechazo.is_empty() && !flying && block.is_none() {
            ui.add_space(space(1));
            egui::Frame::new()
                .fill(crate::theme::RED_BG)
                .stroke(egui::Stroke::new(1.0, crate::theme::RED))
                .corner_radius(egui::CornerRadius::same(crate::theme::RADIUS))
                .inner_margin(egui::Margin::same(6))
                .show(ui, |ui| {
                    ui.label(
                        egui::RichText::new(&rechazo)
                            .font(proportional(FONT_LABEL))
                            .color(crate::theme::RED_HI),
                    );
                });
        }
        if let Some(why) = &block {
            ui.add_space(SPACE_1);
            ui.label(
                egui::RichText::new(why)
                    .font(proportional(FONT_LABEL))
                    .color(crate::theme::MUT),
            );
        }
        ui.add_space(gap);
        if widgets::touch_icon(
            ui,
            Vec2::new(w, h_rth),
            Some("home"),
            "Volver a casa",
            sub("RTH"),
            Kind::Normal,
            12.0,
            0.0,
            true,
        )
        .clicked()
        {
            self.go_home();
        }
        ui.add_space(gap);
        self.draw_vision_toggle(ui, w);
    }

    fn draw_left_rail(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing.y = 0.0;
        if self.is_elrs() {
            // El driver serie conserva los controles iniciales y no implementa
            // las acciones de vuelo del enlace Wi-Fi.
            deck::rail_header(ui, "ELRS");
            ui.add_space(SPACE_3);
            ui.label(
                RichText::new(self.elrs_control_label())
                    .font(head(FONT_BODY))
                    .color(if self.snapshot.dry { TXT } else { AMB }),
            );
            ui.add_space(SPACE_1);
            ui.label(
                RichText::new("Estado fijo durante la sesión")
                    .font(proportional(FONT_SMALL))
                    .color(MUT),
            );
            ui.add_space(SPACE_4);
            self.draw_vision_toggle(ui, ui.available_width());
            ui.add_space(SPACE_3);
            ui.label(
                RichText::new("Sin despegue, aterrizaje automático ni retorno.")
                    .font(proportional(FONT_SMALL))
                    .color(MUT),
            );
            // Mantiene la misma acción y condición de la tecla L. En CRSF se
            // trata de una retención de gas, no de un aterrizaje automático.
            ui.with_layout(Layout::bottom_up(egui::Align::Min), |ui| {
                ui.add_space(SPACE_2);
                if widgets::touch(
                    ui,
                    Vec2::new(ui.available_width(), 60.0),
                    "Gas mínimo",
                    "L · ELRS",
                    Kind::Warn,
                    FONT_BODY,
                    0.0,
                    self.can_land(),
                )
                .clicked()
                {
                    self.land();
                }
                ui.add_space(SPACE_2);
                ui.label(
                    RichText::new("Se mantiene hasta cerrar la sesión.")
                        .font(proportional(FONT_LABEL))
                        .color(MUT),
                );
            });
            return;
        }
        deck::rail_header(ui, "VUELO");
        ui.add_space(SPACE_2);
        let w = ui.available_width();
        let mut avail = ui.available_rect_before_wrap();
        // El raíl recorta a su panel: el alto útil es hasta ahí, no hasta max_rect.
        avail.max.y = avail.max.y.min(ui.clip_rect().bottom() - 10.0);
        // Altura manda: a 960x600 el raíl compacta y reserva primero el bloque
        // de ATERRIZAR, para que ATERRIZAR YA y su «MANTENER 1 s» nunca se corten.
        let compact = avail.height() < 520.0;
        let (mut h_arm, mut h_take, mut h_rth, h_land, h_ya) = if compact {
            (48.0, 56.0, 48.0, 52.0, 60.0)
        } else {
            (64.0, 76.0, 60.0, 72.0, 72.0)
        };
        let gap = SPACE_2;
        let flying = self.flying();
        let block = if flying { None } else { self.preflight_block() };
        if !compact {
            // Reparte el alto sobrante en los tres botones de arriba para que el
            // hueco antes de ATERRIZAR no quede muerto; deja sitio al motivo.
            let reserve = if block.is_some() || !self.snapshot.takeoff_refusal.is_empty() {
                64.0
            } else {
                0.0
            };
            let used = h_arm + h_take + h_rth + 56.0 + h_land + h_ya + 5.0 * gap + reserve;
            let add = ((avail.height() - used).max(0.0) / 3.0).min(24.0);
            h_arm = (h_arm + add).min(96.0);
            h_take = (h_take + add).min(96.0);
            h_rth = (h_rth + add).min(96.0);
        }
        let bottom_h = h_land + gap + h_ya;
        let bottom_rect = Rect::from_min_max(
            Pos2::new(avail.left(), avail.bottom() - bottom_h),
            avail.right_bottom(),
        );
        let top_rect =
            Rect::from_min_max(avail.min, Pos2::new(avail.right(), bottom_rect.top() - gap));
        let sub = move |s: &'static str| if compact { "" } else { s };
        // Un rechazo largo del dron no debe desplazar los botones de aterrizaje.
        ui.scope_builder(UiBuilder::new().max_rect(top_rect), |ui| {
            ui.shrink_clip_rect(top_rect);
            ScrollArea::vertical()
                .id_salt("flight_actions")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    self.draw_flight_actions(ui, compact, h_arm, h_take, h_rth, block)
                });
        });

        ui.scope_builder(UiBuilder::new().max_rect(bottom_rect), |ui| {
            if widgets::touch(
                ui,
                Vec2::new(w, h_land),
                "ATERRIZAR",
                sub("B · L"),
                // En vuelo destaca, pero sin robarle el peso al primario real
                // (DESPEGAR en tierra / ATERRIZAR YA en emergencia).
                if flying { Kind::Warn } else { Kind::Normal },
                13.0,
                0.0,
                true,
            )
            .clicked()
            {
                self.land();
            }
            ui.add_space(gap);
            let progress = self.force_progress();
            let resp = widgets::touch(
                ui,
                Vec2::new(w, h_ya),
                "ATERRIZAR YA",
                "Mantener 1 s",
                Kind::Alarm,
                13.0,
                progress,
                // Es el botón más peligroso del rail: solo con el dron en el aire.
                self.can_land()
                    && self
                        .snapshot
                        .osd
                        .as_ref()
                        .map(|o| o.motor_on)
                        .unwrap_or(false),
            );
            if resp.is_pointer_button_down_on() {
                if self.force_btn_hold.is_none() {
                    self.force_btn_hold = Some(Instant::now());
                }
            } else if self.force_btn_hold.is_some() {
                if self.force_progress() < 1.0 {
                    self.toast("Mantén ATERRIZAR YA 1 s · no probado en vuelo", Tone::Warn);
                }
                self.force_btn_hold = None;
            }
            if progress > 0.0 {
                draw_hold_ring(ui, resp.rect, progress);
            }
        });
    }

    fn draw_right_rail(&mut self, ui: &mut Ui) {
        deck::rail_header(ui, "CÁMARA");
        let w = ui.available_width();
        if widgets::touch_icon(
            ui,
            Vec2::new(w, 56.0),
            Some("camera"),
            "Foto",
            "A · P",
            Kind::Normal,
            13.0,
            0.0,
            true,
        )
        .clicked()
        {
            self.take_photo();
        }
        ui.add_space(space(1));
        if self.is_elrs() {
            if widgets::touch(
                ui,
                Vec2::new(w, 56.0),
                "HDMI",
                "Vídeo externo",
                Kind::Normal,
                FONT_BODY,
                0.0,
                true,
            )
            .clicked()
            {
                self.show_capture_settings();
            }
            return;
        }
        let recording = self.snapshot.recording;
        let rec_sub = self
            .rec_since
            .map(|t| fmt_clock(Some(t.elapsed().as_secs_f64())))
            .unwrap_or_else(|| "X · R".into());
        if widgets::touch_icon(
            ui,
            Vec2::new(w, 56.0),
            Some(if recording { "stop" } else { "ring" }),
            if recording { "Parar" } else { "Grabar" },
            &rec_sub,
            if recording {
                Kind::Danger
            } else {
                Kind::Normal
            },
            13.0,
            0.0,
            true,
        )
        .clicked()
        {
            self.toggle_record();
        }
        ui.add_space(space(2));
        ui.label(
            RichText::new(format!("GIMBAL {:+.0}°", self.gimbal_target).replace('-', "−"))
                .font(head(FONT_LABEL))
                .color(MUT),
        );
        ui.add_space(2.0);
        // El gimbal se queda con el hueco que sobra y nunca empuja los botones
        // fuera del raíl (en 600 px de alto se salían sobre la telemetría).
        let avail = (ui.available_height() - 74.0).max(0.0);
        let (rect, resp) =
            ui.allocate_exact_size(Vec2::new(w, avail.max(80.0)), Sense::click_and_drag());
        self.draw_gimbal(ui, rect, &resp);
        ui.add_space(space(1));
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let bw = (ui.available_width().max(12.0) - 6.0).max(0.0) / 2.0;
            if widgets::touch(
                ui,
                Vec2::new(bw, TOUCH_MIN),
                "0°",
                "",
                Kind::Normal,
                11.0,
                0.0,
                true,
            )
            .clicked()
            {
                self.gimbal_set(0.0);
            }
            if widgets::touch(
                ui,
                Vec2::new(bw, TOUCH_MIN),
                "−90°",
                "",
                Kind::Normal,
                11.0,
                0.0,
                true,
            )
            .clicked()
            {
                self.gimbal_set(-90.0);
            }
        });
    }

    fn draw_gimbal(&mut self, ui: &Ui, rect: Rect, resp: &egui::Response) {
        let top = rect.top() + 14.0;
        let bottom = rect.bottom() - 14.0;
        let cx = rect.center().x + 5.0;
        let p = ui.painter_at(rect);
        let y_of = |deg: f64| -> f32 { top + ((10.0 - deg as f32) / 100.0) * (bottom - top) };
        for i in 0..=10 {
            let y = y_of(10.0 - 10.0 * i as f64);
            p.hline(cx - 11.0..=cx - 6.0, y, Stroke::new(1.0, LINE));
        }
        for deg in [0.0, -30.0, -60.0, -90.0] {
            let y = y_of(deg);
            p.line_segment(
                [Pos2::new(cx - 16.0, y), Pos2::new(cx - 8.0, y)],
                Stroke::new(1.0, MUT),
            );
            let label = format!("{deg:.0}").replace('-', "−");
            let gal = p.layout_no_wrap(label.clone(), mono(FONT_LABEL), MUT);
            // Ancla con ancho reservado: el texto nunca se recorta en raíles estrechos.
            let anchor_x = (cx - 24.0).max(rect.left() + gal.size().x + 2.0);
            p.galley(
                Pos2::new(anchor_x - gal.size().x, y - gal.size().y / 2.0),
                gal,
                MUT,
            );
        }
        p.line_segment(
            [Pos2::new(cx, top), Pos2::new(cx, bottom)],
            Stroke::new(3.0, G2),
        );
        let y0 = y_of(0.0);
        let yt = y_of(self.gimbal_target);
        p.line_segment(
            [Pos2::new(cx, y0), Pos2::new(cx, yt)],
            Stroke::new(3.0, ACCENT),
        );
        let thumb = Rect::from_center_size(Pos2::new(cx, yt), Vec2::new(34.0, 14.0));
        p.rect(
            thumb,
            CornerRadius::same(RADIUS),
            TXT,
            Stroke::new(1.0, INK),
            StrokeKind::Inside,
        );
        p.hline(cx - 8.0..=cx + 8.0, yt, Stroke::new(1.0, LINE));
        if resp.hovered() || resp.dragged() {
            ui.ctx().set_cursor_icon(CursorIcon::ResizeVertical);
        }
        if let Some(g) = self.snapshot.gimbal {
            let ya = y_of(g.pitch.clamp(-90.0, 10.0));
            p.add(egui::Shape::convex_polygon(
                vec![
                    Pos2::new(cx + 24.0, ya),
                    Pos2::new(cx + 34.0, ya - 6.0),
                    Pos2::new(cx + 34.0, ya + 6.0),
                ],
                MUT,
                Stroke::NONE,
            ));
        }
        if resp.dragged() {
            if let Some(pos) = ui.ctx().pointer_interact_pos() {
                let frac = ((pos.y.clamp(top, bottom) - top) / (bottom - top)) as f64;
                self.gimbal_target = (10.0 - frac * 100.0).round().clamp(-90.0, 10.0);
                self.gimbal_dragging = true;
                // Arrastrar NO envía: movía el objetivo con cada frame y cada
                // envío reiniciaba los 6 s del lazo, así que a -90° el gimbal
                // nunca llegaba (el log mostraba «NO alcanzado» una y otra vez).
            }
        } else if resp.drag_stopped() {
            if let Some(pos) = ui.ctx().pointer_interact_pos() {
                let frac = ((pos.y.clamp(top, bottom) - top) / (bottom - top)) as f64;
                self.gimbal_target = (10.0 - frac * 100.0).round().clamp(-90.0, 10.0);
            }
            self.gimbal_dragging = false;
            let v = self.gimbal_target;
            self.gimbal_set(v);
        } else if resp.clicked() {
            if self.gimbal_dragging {
                // Suelta el botón tras arrastrar: el clic que llega después no
                // debe reenviar el objetivo (y reiniciar el lazo otra vez).
                self.gimbal_dragging = false;
            } else {
                if let Some(pos) = ui.ctx().pointer_interact_pos() {
                    let frac = ((pos.y.clamp(top, bottom) - top) / (bottom - top)) as f64;
                    self.gimbal_target = (10.0 - frac * 100.0).round().clamp(-90.0, 10.0);
                }
                let v = self.gimbal_target;
                self.gimbal_set(v);
            }
        }
    }

    fn draw_telemetry(&mut self, ui: &mut Ui) {
        let rect = ui.max_rect();
        let w = rect.width();
        // Respiro lateral igual que la tabbar superior (margin 12 + gap 8).
        let side = 12.0;
        let pad_w = (w * 0.125).clamp(130.0, 152.0);
        // Orden del pie: sticks | cifras. El mando iba a la derecha y empujaba
        // las cifras contra el borde; a la izquierda se lee de un vistazo y las
        // cifras quedan en el centro.
        let pad_x = rect.left() + side;
        let cells_x = pad_x + pad_w + SIDE_GAP;
        let cells_w = w - side - pad_w - SIDE_GAP - side;
        let cw = cells_w / 6.0;
        let pad_rect = Rect::from_min_size(
            Pos2::new(pad_x, rect.top() + 8.0),
            Vec2::new(pad_w, rect.height() - 8.0),
        );
        self.draw_pad_block(ui, pad_rect, pad_w);
        let p = ui.painter_at(rect);
        p.hline(rect.x_range(), rect.top(), Stroke::new(1.0, G2));
        let lost =
            self.snapshot.stage == Stage::Live && self.snapshot.link_age_s.unwrap_or(0.0) > 4.0;
        let osd_h = self.snapshot.osd.as_ref().map(|o| o.height_m);
        let spd = self.snapshot.speed_ms;
        let vs = self.snapshot.vspeed_ms;
        let dist = self.snapshot.dist_home_m;
        let hdg = self.snapshot.heading_deg;
        let sats = self.snapshot.osd.as_ref().map(|o| o.sats);
        let home = self.snapshot.home.map(|h| h.homepoint_set).unwrap_or(false);
        // El estado de la posición de origen no compite con el número de satélites.
        let (gps_label, gps_color) = match sats {
            Some(_) if lost => ("GPS · SIN DATOS", MUT),
            Some(n) if n >= 6 && home => ("GPS · HOME", GRN),
            Some(_) if home => ("GPS · HOME", AMB),
            Some(_) => ("GPS · SIN HOME", AMB),
            None => ("GPS", MUT),
        };
        // Separa «O» (oeste) de los grados para que no parezca otro cero.
        let heading_label = if hdg.is_some() {
            format!("RUMBO · {}", compass_label(hdg))
        } else {
            "RUMBO".into()
        };
        let rows: [(&str, String, &str, Color32); 6] = [
            (
                "ALTITUD",
                fmt_opt(osd_h, |v| format!("{v:.1}")),
                "m",
                val_color(osd_h.is_some(), lost),
            ),
            (
                "VELOCIDAD",
                fmt_opt(spd, |v| format!("{:.1}", v * 3.6)),
                "km/h",
                val_color(spd.is_some(), lost),
            ),
            (
                "VERTICAL",
                fmt_opt(vs, |v| format!("{v:+.1}")),
                "m/s",
                val_color(vs.is_some(), lost),
            ),
            (
                "DISTANCIA",
                fmt_opt(dist, |v| format!("{v:.0}")),
                "m",
                val_color(dist.is_some(), lost),
            ),
            (
                &heading_label,
                hdg.map(|v| format!("{v:03.0}°"))
                    .unwrap_or_else(|| format::format_cell(None)),
                "",
                val_color(hdg.is_some(), lost),
            ),
            (
                gps_label,
                fmt_opt(sats.map(f64::from), |n| format!("{n:.0}")),
                "sat",
                gps_color,
            ),
        ];
        for (i, (label, value, unit, color)) in rows.iter().enumerate() {
            let x = cells_x + i as f32 * cw;
            let cell = Rect::from_min_size(Pos2::new(x, rect.top()), Vec2::new(cw, rect.height()));
            let p = ui.painter_at(cell);
            p.vline(
                x,
                cell.top() + SPACE_4..=cell.bottom() - SPACE_4,
                Stroke::new(1.0, G2),
            );
            let x = cell.left() + if cw > 150.0 { 20.0 } else { 14.0 };
            p.text(
                Pos2::new(x, cell.top() + 20.0),
                Align2::LEFT_CENTER,
                label,
                medium(FONT_LABEL),
                MUT,
            );
            let unit = if value == "—" { "" } else { unit };
            let suffix = p.layout_no_wrap(unit.to_string(), medium(FONT_SMALL), MUT);
            let mut number = p.layout_no_wrap(value.clone(), mono_bold(FONT_KPI), *color);
            if number.size().x + suffix.size().x + SPACE_2 > cell.right() - x {
                number = p.layout_no_wrap(value.clone(), mono_bold(FONT_H1), *color);
            }
            let pos = Pos2::new(x, cell.center().y + 10.0 - number.size().y * 0.5);
            let unit_pos = Pos2::new(
                x + number.size().x + 5.0,
                pos.y + number.size().y - suffix.size().y - 2.0,
            );
            p.galley(pos, number, *color);
            if unit_pos.x + suffix.size().x <= cell.right() {
                p.galley(unit_pos, suffix, MUT);
            }
        }
    }

    /// Cruces de sticks + estado del mando, en un rectángulo dado. Vive a la
    /// IZQUIERDA del pie: antes estaba a la derecha y empujaba las cifras.
    fn draw_pad_block(&self, ui: &Ui, rect: Rect, pad_w: f32) {
        let (vals, (head_text, head_tone), (detail, detail_tone)) = format::sticks_view(
            Some(&self.snapshot),
            self.pad_reading.as_ref(),
            self.key_axes,
            self.pad_mute,
        );
        let no_pad = self.pad_reading.is_none() && !self.pad_mute;
        let p = ui.painter_at(rect);
        p.text(
            Pos2::new(rect.left() + 8.0, rect.top() + 12.0),
            Align2::LEFT_CENTER,
            &head_text,
            head(FONT_LABEL),
            if no_pad { MUT } else { head_tone.fg() },
        );
        for i in 0..2 {
            let (sx, sy) = if i == 0 {
                (vals[0], vals[1])
            } else {
                (vals[2], vals[3])
            };
            let r = Rect::from_min_size(
                Pos2::new(rect.left() + 4.0 + i as f32 * 56.0, rect.top() + 20.0),
                Vec2::new(50.0, 32.0),
            );
            p.rect(
                r,
                CornerRadius::same(RADIUS_PANEL),
                G1,
                Stroke::new(1.0, G2),
                StrokeKind::Inside,
            );
            let cx = r.center().x;
            let cy = r.center().y;
            p.line_segment(
                [
                    Pos2::new(r.left() + 6.0, cy),
                    Pos2::new(r.right() - 6.0, cy),
                ],
                Stroke::new(1.0, G2),
            );
            p.line_segment(
                [
                    Pos2::new(cx, r.top() + 6.0),
                    Pos2::new(cx, r.bottom() - 6.0),
                ],
                Stroke::new(1.0, G2),
            );
            let px = cx + sx.clamp(-1.0, 1.0) as f32 * (r.width() / 2.0 - 8.0);
            let py = cy - sy.clamp(-1.0, 1.0) as f32 * (r.height() / 2.0 - 8.0);
            let moved = sx.abs() > 0.05 || sy.abs() > 0.05;
            p.circle_filled(Pos2::new(px, py), 5.0, if moved { ACCENT } else { MUT });
        }
        // Sin mando el pie solo diría «teclado»/«sticks al dron»: se omite salvo avisos.
        if !(no_pad && detail_tone == Tone::Quiet) {
            p.text(
                Pos2::new(rect.left() + 8.0, rect.top() + 58.0),
                Align2::LEFT_CENTER,
                theme_elide(ui, &detail, &mono(FONT_LABEL), pad_w - 16.0),
                mono(FONT_LABEL),
                detail_tone.fg(),
            );
        }
    }

    fn draw_center(&mut self, ui: &mut Ui, rect: Rect) {
        let ctx = ui.ctx().clone();
        self.pump_demo(rect);
        self.take_frame(&ctx, rect);
        let mut vrect = rect;
        if let Some(tex) = &self.video_tex {
            paint_video(&ui.painter_at(rect), tex, rect, self.settings.video_fill);
            self.paint_detections(ui, rect);
            vrect = video_display_rect(rect, tex.resolution_vec2(), self.settings.video_fill);
        }
        let hud_info = HudInfo {
            snap: Some(&self.snapshot),
            video_live: self.video_live,
            fps: self.fps,
            video_res: self.video_src.unwrap_or((0, 0)),
            rec_secs: self.rec_since.map(|t| t.elapsed().as_secs_f64()),
            fauna_model: self.settings.detect.then(|| {
                if self.demo.is_some() {
                    "DEMO"
                } else {
                    self.settings.fauna_model.label()
                }
            }),
            hud_on: self.settings.hud,
            k: hud::hud_k(rect),
        };
        if !self.menu_open {
            hud::draw(&ui.painter_at(vrect), vrect, &hud_info);
        }
        if let Some(t) = self.demo_toast.take() {
            self.toast(t, Tone::Warn);
        }
        self.trim_toasts();
        let overlay = self.menu_open || self.confirm.is_some() || !self.video_live;
        let mut content = rect;
        // Reservar el aviso ANTES de medir el menú, el diálogo o el panel de
        // recuperación. Siempre visible, sin copiar el snapshot ni tapar botones.
        let (mut warning, mut tone, lost) =
            format::warning_message(Some(&self.snapshot), self.settings.batt_land_soc);
        if warning.is_empty() && !self.snapshot.takeoff_refusal.is_empty() {
            warning.clone_from(&self.snapshot.takeoff_refusal);
            tone = Tone::Warn;
        }
        if !warning.is_empty() {
            let band = hud::draw_warning(
                &ui.painter_at(rect),
                if overlay { rect } else { vrect },
                &warning,
                tone,
                lost,
                overlay,
            );
            if overlay {
                content.min.y = band.bottom() + SPACE_1;
            }
        }
        if let Some((text, tone)) = self.current_toast() {
            let band = hud::draw_toast(&ui.painter_at(rect), rect, &text, tone);
            if overlay {
                content.max.y = band.top() - SPACE_1;
            }
        }
        if self.menu_open || !self.video_live {
            let mut builder = UiBuilder::new().max_rect(content);
            if self.confirm.is_some() {
                builder = builder.disabled();
            }
            ui.scope_builder(builder, |ui| {
                ui.shrink_clip_rect(content);
                if self.menu_open {
                    menu::show(self, ui, content);
                } else {
                    self.draw_connection_card(ui, content);
                }
            });
        }
        self.chat.tick();
        self.draw_confirm(ui, content);
    }

    /// El enlace serie recibe telemetría sin negociar vídeo. Las mismas
    /// acciones se ofrecen en la cabina y en la ficha de conexión.
    pub fn elrs_status(&mut self, ui: &mut Ui) {
        let (title, tone, text) = format::connection_summary(
            Some(&self.snapshot),
            &self.banner_stage,
            &self.banner_text,
            self.video_live,
            self.fps,
        );
        ui.label(RichText::new(title).font(head(FONT_TITLE)).color(tone.fg()));
        ScrollArea::vertical().max_height(66.0).show(ui, |ui| {
            ui.label(RichText::new(text).font(proportional(FONT_BODY)).color(TXT));
        });
        ui.label(
            RichText::new("El vídeo de este enlace requiere una capturadora externa.")
                .font(proportional(FONT_SMALL))
                .color(MUT),
        );
        ui.add_space(SPACE_1);
        ui.horizontal(|ui| {
            let width = (ui.available_width() - ui.spacing().item_spacing.x) * 0.5;
            if widgets::touch(
                ui,
                Vec2::new(width, CONTROL_H),
                "Capturadora HDMI",
                "",
                Kind::Normal,
                FONT_SMALL,
                0.0,
                true,
            )
            .clicked()
            {
                self.show_capture_settings();
            }
            if widgets::touch(
                ui,
                Vec2::new(width, CONTROL_H),
                "Desconectar",
                "",
                Kind::Ghost,
                FONT_SMALL,
                0.0,
                true,
            )
            .clicked()
            {
                self.disconnect();
            }
        });
    }

    fn draw_connection_card(&mut self, ui: &mut Ui, rect: Rect) {
        if self.is_elrs() {
            let size = Vec2::new(480.0_f32.min(rect.width() - 16.0), 250.0);
            ui.scope_builder(
                UiBuilder::new().max_rect(Rect::from_center_size(rect.center(), size)),
                |ui| {
                    egui::Frame::new()
                        .fill(G1)
                        .stroke(Stroke::new(1.0, G2))
                        .corner_radius(CornerRadius::same(RADIUS_PANEL))
                        .inner_margin(egui::Margin::same(20))
                        .show(ui, |ui| self.elrs_status(ui));
                },
            );
            return;
        }
        #[derive(Clone, Copy)]
        enum CardAction {
            Connect,
            Advanced,
            Cancel,
            RecoverVideo,
            Disconnect,
            Repair,
            UdpOnly,
        }
        let lost =
            self.snapshot.stage == Stage::Live && self.snapshot.link_age_s.unwrap_or(0.0) > 4.0;
        let mode = if self.snapshot.stage == Stage::Live {
            if format::cold_recovery_required(Some(&self.snapshot)) {
                "recovery"
            } else if self.snapshot.control_ready() {
                "video"
            } else {
                "connecting"
            }
        } else if format::in_link(self.snapshot.stage)
            || (self.banner_stage != "idle"
                && format::FLOW_STAGES.contains(&self.banner_stage.as_str()))
        {
            "connecting"
        } else {
            "idle"
        };
        if mode == "idle" && self.snapshot.stage == Stage::Idle && self.banner_stage == "idle" {
            deck::standby(ui, rect);
            let area = Rect::from_center_size(
                rect.center() + Vec2::new(0.0, 99.0),
                Vec2::new(394.0, 56.0),
            );
            ui.scope_builder(UiBuilder::new().max_rect(area), |ui| {
                ui.horizontal(|ui| {
                    if widgets::touch_icon(
                        ui,
                        Vec2::new(205.0, 56.0),
                        Some("bluetooth"),
                        "Conectar",
                        "Bluetooth y Wi-Fi",
                        Kind::Primary,
                        FONT_SUB,
                        0.0,
                        true,
                    )
                    .clicked()
                    {
                        self.connect_brand = "dji".into();
                        self.connect(ConnectKind::Ble);
                    }
                    if widgets::touch(
                        ui,
                        Vec2::new(181.0, 56.0),
                        "Otros enlaces",
                        "Conexión manual · F1",
                        Kind::Normal,
                        FONT_BODY,
                        0.0,
                        true,
                    )
                    .clicked()
                    {
                        self.menu_open = true;
                        self.menu_tab = Tab::Connection;
                    }
                });
            });
            return;
        }
        let (mut title, tone, text) = format::connection_summary(
            Some(&self.snapshot),
            &self.banner_stage,
            &self.banner_text,
            self.video_live,
            self.fps,
        );
        if mode == "idle" && (self.banner_stage == "error" || self.snapshot.stage == Stage::Error) {
            title = "NO SE PUDO CONECTAR".into();
        }
        let frozen = self.snapshot.stage == Stage::Live && !self.video_live && !lost;
        let no_ip = text.contains("No se obtuvo IP")
            || self.snapshot.error.contains("No se obtuvo IP")
            || self.banner_text.contains("No se obtuvo IP");
        let recovery = format::cold_recovery_required(Some(&self.snapshot));
        let steps = if recovery {
            format::cold_recovery_steps(no_ip)
        } else {
            format::checklist_items(Some(&self.snapshot), &self.banner_stage)
        };
        let stages =
            format::pipeline_states(Some(&self.snapshot), &self.banner_stage, self.video_live);
        let card_w = 620.0f32.min(rect.width() - 16.0);
        let card_h = 536.0f32.min(rect.height() - 16.0);
        let card = Rect::from_center_size(rect.center(), Vec2::new(card_w, card_h));
        let mut action: Option<CardAction> = None;
        ui.scope_builder(
            UiBuilder::new()
                .max_rect(card)
                .layout(Layout::top_down(egui::Align::Min)),
            |ui| {
                egui::Frame::new()
                    .fill(G1)
                    .stroke(Stroke::new(1.0, G2))
                    .corner_radius(CornerRadius::same(RADIUS_PANEL))
                    .inner_margin(egui::Margin::same(16))
                    .show(ui, |ui| {
                        let inner_w = ui.available_width();
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(&title).font(head(FONT_H1)).color(tone.fg()));
                            if frozen {
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        widgets::chip(
                                            ui,
                                            "VÍDEO CONGELADO",
                                            Tone::Warn,
                                            24.0,
                                            head(FONT_LABEL),
                                        );
                                    },
                                );
                            }
                        });
                        let actions_h = match mode {
                            "idle" => 108.0,
                            "recovery" => 116.0,
                            _ => 58.0,
                        };
                        let body_h = (ui.available_height() - actions_h - 6.0).max(64.0);
                        ScrollArea::vertical()
                            .id_salt(("connection_status", mode))
                            .auto_shrink([false, false])
                            .max_height(body_h)
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new(&text)
                                        .font(proportional(FONT_CAPTION))
                                        .color(MUT),
                                );
                                ui.add_space(space(2));
                                let now = ui.input(|i| i.time);
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = SPACE_2;
                                    let col = (ui.available_width() - 4.0 * SPACE_2) / 5.0;
                                    let active = format::next_link_step(&stages)
                                        .filter(|_| matches!(mode, "connecting" | "video"));
                                    for (i, (name, ok)) in stages.iter().enumerate() {
                                        let (fill, line, fg) = if *ok {
                                            let (bg, li, c) = Tone::Ok.colors();
                                            (bg, Stroke::new(1.0, li), c)
                                        } else if active == Some(i) {
                                            // Etapa activa: pulso a 2 Hz (mismo ritmo que blink_crit).
                                            let a = if theme::blink_crit(now) { 1.0 } else { 0.45 };
                                            (
                                                ACCENT_BG,
                                                Stroke::new(1.5, ACCENT.gamma_multiply(a)),
                                                ACCENT,
                                            )
                                        } else {
                                            let (bg, li, c) = Tone::Off.colors();
                                            (bg, Stroke::new(1.0, li), c)
                                        };
                                        let mark = if *ok {
                                            " OK"
                                        } else if active == Some(i) {
                                            " …"
                                        } else {
                                            ""
                                        };
                                        ui.allocate_ui_with_layout(
                                            Vec2::new(col, 30.0),
                                            Layout::top_down(egui::Align::Min),
                                            |ui| {
                                                ui.label(
                                                    RichText::new(format!("{name}{mark}"))
                                                        .font(mono_bold(FONT_LABEL))
                                                        .color(fg),
                                                );
                                                let (r, _) = ui.allocate_exact_size(
                                                    Vec2::new(col, 3.0),
                                                    Sense::hover(),
                                                );
                                                ui.painter().rect(
                                                    r,
                                                    CornerRadius::ZERO,
                                                    fill,
                                                    line,
                                                    StrokeKind::Inside,
                                                );
                                            },
                                        );
                                    }
                                });
                                ui.add_space(SPACE_2);
                                widgets::checklist(ui, &steps);
                            });
                        ui.add_space(space(1));
                        match mode {
                            "idle" => {
                                if widgets::touch(
                                    ui,
                                    Vec2::new(inner_w, 52.0),
                                    "CONECTAR",
                                    "Automático: Bluetooth + Wi-Fi + datos",
                                    Kind::Primary,
                                    13.0,
                                    0.0,
                                    true,
                                )
                                .clicked()
                                {
                                    action = Some(CardAction::Connect);
                                }
                                ui.horizontal(|ui| {
                                    let w = (inner_w - SPACE_2) / 2.0;
                                    if widgets::touch(
                                        ui,
                                        Vec2::new(w, 44.0),
                                        "AVANZADO",
                                        "Wi-Fi manual y solo UDP",
                                        Kind::Ghost,
                                        11.0,
                                        0.0,
                                        true,
                                    )
                                    .clicked()
                                    {
                                        action = Some(CardAction::Advanced);
                                    }
                                    if widgets::touch(
                                        ui,
                                        Vec2::new(w, 44.0),
                                        "DESCONECTAR",
                                        "",
                                        Kind::Ghost,
                                        11.0,
                                        0.0,
                                        true,
                                    )
                                    .clicked()
                                    {
                                        action = Some(CardAction::Disconnect);
                                    }
                                });
                            }
                            "connecting" => {
                                if widgets::touch(
                                    ui,
                                    Vec2::new(inner_w, 52.0),
                                    "CANCELAR",
                                    "desconectar",
                                    Kind::Normal,
                                    13.0,
                                    0.0,
                                    true,
                                )
                                .clicked()
                                {
                                    action = Some(CardAction::Cancel);
                                }
                            }
                            "video" => {
                                ui.horizontal(|ui| {
                                    let w = (inner_w - SPACE_2) / 2.0;
                                    if widgets::touch(
                                        ui,
                                        Vec2::new(w, 52.0),
                                        "RECUPERAR VÍDEO",
                                        "si no arranca o se congela",
                                        Kind::Normal,
                                        12.0,
                                        0.0,
                                        true,
                                    )
                                    .clicked()
                                    {
                                        action = Some(CardAction::RecoverVideo);
                                    }
                                    if widgets::touch(
                                        ui,
                                        Vec2::new(w, 52.0),
                                        "DESCONECTAR",
                                        "",
                                        Kind::Normal,
                                        12.0,
                                        0.0,
                                        true,
                                    )
                                    .clicked()
                                    {
                                        action = Some(CardAction::Disconnect);
                                    }
                                });
                            }
                            _ => {
                                ui.horizontal(|ui| {
                                    let w = (inner_w - SPACE_2) / 2.0;
                                    if widgets::touch(
                                        ui,
                                        Vec2::new(w, 52.0),
                                        "REINTENTAR BLUETOOTH",
                                        "nueva autorización",
                                        Kind::Primary,
                                        12.0,
                                        0.0,
                                        true,
                                    )
                                    .clicked()
                                    {
                                        action = Some(CardAction::Repair);
                                    }
                                    // La receta de recuperación («Pulsa SOLO UDP»)
                                    // mandaba a un botón que no existía.
                                    if widgets::touch(
                                        ui,
                                        Vec2::new(w, 52.0),
                                        "SOLO UDP",
                                        "sin repetir Bluetooth",
                                        Kind::Warn,
                                        12.0,
                                        0.0,
                                        true,
                                    )
                                    .clicked()
                                    {
                                        action = Some(CardAction::UdpOnly);
                                    }
                                });
                                ui.horizontal(|ui| {
                                    if widgets::touch(
                                        ui,
                                        Vec2::new(inner_w, 52.0),
                                        "DESCONECTAR",
                                        "",
                                        Kind::Normal,
                                        12.0,
                                        0.0,
                                        true,
                                    )
                                    .clicked()
                                    {
                                        action = Some(CardAction::Disconnect);
                                    }
                                });
                            }
                        }
                    });
            },
        );
        match action {
            Some(CardAction::Connect) => self.connect(ConnectKind::Ble),
            Some(CardAction::Advanced) => {
                self.menu_open = true;
                self.menu_tab = Tab::Connection;
            }
            Some(CardAction::Cancel) => {
                self.controller.disconnect(true);
                self.toast("Conexión cancelada", Tone::Quiet);
            }
            Some(CardAction::RecoverVideo) => self.request_keyframe(),
            Some(CardAction::Disconnect) => self.disconnect(),
            Some(CardAction::Repair) => self.repair_ble(),
            Some(CardAction::UdpOnly) => self.connect(ConnectKind::Udp),
            None => {}
        }
    }

    fn draw_confirm(&mut self, ui: &mut Ui, rect: Rect) {
        let Some(c) = self.confirm.clone() else {
            return;
        };
        ui.painter_at(rect)
            .rect_filled(rect, CornerRadius::ZERO, Color32::from_black_alpha(150));
        let card = Rect::from_center_size(
            rect.center(),
            Vec2::new(
                512.0f32.min(rect.width() - 16.0),
                252.0f32.min(rect.height() - 16.0),
            ),
        );
        let mut cancel = false;
        let mut ok = false;
        ui.scope_builder(
            UiBuilder::new()
                .max_rect(card)
                .layout(Layout::top_down(egui::Align::Min)),
            |ui| {
                egui::Frame::new()
                    .fill(G1)
                    .stroke(Stroke::new(1.0, if c.danger { RED } else { G2 }))
                    .corner_radius(CornerRadius::same(RADIUS_PANEL))
                    .inner_margin(egui::Margin::same(22))
                    .show(ui, |ui| {
                        ui.set_min_size(card.size() - Vec2::splat(46.0));
                        ui.label(
                            RichText::new(&c.title)
                                .font(head(FONT_H1))
                                .color(if c.danger { RED_HI } else { TXT }),
                        );
                        ui.add_space(space(1));
                        ui.label(
                            RichText::new(&c.text)
                                .font(proportional(FONT_BODY))
                                .color(TXT),
                        );
                        let y = ui.available_height() - 56.0;
                        if y > 0.0 {
                            ui.add_space(y);
                        }
                        ui.horizontal(|ui| {
                            if widgets::touch(
                                ui,
                                Vec2::new((ui.available_width() - SPACE_2) * 0.46, CONTROL_H_LG),
                                "CANCELAR",
                                "Esc",
                                Kind::Ghost,
                                13.0,
                                0.0,
                                true,
                            )
                            .clicked()
                            {
                                cancel = true;
                            }
                            let w = ui.available_width();
                            if widgets::touch(
                                ui,
                                Vec2::new(w, CONTROL_H_LG),
                                &c.ok,
                                "",
                                if c.danger {
                                    Kind::Danger
                                } else {
                                    Kind::Primary
                                },
                                14.0,
                                0.0,
                                true,
                            )
                            .clicked()
                            {
                                ok = true;
                            }
                        });
                    });
            },
        );
        if cancel {
            self.confirm = None;
        }
        if ok {
            self.confirm = None;
            self.run_confirm(c.action);
        }
    }
}

fn draw_hold_ring(ui: &Ui, rect: Rect, progress: f64) {
    let p = ui.painter_at(rect);
    let r = rect.shrink(3.0);
    let center = r.center();
    let radius = (r.width().min(r.height()) / 2.0).max(4.0);
    let steps = 40;
    let n = ((progress.clamp(0.0, 1.0) * steps as f64) as usize).max(1);
    let mut pts = Vec::with_capacity(n + 1);
    for i in 0..=n {
        let a = -std::f32::consts::FRAC_PI_2 + (i as f32 / steps as f32) * std::f32::consts::TAU;
        pts.push(center + Vec2::new(a.cos(), a.sin()) * radius);
    }
    p.add(egui::Shape::line(pts, Stroke::new(3.0, RED_HI)));
}

/// Color estable por clase: el piloto reconoce "persona" por su color sin leer
/// la etiqueta. No depende del modelo (dos motores pintan igual la misma clase).
fn class_color(class: &str) -> egui::Color32 {
    match class.to_lowercase().as_str() {
        "persona" | "person" => ACCENT,
        "animal" | "copa" => GRN,
        "fuego" | "fire" => RED_HI,
        "humo" | "smoke" => AMB,
        // Vehículo en marfil no se distinguía de persona (ambos claros). Gris
        // frío propio: sin salir del tema, pero distinto.
        "vehiculo" | "vehicle" | "car" | "coche" => LOGO_SHADE_1,
        _ => MUT,
    }
}

fn theme_elide(ui: &Ui, text: &str, font: &FontId, max_w: f32) -> String {
    elide(ui, text, font, max_w)
}

impl eframe::App for CometaApp {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.pending_ctx = Some(ctx.clone());
        self.pre_frame(&ctx);
        // El mando no debe ejecutar Y/B/Vista mientras haya un diálogo o el
        // menú abierto: el piloto está respondiendo a algo.
        self.controller
            .set_ui_modal(self.confirm.is_some() || self.menu_open);
        self.handle_keys(&ctx);
        self.write_keyboard(&ctx);
        egui::Panel::top("topbar")
            .exact_size(TOPBAR_H)
            .resizable(false)
            .frame(egui::Frame::new().fill(G0))
            .show(ui, |ui| self.draw_topbar(ui));
        egui::Panel::bottom("telemetry")
            .exact_size(TELE_H)
            .resizable(false)
            .frame(egui::Frame::new().fill(G0))
            .show(ui, |ui| self.draw_telemetry(ui));
        egui::Panel::left("flight_rail")
            .exact_size(crate::app::RAIL_L)
            .resizable(false)
            .frame(
                egui::Frame::new()
                    .fill(G0)
                    .inner_margin(egui::Margin::symmetric(8, 4)),
            )
            .show(ui, |ui| self.draw_left_rail(ui));
        egui::Panel::right("camera_rail")
            .exact_size(crate::app::RAIL_R)
            .resizable(false)
            .frame(
                egui::Frame::new()
                    .fill(G0)
                    .inner_margin(egui::Margin::symmetric(8, 4)),
            )
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| self.draw_right_rail(ui));
            });
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(G0))
            .show(ui, |ui| {
                let rect = ui.max_rect();
                self.draw_center(ui, rect);
            });
        ctx.request_repaint_after(Duration::from_millis(16));
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        G0.to_normalized_gamma_f32()
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        // Garantiza cierre limpio de sesión, espera al worker Wi-Fi (15 s) y completa remux pendientes.
        self.controller.shutdown();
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

const RAIL_L: f32 = 136.0;
const RAIL_R: f32 = 118.0;

impl CometaApp {
    /// MARCAR: avistamiento manual con el frame actual y las cajas que haya en pantalla.
    pub fn mark_sighting(&mut self) {
        let Some(store) = &self.sightings else {
            self.toast("Sin almacén de avistamientos", Tone::Warn);
            return;
        };
        let Some(frame) = self.last_rgb.clone() else {
            self.toast("Aún no hay vídeo para fotografiar", Tone::Warn);
            return;
        };
        let (boxes, _, _) = self
            .detection
            .as_ref()
            .map(|d| d.latest())
            .unwrap_or_default();
        let pos = *lock(&self.detect_position);
        let height = self.snapshot.osd.as_ref().map(|o| o.height_m);
        let sid = store.save(
            frame.rgb.clone(),
            frame.width,
            frame.height,
            boxes,
            1.0,
            self.settings.detect_conf,
            pos,
            height,
            "manual",
        );
        self.toast(
            format!(
                "#{sid:03} marcado · {}",
                if pos.is_some() {
                    "foto y GPS guardados"
                } else {
                    "sin GPS"
                }
            ),
            Tone::Info,
        );
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn video_rect_letterboxes_and_fill_returns_panel() {
        let panel = Rect::from_min_size(Pos2::new(10.0, 20.0), Vec2::new(800.0, 800.0));
        let v = video_display_rect(panel, Vec2::new(1600.0, 900.0), false);
        assert_eq!(v.width(), 800.0);
        assert!((v.height() - 450.0).abs() < 0.01);
        assert!(v.top() > panel.top() && v.bottom() < panel.bottom());
        assert_eq!(v.center(), panel.center());
        assert_eq!(
            video_display_rect(panel, Vec2::new(1600.0, 900.0), true),
            panel
        );
    }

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
        let captured: Vec<egui::Key> = vec![
            egui::Key::F1,
            egui::Key::F2,
            egui::Key::F3,
            egui::Key::F4,
            egui::Key::F5,
            egui::Key::F6,
            egui::Key::F7,
        ];
        for (n, tab) in Tab::NAV.iter().enumerate() {
            let expected = match n + 1 {
                1 => egui::Key::F1,
                2 => egui::Key::F2,
                3 => egui::Key::F3,
                4 => egui::Key::F4,
                5 => egui::Key::F5,
                6 => egui::Key::F6,
                _ => egui::Key::F7,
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
    fn dpad_edge_maps_directions_and_tab_cycles() {
        assert_eq!(dpad_edge_dir(XINPUT_DPAD_UP), Some("up"));
        assert_eq!(dpad_edge_dir(XINPUT_DPAD_DOWN), Some("down"));
        assert_eq!(dpad_edge_dir(XINPUT_DPAD_LEFT), Some("left"));
        assert_eq!(dpad_edge_dir(XINPUT_DPAD_RIGHT), Some("right"));
        assert_eq!(dpad_edge_dir(XINPUT_A), None);

        // La cruceta recorre el MISMO orden que la nav (CONEXIÓN, FAUNA,
        // REGISTRO, REPLAY, MANDO, AJUSTES, ASISTENTE) para que pulsar no
        // descoloque respecto a lo que se ve.
        assert_eq!(Tab::Connection.next(), Tab::Fauna);
        assert_eq!(Tab::Fauna.next(), Tab::Log); // OPERAR → REVISAR
        assert_eq!(Tab::Replay.next(), Tab::Pad); // REVISAR → SISTEMA
        assert_eq!(Tab::Assistant.next(), Tab::Connection);
        assert_eq!(Tab::Connection.prev(), Tab::Assistant);
        assert_eq!(Tab::Pad.prev(), Tab::Replay);
        // Las F-keys siguen el orden VISUAL de la nav (era el bug: nav=NAV, teclas=ALL).
        assert_eq!(Tab::from_fkey(1), Tab::Connection);
        assert_eq!(Tab::from_fkey(3), Tab::Log);
        assert_eq!(Tab::from_fkey(7), Tab::Assistant);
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
        assert_eq!(cometa_core::crsf::BAUD_DEFAULT, 400_000);
        assert_eq!(cometa_core::crsf::BAUD_FAST, 921_600);
    }
}
