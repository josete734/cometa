//! Local practice only. No raw controller events, aircraft link or command replay.
use super::{CometaApp, DemoState, Sim, SimConfig, SimInput};
use serde_json::{json, Value};
use std::collections::VecDeque;

#[derive(Default)]
pub(super) struct History {
    frames: VecDeque<Sim>,
    ticks: usize,
}

impl History {
    /// At the demo's fixed 100 Hz, keep a maximum of 30 states, 100 ms apart.
    /// Freeze before the fall so that time spent at a crash cannot displace them.
    pub(super) fn remember(&mut self, sim: &Sim) {
        if !sim.hover_active() {
            return;
        }
        if self.ticks.is_multiple_of(10) {
            if self.frames.len() == 30 {
                self.frames.pop_front();
                self.ticks -= 10;
            }
            self.frames.push_back(sim.clone());
        }
        self.ticks += 1;
    }

    pub(super) fn seconds(&self) -> f64 {
        // Avoid offering a reset until a full second has been sampled.
        if self.ticks < 100 {
            0.
        } else {
            self.ticks as f64 / 100.
        }
    }
}

impl CometaApp {
    pub(super) fn rewind_hover(&mut self) {
        let Some(d) = self.demo.as_mut() else { return };
        if !(self.demo_paused || d.sim.crashed())
            || self.bench.is_some()
            || !d.free_brake_profile()
            || d.sim.hover_reading().is_none()
            || d.hover_history.seconds() == 0.
        {
            return;
        }
        let Some(mut past) = d.hover_history.frames.pop_front() else {
            return;
        };
        // Camera and control preferences are choices made outside the timeline.
        past.set_whoop_cam_tilt(d.sim.whoop_cam_tilt());
        past.set_whoop_fov(d.sim.whoop_fov());
        past.meteor_soft_gas = d.sim.meteor_soft_gas;
        past.meteor_angle_curve = d.sim.meteor_angle_curve;
        if past.wind_enabled() != d.sim.wind_enabled() {
            past.set_wind(d.sim.wind_enabled());
        }
        past.cancel_brake();
        d.sim = past;
        d.thumbs = Default::default();
        d.sim
            .write(&mut d.snapshot, &DemoState::sim_config(&self.settings));
        d.cut();
        self.visual.clear();
        self.renderer.cut();
        self.toasts.retain(|toast| !toast.flight);
        self.trace = Default::default();
        self.snapshot = d.snapshot.clone();
        self.demo_paused = true;
        self.sticks_hold = true;
    }
}

/// One explicit request while paused. Use the same physical state and model
/// as free flight, including rotor inertia, battery sag, wind and ground load.
pub(super) fn compare(sim: &Sim, cfg: &SimConfig, lateral: bool) -> Value {
    if !sim.hover_active() || sim.braking() {
        return Value::Null;
    }
    let Some(initial) = sim.hover_reading() else {
        return Value::Null;
    };
    let heading = sim.pose().yaw;
    let (position, speed) = if lateral {
        (initial.offset[0], initial.velocity[0])
    } else {
        (initial.height_error, initial.climb)
    };
    let project = |pulse, ticks: u32| {
        let mut copy = sim.clone();
        let axes = if lateral {
            [pulse, 0., 0., 0.]
        } else {
            [0., 0., pulse, 0.]
        };
        let stick = SimInput::from_axes(axes, 0.);
        let neutral = SimInput::neutral();
        let mut path = Vec::with_capacity(11);
        let mut stopped = false;
        let mut touchdown = false;
        let mut arrest = None;
        // A gentle touchdown need not count as an impact. Allow a branch
        // starting on the pad to lift off, but stop at the first return.
        let above_pad = |s: &Sim| {
            let p = s.pose();
            p.up > p.ground + 0.002
        };
        let mut lifted = above_pad(sim);
        for tick in 0..=100 {
            if tick > 0 {
                copy.step(0.01, if tick <= ticks { &stick } else { &neutral }, cfg);
                let above = above_pad(&copy);
                touchdown = lifted && !above;
                stopped = !copy.hover_active() || copy.in_contact() || touchdown;
                lifted |= above;
            }
            let Some(sample) = copy.hover_reading_at(heading) else {
                break;
            };
            let (at, velocity) = if lateral {
                (sample.offset[0], sample.velocity[0])
            } else {
                (sample.height_error, sample.climb)
            };
            // Record the first reversal of an existing drift or descent.
            // A collision also zeros velocity. It is never a recovery.
            if !stopped
                && arrest.is_none()
                && (lateral || speed < 0.)
                && speed.abs() > 0.005
                && speed * velocity <= 0.
            {
                arrest = Some((tick, at - position));
            }
            if tick % 10 == 0 || stopped {
                let offset = sample.offset;
                path.push(json!([
                    tick,
                    at,
                    velocity,
                    if lateral {
                        sample.height_error - initial.height_error
                    } else {
                        sample.gas
                    },
                    offset[0].hypot(offset[1])
                ]));
            }
            if stopped {
                break;
            }
        }
        json!({"path":path,"stopped":stopped,"touchdown":touchdown,"arrest":arrest})
    };
    // A single, bounded request. Switching duration in the chart is local
    // and the unchanged released-stick trajectory is computed only once.
    let amplitude = if lateral { 0.2 } else { 0.5 };
    let released = project(0., 0);
    json!([20, 40, 60].map(|ticks| json!({
        "ticks": ticks,
        "branches": [project(-amplitude, ticks), released, project(amplitude, ticks)]
    })))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::interaction::isolated_app;
    use cometa_core::demo_sim::SimProfile;

    fn start() -> CometaApp {
        let mut app = isolated_app();
        app.toggle_demo();
        app.set_demo_profile(SimProfile::MeteorElrs);
        app.restart_demo(false);
        let d = app.demo.as_mut().unwrap();
        d.sim.set_wind(false);
        d.sim.start_hover(8, -4);
        d.sim.wake(&SimInput::from_axes([0., 0., 0.2, 0.], 0.));
        app
    }

    #[test]
    fn rewind_is_bounded_paused_and_restores_the_complete_model() {
        let mut app = start();
        let cfg = DemoState::sim_config(&app.settings);
        let d = app.demo.as_mut().unwrap();
        let mut saved = None;
        for tick in 0..510 {
            if tick == 210 {
                saved = Some(d.sim.clone())
            }
            d.hover_history.remember(&d.sim);
            d.sim.step(0.01, &SimInput::neutral(), &cfg);
        }
        let mut saved = saved.unwrap();
        assert_eq!(d.hover_history.seconds(), 3.);
        assert_eq!(d.hover_history.frames.len(), 30);
        let now = d.sim.pose();
        app.rewind_hover();
        assert_eq!(app.demo.as_ref().unwrap().sim.pose(), now);
        app.demo_paused = true;
        app.rewind_hover();
        assert!(app.demo_paused && app.sticks_hold);
        let d = app.demo.as_mut().unwrap();
        assert_eq!(d.hover_history.seconds(), 0.);
        assert_eq!(d.sim.pose(), saved.pose());
        assert_eq!(d.sim.battery_state(), saved.battery_state());
        assert_eq!(
            d.sim.hover_reading().unwrap().rpm,
            saved.hover_reading().unwrap().rpm
        );
        for _ in 0..100 {
            let up = SimInput::from_axes([0., 0., 0.5, 0.], 0.);
            d.sim.step(0.01, &up, &cfg);
            saved.step(0.01, &up, &cfg);
            d.hover_history.remember(&d.sim);
        }
        assert_eq!(d.sim.pose(), saved.pose());
        assert_eq!(d.hover_history.seconds(), 1.);
        app.restart_demo(false);
        app.demo_paused = true;
        app.rewind_hover();
        let d = app.demo.as_ref().unwrap();
        assert!(d.sim.hover_reading().is_none());
        assert_eq!(d.hover_history.seconds(), 0.);
    }

    #[test]
    fn descent_recovery_is_measured_before_rounding_the_plot_samples() {
        let mut app = start();
        let cfg = DemoState::sim_config(&app.settings);
        let d = app.demo.as_mut().unwrap();
        let axis = |gas| SimInput::from_axes([0., 0., gas, 0.], 0.);
        for _ in 0..10 {
            d.sim.step(0.01, &axis(-0.5), &cfg);
        }
        for _ in 0..8 {
            d.sim.step(0.01, &axis(0.), &cfg);
        }
        let start = d.sim.hover_reading().unwrap();
        assert!(start.climb < -0.02);
        let result = &compare(&d.sim, &cfg, false)[0]["branches"];
        assert!(result[1]["arrest"].is_null());
        for tick in 1..=100 {
            d.sim
                .step(0.01, &axis(if tick <= 20 { 0.5 } else { 0. }), &cfg);
            let now = d.sim.hover_reading().unwrap();
            if now.climb >= 0. {
                assert!(now.height_error < start.height_error);
                assert_eq!(
                    result[2]["arrest"],
                    json!([tick, now.height_error - start.height_error])
                );
                return;
            }
        }
        panic!("no reversal in the upward trial");
    }

    #[test]
    fn lateral_trials_follow_the_same_model_without_moving_the_paused_aircraft() {
        let mut app = start();
        let cfg = DemoState::sim_config(&app.settings);
        let sim = &mut app.demo.as_mut().unwrap().sim;
        for _ in 0..30 {
            sim.step(0.01, &SimInput::from_axes([0.1, 0., 0., 0.3], 0.), &cfg);
        }
        let base = sim.pose();
        let initial = sim.hover_reading().unwrap();
        let groups = compare(sim, &cfg, true);
        let mut reversed = false;
        for (i, ticks) in [20, 40, 60].into_iter().enumerate() {
            let b = &groups[i]["branches"];
            assert_eq!(groups[i]["ticks"], ticks);
            assert_eq!(b[1], groups[0]["branches"][1]);
            assert_eq!(b[0]["path"][0], b[2]["path"][0]);
            for (j, roll) in [-0.2, 0., 0.2].into_iter().enumerate() {
                let mut copy = sim.clone();
                let mut reversal = None;
                for tick in 1..=100 {
                    let x = if tick <= ticks { roll } else { 0. };
                    copy.step(0.01, &SimInput::from_axes([x, 0., 0., 0.], 0.), &cfg);
                    let obs = copy.hover_reading_at(base.yaw).unwrap();
                    if reversal.is_none() && obs.velocity[0] * initial.velocity[0] <= 0. {
                        reversal = Some((tick, obs.offset[0] - initial.offset[0]));
                    }
                    if tick % 10 == 0 {
                        let p = &b[j]["path"][tick / 10];
                        assert_eq!(p[1], obs.offset[0]);
                        assert_eq!(p[2], obs.velocity[0]);
                        assert_eq!(p[3], obs.height_error - initial.height_error);
                    }
                }
                assert_eq!(b[j]["arrest"], json!(reversal));
                reversed |= reversal.is_some();
            }
        }
        assert!(reversed);
        assert_eq!(sim.pose().time, base.time);
        assert_eq!(sim.hover_reading().unwrap().offset, initial.offset);
    }

    #[test]
    fn longer_pulses_share_the_pause_and_keep_the_same_release_reference() {
        let mut app = start();
        let cfg = DemoState::sim_config(&app.settings);
        let d = app.demo.as_mut().unwrap();
        d.sim.meteor_soft_gas = true;
        for _ in 0..20 {
            d.sim
                .step(0.01, &SimInput::from_axes([0., 0., -0.5, 0.], 0.), &cfg);
        }
        for _ in 0..8 {
            d.sim.step(0.01, &SimInput::neutral(), &cfg);
        }
        let groups = compare(&d.sim, &cfg, false);
        let short = &groups[0]["branches"];
        for (i, ticks) in [20, 40, 60].into_iter().enumerate() {
            assert_eq!(groups[i]["ticks"], ticks);
            let b = &groups[i]["branches"];
            assert_eq!(b[1], short[1]);
            assert_eq!(b[0]["path"][2], short[0]["path"][2]);
            assert_eq!(b[2]["path"][2], short[2]["path"][2]);
            if i > 0 {
                let prior = &groups[i - 1]["branches"];
                for (idx, sign) in [(0, -1.), (2, 1.)] {
                    let gas = |a: &Value| a[idx]["path"][10][3].as_f64().unwrap();
                    assert!(sign * (gas(b) - gas(prior)) > 0.);
                }
            }
        }
        assert!(short[2]["arrest"].is_null());
        assert!(groups[2]["branches"][2]["arrest"].is_array());
    }

    #[test]
    fn descent_stops_the_projection_at_touchdown() {
        let mut app = start();
        let cfg = DemoState::sim_config(&app.settings);
        let d = app.demo.as_mut().unwrap();
        let down = SimInput::from_axes([0., 0., -0.8, 0.], 0.);
        for _ in 0..200 {
            let p = d.sim.pose();
            if p.up - p.ground < 0.6 {
                break;
            }
            d.sim.step(0.01, &down, &cfg);
        }
        let result = &compare(&d.sim, &cfg, false)[0]["branches"];
        for branch in result.as_array().unwrap() {
            assert_eq!(branch["stopped"], true);
            assert!(branch["arrest"].is_null());
            let path = branch["path"].as_array().unwrap();
            assert!(path.last().unwrap()[0].as_u64().unwrap() < 100);
            assert!(path.len() >= 2);
        }
    }

    #[test]
    fn comparison_never_changes_the_live_exercise_and_matches_released_sticks() {
        let mut app = start();
        let cfg = DemoState::sim_config(&app.settings);
        let d = app.demo.as_mut().unwrap();
        for _ in 0..20 {
            d.sim
                .step(0.01, &SimInput::from_axes([0., 0., -0.5, 0.], 0.), &cfg);
        }
        let pose = d.sim.pose();
        let pack = d.sim.battery_state();
        let result = &compare(&d.sim, &cfg, false)[0]["branches"];
        assert_eq!(d.sim.pose(), pose);
        assert_eq!(d.sim.battery_state(), pack);
        let mut previous = f64::NEG_INFINITY;
        for branch in result.as_array().unwrap() {
            assert_eq!(branch["stopped"], false);
            let path = branch["path"].as_array().unwrap();
            assert_eq!(path.len(), 11);
            let last = path[10][1].as_f64().unwrap();
            assert!(last > previous);
            previous = last;
        }
        for _ in 0..100 {
            d.sim.step(0.01, &SimInput::neutral(), &cfg);
        }
        let expected = d.sim.hover_reading().unwrap();
        assert_eq!(result[1]["path"][10][1], expected.height_error);
        assert_eq!(result[1]["path"][10][2], expected.climb);
        d.sim.end_hover();
        assert!(compare(&d.sim, &cfg, false).is_null());
    }
}
