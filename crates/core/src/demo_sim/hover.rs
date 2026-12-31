//! Optional, unassisted hover exercise. All measurements are from the
//! simulated world. These numbers must never be treated as a trim proposal.
use super::{processed_gas, Phase, Sim, SimProfile, START_AGL};

#[derive(Clone, Copy, Default)]
pub(super) struct Hover {
    bias: [f64; 2],
    altitude: f64,
    streak: f64,
    best: f64,
}

pub struct Reading {
    pub bias: [f64; 2],
    /// Position relative to the pad and velocity, in the pilot's horizontal
    /// frame. Positive right and forward regardless of the initial heading.
    pub offset: [f64; 2],
    pub velocity: [f64; 2],
    pub height_error: f64,
    pub climb: f64,
    pub streak: f64,
    pub best: f64,
    pub running: bool,
    pub landed: bool,
    pub gas: f64,
    pub rpm: [f64; 4],
}

impl Sim {
    /// Start at the launch pad or after an airborne reset. The perturbation is a small
    /// persistent bank and nose-up demand, in tenths of a degree.
    pub fn start_hover(&mut self, roll: i8, pitch: i8) {
        if self.profile == SimProfile::MeteorElrs
            && !self.workshop
            && self.map_gas.is_none()
            && matches!(self.phase, Phase::Flying | Phase::Landed)
            && self.at_start
            && !self.engaged
            && [roll, pitch].iter().all(|n| (-20..=20).contains(n))
        {
            self.hover = Some(Hover {
                bias: [roll, pitch].map(|n| f64::from(n) / 10.),
                altitude: self.ground() + START_AGL,
                ..Hover::default()
            });
        }
    }

    pub(super) fn recenter_hover(&mut self) {
        if let Some(drill) = &mut self.hover {
            drill.altitude = self.pos[2];
            drill.streak = 0.;
            drill.best = 0.;
        }
    }

    pub fn end_hover(&mut self) {
        self.hover = None;
    }

    pub(super) fn practice_angles(&self, roll: f64, pitch: f64, limit: f64) -> [f64; 2] {
        let Some(p) = self.hover else {
            return [roll, pitch];
        };
        let bank = roll + p.bias[0];
        let nose = pitch + p.bias[1];
        let scale = limit / limit.max(bank.hypot(nose));
        [bank * scale, nose * scale]
    }

    pub(super) fn score_hover(&mut self, h: f64) {
        let Some(mut drill) = self.hover else { return };
        let within = self.phase == Phase::Flying
            && self.engaged
            && !self.meteor_locked
            && !self.crashed()
            && !self.in_contact()
            && !self.braking()
            && self.pos[0].hypot(self.pos[1]) <= 0.5
            && (self.pos[2] - drill.altitude).abs() <= 0.25;
        drill.streak = if within { drill.streak + h } else { 0. };
        drill.best = drill.best.max(drill.streak);
        self.hover = Some(drill);
    }

    /// Only the local, running exercise can generate practice history.
    pub fn hover_active(&self) -> bool {
        self.hover.is_some()
            && self.phase == Phase::Flying
            && self.engaged
            && !self.meteor_locked
            && !self.crashed()
    }

    pub fn hover_reading(&self) -> Option<Reading> {
        self.hover_reading_at(self.yaw)
    }

    /// Keep every branch of a paused trial in the pilot's original frame,
    /// even if the simulated aircraft yaws during the next second.
    pub fn hover_reading_at(&self, heading: f64) -> Option<Reading> {
        let drill = self.hover?;
        let (sin, cos) = heading.to_radians().sin_cos();
        let body =
            |[east, north, _]: [f64; 3]| [cos * east - sin * north, sin * east + cos * north];
        Some(Reading {
            bias: drill.bias,
            offset: body(self.pos),
            velocity: body(self.vel),
            height_error: self.pos[2] - drill.altitude,
            climb: self.vel[2],
            streak: drill.streak,
            best: drill.best,
            running: self.engaged,
            landed: self.phase == Phase::Landed,
            gas: 100. * processed_gas(self.meteor_level),
            rpm: self.motors.shaft_hz().map(|hz| (hz * 60.).round()),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::demo::demo_snapshot;
    use crate::demo_sim::{
        actual_rate_deg_s, WHOOP_ANGLE_LIMIT_DEG, WHOOP_EXPO, WHOOP_RC_RATE, WHOOP_SRATE_RP,
    };
    use crate::demo_sim::{
        tests::{cfg, fly},
        SimInput,
    };

    fn exercise(side: i8, charge: u8) -> Sim {
        let mut sim = Sim::new(&demo_snapshot());
        sim.set_profile(SimProfile::MeteorElrs);
        sim.reset_free_flight_with_pack(false, false, charge);
        sim.set_wind(false);
        sim.start_hover(side * 8, 0);
        sim
    }

    #[test]
    fn drill_waits_for_input_and_does_not_hold_position_or_height() {
        for charge in [50, 75, 100] {
            for side in [-1, 0, 1] {
                let mut sim = exercise(side, charge);
                let initial = sim.meteor_level;
                fly(&mut sim, 1., &SimInput::neutral(), &cfg());
                assert_eq!(sim.hover_reading().unwrap().best, 0.);
                sim.engaged = true;
                fly(&mut sim, 3.8, &SimInput::neutral(), &cfg());
                let obs = sim.hover_reading().unwrap();
                assert_eq!(sim.meteor_level, initial);
                if side == 0 {
                    assert!(obs.offset[0].abs() < 0.001);
                } else {
                    assert!(
                        obs.offset[0] * f64::from(side) > 0.5,
                        "{charge} {side} {:?}",
                        obs.offset
                    );
                    assert!(obs.velocity[0] * f64::from(side) > 0.1);
                    assert!(obs.best > 1. && obs.streak == 0.);
                }
                sim.return_to_clearing();
                let next = sim.hover_reading().unwrap();
                assert_eq!(next.streak, 0.);
                assert_eq!(next.best, 0.);
                assert_eq!(next.bias, obs.bias);
                assert!(!next.running);
                assert_eq!(next.height_error, 0.);
                sim.end_hover();
                assert!(sim.hover_reading().is_none());
                assert_eq!(sim.practice_angles(0., 0., 60.), [0., 0.]);
            }
        }
    }

    #[test]
    fn supported_launch_builds_differential_rpm_before_lift_and_releases_the_guards() {
        for side in [-1, 0, 1] {
            let mut sim = exercise(0, 100);
            sim.reset_free_flight_with_pack(true, false, 85);
            sim.start_hover(side * 8, 0);
            assert!(sim.hover_reading().unwrap().landed);
            assert_eq!(sim.hover_reading().unwrap().height_error, -START_AGL);
            assert_eq!(sim.hover_reading().unwrap().rpm, [0.; 4]);
            sim.command(crate::demo_sim::Command::Takeoff, &cfg());
            let up = SimInput::from_axes([0., 0., 1., 0.], 0.);
            let neutral = SimInput::neutral();
            fly(&mut sim, 0.65, &up, &cfg());
            fly(&mut sim, 1.5, &neutral, &cfg());
            let low = sim.hover_reading().unwrap();
            let delta = low.rpm[2] - low.rpm[0];
            assert_eq!(low.height_error, -START_AGL);
            assert_eq!(low.streak, 0.);
            assert!(low.offset[0].hypot(low.offset[1]) < 1e-5);
            if side == 0 {
                assert!(delta.abs() < 1.);
            } else {
                assert!(delta * f64::from(side) > 2500., "{side}: {:?}", low.rpm);
            }
            assert!(sim.roll.abs() < 1.5);
            fly(&mut sim, 1.15, &up, &cfg());
            fly(&mut sim, 0.45, &neutral, &cfg());
            assert!(
                sim.pos[2] > sim.ground() + 0.1 && sim.roll.abs() < 6.,
                "{side}: {:?} {}",
                sim.pos,
                sim.roll
            );
        }
    }

    #[test]
    fn two_axis_offsets_preserve_the_bank_limit_and_front_back_direction() {
        let mut sim = exercise(0, 100);
        sim.end_hover();
        sim.start_hover(21, 0);
        sim.start_hover(0, -21);
        assert!(sim.hover_reading().is_none());
        sim.start_hover(20, 20);
        let [bank, nose] = sim.practice_angles(36., 48., 60.);
        assert!((bank.hypot(nose) - 60.).abs() < 1e-10);
        sim.engaged = true;
        fly(&mut sim, 1., &SimInput::neutral(), &cfg());
        let [right, forward] = sim.hover_reading().unwrap().velocity;
        assert!(right > 0.1 && forward < -0.1);
    }

    #[test]
    fn counter_bank_holds_the_target_and_release_restores_drift() {
        for side in [-1, 1] {
            let mut sim = exercise(side, 85);
            let mut low = 0.;
            let mut high = 1.;
            for _ in 0..24 {
                let x = (low + high) * 0.5;
                let rate = actual_rate_deg_s(x, WHOOP_RC_RATE, WHOOP_EXPO, WHOOP_SRATE_RP);
                if rate * WHOOP_ANGLE_LIMIT_DEG / (10. * WHOOP_SRATE_RP) < 0.8 {
                    low = x
                } else {
                    high = x
                }
            }
            let cancel = SimInput::from_axes([-low * f64::from(side), 0., 0., 0.], 0.);
            let mut best = 0.0_f64;
            for _ in 0..120 {
                let mut input = cancel;
                // Manual small power corrections for the discharging pack.
                input.throttle = (-2. * sim.vel[2] - sim.hover_reading().unwrap().height_error)
                    .clamp(-0.15, 0.15);
                sim.step(0.05, &input, &cfg());
                best = best.max(sim.hover_reading().unwrap().best);
            }
            assert!(best >= 5., "{best}");
            assert!(sim.horizontal_speed() < 0.01);
            fly(&mut sim, 3.8, &SimInput::neutral(), &cfg());
            let state = sim.hover_reading().unwrap();
            assert!(
                state.streak == 0. && state.best >= 5. && state.offset[0] * f64::from(side) > 0.5
            );
        }
    }

    #[test]
    fn pad_and_velocity_rotate_together_and_assistance_interrupts_the_run() {
        let mut sim = exercise(0, 100);
        sim.engaged = true;
        sim.yaw = 90.;
        sim.pos[1] = 0.4;
        sim.vel[0] = 0.7;
        sim.score_hover(0.001);
        let sample = sim.hover_reading().unwrap();
        assert!((sample.offset[0] + 0.4).abs() < 1e-8);
        assert!((sample.velocity[1] - 0.7).abs() < 1e-8);
        assert_eq!(sample.streak, 0.001);
        assert!(sim.request_brake());
        sim.score_hover(0.001);
        assert_eq!(sim.hover_reading().unwrap().streak, 0.);
        sim.cancel_brake();
        sim.pos[2] += 0.26;
        sim.score_hover(0.001);
        assert_eq!(sim.hover_reading().unwrap().streak, 0.);
        sim.pos[2] -= 0.26;
        sim.meteor_locked = true;
        sim.score_hover(0.001);
        assert_eq!(sim.hover_reading().unwrap().streak, 0.);
        sim.set_profile(SimProfile::WhoopAngle);
        sim.start_hover(8, 0);
        assert!(sim.hover_reading().is_none());
        sim.set_profile(SimProfile::MeteorElrs);
        for (ground, inside) in [(true, true), (false, true)] {
            sim.reset_free_flight(ground, inside);
            sim.start_hover(-8, 0);
            assert!(sim.hover_reading().is_none());
        }
    }
}
