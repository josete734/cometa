use super::*;
use crate::autopilot::{Observation, Source};
use cometa_core::demo_guide::Task;
use cometa_core::demo_sim::SimProfile;

fn advance(app: &mut CometaApp) {
    app.note_frame(960, 600, Instant::now());
    let now = app.demo.as_ref().unwrap().sim_at + Duration::from_millis(50);
    app.tick_demo_at(now);
}

#[test]
fn rehearsal_requires_two_distinct_actions_and_never_uses_a_live_session() {
    let (mut app, _) = demo_app("lesson-isolated");
    key(&mut app, Key::F9);
    assert!(app.demo.is_none());
    app.snapshot.stage = Stage::Live;
    app.prepare_lesson(Task::Follow);
    assert!(app.demo.is_none());
    app.snapshot.stage = Stage::Idle;
    app.auto_connect = Some(AutoConnect::Udp);
    app.prepare_lesson(Task::Follow);
    assert!(app.demo.is_none());
    app.auto_connect = None;
    key(&mut app, Key::F10);
    assert_eq!(app.menu_tab, Tab::Autopilot);
    assert!(!app.guiding());
    app.prepare_lesson(Task::Follow);
    assert!(app.prepared_lesson() && !app.guiding() && !app.menu_open);
    advance(&mut app);
    assert!(!app.guiding());
    key(&mut app, Key::Enter);
    assert!(app.guiding());
    assert!(app.controller.shared().is_none());
    let start = app.demo.as_ref().unwrap().virtual_pilot().unwrap();
    for _ in 0..40 {
        advance(&mut app);
    }
    assert_ne!(app.demo.as_ref().unwrap().virtual_pilot(), Some(start));
    assert!(app.controller.shared().is_none());
    app.stop_lesson(LessonEnd::Lost);
    assert!(app.demo.as_ref().unwrap().reference_lost());
    key(&mut app, Key::F4);
    assert!(app.reviewing_lesson() && app.menu_open && app.menu_tab == Tab::Autopilot);
    let at = app.demo.as_ref().unwrap().sim.pose().time;
    advance(&mut app);
    assert_eq!(at, app.demo.as_ref().unwrap().sim.pose().time);
    key(&mut app, Key::Escape);
    key(&mut app, Key::Enter);
    assert!(!app.guiding());
    key(&mut app, Key::F9);
    assert!(!app.has_lesson() && app.demo.is_none());
    assert!(app.dry && app.controller.shared().is_none());
}

#[test]
fn interruptions_are_terminal_and_focus_cancels_the_second_step() {
    let (mut app, _) = demo_app("lesson-focus");
    for task in [Task::Follow, Task::Watch, Task::Search, Task::Orbit] {
        app.prepare_lesson(task);
        app.keys.focused = false;
        advance(&mut app);
        app.keys.focused = true;
        advance(&mut app);
        app.start_lesson();
        assert!(!app.guiding() && !app.prepared_lesson());
        app.prepare_lesson(task);
        advance(&mut app);
        app.start_lesson();
        assert!(app.guiding());
        app.key_axes[2] = 0.7;
        advance(&mut app);
        assert!(!app.guiding() && app.has_lesson());
        app.key_axes = [0.; 5];
        advance(&mut app);
        assert!(!app.guiding());
        app.prepare_lesson(task);
        advance(&mut app);
        app.start_lesson();
        key(&mut app, Key::Space);
        assert!(!app.guiding());
        app.prepare_lesson(task);
        advance(&mut app);
        app.start_lesson();
        key(&mut app, Key::F10);
        advance(&mut app);
        assert!(app.menu_open && !app.guiding());
        key(&mut app, Key::Escape);
        app.restart_demo(false);
        assert!(!app.has_lesson());
    }
}

#[test]
fn profile_change_dry_and_unplug_block_reactivation() {
    let (mut app, _) = demo_app("lesson-pad");
    app.set_demo_profile(SimProfile::WhoopAngle);
    app.prepare_lesson(Task::Watch);
    assert!(!app.prepared_lesson());
    app.set_demo_profile(SimProfile::Assisted);
    app.restart_demo(false);
    app.set_dry(true);
    app.prepare_lesson(Task::Follow);
    assert!(!app.prepared_lesson());
    app.set_dry(false);
    app.apply_pad_reading(Some(pad_reading(Some(0), 0., 0)), false);
    advance(&mut app);
    app.prepare_lesson(Task::Search);
    advance(&mut app);
    app.apply_pad_reading(Some(pad_reading(Some(0), 0., XINPUT_A)), false);
    assert!(app.guiding());
    app.apply_pad_reading(None, false);
    assert!(!app.guiding());
    app.apply_pad_reading(Some(pad_reading(Some(1), 0., XINPUT_A)), false);
    advance(&mut app);
    assert!(!app.guiding());
    app.restart_demo(true);
    app.prepare_lesson(Task::Follow);
    assert!(!app.prepared_lesson());
}

#[test]
fn connected_equipment_is_only_observed_and_never_starts_an_exercise() {
    let (mut app, _) = demo_app("lesson-observe");
    key(&mut app, Key::F9);
    app.snapshot.stage = Stage::Live;
    assert!(matches!(
        app.lesson_source(),
        Source::Connected {
            frame: false,
            position: false,
            ..
        }
    ));
    app.prepare_lesson(Task::Follow);
    assert!(app.demo.is_none() && app.dry && !app.has_lesson());
}

#[test]
fn the_viewer_must_be_live_and_a_stale_frame_ends_the_lesson() {
    let (mut app, _) = demo_app("lesson-stale");
    app.prepare_lesson(Task::Follow);
    advance(&mut app);
    app.last_frame_at = Some(Instant::now() - Duration::from_secs(2));
    key(&mut app, Key::Enter);
    assert!(app.prepared_lesson() && !app.guiding());
    advance(&mut app);
    assert!(!app.guiding());
    key(&mut app, Key::Enter);
    assert!(app.guiding());
    advance(&mut app);
    app.last_frame_at = Some(Instant::now() - Duration::from_secs(2));
    let now = app.demo.as_ref().unwrap().sim_at + Duration::from_millis(50);
    app.tick_demo_at(now);
    assert!(!app.guiding() && app.has_lesson());
    assert!(app.demo.as_ref().unwrap().virtual_pilot().is_none());
    advance(&mut app);
    assert!(!app.guiding());
    app.prepare_lesson(Task::Follow);
    advance(&mut app);
    app.start_lesson();
    advance(&mut app);
    let at = app.demo.as_ref().unwrap().virtual_pilot().unwrap();
    app.stop_lesson(LessonEnd::Manual);
    advance(&mut app);
    assert_eq!(app.demo.as_ref().unwrap().virtual_pilot(), Some(at));
}

#[test]
fn a_home_point_that_is_not_fixed_yet_neither_starts_nor_keeps_an_exercise() {
    let (mut app, dir) = demo_app("lesson-home-point");
    let fix = |app: &mut CometaApp, set: bool| {
        let demo = app.demo.as_mut().unwrap();
        demo.snapshot.home.as_mut().unwrap().homepoint_set = set;
    };
    for task in [Task::Follow, Task::Watch, Task::Search, Task::Orbit] {
        fix(&mut app, false);
        app.prepare_lesson(task);
        assert!(!app.prepared_lesson(), "{task:?}");
        fix(&mut app, true);
        app.prepare_lesson(task);
        advance(&mut app);
        fix(&mut app, false);
        app.start_lesson();
        assert!(!app.guiding(), "{task:?}");
        fix(&mut app, true);
        app.prepare_lesson(task);
        advance(&mut app);
        app.start_lesson();
        assert!(app.guiding(), "{task:?}");
        fix(&mut app, false);
        advance(&mut app);
        assert!(!app.guiding() && app.has_lesson(), "{task:?}");
        fix(&mut app, true);
        advance(&mut app);
        assert!(!app.guiding() && !app.prepared_lesson(), "{task:?}");
    }
    drop(app);
    let _ = std::fs::remove_dir_all(dir);
}

/// One frame with the stick pushed: from there on the minute is running.
fn nudge(app: &mut CometaApp) {
    app.key_axes[2] = 0.7;
    advance(app);
    app.key_axes = [0.; 5];
    advance(app);
}

#[test]
fn the_manual_exercise_never_scores_a_flight_the_pilot_does_not_make() {
    type Take = (&'static str, fn(&mut CometaApp));
    let (mut app, dir) = demo_app("lesson-automatic");
    let pilots = app.settings.batt_land_soc;
    let takes: [Take; 4] = [
        ("home", |app| assert!(app.sim_command(SimCommand::GoHome))),
        ("land", |app| assert!(app.sim_command(SimCommand::Land))),
        ("battery", |app| app.settings.batt_land_soc = 100),
        ("clearing", CometaApp::return_to_clearing),
    ];
    for (what, take) in takes {
        app.settings.batt_land_soc = pilots;
        app.restart_demo(false);
        advance(&mut app);
        app.start_manual_practice();
        nudge(&mut app);
        assert!(app.drill_view().is_some(), "{what}");
        take(&mut app);
        // Longer than the minute the exercise lasts.
        for _ in 0..1300 {
            advance(&mut app);
        }
        assert_eq!(app.autopilot.last_drill, None, "{what}");
        assert!(app.drill_view().is_none(), "{what}");
    }
    // A refused order moves nothing and ends nothing.
    app.settings.batt_land_soc = pilots;
    app.set_demo_profile(SimProfile::WhoopAngle);
    app.restart_demo(false);
    advance(&mut app);
    app.start_manual_practice();
    nudge(&mut app);
    assert!(!app.sim_command(SimCommand::GoHome));
    for _ in 0..1300 {
        advance(&mut app);
    }
    assert!(app.autopilot.last_drill.is_some());
    // The result stays on screen while the pilot lands.
    app.sim_command(SimCommand::Land);
    advance(&mut app);
    assert_eq!(app.drill_view().unwrap()["done"], true);
    drop(app);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_manual_exercise_starts_where_the_pilot_first_touches_the_sticks() {
    let (mut app, dir) = demo_app("lesson-mark");
    app.key_axes[2] = 0.7;
    for _ in 0..60 {
        advance(&mut app);
    }
    app.key_axes = [0.; 5];
    for _ in 0..40 {
        advance(&mut app);
    }
    let p = app.demo.as_ref().unwrap().sim.pose();
    assert!(p.e.hypot(p.n) > 5.);
    app.start_manual_practice();
    app.return_to_clearing();
    advance(&mut app);
    assert!(app.drill_view().is_some());
    nudge(&mut app);
    assert_eq!(app.drill_view().unwrap()["detail"], "Quieto aquí");
    drop(app);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn overlay_accepts_only_recent_detections_at_the_displayed_resolution() {
    let at = Instant::now();
    let result = cometa_core::detect::DetectionResult {
        sampled_at: at,
        seq: 1,
        boxes: Vec::new(),
        confirmed: Default::default(),
        ts: 1.,
        ips: 1.,
        rgb: Arc::new(vec![10; 16 * 12 * 3]),
        w: 16,
        h: 12,
    };
    let fits = |size, now| CometaApp::detection_fits(&result, size, now);
    assert!(fits((16, 12), at + Duration::from_millis(500)));
    assert!(!fits((16, 12), at + Duration::from_millis(501)));
    assert!(!fits((12, 16), at));
    assert!(!fits((16, 12), at - Duration::from_millis(1)));
}

#[test]
fn boxes_do_not_flicker_when_the_model_misses_one_picture() {
    use cometa_core::{detect::DetectMode, settings::Performance};
    let start = Instant::now();
    let looks = |performance: Performance| performance.vision_hz(DetectMode::Census);
    for looks in [looks(Performance::Max), looks(Performance::Balanced)] {
        let look = |n: u32| start + Duration::from_secs_f64(f64::from(n) / looks);
        let picture =
            |n: u32, boxes: &[cometa_core::encounters::Box]| cometa_core::detect::DetectionResult {
                sampled_at: look(n),
                seq: u64::from(n),
                boxes: boxes.to_vec(),
                confirmed: Default::default(),
                ts: 1.,
                ips: 1.,
                rgb: Arc::default(),
                w: 16,
                h: 12,
            };
        let tree = [[0., 0., 4., 4., 0.9, 0.]];
        let mut held = None;
        let mut shown = |result, now| CometaApp::hold(&mut held, result, looks, now).is_some();
        assert!(shown(picture(0, &tree), look(0)));
        // Missed once, and the next look takes a quarter of a second to answer.
        let late = look(2) + Duration::from_millis(250);
        assert!(shown(picture(1, &[]), late), "{looks} looks a second");
        // Gone for good: they do not stay a second over an empty picture.
        assert!(!shown(picture(4, &[]), start + Duration::from_secs(1)));
    }
}

#[test]
fn observation_without_a_model_says_so_and_starts_nothing() {
    let mut app = isolated_app();
    app.library.catalog = Arc::new(cometa_core::detect::Catalog {
        models: vec![],
        warning: String::new(),
    });
    app.snapshot.stage = Stage::Live;
    let Source::Connected { vision, .. } = app.lesson_source() else {
        panic!("a live link is observed");
    };
    assert_eq!(vision, Observation::NeedsModel);
    assert!(!app.settings.detect && app.demo.is_none() && app.controller.shared().is_none());
}

fn space_frame(app: &mut CometaApp, pressed: bool) {
    if pressed {
        app.keys.press(Key::Space);
    } else {
        app.keys.release(Key::Space);
    }
    app.handle_keys();
}

/// Time a key press through the application handler. This
/// excludes the OS queue, frame presentation, transport and physical devices.
/// Only the functional checks gate CI, never the speed of the test host.
fn measure_takeovers(app: &mut CometaApp, load: &str, mut before_batch: impl FnMut()) {
    let mut elapsed = Vec::with_capacity(400);
    let mut missed = 0;
    for round in 0..100 {
        // Five batches of eighty inputs. Synchronization is outside the timer.
        if round % 20 == 0 {
            before_batch();
        }
        for task in [Task::Follow, Task::Watch, Task::Search, Task::Orbit] {
            app.prepare_lesson(task);
            advance(app);
            app.start_lesson();
            assert!(app.guiding());
            advance(app);
            assert!(app.guiding());
            let start = Instant::now();
            space_frame(app, true);
            let stopped = !app.guiding();
            let delay = start.elapsed();
            if stopped {
                elapsed.push(delay.as_secs_f64() * 1000.);
            } else {
                missed += 1;
                // Keep counting any further misses, then fail the whole run.
                app.stop_lesson(LessonEnd::Manual);
            }
            // Auto-repeat and key-up arrive in separate frames. Neither can
            // resume a finished exercise, even as the virtual clock advances.
            for pressed in [true, false] {
                space_frame(app, pressed);
                assert!(!app.guiding() && !app.prepared_lesson());
                advance(app);
                assert!(!app.guiding() && app.has_lesson());
                assert!(app.controller.shared().is_none());
            }
        }
    }
    assert!(!elapsed.is_empty(), "all {missed} interruptions missed");
    elapsed.sort_by(f64::total_cmp);
    let percentile = |pct: usize| elapsed[(elapsed.len() * pct).div_ceil(100) - 1];
    eprintln!(
        "simulated Space to stop: {load} n={} p50={:.3} p95={:.3} p99={:.3} max={:.3} ms missed={missed}",
        elapsed.len(),
        percentile(50),
        percentile(95),
        percentile(99),
        percentile(100)
    );
    assert_eq!(missed, 0);
}

#[test]
fn repeated_space_takeovers_stop_the_exercise_in_the_input_frame() {
    let (mut app, dir) = demo_app("lesson-intervention");
    measure_takeovers(&mut app, "demo", || {});
    key(&mut app, Key::F9);
    drop(app);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn repeated_space_takeovers_under_vision_load() {
    use std::sync::mpsc::{sync_channel, TrySendError};

    let (mut app, dir) = demo_app("lesson-intervention-vision");
    assert!(matches!(
        app.demo.as_ref().unwrap().fpv,
        Some(DemoFeed::Cpu(_))
    ));
    // Exercise the real resize, letterbox and RGB normalization path. No
    // weights, inference, camera, audio or network are needed for this load.
    std::thread::scope(|scope| {
        let (ready, progress) = sync_channel(0);
        let worker = scope.spawn(move || {
            let rgb: Vec<u8> = (0..640 * 360 * 3).map(|i| (i % 251) as u8).collect();
            let mut frames = 0usize;
            loop {
                std::hint::black_box(cometa_core::detect::preprocess_sized(&rgb, 640, 360, 320));
                frames += 1;
                // The worker never waits for the UI. A full rendezvous channel
                // means it can immediately start processing the next frame.
                if matches!(ready.try_send(frames), Err(TrySendError::Disconnected(_))) {
                    break frames;
                }
            }
        });
        let mut warmup = None;
        measure_takeovers(&mut app, "demo+vision", || {
            let completed = progress.recv().unwrap();
            warmup.get_or_insert(completed);
        });
        // Dropping the receiver also stops the worker if the test panics.
        drop(progress);
        let frames = worker.join().unwrap() - warmup.unwrap() - 1;
        eprintln!("synthetic RGB 640x360 to 320x320: {frames} passes between warmup and stop");
    });
    key(&mut app, Key::F9);
    drop(app);
    let _ = std::fs::remove_dir_all(dir);
}

mod seeded;
