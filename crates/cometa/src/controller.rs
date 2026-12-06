//! Orquestación de la conexión y la sesión de vuelo: BLE/Wi-Fi/UDP en un hilo de trabajo,
//! `Session` del núcleo en el hilo de la UI, REC/FOTO/CSV/captura y remux del .hevc.
//! Port de la parte de `__main__.py` (AppController) adaptado a la UI egui.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use cometa_core::ble::{self, BleOptions};
use cometa_core::cred::{self, WifiCredentials};
use cometa_core::decode;
use cometa_core::gamepad::GilrsSticks;
use cometa_core::session::{LinkProbe, LogSink, Session, SessionConfig, Shared, Snapshot};
use cometa_core::settings::Settings;
use cometa_core::sticks::{GamepadProvider, NullSticks};
use cometa_core::video::{RgbFrame, REC_CLOSE_WAIT_S};
use cometa_core::wifi::{self, WifiConnection, WifiOptions, WlanLowLatency};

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
    Done(ConnectOk),
    Failed(String),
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

    // ------------------------------------------------------------------
    // Conexión
    // ------------------------------------------------------------------

    /// Lanza el hilo de conexión. Cancela la anterior primero (como `_launch_worker`).
    pub fn connect(&mut self, kind: ConnectKind, ip: String, port: u16) {
        self.disconnect(false);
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
                let result = run_connect(
                    kind,
                    ip,
                    port,
                    ble_address,
                    wake_ap,
                    cancel.clone(),
                    banner.clone(),
                    log.clone(),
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
            *self.wifi.lock().unwrap() = Some(conn);
        }
        let bind_ip = wifi::local_drone_subnet_ip(ip);
        let wifi_ptr = self.wifi.clone();
        let low = self.low_latency.clone();
        let active = Arc::new(AtomicBool::new(true));
        let probe: LinkProbe = Arc::new(move || {
            let guard = wifi_ptr.lock().unwrap();
            wifi::wlan_link_probe(guard.as_ref(), active.load(Ordering::Relaxed), &low)
                .map(|l| (l.signal, l.channel))
        });
        let mut cfg = SessionConfig::new(self.log.clone(), self.gamepad.clone());
        cfg.ip = ip.to_string();
        cfg.port = port;
        cfg.dry = dry;
        cfg.gain = gain;
        cfg.bind_ip = bind_ip;
        cfg.method = ok.method;
        cfg.record_path = record_path;
        cfg.link_probe = Some(probe);
        cfg.settings = settings.clone();
        let mut session = Session::new(cfg);
        session.start();
        self.shared = Some(session.shared());
        self.session = Some(session);
        self.low_latency.apply();
        if settings.capture_link {
            self.set_capture(true);
        }
        self.set_banner("connecting", "Sesión abierta: esperando datos del dron…");
    }

    /// Para la sesión y devuelve la Wi-Fi del equipo a la red de casa.
    pub fn disconnect(&mut self, log_banner: bool) {
        self.cancel.store(true, Ordering::SeqCst);
        if let Some(mut s) = self.session.take() {
            s.stop();
        }
        self.shared = None;
        self.low_latency.release();
        if let Some(mut conn) = self.wifi.lock().unwrap().take() {
            conn.close();
        }
        if let Some(t) = self.thread.take() {
            // Ya está cancelado; el contrato del BLE/Wi-Fi es abortar en <100 ms.
            // No se bloquea la UI esperándolo: si sigue vivo, sale solo.
            if t.is_finished() {
                let _ = t.join();
            }
        }
        self.rx = None;
        self.connecting.store(false, Ordering::SeqCst);
        if log_banner {
            self.set_banner(
                "disconnected",
                "Desconectado. Elige CONECTAR o una ruta avanzada.",
            );
        }
    }

    // ------------------------------------------------------------------
    // Acciones de vuelo (delegadas a la sesión)
    // ------------------------------------------------------------------

    pub fn set_dry(&mut self, dry: bool) {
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
    pub fn apply_settings(&self, settings: &Settings) {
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

    /// Foto: frame nativo del decoder (2 s) o el último mostrado, guardada en un hilo.
    pub fn take_photo(&self, fallback: Option<&RgbFrame>) -> String {
        let native = self
            .shared
            .as_ref()
            .and_then(|sh| sh.worker.request_photo(Duration::from_secs(2)));
        let reduced = native.is_none();
        let frame = native.or_else(|| fallback.cloned());
        let Some(frame) = frame else {
            return "Aún no hay vídeo para fotografiar".into();
        };
        let name = format!(
            "foto-{}.png",
            chrono::Local::now().format("%Y%m%d-%H%M%S-%3f")
        );
        let target = cred::user_dir().join(&name);
        let note = if reduced {
            " (resolución de pantalla)"
        } else {
            ""
        };
        let tx = self.notify_tx.clone();
        let target2 = target.clone();
        std::thread::Builder::new()
            .name("cometa-photo".into())
            .spawn(move || match save_png(&frame, &target2) {
                Ok(()) => {
                    let _ = tx.send(format!("Foto guardada · {name}{note}"));
                }
                Err(e) => {
                    let _ = tx.send(format!("No se pudo guardar la foto: {e}"));
                }
            })
            .ok();
        format!("Guardando foto…{note}")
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
}

pub fn capture_path() -> PathBuf {
    cred::user_dir().join(format!(
        "captura-{}.pcap",
        chrono::Local::now().format("%Y%m%d-%H%M%S")
    ))
}

/// Hilo de trabajo: resolve credenciales (BLE o caché), conecta la Wi-Fi y devuelve el resultado.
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
            let creds = match cred::load_credentials(None) {
                Some(c) => {
                    log.info(&format!("[ble] credenciales en caché: {}", c.safe_repr()));
                    c
                }
                None => {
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
                    let c = ble::pair_and_get_wifi(&opts, Some(status), &cancel)?;
                    let _ = cred::save_credentials(&c, None);
                    c
                }
            };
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
            ConnectEvent::Done(ok)
        }
        Err(e) => ConnectEvent::Failed(e),
    }
}
