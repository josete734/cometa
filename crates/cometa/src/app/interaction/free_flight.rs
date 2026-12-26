use super::*;
use cometa_core::demo_sim::SimProfile;

fn fly(app: &mut CometaApp, ms: u64) {
    let t = app.demo.as_ref().unwrap().sim_at + Duration::from_millis(ms);
    app.tick_demo_at(t);
}

fn position(app: &CometaApp) -> [f64; 8] {
    let p = app.demo.as_ref().unwrap().sim.pose();
    [p.e, p.n, p.up, p.yaw, p.pitch, p.roll, p.gimbal, p.time]
}

#[test]
fn rejected_demo_entry_preserves_the_active_trace_and_camera_marks() {
    let mut app = isolated_app();
    app.snapshot.stage = Stage::Live;
    let now = Instant::now();
    for i in 0..3 {
        app.trace.tick(
            now + Duration::from_secs(i),
            crate::app::trace::Reading {
                flying: true,
                height: Some(5. + i as f64),
                fix: Some([40., i as f64 * 0.0001]),
                recording: i != 2,
            },
        );
        if i == 1 {
            app.trace.photo();
        }
    }
    let marks = app.trace.view();
    let trail: Vec<_> = app.trace.trail().collect();
    assert!(trail.len() > 2);
    key(&mut app, Key::F9);
    assert!(app.demo.is_none());
    assert_eq!(app.trace.view(), marks);
    assert_eq!(app.trace.trail().collect::<Vec<_>>(), trail);
    app.snapshot.stage = Stage::Idle;
    key(&mut app, Key::F9);
    assert!(app.demo.is_some());
    assert!(app.trace.trail().next().is_none());
}

#[test]
fn all_aircraft_pause_even_with_momentum_and_wait_for_neutral() {
    let (mut app, _) = demo_app("momentum");
    for profile in [
        SimProfile::Assisted,
        SimProfile::WhoopAngle,
        SimProfile::WhoopAcro,
        SimProfile::MeteorElrs,
    ] {
        app.set_demo_profile(profile);
        app.restart_demo(false);
        app.key_axes = [0.; 5];
        fly(&mut app, 20);
        app.key_axes = [1., 0., 1., 0., 0.];
        fly(&mut app, 20);
        let held = position(&app);
        assert!(held[7] > 0., "no control on {profile:?}");
        for surface in 0..4 {
            app.menu_open = surface == 0;
            app.map_studio.open = surface == 1;
            app.keys.focused = surface != 2;
            app.demo_paused = surface == 3;
            for _ in 0..100 {
                fly(&mut app, 20);
            }
            assert_eq!(
                held,
                position(&app),
                "unattended motion {profile:?} {surface}"
            );
        }
        app.resume_demo();
        fly(&mut app, 500);
        assert_eq!(held, position(&app));
        app.key_axes = [0.; 5];
        fly(&mut app, 10);
        assert!(!app.sticks_hold);
        assert!((position(&app)[7] - held[7] - 0.01).abs() < 1e-8);
    }
}

#[test]
fn a_slow_first_picture_preserves_a_fresh_key_but_never_clears_a_hold() {
    for (idle_timeout, pending) in [(true, false), (false, false), (true, true)] {
        let (mut app, _) = demo_app("first-picture");
        app.settings.input_source = InputSource::Keyboard;
        app.keys.focused = true;
        fly(&mut app, 20);
        let start = position(&app);
        app.sticks_hold = pending;
        app.keys.front = false;
        app.keys.idle_timeout = idle_timeout;
        app.keys.focused = false;
        for _ in 0..40 {
            fly(&mut app, 100);
        }
        assert_eq!(position(&app), start);
        app.keys.focused = true;
        app.keys.front = true;
        app.keys.idle_timeout = false;
        app.key_axes[2] = 0.8;
        fly(&mut app, 30);
        if idle_timeout && !pending {
            assert!(position(&app)[7] > start[7]);
            // Once in flight the exact same gap always needs neutral.
            app.keys.focused = false;
            app.keys.idle_timeout = true;
            app.key_axes = [0.; 5];
            fly(&mut app, 100);
            assert!(app.sticks_hold);
        } else {
            assert_eq!(position(&app), start);
            assert!(app.sticks_hold);
        }
    }
}

#[test]
fn entering_with_a_held_control_or_resuming_with_back_cannot_move_or_land() {
    let mut app = isolated_app();
    app.key_axes = [0.6, 0., 0., 0., 0.];
    app.toggle_demo();
    let first = position(&app);
    fly(&mut app, 40);
    assert_eq!(position(&app), first);
    app.key_axes = [0.; 5];
    fly(&mut app, 10);
    app.key_axes[0] = 0.6;
    fly(&mut app, 20);
    assert!(position(&app)[7] > first[7]);
    app.key_axes = [0.; 5];
    app.demo_paused = true;
    app.apply_pad_reading(Some(pad_reading(Some(0), 0., XINPUT_BACK)), false);
    fly(&mut app, 20);
    let held = position(&app);
    app.resume_demo();
    for _ in 0..15 {
        fly(&mut app, 100);
        assert!(app.demo.as_ref().unwrap().back_since.is_none());
    }
    assert_eq!(position(&app), held);
    app.apply_pad_reading(Some(pad_reading(Some(0), 0., 0)), false);
    fly(&mut app, 10);
    assert!(!app.sticks_hold);
    app.apply_pad_reading(Some(pad_reading(Some(0), 0., XINPUT_BACK)), false);
    fly(&mut app, 20);
    assert!(app.demo.as_ref().unwrap().back_since.is_some());
}

#[test]
fn losing_the_active_pad_pauses_until_a_deliberate_resume() {
    let (mut app, _) = demo_app("pad-unplug");
    app.settings.input_source = InputSource::Gamepad;
    app.apply_pad_reading(Some(pad_reading(Some(0), 0., 0)), false);
    fly(&mut app, 20);
    fly(&mut app, 20);
    app.apply_pad_reading(Some(pad_reading(Some(0), 0.6, 0)), false);
    fly(&mut app, 40);
    let held = position(&app);
    assert!(held[7] > 0.);
    app.apply_pad_reading(None, false);
    for _ in 0..10 {
        fly(&mut app, 200);
    }
    assert!(app.demo_paused);
    assert_eq!(position(&app), held);
    app.apply_pad_reading(Some(pad_reading(Some(1), 0.8, XINPUT_B)), false);
    fly(&mut app, 50);
    assert!(app.demo_paused);
    app.apply_pad_reading(Some(pad_reading(Some(1), 0., 0)), false);
    app.apply_pad_reading(Some(pad_reading(Some(1), 0., XINPUT_B)), false);
    assert!(!app.demo_paused);
    fly(&mut app, 20);
    assert!(position(&app)[7] > held[7]);
    assert!(app.controller.shared().is_none());
}

#[test]
fn back_closes_the_top_page_layer_before_it_resumes_the_aircraft() {
    let (mut app, _) = demo_app("pause-layer");
    let out = Arc::new(crate::bridge::Outbox::default());
    app.page.out = Some(Arc::clone(&out));
    app.demo_paused = true;
    for buttons in [0, XINPUT_B, XINPUT_B, 0] {
        app.apply_pad_reading(Some(pad_reading(Some(0), 0., buttons)), false);
    }
    assert_eq!(out.said(), [r#"{"t":"nav","d":"back"}"#]);
    assert!(app.demo_paused);
    key(&mut app, Key::Escape);
    assert!(!app.demo_paused);
    assert!(app.snapshot.motors_running());
    assert!(app.controller.shared().is_none());
}

#[test]
fn identical_commands_give_the_same_route_at_different_refresh_rates() {
    let (mut app, _) = demo_app("refresh");
    let mut route = |steps: &[u64]| {
        app.restart_demo(false);
        app.key_axes = [0.; 5];
        fly(&mut app, 10);
        app.key_axes = [0., 0.1, 0.25, 0.8, 0.];
        for _ in 0..12 {
            for ms in steps {
                fly(&mut app, *ms);
            }
        }
        position(&app)
    };
    let normal = route(&[17, 16, 17, 16, 17, 17]);
    assert!((normal[7] - 1.2).abs() < 1e-8);
    assert_eq!(route(&[33, 33, 34]), normal);
    assert_eq!(route(&[4, 8, 3, 10, 5, 6, 9, 55]), normal);
}

#[test]
fn all_restarts_match_the_launch_pad_and_camera_without_touching_a_real_link() {
    let (mut app, _) = demo_app("local-launch");
    for inside in [false, true] {
        app.change_workshop(inside);
        for profile in [
            SimProfile::Assisted,
            SimProfile::WhoopAngle,
            SimProfile::MeteorElrs,
            SimProfile::WhoopAcro,
        ] {
            app.set_demo_profile(profile);
            app.set_demo_whoop_tilt(15.);
            app.set_demo_whoop_fov(110.);
            app.restart_demo(true);
            let [e, n, z, yaw, ..] = position(&app);
            if profile == SimProfile::Assisted {
                assert_eq!(position(&app)[6], 0.);
            }
            assert_eq!([e, n, z], [0.; 3]);
            assert_eq!(app.snapshot.dist_home_m, Some(0.));
            assert!(!app.snapshot.motors_running());
            app.restart_demo(false);
            let sim = &app.demo.as_ref().unwrap().sim;
            let p = sim.pose();
            if profile == SimProfile::Assisted {
                assert_eq!(p.gimbal, if inside { -6. } else { -9. });
            }
            assert_eq!([p.e, p.n, p.yaw], [0., 0., yaw]);
            assert_eq!(p.workshop, inside);
            assert!((p.up - p.ground - if inside { 1.2 } else { 3. }).abs() < 1e-7);
            assert!(app.snapshot.motors_running());
            assert_eq!(sim.whoop_cam_tilt(), 15.);
            assert_eq!(sim.whoop_fov(), 110.);
            assert!(app.controller.shared().is_none());
        }
    }
    app.toggle_demo();
    assert!(app.demo.is_none() && app.dry);
    app.toggle_demo();
    assert!(app.demo.as_ref().unwrap().sim.workshop());
    assert!(app.controller.idle_for_demo());
}

#[test]
fn the_picture_advances_evenly_although_turns_and_steps_do_not_divide() {
    let (mut app, _) = demo_app("even-pose");
    let shown = |app: &CometaApp| lock(&app.demo.as_ref().unwrap().pose).time;
    fly(&mut app, 10);
    app.key_axes[2] = 0.5;
    let turn = |app: &mut CometaApp| {
        let at = app.demo.as_ref().unwrap().sim_at + Duration::from_micros(16_667);
        app.tick_demo_at(at);
    };
    turn(&mut app);
    for _ in 0..12 {
        let before = shown(&app);
        turn(&mut app);
        assert!((shown(&app) - before - 0.016_667).abs() < 1e-4);
    }
    // The physics stays on its own grid, and a pause shows exactly it.
    app.demo_paused = true;
    turn(&mut app);
    assert_eq!(shown(&app), position(&app)[7]);
}

#[test]
fn safe_centres_the_sticks_without_stopping_the_simulated_air() {
    let (mut app, _) = demo_app("safe-flies-on");
    fly(&mut app, 10);
    app.key_axes[2] = 0.5;
    fly(&mut app, 100);
    app.key_axes = [0.; 5];
    app.set_dry(true);
    let at = position(&app)[7];
    fly(&mut app, 100);
    assert!(position(&app)[7] > at);
}

#[test]
fn leaving_a_challenge_by_any_door_gives_back_the_pilots_wind() {
    let start = |app: &mut CometaApp| {
        let args = crate::bridge::Args::of(serde_json::json!({"kind": "pad"}));
        crate::app::challenge::command(app, "challenge.start", &args).unwrap();
        assert!(app.demo.as_ref().unwrap().sim.wind_enabled());
    };
    for door in 0..3 {
        let mut app = isolated_app();
        app.demo_wind[0] = false;
        app.toggle_demo();
        app.demo_paused = true;
        start(&mut app);
        match door {
            0 => app.start_manual_practice(),
            1 => app.prepare_lesson(cometa_core::demo_guide::Task::Follow),
            _ => app.set_demo_video(String::new()),
        }
        assert!(
            !app.demo.as_ref().unwrap().sim.wind_enabled(),
            "door {door}"
        );
        // Sport is only refused while the attempt is on.
        app.toggle_sport();
        assert!(app.demo.as_ref().unwrap().sim.sport);
    }
    let mut app = isolated_app();
    app.toggle_demo();
    app.demo_paused = true;
    start(&mut app);
    app.toggle_sport();
    assert!(!app.demo.as_ref().unwrap().sim.sport);
}

#[test]
fn a_crash_says_how_to_go_on_with_the_pad_and_a_does_it() {
    let (mut app, _) = demo_app("crash-pad");
    app.settings.input_source = InputSource::Gamepad;
    app.apply_pad_reading(Some(pad_reading(Some(0), 0., 0)), false);
    let sim = &mut app.demo.as_mut().unwrap().sim;
    sim.set_wind(false);
    let cfg = DemoState::sim_config(&app.settings);
    // Under the leaves of the oak, then straight at the wood.
    for _ in 0..250 {
        let climb = (0.85 - sim.pose().up).clamp(-0.6, 0.6);
        sim.step(0.01, &SimInput::from_axes([0., 0., climb, 0.], 0.), &cfg);
    }
    let (east, north, ..) = cometa_core::demo_world::HEROES[0];
    let bearing = east.atan2(north) - sim.pose().yaw.to_radians();
    let ahead = SimInput::from_axes([bearing.sin(), bearing.cos(), 0., 0.], 0.);
    for _ in 0..600 {
        sim.step(0.01, &ahead, &cfg);
    }
    assert!(sim.crashed(), "{:?}", sim.pose());
    let hint = crate::app::cockpit::how_to_fly(&app).unwrap();
    assert_eq!(hint, (t("A vuelve al claro"), t("Cruceta arriba: pausa")));
    app.apply_pad_reading(Some(pad_reading(Some(0), 0., XINPUT_A)), false);
    assert!(!app.demo.as_ref().unwrap().sim.crashed());
}

#[test]
fn a_new_flight_starts_without_what_the_last_one_said() {
    let mut app = isolated_app();
    app.toggle_demo();
    app.toasts.clear();
    app.toast("Foto guardada", Tone::Info);
    app.sim_note(cometa_core::demo_sim::Note {
        text: "Aterrizado · Motores parados",
        warn: false,
    });
    assert_eq!(app.toasts.len(), 2);
    app.restart_demo(false);
    let said: Vec<_> = app.toasts.iter().map(|toast| toast.text.as_str()).collect();
    assert_eq!(said, ["Foto guardada"]);
}
