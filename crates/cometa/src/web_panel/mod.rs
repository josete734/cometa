//! Local read-only web panel: HTTP server, pairing/session security and the
//! server that starts and stops with the settings. It never writes flights or sends
//! flight commands; mission files are only read from the configured folder.

pub(crate) mod cloud;
pub(crate) mod data;
pub(crate) use cloud::CloudPanel;
pub(crate) mod http;
pub(crate) mod ui;

use cometa_core::cred;
use cometa_core::settings::{Settings, WebPanelScope};
use rand::RngExt;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const INDEX_HTML: &str = include_str!("../../assets/web/index.html");
const APP_CSS: &str = concat!(
    include_str!("../../../../site/review.css"),
    "\n",
    include_str!("../../assets/web/app.css")
);
const APP_JS: &str = concat!(
    include_str!("../../../../site/review.js"),
    "\n",
    include_str!("../../assets/web/app.js")
);
/// The panel HTML with the build version filled in (single source: Cargo).
fn index_html() -> String {
    INDEX_HTML.replace("{{VERSION}}", cometa_core::VERSION)
}
const I18N_JS: &str = include_str!("../../assets/web/i18n.js");
const FONT_INTER: &[u8] = include_bytes!("../../assets/fonts/Inter-Regular.ttf");
const FONT_INTER_BOLD: &[u8] = include_bytes!("../../assets/fonts/Inter-SemiBold.ttf");
const FONT_MONO: &[u8] = include_bytes!("../../assets/fonts/GeistMono-Regular.ttf");
const FONT_DISPLAY: &[u8] = include_bytes!("../../assets/fonts/BigShouldersDisplay.woff2");
const ICON_PNG: &[u8] = include_bytes!("../../assets/icon.png");
const SESSION_COOKIE: &str = "cometa_panel";
const SESSION_DAYS: u64 = 30;
const PAIR_WINDOW: Duration = Duration::from_secs(60);
const PAIR_MAX_ATTEMPTS: usize = 5;
const MAX_HEADER_BYTES: usize = 32 * 1024;
const MAX_BODY_BYTES: usize = 4096;
const CSP: &str = "default-src 'self'; script-src 'self'; style-src 'self'; img-src 'self' data:; font-src 'self'; connect-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'self'";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Device {
    pub id: String,
    pub name: String,
    /// SHA-256 of the cookie token. The raw token is never stored.
    pub hash: String,
    pub created: u64,
    pub last_seen: u64,
    pub expires: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct DeviceView {
    pub id: String,
    pub name: String,
    pub last_seen: u64,
}

/// Read-only snapshot of the running app for the web panel's live card.
/// Never carries control authority: no sticks, no arm, no settings.
#[derive(Debug, Clone, Default, Serialize)]
pub struct LiveView {
    pub updated: u64,
    /// `demo`, `live` or `ground`.
    pub stage: String,
    pub method: String,
    pub demo: bool,
    pub battery: Option<u8>,
    /// `good`, `fair`, `poor`, `unknown` or `off`.
    pub link: String,
    pub link_age_s: Option<f64>,
    pub wind_ms: Option<u16>,
    /// `off`, `calm`, `advisory`, `limit` or `nodata`.
    pub weather: String,
    /// `off`, `unchecked`, `review`, `published` or `incomplete`.
    pub enaire: String,
    pub enaire_label: String,
}

pub(crate) struct State {
    pub(crate) scope: WebPanelScope,
    pub(crate) code: String,
    pub(crate) devices: Vec<Device>,
    pub(crate) attempts: HashMap<String, Vec<Instant>>,
    pub(crate) devices_path: PathBuf,
    pub(crate) live: LiveView,
}

struct Running {
    stop: Arc<AtomicBool>,
    join: Option<JoinHandle<()>>,
    addr: SocketAddr,
    shared: Arc<Mutex<State>>,
}

/// A DragValue changes the port every frame: restart the server only once the
/// number has stayed the same this long.
pub(crate) const PORT_SETTLE: Duration = Duration::from_millis(500);

/// True once `port` has been the pending value for `wait`.
fn port_settled(
    pending: &mut Option<(u16, Instant)>,
    port: u16,
    now: Instant,
    wait: Duration,
) -> bool {
    match pending {
        Some((p, since)) if *p == port => now.duration_since(*since) >= wait,
        _ => {
            *pending = Some((port, now));
            false
        }
    }
}

type Desired = (WebPanelScope, u16);

#[derive(Default)]
pub struct WebPanel {
    running: Option<Running>,
    applied: Option<Desired>,
    /// Port being dragged, and since when.
    port_drag: Option<(u16, Instant)>,
    /// Tailscale lookup in progress: it runs an external program, so never on the UI thread.
    starting: Option<(Desired, std::sync::mpsc::Receiver<Result<Running, String>>)>,
    last_error: Option<String>,
    last_live: Option<Instant>,
}

impl WebPanel {
    /// Apply the current settings. Idempotent: only restarts on a real change.
    pub fn sync(&mut self, settings: &Settings) {
        let desired = settings
            .web_panel_enabled
            .then_some((settings.web_panel_scope, settings.web_panel_port));
        if let Some((wanted, rx)) = &self.starting {
            match rx.try_recv() {
                Err(std::sync::mpsc::TryRecvError::Empty) => return,
                result => {
                    let current = desired == Some(*wanted);
                    self.starting = None;
                    match result {
                        Ok(Ok(running)) if current => self.running = Some(running),
                        Ok(Ok(mut running)) => stop_running(&mut running), // settings moved on meanwhile
                        Ok(Err(error)) if current => self.last_error = Some(error),
                        Err(_) if current => {
                            self.last_error = Some("No se pudo arrancar el panel.".into())
                        }
                        _ => {}
                    }
                }
            }
        }
        if self.applied == desired
            && (self.running.is_some() || self.last_error.is_some() || desired.is_none())
        {
            self.port_drag = None;
            return;
        }
        // Same scope, new port: the user is probably still dragging the number.
        if let (Some((scope, port)), Some((applied_scope, _))) = (desired, self.applied) {
            if scope == applied_scope
                && !port_settled(&mut self.port_drag, port, Instant::now(), PORT_SETTLE)
            {
                return;
            }
        }
        self.port_drag = None;
        self.stop();
        self.applied = desired;
        self.last_error = None;
        let Some((scope, port)) = desired else {
            log_event("info", "panel_stopped reason=settings");
            return;
        };
        if scope == WebPanelScope::Tailscale {
            let (tx, rx) = std::sync::mpsc::channel();
            self.starting = Some(((scope, port), rx));
            let spawned = thread::Builder::new()
                .name("cometa-web-start".into())
                .spawn(move || {
                    if let Err(std::sync::mpsc::SendError(Ok(mut running))) =
                        tx.send(start(scope, port))
                    {
                        stop_running(&mut running); // nobody is waiting for it any more
                    }
                });
            if spawned.is_err() {
                self.starting = None;
                self.last_error = Some("No se pudo arrancar el panel.".into());
            }
            return;
        }
        self.finish_start(scope, port, start(scope, port));
    }

    fn finish_start(&mut self, scope: WebPanelScope, port: u16, result: Result<Running, String>) {
        match result {
            Ok(running) => {
                cometa_core::logbuf::info(
                    "web",
                    &format!(
                        "panel_started scope={} port={} bind={}",
                        scope.code(),
                        port,
                        running.addr.ip()
                    ),
                );
                self.running = Some(running);
            }
            Err(error) => {
                cometa_core::logbuf::warn(
                    "web",
                    &format!(
                        "panel_start_failed scope={} port={} reason={}",
                        scope.code(),
                        port,
                        error
                    ),
                );
                self.last_error = Some(error);
            }
        }
    }

    pub fn stop(&mut self) {
        self.starting = None;
        if let Some(mut running) = self.running.take() {
            stop_running(&mut running);
            cometa_core::logbuf::info("web", "panel_stopped");
        }
    }

    pub fn address(&self) -> Option<SocketAddr> {
        self.running.as_ref().map(|r| r.addr)
    }

    pub fn display_url(&self) -> Option<String> {
        let addr = self.address()?;
        Some(format!("http://{}:{}", addr.ip(), addr.port()))
    }

    /// Still looking for the address to listen on.
    pub fn starting(&self) -> bool {
        self.starting.is_some()
    }

    #[cfg(test)]
    pub(crate) fn pretend_device(&mut self, id: &str, name: &str, last_seen: u64) {
        if let Some(mut shared) = self.running.as_ref().and_then(|r| r.shared.lock().ok()) {
            shared.devices.push(Device {
                id: id.into(),
                name: name.into(),
                hash: "hash".into(),
                created: last_seen,
                last_seen,
                expires: u64::MAX,
            });
        }
    }

    pub fn last_error(&self) -> Option<&str> {
        self.last_error.as_deref()
    }

    /// True at most once per second while the panel runs, so the app does not
    /// rebuild the live snapshot on every turn.
    pub fn live_due(&mut self) -> bool {
        if self.running.is_none() {
            return false;
        }
        let now = Instant::now();
        if self
            .last_live
            .is_some_and(|t| now.duration_since(t) < Duration::from_secs(1))
        {
            return false;
        }
        self.last_live = Some(now);
        true
    }

    /// Publish the app's read-only live snapshot for `GET /api/live`.
    pub fn publish_live(&mut self, view: LiveView) {
        let Some(running) = &self.running else {
            return;
        };
        let Ok(mut shared) = running.shared.lock() else {
            return;
        };
        shared.live = view;
    }

    pub fn pairing_code(&self) -> Option<String> {
        let running = self.running.as_ref()?;
        if running.shared.lock().ok()?.scope == WebPanelScope::Local {
            return None;
        }
        Some(running.shared.lock().ok()?.code.clone())
    }

    pub fn pairing_url(&self) -> Option<String> {
        let code = self.pairing_code()?;
        self.display_url().map(|url| format!("{url}/?pair={code}"))
    }

    pub fn devices(&self) -> Vec<DeviceView> {
        let Some(running) = &self.running else {
            return Vec::new();
        };
        let Ok(shared) = running.shared.lock() else {
            return Vec::new();
        };
        let mut out: Vec<DeviceView> = shared
            .devices
            .iter()
            .map(|d| DeviceView {
                id: d.id.clone(),
                name: d.name.clone(),
                last_seen: d.last_seen,
            })
            .collect();
        out.sort_by_key(|d| std::cmp::Reverse(d.last_seen));
        out
    }

    pub fn revoke(&mut self, id: &str) {
        let Some(running) = &self.running else {
            return;
        };
        let Ok(mut shared) = running.shared.lock() else {
            return;
        };
        let before = shared.devices.len();
        shared.devices.retain(|d| d.id != id);
        if shared.devices.len() != before {
            save_devices(&shared.devices_path, &shared.devices);
            cometa_core::logbuf::info("web", "device_revoked");
        }
    }
}

impl Drop for WebPanel {
    fn drop(&mut self) {
        self.stop();
    }
}

fn stop_running(running: &mut Running) {
    running.stop.store(true, Ordering::SeqCst);
    if let Some(join) = running.join.take() {
        let _ = join.join();
    }
}

fn log_event(level: &str, msg: &str) {
    match level {
        "warn" => cometa_core::logbuf::warn("web", msg),
        _ => cometa_core::logbuf::info("web", msg),
    }
}

fn start(scope: WebPanelScope, port: u16) -> Result<Running, String> {
    let ip = bind_ip(scope)?;
    let addr = SocketAddr::new(ip, port);
    let listener =
        TcpListener::bind(addr).map_err(|_| "Puerto ocupado o sin permiso.".to_string())?;
    listener
        .set_nonblocking(true)
        .map_err(|_| "No se pudo escuchar en el puerto.".to_string())?;
    let devices = load_devices();
    let state = Arc::new(Mutex::new(State {
        scope,
        code: format!("{:06}", rand::rng().random_range(0..1_000_000u32)),
        devices,
        attempts: HashMap::new(),
        devices_path: devices_path(),
        live: LiveView::default(),
    }));
    let stop = Arc::new(AtomicBool::new(false));
    let shared = Arc::clone(&state);
    let stop_thread = Arc::clone(&stop);
    let join = thread::Builder::new()
        .name("cometa-web".into())
        .spawn(move || http::serve(listener, shared, stop_thread))
        .map_err(|_| "No se pudo arrancar el panel.".to_string())?;
    Ok(Running {
        stop,
        join: Some(join),
        addr,
        shared: state,
    })
}

fn bind_ip(scope: WebPanelScope) -> Result<IpAddr, String> {
    match scope {
        WebPanelScope::Local => Ok(IpAddr::V4(Ipv4Addr::LOCALHOST)),
        WebPanelScope::Lan => {
            local_lan_ip().ok_or_else(|| "No se encontró una interfaz de red local.".into())
        }
        WebPanelScope::Tailscale => {
            tailscale_ip().ok_or_else(|| "Tailscale no está disponible en este equipo.".into())
        }
    }
}

fn local_lan_ip() -> Option<IpAddr> {
    for target in ["8.8.8.8:80", "192.168.1.1:80", "10.0.0.1:80"] {
        let Ok(sock) = std::net::UdpSocket::bind("0.0.0.0:0") else {
            continue;
        };
        if sock.connect(target).is_ok() {
            if let Ok(local) = sock.local_addr() {
                if let IpAddr::V4(v4) = local.ip() {
                    if !v4.is_loopback() && !v4.is_unspecified() {
                        return Some(IpAddr::V4(v4));
                    }
                }
            }
        }
    }
    None
}

/// Output of an external program, or `None` if it fails or outlives `limit`
/// (a stuck `tailscale` must not hang the caller).
fn command_output(program: &str, args: &[&str], limit: Duration) -> Option<String> {
    let mut child = cometa_core::proc::command(program)
        .args(args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .ok()?;
    let mut stdout = child.stdout.take()?;
    let (tx, rx) = std::sync::mpsc::channel();
    thread::spawn(move || {
        let mut text = String::new();
        let _ = std::io::Read::read_to_string(&mut stdout, &mut text);
        let _ = tx.send(text);
    });
    let text = rx.recv_timeout(limit).ok();
    if text.is_none() {
        let _ = child.kill();
    }
    let status = child.wait().ok()?;
    text.filter(|_| status.success())
}

fn tailscale_ip() -> Option<IpAddr> {
    const LIMIT: Duration = Duration::from_secs(3);
    if let Some(text) = command_output("tailscale", &["ip", "-4"], LIMIT) {
        if let Some(ip) = text
            .split_whitespace()
            .find_map(|s| s.parse::<IpAddr>().ok())
        {
            return Some(ip);
        }
    }
    // Fallback: parse `ifconfig`/`ip` output for a CGNAT 100.64/10 address.
    for (cmd, args) in [("ifconfig", &[][..]), ("ip", &["-4", "-o", "addr"][..])] {
        if let Some(text) = command_output(cmd, args, LIMIT) {
            for token in text.split(|c: char| c.is_whitespace() || c == ':' || c == '/') {
                if let Ok(IpAddr::V4(v4)) = token.parse::<IpAddr>() {
                    let octets = v4.octets();
                    if octets[0] == 100 && (64..=127).contains(&octets[1]) && !v4.is_loopback() {
                        return Some(IpAddr::V4(v4));
                    }
                }
            }
        }
    }
    None
}

fn devices_path() -> PathBuf {
    cred::config_dir().join("panel_devices.json")
}

fn load_devices() -> Vec<Device> {
    let now = now_s();
    let raw = std::fs::read(devices_path()).unwrap_or_default();
    let mut list: Vec<Device> = serde_json::from_slice(&raw).unwrap_or_default();
    list.retain(|d| d.expires > now && !d.id.is_empty() && !d.hash.is_empty());
    list
}

fn save_devices(path: &std::path::Path, devices: &[Device]) {
    if let Ok(text) = serde_json::to_string_pretty(devices) {
        let _ = cred::atomic_write_text(path, &(text + "\n"));
    }
}

fn now_s() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};

    #[test]
    fn index_html_carries_the_build_version() {
        let html = index_html();
        assert!(!html.contains("{{VERSION}}"));
        assert!(html.contains(&format!("COMETA {} ·", cometa_core::VERSION)));
    }

    fn free_port() -> u16 {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.local_addr().unwrap().port()
    }

    fn http_get(addr: SocketAddr, path: &str) -> String {
        let mut stream = std::net::TcpStream::connect(addr).unwrap();
        write!(
            stream,
            "GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n"
        )
        .unwrap();
        let mut out = String::new();
        stream.read_to_string(&mut out).unwrap();
        out
    }

    #[test]
    fn local_scope_binds_loopback_only() {
        assert_eq!(
            bind_ip(WebPanelScope::Local).unwrap(),
            IpAddr::V4(Ipv4Addr::LOCALHOST)
        );
    }

    #[test]
    fn loopback_panel_serves_static_assets_with_security_headers() {
        let mut panel = WebPanel::default();
        let settings = Settings {
            web_panel_enabled: true,
            web_panel_scope: WebPanelScope::Local,
            web_panel_port: free_port(),
            ..Default::default()
        };
        panel.sync(&settings);
        let addr = panel.address().expect("panel listening");
        let response = http_get(addr, "/");
        assert!(response.starts_with("HTTP/1.1 200 OK"), "{response}");
        assert!(response.contains("Content-Security-Policy:"));
        assert!(response.contains("X-Content-Type-Options: nosniff"));
        assert!(response.contains("Solo lectura") || response.contains("Cometa"));
        let session = http_get(addr, "/api/session");
        assert!(session.contains("\"authenticated\":true"), "{session}");
        assert!(session.contains("\"local\":true"));
        panel.publish_live(LiveView {
            updated: 123,
            stage: "ground".into(),
            battery: Some(77),
            ..Default::default()
        });
        let live = http_get(addr, "/api/live");
        assert!(
            live.contains("\"battery\":77") && live.contains("\"stage\":\"ground\""),
            "{live}"
        );
        panel.stop();
        assert!(panel.address().is_none());
    }

    #[test]
    fn dragging_the_port_restarts_the_server_once_it_settles() {
        let mut pending = None;
        let t0 = Instant::now();
        let wait = Duration::from_millis(500);
        assert!(!port_settled(&mut pending, 8001, t0, wait));
        assert!(!port_settled(
            &mut pending,
            8002,
            t0 + Duration::from_millis(400),
            wait
        ));
        assert!(
            !port_settled(&mut pending, 8002, t0 + Duration::from_millis(800), wait),
            "timer restarts on a new value"
        );
        assert!(port_settled(
            &mut pending,
            8002,
            t0 + Duration::from_millis(950),
            wait
        ));

        let mut panel = WebPanel::default();
        let first = free_port();
        let mut settings = Settings {
            web_panel_enabled: true,
            web_panel_scope: WebPanelScope::Local,
            web_panel_port: first,
            ..Default::default()
        };
        panel.sync(&settings);
        assert_eq!(panel.address().unwrap().port(), first);
        settings.web_panel_port = free_port();
        panel.sync(&settings);
        assert_eq!(
            panel.address().unwrap().port(),
            first,
            "restarted while dragging"
        );
        std::thread::sleep(PORT_SETTLE + Duration::from_millis(100));
        panel.sync(&settings);
        assert_eq!(panel.address().unwrap().port(), settings.web_panel_port);
        panel.stop();
    }

    #[test]
    fn tailscale_lookup_never_runs_on_the_calling_thread() {
        let mut panel = WebPanel::default();
        let settings = Settings {
            web_panel_enabled: true,
            web_panel_scope: WebPanelScope::Tailscale,
            web_panel_port: free_port(),
            ..Default::default()
        };
        panel.sync(&settings);
        assert!(
            panel.starting.is_some(),
            "the lookup must run in the background"
        );
        panel.stop();
    }

    #[cfg(unix)]
    #[test]
    fn a_stuck_command_times_out() {
        let started = Instant::now();
        assert!(command_output("sleep", &["30"], Duration::from_millis(200)).is_none());
        assert!(started.elapsed() < Duration::from_secs(5));
        assert_eq!(
            command_output("echo", &["hi"], Duration::from_secs(5)).as_deref(),
            Some("hi\n")
        );
    }

    #[test]
    fn history_is_cached_until_the_folder_changes() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let old = std::time::SystemTime::now() - Duration::from_secs(3600);
        // Settled files: a modification time inside the last seconds is never cached.
        let settle = |path: &std::path::Path| {
            let mut open = std::fs::OpenOptions::new();
            open.read(true);
            // FILE_WRITE_ATTRIBUTES, and FILE_FLAG_BACKUP_SEMANTICS to open a folder.
            #[cfg(windows)]
            std::os::windows::fs::OpenOptionsExt::custom_flags(
                std::os::windows::fs::OpenOptionsExt::access_mode(&mut open, 0x100),
                0x0200_0000,
            );
            open.open(path).unwrap().set_modified(old).unwrap();
        };
        let csv = include_bytes!("../../../../docs/examples/oaks.csv");
        std::fs::write(root.join("oaks.csv"), csv).unwrap();
        settle(&root.join("oaks.csv"));
        settle(root);
        let first = data::list(root);
        assert_eq!(first.len(), 1);
        assert!(
            std::sync::Arc::ptr_eq(&first, &data::list(root)),
            "second request re-read the folder"
        );
        std::fs::create_dir_all(root.join("missions")).unwrap();
        let flight = serde_json::json!({"id": "flight-test", "source": "Wi-Fi", "samples": [
            {"time": 1791794520.0, "gps": [40.6231, -3.6409], "altitude": 10.0, "battery": 90.0, "speed": 2.0, "link_age_ms": 30.0},
            {"time": 1791794521.0, "gps": [40.6232, -3.6408], "altitude": 12.0, "battery": 89.0, "speed": 2.5, "link_age_ms": 40.0}]});
        let journal = root.join("missions/flight-test.json");
        std::fs::write(&journal, flight.to_string()).unwrap();
        for p in [&journal, &root.join("missions"), &root.to_path_buf()] {
            settle(p);
        }
        assert_eq!(data::list(root).len(), 2, "a new flight must appear");
    }

    #[test]
    fn demo_csv_matches_the_designed_metrics() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::write(
            root.join("oaks.csv"),
            include_bytes!("../../../../docs/examples/oaks.csv"),
        )
        .unwrap();
        let list = data::list(root);
        assert_eq!(list.len(), 1);
        let s = data::summary(&list[0], root);
        assert_eq!(s["samples"], 273);
        assert_eq!(s["duration_s"], 272.0);
        assert!((s["distance_m"].as_f64().unwrap() - 857.0).abs() < 1.0);
        assert_eq!(s["max_alt_m"], 32.7);
        assert_eq!(s["max_speed_ms"], 4.9);
        assert_eq!(s["min_battery"], 65.0);
        assert_eq!(s["peak_age_ms"], 74.0);
        assert_eq!(s["peak_age_s"], 194.0);
        let d = data::detail(list[0].clone(), root);
        assert_eq!(d["route"].as_array().unwrap().len(), 1);
        assert_eq!(d["samples_data"].as_array().unwrap().len(), 273);
        assert!(d["files_data"]
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f["kind"] == "csv"));
    }

    #[test]
    fn downloads_only_resolve_allowlisted_files_inside_the_flights_folder() {
        let root_dir = tempfile::tempdir().unwrap();
        let outside_dir = tempfile::tempdir().unwrap();
        let root = root_dir.path();
        let outside = outside_dir.path().join("secret.csv");
        std::fs::write(&outside, "secret").unwrap();
        let mut m = crate::mission::Mission {
            id: "flight-test".into(),
            source: "CSV".into(),
            csv_path: Some(outside.clone()),
            ..Default::default()
        };
        assert!(data::resolve_file(root, &m, "csv").is_none());
        assert!(data::resolve_file(root, &m, "json").is_none());
        assert!(data::resolve_file(root, &m, "../secret").is_none());
        assert!(data::resolve_file(root, &m, "unknown").is_none());
        let inside = root.join("ok.csv");
        std::fs::write(&inside, "t,lat,lon\n0,1,2\n").unwrap();
        m.csv_path = Some(inside);
        let link = data::resolve_file(root, &m, "csv").unwrap();
        assert_eq!(link.mime, "text/csv; charset=utf-8");
        assert!(!link.range);
        assert_eq!(link.name, "ok.csv");
        #[cfg(unix)]
        {
            let link_path = root.join("link.csv");
            std::os::unix::fs::symlink(&outside, &link_path).unwrap();
            m.csv_path = Some(link_path);
            assert!(data::resolve_file(root, &m, "csv").is_none());
        }
    }

    #[test]
    fn read_only_history_does_not_modify_the_folder() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("missions")).unwrap();
        let mission = serde_json::json!({
            "id": "flight-test",
            "source": "Wi-Fi",
            "samples": [
                {"time": 1791794520.0, "gps": [40.6231, -3.6409], "altitude": 10.0, "battery": 90.0, "speed": 2.0, "link_age_ms": 30.0},
                {"time": 1791794521.0, "gps": [40.6232, -3.6408], "altitude": 12.0, "battery": 89.0, "speed": 2.5, "link_age_ms": 40.0}
            ]
        });
        std::fs::write(
            root.join("missions/flight-test.json"),
            serde_json::to_string(&mission).unwrap(),
        )
        .unwrap();
        let list = data::list(root);
        assert_eq!(list.len(), 1);
        let detail = data::detail(list[0].clone(), root);
        assert_eq!(detail["samples"], 2);
        assert_eq!(detail["route"].as_array().unwrap().len(), 1);
        assert!(detail["files_data"]
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f["kind"] == "json"));
        assert!(root.join("missions/flight-test.json").is_file());
        let entries: Vec<_> = std::fs::read_dir(root)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(entries.len(), 1, "read-only history must not create files");
    }
}
