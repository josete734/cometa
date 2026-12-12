//! Orquestación de la conexión y la sesión de vuelo: BLE/Wi-Fi/UDP en un hilo de trabajo,
//! `Session` del núcleo en el hilo de la UI, REC/FOTO/CSV/captura, reintentos de AP frío y
//! remux del .hevc. Port de la parte de `__main__.py` (AppController) adaptado a la UI egui.

use std::path::PathBuf;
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
use cometa_core::settings::Settings;
use cometa_core::sticks::{GamepadProvider, NullSticks};
use cometa_core::video::{RgbFrame, REC_CLOSE_WAIT_S};
use cometa_core::wifi::{self, WifiConnection, WifiOptions, WlanLowLatency};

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
}

pub struct ConnectOk {
    pub method: String,
    pub wifi: Option<WifiConnection>,
    pub creds: Option<WifiCredentials>,
    /// (puerto, baudios, canal AUX de arm) cuando el enlace es un módulo CRSF.
    pub crsf: Option<(String, u32, u8)>,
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

pub struct Controller {
    pub log: Arc<LogSink>,
    pub gamepad: Arc<dyn GamepadProvider>,
    pub session: Option<Box<dyn cometa_core::driver::DriverSession>>,
    pub shared: Option<Arc<Shared>>,
    pub wifi: Arc<Mutex<Option<WifiConnection>>>,
    low_latency: Arc<WlanLowLatency>,
    pub banner: Arc<Mutex<(String, String)>>,
    pub connecting: Arc<AtomicBool>,
    cancel: Arc<AtomicBool>,
    rx: Option<mpsc::Receiver<ConnectEvent>>,
    thread: Option<JoinHandle<()>>,
    pub record_path: Option<PathBuf>,
    remux_pending: Vec<PathBuf>,
    remux_handles: Vec<JoinHandle<()>>,
    notify_tx: mpsc::Sender<String>,
    notify_rx: mpsc::Receiver<String>,
    pub last_connect_kind: Option<ConnectKind>,
    /// Dirección BLE explícita y despertar del AP (--ble-address / --wake-ap).
    pub ble_address: Option<String>,
    pub wake_ap: bool,
    cold_retry: Option<ColdRetry>,
}

impl Controller {
    pub fn new(log: Arc<LogSink>) -> Self {
        let (notify_tx, notify_rx) = mpsc::channel();
        Self {
            log,
            gamepad: make_gamepad(),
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
            record_path: None,
            remux_pending: Vec::new(),
            remux_handles: Vec::new(),
            notify_tx,
            notify_rx,
            last_connect_kind: None,
            ble_address: None,
            wake_ap: false,
            cold_retry: None,
        }
    }

    pub fn banner(&self) -> (String, String) {
        self.banner.lock().unwrap().clone()
    }

    pub fn set_banner(&self, stage: &str, text: &str) {
        *self.banner.lock().unwrap() = (stage.to_string(), text.to_string());
    }

    pub fn snapshot(&self) -> Option<Snapshot> {
        self.session.as_ref().map(|s| s.snapshot())
    }

    pub fn shared(&self) -> Option<Arc<Shared>> {
        self.shared.clone()
    }

    /// Mensajes de hilos de fondo (fotos, remux) que la UI convierte en toast.
    pub fn drain_notices(&self) -> Vec<String> {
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
        if matches!(kind, ConnectKind::Udp)
            && self.connecting.load(Ordering::SeqCst)
            && !matches!(self.last_connect_kind, Some(ConnectKind::Udp))
        {
            let _ = self
                .notify_tx
                .send("Conexión Wi-Fi en curso: espera a que termine o pulsa Desconectar.".into());
            return;
        }
        let keep_wifi = matches!(kind, ConnectKind::Udp);
        let prev = self.stop_active(false, keep_wifi);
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
        let thread = std::thread::Builder::new()
            .name("cometa-connect".into())
            .spawn(move || {
                if let Some(prev_handle) = prev {
                    if !prev_handle.is_finished() && !cancel.load(Ordering::SeqCst) {
                        *banner.lock().unwrap() = (
                            "connecting".into(),
                            "Cerrando el intento de conexión anterior…".into(),
                        );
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
                            log.info(
                                "[conexión] el intento anterior no terminó en 15 s; sigo igualmente",
                            );
                        }
                    } else {
                        let _ = prev_handle.join();
                    }
                }
                if cancel.load(Ordering::SeqCst) {
                    let _ = tx.send(ConnectEvent::Failed("conexión cancelada".into()));
                    return;
                }
                let result = if let ConnectKind::Crsf {
                    port: serie,
                    baud,
                    arm_channel,
                } = &kind
                {
                    // Driver directo: no hay BLE ni Wi-Fi que negociar.
                    *banner.lock().unwrap() = (
                        "crsf".into(),
                        format!("ELRS: abriendo {serie} a {baud} baudios…"),
                    );
                    log.info(&format!("[crsf] conectar en {serie} @ {baud}"));
                    ConnectEvent::Done(Box::new(ConnectOk {
                        method: "crsf".into(),
                        wifi: None,
                        creds: None,
                        crsf: Some((serie.clone(), *baud, *arm_channel)),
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
                    )
                };
                let _ = tx.send(result);
            })
            .expect("spawn connect thread");
        self.thread = Some(thread);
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
                            if msg == "conexión cancelada" {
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
            let mut slot = self.wifi.lock().unwrap();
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
        dry: bool,
        gain: f64,
        settings: &Settings,
    ) {
        if let Some(mut prev) = self.session.take() {
            prev.stop();
        }
        self.shared = None;
        let mut cfg = SessionConfig::new(self.log.clone(), self.gamepad.clone());
        cfg.method = "crsf".into();
        cfg.dry = dry;
        cfg.gain = gain;
        cfg.settings = settings.clone();
        let driver = cometa_core::drivers::CrsfDriver::new(port.clone(), baud, arm_channel);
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
        self.set_banner(
            "connecting",
            "ELRS: módulo abierto, esperando tramas del enlace…",
        );
    }

    fn launch_session(&mut self, params: LaunchParams) {
        let bind_ip = wifi::local_drone_subnet_ip(&params.ip);
        let wifi_ptr = self.wifi.clone();
        let low = self.low_latency.clone();
        let shared_ref: Arc<Mutex<Option<Arc<Shared>>>> = Arc::new(Mutex::new(None));
        let shared_for_probe = shared_ref.clone();
        let probe: LinkProbe = Arc::new(move || {
            let live = shared_for_probe
                .lock()
                .unwrap()
                .as_ref()
                .map(|sh| sh.snapshot.lock().unwrap().stage == Stage::Live)
                .unwrap_or(false);
            let guard = wifi_ptr.lock().unwrap();
            wifi::wlan_link_probe(guard.as_ref(), live, &low).map(|l| (l.signal, l.channel))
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
        let mut neo = Session::new(cfg);
        let shared = neo.shared();
        *shared_ref.lock().unwrap() = Some(shared.clone());
        neo.start();
        self.shared = Some(shared);
        self.session = Some(Box::new(neo));
        self.low_latency.apply();
        if params.settings.capture_link {
            self.set_capture(true);
        }
        self.set_banner("connecting", "Sesión abierta: esperando datos del dron…");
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
                self.set_banner(
                    "error",
                    &format!("{} (reintentos agotados)", snap.status_text),
                );
                return;
            }
            state.attempt += 1;
            self.set_banner(
                "retry",
                &format!(
                    "Reintento {}/{}: {}",
                    state.attempt, MAX_COLD_RETRIES, snap.status_text
                ),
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

    /// Para la sesión y devuelve la Wi-Fi del equipo a la red de casa.
    pub fn disconnect(&mut self, log_banner: bool) {
        let _ = self.stop_active(log_banner, false);
    }

    /// Cierre definitivo al salir de la app: espera hasta 15 s al hilo de conexión cancelado
    /// (para que Windows termine de restaurar perfiles Wi-Fi pausados) y completa los remux pendientes.
    pub fn shutdown(&mut self) {
        let prev = self.stop_active(false, false);
        if let Some(handle) = prev {
            let deadline = Instant::now() + Duration::from_secs(15);
            while !handle.is_finished() && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(25));
            }
            if handle.is_finished() {
                let _ = handle.join();
            }
        }
        self.flush_pending_remuxes();
        for handle in self.remux_handles.drain(..) {
            let _ = handle.join();
        }
    }

    fn stop_active(&mut self, log_banner: bool, keep_wifi: bool) -> Option<JoinHandle<()>> {
        let was_flying = self.is_flying();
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
        if !was_flying {
            self.flush_pending_remuxes();
        }
        if !keep_wifi {
            self.low_latency.release();
            if let Some(mut conn) = self.wifi.lock().unwrap().take() {
                conn.close();
            }
        }
        let prev = self.thread.take();
        self.rx = None;
        self.connecting.store(false, Ordering::SeqCst);
        if log_banner {
            self.set_banner(
                "disconnected",
                "Desconectado. Elige CONECTAR o una ruta avanzada.",
            );
        }
        prev
    }

    // ------------------------------------------------------------------
    // Acciones de vuelo (delegadas a la sesión)
    // ------------------------------------------------------------------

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

    /// Aplica ajustes en caliente a la sesión viva.
    pub fn apply_settings(&mut self, settings: &Settings) {
        if let Some(state) = &mut self.cold_retry {
            state.params.gain = settings.gain;
            state.params.settings = settings.clone();
        }
        let Some(s) = &self.session else { return };
        s.set_gain(settings.gain);
        s.set_safety(
            Some(settings.batt_land_soc),
            Some(settings.geofence_alt_m),
            Some(settings.geofence_dist_m),
            Some(settings.geofence_land),
        );
        s.set_gps_gate(settings.gps_takeoff_min, settings.gps_stable_s);
        s.set_allow_no_gps_flight(settings.allow_no_gps_flight);
        s.set_control_profile(
            settings.expo,
            [
                settings.invert_throttle,
                settings.invert_yaw,
                settings.invert_pitch,
                settings.invert_roll,
            ],
            settings.mode,
            settings.deadzone,
        );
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
            return "Conecta primero para volcar telemetría".into();
        };
        if on {
            let path = flights_dir().join(format!(
                "telemetria-{}.csv",
                chrono::Local::now().format("%Y%m%d-%H%M%S")
            ));
            s.set_telemetry_csv(Some(path.clone()));
            format!("Telemetría CSV: {}", path.display())
        } else {
            s.set_telemetry_csv(None);
            "Telemetría CSV detenida".into()
        }
    }

    /// REC en caliente. Devuelve el aviso para la UI.
    pub fn toggle_record(&mut self, on: bool) -> String {
        let Some(s) = &self.session else {
            return "Conecta primero: la grabación va con la sesión".into();
        };
        if on {
            let path = flights_dir().join(format!(
                "vuelo-{}.hevc",
                chrono::Local::now().format("%Y%m%d-%H%M%S")
            ));
            if s.set_record_path(Some(path.clone())) {
                self.record_path = Some(path.clone());
                format!("Grabando HEVC crudo en {}", path.display())
            } else {
                let err = self
                    .shared
                    .as_ref()
                    .map(|sh| sh.worker.rec_error.lock().unwrap().clone())
                    .unwrap_or_default();
                format!("No se pudo grabar: {err}")
            }
        } else {
            let flying = self.is_flying();
            s.set_record_path(None);
            if let Some(path) = self.record_path.take() {
                if flying {
                    if !self.remux_pending.contains(&path) {
                        self.remux_pending.push(path);
                    }
                    return "Grabación detenida · MP4 al aterrizar".into();
                }
                self.spawn_remux(path);
            }
            "Grabación detenida".into()
        }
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
                        let _ = tx.send(
                            "El .hevc sigue sin cerrar: no se convierte a mp4 (el .hevc queda)"
                                .into(),
                        );
                        return;
                    }
                }
                match decode::remux_to_mp4(&path, 30) {
                    Ok(out) => {
                        let _ = tx.send(format!(
                            "Grabación convertida: {} (se conserva el .hevc)",
                            out.file_name()
                                .map(|n| n.to_string_lossy().into_owned())
                                .unwrap_or_default()
                        ));
                    }
                    Err(e) => {
                        let _ = tx.send(format!(
                            "No se pudo convertir {} a mp4: {e} (el .hevc queda)",
                            path.file_name()
                                .map(|n| n.to_string_lossy().into_owned())
                                .unwrap_or_default()
                        ));
                    }
                }
            })
        {
            self.remux_handles.push(handle);
        }
    }

    /// Foto no bloqueante: pide el frame nativo al decoder (2 s) o cae al último mostrado,
    /// todo dentro de un hilo de fondo para no congelar jamás el HUD.
    pub fn take_photo(&self, fallback: Option<Arc<RgbFrame>>) -> String {
        let worker = self.shared.as_ref().map(|sh| sh.worker.clone());
        if worker.is_none() && fallback.is_none() {
            return "Aún no hay vídeo para fotografiar".into();
        }
        let name = format!(
            "foto-{}.png",
            chrono::Local::now().format("%Y%m%d-%H%M%S-%3f")
        );
        let target = flights_dir().join(&name);
        let tx = self.notify_tx.clone();
        std::thread::Builder::new()
            .name("cometa-photo".into())
            .spawn(move || {
                let native = worker.and_then(|w| w.request_photo(Duration::from_secs(2)));
                let reduced = native.is_none();
                let frame = native.or_else(|| fallback.map(|f| (*f).clone()));
                let Some(frame) = frame else {
                    let _ = tx.send("Aún no hay vídeo para fotografiar".into());
                    return;
                };
                let note = if reduced {
                    " (resolución de pantalla)"
                } else {
                    ""
                };
                match save_png(&frame, &target) {
                    Ok(()) => {
                        let _ = tx.send(format!("Foto guardada · {name}{note}"));
                    }
                    Err(e) => {
                        let _ = tx.send(format!("No se pudo guardar la foto: {e}"));
                    }
                }
            })
            .ok();
        "Guardando foto…".into()
    }
}

impl Drop for Controller {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// PNG RGB24 en disco (fotos).
pub fn save_png(frame: &RgbFrame, path: &std::path::Path) -> Result<(), String> {
    image::save_buffer(
        path,
        &frame.rgb,
        frame.width,
        frame.height,
        image::ColorType::Rgb8,
    )
    .map_err(|e| e.to_string())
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
) -> ConnectEvent {
    let _ = port;
    let set = |stage: &str, msg: &str| {
        if !cancel.load(Ordering::SeqCst) {
            *banner.lock().unwrap() = (stage.to_string(), msg.to_string());
            log.info(&format!("[{stage}] {msg}"));
        }
    };
    let result: Result<ConnectOk, String> = (|| match kind {
        ConnectKind::Crsf { .. } => {
            // Se resuelve en `connect()` sin pasar por el hilo de red.
            Err("CRSF se conecta directamente".into())
        }
        ConnectKind::Udp => {
            let conn = WifiConnection::manual(&ip);
            if let Some(local) = conn.local_ip() {
                set(
                    "connecting",
                    &format!("Subred del dron detectada ({local}). Abriendo UDP…"),
                );
            } else {
                set(
                    "connecting",
                    &format!("Intentando UDP directo a {ip} (sin cambiar Wi-Fi)…"),
                );
            }
            Ok(ConnectOk {
                method: "udp".into(),
                wifi: Some(conn),
                creds: None,
                crsf: None,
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
                Arc::new(move |stage: &str, msg: &str| {
                    if !cancel.load(Ordering::SeqCst) {
                        *banner.lock().unwrap() = (stage.to_string(), msg.to_string());
                        log.info(&format!("[{stage}] {msg}"));
                    }
                })
            };
            let creds = ble::pair_and_get_wifi(&opts, Some(status), &cancel)?;
            if let Err(e) = cred::save_credentials(&creds, None) {
                log.info(&format!(
                    "[ble] no se pudieron guardar las credenciales: {e}"
                ));
            }
            set(
                "wifi",
                &format!("Wi-Fi: conectando al AP oculto '{}'…", creds.ssid),
            );
            let opts = WifiOptions {
                target_ip: ip.clone(),
                paused_file: Some(cred::config_dir().join("paused_profiles.json")),
                ..Default::default()
            };
            let status = {
                let banner = banner.clone();
                let log = log.clone();
                let cancel = cancel.clone();
                Arc::new(move |m: &str| {
                    if !cancel.load(Ordering::SeqCst) {
                        *banner.lock().unwrap() = ("wifi".into(), m.to_string());
                        log.info(&format!("[wifi] {m}"));
                    }
                })
            };
            let conn =
                wifi::connect_wifi(&creds.ssid, &creds.passphrase, &opts, Some(status), &cancel)?;
            Ok(ConnectOk {
                method: "ble".into(),
                wifi: Some(conn),
                creds: Some(creds),
                crsf: None,
            })
        }
        ConnectKind::Wifi { ssid, psk } => {
            if ssid.is_empty() || psk.is_empty() {
                return Err("Introduce SSID y clave (o usa CONECTAR por Bluetooth)".into());
            }
            let creds = WifiCredentials {
                ssid: ssid.clone(),
                passphrase: psk.clone(),
                mac: String::new(),
            };
            if let Err(e) = cred::save_credentials(&creds, None) {
                log.info(&format!(
                    "[wifi] no se pudieron guardar las credenciales: {e}"
                ));
            }
            let opts = WifiOptions {
                target_ip: ip.clone(),
                paused_file: Some(cred::config_dir().join("paused_profiles.json")),
                ..Default::default()
            };
            let status = {
                let banner = banner.clone();
                let log = log.clone();
                let cancel = cancel.clone();
                Arc::new(move |m: &str| {
                    if !cancel.load(Ordering::SeqCst) {
                        *banner.lock().unwrap() = ("wifi".into(), m.to_string());
                        log.info(&format!("[wifi] {m}"));
                    }
                })
            };
            let conn = wifi::connect_wifi(&ssid, &psk, &opts, Some(status), &cancel)?;
            Ok(ConnectOk {
                method: "wifi".into(),
                wifi: Some(conn),
                creds: None,
                crsf: None,
            })
        }
    })();
    if cancel.load(Ordering::SeqCst) {
        return ConnectEvent::Failed("conexión cancelada".into());
    }
    match result {
        Ok(ok) => {
            set("connecting", "Wi-Fi lista: abriendo la sesión…");
            ConnectEvent::Done(Box::new(ok))
        }
        Err(e) => ConnectEvent::Failed(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn save_png_writes_rgb_file() {
        let dir = std::env::temp_dir().join(format!("cometa-photo-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("foto.png");
        let frame = RgbFrame {
            rgb: vec![10u8, 20, 30, 40, 50, 60, 70, 80, 90, 1, 2, 3],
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

    #[test]
    fn take_photo_with_no_video_returns_immediately() {
        let dir = std::env::temp_dir().join(format!("cometa-ctrl-photo-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let log = Arc::new(LogSink::new(&dir));
        let ctrl = Controller::new(log);
        let msg = ctrl.take_photo(None);
        assert!(msg.contains("no hay vídeo"));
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
        assert!(notices[0].contains("Conexión Wi-Fi en curso"));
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
        tx.send(ConnectEvent::Failed("conexión cancelada".into()))
            .unwrap();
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
        assert!(msg.contains("MP4 al aterrizar"), "msg={msg}");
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
            notices.iter().any(|n| n.contains("vuelo.hevc")),
            "notices={notices:?}"
        );
        std::fs::remove_dir_all(&dir).ok();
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
