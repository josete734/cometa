//! Compare rehearsals from one snapshot. No copy ever becomes the
//! active simulator, and the result is returned only to the requesting page.
use super::*;
use crate::autopilot::{Run, Source};
use crate::guide_replay::interpolate;
use cometa_core::demo_guide::{End, Guide, Sample, Task};
use serde_json::{json, Value};

fn distance(a: &Sample, b: &Sample) -> f64 {
    (a.drone[0] - b.drone[0]).hypot(a.drone[1] - b.drone[1])
}

pub(super) fn summary(guide: &Guide) -> Value {
    let samples = guide.samples();
    let length: f64 = samples.windows(2).map(|p| distance(&p[0], &p[1])).sum();
    let low = samples.iter().map(|s| s.height).reduce(f64::min);
    json!({
        "seconds": guide.elapsed(),
        "length": length,
        "low": low,
        "passes": guide.coverage(),
        "complete": guide.end() == Some(End::Complete),
        "result": crate::i18n::t(training::reason(guide.end()).0),
    })
}

/// Keep every change of slope, including a final partial step. Between two
/// samples each track is linear, so the largest separation is at a vertex.
/// Do not keep one aircraft stationary after its last valid observation.
pub(super) fn profile(calm: &[Sample], wind: &[Sample]) -> Option<Vec<[f64; 8]>> {
    let from = calm.first()?.t.max(wind.first()?.t);
    let until = calm.last()?.t.min(wind.last()?.t);
    let mut times: Vec<_> = calm
        .iter()
        .chain(wind)
        .map(|s| s.t)
        .filter(|&t| (from..=until).contains(&t))
        .collect();
    times.sort_unstable_by(f64::total_cmp);
    times.dedup();
    if times.is_empty() {
        return None;
    }
    let [east, north] = interpolate(calm, from)?.drone;
    times
        .into_iter()
        .map(|t| {
            let a = interpolate(calm, t)?;
            let b = interpolate(wind, t)?;
            // Only local offsets in metres, relative to one shared origin.
            let row = [
                t,
                distance(&a, &b),
                a.height,
                b.height,
                a.drone[0] - east,
                a.drone[1] - north,
                b.drone[0] - east,
                b.drone[1] - north,
            ];
            row.iter().all(|n| n.is_finite()).then_some(row)
        })
        .collect()
}

/// Copies are only flown from the chooser of a guided task, with nothing connected
/// or about to be, no exercise under way and no question waiting.
pub(super) fn allowed(app: &CometaApp) -> bool {
    app.page_shown() == Some("autopilot")
        && !app.maybe_flying()
        && app.bench.is_none()
        && app.confirm.is_none()
        && !app.prepared_lesson()
        && !app.guiding()
        && !app.reviewing_lesson()
        && !app.autopilot.drill
        && app.autopilot.draft.is_none()
        && matches!(app.lesson_source(), Source::Offline | Source::Simulator)
}

pub(super) fn compare(app: &CometaApp) -> Option<Value> {
    if !allowed(app) {
        return None;
    }
    let setup = app.autopilot.setup();
    let cfg = DemoState::sim_config(&app.settings);
    let mut wind = training::start(app);
    let mut calm = wind.clone();
    calm.set_wind(false);
    // Already blowing: keep what the aircraft has learnt of it, as the flight will.
    if !wind.wind_enabled() {
        wind.set_wind(true);
    }
    let a = Run::simulate(setup, calm, &cfg);
    let b = Run::simulate(setup, wind.clone(), &cfg);
    // Both sides of a latency comparison have the same gusts. Keep these
    // presets fixed here: the page cannot request arbitrary simulation work.
    let mut delays = Vec::new();
    for ticks in [15, 40] {
        let (ms, later) = Run::delayed(setup, wind.clone(), &cfg, ticks);
        delays.push(json!({
            "ms": ms,
            "outcome": summary(&later),
            "profile": profile(b.samples(), later.samples())?,
        }));
    }
    Some(json!({
        "orbit": setup.task == Task::Orbit,
        "calm": summary(&a),
        "wind": summary(&b),
        "profile": profile(a.samples(), b.samples())?,
        "delays": delays,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::interaction::{demo_app, isolated_app};

    fn sample(t: f64, x: f64) -> Sample {
        Sample {
            t,
            drone: [x, 0.],
            target: [0.; 2],
            height: 2. + x,
            air: [0.; 3],
            yaw: 0.,
        }
    }

    #[test]
    fn stops_at_the_earlier_observation_and_keeps_peaks_on_either_clock() {
        let a = [sample(0., 0.), sample(1., 3.), sample(2., 0.)];
        let b = [sample(0., 0.), sample(0.5, 6.), sample(1.5, 0.)];
        let rows = profile(&a, &b).unwrap();
        assert_eq!(
            rows,
            [
                [0., 0., 2., 2., 0., 0., 0., 0.],
                [0.5, 4.5, 3.5, 8., 1.5, 0., 6., 0.],
                [1., 0., 5., 5., 3., 0., 3., 0.],
                [1.5, 1.5, 3.5, 2., 1.5, 0., 0., 0.],
            ]
        );
        assert_eq!(profile(&a, &b[..1]), Some(vec![rows[0]]));
        assert!(profile(&[], &b).is_none());
        assert!(profile(&a, &[sample(3., 1.)]).is_none());
        assert!(profile(&a, &[sample(1., f64::NAN)]).is_none());
    }

    #[test]
    fn both_tracks_use_one_origin_and_keep_the_actual_gap() {
        let mut a = sample(1., -6.);
        let mut b = sample(1., -3.);
        a.drone[1] = -12.;
        b.drone[1] = -16.;
        let rows = profile(&[a], &[b]).unwrap();
        assert_eq!(rows[0][1], 5.);
        assert_eq!(rows[0][4..], [0., 0., 3., -4.]);
    }

    #[test]
    fn refuses_outside_the_chooser_and_with_a_link_in_progress() {
        let mut app = isolated_app();
        assert!(compare(&app).is_none());
        app.show_tab(Tab::Autopilot);
        app.autopilot.drill = true;
        assert!(compare(&app).is_none());
        app.autopilot.drill = false;
        app.banner_stage = "connecting".into();
        assert!(compare(&app).is_none());
        app.banner_stage = "idle".into();
        app.snapshot.stage = Stage::Live;
        assert!(compare(&app).is_none());
        assert!(app.demo.is_none() && app.dry);
    }

    #[test]
    fn every_task_can_be_compared_repeatedly_without_starting_a_lesson() {
        let mut app = isolated_app();
        app.show_tab(Tab::Autopilot);
        for (task, _) in training::TASKS {
            app.autopilot.task = task;
            let result = compare(&app).unwrap();
            assert_eq!(result["orbit"], task == Task::Orbit);
            assert_eq!(result, compare(&app).unwrap());
            let profile = result["profile"].as_array().unwrap();
            assert_eq!(profile[0][1], 0.);
            let delays = result["delays"].as_array().unwrap();
            assert_eq!(delays.len(), 2);
            for (delay, ms) in delays.iter().zip([150, 400]) {
                assert_eq!(delay["ms"], ms);
                let samples = delay["profile"].as_array().unwrap();
                assert_eq!(samples[0][1], 0.);
                assert!(samples.len() <= 902);
                let t = samples.last().unwrap()[0].as_f64().unwrap();
                assert!(t <= result["wind"]["seconds"].as_f64().unwrap());
                assert!(t <= delay["outcome"]["seconds"].as_f64().unwrap());
                // The baseline is the windy copy for both delays. The
                // original wind experiment must give that identical path.
                for pair in samples.iter().take(10) {
                    let same = profile.iter().find(|p| p[0] == pair[0]).unwrap();
                    assert_eq!(
                        (pair[4].clone(), pair[5].clone()),
                        (same[6].clone(), same[7].clone())
                    );
                    assert_eq!(pair[2], same[3]);
                }
            }
            assert!(
                profile.iter().any(|r| r[1].as_f64().unwrap() > 0.001),
                "{task:?}"
            );
            let last = profile.last().unwrap()[0].as_f64().unwrap();
            for key in ["calm", "wind"] {
                assert!(last <= result[key]["seconds"].as_f64().unwrap());
                assert!(result[key]["low"].is_number() && result[key]["result"].is_string());
            }
            assert!(app.demo.is_none() && app.dry && !app.has_lesson());
            assert!(app.autopilot.rehearsed.is_none());
        }
    }

    #[test]
    fn delayed_controls_are_neutral_until_the_exact_delay_and_never_advance_the_target_clock() {
        use cometa_core::demo_sim::SimInput;
        let mut app = isolated_app();
        app.autopilot.task = Task::Orbit;
        let cfg = DemoState::sim_config(&app.settings);
        let mut sim = training::start(&app);
        sim.set_wind(true);
        let setup = app.autopilot.setup();
        let normal = Run::simulate(setup, sim.clone(), &cfg);
        let (ms, zero) = Run::delayed(setup, sim.clone(), &cfg, 0);
        assert_eq!(ms, 0);
        assert_eq!(normal.elapsed(), zero.elapsed());
        assert!(normal
            .samples()
            .iter()
            .zip(zero.samples())
            .all(|(a, b)| a.drone == b.drone));
        let (ms, late) = Run::delayed(setup, sim.clone(), &cfg, 40);
        assert_eq!(ms, 400);
        // Its air does not wait for the first command to arrive.
        let mut first = SimInput::neutral();
        first.yaw = 1.;
        sim.wake(&first);
        for i in 1..=50 {
            sim.step(0.01, &SimInput::neutral(), &cfg);
            if i % 10 == 0 {
                let at = i as f64 / 100.;
                let row = interpolate(late.samples(), at).unwrap();
                let pose = sim.pose();
                let gap = (pose.e - row.drone[0]).hypot(pose.n - row.drone[1]);
                if i <= 40 {
                    assert!(gap < 1e-8, "motion at {at}s: {gap}");
                } else {
                    assert!(gap > 1e-4, "no response after {at}s");
                }
            }
        }
        assert!(!app.has_lesson() && app.demo.is_none());
    }

    #[test]
    fn a_running_simulator_keeps_its_pose_and_wind() {
        let (mut app, dir) = demo_app("wind-trial");
        app.show_tab(Tab::Autopilot);
        for on in [true, false] {
            let sim = &mut app.demo.as_mut().unwrap().sim;
            sim.hover_at_home();
            sim.set_wind(on);
            let p = sim.pose();
            let result = compare(&app).unwrap();
            let sim = &app.demo.as_ref().unwrap().sim;
            let q = sim.pose();
            assert_eq!([p.e, p.n, p.up, p.yaw], [q.e, q.n, q.up, q.yaw]);
            assert_eq!(sim.wind_enabled(), on);
            assert_eq!(result["profile"][0][2], p.up - p.ground);
            assert!(!app.prepared_lesson() && !app.guiding() && !app.has_lesson());
        }
        drop(app);
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn a_workshop_preview_uses_the_clearing_without_switching_scenes() {
        let (mut app, dir) = demo_app("wind-workshop");
        app.change_workshop(true);
        app.show_tab(Tab::Autopilot);
        assert!(app.demo.as_ref().unwrap().sim.workshop());
        let before = app.demo.as_ref().unwrap().sim.pose();
        let result = compare(&app).unwrap();
        assert!(result["profile"].as_array().unwrap().len() > 1);
        let after = app.demo.as_ref().unwrap().sim.pose();
        assert_eq!(
            [before.e, before.n, before.up],
            [after.e, after.n, after.up]
        );
        assert!(app.demo_workshop && app.demo.as_ref().unwrap().sim.workshop());
        assert!(!app.prepared_lesson() && !app.guiding());
        drop(app);
        std::fs::remove_dir_all(dir).ok();
    }
}
