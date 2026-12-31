//! Driver CRSF (Crossfire) por puerto serie/USB de un módulo ELRS externo:
//! BETAFPV ELRS Micro TX 2,4 GHz, RadioMaster Ranger, BetaFPV Nano TX, etc.
//!
//! **Qué es y qué no es.** El módulo ELRS es un enlace de radio, no un dron:
//! Cometa habla con el módulo y el módulo con el receptor del cuadricóptero.
//! Por eso este driver no tiene vídeo ni RTH, y el "armar" es el canal AUX del
//! modelo, no un comando del FC. La telemetría llega **de vuelta** por ELRS
//! (actitud, batería, estadísticas de enlace) y es la que se pinta.
//!
//! **Seguridad.** Los sticks solo se envían si `dry == false`; con SEGURO activo
//! van a neutro salvo gas y ARM, ambos al mínimo. Si el módulo deja de responder
//! (o se desconecta el USB) se dejan de enviar tramas y ganan los failsafes del
//! FC y del módulo: aquí no se inventa un "aterrizaje" que el enlace no puede
//! ordenar.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serialport::SerialPortType;

use crate::crsf;
use crate::driver::{Capabilities, DriverSession, DroneDriver};
use crate::flight::apply_deadzone;
use crate::link_health::{LinkHealth, LinkQuality};
use crate::session::{LogSink, SessionConfig, Shared, Snapshot, Stage};

mod level;
mod monitor;
mod power;
pub use level::AngleLevel;
pub use monitor::{Balance, LevelReport, RollPulse};
pub use power::{acknowledge_inspection, inspection_ready, Power};

/// Intervalo de envío de canales. El módulo acepta hasta el ritmo del paquete
/// de radio (hasta 500 Hz); 100 Hz deja margen sin ahogar el puerto.
const SEND_INTERVAL_MS: u64 = 10;
/// Longest gap the progressive gas integrates. Real elapsed time keeps the
/// selected slew rate after a late tick; the cap stops a long
/// stall (suspend, debugger) from jumping the throttle.
const MAX_TICK_DT: Duration = Duration::from_millis(100);

/// Accumulate every successful pilot write between log lines. Sampling a
/// single frame at 4 Hz otherwise hides momentary deflections and gas changes.
#[derive(Default)]
struct ChannelWindow {
    count: u32,
    min: [u16; 3],
    max: [u16; 3],
    // Both signs of each axis, so steering on one cannot mask a kick on the other.
    lateral: [LateralTrace; 4],
}

#[derive(Default)]
struct LateralTrace {
    peak: Option<LateralPeak>,
    max_age_ms: u128,
    writes: u32,
    polls: u32,
    states: u32,
    last_poll: Option<(Instant, u32)>,
}

struct LateralPeak {
    t_ms: u128,
    age_ms: u128,
    packet: u32,
    pad: [f64; 4],
    aetr: [u16; 4],
}

impl ChannelWindow {
    fn record(&mut self, channels: &[u16; 16], pilot: &Pilot, t0: Instant, sent_at: Instant) {
        for (i, &v) in channels[..3].iter().enumerate() {
            if self.count == 0 {
                self.min[i] = v;
                self.max[i] = v;
            } else {
                self.min[i] = self.min[i].min(v);
                self.max[i] = self.max[i].max(v);
            }
        }
        self.count += 1;
        let Some((at, packet)) = pilot.trace_poll else {
            return;
        };
        for (axis, &value) in channels[..2].iter().enumerate() {
            if value == crsf::CH_CENTER {
                continue;
            }
            let trace = &mut self.lateral[2 * axis + usize::from(value > crsf::CH_CENTER)];
            trace.writes += 1;
            let age_ms = sent_at.saturating_duration_since(at).as_millis();
            trace.max_age_ms = trace.max_age_ms.max(age_ms);
            // The same poll can feed several writes. A fresh XInput poll can
            // also report the same packet number while the stick is held.
            if trace.last_poll.is_none_or(|(last, _)| at > last) {
                trace.polls += 1;
                if trace.last_poll.is_none_or(|(_, n)| packet != n) {
                    trace.states += 1;
                }
                trace.last_poll = Some((at, packet));
            }
            // Retain the first write of an equal peak, including its poll age.
            if trace.peak.as_ref().is_none_or(|p| {
                value.abs_diff(crsf::CH_CENTER) > p.aetr[axis].abs_diff(crsf::CH_CENTER)
            }) {
                trace.peak = Some(LateralPeak {
                    t_ms: sent_at.saturating_duration_since(t0).as_millis(),
                    age_ms,
                    packet,
                    pad: pilot.axes,
                    aetr: [channels[0], channels[1], channels[2], channels[3]],
                });
            }
        }
    }
}

impl std::fmt::Display for ChannelWindow {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let [a0, e0, t_min] = self.min;
        let [a1, e1, t_max] = self.max;
        write!(
            f,
            "writes={} roll={a0}..{a1} pitch={e0}..{e1} gas={t_min}..{t_max}",
            self.count
        )?;
        let labels = ["roll_neg", "roll_pos", "pitch_neg", "pitch_pos"];
        for (label, trace) in labels.into_iter().zip(&self.lateral) {
            let Some(p) = &trace.peak else { continue };
            let [lx, ly, rx, ry] = p.pad;
            let [a, e, t, r] = p.aetr;
            write!(
                f,
                " {label}_t_ms={} {label}_pad={lx:.5},{ly:.5},{rx:.5},{ry:.5} \
                 {label}_aetr={a},{e},{t},{r} {label}_age_ms={} {label}_packet={} \
                 {label}_writes={} {label}_polls={} {label}_states={} {label}_max_age_ms={}",
                p.t_ms,
                p.age_ms,
                p.packet,
                trace.writes,
                trace.polls,
                trace.states,
                trace.max_age_ms
            )?;
        }
        Ok(())
    }
}

/// Sin ninguna trama del módulo en este tiempo, el enlace se marca perdido.
const LINK_LOST: Duration = Duration::from_millis(500);
/// Sin tramas durante este tiempo se cierra la sesión (el módulo se apagó).
const LINK_GONE: Duration = Duration::from_secs(3);
/// Below half of the packets the aircraft still obeys, close to its failsafe.
const LQ_POOR: u8 = 50;
/// Margen hasta la primera trama: abrir el puerto puede reiniciar el ESP32
/// del módulo (DTR/RTS) y, tras arrancar, aún tiene que fijar el baudio.
pub const FIRST_FRAME_GRACE: Duration = Duration::from_secs(10);

pub const WAITING_FOR_MODULE: &str = "Esperando a la radio";
pub const NO_RESPONSE: &str = "La radio no responde";
pub const INVALID_DATA: &str = "Llegan datos, pero no son de una radio ELRS";
pub const LINK_INTERRUPTED: &str = "Se ha cortado el enlace · La radio ya no responde";

fn timeout_reason(received: u64, was_linked: bool) -> &'static str {
    match (received, was_linked) {
        (_, true) => LINK_INTERRUPTED,
        (0, false) => NO_RESPONSE,
        _ => INVALID_DATA,
    }
}

/// Busca puertos que puedan ser un módulo ELRS por USB serie.
pub fn candidates() -> Vec<(String, String)> {
    let Ok(ports) = serialport::available_ports() else {
        return Vec::new();
    };
    ports
        .into_iter()
        .map(|p| {
            let label = match &p.port_type {
                SerialPortType::UsbPort(info) => {
                    let mut s = String::new();
                    if let Some(m) = &info.manufacturer {
                        s.push_str(m);
                    }
                    if let Some(prod) = &info.product {
                        if !s.is_empty() {
                            s.push(' ');
                        }
                        s.push_str(prod);
                    }
                    if s.is_empty() {
                        format!("USB {:04x}:{:04x}", info.vid, info.pid)
                    } else {
                        format!("{s} ({:04x}:{:04x})", info.vid, info.pid)
                    }
                }
                _ => "puerto serie".to_string(),
            };
            (p.port_name, label)
        })
        .collect()
}

/// Driver: fábrica de sesiones CRSF.
pub struct CrsfDriver {
    port: String,
    baud: u32,
    /// Canal AUX que hace de ARM en el modelo (1 = CH5, estilo Betaflight).
    arm_channel: u8,
}

impl CrsfDriver {
    pub fn new(port: impl Into<String>, baud: u32, arm_channel: u8) -> Self {
        Self {
            port: port.into(),
            baud: if baud == 0 { crsf::BAUD_DEFAULT } else { baud },
            // Índice de canal 0..15; CH5 = 4.
            arm_channel: arm_channel.clamp(5, 16) - 1,
        }
    }
}

impl DroneDriver for CrsfDriver {
    fn model(&self) -> &str {
        "elrs-crsf"
    }

    fn display_name(&self) -> &str {
        "ELRS / CRSF"
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            telemetry: true,
            sticks: true,
            // "Armar" aquí es el AUX del modelo: el módulo no despega nada.
            commands: false,
            video_stream: false,
            rth: false,
            gimbal: false,
            recording: false,
            mission_upload: false,
        }
    }

    fn session(&self, cfg: SessionConfig) -> Box<dyn DriverSession> {
        Box::new(CrsfSession::new(
            self.port.clone(),
            self.baud,
            self.arm_channel as usize,
            cfg,
        ))
    }
}

pub struct CrsfSession {
    shared: Arc<Shared>,
    stop: Arc<AtomicBool>,
    port: String,
    baud: u32,
    arm_channel: usize,
    cfg: SessionConfig,
    handle: Option<std::thread::JoinHandle<()>>,
    tx_packets: Arc<AtomicU64>,
    rx_packets: Arc<AtomicU64>,
}

impl CrsfSession {
    fn new(port: String, baud: u32, arm_channel: usize, cfg: SessionConfig) -> Self {
        let controls = crate::drivers::neo::Controls {
            dry: true,
            base_gain: cfg.gain.clamp(0.1, 1.0),
            sport_mode: false,
            expo: cfg.settings.expo,
            deadzone: cfg.settings.deadzone,
            hover_throttle: cfg.settings.hover_throttle,
            invert: [
                cfg.settings.invert_throttle,
                cfg.settings.invert_yaw,
                cfg.settings.invert_pitch,
                cfg.settings.invert_roll,
            ],
            control_mode: cfg.settings.mode,
            batt_land_soc: cfg.settings.batt_land_soc,
            geofence_alt_m: cfg.settings.geofence_alt_m,
            geofence_dist_m: cfg.settings.geofence_dist_m,
            geofence_land: cfg.settings.geofence_land,
            gps_takeoff_min: cfg.settings.gps_takeoff_min,
            gps_stable_s: cfg.settings.gps_stable_s,
            allow_no_gps_flight: cfg.settings.allow_no_gps_flight,
            input_source: crate::settings::InputSource::Gamepad,
            ui_modal: false,
            weather_hold: false,
            pending: Vec::new(),
            csv_request: None,
            capture_request: None,
        };
        let mut snap = Snapshot {
            dry: true,
            gain: cfg.gain.clamp(0.1, 1.0),
            method: "crsf".into(),
            ..Default::default()
        };
        snap.status_text = "Desconectado".into();
        let shared = Arc::new(Shared {
            controls: Mutex::new(controls),
            snapshot: Mutex::new(snap),
            log: cfg.log.clone(),
            gamepad: cfg.gamepad.clone(),
            keyboard: Default::default(),
            // CRSF no transporta vídeo: worker nulo para conservar la forma.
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
            port,
            baud,
            arm_channel,
            cfg,
            handle: None,
            tx_packets: Arc::new(AtomicU64::new(0)),
            rx_packets: Arc::new(AtomicU64::new(0)),
        }
    }
}

/// CRSF is manual. A centred spring stick holds a throttle value, never a height.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GasStatus {
    pub confirmed: bool,
    pub enabled: bool,
    pub ready: bool,
    pub percent: u8,
    /// ARM low was sent, but no later disarmed FC report has arrived yet.
    pub awaiting_disarm: bool,
    pub holding_cut: bool,
    pub angle_curve: bool,
}

const CUT_HOLD: Duration = Duration::from_millis(300);
const CUT_BUTTONS: u16 = crate::sticks::XINPUT_LEFT_SHOULDER | crate::sticks::XINPUT_RIGHT_SHOULDER;

/// Count only consecutive polls of the same controller. A delayed USB write
/// or a stalled controller thread is not evidence that both buttons stayed down.
#[derive(Default)]
pub struct CutHold(Option<(Instant, Instant)>);

impl CutHold {
    pub fn update(&mut self, buttons: u16, stamp: Instant) -> bool {
        if buttons & CUT_BUTTONS != CUT_BUTTONS {
            self.0 = None;
            return false;
        }
        let start = self
            .0
            .filter(|&(_, last)| {
                stamp >= last && stamp.duration_since(last) <= Duration::from_millis(75)
            })
            .map_or(stamp, |(start, _)| start);
        self.0 = Some((start, stamp));
        stamp.duration_since(start) >= CUT_HOLD
    }
}

#[derive(Default)]
struct Pilot {
    slot: Option<Option<u8>>,
    refusal: Option<PadRefusal>,
    level: f64,
    enabled: bool,
    ready: bool,
    enable_at: Option<Instant>,
    fc_ready: bool,
    last_tick: Option<Instant>,
    hold: CutHold,
    axes: [f64; 4],
    trace_poll: Option<(Instant, u32)>,
    cut: bool,
    angle_curve: bool,
    soft_gas: bool,
}

impl Pilot {
    fn status(&self) -> GasStatus {
        GasStatus {
            confirmed: self.fc_ready,
            enabled: self.enabled,
            ready: self.ready && !self.enabled,
            percent: throttle_percent(self.level),
            awaiting_disarm: false,
            holding_cut: self.hold.0.is_some(),
            angle_curve: self.enabled && self.angle_curve,
        }
    }

    fn lock_gas(&mut self) {
        self.enabled = false;
        self.ready = false;
        self.level = 0.;
        self.last_tick = None;
        self.enable_at = None;
    }

    fn tick(&mut self, now: Instant, gas: f64, deadzone: f64, centred: bool) -> f64 {
        // A valid stick always asks for a rate, including at the end stop.
        // An invalid reading must never coast through the normal ramp.
        if !(-1.0..=1.0).contains(&gas) {
            self.lock_gas();
            return -1.;
        }
        let dt = self.last_tick.replace(now).map_or(0., |prev| {
            now.saturating_duration_since(prev)
                .min(MAX_TICK_DT)
                .as_secs_f64()
        });
        self.ready = self.fc_ready && centred;
        if let Some(request) = self.enable_at.take() {
            if !self.enabled
                && self.ready
                && now.saturating_duration_since(request) <= Duration::from_millis(200)
            {
                self.enabled = true;
                // The button alone can never send thrust.
                return -1.;
            }
        }
        if self.enabled {
            self.level =
                progressive_level(self.level, throttle_input(gas, deadzone), dt, self.soft_gas);
            // Only a physical bottom stop may latch the encoded minimum.
            if gas <= -0.95 && throttle_at_minimum(self.level) {
                self.lock_gas();
            }
        }
        2. * self.level - 1.
    }
}

/// A request can only unlock the current armed session, never arm a vehicle.
/// The engine checks mode, freshness, pad identity and neutral again at TX.
pub fn request_progressive_throttle(shared: &Shared) -> bool {
    request_throttle_profile(shared, false)
}

/// Opt-in, per session. The FC must explicitly report armed ANGLE at unlock.
pub fn request_throttle_profile(shared: &Shared, angle_curve: bool) -> bool {
    request_throttle_options(shared, angle_curve, false)
}

/// Both curves are fixed for the duration of a manual throttle unlock.
pub fn request_throttle_options(shared: &Shared, angle_curve: bool, soft_gas: bool) -> bool {
    {
        let s = crate::sync::lock(&shared.snapshot);
        if s.method != "crsf"
            || s.dry
            || s.stage != Stage::Live
            || !s.crsf_gas.ready
            || !s
                .betaflight_mode()
                .is_some_and(|mode| mode.can_start(angle_curve))
        {
            return false;
        }
    }
    let mut c = crate::sync::lock(&shared.controls);
    if c.dry {
        return false;
    }
    c.pending
        .push(crate::drivers::neo::Action::CrsfEnableThrottle(
            Instant::now(),
            angle_curve,
            soft_gas,
        ));
    true
}

/// Canales CRSF (16 × 11 bits) a partir del mando y del estado de
/// control. Una sola implementación: antes estaba duplicada en la sesión y en
/// el lazo, y las dos podían divergir.
fn build_channels(
    shared: &Arc<Shared>,
    arm_channel: usize,
    land_hold: bool,
    confirmed: bool,
    pilot: &mut Pilot,
) -> [u16; 16] {
    let (dry, expo, deadzone, invert, control_mode, gain, sport) = {
        let c = crate::sync::lock(&shared.controls);
        (
            c.dry,
            c.expo,
            c.deadzone,
            c.invert,
            c.control_mode,
            c.base_gain,
            c.sport_mode,
        )
    };
    let mut ch = safe_channels(arm_channel);
    // Reject and consume an arm request, never change an active flight.
    if !dry && pilot.slot.is_none() && crate::sync::lock(&shared.snapshot).crsf_power.inspect {
        crate::sync::lock(&shared.controls).dry = true;
        *pilot = Pilot::default();
        return ch;
    }
    if dry {
        *pilot = Pilot::default();
        return ch;
    }
    // La muestra validada es la misma que se transmite. Nunca releer el mando
    // entre la comprobación de gas y el empaquetado.
    let sample = shared.gamepad.read_sample();
    let refusal = if pilot.slot.is_none() {
        sample_refusal(sample, control_mode == 1, invert[0])
    } else {
        None
    };
    let Some(sample) = sample.filter(|s| {
        let p = s.reading;
        [p.lx, p.ly, p.rx, p.ry, p.lt, p.rt]
            .into_iter()
            .all(|v| (-1.0..=1.0).contains(&v))
            && match pilot.slot {
                None => confirmed && !land_hold && refusal.is_none(),
                Some(slot) => p.slot == slot,
            }
    }) else {
        *pilot = Pilot {
            refusal,
            ..Default::default()
        };
        crate::sync::lock(&shared.controls).dry = true;
        return ch;
    };
    let pad = sample.reading;
    pilot.slot = Some(pad.slot);
    pilot.axes = [pad.lx, pad.ly, pad.rx, pad.ry];
    pilot.trace_poll = Some((sample.at, pad.packet));
    if pilot.hold.update(sample.cut_buttons, sample.at) {
        *pilot = Pilot {
            cut: true,
            ..Default::default()
        };
        let mut controls = crate::sync::lock(&shared.controls);
        controls.dry = true;
        controls.pending.clear();
        return ch;
    }
    let stick = gas_stick(&pad, control_mode == 1, invert[0]);
    // Keep the original bottom cut on transmitters without the dedicated
    // Legion reader. Some custom radios have no physical shoulder buttons.
    if land_hold || (!shared.gamepad.full_travel_descent() && stick <= -0.95) {
        pilot.lock_gas();
    }
    // At unlock, every axis that will be transmitted must actually produce
    // centre. A configured deadzone below 10% needs a tighter neutral check.
    let pitch = if control_mode == 1 { pad.ly } else { pad.ry };
    let centred = [pad.lx, pad.rx, pitch]
        .iter()
        .all(|v| v.abs() <= deadzone.min(0.10))
        && [stick, pad.lt, pad.rt].iter().all(|v| v.abs() <= 0.10)
        && pad.buttons == 0;
    let gas = pilot.tick(Instant::now(), stick, deadzone, centred);
    ch[arm_channel] = crsf::axis_to_channel(1.0);
    if !pilot.enabled {
        return ch;
    }
    let mut axes = pilot_axes(
        pilot.axes,
        control_mode,
        invert,
        deadzone,
        if sport { 1. } else { gain },
        expo,
        pilot.angle_curve,
    );
    axes[2] = gas;
    for (i, a) in axes.iter().enumerate() {
        ch[i] = crsf::axis_to_channel(*a);
    }
    ch
}

/// Sticks al centro; gas y todos los AUX abajo (~988 µs): ARM fuera y, en el
/// Meteor75, AUX2 en ANGLE (900-1300) en vez de HORIZON y AUX3/AUX4 (tortuga,
/// pitido) apagados. Al armar solo sube el canal ARM.
fn safe_channels(arm_channel: usize) -> [u16; 16] {
    let mut ch = [crsf::axis_to_channel(-1.0); 16];
    for axis in [0, 1, 3] {
        ch[axis] = crsf::CH_CENTER;
    }
    debug_assert!(arm_channel >= 4, "el ARM nunca pisa un stick");
    ch
}

/// CRSF landing has no motor bit: it requires armed control, a live link,
/// gas at minimum and the remaining axes centred. No `motors_running` here.
pub fn land_ready(p: &crate::sticks::GamepadReading, mode_one: bool, inverted: bool) -> bool {
    pad_refusal(p, mode_one, inverted).is_none()
}

/// Read-only check shared by the offline controller test, cockpit and TX.
/// A clear result describes only this sample and never authorizes a later one.
pub fn input_refusal(
    sample: Option<crate::sticks::PadSample>,
    mode_one: bool,
    inverted: bool,
) -> Option<&'static str> {
    sample_refusal(sample, mode_one, inverted).map(|r| r.diagnosis().1)
}

fn sample_refusal(
    sample: Option<crate::sticks::PadSample>,
    mode_one: bool,
    inverted: bool,
) -> Option<PadRefusal> {
    match sample {
        None => Some(PadRefusal::Missing),
        Some(s) if s.cut_buttons & CUT_BUTTONS != 0 => Some(PadRefusal::Shoulders),
        Some(s) => pad_refusal(&s.reading, mode_one, inverted),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PadRefusal {
    Missing,
    Shoulders,
    Throttle,
    Axes,
    Triggers,
    Buttons,
}

impl PadRefusal {
    fn diagnosis(self) -> (&'static str, &'static str) {
        match self {
            Self::Missing => ("no_pad", "No se ha armado · Sin lectura válida del mando"),
            Self::Shoulders => (
                "sticks_not_ready detail=shoulders",
                "No se ha armado · LB o RB pulsado",
            ),
            Self::Throttle => (
                "sticks_not_ready detail=throttle",
                "No se ha armado · El gas no está al mínimo",
            ),
            Self::Axes => (
                "sticks_not_ready detail=axes",
                "No se ha armado · Hay un eje fuera del centro",
            ),
            Self::Triggers => (
                "sticks_not_ready detail=triggers",
                "No se ha armado · Hay un gatillo pulsado",
            ),
            Self::Buttons => (
                "sticks_not_ready detail=buttons",
                "No se ha armado · Hay un botón pulsado",
            ),
        }
    }
}

fn pad_refusal(
    p: &crate::sticks::GamepadReading,
    mode_one: bool,
    inverted: bool,
) -> Option<PadRefusal> {
    let pitch = if mode_one { p.ly } else { p.ry };
    if !(-1.0..=-0.95).contains(&gas_stick(p, mode_one, inverted)) {
        Some(PadRefusal::Throttle)
    } else if ![p.lx, p.rx, pitch].into_iter().all(|v| v.abs() <= 0.10) {
        Some(PadRefusal::Axes)
    } else if ![p.lt, p.rt].into_iter().all(|v| v.abs() <= 0.10) {
        Some(PadRefusal::Triggers)
    } else if p.buttons != 0 {
        Some(PadRefusal::Buttons)
    } else {
        None
    }
}

/// Shared by the ELRS transmitter and the Meteor practice profile.
/// The throttle stays raw so that inversion and the end stop use physical travel.
pub fn pilot_axes(
    [lx, ly, rx, ry]: [f64; 4],
    mode: u8,
    invert: [bool; 4],
    deadzone: f64,
    gain: f64,
    expo: f64,
    angle_curve: bool,
) -> [f64; 4] {
    let (pitch, gas) = if mode == 1 { (ly, ry) } else { (ry, ly) };
    let shape = |v| lateral_response(v, deadzone, gain, expo, angle_curve);
    let orient = |x: f64, i: usize| if invert[i] { -x } else { x };
    [
        orient(shape(rx), 3),
        orient(shape(pitch), 2),
        orient(gas, 0),
        orient(lateral_response(lx, deadzone, gain, expo, false), 1),
    ]
}

pub(crate) fn throttle_input(gas: f64, deadzone: f64) -> f64 {
    apply_deadzone(gas, deadzone.max(0.10))
}

pub(crate) fn progressive_level(level: f64, input: f64, dt: f64, soft: bool) -> f64 {
    // A spring stick sets a rate. Equal opposite pulses should cancel, even
    // at full deflection. Never add thrust after release or infer altitude.
    let rate = if soft {
        apply_expo(input, 0.5) * 0.20
    } else {
        input * if input > 0. { 0.20 } else { 0.35 }
    };
    let next = (level + rate * dt).clamp(0., 1.);
    // Opposite pulses can leave roundoff above zero and skip the floor latch.
    if next < level && next <= 1e-12 {
        0.
    } else {
        next
    }
}

/// The wire, the displayed zero and the spring-return latch share one boundary.
pub(crate) fn throttle_at_minimum(level: f64) -> bool {
    crsf::axis_to_channel(2. * level - 1.) == crsf::axis_to_channel(-1.)
}

pub(crate) fn throttle_percent(level: f64) -> u8 {
    if throttle_at_minimum(level) {
        0
    } else {
        ((level * 100.).round() as u8).clamp(1, 100)
    }
}

/// Use the same response for the disarmed preview and the actual AETR encoder.
pub fn lateral_response(v: f64, deadzone: f64, gain: f64, expo: f64, angle_curve: bool) -> f64 {
    let x = apply_deadzone(v, deadzone);
    if angle_curve {
        // Gain defines the endpoint. Keep the same centre slope and deadzone.
        apply_expo(x, expo) * gain
    } else {
        apply_expo(x * gain, expo)
    }
}

fn apply_expo(v: f64, expo: f64) -> f64 {
    let v = v.clamp(-1.0, 1.0);
    let e = expo.clamp(0.0, 1.0);
    v * (1.0 - e) + v * v * v * e
}

impl DriverSession for CrsfSession {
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
        self.stop.store(false, Ordering::SeqCst);
        let shared = self.shared.clone();
        let stop = self.stop.clone();
        let port_name = self.port.clone();
        let baud = self.baud;
        let arm_channel = self.arm_channel;
        let tx = self.tx_packets.clone();
        let rx = self.rx_packets.clone();
        let log = self.cfg.log.clone();
        let handle = std::thread::Builder::new()
            .name("cometa-crsf".into())
            .spawn(move || run_engine(shared, stop, port_name, baud, arm_channel, tx, rx, log));
        match handle {
            Ok(h) => self.handle = Some(h),
            Err(e) => {
                self.cfg
                    .log
                    .error(&format!("[crsf] thread_start_failed err=\"{e}\""));
            }
        }
    }

    fn stop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
        let mut snap = crate::sync::lock(&self.shared.snapshot);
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

    /// Despegar no es una acción de CRSF: el AUX de arm ya se envía con los
    /// sticks. Se devuelve false con el motivo visible en vez de fingir.
    fn request_takeoff(&self) -> bool {
        let why = "Con ELRS no hay despegue automático";
        {
            let mut s = crate::sync::lock(&self.shared.snapshot);
            s.takeoff_refusal = why.into();
            s.status_text = why.into();
        }
        self.shared
            .log
            .warn("[crsf] takeoff_unsupported reason=no_auto_takeoff");
        false
    }

    // Únicamente una acción explícita de la interfaz puede solicitar el
    // cambio. El bucle serie vuelve a validar el enlace y el mando antes de TX.
    fn set_dry(&self, dry: bool) {
        crate::sync::lock(&self.shared.controls).dry = dry;
    }

    fn request_land(&self) {
        if !self.landing_allowed_now() {
            self.shared
                .log
                .warn("[crsf] land_blocked requires=armed+live+throttle_min+sticks_center");
            return;
        }
        crate::sync::lock(&self.shared.controls)
            .pending
            .push(crate::drivers::neo::Action::Land);
    }

    /// CRSF has no automatic landing: "land now" holds the throttle down too.
    fn request_force_land(&self) {
        self.request_land();
    }

    fn set_gain(&self, gain: f64) {
        crate::sync::lock(&self.shared.controls).base_gain = gain.clamp(0.1, 1.0);
    }

    /// Expo and dead zone apply at once. Stick mode and inversions
    /// only while control is off: switching them armed would swap throttle and
    /// pitch in flight. The app sends them again right before control is on.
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
                .info("[crsf] stick_mode_deferred apply=control_reactivated");
        }
    }
}

impl CrsfSession {
    fn landing_allowed_now(&self) -> bool {
        let (dry, mode, invert) = {
            let c = crate::sync::lock(&self.shared.controls);
            (c.dry, c.control_mode, c.invert[0])
        };
        let stage = crate::sync::lock(&self.shared.snapshot).stage;
        let pad = self.shared.gamepad.read_full();
        !dry && stage == Stage::Live && pad.is_some_and(|p| land_ready(&p, mode == 1, invert))
    }

    /// Constructor para pruebas del protocolo: no abre ningún puerto; el lazo
    /// se ejecuta con `link_loop` sobre un transporte en memoria.
    pub fn for_test(cfg: SessionConfig) -> Self {
        Self::new(String::new(), crsf::BAUD_DEFAULT, 4, cfg)
    }
}

/// 10 ms slots: 50 stalled writes in a row is half a second without sending.
const MAX_WRITE_STALLS: u32 = 50;

/// Status hints when the receiver link is up but aircraft telemetry is not.
pub const TELEMETRY_SLOW: &str = "Telemetría lenta · Sube Telem Ratio a 1:4 en la radio.";
pub const TELEMETRY_NONE: &str =
    "Sin telemetría del dron · Pon Telem Ratio a 1:4 en la radio y activa TELEMETRY en Betaflight.";

/// Shown when "Activar control" is refused, so SEGURO never comes back silently.
const ARM_REFUSED: &str =
    "No se ha armado · Gas abajo del todo, las demás palancas centradas, sin botones pulsados y con telemetría.";
/// Why Cometa will not arm for a given Betaflight flight-mode text. The sticks
/// message would be wrong here: the cause is the flight controller's state.
pub fn mode_refusal(raw: &str) -> &'static str {
    use crsf::FcArm::*;
    let mode = crsf::FcMode::parse(raw);
    match mode.arm {
        Inhibited => "Betaflight no deja armar · El motivo sale en Betaflight Configurator, en «Arming disabled».",
        RescueUnavailable => "Aún sin rescate por GPS · Espera a tener satélites.",
        Failsafe => "Betaflight está en failsafe · Así no se puede armar.",
        Ready if mode.name == "WAIT" => "Sin posición GPS · Cometa no arma hasta tenerla.",
        Ready | Unknown => "Cometa no arma en este modo · Usa Acro, Angle, Horizon o Air.",
        Armed => ARM_REFUSED,
    }
}

/// Cometa sends ARM high but Betaflight's own flight-mode frame still says
/// disarmed. CRSF does not carry the arming-disabled reason itself.
const FC_NOT_ARMED: &str = "Betaflight no ha armado · Control desactivado.";
const FC_DISARMED: &str = "Betaflight ha desarmado · Control desactivado.";
/// Betaflight arms on the next RC frame; telemetry may take a few frames more.
const FC_ARM_GRACE: Duration = Duration::from_millis(1500);

// Flight-mode telemetry can arrive slower than link statistics.
// Count two distinct recent reports, even with a 1 Hz mode update.
const MODE_INTERVAL: Duration = Duration::from_millis(1500);

/// Bucle del engine: abre el puerto y mantiene canales y telemetría.
#[allow(clippy::too_many_arguments)]
fn run_engine(
    shared: Arc<Shared>,
    stop: Arc<AtomicBool>,
    port_name: String,
    baud: u32,
    arm_channel: usize,
    tx_packets: Arc<AtomicU64>,
    rx_packets: Arc<AtomicU64>,
    log: Arc<LogSink>,
) {
    // El puerto lo ha elegido el usuario en el selector, pero se resuelve otra vez:
    // si Windows ha renumerado y ese COM es ahora la controladora, no se abre.
    let mut port = match crate::ports::abrir(&port_name, baud, Duration::from_millis(1), true) {
        Ok(p) => {
            log.info(&format!(
                "[crsf] port_opened port=\"{port_name}\" baud={baud}"
            ));
            p
        }
        Err(e) => {
            log.error(&format!(
                "[crsf] port_open_failed port=\"{port_name}\" err=\"{e}\""
            ));
            let mut s = crate::sync::lock(&shared.snapshot);
            s.stage = Stage::Error;
            s.status_text = format!("{port_name} · {e}");
            s.error = s.status_text.clone();
            return;
        }
    };
    link_loop(
        &shared,
        &stop,
        &mut port,
        arm_channel,
        &tx_packets,
        &rx_packets,
        &log,
    );
}

/// Gas stick after stick mode and inversion: -1 = fully down.
fn gas_stick(p: &crate::sticks::GamepadReading, mode_one: bool, inverted: bool) -> f64 {
    let gas = if mode_one { p.ry } else { p.ly };
    if inverted {
        -gas
    } else {
        gas
    }
}

/// The same frame is observed many times by the TX loop. Count only
/// distinct, recent Betaflight reports. Silence is never a disarm signal.
#[derive(Default)]
struct ArmFeedback {
    since: Option<Instant>,
    armed: bool,
    disarmed_at: Option<Instant>,
}

impl ArmFeedback {
    fn observe(&mut self, telemetry: &TelemetryAge, now: Instant) -> Option<&'static str> {
        let since = self.since?;
        let (at, _) = telemetry.flight_mode.as_ref()?;
        if now.saturating_duration_since(*at) > MODE_INTERVAL || telemetry.failsafe(now) {
            self.disarmed_at = None;
            return None;
        }
        let Some(armed) = telemetry.fc_armed(since) else {
            // Unrecognised reports cannot bridge two disarm observations.
            self.disarmed_at = None;
            return None;
        };
        if armed {
            self.armed = true;
            self.disarmed_at = None;
            return None;
        }
        let first = *self.disarmed_at.get_or_insert(*at);
        if at.saturating_duration_since(first) > MODE_INTERVAL {
            self.disarmed_at = Some(*at);
            return None;
        }
        if at.saturating_duration_since(first) < Duration::from_millis(50) {
            return None;
        }
        if self.armed {
            Some(FC_DISARMED)
        } else if at.saturating_duration_since(since) >= FC_ARM_GRACE {
            Some(FC_NOT_ARMED)
        } else {
            None
        }
    }

    fn ready(&self, telemetry: &TelemetryAge, now: Instant) -> bool {
        self.armed
            && self.disarmed_at.is_none()
            && !telemetry.failsafe(now)
            && telemetry.flight_mode.as_ref().is_some_and(|(at, mode)| {
                now.saturating_duration_since(*at) <= LINK_LOST
                    && crsf::FcMode::parse(mode).can_start(false)
            })
    }
}

/// A local ARM-low request is not proof of disarm. Start the acknowledgement
/// window only on a successful write. Ignore mode reports from before it.
#[derive(Default)]
struct DisarmCheck {
    high: bool,
    sent_low: Option<Instant>,
}

impl DisarmCheck {
    fn written(&mut self, high: bool, at: Instant) {
        if self.high && !high {
            self.sent_low = Some(at);
        }
        self.high = high;
    }

    fn observe(&mut self, telemetry: &TelemetryAge, now: Instant) -> bool {
        if let (Some(since), Some((at, mode))) = (self.sent_low, &telemetry.flight_mode) {
            if *at > since
                && now.saturating_duration_since(*at) <= LINK_LOST
                && crsf::FcMode::parse(mode).armed() == Some(false)
            {
                self.sent_low = None;
                return true;
            }
        }
        false
    }
}

/// Which firmware the module runs and whether every frame reaches it over USB.
/// Only for the log. A module that does not answer changes nothing.
#[derive(Default)]
struct ModuleTalk {
    known: bool,
    asked: Option<Instant>,
    flags: Option<u8>,
}

impl ModuleTalk {
    fn question(&mut self, now: Instant) -> Option<(u8, &'static [u8])> {
        if self
            .asked
            .is_some_and(|at| now.saturating_duration_since(at) < Duration::from_secs(1))
        {
            return None;
        }
        self.asked = Some(now);
        Some(if self.known {
            crsf::ASK_STATUS
        } else {
            crsf::ASK_NAME
        })
    }

    fn hear(&mut self, pkt: &crsf::Packet, log: &LogSink) {
        if pkt.ftype == crsf::TYPE_DEVICE_INFO && !self.known {
            if let Some((name, [major, minor, patch])) = crsf::decode_module_name(&pkt.payload) {
                self.known = true;
                log.info(&format!(
                    "[crsf] module name=\"{name}\" elrs={major}.{minor}.{patch}"
                ));
            }
        } else if pkt.ftype == crsf::TYPE_ELRS_STATUS {
            let Some(st) = crsf::decode_module_status(&pkt.payload) else {
                return;
            };
            // 100 frames a second go out. The rest of the time there is nothing to tell.
            if self.flags != Some(st.flags) || st.bad > 0 || st.good < 90 {
                log.info(&format!(
                    "[crsf] module_usb good={} bad={} flags={:#04x}",
                    st.good, st.bad, st.flags
                ));
            }
            self.flags = Some(st.flags);
        }
    }
}

/// Lazo del enlace sobre cualquier transporte `Read + Write`. En producción es
/// el puerto serie; en las pruebas, un socketpair: así se ejercita el protocolo
/// entero sin hardware y sin depender de PTYs.
#[allow(clippy::too_many_arguments)]
pub fn link_loop<T: std::io::Read + std::io::Write>(
    shared: &Arc<Shared>,
    stop: &Arc<AtomicBool>,
    port: &mut T,
    arm_channel: usize,
    tx_packets: &Arc<AtomicU64>,
    rx_packets: &Arc<AtomicU64>,
    log: &Arc<LogSink>,
) {
    let t0 = Instant::now();
    let mut last_rx: Option<Instant> = None;
    let mut received = 0u64;
    let mut stats = None;
    let mut telemetry = TelemetryAge::default();
    let mut pilot = Pilot::default();
    let arm_channel = arm_channel.clamp(4, 15);
    crate::sync::lock(&shared.controls).dry = true;
    let mut parser = crsf::Parser::new();
    let mut land_hold = false;
    let mut feedback = ArmFeedback::default();
    let mut disarm = DisarmCheck::default();
    let mut next_send = Instant::now();
    let mut next_trace = t0;
    let mut trace = ChannelWindow::default();
    let mut module = ModuleTalk::default();

    // Consecutive write stalls tolerated before the link counts as lost (~0.5 s).

    let mut write_stalls = 0u32;
    'session: while !stop.load(Ordering::SeqCst) {
        let now = Instant::now();

        // --- RX: tramas del módulo (telemetría de vuelta y estado de ELRS).
        let mut buf = [0u8; 256];
        // El ruido continuo tampoco debe impedir el cierre ni monopolizar TX.
        for _ in 0..8 {
            if stop.load(Ordering::Acquire) {
                break;
            }
            match port.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    received += n as u64;
                    for pkt in parser.push(&buf[..n]) {
                        // Un eco RC, ruido, CRC incorrecto o una trama corta no
                        // demuestran que se haya recibido telemetría.
                        if pkt.ftype == crsf::TYPE_LINK_STATS {
                            let Some(st) = crsf::decode_link_stats(&pkt.payload) else {
                                continue;
                            };
                            stats = Some((now, st));
                        } else if pkt.ftype == crsf::TYPE_FLIGHT_MODE {
                            // Betaflight's own arm state: ARM high alone proves nothing.
                            let Some(mode) = crsf::decode_flight_mode(&pkt.payload) else {
                                crate::sync::lock(&shared.snapshot).crsf_power.clear_tilt();
                                telemetry.flight_mode = None;
                                telemetry.level = level::Window::default();
                                telemetry.monitor = monitor::Monitor::default();
                                feedback.disarmed_at = None;
                                continue;
                            };
                            if !telemetry.angle(now) || !matches!(mode.as_str(), "STAB*" | "ANGL*")
                            {
                                telemetry.level = level::Window::default();
                            }
                            if !crsf::FcMode::parse(&mode).can_start(true)
                                || !telemetry.angle_for_load(now)
                            {
                                crate::sync::lock(&shared.snapshot).crsf_power.clear_tilt();
                            }
                            if !crsf::FcMode::parse(&mode).can_start(true)
                                || !telemetry.armed_angle(now)
                            {
                                telemetry.monitor = monitor::Monitor::default();
                            }
                            telemetry.flight_mode = Some((now, mode));
                        } else if !ingest(shared, &pkt, &mut telemetry, now) {
                            // Las tramas propias del módulo prueban que el USB y
                            // el baudio funcionan, no que haya enlace con el dron.
                            if matches!(
                                pkt.ftype,
                                crsf::TYPE_DEVICE_INFO
                                    | crsf::TYPE_ELRS_STATUS
                                    | crsf::TYPE_RADIO_ID
                            ) {
                                telemetry.module = Some(now);
                            }
                            module.hear(&pkt, log);
                            continue;
                        }
                        rx_packets.fetch_add(1, Ordering::Relaxed);
                        last_rx = Some(now);
                    }
                }
                // TimedOut es el caso normal del puerto serie (timeout de 1 ms);
                // WouldBlock el del transporte no bloqueante de las pruebas.
                Err(ref e)
                    if e.kind() == std::io::ErrorKind::TimedOut
                        || e.kind() == std::io::ErrorKind::WouldBlock =>
                {
                    break;
                }
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(e) => {
                    log.warn(&format!("[crsf] port_read_failed kind={:?}", e.kind()));
                    let mut s = crate::sync::lock(&shared.snapshot);
                    s.stage = Stage::Error;
                    s.status_text = "Fallo al leer la radio por USB".into();
                    s.error = s.status_text.clone();
                    break 'session;
                }
            }
        }

        // The read above can block until the port timeout: TX keeps its own clock.
        let now = Instant::now();
        let fresh_stats = stats
            .filter(|(t, _)| now.duration_since(*t) <= LINK_LOST)
            .map(|(_, st)| st);
        let confirmed = telemetry.confirmed(now, fresh_stats);
        if !confirmed || !telemetry.armed_angle(now) {
            telemetry.monitor = monitor::Monitor::default();
        }
        if !confirmed || !telemetry.angle(now) || pilot.slot.is_some() {
            telemetry.level = level::Window::default();
        }

        // --- Comandos pendientes (aterrizar = gas abajo hasta tocar).
        // L/F exigen control armado, Stage::Live, gas mínimo y ejes centrados;
        // CRSF no tiene bit de motor y nunca consulta motors_running().
        let actions: Vec<crate::drivers::neo::Action> = {
            let mut c = crate::sync::lock(&shared.controls);
            std::mem::take(&mut c.pending)
        };
        let (dry, mode, invert) = {
            let c = crate::sync::lock(&shared.controls);
            (c.dry, c.control_mode, c.invert[0])
        };
        let live_stage = crate::sync::lock(&shared.snapshot).stage == Stage::Live;
        for a in actions {
            if let crate::drivers::neo::Action::CrsfEnableThrottle(at, curve, soft) = a {
                if !dry
                    && pilot.slot.is_some()
                    && !pilot.enabled
                    && pilot.ready
                    && live_stage
                    && confirmed
                {
                    pilot.enable_at = Some(at);
                    pilot.angle_curve = curve;
                    pilot.soft_gas = soft && shared.gamepad.full_travel_descent();
                }
                continue;
            }
            if matches!(
                a,
                crate::drivers::neo::Action::Land | crate::drivers::neo::Action::ForceLand
            ) {
                let pad = shared.gamepad.read_full();
                let allowed = !dry
                    && live_stage
                    && confirmed
                    && pad.is_some_and(|p| land_ready(&p, mode == 1, invert));
                if allowed {
                    land_hold = true;
                    log.info("[crsf] land_started throttle=min");
                } else {
                    log.warn("[crsf] land_ignored requires=armed+live+throttle_min+sticks_center");
                }
            }
        }
        // --- TX: canales a 100 Hz, sin deriva (se recupera si va más de un hueco tarde).
        if now >= next_send {
            next_send += Duration::from_millis(SEND_INTERVAL_MS);
            if next_send < now {
                next_send = now + Duration::from_millis(SEND_INTERVAL_MS);
            }
            if stop.load(Ordering::Acquire) {
                break;
            }
            let was_armed = pilot.slot.is_some();
            if disarm.observe(&telemetry, now) {
                log.info("[crsf] fc_disarmed confirmed=true");
            }
            let previously_confirmed = feedback.armed;
            let refusal = feedback.observe(&telemetry, now);
            if let Some(reason) = refusal {
                // Drop AUX and gas in this very packet, before encoding.
                crate::sync::lock(&shared.controls).dry = true;
                crate::sync::lock(&shared.snapshot).takeoff_refusal = reason.into();
                log.warn("[crsf] fc_not_armed arm_low=true throttle=min");
            } else if feedback.armed && !previously_confirmed {
                if let Some((_, mode)) = &telemetry.flight_mode {
                    log.info(&format!("[crsf] fc_armed mode={mode}"));
                }
            }
            pilot.fc_ready = confirmed && live_stage && feedback.ready(&telemetry, now);
            if pilot.enable_at.is_some()
                && pilot.angle_curve
                && !telemetry
                    .flight_mode
                    .as_ref()
                    .is_some_and(|(_, mode)| crsf::FcMode::parse(mode).can_start(true))
            {
                pilot.enable_at = None;
            }
            let requested = !crate::sync::lock(&shared.controls).dry;
            let enabled_before = pilot.enabled;
            let hold_before = pilot.hold.0.map(|(start, _)| start);
            let awaiting_disarm = disarm.high || disarm.sent_low.is_some();
            // Validate again on the TX thread. Never use attitude to cut a live
            // uplink, adjust an axis, or retry a previously rejected request.
            let level_block = telemetry
                .angle_status(shared, now)
                .and_then(AngleLevel::block);
            let ch = build_channels(
                shared,
                arm_channel,
                land_hold,
                confirmed
                    && !awaiting_disarm
                    && telemetry.can_arm(now)
                    && (was_armed || level_block.is_none()),
                &mut pilot,
            );
            // Write the stop packet before logging, rumble, or UI state changes.
            let payload = crsf::encode_channels(&ch);
            let frame = crsf::frame(crsf::TYPE_CHANNELS, &payload);
            let written = port.write_all(&frame);
            let sent_at = Instant::now();
            // Read only what has already gone to the module. Neither a warning
            // nor the loss of this optional observation can affect the uplink.
            if written.is_ok()
                && pilot.slot.is_some()
                && pilot.enabled
                && pilot.fc_ready
                && ch[2] > crsf::CH_CENTER - crsf::CH_SPAN
                && telemetry.armed_angle(sent_at)
            {
                let centered = [ch[0], ch[1], ch[3]].map(|v| v as i16 - crsf::CH_CENTER as i16);
                let sample = pilot.trace_poll.map(|(at, _)| (at, pilot.axes[2]));
                if let Some(trace) = telemetry.monitor.written(sent_at, centered, sample) {
                    log.info(&trace.log_line(sent_at.saturating_duration_since(t0)));
                }
            } else {
                telemetry.monitor = monitor::Monitor::default();
            }
            if written.is_ok() {
                disarm.written(pilot.slot.is_some(), sent_at);
                // Nothing but channels goes to the module with the control on, or
                // until the aircraft confirms the disarm.
                if pilot.slot.is_none() && disarm.sent_low.is_none() {
                    if let Some((kind, ask)) = module.question(sent_at) {
                        // Losing it, or half of it, costs one line of the log.
                        let _ = port.write_all(&crsf::frame(kind, ask));
                    }
                }
            } else if !was_armed && pilot.slot.is_some() {
                // An initial write can fail after a partial transfer. Do not retry
                // ARM high automatically. Wait for a successful low and FC report.
                disarm.high = true;
                pilot = Pilot::default();
                crate::sync::lock(&shared.controls).dry = true;
                let mut snapshot = crate::sync::lock(&shared.snapshot);
                snapshot.dry = true;
                snapshot.crsf_gas.awaiting_disarm = true;
            }
            // Diagnostics follow the write, never change AUX or delay a cut.
            let hold_now = pilot.hold.0.map(|(start, _)| start);
            if hold_before != hold_now && !pilot.cut {
                if hold_before.is_some() {
                    log.info("[crsf] disarm_gesture interrupted=true");
                }
                if hold_now.is_some() {
                    log.info("[crsf] disarm_gesture started=true");
                }
            }
            if enabled_before != pilot.enabled {
                if pilot.enabled {
                    log.info(&format!(
                        "[crsf] response soft_gas={} angle_curve={}",
                        pilot.soft_gas, pilot.angle_curve
                    ));
                }
                log.info(if pilot.enabled {
                    "[crsf] progressive_throttle enabled=true gas=min"
                } else if pilot.slot.is_none() {
                    "[crsf] progressive_throttle enabled=false gas=min reason=disarm"
                } else if land_hold {
                    "[crsf] progressive_throttle enabled=false gas=min reason=minimum_requested"
                } else if !shared.gamepad.full_travel_descent() {
                    "[crsf] progressive_throttle enabled=false gas=min reason=stick_cut"
                } else {
                    "[crsf] progressive_throttle enabled=false gas=min reason=ramp_complete"
                });
            }
            match (was_armed, pilot.slot.is_some()) {
                (false, true) => {
                    log.info("[crsf] arm_requested aux=high gas=min");
                    crate::sync::lock(&shared.snapshot).takeoff_refusal.clear();
                    feedback = ArmFeedback {
                        since: Some(sent_at),
                        ..Default::default()
                    };
                }
                (true, false) => {
                    log.warn(if pilot.cut {
                        "[crsf] disarm_requested reason=shoulders_held"
                    } else if refusal.is_some() {
                        "[crsf] disarm_requested reason=fc_disarmed"
                    } else if requested {
                        "[crsf] disarm_requested reason=pad_lost_or_changed"
                    } else {
                        "[crsf] disarm_requested reason=safe"
                    });
                }
                // Control requested but refused: build_channels turned dry back on.
                (false, false) if requested => {
                    // Report the exact rejected poll, even if the pilot has
                    // already released the controls by the time the write ends.
                    let inspect = crate::sync::lock(&shared.snapshot).crsf_power.inspect;
                    let (reason, fallback) = if inspect {
                        ("inspection", "Revisa los motores antes de volver a armar")
                    } else if !confirmed {
                        ("no_telemetry", ARM_REFUSED)
                    } else if !telemetry.can_arm(now) {
                        ("mode_not_ready", ARM_REFUSED)
                    } else if land_hold {
                        ("land_hold", ARM_REFUSED)
                    } else if awaiting_disarm {
                        (
                            "awaiting_disarm",
                            "No se ha armado · Esperando confirmación de desarmado",
                        )
                    } else if let Some(reason) = level_block {
                        ("angle_level", reason)
                    } else {
                        pilot
                            .refusal
                            .map_or(("unavailable", ARM_REFUSED), PadRefusal::diagnosis)
                    };
                    log.warn(&format!("[crsf] arm_refused reason={reason}"));
                    let text = match (reason, &telemetry.flight_mode) {
                        ("mode_not_ready", Some((at, raw)))
                            if now.saturating_duration_since(*at) <= MODE_INTERVAL =>
                        {
                            mode_refusal(raw)
                        }
                        _ => fallback,
                    };
                    crate::sync::lock(&shared.snapshot).takeoff_refusal = text.into();
                }
                _ => {}
            }
            land_hold = false;
            if pilot.slot.is_none() {
                feedback = ArmFeedback::default();
            }
            if written.is_ok() {
                write_stalls = 0;
                tx_packets.fetch_add(1, Ordering::Relaxed);
                let mut s = crate::sync::lock(&shared.snapshot);
                let a = &ch;
                s.last_sticks = [a[0], a[1], a[2], a[3]];
                if pilot.slot.is_none() {
                    s.crsf_power.break_run();
                } else if a[2] != crsf::axis_to_channel(-1.) {
                    s.crsf_power.leave_floor();
                } else {
                    s.crsf_power.clear_tilt();
                }
                s.dry = pilot.slot.is_none();
                s.crsf_gas = pilot.status();
                s.crsf_gas.awaiting_disarm = disarm.sent_low.is_some();
                let power = s.crsf_power;
                let current_ma = s.batt.map_or(-1, |b| b.current_ma);
                drop(s);
                // A limited sample of successfully written commands, independent of HDMI.
                // No coordinates, raw mode strings or device identifiers.
                if pilot.slot.is_some() {
                    trace.record(&ch, &pilot, t0, sent_at);
                }
                if trace.count > 0 && (now >= next_trace || pilot.slot.is_none()) {
                    let window = std::mem::take(&mut trace);
                    if pilot.slot.is_none() {
                        log.info(&format!("[crsf] tail {window}"));
                        next_trace = now;
                    } else {
                        next_trace = now + Duration::from_millis(250);
                        let age_ms = telemetry.last_aircraft().map_or(-1, |at| {
                            now.saturating_duration_since(at).as_millis() as i64
                        });
                        let attitude_ms = telemetry.attitude.map_or(-1, |at| {
                            now.saturating_duration_since(at).as_millis() as i64
                        });
                        let signal = fresh_stats.map_or("lq=-1".into(), |st| {
                            format!(
                                "lq={} rssi={} snr={} mw={} rf={}",
                                st.uplink_lq,
                                st.rssi_dbm(),
                                st.uplink_snr,
                                st.tx_power_mw(),
                                st.rf_mode
                            )
                        });
                        let [lx, ly, rx, ry] = pilot.axes;
                        log.info(&format!(
                            "[crsf] sample t_ms={} pad={lx:.3},{ly:.3},{rx:.3},{ry:.3} \
                             aetr={},{},{},{} {signal} telemetry_ms={age_ms} ready={} {window} \
                             attitude_seq={} attitude_ms={attitude_ms} \
                             current_ma={current_ma} battery_ms={} steep={} high={}",
                            now.saturating_duration_since(t0).as_millis(),
                            ch[0],
                            ch[1],
                            ch[2],
                            ch[3],
                            pilot.fc_ready,
                            telemetry.attitude_seq,
                            power
                                .at
                                .map_or(-1, |t| now.saturating_duration_since(t).as_millis()
                                    as i64),
                            power.steep(now),
                            power.high(now)
                        ));
                    }
                }
            } else if written.as_ref().is_err_and(|e| {
                matches!(
                    e.kind(),
                    std::io::ErrorKind::TimedOut
                        | std::io::ErrorKind::WouldBlock
                        | std::io::ErrorKind::Interrupted
                )
            }) && write_stalls < MAX_WRITE_STALLS
            {
                // A busy USB-UART can miss one 5 ms slot: skip it instead of disarming.
                write_stalls += 1;
            } else {
                let mut s = crate::sync::lock(&shared.snapshot);
                s.stage = Stage::Error;
                s.status_text = "Fallo al enviar a la radio por USB".into();
                s.error = s.status_text.clone();
                break;
            }
            // Un módulo que no contesta no tiene por qué seguir recibiendo
            // órdenes: si está mudo se para el envío y manda su failsafe.
            let silent = last_rx
                .max(telemetry.module)
                .map(|t| now.duration_since(t) > LINK_GONE)
                .unwrap_or(t0.elapsed() > FIRST_FRAME_GRACE);
            if silent {
                stop.store(true, Ordering::SeqCst);
                let reason =
                    timeout_reason(received, last_rx.is_some() || telemetry.module.is_some());
                log.warn(&format!(
                    "[crsf] timeout elapsed_ms={} bytes_rx={received} module={} telemetry={} tx={}",
                    t0.elapsed().as_millis(),
                    telemetry.module.is_some(),
                    rx_packets.load(Ordering::Relaxed),
                    tx_packets.load(Ordering::Relaxed)
                ));
                let mut s = crate::sync::lock(&shared.snapshot);
                s.stage = Stage::Error;
                s.status_text = reason.into();
                s.error = s.status_text.clone();
            }
        }

        // --- Snapshot.
        publish_crsf(
            shared,
            tx_packets,
            rx_packets,
            now,
            t0,
            last_rx,
            (fresh_stats, &telemetry),
        );
        // Wake for the next send; the port read above already waits for RX.
        let wait = next_send.saturating_duration_since(Instant::now());
        std::thread::sleep(wait.min(Duration::from_millis(2)));
    }

    // Al salir: canales al centro y ARM abajo UNA vez, para no dejar el modelo
    // armado si se cierra la app. Si el puerto ya falló, se ignora.
    let safe = safe_channels(arm_channel);
    let _ = port.write_all(&crsf::frame(
        crsf::TYPE_CHANNELS,
        &crsf::encode_channels(&safe),
    ));
    let _ = port.flush();
    // This is the local state. A failed serial write cannot prove that the FC disarmed.
    {
        let mut controls = crate::sync::lock(&shared.controls);
        controls.dry = true;
        controls.pending.clear();
    }
    {
        let mut s = crate::sync::lock(&shared.snapshot);
        s.dry = true;
        s.land_ready = false;
        s.link_health = None;
        s.fc_mode = None;
        s.batt = None;
        s.battery_age_s = None;
        s.crsf_power.forget_battery();
        s.crsf_power.clear_tilt();
        s.crsf_monitor = LevelReport::default();
        s.crsf_gas = GasStatus {
            awaiting_disarm: disarm.high || disarm.sent_low.is_some(),
            ..Default::default()
        };
        if s.stage != Stage::Error {
            s.stage = Stage::Disconnected;
            s.status_text = "Desconectado".into();
        }
    }
    // A stop or port error can end the loop between samples. Only include
    // successful pilot writes, never the best-effort neutral above.
    if trace.count > 0 {
        log.info(&format!("[crsf] tail {trace}"));
    }
    log.info("[crsf] engine_stopped neutral_requested=true");
}

/// OSD neutro para el primer paquete de telemetría CRSF.
fn neutral_osd() -> crate::flight::Osd {
    let mut o = crate::flight::decode_osd(&[0u8; 39]).unwrap_or_else(|| {
        // decode_osd con todo ceros es válido; el fallback es defensivo.
        unreachable!("decode_osd acepta 39 bytes")
    });
    o.motor_on = false;
    o
}

/// Aplica una trama recibida al snapshot.
fn ingest(
    shared: &Arc<Shared>,
    pkt: &crsf::Packet,
    telemetry: &mut TelemetryAge,
    now: Instant,
) -> bool {
    let mut s = crate::sync::lock(&shared.snapshot);
    match pkt.ftype {
        crsf::TYPE_ATTITUDE => {
            let Some((pitch, roll, yaw)) = crsf::decode_attitude(&pkt.payload) else {
                s.crsf_power.clear_tilt();
                telemetry.level = level::Window::default();
                telemetry.monitor.forget_angles();
                return false;
            };
            if telemetry.monitor_tilt(&s, now) {
                s.crsf_power.attitude(now, roll, pitch);
            } else {
                s.crsf_power.clear_tilt();
            }
            if telemetry.armed_angle(now) {
                telemetry.monitor.attitude(now, [roll, pitch]);
            }
            if telemetry.angle(now) && shared.gamepad.check_angle_level() {
                telemetry.level.sample(now, [roll, pitch]);
            }
            let osd = s.osd.get_or_insert_with(neutral_osd);
            osd.pitch = pitch;
            osd.roll = roll;
            osd.yaw = yaw;
            // A snapshot can be read before publish_crsf. Expose the new
            // angles, sequence and age under the same lock.
            s.osd_age_s = Some(0.);
        }
        crsf::TYPE_BATTERY => {
            let Some((v, amps, mah, pct)) = crsf::decode_battery(&pkt.payload) else {
                s.crsf_power.forget_battery();
                return false;
            };
            let armed = !s.dry
                && s.stage == Stage::Live
                && s.crsf_gas.confirmed
                && telemetry.flight_mode.as_ref().is_some_and(|(at, mode)| {
                    now.saturating_duration_since(*at) <= MODE_INTERVAL
                        && crsf::FcMode::parse(mode).armed() == Some(true)
                });
            let armed_floor = armed && s.last_sticks[2] == crsf::axis_to_channel(-1.);
            if !telemetry.monitor_tilt(&s, now) {
                s.crsf_power.clear_tilt();
            }
            let mv = (v * 1000.).round() as u32;
            let ma = (amps * 1000.).round() as i32;
            s.crsf_power.sample(now, mah, mv, ma, armed_floor);
            s.battery_age_s = Some(0.);
            // BF 4.5.3 with bat_capacity=0 subtracts the cell minimum in
            // unsigned arithmetic. A depleted 1S pack can report 100% below
            // 3.30 V. Correct this impossible pair before HUD, logs or alerts.
            let invalid_full = pct == 100 && v <= 3.3;
            s.percent_seen |= pct > 0;
            s.batt = Some(crate::flight::Battery {
                voltage_mv: mv,
                current_ma: ma,
                full_mah: 0,
                remain_mah: 0,
                temp_raw: 0,
                cells: 0,
                soc: if invalid_full { 0 } else { pct },
            });
        }
        crsf::TYPE_GPS => {
            let Some(fix) = crsf::decode_gps(&pkt.payload) else {
                return false;
            };
            s.speed_ms = Some(fix.speed_ms);
            // The course of something that stands still is noise.
            s.heading_deg = (fix.speed_ms >= 1.).then_some(fix.course_deg);
            let osd = s.osd.get_or_insert_with(neutral_osd);
            let (east, north) = fix.course_deg.to_radians().sin_cos();
            osd.vgx = fix.speed_ms * north;
            osd.vgy = fix.speed_ms * east;
            osd.lat = fix.lat;
            osd.lon = fix.lon;
            osd.sats = fix.sats;
            osd.height_m = fix.alt_m;
            osd.height_ref = crate::flight::AltitudeReference::Unknown;
            osd.amsl_m = None;
        }
        _ => return false,
    }
    telemetry.record(pkt.ftype, now);
    s.crsf_attitude_seq = telemetry.attitude_seq;
    true
}

/// Las estadísticas del módulo siguen llegando aunque deje de emitir el dron.
/// Cada sensor caduca por separado. GPS y batería suelen actualizarse más
/// despacio que la actitud, pero no amplían la ventana para activar control.
#[derive(Default)]
struct TelemetryAge {
    level: level::Window,
    monitor: monitor::Monitor,
    attitude: Option<Instant>,
    /// Valid 0x1E frames in this session, even with identical angles or timestamps.
    attitude_seq: u64,
    gps: Option<Instant>,
    battery: Option<Instant>,
    /// Última trama del propio módulo (0x29, 0x2E, 0x3A). Mantiene viva la
    /// sesión, nunca cuenta como telemetría del dron.
    module: Option<Instant>,
    /// Betaflight flight-mode text (0x21), e.g. "STAB" armed or "ACRO*" disarmed.
    flight_mode: Option<(Instant, String)>,
}

impl TelemetryAge {
    // The mode can arrive at 1 Hz. Actual attitude samples must be much
    // fresher and are timed independently by the passive load monitor.
    fn monitor_tilt(&self, s: &Snapshot, now: Instant) -> bool {
        !s.dry
            && s.stage == Stage::Live
            && s.crsf_gas.enabled
            && s.last_sticks[2] > crsf::axis_to_channel(-1.)
            && self.angle_for_load(now)
    }
    fn angle_for_load(&self, now: Instant) -> bool {
        self.flight_mode.as_ref().is_some_and(|(at, raw)| {
            now.checked_duration_since(*at)
                .is_some_and(|age| age <= MODE_INTERVAL)
                && crsf::FcMode::parse(raw).can_start(true)
        })
    }

    fn armed_angle(&self, now: Instant) -> bool {
        self.flight_mode.as_ref().is_some_and(|(at, raw)| {
            now.saturating_duration_since(*at) <= LINK_LOST
                && crsf::FcMode::parse(raw).can_start(true)
        })
    }

    fn angle(&self, now: Instant) -> bool {
        self.flight_mode.as_ref().is_some_and(|(at, raw)| {
            now.saturating_duration_since(*at) <= MODE_INTERVAL
                && matches!(raw.as_str(), "STAB*" | "ANGL*")
        })
    }

    fn angle_status(&self, shared: &Shared, now: Instant) -> Option<AngleLevel> {
        (shared.gamepad.check_angle_level() && self.angle(now)).then(|| self.level.status(now))
    }

    fn failsafe(&self, now: Instant) -> bool {
        self.flight_mode.as_ref().is_some_and(|(at, mode)| {
            now.duration_since(*at) <= LINK_GONE && mode.starts_with("!FS!")
        })
    }

    // Only gate new control requests. A missing downlink by itself must
    // never cut the pilot's existing uplink.
    fn confirmed(&self, now: Instant, fresh_stats: Option<crsf::LinkStats>) -> bool {
        self.recent(now) && fresh_stats.is_some_and(|s| s.uplink_lq > 0) && !self.failsafe(now)
    }

    fn record(&mut self, kind: u8, now: Instant) {
        match kind {
            crsf::TYPE_ATTITUDE => {
                self.attitude = Some(now);
                self.attitude_seq = self.attitude_seq.saturating_add(1);
            }
            crsf::TYPE_GPS => self.gps = Some(now),
            crsf::TYPE_BATTERY => self.battery = Some(now),
            _ => {}
        }
    }

    fn recent(&self, now: Instant) -> bool {
        self.last_aircraft()
            .is_some_and(|t| now.duration_since(t) <= LINK_LOST)
    }

    fn last_aircraft(&self) -> Option<Instant> {
        let mode = self.flight_mode.as_ref().map(|(t, _)| *t);
        [self.attitude, self.gps, self.battery, mode]
            .into_iter()
            .flatten()
            .max()
    }

    /// Betaflight 4.5 `crsfFrameFlightMode` appends '*' while NOT armed. Only a
    /// frame received after `since` (ARM raised) counts: an older "STAB" from
    /// before a quick SEGURO/re-arm must not read as armed.
    fn fc_armed(&self, since: Instant) -> Option<bool> {
        self.flight_mode
            .as_ref()
            .filter(|(t, _)| *t > since)
            .and_then(|(_, m)| crsf::FcMode::parse(m).armed())
    }

    fn can_arm(&self, now: Instant) -> bool {
        self.flight_mode.as_ref().is_some_and(|(at, raw)| {
            now.saturating_duration_since(*at) <= MODE_INTERVAL
                && crsf::FcMode::parse(raw).can_arm()
        })
    }

    fn expire(&self, s: &mut Snapshot, now: Instant) {
        let age = |when: Option<Instant>| when.map(|t| now.duration_since(t));
        let attitude = age(self.attitude).filter(|dt| *dt <= LINK_LOST);
        let gps = age(self.gps).is_some_and(|dt| dt <= LINK_GONE);
        s.crsf_attitude_seq = self.attitude_seq;
        s.osd_age_s = attitude.map(|dt| dt.as_secs_f64());
        s.gps_age_s = age(self.gps).map(|dt| dt.as_secs_f64());
        s.battery_age_s = age(self.battery).map(|dt| dt.as_secs_f64());
        let mode = self
            .flight_mode
            .as_ref()
            .filter(|(t, _)| now.duration_since(*t) <= MODE_INTERVAL)
            .map(|(_, m)| m.as_str());
        if s.fc_mode.as_deref() != mode {
            s.fc_mode = mode.map(str::to_owned);
        }
        if age(self.battery).is_none_or(|dt| dt > LINK_GONE) {
            s.batt = None;
            s.crsf_power.forget_battery();
        }
        if !gps {
            s.speed_ms = None;
            s.heading_deg = None;
        }
        if !gps && attitude.is_none() {
            s.osd = None;
        } else if let Some(osd) = &mut s.osd {
            if !gps {
                osd.lat = 0.0;
                osd.lon = 0.0;
                osd.height_m = 0.0;
                osd.height_ref = crate::flight::AltitudeReference::Unknown;
                osd.amsl_m = None;
                osd.sats = 0;
                osd.vgx = 0.0;
                osd.vgy = 0.0;
            }
            if attitude.is_none() {
                osd.pitch = 0.0;
                osd.roll = 0.0;
                osd.yaw = 0.0;
            }
        }
    }
}

fn publish_crsf(
    shared: &Arc<Shared>,
    tx: &AtomicU64,
    rx: &AtomicU64,
    now: Instant,
    t0: Instant,
    last_rx: Option<Instant>,
    (stats, telemetry): (Option<crsf::LinkStats>, &TelemetryAge),
) {
    let input_source = crate::sync::lock(&shared.controls).input_source;
    let pad = shared.gamepad.read_full();
    let mut s = crate::sync::lock(&shared.snapshot);
    s.input_source = input_source;
    s.pad_connected = pad.is_some();
    telemetry.expire(&mut s, now);
    s.crsf_level = telemetry.angle_status(shared, now);
    s.crsf_monitor = LevelReport::default();
    s.link_health = None;
    s.land_ready = false;
    if s.stage == Stage::Error {
        return;
    }
    s.tx_packets = tx.load(Ordering::Relaxed);
    s.rx_packets = rx.load(Ordering::Relaxed);
    s.link_age_s = last_rx.map(|t| now.duration_since(t).as_secs_f64());
    s.session_age_s = Some(now.duration_since(t0).as_secs_f64());
    let live = s
        .link_age_s
        .map(|a| a <= LINK_LOST.as_secs_f64())
        .unwrap_or(false);
    if live {
        s.stage = Stage::Connecting;
        if telemetry.failsafe(now) {
            s.status_text = "Betaflight en failsafe".into();
            return;
        }
        if !telemetry.recent(now) {
            // Aircraft frames that still arrive, only more than 0.5 s apart,
            // mean the module's Telem Ratio is too low (1:64 did exactly this).
            let slow = telemetry
                .last_aircraft()
                .is_some_and(|t| now.duration_since(t) <= LINK_GONE);
            s.status_text = match stats {
                Some(st) if st.uplink_lq > 0 => format!(
                    "ELRS {:.0} % · {}",
                    st.uplink_lq,
                    if slow { TELEMETRY_SLOW } else { TELEMETRY_NONE }
                ),
                _ => "La radio no encuentra al dron".into(),
            };
            return;
        }
        let Some(stats) = stats else {
            s.status_text = "La radio no da datos del enlace".into();
            return;
        };
        if !telemetry.confirmed(now, Some(stats)) {
            s.status_text = "La radio no encuentra al dron".into();
            return;
        }
        s.stage = Stage::Live;
        if !s.dry && s.crsf_gas.confirmed && s.crsf_gas.enabled && telemetry.armed_angle(now) {
            s.crsf_monitor = telemetry.monitor.report(now);
        }
        s.status_text = format!("ELRS {:.0} % · {} dBm", stats.uplink_lq, stats.rssi_dbm());
        if let Some(mode) = s.fc_mode.as_deref() {
            s.status_text = format!("{} · {}", s.status_text, fc_mode_text(mode));
        }
        // Salud del enlace con los datos que este transporte sí tiene: edad de
        // la última trama y calidad del módulo (LQ) como si fuera la cadencia.
        // Sin vídeo: los campos de vídeo/cola van a 0 a propósito.
        let mut health = LinkHealth::evaluate(
            s.link_age_s,
            Some(stats.uplink_lq as f32),
            None,
            1, // hay enlace: no es «vídeo a cero»
            0,
            0,
            0,
            0,
            None,
            None,
        );
        // A percentage is not a rate: 12 % passed there for a healthy 12 Hz.
        if stats.uplink_lq < LQ_POOR {
            health.quality = LinkQuality::Poor;
        }
        s.link_health = Some(health);
    } else if telemetry.module.is_some() {
        // ELRS 3.x solo manda estadísticas (0x14) con el receptor enlazado.
        s.stage = Stage::Connecting;
        s.status_text = "La radio responde, el dron todavía no".into();
    } else {
        s.stage = Stage::Connecting;
        s.status_text = WAITING_FOR_MODULE.into();
    }
    let (dry, mode, invert) = {
        let c = crate::sync::lock(&shared.controls);
        (c.dry, c.control_mode, c.invert[0])
    };
    s.land_ready = !dry
        && s.stage == Stage::Live
        && s.fc_armed() != Some(false)
        && pad.is_some_and(|p| land_ready(&p, mode == 1, invert));
}

/// Status piece for Betaflight's flight-mode text (pieces join with " · ").
fn fc_mode_text(raw: &str) -> &'static str {
    use crsf::FcArm::*;
    let mode = crsf::FcMode::parse(raw);
    match mode.arm {
        Failsafe => "Betaflight en failsafe",
        Unknown => "Betaflight · modo sin confirmar",
        Inhibited => "Betaflight desarmado · armado bloqueado",
        RescueUnavailable => "Betaflight desarmado · rescate GPS no disponible",
        Ready if mode.name == "WAIT" => "Betaflight desarmado · esperando GPS",
        Ready if !mode.can_arm() => "Betaflight desarmado · revisa el modo",
        Ready => "Betaflight desarmado",
        Armed => match mode.name {
            "STAB" | "ANGL" => "Betaflight armado · Angle",
            "HOR" => "Betaflight armado · Horizon",
            "RTH" => "Betaflight armado · GPS Rescue",
            "ACRO" | "AIR" => "Betaflight armado · Acro",
            "POSH" => "Betaflight armado · posición seleccionada",
            "PHFL" => "Betaflight armado · fallo de posición",
            "ALTH" => "Betaflight armado · altura seleccionada",
            _ => "Betaflight armado",
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sticks::NullSticks;

    fn session() -> CrsfSession {
        let log = Arc::new(LogSink::new(&std::env::temp_dir()));
        let mut cfg = SessionConfig::new(log, Arc::new(NullSticks));
        cfg.method = "crsf".into();
        CrsfSession::new("COM_TEST".into(), crsf::BAUD_DEFAULT, 4, cfg)
    }

    /// Betaflight sends `attitude.values.pitch` as is: positive = nose DOWN.
    /// The app convention is positive = nose up.
    #[test]
    fn betaflight_nose_down_pitch_frame_becomes_negative_osd_pitch() {
        let sess = session();
        let raw = |rad: f64| ((rad * 10_000.0).round() as i16).to_be_bytes();
        let mut p = Vec::new();
        p.extend_from_slice(&raw(0.3)); // pitch +17.2 deg on the wire: nose down
        p.extend_from_slice(&raw(0.2)); // roll +: right wing down
        p.extend_from_slice(&raw(0.1)); // yaw +: clockwise
        assert!(ingest(
            &sess.shared,
            &crsf::Packet {
                ftype: crsf::TYPE_ATTITUDE,
                payload: p
            },
            &mut TelemetryAge::default(),
            Instant::now(),
        ));
        let osd = sess.shared.snapshot.lock().unwrap().osd.clone().unwrap();
        assert!(
            osd.pitch < -17.0 && osd.pitch > -17.4,
            "pitch {}",
            osd.pitch
        );
        assert!(osd.roll > 11.0, "roll {}", osd.roll);
        assert!(osd.yaw > 5.0, "yaw {}", osd.yaw);
    }

    #[test]
    fn attitude_sequence_counts_identical_frames_but_rejects_bad_crc_and_short_payloads() {
        let sess = session();
        let t = Instant::now();
        let mut ages = TelemetryAge::default();
        let level = crsf::frame(crsf::TYPE_ATTITUDE, &[0; 6]);
        let short = crsf::frame(crsf::TYPE_ATTITUDE, &[0; 5]);
        let mut corrupt = level.clone();
        *corrupt.last_mut().unwrap() ^= 1;
        let packets = crsf::Parser::new().push(&[level.clone(), level, short, corrupt].concat());
        assert_eq!(packets.len(), 3);
        assert_eq!(sess.snapshot().crsf_attitude_seq, 0);
        for (index, packet) in packets[..2].iter().enumerate() {
            assert!(ingest(&sess.shared, packet, &mut ages, t));
            let snap = sess.snapshot();
            assert_eq!(snap.crsf_attitude_seq, index as u64 + 1);
            assert_eq!(snap.osd_age_s, Some(0.));
        }
        let later = t + Duration::from_millis(125);
        assert!(!ingest(&sess.shared, &packets[2], &mut ages, later));
        let mut snap = sess.snapshot();
        ages.expire(&mut snap, later);
        assert_eq!(snap.crsf_attitude_seq, 2);
        assert_eq!(snap.osd_age_s, Some(0.125));
    }

    #[test]
    fn module_frames_never_refresh_the_aircraft_sensors() {
        let sess = session();
        let shared = &sess.shared;
        let mut ages = TelemetryAge::default();
        let t = Instant::now();
        for (kind, payload) in [
            (crsf::TYPE_ATTITUDE, vec![1; 6]),
            (crsf::TYPE_GPS, vec![2; 15]),
            (crsf::TYPE_BATTERY, vec![1; 8]),
        ] {
            assert!(ingest(
                shared,
                &crsf::Packet {
                    ftype: kind,
                    payload
                },
                &mut ages,
                t,
            ));
        }
        let count = AtomicU64::new(1);
        let publish = |now, ages: &TelemetryAge| {
            let stats = crsf::LinkStats {
                uplink_lq: 95,
                ..Default::default()
            };
            publish_crsf(
                shared,
                &count,
                &count,
                now,
                t,
                Some(now),
                (Some(stats), ages),
            );
            shared.snapshot.lock().unwrap().clone()
        };
        let live = publish(t, &ages);
        assert_eq!(live.crsf_attitude_seq, 1);
        assert!(live.link_health.is_some() && live.osd_age_s.is_some());
        let lost = publish(t + Duration::from_secs(1), &ages);
        assert_eq!(lost.stage, Stage::Connecting);
        assert!(lost.link_health.is_none() && lost.osd_age_s.is_none());
        assert_eq!(lost.osd.unwrap().sats, 2);
        let later = t + Duration::from_secs(4);
        let expired = publish(later, &ages);
        assert!(expired.osd.is_none() && expired.batt.is_none());
        assert_eq!(expired.crsf_attitude_seq, 1);
        assert!(ingest(
            shared,
            &crsf::Packet {
                ftype: crsf::TYPE_ATTITUDE,
                payload: vec![1; 6]
            },
            &mut ages,
            later,
        ));
        let back = publish(later, &ages);
        assert_eq!(back.crsf_attitude_seq, 2);
        assert!(back.osd_age_s.is_some() && back.batt.is_none());
        assert_eq!(back.osd.unwrap().sats, 0);
    }

    #[test]
    fn capabilities_are_honest_about_what_crsf_cannot_do() {
        let d = CrsfDriver::new("COM1", 0, 5);
        let c = d.capabilities();
        assert!(c.telemetry && c.sticks);
        assert!(!c.video_stream, "CRSF no lleva vídeo");
        assert!(!c.rth, "el enlace no puede volver a casa");
        assert!(!c.gimbal);
        assert!(!c.commands);
    }

    #[test]
    fn seguro_centers_sticks_and_drops_the_arm_channel() {
        let s = session();
        s.shared.controls.lock().unwrap().dry = true;
        let ch = build_channels(&s.shared, s.arm_channel, false, true, &mut Pilot::default());
        assert_eq!(ch[2], crsf::axis_to_channel(-1.0));
        for v in [&ch[0], &ch[1], &ch[3]] {
            assert_eq!(*v, crsf::CH_CENTER, "con SEGURO los ejes van al centro");
        }
        assert_eq!(
            ch[4],
            crsf::axis_to_channel(-1.0),
            "ARM debe quedar abajo con SEGURO"
        );
        // AUX2 a 1500 µs sería HORIZON en el Meteor75; abajo es ANGLE.
        assert!(ch[5..].iter().all(|&c| c == crsf::axis_to_channel(-1.0)));
    }

    #[test]
    fn stick_mode_waits_for_control_off_and_land_now_holds_throttle() {
        let s = session();
        let mode = |s: &CrsfSession| s.shared.controls.lock().unwrap().control_mode;
        let other = if mode(&s) == 1 { 2 } else { 1 };
        s.shared.controls.lock().unwrap().dry = false;
        s.set_control_profile(0.2, [false; 4], other, 0.1, 0.35);
        assert_ne!(mode(&s), other, "armado no se intercambian gas y cabeceo");
        assert_eq!(s.shared.controls.lock().unwrap().expo, 0.2);
        s.shared.controls.lock().unwrap().dry = true;
        s.set_control_profile(0.2, [false; 4], other, 0.1, 0.35);
        assert_eq!(mode(&s), other);
        // SEGURO/desarmado y sin mando listo: L/F no encolan nada.
        s.request_force_land();
        assert!(s.shared.controls.lock().unwrap().pending.is_empty());
    }

    #[test]
    fn missing_gamepad_blocks_arm() {
        let s = session();
        s.shared.controls.lock().unwrap().dry = false;
        let ch = build_channels(&s.shared, s.arm_channel, false, true, &mut Pilot::default());
        assert_eq!(ch[4], crsf::axis_to_channel(-1.0));
    }

    struct SimPad(std::sync::Mutex<crate::sticks::GamepadReading>);
    #[test]
    fn emergency_hold_needs_two_shoulders_and_continuous_real_samples() {
        use crate::sticks::{XINPUT_LEFT_SHOULDER as L, XINPUT_RIGHT_SHOULDER as R};
        let mut held = CutHold::default();
        let t = Instant::now();
        let at = |ms| t + Duration::from_millis(ms);
        for ms in (0..=500).step_by(10) {
            assert!(!held.update(if ms < 250 { L } else { R }, at(ms)));
        }
        for ms in (510..=800).step_by(10) {
            assert!(!held.update(L | R, at(ms)));
        }
        assert!(!held.update(L, at(805)));
        for _ in 0..500 {
            assert!(!held.update(L | R, at(810)));
        }
        // A stalled poll may not complete a hold on the first frame back.
        for ms in (1200..1500).step_by(10) {
            assert!(!held.update(L | R, at(ms)));
        }
        assert!(held.update(L | R, at(1500)));
    }

    #[test]
    fn cut_neutralizes_the_very_next_packet_even_with_stale_telemetry() {
        for arm in [4, 7, 15] {
            let pad = Arc::new(SimPad(std::sync::Mutex::new(centered_pad())));
            let s = session_with_pad(pad.clone());
            let mut pilot = Pilot::default();
            s.set_dry(false);
            assert!(build_channels(&s.shared, arm, false, true, &mut pilot)[arm] > crsf::CH_CENTER);
            pilot.enabled = true;
            pilot.level = 0.51;
            {
                let mut p = pad.0.lock().unwrap();
                p.ly = 1.;
                p.rx = -1.;
                p.buttons =
                    crate::sticks::XINPUT_LEFT_SHOULDER | crate::sticks::XINPUT_RIGHT_SHOULDER;
            }
            let now = Instant::now();
            pilot.hold.0 = Some((now - CUT_HOLD, now));
            let stopped = build_channels(&s.shared, arm, false, false, &mut pilot);
            assert_eq!(stopped, safe_channels(arm));
            assert!(pilot.cut && pilot.slot.is_none() && !pilot.enabled);
            assert!(s.shared.controls.lock().unwrap().dry);
            *pad.0.lock().unwrap() = centered_pad();
            assert_eq!(
                build_channels(&s.shared, arm, false, true, &mut pilot),
                stopped
            );
        }
    }

    #[test]
    fn disarm_requires_a_new_fc_report_after_the_first_successful_low_write() {
        let mut check = DisarmCheck::default();
        let t = Instant::now();
        check.written(true, t);
        let low = t + Duration::from_millis(100);
        check.written(false, low);
        let ack = low + Duration::from_millis(40);
        let mut telemetry = TelemetryAge::default();
        assert!(!check.observe(&telemetry, ack));
        for (at, mode) in [
            (t, "STAB*"),
            (low, "STAB*"),
            (ack, "STAB"),
            (ack, "!FS!*"),
            (ack, "*"),
        ] {
            telemetry.flight_mode = Some((at, mode.into()));
            assert!(!check.observe(&telemetry, ack));
        }
        check.written(false, ack);
        assert_eq!(check.sent_low, Some(low));
        telemetry.flight_mode = Some((ack, "STAB*".into()));
        assert!(!check.observe(&telemetry, ack + Duration::from_secs(2)));
        telemetry.flight_mode = Some((ack + Duration::from_secs(2), "STAB*".into()));
        assert!(check.observe(&telemetry, ack + Duration::from_secs(2)));
        assert!(check.sent_low.is_none());
    }

    #[test]
    fn angle_unlock_is_refused_outside_confirmed_stab() {
        let s = session();
        s.set_dry(false);
        for mode in [
            "ACRO", "AIR", "HOR", "STAB*", "!FS!", "STAB", "ANGL", "ANGL!", "UNKNOWN",
        ] {
            {
                let mut snap = s.shared.snapshot.lock().unwrap();
                snap.method = "crsf".into();
                snap.dry = false;
                snap.stage = Stage::Live;
                snap.crsf_gas.ready = true;
                snap.fc_mode = Some(mode.into());
            }
            assert_eq!(
                request_throttle_profile(&s.shared, true),
                matches!(mode, "STAB" | "ANGL")
            );
        }
        assert_eq!(s.shared.controls.lock().unwrap().pending.len(), 2);
    }

    #[test]
    fn soft_gas_is_monotone_symmetric_and_holds_on_release() {
        let mut prev = 0.;
        for step in -1000..=1000 {
            let raw = f64::from(step) / 1000.;
            let input = throttle_input(raw, 0.20);
            let soft = progressive_level(0.5, input, 1., true);
            let old = progressive_level(0.5, input, 1., false);
            assert!(soft >= prev && (soft - 0.5).abs() <= (old - 0.5).abs());
            if raw == 1. || raw.abs() <= 0.2 {
                assert_eq!(soft, old);
            }
            assert!((progressive_level(soft, -input, 1., true) - 0.5).abs() < 1e-12);
            prev = soft;
        }
        let mut pilot = Pilot {
            soft_gas: true,
            enabled: true,
            level: 0.4,
            ..Default::default()
        };
        let t = Instant::now();
        pilot.tick(t, 0., 0.2, true);
        pilot.tick(t + Duration::from_millis(10), 0.6, 0.2, false);
        assert!((pilot.level - 0.400625).abs() < 1e-10);
        let held = pilot.level;
        pilot.tick(t + Duration::from_millis(20), 0., 0.2, true);
        assert_eq!(pilot.level, held);
        pilot.level = 0.003;
        // One 10 ms tick removes 0.002. Latch only on reaching zero.
        pilot.tick(t + Duration::from_millis(30), -1., 0.2, false);
        assert!((pilot.level - 0.001).abs() < 1e-10 && pilot.enabled);
        assert_eq!(
            pilot.tick(t + Duration::from_millis(40), -1., 0.2, false),
            -1.
        );
        assert!(!pilot.enabled);
        assert_eq!(
            pilot.tick(t + Duration::from_millis(50), 1., 0.2, false),
            -1.
        );
    }

    #[test]
    fn only_a_bottom_stop_at_the_encoded_floor_requires_a_fresh_request() {
        for soft_gas in [true, false] {
            for up_ms in 10..=21 {
                let mut pilot = Pilot {
                    soft_gas,
                    fc_ready: true,
                    ..Default::default()
                };
                let now = Instant::now();
                pilot.enable_at = Some(now);
                let mut tick =
                    |ms, gas| pilot.tick(now + Duration::from_millis(ms), gas, 0.2, gas == 0.);
                tick(0, 0.);
                tick(up_ms, 1.);
                let out = tick(up_ms + 10, -1.);
                let floor = crsf::axis_to_channel(out) == 172;
                assert_eq!(pilot.status().percent == 0, floor);
                assert_eq!(pilot.enabled, !floor);
                assert_eq!(pilot.level == 0., floor);
                pilot.tick(now + Duration::from_millis(up_ms + 20), 0., 0.2, true);
                let next = pilot.tick(now + Duration::from_millis(up_ms + 30), 1., 0.2, false);
                assert_eq!(crsf::axis_to_channel(next) == 172, floor);
            }
        }
        let mut p = Pilot {
            level: 0.00030,
            enabled: true,
            ..Default::default()
        };
        p.tick(Instant::now(), -0.94, 0.2, false);
        assert!(p.enabled);
    }

    #[test]
    fn exact_soft_return_locks_the_floor_even_with_unequal_ticks() {
        let mut pilot = Pilot {
            enabled: true,
            soft_gas: true,
            fc_ready: true,
            ..Default::default()
        };
        let mut at = Instant::now();
        pilot.tick(at, 0., 0.2, true);
        for gas in [1., -1.] {
            for ms in [10, 11] {
                at += Duration::from_millis(ms);
                pilot.tick(at, gas, 0.2, false);
            }
        }
        assert!(!pilot.enabled);
        assert_eq!(pilot.level, 0.);
        at += Duration::from_millis(10);
        pilot.tick(at, 0., 0.2, true);
        assert_eq!(
            pilot.tick(at + Duration::from_millis(10), 1., 0.2, false),
            -1.
        );
        assert!(!pilot.enabled);
    }

    #[test]
    fn near_zero_is_not_the_floor_when_the_transmitted_channel_has_risen() {
        for (level, expected) in [
            (0., 0),
            (0.00030, 0),
            (0.00031, 1),
            (0.002, 1),
            (0.35, 35),
            (1., 100),
        ] {
            let pilot = Pilot {
                level,
                enabled: true,
                ..Default::default()
            };
            assert_eq!(pilot.status().percent, expected);
        }
        assert_eq!(progressive_level(5e-13, 0., 0.02, true), 5e-13);
        assert_eq!(progressive_level(5e-13, -1., 0., true), 5e-13);
        assert!(progressive_level(0.00201, -1., 0.01, true) > 0.);
    }

    #[test]
    fn opposite_full_pulses_restore_soft_throttle_without_a_rebound() {
        for soft_gas in [true, false] {
            let mut pilot = Pilot {
                soft_gas,
                enabled: true,
                level: 0.34,
                ..Default::default()
            };
            let mut at = Instant::now();
            pilot.tick(at, 0., 0.2, true);
            for (raw, ticks, soft, legacy) in [
                (-1., 30, 0.28, 0.235),
                (0., 50, 0.28, 0.235),
                (1., 30, 0.34, 0.295),
                (0., 100, 0.34, 0.295),
            ] {
                for _ in 0..ticks {
                    at += Duration::from_millis(10);
                    pilot.tick(at, raw, 0.2, raw == 0.);
                }
                let expected = if soft_gas { soft } else { legacy };
                assert!((pilot.level - expected).abs() < 1e-10);
            }
            pilot.lock_gas();
            assert_eq!(
                pilot.tick(at + Duration::from_millis(10), 1., 0.2, false),
                -1.
            );
        }
    }

    #[test]
    fn steep_load_only_warns_during_live_manual_angle_and_never_queues_a_cut() {
        for (mode, dry, age, enabled, expected) in [
            ("STAB", false, 700, true, true),
            ("ANGL", false, 0, true, true),
            ("ACRO", false, 0, true, false),
            ("STAB*", false, 0, true, false),
            ("STAB", true, 0, true, false),
            ("STAB", false, 1600, true, false),
            ("STAB", false, 0, false, false),
        ] {
            let s = session();
            let t = Instant::now();
            let mut ages = TelemetryAge {
                flight_mode: Some((t - Duration::from_millis(age), mode.into())),
                ..Default::default()
            };
            {
                let mut snap = s.shared.snapshot.lock().unwrap();
                snap.dry = dry;
                snap.stage = Stage::Live;
                snap.crsf_gas.enabled = enabled;
                snap.last_sticks[2] = crsf::axis_to_channel(-0.45);
            }
            for ms in [0, 150, 300] {
                let now = t + Duration::from_millis(ms);
                for (ftype, payload) in [
                    (crsf::TYPE_ATTITUDE, vec![0x1f, 0x40, 0, 0, 0, 0]),
                    (crsf::TYPE_BATTERY, vec![0, 35, 0, 138, 0, 1, 7, 17]),
                ] {
                    assert!(ingest(
                        &s.shared,
                        &crsf::Packet { ftype, payload },
                        &mut ages,
                        now
                    ));
                }
                let snap = s.shared.snapshot.lock().unwrap();
                assert_eq!(snap.crsf_power.inspect, expected && ms == 300, "{mode}");
                assert_eq!(snap.dry, dry);
                assert_eq!(snap.last_sticks[2], crsf::axis_to_channel(-0.45));
            }
            assert!(s.shared.controls.lock().unwrap().pending.is_empty());
        }
    }

    #[test]
    fn current_incident_blocks_only_the_next_arm_and_never_queues_a_retry() {
        let s = session_with_pad(Arc::new(SimPad(Mutex::new(centered_pad()))));
        let mut pilot = Pilot::default();
        s.set_dry(false);
        let ch = build_channels(&s.shared, 4, false, true, &mut pilot);
        assert!(ch[4] > crsf::CH_CENTER);
        let t = Instant::now() - Duration::from_millis(400);
        let mut telemetry = TelemetryAge::default();
        {
            let mut snap = s.shared.snapshot.lock().unwrap();
            snap.dry = false;
            snap.stage = Stage::Live;
            snap.crsf_gas.confirmed = true;
            snap.last_sticks = [ch[0], ch[1], ch[2], ch[3]];
        }
        for ms in [0, 150, 300] {
            let now = t + Duration::from_millis(ms);
            telemetry.flight_mode = Some((now, "STAB".into()));
            assert!(ingest(
                &s.shared,
                &crsf::Packet {
                    ftype: crsf::TYPE_BATTERY,
                    payload: vec![0, 35, 0, 151, 0, 1, 7, 17]
                },
                &mut telemetry,
                now
            ));
        }
        assert_eq!(s.snapshot().crsf_power.drawn_mah, Some(263));
        assert!(s.snapshot().crsf_power.inspect);
        assert!(!acknowledge_inspection(&s.shared));
        assert_eq!(build_channels(&s.shared, 4, false, true, &mut pilot), ch);
        s.set_dry(true);
        assert_eq!(
            build_channels(&s.shared, 4, false, true, &mut pilot),
            safe_channels(4)
        );
        s.set_dry(false);
        assert_eq!(
            build_channels(&s.shared, 4, false, true, &mut pilot),
            safe_channels(4)
        );
        assert!(s.shared.controls.lock().unwrap().dry);
        {
            let mut snap = s.shared.snapshot.lock().unwrap();
            snap.dry = true;
            snap.fc_mode = Some("STAB*".into());
            snap.link_health = Some(LinkHealth::evaluate(
                Some(0.),
                Some(100.),
                None,
                1,
                0,
                0,
                0,
                0,
                None,
                None,
            ));
            snap.crsf_power.at = Some(Instant::now());
            assert!(!inspection_ready(&snap, Instant::now()));
            snap.batt.as_mut().unwrap().current_ma = 800;
            snap.crsf_gas.awaiting_disarm = true;
            assert!(!inspection_ready(&snap, Instant::now()));
            snap.crsf_gas.awaiting_disarm = false;
            assert!(!inspection_ready(
                &snap,
                Instant::now() + Duration::from_secs(2)
            ));
        }
        assert!(acknowledge_inspection(&s.shared));
        assert_eq!(
            build_channels(&s.shared, 4, false, true, &mut pilot),
            safe_channels(4)
        );
        s.set_dry(false);
        assert!(build_channels(&s.shared, 4, false, true, &mut pilot)[4] > crsf::CH_CENTER);
    }

    #[test]
    fn meteor_low_voltage_wrap_never_reports_a_full_pack() {
        let s = session();
        for (dv, pct, expected) in [
            (38, 48, 48),
            (34, 6, 6),
            (33, 0, 0),
            (33, 100, 0),
            (32, 100, 0),
            (32, 255, 0),
            (36, 23, 23),
            (44, 100, 100),
            (160, 100, 100),
        ] {
            assert!(ingest(
                &s.shared,
                &crsf::Packet {
                    ftype: crsf::TYPE_BATTERY,
                    payload: vec![0, dv, 0, 127, 0, 0, 0, pct],
                },
                &mut TelemetryAge::default(),
                Instant::now(),
            ));
            let b = s.shared.snapshot.lock().unwrap().batt.unwrap();
            assert_eq!(b.soc, expected);
            assert_eq!(b.voltage_mv, u32::from(dv) * 100);
            assert_eq!(b.current_ma, 12700);
        }
    }

    #[test]
    fn a_percentage_never_sent_is_unknown_and_one_that_runs_out_is_zero() {
        let s = session();
        let hear = |dv, pct| {
            assert!(ingest(
                &s.shared,
                &crsf::Packet {
                    ftype: crsf::TYPE_BATTERY,
                    payload: vec![0, dv, 0, 0, 0, 0, 0, pct],
                },
                &mut TelemetryAge::default(),
                Instant::now(),
            ));
            s.snapshot().battery_percent()
        };
        assert_eq!(hear(40, 0), None);
        assert_eq!(hear(40, 60), Some(60));
        assert_eq!(hear(35, 0), Some(0));
    }

    #[test]
    fn the_pad_that_flies_is_published_as_connected() {
        let pad = Arc::new(SimPad(std::sync::Mutex::new(centered_pad())));
        for (s, connected) in [(session_with_pad(pad), true), (session(), false)] {
            let (count, now) = (AtomicU64::new(0), Instant::now());
            let telemetry = (None, &TelemetryAge::default());
            publish_crsf(&s.shared, &count, &count, now, now, None, telemetry);
            assert_eq!(s.snapshot().pad_connected, connected);
        }
    }

    #[test]
    fn angle_profile_is_opt_in_symmetric_and_preserves_centre_gas_and_yaw() {
        let curve = |v, opt| lateral_response(v, 0.2, 0.5, 0.3, opt);
        assert!((curve(1., false) - 0.3875).abs() < 1e-8);
        assert_eq!(curve(1., true), 0.5);
        for step in 0..=100 {
            let x = f64::from(step) / 100.;
            let y = curve(x, true);
            assert_eq!(y, -curve(-x, true));
            assert!(y >= curve(x, false) && y <= 0.5);
            if step <= 20 {
                assert_eq!(y, 0.);
            }
        }
        for mode in [1, 2] {
            let pad = Arc::new(SimPad(std::sync::Mutex::new(centered_pad())));
            let s = session_with_pad(pad.clone());
            s.set_control_profile(0.3, [false; 4], mode, 0.2, 0.35);
            s.set_gain(0.5);
            s.set_dry(false);
            let mut p = Pilot {
                slot: Some(Some(0)),
                enabled: true,
                level: 0.4,
                ..Default::default()
            };
            {
                let mut r = pad.0.lock().unwrap();
                r.rx = 1.;
                r.lx = -1.;
                r.ly = if mode == 1 { 1. } else { 0. };
                r.ry = if mode == 1 { 0. } else { 1. };
            }
            let old = build_channels(&s.shared, 4, false, true, &mut p);
            p.angle_curve = true;
            let new = build_channels(&s.shared, 4, false, true, &mut p);
            assert_eq!(&old[2..], &new[2..]);
            assert_eq!(new[0], crsf::axis_to_channel(0.5));
            assert_eq!(new[1], new[0]);
            assert!(new[0] > old[0]);
        }
    }
    impl crate::sticks::GamepadProvider for SimPad {
        fn full_travel_descent(&self) -> bool {
            true
        }
        fn read_full(&self) -> Option<crate::sticks::GamepadReading> {
            Some(*self.0.lock().unwrap())
        }
        fn rumble(&self, _: f64, _: u32) {}
    }
    #[test]
    fn control_requires_fresh_data_same_pad_and_low_throttle_in_each_mode() {
        for mode in [1, 2] {
            for inverted in [false, true] {
                let pad = Arc::new(SimPad(std::sync::Mutex::new(
                    crate::sticks::GamepadReading {
                        lx: 0.0,
                        ly: 0.0,
                        rx: 0.0,
                        ry: 0.0,
                        lt: 0.0,
                        rt: 0.0,
                        buttons: 0,
                        packet: 1,
                        slot: Some(0),
                    },
                )));
                let mut cfg =
                    SessionConfig::new(Arc::new(LogSink::new(&std::env::temp_dir())), pad.clone());
                cfg.dry = false;
                cfg.settings.mode = mode;
                cfg.settings.invert_throttle = inverted;
                let s = CrsfSession::for_test(cfg);
                let mut slot = Pilot::default();
                let low = crsf::axis_to_channel(-1.0);
                assert!(s.snapshot().dry);
                s.set_dry(false);
                assert_eq!(build_channels(&s.shared, 4, false, true, &mut slot)[4], low);
                {
                    let mut p = pad.0.lock().unwrap();
                    let gas = if inverted { 1.0 } else { -1.0 };
                    if mode == 1 {
                        p.ry = gas;
                    } else {
                        p.ly = gas;
                    }
                }
                s.set_dry(false);
                assert_eq!(
                    build_channels(&s.shared, 4, false, false, &mut slot)[4],
                    low
                );
                assert_eq!(build_channels(&s.shared, 4, false, true, &mut slot)[4], low);
                s.set_dry(false);
                let channels = build_channels(&s.shared, 4, false, true, &mut slot);
                assert_eq!(channels[2], low);
                assert!(channels[4] > crsf::CH_CENTER);
                assert!(
                    channels[5..].iter().all(|&c| c == low),
                    "armado sigue en ANGLE"
                );
                {
                    let mut p = pad.0.lock().unwrap();
                    p.ly = 1.0;
                    p.ry = 1.0;
                }
                assert_eq!(build_channels(&s.shared, 4, true, true, &mut slot)[2], low);
                pad.0.lock().unwrap().slot = Some(1);
                assert_eq!(build_channels(&s.shared, 4, false, true, &mut slot)[4], low);
                assert!(s.shared.controls.lock().unwrap().dry);
            }
        }
    }

    #[test]
    fn timeout_does_not_infer_a_usb_disconnect() {
        assert_eq!(timeout_reason(0, false), NO_RESPONSE);
        assert_eq!(timeout_reason(12, false), INVALID_DATA);
        assert_eq!(timeout_reason(64, true), LINK_INTERRUPTED);
    }

    #[test]
    fn takeoff_refusal_is_explained_not_silent() {
        let s = session();
        assert!(!s.request_takeoff());
        assert!(s.snapshot().takeoff_refusal.contains("ELRS"));
    }

    #[test]
    fn exocytosis_is_monotonic_and_bounded() {
        for e in [0.0, 0.3, 1.0] {
            assert!((apply_expo(1.0, e) - 1.0).abs() < 1e-9);
            assert!((apply_expo(-1.0, e) + 1.0).abs() < 1e-9);
            let mid = apply_expo(0.5, e);
            assert!(mid > 0.0 && mid < 1.0, "expo {e} → {mid}");
        }
    }

    fn session_with_pad(pad: Arc<SimPad>) -> CrsfSession {
        let log = Arc::new(LogSink::new(&std::env::temp_dir()));
        let mut cfg = SessionConfig::new(log, pad);
        cfg.method = "crsf".into();
        CrsfSession::new("COM_TEST".into(), crsf::BAUD_DEFAULT, 4, cfg)
    }

    fn centered_pad() -> crate::sticks::GamepadReading {
        crate::sticks::GamepadReading {
            lx: 0.0,
            ly: -1.0,
            rx: 0.0,
            ry: 0.0,
            lt: 0.0,
            rt: 0.0,
            buttons: 0,
            packet: 1,
            slot: Some(0),
        }
    }

    #[test]
    fn refused_poll_is_preserved_and_never_arms_on_a_later_reading() {
        use PadRefusal::*;
        let valid = centered_pad();
        let pad = Arc::new(SimPad(Mutex::new(valid)));
        let s = session_with_pad(pad.clone());
        let arm = s.arm_channel;
        let mut pilot = Pilot::default();
        let mut p = valid;
        for expected in [Throttle, Axes, Triggers, Buttons, Shoulders] {
            match expected {
                Throttle => p.ly = -0.949,
                Axes => p.rx = 0.101,
                Triggers => p.lt = 0.101,
                Buttons => p.buttons = crate::sticks::XINPUT_A,
                Shoulders => p.buttons = CUT_BUTTONS,
                Missing => unreachable!(),
            }
            *pad.0.lock().unwrap() = p;
            s.set_dry(false);
            assert_eq!(
                build_channels(&s.shared, arm, false, true, &mut pilot),
                safe_channels(arm)
            );
            *pad.0.lock().unwrap() = valid;
            assert_eq!(pilot.refusal, Some(expected));
            assert!(s.shared.controls.lock().unwrap().dry);
            assert_eq!(
                build_channels(&s.shared, arm, false, true, &mut pilot),
                safe_channels(arm)
            );
            p = valid;
        }
        p.ly = 0.;
        p.ry = 0.95;
        p.lx = -0.1;
        assert_eq!(pad_refusal(&p, true, true), None);
        assert_eq!(pad_refusal(&p, true, false), Some(Throttle));
        p.ry = f64::NAN;
        assert_eq!(pad_refusal(&p, true, true), Some(Throttle));
        p.ry = 1.;
        p.lx = f64::NAN;
        assert_eq!(pad_refusal(&p, true, true), Some(Axes));
        let no_pad = session();
        no_pad.set_dry(false);
        assert_eq!(
            build_channels(&no_pad.shared, arm, false, true, &mut pilot),
            safe_channels(arm)
        );
        assert_eq!(pilot.refusal, Some(Missing));
    }

    #[test]
    fn crsf_landing_requires_armed_live_ready_pad_and_never_motors_running() {
        let pad = Arc::new(SimPad(std::sync::Mutex::new(centered_pad())));
        let s = session_with_pad(pad.clone());
        // Connecting with control armed: L/F must not queue or transmit.
        s.set_dry(false);
        s.request_land();
        s.request_force_land();
        assert!(s.shared.controls.lock().unwrap().pending.is_empty());

        // Live + armed + gas min + centered, without any OSD motor bit: allowed.
        s.shared.snapshot.lock().unwrap().stage = Stage::Live;
        assert!(s.shared.snapshot.lock().unwrap().osd.is_none());
        s.request_land();
        assert!(matches!(
            s.shared.controls.lock().unwrap().pending[..],
            [crate::drivers::neo::Action::Land]
        ));
        s.shared.controls.lock().unwrap().pending.clear();

        // Gas fuera de mínimo o ejes descentrados: blocked.
        pad.0.lock().unwrap().ly = 0.0;
        s.request_land();
        assert!(s.shared.controls.lock().unwrap().pending.is_empty());
        pad.0.lock().unwrap().ly = -1.0;
        pad.0.lock().unwrap().rx = 0.3;
        s.request_force_land();
        assert!(s.shared.controls.lock().unwrap().pending.is_empty());
        pad.0.lock().unwrap().rx = 0.0;

        // SEGURO (desarmado): blocked.
        s.set_dry(true);
        s.request_land();
        assert!(s.shared.controls.lock().unwrap().pending.is_empty());
    }

    #[test]
    fn crsf_gps_brings_the_speed_and_the_course_while_it_is_fresh() {
        let s = session();
        let fly = |speed: u16| {
            let mut payload = vec![0; 15];
            payload[8..10].copy_from_slice(&speed.to_be_bytes());
            payload[10..12].copy_from_slice(&27_000u16.to_be_bytes());
            payload[14] = 12;
            let ftype = crsf::TYPE_GPS;
            assert!(ingest(
                &s.shared,
                &crsf::Packet { ftype, payload },
                &mut TelemetryAge::default(),
                Instant::now(),
            ));
            s.shared.snapshot.lock().unwrap().clone()
        };
        let snap = fly(360);
        assert_eq!((snap.speed_ms, snap.heading_deg), (Some(10.), Some(270.)));
        let osd = snap.osd.unwrap();
        assert!(osd.vgx.abs() < 1e-9 && (osd.vgy + 10.).abs() < 1e-9);
        // Standing still it points nowhere.
        assert_eq!(fly(7).heading_deg, None);

        let now = Instant::now();
        let sensors = |age| TelemetryAge {
            gps: Some(now - age),
            attitude: Some(now),
            ..Default::default()
        };
        let mut snap = fly(360);
        sensors(LINK_GONE).expire(&mut snap, now);
        assert_eq!(snap.speed_ms, Some(10.));
        sensors(LINK_GONE + Duration::from_millis(1)).expire(&mut snap, now);
        assert_eq!((snap.speed_ms, snap.heading_deg), (None, None));
        assert_eq!(snap.osd.unwrap().vgy, 0.);
    }

    #[test]
    fn crsf_gps_altitude_is_never_assumed_to_be_amsl_or_relative() {
        let s = session();
        assert!(ingest(
            &s.shared,
            &crsf::Packet {
                ftype: crsf::TYPE_GPS,
                payload: vec![2; 15],
            },
            &mut TelemetryAge::default(),
            Instant::now(),
        ));
        let snap = s.shared.snapshot.lock().unwrap().clone();
        assert_eq!(
            snap.osd.unwrap().height_ref,
            crate::flight::AltitudeReference::Unknown
        );
    }

    #[test]
    fn fc_arm_feedback_rejects_replayed_stale_and_transient_disarm() {
        let start = Instant::now();
        let mut feedback = ArmFeedback {
            since: Some(start),
            ..Default::default()
        };
        let update = |feedback: &mut ArmFeedback, ms, seen, mode: &str| {
            let telemetry = TelemetryAge {
                flight_mode: Some((start + Duration::from_millis(seen), mode.to_owned())),
                ..Default::default()
            };
            feedback.observe(&telemetry, start + Duration::from_millis(ms))
        };
        assert_eq!(update(&mut feedback, 10, 10, "STAB"), None);
        assert!(feedback.armed);
        assert_eq!(update(&mut feedback, 40, 40, "STAB*"), None);
        assert_eq!(update(&mut feedback, 100, 40, "STAB*"), None);
        assert_eq!(update(&mut feedback, 200, 200, "STAB"), None);
        assert_eq!(update(&mut feedback, 300, 300, "STAB*"), None);
        assert_eq!(update(&mut feedback, 1920, 300, "STAB*"), None);
        assert_eq!(update(&mut feedback, 1930, 1930, "STAB*"), None);
        assert_eq!(
            update(&mut feedback, 2930, 2930, "STAB*"),
            Some(FC_DISARMED)
        );
    }

    #[test]
    fn transmitted_gas_is_locked_until_a_separate_input_and_resets_on_pad_loss() {
        let pad = Arc::new(SimPad(std::sync::Mutex::new(centered_pad())));
        let s = session_with_pad(pad.clone());
        let mut pilot = Pilot::default();
        let low = crsf::axis_to_channel(-1.);
        s.set_dry(false);
        let channels = |p: &mut Pilot| build_channels(&s.shared, 4, false, true, p);
        assert!(channels(&mut pilot)[4] > crsf::CH_CENTER);
        for stick in [0., 1., 0.] {
            pad.0.lock().unwrap().ly = stick;
            assert_eq!(channels(&mut pilot)[2], low);
        }
        pilot.fc_ready = true;
        pilot.enable_at = Some(Instant::now());
        assert_eq!(channels(&mut pilot)[2], low);
        assert!(pilot.enabled);
        pad.0.lock().unwrap().ly = 1.;
        for _ in 0..15 {
            pilot.last_tick = Some(Instant::now() - Duration::from_millis(10));
            channels(&mut pilot);
        }
        pad.0.lock().unwrap().ly = 0.;
        let held = channels(&mut pilot)[2];
        assert!(held > low && held < crsf::axis_to_channel(-0.9));
        assert_eq!(channels(&mut pilot)[2], held);
        pad.0.lock().unwrap().slot = Some(2);
        assert_eq!(channels(&mut pilot), safe_channels(4));
        assert_eq!(pilot.status(), GasStatus::default());
        assert!(s.shared.controls.lock().unwrap().dry);
    }

    #[test]
    fn trace_includes_deflections_between_two_neutral_samples() {
        let t0 = Instant::now();
        let at = |ms| t0 + Duration::from_millis(ms);
        let mut pilot = Pilot::default();
        let mut trace = ChannelWindow::default();
        let mut ch = safe_channels(4);
        trace.record(&ch, &pilot, t0, t0);
        pilot.axes = [0.01, -0.02, 0.6, -0.6];
        pilot.trace_poll = Some((at(7), 42));
        ch[..3].copy_from_slice(&[1310, 674, 746]);
        trace.record(&ch, &pilot, t0, at(10));
        pilot.axes = [0.; 4];
        pilot.trace_poll = Some((at(19), 43));
        trace.record(&safe_channels(4), &pilot, t0, at(20));
        assert_eq!(trace.count, 3);
        assert_eq!(trace.min, [992, 674, 172]);
        assert_eq!(trace.max, [1310, 992, 746]);
        let line = std::mem::take(&mut trace).to_string();
        assert!(line.starts_with("writes=3 roll=992..1310 pitch=674..992 gas=172..746 "));
        for label in ["roll_pos", "pitch_neg"] {
            assert!(line.contains(&format!(
                "{label}_t_ms=10 {label}_pad=0.01000,-0.02000,0.60000,-0.60000 \
                 {label}_aetr=1310,674,746,992 {label}_age_ms=3 {label}_packet=42 \
                 {label}_writes=1 {label}_polls=1 {label}_states=1"
            )));
        }
        trace.record(&safe_channels(4), &pilot, t0, at(30));
        assert_eq!(trace.min, trace.max);
        assert_eq!(trace.count, 1);
        assert_eq!(
            trace.to_string(),
            "writes=1 roll=992..992 pitch=992..992 gas=172..172"
        );
    }

    #[test]
    fn trace_separates_reused_polls_held_packets_and_opposite_peaks() {
        let t0 = Instant::now();
        let at = |ms| t0 + Duration::from_millis(ms);
        let mut pilot = Pilot::default();
        let mut trace = ChannelWindow::default();
        let mut ch = safe_channels(4);
        // A raw twitch that stays inside the deadzone is not a transmitted pulse.
        pilot.axes[2] = 0.01;
        pilot.trace_poll = Some((at(1), 8));
        trace.record(&ch, &pilot, t0, at(2));
        assert!(!trace.to_string().contains("_pad="));
        for (sent, poll, packet, raw, roll) in [
            (10, 7, 9, 0.3, 1100),
            (20, 7, 9, 0.3, 1100),
            (30, 29, 9, 0.3, 1100),
            (40, 35, 10, 0.9, 1400),
            (50, 35, 10, 0.9, 1400),
            (60, 59, 11, -0.8, 620),
        ] {
            pilot.axes[2] = raw;
            pilot.trace_poll = Some((at(poll), packet));
            ch[0] = roll;
            trace.record(&ch, &pilot, t0, at(sent));
        }
        let line = trace.to_string();
        assert!(line.contains("roll_pos_writes=5 roll_pos_polls=3 roll_pos_states=2"));
        assert!(line.contains("roll_pos_max_age_ms=15"));
        assert!(line.contains("roll_pos_t_ms=40"));
        assert!(
            line.contains("roll_pos_aetr=1400,992,172,992 roll_pos_age_ms=5 roll_pos_packet=10")
        );
        assert!(line.contains("roll_neg_t_ms=60"));
        assert!(line.contains("roll_neg_aetr=620,992,172,992 roll_neg_age_ms=1 roll_neg_packet=11"));
        assert!(!line.contains("pitch_neg"));
        assert!(!line.contains("pitch_pos"));
    }

    #[test]
    fn trace_keeps_the_oldest_write_age_when_the_first_peak_is_reused() {
        let t0 = Instant::now();
        let mut ch = safe_channels(4);
        ch[0] = 672;
        let pilot = Pilot {
            trace_poll: Some((t0, 18)),
            ..Default::default()
        };
        let mut trace = ChannelWindow::default();
        for i in 0..14 {
            trace.record(&ch, &pilot, t0, t0 + Duration::from_millis(1 + 10 * i));
        }
        let line = trace.to_string();
        assert!(line.contains("roll_neg_age_ms=1 "));
        assert!(line.contains(
            "roll_neg_writes=14 roll_neg_polls=1 roll_neg_states=1 roll_neg_max_age_ms=131"
        ));
    }

    #[test]
    fn trace_keeps_the_accepted_poll_even_if_the_pad_changes_before_write_completion() {
        let pad = Arc::new(SimPad(std::sync::Mutex::new(centered_pad())));
        let session = session_with_pad(pad.clone());
        session.set_dry(false);
        let mut pilot = Pilot::default();
        let channels = |p: &mut Pilot| build_channels(&session.shared, 4, false, true, p);
        channels(&mut pilot);
        pad.0.lock().unwrap().ly = 0.;
        pilot.fc_ready = true;
        pilot.enable_at = Some(Instant::now());
        channels(&mut pilot);
        {
            let mut p = pad.0.lock().unwrap();
            p.rx = 1.;
            p.packet = 131;
        }
        let ch = channels(&mut pilot);
        assert_ne!(ch[0], crsf::CH_CENTER);
        *pad.0.lock().unwrap() = centered_pad();
        let mut trace = ChannelWindow::default();
        let t0 = pilot.trace_poll.unwrap().0;
        trace.record(&ch, &pilot, t0, t0 + Duration::from_millis(6));
        let line = trace.to_string();
        assert!(line.contains("_pad=0.00000,0.00000,1.00000,0.00000"));
        assert!(line.contains(&format!("_aetr={},{}", ch[0], ch[1])));
        assert!(line.contains("_age_ms=6"));
        assert!(line.contains("_packet=131"));
    }

    #[test]
    fn progressive_gas_follows_real_time_up_to_a_cap() {
        let t = Instant::now();
        let mut p = Pilot {
            enabled: true,
            fc_ready: true,
            ..Default::default()
        };
        p.tick(t, 1., 0.05, true);
        // A tick 60 ms late integrates 60 ms: +20 %/s -> 1.2 %.
        p.tick(t + Duration::from_millis(60), 1., 0.05, true);
        assert!((p.level - 0.012).abs() < 1e-9, "{}", p.level);
        // A 5 s stall is capped at 100 ms: +2 %, not +100 %.
        p.tick(t + Duration::from_millis(5060), 1., 0.05, true);
        assert!((p.level - 0.032).abs() < 1e-9, "{}", p.level);
        // Down: -35 %/s over 60 ms with the stick at -0.5 (deadzone-scaled).
        p.level = 0.5;
        let before = p.level;
        p.tick(t + Duration::from_millis(5120), -0.5, 0.05, true);
        let input = throttle_input(-0.5, 0.05);
        assert!((before - p.level - (-input) * 0.35 * 0.06).abs() < 1e-9);
    }

    #[test]
    fn gas_latch_requires_deliberate_recent_request_and_neutral() {
        let t = Instant::now();
        let mut p = Pilot::default();
        for (fresh, centred, ms) in [(false, true, 0), (true, false, 1), (true, true, 210)] {
            p.fc_ready = fresh;
            p.enable_at = Some(t);
            assert_eq!(
                p.tick(t + Duration::from_millis(ms), 0., 0.05, centred),
                -1.
            );
            assert!(!p.enabled);
        }
        assert_eq!(p.tick(t + Duration::from_millis(220), 0., 0.05, true), -1.);
        assert!(!p.enabled);
    }

    #[test]
    fn gas_stick_follows_stick_mode_and_inversion() {
        let p = crate::sticks::GamepadReading {
            ly: 0.6,
            ry: -0.6,
            ..centered_pad()
        };
        assert_eq!(gas_stick(&p, false, false), 0.6);
        assert_eq!(gas_stick(&p, true, false), -0.6);
        assert_eq!(gas_stick(&p, false, true), -0.6);
    }

    #[test]
    fn spring_return_is_zero_before_unlock_and_preserves_manual_throttle_afterwards() {
        let t = Instant::now();
        let mut p = Pilot {
            fc_ready: true,
            ..Default::default()
        };
        let step = |p: &mut Pilot, ms, stick: f64| {
            p.tick(
                t + Duration::from_millis(ms),
                stick,
                0.06,
                stick.abs() < 0.1,
            )
        };
        assert_eq!(step(&mut p, 0, -1.), -1.);
        assert_eq!(step(&mut p, 1, 0.), -1.);
        assert_eq!(step(&mut p, 2, 1.), -1.);
        p.enable_at = Some(t);
        assert_eq!(step(&mut p, 3, 0.), -1.);
        assert!(p.enabled);
        for i in 1..=100 {
            step(&mut p, 3 + i * 10, 1.);
        }
        assert_eq!(p.status().percent, 20);
        let held = p.level;
        step(&mut p, 2000, 0.08);
        assert_eq!(p.level, held);
        step(&mut p, 5000, 1.);
        // A 3 s stall integrates only the 100 ms cap: +20 %/s -> 2 %.
        assert!((p.level - held - 0.02).abs() < 0.0001);
        let raised = p.level;
        step(&mut p, 5010, -0.8);
        assert!(p.level < raised);
        let before = p.level;
        assert!(step(&mut p, 5020, -1.) > -1.);
        assert!((before - p.level - 0.0035).abs() < 1e-9);
        let held = step(&mut p, 5030, 0.);
        assert!(p.enabled);
        assert_eq!(step(&mut p, 5040, 0.), held);
        for i in 1..=100 {
            step(&mut p, 5040 + i * 10, -1.);
        }
        assert_eq!(step(&mut p, 6050, 1.), -1.);
        assert!(!p.enabled);
    }

    #[test]
    fn unlocking_never_sends_a_residual_lateral_or_yaw_command() {
        for mode in [1, 2] {
            for deadzone in [0.03_f64, 0.08, 0.10, 0.20, 0.25] {
                let pad = Arc::new(SimPad(std::sync::Mutex::new(centered_pad())));
                let s = session_with_pad(pad.clone());
                s.set_control_profile(0.3, [false; 4], mode, deadzone, 0.);
                s.set_dry(false);
                for value in [-0.10, -0.08, 0., 0.03, 0.10, 0.11] {
                    {
                        let mut p = pad.0.lock().unwrap();
                        p.lx = value;
                        p.rx = -value;
                        (p.ly, p.ry) = if mode == 1 { (value, 0.) } else { (0., value) };
                    }
                    let mut pilot = Pilot {
                        fc_ready: true,
                        slot: Some(Some(0)),
                        enable_at: Some(Instant::now()),
                        ..Default::default()
                    };
                    let ch = build_channels(&s.shared, 4, false, true, &mut pilot);
                    assert_eq!(pilot.enabled, value.abs() <= deadzone.min(0.10));
                    assert_eq!([ch[0], ch[1], ch[3]], [crsf::CH_CENTER; 3]);
                }
            }
        }
    }

    #[test]
    fn other_transmitters_keep_the_manual_bottom_cut() {
        struct Radio;
        impl crate::sticks::GamepadProvider for Radio {
            fn read_full(&self) -> Option<crate::sticks::GamepadReading> {
                Some(centered_pad())
            }
            fn rumble(&self, _: f64, _: u32) {}
        }
        let mut cfg = SessionConfig::new(
            Arc::new(LogSink::new(&std::env::temp_dir())),
            Arc::new(Radio),
        );
        cfg.settings.mode = 2;
        let s = CrsfSession::for_test(cfg);
        s.set_dry(false);
        let mut pilot = Pilot {
            enabled: true,
            slot: Some(Some(0)),
            level: 0.4,
            ..Default::default()
        };
        let ch = build_channels(&s.shared, 4, false, true, &mut pilot);
        assert_eq!(ch[2], crsf::axis_to_channel(-1.));
        assert!(ch[4] > crsf::CH_CENTER && !pilot.enabled);
    }

    #[test]
    fn full_descent_has_no_cliff_across_the_end_stop_threshold() {
        let now = Instant::now();
        for level in [0.31, 0.35, 1.0] {
            for stick in [-0.949, -0.95, -0.951, -1.] {
                let mut p = Pilot {
                    enabled: true,
                    level,
                    last_tick: Some(now),
                    ..Default::default()
                };
                p.tick(now + Duration::from_millis(10), stick, 0.2, false);
                let expected = level + throttle_input(stick, 0.2) * 0.35 * 0.01;
                assert!(p.enabled && (p.level - expected).abs() < 1e-9);
                p.tick(now + Duration::from_secs(2), -1., 0.2, false);
                assert!((p.level - (expected - 0.035)).abs() < 1e-9);
                let held = p.level;
                p.tick(now + Duration::from_secs(3), 0., 0.2, true);
                assert_eq!(p.level, held);
            }
        }
    }

    #[test]
    fn descent_preserves_steering_but_explicit_minimum_and_bad_samples_stop_immediately() {
        for mode in [1, 2] {
            for inverted in [false, true] {
                let pad = Arc::new(SimPad(std::sync::Mutex::new(centered_pad())));
                let s = session_with_pad(pad.clone());
                s.set_control_profile(0.3, [inverted, false, false, false], mode, 0.2, 0.);
                s.set_dry(false);
                let low = crsf::axis_to_channel(-1.);
                let mut pilot = Pilot {
                    enabled: true,
                    slot: Some(pad.0.lock().unwrap().slot),
                    level: 0.35,
                    last_tick: Some(Instant::now() - Duration::from_millis(10)),
                    ..Default::default()
                };
                {
                    let mut reading = pad.0.lock().unwrap();
                    let down = if inverted { 1. } else { -1. };
                    (reading.ly, reading.ry) = if mode == 1 { (0., down) } else { (down, 0.) };
                    reading.rx = 0.75;
                }
                let ch = build_channels(&s.shared, 4, false, true, &mut pilot);
                assert!(ch[0] > crsf::CH_CENTER && ch[2] > low && ch[4] > crsf::CH_CENTER);
                assert!(pilot.level < 0.35 && pilot.level >= 0.31);
                pad.0.lock().unwrap().rx = 0.;
                let ch = build_channels(&s.shared, 4, true, true, &mut pilot);
                assert_eq!(ch[2], low);
                assert!(ch[4] > crsf::CH_CENTER && !pilot.enabled);
                for bad in [f64::NAN, f64::INFINITY, -1.001, 1.001] {
                    pilot.level = 0.4;
                    pilot.enabled = true;
                    pilot.slot = Some(pad.0.lock().unwrap().slot);
                    s.set_dry(false);
                    pad.0.lock().unwrap().ly = bad;
                    assert_eq!(
                        build_channels(&s.shared, 4, false, true, &mut pilot),
                        safe_channels(4)
                    );
                    assert!(!pilot.enabled && s.shared.controls.lock().unwrap().dry);
                }
            }
        }
    }

    #[test]
    fn a_module_is_asked_who_it_is_before_how_it_is_doing() {
        let log = LogSink::new(&std::env::temp_dir());
        let t = Instant::now();
        let s = Duration::from_secs(1);
        let mut talk = ModuleTalk::default();
        assert_eq!(talk.question(t), Some(crsf::ASK_NAME));
        assert_eq!(talk.question(t + s / 2), None, "once a second");
        let status = crsf::Packet {
            ftype: crsf::TYPE_ELRS_STATUS,
            payload: vec![0xEA, 0xEE, 0, 0, 101, 1, 0],
        };
        talk.hear(&status, &log);
        assert_eq!((talk.known, talk.flags), (false, Some(1)));
        assert_eq!(talk.question(t + s), Some(crsf::ASK_NAME));
        let name = crsf::Packet {
            ftype: crsf::TYPE_DEVICE_INFO,
            payload: b"\xEA\xEETX\0ELRS\0\0\0\0\0\x04\x01\0\x28\0".to_vec(),
        };
        talk.hear(&name, &log);
        assert!(talk.known);
        assert_eq!(talk.question(t + 2 * s), Some(crsf::ASK_STATUS));
    }

    #[test]
    fn half_of_the_packets_lost_is_a_poor_link_however_recent_the_last_one() {
        let sess = session();
        let t = Instant::now();
        let count = AtomicU64::new(1);
        let ages = TelemetryAge {
            flight_mode: Some((t, "ANGL".into())),
            ..Default::default()
        };
        for (lq, quality) in [
            (100, LinkQuality::Good),
            (50, LinkQuality::Good),
            (49, LinkQuality::Poor),
            (12, LinkQuality::Poor),
        ] {
            let stats = crsf::LinkStats {
                uplink_lq: lq,
                ..Default::default()
            };
            publish_crsf(
                &sess.shared,
                &count,
                &count,
                t,
                t,
                Some(t),
                (Some(stats), &ages),
            );
            let health = sess.shared.snapshot.lock().unwrap().link_health.unwrap();
            assert_eq!(health.quality, quality, "{lq} %");
        }
    }

    #[test]
    fn slow_aircraft_telemetry_points_at_the_telem_ratio() {
        let sess = session();
        let t = Instant::now();
        let count = AtomicU64::new(1);
        let status = |ages: &TelemetryAge, now: Instant| {
            let stats = crsf::LinkStats {
                uplink_lq: 100,
                ..Default::default()
            };
            publish_crsf(
                &sess.shared,
                &count,
                &count,
                now,
                t,
                Some(now),
                (Some(stats), ages),
            );
            sess.shared.snapshot.lock().unwrap().status_text.clone()
        };
        let mut ages = TelemetryAge::default();
        assert!(status(&ages, t).ends_with(TELEMETRY_NONE));
        ages.record(crsf::TYPE_BATTERY, t);
        assert!(status(&ages, t).starts_with("ELRS 100 % · "));
        // 1 s sin tramas del dron con el receptor enlazado: ratio demasiado bajo.
        let slow = status(&ages, t + Duration::from_secs(1));
        assert!(slow.ends_with(TELEMETRY_SLOW), "{slow}");
        let gone = status(&ages, t + Duration::from_secs(5));
        assert!(gone.ends_with(TELEMETRY_NONE), "{gone}");
    }

    #[test]
    fn betaflight_mode_matrix_does_not_infer_state_from_unknown_text() {
        let start = Instant::now();
        let now = start + Duration::from_secs(1);
        for (raw, armed, arm_allowed, start_allowed) in [
            ("STAB", Some(true), false, true),
            ("STAB*", Some(false), true, false),
            ("ANGL", Some(true), false, true),
            ("ANGL*", Some(false), true, false),
            ("ANGL!", Some(false), false, false),
            ("ANGL?", Some(false), false, false),
            ("PHFL", Some(true), false, false),
            ("POSH", Some(true), false, false),
            ("ALTH", Some(true), false, false),
            ("ACRO", Some(true), false, true),
            ("HOR", Some(true), false, true),
            ("AIR", Some(true), false, true),
            ("!FS!", None, false, false),
            ("!FS!*", None, false, false),
            ("UNKNOWN", None, false, false),
            ("UNKNOWN*", None, false, false),
            ("STAB**", None, false, false),
            ("WAIT", None, false, false),
            ("ANGL!*", None, false, false),
            ("", None, false, false),
        ] {
            let telemetry = TelemetryAge {
                flight_mode: Some((now, raw.into())),
                ..Default::default()
            };
            let mut feedback = ArmFeedback {
                since: Some(start),
                ..Default::default()
            };
            let mut check = DisarmCheck {
                sent_low: Some(start),
                high: false,
            };
            assert_eq!(telemetry.fc_armed(start), armed, "{raw}");
            assert_eq!(telemetry.fc_armed(now), None, "{raw}");
            assert_eq!(telemetry.can_arm(now), arm_allowed, "{raw}");
            assert!(!telemetry.can_arm(now + Duration::from_secs(2)));
            assert_eq!(feedback.observe(&telemetry, now), None);
            assert_eq!(feedback.ready(&telemetry, now), start_allowed, "{raw}");
            assert_eq!(
                check.observe(&telemetry, now),
                armed == Some(false),
                "{raw}"
            );
            let mut snap = Snapshot::default();
            telemetry.expire(&mut snap, now);
            assert_eq!(snap.fc_armed(), armed, "{raw}");
            telemetry.expire(&mut snap, now + Duration::from_secs(2));
            assert_eq!(snap.fc_armed(), None);
            assert!(!snap.fc_ready_to_arm());
        }
    }

    #[test]
    fn refusal_text_names_the_betaflight_state_not_the_sticks() {
        for (raw, needle) in [
            ("ANGL!", "no deja armar"),
            ("WAIT*", "GPS"),
            ("ANGL?", "rescate por GPS"),
            ("!FS!", "failsafe"),
            ("RTH*", "no arma"),
        ] {
            let text = mode_refusal(raw);
            assert!(text.contains(needle), "{raw}: {text}");
            assert_ne!(text, ARM_REFUSED, "{raw}");
        }
    }

    #[test]
    fn betaflight_flight_mode_text_follows_its_disarmed_star() {
        for (mode, text) in [
            ("ACRO*", "Betaflight desarmado"),
            ("STAB*", "Betaflight desarmado"),
            ("WAIT*", "Betaflight desarmado · esperando GPS"),
            ("!FS!", "Betaflight en failsafe"),
            ("!FS!*", "Betaflight en failsafe"),
            ("STAB", "Betaflight armado · Angle"),
            ("HOR", "Betaflight armado · Horizon"),
            ("AIR", "Betaflight armado · Acro"),
            ("RTH", "Betaflight armado · GPS Rescue"),
            ("MANU", "Betaflight armado"),
        ] {
            assert_eq!(fc_mode_text(mode), text, "{mode}");
        }
        // The mode expires with the rest of the aircraft telemetry.
        let sess = session();
        let t = Instant::now();
        let count = AtomicU64::new(1);
        let ages = TelemetryAge {
            flight_mode: Some((t, "STAB".into())),
            ..Default::default()
        };
        let stats = crsf::LinkStats {
            uplink_lq: 100,
            ..Default::default()
        };
        for (dt, armed) in [(0, Some(true)), (5, None)] {
            let now = t + Duration::from_secs(dt);
            publish_crsf(
                &sess.shared,
                &count,
                &count,
                now,
                t,
                Some(now),
                (Some(stats), &ages),
            );
            assert_eq!(
                sess.shared.snapshot.lock().unwrap().fc_armed(),
                armed,
                "{dt} s"
            );
        }
    }
}
