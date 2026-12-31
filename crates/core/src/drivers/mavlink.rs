//! Telemetría MAVLink 2 y transferencia de misiones en tierra por UDP.
//! La primera baliza de autopiloto fija dirección, sistema y componente hasta
//! desconectar. Este aislamiento no autentica el equipo. La aplicación mantiene
//! SEGURO activo. El camino de mando se comprueba solo con pares sintéticos.
//!
//! DroneBridge no es el vehículo: su baliza (`MAV_TYPE_ONBOARD_CONTROLLER`,
//! `MAV_AUTOPILOT_INVALID`, componente 68) no abre el mando. El preset de ese
//! puente es `udpout:<ip>:14550`. No hay transporte serie.

use crate::driver::{Capabilities, DriverSession, DroneDriver};
use crate::drivers::betaflight;
use crate::flight::{Battery, HomePoint, LinkState, Osd};
use crate::link_health::{LinkHealth, LinkQuality};
use crate::session::{Controls, LogSink, PreflightHold, SessionConfig, Shared, Snapshot, Stage};
use crate::settings::InputSource;
use crate::telemetry::{distance_to_home_m, horizontal_speed_ms, vertical_speed_ms};
use mavlink::dialects::ardupilotmega as apm;
use mavlink::{MavlinkReader, MavlinkVersion, Message};
use std::collections::VecDeque;
use std::io;
use std::net::{SocketAddr, ToSocketAddrs, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Periodo del lazo del engine (20 Hz: sticks y refresco de snapshot).
const ENGINE_TICK_MS: u64 = 50;
/// Sin telemetría en este umbral → enlace perdido (mismo espíritu que el Neo).
const LINK_LOST_TIMEOUT_S: f64 = 4.0;
/// Timeout al esperar COMMAND_ACK.
const COMMAND_ACK_TIMEOUT: Duration = Duration::from_secs(3);
/// Timeout total de subida de misión (MISSION_COUNT → MISSION_ACK).
const MISSION_UPLOAD_TIMEOUT: Duration = Duration::from_secs(10);
/// Land and Disarm are resent at this cadence until the autopilot accepts them
/// or the telemetry shows the result.
const SAFETY_RETRY_INTERVAL: Duration = Duration::from_secs(1);
/// Sends of one Land/Disarm order (the first plus four retries, about 5 s).
const SAFETY_MAX_SENDS: u8 = 5;
/// How long a Land/Disarm order may wait for a live link or a free slot.
const SAFETY_ORDER_TTL: Duration = Duration::from_secs(10);
/// ArduPilot only arms with the throttle down, and a centred stick sends it halfway:
/// time for it to notice.
const THROTTLE_DOWN: Duration = Duration::from_millis(500);
/// ArduPilot keeps the motors still for 2 s once armed. In Loiter it accepts a takeoff
/// ordered before that and never leaves the ground.
const ARMING_DELAY: Duration = Duration::from_millis(2500);
/// From an accepted takeoff to being in the air.
const LIFT_TIMEOUT: Duration = Duration::from_secs(10);
/// The autopilot says why right after refusing.
const REASON_WAIT: Duration = Duration::from_secs(1);
/// PX4 gives the drone back to a pilot who moves the sticks, and it stops landing: time for
/// the ones just centred to look still.
const STICKS_REST: Duration = Duration::from_millis(500);
/// System id del cockpit (GCS convencional: 255).
const GCS_SYSID: u8 = 255;
const GCS_COMPONENT: u8 = 190; // MAV_COMP_ID_MISSIONPLANNER
/// Escala del protocolo MANUAL_CONTROL.
const MC_AXIS_MAX: f64 = 1000.0;
/// Mantener los ejes dentro de este margen antes de abrir mando, armado o despegue.
const NEUTRAL_HOLD: Duration = Duration::from_millis(250);
const NEUTRAL_AXIS: f64 = 0.25;
/// `MAV_COMP_ID_AUTOPILOT1`. Único componente cuyo ACK vale si hay puente.
const AUTOPILOT_COMPONENT: u8 = 1;
/// Componente del heartbeat de DroneBridge (no es el autopiloto).
const DRONEBRIDGE_COMPONENT: u8 = 68;
/// Puerto UDP que DroneBridge abre para el GCS.
pub const DRONEBRIDGE_UDP_PORT: u16 = 14550;
/// `MAV_CMD_COMPONENT_ARM_DISARM` param2. Nunca se emite: es force-arm.
const FORCE_ARM_MAGIC: f32 = 21196.0;
/// Altitud relativa del `MAV_CMD_NAV_TAKEOFF`. La app se la dice al piloto (`do_takeoff`).
const TAKEOFF_ALT_M: f32 = 2.0;
/// `MAV_STATE_STANDBY`. La cabina lo lee en `Osd.latest_cmd` de este driver.
pub const MAV_STATE_STANDBY: u8 = apm::MavState::MAV_STATE_STANDBY as u8;

/// La valla (`MAV_MISSION_TYPE_FENCE` = 1) queda fuera de 1.6.
/// Este binario usa `mavlink` 0.21 sin `mav2-message-extensions`: `MISSION_COUNT`,
/// `MISSION_ITEM_INT` y `MISSION_ACK` no llevan `mission_type` ni `opaque_id`.
/// El CRC extra de COUNT sigue siendo 221 porque esas extensiones no entran en
/// el CRC. Sin poder escribir el tipo 1 y sin relectura en SITL de ArduPilot y
/// PX4, no se sube una valla a medias.
pub const FENCE_UPLOAD_IN_1_6: bool = false;

/// Hechos de la única puerta de subida. La UI y el engine llaman a la misma función.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MissionUploadFacts {
    pub session_live: bool,
    pub armed: bool,
    pub standby: bool,
    pub on_ground: bool,
    pub in_air: bool,
}

/// Sesión MAVLink viva, vehículo desarmado, `STANDBY` y en tierra.
pub fn mission_upload_allowed(facts: MissionUploadFacts) -> bool {
    facts.session_live && !facts.armed && facts.standby && facts.on_ground && !facts.in_air
}

/// Lee la puerta desde el snapshot publicado. `latest_cmd` es `MAV_STATE` aquí.
pub fn mission_upload_facts(
    session_live: bool,
    osd: Option<&crate::flight::Osd>,
) -> MissionUploadFacts {
    MissionUploadFacts {
        session_live,
        armed: osd.is_some_and(|o| o.motor_on),
        standby: osd.is_some_and(|o| o.latest_cmd == MAV_STATE_STANDBY),
        on_ground: osd.is_some_and(|o| o.on_ground),
        in_air: osd.is_some_and(|o| o.in_air),
    }
}

/// IDs MAVLink que Cometa puede emitir. Cualquier otro se rechaza en `Wire::send`.
const OUTBOUND_IDS: [u32; 7] = [
    0,  // HEARTBEAT
    20, // PARAM_REQUEST_READ
    21, // PARAM_REQUEST_LIST
    44, // MISSION_COUNT
    69, // MANUAL_CONTROL
    73, // MISSION_ITEM_INT
    76, // COMMAND_LONG
];

/// Telemetry the cockpit lives on: message and period in µs. ArduPilot sends none of
/// it until a station asks (its `SRx_*` rates are 0), only its heartbeat.
const STREAMS: [(u32, u32); 6] = [
    (30, 100_000),    // ATTITUDE
    (33, 200_000),    // GLOBAL_POSITION_INT
    (1, 1_000_000),   // SYS_STATUS
    (24, 1_000_000),  // GPS_RAW_INT
    (245, 1_000_000), // EXTENDED_SYS_STATE
    (242, 5_000_000), // HOME_POSITION
];
/// How long a new link is only listened to, and then how often it is asked again.
const STREAMS_FIRST: Duration = Duration::from_secs(2);
const STREAMS_RETRY: Duration = Duration::from_secs(5);

/// Preset DroneBridge: el puente exige que el GCS transmita primero.
/// `ip` es el host, sin esquema. `serial:` no forma parte de este driver.
pub fn dronebridge_preset(ip: &str) -> String {
    format!("udpout:{ip}:{DRONEBRIDGE_UDP_PORT}")
}

/// Modes that are a manoeuvre, by the name the pilot reads.
const TAKING_OFF: &str = "Despegando";
const FOLLOWING: &str = "Siguiendo el plan";
const RETURNING: &str = "Volviendo a casa";
const LANDING: &str = "Aterrizando";
/// The two where ArduPilot takes off when it is told to.
const GUIDED: &str = "Guiado";
const HOLDING: &str = "Posición fija";

/// Flight mode of an ArduPilot copter (`ArduCopter/mode.h`).
fn copter_mode(custom_mode: u32) -> Option<&'static str> {
    Some(match custom_mode {
        0 => "Estabilizado",
        1 => "Acro",
        2 => "Altura fija",
        3 => FOLLOWING,
        4 | 20 => GUIDED,
        5 | 16 => HOLDING,
        6 | 21 | 27 => RETURNING,
        9 => LANDING,
        _ => return None,
    })
}

/// Flight mode of PX4 (`px4_custom_mode.h`): main mode in the third byte, AUTO sub
/// mode in the fourth.
fn px4_mode(custom_mode: u32) -> Option<&'static str> {
    Some(match (custom_mode >> 16 & 0xFF, custom_mode >> 24) {
        (1, _) => "Manual",
        (2, _) => "Altura fija",
        (3, _) | (4, 3) => HOLDING,
        (4, 2) => TAKING_OFF,
        (4, 4) => FOLLOWING,
        (4, 5) => RETURNING,
        (4, 6) => LANDING,
        (5, _) => "Acro",
        (6, _) => "Offboard",
        (7, _) => "Estabilizado",
        _ => return None,
    })
}

/// Un enlace UDP puede agrupar varios vehículos a través de un router.
/// Fijar también el origen UDP impide que un datagrama ajeno cambie el
/// destino de las respuestas aunque use los mismos identificadores.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Peer {
    addr: SocketAddr,
    system: u8,
    component: u8,
}

impl Peer {
    fn from_frame(addr: SocketAddr, frame: &mavlink::MAVLinkMessageRaw) -> Option<Self> {
        let system = u8::try_from(frame.system_id()).ok()?;
        let component = frame.component_id();
        (system != 0 && system != GCS_SYSID && component != 0).then_some(Self {
            addr,
            system,
            component,
        })
    }
}

fn vehicle_heartbeat(hb: &apm::HEARTBEAT_DATA) -> bool {
    hb.mavtype != apm::MavType::MAV_TYPE_GCS
        && matches!(
            hb.autopilot,
            apm::MavAutopilot::MAV_AUTOPILOT_ARDUPILOTMEGA
                | apm::MavAutopilot::MAV_AUTOPILOT_PX4
                | apm::MavAutopilot::MAV_AUTOPILOT_GENERIC
        )
}

/// DroneBridge anuncia el puente, no el vehículo. No fija el peer ni renueva el enlace.
fn bridge_heartbeat(component: u8, hb: &apm::HEARTBEAT_DATA) -> bool {
    component == DRONEBRIDGE_COMPONENT
        && hb.mavtype == apm::MavType::MAV_TYPE_ONBOARD_CONTROLLER
        && hb.autopilot == apm::MavAutopilot::MAV_AUTOPILOT_INVALID
}

/// Sin puente se acepta el ACK del componente ya fijado. Con puente, solo el autopiloto.
fn command_ack_trusted(bridge_seen: bool, component: u8, pinned: Option<u8>) -> bool {
    if component == 0 || component == DRONEBRIDGE_COMPONENT {
        return false;
    }
    if bridge_seen {
        return component == AUTOPILOT_COMPONENT;
    }
    pinned == Some(component)
}

/// Status while the vehicle only sends MAVLink 1: PX4 does until it hears a station
/// and ArduPilot when it is told to.
pub const OLD_PROTOCOL: &str = "El vehículo habla MAVLink 1";

/// Telemetría MAVLink acumulada, mapeada al Snapshot.
#[derive(Debug, Clone, Default)]
struct TeleState {
    peer: Option<Peer>,
    heartbeat: Option<Instant>,
    /// Last message of any kind. It outlives the link: how long the silence lasts.
    heard: Option<Instant>,
    armed: bool,
    custom_mode: u32,
    custom_mode_enabled: bool,
    system_status: u8,
    att: Option<(apm::ATTITUDE_DATA, Instant)>,
    pos: Option<(apm::GLOBAL_POSITION_INT_DATA, Instant)>,
    sys: Option<(apm::SYS_STATUS_DATA, Instant)>,
    gps: Option<(apm::GPS_RAW_INT_DATA, Instant)>,
    home: Option<(HomePoint, Instant)>,
    ack: Option<(apm::MavCmd, apm::MavResult, Instant)>,
    /// What it is saying.
    text: Text,
    /// The autopilot's last warning, in its own words.
    warning: Option<(String, Instant)>,
    /// Presencia del puente. No sustituye al heartbeat del vehículo.
    bridge_at: Option<Instant>,
    /// Componente del último COMMAND_ACK entregado al motor.
    ack_component: Option<u8>,
    /// `EXTENDED_SYS_STATE.landed_state`, si el autopiloto lo emite.
    landed: Option<(apm::MavLandedState, Instant)>,
    /// `autopilot` y tipo del último HEARTBEAT del vehículo.
    autopilot: Option<apm::MavAutopilot>,
    kind: Option<apm::MavType>,
    /// When it was seen to arm. A flight joined halfway has no known time.
    flight_t0: Option<Instant>,
    /// Why the last Land/Disarm order failed; the pilot must see it.
    refusal: Option<String>,
    /// Something sends MAVLink 1, which is never read.
    old_protocol: bool,
}

/// A text of the autopilot. Over 50 characters it comes in numbered pieces.
#[derive(Debug, Clone, Default)]
struct Text {
    id: u16,
    next: u8,
    whole: String,
}

impl Text {
    /// Whether it is complete: the last piece is the one that is not full.
    fn add(&mut self, piece: &apm::STATUSTEXT_DATA, payload: &[u8]) -> bool {
        let extra = |i| payload.get(i).copied().unwrap_or(0);
        let (id, number) = (u16::from_le_bytes([extra(51), extra(52)]), extra(53));
        if number == 0 {
            (self.id, self.next) = (id, 0);
            self.whole.clear();
        }
        let piece = piece.text.to_str().unwrap_or_default();
        if (id, number) != (self.id, self.next) {
            return false;
        }
        self.next = self.next.wrapping_add(1);
        // It ends up on the screen and in the log: no line breaks from outside.
        self.whole.extend(piece.chars().filter(|c| !c.is_control()));
        id == 0 || piece.len() < 50
    }

    fn read(&self) -> &str {
        self.whole.trim()
    }
}

impl TeleState {
    fn live(&self, now: Instant) -> bool {
        self.peer.is_some() && self.heartbeat.is_some_and(|at| Self::fresh(&at, now))
    }

    fn upload_facts(&self, now: Instant) -> MissionUploadFacts {
        let osd = self.to_osd(now);
        MissionUploadFacts {
            session_live: self.live(now),
            armed: self.armed,
            standby: self.system_status == MAV_STATE_STANDBY,
            on_ground: osd.as_ref().is_some_and(|o| o.on_ground),
            in_air: osd.as_ref().is_some_and(|o| o.in_air),
        }
    }

    fn can_upload(&self, now: Instant) -> bool {
        mission_upload_allowed(self.upload_facts(now))
    }

    fn fresh(at: &Instant, now: Instant) -> bool {
        now.duration_since(*at).as_secs_f64() <= LINK_LOST_TIMEOUT_S
    }

    /// `Osd` cometa-equivalente con lo fresco; None sin GLOBAL_POSITION_INT.
    fn to_osd(&self, now: Instant) -> Option<Osd> {
        let (pos, pos_at) = self.pos.as_ref()?;
        if !self.live(now) || !Self::fresh(pos_at, now) {
            return None;
        }
        // Not a number, and so no horizon: nobody has said how it leans.
        let (roll, pitch) = self
            .att
            .as_ref()
            .filter(|(_, a)| Self::fresh(a, now))
            .map_or((f64::NAN, f64::NAN), |(a, _)| {
                (a.roll.into(), a.pitch.into())
            });
        let gps = self
            .gps
            .as_ref()
            .filter(|(_, a)| Self::fresh(a, now))
            .map(|(g, _)| g.clone());
        let height_rel_mm = pos.relative_alt; // mm sobre el home
        let landed = self
            .landed
            .filter(|(_, at)| Self::fresh(at, now))
            .map(|(state, _)| state);
        let (on_ground, airborne) =
            ground_state(landed, self.system_status, self.armed, height_rel_mm);
        let sats = gps
            .as_ref()
            .map(|g| g.satellites_visible)
            .filter(|&n| n != u8::MAX)
            .unwrap_or(0);
        let mode = self.mode();
        Some(Osd {
            lat: pos.lat as f64 / 1e7,
            lon: pos.lon as f64 / 1e7,
            // The Neo's numbers, which the cockpit and the log read. The rest have none.
            flyc_state: match mode {
                Some(LANDING) => 0x0C,
                Some(RETURNING) => 0x0F,
                _ => u8::MAX,
            },
            // `MAV_STATE` para la misma puerta que usa la cabina. El Neo no lee este campo.
            latest_cmd: self.system_status,
            on_ground,
            in_air: airborne,
            motor_on: self.armed,
            usonic_on: false,
            gohome_state: u8::from(mode == Some(RETURNING)),
            mvo_used: false,
            batt_req_land: self
                .sys
                .as_ref()
                .filter(|(_, at)| Self::fresh(at, now))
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
            height_ref: crate::flight::AltitudeReference::RelativeHome,
            amsl_m: Some(pos.alt as f64 / 1000.0),
            vgx: pos.vx as f64 / 100.0,
            vgy: pos.vy as f64 / 100.0,
            // vgz NED (abajo positivo) igual que el Neo → vertical_speed_ms lo niega.
            vgz: pos.vz as f64 / 100.0,
            pitch: pitch.to_degrees(),
            roll: roll.to_degrees(),
            yaw: self.heading(now).unwrap_or(0.),
            sats,
            ultrasonic_m: None,
            gohome_landing_reason: None,
            bat_alarm1_pct: None,
            bat_alarm2_pct: None,
        })
    }

    /// The heartbeat alone says so when there is no position.
    fn motors_running(&self, osd: Option<&Osd>) -> bool {
        osd.map_or(self.armed, Osd::motors_running)
    }

    /// Where the nose points, in degrees from north.
    fn heading(&self, now: Instant) -> Option<f64> {
        let nose = self.att.as_ref().filter(|(_, at)| Self::fresh(at, now));
        let hdg = self.pos.as_ref().filter(|(_, at)| Self::fresh(at, now));
        nose.map(|(a, _)| f64::from(a.yaw).to_degrees().rem_euclid(360.))
            .or_else(|| {
                hdg.filter(|(p, _)| p.hdg != u16::MAX)
                    .map(|(p, _)| f64::from(p.hdg) / 100.)
            })
    }

    fn batt(&self, now: Instant) -> Option<Battery> {
        let (s, at) = self.sys.as_ref()?;
        if !self.live(now) || !Self::fresh(at, now) {
            return None;
        }
        // Each SYS_STATUS field is optional independently. Decode before
        // scaling so a missing current never looks like a discharge.
        let battery = Battery {
            voltage_mv: if s.voltage_battery == u16::MAX {
                0
            } else {
                u32::from(s.voltage_battery)
            },
            current_ma: if s.current_battery == -1 {
                Battery::UNKNOWN_CURRENT
            } else {
                i32::from(s.current_battery) * 10
            },
            full_mah: 0,
            remain_mah: 0,
            temp_raw: 0,
            // SYS_STATUS no da celdas; celda a celda vendría de BATTERY_STATUS (v0.4).
            cells: 0,
            soc: if (0..=100).contains(&s.battery_remaining) {
                s.battery_remaining as u8
            } else {
                Battery::UNKNOWN_PERCENT
            },
        };
        (battery.percent().is_some()
            || battery.measured_voltage_mv().is_some()
            || battery.measured_current_ma().is_some())
        .then_some(battery)
    }

    /// What the vehicle says it is doing, when its numbers are known. ArduPilot counts
    /// the modes of its planes, rovers and boats in another way.
    fn mode(&self) -> Option<&'static str> {
        use apm::MavType::*;
        if !self.custom_mode_enabled {
            return None;
        }
        let mode = match (self.autopilot?, self.kind?) {
            (apm::MavAutopilot::MAV_AUTOPILOT_PX4, _) => px4_mode(self.custom_mode),
            (
                apm::MavAutopilot::MAV_AUTOPILOT_ARDUPILOTMEGA,
                MAV_TYPE_QUADROTOR | MAV_TYPE_COAXIAL | MAV_TYPE_HELICOPTER | MAV_TYPE_HEXAROTOR
                | MAV_TYPE_OCTOROTOR | MAV_TYPE_TRICOPTER | MAV_TYPE_DODECAROTOR
                | MAV_TYPE_DECAROTOR,
            ) => copter_mode(self.custom_mode),
            _ => None,
        };
        // A vehicle that has landed keeps the mode, but no manoeuvre is under way.
        mode.filter(|mode| {
            self.armed || ![TAKING_OFF, FOLLOWING, RETURNING, LANDING].contains(mode)
        })
    }

    /// ArduPilot refuses to arm or to take off anywhere else, and says so in its own terms.
    fn takes_off(&self) -> bool {
        self.autopilot != Some(apm::MavAutopilot::MAV_AUTOPILOT_ARDUPILOTMEGA)
            || matches!(self.mode(), Some(GUIDED | HOLDING))
    }

    /// It would refuse to arm now. With its checks turned off it has no opinion, and neither has
    /// PX4 since 1.14: it no longer reports them as enabled.
    fn unready(&self, now: Instant) -> bool {
        let checks = apm::MavSysStatusSensor::MAV_SYS_STATUS_PREARM_CHECK;
        let sys = self.sys.as_ref().filter(|(_, at)| Self::fresh(at, now));
        self.live(now)
            && !self.armed
            && sys.is_some_and(|(s, _)| {
                s.onboard_control_sensors_enabled.contains(checks)
                    && !s.onboard_control_sensors_health.contains(checks)
            })
    }

    fn landing_mode(&self) -> bool {
        self.mode() == Some(LANDING)
    }

    /// Only a live, armed ArduCopter can take responsibility for the return.
    /// Generic vehicles can reuse these mode numbers for unrelated manoeuvres.
    fn copter_returning(&self, now: Instant) -> bool {
        self.live(now)
            && self.custom_mode_enabled
            && self.autopilot == Some(apm::MavAutopilot::MAV_AUTOPILOT_ARDUPILOTMEGA)
            && self.kind != Some(apm::MavType::MAV_TYPE_GENERIC)
            && self.mode() == Some(RETURNING)
    }

    /// The telemetry shows the outcome of a Land/Disarm order.
    fn safety_done(&self, kind: SafetyKind, now: Instant) -> bool {
        self.live(now)
            && match kind {
                SafetyKind::Disarm => !self.armed,
                SafetyKind::Land | SafetyKind::AutoLand => !self.armed || self.landing_mode(),
            }
    }

    fn link_age_s(&self, now: Instant) -> Option<f64> {
        self.heard.map(|at| now.duration_since(at).as_secs_f64())
    }

    /// Telemetry that is not arriving.
    fn missing(&self, now: Instant) -> impl Iterator<Item = (u32, u32)> {
        let silent = |at: Option<Instant>| at.is_none_or(|at| !Self::fresh(&at, now));
        let late = [
            silent(self.att.as_ref().map(|(_, at)| *at)),
            silent(self.pos.as_ref().map(|(_, at)| *at)),
            silent(self.sys.as_ref().map(|(_, at)| *at)),
            silent(self.gps.as_ref().map(|(_, at)| *at)),
            silent(self.landed.map(|(_, at)| at)),
            self.home.is_none(),
        ];
        let pairs = STREAMS.into_iter().zip(late);
        pairs.filter(|(_, late)| *late).map(|(stream, _)| stream)
    }
}

/// `(on_ground, in_air)`. The autopilot decides: `landed_state` first, then the
/// heartbeat. A barometer drifts more than 10 cm, so an altitude threshold only
/// breaks the tie for an armed vehicle the autopilot did not classify.
fn ground_state(
    landed: Option<apm::MavLandedState>,
    system_status: u8,
    armed: bool,
    height_rel_mm: i32,
) -> (bool, bool) {
    use apm::MavLandedState::*;
    match landed {
        Some(MAV_LANDED_STATE_ON_GROUND) => return (true, false),
        Some(MAV_LANDED_STATE_IN_AIR | MAV_LANDED_STATE_TAKEOFF | MAV_LANDED_STATE_LANDING) => {
            return (false, true);
        }
        _ => {}
    }
    if system_status == apm::MavState::MAV_STATE_ACTIVE as u8 {
        return (false, true);
    }
    // STANDBY and disarmed: the vehicle is on the ground whatever the barometer says.
    if system_status == MAV_STATE_STANDBY && !armed {
        return (true, false);
    }
    let airborne = height_rel_mm > 500;
    (!airborne && height_rel_mm.unsigned_abs() < 100, airborne)
}

/// Fábrica MAVLink UDP para `udpin:0.0.0.0:14550` o `udpout:127.0.0.1:14550`.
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
        Capabilities {
            telemetry: true,
            sticks: true,
            commands: true,
            mission_upload: true,
            ..Capabilities::default()
        }
    }

    /// Handshake rápido a HEARTBEAT (≤2 s, sondeo no bloqueante): hay que ver un
    /// HEARTBEAT de autopiloto (ArduPilot/PX4/generic) que no sea un GCS hermano.
    /// Sin SITL/hardware → false: el driver se lista pero la UI bloquea el vuelo.
    fn fly(&self) -> bool {
        let Ok(mut wire) = Wire::open(&self.endpoint) else {
            return false;
        };
        let t0 = Instant::now();
        let mut tele = TeleState::default();
        while t0.elapsed() < Duration::from_secs(2) {
            if wire.receive(&mut tele, |_, _, _| {}).is_err() {
                return false;
            }
            if tele.live(Instant::now()) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        false
    }

    fn session(&self, cfg: SessionConfig) -> Box<dyn DriverSession> {
        Box::new(MavlinkSession::new(self.endpoint.clone(), cfg))
    }
}

/// Cola de comandos compartida engine ↔ UI.
type PendingQueue = Arc<Mutex<VecDeque<(Instant, Command)>>>;

/// Acciones de vuelo que la MAVLink UI puede encolar en caliente.
#[derive(Debug)]
pub enum Command {
    Disarm,
    Land,
    /// Battery or geofence, never a request from the pilot.
    AutoLand,
    /// Armado explícito y, solo tras estado armado, `MAV_CMD_NAV_TAKEOFF`.
    Takeoff,
    /// Waypoints and the plan's cruise speed in m/s.
    UploadMission(Vec<crate::mission_plan::Waypoint>, f64, Reply),
}

/// Sesión MAVLink: hilo propio con `Shared` (contrato idéntico al driver Neo).
pub struct MavlinkSession {
    shared: Arc<Shared>,
    stop: Arc<AtomicBool>,
    endpoint: String,
    pending: PendingQueue,
    handle: Option<std::thread::JoinHandle<()>>,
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
            hover_throttle: s.hover_throttle,
            invert: [
                s.invert_throttle,
                s.invert_yaw,
                s.invert_pitch,
                s.invert_roll,
            ],
            control_mode: if s.mode == 1 { 1 } else { 2 },
            batt_land_soc: s.batt_land_soc,
            geofence_alt_m: s.geofence_alt_m,
            geofence_dist_m: s.geofence_dist_m,
            geofence_land: s.geofence_land,
            gps_takeoff_min: s.gps_takeoff_min,
            gps_stable_s: s.gps_stable_s,
            allow_no_gps_flight: s.allow_no_gps_flight,
            input_source: s.input_source,
            ui_modal: false,
            weather_hold: false,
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
        snap.awaiting_neutral = !cfg.dry;
        let shared = Arc::new(Shared {
            controls: Mutex::new(controls),
            snapshot: Mutex::new(snap),
            log: cfg.log.clone(),
            gamepad: cfg.gamepad.clone(),
            keyboard: Default::default(),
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
            pending: Arc::new(Mutex::new(VecDeque::new())),
            handle: None,
        }
    }

    /// Encola un comando para el engine (thread-safe, callable desde la UI).
    pub fn push(&self, cmd: Command) {
        if crate::sync::lock(&self.shared.snapshot).stage != Stage::Live {
            if let Command::UploadMission(_, _, reply) = cmd {
                let _ = reply.try_send(Err("Sin enlace · Conecta antes el dron".into()));
            }
            return;
        }
        // Evitar que los waypoints terminen en el registro de diagnóstico.
        crate::sync::lock(&self.pending).push_back((Instant::now(), cmd));
    }
}

impl Drop for MavlinkSession {
    fn drop(&mut self) {
        if self.handle.is_some() {
            self.stop();
        }
    }
}

impl DriverSession for MavlinkSession {
    fn snapshot(&self) -> Snapshot {
        crate::sync::lock(&self.shared.snapshot).clone()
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
        crate::sync::lock(&self.pending).clear();
        self.stop.store(false, Ordering::SeqCst);
        let dry = crate::sync::lock(&self.shared.controls).dry;
        {
            let mut snap = crate::sync::lock(&self.shared.snapshot);
            snap.dry = dry;
            snap.stage = Stage::Connecting;
            snap.status_text = "Esperando al vehículo".into();
            snap.error.clear();
        }
        self.shared.log.info(&format!(
            "[mavlink] session_opened endpoint={} dry={dry}",
            link_log(&self.endpoint)
        ));
        let shared = self.shared.clone();
        let stop = self.stop.clone();
        let endpoint = self.endpoint.clone();
        let pending = self.pending.clone();

        match std::thread::Builder::new()
            .name("cometa-mavlink".into())
            .spawn(move || run_engine(shared, stop, endpoint, pending))
        {
            Ok(handle) => self.handle = Some(handle),
            Err(e) => {
                self.shared.log.error(&format!(
                    "[mavlink] thread_spawn_failed kind={:?}",
                    e.kind()
                ));
                let mut snap = crate::sync::lock(&self.shared.snapshot);
                snap.stage = Stage::Error;
                snap.status_text = format!("No se pudo abrir MAVLink: {e}");
            }
        }
    }

    fn stop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
        crate::sync::lock(&self.pending).clear();
        crate::sync::lock(&self.shared.controls).dry = true;
        let mut snap = crate::sync::lock(&self.shared.snapshot);
        snap.dry = true;
        snap.fc_ack = None;
        snap.osd_age_s = None;
        snap.link_age_s = None;
        snap.session_age_s = None;
        snap.link_health = None;
        snap.authority = None;
        snap.osd = None;
        snap.batt = None;
        snap.home = None;
        snap.speed_ms = None;
        snap.vspeed_ms = None;
        snap.dist_home_m = None;
        snap.heading_deg = None;
        snap.flight_time_s = None;
        snap.fc_mode = None;
        snap.flew_this_session = false;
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

    /// SEGURO de la UI. El motor lee `controls.dry` antes de cada `poll` y
    /// cancela armado/despegue pendientes sin enviar `NAV_TAKEOFF`.
    fn set_dry(&self, dry: bool) {
        crate::sync::lock(&self.shared.controls).dry = dry;
        // The app mirrors the snapshot: it must not read the old value back.
        crate::sync::lock(&self.shared.snapshot).dry = dry;
    }

    fn set_ui_modal(&self, modal: bool) {
        crate::sync::lock(&self.shared.controls).ui_modal = modal;
    }

    fn set_gain(&self, gain: f64) {
        crate::sync::lock(&self.shared.controls).base_gain = gain.clamp(0.1, 1.0);
    }

    fn set_safety(
        &self,
        batt_land_soc: Option<u8>,
        geofence_alt_m: Option<f64>,
        geofence_dist_m: Option<f64>,
        geofence_land: Option<bool>,
    ) {
        let mut c = crate::sync::lock(&self.shared.controls);
        if let Some(v) = batt_land_soc {
            c.batt_land_soc = v.clamp(5, 40);
        }
        if let Some(v) = geofence_alt_m {
            c.geofence_alt_m = v.clamp(10.0, 120.0);
        }
        if let Some(v) = geofence_dist_m {
            c.geofence_dist_m = v.clamp(10.0, 200.0);
        }
        if let Some(v) = geofence_land {
            c.geofence_land = v;
        }
    }

    fn set_gps_gate(&self, min_sats: u8, stable_s: f64) {
        let mut c = crate::sync::lock(&self.shared.controls);
        c.gps_takeoff_min = min_sats;
        c.gps_stable_s = stable_s;
    }

    fn set_allow_no_gps_flight(&self, allow: bool) {
        crate::sync::lock(&self.shared.controls).allow_no_gps_flight = allow;
    }

    fn set_input_source(&self, source: crate::settings::InputSource) {
        let snap = self.snapshot();
        let allowed = {
            let c = crate::sync::lock(&self.shared.controls);
            c.dry && !snap.motors_running() && !snap.osd.as_ref().is_some_and(|o| o.in_air)
        };
        if allowed {
            crate::sync::lock(&self.shared.controls).input_source = source;
        }
    }

    // MANUAL_CONTROL z = 500 is already "hold altitude" in ArduPilot/PX4 modes.
    fn set_control_profile(
        &self,
        expo: f64,
        invert: [bool; 4],
        mode: u8,
        deadzone: f64,
        _hover: f64,
    ) {
        let mode = if mode == 1 { 1 } else { 2 };
        let deferred = {
            let mut c = crate::sync::lock(&self.shared.controls);
            c.expo = expo.clamp(0.0, 0.6);
            c.deadzone = deadzone.clamp(0.03, 0.25);
            if c.dry {
                c.invert = invert;
                c.control_mode = mode;
            }
            !c.dry && (c.invert != invert || c.control_mode != mode)
        };
        if deferred {
            self.shared
                .log
                .info("[mavlink] stick_mode_deferred apply=control_reactivated");
        }
    }

    /// Despegue explícito: armado normal y después `NAV_TAKEOFF`.
    /// Un ACK `ACCEPTED` no completa la maniobra. No hay armado automático
    /// ni `param2=21196`. SEGURO, telemetría y el neutro de 0,25 s son previos.
    fn request_takeoff(&self) -> bool {
        let snap = self.snapshot();
        let (min_soc, min_sats) = {
            let controls = crate::sync::lock(&self.shared.controls);
            (controls.batt_land_soc, controls.gps_takeoff_min)
        };
        let sats = snap.osd.as_ref().map(|osd| osd.sats);
        let refusal = snap
            .preflight_hold(min_soc)
            .map(PreflightHold::message)
            .or_else(|| betaflight::gps_refusal(sats, min_sats));
        if let Some(why) = refusal {
            let mut s = crate::sync::lock(&self.shared.snapshot);
            s.status_text = why.clone();
            s.takeoff_refusal = why;
            self.shared.log.warn("[mavlink] takeoff_blocked");
            return false;
        }
        crate::sync::lock(&self.shared.snapshot)
            .takeoff_refusal
            .clear();
        self.push(Command::Takeoff);
        true
    }

    /// Aterrizaje: MAV_CMD_NAV_LAND (braza del modo actual al LAND de ArduPilot).
    /// Exige motores o en aire; SEGURO no es un interruptor de descensos. En
    /// tierra no se encola nada. Lost in flight, it waits for the link to return.
    fn request_land(&self) {
        let snap = self.snapshot();
        let flies = snap.motors_running() || snap.flew_this_session;
        if snap.stage != Stage::Live || !(flies || snap.land_ready) {
            let why = "No hay nada que aterrizar · Los motores están parados";
            let mut s = crate::sync::lock(&self.shared.snapshot);
            s.status_text = why.into();
            s.takeoff_refusal = why.into();
            self.shared
                .log
                .info("[warn] [mavlink] land_blocked reason=no_motors_on_osd");
            return;
        }
        self.push(Command::Land);
    }

    /// NAV_LAND is already the most the autopilot can be told, resent until it obeys.
    fn request_force_land(&self) {
        self.request_land();
    }

    /// Sube una misión de waypoints por protocolo MAVLink (`MISSION_COUNT` →
    /// `MISSION_REQUEST_INT` → `MISSION_ITEM_INT` → `MISSION_ACK`).
    /// Bloqueado si el vehículo está armado o en vuelo.
    fn upload_mission(
        &self,
        waypoints: &[crate::mission_plan::Waypoint],
        cruise_speed_ms: f64,
    ) -> Result<std::sync::mpsc::Receiver<Result<usize, String>>, String> {
        validate_upload(waypoints)?;
        validate_speed(cruise_speed_ms)?;
        let snap = self.snapshot();
        if !mission_upload_allowed(mission_upload_facts(
            snap.stage == Stage::Live,
            snap.osd.as_ref(),
        )) {
            self.shared
                .log
                .info("[mavlink] mission_upload_blocked reason=gate");
            return Err(
                "No se puede subir el plan · El dron tiene que estar en tierra y desarmado".into(),
            );
        }
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        self.push(Command::UploadMission(
            waypoints.to_vec(),
            cruise_speed_ms,
            tx,
        ));
        Ok(rx)
    }
}

fn gcs_heartbeat() -> apm::MavMessage {
    apm::MavMessage::HEARTBEAT(apm::HEARTBEAT_DATA {
        custom_mode: 0,
        mavtype: apm::MavType::MAV_TYPE_GCS,
        autopilot: apm::MavAutopilot::MAV_AUTOPILOT_INVALID,
        base_mode: apm::MavModeFlag::empty(),
        system_status: apm::MavState::MAV_STATE_ACTIVE,
        mavlink_version: 3,
    })
}

/// El conector udpin genérico responde al último datagrama recibido. Aquí se
/// delimita cada datagrama y send_to siempre utiliza el interlocutor fijado.
struct Wire {
    socket: UdpSocket,
    udpout: Option<SocketAddr>,
    last_probe: Option<Instant>,
    seq: u8,
    tx: u64,
    rx: u64,
    rejected: u64,
}

impl Wire {
    fn open(endpoint: &str) -> io::Result<Self> {
        let invalid = || {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "La dirección empieza por udpin: o udpout:",
            )
        };
        let (socket, udpout) = if let Some(addr) = endpoint.strip_prefix("udpin:") {
            (UdpSocket::bind(addr)?, None)
        } else if let Some(addr) = endpoint.strip_prefix("udpout:") {
            let addr = addr.to_socket_addrs()?.next().ok_or_else(invalid)?;
            let ip = addr.ip().to_canonical();
            if addr.port() == 0
                || ip.is_multicast()
                || ip.is_unspecified()
                || matches!(ip,std::net::IpAddr::V4(v4) if v4.is_broadcast())
            {
                return Err(invalid());
            }
            let socket = UdpSocket::bind(if addr.is_ipv4() {
                "0.0.0.0:0"
            } else {
                "[::]:0"
            })?;
            socket.connect(addr)?;
            (socket, Some(addr))
        } else {
            return Err(invalid());
        };
        socket.set_nonblocking(true)?;
        Ok(Self {
            socket,
            udpout,
            last_probe: None,
            seq: 0,
            tx: 0,
            rx: 0,
            rejected: 0,
        })
    }

    fn send(&mut self, peer: Peer, msg: &apm::MavMessage) -> Result<(), String> {
        self.send_to(peer.addr, msg)
    }

    fn send_to(&mut self, addr: SocketAddr, msg: &apm::MavMessage) -> Result<(), String> {
        if let Err(reason) = outbound_allowed(msg) {
            self.rejected += 1;
            return Err(reason);
        }
        let header = mavlink::MavHeader {
            system_id: GCS_SYSID.into(),
            component_id: GCS_COMPONENT,
            sequence: self.seq,
        };
        let mut frame = Vec::with_capacity(280);
        mavlink::write_v2_msg(&mut frame, header, msg).map_err(|e| e.to_string())?;
        if self.udpout.is_some() {
            self.socket.send(&frame)
        } else {
            self.socket.send_to(&frame, addr)
        }
        .map_err(|e| format!("io:{:?}", e.kind()))?;
        self.seq = self.seq.wrapping_add(1);
        self.tx += 1;
        Ok(())
    }

    fn receive(
        &mut self,
        tele: &mut TeleState,
        mut on_message: impl FnMut(&mut Self, &mut TeleState, &apm::MavMessage),
    ) -> io::Result<()> {
        // El receptor udpout desconoce nuestro puerto efímero. Emitir solo
        // presencia GCS a 1 Hz hasta la primera baliza válida. La pérdida de
        // enlace conserva tele.peer y nunca vuelve a iniciar esta negociación.
        if let Some(addr) = self.udpout {
            if tele.peer.is_none()
                && self
                    .last_probe
                    .is_none_or(|t| t.elapsed() >= Duration::from_secs(1))
            {
                self.last_probe = Some(Instant::now());
                let _ = self.send_to(addr, &gcs_heartbeat());
            }
        }
        // Límite por ciclo para que una ráfaga no impida apagar el motor.
        let mut buf = [0u8; 65535];
        for _ in 0..128 {
            let (n, addr) = match self.socket.recv_from(&mut buf) {
                Ok(pair) => pair,
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                Err(e) => return Err(e),
            };
            self.datagram(tele, addr, &buf[..n], Instant::now(), &mut on_message);
        }
        Ok(())
    }

    fn datagram(
        &mut self,
        tele: &mut TeleState,
        addr: SocketAddr,
        bytes: &[u8],
        now: Instant,
        mut on_message: impl FnMut(&mut Self, &mut TeleState, &apm::MavMessage),
    ) {
        if tele.peer.is_some_and(|p| p.addr != addr) {
            return;
        }
        // The byte every MAVLink 1 frame starts with.
        tele.old_protocol |= bytes.first() == Some(&0xFE);
        let mut reader = MavlinkReader::new(bytes);
        while let Ok(raw) = reader.read_raw_message::<apm::MavMessage>(MavlinkVersion::V2) {
            let Some(peer) = Peer::from_frame(addr, &raw) else {
                continue;
            };
            let Ok(msg) =
                apm::MavMessage::parse(MavlinkVersion::V2, raw.message_id(), raw.payload())
            else {
                continue;
            };
            if !addressed_to_us(&msg, raw.payload()) {
                continue;
            }
            // The bridge heartbeat comes from another component (68) on the
            // same vehicle address; accept it before pinning the peer.
            if let apm::MavMessage::HEARTBEAT(hb) = &msg {
                if bridge_heartbeat(peer.component, hb) {
                    if tele
                        .peer
                        .is_none_or(|p| p.addr == peer.addr && p.system == peer.system)
                    {
                        tele.bridge_at = Some(now);
                    }
                    continue;
                }
            }
            if tele.peer.is_some_and(|p| p != peer) {
                continue;
            }
            if let apm::MavMessage::HEARTBEAT(hb) = &msg {
                if !vehicle_heartbeat(hb) {
                    continue;
                }
                tele.peer = Some(peer);
            } else if !tele.live(now) {
                continue;
            }
            if let apm::MavMessage::COMMAND_ACK(_) = &msg {
                let pinned = tele.peer.map(|p| p.component);
                if !command_ack_trusted(tele.bridge_at.is_some(), peer.component, pinned) {
                    continue;
                }
                tele.ack_component = Some(peer.component);
            }
            self.rx += 1;
            tele.heard = Some(now);
            if matches!(&msg, apm::MavMessage::STATUSTEXT(piece) if !tele.text.add(piece, raw.payload()))
            {
                continue;
            }
            ingest(tele, &msg, now);
            on_message(self, tele, &msg);
        }
    }
}

/// Las extensiones v2 no se generan en este dialecto. Leerlas solo sobre la
/// carga ya validada por CRC. Los ceros finales pueden omitirse en MAVLink 2.
fn addressed_to_us(msg: &apm::MavMessage, payload: &[u8]) -> bool {
    let extra = |i| payload.get(i).copied().unwrap_or(0);
    let gcs = |system, component| system == GCS_SYSID && matches!(component, 0 | GCS_COMPONENT);
    #[allow(deprecated)]
    match msg {
        // COMMAND_ACK clásico (3 bytes) no declara destinatario.
        apm::MavMessage::COMMAND_ACK(_) => {
            matches!(extra(8), 0 | GCS_SYSID) && matches!(extra(9), 0 | GCS_COMPONENT)
        }
        // Aceptar únicamente MAV_MISSION_TYPE_MISSION (0).
        apm::MavMessage::MISSION_REQUEST_INT(r) => {
            gcs(r.target_system, r.target_component) && extra(4) == 0
        }
        apm::MavMessage::MISSION_REQUEST(r) => {
            gcs(r.target_system, r.target_component) && extra(4) == 0
        }
        apm::MavMessage::MISSION_ACK(a) => {
            gcs(a.target_system, a.target_component) && extra(3) == 0
        }
        _ => true,
    }
}

/// MANUAL_CONTROL usa avance, derecha, empuje no reversible y giro horario.
/// https://mavlink.io/en/services/manual_control.html
fn manual_control(
    peer: Peer,
    raw: [f64; 4],
    controls: &Controls,
) -> Option<apm::MANUAL_CONTROL_DATA> {
    if controls.dry
        || !(0.0..1.0).contains(&controls.deadzone)
        || !raw.iter().all(|v| v.is_finite())
    {
        return None;
    }
    let [roll, pitch, throttle, yaw] = crate::flight::pilot_axes(
        raw,
        controls.deadzone,
        controls.control_mode,
        controls.invert,
    );
    let axis = |v: f64| (v.clamp(-1.0, 1.0) * MC_AXIS_MAX).round() as i16;
    Some(apm::MANUAL_CONTROL_DATA {
        x: axis(pitch),
        y: axis(roll),
        z: axis((throttle + 1.0) * 0.5),
        r: axis(yaw),
        buttons: 0,
        target: peer.system,
    })
}

/// A low battery (`low`, its charge) makes it land, and again for every 4 points it goes on
/// losing in this flight: on PX4 the pilot can call a landing off.
fn lands_for_battery(last: &mut Option<u8>, flying: bool, low: Option<u8>) -> bool {
    let lands = low.is_some_and(|soc| last.is_none_or(|last| soc + 4 <= last));
    *last = if lands { low } else { last.filter(|_| flying) };
    lands
}

/// The geofence, by the rule of the Neo: 20 % over a limit it makes it land, once until it is
/// back within both or the flight ends. Neither the safe nor a gap in the data bring it back:
/// what is not known now stays as it was last seen.
#[derive(Default)]
struct Geofence {
    told: bool,
    dist: Option<f64>,
}

impl Geofence {
    fn lands(&mut self, osd: &Osd, home: Option<&HomePoint>, controls: &Controls) -> bool {
        self.dist = distance_to_home_m(Some(osd), home).or(self.dist);
        let over = |by: f64| {
            osd.height_m > controls.geofence_alt_m * by
                || self.dist.is_some_and(|d| d > controls.geofence_dist_m * by)
        };
        let lands = over(1.2) && !self.told && controls.geofence_land && !controls.dry;
        self.told = lands || (self.told && over(1.));
        lands
    }
}

fn axes_neutral(raw: [f64; 4]) -> bool {
    raw.iter().all(|v| v.is_finite() && v.abs() <= NEUTRAL_AXIS)
}

/// Abre el mando tras 0,25 s de ejes quietos. Una vez abierto no se vuelve a cerrar
/// hasta SEGURO o la pérdida de enlace.
fn update_neutral_gate(
    open: &mut bool,
    since: &mut Option<Instant>,
    raw: [f64; 4],
    now: Instant,
) -> bool {
    if *open {
        return true;
    }
    if axes_neutral(raw) {
        let start = since.get_or_insert(now);
        if now.saturating_duration_since(*start) >= NEUTRAL_HOLD {
            *open = true;
            return true;
        }
    } else {
        *since = None;
    }
    false
}

/// PX4 only yields to a stick that moves for several samples. A key goes from end to end in
/// one, and it was noise to it.
fn ease(last: &mut [f64; 4], raw: [f64; 4]) -> [f64; 4] {
    for (last, raw) in last.iter_mut().zip(raw).filter(|(_, raw)| raw.is_finite()) {
        *last += (raw - *last) * 0.5;
    }
    *last
}

fn raw_sticks(shared: &Shared) -> Option<[f64; 4]> {
    let source = crate::sync::lock(&shared.controls).input_source;
    match source {
        InputSource::Gamepad => shared.gamepad.read_full().map(|p| [p.lx, p.ly, p.rx, p.ry]),
        InputSource::Keyboard => {
            let [lx, ly, rx, ry, _] = shared.keyboard.read();
            Some([lx, ly, rx, ry])
        }
    }
}

#[cfg(test)]
fn neutral_manual(peer: Peer) -> apm::MANUAL_CONTROL_DATA {
    apm::MANUAL_CONTROL_DATA {
        x: 0,
        y: 0,
        z: 500,
        r: 0,
        buttons: 0,
        target: peer.system,
    }
}

fn command_long(
    peer: Peer,
    command: apm::MavCmd,
    param1: f32,
    param2: f32,
    param4: f32,
    param7: f32,
) -> apm::MavMessage {
    apm::MavMessage::COMMAND_LONG(apm::COMMAND_LONG_DATA {
        param1,
        param2,
        param3: 0.0,
        param4,
        param5: 0.0,
        param6: 0.0,
        param7,
        command,
        target_system: peer.system,
        target_component: peer.component,
        confirmation: 0,
    })
}

fn stream_command(peer: Peer, (id, every): (u32, u32)) -> apm::MavMessage {
    let ask = apm::MavCmd::MAV_CMD_SET_MESSAGE_INTERVAL;
    command_long(peer, ask, id as f32, every as f32, 0.0, 0.0)
}

fn arm_command(peer: Peer, arm: bool) -> apm::MavMessage {
    command_long(
        peer,
        apm::MavCmd::MAV_CMD_COMPONENT_ARM_DISARM,
        if arm { 1.0 } else { 0.0 },
        0.0,
        0.0,
        0.0,
    )
}

fn takeoff_command(peer: Peer, tele: &TeleState) -> apm::MavMessage {
    let mut msg = command_long(
        peer,
        apm::MavCmd::MAV_CMD_NAV_TAKEOFF,
        0.0,
        0.0,
        f32::NAN,
        TAKEOFF_ALT_M,
    );
    // PX4 wants the height above the sea, and here is no latitude 0: with 2 m it drags
    // the drone along the ground. Not knowing the height, it goes up to its own.
    if tele.autopilot == Some(apm::MavAutopilot::MAV_AUTOPILOT_PX4) {
        if let apm::MavMessage::COMMAND_LONG(body) = &mut msg {
            let ground = tele.pos.as_ref().map(|(pos, _)| pos.alt as f32 / 1000.0);
            (body.param5, body.param6) = (f32::NAN, f32::NAN);
            body.param7 = ground.unwrap_or(f32::NAN) + TAKEOFF_ALT_M;
        }
    }
    msg
}

fn link_log(endpoint: &str) -> String {
    let (mode, rest) = if let Some(rest) = endpoint.strip_prefix("udpin:") {
        ("udpin", rest)
    } else if let Some(rest) = endpoint.strip_prefix("udpout:") {
        ("udpout", rest)
    } else {
        return "mode=unsupported".to_string();
    };
    let port = rest.rsplit(':').next().unwrap_or("0");
    format!("mode={mode} port={port}")
}

fn force_arm(param2: f32) -> bool {
    param2 != 0.0 || param2.to_bits() == FORCE_ARM_MAGIC.to_bits()
}

/// `Ok(id)` si el mensaje puede salir. El id es el de la lista blanca.
fn outbound_allowed(msg: &apm::MavMessage) -> Result<u32, String> {
    let id = msg.message_id();
    let allowed = match msg {
        apm::MavMessage::HEARTBEAT(_)
        | apm::MavMessage::PARAM_REQUEST_READ(_)
        | apm::MavMessage::PARAM_REQUEST_LIST(_)
        | apm::MavMessage::MISSION_COUNT(_)
        | apm::MavMessage::MANUAL_CONTROL(_)
        | apm::MavMessage::MISSION_ITEM_INT(_) => true,
        apm::MavMessage::COMMAND_LONG(cmd) => approved_command(cmd),
        _ => false,
    };
    if allowed && OUTBOUND_IDS.contains(&id) {
        Ok(id)
    } else {
        Err(format!("rejected id={id}"))
    }
}

fn approved_command(cmd: &apm::COMMAND_LONG_DATA) -> bool {
    match cmd.command {
        apm::MavCmd::MAV_CMD_COMPONENT_ARM_DISARM => {
            !force_arm(cmd.param2) && (cmd.param1 == 0.0 || cmd.param1 == 1.0)
        }
        apm::MavCmd::MAV_CMD_NAV_TAKEOFF
        | apm::MavCmd::MAV_CMD_NAV_LAND
        | apm::MavCmd::MAV_CMD_NAV_RETURN_TO_LAUNCH => !force_arm(cmd.param2),
        // It only asks for data, and only for these.
        apm::MavCmd::MAV_CMD_SET_MESSAGE_INTERVAL => STREAMS
            .iter()
            .any(|&(id, every)| cmd.param1 == id as f32 && cmd.param2 == every as f32),
        _ => false,
    }
}

fn validate_upload(waypoints: &[crate::mission_plan::Waypoint]) -> Result<u16, String> {
    if waypoints.is_empty() {
        return Err("El plan no tiene puntos".into());
    }
    if waypoints.len() > crate::mission_plan::MAX_WAYPOINTS {
        return Err("El plan tiene demasiados puntos para MAVLink".into());
    }
    if waypoints
        .iter()
        .any(|wp| !(-90.0..=90.0).contains(&wp.lat) || !(-180.0..=180.0).contains(&wp.lon))
    {
        return Err("El plan tiene un punto no válido".into());
    }
    if waypoints.iter().any(|wp| {
        !crate::mission_plan::ALT_RANGE_M.contains(&wp.alt_m)
            || !crate::mission_plan::HOLD_RANGE_S.contains(&wp.hold_s)
    }) {
        return Err("Hay un punto fuera de 5 a 120 m de altura o de 0 a 600 s de espera".into());
    }
    u16::try_from(waypoints.len())
        .map_err(|_| "El plan tiene demasiados puntos para MAVLink".into())
}

fn validate_speed(speed_ms: f64) -> Result<(), String> {
    if speed_ms.is_finite() && speed_ms > 0.0 && speed_ms <= f64::from(f32::MAX) {
        Ok(())
    } else {
        Err("La velocidad del plan no es válida".into())
    }
}

/// The items a vehicle gets, in sequence order. ArduPilot reserves item 0 for the
/// home position and overwrites it, so the plan is shifted by one there; PX4 has
/// no home item. The plan's cruise speed goes before the first waypoint.
/// shortcut: the item 0 position is the vehicle's, ArduPilot ignores it; use the
/// real home if a vehicle ever honours it.
fn mission_items(
    waypoints: &[crate::mission_plan::Waypoint],
    speed_ms: f64,
    autopilot: Option<apm::MavAutopilot>,
    home: (i32, i32),
) -> Vec<apm::MISSION_ITEM_INT_DATA> {
    let item =
        |command, frame, x, y, z, param1, param2, param3, param4| apm::MISSION_ITEM_INT_DATA {
            param1,
            param2,
            param3,
            param4,
            x,
            y,
            z,
            seq: 0,
            command,
            target_system: 0,
            target_component: 0,
            frame,
            current: 0,
            autocontinue: 1,
        };
    let mut items = Vec::with_capacity(waypoints.len() + 2);
    if autopilot == Some(apm::MavAutopilot::MAV_AUTOPILOT_ARDUPILOTMEGA) {
        items.push(item(
            apm::MavCmd::MAV_CMD_NAV_WAYPOINT,
            apm::MavFrame::MAV_FRAME_GLOBAL,
            home.0,
            home.1,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
        ));
    }
    // Ground speed (param1 = 1), the requested m/s, no throttle change (-1).
    items.push(item(
        apm::MavCmd::MAV_CMD_DO_CHANGE_SPEED,
        apm::MavFrame::MAV_FRAME_MISSION,
        0,
        0,
        0.0,
        1.0,
        speed_ms as f32,
        -1.0,
        0.0,
    ));
    for wp in waypoints {
        items.push(item(
            apm::MavCmd::MAV_CMD_NAV_WAYPOINT,
            apm::MavFrame::MAV_FRAME_GLOBAL_RELATIVE_ALT,
            (wp.lat * 1e7).round() as i32,
            (wp.lon * 1e7).round() as i32,
            wp.alt_m as f32,
            wp.hold_s.max(0.0) as f32,
            0.0,
            0.0,
            f32::NAN,
        ));
    }
    for (seq, it) in items.iter_mut().enumerate() {
        it.seq = seq as u16;
    }
    items
}

type Reply = std::sync::mpsc::SyncSender<Result<usize, String>>;

struct ControlGate {
    dry: bool,
    neutral_open: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum TakeoffPhase {
    /// Before arming, the throttle goes down.
    Throttle,
    ArmAck,
    Armed,
    /// Armed, with the motors still for a moment.
    Starting,
    TakeoffAck,
    Airborne,
    /// It does not take off. The autopilot has until the deadline to say why.
    Refused(&'static str),
}

/// Solo una operación a la vez. Ni la espera de ACK ni la transferencia de
/// waypoints pueden retener el candado de la cola ni bloquear la telemetría.
enum Transaction {
    /// Land or Disarm: resent until accepted or confirmed by the telemetry.
    Safety {
        peer: Peer,
        kind: SafetyKind,
        sends: u8,
        next_send: Instant,
        deadline: Instant,
    },
    Takeoff {
        peer: Peer,
        phase: TakeoffPhase,
        began: Instant,
        deadline: Instant,
    },
    Upload {
        peer: Peer,
        items: Vec<apm::MISSION_ITEM_INT_DATA>,
        /// Waypoints of the plan, the number the caller is told on success.
        waypoints: usize,
        next: u16,
        reply: Reply,
        deadline: Instant,
    },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum SafetyKind {
    Land,
    AutoLand,
    Disarm,
}

impl SafetyKind {
    fn of(cmd: &Command) -> Option<Self> {
        match cmd {
            Command::Land => Some(Self::Land),
            Command::AutoLand => Some(Self::AutoLand),
            Command::Disarm => Some(Self::Disarm),
            _ => None,
        }
    }

    fn command(self) -> apm::MavCmd {
        match self {
            Self::Land | Self::AutoLand => apm::MavCmd::MAV_CMD_NAV_LAND,
            Self::Disarm => apm::MavCmd::MAV_CMD_COMPONENT_ARM_DISARM,
        }
    }

    /// `confirmation` counts the resends, as the MAVLink command protocol asks.
    fn message(self, peer: Peer, confirmation: u8) -> apm::MavMessage {
        let mut msg = match self {
            Self::Land | Self::AutoLand => {
                command_long(peer, self.command(), 0.0, 0.0, f32::NAN, 0.0)
            }
            Self::Disarm => arm_command(peer, false),
        };
        if let apm::MavMessage::COMMAND_LONG(body) = &mut msg {
            body.confirmation = confirmation;
        }
        msg
    }

    fn rejected_text(self) -> &'static str {
        match self {
            Self::Land | Self::AutoLand => "El autopiloto ha rechazado el aterrizaje",
            Self::Disarm => "El autopiloto ha rechazado el desarmado",
        }
    }

    fn unconfirmed_text(self) -> &'static str {
        match self {
            Self::Land | Self::AutoLand => "El autopiloto no ha confirmado el aterrizaje",
            Self::Disarm => "El autopiloto no ha confirmado el desarmado",
        }
    }
}

/// What a new Land/Disarm order does with the transaction in flight.
#[derive(Debug, PartialEq, Eq)]
enum SafetySlot {
    Start,
    /// Cancels the active transaction (an upload, an arm, a takeoff).
    Replace,
    /// The same order is already being retried.
    Duplicate,
    /// A Land in progress outranks a Disarm: keep the Disarm queued. On the ground it is the
    /// other way round: told to land there, ArduPilot stays in a mode that does not take off.
    Wait,
}

fn safety_slot(active: Option<&Transaction>, kind: SafetyKind, airborne: bool) -> SafetySlot {
    match active {
        None => SafetySlot::Start,
        Some(Transaction::Safety { kind: k, .. }) if k.command() == kind.command() => {
            SafetySlot::Duplicate
        }
        Some(Transaction::Safety { kind: k, .. }) if *k != SafetyKind::Disarm || !airborne => {
            SafetySlot::Wait
        }
        Some(_) => SafetySlot::Replace,
    }
}

/// Land and Disarm orders outlive a link flicker; everything else is dropped.
fn survives_link_loss(cmd: &Command) -> bool {
    SafetyKind::of(cmd).is_some()
}

fn arm_confirmed(tele: &TeleState) -> bool {
    // The heartbeat SAFETY_ARMED bit is the only proof of arming. Free text
    // such as "NOT ARMED" or "UNARMED" must never unlock the takeoff command.
    tele.armed
}

fn airborne_confirmed(tele: &TeleState, now: Instant) -> bool {
    // Trust only the telemetry state (flight bit or altitude), never text.
    tele.to_osd(now).is_some_and(|osd| osd.in_air)
}

fn emit(wire: &mut Wire, peer: Peer, msg: &apm::MavMessage, log: &LogSink) -> bool {
    match wire.send(peer, msg) {
        Ok(()) => true,
        Err(error) => {
            log.error(&format!("[mavlink] send_failed detail=\"{error}\""));
            false
        }
    }
}

impl Transaction {
    fn automatic_landing(&self) -> bool {
        matches!(
            self,
            Self::Safety {
                kind: SafetyKind::AutoLand,
                ..
            }
        )
    }

    /// Not once the autopilot has accepted the takeoff: it goes up by itself, and what is
    /// left is to see that it does.
    fn cancelled_by_safe(&self) -> bool {
        matches!(self, Self::Takeoff { phase, .. } if *phase != TakeoffPhase::Airborne)
    }

    /// A takeoff that nobody has told to climb yet.
    fn on_the_ground(&self) -> bool {
        use TakeoffPhase::*;
        matches!(self, Self::Takeoff { phase, .. } if !matches!(phase, TakeoffAck | Airborne))
    }

    fn begin(
        cmd: Command,
        wire: &mut Wire,
        tele: &mut TeleState,
        gate: ControlGate,
        log: &LogSink,
    ) -> Option<Self> {
        let now = Instant::now();
        let peer = tele.peer.filter(|_| tele.live(now))?;
        match cmd {
            Command::UploadMission(waypoints, speed_ms, reply) => {
                if let Err(error) = validate_upload(&waypoints).and(validate_speed(speed_ms)) {
                    let _ = reply.try_send(Err(error));
                    return None;
                }
                let home = tele
                    .pos
                    .as_ref()
                    .map(|(p, _)| (p.lat, p.lon))
                    .unwrap_or_else(|| {
                        (
                            (waypoints[0].lat * 1e7).round() as i32,
                            (waypoints[0].lon * 1e7).round() as i32,
                        )
                    });
                let items = mission_items(&waypoints, speed_ms, tele.autopilot, home);
                let Ok(count) = u16::try_from(items.len()) else {
                    let _ =
                        reply.try_send(Err("El plan tiene demasiados puntos para MAVLink".into()));
                    return None;
                };
                if !tele.can_upload(now) {
                    log.info("[mavlink] mission_upload_blocked reason=gate");
                    let _ = reply.try_send(Err(
                        "No se puede subir el plan · El dron tiene que estar en tierra y desarmado"
                            .into(),
                    ));
                    return None;
                }
                // Solo misión (tipo 0). La valla no se codifica: ver `FENCE_UPLOAD_IN_1_6`.
                let msg = apm::MavMessage::MISSION_COUNT(apm::MISSION_COUNT_DATA {
                    count,
                    target_system: peer.system,
                    target_component: peer.component,
                });
                if let Err(e) = wire.send(peer, &msg) {
                    let _ = reply.try_send(Err(format!("Error al enviar el plan: {e}")));
                    return None;
                }
                Some(Self::Upload {
                    peer,
                    items,
                    waypoints: waypoints.len(),
                    next: 0,
                    reply,
                    deadline: now + MISSION_UPLOAD_TIMEOUT,
                })
            }
            Command::Land if tele.to_osd(now).is_some_and(|osd| osd.motors_running()) => {
                Self::begin_safety(SafetyKind::Land, wire, tele, log)
            }
            // Only the engine's safety queue can originate automatic landings.
            Command::Land | Command::AutoLand => None,
            Command::Disarm => Self::begin_safety(SafetyKind::Disarm, wire, tele, log),
            Command::Takeoff if gate.dry => {
                log.warn("[mavlink] command_blocked reason=safe");
                None
            }
            Command::Takeoff if !gate.neutral_open => {
                log.warn("[mavlink] command_blocked reason=neutral_gate");
                None
            }
            Command::Takeoff
                if tele.bridge_at.is_some() && peer.component != AUTOPILOT_COMPONENT =>
            {
                log.warn("[mavlink] command_blocked reason=bridge_component");
                None
            }
            Command::Takeoff => {
                log.info("[mavlink] takeoff_begins");
                Some(Self::Takeoff {
                    peer,
                    phase: TakeoffPhase::Throttle,
                    began: now,
                    deadline: now + THROTTLE_DOWN,
                })
            }
        }
    }

    fn begin_safety(
        kind: SafetyKind,
        wire: &mut Wire,
        tele: &mut TeleState,
        log: &LogSink,
    ) -> Option<Self> {
        let now = Instant::now();
        let peer = tele.peer.filter(|_| tele.live(now))?;
        if !emit(wire, peer, &kind.message(peer, 0), log) {
            return None;
        }
        tele.ack = None;
        tele.refusal = None;
        Some(Self::Safety {
            peer,
            kind,
            sends: 1,
            next_send: now + SAFETY_RETRY_INTERVAL,
            deadline: now + SAFETY_ORDER_TTL,
        })
    }

    /// What is left to do when this is dropped halfway: the motors armed for a takeoff
    /// that will not happen are stopped. In the air the autopilot refuses to.
    fn abandon(self, wire: &mut Wire, tele: &mut TeleState, log: &LogSink) -> Option<Self> {
        use TakeoffPhase::*;
        match self {
            Self::Takeoff { phase, .. } if !matches!(phase, Throttle | Airborne) => {
                Self::begin_safety(SafetyKind::Disarm, wire, tele, log)
            }
            _ => None,
        }
    }

    /// Until the motors are armed. With the stick centred again it does not climb by itself,
    /// and with the throttle down ArduPilot would give the takeoff up.
    fn holds_throttle_down(&self) -> bool {
        use TakeoffPhase::*;
        matches!(self, Self::Takeoff { phase, .. } if matches!(phase, Throttle | ArmAck | Armed))
    }

    /// Tells the owner of a cancelled transaction that it will not finish.
    fn superseded(self) {
        if let Self::Upload { reply, .. } = self {
            let _ = reply.try_send(Err(
                "Subida cancelada · Una orden de vuelo tiene prioridad".into()
            ));
        }
    }

    /// Retorna true al consumir, agotar o cancelar la transacción.
    fn poll(
        &mut self,
        wire: &mut Wire,
        tele: &mut TeleState,
        msg: Option<&apm::MavMessage>,
        log: &LogSink,
    ) -> bool {
        let now = Instant::now();
        match self {
            Self::Safety {
                peer,
                kind,
                sends,
                next_send,
                deadline,
            } => {
                if tele.peer != Some(*peer) || now >= *deadline {
                    log.warn(&format!("[mavlink] safety_order_expired kind={kind:?}"));
                    tele.refusal = Some(kind.unconfirmed_text().into());
                    return true;
                }
                // A flicker keeps the order alive: nothing is sent until the link is back.
                if !tele.live(now) {
                    return false;
                }
                // No mode or arming state from before the command confirms its outcome.
                let sent = *deadline - SAFETY_ORDER_TTL;
                let heard = tele.heartbeat.is_some_and(|at| at > sent);
                if heard && tele.safety_done(*kind, now) {
                    log.info(&format!("[mavlink] safety_confirmed kind={kind:?}"));
                    return true;
                }
                if let Some(apm::MavMessage::COMMAND_ACK(ack)) = msg {
                    let trusted =
                        tele.bridge_at.is_none() || tele.ack_component == Some(AUTOPILOT_COMPONENT);
                    if ack.command == kind.command() && trusted {
                        use apm::MavResult::*;
                        match ack.result {
                            MAV_RESULT_IN_PROGRESS => {}
                            MAV_RESULT_ACCEPTED => {
                                tele.ack = Some((ack.command, ack.result, now));
                                // Its heartbeat may take a second to say so.
                                tele.armed &= *kind != SafetyKind::Disarm;
                                return true;
                            }
                            // Retried: the autopilot is busy, not refusing.
                            MAV_RESULT_TEMPORARILY_REJECTED => {
                                tele.ack = Some((ack.command, ack.result, now));
                            }
                            _ => {
                                log.warn(&format!(
                                    "[mavlink] safety_rejected kind={kind:?} result={:?}",
                                    ack.result
                                ));
                                tele.ack = Some((ack.command, ack.result, now));
                                tele.refusal = Some(kind.rejected_text().into());
                                return true;
                            }
                        }
                    }
                }
                // Drain incoming heartbeats before retrying an automatic order.
                if now >= *next_send && (*kind != SafetyKind::AutoLand || msg.is_none()) {
                    if *sends >= SAFETY_MAX_SENDS {
                        log.warn(&format!("[mavlink] safety_unconfirmed kind={kind:?}"));
                        tele.refusal = Some(kind.unconfirmed_text().into());
                        return true;
                    }
                    if emit(wire, *peer, &kind.message(*peer, *sends), log) {
                        *sends += 1;
                        *next_send = now + SAFETY_RETRY_INTERVAL;
                    }
                }
                false
            }
            Self::Takeoff {
                peer,
                phase,
                began,
                deadline,
            } => {
                let step = TakeoffStep {
                    peer: *peer,
                    phase,
                    began: *began,
                    deadline,
                };
                if !poll_takeoff(wire, tele, msg, log, step, now) {
                    return false;
                }
                // It stays on the ground: the motors armed for it are stopped.
                let why = tele.refusal.take();
                let stop = (why.is_some() && tele.armed)
                    .then(|| Self::begin_safety(SafetyKind::Disarm, wire, tele, log));
                tele.refusal = why;
                match stop.flatten() {
                    Some(stop) => *self = stop,
                    None => return true,
                }
                false
            }
            Self::Upload {
                peer,
                items,
                waypoints,
                next,
                reply,
                deadline,
            } => {
                let result = if now >= *deadline {
                    Err("El dron no ha confirmado el plan en 10 s".into())
                } else if tele.peer != Some(*peer) || !tele.can_upload(now) {
                    Err(
                        "Subida interrumpida · Comprueba el enlace y que el dron sigue en tierra"
                            .into(),
                    )
                } else if let Some(apm::MavMessage::MISSION_ACK(ack)) = msg {
                    if ack.mavtype != apm::MavMissionResult::MAV_MISSION_ACCEPTED {
                        Err(format!(
                            "El autopiloto ha rechazado el plan: {:?}",
                            ack.mavtype
                        ))
                    } else if usize::from(*next) != items.len() {
                        // Un ACK de una operación anterior no completa la actual.
                        return false;
                    } else {
                        Ok(*waypoints)
                    }
                } else {
                    #[allow(deprecated)]
                    let seq = match msg {
                        Some(apm::MavMessage::MISSION_REQUEST_INT(req)) => req.seq,
                        Some(apm::MavMessage::MISSION_REQUEST(req)) => req.seq,
                        _ => return false,
                    };
                    // Permitir la retransmisión del último elemento, sin saltos.
                    if seq > *next || next.saturating_sub(seq) > 1 {
                        return false;
                    }
                    match send_mission_item(wire, *peer, seq, items) {
                        Ok(()) => {
                            if seq == *next {
                                *next += 1;
                            }
                            return false;
                        }
                        Err(e) => Err(e),
                    }
                };
                let _ = reply.try_send(result);
                true
            }
        }
    }
}

fn visible_ack<'a>(
    tele: &TeleState,
    msg: Option<&'a apm::MavMessage>,
) -> Option<&'a apm::COMMAND_ACK_DATA> {
    let ack = match msg {
        Some(apm::MavMessage::COMMAND_ACK(ack)) => ack,
        _ => return None,
    };
    if tele.bridge_at.is_some() && tele.ack_component != Some(AUTOPILOT_COMPONENT) {
        return None;
    }
    Some(ack)
}

/// `None` ignora el ACK. `Some(true)` es ACCEPTED, que no cierra el despegue.
fn classify_ack(ack: &apm::COMMAND_ACK_DATA, expected: apm::MavCmd) -> Option<bool> {
    if ack.command != expected || ack.result == apm::MavResult::MAV_RESULT_IN_PROGRESS {
        return None;
    }
    Some(ack.result == apm::MavResult::MAV_RESULT_ACCEPTED)
}

struct TakeoffStep<'a> {
    peer: Peer,
    phase: &'a mut TakeoffPhase,
    began: Instant,
    deadline: &'a mut Instant,
}

fn poll_takeoff(
    wire: &mut Wire,
    tele: &mut TeleState,
    msg: Option<&apm::MavMessage>,
    log: &LogSink,
    step: TakeoffStep<'_>,
    now: Instant,
) -> bool {
    use TakeoffPhase::*;
    let TakeoffStep {
        peer,
        phase,
        began,
        deadline,
    } = step;
    if tele.peer != Some(peer) || !tele.live(now) {
        log.warn("[mavlink] takeoff_failed reason=link");
        return true;
    }
    let late = now >= *deadline;
    let answer = |command| visible_ack(tele, msg).and_then(|ack| classify_ack(ack, command));
    let (next, wait) = match *phase {
        Throttle if late => {
            if !emit(wire, peer, &arm_command(peer, true), log) {
                log.warn("[mavlink] takeoff_failed reason=send_arm");
                return true;
            }
            tele.ack = None;
            (ArmAck, COMMAND_ACK_TIMEOUT)
        }
        Throttle => return false,
        // The heartbeat is worth more than an answer that may have got lost.
        ArmAck | Armed if arm_confirmed(tele) => (Starting, ARMING_DELAY),
        ArmAck => match answer(apm::MavCmd::MAV_CMD_COMPONENT_ARM_DISARM) {
            Some(true) => (Armed, COMMAND_ACK_TIMEOUT),
            Some(false) => (
                Refused("El autopiloto no deja armar los motores"),
                REASON_WAIT,
            ),
            None if late => (Refused(NO_ANSWER), Duration::ZERO),
            None => return false,
        },
        Armed if late => (Refused(NO_ANSWER), Duration::ZERO),
        Armed => return false,
        TakeoffAck | Airborne if airborne_confirmed(tele, now) => {
            let accepted = apm::MavResult::MAV_RESULT_ACCEPTED;
            tele.ack = Some((apm::MavCmd::MAV_CMD_NAV_TAKEOFF, accepted, now));
            log.info("[mavlink] takeoff_complete");
            return true;
        }
        Starting | TakeoffAck | Airborne if !tele.armed => (
            Refused("Los motores se han parado antes de despegar"),
            Duration::ZERO,
        ),
        Starting if late => {
            if !emit(wire, peer, &takeoff_command(peer, tele), log) {
                log.warn("[mavlink] takeoff_failed reason=send_nav_takeoff");
                return true;
            }
            (TakeoffAck, LIFT_TIMEOUT)
        }
        Starting => return false,
        TakeoffAck => match answer(apm::MavCmd::MAV_CMD_NAV_TAKEOFF) {
            Some(true) => (Airborne, LIFT_TIMEOUT),
            Some(false) => (Refused("El autopiloto no acepta el despegue"), REASON_WAIT),
            None if late => (Refused(NO_ANSWER), Duration::ZERO),
            None => return false,
        },
        Airborne if late => (Refused("El dron no se ha levantado"), Duration::ZERO),
        Airborne => return false,
        Refused(what) => {
            let why = tele.warning.as_ref().filter(|(_, at)| *at >= began);
            if why.is_none() && !late {
                return false;
            }
            let why = why.map_or(String::new(), |(why, _)| format!(" · {why}"));
            tele.refusal = Some(format!("{what}{why}"));
            return true;
        }
    };
    if matches!(next, Refused(_)) {
        log.warn(&format!("[mavlink] takeoff_failed phase={phase:?}"));
    } else {
        log.info(&format!("[mavlink] takeoff_phase phase={next:?}"));
    }
    (*phase, *deadline) = (next, now + wait);
    false
}

const NO_ANSWER: &str = "El autopiloto no ha contestado al despegue";

fn run_engine(shared: Arc<Shared>, stop: Arc<AtomicBool>, endpoint: String, pending: PendingQueue) {
    let log: &LogSink = &shared.log;
    let mut wire = match Wire::open(&endpoint) {
        Ok(c) => c,
        Err(e) => {
            let mut s = crate::sync::lock(&shared.snapshot);
            s.stage = Stage::Error;
            s.status_text = format!("No se pudo abrir MAVLink: {e}");
            s.error = s.status_text.clone();
            log.error(&format!(
                "[mavlink] connect_failed endpoint={} kind={:?}",
                link_log(&endpoint),
                e.kind()
            ));
            return;
        }
    };
    let mut tele = TeleState::default();
    let session_t0 = Instant::now();
    let mut last_gcs_hb = session_t0;
    let mut last_mc = session_t0;
    // When to ask for the telemetry that is not arriving.
    let mut ask_at: Option<Instant> = None;
    let mut asked = 0;
    let mut active: Option<Transaction> = None;
    let mut neutral_open = false;
    let mut neutral_since: Option<Instant> = None;
    let mut bridge_logged = false;
    // Charge at which it was last told to land, and whether it was out of the geofence.
    let mut low_at = None;
    let mut fence = Geofence::default();
    // When a takeoff was last called off on the ground.
    // Since a Land the sticks go out centred, until the pilot lets go of theirs and pushes
    // again on purpose: a landing with a stick still pushed is not one, and on PX4 even
    // letting go of it would call it off.
    let mut resting = false;
    let mut moved_at = session_t0;
    let mut eased = [0.0; 4];
    while !stop.load(Ordering::SeqCst) {
        let now = Instant::now();
        if tele.bridge_at.is_some() && !bridge_logged {
            bridge_logged = true;
            log.info("[mavlink] bridge_detected component=68 kind=onboard_controller");
        }
        if tele.heartbeat.is_some() && !tele.live(now) {
            // Pérdida de heartbeat: SEGURO, cola vacía y ningún stick deflectado.
            log.warn("[mavlink] link_lost action=safe_neutral");
            crate::sync::lock(&shared.controls).dry = true;
            // A Land/Disarm order waits for the link to come back (it expires on its own).
            crate::sync::lock(&pending).retain(|(_, cmd)| survives_link_loss(cmd));
            if !matches!(active, Some(Transaction::Safety { .. })) {
                active = None;
            }
            neutral_open = false;
            neutral_since = None;
            tele = TeleState {
                peer: tele.peer,
                bridge_at: tele.bridge_at,
                // Other messages may still arrive: without its heartbeat it is lost all the same.
                heard: tele.heartbeat,
                flight_t0: tele.flight_t0,
                ..Default::default()
            };
            ask_at = None;
        }
        let mut dry_now = crate::sync::lock(&shared.controls).dry;
        let raw = if dry_now { None } else { raw_sticks(&shared) };
        if let Some(raw) = raw {
            resting &= tele.armed && (!neutral_open || axes_neutral(raw));
            let was_open = neutral_open;
            if update_neutral_gate(&mut neutral_open, &mut neutral_since, raw, now) && !was_open {
                log.info("[mavlink] neutral_gate_open hold_ms=250");
            }
        } else {
            if !dry_now {
                // No gamepad reading: never invent centred axes that map to mid throttle.
                log.warn("[mavlink] input_unavailable action=safe_neutral");
                crate::sync::lock(&shared.controls).dry = true;
                dry_now = true;
            }
            // SAFE aborts a takeoff before it can send NAV_TAKEOFF. It never cancels a
            // Land/Disarm order: it keeps retrying.
            if active.as_ref().is_some_and(Transaction::cancelled_by_safe) {
                active = active.and_then(|op| op.abandon(&mut wire, &mut tele, log));
                log.info("[mavlink] transaction_cancelled reason=safe");
            }
            neutral_open = false;
            neutral_since = None;
            eased = [0.0; 4];
        }
        if active
            .as_mut()
            .is_some_and(|op| !op.automatic_landing() && op.poll(&mut wire, &mut tele, None, log))
        {
            active = None;
        }
        let rx = wire.receive(&mut tele, |wire, tele, msg| {
            if stop.load(Ordering::SeqCst) {
                return;
            }
            if let apm::MavMessage::STATUSTEXT(st) = msg {
                log.info(&format!(
                    "[mavlink] autopilot level={:?} text=\"{}\"",
                    st.severity,
                    tele.text.read()
                ));
            }
            if active
                .as_mut()
                .is_some_and(|op| op.poll(wire, tele, Some(msg), log))
            {
                active = None;
            }
        });
        if let Err(e) = rx {
            log.warn(&format!("[mavlink] rx_error kind={:?}", e.kind()));
        }
        if stop.load(Ordering::SeqCst) {
            break;
        }
        let now = Instant::now();
        // A return can start while we wait for the sticks to rest or for an ACK.
        // A pilot's Land (including a retry) always takes precedence over RTL.
        let returning = tele.copter_returning(now);
        if active.as_mut().is_some_and(|op| {
            op.automatic_landing() && (returning || op.poll(&mut wire, &mut tele, None, log))
        }) {
            active = None;
        }
        if let Some(peer) = tele.peer.filter(|_| tele.live(now)) {
            // Continuar la cadencia del sondeo sin duplicar la primera baliza.
            if let Some(probe) = wire.last_probe.take() {
                last_gcs_hb = probe;
            }
            if now.duration_since(last_gcs_hb) >= Duration::from_secs(1) {
                last_gcs_hb = now;
                let _ = wire.send(peer, &gcs_heartbeat());
            }
            if now >= *ask_at.get_or_insert(now + STREAMS_FIRST) {
                ask_at = Some(now + STREAMS_RETRY);
                let missing: Vec<_> = tele.missing(now).collect();
                for &stream in &missing {
                    let _ = wire.send(peer, &stream_command(peer, stream));
                }
                if missing.len() != asked {
                    asked = missing.len();
                    log.info(&format!("[mavlink] telemetry_requested messages={asked}"));
                }
            }
            // Battery and geofence safety rules apply before manual sticks.
            let osd_now = tele.to_osd(now);
            // Re-evaluate both limits from scratch if the return is interrupted,
            // even at the same charge and still outside the same fence.
            let monitor = !returning && tele.motors_running(osd_now.as_ref());
            if !monitor {
                fence = Geofence::default();
            }
            let (low, out) = {
                let controls = crate::sync::lock(&shared.controls);
                let low = tele
                    .batt(now)
                    .and_then(Battery::percent)
                    .filter(|soc| monitor && !controls.dry && *soc <= controls.batt_land_soc);
                let home = tele.home.as_ref().map(|(h, _)| h);
                let osd = osd_now.as_ref().filter(|_| monitor);
                (low, osd.is_some_and(|o| fence.lands(o, home, &controls)))
            };
            if lands_for_battery(&mut low_at, monitor, low) || out {
                log.warn("[mavlink] safety_land reason=battery_or_geofence");
                crate::sync::lock(&pending).push_back((now, Command::AutoLand));
            }
            if (neutral_open || resting)
                // The pilot of a drone already armed is heard even without its position.
                && (osd_now.is_some() || tele.armed)
                && now.duration_since(last_mc) >= Duration::from_millis(ENGINE_TICK_MS)
            {
                if let Some(raw) = raw_sticks(&shared) {
                    let controls = crate::sync::lock(&shared.controls);
                    // For the autopilot silence is a lost pilot: without a radio it leaves
                    // for home, and with one it obeys its throttle, which may be down.
                    // Centred sticks hold it while the pilot is in a menu or it lands.
                    let raw = if controls.ui_modal || resting {
                        [0.0; 4]
                    } else {
                        raw
                    };
                    let raw = match tele.autopilot {
                        Some(apm::MavAutopilot::MAV_AUTOPILOT_PX4) => ease(&mut eased, raw),
                        _ => raw,
                    };
                    if let Some(mut mc) = manual_control(peer, raw, &controls) {
                        last_mc = now;
                        if (mc.x, mc.y, mc.z, mc.r) != (0, 0, 500, 0) {
                            moved_at = now;
                        }
                        if active
                            .as_ref()
                            .is_some_and(Transaction::holds_throttle_down)
                        {
                            mc.z = 0;
                        }
                        let _ = wire.send(peer, &apm::MavMessage::MANUAL_CONTROL(mc));
                    }
                }
            }
        }

        let mut deferred = VecDeque::new();
        let requests = std::mem::take(&mut *crate::sync::lock(&pending));
        for (enqueued, cmd) in requests {
            // Disarm is always allowed: only arm/takeoff are blocked in SEGURO.
            if let Some(kind) = SafetyKind::of(&cmd) {
                if returning && kind == SafetyKind::AutoLand {
                    continue;
                }
                let now = Instant::now();
                let waiting = deferred.len();
                deferred.retain(|(_, cmd)| !matches!(cmd, Command::Takeoff));
                let begun = active.as_ref().is_some_and(Transaction::on_the_ground);
                let airborne = airborne_confirmed(&tele, now);
                let land = kind != SafetyKind::Disarm;
                if land && (begun || deferred.len() < waiting) && !airborne {
                    // There is nothing to land yet, only a takeoff to call off.
                    if begun {
                        log.info("[mavlink] takeoff_called_off");
                        active = active.and_then(|op| op.abandon(&mut wire, &mut tele, log));
                    }
                    continue;
                }
                let osd = tele.to_osd(now);
                let slot = safety_slot(active.as_ref(), kind, airborne);
                if land && !std::mem::replace(&mut resting, true) {
                    neutral_open = false;
                    neutral_since = None;
                }
                if enqueued.elapsed() >= SAFETY_ORDER_TTL {
                    log.warn(&format!("[mavlink] safety_order_dropped kind={kind:?}"));
                    tele.refusal = Some(kind.unconfirmed_text().into());
                } else if slot == SafetySlot::Duplicate {
                    // A matching pilot request makes the remaining retries manual.
                    if kind == SafetyKind::Land {
                        if let Some(Transaction::Safety { kind, .. }) = &mut active {
                            *kind = SafetyKind::Land;
                        }
                    }
                } else if land && !tele.motors_running(osd.as_ref()) && tele.live(now) {
                    log.info("[mavlink] land_dropped reason=no_motors");
                } else if !tele.live(now)
                    || slot == SafetySlot::Wait
                    || (land && now.duration_since(moved_at) < STICKS_REST)
                {
                    deferred.push_back((enqueued, cmd));
                } else {
                    if slot == SafetySlot::Replace {
                        log.warn(&format!(
                            "[mavlink] safety_replaces_transaction kind={kind:?}"
                        ));
                        if let Some(op) = active.take() {
                            op.superseded();
                        }
                    }
                    active = Transaction::begin_safety(kind, &mut wire, &mut tele, log);
                    if active.is_none() {
                        deferred.push_back((enqueued, cmd));
                    } else {
                        // The warning of an earlier order no longer holds.
                        crate::sync::lock(&shared.snapshot).takeoff_refusal.clear();
                    }
                }
                continue;
            }
            let takeoff = matches!(cmd, Command::Takeoff);
            if active.is_some() || !tele.live(now) {
                if let Command::UploadMission(_, _, reply) = cmd {
                    let _ = reply.try_send(Err(
                        "Subida cancelada · Comprueba el enlace y vuelve a intentarlo".into(),
                    ));
                } else if takeoff
                    && active
                        .as_ref()
                        .is_some_and(|op| !matches!(op, Transaction::Takeoff { .. }))
                {
                    log.warn("[mavlink] command_dropped reason=busy");
                    tele.refusal = Some("No puede despegar · Hay otra orden en curso".into());
                }
                continue;
            }
            if enqueued.elapsed() >= COMMAND_ACK_TIMEOUT {
                if let Command::UploadMission(_, _, reply) = cmd {
                    let _ = reply.try_send(Err(
                        "Subida cancelada · Comprueba el enlace y vuelve a intentarlo".into(),
                    ));
                } else if takeoff {
                    log.warn("[mavlink] command_dropped reason=neutral_gate");
                }
                continue;
            }
            if takeoff && dry_now {
                continue;
            }
            if takeoff && !neutral_open {
                deferred.push_back((enqueued, cmd));
                continue;
            }
            let gate = ControlGate {
                dry: dry_now,
                neutral_open,
            };
            active = Transaction::begin(cmd, &mut wire, &mut tele, gate, log);
        }
        if !deferred.is_empty() {
            let mut queue = crate::sync::lock(&pending);
            for item in deferred.into_iter().rev() {
                queue.push_front(item);
            }
        }
        if let Some(text) = tele.refusal.take() {
            crate::sync::lock(&shared.snapshot).takeoff_refusal = text;
        }
        let taking_off = matches!(active, Some(Transaction::Takeoff { .. }))
            || crate::sync::lock(&pending)
                .iter()
                .any(|(_, cmd)| matches!(cmd, Command::Takeoff));
        let gate = (neutral_open, taking_off);
        publish(&shared, &tele, &wire, now, session_t0, gate);
        std::thread::sleep(Duration::from_millis(ENGINE_TICK_MS));
    }
    // Closed halfway through a takeoff, the motors it armed do not stay on. Sent once: the
    // autopilot also stops them by itself if they never lift.
    if let Some(op) = active {
        op.abandon(&mut wire, &mut tele, log);
    }
    shared.log.info("[mavlink] engine_stopped");
}

/// Solo mensajes de la dirección, sistema y componente de la baliza inicial.
fn ingest(tele: &mut TeleState, msg: &apm::MavMessage, now: Instant) {
    match msg {
        apm::MavMessage::HEARTBEAT(hb) => {
            let armed = hb
                .base_mode
                .contains(apm::MavModeFlag::MAV_MODE_FLAG_SAFETY_ARMED);
            if !armed {
                tele.flight_t0 = None;
            } else if tele.heartbeat.is_some() && !tele.armed {
                tele.flight_t0 = Some(now);
            }
            tele.heartbeat = Some(now);
            tele.autopilot = Some(hb.autopilot);
            tele.kind = Some(hb.mavtype);
            tele.custom_mode = hb.custom_mode;
            tele.custom_mode_enabled = hb
                .base_mode
                .contains(apm::MavModeFlag::MAV_MODE_FLAG_CUSTOM_MODE_ENABLED);
            tele.system_status = hb.system_status as u8;
            tele.armed = armed;
        }
        apm::MavMessage::ATTITUDE(a) => tele.att = Some((a.clone(), now)),
        apm::MavMessage::GLOBAL_POSITION_INT(p) => tele.pos = Some((p.clone(), now)),
        apm::MavMessage::SYS_STATUS(s) => tele.sys = Some((s.clone(), now)),
        apm::MavMessage::GPS_RAW_INT(g) => tele.gps = Some((g.clone(), now)),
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
        apm::MavMessage::EXTENDED_SYS_STATE(e) => tele.landed = Some((e.landed_state, now)),
        apm::MavMessage::STATUSTEXT(st)
            if st.severity as u8 <= apm::MavSeverity::MAV_SEVERITY_WARNING as u8 =>
        {
            tele.warning = Some((tele.text.read().into(), now));
        }
        _ => {}
    }
}

fn send_mission_item(
    wire: &mut Wire,
    peer: Peer,
    seq: u16,
    items: &[apm::MISSION_ITEM_INT_DATA],
) -> Result<(), String> {
    let mut item = items
        .get(usize::from(seq))
        .cloned()
        .ok_or_else(|| format!("Error al enviar el plan: punto {seq} desconocido"))?;
    item.target_system = peer.system;
    item.target_component = peer.component;
    wire.send(peer, &apm::MavMessage::MISSION_ITEM_INT(item))
        .map_err(|e| format!("Error al enviar el plan: {e}"))?;
    Ok(())
}

/// HOME_POSITION is sent when home is set or on request, not continuously, so
/// its age says nothing about validity: keep it for as long as the link lives.
fn published_home(tele: &TeleState, live: bool) -> Option<HomePoint> {
    tele.home.filter(|_| live).map(|(h, _)| h)
}

/// The HUD gate (`control_ready`) needs `Granted`. It depends on the vehicle
/// link only: SEGURO is `Snapshot.dry`, and leaving SEGURO needs this gate open.
pub fn vehicle_authority(live: bool, has_osd: bool) -> Option<LinkState> {
    (live && has_osd).then_some(LinkState::Granted)
}

/// Construye el Snapshot desde TeleState (publicación en el Shared, sin locks vivos).
fn publish(
    shared: &Arc<Shared>,
    tele: &TeleState,
    wire: &Wire,
    now: Instant,
    session_t0: Instant,
    (neutral_open, taking_off): (bool, bool),
) {
    let live = tele.live(now);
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
    let mode = tele.mode().filter(|_| live);
    let status = if let Some(peer) = tele.peer.filter(|_| live) {
        let mode = mode.map_or(String::new(), |mode| format!("{mode} · "));
        let armed = if tele.armed { "Armado" } else { "Desarmado" };
        format!("MAVLink {} · {mode}{armed}", peer.system)
    } else if tele.peer.is_some() {
        "Enlace perdido · El dron ha dejado de contestar".to_string()
    } else if tele.old_protocol {
        OLD_PROTOCOL.into()
    } else {
        "Esperando al vehículo".into()
    };
    let (dry, input_source) = {
        let c = crate::sync::lock(&shared.controls);
        (c.dry, c.input_source)
    };
    let flying = live && tele.motors_running(osd.as_ref());
    let home = published_home(tele, live);
    let pad = shared.gamepad.read_full().is_some();
    let mut s = crate::sync::lock(&shared.snapshot);
    s.pad_connected = pad;
    s.dry = dry;
    s.awaiting_neutral = !dry && !neutral_open;
    s.serial_hex = tele
        .peer
        .filter(|_| live)
        .map(|peer| format!("sys{}", peer.system))
        .unwrap_or_default();
    s.input_source = input_source;
    s.taking_off = live && taking_off;
    // On the ground, Land calls off a takeoff under way.
    s.land_ready = flying || s.taking_off;
    if live {
        if flying && !s.flew_this_session {
            // Whatever kept it on the ground is over.
            s.takeoff_refusal.clear();
        }
        // Out of touch it stays as it was: for all Cometa knows, it still flies.
        s.flew_this_session = flying;
    }
    // Lost in flight is not connecting again: `Live` and an old `link_age_s`, as in the Neo.
    s.stage = if live || s.flew_this_session {
        Stage::Live
    } else {
        Stage::Connecting
    };
    s.status_text = status;
    s.authority = vehicle_authority(live, osd.is_some());
    s.speed_ms = horizontal_speed_ms(osd.as_ref());
    s.vspeed_ms = vertical_speed_ms(osd.as_ref());
    s.dist_home_m = distance_to_home_m(osd.as_ref(), home.as_ref());
    s.heading_deg = tele.heading(now).filter(|_| osd.is_some());
    s.flight_time_s = tele
        .flight_t0
        .filter(|_| s.stage == Stage::Live)
        .map(|t0| now.duration_since(t0).as_secs_f64());
    if s.fc_mode.as_deref() != mode {
        s.fc_mode = mode.map(str::to_owned);
    }
    s.no_takeoff_mode = live && !tele.takes_off();
    s.autopilot_unready = tele.unready(now);
    s.sticks_stop_landing = tele.autopilot == Some(apm::MavAutopilot::MAV_AUTOPILOT_PX4);
    if s.fc_warning != tele.warning {
        s.fc_warning = tele.warning.clone();
    }
    s.osd = osd;
    s.osd_age_s = tele
        .pos
        .as_ref()
        .map(|(_, at)| now.duration_since(*at).as_secs_f64());
    s.gps_age_s = tele
        .gps
        .as_ref()
        .map(|(_, at)| now.duration_since(*at).as_secs_f64());
    s.battery_age_s = tele
        .sys
        .as_ref()
        .map(|(_, at)| now.duration_since(*at).as_secs_f64());
    s.batt = batt;
    s.home = home;
    s.tx_packets = wire.tx;
    s.rx_packets = wire.rx;
    s.link_age_s = link_age;
    s.session_age_s = Some(now.duration_since(session_t0).as_secs_f64());
    s.link_health = Some(link_health);
    s.fc_ack = tele
        .ack
        .filter(|(_, _, at)| live && now.duration_since(*at).as_secs_f64() < 5.0)
        .map(|(_, res, at)| (res as u8, at));
}

// ---------------------------------------------------------------------------
// Tests (mock vehicle por UDP, sin hardware — corre en CI)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::LogSink;
    use crate::sticks::{GamepadProvider, GamepadReading, NullSticks};
    use std::sync::atomic::{AtomicI32, AtomicU32, AtomicU64, AtomicU8};

    /// MAVLink usa el mismo gate (y el mismo texto) que el FC MSP.
    #[test]
    fn takeoff_gps_message_matches_the_applied_threshold() {
        let why = betaflight::gps_refusal(Some(5), 12).unwrap();
        assert_eq!(why, "GPS débil: 5 satélites · Hacen falta 6");
    }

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

    struct CenteredPad;

    impl GamepadProvider for CenteredPad {
        fn read_full(&self) -> Option<GamepadReading> {
            Some(GamepadReading {
                lx: 0.0,
                ly: 0.0,
                rx: 0.0,
                ry: 0.0,
                lt: 0.0,
                rt: 0.0,
                buttons: 0,
                packet: 0,
                slot: None,
            })
        }
        fn rumble(&self, _strength: f64, _ms: u32) {}
    }

    fn test_cfg(tag: &str) -> SessionConfig {
        let mut cfg = SessionConfig::new(test_log(tag), Arc::new(CenteredPad));
        cfg.dry = false;
        cfg
    }

    fn socket() -> UdpSocket {
        let sock = UdpSocket::bind("127.0.0.1:0").unwrap();
        sock.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        sock
    }

    fn header(system_id: u32, component_id: u8) -> mavlink::MavHeader {
        mavlink::MavHeader {
            system_id,
            component_id,
            sequence: 3,
        }
    }

    fn heartbeat() -> apm::MavMessage {
        apm::MavMessage::HEARTBEAT(apm::HEARTBEAT_DATA {
            custom_mode: 2,
            mavtype: apm::MavType::MAV_TYPE_QUADROTOR,
            autopilot: apm::MavAutopilot::MAV_AUTOPILOT_ARDUPILOTMEGA,
            base_mode: apm::MavModeFlag::MAV_MODE_FLAG_CUSTOM_MODE_ENABLED,
            system_status: apm::MavState::MAV_STATE_STANDBY,
            mavlink_version: 3,
        })
    }

    fn read_message(socket: &UdpSocket) -> apm::MavMessage {
        let mut buf = [0; 512];
        let count = socket.recv(&mut buf).unwrap();
        MavlinkReader::new(&buf[..count])
            .read_message(MavlinkVersion::V2)
            .unwrap()
            .1
    }

    #[test]
    fn udpout_discovers_the_ephemeral_port_with_presence_only() {
        let remote = socket();
        remote
            .set_read_timeout(Some(Duration::from_secs(4)))
            .unwrap();
        let endpoint = format!("udpout:{}", remote.local_addr().unwrap());
        let mut cfg = test_cfg("udpout-probe");
        cfg.dry = true;
        let mut session = MavlinkSession::new(endpoint, cfg);
        session.start();

        // Simular un receptor que pierde el primer anuncio y solo entonces
        // conoce el puerto al que contestar.
        let mut buf = [0; 512];
        let mut first = None;
        for _ in 0..2 {
            let (n, src) = remote.recv_from(&mut buf).unwrap();
            assert_eq!(src, *first.get_or_insert(src));
            let (h, msg) = MavlinkReader::new(&buf[..n])
                .read_message::<apm::MavMessage>(MavlinkVersion::V2)
                .unwrap();
            assert_eq!(
                (h.system_id, h.component_id),
                (u32::from(GCS_SYSID), GCS_COMPONENT)
            );
            assert_eq!(msg, gcs_heartbeat());
            assert_ne!(session.snapshot().stage, Stage::Live);
        }
        let dst = first.unwrap();
        send_raw(&remote, dst, &header(24, 1), &heartbeat());
        send_raw(
            &remote,
            dst,
            &header(24, 1),
            &apm::MavMessage::GLOBAL_POSITION_INT(Default::default()),
        );
        let deadline = Instant::now() + Duration::from_secs(3);
        while session.snapshot().osd.is_none() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        let snap = session.snapshot();
        assert_eq!(snap.stage, Stage::Live);
        assert!(snap.dry && snap.authority == Some(LinkState::Granted) && snap.osd.is_some());
        assert_eq!(read_message(&remote), gcs_heartbeat());
        session.stop();
    }

    #[test]
    fn a_vehicle_that_speaks_mavlink_1_is_told_apart_from_silence() {
        let port = socket().local_addr().unwrap().port();
        let mut cfg = test_cfg("mavlink-1");
        cfg.dry = true;
        let mut session = MavlinkSession::new(format!("udpin:127.0.0.1:{port}"), cfg);
        session.start();
        let remote = socket();
        let until = |remote: &UdpSocket, bytes: &[u8], done: &dyn Fn(&Snapshot) -> bool| {
            let deadline = Instant::now() + Duration::from_secs(4);
            while !done(&session.snapshot()) {
                assert!(
                    Instant::now() < deadline,
                    "{}",
                    session.snapshot().status_text
                );
                let _ = remote.send_to(bytes, ("127.0.0.1", port));
                std::thread::sleep(Duration::from_millis(20));
            }
        };
        let frame = |version| {
            let mut bytes = Vec::new();
            mavlink::write_versioned_msg(&mut bytes, version, header(24, 1), &heartbeat()).unwrap();
            bytes
        };
        until(&remote, &frame(MavlinkVersion::V1), &|s| {
            s.status_text == OLD_PROTOCOL && s.stage == Stage::Connecting
        });
        // It moves to version 2: nothing else to do.
        until(&remote, &frame(MavlinkVersion::V2), &|s| {
            s.stage == Stage::Live
        });
        session.stop();
    }

    #[test]
    fn udpout_never_probes_after_loss_or_to_a_broadcast_destination() {
        for addr in [
            "udpout:0.0.0.0:14550",
            "udpout:255.255.255.255:14550",
            "udpout:224.0.0.1:14550",
            "udpout:[ff02::1]:14550",
            "udpout:127.0.0.1:0",
        ] {
            assert!(Wire::open(addr).is_err());
        }
        let remote = socket();
        let addr = remote.local_addr().unwrap();
        let mut wire = Wire::open(&format!("udpout:{addr}")).unwrap();
        let mut lost = TeleState {
            peer: Some(Peer {
                addr,
                system: 42,
                component: 1,
            }),
            ..Default::default()
        };
        wire.receive(&mut lost, |_, _, _| {}).unwrap();
        assert_eq!(wire.tx, 0);
        let mut listener = Wire::open("udpin:127.0.0.1:0").unwrap();
        listener
            .receive(&mut TeleState::default(), |_, _, _| {})
            .unwrap();
        assert_eq!(listener.tx, 0);
    }

    #[test]
    fn only_a_valid_heartbeat_pins_the_socket_vehicle_and_component() {
        let mut wire = Wire::open("udpin:127.0.0.1:0").unwrap();
        let vehicle = socket();
        let other = socket();
        let mut tele = TeleState::default();
        let hb = heartbeat();
        let apm::MavMessage::HEARTBEAT(mut gcs) = hb.clone() else {
            unreachable!()
        };
        gcs.mavtype = apm::MavType::MAV_TYPE_GCS;
        let gcs = apm::MavMessage::HEARTBEAT(gcs);
        let pos = apm::MavMessage::GLOBAL_POSITION_INT(Default::default());
        let h = header(42, 17);
        let t0 = Instant::now();
        let packet = |wire: &mut Wire,
                      tele: &mut TeleState,
                      src: &UdpSocket,
                      h: mavlink::MavHeader,
                      msg: &apm::MavMessage,
                      at: Instant| {
            let mut frame = Vec::new();
            mavlink::write_v2_msg(&mut frame, h, msg).unwrap();
            wire.datagram(tele, src.local_addr().unwrap(), &frame, at, |_, _, _| {});
        };
        for bad in [header(0, 1), header(255, 1), header(42, 0)] {
            packet(&mut wire, &mut tele, &vehicle, bad, &hb, t0);
        }
        packet(&mut wire, &mut tele, &vehicle, h, &gcs, t0);
        packet(&mut wire, &mut tele, &vehicle, h, &pos, t0);
        packet(&mut wire, &mut tele, &vehicle, h, &hb, t0);
        assert_eq!(wire.rx, 1);
        assert!(tele.live(t0) && tele.pos.is_none());
        let peer = tele.peer.unwrap();
        assert_eq!(
            peer,
            Peer {
                addr: vehicle.local_addr().unwrap(),
                system: 42,
                component: 17
            }
        );

        // Other vehicle or component through the router, another socket with
        // identical IDs, and a GCS heartbeat cannot refresh or reroute the link.
        for (src, h) in [
            (&vehicle, header(43, 17)),
            (&vehicle, header(42, 18)),
            (&other, h),
        ] {
            packet(&mut wire, &mut tele, src, h, &hb, t0);
            packet(&mut wire, &mut tele, src, h, &pos, t0);
        }
        let t1 = t0 + Duration::from_secs(5);
        packet(&mut wire, &mut tele, &vehicle, h, &gcs, t1);
        assert_eq!(wire.rx, 1);
        assert_eq!(tele.peer, Some(peer));
        assert!(tele.pos.is_none() && !tele.live(t1));
        wire.send(peer, &gcs).unwrap();
        assert!(matches!(
            read_message(&vehicle),
            apm::MavMessage::HEARTBEAT(_)
        ));

        // Even fresh position from this vehicle cannot replace its heartbeat.
        packet(&mut wire, &mut tele, &vehicle, h, &pos, t1);
        assert!(tele.pos.is_none() && !tele.live(t1));
        assert!(tele.to_osd(t1).is_none());
        assert!(!tele.can_upload(t1));
    }

    #[test]
    fn mapped_axes_and_commands_address_the_selected_vehicle() {
        let log = test_log("targets");
        let sock = socket();
        let mut wire = Wire::open("udpin:127.0.0.1:0").unwrap();
        let peer = Peer {
            addr: sock.local_addr().unwrap(),
            system: 42,
            component: 17,
        };
        let session = MavlinkSession::new(String::new(), test_cfg("axes"));
        let mut controls = crate::sync::lock(&session.shared.controls);
        controls.control_mode = 2;
        controls.deadzone = 0.0;
        controls.invert = [false; 4];
        let raw = [0.3, -0.5, -0.8, 0.4];
        let data = manual_control(peer, raw, &controls).unwrap();
        wire.send(peer, &apm::MavMessage::MANUAL_CONTROL(data))
            .unwrap();
        let apm::MavMessage::MANUAL_CONTROL(data) = read_message(&sock) else {
            panic!("expected axes")
        };
        assert_eq!(
            (data.x, data.y, data.z, data.r, data.target),
            (400, -800, 250, 300, 42)
        );
        assert!(manual_control(peer, [f64::NAN; 4], &controls).is_none());
        controls.dry = true;
        assert!(manual_control(peer, raw, &controls).is_none());
        drop(controls);

        let mut tele = TeleState {
            peer: Some(peer),
            heartbeat: Some(Instant::now()),
            armed: true,
            ..Default::default()
        };
        let mut op = Transaction::begin(
            Command::Disarm,
            &mut wire,
            &mut tele,
            ControlGate {
                dry: false,
                neutral_open: true,
            },
            &log,
        )
        .unwrap();
        let apm::MavMessage::COMMAND_LONG(c) = read_message(&sock) else {
            panic!("expected command")
        };
        assert_eq!((c.target_system, c.target_component), (42, 17));
        let ack = |command, result| {
            apm::MavMessage::COMMAND_ACK(apm::COMMAND_ACK_DATA { command, result })
        };
        let accepted = apm::MavResult::MAV_RESULT_ACCEPTED;
        let right = ack(c.command, accepted);
        let wrong = ack(apm::MavCmd::MAV_CMD_NAV_LAND, accepted);
        let progress = ack(c.command, apm::MavResult::MAV_RESULT_IN_PROGRESS);
        for (h, m) in [
            (header(41, 17), &right),
            (header(42, 16), &right),
            (header(42, 17), &wrong),
            (header(42, 17), &progress),
        ] {
            let mut frame = Vec::new();
            mavlink::write_v2_msg(&mut frame, h, m).unwrap();
            wire.datagram(&mut tele, peer.addr, &frame, Instant::now(), |w, t, m| {
                assert!(!op.poll(w, t, Some(m), &log))
            });
        }
        assert_eq!(wire.rx, 2);
        assert!(tele.ack.is_none());
        let mut extension = [0; 10];
        extension[8] = 21;
        assert!(!addressed_to_us(&right, &extension));
        extension[8] = GCS_SYSID;
        extension[9] = 42;
        assert!(!addressed_to_us(&right, &extension));
        extension[9] = GCS_COMPONENT;
        assert!(addressed_to_us(&right, &extension));
        assert!(op.poll(&mut wire, &mut tele, Some(&right), &log));
        assert_eq!(tele.ack.unwrap().0, c.command);
        tele.ack = None;
        ingest(&mut tele, &right, Instant::now());
        assert!(tele.ack.is_none(), "Unsolicited ack must be ignored");
        let disarm = |deadline| Transaction::Safety {
            peer,
            kind: SafetyKind::Disarm,
            sends: 1,
            next_send: deadline,
            deadline,
        };
        let mut stale = disarm(Instant::now());
        assert!(stale.poll(&mut wire, &mut tele, Some(&right), &log));
        assert!(
            tele.ack.is_none(),
            "Expired operation must stay unconfirmed"
        );
        let mut changed = disarm(Instant::now() + Duration::from_secs(2));
        tele.peer = Some(Peer { system: 7, ..peer });
        assert!(changed.poll(&mut wire, &mut tele, Some(&right), &log));
        assert!(
            tele.ack.is_none(),
            "Changed vehicle must invalidate previous operation"
        );
    }

    fn waypoint() -> crate::mission_plan::Waypoint {
        crate::mission_plan::Waypoint {
            lat: 40.41,
            lon: -3.70,
            alt_m: 30.,
            hold_s: 0.,
            photo: false,
        }
    }

    #[test]
    fn upload_requires_an_ordered_exchange_and_stays_on_the_ground() {
        let sock = socket();
        let mut wire = Wire::open("udpin:127.0.0.1:0").unwrap();
        let peer = Peer {
            addr: sock.local_addr().unwrap(),
            system: 23,
            component: 1,
        };
        let mut tele = TeleState {
            peer: Some(peer),
            ..Default::default()
        };
        let log = test_log("upload-sequence");
        let now = Instant::now();
        ingest(&mut tele, &heartbeat(), now);
        assert!(!tele.can_upload(now));
        ingest(
            &mut tele,
            &apm::MavMessage::GLOBAL_POSITION_INT(Default::default()),
            now,
        );
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        let mut op = Transaction::begin(
            Command::UploadMission(vec![waypoint(); 2], 5.0, tx),
            &mut wire,
            &mut tele,
            ControlGate {
                dry: true,
                neutral_open: true,
            },
            &log,
        )
        .unwrap();
        let apm::MavMessage::MISSION_COUNT(count) = read_message(&sock) else {
            panic!("mission count")
        };
        // ArduPilot: home item, speed item and the two waypoints.
        assert_eq!(
            (count.target_system, count.target_component, count.count),
            (23, 1, 4)
        );
        let req = |seq, target_system, target_component| {
            apm::MavMessage::MISSION_REQUEST_INT(apm::MISSION_REQUEST_INT_DATA {
                seq,
                target_system,
                target_component,
            })
        };
        let ack = apm::MavMessage::MISSION_ACK(apm::MISSION_ACK_DATA {
            target_system: GCS_SYSID,
            target_component: 0,
            mavtype: apm::MavMissionResult::MAV_MISSION_ACCEPTED,
        });
        assert!(!addressed_to_us(&req(0, 21, 0), &[]));
        assert!(!addressed_to_us(&req(0, GCS_SYSID, 12), &[]));
        assert!(!addressed_to_us(
            &req(0, GCS_SYSID, 0),
            &[0, 0, GCS_SYSID, 0, 1]
        ));
        assert!(!addressed_to_us(&ack, &[GCS_SYSID, 0, 0, 2]));
        assert!(!op.poll(&mut wire, &mut tele, Some(&ack), &log));
        assert!(!op.poll(&mut wire, &mut tele, Some(&req(1, GCS_SYSID, 0)), &log));
        assert_eq!(wire.tx, 1);
        for seq in [0, 0, 1, 2, 3] {
            assert!(!op.poll(&mut wire, &mut tele, Some(&req(seq, GCS_SYSID, 0)), &log));
            let apm::MavMessage::MISSION_ITEM_INT(item) = read_message(&sock) else {
                panic!("requested item")
            };
            assert_eq!(
                (
                    item.target_system,
                    item.target_component,
                    item.seq,
                    item.current,
                    item.command
                ),
                (
                    23,
                    1,
                    seq,
                    0,
                    [
                        apm::MavCmd::MAV_CMD_NAV_WAYPOINT,
                        apm::MavCmd::MAV_CMD_DO_CHANGE_SPEED,
                        apm::MavCmd::MAV_CMD_NAV_WAYPOINT,
                        apm::MavCmd::MAV_CMD_NAV_WAYPOINT,
                    ][usize::from(seq)]
                )
            );
            if seq == 0 {
                assert!(!op.poll(&mut wire, &mut tele, Some(&ack), &log));
            }
        }
        assert!(rx.try_recv().is_err());
        tele.armed = true;
        assert!(op.poll(&mut wire, &mut tele, Some(&ack), &log));
        assert!(rx.try_recv().unwrap().is_err());
    }

    #[test]
    fn upload_gate_is_one_predicate_and_fence_type_is_not_encoded() {
        let open = MissionUploadFacts {
            session_live: true,
            armed: false,
            standby: true,
            on_ground: true,
            in_air: false,
        };
        assert_ne!(MAV_STATE_STANDBY, 0);
        assert!(mission_upload_allowed(open));
        assert!(!mission_upload_allowed(MissionUploadFacts {
            session_live: false,
            ..open
        }));
        assert!(!mission_upload_allowed(MissionUploadFacts {
            armed: true,
            ..open
        }));
        assert!(!mission_upload_allowed(MissionUploadFacts {
            standby: false,
            ..open
        }));
        assert!(!mission_upload_allowed(MissionUploadFacts {
            on_ground: false,
            ..open
        }));
        assert!(!mission_upload_allowed(MissionUploadFacts {
            in_air: true,
            ..open
        }));
        let mut osd = crate::flight::decode_osd(&[0u8; 39]).unwrap();
        osd.on_ground = true;
        osd.in_air = false;
        osd.motor_on = false;
        osd.latest_cmd = MAV_STATE_STANDBY;
        assert!(mission_upload_allowed(mission_upload_facts(
            true,
            Some(&osd)
        )));
        osd.latest_cmd = 0;
        assert!(!mission_upload_allowed(mission_upload_facts(
            true,
            Some(&osd)
        )));
        assert!(!mission_upload_allowed(mission_upload_facts(true, None)));

        assert_eq!(
            <apm::MavMessage as mavlink::Message>::extra_crc(44),
            221,
            "MISSION_COUNT CRC extra"
        );
        let header = mavlink::MavHeader {
            system_id: 255,
            component_id: 190,
            sequence: 0,
        };
        let count = apm::MavMessage::MISSION_COUNT(apm::MISSION_COUNT_DATA {
            count: 1,
            target_system: 1,
            target_component: 1,
        });
        let item = apm::MavMessage::MISSION_ITEM_INT(apm::MISSION_ITEM_INT_DATA {
            param1: 0.0,
            param2: 0.0,
            param3: 0.0,
            param4: 0.0,
            x: 0,
            y: 0,
            z: 10.0,
            seq: 0,
            command: apm::MavCmd::MAV_CMD_NAV_WAYPOINT,
            target_system: 1,
            target_component: 1,
            frame: apm::MavFrame::MAV_FRAME_GLOBAL_RELATIVE_ALT,
            current: 0,
            autocontinue: 1,
        });
        // Un resultado distinto de cero evita que MAVLink 2 recorte el último byte.
        // `mission_type=1` alargaría COUNT a 5, ITEM a 38 y ACK a 4. El struct no tiene ese campo.
        let ack = apm::MavMessage::MISSION_ACK(apm::MISSION_ACK_DATA {
            target_system: 1,
            target_component: 1,
            mavtype: apm::MavMissionResult::MAV_MISSION_INVALID,
        });
        let mut frame = Vec::new();
        mavlink::write_v2_msg(&mut frame, header, &count).unwrap();
        assert_eq!(frame[1], 4, "COUNT without mission_type");
        frame.clear();
        mavlink::write_v2_msg(&mut frame, header, &item).unwrap();
        assert_eq!(frame[1], 37, "ITEM_INT without mission_type");
        frame.clear();
        mavlink::write_v2_msg(&mut frame, header, &ack).unwrap();
        assert_eq!(frame[1], 3, "ACK without mission_type");

        let peer = Peer {
            addr: "127.0.0.1:1".parse().unwrap(),
            system: 1,
            component: 1,
        };
        for command in [
            apm::MavCmd::MAV_CMD_DO_SET_MODE,
            apm::MavCmd::MAV_CMD_MISSION_START,
        ] {
            let msg = command_long(peer, command, 1.0, 0.0, 0.0, 0.0);
            assert!(outbound_allowed(&msg).is_err(), "{command:?}");
        }
    }

    #[test]
    fn upload_rejects_non_finite_or_invalid_coordinates_before_transmission() {
        for wp in [
            crate::mission_plan::Waypoint {
                lat: f64::NAN,
                ..waypoint()
            },
            crate::mission_plan::Waypoint {
                lon: 190.,
                ..waypoint()
            },
            crate::mission_plan::Waypoint {
                alt_m: f64::MAX,
                ..waypoint()
            },
            crate::mission_plan::Waypoint {
                hold_s: -1.,
                ..waypoint()
            },
            crate::mission_plan::Waypoint {
                alt_m: 121.,
                ..waypoint()
            },
            crate::mission_plan::Waypoint {
                alt_m: 4.,
                ..waypoint()
            },
            crate::mission_plan::Waypoint {
                hold_s: 601.,
                ..waypoint()
            },
        ] {
            assert!(validate_upload(&[wp]).is_err());
        }
    }

    #[test]
    fn stop_interrupts_an_unanswered_upload() {
        let vehicle = MockVehicle::spawn_with(false, false);
        let mut cfg = test_cfg("cancel-upload");
        cfg.dry = true;
        let mut s = MavlinkSession::new(vehicle.endpoint(), cfg);
        s.start();
        let deadline = Instant::now() + Duration::from_secs(5);
        while s.snapshot().osd.is_none() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        let rx = s.upload_mission(&[waypoint()], 5.0).unwrap();
        while s.snapshot().tx_packets == 0 && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(s.snapshot().tx_packets > 0);
        let start = Instant::now();
        s.stop();
        assert!(start.elapsed() < Duration::from_secs(2));
        assert!(rx.try_recv().is_err());
        assert!(s.snapshot().osd.is_none());
        assert!(s.snapshot().dry);
    }

    type SeenItem = (u16, u16, i32, i32, f32, f32, f32, u8);

    const PX4_LAND: u32 = 4 << 16 | 6 << 24;

    #[derive(Default)]
    struct Observed {
        heartbeats: AtomicU64,
        manual: AtomicU64,
        commands: AtomicU64,
        forced: AtomicBool,
        forbidden: AtomicU64,
        nonneutral: AtomicU64,
        arms: AtomicU64,
        takeoffs: AtomicU64,
        /// NAV_LAND commands that reached the vehicle, applied or not.
        land_sends: AtomicU64,
        /// NAV_LAND commands the vehicle applied.
        lands: AtomicU64,
        /// COMMAND_LONGs still to lose before the vehicle sees them.
        cmd_drop: AtomicU64,
        /// COMMAND_ACKs still to swallow after the command took effect.
        ack_drop: AtomicU64,
        /// Raw `MAV_RESULT` for NAV_LAND / DISARM; negative means ACCEPTED.
        deny_with: AtomicI32,
        /// `custom_mode` the vehicle reports; NAV_LAND moves it to LAND.
        mode: AtomicU32,
        /// Raw `MAV_AUTOPILOT` of the heartbeat.
        autopilot: AtomicU8,
        charge: AtomicU8,
        /// The command that does not get it off the ground and what it says of it.
        refuses: Mutex<Option<(apm::MavCmd, &'static str)>>,
        /// Only a heartbeat until a message is asked for, like ArduPilot out of the box.
        quiet: AtomicBool,
        /// The message that never arrives.
        mute: AtomicU32,
        /// Throttle of the last MANUAL_CONTROL, from 0 to 1000.
        throttle: AtomicI32,
        /// The other three sticks, and when one of them last jumped.
        sticks: Mutex<([i16; 3], Option<Instant>)>,
        /// (message, period in µs) of every telemetry request.
        asked: Mutex<Vec<(u32, u32)>>,
        /// (seq, command, x, y, z, param1, param2, frame) of every MISSION_ITEM_INT.
        items: Mutex<Vec<SeenItem>>,
        /// `count` of the last MISSION_COUNT.
        count: AtomicU32,
        ids: Mutex<Vec<u32>>,
    }

    impl Observed {
        fn new() -> Self {
            Self {
                deny_with: AtomicI32::new(-1),
                mode: AtomicU32::new(2),
                charge: AtomicU8::new(78),
                autopilot: AtomicU8::new(apm::MavAutopilot::MAV_AUTOPILOT_ARDUPILOTMEGA as u8),
                mute: AtomicU32::new(u32::MAX),
                ..Default::default()
            }
        }

        fn sends(&self, message: u32) -> bool {
            self.mute.load(Ordering::SeqCst) != message
                && (!self.quiet.load(Ordering::SeqCst)
                    || message == 0
                    || self.asked.lock().unwrap().iter().any(|a| a.0 == message))
        }
    }

    /// Vehículo mock: escucha en un puerto efímero, manda HEARTBEAT+telemetría
    /// y confirma solo comandos de la lista blanca. Un comando desconocido no
    /// se disfraza de aterrizaje.
    struct MockVehicle {
        observed: Arc<Observed>,
        shutdown: Arc<AtomicBool>,
        pause: Arc<AtomicBool>,
        handle: Option<std::thread::JoinHandle<()>>,
        /// Puerto libre elegido por el SO (el driver hace udpin ahí).
        port: u16,
    }

    impl MockVehicle {
        fn spawn(reply_ack: bool) -> Self {
            Self::spawn_with(reply_ack, true)
        }

        fn spawn_with(reply_ack: bool, armed: bool) -> Self {
            // Puerto LIBRE elegido y soltado: el driver hace udpin ahí. El mock
            // envía desde un socket propio efímero hacia ese puerto.
            let port = {
                let s = UdpSocket::bind("127.0.0.1:0").unwrap();
                s.local_addr().unwrap().port()
            };
            let shutdown = Arc::new(AtomicBool::new(false));
            let shutdown2 = shutdown.clone();
            let pause = Arc::new(AtomicBool::new(false));
            let pause2 = pause.clone();
            let motors = Arc::new(AtomicBool::new(armed));
            let airborne = Arc::new(AtomicBool::new(armed));
            let observed = Arc::new(Observed::new());
            let received = observed.clone();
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
                    let mut mission_expected: u16 = 0;
                    let mut mission_received: u16 = 0;
                    let t0 = Instant::now();
                    while !shutdown2.load(Ordering::SeqCst) {
                        if pause2.load(Ordering::SeqCst) {
                            std::thread::sleep(Duration::from_millis(50));
                            continue;
                        }
                        // HEARTBEAT + telemetría a ~20 Hz al puerto del driver.
                        let motors_on = motors.load(Ordering::SeqCst);
                        let in_air = airborne.load(Ordering::SeqCst);
                        let base_mode = if motors_on {
                            apm::MavModeFlag::MAV_MODE_FLAG_SAFETY_ARMED
                                | apm::MavModeFlag::MAV_MODE_FLAG_CUSTOM_MODE_ENABLED
                        } else {
                            apm::MavModeFlag::MAV_MODE_FLAG_CUSTOM_MODE_ENABLED
                        };
                        let hb = apm::MavMessage::HEARTBEAT(apm::HEARTBEAT_DATA {
                            custom_mode: received.mode.load(Ordering::SeqCst),
                            mavtype: apm::MavType::MAV_TYPE_QUADROTOR,
                            autopilot: if received.autopilot.load(Ordering::SeqCst)
                                == apm::MavAutopilot::MAV_AUTOPILOT_PX4 as u8
                            {
                                apm::MavAutopilot::MAV_AUTOPILOT_PX4
                            } else {
                                apm::MavAutopilot::MAV_AUTOPILOT_ARDUPILOTMEGA
                            },
                            base_mode,
                            system_status: if in_air {
                                apm::MavState::MAV_STATE_ACTIVE
                            } else {
                                apm::MavState::MAV_STATE_STANDBY
                            },
                            mavlink_version: 3,
                        });
                        let header = mavlink::MavHeader {
                            system_id: 1,
                            component_id: 1,
                            sequence: seq,
                        };
                        seq = seq.wrapping_add(1);
                        if received.sends(0) {
                            send_raw(&sock, dst, &header, &hb);
                        }
                        let att = apm::MavMessage::ATTITUDE(apm::ATTITUDE_DATA {
                            time_boot_ms: t0.elapsed().as_millis() as u32,
                            roll: 0.05,
                            pitch: -0.1,
                            yaw: 1.2,
                            rollspeed: 0.0,
                            pitchspeed: 0.0,
                            yawspeed: 0.0,
                        });
                        if received.sends(30) {
                            send_raw(&sock, dst, &header, &att);
                        }
                        let pos =
                            apm::MavMessage::GLOBAL_POSITION_INT(apm::GLOBAL_POSITION_INT_DATA {
                                time_boot_ms: t0.elapsed().as_millis() as u32,
                                lat: 404_167_750, // 40.416775 * 1e7
                                lon: -37_037_920, // -3.703792 * 1e7
                                alt: 65_000,      // 65 m MSL
                                relative_alt: if in_air { 12_345 } else { 0 },
                                vx: 150,     // 1.5 m/s este
                                vy: -50,     // -0.5 m/s norte
                                vz: -100,    // -1.0 m/s (NED: subiendo)
                                hdg: 12_000, // 120.00 deg
                            });
                        if received.sends(33) {
                            send_raw(&sock, dst, &header, &pos);
                        }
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
                            battery_remaining: received.charge.load(Ordering::SeqCst) as i8,
                            drop_rate_comm: 0,
                            errors_comm: 0,
                            errors_count1: 0,
                            errors_count2: 0,
                            errors_count3: 0,
                            errors_count4: 0,
                        });
                        if received.sends(1) {
                            send_raw(&sock, dst, &header, &sys);
                        }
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
                        if received.sends(24) {
                            send_raw(&sock, dst, &header, &gps);
                        }
                        // Drain no bloqueante: COMMAND_LONG y protocolo de misión.
                        let mut dgram = [0u8; 512];
                        while let Ok((n, _src)) = sock.recv_from(&mut dgram) {
                            parse_and_ack(
                                &dgram[..n],
                                &sock,
                                dst,
                                &received,
                                reply_ack,
                                (&mut mission_expected, &mut mission_received),
                                (&motors, &airborne),
                            );
                        }
                        std::thread::sleep(Duration::from_millis(50));
                    }
                })
                .unwrap();
            Self {
                shutdown,
                pause,
                observed,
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

    fn warning(text: &str) -> apm::MavMessage {
        apm::MavMessage::STATUSTEXT(apm::STATUSTEXT_DATA {
            severity: apm::MavSeverity::MAV_SEVERITY_CRITICAL,
            text: text.into(),
        })
    }

    fn known_cmd(raw: u16) -> Option<apm::MavCmd> {
        Some(match raw {
            20 => apm::MavCmd::MAV_CMD_NAV_RETURN_TO_LAUNCH,
            21 => apm::MavCmd::MAV_CMD_NAV_LAND,
            22 => apm::MavCmd::MAV_CMD_NAV_TAKEOFF,
            176 => apm::MavCmd::MAV_CMD_DO_SET_MODE,
            300 => apm::MavCmd::MAV_CMD_MISSION_START,
            400 => apm::MavCmd::MAV_CMD_COMPONENT_ARM_DISARM,
            512 => apm::MavCmd::MAV_CMD_REQUEST_MESSAGE,
            _ => return None,
        })
    }

    /// Parsea COMMAND_LONG / MISSION_COUNT / MISSION_ITEM_INT de un datagrama v2.
    /// `DO_SET_MODE`, `MISSION_START` y `RC_CHANNELS_OVERRIDE` se rechazan.
    fn parse_and_ack(
        frame: &[u8],
        socket: &UdpSocket,
        dst: std::net::SocketAddr,
        observed: &Observed,
        reply_ack: bool,
        mission: (&mut u16, &mut u16),
        craft: (&AtomicBool, &AtomicBool),
    ) {
        let (mission_expected, mission_received) = mission;
        let (motors, airborne) = craft;
        if !reply_ack || frame.len() < 12 || frame[0] != 0xFD {
            return;
        }
        let header = mavlink::MavHeader {
            system_id: 1,
            component_id: 1,
            sequence: 0,
        };
        let msgid = u32::from_le_bytes([frame[7], frame[8], frame[9], 0]);
        observed.ids.lock().unwrap().push(msgid);
        let p = &frame[10..];
        match msgid {
            0 => {
                observed.heartbeats.fetch_add(1, Ordering::SeqCst);
            }
            69 => {
                observed.manual.fetch_add(1, Ordering::SeqCst);
                if p.len() >= 8 {
                    let x = i16::from_le_bytes([p[0], p[1]]);
                    let y = i16::from_le_bytes([p[2], p[3]]);
                    let z = i16::from_le_bytes([p[4], p[5]]);
                    observed.throttle.store(z.into(), Ordering::SeqCst);
                    let r = i16::from_le_bytes([p[6], p[7]]);
                    if x != 0 || y != 0 || r != 0 {
                        observed.nonneutral.fetch_add(1, Ordering::SeqCst);
                    }
                    let mut sticks = observed.sticks.lock().unwrap();
                    let moved = [x, y, r]
                        .iter()
                        .zip(sticks.0)
                        .any(|(a, b)| a.abs_diff(b) > 15);
                    *sticks = (
                        [x, y, r],
                        if moved {
                            Some(Instant::now())
                        } else {
                            sticks.1
                        },
                    );
                    // «Pilot took over using sticks», PX4 says, and it stops landing.
                    let recent = |at: Instant| at.elapsed() < Duration::from_millis(200);
                    if observed.mode.load(Ordering::SeqCst) == PX4_LAND
                        && sticks.1.is_some_and(recent)
                    {
                        observed.mode.store(3 << 16, Ordering::SeqCst);
                    }
                }
            }
            70 => {
                observed.forbidden.fetch_add(1, Ordering::SeqCst);
            }
            76 if p.len() >= 30 => {
                let param1 = f32::from_le_bytes([p[0], p[1], p[2], p[3]]);
                let param2 = f32::from_le_bytes([p[4], p[5], p[6], p[7]]);
                let cmd_raw = u16::from_le_bytes([p[28], p[29]]);
                if cmd_raw == apm::MavCmd::MAV_CMD_SET_MESSAGE_INTERVAL as u16 {
                    // Not an order: the tests count those apart.
                    let request = (param1 as u32, param2 as u32);
                    observed.asked.lock().unwrap().push(request);
                    return;
                }
                observed.commands.fetch_add(1, Ordering::SeqCst);
                let Some(cmd) = known_cmd(cmd_raw) else {
                    observed.forbidden.fetch_add(1, Ordering::SeqCst);
                    return;
                };
                let forbidden = matches!(
                    cmd,
                    apm::MavCmd::MAV_CMD_DO_SET_MODE | apm::MavCmd::MAV_CMD_MISSION_START
                );
                let forced = cmd == apm::MavCmd::MAV_CMD_COMPONENT_ARM_DISARM
                    && (param2 != 0.0 || param2.to_bits() == FORCE_ARM_MAGIC.to_bits());
                if forbidden {
                    observed.forbidden.fetch_add(1, Ordering::SeqCst);
                }
                if forced {
                    observed.forced.store(true, Ordering::SeqCst);
                }
                if cmd == apm::MavCmd::MAV_CMD_NAV_LAND {
                    observed.land_sends.fetch_add(1, Ordering::SeqCst);
                }
                let command_lost = observed
                    .cmd_drop
                    .try_update(Ordering::SeqCst, Ordering::SeqCst, |n| n.checked_sub(1))
                    .is_ok();
                if command_lost {
                    return;
                }
                let deny = observed.deny_with.load(Ordering::SeqCst);
                let arm = apm::MavCmd::MAV_CMD_COMPONENT_ARM_DISARM;
                let refused = *observed.refuses.lock().unwrap();
                let refused = if cmd == arm && param1 < 0.5 {
                    None
                } else if cmd == arm && observed.throttle.load(Ordering::SeqCst) != 0 {
                    // What ArduPilot does in any mode.
                    Some((cmd, "Arm: Throttle (RC3) is not neutral"))
                } else {
                    refused.filter(|(what, _)| *what == cmd)
                };
                let result = if forbidden || forced {
                    apm::MavResult::MAV_RESULT_DENIED
                } else if let Some((_, why)) = refused {
                    send_raw(socket, dst, &header, &warning(why));
                    apm::MavResult::MAV_RESULT_FAILED
                } else if deny >= 0
                    && matches!(
                        cmd,
                        apm::MavCmd::MAV_CMD_NAV_LAND | apm::MavCmd::MAV_CMD_COMPONENT_ARM_DISARM
                    )
                    && !(cmd == apm::MavCmd::MAV_CMD_COMPONENT_ARM_DISARM && param1 >= 0.5)
                {
                    match deny {
                        1 => apm::MavResult::MAV_RESULT_TEMPORARILY_REJECTED,
                        _ => apm::MavResult::MAV_RESULT_DENIED,
                    }
                } else {
                    match cmd {
                        apm::MavCmd::MAV_CMD_COMPONENT_ARM_DISARM if param1 >= 0.5 => {
                            motors.store(true, Ordering::SeqCst);
                            observed.arms.fetch_add(1, Ordering::SeqCst);
                        }
                        apm::MavCmd::MAV_CMD_COMPONENT_ARM_DISARM => {
                            motors.store(false, Ordering::SeqCst);
                            airborne.store(false, Ordering::SeqCst);
                        }
                        apm::MavCmd::MAV_CMD_NAV_TAKEOFF => {
                            if motors.load(Ordering::SeqCst) {
                                airborne.store(true, Ordering::SeqCst);
                            }
                            observed.takeoffs.fetch_add(1, Ordering::SeqCst);
                        }
                        apm::MavCmd::MAV_CMD_NAV_LAND => {
                            airborne.store(false, Ordering::SeqCst);
                            observed.lands.fetch_add(1, Ordering::SeqCst);
                            observed.mode.store(
                                if observed.autopilot.load(Ordering::SeqCst)
                                    == apm::MavAutopilot::MAV_AUTOPILOT_PX4 as u8
                                {
                                    PX4_LAND
                                } else {
                                    9
                                },
                                Ordering::SeqCst,
                            );
                        }
                        _ => {}
                    }
                    apm::MavResult::MAV_RESULT_ACCEPTED
                };
                let lost = observed
                    .ack_drop
                    .try_update(Ordering::SeqCst, Ordering::SeqCst, |n| n.checked_sub(1))
                    .is_ok();
                if !lost {
                    let ack = apm::MavMessage::COMMAND_ACK(apm::COMMAND_ACK_DATA {
                        command: cmd,
                        result,
                    });
                    send_raw(socket, dst, &header, &ack);
                }
            }
            44 if p.len() >= 2 => {
                // MISSION_COUNT: count (u16 LE)
                *mission_expected = u16::from_le_bytes([p[0], p[1]]);
                observed
                    .count
                    .store(u32::from(*mission_expected), Ordering::SeqCst);
                *mission_received = 0;
                if *mission_expected > 0 {
                    let req = apm::MavMessage::MISSION_REQUEST_INT(apm::MISSION_REQUEST_INT_DATA {
                        seq: 0,
                        target_system: GCS_SYSID,
                        target_component: 0,
                    });
                    send_raw(socket, dst, &header, &req);
                }
            }
            73 => {
                // Payload fields in wire order; v2 trims trailing zeros, so pad.
                let mut f = [0u8; 40];
                let n = usize::from(frame[1]).min(f.len());
                f[..n].copy_from_slice(&p[..n]);
                let f32_at = |i: usize| f32::from_le_bytes([f[i], f[i + 1], f[i + 2], f[i + 3]]);
                let i32_at = |i: usize| i32::from_le_bytes([f[i], f[i + 1], f[i + 2], f[i + 3]]);
                observed.items.lock().unwrap().push((
                    u16::from_le_bytes([f[28], f[29]]),
                    u16::from_le_bytes([f[30], f[31]]),
                    i32_at(16),
                    i32_at(20),
                    f32_at(24),
                    f32_at(0),
                    f32_at(4),
                    f[34],
                ));
                // MISSION_ITEM_INT recibido → pedir siguiente o enviar MISSION_ACK.
                *mission_received += 1;
                if *mission_received < *mission_expected {
                    let req = apm::MavMessage::MISSION_REQUEST_INT(apm::MISSION_REQUEST_INT_DATA {
                        seq: *mission_received,
                        target_system: GCS_SYSID,
                        target_component: 0,
                    });
                    send_raw(socket, dst, &header, &req);
                } else if *mission_expected > 0 {
                    let ack = apm::MavMessage::MISSION_ACK(apm::MISSION_ACK_DATA {
                        target_system: GCS_SYSID,
                        target_component: 0,
                        mavtype: apm::MavMissionResult::MAV_MISSION_ACCEPTED,
                    });
                    send_raw(socket, dst, &header, &ack);
                }
            }
            _ => {}
        }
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
            // The first position can precede both SYS_STATUS and GPS_RAW_INT.
            // Wait for all three independent packets before checking the units.
            if snap.stage == Stage::Live
                && snap.osd.as_ref().is_some_and(|osd| osd.sats != 0)
                && snap.batt.is_some()
            {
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
        assert_eq!(
            osd.height_ref,
            crate::flight::AltitudeReference::RelativeHome
        );
        assert!(
            osd.amsl_m.is_some(),
            "conservar AMSL de GLOBAL_POSITION_INT"
        );
        assert!(osd.motor_on, "armed del HEARTBEAT → motor_on");
        assert_eq!(osd.sats, 14);
        assert!(
            (osd.vgz - (-1.0)).abs() < 0.01,
            "vgz NED→cometa {}",
            osd.vgz
        );
        // North 1.5 and west 0.5 m/s, climbing; the nose at 1.2 rad.
        let near = |v: Option<f64>, want: f64| v.is_some_and(|v| (v - want).abs() < 0.01);
        assert!(near(snap.speed_ms, 1.581), "{:?}", snap.speed_ms);
        assert!(near(snap.vspeed_ms, 1.), "{:?}", snap.vspeed_ms);
        assert!(near(snap.heading_deg, 68.75), "{:?}", snap.heading_deg);
        assert_eq!(snap.fc_mode.as_deref(), Some("Altura fija"));
        assert_eq!(snap.dist_home_m, None, "it has not said where home is");
        assert_eq!(snap.flight_time_s, None, "it was already armed");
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

    #[test]
    fn safe_session_receives_telemetry_without_sending_sticks_or_arming() {
        let vehicle = MockVehicle::spawn_with(true, false);
        let mut cfg = test_cfg("safe");
        cfg.dry = true;
        let mut session = MavlinkSession::new(vehicle.endpoint(), cfg);
        session.start();
        let seen = &vehicle.observed;
        let deadline = Instant::now() + Duration::from_secs(8);
        while seen.heartbeats.load(Ordering::SeqCst) == 0 && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(50));
        }
        let snap = session.snapshot();
        assert!(snap.dry && snap.stage == Stage::Live && snap.osd.is_some());
        assert!(!session.request_takeoff());
        // Incluso si se saltara la UI, el transmisor debe rechazar Takeoff.
        // Disarm is deliberately allowed even in SEGURO (safety command).
        session.push(Command::Takeoff);
        session.push(Command::Land);
        // SEGURO is `dry`; the vehicle link is what grants the authority.
        assert_eq!(snap.authority, Some(LinkState::Granted));
        let before = seen.heartbeats.load(Ordering::SeqCst);
        while seen.heartbeats.load(Ordering::SeqCst) == before && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(50));
        }
        session.stop();
        assert!(before > 0 && seen.heartbeats.load(Ordering::SeqCst) > before);
        assert_eq!(seen.manual.load(Ordering::SeqCst), 0);
        assert_eq!(seen.commands.load(Ordering::SeqCst), 0);
    }

    /// La cola de comandos llega al engine: el mock responde COMMAND_ACK y el
    /// snapshot lo refleja en fc_ack.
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
        // El engine lo envía, el mock contesta ACCEPTED.
        session.push(Command::Disarm);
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
        assert!(!vehicle.observed.forced.load(Ordering::SeqCst));
        assert!(wait_until(3, || vehicle
            .observed
            .manual
            .load(Ordering::SeqCst)
            > 0));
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

    #[test]
    fn a_mode_is_named_only_for_the_vehicles_that_number_it_so() {
        use apm::{MavAutopilot::*, MavType::*};
        let read = |autopilot, kind, custom_mode, armed| {
            let tele = TeleState {
                autopilot: Some(autopilot),
                kind: Some(kind),
                custom_mode,
                custom_mode_enabled: true,
                armed,
                ..Default::default()
            };
            tele.mode()
        };
        let mode = |autopilot, kind, number| read(autopilot, kind, number, true);
        for (number, name) in [
            (0, "Estabilizado"),
            (2, "Altura fija"),
            (3, "Siguiendo el plan"),
            (4, "Guiado"),
            (6, RETURNING),
            (9, LANDING),
            (16, "Posición fija"),
        ] {
            let read = mode(MAV_AUTOPILOT_ARDUPILOTMEGA, MAV_TYPE_QUADROTOR, number);
            assert_eq!(read, Some(name), "copter mode {number}");
        }
        for (main, sub, name) in [
            (3, 0, "Posición fija"),
            (4, 2, "Despegando"),
            (4, 4, "Siguiendo el plan"),
            (4, 5, RETURNING),
            (4, 6, LANDING),
        ] {
            let read = mode(
                MAV_AUTOPILOT_PX4,
                MAV_TYPE_QUADROTOR,
                (main << 16) | (sub << 24),
            );
            assert_eq!(read, Some(name), "PX4 mode {main}/{sub}");
        }
        // SPORT and AUTOTUNE have no name here, and LOITER or GUIDED of a plane must
        // not read as a landing: they used to borrow the numbers of the Neo.
        for (kind, number) in [
            (MAV_TYPE_QUADROTOR, 13),
            (MAV_TYPE_QUADROTOR, 15),
            (MAV_TYPE_FIXED_WING, 9),
            (MAV_TYPE_FIXED_WING, 12),
            (MAV_TYPE_FIXED_WING, 15),
        ] {
            assert_eq!(mode(MAV_AUTOPILOT_ARDUPILOTMEGA, kind, number), None);
        }
        // On the ground with its motors stopped, it is not landing any more.
        for (number, name) in [(0, Some("Estabilizado")), (3, None), (6, None), (9, None)] {
            let parked = read(
                MAV_AUTOPILOT_ARDUPILOTMEGA,
                MAV_TYPE_QUADROTOR,
                number,
                false,
            );
            assert_eq!(parked, name, "copter mode {number}");
        }
    }

    #[test]
    fn the_osd_only_says_landing_or_going_home_when_the_vehicle_does() {
        let (_, mut tele) = live_peer("127.0.0.1:1".parse().unwrap());
        let now = Instant::now();
        tele.autopilot = Some(apm::MavAutopilot::MAV_AUTOPILOT_ARDUPILOTMEGA);
        tele.kind = Some(apm::MavType::MAV_TYPE_QUADROTOR);
        tele.armed = true;
        for (number, name) in [(6, "GoHome"), (9, "AutoLanding"), (13, ""), (15, "")] {
            tele.custom_mode = number;
            let osd = tele.to_osd(now).unwrap();
            let said = osd.flyc_state_name();
            let known = ["GoHome", "AutoLanding", "AttiLanding", "FORCE_LANDING"];
            assert_eq!(known.contains(&said.as_str()), !name.is_empty(), "{said}");
            assert!(name.is_empty() || said == name, "{number}: {said}");
        }
    }

    #[test]
    fn a_vehicle_that_only_sends_its_heartbeat_is_asked_for_the_rest() {
        let vehicle = MockVehicle::spawn_with(true, true);
        let seen = &vehicle.observed;
        seen.quiet.store(true, Ordering::SeqCst);
        let mut cfg = test_cfg("quiet");
        cfg.dry = true;
        let mut session = MavlinkSession::new(vehicle.endpoint(), cfg);
        session.start();
        assert!(
            wait_until(8, || {
                let snap = session.snapshot();
                snap.batt.is_some() && snap.osd.is_some_and(|o| o.sats == 14 && o.roll > 0.)
            }),
            "it never sent its telemetry"
        );
        session.stop();
        let mut asked = seen.asked.lock().unwrap().clone();
        asked.sort_unstable();
        asked.dedup();
        let mut wanted = STREAMS.to_vec();
        wanted.sort_unstable();
        assert_eq!(asked, wanted);
        // Data is all it asked for.
        assert_eq!(seen.commands.load(Ordering::SeqCst), 0);
        assert_eq!(seen.manual.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn only_the_telemetry_that_does_not_arrive_is_missing() {
        let (_, mut tele) = live_peer("127.0.0.1:1".parse().unwrap());
        let now = Instant::now();
        let ids = |tele: &TeleState, now| tele.missing(now).map(|(id, _)| id).collect::<Vec<_>>();
        assert_eq!(ids(&tele, now), [30, 1, 24, 245, 242]);
        for msg in [
            apm::MavMessage::ATTITUDE(Default::default()),
            apm::MavMessage::SYS_STATUS(Default::default()),
            apm::MavMessage::GPS_RAW_INT(Default::default()),
            apm::MavMessage::EXTENDED_SYS_STATE(Default::default()),
            apm::MavMessage::HOME_POSITION(Default::default()),
        ] {
            ingest(&mut tele, &msg, now);
        }
        assert!(ids(&tele, now).is_empty());
        // Home is sent once. The rest has to keep coming.
        let later = now + Duration::from_secs(5);
        assert_eq!(ids(&tele, later), [30, 33, 1, 24, 245]);
    }

    #[test]
    fn the_flight_is_timed_from_the_moment_it_is_seen_to_arm() {
        let beat = |tele: &mut TeleState, armed, at| {
            let mut hb = heartbeat();
            let apm::MavMessage::HEARTBEAT(body) = &mut hb else {
                unreachable!()
            };
            body.base_mode = if armed {
                apm::MavModeFlag::MAV_MODE_FLAG_SAFETY_ARMED
            } else {
                apm::MavModeFlag::empty()
            };
            ingest(tele, &hb, at);
        };
        let t0 = Instant::now();
        let at = |s| t0 + Duration::from_secs(s);
        let mut joined = TeleState::default();
        beat(&mut joined, true, at(0));
        beat(&mut joined, true, at(1));
        assert!(joined.flight_t0.is_none(), "nobody saw it arm");
        let mut tele = TeleState::default();
        beat(&mut tele, false, at(0));
        beat(&mut tele, true, at(1));
        beat(&mut tele, true, at(2));
        assert_eq!(tele.flight_t0, Some(at(1)));
        beat(&mut tele, false, at(3));
        assert!(tele.flight_t0.is_none());
    }

    /// Subida de misión MAVLink bloqueada en vuelo (armado) y aceptada en tierra.
    #[test]
    fn mavlink_mission_upload_ground_only_and_roundtrip() {
        use crate::mission_plan::Waypoint;
        let wps = vec![
            Waypoint {
                lat: 40.4167,
                lon: -3.7037,
                alt_m: 35.0,
                hold_s: 2.0,
                photo: true,
            },
            Waypoint {
                lat: 40.4172,
                lon: -3.7031,
                alt_m: 40.0,
                hold_s: 0.0,
                photo: false,
            },
        ];

        // 1. Vehículo armado en vuelo → bloqueado inmediatamente.
        let armed = MockVehicle::spawn_with(true, true);
        let mut s_armed = MavlinkSession::new(armed.endpoint(), test_cfg("mission-armed"));
        s_armed.start();
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            if s_armed.snapshot().stage == Stage::Live && s_armed.snapshot().osd.is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(s_armed.upload_mission(&wps, 5.0).is_err());
        s_armed.stop();

        // 2. Vehículo en tierra y desarmado → handshake completo hasta MISSION_ACK.
        let ground = MockVehicle::spawn_with(true, false);
        let mut s_ground = MavlinkSession::new(ground.endpoint(), test_cfg("mission-ground"));
        s_ground.start();
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            if s_ground.snapshot().stage == Stage::Live && s_ground.snapshot().osd.is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let rx = s_ground
            .upload_mission(&wps, 5.0)
            .expect("en tierra debe encolar subida");
        let res = rx
            .recv_timeout(Duration::from_secs(5))
            .expect("debe llegar respuesta de subida");
        assert_eq!(res, Ok(2));
        s_ground.stop();
    }

    #[test]
    fn mavlink_land_blocked_on_ground_and_queued_only_with_motors_in_air() {
        let s = MavlinkSession::new(String::new(), test_cfg("land"));
        let mut ground = crate::flight::decode_osd(&[0u8; 39]).unwrap();
        ground.motor_on = false;
        ground.in_air = false;
        ground.on_ground = true;
        {
            let mut snap = s.shared.snapshot.lock().unwrap();
            snap.stage = Stage::Live;
            snap.osd = Some(ground.clone());
            snap.dry = false;
        }
        s.request_land();
        assert!(s.pending.lock().unwrap().is_empty());
        assert!(s
            .snapshot()
            .takeoff_refusal
            .contains("motores están parados"));

        let mut air = ground;
        air.motor_on = true;
        air.in_air = true;
        s.shared.snapshot.lock().unwrap().osd = Some(air);
        s.request_land();
        assert!(matches!(
            s.pending.lock().unwrap().front(),
            Some((_, Command::Land))
        ));
    }

    fn gate_open() -> ControlGate {
        ControlGate {
            dry: false,
            neutral_open: true,
        }
    }

    #[test]
    fn voltage_alone_never_allows_takeoff() {
        use crate::drivers::neo::PreflightHold;
        let mut s = crate::demo::demo_snapshot();
        s.method = "mavlink".into();
        s.dry = false;
        s.serial_hex = "sys1".into();
        s.authority = Some(LinkState::Granted);
        s.osd_age_s = Some(0.01);
        s.batt.as_mut().unwrap().soc = Battery::UNKNOWN_PERCENT;
        assert_eq!(s.battery_percent(), None);
        assert_eq!(s.preflight_hold(15), Some(PreflightHold::MissingBattery));
        s.batt.as_mut().unwrap().soc = 0;
        assert_eq!(s.preflight_hold(15), Some(PreflightHold::LowBattery(0, 15)));
    }

    #[test]
    fn sys_status_keeps_independent_measurements_and_real_zeroes() {
        let (_, mut tele) = live_peer("127.0.0.1:1".parse().unwrap());
        let now = Instant::now();
        for (mv, ma, pct, expected) in [
            (u16::MAX, -1, 33, Some((None, None, Some(33)))),
            (7400, 0, -1, Some((Some(7400), Some(0), None))),
            (7300, -2, 0, Some((Some(7300), Some(-20), Some(0)))),
            (u16::MAX, -1, -1, None),
        ] {
            ingest(
                &mut tele,
                &apm::MavMessage::SYS_STATUS(apm::SYS_STATUS_DATA {
                    voltage_battery: mv,
                    current_battery: ma,
                    battery_remaining: pct,
                    ..Default::default()
                }),
                now,
            );
            assert_eq!(
                tele.batt(now).map(|b| (
                    b.measured_voltage_mv(),
                    b.measured_current_ma(),
                    b.percent()
                )),
                expected
            );
        }
    }

    fn live_peer(addr: SocketAddr) -> (Peer, TeleState) {
        let peer = Peer {
            addr,
            system: 1,
            component: AUTOPILOT_COMPONENT,
        };
        let now = Instant::now();
        let mut tele = TeleState {
            peer: Some(peer),
            ..Default::default()
        };
        ingest(&mut tele, &heartbeat(), now);
        ingest(
            &mut tele,
            &apm::MavMessage::GLOBAL_POSITION_INT(Default::default()),
            now,
        );
        (peer, tele)
    }

    fn allowed_samples(peer: Peer) -> Vec<apm::MavMessage> {
        let zeros = [0u8; 16];
        vec![
            gcs_heartbeat(),
            apm::MavMessage::PARAM_REQUEST_READ(apm::PARAM_REQUEST_READ_DATA {
                target_system: peer.system,
                target_component: peer.component,
                param_id: zeros.into(),
                param_index: -1,
            }),
            apm::MavMessage::PARAM_REQUEST_LIST(apm::PARAM_REQUEST_LIST_DATA {
                target_system: peer.system,
                target_component: peer.component,
            }),
            apm::MavMessage::MISSION_COUNT(apm::MISSION_COUNT_DATA {
                count: 1,
                target_system: peer.system,
                target_component: peer.component,
            }),
            apm::MavMessage::MANUAL_CONTROL(neutral_manual(peer)),
            apm::MavMessage::MISSION_ITEM_INT(apm::MISSION_ITEM_INT_DATA {
                param1: 0.0,
                param2: 0.0,
                param3: 0.0,
                param4: 0.0,
                x: 0,
                y: 0,
                z: 2.0,
                seq: 0,
                command: apm::MavCmd::MAV_CMD_NAV_WAYPOINT,
                target_system: peer.system,
                target_component: peer.component,
                frame: apm::MavFrame::MAV_FRAME_GLOBAL_RELATIVE_ALT,
                current: 0,
                autocontinue: 1,
            }),
            arm_command(peer, true),
            command_long(
                peer,
                apm::MavCmd::MAV_CMD_NAV_TAKEOFF,
                0.0,
                0.0,
                f32::NAN,
                2.0,
            ),
            command_long(peer, apm::MavCmd::MAV_CMD_NAV_LAND, 0.0, 0.0, f32::NAN, 0.0),
            stream_command(peer, STREAMS[0]),
            command_long(
                peer,
                apm::MavCmd::MAV_CMD_NAV_RETURN_TO_LAUNCH,
                0.0,
                0.0,
                f32::NAN,
                0.0,
            ),
        ]
    }

    #[allow(deprecated)]
    #[test]
    fn outbound_whitelist_matches_ids_and_rejects_unexpected_commands() {
        let sock = socket();
        let mut wire = Wire::open("udpin:127.0.0.1:0").unwrap();
        let peer = Peer {
            addr: sock.local_addr().unwrap(),
            system: 1,
            component: 1,
        };
        let samples = allowed_samples(peer);
        let mut ids: Vec<u32> = samples
            .iter()
            .map(|msg| outbound_allowed(msg).unwrap())
            .collect();
        for msg in &samples {
            wire.send(peer, msg).unwrap();
        }
        ids.sort_unstable();
        ids.dedup();
        let mut expected = OUTBOUND_IDS.to_vec();
        expected.sort_unstable();
        assert_eq!(
            ids, expected,
            "los IDs salientes tienen que ser exactamente la lista blanca"
        );
        assert_eq!(wire.tx as usize, samples.len());
        let sent = wire.tx;

        let rejected = [
            command_long(peer, apm::MavCmd::MAV_CMD_DO_SET_MODE, 1.0, 0.0, 0.0, 0.0),
            command_long(peer, apm::MavCmd::MAV_CMD_MISSION_START, 0.0, 0.0, 0.0, 0.0),
            command_long(
                peer,
                apm::MavCmd::MAV_CMD_COMPONENT_ARM_DISARM,
                1.0,
                FORCE_ARM_MAGIC,
                0.0,
                0.0,
            ),
            apm::MavMessage::RC_CHANNELS_OVERRIDE(Default::default()),
            apm::MavMessage::SET_MODE(apm::SET_MODE_DATA {
                target_system: peer.system,
                base_mode: apm::MavModeFlag::empty(),
                custom_mode: 4,
            }),
            // Neither another message nor these ones faster than they are used.
            stream_command(peer, (0, 0)),
            stream_command(peer, (30, 1_000)),
            stream_command(peer, (253, 100_000)),
            command_long(
                peer,
                apm::MavCmd::MAV_CMD_REQUEST_MESSAGE,
                0.0,
                0.0,
                0.0,
                0.0,
            ),
        ];
        for msg in &rejected {
            assert!(outbound_allowed(msg).is_err(), "{}", msg.message_name());
            assert!(wire.send(peer, msg).is_err(), "{}", msg.message_name());
        }
        assert_eq!(wire.tx, sent);
        assert_eq!(wire.rejected as usize, rejected.len());
        assert_eq!(dronebridge_preset("10.0.0.8"), "udpout:10.0.0.8:14550");
        assert!(Wire::open("serial:/dev/ttyUSB0").is_err());
        assert!(Wire::open("serial:COM3").is_err());
    }

    #[test]
    fn neutral_hold_is_a_quarter_second_and_a_deflection_restarts_it() {
        let mut open = false;
        let mut since = None;
        let t0 = Instant::now();
        assert!(!update_neutral_gate(
            &mut open,
            &mut since,
            [0.8, 0.0, 0.0, 0.0],
            t0
        ));
        assert!(!update_neutral_gate(&mut open, &mut since, [0.0; 4], t0));
        assert!(!update_neutral_gate(
            &mut open,
            &mut since,
            [0.0; 4],
            t0 + Duration::from_millis(249)
        ));
        assert!(update_neutral_gate(
            &mut open,
            &mut since,
            [0.0; 4],
            t0 + Duration::from_millis(250)
        ));

        open = false;
        since = None;
        assert!(!update_neutral_gate(&mut open, &mut since, [0.0; 4], t0));
        assert!(!update_neutral_gate(
            &mut open,
            &mut since,
            [0.9, 0.0, 0.0, 0.0],
            t0 + Duration::from_millis(200)
        ));
        assert!(!update_neutral_gate(
            &mut open,
            &mut since,
            [0.0; 4],
            t0 + Duration::from_millis(500)
        ));
        assert!(update_neutral_gate(
            &mut open,
            &mut since,
            [0.0; 4],
            t0 + Duration::from_millis(750)
        ));
        let mut tele = TeleState::default();
        assert!(!arm_confirmed(&tele));
        tele.warning = Some(("ARMED".into(), Instant::now()));
        assert!(!arm_confirmed(&tele), "STATUSTEXT ARMED no confirma armado");
        tele.warning = Some(("NOT ARMED".into(), Instant::now()));
        assert!(!arm_confirmed(&tele));
        tele.armed = true;
        assert!(arm_confirmed(&tele));
    }

    #[test]
    fn dronebridge_heartbeat_does_not_open_control_and_ack_is_component_1() {
        let mut wire = Wire::open("udpin:127.0.0.1:0").unwrap();
        let remote = socket();
        let mut tele = TeleState::default();
        let bridge = apm::MavMessage::HEARTBEAT(apm::HEARTBEAT_DATA {
            custom_mode: 0,
            mavtype: apm::MavType::MAV_TYPE_ONBOARD_CONTROLLER,
            autopilot: apm::MavAutopilot::MAV_AUTOPILOT_INVALID,
            base_mode: apm::MavModeFlag::empty(),
            system_status: apm::MavState::MAV_STATE_ACTIVE,
            mavlink_version: 3,
        });
        let now = Instant::now();
        let deliver = |wire: &mut Wire,
                       tele: &mut TeleState,
                       header: mavlink::MavHeader,
                       msg: &apm::MavMessage| {
            let mut frame = Vec::new();
            mavlink::write_v2_msg(&mut frame, header, msg).unwrap();
            wire.datagram(
                tele,
                remote.local_addr().unwrap(),
                &frame,
                now,
                |_, _, _| {},
            );
        };
        deliver(
            &mut wire,
            &mut tele,
            header(1, DRONEBRIDGE_COMPONENT),
            &bridge,
        );
        deliver(
            &mut wire,
            &mut tele,
            header(1, DRONEBRIDGE_COMPONENT),
            &apm::MavMessage::GLOBAL_POSITION_INT(Default::default()),
        );
        assert!(tele.bridge_at.is_some());
        assert!(tele.peer.is_none() && !tele.live(now) && tele.to_osd(now).is_none());
        deliver(
            &mut wire,
            &mut tele,
            header(1, AUTOPILOT_COMPONENT),
            &heartbeat(),
        );
        assert_eq!(tele.peer.unwrap().component, AUTOPILOT_COMPONENT);
        assert!(tele.live(now));
        let before = wire.rx;
        let ack = apm::MavMessage::COMMAND_ACK(apm::COMMAND_ACK_DATA {
            command: apm::MavCmd::MAV_CMD_COMPONENT_ARM_DISARM,
            result: apm::MavResult::MAV_RESULT_ACCEPTED,
        });
        deliver(&mut wire, &mut tele, header(1, DRONEBRIDGE_COMPONENT), &ack);
        assert_eq!(wire.rx, before);
        assert!(tele.ack_component.is_none());
        deliver(&mut wire, &mut tele, header(1, AUTOPILOT_COMPONENT), &ack);
        assert_eq!(wire.rx, before + 1);
        assert_eq!(tele.ack_component, Some(AUTOPILOT_COMPONENT));
        assert!(!command_ack_trusted(true, DRONEBRIDGE_COMPONENT, Some(1)));
        assert!(command_ack_trusted(true, AUTOPILOT_COMPONENT, Some(1)));
    }

    fn ack_msg(command: apm::MavCmd, result: apm::MavResult) -> apm::MavMessage {
        apm::MavMessage::COMMAND_ACK(apm::COMMAND_ACK_DATA { command, result })
    }

    #[test]
    fn ui_setters_reach_the_mavlink_engine_controls() {
        let cfg = test_cfg("ui-setters");
        let session = MavlinkSession::new("udpin:127.0.0.1:0".into(), cfg);
        assert!(!crate::sync::lock(&session.shared.controls).dry);
        session.set_dry(true);
        assert!(crate::sync::lock(&session.shared.controls).dry);
        session.set_dry(false);
        assert!(!crate::sync::lock(&session.shared.controls).dry);
        session.set_ui_modal(true);
        assert!(crate::sync::lock(&session.shared.controls).ui_modal);
        session.set_safety(Some(99), Some(1.0), Some(9999.0), Some(true));
        session.set_gps_gate(7, 3.5);
        session.set_dry(true);
        session.set_control_profile(0.2, [true, false, true, false], 1, 0.1, 0.4);
        let c = crate::sync::lock(&session.shared.controls);
        assert_eq!(c.batt_land_soc, 40);
        assert_eq!(c.geofence_alt_m, 10.0);
        assert_eq!(c.geofence_dist_m, 200.0);
        assert!(c.geofence_land);
        assert_eq!(c.gps_takeoff_min, 7);
        assert_eq!(c.gps_stable_s, 3.5);
        assert_eq!(c.control_mode, 1);
        assert_eq!(c.deadzone, 0.1);
        assert_eq!(c.invert, [true, false, true, false]);
    }

    #[test]
    fn safe_cancels_a_takeoff_but_lets_disarm_finish() {
        let log = test_log("safe-cancel");
        let sock = socket();
        let mut wire = Wire::open("udpin:127.0.0.1:0").unwrap();
        let (peer, mut tele) = live_peer(sock.local_addr().unwrap());
        let takeoff = |phase| Transaction::Takeoff {
            peer,
            phase,
            began: Instant::now(),
            deadline: Instant::now() + Duration::from_secs(3),
        };
        assert!(takeoff(TakeoffPhase::Armed).cancelled_by_safe());
        // It is already going up: that is for the pilot to land.
        let rising = takeoff(TakeoffPhase::Airborne);
        assert!(!rising.cancelled_by_safe() && !rising.on_the_ground());
        assert!(rising.abandon(&mut wire, &mut tele, &log).is_none());
        let disarm = Transaction::begin(Command::Disarm, &mut wire, &mut tele, gate_open(), &log)
            .expect("disarm");
        assert!(!disarm.cancelled_by_safe());
    }

    #[test]
    fn takeoff_waits_for_state_after_accept_and_never_force_arms() {
        let log = test_log("takeoff-state");
        let sock = socket();
        let mut wire = Wire::open("udpin:127.0.0.1:0").unwrap();
        let (_peer, mut tele) = live_peer(sock.local_addr().unwrap());
        let mut op =
            Transaction::begin(Command::Takeoff, &mut wire, &mut tele, gate_open(), &log).unwrap();
        assert!(op.holds_throttle_down());
        assert!(!op.poll(&mut wire, &mut tele, None, &log));
        assert_eq!(wire.tx, 0, "the throttle goes down before arming");
        expire(&mut op);
        assert!(!op.poll(&mut wire, &mut tele, None, &log));
        assert!(op.holds_throttle_down());
        let apm::MavMessage::COMMAND_LONG(arm) = read_message(&sock) else {
            panic!("arm");
        };
        assert_eq!(arm.command, apm::MavCmd::MAV_CMD_COMPONENT_ARM_DISARM);
        assert_eq!(arm.param1, 1.0);
        assert_eq!(arm.param2, 0.0);
        assert_ne!(arm.param2, FORCE_ARM_MAGIC);
        assert_eq!(arm.target_component, AUTOPILOT_COMPONENT);
        let accepted = apm::MavResult::MAV_RESULT_ACCEPTED;
        assert!(!op.poll(
            &mut wire,
            &mut tele,
            Some(&ack_msg(apm::MavCmd::MAV_CMD_NAV_LAND, accepted)),
            &log
        ));
        assert!(!op.poll(
            &mut wire,
            &mut tele,
            Some(&ack_msg(apm::MavCmd::MAV_CMD_DO_SET_MODE, accepted)),
            &log
        ));
        tele.bridge_at = Some(Instant::now());
        tele.ack_component = Some(DRONEBRIDGE_COMPONENT);
        assert!(!op.poll(
            &mut wire,
            &mut tele,
            Some(&ack_msg(
                apm::MavCmd::MAV_CMD_COMPONENT_ARM_DISARM,
                accepted
            )),
            &log
        ));
        tele.ack_component = Some(AUTOPILOT_COMPONENT);
        assert!(!op.poll(
            &mut wire,
            &mut tele,
            Some(&ack_msg(
                apm::MavCmd::MAV_CMD_COMPONENT_ARM_DISARM,
                accepted
            )),
            &log
        ));
        assert!(
            tele.ack.is_none(),
            "ACCEPTED del armado no completa el despegue"
        );
        let mut buf = [0u8; 64];
        sock.set_read_timeout(Some(Duration::from_millis(120)))
            .unwrap();
        assert!(
            sock.recv(&mut buf).is_err(),
            "sin NAV_TAKEOFF antes del estado armado"
        );
        tele.warning = Some(("NOT ARMED".into(), Instant::now()));
        assert!(!op.poll(&mut wire, &mut tele, None, &log));
        assert!(
            sock.recv(&mut buf).is_err(),
            "NOT ARMED no dispara NAV_TAKEOFF"
        );
        tele.warning = Some(("UNARMED".into(), Instant::now()));
        assert!(!op.poll(&mut wire, &mut tele, None, &log));
        assert!(
            sock.recv(&mut buf).is_err(),
            "UNARMED no dispara NAV_TAKEOFF"
        );
        tele.armed = true;
        for _ in 0..3 {
            assert!(!op.poll(&mut wire, &mut tele, None, &log));
        }
        assert!(
            sock.recv(&mut buf).is_err(),
            "the motors do not turn yet: ArduPilot would accept it and stay on the ground"
        );
        assert!(!op.holds_throttle_down());
        assert!(expire(&mut op) > Duration::from_secs(2));
        assert!(!op.poll(&mut wire, &mut tele, None, &log));
        sock.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        let apm::MavMessage::COMMAND_LONG(takeoff) = read_message(&sock) else {
            panic!("takeoff");
        };
        assert_eq!(takeoff.command, apm::MavCmd::MAV_CMD_NAV_TAKEOFF);
        assert_eq!(takeoff.param2, 0.0);
        assert_eq!(takeoff.param7, TAKEOFF_ALT_M);
        assert!(!op.poll(
            &mut wire,
            &mut tele,
            Some(&ack_msg(apm::MavCmd::MAV_CMD_NAV_TAKEOFF, accepted)),
            &log
        ));
        assert!(
            tele.ack.is_none(),
            "ACCEPTED del despegue no es estar en el aire"
        );
        assert!(!op.poll(&mut wire, &mut tele, None, &log));
        assert!(tele.ack.is_none());
        let now = Instant::now();
        ingest(
            &mut tele,
            &apm::MavMessage::GLOBAL_POSITION_INT(apm::GLOBAL_POSITION_INT_DATA {
                relative_alt: 3_000,
                ..Default::default()
            }),
            now,
        );
        tele.warning = Some(("Takeoff".into(), now));
        assert!(op.poll(&mut wire, &mut tele, None, &log));
        assert_eq!(tele.ack.unwrap().0, apm::MavCmd::MAV_CMD_NAV_TAKEOFF);
    }

    #[test]
    fn late_ack_does_not_complete_takeoff() {
        let log = test_log("late-ack");
        let sock = socket();
        let mut wire = Wire::open("udpin:127.0.0.1:0").unwrap();
        let (_peer, mut tele) = live_peer(sock.local_addr().unwrap());
        let mut op =
            Transaction::begin(Command::Takeoff, &mut wire, &mut tele, gate_open(), &log).unwrap();
        expire(&mut op);
        assert!(!op.poll(&mut wire, &mut tele, None, &log));
        let _ = read_message(&sock);
        let sent = wire.tx;
        expire(&mut op);
        assert!(!op.poll(&mut wire, &mut tele, None, &log));
        assert!(op.poll(
            &mut wire,
            &mut tele,
            Some(&ack_msg(
                apm::MavCmd::MAV_CMD_COMPONENT_ARM_DISARM,
                apm::MavResult::MAV_RESULT_ACCEPTED
            )),
            &log
        ));
        assert!(tele.ack.is_none());
        assert_eq!(wire.tx, sent);
        assert_eq!(tele.refusal.as_deref(), Some(NO_ANSWER));
    }

    /// Ends the wait of this phase. Returns what was left of it.
    fn expire(op: &mut Transaction) -> Duration {
        let Transaction::Takeoff { deadline, .. } = op else {
            panic!("takeoff");
        };
        let now = Instant::now();
        std::mem::replace(deadline, now).duration_since(now)
    }

    /// On the ground, disarmed and in Loiter.
    fn ready_to_take_off() -> MockVehicle {
        let vehicle = MockVehicle::spawn_with(true, false);
        vehicle.observed.mode.store(5, Ordering::SeqCst);
        vehicle
    }

    #[test]
    fn a_refused_takeoff_says_why_and_leaves_no_motor_running() {
        for (what, why, arms) in [
            (
                apm::MavCmd::MAV_CMD_COMPONENT_ARM_DISARM,
                "Arm: Throttle too high",
                0,
            ),
            (apm::MavCmd::MAV_CMD_NAV_TAKEOFF, "Not now", 1),
        ] {
            let vehicle = ready_to_take_off();
            let seen = &vehicle.observed;
            *seen.refuses.lock().unwrap() = Some((what, why));
            let mut session = flying_session(&vehicle, "refused");
            assert!(session.request_takeoff());
            let told = || session.snapshot().takeoff_refusal;
            assert!(wait_until(8, || told().ends_with(why)), "{}", told());
            assert!(wait_until(3, || !session.snapshot().motors_running()));
            assert_eq!(seen.arms.load(Ordering::SeqCst), arms);
            assert!(!seen.forced.load(Ordering::SeqCst));
            assert!(told().ends_with(why), "{}", told());
            session.stop();
        }
    }

    #[test]
    fn the_safe_stops_the_motors_of_a_takeoff_that_has_not_begun() {
        let vehicle = ready_to_take_off();
        let mut session = flying_session(&vehicle, "safe-takeoff");
        assert!(session.request_takeoff());
        assert!(wait_until(3, || session.snapshot().motors_running()));
        session.set_dry(true);
        assert!(wait_until(2, || !session.snapshot().motors_running()));
        std::thread::sleep(ARMING_DELAY);
        assert_eq!(vehicle.observed.takeoffs.load(Ordering::SeqCst), 0);
        assert!(!vehicle.observed.forced.load(Ordering::SeqCst));
        session.stop();
    }

    /// Pressed before the motors turn, it said that there was nothing to land, and up it went.
    #[test]
    fn land_calls_off_a_takeoff_that_has_not_lifted() {
        for (armed, lost) in [(false, 0), (true, 0), (true, 1)] {
            let vehicle = ready_to_take_off();
            let seen = &vehicle.observed;
            let mut session = flying_session(&vehicle, "called-off");
            assert!(session.request_takeoff());
            assert!(wait_until(3, || {
                let snap = session.snapshot();
                snap.land_ready && (snap.motors_running() || !armed)
            }));
            // Twice before its motors stop, which takes a second if that order gets lost.
            seen.cmd_drop.store(lost, Ordering::SeqCst);
            session.request_land();
            std::thread::sleep(Duration::from_millis(200 * lost));
            session.request_land();
            assert!(wait_until(2, || !session.snapshot().taking_off));
            assert!(wait_until(2, || !session.snapshot().motors_running()));
            let snap = session.snapshot();
            assert!(!snap.land_ready && snap.takeoff_refusal.is_empty());
            std::thread::sleep(ARMING_DELAY + THROTTLE_DOWN);
            let sent = [&seen.takeoffs, &seen.land_sends].map(|n| n.load(Ordering::SeqCst));
            assert_eq!(sent, [0, 0]);
            assert!(!session.snapshot().motors_running());
            session.stop();
        }
    }

    #[test]
    fn a_takeoff_whose_answers_are_lost_goes_on() {
        let vehicle = ready_to_take_off();
        let seen = &vehicle.observed;
        let mut session = flying_session(&vehicle, "lost-acks");
        seen.ack_drop.store(2, Ordering::SeqCst);
        assert!(session.request_takeoff());
        assert!(wait_until(8, || session.snapshot().fc_ack.is_some()));
        std::thread::sleep(COMMAND_ACK_TIMEOUT);
        let snap = session.snapshot();
        assert!(snap.motors_running() && snap.takeoff_refusal.is_empty());
        assert_eq!(seen.ack_drop.load(Ordering::SeqCst), 0);
        assert_eq!(seen.commands.load(Ordering::SeqCst), 2, "arm and take off");
        session.stop();
    }

    #[test]
    fn motors_that_stop_before_the_takeoff_end_it() {
        let log = test_log("stopped");
        let sock = socket();
        let mut wire = Wire::open("udpin:127.0.0.1:0").unwrap();
        let (peer, mut tele) = live_peer(sock.local_addr().unwrap());
        let now = Instant::now();
        for phase in [
            TakeoffPhase::Starting,
            TakeoffPhase::TakeoffAck,
            TakeoffPhase::Airborne,
        ] {
            let mut op = Transaction::Takeoff {
                peer,
                phase,
                began: now,
                deadline: now,
            };
            assert!(!op.poll(&mut wire, &mut tele, None, &log));
            assert!(op.poll(&mut wire, &mut tele, None, &log));
            let why = tele.refusal.take();
            assert!(why.is_some_and(|why| why.starts_with("Los motores se han parado")));
        }
        assert_eq!(wire.tx, 0);
    }

    #[test]
    fn closing_halfway_through_a_takeoff_stops_the_motors() {
        let vehicle = ready_to_take_off();
        let seen = &vehicle.observed;
        let mut session = flying_session(&vehicle, "closed");
        assert!(session.request_takeoff());
        assert!(wait_until(3, || session.snapshot().motors_running()));
        session.stop();
        assert!(wait_until(2, || seen.commands.load(Ordering::SeqCst) == 2));
        assert_eq!(seen.arms.load(Ordering::SeqCst), 1);
        assert_eq!(seen.takeoffs.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn a_takeoff_that_cannot_be_attended_is_said() {
        // It never answers the plan.
        let vehicle = MockVehicle::spawn_with(false, false);
        vehicle.observed.mode.store(5, Ordering::SeqCst);
        let mut session = flying_session(&vehicle, "busy");
        let _reply = session.upload_mission(&two_waypoints(), 5.0).unwrap();
        assert!(session.request_takeoff());
        let told = || session.snapshot().takeoff_refusal;
        assert!(wait_until(2, || told().ends_with("otra orden en curso")));
        session.stop();
    }

    #[test]
    fn a_mode_that_does_not_take_off_is_said_before_arming() {
        let vehicle = MockVehicle::spawn_with(true, false);
        let mut session = flying_session(&vehicle, "wrong-mode");
        assert!(!session.request_takeoff());
        let told = session.snapshot().takeoff_refusal;
        assert!(told.starts_with("Este modo de vuelo"), "{told}");
        assert_eq!(vehicle.observed.commands.load(Ordering::SeqCst), 0);
        session.stop();

        let px4 = apm::MavAutopilot::MAV_AUTOPILOT_PX4;
        let ardupilot = apm::MavAutopilot::MAV_AUTOPILOT_ARDUPILOTMEGA;
        for (autopilot, custom_mode, takes_off) in [
            (ardupilot, 0, false),
            (ardupilot, 4, true),
            (ardupilot, 5, true),
            (ardupilot, 9, false),
            (ardupilot, 16, true),
            // PX4 changes to its own mode for it.
            (px4, 1 << 16, true),
        ] {
            let tele = TeleState {
                autopilot: Some(autopilot),
                kind: Some(apm::MavType::MAV_TYPE_QUADROTOR),
                custom_mode,
                custom_mode_enabled: true,
                ..Default::default()
            };
            assert_eq!(tele.takes_off(), takes_off, "{custom_mode}");
        }
    }

    #[test]
    fn the_autopilot_is_not_ready_while_its_own_checks_fail_on_the_ground() {
        use apm::MavSysStatusSensor as Sensors;
        let now = Instant::now();
        let mut tele = grounded_tele(0, now);
        assert!(!tele.unready(now), "nothing heard yet");
        let checks = Sensors::MAV_SYS_STATUS_PREARM_CHECK;
        let mut hear = |enabled, health| {
            let status = apm::SYS_STATUS_DATA {
                onboard_control_sensors_enabled: enabled,
                onboard_control_sensors_health: health,
                ..Default::default()
            };
            ingest(&mut tele, &apm::MavMessage::SYS_STATUS(status), now);
            tele.unready(now)
        };
        assert!(!hear(checks, checks));
        assert!(!hear(Sensors::empty(), Sensors::empty()), "turned off");
        assert!(hear(checks, Sensors::empty()));
        assert!(!tele.unready(now + Duration::from_secs(20)), "old news");
        tele.armed = true;
        assert!(!tele.unready(now));
    }

    /// What does not fit in 50 characters comes in pieces, and none is read by itself.
    #[test]
    fn a_long_text_is_read_whole_and_only_warnings_are_for_the_pilot() {
        let mut wire = Wire::open("udpin:127.0.0.1:0").unwrap();
        let mut tele = grounded_tele(0, Instant::now());
        let peer = tele.peer.unwrap();
        let mut hear = |level: u8, id: u16, number: u8, text: &str| {
            let mut payload = [0; 54];
            payload[0] = level;
            payload[1..=text.len()].copy_from_slice(text.as_bytes());
            payload[51..53].copy_from_slice(&id.to_le_bytes());
            payload[53] = number;
            let mut frame = vec![0xfd, 54, 0, 0, 0];
            frame.extend([peer.system, peer.component, 253, 0, 0]);
            frame.extend(payload);
            frame.extend(mavlink::calculate_crc(&frame[1..], 83).to_le_bytes());
            let mut heard = false;
            let on_message = |_: &mut Wire, _: &mut TeleState, _: &apm::MavMessage| heard = true;
            wire.datagram(&mut tele, peer.addr, &frame, Instant::now(), on_message);
            let warning = tele.warning.as_ref().map(|(text, _)| text.clone());
            (heard, warning.unwrap_or_default())
        };
        let first = "Arming denied: Resolve system health failures firs";
        let whole = "Arming denied: Resolve system health failures first";
        assert_eq!(first.len(), 50);
        assert_eq!(hear(6, 0, 0, "EKF3 IMU0 is using GPS"), (true, "".into()));
        assert_eq!(hear(2, 7, 0, first), (false, "".into()));
        assert_eq!(hear(2, 7, 1, "t\t"), (true, whole.into()));
        // It may be exactly that long, and any of its pieces may be lost.
        assert_eq!(hear(4, 0, 0, first), (true, first.into()));
        assert_eq!(hear(2, 8, 1, "lost"), (false, first.into()));
        assert_eq!(hear(2, 9, 0, first), (false, first.into()));
        assert_eq!(hear(2, 9, 2, "lost"), (false, first.into()));
        assert_eq!(
            hear(4, 10, 0, "Radio Failsafe\n[mavlink]\u{1b} x"),
            (true, "Radio Failsafe[mavlink] x".into())
        );
    }

    #[test]
    fn mock_rejects_mode_mission_start_and_rc_override() {
        let sock = socket();
        sock.set_read_timeout(Some(Duration::from_millis(200)))
            .unwrap();
        let peer = Peer {
            addr: sock.local_addr().unwrap(),
            system: 1,
            component: 1,
        };
        let observed = Observed::default();
        let motors = AtomicBool::new(false);
        let airborne = AtomicBool::new(false);
        let mut expected = 0u16;
        let mut received = 0u16;
        let mut feed = |msg: &apm::MavMessage| {
            let mut frame = Vec::new();
            mavlink::write_v2_msg(&mut frame, header(255, 190), msg).unwrap();
            parse_and_ack(
                &frame,
                &sock,
                sock.local_addr().unwrap(),
                &observed,
                true,
                (&mut expected, &mut received),
                (&motors, &airborne),
            );
        };
        feed(&command_long(
            peer,
            apm::MavCmd::MAV_CMD_DO_SET_MODE,
            1.0,
            0.0,
            0.0,
            0.0,
        ));
        let apm::MavMessage::COMMAND_ACK(denied) = read_message(&sock) else {
            panic!("ack");
        };
        assert_eq!(denied.command, apm::MavCmd::MAV_CMD_DO_SET_MODE);
        assert_eq!(denied.result, apm::MavResult::MAV_RESULT_DENIED);
        feed(&command_long(
            peer,
            apm::MavCmd::MAV_CMD_MISSION_START,
            0.0,
            0.0,
            0.0,
            0.0,
        ));
        let apm::MavMessage::COMMAND_ACK(denied) = read_message(&sock) else {
            panic!("ack");
        };
        assert_eq!(denied.command, apm::MavCmd::MAV_CMD_MISSION_START);
        assert_ne!(denied.command, apm::MavCmd::MAV_CMD_NAV_LAND);
        feed(&apm::MavMessage::RC_CHANNELS_OVERRIDE(Default::default()));
        let mut buf = [0u8; 32];
        assert!(sock.recv(&mut buf).is_err());
        feed(&command_long(
            peer,
            apm::MavCmd::MAV_CMD_COMPONENT_ARM_DISARM,
            1.0,
            FORCE_ARM_MAGIC,
            0.0,
            0.0,
        ));
        assert!(observed.forced.load(Ordering::SeqCst));
        assert!(!motors.load(Ordering::SeqCst));
        assert!(observed.forbidden.load(Ordering::SeqCst) >= 3);
        assert!(!airborne.load(Ordering::SeqCst));
    }

    #[test]
    fn deflected_sticks_send_nothing_until_neutral_and_never_arm_alone() {
        let vehicle = MockVehicle::spawn_with(true, false);
        let mut cfg = test_cfg("neutral-sticks");
        cfg.settings.input_source = InputSource::Keyboard;
        let mut session = MavlinkSession::new(vehicle.endpoint(), cfg);
        let axes = Arc::new(Mutex::new([0.9, 0.0, 0.0, 0.0, 0.0]));
        let stop_keys = Arc::new(AtomicBool::new(false));
        let axes2 = axes.clone();
        let stop2 = stop_keys.clone();
        let shared = session.shared.clone();
        let keys = std::thread::spawn(move || {
            while !stop2.load(Ordering::SeqCst) {
                shared.keyboard.set(*axes2.lock().unwrap());
                std::thread::sleep(Duration::from_millis(30));
            }
        });
        session.start();
        let deadline = Instant::now() + Duration::from_secs(4);
        while session.snapshot().stage != Stage::Live && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        std::thread::sleep(Duration::from_millis(500));
        assert_eq!(vehicle.observed.manual.load(Ordering::SeqCst), 0);
        assert_eq!(vehicle.observed.commands.load(Ordering::SeqCst), 0);
        assert_eq!(vehicle.observed.arms.load(Ordering::SeqCst), 0);
        *axes.lock().unwrap() = [0.0; 5];
        let opened = Instant::now() + Duration::from_secs(2);
        while vehicle.observed.manual.load(Ordering::SeqCst) == 0 && Instant::now() < opened {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(vehicle.observed.manual.load(Ordering::SeqCst) > 0);
        assert_eq!(vehicle.observed.nonneutral.load(Ordering::SeqCst), 0);
        assert_eq!(vehicle.observed.arms.load(Ordering::SeqCst), 0);
        assert_eq!(vehicle.observed.takeoffs.load(Ordering::SeqCst), 0);
        assert_eq!(vehicle.observed.forbidden.load(Ordering::SeqCst), 0);
        let ids = vehicle.observed.ids.lock().unwrap().clone();
        assert!(ids.iter().all(|id| OUTBOUND_IDS.contains(id)));
        assert!(!ids.contains(&70));
        stop_keys.store(true, Ordering::SeqCst);
        keys.join().unwrap();
        session.stop();
    }

    #[test]
    fn link_loss_latches_safe_and_sends_nothing_else() {
        let vehicle = MockVehicle::spawn_with(true, false);
        let mut cfg = test_cfg("link-loss");
        cfg.settings.input_source = InputSource::Keyboard;
        let mut session = MavlinkSession::new(vehicle.endpoint(), cfg);
        session.start();
        let deadline = Instant::now() + Duration::from_secs(4);
        while vehicle.observed.manual.load(Ordering::SeqCst) == 0 && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(vehicle.observed.manual.load(Ordering::SeqCst) > 0);
        vehicle.pause.store(true, Ordering::SeqCst);
        let lost = Instant::now() + Duration::from_secs(6);
        while !session.snapshot().dry && Instant::now() < lost {
            std::thread::sleep(Duration::from_millis(50));
        }
        let snap = session.snapshot();
        assert!(snap.dry, "la pérdida de heartbeat vuelve a SEGURO");
        assert!(snap.authority.is_none());
        let manual = vehicle.observed.manual.load(Ordering::SeqCst);
        let commands = vehicle.observed.commands.load(Ordering::SeqCst);
        std::thread::sleep(Duration::from_millis(400));
        assert_eq!(vehicle.observed.manual.load(Ordering::SeqCst), manual);
        assert_eq!(vehicle.observed.commands.load(Ordering::SeqCst), commands);
        assert_eq!(vehicle.observed.arms.load(Ordering::SeqCst), 0);
        assert_eq!(vehicle.observed.takeoffs.load(Ordering::SeqCst), 0);
        assert_eq!(vehicle.observed.nonneutral.load(Ordering::SeqCst), 0);
        session.stop();
    }

    #[test]
    fn missing_gamepad_never_sends_mid_throttle_and_returns_to_safe() {
        let vehicle = MockVehicle::spawn_with(true, false);
        let mut cfg = SessionConfig::new(test_log("no-pad"), Arc::new(NullSticks));
        cfg.dry = false;
        assert_eq!(cfg.settings.input_source, InputSource::Gamepad);
        let mut session = MavlinkSession::new(vehicle.endpoint(), cfg);
        session.start();
        let deadline = Instant::now() + Duration::from_secs(4);
        while !session.snapshot().dry && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(30));
        }
        assert!(session.snapshot().dry, "sin mando debe volver a SEGURO");
        assert!(!session.snapshot().pad_connected);
        assert_eq!(
            vehicle.observed.manual.load(Ordering::SeqCst),
            0,
            "sin mando no puede salir MANUAL_CONTROL"
        );
        assert_eq!(vehicle.observed.commands.load(Ordering::SeqCst), 0);
        assert_eq!(vehicle.observed.arms.load(Ordering::SeqCst), 0);
        assert_eq!(vehicle.observed.takeoffs.load(Ordering::SeqCst), 0);
        session.stop();
    }

    #[test]
    fn request_takeoff_arms_then_nav_takeoff_without_force() {
        let vehicle = ready_to_take_off();
        let mut session = MavlinkSession::new(vehicle.endpoint(), test_cfg("nav-takeoff"));
        session.start();
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let snap = session.snapshot();
            if snap.stage == Stage::Live
                && snap.osd.is_some()
                && snap.batt.is_some()
                && !snap.awaiting_neutral
                && !snap.serial_hex.is_empty()
                && snap.authority.is_some()
            {
                break;
            }
            assert!(Instant::now() < deadline, "sin telemetría para despegar");
            std::thread::sleep(Duration::from_millis(30));
        }
        assert!(session.snapshot().pad_connected, "the app asks for one");
        assert!(
            session.request_takeoff(),
            "{}",
            session.snapshot().takeoff_refusal
        );
        let deadline = Instant::now() + Duration::from_secs(6);
        while vehicle.observed.takeoffs.load(Ordering::SeqCst) == 0 && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(30));
        }
        assert!(vehicle.observed.arms.load(Ordering::SeqCst) >= 1);
        assert!(vehicle.observed.takeoffs.load(Ordering::SeqCst) >= 1);
        assert!(!vehicle.observed.forced.load(Ordering::SeqCst));
        assert_eq!(vehicle.observed.forbidden.load(Ordering::SeqCst), 0);
        let done = Instant::now() + Duration::from_secs(3);
        while session.snapshot().fc_ack.is_none() && Instant::now() < done {
            std::thread::sleep(Duration::from_millis(30));
        }
        assert_eq!(session.snapshot().fc_ack.map(|ack| ack.0), Some(0));
        session.stop();
    }

    /// Polls `cond` for up to `secs` seconds.
    fn wait_until(secs: u64, cond: impl Fn() -> bool) -> bool {
        let deadline = Instant::now() + Duration::from_secs(secs);
        while Instant::now() < deadline {
            if cond() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(30));
        }
        cond()
    }

    /// A session with SEGURO off, live telemetry and the neutral gate open.
    fn flying_session(vehicle: &MockVehicle, tag: &str) -> MavlinkSession {
        let mut session = MavlinkSession::new(vehicle.endpoint(), test_cfg(tag));
        session.start();
        assert!(
            wait_until(6, || {
                let snap = session.snapshot();
                snap.stage == Stage::Live && snap.osd.is_some() && !snap.awaiting_neutral
            }),
            "sin telemetría ni neutro"
        );
        session
    }

    #[test]
    fn safe_publishes_the_authority_that_leaving_safe_needs() {
        let vehicle = MockVehicle::spawn_with(true, false);
        let mut cfg = test_cfg("safe-authority");
        cfg.dry = true;
        let mut session = MavlinkSession::new(vehicle.endpoint(), cfg);
        session.start();
        assert!(wait_until(6, || {
            let snap = session.snapshot();
            snap.stage == Stage::Live && snap.osd.is_some()
        }));
        let snap = session.snapshot();
        assert!(snap.dry);
        assert_eq!(snap.authority, Some(LinkState::Granted));
        assert!(snap.control_ready(), "SEGURO must not hide a live vehicle");
        session.stop();
    }

    #[test]
    fn land_is_resent_when_the_command_is_lost() {
        let vehicle = MockVehicle::spawn_with(true, true);
        let session = flying_session(&vehicle, "land-lost");
        vehicle.observed.cmd_drop.store(1, Ordering::SeqCst);
        session.request_land();
        let seen = &vehicle.observed;
        assert!(
            wait_until(4, || seen.lands.load(Ordering::SeqCst) == 1),
            "land never reached the vehicle: {} sends",
            seen.land_sends.load(Ordering::SeqCst)
        );
        assert_eq!(seen.land_sends.load(Ordering::SeqCst), 2);
        assert!(wait_until(2, || session.snapshot().fc_ack.map(|a| a.0) == Some(0)));
        std::thread::sleep(Duration::from_millis(1500));
        assert_eq!(
            seen.land_sends.load(Ordering::SeqCst),
            2,
            "no more sends once accepted"
        );
    }

    #[test]
    fn land_stops_resending_when_the_telemetry_shows_landing() {
        let vehicle = MockVehicle::spawn_with(true, true);
        let session = flying_session(&vehicle, "land-telemetry");
        vehicle.observed.ack_drop.store(100, Ordering::SeqCst);
        session.request_land();
        let seen = &vehicle.observed;
        assert!(wait_until(3, || seen.lands.load(Ordering::SeqCst) == 1));
        std::thread::sleep(Duration::from_millis(2500));
        assert_eq!(seen.land_sends.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn rejected_land_is_shown_and_not_repeated() {
        let vehicle = MockVehicle::spawn_with(true, true);
        let session = flying_session(&vehicle, "land-denied");
        vehicle.observed.deny_with.store(0, Ordering::SeqCst);
        session.request_land();
        assert!(wait_until(3, || {
            session.snapshot().takeoff_refusal.contains("rechazado")
        }));
        assert_eq!(session.snapshot().fc_ack.map(|a| a.0), Some(2));
        std::thread::sleep(Duration::from_millis(2500));
        assert_eq!(vehicle.observed.land_sends.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn temporarily_rejected_land_is_retried_until_accepted() {
        let vehicle = MockVehicle::spawn_with(true, true);
        let session = flying_session(&vehicle, "land-busy");
        vehicle.observed.deny_with.store(1, Ordering::SeqCst);
        session.request_land();
        let seen = &vehicle.observed;
        assert!(wait_until(4, || seen.land_sends.load(Ordering::SeqCst) >= 2));
        seen.deny_with.store(-1, Ordering::SeqCst);
        assert!(wait_until(4, || seen.lands.load(Ordering::SeqCst) == 1));
    }

    #[test]
    fn land_gives_up_after_the_written_number_of_sends() {
        let vehicle = MockVehicle::spawn_with(true, true);
        let session = flying_session(&vehicle, "land-silent");
        vehicle.observed.cmd_drop.store(1000, Ordering::SeqCst);
        session.request_land();
        assert!(wait_until(9, || session
            .snapshot()
            .takeoff_refusal
            .contains("no ha confirmado")));
        assert_eq!(
            vehicle.observed.land_sends.load(Ordering::SeqCst),
            u64::from(SAFETY_MAX_SENDS)
        );
    }

    #[test]
    fn losing_the_pad_keeps_a_land_order_alive() {
        struct Unplugged(Arc<AtomicBool>);
        impl GamepadProvider for Unplugged {
            fn read_full(&self) -> Option<crate::sticks::GamepadReading> {
                CenteredPad
                    .read_full()
                    .filter(|_| !self.0.load(Ordering::SeqCst))
            }
            fn rumble(&self, _strength: f64, _ms: u32) {}
        }
        let vehicle = MockVehicle::spawn_with(true, true);
        let unplugged = Arc::new(AtomicBool::new(false));
        let mut cfg = SessionConfig::new(
            test_log("land-no-pad"),
            Arc::new(Unplugged(unplugged.clone())),
        );
        cfg.dry = false;
        let mut session = MavlinkSession::new(vehicle.endpoint(), cfg);
        session.start();
        assert!(wait_until(6, || {
            let snap = session.snapshot();
            snap.stage == Stage::Live && snap.osd.is_some() && !snap.awaiting_neutral
        }));
        let seen = &vehicle.observed;
        seen.cmd_drop.store(1, Ordering::SeqCst);
        session.request_land();
        assert!(wait_until(2, || seen.land_sends.load(Ordering::SeqCst) == 1));
        unplugged.store(true, Ordering::SeqCst);
        assert!(wait_until(2, || session.snapshot().dry));
        assert!(
            wait_until(4, || seen.lands.load(Ordering::SeqCst) == 1),
            "the pad loss cancelled the land order"
        );
    }

    /// Its left stick is where the test puts it.
    struct Pushed(Arc<AtomicBool>);

    impl GamepadProvider for Pushed {
        fn read_full(&self) -> Option<crate::sticks::GamepadReading> {
            let mut pad = CenteredPad.read_full()?;
            if self.0.load(Ordering::SeqCst) {
                (pad.lx, pad.ly) = (0.8, -0.9);
            }
            Some(pad)
        }
        fn rumble(&self, _strength: f64, _ms: u32) {}
    }

    /// Live, armed, with the controls on and the left stick pushed.
    fn pushed_session(vehicle: &MockVehicle, tag: &str) -> (MavlinkSession, Arc<AtomicBool>) {
        let pushed = Arc::new(AtomicBool::new(false));
        let mut cfg = SessionConfig::new(test_log(tag), Arc::new(Pushed(pushed.clone())));
        cfg.dry = false;
        let mut session = MavlinkSession::new(vehicle.endpoint(), cfg);
        session.start();
        let seen = &vehicle.observed;
        assert!(wait_until(6, || seen.manual.load(Ordering::SeqCst) > 0));
        pushed.store(true, Ordering::SeqCst);
        assert!(wait_until(3, || seen.nonneutral.load(Ordering::SeqCst) > 0));
        (session, pushed)
    }

    /// The vehicle keeps hearing sticks, and all of them are centred.
    fn held_centred(seen: &Observed) {
        std::thread::sleep(Duration::from_millis(200));
        let manual = seen.manual.load(Ordering::SeqCst);
        let moved = seen.nonneutral.load(Ordering::SeqCst);
        std::thread::sleep(Duration::from_millis(400));
        // A loaded machine sends fewer per second. Silence is what lands an aircraft.
        assert!(
            wait_until(2, || seen.manual.load(Ordering::SeqCst) > manual + 3),
            "silent"
        );
        assert_eq!(seen.nonneutral.load(Ordering::SeqCst), moved);
        assert_eq!(seen.throttle.load(Ordering::SeqCst), 500);
    }

    #[test]
    fn a_menu_and_an_automatic_landing_centre_the_sticks_and_never_silence_them() {
        let vehicle = MockVehicle::spawn_with(true, true);
        let (mut session, _pushed) = pushed_session(&vehicle, "hold");
        let seen = &vehicle.observed;
        session.set_ui_modal(true);
        held_centred(seen);
        session.set_ui_modal(false);
        let moved = seen.nonneutral.load(Ordering::SeqCst);
        assert!(wait_until(3, || seen.nonneutral.load(Ordering::SeqCst) > moved));
        crate::sync::lock(&session.shared.controls).batt_land_soc = 100;
        assert!(wait_until(3, || seen.lands.load(Ordering::SeqCst) == 1));
        held_centred(seen);
        session.stop();
    }

    /// The sticks are pushed when the battery runs low: centring them is moving them, and
    /// that would make PX4 stop landing.
    #[test]
    fn the_sticks_rest_before_px4_is_told_to_land() {
        let vehicle = MockVehicle::spawn_with(true, true);
        let seen = &vehicle.observed;
        let px4 = apm::MavAutopilot::MAV_AUTOPILOT_PX4 as u8;
        seen.autopilot.store(px4, Ordering::SeqCst);
        let (mut session, _pushed) = pushed_session(&vehicle, "px4-rest");
        crate::sync::lock(&session.shared.controls).batt_land_soc = 100;
        assert!(wait_until(3, || seen.lands.load(Ordering::SeqCst) == 1));
        std::thread::sleep(Duration::from_millis(500));
        assert_eq!(seen.mode.load(Ordering::SeqCst), PX4_LAND);
        assert!(session.snapshot().sticks_stop_landing);
        held_centred(seen);
        session.stop();
    }

    /// Once the pilot lets go, the sticks steer the landing.
    #[test]
    fn a_landing_leaves_the_sticks_to_a_pilot_who_pushes_again() {
        let vehicle = MockVehicle::spawn_with(true, true);
        let (mut session, pushed) = pushed_session(&vehicle, "land-steer");
        let seen = &vehicle.observed;
        session.request_land();
        assert!(wait_until(3, || seen.lands.load(Ordering::SeqCst) == 1));
        held_centred(seen);
        pushed.store(false, Ordering::SeqCst);
        assert!(wait_until(5, || !session.snapshot().awaiting_neutral));
        held_centred(seen);
        let moved = seen.nonneutral.load(Ordering::SeqCst);
        pushed.store(true, Ordering::SeqCst);
        assert!(wait_until(3, || seen.nonneutral.load(Ordering::SeqCst) > moved));
        assert_eq!(seen.land_sends.load(Ordering::SeqCst), 1);
        session.stop();
    }

    #[test]
    fn only_a_confirmed_arducopter_return_defers_automatic_landing() {
        use apm::{MavAutopilot::*, MavModeFlag as Flag, MavType::*};
        let (_, mut tele) = live_peer("127.0.0.1:1".parse().unwrap());
        let now = Instant::now();
        let ap = MAV_AUTOPILOT_ARDUPILOTMEGA;
        let quad = MAV_TYPE_QUADROTOR;
        let armed = Flag::MAV_MODE_FLAG_SAFETY_ARMED;
        let enabled = Flag::MAV_MODE_FLAG_CUSTOM_MODE_ENABLED;
        let both = armed | enabled;
        for (autopilot, mavtype, custom_mode, base_mode, protected) in [
            (ap, quad, 6, both, true),
            (ap, quad, 21, both, true),
            (ap, MAV_TYPE_HEXAROTOR, 27, both, true),
            (ap, quad, 3, both, false),
            (ap, quad, 6, enabled, false),
            (ap, quad, 6, armed, false),
            (ap, MAV_TYPE_FIXED_WING, 6, both, false),
            (ap, MAV_TYPE_GENERIC, 6, both, false),
            (MAV_AUTOPILOT_GENERIC, quad, 6, both, false),
            (MAV_AUTOPILOT_PX4, quad, 4 << 16 | 5 << 24, both, false),
        ] {
            let hb = apm::MavMessage::HEARTBEAT(apm::HEARTBEAT_DATA {
                autopilot,
                mavtype,
                custom_mode,
                base_mode,
                ..Default::default()
            });
            ingest(&mut tele, &hb, now);
            assert_eq!(tele.copter_returning(now), protected, "{hb:?}");
            assert!(!tele.copter_returning(now + Duration::from_secs(10)));
        }
    }

    #[test]
    fn the_return_defers_each_limit_and_leaving_it_rechecks_the_same_reading() {
        for battery in [true, false] {
            let vehicle = MockVehicle::spawn(true);
            let seen = &vehicle.observed;
            seen.mode.store(6, Ordering::SeqCst);
            let mut cfg = test_cfg("return-limit");
            if battery {
                seen.charge.store(7, Ordering::SeqCst);
            } else {
                cfg.settings.geofence_alt_m = 10.;
                cfg.settings.geofence_land = true;
            }
            let mut session = MavlinkSession::new(vehicle.endpoint(), cfg);
            session.start();
            assert!(wait_until(4, || {
                let s = session.snapshot();
                s.fc_mode.as_deref() == Some(RETURNING)
                    && s.osd.is_some()
                    && s.batt.is_some()
                    && seen.manual.load(Ordering::SeqCst) >= 5
            }));
            assert_eq!(seen.land_sends.load(Ordering::SeqCst), 0);
            seen.mode.store(5, Ordering::SeqCst);
            assert!(wait_until(3, || seen.lands.load(Ordering::SeqCst) == 1));
            session.stop();
        }
    }

    #[test]
    fn a_return_cancels_automatic_retries_but_not_the_pilots_order() {
        for manual in [false, true] {
            let vehicle = MockVehicle::spawn(true);
            let mut session = flying_session(&vehicle, "return-retry");
            let seen = &vehicle.observed;
            seen.cmd_drop.store(1, Ordering::SeqCst);
            seen.charge.store(7, Ordering::SeqCst);
            assert!(wait_until(2, || seen.land_sends.load(Ordering::SeqCst) == 1));
            if manual {
                session.request_land();
                assert!(wait_until(1, || session.pending.lock().unwrap().is_empty()));
            }
            seen.mode.store(21, Ordering::SeqCst);
            assert!(wait_until(2, || session.snapshot().fc_mode.as_deref()
                == Some(RETURNING)));
            if !manual {
                std::thread::sleep(SAFETY_RETRY_INTERVAL + Duration::from_millis(150));
                assert_eq!(seen.land_sends.load(Ordering::SeqCst), 1);
                seen.mode.store(5, Ordering::SeqCst);
            }
            assert!(wait_until(3, || seen.lands.load(Ordering::SeqCst) == 1));
            session.stop();
        }
    }

    #[test]
    fn safe_observes_a_breach_and_a_manual_landing_still_works_during_return() {
        let vehicle = MockVehicle::spawn(true);
        let seen = &vehicle.observed;
        seen.charge.store(7, Ordering::SeqCst);
        let mut cfg = test_cfg("safe-fence");
        cfg.dry = true;
        cfg.settings.geofence_alt_m = 10.;
        cfg.settings.geofence_land = true;
        let mut session = MavlinkSession::new(vehicle.endpoint(), cfg);
        session.start();
        assert!(wait_until(3, || {
            let s = session.snapshot();
            s.dry
                && s.osd.as_ref().is_some_and(|o| o.height_m > 12.)
                && s.battery_percent() == Some(7)
        }));
        seen.mode.store(27, Ordering::SeqCst);
        assert!(wait_until(2, || session.snapshot().fc_mode.as_deref()
            == Some(RETURNING)));
        assert_eq!(seen.land_sends.load(Ordering::SeqCst), 0);
        assert_eq!(seen.manual.load(Ordering::SeqCst), 0);
        session.request_force_land();
        assert!(wait_until(3, || seen.lands.load(Ordering::SeqCst) == 1));
        session.stop();
    }

    #[test]
    fn a_return_drops_an_automatic_order_waiting_for_the_sticks() {
        let vehicle = MockVehicle::spawn(true);
        let (mut session, _pushed) = pushed_session(&vehicle, "return-pending");
        let seen = &vehicle.observed;
        session.set_safety(None, Some(10.), None, Some(true));
        assert!(wait_until(2, || session
            .pending
            .lock()
            .unwrap()
            .iter()
            .any(|(_, cmd)| matches!(cmd, Command::AutoLand))));
        seen.mode.store(6, Ordering::SeqCst);
        assert!(wait_until(2, || session.snapshot().fc_mode.as_deref()
            == Some(RETURNING)));
        std::thread::sleep(STICKS_REST);
        assert_eq!(seen.land_sends.load(Ordering::SeqCst), 0);
        seen.mode.store(5, Ordering::SeqCst);
        assert!(wait_until(3, || seen.lands.load(Ordering::SeqCst) == 1));
        session.stop();
    }

    #[test]
    fn a_low_battery_lands_again_every_four_points() {
        let mut last = None;
        // A charge that hovers around the limit is still the same warning.
        for (low, lands) in [
            (None, false),
            (Some(12), true),
            (None, false),
            (Some(12), false),
            (Some(9), false),
            (Some(8), true),
        ] {
            assert_eq!(lands_for_battery(&mut last, true, low), lands, "{low:?}");
        }
        // The next flight starts afresh.
        assert!(!lands_for_battery(&mut last, false, None));
        assert!(lands_for_battery(&mut last, true, Some(12)));
    }

    #[test]
    fn the_geofence_lands_it_once_each_time_it_goes_out() {
        let now = Instant::now();
        let mut osd = osd_at(&grounded_tele(0, now), now);
        let home = HomePoint {
            lat: osd.lat,
            lon: osd.lon,
            alt: 0.,
            homepoint_set: true,
            has_go_home: true,
            go_home_height: 0,
        };
        let session = MavlinkSession::new("udpin:127.0.0.1:0".into(), test_cfg("fence"));
        session.set_safety(None, Some(30.), Some(100.), Some(true));
        let mut controls = crate::sync::lock(&session.shared.controls);
        let mut fence = Geofence::default();
        // (height, metres to the north, whether home is known, safe, lands)
        for (height, north, homed, safe, lands) in [
            (35., 0., true, false, false),
            (37., 0., true, false, true),
            // Taken back by the pilot, and up and down around the limit.
            (35., 0., true, false, false),
            (40., 0., true, true, false),
            (40., 0., true, false, false),
            (29., 0., true, false, false),
            (37., 0., true, false, true),
            (29., 0., true, false, false),
            // After a cut the position comes back before the point of home.
            (29., 125., true, false, true),
            (29., 125., false, false, false),
            (29., 125., true, false, false),
            (29., 90., true, false, false),
            // With the safe on it is not told, and out there without it, it is.
            (29., 125., true, true, false),
            (29., 125., true, false, true),
        ] {
            (osd.height_m, osd.lat) = (height, home.lat + north / 111_195.);
            controls.dry = safe;
            let told = fence.lands(&osd, homed.then_some(&home), &controls);
            assert_eq!(told, lands, "{height} m high, {north} m away");
        }
    }

    /// PX4 1.18 counts three samples that move the same way, and fast.
    #[test]
    fn a_key_moves_the_sticks_of_px4_little_by_little() {
        let mut last = [0.0; 4];
        let mut before = 0.0;
        for _ in 0..3 {
            let now = ease(&mut last, [1.0, f64::NAN, 0.0, 0.0])[0];
            assert!(now - before > 0.1);
            before = now;
        }
        assert!(ease(&mut last, [1.0; 4])[0] > 0.9);
        for _ in 0..10 {
            ease(&mut last, [0.0; 4]);
        }
        assert!(last.iter().all(|v| v.abs() < 1e-3));
    }

    #[test]
    fn px4_takes_off_to_a_height_above_the_sea() {
        let mut tele = grounded_tele(0, Instant::now());
        tele.pos.as_mut().unwrap().0.alt = 650_000;
        let peer = tele.peer.unwrap();
        let mut takeoff = |autopilot| {
            tele.autopilot = Some(autopilot);
            let apm::MavMessage::COMMAND_LONG(body) = takeoff_command(peer, &tele) else {
                unreachable!()
            };
            body
        };
        let copter = takeoff(apm::MavAutopilot::MAV_AUTOPILOT_ARDUPILOTMEGA);
        assert_eq!((copter.param5, copter.param7), (0.0, TAKEOFF_ALT_M));
        let px4 = takeoff(apm::MavAutopilot::MAV_AUTOPILOT_PX4);
        assert!(px4.param5.is_nan() && px4.param6.is_nan());
        assert_eq!(px4.param7, 650.0 + TAKEOFF_ALT_M);
    }

    #[test]
    fn an_armed_vehicle_hears_the_sticks_even_if_its_position_stops_coming() {
        for armed in [true, false] {
            let vehicle = MockVehicle::spawn_with(true, armed);
            let mut session = flying_session(&vehicle, "no-position");
            let seen = &vehicle.observed;
            seen.mute.store(33, Ordering::SeqCst);
            assert!(wait_until(8, || session.snapshot().osd.is_none()));
            std::thread::sleep(Duration::from_millis(200));
            let before = seen.manual.load(Ordering::SeqCst);
            std::thread::sleep(Duration::from_millis(400));
            assert_eq!(seen.manual.load(Ordering::SeqCst) > before, armed);
            session.stop();
        }
    }

    #[test]
    fn a_refused_safety_land_gives_the_sticks_back_once_they_are_centred() {
        let vehicle = MockVehicle::spawn_with(true, true);
        let (mut session, pushed) = pushed_session(&vehicle, "land-refused-sticks");
        let seen = &vehicle.observed;
        seen.deny_with.store(0, Ordering::SeqCst);
        crate::sync::lock(&session.shared.controls).batt_land_soc = 100;
        assert!(wait_until(4, || {
            session.snapshot().takeoff_refusal.contains("rechazado")
        }));
        held_centred(seen);
        pushed.store(false, Ordering::SeqCst);
        assert!(wait_until(5, || !session.snapshot().awaiting_neutral));
        let moved = seen.nonneutral.load(Ordering::SeqCst);
        pushed.store(true, Ordering::SeqCst);
        assert!(
            wait_until(3, || seen.nonneutral.load(Ordering::SeqCst) > moved),
            "the sticks stay held after the autopilot refused to land"
        );
        assert_eq!(seen.land_sends.load(Ordering::SeqCst), 1);
        session.stop();
    }

    #[test]
    fn a_new_land_order_clears_the_previous_refusal() {
        let vehicle = MockVehicle::spawn_with(true, true);
        let session = flying_session(&vehicle, "land-refusal-cleared");
        vehicle.observed.deny_with.store(0, Ordering::SeqCst);
        session.request_land();
        assert!(wait_until(3, || {
            session.snapshot().takeoff_refusal.contains("rechazado")
        }));
        vehicle.observed.deny_with.store(-1, Ordering::SeqCst);
        session.request_land();
        assert!(wait_until(3, || vehicle
            .observed
            .lands
            .load(Ordering::SeqCst)
            == 1));
        assert!(
            wait_until(1, || session.snapshot().takeoff_refusal.is_empty()),
            "{}",
            session.snapshot().takeoff_refusal
        );
    }

    #[test]
    fn safe_is_in_the_snapshot_as_soon_as_it_is_set() {
        let session = MavlinkSession::new(String::new(), test_cfg("safe-now"));
        session.set_dry(true);
        assert!(session.snapshot().dry);
        session.set_dry(false);
        assert!(
            !session.snapshot().dry,
            "a stale snapshot would undo ARMADO"
        );
    }

    #[test]
    fn land_replaces_a_transaction_waiting_for_its_ack() {
        let vehicle = MockVehicle::spawn_with(true, true);
        let session = flying_session(&vehicle, "land-replaces");
        // The arm command is lost: its transaction waits 3 s for an ACK.
        vehicle.observed.cmd_drop.store(1, Ordering::SeqCst);
        session.push(Command::Takeoff);
        assert!(wait_until(3, || vehicle
            .observed
            .commands
            .load(Ordering::SeqCst)
            == 1));
        session.request_land();
        assert!(
            wait_until(2, || vehicle.observed.lands.load(Ordering::SeqCst) == 1),
            "land waited behind the takeoff"
        );
    }

    #[test]
    fn land_ordered_while_the_link_is_down_goes_out_when_it_returns() {
        let vehicle = MockVehicle::spawn_with(true, true);
        let session = flying_session(&vehicle, "land-flicker");
        vehicle.pause.store(true, Ordering::SeqCst);
        assert!(wait_until(8, || session.snapshot().osd.is_none()));
        session.request_land();
        // Several engine ticks pass with the link still down before it returns.
        std::thread::sleep(Duration::from_millis(400));
        vehicle.pause.store(false, Ordering::SeqCst);
        assert!(
            wait_until(8, || vehicle.observed.lands.load(Ordering::SeqCst) == 1),
            "the order was lost with the link"
        );
    }

    #[test]
    fn a_vehicle_lost_in_flight_is_not_one_that_is_connecting() {
        for armed in [true, false] {
            let vehicle = MockVehicle::spawn_with(true, armed);
            let mut session = MavlinkSession::new(vehicle.endpoint(), test_cfg("lost"));
            session.start();
            assert!(wait_until(6, || session.snapshot().osd.is_some()));
            vehicle.pause.store(true, Ordering::SeqCst);
            assert!(wait_until(8, || session.snapshot().osd.is_none()));
            let snap = session.snapshot();
            assert!(snap.status_text.starts_with("Enlace perdido"));
            assert_eq!(snap.flew_this_session, armed);
            assert_eq!(snap.stage == Stage::Live, armed, "{:?}", snap.stage);
            assert!(snap.link_age_s.is_some_and(|age| age > LINK_LOST_TIMEOUT_S));
            assert!(snap.dry && snap.fc_mode.is_none() && snap.speed_ms.is_none());
            session.stop();
            assert!(!session.snapshot().flew_this_session);
        }
    }

    #[test]
    fn a_vehicle_without_a_heartbeat_is_lost_even_if_its_data_keeps_coming() {
        let vehicle = MockVehicle::spawn_with(true, true);
        let mut session = flying_session(&vehicle, "faint");
        vehicle.observed.mute.store(0, Ordering::SeqCst);
        assert!(wait_until(8, || session.snapshot().osd.is_none()));
        let age = session.snapshot().link_age_s;
        assert!(age.is_some_and(|age| age > LINK_LOST_TIMEOUT_S), "{age:?}");
        session.stop();
    }

    #[test]
    fn force_land_lands_too() {
        let vehicle = MockVehicle::spawn_with(true, true);
        let session = flying_session(&vehicle, "force-land");
        session.request_force_land();
        assert!(wait_until(3, || vehicle
            .observed
            .lands
            .load(Ordering::SeqCst)
            == 1));
        assert!(wait_until(2, || {
            session.snapshot().fc_mode.as_deref() == Some(LANDING)
        }));
    }

    #[test]
    fn an_armed_vehicle_without_a_position_can_be_told_to_land() {
        let vehicle = MockVehicle::spawn_with(true, true);
        let seen = &vehicle.observed;
        seen.quiet.store(true, Ordering::SeqCst);
        let mut session = MavlinkSession::new(vehicle.endpoint(), test_cfg("land-blind"));
        session.start();
        // Before the telemetry is asked for: only a heartbeat, and it says armed.
        assert!(wait_until(2, || session.snapshot().land_ready));
        assert!(session.snapshot().osd.is_none());
        session.request_land();
        assert!(wait_until(3, || seen.lands.load(Ordering::SeqCst) == 1));
        session.stop();
    }

    #[test]
    fn safety_orders_arbitrate_with_the_transaction_in_flight() {
        let (tx, _rx) = std::sync::mpsc::sync_channel(1);
        let peer = Peer {
            addr: "127.0.0.1:1".parse().unwrap(),
            system: 1,
            component: 1,
        };
        let soon = Instant::now() + Duration::from_secs(3);
        let safety = |kind| Transaction::Safety {
            peer,
            kind,
            sends: 1,
            next_send: soon,
            deadline: soon,
        };
        let upload = Transaction::Upload {
            peer,
            items: Vec::new(),
            waypoints: 0,
            next: 0,
            reply: tx,
            deadline: soon,
        };
        use {SafetyKind::*, SafetySlot::*};
        let (land, disarm) = (safety(Land), safety(Disarm));
        for airborne in [false, true] {
            assert_eq!(safety_slot(None, Land, airborne), Start);
            assert_eq!(safety_slot(Some(&upload), Land, airborne), Replace);
            assert_eq!(safety_slot(Some(&land), Land, airborne), Duplicate);
            assert_eq!(safety_slot(Some(&land), Disarm, airborne), Wait);
        }
        assert_eq!(safety_slot(Some(&disarm), Land, true), Replace);
        assert_eq!(safety_slot(Some(&disarm), Land, false), Wait);
        assert!(survives_link_loss(&Command::Land));
        assert!(survives_link_loss(&Command::Disarm));
        assert!(!survives_link_loss(&Command::Takeoff));
    }

    #[test]
    fn a_landing_needs_new_evidence_from_a_vehicle_with_a_known_mode() {
        use apm::{MavAutopilot::*, MavModeFlag as Flag, MavType::*};
        let log = test_log("land-evidence");
        let sock = socket();
        let mut wire = Wire::open("udpin:127.0.0.1:0").unwrap();
        for kind in [SafetyKind::Land, SafetyKind::AutoLand] {
            let (_, mut tele) = live_peer(sock.local_addr().unwrap());
            let mut beat = apm::HEARTBEAT_DATA {
                autopilot: MAV_AUTOPILOT_ARDUPILOTMEGA,
                mavtype: MAV_TYPE_QUADROTOR,
                custom_mode: 9,
                base_mode: Flag::MAV_MODE_FLAG_SAFETY_ARMED
                    | Flag::MAV_MODE_FLAG_CUSTOM_MODE_ENABLED,
                ..Default::default()
            };
            ingest(
                &mut tele,
                &apm::MavMessage::HEARTBEAT(beat.clone()),
                Instant::now() - Duration::from_millis(100),
            );
            let mut tx = Transaction::begin_safety(kind, &mut wire, &mut tele, &log).unwrap();
            assert!(matches!(
                read_message(&sock),
                apm::MavMessage::COMMAND_LONG(_)
            ));
            assert!(!tx.poll(&mut wire, &mut tele, None, &log));
            beat.base_mode = Flag::MAV_MODE_FLAG_SAFETY_ARMED;
            for mode in [4, 6, 9] {
                beat.custom_mode = mode;
                ingest(
                    &mut tele,
                    &apm::MavMessage::HEARTBEAT(beat.clone()),
                    Instant::now(),
                );
                assert_eq!(tele.mode(), None);
                assert!(!tele.takes_off() && !tele.copter_returning(Instant::now()));
                assert!(!tx.poll(&mut wire, &mut tele, None, &log));
            }
            beat.base_mode |= Flag::MAV_MODE_FLAG_CUSTOM_MODE_ENABLED;
            beat.mavtype = MAV_TYPE_GENERIC;
            ingest(
                &mut tele,
                &apm::MavMessage::HEARTBEAT(beat.clone()),
                Instant::now(),
            );
            assert!(!tx.poll(&mut wire, &mut tele, None, &log));
            beat.mavtype = MAV_TYPE_QUADROTOR;
            ingest(&mut tele, &apm::MavMessage::HEARTBEAT(beat), Instant::now());
            assert!(tx.poll(&mut wire, &mut tele, None, &log));
        }
    }

    #[test]
    fn landing_mode_is_read_per_autopilot() {
        let mut tele = TeleState {
            autopilot: Some(apm::MavAutopilot::MAV_AUTOPILOT_ARDUPILOTMEGA),
            kind: Some(apm::MavType::MAV_TYPE_QUADROTOR),
            armed: true,
            custom_mode: 9,
            custom_mode_enabled: true,
            ..Default::default()
        };
        assert!(tele.landing_mode());
        tele.autopilot = Some(apm::MavAutopilot::MAV_AUTOPILOT_PX4);
        assert!(!tele.landing_mode(), "9 is not a PX4 landing mode");
        tele.custom_mode = (4 << 16) | (6 << 24);
        assert!(tele.landing_mode());
    }

    fn two_waypoints() -> Vec<crate::mission_plan::Waypoint> {
        vec![
            crate::mission_plan::Waypoint {
                lat: 40.4167,
                lon: -3.7037,
                alt_m: 35.0,
                hold_s: 2.0,
                photo: false,
            },
            crate::mission_plan::Waypoint {
                lat: 40.4172,
                lon: -3.7031,
                alt_m: 40.0,
                hold_s: 0.0,
                photo: false,
            },
        ]
    }

    /// Uploads `two_waypoints` at 7.5 m/s to a grounded mock and returns what it saw.
    fn upload_to_mock(autopilot: apm::MavAutopilot) -> (usize, Arc<Observed>) {
        let vehicle = MockVehicle::spawn_with(true, false);
        vehicle
            .observed
            .autopilot
            .store(autopilot as u8, Ordering::SeqCst);
        let mut session = MavlinkSession::new(vehicle.endpoint(), test_cfg("upload-items"));
        session.start();
        assert!(wait_until(6, || {
            let snap = session.snapshot();
            snap.stage == Stage::Live && snap.osd.is_some()
        }));
        let rx = session.upload_mission(&two_waypoints(), 7.5).unwrap();
        let done = rx.recv_timeout(Duration::from_secs(6)).unwrap().unwrap();
        session.stop();
        (done, vehicle.observed.clone())
    }

    #[test]
    fn ardupilot_mission_starts_with_the_home_item_and_the_plan_speed() {
        let (done, seen) = upload_to_mock(apm::MavAutopilot::MAV_AUTOPILOT_ARDUPILOTMEGA);
        assert_eq!(done, 2, "the caller counts waypoints, not items");
        assert_eq!(seen.count.load(Ordering::SeqCst), 4);
        let items = seen.items.lock().unwrap().clone();
        let seqs: Vec<u16> = items.iter().map(|i| i.0).collect();
        assert_eq!(seqs, [0, 1, 2, 3]);
        // Item 0 is the home slot ArduPilot overwrites, not the first waypoint.
        assert_eq!(items[0].1, apm::MavCmd::MAV_CMD_NAV_WAYPOINT as u16);
        assert_eq!(items[0].7, apm::MavFrame::MAV_FRAME_GLOBAL as u8);
        assert_eq!(items[1].1, apm::MavCmd::MAV_CMD_DO_CHANGE_SPEED as u16);
        assert_eq!((items[1].5, items[1].6), (1.0, 7.5));
        assert_eq!((items[2].2, items[2].3), (404_167_000, -37_037_000));
        assert_eq!(items[2].4, 35.0);
        assert_eq!((items[3].2, items[3].3), (404_172_000, -37_031_000));
    }

    #[test]
    fn px4_mission_has_no_home_item_but_keeps_the_plan_speed() {
        let (done, seen) = upload_to_mock(apm::MavAutopilot::MAV_AUTOPILOT_PX4);
        assert_eq!(done, 2);
        assert_eq!(seen.count.load(Ordering::SeqCst), 3);
        let items = seen.items.lock().unwrap().clone();
        assert_eq!(items[0].1, apm::MavCmd::MAV_CMD_DO_CHANGE_SPEED as u16);
        assert_eq!(items[0].6, 7.5);
        assert_eq!(items[1].1, apm::MavCmd::MAV_CMD_NAV_WAYPOINT as u16);
        assert_eq!((items[1].0, items[1].2), (1, 404_167_000));
        assert_eq!(items[2].0, 2);
    }

    #[test]
    fn mission_speed_must_be_a_positive_finite_number() {
        for bad in [0.0, -1.0, f64::NAN, f64::INFINITY, 1e300] {
            assert!(validate_speed(bad).is_err(), "{bad}");
        }
        assert!(validate_speed(0.5).is_ok());
    }

    fn osd_at(tele: &TeleState, now: Instant) -> Osd {
        tele.to_osd(now).expect("position and heartbeat are fresh")
    }

    fn grounded_tele(relative_alt_mm: i32, now: Instant) -> TeleState {
        let mut tele = TeleState {
            peer: Some(Peer {
                addr: "127.0.0.1:1".parse().unwrap(),
                system: 1,
                component: 1,
            }),
            ..Default::default()
        };
        ingest(&mut tele, &heartbeat(), now);
        ingest(
            &mut tele,
            &apm::MavMessage::GLOBAL_POSITION_INT(apm::GLOBAL_POSITION_INT_DATA {
                relative_alt: relative_alt_mm,
                ..Default::default()
            }),
            now,
        );
        tele
    }

    #[test]
    fn an_attitude_nobody_sent_is_not_a_level_one() {
        let now = Instant::now();
        let mut tele = grounded_tele(0, now);
        let osd = osd_at(&tele, now);
        assert!(osd.roll.is_nan() && osd.pitch.is_nan());
        let att = apm::MavMessage::ATTITUDE(Default::default());
        ingest(&mut tele, &att, now);
        let osd = osd_at(&tele, now);
        assert_eq!((osd.roll, osd.pitch), (0., 0.));
    }

    #[test]
    fn barometer_drift_on_the_ground_never_blocks_the_upload_gate() {
        let now = Instant::now();
        for drift_mm in [-400, -150, 120, 300, 800] {
            let tele = grounded_tele(drift_mm, now);
            let osd = osd_at(&tele, now);
            assert!(
                osd.on_ground && !osd.in_air,
                "{drift_mm} mm: STANDBY and disarmed is on the ground"
            );
            assert!(tele.can_upload(now), "{drift_mm} mm");
        }
    }

    #[test]
    fn landed_state_from_the_autopilot_overrides_the_altitude() {
        let now = Instant::now();
        let mut tele = grounded_tele(800, now);
        tele.armed = true;
        tele.landed = Some((apm::MavLandedState::MAV_LANDED_STATE_ON_GROUND, now));
        let osd = osd_at(&tele, now);
        assert!(osd.on_ground && !osd.in_air);
        tele.landed = Some((apm::MavLandedState::MAV_LANDED_STATE_IN_AIR, now));
        tele.pos.as_mut().unwrap().0.relative_alt = 0;
        let osd = osd_at(&tele, now);
        assert!(!osd.on_ground && osd.in_air);
        // A stale landed_state is ignored: armed STANDBY at 0 m falls back to the height rule.
        tele.landed = Some((
            apm::MavLandedState::MAV_LANDED_STATE_IN_AIR,
            now - Duration::from_secs(30),
        ));
        let osd = osd_at(&tele, now);
        assert!(osd.on_ground && !osd.in_air);
    }

    #[test]
    fn an_armed_unclassified_vehicle_keeps_the_height_rule() {
        assert_eq!(
            ground_state(None, MAV_STATE_STANDBY, true, 50),
            (true, false)
        );
        assert_eq!(
            ground_state(None, MAV_STATE_STANDBY, true, 300),
            (false, false)
        );
        assert_eq!(
            ground_state(None, MAV_STATE_STANDBY, true, 900),
            (false, true)
        );
        assert_eq!(
            ground_state(None, apm::MavState::MAV_STATE_ACTIVE as u8, true, 0),
            (false, true)
        );
    }

    #[test]
    fn home_survives_the_minute_after_it_was_announced() {
        let t0 = Instant::now();
        let mut tele = grounded_tele(0, t0);
        ingest(
            &mut tele,
            &apm::MavMessage::HOME_POSITION(apm::HOME_POSITION_DATA {
                latitude: 404_167_750,
                longitude: -37_037_920,
                ..Default::default()
            }),
            t0,
        );
        // Two minutes later the heartbeat is fresh but HOME_POSITION never repeated.
        let later = t0 + Duration::from_secs(120);
        ingest(&mut tele, &heartbeat(), later);
        assert!(tele.live(later));
        let home = published_home(&tele, true).expect("home must outlive 60 s");
        assert!((home.lat - 40.416775).abs() < 1e-6);
        assert!(published_home(&tele, false).is_none(), "no link, no home");
    }
}
