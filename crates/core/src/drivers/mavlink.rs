//! Driver MAVLink (ArduPilot/PX4) (plan sección 4, v0.3.1).
//!
//! Alcance v0.3: telemetría (HEARTBEAT/ATTITUDE/GLOBAL_POSITION_INT/SYS_STATUS/
//! GPS_RAW_INT/VFR_HUD/HOME_POSITION/STATUSTEXT) + arm/disarm + MAV_CMD_NAV_LAND
//! con verificación de COMMAND_ACK. Misión planning y vídeo RTSP: v0.4+ (plan §4).
//!
//! Transporte: crate `mavlink` 0.21, dialecto ardupilotmega, UDP bloqueante en
//! un hilo propio (mismo patrón que el engine del Neo: hilo + Shared + Snapshot).
//!
//! - `fly()` hace un handshake rápido a HEARTBEAT: solo十一条 con autopiloto
//!   (ArduPilot/PX4/generico) detrás del endpoint; sin SITL/hardware → false y la UI
//!   no habilita vuelo.
//! - Sticks en vivo: MANUAL_CONTROL a 10 Hz (ejes [-1000,1000], NED) desde el
//!   gamepad/teclado del mismo `Shared` que ya monta la UI.
//! - Telemetría: mapping 1e7 deg / mm / cm·s⁻¹ → unidades del Snapshot cometa.

use crate::driver::{Capabilities, DriverSession, DroneDriver};
use crate::flight::{Battery, HomePoint, LinkState, Osd};
use crate::link_health::{LinkHealth, LinkQuality};
use crate::session::{Controls, LogSink, SessionConfig, Shared, Snapshot, Stage};
use mavlink::dialects::ardupilotmega as apm;
use mavlink::error::MessageReadError;
use mavlink::MavConnection;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Periodo del lazo del engine (10 Hz: sticks y refresco de snapshot).
const ENGINE_TICK_MS: u64 = 50;
/// Sin telemetría en este umbral → enlace perdido (mismo espíritu que el Neo).
const LINK_LOST_TIMEOUT_S: f64 = 4.0;
/// Timeout al esperar COMMAND_ACK.
const COMMAND_ACK_TIMEOUT: Duration = Duration::from_secs(3);
/// System id del cockpit (GCS convencional: 255).
const GCS_SYSID: u8 = 255;
/// Gain moderado por defecto para MANUAL_CONTROL (eje 0..1000).
const MC_AXIS_MAX: f64 = 1000.0;

/// Modo de vuelo ArduPilot (custom_mode con flag CUSTOM_MODE_ENABLED).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ApmMode(pub u32);

impl ApmMode {
    const STABILIZE: u32 = 0;
    const ALTHOLD: u32 = 2;
    const GUIDED: u32 = 4;
    const LOITER: u32 = 5;
    const RTL: u32 = 6;
    const LAND: u32 = 9;
    const POSHOLD: u32 = 16;
    const GUIDED_NOGPS: u32 = 20;
    const AUTO_RTL: u32 = 27;

    /// Nombre en español para el chip de la UI (mismo espíritu que `mode_es`).
    pub fn label(self) -> &'static str {
        match self.0 {
            Self::STABILIZE => "ESTABILIZADO",
            Self::ALTHOLD => "FIJO EN ALT",
            Self::GUIDED | Self::GUIDED_NOGPS => "GUIADO",
            Self::LOITER => "LOITER",
            Self::RTL | Self::AUTO_RTL => "VOLVIENDO",
            Self::LAND => "ATERRIZANDO",
            Self::POSHOLD => "POS FIJO",
            _ => "OTRO",
        }
    }
}

/// Telemetría MAVLink acumulada, mapeada al Snapshot.
#[derive(Debug, Clone, Default)]
struct TeleState {
    /// HEARTBEAT de autopiloto ya visto (gate de vuelo).
    autopilot_seen: bool,
    armed: bool,
    custom_mode: u32,
    system_status: u8,
    sysid: u8,
    last_rx: Option<Instant>,
    att: Option<(apm::ATTITUDE_DATA, Instant)>,
    pos: Option<(apm::GLOBAL_POSITION_INT_DATA, Instant)>,
    sys: Option<(apm::SYS_STATUS_DATA, Instant)>,
    gps: Option<(apm::GPS_RAW_INT_DATA, Instant)>,
    home: Option<(HomePoint, Instant)>,
    ack: Option<(apm::MavCmd, apm::MavResult, Instant)>,
    statustext: Option<(String, Instant)>,
}

impl TeleState {
    fn fresh(at: &Instant, now: Instant) -> bool {
        now.duration_since(*at).as_secs_f64() <= LINK_LOST_TIMEOUT_S
    }

    /// `Osd` cometa-equivalente con lo fresco; None sin GLOBAL_POSITION_INT.
    fn to_osd(&self, now: Instant) -> Option<Osd> {
        let (pos, pos_at) = self.pos.as_ref()?;
        if !Self::fresh(pos_at, now) {
            return None;
        }
        let att = self
            .att
            .as_ref()
            .filter(|(_, a)| Self::fresh(a, now))
            .map(|(a, _)| a.clone())
            .unwrap_or(apm::ATTITUDE_DATA {
                time_boot_ms: 0,
                roll: 0.0,
                pitch: 0.0,
                yaw: 0.0,
                rollspeed: 0.0,
                pitchspeed: 0.0,
                yawspeed: 0.0,
            });
        let gps = self
            .gps
            .as_ref()
            .filter(|(_, a)| Self::fresh(a, now))
            .map(|(g, _)| g.clone());
        let height_rel_mm = pos.relative_alt; // mm sobre el home
        let airborne =
            self.system_status == apm::MavState::MAV_STATE_ACTIVE as u8 || height_rel_mm > 100;
        let sats = gps.as_ref().map(|g| g.satellites_visible).unwrap_or(0);
        let rad2deg = 57.295_779_513_082_32_f64;
        Some(Osd {
            lat: pos.lat as f64 / 1e7,
            lon: pos.lon as f64 / 1e7,
            flyc_state: self.custom_mode.min(u8::MAX as u32) as u8,
            latest_cmd: 0,
            on_ground: !airborne && height_rel_mm.abs() < 100,
            in_air: airborne,
            motor_on: self.armed,
            usonic_on: false,
            gohome_state: u8::from(matches!(ApmMode(self.custom_mode).label(), "VOLVIENDO")),
            mvo_used: false,
            batt_req_land: self
                .sys
                .as_ref()
                .map(|(s, _)| s.battery_remaining >= 0 && (s.battery_remaining as u8) < 15)
                .unwrap_or(false),
            gps_used: matches!(
                gps.as_ref().map(|g| g.fix_type),
                Some(apm::GpsFixType::GPS_FIX_TYPE_3D_FIX)
                    | Some(apm::GpsFixType::GPS_FIX_TYPE_DGPS)
                    | Some(apm::GpsFixType::GPS_FIX_TYPE_RTK_FLOAT)
                    | Some(apm::GpsFixType::GPS_FIX_TYPE_RTK_FIXED)
            ),
            gps_level: sats.min(15),
            start_fail_reason: 0,
            start_fail_happened: false,
            height_m: height_rel_mm as f64 / 1000.0,
            vgx: pos.vx as f64 / 100.0,
            vgy: pos.vy as f64 / 100.0,
            // vgz NED (abajo positivo) igual que el Neo → vertical_speed_ms lo niega.
            vgz: pos.vz as f64 / 100.0,
            pitch: att.pitch as f64 * rad2deg,
            roll: att.roll as f64 * rad2deg,
            yaw: (att.yaw.rem_euclid(std::f32::consts::TAU)) as f64 * rad2deg,
            sats,
            ultrasonic_m: None,
            gohome_landing_reason: None,
            bat_alarm1_pct: None,
            bat_alarm2_pct: None,
        })
    }

    fn batt(&self, now: Instant) -> Option<Battery> {
        let (s, at) = self.sys.as_ref()?;
        if !Self::fresh(at, now) {
            return None;
        }
        Some(Battery {
            voltage_mv: s.voltage_battery as u32,
            // MavLink: centi-amperios; Battery del Neo: miliamperios.
            current_ma: s.current_battery as i32 * 10,
            full_mah: 0,
            remain_mah: 0,
            temp_raw: 0,
            // SYS_STATUS no da celdas; celda a celda vendría de BATTERY_STATUS (v0.4).
            cells: 0,
            soc: s.battery_remaining.clamp(0, 100) as u8,
        })
    }

    fn link_age_s(&self, now: Instant) -> Option<f64> {
        self.last_rx.map(|t| now.duration_since(t).as_secs_f64())
    }
}

/// Fábrica del driver MAVLink. `endpoint` es del formato del crate
/// (`udpin:0.0.0.0:14550`, `udpout:127.0.0.1:14550`, `serial:COM4:57600`…).
pub struct MavlinkDriver {
    endpoint: String,
}

impl MavlinkDriver {
    pub fn new(endpoint: impl Into<String>) -> Self {
        Self {
            endpoint: endpoint.into(),
        }
    }
}

impl Default for MavlinkDriver {
    fn default() -> Self {
        Self::new("udpin:127.0.0.1:14550")
    }
}

impl DroneDriver for MavlinkDriver {
    fn model(&self) -> &str {
        "mavlink-ardupilot"
    }

    fn display_name(&self) -> &str {
        "MAVLink (ArduPilot / PX4)"
    }

    fn capabilities(&self) -> Capabilities {
        // Plan sección 4: telemetría + arm/disarm + land; misión en v0.4.
        Capabilities {
            telemetry: true,
            sticks: true,
            commands: true,
            ..Capabilities::default()
        }
    }

    /// Handshake rápido a HEARTBEAT (≤2 s, sondeo no bloqueante): hay que ver un
    /// HEARTBEAT de autopiloto (ArduPilot/PX4/generic) que no sea un GCS hermano.
    /// Sin SITL/hardware → false: el driver se lista pero la UI bloquea el vuelo.
    fn fly(&self) -> bool {
        let Ok(conn) = mavlink::connect::<apm::MavMessage>(&self.endpoint) else {
            return false;
        };
        let t0 = Instant::now();
        while t0.elapsed() < Duration::from_secs(2) {
            match conn.try_recv() {
                Ok((h, apm::MavMessage::HEARTBEAT(hb))) => {
                    let is_autopilot = matches!(
                        hb.autopilot,
                        apm::MavAutopilot::MAV_AUTOPILOT_ARDUPILOTMEGA
                            | apm::MavAutopilot::MAV_AUTOPILOT_PX4
                            | apm::MavAutopilot::MAV_AUTOPILOT_GENERIC
                    );
                    let is_gcs = hb.mavtype == apm::MavType::MAV_TYPE_GCS;
                    if is_autopilot && !is_gcs && h.system_id != GCS_SYSID as u32 {
                        return true;
                    }
                }
                Ok(_) => {}
                Err(MessageReadError::Io(e)) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(50));
                }
                Err(_) => return false,
            }
        }
        false
    }

    fn session(&self, cfg: SessionConfig) -> Box<dyn DriverSession> {
        Box::new(MavlinkSession::new(self.endpoint.clone(), cfg))
    }
}

/// Cola de comandos compartida engine ↔ UI.
type PendingQueue = Arc<Mutex<VecDeque<Command>>>;

/// Acciones de vuelo que la MAVLink UI puede encolar en caliente.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Arm,
    Disarm,
    Land,
}

/// Sesión MAVLink: hilo propio con `Shared` (contrato idéntico al driver Neo).
pub struct MavlinkSession {
    shared: Arc<Shared>,
    stop: Arc<AtomicBool>,
    endpoint: String,
    cfg: SessionConfig,
    pending: PendingQueue,
    handle: Option<std::thread::JoinHandle<()>>,
    tx_packets: Arc<AtomicU64>,
    rx_packets: Arc<AtomicU64>,
}

impl MavlinkSession {
    pub fn new(endpoint: String, cfg: SessionConfig) -> Self {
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
        let mut snap = Snapshot {
            dry: cfg.dry,
            gain: cfg.gain.clamp(0.1, 1.0),
            method: "mavlink".into(),
            ..Default::default()
        };
        snap.status_text = "Desconectado".into();
        let shared = Arc::new(Shared {
            controls: Mutex::new(controls),
            snapshot: Mutex::new(snap),
            log: cfg.log.clone(),
            gamepad: cfg.gamepad.clone(),
            keyboard: Arc::new(Mutex::new([0.0; 5])),
            // Sin vídeo MAVLink en v0.3 (SITL conmute RTSP aparte, v0.4):
            // worker nulo para conservar la forma de `Shared`.
            worker: Arc::new(crate::video::VideoWorker::new(
                |stats| -> Box<dyn crate::video::Decoder> {
                    Box::new(crate::video::NullDecoder { stats })
                },
                1,
            )),
            dpad: Mutex::new(VecDeque::new()),
            rf: Mutex::new(None),
            media: Mutex::new(crate::drivers::neo::MediaState::empty()),
        });
        Self {
            shared,
            stop: Arc::new(AtomicBool::new(false)),
            endpoint,
            cfg,
            pending: Arc::new(Mutex::new(VecDeque::new())),
            handle: None,
            tx_packets: Arc::new(AtomicU64::new(0)),
            rx_packets: Arc::new(AtomicU64::new(0)),
        }
    }

    /// Encola un comando para el engine (thread-safe, callable desde la UI).
    pub fn push(&self, cmd: Command) {
        self.pending.lock().unwrap().push_back(cmd);
        self.shared
            .log
            .info(&format!("[mavlink] comando {cmd:?} encolado"));
    }

    /// Encola ARM (param2 21196: skip checker, imprescindible en SITL de banco).
    fn arm_then(&self) -> bool {
        self.push(Command::Arm);
        true
    }
}

impl DriverSession for MavlinkSession {
    fn snapshot(&self) -> Snapshot {
        self.shared.snapshot.lock().unwrap().clone()
    }

    fn shared(&self) -> Arc<Shared> {
        self.shared.clone()
    }

    fn start(&mut self) {
        if self
            .handle
            .as_ref()
            .map(|h| !h.is_finished())
            .unwrap_or(false)
        {
            return;
        }
        self.stop.store(false, Ordering::SeqCst);
        self.shared.log.info(&format!(
            "[mavlink] sesión abierta en {} (dry={})",
            self.endpoint, self.cfg.dry
        ));
        let shared = self.shared.clone();
        let stop = self.stop.clone();
        let endpoint = self.endpoint.clone();
        let pending = self.pending.clone();
        let tx = self.tx_packets.clone();
        let rx = self.rx_packets.clone();
        self.handle = Some(
            std::thread::Builder::new()
                .name("cometa-mavlink".into())
                .spawn(move || run_engine(shared, stop, endpoint, pending, tx, rx))
                .expect("spawn mavlink thread"),
        );
    }

    fn stop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
        let mut snap = self.shared.snapshot.lock().unwrap();
        if snap.stage != Stage::Error {
            snap.stage = Stage::Disconnected;
            snap.status_text = "Desconectado".into();
        }
    }

    fn is_running(&self) -> bool {
        self.handle
            .as_ref()
            .map(|h| !h.is_finished())
            .unwrap_or(false)
    }

    /// Despegue: encola ARM (el engine espera COMMAND_ACK y arma los sticks).
    /// Valida con los mismos gates de la UI del Neo (dry, telemetría, batería, GPS).
    fn request_takeoff(&self) -> bool {
        let snap = self.snapshot();
        let mut refusal = if snap.dry {
            Some("SEGURO activo: quítalo para despegar".to_string())
        } else if !snap.control_ready() {
            Some("Despegue bloqueado: sin telemetría MAVLink fresca".to_string())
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
                let min_sats = self.shared.controls.lock().unwrap().gps_takeoff_min;
                if osd.sats < min_sats.min(6) {
                    refusal = Some(format!(
                        "GPS débil: {} sats (necesarios {})",
                        osd.sats, min_sats
                    ));
                }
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
        self.arm_then()
    }

    /// Aterrizaje: MAV_CMD_NAV_LAND (braza del modo actual al LAND de ArduPilot).
    fn request_land(&self) {
        self.push(Command::Land);
    }
}

/// Header GCS estándar para mensajes salientes.
fn gcs_header() -> mavlink::MavHeader {
    mavlink::MavHeader {
        system_id: GCS_SYSID as u32,
        component_id: 0, // MAV_COMP_ID_ALL
        sequence: 0,     // el connector numericala vez por send
    }
}

/// Envía COMMAND_LONG y espera su COMMAND_ACK (hasta 3 s).
/// Devuelve Some(MAV_RESULT_ACCEPTED) solo cuando el FC acepta el comando.
/// Registra el ACK también en `tele` para que el snapshot lo muestre (fc_ack).
fn send_command_and_wait(
    conn: &dyn MavConnection<apm::MavMessage>,
    tele: &mut TeleState,
    log: &LogSink,
    cmd: apm::MavCmd,
    params: [f32; 7],
) -> Option<apm::MavResult> {
    let msg = apm::MavMessage::COMMAND_LONG(apm::COMMAND_LONG_DATA {
        param1: params[0],
        param2: params[1],
        param3: params[2],
        param4: params[3],
        param5: params[4],
        param6: params[5],
        param7: params[6],
        command: cmd,
        target_system: 1,    // ArduPilot default; el SITL responde con 1
        target_component: 1, // MAV_COMP_ID_AUTOPILOT1
        confirmation: 0,
    });
    if let Err(e) = conn.send(&gcs_header(), &msg) {
        log.info(&format!("[mavlink] error enviando {cmd:?}: {e}"));
        return None;
    }
    log.info(&format!("[mavlink] {cmd:?} enviado [{:?}]", cmd));
    let t0 = Instant::now();
    while t0.elapsed() < COMMAND_ACK_TIMEOUT {
        match conn.try_recv() {
            Ok((_, apm::MavMessage::COMMAND_ACK(ack))) if ack.command == cmd => {
                log.info(&format!("[mavlink] ACK {cmd:?} → {:?}", ack.result));
                tele.ack = Some((cmd, ack.result, Instant::now()));
                return Some(ack.result);
            }
            Ok(_) => {}
            Err(MessageReadError::Io(e)) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(e) => {
                log.info(&format!("[mavlink] error rx ACK {cmd:?}: {e}"));
                return None;
            }
        }
    }
    log.info(&format!("[mavlink] timeout de ACK {cmd:?}"));
    None
}

/// Hilo del engine: conexión + lazo de telemetría + comandos + snapshot.
fn run_engine(
    shared: Arc<Shared>,
    stop: Arc<AtomicBool>,
    endpoint: String,
    pending: PendingQueue,
    tx_packets: Arc<AtomicU64>,
    rx_packets: Arc<AtomicU64>,
) {
    let log: &LogSink = &shared.log;
    let conn = match mavlink::connect::<apm::MavMessage>(&endpoint) {
        Ok(c) => c,
        Err(e) => {
            let mut s = shared.snapshot.lock().unwrap();
            s.stage = Stage::Error;
            s.error = format!("mavlink connect: {e}");
            s.status_text = format!("Error MAVLink: {e}");
            log.info(&format!("[error] MAVLink no conecta en {endpoint}: {e}"));
            return;
        }
    };
    {
        let mut s = shared.snapshot.lock().unwrap();
        s.stage = Stage::Connecting;
        s.status_text = "Esperando HEARTBEAT del vehículo…".into();
    }
    log.info(&format!(
        "[mavlink] conectado a {endpoint}: escuchando telemetría"
    ));

    let mut tele = TeleState::default();
    let session_t0 = Instant::now();
    let mut last_gcs_hb = Instant::now();
    let mut last_mc = Instant::now();

    while !stop.load(Ordering::SeqCst) {
        let now = Instant::now();

        // --- RX no bloqueante ------------------------------------------------
        loop {
            match conn.try_recv() {
                Ok((h, msg)) => {
                    rx_packets.fetch_add(1, Ordering::Relaxed);
                    ingest(&mut tele, h, msg, now);
                }
                Err(MessageReadError::Io(e)) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    break;
                }
                Err(_) => break,
            }
        }

        let live = tele.autopilot_seen
            && tele
                .link_age_s(now)
                .map(|a| a <= LINK_LOST_TIMEOUT_S)
                .unwrap_or(false);

        // --- HEARTBEAT GCS a 1 Hz (algunos firmware piden enlace bidireccional)
        if live && now.duration_since(last_gcs_hb).as_secs_f64() >= 1.0 {
            last_gcs_hb = now;
            let gcs_hb = apm::MavMessage::HEARTBEAT(apm::HEARTBEAT_DATA {
                custom_mode: 0,
                mavtype: apm::MavType::MAV_TYPE_GCS,
                autopilot: apm::MavAutopilot::MAV_AUTOPILOT_INVALID,
                base_mode: apm::MavModeFlag::empty(),
                system_status: apm::MavState::MAV_STATE_ACTIVE,
                mavlink_version: 3,
            });
            if conn.send(&gcs_header(), &gcs_hb).is_ok() {
                tx_packets.fetch_add(1, Ordering::Relaxed);
            }
        }

        // --- Sticks: MANUAL_CONTROL a ~10 Hz estando en vivo y no en seco -----
        let want_sticks = live && now.duration_since(last_mc).as_millis() >= ENGINE_TICK_MS as u128;
        if want_sticks {
            last_mc = now;
            let pad = shared.gamepad.read_full();
            let (lx, ly, rx_ax, ry) = match &pad {
                Some(p) => (p.lx, p.ly, p.rx, p.ry),
                None => {
                    let k = *shared.keyboard.lock().unwrap();
                    (k[0], k[1], k[2], k[3])
                }
            };
            // MANUAL_CONTROL ArduPilot (GUIDED_NOGPS): x=roll, y=pitch (adelante
            // negativo, NED), z=throttle 0..1000, r=yaw.
            let mc = apm::MavMessage::MANUAL_CONTROL(apm::MANUAL_CONTROL_DATA {
                x: (lx * MC_AXIS_MAX) as i16,
                y: (-ry * MC_AXIS_MAX) as i16,
                z: ((ly + 1.0) * (MC_AXIS_MAX / 2.0)) as i16,
                r: (rx_ax * MC_AXIS_MAX) as i16,
                buttons: 0,
                target: 1,
            });
            if conn.send(&gcs_header(), &mc).is_ok() {
                tx_packets.fetch_add(1, Ordering::Relaxed);
            }
        }

        // --- Comandos pendientes ----------------------------------------------
        while let Some(cmd) = pending.lock().unwrap().pop_front() {
            match cmd {
                Command::Arm => {
                    // param1=1 arm; param2=21196 desactiva los checks (SITL banco).
                    send_command_and_wait(
                        &conn,
                        &mut tele,
                        log,
                        apm::MavCmd::MAV_CMD_COMPONENT_ARM_DISARM,
                        [1.0, 21196.0, 0.0, 0.0, 0.0, 0.0, 0.0],
                    );
                }
                Command::Disarm => {
                    send_command_and_wait(
                        &conn,
                        &mut tele,
                        log,
                        apm::MavCmd::MAV_CMD_COMPONENT_ARM_DISARM,
                        [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
                    );
                }
                Command::Land => {
                    // param4 = NaN (mantén yaw); param5/6/7 en 0 = posición actual.
                    send_command_and_wait(
                        &conn,
                        &mut tele,
                        log,
                        apm::MavCmd::MAV_CMD_NAV_LAND,
                        [0.0, 0.0, 0.0, f32::NAN, 0.0, 0.0, 0.0],
                    );
                }
            }
        }

        // --- Snapshot ----------------------------------------------------------
        publish(
            &shared,
            &tele,
            &tx_packets,
            &rx_packets,
            now,
            session_t0,
            live,
        );

        std::thread::sleep(Duration::from_millis(ENGINE_TICK_MS));
    }

    shared.log.info("[mavlink] engine parado");
}

// ---------------------------------------------------------------------------
// Ingesta de mensajes → TeleState
// ---------------------------------------------------------------------------

fn ingest(tele: &mut TeleState, header: mavlink::MavHeader, msg: apm::MavMessage, now: Instant) {
    tele.last_rx = Some(now);
    if header.system_id > u8::MAX as u32 {
        return; // sysid >255 fuera de alcance v0.3 (MAVLink v2 extendido)
    }
    match msg {
        apm::MavMessage::HEARTBEAT(hb) => {
            // Un GCS hermano (Mission Planner abierto en la misma mesa) no despierta
            // el gate: solo un autopiloto con sysid ≠ nuestro propio 255.
            if hb.mavtype != apm::MavType::MAV_TYPE_GCS && header.system_id != GCS_SYSID as u32 {
                tele.sysid = header.system_id as u8;
                tele.autopilot_seen = matches!(
                    hb.autopilot,
                    apm::MavAutopilot::MAV_AUTOPILOT_ARDUPILOTMEGA
                        | apm::MavAutopilot::MAV_AUTOPILOT_PX4
                        | apm::MavAutopilot::MAV_AUTOPILOT_GENERIC
                );
                tele.custom_mode = hb.custom_mode;
                tele.system_status = hb.system_status as u8;
                tele.armed = hb
                    .base_mode
                    .contains(apm::MavModeFlag::MAV_MODE_FLAG_SAFETY_ARMED);
            }
        }
        apm::MavMessage::ATTITUDE(a) => tele.att = Some((a, now)),
        apm::MavMessage::GLOBAL_POSITION_INT(p) => tele.pos = Some((p, now)),
        apm::MavMessage::SYS_STATUS(s) => tele.sys = Some((s, now)),
        apm::MavMessage::GPS_RAW_INT(g) => tele.gps = Some((g, now)),
        apm::MavMessage::HOME_POSITION(h) => {
            tele.home = Some((
                HomePoint {
                    lat: h.latitude as f64 / 1e7,
                    lon: h.longitude as f64 / 1e7,
                    alt: h.altitude as f32 / 1000.0,
                    homepoint_set: true,
                    has_go_home: true,
                    go_home_height: 0,
                },
                now,
            ));
        }
        apm::MavMessage::COMMAND_ACK(ack) => {
            tele.ack = Some((ack.command, ack.result, now));
        }
        apm::MavMessage::STATUSTEXT(st) => {
            if let Ok(text) = st.text.to_str() {
                tele.statustext = Some((text.to_string(), now));
            }
        }
        _ => {}
    }
}

/// Construye el Snapshot desde TeleState (publicación en el Shared, sin locks vivos).
fn publish(
    shared: &Arc<Shared>,
    tele: &TeleState,
    tx_packets: &Arc<AtomicU64>,
    rx_packets: &Arc<AtomicU64>,
    now: Instant,
    session_t0: Instant,
    live: bool,
) {
    let osd = tele.to_osd(now);
    let batt = tele.batt(now);
    let link_age = tele.link_age_s(now);
    let link_health = LinkHealth {
        quality: match link_age {
            None => LinkQuality::Unknown,
            Some(age) if age > 4.0 => LinkQuality::Poor,
            Some(age) if age > 1.0 => LinkQuality::Fair,
            Some(_) => LinkQuality::Good,
        },
        age_s: link_age,
        stat_hz: None, // sin vídeo ni STAT MAVLink: N/A en v0.3
        stat_gap_ms: None,
        video_packets: 0,
        video_dropped: 0,
        queue_drops: 0,
        retransmits: 0,
        dropped_tx: 0,
        video_stall_s: None,
        keyframe_age_s: None,
    };
    let mode = ApmMode(tele.custom_mode);
    let status = if live {
        format!(
            "MAVLink sysid {} · modo {} · {}",
            tele.sysid,
            mode.label(),
            if tele.armed { "ARMADO" } else { "desarmado" }
        )
    } else if tele.autopilot_seen {
        "ENLACE PERDIDO: HEARTBEAT no llega".to_string()
    } else {
        "Esperando HEARTBEAT del vehículo…".into()
    };
    let mut s = shared.snapshot.lock().unwrap();
    s.stage = if live { Stage::Live } else { Stage::Connecting };
    s.status_text = status;
    // Autoridad de control: el gate del HUD (control_ready) exige Granted.
    s.authority = if live { Some(LinkState::Granted) } else { None };
    s.osd = osd;
    s.osd_age_s = tele
        .pos
        .as_ref()
        .map(|(_, at)| now.duration_since(*at).as_secs_f64());
    s.batt = batt;
    s.home = tele
        .home
        .filter(|(_, at)| now.duration_since(*at).as_secs_f64() < 60.0)
        .map(|(h, _)| h);
    s.tx_packets = tx_packets.load(Ordering::Relaxed);
    s.rx_packets = rx_packets.load(Ordering::Relaxed);
    s.link_age_s = link_age;
    s.session_age_s = Some(now.duration_since(session_t0).as_secs_f64());
    s.link_health = Some(link_health);
    if let Some((_, res, at)) = tele.ack {
        if now.duration_since(at).as_secs_f64() < 5.0 {
            s.fc_ack = Some((res as u8, at));
        }
    }
}

// ---------------------------------------------------------------------------
// Tests (mock vehicle por UDP, sin hardware — corre en CI)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::LogSink;
    use crate::sticks::NullSticks;
    use std::net::UdpSocket;

    fn test_log(tag: &str) -> Arc<LogSink> {
        let dir = std::env::temp_dir().join(format!(
            "cometa-mavlink-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .subsec_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        Arc::new(LogSink::new(&dir))
    }

    fn test_cfg(tag: &str) -> SessionConfig {
        let mut cfg = SessionConfig::new(test_log(tag), Arc::new(NullSticks));
        cfg.dry = false;
        cfg
    }

    /// Vehículo mock: escucha en un puerto efímero, manda HEARTBEAT+telemetría,
    /// responde COMMAND_ACK a todo COMMAND_LONG. Devuelve el endpoint udpin del driver.
    struct MockVehicle {
        shutdown: Arc<AtomicBool>,
        handle: Option<std::thread::JoinHandle<()>>,
        /// Puerto libre elegido por el SO (el driver hace udpin ahí).
        port: u16,
    }

    impl MockVehicle {
        fn spawn(reply_ack: bool) -> Self {
            // Puerto LIBRE elegido y soltado: el driver hace udpin ahí. El mock
            // envía desde un socket propio efímero hacia ese puerto.
            let port = {
                let s = UdpSocket::bind("127.0.0.1:0").unwrap();
                s.local_addr().unwrap().port()
            };
            let shutdown = Arc::new(AtomicBool::new(false));
            let shutdown2 = shutdown.clone();
            let last_cmd2 = Arc::new(Mutex::new(None));
            let handle = std::thread::Builder::new()
                .name("mock-vehicle".into())
                .spawn(move || {
                    // sock: efímero, envía al puerto del driver y ESCUCHA respuestas
                    // (el crate udpin responde al peer que el primer datagrama
                    // descubrió: este socket).
                    let sock = UdpSocket::bind("127.0.0.1:0").unwrap();
                    sock.set_nonblocking(true).unwrap();
                    let dst: std::net::SocketAddr = format!("127.0.0.1:{}", port).parse().unwrap();
                    let mut seq: u8 = 0;
                    let t0 = Instant::now();
                    while !shutdown2.load(Ordering::SeqCst) {
                        // HEARTBEAT + telemetría a ~20 Hz al puerto del driver.
                        let hb = apm::MavMessage::HEARTBEAT(apm::HEARTBEAT_DATA {
                            custom_mode: 2, // ALT_HOLD
                            mavtype: apm::MavType::MAV_TYPE_QUADROTOR,
                            autopilot: apm::MavAutopilot::MAV_AUTOPILOT_ARDUPILOTMEGA,
                            base_mode: apm::MavModeFlag::MAV_MODE_FLAG_SAFETY_ARMED
                                | apm::MavModeFlag::MAV_MODE_FLAG_CUSTOM_MODE_ENABLED,
                            system_status: apm::MavState::MAV_STATE_ACTIVE,
                            mavlink_version: 3,
                        });
                        let header = mavlink::MavHeader {
                            system_id: 1,
                            component_id: 1,
                            sequence: seq,
                        };
                        seq = seq.wrapping_add(1);
                        send_raw(&sock, dst, &header, &hb);
                        let att = apm::MavMessage::ATTITUDE(apm::ATTITUDE_DATA {
                            time_boot_ms: t0.elapsed().as_millis() as u32,
                            roll: 0.05,
                            pitch: -0.1,
                            yaw: 1.2,
                            rollspeed: 0.0,
                            pitchspeed: 0.0,
                            yawspeed: 0.0,
                        });
                        send_raw(&sock, dst, &header, &att);
                        let pos =
                            apm::MavMessage::GLOBAL_POSITION_INT(apm::GLOBAL_POSITION_INT_DATA {
                                time_boot_ms: t0.elapsed().as_millis() as u32,
                                lat: 404_167_750,     // 40.416775 * 1e7
                                lon: -37_037_920,     // -3.703792 * 1e7
                                alt: 65_000,          // 65 m MSL
                                relative_alt: 12_345, // 12.345 m sobre home
                                vx: 150,              // 1.5 m/s este
                                vy: -50,              // -0.5 m/s norte
                                vz: -100,             // -1.0 m/s (NED: subiendo)
                                hdg: 12_000,          // 120.00 deg
                            });
                        send_raw(&sock, dst, &header, &pos);
                        let sys = apm::MavMessage::SYS_STATUS(apm::SYS_STATUS_DATA {
                            onboard_control_sensors_present:
                                apm::MavSysStatusSensor::MAV_SYS_STATUS_SENSOR_MOTOR_OUTPUTS,
                            onboard_control_sensors_enabled:
                                apm::MavSysStatusSensor::MAV_SYS_STATUS_SENSOR_MOTOR_OUTPUTS,
                            onboard_control_sensors_health:
                                apm::MavSysStatusSensor::MAV_SYS_STATUS_SENSOR_MOTOR_OUTPUTS,
                            load: 500,
                            voltage_battery: 11_800,
                            current_battery: 1_200,
                            battery_remaining: 78,
                            drop_rate_comm: 0,
                            errors_comm: 0,
                            errors_count1: 0,
                            errors_count2: 0,
                            errors_count3: 0,
                            errors_count4: 0,
                        });
                        send_raw(&sock, dst, &header, &sys);
                        let gps = apm::MavMessage::GPS_RAW_INT(apm::GPS_RAW_INT_DATA {
                            time_usec: t0.elapsed().as_micros() as u64,
                            fix_type: apm::GpsFixType::GPS_FIX_TYPE_3D_FIX,
                            lat: 404_167_750,
                            lon: -37_037_920,
                            alt: 65_000,
                            eph: 120,
                            epv: 200,
                            vel: 160,
                            cog: 12_000,
                            satellites_visible: 14,
                        });
                        send_raw(&sock, dst, &header, &gps);
                        // Drain no bloqueante: COMMAND_LONG del driver → ACK.
                        let mut dgram = [0u8; 512];
                        while let Ok((n, _src)) = sock.recv_from(&mut dgram) {
                            parse_and_ack(&dgram[..n], &sock, dst, &last_cmd2, reply_ack);
                        }
                        std::thread::sleep(Duration::from_millis(50));
                    }
                })
                .unwrap();
            Self {
                shutdown,
                handle: Some(handle),
                port,
            }
        }

        fn endpoint(&self) -> String {
            format!("udpin:127.0.0.1:{}", self.port)
        }
    }

    /// Serializa un mensaje MAVLink v2 a bytes y lo manda por el socket al driver.
    fn send_raw(
        socket: &UdpSocket,
        dst: std::net::SocketAddr,
        header: &mavlink::MavHeader,
        msg: &apm::MavMessage,
    ) {
        let mut buf = Vec::with_capacity(280);
        if mavlink::write_v2_msg(&mut buf, *header, msg).is_ok() {
            let _ = socket.send_to(&buf, dst);
        }
    }

    /// Parsea COMMAND_LONG de un datagrama crudo (v2) y contesta COMMAND_ACK.
    fn parse_and_ack(
        frame: &[u8],
        socket: &UdpSocket,
        dst: std::net::SocketAddr,
        last_cmd: &Arc<Mutex<Option<(apm::MavCmd, f32)>>>,
        reply_ack: bool,
    ) {
        if !reply_ack || frame.len() < 43 || frame[0] != 0xFD {
            return;
        }
        let msgid = u32::from_le_bytes([frame[7], frame[8], frame[9], 0]);
        if msgid != 76 {
            return; // COMMAND_LONG
        }
        // Payload v2 empieza en el byte 10 (STX+len+inc+cmp+seq+sys+comp+msg3):
        // 7×f32 (28) + MavCmd (2, LE) + tsys + tcomp + conf (3) = 33 B.
        let p = &frame[10..];
        let cmd_raw = u16::from_le_bytes([p[28], p[29]]);
        let param1 = f32::from_le_bytes([p[0], p[1], p[2], p[3]]);
        let cmd = if cmd_raw == 400 {
            apm::MavCmd::MAV_CMD_COMPONENT_ARM_DISARM
        } else {
            apm::MavCmd::MAV_CMD_NAV_LAND
        };
        *last_cmd.lock().unwrap() = Some((cmd, param1));
        let ack = apm::MavMessage::COMMAND_ACK(apm::COMMAND_ACK_DATA {
            command: cmd,
            result: apm::MavResult::MAV_RESULT_ACCEPTED,
        });
        let header = mavlink::MavHeader {
            system_id: 1,
            component_id: 1,
            sequence: 0,
        };
        send_raw(socket, dst, &header, &ack);
    }

    impl Drop for MockVehicle {
        fn drop(&mut self) {
            self.shutdown.store(true, Ordering::SeqCst);
            if let Some(h) = self.handle.take() {
                let _ = h.join();
            }
        }
    }

    /// El driver ve el HEARTBEAT del mock: telemetría mapeada a Snapshot y link vivo.
    #[test]
    fn mavlink_driver_receives_mock_telemetry() {
        let vehicle = MockVehicle::spawn(true);
        let cfg = test_cfg("telemetry");
        let mut session = MavlinkSession::new(vehicle.endpoint(), cfg);
        session.start();
        // Espera del handshake + primeros frames (benigno en CI lento).
        let deadline = Instant::now() + Duration::from_secs(6);
        let mut live_snapshot = None;
        while Instant::now() < deadline {
            let snap = session.snapshot();
            if snap.stage == Stage::Live && snap.osd.is_some() {
                live_snapshot = Some(snap);
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        let snap = live_snapshot.expect("la sesión debe llegar a LIVE con el mock");
        // Telemetría mapeada con unidades correctas.
        let osd = snap.osd.unwrap();
        assert!((osd.lat - 40.416775).abs() < 1e-4, "lat {}", osd.lat);
        assert!((osd.lon - (-3.703792)).abs() < 1e-4, "lon {}", osd.lon);
        assert!(
            (osd.height_m - 12.345).abs() < 0.01,
            "height {}",
            osd.height_m
        );
        assert!(osd.motor_on, "armed del HEARTBEAT → motor_on");
        assert_eq!(osd.sats, 14);
        assert!(
            (osd.vgz - (-1.0)).abs() < 0.01,
            "vgz NED→cometa {}",
            osd.vgz
        );
        // Batería: 11.8 V, 78 %.
        let batt = snap.batt.expect("batería");
        assert_eq!(batt.voltage_mv, 11_800);
        assert_eq!(batt.soc, 78);
        assert_eq!(batt.current_ma, 12_000);
        // Enlace sano, autoridad de control concedida.
        assert_eq!(snap.authority, Some(LinkState::Granted));
        assert!(snap.rx_packets > 0);
        assert!(snap
            .link_health
            .as_ref()
            .map(|h| h.quality == LinkQuality::Good)
            .unwrap_or(false));
        session.stop();
        // stop marca desconectado y el engine debe haber terminado limpio.
        assert!(!session.is_running());
    }

    /// La cola de comandos llega al engine: el mock responde COMMAND_ACK y el
    /// snapshot lo refleja en fc_ack. (regresión del flujo ARM del driver)
    #[test]
    fn mavlink_driver_command_ack_roundtrip() {
        let vehicle = MockVehicle::spawn(true);
        let cfg = test_cfg("cmd");
        let mut session = MavlinkSession::new(vehicle.endpoint(), cfg);
        session.start();
        // Espera de LIVE para poder encolar.
        let deadline = Instant::now() + Duration::from_secs(6);
        while Instant::now() < deadline {
            if session.snapshot().stage == Stage::Live {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        // Enqueue ARM; el engine lo envía, el mock contesta ACCEPTED.
        session.push(Command::Arm);
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut got = None;
        while Instant::now() < deadline {
            let snap = session.snapshot();
            if let Some((res, _)) = snap.fc_ack {
                got = Some(res);
                break;
            }
            std::thread::sleep(Duration::from_millis(80));
        }
        // MAV_RESULT_ACCEPTED = 0
        assert_eq!(got, Some(0), "ACK del mock debe ser ACCEPTED");
        session.stop();
    }

    /// `fly()` sin vehículo detrás del endpoint: false (sondeo falla limpio).
    #[test]
    fn mavlink_driver_fly_is_false_without_vehicle() {
        let driver = MavlinkDriver::new("udpin:127.0.0.1:53999"); // nadie escucha
        assert!(!driver.fly());
        // Capabilities del plan §4.
        let cap = driver.capabilities();
        assert!(cap.telemetry && cap.sticks && cap.commands);
        assert!(!cap.video_stream && !cap.rth && !cap.recording);
    }

    /// Apagado limpio mientras el vehículo sigue mandando mensajes (sin colgar).
    #[test]
    fn mavlink_driver_stop_while_streaming() {
        let vehicle = MockVehicle::spawn(true);
        let cfg = test_cfg("stop");
        let mut session = MavlinkSession::new(vehicle.endpoint(), cfg);
        session.start();
        std::thread::sleep(Duration::from_millis(400));
        let t0 = Instant::now();
        session.stop();
        assert!(
            t0.elapsed() < Duration::from_secs(2),
            "stop debe ser rápido: {:?}",
            t0.elapsed()
        );
        assert!(!session.is_running());
    }

    /// Modos ArduPilot → etiquetas españolas (VFR HUD chip del HUD).
    #[test]
    fn apm_mode_labels() {
        assert_eq!(ApmMode(0).label(), "ESTABILIZADO");
        assert_eq!(ApmMode(2).label(), "FIJO EN ALT");
        assert_eq!(ApmMode(4).label(), "GUIADO");
        assert_eq!(ApmMode(9).label(), "ATERRIZANDO");
        assert_eq!(ApmMode(6).label(), "VOLVIENDO");
        assert_eq!(ApmMode(16).label(), "POS FIJO");
        assert_eq!(ApmMode(99).label(), "OTRO");
    }
}
