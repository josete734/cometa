//! Orquestación de la conexión y la sesión de vuelo: BLE/Wi-Fi/UDP en un hilo de trabajo,
//! `Session` del núcleo en el hilo de la UI, REC/FOTO/CSV/captura, reintentos de AP frío y
//! remux del .hevc. Port de la parte de `__main__.py` (AppController) adaptado a la UI egui.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use cometa_core::ble::{self, BleOptions};
use cometa_core::cred::{self, WifiCredentials};
use cometa_core::decode;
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
}

pub struct ConnectOk {
    pub method: String,
    pub wifi: Option<WifiConnection>,
    pub creds: Option<WifiCredentials>,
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
    pub session: Option<Session>,
    pub shared: Option<Arc<Shared>>,
    pub wifi: Arc<Mutex<Option<WifiConnection>>>,
    low_latency: Arc<WlanLowLatency>,
    pub banner: Arc<Mutex<(String, String)>>,
    pub connecting: Arc<AtomicBool>,
    cancel: Arc<AtomicBool>,
    rx: Option<mpsc::Receiver<ConnectEvent>>,
    thread: Option<JoinHandle<()>>,
    pub record_path: Option<PathBuf>,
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
                "Enciende el Neo y pulsa CONECTAR".into(),
            ))),
            connecting: Arc::new(AtomicBool::new(false)),
            cancel: Arc::new(AtomicBool::new(false)),
            rx: None,
            thread: None,
            record_path: None,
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
    /// En `ConnectKind::Udp` (Solo UDP) conserva la conexión Wi-Fi actual.
    pub fn connect(&mut self, kind: ConnectKind, ip: String, port: u16) {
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
                let result = run_connect(
                    kind,
                    ip,
                    port,
                    ble_address,
                    wake_ap,
                    cancel,
                    banner,
                    log,
                );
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
        let mut session = Session::new(cfg);
        let shared = session.shared();
        *shared_ref.lock().unwrap() = Some(shared.clone());
        session.start();
        self.shared = Some(shared);
        self.session = Some(session);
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

    /// Para la sesión y devuelve la Wi-Fi del equipo a la red de casa.
    pub fn disconnect(&mut self, log_banner: bool) {
        let _ = self.stop_active(log_banner, false);
    }

    fn stop_active(&mut self, log_banner: bool, keep_wifi: bool) -> Option<JoinHandle<()>> {
        self.cancel.store(true, Ordering::SeqCst);
        self.cold_retry = None;
        if let Some(mut s) = self.session.take() {
            s.stop();
        }
        self.shared = None;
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
            let path = cred::user_dir().join(format!(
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
            let path = cred::user_dir().join(format!(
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
            s.set_record_path(None);
            if let Some(path) = self.record_path.take() {
                self.spawn_remux(path);
            }
            "Grabación detenida".into()
        }
    }

    /// Remux del .hevc cerrado a .mp4 en un hilo aparte, avisando por la cola.
    fn spawn_remux(&self, path: PathBuf) {
        let worker = self.shared.as_ref().map(|sh| sh.worker.clone());
        let tx = self.notify_tx.clone();
        std::thread::Builder::new()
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
            .ok();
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
        let target = cred::user_dir().join(&name);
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
        self.disconnect(false);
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
    cred::user_dir().join(format!(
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
}
