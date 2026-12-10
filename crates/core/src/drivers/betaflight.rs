//! Driver Betaflight/MSP completo (plan sección 3, v0.3.1).
//!
//! Alcance v0.3.1 (mínimo del plan): telemetría básica (attitude, sats, batería),
//! sticks MSP_SET_RAW_RC a 20 Hz y land (throttle sostenido a mínimo). Sin
//! failsafes avanzados: el watchdog corta las peticiones al perder enlace y el
//! FC aplica su propio failsafe; no se envía un desarme al salir si el FC sigue
//! armado (ver el cierre del engine).
//!
//! ARM/DESARM: Betaflight NO tiene comando MSP dedicado a arm; el control
//! companion se hace con MSP_SET_RAW_RC llevando arriba el canal AUX mapeado a
//! ARM (guía oficial "MSP Companion Computer Control"). Los códigos 185/186 que
//! mencionaba el plan son MSP_SET_BEEPER_CONFIG / MSP_SET_TX_INFO (verificado en
//! msp_protocol.h): NO son arm/disarm. Corrección documentada en docs/DRIVERS.md.
//!
//! Transporte: USB serial con `serialport` (VID:PID de FC en [`msp::FC_VID_PIDS`]);
//! codec = parser streaming v1/v2 del crate `msp_protocol` (betaflight_msp.rs),
//! con handshake API_VERSION → FC_VARIANT → FC_VERSION y fallback a v1 si el FC
//! no responde en v2.
//!
//! Banco: el FC físico aún no existe (compra pendiente de José, plan §3 ~30 €
//! Matek F411). Verificación física recogida en docs/DRIVERS.md; mientras, el
//! driver se valida contra un FC mock (betaflight_mock.rs, tests en CI).

#[path = "betaflight_msp.rs"]
pub(crate) mod msp;

use crate::driver::{Capabilities, DriverSession, DroneDriver};
use crate::flight::{apply_deadzone, Battery, LinkState, Osd};
use crate::link_health::{LinkHealth, LinkQuality};
use crate::session::{Controls, LogSink, SessionConfig, Shared, Snapshot, Stage};
use msp::{Cmd, MspPacket};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub use msp::{FcIdentity, SerialCandidate, MSP_BAUD};

// ---------------------------------------------------------------------------
// Constantes del engine
// ---------------------------------------------------------------------------

/// Periodo de lazo del engine (50 ms ⇒ sticks 20 Hz, telemetría repartida).
const ENGINE_TICK_MS: u64 = 50;
/// Watchdog de telemetría (plan §3): sin RX del FC en 500 ms → enlace perdido.
const LINK_LOST_TIMEOUT: Duration = Duration::from_millis(500);
/// Espera de respuesta STATUS tras enviar el AUX de ARM.
const ARM_ACK_TIMEOUT: Duration = Duration::from_millis(300);
/// Reintentos de arm sin confirmación (plan §3: 3).
const ARM_RETRIES: u32 = 3;
/// Canal AUX1 (índice 4 en AETR por defecto) usado para ARM (mapa de banco).
const AUX_ARM_CHANNEL: usize = 4;
/// µs del canal ARM: >1800 arma, <=1000 desarma.
const ARM_US_ON: u16 = 1900;
const ARM_US_OFF: u16 = 1000;

// ---------------------------------------------------------------------------
// Driver (fábrica)
// ---------------------------------------------------------------------------

/// Fábrica del driver Betaflight/MSP.
///
/// `serial` vacío = autodetección de puertos USB con VID:PID de FC; un nombre
/// concreto (COM4, /dev/ttyACM0, …) abre ese puerto solo. Se alimenta del ajuste
/// `betaflight_serial`.
#[derive(Clone, Default)]
pub struct BetaflightDriver {
    pub serial: String,
}

impl BetaflightDriver {
    pub fn new(serial: impl Into<String>) -> Self {
        Self {
            serial: serial.into(),
        }
    }
}

impl DroneDriver for BetaflightDriver {
    fn model(&self) -> &str {
        "betaflight"
    }

    fn display_name(&self) -> &str {
        "Betaflight / MSP"
    }

    fn capabilities(&self) -> Capabilities {
        // Plan sección 3: telemetría básica + sticks + commands (land).
        Capabilities {
            telemetry: true,
            sticks: true,
            commands: true,
            ..Capabilities::default()
        }
    }

    /// Sondeo barato (sondeo no bloqueante ≤3 puertos): hay que ver un puerto FC
    /// que responda al handshake MSP. Sin hardware detrás ⇒ false y la UI
    /// muestra el driver bloqueado para vuelo, como con el stub.
    fn fly(&self) -> bool {
        let ports = msp::list_candidate_ports(&self.serial);
        for cand in ports.iter().take(3) {
            let Ok(mut port) = serialport::new(&cand.name, MSP_BAUD)
                .timeout(msp::IDENT_TIMEOUT)
                .open()
            else {
                continue;
            };
            if msp::identify(port.as_mut()).is_some() {
                return true;
            }
        }
        false
    }

    fn session(&self, cfg: SessionConfig) -> Box<dyn DriverSession> {
        Box::new(BetaflightSession::new(self.serial.clone(), cfg))
    }
}

// ---------------------------------------------------------------------------
// Decoders de payload MSP (offsets del formato Betaflight documentado)
// ---------------------------------------------------------------------------

/// Decoders chiquitos (RAW_GPS no va tipado en el crate y STATUS se parsera
/// tolerante al layout variable del firmware).
mod dec {
    /// MSP_RAW_GPS: fix u8, numsat u8, lat i32, lon i32, alt u16, speed u16.
    #[derive(Debug, Clone, Copy, Default)]
    pub struct RawGps {
        pub fix: u8,
        pub sats: u8,
        pub lat: i32,
        pub lon: i32,
        pub alt_m: u16,
        pub speed_cms: u16,
    }

    pub fn raw_gps(data: &[u8]) -> Option<RawGps> {
        if data.len() < 14 {
            return None;
        }
        Some(RawGps {
            fix: data[0],
            sats: data[1],
            lat: i32::from_le_bytes([data[2], data[3], data[4], data[5]]),
            lon: i32::from_le_bytes([data[6], data[7], data[8], data[9]]),
            alt_m: u16::from_le_bytes([data[10], data[11]]),
            speed_cms: u16::from_le_bytes([data[12], data[13]]),
        })
    }

    /// MSP_ALTITUDE: alt i32 cm, vario i16 cm/s.
    #[derive(Debug, Clone, Copy, Default)]
    pub struct Altitude {
        pub alt_cm: i32,
        pub vario_cms: i16,
    }

    pub fn altitude(data: &[u8]) -> Option<Altitude> {
        if data.len() < 6 {
            return None;
        }
        Some(Altitude {
            alt_cm: i32::from_le_bytes([data[0], data[1], data[2], data[3]]),
            vario_cms: i16::from_le_bytes([data[4], data[5]]),
        })
    }

    /// MSP_STATUS (parcial): cycletime u16, i2c u16, sensors u16, null u16,
    /// flight_mode u32 (la tabula con los BOX IDs): bit 0 = ARM (Betaflight).
    #[derive(Debug, Clone, Copy, Default)]
    pub struct Status {
        pub box_flags: u32,
    }

    pub fn status(data: &[u8]) -> Option<Status> {
        if data.len() < 12 {
            return None;
        }
        Some(Status {
            box_flags: u32::from_le_bytes([data[8], data[9], data[10], data[11]]),
        })
    }

    /// MSP_ATTITUDE: roll i16 decideg, pitch i16 decideg, yaw i16 deg.
    #[derive(Debug, Clone, Copy, Default)]
    pub struct Attitude {
        pub roll_decideg: i16,
        pub pitch_decideg: i16,
        pub yaw_deg: i16,
    }

    pub fn attitude(data: &[u8]) -> Option<Attitude> {
        if data.len() < 6 {
            return None;
        }
        Some(Attitude {
            roll_decideg: i16::from_le_bytes([data[0], data[1]]),
            pitch_decideg: i16::from_le_bytes([data[2], data[3]]),
            yaw_deg: i16::from_le_bytes([data[4], data[5]]),
        })
    }

    /// MSP_ANALOG: vbat u8 (0.1 V), mahDrawn u16, rssi u16, amperage i16 (0.01 A).
    #[derive(Debug, Clone, Copy, Default)]
    #[allow(dead_code)] // mah/rssi se muestran en v0.4+ (BATTERY_STATE)
    pub struct Analog {
        pub vbat_mv: u32,
        pub mah_drawn: u16,
        pub rssi: u16,
        pub amperage_centi_a: i16,
    }

    pub fn analog(data: &[u8]) -> Option<Analog> {
        if data.len() < 7 {
            return None;
        }
        Some(Analog {
            vbat_mv: u32::from(data[0]) * 100,
            mah_drawn: u16::from_le_bytes([data[1], data[2]]),
            rssi: u16::from_le_bytes([data[3], data[4]]),
            amperage_centi_a: i16::from_le_bytes([data[5], data[6]]),
        })
    }
}

/// Telemetría MSP acumulada, mapeada al Snapshot cometa.
#[derive(Debug, Clone, Default)]
struct TeleState {
    identity: Option<FcIdentity>,
    armed: bool,
    last_rx: Option<Instant>,
    attitude: Option<(dec::Attitude, Instant)>,
    gps: Option<(dec::RawGps, Instant)>,
    alt: Option<(dec::Altitude, Instant)>,
    analog: Option<(dec::Analog, Instant)>,
    box_flags: Option<(u32, Instant)>,
}

impl TeleState {
    fn fresh(at: &Instant, now: Instant) -> bool {
        now.duration_since(*at) <= LINK_LOST_TIMEOUT
    }

    fn link_age_s(&self, now: Instant) -> Option<f64> {
        self.last_rx.map(|t| now.duration_since(t).as_secs_f64())
    }

    fn live(&self, now: Instant) -> bool {
        self.identity.is_some()
            && self
                .link_age_s(now)
                .map(|a| a <= LINK_LOST_TIMEOUT.as_secs_f64())
                .unwrap_or(false)
    }

    /// OSD estilo cometa con lo fresco (sin celda a celda: eso llega con
    /// MSP BATTERY_STATE en v0.4+).
    fn to_osd(&self, now: Instant) -> Option<Osd> {
        // La actitud manda (llega siempre con el polling a 20 Hz).
        let (att, att_at) = self
            .attitude
            .as_ref()
            .filter(|(_, a)| Self::fresh(a, now))?;
        let gps = self.gps.as_ref().filter(|(_, a)| Self::fresh(a, now));
        let alt = self.alt.as_ref().filter(|(_, a)| Self::fresh(a, now));
        let analog = self.analog.as_ref().filter(|(_, a)| Self::fresh(a, now));
        let _ = att_at;
        let sats = gps.map(|(g, _)| g.sats).unwrap_or(0);
        let fix_ok = gps.map(|(g, _)| g.fix >= 2).unwrap_or(false);
        let height_m = match alt {
            Some((a, _)) => a.alt_cm as f64 / 100.0,
            None => gps.map(|(g, _)| g.alt_m as f64).unwrap_or(0.0),
        };
        Some(Osd {
            lat: gps.map(|(g, _)| g.lat as f64 / 1e7).unwrap_or(0.0),
            lon: gps.map(|(g, _)| g.lon as f64 / 1e7).unwrap_or(0.0),
            flyc_state: self.box_flags.map(|(f, _)| f).unwrap_or(0) as u8,
            latest_cmd: 0,
            on_ground: !self.armed,
            in_air: self.armed,
            motor_on: self.armed,
            usonic_on: false,
            gohome_state: 0,
            mvo_used: false,
            batt_req_land: analog.map(|(a, _)| a.vbat_mv < 6_600).unwrap_or(false),
            gps_used: fix_ok,
            gps_level: sats.min(15),
            start_fail_reason: 0,
            start_fail_happened: false,
            height_m,
            vgx: gps.map(|(g, _)| g.speed_cms as f64 / 100.0).unwrap_or(0.0),
            vgy: 0.0,
            vgz: alt.map(|(a, _)| a.vario_cms as f64 / 100.0).unwrap_or(0.0),
            pitch: att.pitch_decideg as f64 / 10.0,
            roll: att.roll_decideg as f64 / 10.0,
            yaw: att.yaw_deg as f64,
            sats,
            ultrasonic_m: None,
            gohome_landing_reason: None,
            bat_alarm1_pct: None,
            bat_alarm2_pct: None,
        })
    }

    /// Batería MSP_ANALOG: vbat en 0.1 V, consumo en 0.01 A. Sin % SOC ni
    /// celdas (MSP_Analog no los da; BATTERY_STATE es v0.4+).
    fn batt(&self, now: Instant) -> Option<Battery> {
        let (a, at) = self.analog.as_ref()?;
        if !Self::fresh(at, now) {
            return None;
        }
        Some(Battery {
            voltage_mv: a.vbat_mv,
            current_ma: a.amperage_centi_a as i32 * 10,
            full_mah: 0,
            remain_mah: 0,
            temp_raw: 0,
            cells: 0,
            soc: 0,
        })
    }
}

// ---------------------------------------------------------------------------
// Sesión
// ---------------------------------------------------------------------------

/// Cola de comandos UI → engine.
type PendingQueue = Arc<Mutex<VecDeque<Command>>>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    /// Armar: canal AUX ARM arriba (reintentos 3× sin confirmación STATUS).
    Arm,
    /// Desarmar: throttle abajo + AUX ARM abajo.
    Disarm,
    /// Aterrizar: throttle sostenido a mínimo.
    Land,
}

/// Sesión Betaflight: hilo propio con `Shared` (mismo contrato que el Neo y el
/// driver MAVLink; la UI no sabe la diferencia).
pub struct BetaflightSession {
    shared: Arc<Shared>,
    stop: Arc<AtomicBool>,
    serial: String,
    cfg: SessionConfig,
    pending: PendingQueue,
    handle: Option<std::thread::JoinHandle<()>>,
    tx_packets: Arc<AtomicU64>,
    rx_packets: Arc<AtomicU64>,
}

impl BetaflightSession {
    pub fn new(serial: String, cfg: SessionConfig) -> Self {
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
            method: "msp".into(),
            ..Default::default()
        };
        snap.status_text = "Desconectado".into();
        let shared = Arc::new(Shared {
            controls: Mutex::new(controls),
            snapshot: Mutex::new(snap),
            log: cfg.log.clone(),
            gamepad: cfg.gamepad.clone(),
            keyboard: Arc::new(Mutex::new([0.0; 5])),
            // Sin vídeo MSP en v0.3.1 (HEVC en vivo es del driver Neo): worker
            // nulo para conservar la forma exacta de `Shared`.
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
            serial,
            cfg,
            pending: Arc::new(Mutex::new(VecDeque::new())),
            handle: None,
            tx_packets: Arc::new(AtomicU64::new(0)),
            rx_packets: Arc::new(AtomicU64::new(0)),
        }
    }

    /// Encola un comando (thread-safe, callable desde la UI).
    pub fn push(&self, cmd: Command) {
        self.pending.lock().unwrap().push_back(cmd);
        self.shared
            .log
            .info(&format!("[msp] comando {cmd:?} encolado"));
    }

    /// Despegue: valida los gates cometa (dry, telemetría, batería, GPS) y arma.
    fn request_takeoff_inner(&self) -> bool {
        let snap = self.snapshot();
        let mut refusal = if snap.dry {
            Some("SEGURO activo: quítalo para despegar".to_string())
        } else if !snap.control_ready() {
            Some("Despegue bloqueado: sin telemetría MSP fresca".to_string())
        } else if let Some(b) = &snap.batt {
            let soc_limit = self.shared.controls.lock().unwrap().batt_land_soc;
            if b.soc > 0 && b.soc <= soc_limit {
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
        self.push(Command::Arm);
        true
    }
}

impl DriverSession for BetaflightSession {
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
            "[msp] sesión abierta en puerto '{}' (dry={})",
            if self.serial.is_empty() {
                "auto"
            } else {
                &self.serial
            },
            self.cfg.dry
        ));
        let shared = self.shared.clone();
        let stop = self.stop.clone();
        let serial = self.serial.clone();
        let pending = self.pending.clone();
        let tx = self.tx_packets.clone();
        let rx = self.rx_packets.clone();
        self.handle = Some(
            std::thread::Builder::new()
                .name("cometa-betaflight".into())
                .spawn(move || run_engine(shared, stop, serial, pending, tx, rx))
                .expect("spawn betaflight thread"),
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

    fn request_takeoff(&self) -> bool {
        self.request_takeoff_inner()
    }

    /// Aterrizar: throttle sostenido a mínimo.
    fn request_land(&self) {
        self.push(Command::Land);
    }
}

// ---------------------------------------------------------------------------
// Hilo del engine
// ---------------------------------------------------------------------------

fn run_engine(
    shared: Arc<Shared>,
    stop: Arc<AtomicBool>,
    serial_pref: String,
    pending: PendingQueue,
    tx_packets: Arc<AtomicU64>,
    rx_packets: Arc<AtomicU64>,
) {
    let log: &LogSink = &shared.log;
    {
        let mut s = shared.snapshot.lock().unwrap();
        s.stage = Stage::Connecting;
        s.status_text = "Buscando puerto USB del FC…".into();
    }
    // 1. Enumerar puertos y abrir con handshake.
    let candidates = msp::list_candidate_ports(&serial_pref);
    if candidates.is_empty() {
        let msg = if serial_pref.is_empty() {
            "sin puerto USB con VID:PID de FC Betaflight".to_string()
        } else {
            format!("puerto '{serial_pref}' no disponible (¿desconectado?)")
        };
        let mut s = shared.snapshot.lock().unwrap();
        s.stage = Stage::Error;
        s.error = msg.clone();
        s.status_text = format!("Error MSP: {msg}");
        log.info(&format!("[error] MSP no conecta: {msg}"));
        return;
    }
    let mut opened: Option<(Box<dyn serialport::SerialPort>, FcIdentity)> = None;
    for cand in candidates.iter().take(3) {
        log.info(&format!(
            "[msp] probando {} (VID {:04X} PID {:04X})",
            cand.name, cand.vid, cand.pid
        ));
        let Ok(mut p) = serialport::new(&cand.name, MSP_BAUD)
            .timeout(Duration::from_millis(10))
            .open()
        else {
            log.info(&format!("[msp] {} no se abre", cand.name));
            continue;
        };
        match msp::identify(p.as_mut()) {
            Some(id) => {
                log.info(&format!(
                    "[msp] FC: {} API {}.{} FC {:?} (MSP v{})",
                    id.variant,
                    id.api_version.0,
                    id.api_version.1,
                    id.fc_version,
                    if id.is_v2 { "2" } else { "1" }
                ));
                opened = Some((p, id));
                break;
            }
            None => log.info(&format!("[msp] {} sin respuesta al handshake", cand.name)),
        }
    }
    let Some((mut port, identity)) = opened else {
        let mut s = shared.snapshot.lock().unwrap();
        s.stage = Stage::Error;
        s.error = "ningún puerto respondió al handshake MSP".into();
        s.status_text = "Error MSP: FC no responde".into();
        log.info("[error] MSP: ninguno de los puertos respondió al handshake");
        return;
    };
    let is_v2 = identity.is_v2;
    {
        let mut s = shared.snapshot.lock().unwrap();
        s.stage = Stage::Live;
        s.authority = Some(LinkState::Granted);
        s.status_text = format!(
            "Betaflight {} · API {}.{} · MSP v{}",
            identity.variant,
            identity.api_version.0,
            identity.api_version.1,
            if is_v2 { "2" } else { "1" }
        );
    }
    let mut tele = TeleState {
        identity: Some(identity),
        ..Default::default()
    };
    let session_t0 = Instant::now();
    let mut last_tick = Instant::now();
    let mut land_hold = false;
    // El parser vive FUERA del bucle: si se recreaba en cada vuelta, una trama
    // partida entre dos read() se perdía y el siguiente byte se interpretaba
    // como inicio de trama.
    let mut parser = msp::MspParser::from_fc();

    while !stop.load(Ordering::SeqCst) {
        let now = Instant::now();

        // --- RX: drain no bloqueante del buffer del puerto (timeout serial 10 ms)
        {
            let mut buf = [0u8; 256];
            loop {
                match port.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        rx_packets.fetch_add(1, Ordering::Relaxed);
                        tele.last_rx = Some(now);
                        for &b in &buf[..n] {
                            if let Ok(Some(pkt)) = parser.parse(b) {
                                ingest(&mut tele, pkt, now);
                            }
                        }
                    }
                }
            }
        }

        // --- Tick 20 Hz: telemetría repartida + sticks -------------------------
        if tele.live(now) && now.duration_since(last_tick).as_millis() >= ENGINE_TICK_MS as u128 {
            last_tick = now;
            // Round-robin de telemetría (1 petición/tick: MSP es request-
            // response y no se ahoga al FC).
            let poll = match (session_t0.elapsed().as_millis() / ENGINE_TICK_MS as u128) % 5 {
                0 => Cmd::MSP_ATTITUDE,
                1 => Cmd::MSP_RAW_GPS,
                2 => Cmd::MSP_ALTITUDE,
                3 => Cmd::MSP_ANALOG,
                _ => Cmd::MSP_STATUS,
            };
            if msp::send_versioned(port.as_mut(), poll, &[], is_v2).is_ok() {
                tx_packets.fetch_add(1, Ordering::Relaxed);
            }
            // Sticks gamepad/teclado → MSP_SET_RAW_RC en µs AETR.
            let pad = shared.gamepad.read_full();
            let keys = *shared.keyboard.lock().unwrap();
            let (lx, ly, rx_ax, ry) = match pad {
                Some(p) => (p.lx, p.ly, p.rx, p.ry),
                None => (keys[0], keys[1], keys[2], keys[3]),
            };
            let armed = tele.armed;
            let c = shared.controls.lock().unwrap();
            let chans = stick_channels(
                lx,
                ly,
                rx_ax,
                ry,
                c.base_gain,
                c.sport_mode,
                c.deadzone,
                c.invert,
                land_hold,
                c.dry,
                armed,
            );
            drop(c);
            let mut payload = Vec::with_capacity(8);
            for ch in chans {
                payload.extend_from_slice(&ch.to_le_bytes());
            }
            if msp::send_versioned(port.as_mut(), Cmd::MSP_SET_RAW_RC, &payload, is_v2).is_ok() {
                tx_packets.fetch_add(1, Ordering::Relaxed);
                let mut s = shared.snapshot.lock().unwrap();
                // last_sticks es AETR (4); el AUX de ARM no es un stick.
                s.last_sticks.copy_from_slice(&chans[..4]);
            }
        }

        // --- Watchdog de enlace (plan §3, 500 ms) ------------------------------
        if tele.identity.is_some() && !tele.live(now) {
            let mut s = shared.snapshot.lock().unwrap();
            if s.stage == Stage::Live {
                s.stage = Stage::Connecting;
                s.authority = None;
                s.status_text = "ENLACE PERDIDO: el FC no responde (watchdog 500 ms)".into();
            }
            land_hold = false; // corta el LAND si el enlace murió
        }

        // --- Comandos pendientes -----------------------------------------------
        while let Some(cmd) = pending.lock().unwrap().pop_front() {
            match cmd {
                Command::Arm => arm_via_aux(port.as_mut(), is_v2, &shared, &tx_packets),
                Command::Disarm => {
                    disarm_via_aux(port.as_mut(), is_v2, &shared, &tx_packets);
                    land_hold = false;
                }
                Command::Land => {
                    land_hold = true;
                    log.info("[msp] LAND: throttle sostenido a mínimo hasta tocar");
                }
            }
        }

        // --- Snapshot -----------------------------------------------------------
        publish(&shared, &tele, &tx_packets, &rx_packets, now, session_t0);
        std::thread::sleep(Duration::from_millis(5));
    }

    // Shutdown: solo desarmar si el FC ya está desarmado/en tierra. Desarmar al
    // salir con el FC armado cortaría motores en pleno vuelo.
    let safe = disarm_is_safe(shared.snapshot.lock().unwrap().osd.as_ref());
    if safe {
        let _ = disarm_via_aux(port.as_mut(), is_v2, &shared, &tx_packets);
    } else {
        shared
            .log
            .info("[msp] salida sin desarme: el FC conserva su failsafe");
    }
    shared.log.info("[msp] engine parado");
}

/// Canales AETR en µs. En land: throttle al mínimo. En dry: neutros (banca).
#[allow(clippy::too_many_arguments)]
fn stick_channels(
    lx: f64,
    ly: f64,
    rx_ax: f64,
    ry: f64,
    gain: f64,
    sport_mode: bool,
    deadzone: f64,
    invert: [bool; 4],
    land_hold: bool,
    dry: bool,
    armed_aux: bool,
) -> [u16; 5] {
    if dry {
        // SEGURO: sticks neutros y el AUX de ARM abajo (nunca mitad de tabla).
        let mut out = [0u16; 5];
        out[..4].copy_from_slice(&msp::US_NEUTRAL_STICKS);
        out[4] = ARM_US_OFF;
        return out;
    }
    let g = if sport_mode { 1.0 } else { gain };
    // El throttle no se escala con el gain de actitud (igual que el Neo):
    // 0.6 de ganancia no debe acortar el recorrido del gas.
    let throttle = if land_hold {
        msp::US_MIN
    } else {
        msp::us_axis(apply_deadzone(ly, deadzone))
    };
    let yaw = msp::us_axis(apply_deadzone(lx, deadzone) * g);
    let roll = msp::us_axis(apply_deadzone(rx_ax, deadzone) * g);
    let pitch = msp::us_axis(apply_deadzone(ry, deadzone) * g);
    let reflect = |v: u16| 2 * msp::US_CENTER - v; // espejo alrededor de 1500
    [
        if invert[0] { reflect(roll) } else { roll },
        if invert[1] { reflect(pitch) } else { pitch },
        if invert[2] {
            reflect(throttle)
        } else {
            throttle
        },
        if invert[3] { reflect(yaw) } else { yaw },
        // 5º canal = AUX1 de ARM. Sin él, Betaflight lo rellena a 1500 y el
        // dron se desarma a los pocos ms de armar.
        if armed_aux { ARM_US_ON } else { ARM_US_OFF },
    ]
}

/// Arma con el canal AUX ARM arriba y verifica con MSP_STATUS (bit 0 = ARM).
/// Sin respuesta en ARM_ACK_TIMEOUT → reintento hasta 3 (plan §3).
fn arm_via_aux(
    port: &mut dyn serialport::SerialPort,
    is_v2: bool,
    shared: &Arc<Shared>,
    tx: &Arc<AtomicU64>,
) {
    let log = &shared.log;
    for attempt in 1..=ARM_RETRIES {
        // AETR neutros con throttle ABAJO (el FC rechaza el arm si el throttle
        // supera mincheck) + AUX1 (índice 4) arriba. Betaflight rellena el
        // resto de canales que no llegan.
        let mut payload = Vec::with_capacity(10);
        for ch in msp::US_NEUTRAL_STICKS {
            payload.extend_from_slice(&ch.to_le_bytes());
        }
        payload.extend_from_slice(&ARM_US_ON.to_le_bytes());
        if msp::send_versioned(port, Cmd::MSP_SET_RAW_RC, &payload, is_v2).is_ok() {
            tx.fetch_add(1, Ordering::Relaxed);
        }
        std::thread::sleep(Duration::from_millis(40));
        if msp::send_versioned(port, Cmd::MSP_STATUS, &[], is_v2).is_ok() {
            tx.fetch_add(1, Ordering::Relaxed);
            match msp::read_response(port, Cmd::MSP_STATUS as u16, ARM_ACK_TIMEOUT) {
                Some(pkt)
                    if dec::status(pkt.data.as_slice())
                        .map(|s| s.box_flags & 1 == 1)
                        .unwrap_or(false) =>
                {
                    log.info("[msp] ARMADO (AUX ARM arriba, STATUS confirma bit ARM)");
                    return;
                }
                Some(pkt) => {
                    let flags = dec::status(pkt.data.as_slice())
                        .map(|s| s.box_flags)
                        .unwrap_or(0);
                    log.info(&format!(
                        "[msp] intento {attempt}/{ARM_RETRIES}: AUX enviado, FC no armado (flags {flags:08X})"
                    ));
                }
                None => log.info(&format!(
                    "[msp] intento {attempt}/{ARM_RETRIES}: sin respuesta STATUS en {ARM_ACK_TIMEOUT:?}"
                )),
            }
        }
        std::thread::sleep(Duration::from_millis(40));
    }
    let mut s = shared.snapshot.lock().unwrap();
    s.status_text = "ARM fallido: sin confirmación del FC tras 3 intentos".into();
    log.info(
        "[error] msp: arm no confirmado (¿canal AUX ARM mapeado en el FC? ¿feature RX_MSP activo?)",
    );
}

/// Desarmar: throttle abajo + AUX ARM abajo. También en el shutdown del engine.
/// ¿Se puede desarmar al cerrar? Solo sin motores en marcha. Sin OSD
/// (telemetría nunca recibida) tampoco: ante la duda no se manda un disarm.
fn disarm_is_safe(osd: Option<&Osd>) -> bool {
    osd.map(|o| !o.motors_running()).unwrap_or(false)
}

fn disarm_via_aux(
    port: &mut dyn serialport::SerialPort,
    is_v2: bool,
    shared: &Arc<Shared>,
    tx: &Arc<AtomicU64>,
) -> bool {
    let mut payload = Vec::with_capacity(10);
    for _ in 0..AUX_ARM_CHANNEL {
        payload.extend_from_slice(&msp::US_CENTER.to_le_bytes());
    }
    payload.extend_from_slice(&ARM_US_OFF.to_le_bytes()); // AUX1 abajo = disarm
    if msp::send_versioned(port, Cmd::MSP_SET_RAW_RC, &payload, is_v2).is_ok() {
        tx.fetch_add(1, Ordering::Relaxed);
        shared
            .log
            .info("[msp] DESARMADO (throttle abajo + AUX ARM abajo)");
        true
    } else {
        false
    }
}

/// Ingesta de un paquete MSP del FC → TeleState.
fn ingest(tele: &mut TeleState, pkt: MspPacket, now: Instant) {
    tele.last_rx = Some(now);
    match pkt.cmd {
        c if c == Cmd::MSP_ATTITUDE as u16 => {
            if let Some(a) = dec::attitude(pkt.data.as_slice()) {
                tele.attitude = Some((a, now));
            }
        }
        c if c == Cmd::MSP_RAW_GPS as u16 => {
            if let Some(g) = dec::raw_gps(pkt.data.as_slice()) {
                tele.gps = Some((g, now));
            }
        }
        c if c == Cmd::MSP_ALTITUDE as u16 => {
            if let Some(a) = dec::altitude(pkt.data.as_slice()) {
                tele.alt = Some((a, now));
            }
        }
        c if c == Cmd::MSP_ANALOG as u16 => {
            if let Some(a) = dec::analog(pkt.data.as_slice()) {
                tele.analog = Some((a, now));
            }
        }
        c if c == Cmd::MSP_STATUS as u16 => {
            if let Some(st) = dec::status(pkt.data.as_slice()) {
                tele.box_flags = Some((st.box_flags, now));
                tele.armed = st.box_flags & 1 == 1;
            }
        }
        _ => {} // el resto, v0.4+
    }
}

/// Publica el Snapshot (mismo espíritu que el driver MAVLink).
fn publish(
    shared: &Arc<Shared>,
    tele: &TeleState,
    tx_packets: &Arc<AtomicU64>,
    rx_packets: &Arc<AtomicU64>,
    now: Instant,
    session_t0: Instant,
) {
    let osd = tele.to_osd(now);
    let batt = tele.batt(now);
    let link_age = tele.link_age_s(now);
    let link_health = LinkHealth {
        quality: match link_age {
            None => LinkQuality::Unknown,
            Some(age) if age > 0.5 => LinkQuality::Poor,
            Some(age) if age > 0.25 => LinkQuality::Fair,
            Some(_) => LinkQuality::Good,
        },
        age_s: link_age,
        stat_hz: None,
        stat_gap_ms: None,
        video_packets: 0,
        video_dropped: 0,
        queue_drops: 0,
        retransmits: 0,
        dropped_tx: 0,
        video_stall_s: None,
        keyframe_age_s: None,
    };
    let mut s = shared.snapshot.lock().unwrap();
    if tele.live(now) {
        s.stage = Stage::Live;
        s.authority = Some(LinkState::Granted);
        // `control_ready()` exige serial_hex no vacío (era una condición del
        // Neo): sin esto DESPEGAR se rechazaba siempre en un FC MSP. Se publica
        // la variante de la controladora como identidad legible.
        if s.serial_hex.is_empty() {
            if let Some(id) = &tele.identity {
                s.serial_hex = id.variant.clone();
            }
        }
    }
    s.osd = osd;
    s.osd_age_s = tele
        .attitude
        .as_ref()
        .map(|(_, at)| now.duration_since(*at).as_secs_f64());
    s.batt = batt;
    s.tx_packets = tx_packets.load(Ordering::Relaxed);
    s.rx_packets = rx_packets.load(Ordering::Relaxed);
    s.link_age_s = link_age;
    s.session_age_s = Some(now.duration_since(session_t0).as_secs_f64());
    s.link_health = Some(link_health);
}

// ---------------------------------------------------------------------------
// Tests: FC mock por UDP (betaflight_mock.rs) — sin hardware, corre en CI
// ---------------------------------------------------------------------------

#[cfg(test)]
#[path = "betaflight_mock.rs"]
mod tests;

#[cfg(test)]
mod disarm_tests {
    use super::*;

    /// Al cerrar con el FC armado NO se manda disarm: cortaría motores en el
    /// aire. Es la diferencia entre cerrar la app y matar un vuelo.
    #[test]
    fn never_disarms_while_flying() {
        let mut osd = crate::flight::decode_osd(&[0u8; 39]).expect("39 bytes válidos");
        osd.motor_on = true;
        assert!(!disarm_is_safe(Some(&osd)), "armado: no desarmar");

        osd.motor_on = false;
        osd.in_air = false;
        assert!(disarm_is_safe(Some(&osd)), "en tierra: se puede desarmar");

        // Sin telemetría no se asume nada.
        assert!(!disarm_is_safe(None));
    }
}
