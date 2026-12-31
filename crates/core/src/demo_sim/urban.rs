//! Local Meteor75 practice and offline stick playback. F9 integrates the
//! aircraft in free air. The caller supplies the terrain, buildings and
//! boundaries. No session, clock or map is required.

use super::{
    meteor_axis, processed_gas, recorded_gas, throttle_stick_for, Sim, SimConfig, SimInput,
    SimProfile, Snapshot, World,
};

// The whoop uses its own pack model and has no GPS or geofence.
const CONFIG: SimConfig = SimConfig {
    gain: 1.,
    batt_land_soc: 15,
    geofence_alt_m: 120.,
    geofence_dist_m: 200.,
    geofence_land: false,
};

// Sim::safety takes over from the whoop pilot at this charge level.
const RESERVE_SOC: f64 = 3.;
const RIG_POSITION: [f64; 3] = [0., 0., 30.];

/// Simulated seconds and local east, north, up in metres. Angles describe
/// the body in degrees, without the FPV camera tilt. Yaw turns clockwise
/// from north, positive pitch lifts the nose and positive roll banks right.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub t: f64,
    pub east: f64,
    pub north: f64,
    /// Height relative to the terrain at the origin. A descent along a
    /// hillside can take this below zero while still clear of the ground.
    pub up: f64,
    pub yaw: f64,
    pub pitch: f64,
    pub roll: f64,
    /// Betaflight gyroADC body rates in degrees/s. Positive X banks right,
    /// positive Y points the nose down, positive Z turns left. These are
    /// instantaneous body rates, independent of Euler angle wrapping.
    pub gx: f64,
    pub gy: f64,
    pub gz: f64,
    /// Absolute stick level in 0..=1 before the Meteor throttle curve.
    pub throttle: f64,
    /// Applied `[yaw, gas, roll, pitch]` after channel scaling and the throttle
    /// curve, before the flight controller's rate and attitude setpoints.
    pub rc: [f64; 4],
    /// Loaded pack voltage (V).
    pub voltage: f64,
    /// F9's filtered voltage (V) for the low pack warning.
    pub steady_volts: f64,
    /// Remaining charge (%).
    pub soc: f64,
    /// Horizontal speed (m/s).
    pub speed: f64,
    /// Signed vertical speed (m/s, positive up).
    pub climb: f64,
    /// The pack reached 3% charge. The map handles terrain and other limits.
    pub ended: bool,
}

pub struct Urban {
    sim: Sim,
    up: f64,
    instruments_only: bool,
    rc: [f64; 4],
}

/// Undo the simulated Meteor curve for a normalised, post-curve throttle
/// sample (e.g. Blackbox rcCommand). Keep endpoints exact and preserve
/// invalid inputs so that `advance` can reject them.
pub fn stick_for_gas(processed: f64) -> f64 {
    throttle_stick_for(processed)
}

impl Urban {
    /// Start level and stationary at 2..=80 m in still air. Read the
    /// initial throttle from `frame()` to retain the exact hover setting.
    /// Angle self-levels, Acro holds rates. Both use manual throttle.
    pub fn new(height: f64, yaw: f64, angle: bool) -> Option<Self> {
        Self::with_attitude(height, yaw, 0., 0., angle)
    }

    /// Rotational response to a log. The rig stays fixed in still air while
    /// the rotors, attitude, angular rates and battery evolve. Replay ends
    /// at 3% charge, before the simulated safety controller takes over.
    pub fn instruments(yaw: f64, pitch: f64, roll: f64, angle: bool) -> Option<Self> {
        let mut rig = Self::with_attitude(RIG_POSITION[2], yaw, pitch, roll, angle)?;
        rig.instruments_only = true;
        rig.sim.map_gas = Some(recorded_gas(rig.sim.meteor_level));
        rig.rc[1] = recorded_gas(rig.sim.meteor_level);
        Some(rig)
    }

    /// Seed an offline comparison using the angles described by [`Frame`].
    /// Pitch must be in ±90° and roll in ±180°. Any finite yaw is wrapped.
    /// Start with zero linear and angular velocity and level-hover rotor
    /// speeds, so a bank immediately diverts some lift sideways.
    pub fn with_attitude(
        height: f64,
        yaw: f64,
        pitch: f64,
        roll: f64,
        angle: bool,
    ) -> Option<Self> {
        if !(2.0..=80.0).contains(&height)
            || !yaw.is_finite()
            || !(-90.0..=90.0).contains(&pitch)
            || !(-180.0..=180.0).contains(&roll)
        {
            return None;
        }
        let mut sim = Sim::with_world(&Snapshot::default(), World::flat());
        sim.hover_at_home();
        sim.home = [0.; 2];
        sim.pos[2] = RIG_POSITION[2];
        sim.yaw = yaw.rem_euclid(360.);
        sim.pitch = pitch;
        sim.roll = roll;
        // Also initialises attitude, rotor speeds and the inverse throttle
        // curve for the loaded pack at this airborne starting point.
        sim.map_gas = Some(0.);
        sim.set_profile(if angle {
            SimProfile::MeteorElrs
        } else {
            SimProfile::WhoopAcro
        });
        sim.map_gas = Some(processed_gas(sim.meteor_level));
        sim.set_wind(false);
        sim.engaged = true;
        Some(Self {
            rc: [0., processed_gas(sim.meteor_level), 0., 0.],
            sim,
            up: height,
            instruments_only: false,
        })
    }

    pub fn frame(&self) -> Frame {
        let sim = &self.sim;
        // F9's body axes are right, forward, up. Betaflight uses forward,
        // left, up (see 4.5.3 flight/imu.c and flight/mixer_init.c).
        let [pitch_up, bank_right, yaw_left] = sim.omega.map(f64::to_degrees);
        Frame {
            t: sim.time,
            east: sim.pos[0],
            north: sim.pos[1],
            up: self.up,
            yaw: sim.yaw,
            pitch: sim.pitch,
            roll: sim.roll,
            gx: bank_right,
            gy: -pitch_up,
            gz: yaw_left,
            throttle: sim.meteor_level,
            rc: self.rc,
            voltage: sim.motors.volts,
            steady_volts: sim.motors.steady_volts,
            soc: sim.soc,
            speed: sim.vel[0].hypot(sim.vel[1]),
            climb: sim.vel[2],
            ended: sim.soc <= RESERVE_SOC,
        }
    }

    /// Hold `[yaw, throttle, roll, pitch]` for up to 100 ms using F9's 1 ms
    /// substeps. Yaw, roll and pitch range from -1 to 1. Positive values
    /// turn right, bank right and push forward.
    /// Map flights take stick positions. Instrument replays take normalised
    /// rcCommand axes with only the gas converted via [`stick_for_gas`].
    /// Supply the absolute throttle each time, including on stick release.
    /// Zero is idle. The last step may end early when the pack reaches
    /// reserve. Invalid input leaves the aircraft unchanged and a
    /// finished flight returns its last frame until a new flight is created.
    pub fn advance(&mut self, seconds: f64, controls: [f64; 4]) -> Option<Frame> {
        let [yaw, throttle, roll, pitch] = controls;
        if !(seconds > 0. && seconds <= 0.1)
            || !(0.0..=1.0).contains(&throttle)
            || ![yaw, roll, pitch]
                .into_iter()
                .all(|v| (-1.0..=1.0).contains(&v))
        {
            return None;
        }
        let current = self.frame();
        if current.ended {
            return Some(current);
        }
        self.sim.meteor_level = throttle;
        let manual = self.sim.profile() == SimProfile::MeteorElrs;
        // A recorded rcCommand already includes transmitter scaling.
        let [yaw, roll, pitch] = if manual && !self.instruments_only {
            [yaw, roll, pitch].map(meteor_axis)
        } else {
            [yaw, roll, pitch]
        };
        let gas = if self.instruments_only {
            recorded_gas(throttle)
        } else {
            processed_gas(throttle)
        };
        self.rc = [yaw, gas, roll, pitch];
        // The map and the instrument rig both supply an absolute demand.
        self.sim.map_gas = Some(gas);
        let axes = [roll, pitch, 0., yaw];
        let mut left = seconds;
        while left > 1e-9 {
            let seconds = left.min(0.001);
            self.sim
                .step(seconds, &SimInput::from_axes(axes, 0.), &CONFIG);
            if self.instruments_only {
                // Clamp translation after every F9 substep. Accumulating
                // descent velocity at fixed height would feed fictitious
                // prop wash back into the gyro, even with sticks centred.
                self.sim.pos = RIG_POSITION;
                self.sim.vel = [0.; 3];
            } else {
                // Keep F9's flat floor and ceiling out of the map. Carry the
                // vertical displacement separately, retaining the complete
                // velocity, air flow and horizontal motion between substeps.
                self.up += self.sim.pos[2] - RIG_POSITION[2];
                self.sim.pos[2] = RIG_POSITION[2];
            }
            if self.sim.soc <= RESERVE_SOC {
                break;
            }
            left -= seconds;
        }
        Some(self.frame())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::demo_sim::{
        actual_rate_deg_s, meteor_input, Phase, CEILING, START_AGL, START_YAW, WHOOP_EXPO,
        WHOOP_RC_RATE, WHOOP_SRATE_YAW,
    };

    fn hold(flight: &mut Urban, steps: usize, sticks: [f64; 4]) -> Frame {
        for _ in 0..steps {
            flight.advance(0.1, sticks).unwrap();
        }
        flight.frame()
    }

    #[test]
    fn instruments_without_rotation_do_not_build_up_prop_wash() {
        for angle in [true, false] {
            for (gas, duration) in [(0., 12), (0.25, 5)] {
                let mut rig = Urban::instruments(0., 0., 0., angle).unwrap();
                let neutral = [0., stick_for_gas(gas), 0., 0.];
                for _ in 0..duration * 100 {
                    let f = rig.advance(0.01, neutral).unwrap();
                    assert!(f.gx.hypot(f.gy) < 1e-8 && f.gz.abs() < 1e-8, "{f:?}");
                    assert_eq!((f.speed, f.climb, f.ended), (0., 0., false));
                }
                let last = rig.frame();
                assert!((last.t - f64::from(duration)).abs() < 1e-8 && last.soc < 100.);
            }
        }
    }

    #[test]
    fn instruments_apply_the_same_processed_yaw_in_angle_and_acro() {
        let turn = |angle| {
            let mut rig = Urban::instruments(0., 0., 0., angle).unwrap();
            let hover = rig.frame().throttle;
            hold(&mut rig, 10, [0.9, hover, 0., 0.])
        };
        let (a, b) = (turn(true), turn(false));
        let target = actual_rate_deg_s(0.9, WHOOP_RC_RATE, WHOOP_EXPO, WHOOP_SRATE_YAW);
        assert!(
            (a.t - 1.).abs() < 1e-9 && (a.gz + target).abs() < 5.,
            "{a:?}"
        );
        assert!((a.yaw - b.yaw).abs() < 1e-8, "{a:?} {b:?}");
        assert!((a.gz - b.gz).abs() < 1e-8);
    }

    #[test]
    fn map_commands_round_trip_to_instruments_with_channel_scaling_applied_once() {
        for angle in [true, false] {
            let mut map = Urban::new(30., 0., angle).unwrap();
            let mut rig = Urban::instruments(0., 0., 0., angle).unwrap();
            let hover = map.frame().throttle;
            assert_eq!(map.frame().rc, [0., processed_gas(hover), 0., 0.]);
            let raw = [0.9, -0.22, 0.14];
            let f = map.advance(0.025, [raw[0], hover, raw[1], raw[2]]).unwrap();
            let [yaw, gas, roll, pitch] = f.rc;
            let expected = if angle { raw.map(meteor_axis) } else { raw };
            assert_eq!([yaw, roll, pitch], expected);
            assert_eq!(gas, processed_gas(hover));
            let replay = rig
                .advance(0.025, [yaw, stick_for_gas(gas), roll, pitch])
                .unwrap();
            for (recorded, simulated) in [f.gx, f.gy, f.gz]
                .into_iter()
                .zip([replay.gx, replay.gy, replay.gz])
            {
                assert!((recorded - simulated).abs() < 1e-4, "{f:?} {replay:?}");
            }
        }
    }

    #[test]
    fn map_and_instruments_stop_at_reserve_before_forced_descent() {
        for angle in [true, false] {
            for mut rig in [
                Urban::instruments(0., 0., 0., angle).unwrap(),
                Urban::new(4., 0., angle).unwrap(),
            ] {
                rig.sim.soc = 3.001;
                rig.sim.reset_meteor(true);
                let last = rig.advance(0.1, [0.9, 1., 0., 0.]).unwrap();
                assert!(last.ended && last.t > 0. && last.t < 0.1, "{last:?}");
                assert!(last.soc <= 3. && last.gz < 0.);
                assert_eq!(rig.sim.phase, Phase::Flying);
                assert_eq!(rig.advance(0.1, [0.; 4]), Some(last));
            }
        }
    }

    #[test]
    fn starts_at_loaded_hover_then_loses_height_as_the_pack_drains() {
        for angle in [true, false] {
            for (height, yaw, heading) in [(2., -90., 270.), (80., 450., 90.)] {
                let mut flight = Urban::new(height, yaw, angle).unwrap();
                let f = flight.frame();
                assert_eq!((f.t, f.east, f.north, f.up), (0., 0., 0., height));
                assert_eq!((f.yaw, f.pitch, f.roll), (heading, 0., 0.));
                assert_eq!((f.speed, f.climb, f.soc, f.ended), (0., 0., 100., false));
                assert!((flight.sim.motors.lift() - 1.).abs() < 1e-12);
                assert!(
                    (f.rc[1] - flight.sim.motors.throttle_for_lift(1.)).abs() <= 0.001,
                    "{f:?}"
                );
                assert!((4.14..4.16).contains(&f.voltage));
                assert_eq!(f.steady_volts, f.voltage);
                let sticks = [0., f.throttle, 0., 0.];
                let early = hold(&mut flight, 1, sticks);
                assert!((early.up - height).abs() < 0.0001, "{early:?}");
                let later = hold(&mut flight, 49, sticks);
                assert!((later.t - 5.).abs() < 1e-9);
                assert!(later.soc < f.soc && later.voltage < f.voltage);
                assert!(later.climb < 0. && later.up < height - 0.05, "{later:?}");
                assert!(later.east.hypot(later.north) < 1e-9);
                assert_eq!(later.throttle, f.throttle);
            }
        }
    }

    #[test]
    fn angle_matches_the_f9_manual_profile_at_each_sample() {
        let mut flight = Urban::new(START_AGL, START_YAW, true).unwrap();
        let mut reference = Sim::new(&Snapshot::default());
        reference.set_profile(SimProfile::MeteorElrs);
        reference.hover_at_home();
        reference.engaged = true;
        for (dt, axes) in [
            (0.001, [0.1, 0.21, 0.2, 0.35]),
            (0.0875, [0.3, 0.45, 0.6, 0.7]),
            (0.1, [-0.8, 0.15, 0.3, -0.5]),
            (0.1, [0., 0.15, 0., 0.]),
        ] {
            let [yaw, gas, roll, pitch] = axes;
            reference.meteor_level = gas;
            let input = meteor_input([yaw, 0., roll, pitch], 0., 2, [false; 4], 0., 1., false);
            reference.step(dt, &input, &CONFIG);
            let f = flight.advance(dt, axes).unwrap();
            assert_eq!(f.t, reference.time);
            assert_eq!([f.east, f.north], reference.pos[..2]);
            // Accumulating each displacement relative to the rig's altitude
            // can round differently from integrating at the launch height.
            assert!((f.up - reference.pos[2]).abs() < 1e-10);
            assert_eq!(f.climb, reference.vel[2]);
            assert_eq!(
                [f.yaw, f.pitch, f.roll],
                [reference.yaw, reference.pitch, reference.roll]
            );
            assert_eq!((f.voltage, f.soc), (reference.motors.volts, reference.soc));
            assert_eq!(f.steady_volts, reference.motors.steady_volts);
        }
    }

    #[test]
    fn acro_and_angle_agree_on_absolute_gas_from_idle_to_full_power() {
        for n in 0..=100 {
            let gas = f64::from(n) / 100.;
            let run = |angle| {
                let mut flight = Urban::new(20., 0., angle).unwrap();
                // Keep both aircraft outside their own wake. In a vertical
                // cut the buffet already excites the two controllers by 100 ms.
                flight.sim.vel[0] = 5.;
                hold(&mut flight, 1, [0., gas, 0., 0.])
            };
            let (a, b) = (run(true), run(false));
            assert_eq!((a.throttle, b.throttle), (gas, gas));
            assert!((a.climb - b.climb).abs() < 1e-10, "{gas}: {a:?} {b:?}");
            assert!((a.voltage - b.voltage).abs() < 1e-10);
        }
    }

    #[test]
    fn straight_cut_matches_until_the_aircraft_enters_the_wake() {
        for n in 0..=100 {
            let gas = f64::from(n) / 100.;
            let run = |angle| {
                let mut flight = Urban::new(20., 0., angle).unwrap();
                let input = [0., gas, 0., 0.];
                let early = flight.advance(0.05, input).unwrap();
                let late = flight.advance(0.05, input).unwrap();
                (early, late)
            };
            let ((a, b), (c, d)) = (run(true), run(false));
            assert_eq!((a.rc, a.voltage, a.climb), (c.rc, c.voltage, c.climb));
            assert_eq!(b.rc, d.rc);
            assert!((b.climb - d.climb).abs() < 1e-5 && (b.voltage - d.voltage).abs() < 1e-5);
        }
    }

    #[test]
    fn meteor_map_applies_receiver_minimum_and_integer_throttle_table() {
        for (channel, expected) in [
            (172, 0),
            (272, 0),
            (273, 1),
            (500, 229),
            (664, 333),
            (1639, 823), // rounds to 1905 µs at receiver precision
            (1812, 1000),
        ] {
            let level = f64::from(channel - 172) / 1640.;
            assert_eq!(processed_gas(level), f64::from(expected) / 1000.);
        }
        let mut previous = 0.;
        for n in 0..=1640 {
            let gas = processed_gas(f64::from(n) / 1640.);
            assert!(gas >= previous && gas <= 1.);
            assert_eq!(processed_gas(stick_for_gas(gas)), gas);
            previous = gas;
        }
    }

    #[test]
    fn instruments_preserve_values_between_discrete_receiver_steps() {
        for angle in [false, true] {
            let mut rig = Urban::instruments(0., 0., 0., angle).unwrap();
            for gas in [0., 0.0025, 0.3014, 0.6725, 1.] {
                let frame = rig.advance(0.01, [0., stick_for_gas(gas), 0., 0.]).unwrap();
                assert!((frame.rc[1] - gas).abs() < 1e-10);
            }
        }
    }

    #[test]
    fn blackbox_throttle_round_trips_without_a_second_curve() {
        for channel in 0..=1000 {
            let gas = f64::from(channel) / 1000.;
            let level = stick_for_gas(gas);
            let output = recorded_gas(level);
            assert!((output - gas).abs() < 4e-9);
        }
        for value in [-0.1, 0., 1., 1.1, f64::INFINITY] {
            assert_eq!(stick_for_gas(value), value);
        }
        assert!(stick_for_gas(f64::NAN).is_nan());
    }

    #[test]
    fn attitude_seeds_the_body_and_gyro_does_not_wrap_at_north() {
        let mut flight = Urban::with_attitude(50., 359., -14., 28., false).unwrap();
        let start = flight.frame();
        assert_eq!((start.yaw, start.pitch, start.roll), (359., -14., 28.));
        assert_eq!((start.gx, start.gy, start.gz), (0., 0., 0.));
        let coast = hold(&mut flight, 1, [0., start.throttle, 0., 0.]);
        assert!((coast.roll - start.roll).abs() < 1e-8);
        assert!((coast.pitch - start.pitch).abs() < 1e-8);
        assert!(coast.east > 0. && coast.north > 0. && coast.climb < 0.);
        let turned = hold(&mut flight, 1, [0.7, start.throttle, 0., 0.]);
        assert!((0.0..40.0).contains(&turned.yaw), "{turned:?}");
        assert!((-300.0..-10.0).contains(&turned.gz), "{turned:?}");
        assert!(
            turned.gx.abs() < 0.01 && turned.gy.abs() < 0.01,
            "{turned:?}"
        );
        for invalid in [f64::NAN, f64::INFINITY, -181., 181.] {
            assert!(Urban::with_attitude(50., 0., 0., invalid, false).is_none());
            assert!(Urban::with_attitude(50., 0., invalid, 0., false).is_none());
        }
        assert!(Urban::with_attitude(50., 0., -90.01, 0., false).is_none());
    }

    #[test]
    fn axes_follow_body_attitude_and_compass_heading() {
        for angle in [true, false] {
            for sign in [-1., 1.] {
                let run = |yaw, axis| {
                    let mut flight = Urban::new(25., yaw, angle).unwrap();
                    let mut sticks = [0., flight.frame().throttle, 0., 0.];
                    sticks[axis] = 0.7 * sign;
                    hold(&mut flight, 1, sticks)
                };
                let turn = run(180., 0);
                assert!((turn.yaw - 180.) * sign > 2., "{turn:?}");
                assert!(turn.gz * sign < 0., "{turn:?}");
                let right = run(0., 2);
                assert!(right.gx * sign > 0., "{right:?}");
                assert!(
                    right.roll * sign > 1. && right.east * sign > 0.,
                    "{right:?}"
                );
                let forward = run(0., 3);
                assert!(forward.gy * sign > 0., "{forward:?}");
                assert!(
                    forward.pitch * sign < -1. && forward.north * sign > 0.,
                    "{forward:?}"
                );
                let east = run(90., 3);
                assert!(east.east * sign > 0. && east.north.abs() < 1e-9, "{east:?}");
            }
        }
    }

    #[test]
    fn release_allows_drift_and_only_angle_self_levels() {
        for angle in [true, false] {
            let mut flight = Urban::new(25., 0., angle).unwrap();
            let gas = flight.frame().throttle;
            let bank = hold(&mut flight, 2, [0., gas, 0.55, 0.]);
            let released = hold(&mut flight, 10, [0., gas, 0., 0.]);
            assert!(bank.roll > 4. && released.east > bank.east + 0.1);
            assert!(released.speed > 0.1 && released.climb < 0., "{released:?}");
            if angle {
                assert!(released.roll.abs() < 0.5, "{released:?}");
            } else {
                assert!(released.roll > 20., "{released:?}");
            }
        }
    }

    #[test]
    fn refresh_rate_preserves_elapsed_time_and_trajectory() {
        for angle in [true, false] {
            let run = |hz| {
                let mut flight = Urban::new(40., 25., angle).unwrap();
                for _ in 0..hz {
                    flight
                        .advance(1. / f64::from(hz), [0.2, 0.24, 0.2, 0.25])
                        .unwrap();
                }
                flight.frame()
            };
            let reference = run(1000);
            for hz in [10, 30, 60, 120] {
                let f = run(hz);
                assert!((f.t - 1.).abs() < 1e-9);
                assert!((f.east - reference.east).hypot(f.north - reference.north) < 0.001);
                assert!((f.up - reference.up).abs() < 0.001);
                assert!((f.roll - reference.roll).abs() < 0.01);
            }
        }
    }

    #[test]
    fn map_can_follow_a_fifteen_percent_slope_past_the_launch_plane() {
        let mut flight = Urban::with_attitude(10., 0., -25., 0., false).unwrap();
        for _ in 0..200 {
            let f = flight
                .advance(0.1, [0., stick_for_gas(0.304), 0., 0.])
                .unwrap();
            let clearance = f.up + 0.15 * f.north;
            assert!((5.0..=15.).contains(&clearance), "{f:?}");
        }
        let down = flight.frame();
        assert!(
            down.north > 100. && down.up < -5. && !down.ended,
            "{down:?}"
        );
    }

    #[test]
    fn map_crosses_the_origin_floor_and_f9_ceiling_with_vertical_momentum() {
        for angle in [true, false] {
            let mut flight = Urban::new(10., 0., angle).unwrap();
            let down = hold(&mut flight, 40, [0.; 4]);
            assert!(down.up < -5. && down.climb < -1. && !down.ended, "{down:?}");
            assert!((down.t - 4.).abs() < 1e-8);
            assert!(hold(&mut flight, 1, [0.; 4]).up < down.up);
            let mut flight = Urban::new(80., 0., angle).unwrap();
            let up = hold(&mut flight, 60, [0., 1., 0., 0.]);
            assert!(up.up > CEILING && up.climb > 1. && !up.ended, "{up:?}");
            assert!((up.t - 6.).abs() < 1e-8);
            assert!(hold(&mut flight, 1, [0., 1., 0., 0.]).up > up.up);
        }
    }

    #[test]
    fn map_voltage_warning_uses_the_filtered_pack_and_does_not_end_the_flight() {
        for angle in [true, false] {
            let mut flight = Urban::new(10., 0., angle).unwrap();
            let power = [0., 1., 0., 0.];
            let punch = hold(&mut flight, 1, power);
            assert!(
                punch.voltage < 3.45 && punch.steady_volts > 3.45,
                "{punch:?}"
            );
            let sustained = hold(&mut flight, 100, power);
            assert!(
                sustained.steady_volts < 3.45 && !sustained.ended,
                "{sustained:?}"
            );
        }
    }

    #[test]
    fn malformed_samples_do_not_advance_or_change_the_throttle() {
        for height in [1.999, 80.001, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert!(Urban::new(height, 0., true).is_none());
        }
        let mut flight = Urban::new(10., 0., true).unwrap();
        let original = flight.frame();
        for invalid in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert!(Urban::new(5., invalid, false).is_none());
            assert!(flight.advance(invalid, [1.; 4]).is_none());
            for axis in 0..4 {
                for value in [invalid, -1.01, 1.01] {
                    let mut sticks = [1.; 4];
                    sticks[axis] = value;
                    assert!(flight.advance(0.05, sticks).is_none());
                }
            }
        }
        for dt in [-1., 0., 0.100001] {
            assert!(flight.advance(dt, [1.; 4]).is_none());
        }
        assert!(flight.advance(0.05, [0., -0.01, 0., 0.]).is_none());
        assert_eq!(flight.frame(), original);
    }
}
