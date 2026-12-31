//! One-shot velocity feedback for free practice. Only the simulator knows
//! ground velocity and wind. The pilot retains collective and yaw control.

use super::{Phase, Sim, SimProfile, CH_CENTER, G, WHOOP_DRAG_LIN, WHOOP_DRAG_QUAD};

const MAX_BRAKE_S: f64 = 3.;
const MAX_TILT_DEG: f64 = 18.;
const RELEASE_M_S: f64 = 0.10;
const SPEED_GAIN: f64 = 2.; // Requested deceleration per m/s of drift.

impl Sim {
    /// Horizontal speed over the simulated ground, in m/s.
    pub fn horizontal_speed(&self) -> f64 {
        self.vel[0].hypot(self.vel[1])
    }

    pub(super) fn brake_available(&self) -> bool {
        matches!(
            self.profile,
            SimProfile::MeteorElrs | SimProfile::WhoopAngle
        ) && self.engaged
            && self.phase == Phase::Flying
            && !self.in_contact()
            && !(self.profile == SimProfile::MeteorElrs && self.meteor_locked)
            && self.channels[..2] == [CH_CENTER; 2]
            && self.horizontal_speed() > RELEASE_M_S
            && self.pos[2] > self.landing_surface() + 0.025
    }

    pub fn can_brake(&self) -> bool {
        !self.braking() && self.brake_available()
    }

    pub fn request_brake(&mut self) -> bool {
        if !self.can_brake() {
            return false;
        }
        self.brake_until = self.time + MAX_BRAKE_S;
        true
    }

    pub fn braking(&self) -> bool {
        self.time + 1e-9 < self.brake_until
    }

    pub fn cancel_brake(&mut self) {
        self.brake_until = 0.;
    }

    /// Target roll and pitch in degrees. Project the velocity into the
    /// current heading on every rotor step, including during a yaw turn.
    pub(super) fn brake_angles(&self, yaw_deg: f64, [we, wn]: [f64; 2]) -> [f64; 2] {
        // Counter the wind load at zero ground speed. Without this term
        // the velocity error can settle above the release threshold.
        let drag = WHOOP_DRAG_LIN + WHOOP_DRAG_QUAD * we.hypot(wn);
        let east = SPEED_GAIN * self.vel[0] + drag * we;
        let north = SPEED_GAIN * self.vel[1] + drag * wn;
        let (sin, cos) = yaw_deg.to_radians().sin_cos();
        let right = cos * east - sin * north;
        let forward = sin * east + cos * north;
        // Tilt the thrust axis against the drift. Limit the combined
        // demand so a diagonal cannot command more bank than a straight run.
        let demand = right.hypot(forward);
        let scale = demand.atan2(G).to_degrees().min(MAX_TILT_DEG) / demand.max(1e-9);
        [-right * scale, forward * scale]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::demo_sim::tests::{cfg, fly, hovering};
    use crate::demo_sim::{Command, SimInput, World};

    const PROFILES: [SimProfile; 2] = [SimProfile::MeteorElrs, SimProfile::WhoopAngle];

    fn drifting(profile: SimProfile, yaw: f64, velocity: [f64; 2]) -> Sim {
        let mut sim = hovering(World::flat(), 0., 0., 5., yaw);
        sim.set_profile(profile);
        sim.set_wind(false);
        sim.vel = [velocity[0], velocity[1], 0.];
        sim.engaged = true;
        sim
    }

    #[test]
    fn pulse_banks_against_ground_speed_then_levels_through_the_motors() {
        let center = SimInput::neutral();
        for profile in PROFILES {
            for (yaw, v) in [
                (0., [0.5, 0.]),
                (90., [0., 2.]),
                (180., [-3., -4.]),
                (317., [1., -2.]),
            ] {
                let mut sim = drifting(profile, yaw, v);
                let mut coasting = sim.clone();
                let start = (sim.vel, sim.pos, sim.quat, sim.shaft_hz());
                assert!(sim.request_brake());
                assert_eq!((sim.vel, sim.pos, sim.quat, sim.shaft_hz()), start);
                assert!(!sim.can_brake() && !sim.request_brake());
                let [roll, pitch] = sim.brake_angles(yaw, sim.wind());
                assert!(roll.hypot(pitch) <= MAX_TILT_DEG + 1e-9);
                sim.step(0.001, &center, &cfg());
                assert!(sim.horizontal_speed() > 0.99 * coasting.horizontal_speed());
                assert!(sim.roll.hypot(sim.pitch) < 0.1);
                sim.step(0.099, &center, &cfg());
                assert!(sim.roll * roll + sim.pitch * pitch > 0.);
                fly(&mut sim, 2.9, &center, &cfg());
                fly(&mut coasting, 3., &center, &cfg());
                let distance = |s: &Sim| s.pos[0].hypot(s.pos[1]);
                println!(
                    "{profile:?} yaw {yaw} v {v:?}: {:.3} m, {:.3} m/s; coast {:.3} m",
                    distance(&sim),
                    sim.horizontal_speed(),
                    distance(&coasting)
                );
                assert!(sim.phase == Phase::Flying && !sim.crashed());
                assert!(distance(&sim) < distance(&coasting) * 0.7);
                assert!(sim.horizontal_speed() < RELEASE_M_S);
                assert!(!sim.braking() && sim.pitch.hypot(sim.roll) < 0.5);
            }
        }
    }

    #[test]
    fn releasing_a_banked_turn_allows_braking_without_a_position_hold() {
        let center = SimInput::neutral();
        let right = SimInput::from_axes([0.4, 0., 0., 0.], 0.);
        for profile in PROFILES {
            let mut sim = drifting(profile, 48., [0.; 2]);
            fly(&mut sim, 1., &right, &cfg());
            assert!(sim.horizontal_speed() > 0.5 && !sim.request_brake());
            sim.step(0.02, &center, &cfg());
            assert!(sim.roll > 5. && sim.request_brake());
            let initial = sim.pos;
            let start = sim.time;
            while sim.braking() && sim.time - start < MAX_BRAKE_S {
                sim.step(0.01, &center, &cfg());
            }
            let travel = (sim.pos[0] - initial[0]).hypot(sim.pos[1] - initial[1]);
            assert!(sim.time - start < 2. && travel > 0.1);
            assert!(sim.horizontal_speed() < RELEASE_M_S);
            fly(&mut sim, 1., &center, &cfg());
            assert!(sim.roll.abs() < 0.5 && sim.horizontal_speed() < RELEASE_M_S);
        }
    }

    #[test]
    fn wind_can_move_the_whoop_again_after_the_pulse() {
        for profile in PROFILES {
            for velocity in [[2., 1.], [-2., -1.], [1., -2.]] {
                let mut sim = drifting(profile, 143., velocity);
                sim.set_wind(true);
                assert!(sim.request_brake());
                while sim.braking() && sim.time < MAX_BRAKE_S {
                    sim.step(0.01, &SimInput::neutral(), &cfg());
                }
                assert!(sim.time < MAX_BRAKE_S && sim.horizontal_speed() < 0.12);
                fly(&mut sim, 1.5, &SimInput::neutral(), &cfg());
                assert!(sim.horizontal_speed() > 0.3);
                assert!(sim.pitch.hypot(sim.roll) < 0.5 && !sim.braking());
            }
        }
    }

    #[test]
    fn pilot_keeps_throttle_and_yaw_and_either_lateral_axis_takes_over_immediately() {
        for profile in PROFILES {
            let mut sim = drifting(profile, 0., [2., 1.]);
            let gas = sim.meteor_level;
            assert!(sim.request_brake());
            let input = SimInput::from_axes([0., 0., 0.3, 0.4], 0.);
            fly(&mut sim, 0.2, &input, &cfg());
            assert!(sim.braking() && sim.yaw_rate > 10.);
            if profile == SimProfile::MeteorElrs {
                assert!(sim.meteor_level > gas);
            } else {
                assert!(sim.vel[2] > 0.);
            }
            for axes in [[0.01, 0., 0., 0.], [0., -0.01, 0., 0.]] {
                let mut actual = sim.clone();
                let mut expected = sim.clone();
                expected.cancel_brake();
                let input = SimInput::from_axes(axes, 0.);
                expected.step(0.05, &input, &cfg());
                actual.step(0.05, &input, &cfg());
                assert!(!actual.braking() && !actual.can_brake());
                assert_eq!(actual.quat, expected.quat);
                assert_eq!(actual.vel, expected.vel);
            }
        }
    }

    #[test]
    fn pulse_requires_active_flight_and_ends_on_lost_input_or_a_change_of_phase() {
        for profile in [SimProfile::Assisted, SimProfile::WhoopAcro] {
            assert!(!drifting(profile, 0., [1., 0.]).request_brake());
        }
        for profile in PROFILES {
            assert!(!drifting(profile, 0., [0., 0.]).request_brake());
            let mut sim = drifting(profile, 0., [1., 0.]);
            assert!(sim.request_brake());
            for cmd in [Command::Land, Command::ForceLand] {
                let mut landing = sim.clone();
                landing.command(cmd, &cfg());
                assert!(!landing.braking() && !landing.request_brake());
            }
            let mut low = sim.clone();
            low.soc = 2.;
            low.step(0.001, &SimInput::neutral(), &cfg());
            assert!(low.phase == Phase::ForceLanding && !low.braking());
            let mut lost = sim.clone();
            let invalid = SimInput::from_axes([0., 0., f64::NAN, 0.], 0.);
            lost.step(0.01, &invalid, &cfg());
            assert!(!lost.braking() && lost.horizontal_speed().is_finite());
            if profile == SimProfile::MeteorElrs {
                assert!(lost.meteor_locked && !lost.can_brake());
            }
            let mut crash = sim.clone();
            crash.pos[2] = 0.04;
            crash.vel[2] = -8.;
            crash.step(0.01, &SimInput::neutral(), &cfg());
            assert!(crash.crashed() && !crash.braking() && !crash.can_brake());
            sim.wait_for_input();
            assert!(!sim.braking() && !sim.request_brake());
            sim.reset_free_flight(true, false);
            assert!(!sim.request_brake());
        }
    }

    #[test]
    fn repeated_requests_cannot_extend_a_pulse() {
        let mut sim = drifting(SimProfile::MeteorElrs, 0., [4., 1.]);
        assert!(sim.request_brake());
        sim.time = MAX_BRAKE_S - 0.05;
        assert!(!sim.request_brake());
        sim.step(0.05, &SimInput::neutral(), &cfg());
        assert!(!sim.braking() && sim.can_brake());
        assert!(sim.request_brake());
        sim.set_profile(SimProfile::WhoopAngle);
        assert!(!sim.braking());
    }

    #[test]
    fn braking_cannot_restart_a_manual_throttle_cut_or_survive_wall_contact() {
        let mut sim = drifting(SimProfile::MeteorElrs, 0., [2., 0.]);
        sim.meteor_level = 0.01;
        assert!(sim.request_brake());
        sim.step(0.05, &SimInput::from_axes([0., 0., -1., 0.], 0.), &cfg());
        assert!(sim.meteor_locked && !sim.braking() && !sim.request_brake());
        for speed in [1., 6.] {
            let mut wall = drifting(SimProfile::WhoopAngle, 0., [0., -speed]);
            wall.workshop = true;
            wall.pos = [0., -4. + wall.hull_radius() + 0.0005, 1.];
            assert!(wall.request_brake());
            wall.step(0.001, &SimInput::neutral(), &cfg());
            assert!(wall.in_contact() && !wall.braking() && !wall.request_brake());
            assert_eq!(wall.crashed(), speed == 6.);
        }
    }
}
