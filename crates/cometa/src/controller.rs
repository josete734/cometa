//! Orquestación de la conexión y la sesión de vuelo: BLE/Wi-Fi/UDP en un hilo de trabajo,
//! `Session` del núcleo en el hilo de la UI, REC/FOTO/CSV/captura, reintentos de AP frío y
//! remux del .hevc. Port de la parte de `__main__.py` (AppController).

use std::fs::File;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use cometa_core::ble::{self, BleOptions};
use cometa_core::cred::{self, flights_dir, WifiCredentials};
use cometa_core::decode;
use cometa_core::driver::DroneDriver;
use cometa_core::gamepad::GilrsSticks;
use cometa_core::session::{LinkProbe, LogSink, Session, SessionConfig, Shared, Snapshot, Stage};
use cometa_core::settings::{InputSource, Settings};
use cometa_core::sticks::{GamepadProvider, NullSticks};
use cometa_core::video::{RgbFrame, REC_CLOSE_WAIT_S};
use cometa_core::wifi::{self, WifiConnection, WifiOptions, WlanLowLatency};

use crate::theme::Tone;

/// Something for the pilot to read, with how serious it is.
pub type Notice = (Tone, String);

/// The connection thread's answer when the pilot cancels: not a failure to show.
const CANCELLED: &str = "conexión cancelada";
const MAX_COLD_RETRIES: u8 = 2;
const COLD_RETRY_DELAY: Duration = Duration::from_secs(2);
const COLD_WATCH_WINDOW: Duration = Duration::from_secs(14);

/// Qué ruta de conexión pide la UI.
#[derive(Debug, Clone)]
pub enum ConnectKind {
    /// BLE automático: empareja (si hace falta) y lee la Wi-Fi del dron.
    Ble,
    /// Wi-Fi manual con SSID y clave.
    Wifi { ssid: String, psk: String },
    /// El equipo ya está en la Wi-Fi del dron: solo abrir UDP.
    Udp,
    /// Módulo ELRS externo por puerto serie (CRSF). No pasa por Wi-Fi ni UDP.
    Crsf {
        port: String,
        baud: u32,
        arm_channel: u8,
    },
    /// Vehículo MAVLink (ArduPilot/PX4) por un endpoint del crate `mavlink`.
    /// DroneBridge usa `udpout:<ip>:14550` (el GCS envía primero). `udpin`
    /// queda para SITL y uso avanzado. No hay transporte `serial:`.
    Mavlink { endpoint: String },
}

pub struct ConnectOk {
    pub method: String,
    pub wifi: Option<WifiConnection>,
    pub creds: Option<WifiCredentials>,
    /// (puerto, baudios, canal AUX de arm) cuando el enlace es un módulo CRSF.
    pub crsf: Option<(String, u32, u8)>,
    /// Endpoint MAVLink cuando el enlace es un vehículo ArduPilot/PX4.
    pub mavlink: Option<String>,
}

pub enum ConnectEvent {
    Done(Box<ConnectOk>),
    Failed(String),
}

#[derive(Clone)]
struct LaunchParams {
    method: String,
    ip: String,
    port: u16,
    dry: bool,
    gain: f64,
    settings: Settings,
    record_path: Option<PathBuf>,
}

struct ColdRetry {
    params: LaunchParams,
    attempt: u8,
    started_at: Instant,
    next_at: Option<Instant>,
}

// Agrupamos igual que DriverSession. FlightProfile también contiene ajustes
// de detección y omite el modo y las inversiones, así que no sirve para esto.
#[derive(Debug, Default, PartialEq, Eq)]
struct SessionEdits {
    gain: bool,
    safety: bool,
    gps: bool,
    allow_no_gps: bool,
    profile: bool,
    input_source: bool,
}

impl SessionEdits {
    fn between(before: Option<&Settings>, s: &Settings) -> Self {
        let safety = |v: &Settings| {
            (
                v.batt_land_soc,
                v.geofence_alt_m.to_bits(),
                v.geofence_dist_m.to_bits(),
                v.geofence_land,
            )
        };
        let profile = |v: &Settings| {
            (
                v.expo.to_bits(),
                inversions(v),
                v.mode,
                v.deadzone.to_bits(),
                v.hover_throttle.to_bits(),
            )
        };
        Self {
            gain: before.is_none_or(|v| v.gain.to_bits() != s.gain.to_bits()),
            safety: before.is_none_or(|v| safety(v) != safety(s)),
            gps: before.is_none_or(|v| {
                v.gps_takeoff_min != s.gps_takeoff_min
                    || v.gps_stable_s.to_bits() != s.gps_stable_s.to_bits()
            }),
            allow_no_gps: before.is_none_or(|v| v.allow_no_gps_flight != s.allow_no_gps_flight),
            profile: before.is_none_or(|v| profile(v) != profile(s)),
            input_source: before.is_none_or(|v| v.input_source != s.input_source),
        }
    }

    fn apply(&self, session: &dyn cometa_core::driver::DriverSession, s: &Settings) {
        if self.gain {
            session.set_gain(s.gain);
        }
        if self.safety {
            session.set_safety(
                Some(s.batt_land_soc),
                Some(s.geofence_alt_m),
                Some(s.geofence_dist_m),
                Some(s.geofence_land),
            );
        }
        if self.gps {
            session.set_gps_gate(s.gps_takeoff_min, s.gps_stable_s);
        }
        if self.allow_no_gps {
            session.set_allow_no_gps_flight(s.allow_no_gps_flight);
        }
        if self.profile {
            session.set_control_profile(
                s.expo,
                inversions(s),
                s.mode,
                s.deadzone,
                s.hover_throttle,
            );
        }
        if self.input_source {
            session.set_input_source(s.input_source);
        }
    }
}

fn inversions(s: &Settings) -> [bool; 4] {
    [
        s.invert_throttle,
        s.invert_yaw,
        s.invert_pitch,
        s.invert_roll,
    ]
}

pub struct Controller {
    pub log: Arc<LogSink>,
    pub gamepad: Arc<dyn GamepadProvider>,
    #[cfg(any(windows, test))]
    pub(crate) legion_flight: std::sync::Weak<crate::app::legion_pad::FlightPad>,
    pub session: Option<Box<dyn cometa_core::driver::DriverSession>>,
    pub shared: Option<Arc<Shared>>,
    pub wifi: Arc<Mutex<Option<WifiConnection>>>,
    low_latency: Arc<WlanLowLatency>,
    pub banner: Arc<Mutex<(String, String)>>,
    pub connecting: Arc<AtomicBool>,
    cancel: Arc<AtomicBool>,
    rx: Option<mpsc::Receiver<ConnectEvent>>,
    thread: Option<JoinHandle<()>>,
    /// Background Wi-Fi restore started by the last disconnect (netsh/networksetup are slow).
    /// Shared with the next connect attempt: a cancelled one must not lose it.
    closer: Option<Arc<JoinHandle<()>>>,
    pub record_path: Option<PathBuf>,
    remux_pending: Vec<PathBuf>,
    remux_handles: Vec<JoinHandle<()>>,
    notify_tx: mpsc::Sender<Notice>,
    notify_rx: mpsc::Receiver<Notice>,
    pub last_connect_kind: Option<ConnectKind>,
    /// Capabilities del driver de la sesión abierta. Todo apagado sin sesión:
    /// la UI no deduce el mando del nombre del método.
    pub link_capabilities: cometa_core::driver::Capabilities,
    /// Dirección BLE explícita y despertar del AP (--ble-address / --wake-ap).
    pub ble_address: Option<String>,
    pub wake_ap: bool,
    cold_retry: Option<ColdRetry>,
}

impl Controller {
    pub fn busy(&self) -> bool {
        self.connecting.load(Ordering::SeqCst)
    }

    /// True while the previous Wi-Fi is still being restored after a disconnect.
    pub fn closing(&self) -> bool {
        self.closer.as_ref().is_some_and(|h| !h.is_finished())
    }

    pub fn idle_for_demo(&self) -> bool {
        self.session.is_none()
            && self.cold_retry.is_none()
            && !self.connecting.load(Ordering::SeqCst)
    }

    pub fn new(log: Arc<LogSink>) -> Self {
        let (notify_tx, notify_rx) = mpsc::channel();
        Self {
            log,
            gamepad: make_gamepad(),
            #[cfg(any(windows, test))]
            legion_flight: Default::default(),
            session: None,
            shared: None,
            wifi: Arc::new(Mutex::new(None)),
            low_latency: Arc::new(WlanLowLatency::new()),
            banner: Arc::new(Mutex::new((
                "idle".into(),
                "Enciende el dron y pulsa Conectar".into(),
            ))),
            connecting: Arc::new(AtomicBool::new(false)),
            cancel: Arc::new(AtomicBool::new(false)),
            rx: None,
            thread: None,
            closer: None,
            record_path: None,
            remux_pending: Vec::new(),
            remux_handles: Vec::new(),
            notify_tx,
            notify_rx,
            last_connect_kind: None,
            link_capabilities: cometa_core::driver::Capabilities::default(),
            ble_address: None,
            wake_ap: false,
            cold_retry: None,
        }
    }

    pub fn banner(&self) -> (String, String) {
        cometa_core::sync::lock(&self.banner).clone()
    }

    pub fn set_banner(&self, stage: &str, text: &str) {
        *cometa_core::sync::lock(&self.banner) = (stage.to_string(), text.to_string());
    }

    pub fn snapshot(&self) -> Option<Snapshot> {
        self.session.as_ref().map(|s| s.snapshot())
    }

    pub fn shared(&self) -> Option<Arc<Shared>> {
        self.shared.clone()
    }

    /// Mensajes de hilos de fondo (fotos, remux) que la UI convierte en toast.
    pub fn drain_notices(&self) -> Vec<Notice> {
        let mut out = Vec::new();
        while let Ok(msg) = self.notify_rx.try_recv() {
            out.push(msg);
        }
        out
    }

    /// Eventos de D-pad del mando drenados de la sesión activa (si la hay).
    pub fn drain_dpad(&self) -> Vec<String> {
        self.session
            .as_ref()
            .map(|s| s.drain_dpad())
            .unwrap_or_default()
    }

    // ------------------------------------------------------------------
    // Conexión
    // ------------------------------------------------------------------

    /// Lanza el hilo de conexión. Para la sesión previa y espera al worker anterior dentro
    /// del nuevo hilo para que el cierre anterior no restaure la Wi-Fi bajo los pies de este.
    /// En `ConnectKind::Udp` (Solo UDP) conserva la conexión Wi-Fi actual y nunca cancela un
    /// intento BLE/Wi-Fi en marcha (cancelarlo restauraría la Wi-Fi de casa).
    pub fn connect(&mut self, kind: ConnectKind, ip: String, port: u16) {
        // A second click must never reset an in-progress button confirmation.
        if self.busy() {
            let _ = self.notify_tx.send((
                Tone::Info,
                "Ya se está conectando · Espera o pulsa Cancelar".into(),
            ));
            return;
        }
        let keep_wifi = matches!(kind, ConnectKind::Udp);
        let prev = self.stop_active(false, keep_wifi);
        let closer = self.closer.clone();
        let cancel = Arc::new(AtomicBool::new(false));
        self.cancel = cancel.clone();
        self.connecting.store(true, Ordering::SeqCst);
        self.last_connect_kind = Some(kind.clone());
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        let banner = self.banner.clone();
        let log = self.log.clone();
        let ble_address = self.ble_address.clone();
        let wake_ap = self.wake_ap;
        let notify = self.notify_tx.clone();
        let thread = std::thread::Builder::new()
            .name("cometa-connect".into())
            .spawn(move || {
                if let Some(prev_handle) = prev {
                    if !prev_handle.is_finished() && !cancel.load(Ordering::SeqCst) {
                        *cometa_core::sync::lock(&banner) =
                            ("connecting".into(), "Cerrando el intento anterior".into());
                        let wait_until = Instant::now() + Duration::from_secs(15);
                        while !prev_handle.is_finished()
                            && !cancel.load(Ordering::SeqCst)
                            && Instant::now() < wait_until
                        {
                            std::thread::sleep(Duration::from_millis(50));
                        }
                        if prev_handle.is_finished() {
                            let _ = prev_handle.join();
                        } else if !cancel.load(Ordering::SeqCst) {
                            log.warn("[connect] previous_attempt_timeout wait_s=15 continue=true");
                        }
                    } else {
                        let _ = prev_handle.join();
                    }
                }
                // The old Wi-Fi must be restored before this attempt joins another network.
                if let Some(closer) = closer {
                    if !cancel.load(Ordering::SeqCst) && !closer.is_finished() {
                        *cometa_core::sync::lock(&banner) = (
                            "connecting".into(),
                            "Devolviendo el Wi-Fi al ordenador".into(),
                        );
                    }
                    if !wait_finished(&closer, Some(&cancel), Duration::from_secs(15))
                        && !cancel.load(Ordering::SeqCst)
                    {
                        log.warn("[connect] wifi_restore_timeout wait_s=15 continue=true");
                    }
                }
                if cancel.load(Ordering::SeqCst) {
                    let _ = tx.send(ConnectEvent::Failed(CANCELLED.into()));
                    return;
                }
                let result = if let ConnectKind::Crsf {
                    port: serie,
                    baud,
                    arm_channel,
                } = &kind
                {
                    // Driver directo: no hay BLE ni Wi-Fi que negociar.
                    *cometa_core::sync::lock(&banner) = (
                        "crsf".into(),
                        format!("Abriendo la radio en {serie} a {baud} baudios"),
                    );
                    log.info(&format!("[crsf] connect port=\"{serie}\" baud={baud}"));
                    ConnectEvent::Done(Box::new(ConnectOk {
                        method: "crsf".into(),
                        wifi: None,
                        creds: None,
                        crsf: Some((serie.clone(), *baud, *arm_channel)),
                        mavlink: None,
                    }))
                } else if let ConnectKind::Mavlink { endpoint } = &kind {
                    // Driver directo: el endpoint de telemetría es todo el enlace.
                    *cometa_core::sync::lock(&banner) =
                        ("mavlink".into(), format!("Abriendo MAVLink en {endpoint}"));
                    log.info(&format!("[mavlink] connect endpoint=\"{endpoint}\""));
                    ConnectEvent::Done(Box::new(ConnectOk {
                        method: "mavlink".into(),
                        wifi: None,
                        creds: None,
                        crsf: None,
                        mavlink: Some(endpoint.clone()),
                    }))
                } else {
                    run_connect(
                        kind,
                        ip,
                        port,
                        ble_address,
                        wake_ap,
                        cancel,
                        banner,
                        log,
                        notify,
                    )
                };
                let _ = tx.send(result);
            });
        // Un hilo que no arranca no puede dejar `connecting` a true (botón
        // colgado con "Conectando…" eterno): se limpia y se avisa en el banner.
        match thread {
            Ok(handle) => self.thread = Some(handle),
            Err(e) => {
                self.connecting.store(false, Ordering::SeqCst);
                let msg = format!("No se pudo empezar a conectar: {e}");
                self.set_banner("error", &msg);
                let _ = self.notify_tx.send((Tone::Danger, msg));
            }
        }
    }

    /// Recoge el resultado del hilo de conexión (llamar cada frame).
    pub fn poll_connect(&mut self) -> Vec<ConnectEvent> {
        let mut out = Vec::new();
        if let Some(rx) = &self.rx {
            loop {
                match rx.try_recv() {
                    Ok(ev) => {
                        self.connecting.store(false, Ordering::SeqCst);
                        if let ConnectEvent::Failed(msg) = &ev {
                            if msg == CANCELLED {
                                continue;
                            }
                            self.set_banner("error", msg);
                        }
                        out.push(ev);
                    }
                    Err(mpsc::TryRecvError::Empty) => break,
                    Err(mpsc::TryRecvError::Disconnected) => {
                        self.connecting.store(false, Ordering::SeqCst);
                        break;
                    }
                }
            }
        }
        if self.connecting.load(Ordering::Relaxed) {
            if let Some(t) = &self.thread {
                if t.is_finished() {
                    self.connecting.store(false, Ordering::SeqCst);
                }
            }
        }
        out
    }

    /// Abre la sesión UDP con los datos ya resueltos (llamado desde la UI al recibir ConnectOk).
    #[allow(clippy::too_many_arguments)]
    pub fn start_session(
        &mut self,
        ok: ConnectOk,
        ip: &str,
        port: u16,
        dry: bool,
        gain: f64,
        settings: &Settings,
        record_path: Option<PathBuf>,
    ) {
        if let Some(conn) = ok.wifi {
            // En Solo UDP no pisar una conexión gestionada previa que guarda perfiles pausados.
            let mut slot = cometa_core::sync::lock(&self.wifi);
            if ok.method != "udp" || slot.is_none() {
                *slot = Some(conn);
            }
        }
        let params = LaunchParams {
            method: ok.method,
            ip: ip.to_string(),
            port,
            dry,
            gain,
            settings: settings.clone(),
            record_path,
        };
        self.launch_session(params.clone());
        self.cold_retry = Some(ColdRetry {
            params,
            attempt: 0,
            started_at: Instant::now(),
            next_at: None,
        });
    }

    /// Abre una sesión CRSF (módulo ELRS por serie). No toca Wi-Fi ni UDP: el
    /// enlace es el módulo, y el vídeo no existe en este transporte.
    pub fn start_crsf_session(
        &mut self,
        port: String,
        baud: u32,
        arm_channel: u8,
        gain: f64,
        settings: &Settings,
    ) {
        if let Some(mut prev) = self.session.take() {
            prev.stop();
        }
        self.shared = None;
        let mut cfg = SessionConfig::new(self.log.clone(), self.gamepad.clone());
        #[cfg(windows)]
        if let Some(pad) = crate::app::legion_pad::FlightPad::start(self.gamepad.clone()) {
            self.legion_flight = Arc::downgrade(&pad);
            cfg.gamepad = pad;
            self.log.info("[pad] crsf source=xinput waiting_for_center");
        }
        cfg.method = "crsf".into();
        cfg.dry = true;
        cfg.gain = gain;
        cfg.settings = settings.clone();
        let driver = cometa_core::drivers::CrsfDriver::new(port.clone(), baud, arm_channel);
        self.link_capabilities = driver.capabilities();
        let mut session = driver.session(cfg);
        let shared = session.shared();
        session.start();
        self.shared = Some(shared);
        self.session = Some(session);
        self.last_connect_kind = Some(ConnectKind::Crsf {
            port,
            baud,
            arm_channel,
        });
        self.set_banner("connecting", "Radio abierta · Esperando al dron");
    }

    /// Abre una sesión MAVLink (ArduPilot/PX4 por UDP). Como CRSF, el
    /// enlace es el propio endpoint: no toca Wi-Fi, UDP del Neo ni vídeo.
    pub fn start_mavlink_session(&mut self, endpoint: String, gain: f64, settings: &Settings) {
        if let Some(mut prev) = self.session.take() {
            prev.stop();
        }
        self.shared = None;
        let mut cfg = SessionConfig::new(self.log.clone(), self.gamepad.clone());
        cfg.method = "mavlink".into();
        cfg.dry = true;
        cfg.gain = gain;
        cfg.settings = settings.clone();
        let driver = cometa_core::drivers::MavlinkDriver::new(endpoint.clone());
        let caps = driver.capabilities();
        self.link_capabilities = caps;
        self.log.info(&format!(
            "[mavlink] capabilities sticks={} commands={} telemetry={} bank_validated=false",
            caps.sticks, caps.commands, caps.telemetry
        ));
        let mut session = driver.session(cfg);
        let shared = session.shared();
        session.start();
        self.shared = Some(shared);
        self.session = Some(session);
        self.last_connect_kind = Some(ConnectKind::Mavlink { endpoint });
        self.set_banner("connecting", "MAVLink abierto · Esperando al vehículo");
    }

    fn launch_session(&mut self, params: LaunchParams) {
        let bind_ip = wifi::local_drone_subnet_ip(&params.ip);
        let wifi_ptr = self.wifi.clone();
        let low = self.low_latency.clone();
        let shared_ref: Arc<Mutex<Option<Arc<Shared>>>> = Arc::new(Mutex::new(None));
        let shared_for_probe = shared_ref.clone();
        let probe: LinkProbe = Arc::new(move || {
            let live = cometa_core::sync::lock(&shared_for_probe)
                .as_ref()
                .map(|sh| cometa_core::sync::lock(&sh.snapshot).stage == Stage::Live)
                .unwrap_or(false);
            // netsh (3-6 s) fuera del Mutex: un Desconectar en ese hueco no espera a la sonda.
            let interfaces = wifi::wlan_interfaces()?;
            wifi::wlan_link_resolve(&wifi_ptr, &interfaces, live, &low)
                .map(|l| (l.signal, l.channel))
        });
        let mut cfg = SessionConfig::new(self.log.clone(), self.gamepad.clone());
        cfg.ip = params.ip;
        cfg.port = params.port;
        cfg.dry = params.dry;
        cfg.gain = params.gain;
        cfg.bind_ip = bind_ip;
        cfg.method = params.method;
        cfg.record_path = params.record_path;
        cfg.link_probe = Some(probe);
        cfg.settings = params.settings.clone();
        self.link_capabilities = cometa_core::drivers::NeoDriver.capabilities();
        let mut neo = Session::new(cfg);
        let shared = neo.shared();
        *cometa_core::sync::lock(&shared_ref) = Some(shared.clone());
        neo.start();
        self.shared = Some(shared);
        self.session = Some(Box::new(neo));
        self.low_latency.apply();
        if params.settings.capture_link {
            self.set_capture(true);
        }
        self.set_banner("connecting", "Enlace abierto · Esperando datos del dron");
    }

    /// Reintento automático si la sesión muere antes de enlazar (AP frío: hasta 2 reintentos).
    /// Port no bloqueante de `_watch_session` de `__main__.py`.
    pub fn poll_retry(&mut self) {
        let Some(mut state) = self.cold_retry.take() else {
            return;
        };
        if let Some(when) = state.next_at {
            if Instant::now() < when {
                self.cold_retry = Some(state);
                return;
            }
            state.next_at = None;
            state.started_at = Instant::now();
            self.launch_session(state.params.clone());
            self.cold_retry = Some(state);
            return;
        }
        let Some(snap) = self.snapshot() else {
            return;
        };
        if snap.stage == Stage::Live || state.started_at.elapsed() >= COLD_WATCH_WINDOW {
            return;
        }
        if snap.stage == Stage::Error {
            if state.attempt >= MAX_COLD_RETRIES {
                self.set_banner("error", &snap.status_text);
                return;
            }
            state.attempt += 1;
            let why = snap.status_text.split(" · ").next().unwrap_or_default();
            self.set_banner(
                "retry",
                &format!("Intento {} de {MAX_COLD_RETRIES} · {why}", state.attempt),
            );
            if let Some(mut s) = self.session.take() {
                s.stop();
            }
            self.shared = None;
            state.next_at = Some(Instant::now() + COLD_RETRY_DELAY);
        }
        self.cold_retry = Some(state);
    }

    fn is_flying(&self) -> bool {
        self.session
            .as_ref()
            .map(|s| s.snapshot().motors_running())
            .unwrap_or(false)
    }

    /// Periodic tick: flush deferred MP4 remuxes once the aircraft is on the ground.
    pub fn poll(&mut self) {
        self.poll_recording();
        if !self.is_flying() && !self.remux_pending.is_empty() {
            self.flush_pending_remuxes();
        }
    }

    /// Para la sesión y devuelve la Wi-Fi del equipo a la red de casa.
    pub fn disconnect(&mut self, log_banner: bool) {
        let _ = self.stop_active(log_banner, false);
    }

    /// Cierre definitivo al salir de la app: espera hasta 15 s al hilo de conexión cancelado
    /// (para que Windows termine de restaurar perfiles Wi-Fi pausados) y completa los remux pendientes.
    pub fn shutdown(&mut self) {
        let prev = self.stop_active(false, false);
        if let Some(handle) = prev {
            if wait_finished(&handle, None, Duration::from_secs(15)) {
                let _ = handle.join();
            }
        }
        // The user's own Wi-Fi must be back before the process ends.
        if let Some(handle) = self.closer.take() {
            wait_finished(&handle, None, Duration::from_secs(15));
        }
        self.flush_pending_remuxes();
        for handle in self.remux_handles.drain(..) {
            let _ = handle.join();
        }
    }

    fn stop_active(&mut self, log_banner: bool, keep_wifi: bool) -> Option<JoinHandle<()>> {
        let was_flying = self.is_flying();
        let mut closing = false;
        self.cancel.store(true, Ordering::SeqCst);
        self.cold_retry = None;
        if let Some(path) = self.record_path.take() {
            if let Some(s) = &self.session {
                s.set_record_path(None);
            }
            if !self.remux_pending.contains(&path) {
                self.remux_pending.push(path);
            }
        }
        if let Some(mut s) = self.session.take() {
            s.stop();
        }
        self.shared = None;
        self.link_capabilities = cometa_core::driver::Capabilities::default();
        if !was_flying {
            self.flush_pending_remuxes();
        }
        if !keep_wifi {
            self.low_latency.release();
            // close() ejecuta netsh/networksetup (hasta 4 s): va a un hilo, encadenado tras
            // el cierre anterior, para no congelar la UI ni pisar un cierre en marcha.
            let pending = cometa_core::sync::lock(&self.wifi).take();
            if let Some(mut conn) = pending {
                if log_banner {
                    self.set_banner("disconnecting", "Devolviendo el Wi-Fi al ordenador");
                }
                let banner = self.banner.clone();
                self.closer = Some(spawn_close(self.closer.take(), move || {
                    conn.close();
                    let mut b = cometa_core::sync::lock(&banner);
                    if b.0 == "disconnecting" {
                        *b = ("disconnected".into(), "Desconectado".into());
                    }
                }));
                closing = true;
            }
        }
        let prev = self.thread.take();
        self.rx = None;
        self.connecting.store(false, Ordering::SeqCst);
        if log_banner && !closing {
            self.set_banner("disconnected", "Desconectado");
        }
        prev
    }

    // ------------------------------------------------------------------
    // Acciones de vuelo (delegadas a la sesión)
    // ------------------------------------------------------------------

    pub fn set_input_source(&self, source: InputSource) {
        if let Some(s) = &self.session {
            s.set_input_source(source);
        }
        if let Some(sh) = &self.shared {
            cometa_core::sync::lock(&sh.controls).input_source = source;
        }
    }

    pub fn set_dry(&mut self, dry: bool) {
        if let Some(state) = &mut self.cold_retry {
            state.params.dry = dry;
        }
        if let Some(s) = &self.session {
            s.set_dry(dry);
        }
    }

    /// Avisa al driver de que hay un diálogo/menú abierto (bloquea Y/B del mando).
    pub fn set_ui_modal(&self, modal: bool) {
        if let Some(s) = &self.session {
            s.set_ui_modal(modal);
        }
    }

    pub fn request_takeoff(&self) -> Option<bool> {
        self.session.as_ref().map(|s| s.request_takeoff())
    }

    pub fn request_confirmed_neo_takeoff(&self, keyboard: bool, no_gps: bool) -> Option<bool> {
        self.session
            .as_ref()
            .map(|s| s.request_confirmed_neo_takeoff(keyboard, no_gps))
    }

    pub fn request_land(&self) {
        if let Some(s) = &self.session {
            s.request_land();
        }
    }

    pub fn request_force_land(&self) {
        if let Some(s) = &self.session {
            s.request_force_land();
        }
    }

    pub fn request_go_home(&self) {
        if let Some(s) = &self.session {
            s.request_go_home();
        }
    }

    pub fn request_gimbal(&self, pitch: f64) {
        if let Some(s) = &self.session {
            s.request_gimbal_abs(pitch);
        }
    }

    pub fn toggle_sport(&self) {
        if let Some(s) = &self.session {
            s.toggle_sport();
        }
    }

    /// Una sincronización explícita restaura todos los parámetros de vuelo.
    pub fn apply_settings(&mut self, settings: &Settings) {
        self.sync_settings(None, settings);
    }

    /// Una edición de Visión, sonido o interfaz no debe reescribir los
    /// controles de la sesión ni la configuración de un reintento pendiente.
    pub fn apply_edits(&mut self, before: &Settings, settings: &Settings) {
        self.sync_settings(Some(before), settings);
        if before.capture_link != settings.capture_link {
            self.set_capture(settings.capture_link);
        }
    }

    fn sync_settings(&mut self, before: Option<&Settings>, settings: &Settings) {
        let edits = SessionEdits::between(before, settings);
        if edits == SessionEdits::default()
            && before.is_some_and(|s| s.capture_link == settings.capture_link)
        {
            return;
        }
        if let Some(state) = &mut self.cold_retry {
            state.params.gain = settings.gain;
            state.params.settings = settings.clone();
        }
        if let Some(session) = self.session.as_deref() {
            edits.apply(session, settings);
        }
    }

    pub fn set_capture(&mut self, on: bool) {
        let Some(s) = &self.session else { return };
        if on {
            s.set_capture(Some(capture_path()));
        } else {
            s.set_capture(None);
        }
    }

    /// Activa/desactiva el volcado CSV de telemetría. Devuelve un aviso para la UI.
    pub fn toggle_csv(&mut self, on: bool) -> String {
        let Some(s) = &self.session else {
            return "Conecta antes el dron para guardar la telemetría".into();
        };
        if on {
            let path = flights_dir().join(format!(
                "telemetria-{}.csv",
                chrono::Local::now().format("%Y%m%d-%H%M%S")
            ));
            s.set_telemetry_csv(Some(path.clone()));
            format!("Guardando la telemetría en {}", path.display())
        } else {
            s.set_telemetry_csv(None);
            "Telemetría guardada".into()
        }
    }

    /// REC en caliente. Devuelve el aviso para la UI.
    pub fn toggle_record(&mut self, on: bool) -> String {
        let Some(s) = &self.session else {
            return "Conecta antes el dron para grabar".into();
        };
        if on {
            let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
            let path = match reserve_recording(&flights_dir(), &stamp) {
                Ok(path) => path,
                Err(e) => return self.not_recorded("No se pudo grabar: ~", &e.to_string()),
            };
            if s.set_record_path(Some(path.clone())) {
                self.record_path = Some(path.clone());
                format!("Grabando en {}", path.display())
            } else {
                remove_empty_reservation(&path);
                let err = self
                    .shared
                    .as_ref()
                    .map(|sh| cometa_core::sync::lock(&sh.worker.rec_error).clone())
                    .unwrap_or_default();
                self.not_recorded("No se pudo grabar: ~", &err)
            }
        } else {
            let flying = self.is_flying();
            s.set_record_path(None);
            if let Some(path) = self.record_path.take() {
                if flying {
                    if !self.remux_pending.contains(&path) {
                        self.remux_pending.push(path);
                    }
                    return "Grabación detenida · El MP4 estará listo al aterrizar".into();
                }
                self.spawn_remux(path);
            }
            "Grabación detenida".into()
        }
    }

    fn not_recorded(&self, wording: &str, cause: &str) -> String {
        self.log
            .warn(&format!("[video] record_failed err=\"{cause}\""));
        wording.replace('~', crate::i18n::readable(cause, "mira el registro"))
    }

    /// A full disk stops the recording on its own: say so, and save what there is.
    fn poll_recording(&mut self) {
        let Some(shared) = self.shared.as_ref().filter(|_| self.record_path.is_some()) else {
            return;
        };
        if shared.worker.recording.load(Ordering::SeqCst) {
            return;
        }
        let cause = cometa_core::sync::lock(&shared.worker.rec_error).clone();
        if cause.is_empty() {
            return;
        }
        self.toggle_record(false);
        let notice = self.not_recorded("La grabación se ha cortado: ~", &cause);
        let _ = self.notify_tx.send((Tone::Warn, notice));
    }

    fn flush_pending_remuxes(&mut self) {
        let pending: Vec<PathBuf> = std::mem::take(&mut self.remux_pending);
        for path in pending {
            self.spawn_remux(path);
        }
    }

    /// Remux del .hevc cerrado a .mp4 en un hilo aparte, avisando por la cola.
    fn spawn_remux(&mut self, path: PathBuf) {
        self.remux_handles.retain(|h| !h.is_finished());
        let worker = self.shared.as_ref().map(|sh| sh.worker.clone());
        let tx = self.notify_tx.clone();
        if let Ok(handle) = std::thread::Builder::new()
            .name("cometa-remux".into())
            .spawn(move || {
                if let Some(w) = worker {
                    if !w.wait_rec_closed(Duration::from_secs_f64(REC_CLOSE_WAIT_S)) {
                        let _ = tx.send((
                            Tone::Warn,
                            "La grabación sigue sin cerrarse · Se queda en formato HEVC, sin MP4"
                                .into(),
                        ));
                        return;
                    }
                }
                match remux_recording(&path) {
                    Ok(out) => {
                        let name = out.file_name().unwrap_or_default().to_string_lossy();
                        let _ = tx.send((Tone::Ok, format!("Vídeo listo · {name}")));
                    }
                    Err(e) => {
                        let name = path.file_name().unwrap_or_default().to_string_lossy();
                        let why = format!(
                            "No se pudo crear el MP4 de {name}: {e} · Se conserva el original"
                        );
                        let _ = tx.send((Tone::Warn, why));
                    }
                }
            })
        {
            self.remux_handles.push(handle);
        }
    }

    /// Foto no bloqueante: pide el frame nativo al decoder (2 s) o cae al último mostrado,
    /// todo dentro de un hilo de fondo para no congelar jamás el HUD.
    pub fn take_photo(
        &self,
        visible: Option<Arc<RgbFrame>>,
        external: bool,
    ) -> Result<&'static str, String> {
        // El decoder conserva su última imagen nativa incluso si deja de recibir
        // paquetes. Solo se puede pedir si el visor sigue mostrando vídeo reciente.
        let Some(visible) = visible else {
            return Err("Aún no hay ninguna imagen que guardar".into());
        };
        // Si hay HDMI y sesión a la vez, la foto debe ser de la imagen visible.
        let worker = self
            .shared
            .as_ref()
            .filter(|_| !external)
            .map(|sh| sh.worker.clone());
        let name = format!(
            "foto-{}.png",
            chrono::Local::now().format("%Y%m%d-%H%M%S-%3f")
        );
        let target = flights_dir().join(&name);
        let tx = self.notify_tx.clone();
        let spawned = std::thread::Builder::new()
            .name("cometa-photo".into())
            .spawn(move || {
                let native = worker.and_then(|w| w.request_photo(Duration::from_secs(2)));
                let reduced = native.is_none();
                let frame = native.as_ref().unwrap_or(&visible);
                let note = if reduced {
                    " · resolución de pantalla"
                } else {
                    ""
                };
                let _ = tx.send(match save_png(frame, &target) {
                    Ok(()) => (Tone::Ok, format!("Foto guardada · {name}{note}")),
                    Err(e) => (Tone::Warn, format!("No se pudo guardar la foto: {e}")),
                });
            });
        match spawned {
            Ok(_) => Ok("Guardando la foto"),
            Err(e) => Err(format!("No se pudo guardar la foto: {e}")),
        }
    }
}

impl Drop for Controller {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// El driver abre en modo append para poder reconectar. Solo un REC nuevo
/// reserva nombre y conserva el formato histórico si está libre.
fn reserve_recording(dir: &Path, stamp: &str) -> io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    for i in 0..1000 {
        let suffix = if i == 0 {
            String::new()
        } else {
            format!("-{i}")
        };
        let path = dir.join(format!("vuelo-{stamp}{suffix}.hevc"));
        if path.with_extension("mp4").try_exists()?
            || path.with_extension("mp4.part").try_exists()?
        {
            continue;
        }
        match File::create_new(&path) {
            Ok(_) => return Ok(path),
            Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(ErrorKind::AlreadyExists.into())
}

fn remove_empty_reservation(path: &Path) {
    if path
        .symlink_metadata()
        .is_ok_and(|m| m.is_file() && m.len() == 0)
    {
        let _ = std::fs::remove_file(path);
    }
}

/// El conversor publica el MP4 una vez cerrado y protege los destinos existentes.
fn remux_recording(path: &Path) -> Result<PathBuf, String> {
    decode::remux_to_mp4(path, 30)
}

/// PNG RGB24 en disco (fotos). Escribe a `<nombre>.part` y renombra: la galería
/// nunca ve una foto a medias y un fallo no deja nada.
pub fn save_png(frame: &RgbFrame, path: &std::path::Path) -> Result<(), String> {
    // The encoder panics on a wrong length, and a panic in the photo thread is silent.
    if frame.rgb.len() != frame.width as usize * frame.height as usize * 3 {
        return Err("fotograma no válido".into());
    }
    let mut part = path.as_os_str().to_owned();
    part.push(".part");
    let part = PathBuf::from(part);
    let result = image::save_buffer_with_format(
        &part,
        &frame.rgb,
        frame.width,
        frame.height,
        image::ColorType::Rgb8,
        image::ImageFormat::Png,
    )
    .map_err(|e| e.to_string())
    .and_then(|()| std::fs::rename(&part, path).map_err(|e| e.to_string()));
    if result.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    result
}

pub fn make_gamepad() -> Arc<dyn GamepadProvider> {
    match GilrsSticks::new() {
        Ok(g) => Arc::new(g),
        Err(_) => Arc::new(NullSticks),
    }
}

pub fn capture_path() -> PathBuf {
    flights_dir().join(format!(
        "captura-{}.pcap",
        chrono::Local::now().format("%Y%m%d-%H%M%S")
    ))
}

/// Hilo de trabajo: resuelve credenciales por BLE (siempre en `ConnectKind::Ble`, para
/// autorizar/despertar el Neo y respetar REEMPAREJAR) o manuales, conecta la Wi-Fi y devuelve
/// el resultado.
#[allow(clippy::too_many_arguments)]
fn run_connect(
    kind: ConnectKind,
    ip: String,
    port: u16,
    ble_address: Option<String>,
    wake_ap: bool,
    cancel: Arc<AtomicBool>,
    banner: Arc<Mutex<(String, String)>>,
    log: Arc<LogSink>,
    notify: mpsc::Sender<Notice>,
) -> ConnectEvent {
    let _ = port;
    let set = |stage: &str, msg: &str| {
        if !cancel.load(Ordering::SeqCst) {
            *cometa_core::sync::lock(&banner) = (stage.to_string(), msg.to_string());
            log.info(&format!("[connect] stage={stage}"));
        }
    };
    let result: Result<ConnectOk, String> = (|| match kind {
        ConnectKind::Crsf { .. } => {
            // Se resuelve en `connect()` sin pasar por el hilo de red.
            Err("CRSF se conecta directamente".into())
        }
        ConnectKind::Mavlink { .. } => {
            // Se resuelve en `connect()` sin pasar por el hilo de red.
            Err("MAVLink se conecta directamente".into())
        }
        ConnectKind::Udp => {
            let conn = WifiConnection::manual(&ip);
            if conn.local_ip().is_some() {
                set(
                    "connecting",
                    "Ya estás en el Wi-Fi del dron · Abriendo el enlace",
                );
            } else {
                set("connecting", &format!("Abriendo el enlace con {ip}"));
            }
            Ok(ConnectOk {
                method: "udp".into(),
                wifi: Some(conn),
                creds: None,
                crsf: None,
                mavlink: None,
            })
        }
        ConnectKind::Ble => {
            let opts = BleOptions {
                address: ble_address,
                wake_ap,
                ..Default::default()
            };
            let status = {
                let banner = banner.clone();
                let log = log.clone();
                let cancel = cancel.clone();
                let notify = notify.clone();
                Arc::new(move |stage: &str, msg: &str| {
                    if !cancel.load(Ordering::SeqCst) {
                        if stage == ble::BLE_WARNING {
                            let _ = notify.send((Tone::Warn, msg.to_string()));
                        } else {
                            *cometa_core::sync::lock(&banner) =
                                (stage.to_string(), msg.to_string());
                        }
                        log.info(&format!("[ble] stage={stage}"));
                    }
                })
            };
            let creds = ble::pair_and_get_wifi(&opts, Some(status), &cancel)
                .map_err(|e| readable(e, NO_BLUETOOTH, &log))?;

            set("wifi", "Entrando en su Wi-Fi");
            let opts = WifiOptions {
                target_ip: ip.clone(),
                paused_file: Some(cred::config_dir().join("paused_profiles.json")),
                expected_mac: creds.mac.clone(),
                ..Default::default()
            };
            let status = {
                let banner = banner.clone();
                let log = log.clone();
                let cancel = cancel.clone();
                Arc::new(move |m: &str| {
                    if !cancel.load(Ordering::SeqCst) {
                        *cometa_core::sync::lock(&banner) = ("wifi".into(), m.to_string());
                        log.info("[wifi] status_update");
                    }
                })
            };
            let conn =
                wifi::connect_wifi(&creds.ssid, &creds.passphrase, &opts, Some(status), &cancel)
                    .map_err(|e| readable(e, NO_WIFI, &log))?;
            Ok(ConnectOk {
                method: "ble".into(),
                wifi: Some(conn),
                creds: Some(creds),
                crsf: None,
                mavlink: None,
            })
        }
        ConnectKind::Wifi { ssid, psk } => {
            if ssid.is_empty() || psk.is_empty() {
                return Err(
                    "Escribe el nombre y la clave de su Wi-Fi, o conecta por Bluetooth".into(),
                );
            }
            let saved = cred::load_credentials(None);
            let cached_mac = saved
                .as_ref()
                .filter(|c| c.ssid == *ssid)
                .map(|c| c.mac.clone())
                .unwrap_or_default();
            let opts = WifiOptions {
                target_ip: ip.clone(),
                paused_file: Some(cred::config_dir().join("paused_profiles.json")),
                expected_mac: cached_mac,
                ..Default::default()
            };
            let status = {
                let banner = banner.clone();
                let log = log.clone();
                let cancel = cancel.clone();
                Arc::new(move |m: &str| {
                    if !cancel.load(Ordering::SeqCst) {
                        *cometa_core::sync::lock(&banner) = ("wifi".into(), m.to_string());
                        log.info("[wifi] status_update");
                    }
                })
            };
            let conn = wifi::connect_wifi(&ssid, &psk, &opts, Some(status), &cancel)
                .map_err(|e| readable(e, NO_WIFI, &log))?;
            // Persist only once the link is up, and never over a pairing for another network.
            save_manual_creds(saved.as_ref(), &ssid, &psk, &log, &notify);
            Ok(ConnectOk {
                method: "wifi".into(),
                wifi: Some(conn),
                creds: None,
                crsf: None,
                mavlink: None,
            })
        }
    })();
    if cancel.load(Ordering::SeqCst) {
        return ConnectEvent::Failed(CANCELLED.into());
    }
    match result {
        Ok(ok) => {
            set("connecting", "Dentro de su Wi-Fi · Abriendo el enlace");
            log.info(&format!("[connect] ready method={}", ok.method));
            ConnectEvent::Done(Box::new(ok))
        }
        Err(e) => {
            log.warn(&format!(
                "[connect] failed err=\"{}\"",
                crate::i18n::english(&e)
            ));
            ConnectEvent::Failed(e)
        }
    }
}

const NO_BLUETOOTH: &str =
    "El Bluetooth ha fallado · Apaga el dron, enciéndelo y vuelve a intentarlo";
const NO_WIFI: &str = "No se pudo entrar en su Wi-Fi · Acércate al dron y vuelve a intentarlo";

/// What the pilot reads when a link fails. The log keeps the exact cause.
fn readable(cause: String, plain: &str, log: &LogSink) -> String {
    log.warn(&format!(
        "[connect] failed err=\"{}\"",
        crate::i18n::english(&cause)
    ));
    crate::i18n::readable(&cause, plain).into()
}

/// Runs `job` on its own thread once `prev` (an earlier close) has finished.
fn spawn_close(
    prev: Option<Arc<JoinHandle<()>>>,
    job: impl FnOnce() + Send + 'static,
) -> Arc<JoinHandle<()>> {
    Arc::new(std::thread::spawn(move || {
        if let Some(prev) = prev {
            while !prev.is_finished() {
                std::thread::sleep(Duration::from_millis(25));
            }
        }
        job();
    }))
}

/// Polls until the thread ends, `cancel` is raised or `limit` passes; true if it ended.
fn wait_finished(handle: &JoinHandle<()>, cancel: Option<&AtomicBool>, limit: Duration) -> bool {
    let deadline = Instant::now() + limit;
    while !handle.is_finished()
        && !cancel.is_some_and(|c| c.load(Ordering::SeqCst))
        && Instant::now() < deadline
    {
        std::thread::sleep(Duration::from_millis(25));
    }
    handle.is_finished()
}

fn save_manual_creds(
    saved: Option<&WifiCredentials>,
    ssid: &str,
    psk: &str,
    log: &LogSink,
    notify: &mpsc::Sender<Notice>,
) {
    if let Some(creds) = manual_creds_to_save(saved, ssid, psk) {
        if let Err(e) = cred::save_credentials(&creds, None) {
            log.warn(&format!("[wifi] credentials_save_failed err=\"{e}\""));
        }
    } else {
        log.info("[wifi] credentials_not_saved reason=other_network_paired");
        let _ = notify.send((
            Tone::Warn,
            "Este Wi-Fi no se ha guardado · Sigue el del dron emparejado. Empareja por Bluetooth para cambiarlo."
                .into(),
        ));
    }
}

/// Credentials to store after a hand-typed network joined: the same network refreshes its
/// key and keeps the paired MAC; another network never replaces a paired one.
fn manual_creds_to_save(
    saved: Option<&WifiCredentials>,
    ssid: &str,
    psk: &str,
) -> Option<WifiCredentials> {
    let mac = match saved {
        Some(c) if c.ssid == ssid => c.mac.clone(),
        Some(c) if !c.mac.is_empty() => return None,
        _ => String::new(),
    };
    Some(WifiCredentials {
        ssid: ssid.to_string(),
        passphrase: psk.to_string(),
        mac,
    })
}

/// A WPA key may start or end with spaces: only the line break of a paste is dropped.
pub fn manual_psk(raw: &str) -> String {
    raw.trim_end_matches(['\r', '\n']).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paired(ssid: &str) -> WifiCredentials {
        WifiCredentials {
            ssid: ssid.into(),
            passphrase: "old".into(),
            mac: "AA:BB:CC:DD:EE:FF".into(),
        }
    }

    #[test]
    fn a_technical_cause_never_reaches_the_pilot() {
        let log = LogSink::new(&std::env::temp_dir());
        let known = "No se ha pulsado a tiempo el botón del Neo";
        assert_eq!(readable(known.into(), NO_BLUETOOTH, &log), known);
        let raw = "connection failed: timeout";
        assert_eq!(readable(raw.into(), NO_BLUETOOTH, &log), NO_BLUETOOTH);
        for plain in [NO_BLUETOOTH, NO_WIFI] {
            assert_ne!(crate::i18n::english(plain), plain);
        }
    }

    #[test]
    fn slow_wifi_close_does_not_block_and_keeps_order() {
        let log = Arc::new(LogSink::new(&std::env::temp_dir()));
        let mut ctrl = Controller::new(log);
        let order = Arc::new(Mutex::new(Vec::new()));
        let (o1, o2) = (order.clone(), order.clone());
        let t0 = Instant::now();
        let first = spawn_close(None, move || {
            std::thread::sleep(Duration::from_millis(300));
            o1.lock().unwrap().push(1);
        });
        ctrl.closer = Some(spawn_close(Some(first), move || o2.lock().unwrap().push(2)));
        assert!(
            t0.elapsed() < Duration::from_millis(100),
            "spawning must not block"
        );
        assert!(ctrl.closing(), "the intermediate state is visible");
        ctrl.shutdown();
        assert!(!ctrl.closing());
        assert_eq!(
            *order.lock().unwrap(),
            vec![1, 2],
            "shutdown waits for restores in order"
        );
    }

    #[test]
    fn disconnect_returns_before_a_slow_restore_finishes() {
        let log = Arc::new(LogSink::new(&std::env::temp_dir()));
        let mut ctrl = Controller::new(log);
        let done = Arc::new(AtomicBool::new(false));
        let d = done.clone();
        ctrl.closer = Some(spawn_close(None, move || {
            std::thread::sleep(Duration::from_millis(300));
            d.store(true, Ordering::SeqCst);
        }));
        *ctrl.wifi.lock().unwrap() = Some(WifiConnection::manual("192.168.2.1"));
        let t0 = Instant::now();
        ctrl.disconnect(true);
        assert!(t0.elapsed() < Duration::from_millis(100));
        assert!(ctrl.closing() && !done.load(Ordering::SeqCst));
        assert_eq!(ctrl.banner().0, "disconnecting");
        ctrl.shutdown();
        assert!(done.load(Ordering::SeqCst));
    }

    #[test]
    fn cancelling_a_connect_never_loses_the_pending_wifi_restore() {
        let log = Arc::new(LogSink::new(&std::env::temp_dir()));
        let mut ctrl = Controller::new(log);
        let done = Arc::new(AtomicBool::new(false));
        let d = done.clone();
        ctrl.closer = Some(spawn_close(None, move || {
            std::thread::sleep(Duration::from_millis(300));
            d.store(true, Ordering::SeqCst);
        }));
        let endpoint = "udpin:127.0.0.1:0".to_string();
        ctrl.connect(ConnectKind::Mavlink { endpoint }, String::new(), 0);
        ctrl.disconnect(false);
        assert!(ctrl.closing(), "the restore is still running");
        ctrl.shutdown();
        assert!(done.load(Ordering::SeqCst), "exit cut the restore short");
    }

    #[test]
    fn manual_wifi_never_overwrites_another_networks_pairing() {
        let saved = paired("DJI-NEO-1");
        assert_eq!(manual_creds_to_save(Some(&saved), "typo", "pw"), None);
        let same = manual_creds_to_save(Some(&saved), "DJI-NEO-1", " pw ").unwrap();
        assert_eq!(
            (same.passphrase.as_str(), same.mac.as_str()),
            (" pw ", "AA:BB:CC:DD:EE:FF")
        );
        assert!(manual_creds_to_save(None, "x", "pw").is_some());
        let (tx, rx) = mpsc::channel();
        let log = LogSink::new(&std::env::temp_dir());
        save_manual_creds(Some(&saved), "OTHER", "pw", &log, &tx);
        assert!(
            rx.try_recv().is_ok(),
            "the discarded network is not explained"
        );
        assert_eq!(manual_psk(" pw \r\n"), " pw ");
    }

    #[test]
    fn session_edits_keep_vision_and_display_changes_out_of_flight_controls() {
        let before = Settings::default();
        let mut after = Settings {
            detect: !before.detect,
            detect_mode: cometa_core::detect::DetectMode::Fire,
            detect_conf: 0.63,
            detect_sound: !before.detect_sound,
            detect_vibration: !before.detect_vibration,
            vision_models: vec!["forest-fire".to_owned()],
            hud: !before.hud,
            video_fill: !before.video_fill,
            ..before.clone()
        };
        let edits = SessionEdits::between(Some(&before), &after);
        assert_eq!(edits, SessionEdits::default());

        // Sesión en memoria, sin start(), con mando nulo. Los valores propios
        // de la sesión permiten detectar incluso una reescritura del perfil.
        let tmp = tempfile::tempdir().unwrap();
        let log = Arc::new(LogSink::new(tmp.path()));
        let session = Session::new(SessionConfig::new(log, Arc::new(NullSticks)));
        let shared = session.shared();
        {
            let mut c = shared.controls.lock().unwrap();
            c.base_gain = 0.27;
            c.batt_land_soc = 41;
            c.gps_takeoff_min = 18;
            c.invert = [true; 4];
        }
        edits.apply(&session, &after);
        {
            let c = shared.controls.lock().unwrap();
            assert_eq!(c.base_gain, 0.27);
            assert_eq!(c.batt_land_soc, 41);
            assert_eq!(c.gps_takeoff_min, 18);
            assert_eq!(c.invert, [true; 4]);
            assert!(c.pending.is_empty());
        }
        // Un cambio explícito de perfil sí llega, sin tocar el resto.
        after.invert_pitch = !before.invert_pitch;
        SessionEdits::between(Some(&before), &after).apply(&session, &after);
        let c = shared.controls.lock().unwrap();
        assert_eq!(c.invert, inversions(&after));
        assert_eq!(c.base_gain, 0.27);
        assert_eq!(c.batt_land_soc, 41);
        assert_eq!(c.gps_takeoff_min, 18);
    }

    #[test]
    fn session_edits_distinguish_full_sync_from_local_changes() {
        let before = Settings::default();
        let all = SessionEdits {
            gain: true,
            safety: true,
            gps: true,
            allow_no_gps: true,
            profile: true,
            input_source: true,
        };
        assert_eq!(SessionEdits::between(None, &before), all);
        let mut after = before.clone();
        after.capture_link = !before.capture_link;
        assert_eq!(
            SessionEdits::between(Some(&before), &after),
            SessionEdits::default()
        );
        after.gain += 0.01;
        after.geofence_land = !before.geofence_land;
        after.gps_stable_s += 1.;
        after.allow_no_gps_flight = !before.allow_no_gps_flight;
        after.deadzone += 0.01;
        after.input_source = cometa_core::settings::InputSource::Keyboard;
        assert_eq!(SessionEdits::between(Some(&before), &after), all);
    }

    #[test]
    fn recording_reserves_unique_names_even_for_simultaneous_starts() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("Vídeos de vuelo");
        let stamp = "20261215-110405";
        let first = reserve_recording(&dir, stamp).unwrap();
        assert_eq!(first, dir.join("vuelo-20261215-110405.hevc"));
        std::fs::write(&first, b"original").unwrap();
        let (second, third) = std::thread::scope(|scope| {
            let other = scope.spawn(|| reserve_recording(&dir, stamp).unwrap());
            (
                reserve_recording(&dir, stamp).unwrap(),
                other.join().unwrap(),
            )
        });
        assert_ne!(second, third);
        for path in [second, third] {
            assert_ne!(path, first);
            assert!(path.is_file());
        }
        assert_eq!(std::fs::read(first).unwrap(), b"original");
    }

    #[test]
    fn recording_skips_existing_mp4_and_partial_without_original() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let mp4 = dir.join("vuelo-20261215-110405.mp4");
        let part = dir.join("vuelo-20261215-110405-1.mp4.part");
        std::fs::write(&mp4, b"video").unwrap();
        std::fs::write(&part, b"part").unwrap();
        let reserved = reserve_recording(dir, "20261215-110405").unwrap();
        assert_eq!(reserved, dir.join("vuelo-20261215-110405-2.hevc"));
        remove_empty_reservation(&reserved);
        assert_eq!(std::fs::read_dir(dir).unwrap().count(), 2);
        assert_eq!(std::fs::read(mp4).unwrap(), b"video");
        assert_eq!(std::fs::read(part).unwrap(), b"part");
    }

    #[test]
    fn recording_deferred_remux_preserves_late_arrivals_and_releases_empty_files() {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("legacy clip.hevc");
        std::fs::write(&src, b"invalid").unwrap();
        for extension in ["mp4", "mp4.part"] {
            let existing = src.with_extension(extension);
            std::fs::write(&existing, b"saved").unwrap();
            assert!(remux_recording(&src).is_err());
            assert_eq!(std::fs::read(&existing).unwrap(), b"saved");
            std::fs::remove_file(existing).unwrap();
        }
        assert!(remux_recording(&src).is_err());
        assert_eq!(std::fs::read_dir(tmp.path()).unwrap().count(), 1);
        assert_eq!(std::fs::read(src).unwrap(), b"invalid");
    }

    #[test]
    #[ignore = "requires FFmpeg CLI with libx265"]
    fn recording_remux_writes_real_mp4_once() {
        let tmp = tempfile::tempdir().unwrap();
        let src = reserve_recording(tmp.path(), "20261215-110405").unwrap();
        assert!(std::process::Command::new("ffmpeg")
            .args([
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "color=size=128x72:duration=0.2",
                "-c:v",
                "libx265",
                "-x265-params",
                "log-level=none",
                "-f",
                "hevc",
                "-y"
            ])
            .arg(&src)
            .status()
            .unwrap()
            .success());
        let dst = remux_recording(&src).unwrap();
        let bytes = std::fs::read(&dst).unwrap();
        assert_eq!(&bytes[4..8], b"ftyp");
        assert!(!src.with_extension("mp4.part").exists());
        assert!(remux_recording(&src).is_err());
        assert_eq!(std::fs::read(dst).unwrap(), bytes);
    }

    #[test]
    fn save_png_writes_rgb_file() {
        let dir = std::env::temp_dir().join(format!("cometa-photo-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("foto.png");
        let frame = RgbFrame {
            rgb: vec![10u8, 20, 30, 40, 50, 60, 70, 80, 90, 1, 2, 3].into(),
            width: 2,
            height: 2,
        };
        save_png(&frame, &path).unwrap();
        let data = std::fs::read(&path).unwrap();
        assert!(data.len() > 8);
        assert_eq!(&data[1..4], b"PNG");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn save_png_leaves_no_partial_file_when_it_fails() {
        let dir = std::env::temp_dir().join(format!("cometa-photo-fail-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("foto.png");
        // 2x2 needs 12 bytes: must be an error, not a panic that kills the thread.
        let frame = RgbFrame {
            rgb: vec![1, 2, 3].into(),
            width: 2,
            height: 2,
        };
        assert!(save_png(&frame, &path).is_err());
        // Cannot publish over a directory: the temporary must not survive the failure.
        let blocked = dir.join("bloqueada.png");
        std::fs::create_dir(&blocked).unwrap();
        let good = RgbFrame {
            rgb: vec![9; 12].into(),
            width: 2,
            height: 2,
        };
        assert!(save_png(&good, &blocked).is_err());
        let left: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().collect();
        assert_eq!(left.len(), 1, "left behind: {left:?}");
        std::fs::remove_dir(&blocked).unwrap();
        // A good save replaces an old photo whole and leaves no temporary.
        std::fs::write(&path, b"old").unwrap();
        save_png(&good, &path).unwrap();
        assert_eq!(&std::fs::read(&path).unwrap()[1..4], b"PNG");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn udp_connect_preserves_existing_wifi_connection() {
        let dir = std::env::temp_dir().join(format!("cometa-ctrl-udp-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let log = Arc::new(LogSink::new(&dir));
        let mut ctrl = Controller::new(log);
        *ctrl.wifi.lock().unwrap() = Some(WifiConnection::manual("192.168.2.1"));
        // stop_active con keep_wifi=true (ruta Solo UDP) conserva la Wi-Fi actual.
        let _ = ctrl.stop_active(false, true);
        assert!(ctrl.wifi.lock().unwrap().is_some());
        // disconnect() sí cierra y limpia la Wi-Fi.
        ctrl.disconnect(false);
        assert!(ctrl.wifi.lock().unwrap().is_none());
        std::fs::remove_dir_all(&dir).ok();
    }

    /// MAVLink es un enlace directo: `connect()` no debe esperar a BLE/Wi-Fi y
    /// `start_mavlink_session` abre el driver aunque el endpoint no exista (el
    /// hilo reporta el fallo en el banner, no un pánico).
    #[test]
    fn mavlink_connect_and_session_do_not_panic() {
        let dir = std::env::temp_dir().join(format!("cometa-ctrl-mav-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let log = Arc::new(LogSink::new(&dir));
        let mut ctrl = Controller::new(log);
        ctrl.connect(
            ConnectKind::Mavlink {
                endpoint: "udpin:127.0.0.1:1".into(),
            },
            "192.168.2.1".into(),
            9003,
        );
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut done = None;
        while Instant::now() < deadline {
            if let Some(ev) = ctrl.poll_connect().into_iter().next() {
                done = Some(ev);
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        match done.expect("connect debe terminar") {
            ConnectEvent::Done(ok) => {
                assert_eq!(ok.method, "mavlink");
                assert_eq!(ok.mavlink.as_deref(), Some("udpin:127.0.0.1:1"));
                assert!(ok.wifi.is_none() && ok.crsf.is_none());
            }
            ConnectEvent::Failed(e) => panic!("connect MAVLink falló: {e}"),
        }
        let settings = Settings::default();
        ctrl.start_mavlink_session("udpin:127.0.0.1:1".into(), 100.0, &settings);
        assert_eq!(
            ctrl.last_connect_kind
                .as_ref()
                .map(|k| matches!(k, ConnectKind::Mavlink { .. })),
            Some(true)
        );
        assert!(
            ctrl.shared.is_some(),
            "la sesión MAVLink debe exponer Shared"
        );
        let caps = ctrl.link_capabilities;
        assert!(caps.telemetry && caps.sticks && caps.commands);
        assert!(!caps.rth, "el autopiloto real no se anuncia");
        assert!(ctrl.snapshot().is_some_and(|s| s.dry));
        ctrl.disconnect(false);
        assert!(!ctrl.link_capabilities.sticks);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn dronebridge_session_uses_udpout_14550_and_starts_safe() {
        let dir = std::env::temp_dir().join(format!("cometa-ctrl-db-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let log = Arc::new(LogSink::new(&dir));
        let mut ctrl = Controller::new(log);
        let endpoint = cometa_core::drivers::mavlink::dronebridge_preset("127.0.0.1");
        assert_eq!(endpoint, "udpout:127.0.0.1:14550");
        ctrl.start_mavlink_session(endpoint.clone(), 100.0, &Settings::default());
        match &ctrl.last_connect_kind {
            Some(ConnectKind::Mavlink { endpoint: got }) => assert_eq!(got, &endpoint),
            other => panic!("preset no quedó en el controller: {other:?}"),
        }
        assert!(ctrl
            .snapshot()
            .is_some_and(|s| s.dry && s.method == "mavlink"));
        assert!(ctrl.link_capabilities.sticks && ctrl.link_capabilities.commands);
        assert!(!ctrl.link_capabilities.rth);
        ctrl.disconnect(false);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn take_photo_with_no_video_returns_immediately() {
        let dir = std::env::temp_dir().join(format!("cometa-ctrl-photo-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let log = Arc::new(LogSink::new(&dir));
        let ctrl = Controller::new(log);
        assert!(ctrl.take_photo(None, false).is_err());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn solo_udp_does_not_cancel_active_wifi_connect() {
        let dir = std::env::temp_dir().join(format!("cometa-ctrl-guard-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let log = Arc::new(LogSink::new(&dir));
        let mut ctrl = Controller::new(log);
        ctrl.connecting.store(true, Ordering::SeqCst);
        ctrl.last_connect_kind = Some(ConnectKind::Ble);
        let cancel_before = ctrl.cancel.clone();
        ctrl.connect(ConnectKind::Udp, "192.168.2.1".into(), 9003);
        assert!(
            !cancel_before.load(Ordering::SeqCst),
            "Solo UDP no debe cancelar la conexión Wi-Fi/BLE en curso"
        );
        let notices = ctrl.drain_notices();
        assert_eq!(notices.len(), 1);
        assert_eq!(notices[0].0, Tone::Info);
        assert!(notices[0].1.contains("Ya se está conectando"));
        ctrl.set_banner("ble_button", "waiting");
        ctrl.connect(ConnectKind::Ble, "192.168.2.1".into(), 9003);
        assert!(Arc::ptr_eq(&cancel_before, &ctrl.cancel));
        assert!(!cancel_before.load(Ordering::SeqCst));
        assert_eq!(ctrl.banner().0, "ble_button");
        ctrl.connecting.store(false, Ordering::SeqCst);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn cancelled_connect_event_never_overwrites_disconnected_banner() {
        let dir = std::env::temp_dir().join(format!("cometa-ctrl-cancel-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let log = Arc::new(LogSink::new(&dir));
        let mut ctrl = Controller::new(log);
        let (tx, rx) = mpsc::channel();
        ctrl.rx = Some(rx);
        ctrl.connecting.store(true, Ordering::SeqCst);
        ctrl.set_banner("disconnected", "Desconectado");
        tx.send(ConnectEvent::Failed(CANCELLED.into())).unwrap();
        let events = ctrl.poll_connect();
        assert!(events.is_empty());
        assert_eq!(ctrl.banner().0, "disconnected");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn remux_deferred_while_flying_and_flushed_on_ground_disconnect() {
        let dir = std::env::temp_dir().join(format!("cometa-ctrl-remux-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let log = Arc::new(LogSink::new(&dir));
        let mut ctrl = Controller::new(log.clone());
        let mut cfg = SessionConfig::new(log, Arc::new(NullSticks));
        cfg.dry = true;
        let session = Session::new(cfg);
        let shared = session.shared();
        // Simular dron en vuelo usando el OSD canónico de demo (motor_on=true, in_air=true).
        shared.snapshot.lock().unwrap().osd = cometa_core::demo::demo_snapshot().osd;
        assert!(session.snapshot().motors_running());
        ctrl.shared = Some(shared.clone());
        ctrl.session = Some(Box::new(session));
        let rec_path = dir.join("vuelo.hevc");
        std::fs::write(&rec_path, b"basura").unwrap();
        ctrl.record_path = Some(rec_path.clone());

        // Parar REC en vuelo difiere el remux hasta aterrizar.
        let msg = ctrl.toggle_record(false);
        assert!(msg.contains("al aterrizar"), "msg={msg}");
        assert_eq!(ctrl.remux_pending, vec![rec_path.clone()]);
        assert!(ctrl.remux_handles.is_empty());

        // Reconexión en vuelo (stop_active con motores aún en marcha) sigue difiriendo el remux.
        let _ = ctrl.stop_active(false, true);
        assert_eq!(ctrl.remux_pending, vec![rec_path.clone()]);
        assert!(ctrl.remux_handles.is_empty());

        // Al desconectar en tierra / cerrar la app se vacía remux_pending y se espera al worker.
        ctrl.shutdown();
        assert!(ctrl.remux_pending.is_empty());
        assert!(ctrl.remux_handles.is_empty());
        let notices = ctrl.drain_notices();
        assert!(
            notices.iter().any(|(_, n)| n.contains("vuelo.hevc")),
            "notices={notices:?}"
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_recording_that_stops_on_its_own_is_told_once_and_kept() {
        let dir = tempfile::tempdir().unwrap();
        let log = Arc::new(LogSink::new(dir.path()));
        let mut ctrl = Controller::new(log.clone());
        let session = Session::new(SessionConfig::new(log, Arc::new(NullSticks)));
        let shared = session.shared();
        // In the air, so that the MP4 waits and only the notice is under test.
        shared.snapshot.lock().unwrap().osd = cometa_core::demo::demo_snapshot().osd;
        ctrl.shared = Some(shared.clone());
        ctrl.session = Some(Box::new(session));
        let path = dir.path().join("vuelo.hevc");
        ctrl.record_path = Some(path.clone());

        shared.worker.recording.store(true, Ordering::SeqCst);
        ctrl.poll();
        assert!(ctrl.drain_notices().is_empty());

        shared.worker.recording.store(false, Ordering::SeqCst);
        let full = std::io::Error::from_raw_os_error(if cfg!(windows) { 112 } else { 28 });
        *shared.worker.rec_error.lock().unwrap() = full.to_string();
        ctrl.poll();
        ctrl.poll();
        let notices = ctrl.drain_notices();
        assert_eq!(notices.len(), 1, "{notices:?}");
        assert_eq!(
            crate::i18n::text_in(&notices[0].1, "es"),
            "La grabación se ha cortado: el disco está lleno"
        );
        assert_eq!(ctrl.remux_pending, vec![path]);
        assert!(ctrl.record_path.is_none());
    }

    #[test]
    fn shutdown_waits_for_cancelled_connect_worker() {
        let dir = std::env::temp_dir().join(format!("cometa-ctrl-shut-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let log = Arc::new(LogSink::new(&dir));
        let mut ctrl = Controller::new(log);
        let cancel = Arc::new(AtomicBool::new(false));
        let restored = Arc::new(AtomicBool::new(false));
        ctrl.cancel = cancel.clone();
        let restored2 = restored.clone();
        ctrl.thread = Some(std::thread::spawn(move || {
            while !cancel.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(10));
            }
            // Simula lo que tarda netsh en restaurar los perfiles Wi-Fi de casa al cancelar.
            std::thread::sleep(Duration::from_millis(80));
            restored2.store(true, Ordering::SeqCst);
        }));
        ctrl.shutdown();
        assert!(
            restored.load(Ordering::SeqCst),
            "shutdown debe esperar a que el hilo de conexión termine de restaurar la Wi-Fi"
        );
        std::fs::remove_dir_all(&dir).ok();
    }
}
