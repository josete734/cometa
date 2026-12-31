//! Headless app-level fault combinations, independent of flight drivers.
use super::*;
use cometa_core::sticks::NullSticks;

#[test]
fn fresh_picture_cannot_mask_expired_simulator_telemetry() {
    let (mut app, _) = demo_app("lesson-stale-telemetry");
    for age in [
        None,
        Some(30.),
        Some(f64::NAN),
        Some(-0.1),
        Some(f64::INFINITY),
    ] {
        app.prepare_lesson(Task::Follow);
        advance(&mut app);
        app.start_lesson();
        assert!(app.guiding());
        app.demo.as_mut().unwrap().snapshot.osd_age_s = age;
        advance(&mut app);
        assert!(
            !app.guiding() && app.has_lesson(),
            "new image, invalid telemetry age={age:?}"
        );
        app.prepare_lesson(Task::Search);
        assert!(!app.prepared_lesson(), "invalid age accepted: {age:?}");
        app.demo.as_mut().unwrap().snapshot.osd_age_s = Some(0.);
        advance(&mut app);
        assert!(!app.guiding());
    }
}

#[test]
fn future_frame_cannot_keep_a_rehearsal_alive() {
    let (mut app, _) = demo_app("lesson-future-frame");
    app.prepare_lesson(Task::Watch);
    advance(&mut app);
    app.start_lesson();
    assert!(app.guiding());
    app.last_frame_at = Some(Instant::now() + Duration::from_secs(30));
    let now = app.demo.as_ref().unwrap().sim_at + Duration::from_millis(50);
    app.tick_demo_at(now);
    assert!(!app.guiding() && app.has_lesson(), "future image");
    advance(&mut app);
    assert!(!app.guiding());
}

// Every nonempty subset of ten interruptions, for every guided exercise
// and clock interval. Every seed is independent of the preceding flight.
#[test]
fn combined_app_interruptions_never_rearm_or_rewrite_the_trace() {
    use crate::app::training::TASKS;

    const MASKS: usize = (1 << 10) - 1;
    const INTERVALS: [u64; 6] = [0, 5, 50, 175, 500, 1300];
    let record = |app: &CometaApp| {
        let guide = app.demo.as_ref()?.lesson.guide()?;
        Some((guide.end()?, guide.elapsed(), guide.samples().len()))
    };
    let (mut app, dir) = demo_app("lesson-combined");
    app.controller.gamepad = Arc::new(NullSticks);
    let mut failures = Vec::new();
    for seed in 0..MASKS * TASKS.len() * INTERVALS.len() {
        let mask = seed % MASKS + 1;
        let task = TASKS[seed / MASKS % TASKS.len()].0;
        let jitter = INTERVALS[seed / (MASKS * TASKS.len())];
        app.restart_demo(false);
        app.prepare_lesson(task);
        advance(&mut app);
        app.start_lesson();
        assert!(app.guiding(), "invalid precondition seed={seed}");
        for _ in 0..=((seed as u32).wrapping_mul(2_654_435_761) >> 30) {
            advance(&mut app);
        }
        assert!(app.guiding(), "stopped before fault seed={seed}");
        app.keys.focused = mask & 1 == 0;
        if mask & 2 != 0 {
            app.apply_pad_reading(Some(pad_reading(Some(1), 0., XINPUT_A)), false);
        }
        if mask & 4 != 0 {
            app.last_frame_at = Some(Instant::now() - Duration::from_secs(2));
        }
        let home = app.demo.as_ref().unwrap().snapshot.home;
        if mask & 512 != 0 {
            app.demo
                .as_mut()
                .unwrap()
                .snapshot
                .home
                .as_mut()
                .unwrap()
                .homepoint_set = false;
        }
        if mask & 8 != 0 {
            app.demo.as_mut().unwrap().snapshot.home = None;
        }
        if mask & 16 != 0 {
            app.key_axes[2] = 0.7;
        }
        app.demo_paused = mask & 32 != 0;
        app.menu_open = mask & 64 != 0;
        let demo = app.demo.as_mut().unwrap();
        if mask & 128 != 0 {
            demo.snapshot.osd_age_s = Some(30.);
        }
        let now = if mask & 256 != 0 {
            demo.sim_at - Duration::from_millis(jitter + 1)
        } else {
            demo.sim_at + Duration::from_millis(jitter)
        };
        app.tick_demo_at(now);
        let stopped = !app.guiding() && app.has_lesson() && !app.prepared_lesson();
        let saved = record(&app);

        app.keys.focused = true;
        app.menu_open = false;
        app.demo_paused = false;
        app.key_axes = [0.; 5];
        app.demo.as_mut().unwrap().snapshot.home = home;
        app.demo.as_mut().unwrap().snapshot.osd_age_s = Some(0.);
        if mask & 2 != 0 {
            app.apply_pad_reading(None, false);
        }
        advance(&mut app);
        advance(&mut app);
        // Replay an old confirmation after all sources recovered.
        key(&mut app, Key::Enter);
        advance(&mut app);
        if !stopped
            || saved.is_none()
            || record(&app) != saved
            || app.guiding()
            || app.prepared_lesson()
            || !app.has_lesson()
            || app.controller.shared().is_some()
        {
            failures.push((seed, mask, task, jitter, saved, record(&app)));
            if failures.len() >= 10 {
                break;
            }
        }
    }
    drop(app);
    let _ = std::fs::remove_dir_all(dir);
    assert!(
        failures.is_empty(),
        "seed,mask,task,dt_ms,before,after: {failures:?}"
    );
}

/// The exercise the drone is flying in this very moment.
fn flying(app: &CometaApp) -> Option<Task> {
    let guide = app.demo.as_ref()?.lesson.guide()?;
    guide.end().is_none().then(|| guide.task())
}

#[test]
fn dropping_one_simulator_cannot_carry_its_pending_start_or_replay_into_another() {
    let (mut first, dir) = demo_app("lesson-drop");
    let (mut other, other_dir) = demo_app("lesson-independent");
    other.prepare_lesson(Task::Watch);
    advance(&mut other);
    other.start_lesson();
    assert_eq!(flying(&other), Some(Task::Watch));
    let other_pose = other.demo.as_ref().unwrap().sim.pose();
    first.prepare_lesson(Task::Follow);
    advance(&mut first);
    first.start_lesson();
    advance(&mut first);
    assert_eq!(flying(&first), Some(Task::Follow));
    first.stop_lesson(LessonEnd::Manual);
    first.prepare_lesson(Task::Search);
    assert!(first.has_lesson() && first.prepared_lesson());
    // Drop without sending F9, then recreate the app with the same settings.
    drop(first);
    let (mut fresh, same_dir) = demo_app("lesson-drop");
    assert_eq!(dir, same_dir);
    key(&mut fresh, Key::Enter);
    advance(&mut fresh);
    assert!(!fresh.guiding() && !fresh.prepared_lesson() && !fresh.has_lesson());
    assert!(fresh.controller.shared().is_none() && other.controller.shared().is_none());
    fresh.prepare_lesson(Task::Search);
    advance(&mut fresh);
    fresh.start_lesson();
    assert!(fresh.guiding());
    drop(fresh);
    let (mut reopened, _) = demo_app("lesson-drop");
    key(&mut reopened, Key::Enter);
    advance(&mut reopened);
    assert!(!reopened.guiding() && !reopened.prepared_lesson() && !reopened.has_lesson());
    assert!(reopened.controller.shared().is_none());
    assert_eq!(
        other.demo.as_ref().unwrap().sim.pose().time,
        other_pose.time
    );
    advance(&mut other);
    assert_eq!(flying(&other), Some(Task::Watch));
    drop((reopened, other));
    for d in [dir, other_dir] {
        let _ = std::fs::remove_dir_all(d);
    }
}
