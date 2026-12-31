//! Lightweight Meteor model for the game, independent of flight drivers.
//!
//! The motor curve, rise/fall times and approximate moment gains come from
//! fitting short samples of the P1's own telemetry. The controller, the pack
//! discharge curve and the effects outside that envelope are approximations.
//! Coordinates in body space are right, forward, up. Speeds are in 10,000 RPM.

use super::{dot, smoothstep, Note};

pub(super) const CAPACITY_MAH: u32 = 680;
const G_PER_RPM_SQ: f64 = 0.0621;
const MOMENT_GAIN: [f64; 3] = [1590., 2690., 260.];

pub(super) fn moment_per_g(axis: usize) -> f64 {
    MOMENT_GAIN[axis] / G_PER_RPM_SQ
}

const NOMINAL_V: f64 = 3.80;
const FULL_V: f64 = 4.35;
const SERIES_OHM: f64 = 0.034;
const POLARISATION_OHM: f64 = 0.008;
const WARNING_V: f64 = 3.45;
const CRITICAL_V: f64 = 3.30;
/// A punch sags the pack for half a second; the warnings look through it.
const WARNING_TAU: f64 = 3.0;

// Rows: rear right, front right, rear left, front left.
// Columns: nose up, right bank, counterclockwise yaw.
const MIX: [[f64; 3]; 4] = [[-1., -1., 1.], [1., -1., -1.], [-1., 1., -1.], [1., 1., 1.]];

fn hover_rpm() -> f64 {
    (1.0 / (4.0 * G_PER_RPM_SQ)).sqrt()
}

fn open_circuit_voltage(soc: f64) -> f64 {
    // Piecewise estimate for a 1S LiHV pack. Spend most of the flight
    // around nominal voltage, with steeper slopes at the two ends.
    let s = (soc / 100.).clamp(0., 1.);
    if s > 0.85 {
        4.02 + (FULL_V - 4.02) * (s - 0.85) / 0.15
    } else if s > 0.5 {
        NOMINAL_V + (4.02 - NOMINAL_V) * (s - 0.5) / 0.35
    } else if s > 0.12 {
        3.65 + (NOMINAL_V - 3.65) * (s - 0.12) / 0.38
    } else {
        3.42 + (3.65 - 3.42) * s / 0.12
    }
}

fn current(rpm: [f64; 4]) -> f64 {
    (1.36 + 0.106 * rpm.iter().map(|r| r.powi(3)).sum::<f64>()).min(32.)
}

#[derive(Clone, Copy, Default)]
struct RateLoop {
    integral: f64,
    filtered: f64,
}

impl RateLoop {
    /// Integrate only near the requested rate and take the derivative on
    /// the measured rate, so a sudden step on a key does not kick D.
    fn update(&mut self, h: f64, axis: usize, target: f64, rate: f64) -> f64 {
        let error = target - rate;
        if target.abs() < 200. && error.abs() < 200. {
            let ki = if axis == 2 { 0.0623 } else { 0.0249 };
            self.integral = (self.integral + ki * error * h).clamp(-0.15, 0.15);
        }
        let delta = (rate - self.filtered) * (1.0 - (-h * 690.0).exp());
        self.filtered += delta;
        let kd = [0.0000285, 0.0000230, 0.0][axis];
        let limit = if axis == 2 { 0.4 } else { 0.5 };
        (0.001922 * error + self.integral - kd * delta / h).clamp(-limit, limit)
    }
}

// Only manual receiver practice uses the Betaflight 4.5 thrust curve.
// The workshop and spring-centred trainers keep their original response.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Drive {
    Trainer,
    Receiver,
}

impl Drive {
    // Betaflight 4.5.3 pid.c: compensate collective before allocating
    // moments, then apply the thrust curve to each individual output.
    const LINEAR: f64 = 0.30;

    fn collective(self, gas: f64) -> f64 {
        match self {
            Self::Trainer => 0.03 + 0.94 * gas,
            Self::Receiver => {
                let gas = gas.max(0.01);
                let compensation = Self::LINEAR * (1. - 0.5 * Self::LINEAR);
                gas / (1. + compensation * (1. - gas).powi(2))
            }
        }
    }

    fn output(self, command: f64) -> f64 {
        match self {
            Self::Trainer => command,
            Self::Receiver => {
                let c = command;
                c * (1. + Self::LINEAR * (1. - c).powi(2))
            }
        }
    }

    fn balanced(self, gas: f64) -> f64 {
        self.output(self.collective(gas))
    }

    fn speed(self, c: f64, volts: f64) -> f64 {
        // At low drive the flight-speed polynomial overestimates RPM. Taper
        // the idle correction out before the range used for hovering.
        let rpm = 0.128 + 5.964 * c - 1.724 * c * c;
        match self {
            Self::Trainer => rpm * volts / 3.7,
            Self::Receiver => {
                let loss = 0.075 * (1. - smoothstep(0.035, 0.12, c));
                (rpm - loss) * (c / 0.035).min(1.) * volts / 3.7
            }
        }
    }

    fn gas_for(self, rpm: f64, volts: f64) -> f64 {
        if self == Self::Trainer {
            let delta = 5.964_f64.powi(2) - 4.0 * 1.724 * (rpm * 3.7 / volts - 0.128);
            let motor = (5.964 - delta.max(0.).sqrt()) / (2.0 * 1.724);
            return ((motor - 0.03) / 0.94).clamp(0., 1.);
        }
        let speed = |gas| self.speed(self.balanced(gas), volts);
        if rpm <= speed(0.) {
            return 0.;
        }
        if rpm >= speed(1.) {
            return 1.;
        }
        // Only used when initialising or previewing a hover, never to hold altitude.
        let (mut lo, mut hi) = (0., 1.);
        for _ in 0..36 {
            let mid = 0.5 * (lo + hi);
            if speed(mid) < rpm {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        0.5 * (lo + hi)
    }
}

/// Betaflight 4.5.3 mixer.c / mixer_init.c, dynamic idle. The slowest
/// simulated shaft moves the *output range* of all four ESCs together.
/// This is separate from the rate PID and is bypassed entirely on cut.
#[derive(Clone, Copy, Default)]
struct DynamicIdle {
    filtered_hz: f64,
    integral: f64,
    active: bool,
}

impl DynamicIdle {
    fn update(&mut self, h: f64, gas: f64, hz: [f64; 4]) -> f64 {
        // Approximate the Air Mode activation point from processed gas.
        self.active |= gas >= 0.25;
        let ceiling = if self.active { 0.15 } else { 0.05 };
        let slowest = hz.into_iter().fold(f64::INFINITY, f64::min);
        let error = 50. - slowest; // 3,000 mechanical RPM
        let slope = 40. * (slowest - self.filtered_hz);
        self.filtered_hz += h * slope;
        // The integral tracks a stall quickly, but bleeds off slowly.
        self.integral = (self.integral + 0.5 * h * error.max(-0.1)).clamp(0., ceiling);
        (0.0075 * error + self.integral - 0.000015 * slope).clamp(0., ceiling)
    }
}

/// Redistribute collective throttle before clipping any one motor. With a
/// very large command, scale all moments equally to retain the intended axis.
fn mix(drive: Drive, throttle: f64, control: [f64; 3]) -> [f64; 4] {
    let offsets = MIX.map(|arm| dot(arm, control));
    let min = offsets.into_iter().fold(0., f64::min);
    let max = offsets.into_iter().fold(0., f64::max);
    // Normalise moments before applying any dynamic idle range.
    let floor = if drive == Drive::Receiver { 0. } else { 0.01 };
    let span = 1. - floor;
    let scale = span / (max - min).max(span);
    let collective = drive
        .collective(throttle)
        .max(floor - scale * min)
        .min(1.0 - scale * max);
    offsets.map(|offset| drive.output((collective + scale * offset).clamp(floor, 1.0)))
}

#[derive(Clone)]
pub(super) struct Motors {
    drive: Drive,
    idle: DynamicIdle,
    rpm: [f64; 4],
    rates: [RateLoop; 3],
    flow: Inflow,
    pub(super) amps: f64,
    pub(super) volts: f64,
    /// Low-passed `volts`, only for the warnings.
    pub(super) steady_volts: f64,
    polarisation: f64,
    warning: u8,
}

/// Local approximation for 45 mm rotors. Pressure at each disk follows
/// clearance; recirculation follows descent through the loaded rotor wake.
/// These effects are not identified by the motor telemetry.
#[derive(Clone, Default)]
struct Inflow {
    pressure: [f64; 4],
    wake: f64,
    /// Radians of the 1 Hz beat of the prop wash. It only runs inside the wake.
    phase: f64,
}

/// Uneven pull of the wash about (pitch, roll), in rotor speed squared per unit of wake.
const WASH_KICK: [f64; 2] = [6.2, 4.8];

impl Inflow {
    fn update(&mut self, h: f64, gaps: [[f64; 2]; 4], air: [f64; 3], axis: [f64; 3], lift: f64) {
        let descent = -dot(air, axis);
        let cross = (dot(air, air) - descent * descent).max(0.).sqrt();
        let induced = 5.7 * lift.max(0.10).sqrt();
        let ratio = descent / induced;
        // Recirculation builds as the craft descends along the rotor axis.
        // A sideways escape, a dive through the wake or a throttle cut
        // clears it. The same manoeuvre at a different clock time is identical.
        let target = smoothstep(0.23, 0.72, ratio)
            * (1. - smoothstep(1.15, 1.8, ratio))
            * (1. - smoothstep(0.10, 0.67, cross / induced))
            * smoothstep(0.08, 0.58, lift);
        let tau = if target > self.wake { 0.11 } else { 0.065 };
        self.wake += (target - self.wake) * (1. - (-h / tau).exp());
        if target == 0. && self.wake < 1e-3 {
            self.wake = 0.;
        }
        if self.wake > 0. {
            self.phase += std::f64::consts::TAU * h;
        }

        let alignment = axis[2] * axis[2];
        let flow = smoothstep(0.02, 0.55, lift) * alignment;
        let damping = 1. + (descent * 0.20).clamp(-0.4, 0.5);
        let response = 1. - (-h / 0.025).exp();
        for (pressure, limits) in self.pressure.iter_mut().zip(gaps) {
            let [floor, ceiling] = if axis[2] >= 0. {
                limits
            } else {
                [limits[1], limits[0]]
            };
            // Bounded Cheeseman–Bennett correction. The rotor plane sits
            // about 20 mm above the resting point of a guard. A pressure
            // lag smooths both touchdown and crossing the edge of a shelf.
            let q = (0.0225 / (4. * (floor + 0.020))).powi(2);
            let ground = (1.5 * q / (1. - q)).min(0.12) * (1. - smoothstep(0.12, 0.25, floor));
            let suction = 0.055 * (1. - smoothstep(0., 0.11, ceiling));
            let requested = flow * (ground * damping + suction);
            *pressure += (requested - *pressure) * response;
        }
    }

    fn factor(&self, motor: usize) -> f64 {
        1. + self.pressure[motor] - 0.16 * self.wake
    }

    /// Alternating (pitch, roll) moment of descending into its own wash.
    fn buffet(&self) -> [f64; 2] {
        [
            WASH_KICK[0] * self.wake * (8.2 * self.phase).sin(),
            WASH_KICK[1] * self.wake * (10.9 * self.phase + 1.9).sin(),
        ]
    }
}

impl Motors {
    pub(super) fn new(soc: f64, airborne: bool, drive: Drive) -> Self {
        let rpm = if airborne { [hover_rpm(); 4] } else { [0.; 4] };
        let amps = if airborne { current(rpm) } else { 0. };
        // An airborne checkpoint already has the steady hover load.
        let polarisation = amps * POLARISATION_OHM;
        let volts = open_circuit_voltage(soc) - amps * SERIES_OHM - polarisation;
        Self {
            drive,
            idle: DynamicIdle {
                active: airborne,
                filtered_hz: rpm[0] * (10_000. / 60.),
                integral: 0.,
            },
            rpm,
            rates: [RateLoop::default(); 3],
            flow: Inflow::default(),
            amps,
            volts,
            steady_volts: volts,
            polarisation,
            warning: 0,
        }
    }

    pub(super) fn load(&self) -> f64 {
        self.rpm.iter().sum::<f64>() / (4.0 * 4.4)
    }

    /// Thrust of the four rotors in g, without the ground and wake effects.
    pub(super) fn lift(&self) -> f64 {
        G_PER_RPM_SQ * self.rpm.iter().map(|r| r * r).sum::<f64>()
    }

    pub(super) fn shaft_hz(&self) -> [f64; 4] {
        self.rpm.map(|speed| speed * (10_000.0 / 60.0))
    }

    pub(super) fn update_inflow(
        &mut self,
        h: f64,
        gaps: [[f64; 2]; 4],
        air: [f64; 3],
        axis: [f64; 3],
    ) {
        let lift = self.lift();
        self.flow.update(h, gaps, air, axis, lift);
    }

    /// Inverse of the motor curve at the current terminal voltage.
    pub(super) fn throttle_for_lift(&self, g: f64) -> f64 {
        let rpm = hover_rpm() * g.max(0.0).sqrt();
        self.drive.gas_for(rpm, self.volts)
    }

    /// Ohmic voltage drop is immediate. The slower component also recovers
    /// after a punch-out. Only the integrated current consumes capacity.
    fn power(&mut self, h: f64, soc: &mut f64, notes: &mut Vec<Note>) {
        self.amps = current(self.rpm);
        *soc = (*soc - 100. * self.amps * h / (f64::from(CAPACITY_MAH) * 3.6)).max(0.);
        self.polarisation +=
            (self.amps * POLARISATION_OHM - self.polarisation) * (1. - (-h / 3.).exp());
        self.volts =
            (open_circuit_voltage(*soc) - self.amps * SERIES_OHM - self.polarisation).max(2.85);
        self.steady_volts += (self.volts - self.steady_volts) * (1. - (-h / WARNING_TAU).exp());
        let level = if self.steady_volts <= CRITICAL_V {
            2
        } else if self.steady_volts <= WARNING_V {
            1
        } else {
            0
        };
        if level > self.warning {
            notes.push(Note::warn(if level == 2 {
                "Batería crítica · 3,30 V"
            } else {
                "Batería baja · 3,45 V"
            }));
        }
        // Each warning once per flight: the voltage recovering does not rearm it.
        self.warning = self.warning.max(level);
    }

    /// Assisted takeoff, RTH and landing supply a requested total lift.
    pub(super) fn assist(&mut self, h: f64, g: f64, soc: &mut f64, notes: &mut Vec<Note>) {
        self.rates = [RateLoop::default(); 3];
        self.flow = Inflow::default();
        let target = hover_rpm() * g.max(0.).sqrt();
        for rpm in &mut self.rpm {
            *rpm += (target - *rpm) * (1. - (-h / 0.045).exp());
        }
        self.power(h, soc, notes);
    }

    /// A latched manual cut disconnects the mixer. The props spin down
    /// under their own inertia even if the pilot moves the other stick.
    pub(super) fn coast(&mut self, h: f64, soc: &mut f64, notes: &mut Vec<Note>) -> f64 {
        self.idle = DynamicIdle::default();
        let decay = (-h / 0.054).exp();
        let mut lift = 0.;
        for (i, rpm) in self.rpm.iter_mut().enumerate() {
            *rpm *= decay;
            lift += G_PER_RPM_SQ * *rpm * *rpm * self.flow.factor(i);
        }
        self.power(h, soc, notes);
        lift
    }

    /// Integrate body rates in rad/s from the four rotors. Return lift in g.
    pub(super) fn step(
        &mut self,
        h: f64,
        throttle: f64,
        target: [f64; 3],
        omega: &mut [f64; 3],
        soc: &mut f64,
        notes: &mut Vec<Note>,
    ) -> f64 {
        let control = std::array::from_fn(|i| {
            self.rates[i].update(h, i, target[i].to_degrees(), omega[i].to_degrees())
        });
        let floor = if self.drive == Drive::Receiver {
            self.idle.update(h, throttle, self.shaft_hz())
        } else {
            0.
        };
        let ranged = |command: f64| floor + (1. - floor) * command;
        let commands = mix(self.drive, throttle, control).map(ranged);
        let volts = self.volts;
        let speed = |c| self.drive.speed(c, volts);
        let mut moments = [0.; 3];
        let mut reaction = 0.;
        let mut lift = 0.;
        for (i, ((rpm, command), arm)) in self.rpm.iter_mut().zip(commands).zip(MIX).enumerate() {
            let target = speed(command);
            let tau = if target > *rpm { 0.042 } else { 0.054 };
            let delta = (target - *rpm) * (1. - (-h / tau).exp());
            *rpm += delta;
            reaction += arm[2] * delta;
            let square = *rpm * *rpm;
            let thrust = square * self.flow.factor(i);
            lift += G_PER_RPM_SQ * thrust;
            moments[0] += thrust * arm[0];
            moments[1] += thrust * arm[1];
            moments[2] += square * arm[2];
        }
        for (moment, wash) in moments.iter_mut().zip(self.flow.buffet()) {
            *moment += wash;
        }
        // Thrust the mixer adds to fight the wash is lost in the churned air.
        let wake = self.flow.wake;
        let asked = 4. * G_PER_RPM_SQ * speed(ranged(self.drive.balanced(throttle))).powi(2);
        lift -= wake * (lift - asked * (1. - 0.16 * wake)).max(0.);
        for (i, rate) in omega.iter_mut().enumerate() {
            let torque = MOMENT_GAIN[i] * moments[i];
            let damping = [1.3, 1.3, 0.42][i] * rate.to_degrees();
            *rate += ((torque - damping) * h).to_radians();
        }
        // Counter-rotating propellers also transfer angular momentum as
        // their RPM changes. This term is a change in rate, not a torque.
        omega[2] += (144.0 * reaction).to_radians();
        self.power(h, soc, notes);
        lift
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn steady(gap: f64, air: [f64; 3], lift: f64) -> f64 {
        let mut flow = Inflow::default();
        for _ in 0..700 {
            flow.update(0.001, [[gap, f64::INFINITY]; 4], air, [0., 0., 1.], lift);
        }
        flow.factor(0)
    }

    #[test]
    fn receiver_mix_preserves_moments_at_idle_and_inverts_level_flight() {
        let drive = Drive::Receiver;
        let idle = drive.balanced(0.);
        assert!((0.010..0.011).contains(&idle));
        assert_eq!(mix(drive, 0., [0.; 3]), [idle; 4]);
        assert_eq!(mix(drive, 1., [0.; 3]), [1.; 4]);
        let mut previous = 0.;
        for n in 0..=1000 {
            let gas = f64::from(n) / 1000.;
            let motor = drive.balanced(gas);
            assert!(motor >= previous && motor <= 1.);
            assert_eq!(mix(drive, gas, [0.; 3]), [motor; 4]);
            for volts in [2.85, 3.7, 4.35] {
                let rpm = drive.speed(motor, volts);
                let recovered = drive.gas_for(rpm, volts);
                assert!((drive.speed(drive.balanced(recovered), volts) - rpm).abs() < 1e-10);
                assert!(rpm > 0. && rpm >= drive.speed(previous, volts));
            }
            previous = motor;
        }
        assert_eq!(drive.speed(0., 4.1), 0.);
        assert_eq!(drive.speed(0.2, 3.9), Drive::Trainer.speed(0.2, 3.9));
        for gas in [0., 0.3, 1.] {
            let roll = mix(drive, gas, [0., 0.04, 0.]);
            assert!(roll[2] > roll[0] && roll[3] > roll[1]);
            assert_eq!(roll[0], roll[1]);
            assert_eq!(roll[2], roll[3]);
            let motors = mix(drive, gas, [0.5, 0.5, -0.4]);
            assert!(motors.iter().all(|m| (0.0..=1.).contains(m)));
        }
        // Opposite corrections go through the motor curve independently.
        let u = 0.3 / (1. + 0.255 * 0.7_f64.powi(2));
        let out = mix(drive, 0.3, [0., 0.08, 0.]);
        for (c, command) in [(u - 0.08, out[0]), (u + 0.08, out[2])] {
            assert!((command - c * (1. + 0.30 * (1. - c).powi(2))).abs() < 1e-10);
        }
    }

    #[test]
    fn slowest_shaft_sets_the_floor_until_cut() {
        let mut idle = DynamicIdle::default();
        assert_eq!(idle.update(0.001, 0., [100., 100., 0., 100.]), 0.05);
        assert_eq!(idle.update(0.001, 0.3, [0., 100., 100., 100.]), 0.15);
        assert_eq!(idle.update(0.001, 0., [100.; 4]), 0.);
        for level in [50., 75., 100.] {
            let mut soc = level;
            let mut motors = Motors::new(soc, false, Drive::Receiver);
            let mut notes = Vec::new();
            for _ in 0..1200 {
                motors.step(0.001, 0., [0.; 3], &mut [0.; 3], &mut soc, &mut notes);
            }
            let hz = motors.shaft_hz();
            assert!(hz.iter().all(|v| (v - 50.).abs() < 1.), "{level}: {hz:?}");
            assert!(motors.idle.integral > 0.);
            for _ in 0..450 {
                motors.coast(0.001, &mut soc, &mut notes);
            }
            assert!(motors.shaft_hz().iter().all(|v| *v < 0.02));
            assert_eq!(motors.idle.integral, 0.);
            assert!(!motors.idle.active);
        }
    }

    #[test]
    fn ground_pressure_fades_with_clearance_and_requires_power() {
        let gap = |z| steady(z, [0.; 3], 1.) - 1.;
        let (contact, two_cm, ten_cm) = (gap(0.), gap(0.02), gap(0.10));
        assert!((0.115..=0.121).contains(&contact));
        assert!((0.025..0.035).contains(&two_cm));
        assert!((0.002..0.005).contains(&ten_cm));
        assert_eq!(gap(0.3), 0.);
        assert_eq!(steady(0., [0.; 3], 0.), 1.);
        assert!(steady(0.02, [0., 0., -0.8], 1.) > steady(0.02, [0., 0., 0.8], 1.));
        let mut flow = Inflow::default();
        flow.update(0.001, [[0., 1.]; 4], [0.; 3], [0., 0., 1.], 1.);
        assert!(
            flow.factor(0) > 1. && flow.factor(0) < 1.01,
            "no instant lift jump"
        );
        println!(
            "lift gain at contact, 2 and 10 cm: {:.2}% {:.2}% {:.2}%",
            contact * 100.,
            two_cm * 100.,
            ten_cm * 100.
        );
    }

    #[test]
    fn wash_builds_in_axial_descent_and_clears_outside_the_wake() {
        let sink = [0., 0., -4.];
        let side = [4., 0., -4.];
        let vertical = steady(3., sink, 1.);
        assert!((0.83..0.87).contains(&vertical));
        assert_eq!(steady(3., side, 1.), 1.);
        assert_eq!(steady(3., [0., 0., 4.], 1.), 1.);
        assert_eq!(steady(3., [0., 0., -12.], 1.), 1.);
        assert_eq!(steady(3., sink, 0.01), 1.);
        let mut flow = Inflow::default();
        let mut advance = |air, ms| {
            for _ in 0..ms {
                flow.update(0.001, [[3., 1.]; 4], air, [0., 0., 1.], 1.);
            }
            flow.factor(0)
        };
        let entry = advance(sink, 100);
        assert!(entry > vertical && entry < 0.93);
        let full = advance(sink, 600);
        let exit = advance(side, 250);
        assert!(exit > 0.995 && full < entry);
        println!(
            "relative lift in axial 4 m/s descent at 100/700 ms: {:.2}% / {:.2}%, \
            after 250 ms crossflow {:.2}%",
            entry * 100.,
            full * 100.,
            exit * 100.
        );
    }

    #[test]
    fn four_rotors_balance_and_mix_about_the_requested_axis() {
        for axis in 0..3 {
            let mut motors = Motors::new(100., true, Drive::Trainer);
            let mut omega = [0.; 3];
            let mut target = [0.; 3];
            target[axis] = 100_f64.to_radians();
            let mut soc = 100.;
            for _ in 0..200 {
                let throttle = motors.throttle_for_lift(1.);
                motors.step(0.001, throttle, target, &mut omega, &mut soc, &mut vec![]);
            }
            for (i, measured) in omega.iter().enumerate() {
                let error = (measured - target[i]).to_degrees().abs();
                assert!(error < 8., "requested axis {axis}, rates {omega:?}");
            }
            let positive = MIX.iter().position(|arm| arm[axis] > 0.).unwrap();
            let negative = MIX.iter().position(|arm| arm[axis] < 0.).unwrap();
            assert!(
                motors.rpm[positive] > motors.rpm[negative],
                "{axis}: {:?}",
                motors.rpm
            );
        }
        let mixed = mix(Drive::Trainer, 1., [0.5, 0.5, 0.4]);
        assert!(mixed.iter().all(|v| (0.01..=1.).contains(v)));
        assert!(mixed.contains(&1.));
    }

    #[test]
    fn pack_sags_with_rpm_then_recovers_without_gaining_charge() {
        let mut motors = Motors::new(100., true, Drive::Trainer);
        let mut soc = 100.;
        let mut notes = Vec::new();
        let hover = motors.volts;
        let mut omega = [0.; 3];
        let mut step = |m: &mut Motors, throttle, soc: &mut f64| {
            m.step(0.001, throttle, [0.; 3], &mut omega, soc, &mut notes)
        };
        let hover_current = motors.amps;
        assert!((4.5..5.0).contains(&hover_current));
        let initial_lift = step(&mut motors, 1., &mut soc);
        assert!(
            initial_lift < 1.10,
            "no instantaneous thrust jump: {initial_lift}"
        );
        for _ in 1..450 {
            step(&mut motors, 1., &mut soc);
        }
        let loaded = motors.volts;
        let loaded_current = motors.amps;
        let spent = soc;
        assert!(motors.amps > 4.0 * hover_current);
        assert!(loaded < hover - 0.5, "under load: {loaded} V");
        for _ in 0..420 {
            let throttle = motors.throttle_for_lift(1.);
            step(&mut motors, throttle, &mut soc);
        }
        assert!(motors.volts > loaded + 0.5 && motors.volts < hover);
        assert!(soc < spent && spent < 100.);
        assert!((motors.amps - hover_current).abs() < 0.02);
        let recovered = motors.volts;
        for _ in 0..1500 {
            let throttle = motors.throttle_for_lift(1.);
            step(&mut motors, throttle, &mut soc);
        }
        assert!(
            motors.volts > recovered,
            "slow recovery after reducing power"
        );
        println!(
            "Meteor 1S hover {hover:.3} V {hover_current:.2} A, full power for 450 ms \
             {loaded:.3} V {loaded_current:.2} A, back at hover after 420 ms {recovered:.3} V, \
             after another 1.5 s {:.3} V",
            motors.volts
        );
    }

    #[test]
    fn warnings_look_through_punches_and_sound_once() {
        for start in [100., 70., 40.] {
            let mut motors = Motors::new(start, true, Drive::Trainer);
            let (mut soc, mut omega, mut notes) = (start, [0.; 3], Vec::new());
            for k in 0..12_000 {
                // 0.6 s of full throttle every 4 s.
                let throttle = if k % 4000 < 600 {
                    1.
                } else {
                    motors.throttle_for_lift(1.)
                };
                motors.step(0.001, throttle, [0.; 3], &mut omega, &mut soc, &mut notes);
            }
            // Near 40 % the sag is deep enough to earn one "low", never "critical".
            let most = usize::from(start < 50.);
            assert!(notes.len() <= most, "punches at {start} %: {notes:?}");
            assert!(!notes.iter().any(|n| n.text.starts_with("Batería crítica")));
        }
        let mut motors = Motors::new(50., false, Drive::Trainer);
        let mut notes = Vec::new();
        let mut soc = 50.;
        let mut hold = |volts: f64| {
            for _ in 0..30 {
                let amps = (open_circuit_voltage(soc) - volts - motors.polarisation) / SERIES_OHM;
                motors.rpm = [((amps - 1.36) / (4.0 * 0.106)).cbrt(); 4];
                motors.power(1., &mut soc, &mut notes);
                // Only the voltage is under test.
                soc = 50.;
            }
            std::mem::take(&mut notes)
        };
        assert_eq!(hold(3.47), vec![]);
        assert_eq!(hold(3.44), vec![Note::warn("Batería baja · 3,45 V")]);
        assert_eq!(hold(3.48), vec![]);
        assert_eq!(hold(3.44), vec![], "not again in the same flight");
        assert_eq!(hold(3.29), vec![Note::warn("Batería crítica · 3,30 V")]);
        assert_eq!(hold(3.48), vec![]);
        assert_eq!(hold(3.29), vec![]);
    }
}
