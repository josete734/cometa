//! USB diagnostics are read-only. The sole opt-in exception is a guarded
//! accelerometer calibration, outside the generic MSP allowlist. No RC,
//! motor control, erase, CLI, firmware or arm commands.

pub mod axes;
pub mod blackbox;
mod calibration;
pub use calibration::{Level, LevelState};
pub mod checks;
pub mod failsafe;
pub mod firmware;
pub mod link;
#[cfg(any(test, debug_assertions))]
pub mod mock;
pub mod proto;
pub mod radio;

pub use axes::{AxisStep, AxisStepOutcome, AxisTest, AxisTestPhase};
pub use blackbox::{BblLogSummary, BlackboxDownload, BlackboxState};
pub use checks::{Check, Estado, Profile, Reading, METEOR75_PRO, NOTICE};
pub use failsafe::{FailsafeResult, FailsafeStep, FailsafeTest, FailsafeWhy};
pub use firmware::{FirmwareCheckState, FirmwareChecker, ReleaseCatalog};
pub use link::{list_ports, BenchPort, OpenError};

use link::{FcLink, LinkError, Transport, REPLY_TIMEOUT};
use proto::cmd;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Default, PartialEq)]
pub enum Phase {
    #[default]
    Idle,
    Connecting,
    Live,
    /// El puerto desapareció (desenchufado o reinicio): esperando a que vuelva.
    Waiting,
    /// No se pudo abrir el puerto o la placa no contesta.
    Failed(String),
}

#[derive(Debug, Clone, Default)]
pub struct BenchState {
    pub phase: Phase,
    pub port: Option<BenchPort>,
    /// `true` cuando `Phase::Failed` se debe a puerto ocupado por otro programa.
    pub port_busy: bool,
    /// Segundos esperando reenumeración tras desaparecer el USB.
    pub waiting_elapsed_s: f32,
    pub reading: Reading,
    pub checks: Vec<Check>,
    pub blackbox: BlackboxState,
    pub level: Level,
    /// The board was told to calibrate. Unplugging it does not take that back.
    pub calibration_sent: bool,
    /// Peticiones enviadas y rechazadas por la lista blanca.
    pub sent: u64,
    pub refused: u64,
    pub reconnects: u32,
}

/// Identifies the live board while a native save dialog is open. The worker's
/// stop flag is unique to an explicit connection. Automatic reopens share the
/// worker, so even the same board must have the same reconnect count.
pub struct BlackboxSession {
    stop: Arc<AtomicBool>,
    reconnects: u32,
    uid_hash: Option<String>,
}

impl BlackboxSession {
    fn matches(&self, state: &BenchState) -> bool {
        !self.stop.load(Ordering::Relaxed)
            && state.phase == Phase::Live
            && self.reconnects == state.reconnects
            && self.uid_hash == state.reading.uid_hash
            && !matches!(state.blackbox, BlackboxState::Downloading { .. })
    }
}

enum BenchCmd {
    ConfirmLevel {
        ticket: u64,
        requested: Instant,
    },
    CancelLevel(u64),
    StartAxisTest,
    ResetAxisTest,
    /// Only for the step that was on screen.
    SkipAxisStep(AxisTestPhase),
    StartFailsafeTest,
    ResetFailsafeTest,
    ResetRadio,
    DownloadBlackbox {
        session: BlackboxSession,
        output_path: PathBuf,
    },
    SetFirmwareCheck(FirmwareCheckState),
}

impl BenchCmd {
    /// Orders about the board as it was when they were given.
    fn needs_a_live_board(&self) -> bool {
        matches!(
            self,
            Self::StartAxisTest
                | Self::SkipAxisStep(_)
                | Self::StartFailsafeTest
                | Self::DownloadBlackbox { .. }
        )
    }
}

type Opener =
    Box<dyn FnMut(&BenchPort) -> Result<(BenchPort, Box<dyn Transport>), OpenError> + Send>;

/// Abre el puerto que sea la misma unidad: tras reenumerar, el nombre puede
/// cambiar, así que se busca por `serial_hash` y luego por VID:PID.
fn reopen(port: &BenchPort) -> Result<(BenchPort, Box<dyn Transport>), OpenError> {
    let available = list_ports();
    let Some(found) = link::find_reopen_port(port, &available) else {
        return Err(OpenError::NotFound(port.name.clone()));
    };
    let io = link::open(&found.name)?;
    Ok((found, io))
}

/// Espera máxima de reenumeración USB (~8 s, anexo C §1.3).
pub const RECONNECT_TIMEOUT: Duration = Duration::from_secs(8);
/// Periodo de lectura en vivo (~25 Hz).
const PERIOD: Duration = Duration::from_millis(40);

fn level_time() -> Instant {
    #[cfg(test)]
    if let Some(now) = tests::sample_time() {
        return now;
    }
    Instant::now()
}

/// Espera entre intentos mientras el puerto no vuelve.
const RETRY: Duration = Duration::from_millis(300);

#[derive(Default)]
pub struct Bench {
    state: Arc<Mutex<BenchState>>,
    /// Only unresolved failures outlive a worker. Never in a snapshot or on disk.
    pending: Arc<Mutex<HashMap<String, FailsafeWhy>>>,
    stop: Arc<AtomicBool>,
    cancel_bb: Arc<AtomicBool>,
    cmd_tx: Option<mpsc::Sender<BenchCmd>>,
    worker: Option<JoinHandle<()>>,
    /// Workers told to stop whose port may still be open. The next worker
    /// joins them before opening, so `disconnect` never blocks its caller.
    stopping: Vec<JoinHandle<()>>,
}

impl Bench {
    /// Conecta con la FC de `port`. Solo se llama desde un botón de la UI.
    pub fn connect(&mut self, port: BenchPort) {
        self.connect_with_timeouts(port, Box::new(reopen), RECONNECT_TIMEOUT, RETRY);
    }

    #[cfg(test)]
    fn connect_with(&mut self, port: BenchPort, opener: Opener) {
        self.connect_with_timeouts(port, opener, RECONNECT_TIMEOUT, RETRY);
    }

    fn connect_with_timeouts(
        &mut self,
        port: BenchPort,
        opener: Opener,
        reconnect_timeout: Duration,
        retry_delay: Duration,
    ) {
        self.disconnect();
        let previous = std::mem::take(&mut self.stopping);
        self.stop = Arc::new(AtomicBool::new(false));
        self.cancel_bb = Arc::new(AtomicBool::new(false));
        let (tx, rx) = mpsc::channel();
        self.cmd_tx = Some(tx);
        *lock(&self.state) = BenchState {
            phase: Phase::Connecting,
            port: Some(port.clone()),
            ..Default::default()
        };
        let (state, stop, cancel_bb) = (
            self.state.clone(),
            self.stop.clone(),
            self.cancel_bb.clone(),
        );
        let reconnect = Reconnect {
            pending: self.pending.clone(),
            ..Default::default()
        };
        self.worker = std::thread::Builder::new()
            .name("bench".into())
            .spawn(move || {
                for w in previous {
                    let _ = w.join();
                }
                worker(
                    port,
                    opener,
                    state,
                    stop,
                    cancel_bb,
                    rx,
                    reconnect,
                    reconnect_timeout,
                    retry_delay,
                )
            })
            .ok();
    }

    /// A pretend board, for developing the page without one. Debug builds only.
    #[cfg(debug_assertions)]
    pub fn connect_mock(&mut self, port: BenchPort, scenario: mock::Scenario) {
        let (born, log) = (Instant::now(), Arc::default());
        self.connect_with_timeouts(
            port,
            Box::new(move |port| {
                let mut fc = mock::MockFc::new(scenario.clone());
                (fc.born, fc.shared) = (born, Arc::clone(&log));
                Ok((port.clone(), Box::new(fc) as Box<dyn Transport>))
            }),
            RECONNECT_TIMEOUT,
            RETRY,
        );
    }

    pub fn disconnect(&mut self) {
        self.cancel_bb.store(true, Ordering::Relaxed);
        self.stop.store(true, Ordering::Relaxed);
        self.cmd_tx = None;
        // Never join here: the worker may be inside a serial timeout or a
        // reconnect wait, and callers run on the UI thread.
        self.stopping.retain(|w| !w.is_finished());
        if let Some(w) = self.worker.take() {
            self.stopping.push(w);
        }
        // A stopping worker cannot write into this new state. Saved files
        // stay on disk, but the closed session no longer offers a report.
        self.state = Arc::default();
    }

    /// ¿Hay un trabajador en marcha (conectando, en vivo o esperando)?
    pub fn active(&self) -> bool {
        self.worker.as_ref().is_some_and(|w| !w.is_finished())
    }

    pub fn snapshot(&self) -> BenchState {
        lock(&self.state).clone()
    }

    pub fn start_axis_test(&self) {
        self.order(BenchCmd::StartAxisTest);
    }

    /// A UI confirmation is valid for one stable measurement on one session.
    pub fn answer_calibration(&self, ticket: u64, confirmed: bool) {
        if let Some(tx) = &self.cmd_tx {
            let _ = tx.send(if confirmed {
                BenchCmd::ConfirmLevel {
                    ticket,
                    requested: level_time(),
                }
            } else {
                BenchCmd::CancelLevel(ticket)
            });
        }
    }

    pub fn reset_axis_test(&self) {
        self.order(BenchCmd::ResetAxisTest);
    }

    pub fn skip_axis_step(&self) {
        let phase = lock(&self.state).reading.axis_test.phase;
        self.order(BenchCmd::SkipAxisStep(phase));
    }

    /// Starts the guided failsafe check. It only watches: nothing is sent.
    pub fn start_failsafe_test(&self) {
        self.order(BenchCmd::StartFailsafeTest);
    }

    pub fn reset_failsafe_test(&self) {
        self.order(BenchCmd::ResetFailsafeTest);
    }

    /// Forgets how far the channels have gone, to measure them again.
    pub fn reset_radio(&self) {
        self.order(BenchCmd::ResetRadio);
    }

    fn order(&self, cmd: BenchCmd) {
        if let Some(tx) = &self.cmd_tx {
            let _ = tx.send(cmd);
        }
    }

    /// Capture the dialog's target before checking the visible preconditions.
    pub fn blackbox_session(&self) -> Option<BlackboxSession> {
        let state = lock(&self.state);
        let session = BlackboxSession {
            stop: self.stop.clone(),
            reconnects: state.reconnects,
            uid_hash: state.reading.uid_hash.clone(),
        };
        session.matches(&state).then_some(session)
    }

    pub fn start_blackbox_download(&self, session: BlackboxSession, output_path: PathBuf) -> bool {
        let Some(tx) = &self.cmd_tx else {
            return false;
        };
        if !Arc::ptr_eq(&self.stop, &session.stop) || !session.matches(&lock(&self.state)) {
            return false;
        }
        self.cancel_bb.store(false, Ordering::Relaxed);
        tx.send(BenchCmd::DownloadBlackbox {
            session,
            output_path,
        })
        .is_ok()
    }

    pub fn cancel_blackbox_download(&self) {
        self.cancel_bb.store(true, Ordering::Relaxed);
    }

    pub fn set_firmware_check(&self, fw: FirmwareCheckState) {
        if let Some(tx) = &self.cmd_tx {
            let _ = tx.send(BenchCmd::SetFirmwareCheck(fw.clone()));
        }
        let mut s = lock(&self.state);
        if s.reading.firmware_check != fw {
            s.reading.firmware_check = fw;
            if !s.checks.is_empty() {
                s.checks = checks::run(&s.reading, &METEOR75_PRO);
            }
        }
    }
}

impl Drop for Bench {
    fn drop(&mut self) {
        self.disconnect();
    }
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Una lectura opcional: si el FC no la soporta o no contesta, `None`.
fn opt(link: &mut FcLink, code: u16) -> Result<Option<Vec<u8>>, LinkError> {
    match link.request(code, REPLY_TIMEOUT) {
        Ok(d) => Ok(Some(d)),
        Err(LinkError::Timeout(_) | LinkError::Unsupported(_) | LinkError::Refused(_)) => Ok(None),
        Err(e) => Err(e),
    }
}

/// What the bench would publish after a moment with a pretend board.
#[cfg(any(test, debug_assertions))]
pub fn mock_state(scenario: mock::Scenario) -> BenchState {
    let mut link = FcLink::new(Box::new(mock::MockFc::new(scenario)));
    let mut reading = Reading::default();
    let mut live = || -> Result<(), LinkError> {
        read_static(&mut link, &mut reading)?;
        (0..101).try_for_each(|tick| read_live(&mut link, &mut reading, tick, 0.04))
    };
    live().expect("the pretend board answers");
    BenchState {
        phase: Phase::Live,
        checks: checks::run(&reading, &METEOR75_PRO),
        sent: link.sent,
        refused: link.refused,
        reading,
        ..Default::default()
    }
}

/// Saludo y datos que no cambian mientras está enchufado.
pub(crate) fn read_static(link: &mut FcLink, r: &mut Reading) -> Result<(), LinkError> {
    // The allowlist and the parsers describe the documented Betaflight APIs.
    // A USB vendor ID or a reply in MSP framing alone cannot identify one.
    let api = link.handshake()?;
    if !matches!(api, (1, 46..=49)) {
        return Err(LinkError::Unsupported(cmd::API_VERSION));
    }
    let variant = link.request(cmd::FC_VARIANT, REPLY_TIMEOUT)?;
    if variant.as_slice() != b"BTFL" {
        return Err(LinkError::Unsupported(cmd::FC_VARIANT));
    }
    r.api = Some(api);
    r.v2 = Some(link.v2);
    r.variant = proto::fc_variant(&variant);
    let get = |link: &mut FcLink, code| opt(link, code);
    r.version = get(link, cmd::FC_VERSION)?.and_then(|d| proto::fc_version(&d));
    r.board = get(link, cmd::BOARD_INFO)?.and_then(|d| proto::board_info(&d));
    // MSP_UID is three u32s. An erased or malformed ID cannot identify a board.
    r.uid_hash = get(link, cmd::UID)?
        .filter(|d| d.len() == 12)
        .and_then(|d| proto::uid(&d))
        .filter(|uid| *uid != [0; 12] && *uid != [0xff; 12])
        .map(|u| link::short_hash(&u));
    r.features = get(link, cmd::FEATURE_CONFIG)?.and_then(|d| proto::feature_config(&d));
    r.rx = get(link, cmd::RX_CONFIG)?.and_then(|d| proto::rx_config(&d));
    r.failsafe = get(link, cmd::FAILSAFE_CONFIG)?.and_then(|d| proto::failsafe_config(&d));
    r.modes = get(link, cmd::MODE_RANGES)?.map(|d| proto::mode_ranges(&d));
    r.box_ids = get(link, cmd::BOXIDS)?.map(|d| proto::box_ids(&d));
    // Preferimos MSP2_COMMON_SERIAL_CONFIG (máscara 32 bits) con fallback a CF_SERIAL_CONFIG.
    let serial_v2 = if link.v2 {
        get(link, cmd::MSP2_COMMON_SERIAL_CONFIG)?
            .map(|d| proto::msp2_serial_config(&d))
            .filter(|v| !v.is_empty())
    } else {
        None
    };
    r.serial = match serial_v2 {
        Some(v) => Some(v),
        None => get(link, cmd::CF_SERIAL_CONFIG)?.map(|d| proto::cf_serial_config(&d)),
    };
    r.battery_config = get(link, cmd::BATTERY_CONFIG)?.and_then(|d| proto::battery_config(&d));
    r.arming = get(link, cmd::ARMING_CONFIG)?.and_then(|d| proto::arming_config(&d));
    Ok(())
}

/// Lecturas en vivo. Actitud e IMU en cada vuelta; RC cada 2; estado cada 3;
/// batería y ESC cada 10 (antes si se retrasa el sondeo); flash cada 100.
pub(crate) fn read_live(
    link: &mut FcLink,
    r: &mut Reading,
    tick: u64,
    dt_s: f32,
) -> Result<(), LinkError> {
    // Both samples are requested on every poll. A USB bridge may stay open
    // after the FC stops responding. Never republish an old pose as live.
    let attitude = opt(link, cmd::ATTITUDE)?.and_then(|d| proto::attitude(&d));
    let imu = opt(link, cmd::RAW_IMU)?.and_then(|d| proto::raw_imu(&d));
    if attitude.is_none() && imu.is_none() {
        return Err(LinkError::Timeout(cmd::ATTITUDE));
    }
    r.attitude = attitude;
    r.imu_age_s += dt_s;
    if let Some(i) = imu {
        r.push_imu(i);
    } else {
        // One lost reply does not empty the window: `drop_stale` does it.
        r.imu = None;
    }
    r.status_age_s += dt_s;
    // A movement should count only with a disarmed status from this poll,
    // including the last movement of a six-step check.
    if tick.is_multiple_of(3) || r.axis_test.is_running() {
        let status = opt(link, cmd::STATUS_EX)?.and_then(|d| proto::status(&d));
        r.push_status(status);
    }
    r.age_flags(dt_s);
    r.rc_age_s += dt_s;
    if tick.is_multiple_of(2) {
        match opt(link, cmd::RC)?.map(|d| proto::rc(&d)) {
            Some(ch) if !ch.is_empty() => r.push_rc(ch, dt_s * 2.0),
            _ => r.radio.missed += 1,
        }
    }
    r.drop_stale();
    r.power_age_s += dt_s;
    // Ten nominal polls take 400 ms. On a slow USB link a tick counter
    // alone lets a valid power sample expire before the next request.
    // If a board stops answering, stay on the normal retry schedule.
    if tick.is_multiple_of(10) || (r.battery.is_some() && r.power_age_s >= 0.4) {
        r.analog = opt(link, cmd::ANALOG)?.and_then(|d| proto::analog(&d));
        if let Some(v) = opt(link, cmd::BATTERY_STATE)?.and_then(|d| proto::battery_state(&d)) {
            r.push_battery(v);
        } else {
            r.battery = None;
            r.axis_test.interrupt();
        }
        r.motors = opt(link, cmd::MOTOR_TELEMETRY)?.and_then(|d| proto::motor_telemetry(&d));
    }
    if r.axis_test.is_running() {
        if r.axes_block().is_some() {
            r.axis_test.interrupt();
        } else if let Some(a) = attitude {
            r.axis_test.update(a, dt_s);
        } else {
            r.axis_test.miss(dt_s);
        }
    }
    if tick.is_multiple_of(100) {
        r.flash = opt(link, cmd::DATAFLASH_SUMMARY)?
            .and_then(|d| proto::dataflash_summary(&d))
            .filter(|f| f.used_bytes <= f.total_bytes);
    }
    Ok(())
}

/// Successive workers join before opening the port. Only the failure map
/// crosses that boundary. An interrupted attempt belongs to one USB retry
/// window and stays private until a new handshake identifies the same board.
#[derive(Default)]
struct Reconnect {
    pending: Arc<Mutex<HashMap<String, FailsafeWhy>>>,
    uid_hash: Option<String>,
    interrupted: Option<FailsafeTest>,
}

impl Reconnect {
    fn unplug(&mut self, uid_hash: Option<String>, test: FailsafeTest) {
        self.uid_hash = uid_hash;
        self.interrupted = test.is_running().then(|| {
            let mut interrupted = FailsafeTest::default();
            interrupted.step = test.step;
            interrupted.linked = test.linked;
            interrupted.lost = test.lost;
            interrupted.interrupt(FailsafeWhy::Unplugged);
            interrupted
        });
    }

    fn restore(&self, r: &mut Reading) -> bool {
        let Some(uid) = &r.uid_hash else {
            return false;
        };
        let same = self.uid_hash.as_ref() == Some(uid);
        if same {
            r.failsafe_test = self.interrupted.clone().unwrap_or_default();
        }
        r.failsafe_test.failed = lock(&self.pending).get(uid).copied();
        same
    }

    fn record(&self, r: &Reading, complete_poll: bool) {
        let Some(uid) = &r.uid_hash else { return };
        match r.failsafe_test.result {
            Some(FailsafeResult::Failed(why)) => {
                lock(&self.pending).insert(uid.clone(), why);
            }
            Some(FailsafeResult::Passed) if complete_poll => {
                lock(&self.pending).remove(uid);
            }
            _ => {}
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn worker(
    mut port: BenchPort,
    mut opener: Opener,
    state: Arc<Mutex<BenchState>>,
    stop: Arc<AtomicBool>,
    cancel_bb: Arc<AtomicBool>,
    cmd_rx: mpsc::Receiver<BenchCmd>,
    mut reconnect: Reconnect,
    reconnect_timeout: Duration,
    retry_delay: Duration,
) {
    let mut ever_live = false;
    let mut waiting_since: Option<Instant> = None;
    while !stop.load(Ordering::Relaxed) {
        let outcome = opener(&port)
            .map_err(SessionEnd::Open)
            .and_then(|(found, io)| {
                port = found.clone();
                lock(&state).port = Some(found);
                session(
                    FcLink::new(io),
                    &port,
                    &state,
                    &stop,
                    &cancel_bb,
                    &cmd_rx,
                    &mut ever_live,
                    &reconnect,
                )
            });
        let ended = format!("{outcome:?}");
        let (phase, port_busy, waiting_elapsed_s) = match outcome {
            Ok(()) => break, // parado por el usuario
            // Puerto ocupado por otro programa (p. ej. Betaflight Configurator):
            // mensaje específico sin quedarse esperando a ciegas.
            Err(SessionEnd::Open(ref e)) if e.is_busy() => (Phase::Failed(e.message()), true, 0.0),
            Err(SessionEnd::Incompatible) => (
                Phase::Failed("El banco necesita Betaflight con API MSP 1.46 a 1.49.".into()),
                false,
                0.0,
            ),
            // Antes de la primera conexión buena, un fallo es definitivo.
            Err(SessionEnd::Open(e)) if !ever_live => (Phase::Failed(e.message()), false, 0.0),
            Err(SessionEnd::NoMsp) if !ever_live => {
                (Phase::Failed("La placa no contesta".into()), false, 0.0)
            }
            // Tras haber estado en vivo: esperar hasta ~8 s a que reenumere por serie o VID:PID.
            Err(_) => {
                // A port opening is not a successful handshake. Only a new
                // live session gets a new reconnect window.
                if lock(&state).phase == Phase::Live {
                    waiting_since = None;
                }
                let since = *waiting_since.get_or_insert_with(Instant::now);
                let elapsed = since.elapsed();
                if elapsed >= reconnect_timeout {
                    (
                        Phase::Failed(
                            "La placa no ha vuelto · Desenchúfala y vuelve a enchufarla.".into(),
                        ),
                        false,
                        elapsed.as_secs_f32(),
                    )
                } else {
                    (Phase::Waiting, false, elapsed.as_secs_f32())
                }
            }
        };
        let done = matches!(phase, Phase::Failed(_));
        {
            let mut s = lock(&state);
            if phase == Phase::Waiting && s.phase == Phase::Live {
                s.reconnects += 1;
            }
            // A cable pulled during a copy leaves a warning, never a file.
            if !matches!(s.blackbox, BlackboxState::Failed(_)) {
                s.blackbox = BlackboxState::Idle;
            }
            s.checks.clear();
            s.level.invalidate();
            let last = std::mem::take(&mut s.reading);
            if s.phase == Phase::Live {
                reconnect.unplug(last.uid_hash, last.failsafe_test);
            }
            s.reading.firmware_check = last.firmware_check;
            s.phase = phase;
            s.port_busy = port_busy;
            s.waiting_elapsed_s = waiting_elapsed_s;
        }
        if done {
            crate::logbuf::warn("bench", &format!("session_failed end={ended}"));
            break;
        }
        sleep_unless(&stop, retry_delay);
    }
}

#[derive(Debug)]
enum SessionEnd {
    Open(OpenError),
    Incompatible,
    NoMsp,
    Gone,
}

#[allow(clippy::too_many_arguments)]
fn session(
    mut link: FcLink,
    port: &BenchPort,
    state: &Mutex<BenchState>,
    stop: &AtomicBool,
    cancel_bb: &AtomicBool,
    cmd_rx: &mpsc::Receiver<BenchCmd>,
    ever_live: &mut bool,
    reconnect: &Reconnect,
) -> Result<(), SessionEnd> {
    // A board that was here before and is slow to come back is not another firmware.
    let first = !*ever_live;
    let gone = move |e: LinkError| match e {
        LinkError::Gone(_) => SessionEnd::Gone,
        LinkError::Unsupported(cmd::API_VERSION | cmd::FC_VARIANT) => SessionEnd::Incompatible,
        LinkError::Timeout(cmd::FC_VARIANT) if first => SessionEnd::Incompatible,
        _ => SessionEnd::NoMsp,
    };
    let mut r = Reading {
        usb_serial_hash: port.serial_hash.clone(),
        firmware_check: lock(state).reading.firmware_check.clone(),
        ..Default::default()
    };
    read_static(&mut link, &mut r).map_err(gone)?;
    let mut monitor = calibration::Monitor::new(lock(state).level);
    let same_board = reconnect.restore(&mut r);
    let mut last = Instant::now();
    // What was asked while nobody was watching was asked of another moment, and
    // perhaps of another board.
    let mut late = true;
    for tick in 0u64.. {
        if stop.load(Ordering::Relaxed) {
            return Ok(());
        }

        let previous_step = r.axis_test.phase;
        // Procesar órdenes de la UI antes del sondeo en vivo.
        while let Ok(cmd) = cmd_rx.try_recv() {
            if late && cmd.needs_a_live_board() {
                continue;
            }
            match cmd {
                BenchCmd::ConfirmLevel { ticket, requested } => {
                    monitor.confirm(&mut link, &r, ticket, requested, stop);
                    let mut s = lock(state);
                    s.level = monitor.level;
                    s.calibration_sent |= monitor.sent.is_some();
                }
                BenchCmd::CancelLevel(ticket) => {
                    if monitor.level.ticket == Some(ticket) {
                        monitor.reset(LevelState::Checking);
                    }
                }
                _ if monitor.level.state == LevelState::Pending => continue,
                BenchCmd::StartAxisTest => {
                    if let Some(base) = r
                        .attitude
                        .filter(|a| r.axes_block().is_none() && axes::is_flat(a))
                    {
                        monitor.reset(LevelState::Busy);
                        r.axis_test.start(base);
                    }
                }
                BenchCmd::StartFailsafeTest => {
                    if r.guided_block().is_none() {
                        monitor.reset(LevelState::Busy);
                        r.failsafe_test.start();
                    }
                }
                BenchCmd::ResetFailsafeTest => r.failsafe_test.reset(),
                BenchCmd::ResetRadio => r.radio = Default::default(),
                BenchCmd::ResetAxisTest => {
                    r.axis_test.reset();
                }
                BenchCmd::SkipAxisStep(phase) => {
                    if r.attitude.is_some() && r.axis_test.phase == phase {
                        r.axis_test.mark_no_response();
                    }
                }
                BenchCmd::SetFirmwareCheck(fw) => {
                    r.firmware_check = fw;
                }
                BenchCmd::DownloadBlackbox {
                    session,
                    output_path,
                } => {
                    // A queued request can survive a USB reconnect. Drop it
                    // without touching the newly connected board or the file.
                    if !session.matches(&lock(state)) || session.uid_hash != r.uid_hash {
                        continue;
                    }
                    // Only a request for this session can suspend observation.
                    monitor.reset(LevelState::Busy);
                    lock(state).level = monitor.level;
                    r.failsafe_test.interrupt(FailsafeWhy::NoData);
                    // Exclusividad del puerto: el sondeo periódico queda pausado aquí.
                    // The save dialog can outlive the last sample. Only these
                    // new replies can authorise reading the flash, never a
                    // cached disarmed state or a previously ready chip.
                    let copy_lost = |msg| {
                        let e = blackbox::DownloadError::LinkGone(msg);
                        lock(state).blackbox = BlackboxState::Failed(e.message());
                        crate::logbuf::warn("bench", &format!("blackbox_failed err={e:?}"));
                        SessionEnd::Gone
                    };
                    let preflight_error = |e| match e {
                        LinkError::Gone(msg) => copy_lost(msg),
                        e => gone(e),
                    };
                    let status = opt(&mut link, cmd::STATUS_EX)
                        .map_err(preflight_error)?
                        .and_then(|d| proto::status(&d));
                    r.flash = if status.as_ref().is_some_and(|s| !s.armed()) {
                        opt(&mut link, cmd::DATAFLASH_SUMMARY)
                            .map_err(preflight_error)?
                            .and_then(|d| proto::dataflash_summary(&d))
                            .filter(|f| f.used_bytes <= f.total_bytes)
                    } else {
                        None
                    };
                    // Nothing else is read until it ends: what was live is not.
                    r.forget_live();
                    {
                        let mut s = lock(state);
                        s.checks = checks::run(&r, &METEOR75_PRO);
                        s.reading = r.clone();
                    }
                    let res = blackbox::download_to_file(
                        &mut link,
                        status.as_ref(),
                        r.flash,
                        &output_path,
                        cancel_bb,
                        |done, total| {
                            let mut s = lock(state);
                            s.blackbox = BlackboxState::Downloading { done, total };
                        },
                    );
                    match res {
                        Ok(dl) => {
                            let mut s = lock(state);
                            s.blackbox = BlackboxState::Done(dl);
                            s.sent = link.sent;
                            s.refused = link.refused;
                        }
                        Err(blackbox::DownloadError::Cancelled) => {
                            lock(state).blackbox = BlackboxState::Cancelled;
                        }
                        Err(blackbox::DownloadError::LinkGone(msg)) => {
                            return Err(copy_lost(msg));
                        }
                        Err(e) => {
                            lock(state).blackbox = BlackboxState::Failed(e.message());
                            crate::logbuf::warn("bench", &format!("blackbox_failed err={e:?}"));
                        }
                    }
                    last = Instant::now();
                    late = true;
                }
            }
        }
        late = false;

        let now = Instant::now();
        let dt = now.duration_since(last).as_secs_f32();
        #[cfg(test)]
        let dt = if tests::sample_time().is_some() {
            PERIOD.as_secs_f32()
        } else {
            dt
        };
        last = now;
        let testing = r.failsafe_test.is_running();
        let poll = read_live(&mut link, &mut r, tick, dt);
        if stop.load(Ordering::Relaxed) {
            return Ok(());
        }
        // STATUS_EX can conclude the test even if a later read fails.
        // Keep a failure, but never clear one on a partial poll.
        if testing && !r.failsafe_test.is_running() {
            reconnect.record(&r, poll.is_ok());
        }
        poll.map_err(gone)?;
        if let AxisTestPhase::Running(step) = previous_step {
            let test = &r.axis_test;
            let index = step.index();
            if test.phase != previous_step && test.outcomes[index] != AxisStepOutcome::Pending {
                crate::logbuf::info(
                    "bench",
                    &format!(
                        "axes step={step:?} result={:?} peak_deg={:.1} deviation={:?} passed={}/6",
                        test.outcomes[index],
                        test.reached_deg[index],
                        test.deviations[index],
                        test.passed_count()
                    ),
                );
            }
        }
        monitor.observe(&r, level_time());
        // Every time, so that a report never puts a reading next to the verdict
        // of an earlier one.
        let checks = checks::run(&r, &METEOR75_PRO);
        {
            let mut s = lock(state);
            s.level = monitor.level;
            if tick == 0 && !same_board {
                s.blackbox = BlackboxState::Idle;
            }
            s.checks = checks;
            s.reading = r.clone();
            s.sent = link.sent;
            s.refused = link.refused;
            *ever_live = true;
            s.port_busy = false;
            s.waiting_elapsed_s = 0.0;
            s.phase = Phase::Live;
        }
        #[cfg(test)]
        if tests::advance_sample() {
            continue;
        }
        std::thread::sleep(PERIOD.saturating_sub(now.elapsed()));
    }
    Ok(())
}

fn sleep_unless(stop: &AtomicBool, total: Duration) {
    let t0 = Instant::now();
    while !stop.load(Ordering::Relaxed) && t0.elapsed() < total {
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Etiqueta neutra del estado, igual en todos los idiomas.
pub fn estado_label(e: Estado) -> &'static str {
    match e {
        Estado::Pass => "PASS",
        Estado::Warn => "WARN",
        Estado::Fail => "FAIL",
        Estado::Na => "N/A",
    }
}

/// Informe JSON. Los identificadores de la unidad van solo como resumen.
pub fn report_json(s: &BenchState, p: &Profile, when: &str) -> serde_json::Value {
    serde_json::json!({
        "informe": "cometa-banco-usb",
        "version_cometa": crate::VERSION,
        "fecha": when,
        "perfil": p.name,
        "solo_lectura": !s.calibration_sent,
        "peticiones": { "enviadas": s.sent, "rechazadas": s.refused },
        "estado_global": estado_label(checks::overall(&s.checks)),
        "comprobaciones": s.checks,
        "lecturas": s.reading,
        "blackbox": s.blackbox,
    })
}

/// Informe Markdown en el idioma de la UI (`tr` traduce cada texto fijo).
pub fn report_markdown(
    s: &BenchState,
    p: &Profile,
    when: &str,
    tr: &dyn Fn(&str) -> String,
) -> String {
    let r = &s.reading;
    let dash = || "—".to_string();
    let mut md = format!(
        "# {} · {}\n\n{when}\n\n> {}\n\n",
        tr("Informe del banco USB"),
        p.name,
        tr(NOTICE)
    );
    md.push_str(&format!("## {}\n\n", tr("Controladora")));
    let board = r.board.clone().unwrap_or_default();
    for (k, v) in [
        (
            "Firmware",
            format!(
                "{} {}",
                r.variant.clone().unwrap_or_else(dash),
                r.version.map_or_else(dash, proto::version_text)
            ),
        ),
        (
            "API MSP",
            r.api.map_or_else(dash, |a| format!("{}.{}", a.0, a.1)),
        ),
        (
            "Placa",
            format!(
                "{} · {} · {}",
                board.board_name, board.board_id, board.manufacturer
            ),
        ),
        (
            "UID",
            r.uid_hash.as_ref().map_or_else(dash, |h| format!("#{h}")),
        ),
        (
            "Serie USB",
            r.usb_serial_hash
                .as_ref()
                .map_or_else(dash, |h| format!("#{h}")),
        ),
    ] {
        md.push_str(&format!("- {}: {v}\n", tr(k)));
    }
    md.push_str(&format!(
        "\n{}: **{}**\n\n## {}\n\n| ID | {} | | {} | {} |\n|---|---|---|---|---|\n",
        tr("Estado global"),
        estado_label(checks::overall(&s.checks)),
        tr("Comprobaciones"),
        tr("Comprobación"),
        tr("Valor"),
        tr("Explicación"),
    ));
    for c in &s.checks {
        let mut text = tr(c.explicacion);
        if !c.accion.is_empty() {
            text = format!("{text} {}", tr(c.accion));
        }
        md.push_str(&format!(
            "| {} | {} | {} | {} | {} |\n",
            c.id,
            tr(c.titulo),
            estado_label(c.estado),
            tr(&c.valor),
            text
        ));
    }
    md.push_str(&format!("\n## {}\n\n", tr("Banderas de armado")));
    let flags = r.flags();
    if flags.is_empty() {
        md.push_str("- —\n");
    }
    for f in flags {
        let (e, text) = checks::flag_verdict(&f, r);
        md.push_str(&format!("- {f} ({}): {}\n", estado_label(e), tr(text)));
    }
    if let BlackboxState::Done(dl) = &s.blackbox {
        md.push_str(&format!("\n## {}\n\n", tr("Caja negra descargada")));
        md.push_str(&format!(
            "- SHA-256: `{}` ({} B · {} {})\n",
            dl.sha256,
            dl.bytes,
            dl.logs.len(),
            tr("registros")
        ));
        for log in &dl.logs {
            let dt = log.log_start_datetime.as_deref().unwrap_or("Sin RTC");
            let vbat = log
                .vbatref_cv
                .map_or_else(dash, |cv| format!("{:.2} V", cv as f32 / 100.0));
            md.push_str(&format!(
                "- #{}: offset {} · {} B · {} · vbatref {}\n",
                log.index, log.offset, log.size_bytes, dt, vbat
            ));
        }
    }
    md.push_str(&format!(
        "\n{}: {} · {}: {}\n",
        tr("Peticiones MSP"),
        s.sent,
        tr("rechazadas por la lista blanca"),
        s.refused
    ));
    md
}

#[cfg(test)]
mod consistency;

#[cfg(test)]
mod tests {
    use super::*;
    use mock::{MockFc, MockLog, Scenario};

    fn port() -> BenchPort {
        BenchPort {
            name: "/dev/mock".into(),
            vid: 0x0483,
            pid: 0x5740,
            product: None,
            serial_hash: Some(link::short_hash(b"serial")),
        }
    }

    fn wait(bench: &Bench, what: impl Fn(&BenchState) -> bool) -> BenchState {
        wait_for(bench, Duration::from_secs(5), what)
    }

    fn wait_for(bench: &Bench, budget: Duration, what: impl Fn(&BenchState) -> bool) -> BenchState {
        let t0 = Instant::now();
        loop {
            let s = bench.snapshot();
            if what(&s) || t0.elapsed() > budget {
                return s;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    // Only the two threads in the consent test share this clock. The worker
    // advances it once per complete mock poll, independent of host scheduling.
    // Timeouts on the test and on MSP exchanges still use the real clock.
    thread_local! {
        static SAMPLE_CLOCK: std::cell::RefCell<Option<Arc<Mutex<Instant>>>> = const {
            std::cell::RefCell::new(None)
        };
    }

    pub(super) fn sample_time() -> Option<Instant> {
        SAMPLE_CLOCK.with_borrow(|slot| slot.as_ref().map(|clock| *lock(clock)))
    }

    pub(super) fn advance_sample() -> bool {
        SAMPLE_CLOCK.with_borrow(|slot| {
            let Some(clock) = slot else { return false };
            *lock(clock) += PERIOD;
            // Keep the worker asynchronous so the UI can respond to each state.
            std::thread::sleep(Duration::from_millis(10));
            true
        })
    }

    #[test]
    fn a_real_worker_only_calibrates_the_explicitly_confirmed_measurement() {
        let log: Arc<Mutex<MockLog>> = Arc::default();
        let shared = log.clone();
        let clock = Arc::new(Mutex::new(Instant::now()));
        SAMPLE_CLOCK.set(Some(clock.clone()));
        let opener: Opener = Box::new(move |p| {
            SAMPLE_CLOCK.set(Some(clock.clone()));
            let mut fc = MockFc::new(Scenario {
                attitude: [20, 0, 0],
                acc: [0, 72, 2047],
                ..Scenario::usb_only()
            });
            fc.shared = shared.clone();
            Ok((p.clone(), Box::new(fc)))
        });
        let mut bench = Bench::default();
        bench.connect_with(port(), opener);
        // Bound the wall time separately from the sample clock.
        let budget = Duration::from_secs(12);
        let first = wait_for(&bench, budget, |s| s.level.ticket.is_some())
            .level
            .ticket
            .unwrap();
        assert!(lock(&log).received.iter().copied().all(link::is_allowed));
        bench.answer_calibration(first, false);
        bench.answer_calibration(first, true);
        let next = wait_for(&bench, budget, |s| {
            s.level.ticket.is_some_and(|t| t != first)
        })
        .level
        .ticket
        .unwrap();
        assert!(lock(&log).received.iter().copied().all(link::is_allowed));
        bench.answer_calibration(next, true);
        bench.answer_calibration(next, true);
        let state = wait(&bench, |s| s.level.state == LevelState::Pending);
        assert_eq!(state.level.state, LevelState::Pending);
        assert!(state.level.ticket.is_none());
        let read_only = |s: &BenchState| {
            let report = report_json(s, &METEOR75_PRO, "now");
            report["solo_lectura"].as_bool().unwrap()
        };
        assert!(!read_only(&state) && read_only(&BenchState::default()));
        bench.start_axis_test();
        let end = wait_for(&bench, budget, |s| s.level.state == LevelState::Review);
        assert_eq!(end.level.state, LevelState::Review);
        assert!(!end.reading.axis_test.is_running());
        // Unplugged and back: it is still a board that was written to.
        lock(&log).unplugged = true;
        wait(&bench, |s| s.phase == Phase::Waiting);
        lock(&log).unplugged = false;
        assert!(!read_only(&wait(&bench, |s| s.phase == Phase::Live)));
        bench.disconnect();
        SAMPLE_CLOCK.set(None);
        let special: Vec<_> = lock(&log)
            .received
            .iter()
            .copied()
            .filter(|n| !link::is_allowed(*n))
            .collect();
        assert_eq!(special, [240, 205]);
    }

    /// Un FC que se desenchufa a mitad y vuelve (incluso con otro nombre COM):
    /// el banco espera y reconecta, y en todo ese rato solo envía lecturas de la lista blanca.
    #[test]
    fn worker_survives_unplug_and_replug_and_only_reads() {
        let logs: Arc<Mutex<Vec<Arc<Mutex<MockLog>>>>> = Arc::default();
        let plugged = Arc::new(AtomicBool::new(true));
        let (l, p) = (logs.clone(), plugged.clone());
        let opener: Opener = Box::new(move |cur| {
            if !p.load(Ordering::Relaxed) {
                return Err(OpenError::NotFound(cur.name.clone()));
            }
            let n = lock(&l).len();
            let mut found = cur.clone();
            if n > 0 {
                // Simula renumeración COM en Windows tras volver el USB.
                found.name = "/dev/mock-renumbered".into();
            }
            let fc = MockFc::new(Scenario::usb_only());
            lock(&l).push(fc.log());
            Ok((found, Box::new(fc)))
        });
        let mut bench = Bench::default();
        bench.connect_with(port(), opener);
        let s = wait(&bench, |s| s.phase == Phase::Live && s.checks.len() == 22);
        assert_eq!(s.phase, Phase::Live);
        assert_eq!(s.reading.usb_serial_hash, port().serial_hash);
        // Desenchufar: el mock rompe el puerto y el opener deja de encontrarlo.
        plugged.store(false, Ordering::Relaxed);
        lock(&lock(&logs)[0]).unplugged = true;
        let s = wait(&bench, |s| s.phase == Phase::Waiting);
        assert_eq!(s.phase, Phase::Waiting);
        assert_eq!(s.reconnects, 1);
        assert!(s.checks.is_empty() && s.reading.status.is_none());
        plugged.store(true, Ordering::Relaxed);
        let s = wait(&bench, |s| s.phase == Phase::Live && lock(&logs).len() == 2);
        assert_eq!(s.phase, Phase::Live);
        assert_eq!(
            s.port.as_ref().map(|p| p.name.as_str()),
            Some("/dev/mock-renumbered")
        );
        assert!(bench.active());
        bench.disconnect();
        assert!(!bench.active());
        assert_eq!(bench.snapshot().phase, Phase::Idle);
        for log in lock(&logs).iter() {
            let received = lock(log).received.clone();
            assert!(!received.is_empty());
            assert!(
                received.iter().all(|c| link::is_allowed(*c)),
                "{received:?}"
            );
        }
    }

    #[test]
    fn disconnect_does_not_block_on_a_busy_worker() {
        let entered = Arc::new(AtomicBool::new(false));
        let e = entered.clone();
        let opener: Opener = Box::new(move |cur| {
            e.store(true, Ordering::Relaxed);
            std::thread::sleep(Duration::from_millis(800));
            Err(OpenError::NotFound(cur.name.clone()))
        });
        let mut bench = Bench::default();
        bench.connect_with(port(), opener);
        while !entered.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(5));
        }
        let t0 = Instant::now();
        bench.disconnect();
        assert!(
            t0.elapsed() < Duration::from_millis(300),
            "{:?}",
            t0.elapsed()
        );
        assert!(!bench.active());
        assert_eq!(bench.snapshot().phase, Phase::Idle);
        // The stopping worker cannot overwrite the idle state when it wakes.
        std::thread::sleep(Duration::from_millis(1000));
        assert_eq!(bench.snapshot().phase, Phase::Idle);
    }

    #[test]
    fn worker_fails_cleanly_when_reenumeration_times_out() {
        let logs: Arc<Mutex<Vec<Arc<Mutex<MockLog>>>>> = Arc::default();
        let plugged = Arc::new(AtomicBool::new(true));
        let (l, p) = (logs.clone(), plugged.clone());
        let opener: Opener = Box::new(move |cur| {
            if !p.load(Ordering::Relaxed) {
                return Err(OpenError::NotFound(cur.name.clone()));
            }
            let fc = MockFc::new(Scenario::usb_only());
            lock(&l).push(fc.log());
            Ok((cur.clone(), Box::new(fc)))
        });
        let mut bench = Bench::default();
        bench.connect_with_timeouts(
            port(),
            opener,
            Duration::from_millis(120),
            Duration::from_millis(25),
        );
        let s = wait(&bench, |s| s.phase == Phase::Live);
        assert_eq!(s.phase, Phase::Live);
        plugged.store(false, Ordering::Relaxed);
        lock(&lock(&logs)[0]).unplugged = true;
        let s = wait(&bench, |s| matches!(s.phase, Phase::Failed(_)));
        match &s.phase {
            Phase::Failed(msg) => assert!(msg.contains("no ha vuelto"), "{msg}"),
            other => panic!("esperaba Failed tras timeout, obtuve {other:?}"),
        }
    }

    #[test]
    fn silent_bridge_cannot_keep_publishing_the_last_pose() {
        let fc = MockFc::new(Scenario::usb_only());
        let log = fc.log();
        let mut link = FcLink::new(Box::new(fc));
        let mut reading = Reading::default();
        read_live(&mut link, &mut reading, 0, 0.).unwrap();
        assert!(reading.attitude.is_some());
        lock(&log).silent = true;
        assert!(matches!(
            read_live(&mut link, &mut reading, 1, 0.05),
            Err(LinkError::Timeout(_))
        ));
    }

    #[test]
    fn a_reopened_port_without_msp_does_not_extend_the_reconnect_window() {
        let live = MockFc::new(Scenario::usb_only());
        let log = live.log();
        let mut first = Some(live);
        let mut bench = Bench::default();
        bench.connect_with_timeouts(
            port(),
            Box::new(move |cur| {
                let fc = first.take().unwrap_or_else(|| {
                    let fc = MockFc::new(Scenario::usb_only());
                    lock(&fc.log()).unplugged = true;
                    fc
                });
                Ok((cur.clone(), Box::new(fc)))
            }),
            Duration::from_millis(140),
            Duration::from_millis(25),
        );
        wait(&bench, |s| s.phase == Phase::Live);
        lock(&log).unplugged = true;
        let ended = wait(&bench, |s| matches!(s.phase, Phase::Failed(_)));
        assert!(matches!(ended.phase, Phase::Failed(_)));
        assert_eq!(ended.reconnects, 1);
        assert!(ended.checks.is_empty());
    }

    #[test]
    fn a_busy_port_reports_specific_message() {
        let mut bench = Bench::default();
        bench.connect_with(port(), Box::new(|_| Err(OpenError::Busy("COM4".into()))));
        let s = wait(&bench, |s| matches!(s.phase, Phase::Failed(_)));
        assert!(s.port_busy);
        match s.phase {
            Phase::Failed(msg) => {
                assert!(msg.contains("Puerto ocupado (COM4)"), "{msg}");
                assert!(msg.contains("Betaflight Configurator"), "{msg}");
            }
            other => panic!("esperaba Failed, obtuve {other:?}"),
        }
    }

    #[test]
    fn a_silent_port_is_not_msp() {
        let mut bench = Bench::default();
        bench.connect_with(
            port(),
            Box::new(|cur| {
                let mut fc = MockFc::new(Scenario::usb_only());
                fc.v1_only = true;
                // Ni v2 ni v1: un puerto que no habla MSP (CLI abierto, otra cosa).
                Ok((cur.clone(), Box::new(Silent(fc))))
            }),
        );
        let s = wait(&bench, |s| matches!(s.phase, Phase::Failed(_)));
        assert_eq!(s.phase, Phase::Failed("La placa no contesta".into()));
    }

    // Replace a specific reply from an otherwise healthy MSP v2 mock. Keeping
    // the first reply allows the worker to cache good data before a failure.
    struct FaultyReply {
        fc: MockFc,
        code: u16,
        keep_first: bool,
        payload: Option<Vec<u8>>,
    }

    impl FaultyReply {
        fn connect(self) -> (Bench, Arc<Mutex<MockLog>>) {
            let log = self.fc.log();
            let mut io = Some(self);
            let mut bench = Bench::default();
            bench.connect_with(
                port(),
                Box::new(move |p| Ok((p.clone(), Box::new(io.take().unwrap())))),
            );
            (bench, log)
        }
    }

    impl std::io::Write for FaultyReply {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.fc.write(buf)
        }

        fn flush(&mut self) -> std::io::Result<()> {
            self.fc.flush()
        }
    }

    impl std::io::Read for FaultyReply {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            use crate::drivers::betaflight::msp::{MspPacket, MspPacketData, MspPacketDirection};
            let n = self.fc.read(buf)?;
            if lock(&self.fc.shared).received.last() != Some(&self.code)
                || std::mem::take(&mut self.keep_first)
            {
                return Ok(n);
            }
            let Some(payload) = self.payload.as_deref() else {
                return Err(std::io::ErrorKind::TimedOut.into());
            };
            let reply = MspPacket {
                cmd: self.code,
                direction: MspPacketDirection::FromFlightController,
                data: MspPacketData::from(payload),
            };
            let n = reply.packet_size_bytes_v2();
            reply.serialize_v2(&mut buf[..n]).unwrap();
            Ok(n)
        }
    }

    #[test]
    fn read_static_accepts_documented_apis_and_both_frame_formats() {
        for (minor, v1_only) in [
            (46, false),
            (47, false),
            (48, false),
            (49, false),
            (46, true),
        ] {
            let mut fc = MockFc::new(Scenario::usb_only());
            fc.scenario.api = (1, minor);
            fc.v1_only = v1_only;
            let mut r = Reading::default();
            read_static(&mut FcLink::new(Box::new(fc)), &mut r).unwrap();
            assert_eq!(r.api, Some((1, minor)));
            assert_eq!(r.v2, Some(!v1_only));
            assert_eq!(r.variant.as_deref(), Some("BTFL"));
            assert!(r.board.is_some());
        }
    }

    #[test]
    fn read_static_stops_at_an_unrecognised_api_or_variant() {
        let short = FaultyReply {
            fc: MockFc::new(Scenario::usb_only()),
            code: cmd::API_VERSION,
            keep_first: false,
            payload: Some(vec![0, 1]),
        };
        let log = short.fc.log();
        assert!(read_static(&mut FcLink::new(Box::new(short)), &mut Reading::default()).is_err());
        assert_eq!(lock(&log).received, [cmd::API_VERSION]);
        for api in [(2, 46), (1, 45), (1, 50)] {
            let mut fc = MockFc::new(Scenario::usb_only());
            fc.scenario.api = api;
            let log = fc.log();
            assert_eq!(
                read_static(&mut FcLink::new(Box::new(fc)), &mut Reading::default()),
                Err(LinkError::Unsupported(cmd::API_VERSION))
            );
            assert_eq!(lock(&log).received, [cmd::API_VERSION]);
        }
        for payload in [
            None,
            Some(b"BT".to_vec()),
            Some(b"INAV".to_vec()),
            Some(b"BTFLx".to_vec()),
        ] {
            let (bench, log) = FaultyReply {
                fc: MockFc::new(Scenario::usb_only()),
                code: cmd::FC_VARIANT,
                keep_first: false,
                payload,
            }
            .connect();
            let s = wait(&bench, |s| {
                matches!(s.phase, Phase::Failed(_) | Phase::Live)
            });
            assert!(matches!(s.phase, Phase::Failed(ref msg) if msg.contains("Betaflight")));
            assert!(s.checks.is_empty() && s.reading.variant.is_none());
            assert_eq!(lock(&log).received, [cmd::API_VERSION, cmd::FC_VARIANT]);
        }
    }

    #[test]
    fn worker_rejects_blackbox_when_fresh_confirmation_fails() {
        use blackbox::DownloadError::{Armed, NotReady, UnknownArmState};
        let mut armed = vec![0; 24];
        armed[6] = 1;
        armed[16] = 26;
        let mut impossible = vec![3; 13];
        impossible[5..9].copy_from_slice(&8u32.to_le_bytes());
        impossible[9..13].copy_from_slice(&16u32.to_le_bytes());
        for (code, payload, expected) in [
            (cmd::STATUS_EX, None, UnknownArmState),
            (cmd::STATUS_EX, Some(vec![0; 7]), UnknownArmState),
            (cmd::STATUS_EX, Some(vec![0; 24]), UnknownArmState),
            (cmd::STATUS_EX, Some(armed), Armed),
            (cmd::DATAFLASH_SUMMARY, None, NotReady),
            (cmd::DATAFLASH_SUMMARY, Some(vec![3]), NotReady),
            (cmd::DATAFLASH_SUMMARY, Some(impossible), NotReady),
        ] {
            let mut sc = Scenario::usb_only();
            sc.flash_data = vec![42; 16];
            sc.flash_used = 16;
            let (mut bench, log) = FaultyReply {
                fc: MockFc::new(sc),
                code,
                keep_first: true,
                payload,
            }
            .connect();
            let first = wait(&bench, |s| s.phase == Phase::Live);
            assert!(first
                .reading
                .flash
                .is_some_and(|f| f.ready && f.used_bytes == 16));
            let dir = tempfile::tempdir().unwrap();
            let out = dir.path().join("flight.bbl");
            let session = bench.blackbox_session().unwrap();
            assert!(bench.start_blackbox_download(session, out.clone()));
            let s = wait(&bench, |s| {
                matches!(
                    s.blackbox,
                    BlackboxState::Done(_) | BlackboxState::Failed(_)
                )
            });
            bench.disconnect();
            assert_eq!(s.blackbox, BlackboxState::Failed(expected.message()));
            assert!(!out.exists());
            let requests = &lock(&log).received;
            assert!(requests.iter().filter(|&&c| c == code).count() >= 2);
            assert!(!requests.contains(&cmd::DATAFLASH_READ));
        }
    }

    #[test]
    fn blackbox_dialog_expires_even_on_an_explicit_reopen_of_the_same_board() {
        let mut bench = Bench::default();
        let open = |bench: &mut Bench| {
            bench.connect_with(
                port(),
                Box::new(|p| Ok((p.clone(), Box::new(MockFc::new(Scenario::usb_only()))))),
            );
            let s = wait(bench, |s| s.phase == Phase::Live);
            assert_eq!(s.phase, Phase::Live);
            s
        };
        assert!(bench.blackbox_session().is_none());
        let first = open(&mut bench);
        let dialog = bench.blackbox_session().unwrap();
        let mut changed = first.clone();
        changed.reading.uid_hash = None;
        assert!(!dialog.matches(&changed));
        let next = open(&mut bench);
        assert_eq!(first.reading.uid_hash, next.reading.uid_hash);
        assert_eq!(first.reconnects, next.reconnects);
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("old.bbl");
        assert!(!bench.start_blackbox_download(dialog, out.clone()));
        assert!(!out.exists());
    }

    #[test]
    fn blackbox_dialog_queue_and_report_do_not_follow_a_reused_usb_port() {
        // Same VID/PID, same port, no USB serial. The UID may be absent, the
        // original board's or another board's. All three are new sessions.
        for replacement in [None, Some(1u8), Some(2u8)] {
            let logs: Arc<Mutex<Vec<Arc<Mutex<MockLog>>>>> = Arc::default();
            let l = logs.clone();
            let opener: Opener = Box::new(move |p| {
                let first = lock(&l).is_empty();
                let mut sc = Scenario::usb_only();
                sc.uid = [if first { 1 } else { replacement.unwrap_or(2) }; 12];
                sc.flash_data = vec![if first { 1 } else { 2 }; 16];
                sc.flash_used = 16;
                let fc = MockFc::new(sc);
                lock(&l).push(fc.log());
                let io: Box<dyn Transport> = if replacement.is_some() {
                    Box::new(fc)
                } else {
                    Box::new(FaultyReply {
                        fc,
                        code: cmd::UID,
                        keep_first: false,
                        payload: Some(Vec::new()),
                    })
                };
                Ok((p.clone(), io))
            });
            let mut bench = Bench::default();
            let mut p = port();
            p.serial_hash = None;
            bench.connect_with_timeouts(
                p,
                opener,
                Duration::from_secs(3),
                Duration::from_millis(20),
            );
            let first = wait(&bench, |s| s.phase == Phase::Live);
            assert_eq!(first.reading.uid_hash.is_some(), replacement.is_some());
            let dir = tempfile::tempdir().unwrap();
            let saved = dir.path().join("original.bbl");
            let session = bench.blackbox_session().unwrap();
            assert!(bench.start_blackbox_download(session, saved.clone()));
            let first = wait(&bench, |s| matches!(s.blackbox, BlackboxState::Done(_)));
            let BlackboxState::Done(original) = &first.blackbox else {
                panic!("expected the first copy");
            };
            let dialog = bench.blackbox_session().unwrap();
            let queued = bench.blackbox_session().unwrap();
            lock(&lock(&logs)[0]).unplugged = true;
            let next = wait(&bench, |s| s.phase == Phase::Live && s.reconnects == 1);
            assert_eq!(next.phase, Phase::Live);
            assert_eq!(next.reconnects, 1);
            assert_eq!(
                next.reading.uid_hash != first.reading.uid_hash,
                replacement == Some(2)
            );
            assert_eq!(next.blackbox, BlackboxState::Idle);
            let md = report_markdown(&next, &METEOR75_PRO, "now", &str::to_owned);
            let json = report_json(&next, &METEOR75_PRO, "now").to_string();
            assert!(!md.contains(&original.sha256) && !json.contains(&original.sha256));
            assert!(!bench.start_blackbox_download(dialog, saved.clone()));
            // Simulate a stale request in the queue while the new board is
            // being observed. The following local update marks its receipt.
            bench.start_failsafe_test();
            let tx = bench.cmd_tx.as_ref().unwrap();
            tx.send(BenchCmd::DownloadBlackbox {
                session: queued,
                output_path: saved.clone(),
            })
            .unwrap();
            tx.send(BenchCmd::SetFirmwareCheck(FirmwareCheckState::Checking))
                .unwrap();
            let observed = wait(&bench, |s| {
                s.reading.firmware_check == FirmwareCheckState::Checking
            });
            assert_eq!(
                observed.reading.firmware_check,
                FirmwareCheckState::Checking
            );
            assert!(observed.reading.failsafe_test.is_running());
            assert_eq!(observed.blackbox, BlackboxState::Idle);
            assert!(!lock(&lock(&logs)[1])
                .received
                .contains(&cmd::DATAFLASH_READ));
            let new = dir.path().join("new.bbl");
            let session = bench.blackbox_session().unwrap();
            assert!(bench.start_blackbox_download(session, new.clone()));
            let done = wait(&bench, |s| {
                matches!(&s.blackbox, BlackboxState::Done(dl) if dl.path == new)
                    && !s.reading.failsafe_test.is_running()
            });
            assert!(matches!(done.blackbox, BlackboxState::Done(_)));
            assert_eq!(
                done.reading.failsafe_test.result,
                Some(FailsafeResult::Inconclusive(FailsafeWhy::NoData))
            );
            bench.disconnect();
            assert_eq!(std::fs::read(&saved).unwrap(), [1; 16]);
            assert_eq!(std::fs::read(&new).unwrap(), [2; 16]);
            let closed = bench.snapshot();
            assert!(bench.blackbox_session().is_none());
            assert!(closed.checks.is_empty() && closed.reading.uid_hash.is_none());
            assert_eq!(closed.blackbox, BlackboxState::Idle);
            let received = lock(&lock(&logs)[1]).received.clone();
            assert_eq!(
                received
                    .iter()
                    .filter(|&&c| c == cmd::DATAFLASH_READ)
                    .count(),
                1
            );
        }
    }

    /// Leave at the fresh summary or just after the first short flash reply.
    struct UnplugCopy {
        fc: MockFc,
        at_summary: bool,
    }

    impl std::io::Write for UnplugCopy {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.fc.write(buf)
        }

        fn flush(&mut self) -> std::io::Result<()> {
            self.fc.flush()
        }
    }

    impl std::io::Read for UnplugCopy {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            let n = self.fc.read(buf)?;
            let mut log = lock(&self.fc.shared);
            if self.at_summary
                && log.received.last() == Some(&cmd::DATAFLASH_SUMMARY)
                && log.received[..log.received.len() - 1].contains(&cmd::DATAFLASH_SUMMARY)
            {
                log.unplugged = true;
                return Err(std::io::ErrorKind::BrokenPipe.into());
            }
            if log.received.last() == Some(&cmd::DATAFLASH_READ) {
                log.unplugged = true;
            }
            Ok(n)
        }
    }

    #[test]
    fn a_cut_copy_keeps_its_warning_but_never_follows_a_different_board() {
        let warning =
            BlackboxState::Failed(blackbox::DownloadError::LinkGone(String::new()).message());
        for (replacement, at_summary) in [
            (None, true),
            (None, false),
            (Some(1), false),
            (Some(2), false),
        ] {
            let mut sc = Scenario::usb_only();
            sc.uid = [1; 12];
            sc.flash_used = 32;
            sc.flash_data = vec![3; 32];
            sc.flash_max_chunk = 16;
            let fc = MockFc::new(sc.clone());
            let log = fc.log();
            let mut first = Some(fc);
            let (resume, gate) = mpsc::channel();
            let mut bench = Bench::default();
            bench.connect_with_timeouts(
                port(),
                Box::new(move |p| {
                    if let Some(fc) = first.take() {
                        return Ok((p.clone(), Box::new(UnplugCopy { fc, at_summary })));
                    }
                    let Some(id) = replacement else {
                        return Err(OpenError::NotFound(p.name.clone()));
                    };
                    let _ = gate.recv_timeout(Duration::from_secs(3));
                    sc.uid = [id; 12];
                    Ok((p.clone(), Box::new(MockFc::new(sc.clone()))))
                }),
                Duration::from_millis(250),
                Duration::from_millis(20),
            );
            let s = wait(&bench, |s| s.phase == Phase::Live);
            assert_eq!(s.phase, Phase::Live);
            let dir = tempfile::tempdir().unwrap();
            let out = dir.path().join("previous.bbl");
            std::fs::write(&out, b"previous").unwrap();
            let session = bench.blackbox_session().unwrap();
            assert!(bench.start_blackbox_download(session, out.clone()));
            let waiting = wait(&bench, |s| s.phase == Phase::Waiting);
            assert_eq!(waiting.phase, Phase::Waiting);
            assert_no_board(&waiting);
            assert_eq!(waiting.blackbox, warning);
            if let Some(id) = replacement {
                resume.send(()).unwrap();
                let back = wait(&bench, |s| s.phase == Phase::Live && s.reconnects == 1);
                assert_eq!(back.phase, Phase::Live);
                if id == 1 {
                    assert_eq!(back.blackbox, warning);
                } else {
                    assert_eq!(back.blackbox, BlackboxState::Idle);
                }
            } else {
                let failed = wait(&bench, |s| matches!(s.phase, Phase::Failed(_)));
                assert!(matches!(failed.phase, Phase::Failed(_)));
                assert_eq!(failed.blackbox, warning);
            }
            bench.disconnect();
            assert_eq!(bench.snapshot().blackbox, BlackboxState::Idle);
            assert_eq!(std::fs::read(&out).unwrap(), b"previous");
            let log = lock(&log);
            assert_eq!(
                log.received
                    .iter()
                    .filter(|&&c| c == cmd::DATAFLASH_READ)
                    .count(),
                usize::from(!at_summary)
            );
        }
    }

    #[test]
    fn worker_downloads_blackbox_with_port_exclusivity() {
        let mut bbl = b"H Product:Blackbox flight data recorder\n\
            H Log start datetime:2026-03-07T11:22:22.000+00:00\n\
            H vbatref:403\n\
            payload-zero"
            .to_vec();
        bbl.resize(5000, 0xFF);
        bbl.extend_from_slice(
            b"H Product:Blackbox flight data recorder\n\
              H Log start datetime:0000-01-01T00:00:00.000+00:00\n\
              H vbatref:422\n\
              payload-one",
        );

        let logs: Arc<Mutex<Vec<Arc<Mutex<MockLog>>>>> = Arc::default();
        let l = logs.clone();
        let bbl_clone = bbl.clone();
        let opener: Opener = Box::new(move |cur| {
            let mut sc = Scenario::usb_only();
            sc.flash_used = bbl_clone.len() as u32;
            sc.flash_data = bbl_clone.clone();
            sc.flash_max_chunk = 2048;
            let fc = MockFc::new(sc);
            lock(&l).push(fc.log());
            Ok((cur.clone(), Box::new(fc)))
        });

        let mut bench = Bench::default();
        bench.connect_with(port(), opener);
        let s = wait(&bench, |s| {
            s.phase == Phase::Live && s.reading.flash.is_some()
        });
        assert_eq!(s.phase, Phase::Live);

        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("flight.bbl");
        let session = bench.blackbox_session().unwrap();
        assert!(bench.start_blackbox_download(session, out.clone()));
        let s = wait(&bench, |s| matches!(s.blackbox, BlackboxState::Done(_)));
        match &s.blackbox {
            BlackboxState::Done(dl) => {
                assert!(dl.verified);
                assert_eq!(dl.bytes, bbl.len());
                assert_eq!(dl.sha256, crate::update::sha256_hex(&bbl));
                assert_eq!(dl.logs.len(), 2);
                assert_eq!(dl.logs[0].vbatref_cv, Some(403));
                assert_eq!(dl.logs[1].vbatref_cv, Some(422));
                assert_eq!(dl.logs[1].log_start_datetime, None);
            }
            other => panic!("esperaba Done, obtuve {other:?}"),
        }
        bench.disconnect();
        let received = lock(&lock(&logs)[0]).received.clone();
        assert!(received.contains(&cmd::DATAFLASH_READ));
        assert!(received.iter().all(|c| link::is_allowed(*c)));
    }

    struct Silent(MockFc);
    impl std::io::Read for Silent {
        fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
            Err(std::io::ErrorKind::TimedOut.into())
        }
    }
    impl std::io::Write for Silent {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
            self.0.write(b)
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn report_masks_the_unit_ids() {
        let reading = checks::tests_support::reading(&Scenario::usb_only());
        let state = BenchState {
            phase: Phase::Live,
            port: Some(port()),
            port_busy: false,
            waiting_elapsed_s: 0.0,
            checks: checks::run(&reading, &METEOR75_PRO),
            reading: Reading {
                usb_serial_hash: port().serial_hash,
                ..reading
            },
            blackbox: BlackboxState::Idle,
            level: Level::default(),
            calibration_sent: false,
            sent: 30,
            refused: 0,
            reconnects: 0,
        };
        let md = report_markdown(&state, &METEOR75_PRO, "2026-12-13 20:00", &|s| {
            s.to_string()
        });
        let uid = link::short_hash(b"MOCK-UID-001");
        let usb = link::short_hash(b"serial");
        let golden = format!(
            "# Informe del banco USB · Meteor75 Pro P1 / HD\n\n2026-12-13 20:00\n\n> {NOTICE}\n\n\
             ## Controladora\n\n\
             - Firmware: BTFL 4.5.3\n\
             - API MSP: 1.46\n\
             - Placa: BETAFPVG473 · SG47 · BEFH\n\
             - UID: #{uid}\n\
             - Serie USB: #{usb}\n\n\
             Estado global: **WARN**\n"
        );
        assert!(md.starts_with(&golden), "{md}");
        assert!(md.contains("| B08 | Banderas de armado | PASS | RXLOSS DSHOT_TELEM |"));
        assert!(md.contains("- RXLOSS (PASS): No llega señal del receptor."));
        let json = report_json(&state, &METEOR75_PRO, "2026-12-13 20:00").to_string();
        assert!(json.contains(&uid) && json.contains(&usb));
        for text in [&md, &json] {
            assert!(!text.contains("MOCK-UID-001"), "UID en claro");
            assert!(!text.contains("ZZZZ"), "firma de la placa");
        }
        let v: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(v["solo_lectura"], true);
        assert_eq!(v["comprobaciones"].as_array().unwrap().len(), 22);
        assert_eq!(v["lecturas"]["uid_hash"], uid.as_str());
    }

    #[test]
    fn a_report_never_carries_the_folders_of_the_user() {
        let mut state = mock_state(Scenario::usb_only());
        state.blackbox = BlackboxState::Done(BlackboxDownload {
            path: PathBuf::from("/Users/someone/Downloads/blackbox.bbl"),
            bytes: 1,
            sha256: "0".into(),
            verified: true,
            logs: Vec::new(),
        });
        let json = report_json(&state, &METEOR75_PRO, "now").to_string();
        assert!(json.contains("blackbox.bbl") && !json.contains("someone"));
    }

    #[test]
    fn slow_polls_keep_sampling_power_without_relaxing_the_level_check() {
        let fc = MockFc::new(Scenario {
            attitude: [20, 0, 0],
            acc: [0, 72, 2047],
            ..Scenario::usb_only()
        });
        let log = fc.log();
        let mut link = FcLink::new(Box::new(fc));
        let mut r = Reading::default();
        read_static(&mut link, &mut r).unwrap();
        let mut monitor = calibration::Monitor::default();
        let start = Instant::now();
        for tick in 0..40 {
            read_live(&mut link, &mut r, tick, 0.1).unwrap();
            assert!(r.power_age_s < 0.4);
            monitor.observe(&r, start + Duration::from_millis(tick * 100));
        }
        assert!(monitor.level.ticket.is_some());
        assert!(lock(&log).received.iter().copied().all(link::is_allowed));
    }

    #[test]
    fn a_battery_that_stops_answering_grows_old() {
        let fc = MockFc::new(Scenario::with_battery());
        let log = fc.log();
        let mut link = FcLink::new(Box::new(fc));
        let mut r = Reading::default();
        read_static(&mut link, &mut r).unwrap();
        read_live(&mut link, &mut r, 0, 0.04).unwrap();
        assert_eq!(r.power_age_s, 0.0);
        lock(&log).mute = vec![cmd::BATTERY_STATE];
        (1..10).for_each(|tick| read_live(&mut link, &mut r, tick, 0.5).unwrap());
        assert!(r.power_age_s > 4.0 && r.battery.is_none());
        let attempts = lock(&log)
            .received
            .iter()
            .filter(|&&c| c == cmd::BATTERY_STATE)
            .count();
        assert_eq!(attempts, 2);
        lock(&log).mute.clear();
        read_live(&mut link, &mut r, 10, 0.5).unwrap();
        assert!(r.battery.is_some() && r.power_age_s == 0.0);
    }

    /// One log for each time the port was opened.
    type Logs = Arc<Mutex<Vec<Arc<Mutex<MockLog>>>>>;

    /// A bench on a pretend board that can be changed, unplugged or silenced
    /// through its log. Every opening of the port gives a new board of `boards`,
    /// and the last one again and again.
    fn plugged(boards: Vec<Scenario>) -> (Bench, Logs) {
        let logs = Logs::default();
        let l = logs.clone();
        let mut bench = Bench::default();
        bench.connect_with_timeouts(
            port(),
            Box::new(move |p| {
                let mut logs = lock(&l);
                let board = &boards[logs.len().min(boards.len() - 1)];
                let fc = MockFc::new(board.clone());
                logs.push(fc.log());
                Ok((p.clone(), Box::new(fc)))
            }),
            Duration::from_secs(3),
            Duration::from_millis(20),
        );
        (bench, logs)
    }

    fn at_step(step: FailsafeStep) -> impl Fn(&BenchState) -> bool {
        move |s| s.reading.failsafe_test.step == Some(step)
    }

    fn open_once(bench: &mut Bench, board: Scenario) -> Arc<Mutex<MockLog>> {
        let fc = MockFc::new(board);
        let log = fc.log();
        let mut next = Some(fc);
        bench.connect_with_timeouts(
            port(),
            Box::new(move |p| {
                let fc = next
                    .take()
                    .ok_or_else(|| OpenError::NotFound(p.name.clone()))?;
                Ok((p.clone(), Box::new(fc)))
            }),
            Duration::from_millis(250),
            Duration::from_millis(20),
        );
        assert_eq!(wait(bench, |s| s.phase == Phase::Live).phase, Phase::Live);
        log
    }

    fn fail_on_mock(bench: &Bench, log: &Mutex<MockLog>, board: &Scenario) {
        bench.start_failsafe_test();
        let s = wait(bench, at_step(FailsafeStep::TurnOffTx));
        assert!(s.reading.failsafe_test.linked);
        let mut lost = board.clone().without_radio();
        lost.rc_channels[3] = 1500;
        lock(log).next = Some(lost);
        let s = wait(bench, |s| s.reading.failsafe_test.result.is_some());
        assert_eq!(
            s.reading.failsafe_test.result,
            Some(FailsafeResult::Failed(FailsafeWhy::ThrottleUp))
        );
        assert!(s
            .checks
            .iter()
            .any(|c| c.id == "B22" && c.estado == Estado::Fail));
    }

    fn assert_no_board(s: &BenchState) {
        assert!(s.checks.is_empty());
        assert!(s.reading.uid_hash.is_none() && s.reading.status.is_none());
        assert!(s.reading.rc.is_none() && s.reading.attitude.is_none());
        assert_eq!(s.reading.failsafe_test, FailsafeTest::default());
    }

    fn assert_only_failure(s: &BenchState) {
        assert_eq!(s.phase, Phase::Live);
        let mut expected = FailsafeTest::default();
        expected.failed = Some(FailsafeWhy::ThrottleUp);
        assert_eq!(s.reading.failsafe_test, expected);
        assert!(s
            .checks
            .iter()
            .any(|c| c.id == "B22" && c.estado == Estado::Fail));
    }

    #[test]
    fn a_partial_poll_can_record_a_failure_but_cannot_clear_it() {
        let reconnect = Reconnect::default();
        let mut a = mock_state(Scenario::usb_only()).reading;
        let mut other = Scenario::usb_only();
        other.uid = [9; 12];
        let mut b = mock_state(other).reading;
        a.failsafe_test.result = Some(FailsafeResult::Failed(FailsafeWhy::ThrottleUp));
        b.failsafe_test.result = Some(FailsafeResult::Failed(FailsafeWhy::KeepsSending));
        reconnect.record(&a, false);
        reconnect.record(&b, true);
        a.failsafe_test.result = Some(FailsafeResult::Passed);
        reconnect.record(&a, false);
        b.failsafe_test.result = Some(FailsafeResult::Passed);
        reconnect.record(&b, true);
        a.failsafe_test = FailsafeTest::default();
        b.failsafe_test = FailsafeTest::default();
        reconnect.restore(&mut a);
        reconnect.restore(&mut b);
        assert_eq!(a.failsafe_test.unresolved(), Some(FailsafeWhy::ThrottleUp));
        assert_eq!(b.failsafe_test.unresolved(), None);
    }

    #[test]
    fn manual_reopen_restores_only_that_boards_failure_until_a_pass() {
        let mut bench = Bench::default();
        let board = Scenario::with_battery().with_radio(988);
        let log = open_once(&mut bench, board.clone());
        fail_on_mock(&bench, &log, &board);
        bench.disconnect();
        assert_no_board(&bench.snapshot());

        // Hold the handshake so the connecting state can be checked without a race.
        let (resume, gate) = mpsc::channel();
        bench.connect_with(
            port(),
            Box::new(move |p| {
                let _ = gate.recv_timeout(Duration::from_secs(3));
                Err(OpenError::NotFound(p.name.clone()))
            }),
        );
        let connecting = bench.snapshot();
        assert_eq!(connecting.phase, Phase::Connecting);
        assert_no_board(&connecting);
        resume.send(()).unwrap();
        let failed = wait(&bench, |s| matches!(s.phase, Phase::Failed(_)));
        assert!(matches!(failed.phase, Phase::Failed(_)));
        assert_no_board(&failed);

        // Identical USB serial and port, but another board or an empty UID.
        for uid in [[9; 12], [0; 12], [0xff; 12]] {
            let mut other = board.clone();
            other.uid = uid;
            open_once(&mut bench, other);
            let s = bench.snapshot();
            assert_eq!(s.reading.uid_hash.is_some(), uid == [9; 12]);
            assert_eq!(s.reading.failsafe_test, FailsafeTest::default());
        }
        // A matching prefix in a malformed reply cannot identify a board.
        let mut malformed = board.uid.to_vec();
        malformed.push(0);
        let malformed_board = board.clone();
        bench.connect_with(
            port(),
            Box::new(move |p| {
                let fc = FaultyReply {
                    fc: MockFc::new(malformed_board.clone()),
                    code: cmd::UID,
                    keep_first: false,
                    payload: Some(malformed.clone()),
                };
                Ok((p.clone(), Box::new(fc)))
            }),
        );
        let unknown = wait(&bench, |s| s.phase == Phase::Live);
        assert_eq!(unknown.phase, Phase::Live);
        assert!(unknown.reading.uid_hash.is_none());
        assert_eq!(unknown.reading.failsafe_test, FailsafeTest::default());
        let mut separate = Bench::default();
        open_once(&mut separate, board.clone());
        assert_eq!(
            separate.snapshot().reading.failsafe_test,
            FailsafeTest::default()
        );
        separate.disconnect();

        let log = open_once(&mut bench, board.clone());
        assert_only_failure(&bench.snapshot());
        bench.reset_failsafe_test();
        bench.start_failsafe_test();
        let s = wait(&bench, |s| s.reading.failsafe_test.disarmed_reads >= 8);
        assert_eq!(s.reading.failsafe_test.step, Some(FailsafeStep::TurnOffTx));
        assert_eq!(
            s.reading.failsafe_test.unresolved(),
            Some(FailsafeWhy::ThrottleUp)
        );
        lock(&log).next = Some(board.clone().without_radio());
        let s = wait(&bench, at_step(FailsafeStep::TurnOnTx));
        assert!(s.reading.failsafe_test.throttle_fell);
        lock(&log).next = Some(board.clone());
        let s = wait(&bench, |s| s.reading.failsafe_test.result.is_some());
        assert_eq!(s.reading.failsafe_test.result, Some(FailsafeResult::Passed));
        assert!(lock(&bench.pending).is_empty());
        open_once(&mut bench, board);
        assert_eq!(
            bench.snapshot().reading.failsafe_test,
            FailsafeTest::default()
        );
    }

    #[test]
    fn a_reenumeration_timeout_cannot_clear_a_pending_failure() {
        let mut bench = Bench::default();
        let board = Scenario::with_battery().with_radio(988);
        let log = open_once(&mut bench, board.clone());
        fail_on_mock(&bench, &log, &board);
        lock(&log).unplugged = true;
        let waiting = wait(&bench, |s| s.phase == Phase::Waiting);
        assert_eq!(waiting.phase, Phase::Waiting);
        assert_no_board(&waiting);
        let failed = wait(&bench, |s| matches!(s.phase, Phase::Failed(_)));
        assert!(matches!(failed.phase, Phase::Failed(_)));
        assert_no_board(&failed);
        open_once(&mut bench, board);
        assert_only_failure(&bench.snapshot());
    }

    #[test]
    fn an_automatic_reopen_does_not_move_failures_to_another_board() {
        let board = Scenario::with_battery().with_radio(988);
        let mut other = board.clone();
        other.uid = [9; 12];
        let (bench, logs) = plugged(vec![board.clone(), other, board.clone()]);
        let first = wait(&bench, |s| s.phase == Phase::Live);
        assert_eq!(first.phase, Phase::Live);
        let log = lock(&logs)[0].clone();
        fail_on_mock(&bench, &log, &board);
        lock(&log).unplugged = true;
        let next = wait(&bench, |s| s.phase == Phase::Live && s.reconnects == 1);
        assert_eq!(next.phase, Phase::Live);
        assert_ne!(first.reading.uid_hash, next.reading.uid_hash);
        assert_eq!(next.reading.failsafe_test, FailsafeTest::default());
        lock(&lock(&logs)[1]).unplugged = true;
        let back = wait(&bench, |s| s.phase == Phase::Live && s.reconnects == 2);
        assert_eq!(back.reading.uid_hash, first.reading.uid_hash);
        assert_only_failure(&back);
    }

    /// The whole check against a board that behaves like Betaflight, and not one
    /// question to it that the bench did not ask already.
    #[test]
    fn the_failsafe_check_only_watches_what_was_read_anyway() {
        let on = Scenario::with_battery().with_radio(988);
        let (bench, logs) = plugged(vec![on.clone()]);
        let becomes = |board: Scenario| lock(&lock(&logs)[0]).next = Some(board);
        // Every reading has been asked for once by the end of a round.
        wait(&bench, |s| s.reading.radio.reads > 2);
        let codes = |log: &MockLog| {
            let codes = log.received.iter().copied();
            codes.collect::<std::collections::BTreeSet<_>>()
        };
        let before = codes(&lock(&lock(&logs)[0]));

        bench.start_failsafe_test();
        let s = wait(&bench, at_step(FailsafeStep::TurnOffTx));
        assert!(s.reading.failsafe_test.linked);
        // Change the mock only after enough fresh status rounds at idle.
        // On a busy runner 400 ms can include just one or two such rounds.
        let needed = s.reading.failsafe_test.disarmed_reads + failsafe::STILL_READS;
        let idle = wait(&bench, |s| s.reading.failsafe_test.disarmed_reads >= needed);
        assert!(idle.reading.failsafe_test.disarmed_reads >= needed);
        assert_eq!(idle.reading.failsafe_test.throttle_before, Some(988));
        becomes(on.clone().without_radio());
        let s = wait(&bench, at_step(FailsafeStep::TurnOnTx));
        assert_eq!(s.reading.failsafe_test.result, None);
        becomes(on);
        let s = wait(&bench, |s| s.reading.failsafe_test.result.is_some());
        let test = &s.reading.failsafe_test;
        assert_eq!(test.result, Some(FailsafeResult::Passed), "{test:?}");
        assert_eq!(
            (test.throttle_before, test.throttle_lost),
            (Some(988), Some(885))
        );
        // Switched off for the check: that is not a dropout of the link.
        assert_eq!(s.reading.radio.dropouts, 0);
        let log = lock(&logs)[0].clone();
        assert_eq!(codes(&lock(&log)), before);
        assert!(before.iter().all(|c| link::is_allowed(*c)));
        assert_eq!(s.refused, 0);

        // A past success is not a fresh observation, even on the same board.
        lock(&log).unplugged = true;
        let back = wait(&bench, |s| s.phase == Phase::Live && s.reconnects == 1);
        assert_eq!(back.phase, Phase::Live);
        assert_eq!(back.reading.uid_hash, s.reading.uid_hash);
        assert_eq!(back.reading.failsafe_test, FailsafeTest::default());
    }

    #[test]
    fn a_pulled_cable_leaves_the_failsafe_check_unfinished() {
        let board = Scenario::with_battery().with_radio(988);
        let mut other = board.clone();
        other.uid = [9; 12];
        let unplugged = Some(FailsafeResult::Inconclusive(FailsafeWhy::Unplugged));
        for (back, result) in [(board.clone(), unplugged), (other, None)] {
            let (bench, logs) = plugged(vec![board.clone(), back]);
            wait(&bench, |s| s.phase == Phase::Live);
            bench.start_failsafe_test();
            wait(&bench, at_step(FailsafeStep::TurnOffTx));
            lock(&lock(&logs)[0]).unplugged = true;
            let s = wait(&bench, |s| s.reconnects == 1 && s.phase == Phase::Live);
            // The same board keeps what had been seen; another one, nothing.
            assert_eq!(s.reading.failsafe_test.result, result);
            assert_eq!(s.reading.failsafe_test.linked, result.is_some());
            assert!(!s.reading.failsafe_test.is_running());
        }
    }

    /// The channels stop answering while everything else goes on.
    #[test]
    fn channels_that_stop_answering_are_not_a_transmitter_switched_off() {
        let board = Scenario::with_battery().with_radio(988);
        let (bench, logs) = plugged(vec![board]);
        wait(&bench, |s| s.reading.radio.reads > 2);
        bench.start_failsafe_test();
        wait(&bench, at_step(FailsafeStep::TurnOffTx));
        lock(&lock(&logs)[0]).mute = vec![cmd::RC];
        let s = wait(&bench, |s| s.reading.failsafe_test.result.is_some());
        let test = &s.reading.failsafe_test;
        assert_eq!(
            test.result,
            Some(FailsafeResult::Inconclusive(FailsafeWhy::NoData))
        );
        assert!(!test.lost);
        assert!(s.reading.rc.is_none() && s.reading.radio.missed > 0);
        let mut radio = s.checks.iter().filter(|c| ["B14", "B15"].contains(&c.id));
        assert!(radio.all(|c| c.estado == Estado::Na), "{:?}", s.checks);
    }

    #[test]
    fn a_silent_sensor_is_not_judged_by_its_last_readings() {
        let fc = MockFc::new(Scenario::usb_only());
        let log = fc.log();
        let mut link = FcLink::new(Box::new(fc));
        let mut r = Reading::default();
        (0..40).for_each(|tick| read_live(&mut link, &mut r, tick, 0.04).unwrap());
        assert!(r.imu_window.len() >= checks::IMU_MIN_SAMPLES);
        lock(&log).mute = vec![cmd::RAW_IMU];
        read_live(&mut link, &mut r, 0, 0.04).unwrap();
        assert!(r.imu.is_none() && r.imu_window.len() >= checks::IMU_MIN_SAMPLES);
        (0..3).for_each(|tick| read_live(&mut link, &mut r, tick, 1.0).unwrap());
        assert!(r.imu.is_none() && r.imu_window.is_empty());
        assert!(r.attitude.is_some());
    }

    /// A report takes both from the same copy of the state: they have to be of
    /// the same moment, also right when the board is armed.
    #[test]
    fn every_reading_is_published_with_its_own_verdict() {
        let board = Scenario::with_battery();
        let (bench, logs) = plugged(vec![board]);
        wait(&bench, |s| s.phase == Phase::Live);
        lock(&lock(&logs)[0]).next = Some(Scenario::armed());
        let mut armed = 0;
        let t0 = Instant::now();
        while armed < 5 && t0.elapsed() < Duration::from_secs(5) {
            let s = bench.snapshot();
            assert_eq!(s.checks, checks::run(&s.reading, &METEOR75_PRO));
            armed += u32::from(s.reading.status.is_some_and(|s| s.armed()));
            std::thread::sleep(Duration::from_millis(7));
        }
        assert_eq!(armed, 5);
    }

    #[test]
    fn a_port_without_permission_says_how_to_get_it() {
        let error = OpenError::Other("Permission denied (os error 13)".into());
        assert!(!error.is_busy() && error.message().contains("dialout"));
    }
}
