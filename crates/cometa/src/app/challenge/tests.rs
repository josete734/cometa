use super::super::interaction::isolated_app;
use super::*;
use cometa_core::{
    demo::demo_snapshot,
    demo_sim::{Command, SimInput},
    demo_world::World,
};
use std::f64::consts::TAU;

fn ask(app: &mut CometaApp, name: &str, values: Value) -> Value {
    command(app, name, &Args::of(values)).unwrap().unwrap()
}

fn play_crossing(sim: &mut Sim, game: &mut Challenges) {
    let settings = cometa_core::settings::Settings::default();
    let cfg = DemoState::sim_config(&settings);
    assert!(sim.command(Command::Takeoff, &cfg).is_none());
    // Fixed stick positions in 10 ms ticks. No pose injection or steering
    // by the observer, including during lift, coast and counter-pitch.
    'flight: for (frames, pitch, gas) in [
        (135, 0., 1.),
        (31, 0., -0.685),
        (200, 0., 0.),
        (5, 0., 1.),
        (440, 1., 0.),
        (125, 0., 0.),
        (110, -1., 0.),
        (130, 0., 0.),
    ] {
        let input = cometa_core::demo_sim::meteor_input(
            [0., gas, 0., pitch],
            settings.deadzone,
            settings.mode,
            [false; 4],
            settings.expo,
            settings.gain,
            sim.meteor_angle_curve,
        );
        for _ in 0..frames {
            sim.step(0.01, &input, &cfg);
            game.tick(sim, 0.01);
            if game.finished() {
                break 'flight;
            }
        }
    }
    let result = game.crossing.as_ref().unwrap().view(sim, None);
    assert_eq!(result["complete"], true, "{result}");
    assert_eq!(result["step"], 2);
    assert_eq!(result["progress"], 1.);
    assert!((4.6..=5.8).contains(&sim.pose().n));
    assert_eq!(sim.contact_count(), 0);
    assert!(game.marks.is_empty());
}

#[test]
fn workshop_crossing_is_playable_with_the_simulated_sticks_from_the_pad() {
    let mut sim = Sim::with_world(&demo_snapshot(), World::bundled());
    sim.set_profile(SimProfile::MeteorElrs);
    let mut game = Challenges::default();
    for first in [true, false] {
        sim.reset_at_home(true, true);
        game.crossing = Some(workshop::Crossing::new(&sim, &game.crossing_bests));
        let prior = game.crossing_bests[0].clone();
        play_crossing(&mut sim, &mut game);
        let route = game.crossing.as_ref().unwrap().route(&sim);
        assert_eq!(route["reference"], json!([[0., 4.]]));
        assert_eq!(route["path"][0], json!([0., 0., 0.]));
        assert_eq!(route.get("ghost").is_none(), first);
        let best = game.crossing_bests[0].as_ref().unwrap();
        assert_eq!(
            best.last(),
            Some(&[round(sim.pose().e), round(sim.pose().n)])
        );
        if let Some(prior) = prior {
            assert!(Trace::ptr_eq(&prior, best));
            assert_eq!(route["ghost"], json!(&*prior));
        }
        game.reset();
    }
    // The alternate curve has its own record. Changing it mid-run makes
    // the attempt ineligible even if the original curve is restored.
    sim.reset_at_home(true, true);
    sim.meteor_angle_curve = true;
    game.crossing = Some(workshop::Crossing::new(&sim, &game.crossing_bests));
    sim.meteor_angle_curve = false;
    play_crossing(&mut sim, &mut game);
    sim.meteor_angle_curve = true;
    let route = game.crossing.as_ref().unwrap().route(&sim);
    assert!(route.get("ghost").is_none() && game.crossing_bests[1].is_none());
}

#[test]
fn workshop_crossing_only_starts_in_a_paused_manual_demo() {
    let mut app = isolated_app();
    let start = |app: &mut CometaApp| ask(app, "challenge.crossing", json!({}));
    start(&mut app);
    assert!(app.demo.is_none());
    app.toggle_demo();
    app.demo_paused = true;
    app.set_demo_profile(SimProfile::MeteorElrs);
    start(&mut app);
    assert!(crossing(&app).is_none());
    app.change_workshop(true);
    for profile in [
        SimProfile::Assisted,
        SimProfile::WhoopAngle,
        SimProfile::WhoopAcro,
    ] {
        app.set_demo_profile(profile);
        start(&mut app);
        assert!(crossing(&app).is_none() && app.demo_paused);
        assert_eq!(app.demo.as_ref().unwrap().sim.profile(), profile);
    }
    app.set_demo_profile(SimProfile::MeteorElrs);
    app.demo_paused = false;
    start(&mut app);
    assert!(crossing(&app).is_none());
    app.demo_paused = true;
    app.keys.focused = false;
    start(&mut app);
    assert!(crossing(&app).is_none());
    app.keys.focused = true;
    app.dry = true;
    start(&mut app);
    assert!(crossing(&app).is_none() && app.dry);
    app.dry = false;
    start(&mut app);
    assert!(crossing(&app).is_some() && practice(&app).is_null());
    assert!(app.sticks_hold && !app.demo_paused);
    assert!(!app.demo.as_ref().unwrap().sim.engaged());
    app.change_workshop(false);
    assert!(crossing(&app).is_none());
    assert!(app.controller.shared().is_none());
}

#[test]
fn workshop_pause_holds_the_flight_and_a_retry_starts_on_the_pad_after_impact() {
    let mut app = isolated_app();
    app.toggle_demo();
    app.set_demo_profile(SimProfile::MeteorElrs);
    app.change_workshop(true);
    app.demo_paused = true;
    ask(&mut app, "challenge.crossing", json!({}));
    assert_eq!(crossing(&app).unwrap()["cue"], t("T inicia los motores"));
    assert_eq!(crossing(&app).unwrap()["canReview"], false);
    assert!(ask(&mut app, "challenge.review", json!({})).is_null());
    let advance = |app: &mut CometaApp| {
        let next = app.demo.as_ref().unwrap().sim_at + std::time::Duration::from_millis(50);
        app.tick_demo_at(next);
    };
    advance(&mut app);
    assert!(app.sim_command(Command::Takeoff));
    for _ in 0..6 {
        advance(&mut app);
    }
    // The throttle is still at zero. Time on the pad isn't a route.
    assert_eq!(crossing(&app).unwrap()["canReview"], false);
    app.settings.mode = 1;
    app.settings.invert_throttle = true;
    assert_eq!(
        crossing(&app).unwrap()["cue"],
        t("Mantén ↓ para subir el gas")
    );
    app.settings.mode = 2;
    app.settings.invert_throttle = false;
    for (frames, gas) in [(27, 1.), (6, -0.7), (25, 0.)] {
        app.key_axes[1] = gas;
        for _ in 0..frames {
            advance(&mut app);
        }
    }
    ask(&mut app, "challenge.pause", json!({}));
    let paused = crossing(&app).unwrap();
    let route = ask(&mut app, "challenge.review", json!({}));
    assert!(route["path"].as_array().unwrap().len() > 2);
    assert!(route.get("ghost").is_none());
    assert!(
        app.demo_paused && (0.1..0.9).contains(&paused["progress"].as_f64().unwrap()),
        "{paused}"
    );
    app.key_axes[1] = 1.;
    for _ in 0..80 {
        advance(&mut app);
    }
    assert_eq!(crossing(&app).unwrap(), paused);
    assert_eq!(ask(&mut app, "challenge.review", json!({})), route);
    app.resume_demo();
    advance(&mut app);
    assert!(app.sticks_hold);
    assert_eq!(crossing(&app).unwrap()["height"], paused["height"]);
    assert_eq!(crossing(&app).unwrap()["progress"], paused["progress"]);
    app.key_axes[1] = 0.;
    advance(&mut app);
    assert!(!app.sticks_hold);
    app.key_axes[1] = 1.;
    for _ in 0..120 {
        advance(&mut app);
        if app.demo_paused {
            break;
        }
    }
    assert!(app.demo_paused && app.demo.as_ref().unwrap().sim.contact_count() > 0);
    assert_eq!(crossing(&app).unwrap()["complete"], false);
    let contact = ask(&mut app, "challenge.review", json!({}));
    assert_eq!(contact["events"][0][3], 1.);
    assert_eq!(contact["events"].as_array().unwrap().len(), 1);
    let impact_time = contact["events"][0][2].as_f64().unwrap();
    let end_time = contact["path"].as_array().unwrap().last().unwrap()[2]
        .as_f64()
        .unwrap();
    assert!(impact_time < end_time);
    assert!(contact.get("ghost").is_none());
    app.resume_demo();
    assert!(app.demo_paused);
    ask(&mut app, "challenge.crossing", json!({}));
    let reset = crossing(&app).unwrap();
    assert!(reset["complete"].is_null() && app.sticks_hold && !app.demo_paused);
    assert_eq!(reset["height"], 0.);
    assert_eq!(reset["progress"], 0.);
    assert_eq!(reset["canReview"], false);
    ask(&mut app, "challenge.pause", json!({}));
    ask(&mut app, "challenge.free", json!({}));
    assert!(crossing(&app).is_none() && !app.demo_paused);
    let d = app.demo.as_ref().unwrap();
    assert!(d.sim.workshop() && !d.sim.airborne() && d.sim.contact_count() == 0);
    assert_eq!(d.sim.profile(), SimProfile::MeteorElrs);
    assert!(app.controller.shared().is_none());
}

fn oak_pose(deg: f64, radius: f64) -> Pose {
    let (sin, cos) = deg.to_radians().sin_cos();
    let (e, n) = (OAK[0] + radius * sin, OAK[1] + radius * cos);
    Pose {
        e,
        n,
        up: 3.,
        ground: World::bundled().ground_h(e, n),
        yaw: (deg + 180.).rem_euclid(360.),
        gimbal: -18.,
        ..Default::default()
    }
}

#[test]
fn a_direction_held_across_the_start_explains_how_to_resume() {
    let mut app = isolated_app();
    begin(&mut app, Trial::new("walk", true).unwrap(), None).unwrap();
    app.keys.focused = true;
    app.key_axes[1] = 1.;
    assert_eq!(practice(&app)["cue"], t("Suelta las teclas de vuelo"));
    app.key_axes[1] = 0.;
    assert_ne!(practice(&app)["cue"], t("Suelta las teclas de vuelo"));
}

#[test]
fn the_sweep_is_signed_and_screen_rotation_never_counts() {
    let trial = Trial::new("oak", true).unwrap();
    for dir in [-1., 1.] {
        let mut state = Progress::new(Course::Oak);
        for deg in (0..=120).chain((0..120).rev()).chain(0..=349) {
            state.update(trial, &oak_pose(f64::from(deg) * dir, 7.5), 1. / 60., false);
            assert_eq!(state.phase, Phase::Orbit);
        }
        assert!((state.degrees() - 349.).abs() < 0.001);
        assert_eq!(state.levels, 3);
        state.update(trial, &oak_pose(350. * dir, 7.5), 1. / 60., false);
        assert_eq!(state.phase, Phase::Home);
        assert_eq!(state.levels, 4);
        assert_eq!(state.frame_percent(), Some(100));
    }
    let mut still = Progress::new(Course::Oak);
    let mut p = oak_pose(10., 8.);
    for _ in 0..400 {
        still.update(trial, &p, 0.02, false);
        p.yaw += 1.;
    }
    assert_eq!(still.degrees(), 0.);
    assert_eq!(still.frame_percent(), None);
}

#[test]
fn a_shortcut_a_gap_or_a_contact_never_earns_a_sector() {
    let trial = Trial::new("quarter", true).unwrap();
    let mut state = Progress::new(trial.course);
    for angle in 0..=40 {
        state.update(trial, &oak_pose(f64::from(angle), 7.5), 0.05, false);
    }
    let before = state.degrees();
    for (angle, distance) in [(45., 2.), (220., 2.), (220., 7.5), (180., 7.5), (100., 7.5)] {
        state.update(trial, &oak_pose(angle, distance), 0.05, false);
        assert!((state.degrees() - before).abs() < 1e-8);
        assert!(state.gap());
    }
    let mut turned = oak_pose(40., 7.5);
    turned.yaw += 180.;
    state.update(trial, &turned, 0.05, false);
    assert_eq!(state.issue, Some(Issue::Framing));
    state.update(trial, &oak_pose(40., 7.5), 0.05, true);
    assert!(state.gap());
    for angle in 40..=90 {
        state.update(trial, &oak_pose(f64::from(angle), 7.5), 0.05, false);
    }
    assert_eq!(state.phase, Phase::Home);
    assert_eq!(state.levels, 1);
    assert!(state.frame_percent().unwrap() < 100);
}

#[test]
fn a_small_gap_has_to_be_flown_again_even_across_the_angle_wrap() {
    let trial = Trial::new("oak", true).unwrap();
    for sign in [-1., 1.] {
        let mut state = Progress::new(trial.course);
        for deg in 169..=179 {
            state.update(trial, &oak_pose(f64::from(deg) * sign, 7.5), 0.05, false);
        }
        let mut lost = oak_pose(181. * sign, 7.5);
        lost.yaw += 120.;
        state.update(trial, &lost, 0.05, false);
        for deg in [182., 182.5, 183., 184., 179.5] {
            let p = oak_pose(deg * sign, 7.5);
            state.update(trial, &p, 0.05, false);
            assert!(state.gap());
            assert_eq!(state.recover_right(&p), sign > 0.);
            assert!((state.degrees() - 10.).abs() < 1e-6);
        }
        state.update(trial, &oak_pose(178.5 * sign, 7.5), 0.05, false);
        assert!(!state.gap());
        assert!((state.degrees() - 9.5).abs() < 1e-6);
        state.update(trial, &oak_pose(180. * sign, 7.5), 0.05, false);
        assert!((state.degrees() - 11.).abs() < 1e-6);
    }
}

#[test]
fn an_obstruction_blocks_the_subject_and_a_point_behind_has_no_marker() {
    let p = oak_pose(90., 7.5);
    let blocked = Sight::new(&p, [-18., 11.], 2., false);
    assert!(blocked.screen.is_some());
    assert!(!blocked.centered && !blocked.visible);
    let behind = Sight::new(&Pose { yaw: 90., ..p }, OAK, 1.5, true);
    assert!(behind.screen.is_none());
    assert!(!behind.centered && !behind.visible);
}

#[test]
fn interrupted_orbits_cannot_claim_the_drift_during_a_cancelled_descent() {
    let trial = Trial::new("oak", true).unwrap();
    let mut state = Progress::new(Course::Oak);
    state.update(trial, &oak_pose(10., 8.), 0.05, false);
    state.update(trial, &oak_pose(16., 8.), 0.05, false);
    state.interrupt(&oak_pose(19., 8.), 0.05, true);
    state.update(trial, &oak_pose(20., 8.), 0.05, false);
    assert!(state.gap());
    assert!((state.degrees() - 6.).abs() < 1e-6);
    state.update(trial, &oak_pose(16., 8.), 0.05, false);
    state.update(trial, &oak_pose(21., 8.), 0.05, false);
    assert!(!state.gap());
    assert!((state.degrees() - 11.).abs() < 1e-6);
}

#[test]
fn the_debrief_distinguishes_framing_height_distance_and_contact_intervals() {
    let trial = Trial::new("oak", true).unwrap();
    let mut state = Progress::new(Course::Oak);
    let mut track = Track::default();
    let good = oak_pose(10., 8.);
    let far = oak_pose(11., 11.);
    let high = Pose {
        up: good.ground + 7.1,
        gimbal: -35.,
        ..good
    };
    let low = Pose {
        up: good.ground + 0.4,
        gimbal: 8.,
        ..good
    };
    let turned = Pose { yaw: 10., ..good };
    for (p, contact, expected) in [
        (good, false, None),
        (far, false, Some(Issue::Distance)),
        (far, false, Some(Issue::Distance)),
        (low, false, Some(Issue::Height)),
        (turned, false, Some(Issue::Framing)),
        (good, true, Some(Issue::Contact)),
        (good, false, None),
        (high, false, Some(Issue::Hidden)),
    ] {
        state.update(trial, &p, 0.05, contact);
        assert_eq!(state.issue, expected);
        track.observe(&p, state.time, state.issue);
    }
    assert_eq!(track.events.len(), 5);
    assert_eq!(track.events[0][2..], [0.1, 2., 0.2]);
    assert_eq!(track.events[1][2..], [0.2, 3., 0.25]);
    assert_eq!(track.events[2][2..], [0.25, 0., 0.3]);
    assert_eq!(track.events[3][2..], [0.3, 1., 0.35]);
    assert_eq!(track.events[4][2..], [0.4, 4., 0.4]);
}

#[test]
fn a_rehearsal_resumes_the_walkers_clock_but_scores_only_the_new_attempt() {
    let trial = Trial::new("walk", true).unwrap();
    let mut state = Progress::new(Course::Walk);
    let follow = |time| {
        let [e, n, ..] = walker(time);
        let ground = World::bundled().ground_h(e, n - 7.);
        Pose {
            e,
            n: n - 7.,
            ground,
            up: ground + 3.,
            gimbal: -16.,
            ..Pose::default()
        }
    };
    for i in 1..=320 {
        state.update(trial, &follow(i as f64 * 0.05), 0.05, i < 300);
    }
    state.contacts = 1;
    let mut section = state.rehearsal();
    assert_eq!(state.target(), section.target());
    assert_eq!(section.time, state.time);
    assert_eq!(section.contacts, 0);
    assert_eq!(section.frame_percent(), None);
    for i in 321..=480 {
        let mut p = follow(i as f64 * 0.05);
        if i == 480 {
            p.yaw = 180.;
        }
        state.update(trial, &p, 0.05, false);
        section.update(trial, &p, 0.05, false);
    }
    assert_eq!(section.phase, Phase::Home);
    assert_eq!(section.issue, Some(Issue::Framing));
    assert!(!state.followed() && section.followed());
    assert!(section.rehearsal().followed());
    assert_eq!(section.rehearsal().frame_percent(), None);
}

#[test]
fn disconnected_only_and_no_activity_until_a_real_gesture() {
    let mut app = isolated_app();
    app.snapshot.stage = crate::app::Stage::Live;
    ask(&mut app, "challenge.start", json!({"kind":"walk"}));
    assert!(app.demo.is_none() && app.dry);
    app.snapshot.stage = crate::app::Stage::Idle;
    app.settings.geofence_land = true;
    app.settings.geofence_dist_m = 10.;
    let why = ask(&mut app, "challenge.start", json!({"kind":"oak"}));
    assert!(why["reason"].is_string() && app.demo.is_none());
    app.settings.geofence_dist_m = 60.;
    ask(&mut app, "challenge.start", json!({"kind":"walk"}));
    let before = practice(&app);
    let d = app.demo.as_mut().unwrap();
    assert!(d.challenge.active());
    for _ in 0..3600 {
        d.challenge.tick(&d.sim, 1. / 60.);
    }
    assert_eq!(before, practice(&app));
    assert_eq!(before["elapsed"], 0.);
    assert_eq!(before["canReview"], false);
    assert!(!app.guiding() && app.controller.shared().is_none());
    ask(&mut app, "challenge.pause", json!({}));
    assert!(app.demo_paused);
    assert!(ask(&mut app, "challenge.review", json!({})).is_null());
    ask(&mut app, "challenge.free", json!({}));
    assert!(!app.demo_paused && practice(&app).is_null());
    app.change_workshop(true);
    app.demo.as_mut().unwrap().sim.set_sport(true);
    app.demo_paused = true;
    ask(&mut app, "challenge.start", json!({"kind":"oak"}));
    let d = app.demo.as_ref().unwrap();
    assert!(!d.sim.sport && !d.sim.workshop() && !d.sim.engaged());
    app.toggle_demo();
    assert!(app.demo.is_none() && app.dry);
    ask(&mut app, "challenge.retry", json!({}));
    assert!(app.demo.is_none());
}

#[test]
fn the_walk_requires_following_for_real_and_the_landing_requires_leaving_home() {
    let walk = Trial::new("walk", true).unwrap();
    let mut progress = Progress::new(walk.course);
    let mut still = progress;
    for _ in 0..=480 {
        let [e, n, ..] = walker(progress.walking);
        let mut p = Pose {
            e,
            n: n - 7.,
            yaw: 0.,
            gimbal: -16.,
            ..Pose::default()
        };
        p.ground = World::bundled().ground_h(p.e, p.n);
        p.up = p.ground + 3.;
        progress.update(walk, &p, 0.05, false);
        still.update(
            walk,
            &Pose {
                up: 3.,
                gimbal: -16.,
                ..Pose::default()
            },
            0.05,
            false,
        );
    }
    assert!(progress.followed(), "{:?}", progress.frame_percent());
    assert!(!still.followed());
    assert_eq!(progress.phase, Phase::Home);
    let mut run = Run::new(Trial::new("pad", true).unwrap(), None, &Pose::default());
    assert_eq!(run.end(true, false, HOME).unwrap().status, End::Incomplete);
    run.state.phase = Phase::Home;
    assert_eq!(
        run.end(true, false, [0., PAD]).unwrap().status,
        End::Complete
    );
    assert_eq!(
        run.end(true, false, [0., PAD + 0.01]).unwrap().status,
        End::Outside
    );
    run.state.assisted = true;
    assert_eq!(run.end(true, false, HOME).unwrap().status, End::Assisted);
    assert_eq!(run.end(true, true, HOME).unwrap().status, End::Crash);
}

/// Closed-loop virtual sticks, used in this test only. The real challenge
/// cannot direct the aircraft and never sends an order to a live controller.
fn steer(p: Pose, to: Point, look: Point) -> SimInput {
    let (s, c) = p.yaw.to_radians().sin_cos();
    let (de, dn) = (to[0] - p.e, to[1] - p.n);
    let yaw = (look[0] - p.e).atan2(look[1] - p.n).to_degrees();
    let turn = (yaw - p.yaw + 180.).rem_euclid(360.) - 180.;
    SimInput::from_axes(
        [
            ((de * c - dn * s) * 0.15).clamp(-0.55, 0.55),
            ((de * s + dn * c) * 0.15).clamp(-0.55, 0.55),
            ((3. - p.up) * 0.5).clamp(-0.5, 0.5),
            (turn * 0.03).clamp(-0.6, 0.6),
        ],
        0.,
    )
}

fn play(sim: &mut Sim, game: &mut Challenges, dir: f64, hz: u32) {
    let cfg = DemoState::sim_config(&Default::default());
    let dt = 1. / f64::from(hz);
    let trial = game.run.as_ref().unwrap().trial;
    let first = (-OAK[0]).atan2(-OAK[1]);
    let mut returning = 0.;
    let mut landed = false;
    for step in 0..(90 * hz) {
        let t = f64::from(step) * dt;
        let progress = game.run.as_ref().unwrap().state;
        let (point, look) = if progress.phase == Phase::Home {
            returning += dt;
            (HOME, HOME)
        } else {
            match trial.course {
                Course::Oak => {
                    let rad = first + dir * TAU * ((t - 8.) / 30.).clamp(0., 1.);
                    let (s, c) = rad.sin_cos();
                    ([OAK[0] + s * 7.5, OAK[1] + c * 7.5], OAK)
                }
                Course::Pad => (OUT, OUT),
                Course::Walk => {
                    let [e, n, ..] = walker(progress.walking);
                    ([e, n - 7.], [e, n])
                }
            }
        };
        let p = sim.pose();
        if !landed && returning > 12. {
            sim.command(Command::Land, &cfg);
            landed = true;
        }
        let input = if landed {
            SimInput::neutral()
        } else {
            steer(p, point, look)
        };
        sim.step(dt, &input, &cfg);
        game.tick(sim, dt);
        if game.finished() {
            break;
        }
    }
    let run = game.run.as_ref().unwrap();
    assert_eq!(
        run.result.map(|m| m.status),
        Some(End::Complete),
        "course={:?} hz={hz} dir={dir} phase={:?} sweep={} framed={:?} contacts={} position={:?}",
        trial.course,
        run.state.phase,
        run.state.degrees(),
        run.state.frame_percent(),
        run.state.contacts,
        sim.pose()
    );
}

#[test]
fn simulated_sticks_complete_every_course_and_both_orbit_directions() {
    for name in ["oak", "quarter", "walk", "pad", "calm"] {
        for dir in [-1., 1.] {
            for hz in [30, 60, 144] {
                let mut sim = Sim::with_world(&demo_snapshot(), World::bundled());
                let trial = Trial::new(name, true).unwrap();
                sim.set_wind(trial.wind);
                sim.reset_at_home(false, false);
                let mut game = Challenges {
                    run: Some(Box::new(Run::new(trial, None, &sim.pose()))),
                    ..Default::default()
                };
                play(&mut sim, &mut game, dir, hz);
                assert_eq!(game.marks.is_empty(), name == "quarter" || name == "calm");
            }
            if name != "oak" && name != "quarter" {
                break;
            }
        }
    }
}

#[test]
fn each_review_keeps_the_best_trace_from_before_its_own_result() {
    let trial = Trial::new("oak", true).unwrap();
    let mut sim = Sim::new(&demo_snapshot());
    sim.set_wind(trial.wind);
    let mut game = Challenges::default();
    game.marks.push(Marks {
        trial,
        previous: None,
        best: None,
    });
    let mut finish = |id, status, framed, error, contacts| {
        game.start(trial, None, &sim.pose());
        let run = game.run.as_mut().unwrap();
        let p = Pose {
            e: id,
            n: 1.,
            ..Pose::default()
        };
        run.track.record(&p, 1., 0., true);
        let mark = Mark {
            status,
            framed: Some(framed),
            error: Some(error),
            contacts,
        };
        game.marks[0].record(run, mark);
        let review = run.route(&sim);
        review["ghost"][1].clone()
    };
    assert_eq!(finish(1., End::Incomplete, 100, 0., 0), Value::Null);
    assert_eq!(finish(2., End::Complete, 80, 0.3, 0), Value::Null);
    // A better frame wins, even with a worse landing. Then precision,
    // then contacts. Ties at centimetre precision and failures never win.
    assert_eq!(finish(3., End::Complete, 90, 0.7, 2), json!([2., 1.]));
    assert_eq!(finish(4., End::Complete, 90, 0.4, 3), json!([3., 1.]));
    assert_eq!(finish(5., End::Complete, 90, 0.4, 2), json!([4., 1.]));
    assert_eq!(finish(6., End::Complete, 90, 0.399, 2), json!([5., 1.]));
    assert_eq!(finish(7., End::Crash, 100, 0., 0), json!([5., 1.]));
    assert_eq!(finish(8., End::Complete, 80, 0., 0), json!([5., 1.]));
    assert_eq!(game.marks[0].best.as_ref().unwrap().trace[1], [5., 1.]);
}

#[test]
fn a_paused_review_must_match_the_record_even_if_conditions_change_then_revert() {
    let mut app = isolated_app();
    let trial = Trial::new("oak", true).unwrap();
    begin(&mut app, trial, None).unwrap();
    let d = app.demo.as_mut().unwrap();
    play(&mut d.sim, &mut d.challenge, 1., 30);
    let best = d.challenge.marks[0].best.as_ref().unwrap().trace.clone();
    for variant in [
        Trial::new("walk", true).unwrap(),
        Trial::new("quarter", true).unwrap(),
        Trial::new("calm", false).unwrap(),
        Trial::new("oak", false).unwrap(),
        Trial {
            profile: SimProfile::WhoopAngle,
            ..trial
        },
    ] {
        d.challenge.start(variant, None, &d.sim.pose());
        assert!(d.challenge.run.as_ref().unwrap().track.ghost.is_none());
    }
    for change in ["sport", "wind", "automatic"] {
        begin(&mut app, trial, None).unwrap();
        let cfg = DemoState::sim_config(&app.settings);
        let d = app.demo.as_mut().unwrap();
        d.sim.set_sport(false);
        d.challenge.tick(&d.sim, 0.05);
        assert!(ask(&mut app, "challenge.review", json!({})).is_null());
        app.demo_paused = true;
        let route = ask(&mut app, "challenge.review", json!({}));
        assert_eq!(route["ghost"], json!(&*best));
        let d = app.demo.as_mut().unwrap();
        match change {
            "sport" => d.sim.set_sport(true),
            "wind" => d.sim.set_wind(false),
            _ => assert!(d.sim.command(Command::GoHome, &cfg).is_none()),
        }
        d.challenge.tick(&d.sim, 0.05);
        d.sim.set_sport(false);
        d.sim.set_wind(true);
        assert!(d.challenge.run.as_ref().unwrap().rehearsal);
        let changed = ask(&mut app, "challenge.review", json!({}));
        assert!(changed["path"].is_array() && changed.get("ghost").is_none());
    }
}

#[test]
fn records_are_local_and_section_practice_restores_the_actual_pose_without_moving() {
    let mut app = isolated_app();
    ask(&mut app, "challenge.start", json!({"kind":"pad"}));
    for n in 0..2 {
        let d = app.demo.as_mut().unwrap();
        play(&mut d.sim, &mut d.challenge, 1., 60);
        let result = practice(&app);
        assert!(result["review"]["path"].as_array().unwrap().len() > 5);
        assert_eq!(result["review"]["previous"].is_null(), n == 0);
        assert_eq!(result["review"]["best"]["complete"], true);
        assert_eq!(result["review"].get("ghost").is_none(), n == 0);
        app.demo_paused = true;
        if n == 0 {
            ask(&mut app, "challenge.retry", json!({}));
            assert_eq!(practice(&app)["elapsed"], 0.);
        }
    }
    ask(&mut app, "challenge.section", json!({}));
    assert_eq!(practice(&app)["practice"], true);
    let cfg = DemoState::sim_config(&app.settings);
    let d = app.demo.as_mut().unwrap();
    let p = d.sim.pose();
    assert!(distance([p.e, p.n], OUT) <= 1.5);
    assert!(!d.sim.engaged());
    d.sim.step(0.05, &SimInput::neutral(), &cfg);
    assert_eq!(d.sim.pose().time, p.time);
    assert_eq!(d.challenge.marks.len(), 1);
    let scores = |game: &Challenges| {
        let slot = &game.marks[0];
        (
            slot.previous.map(Mark::json),
            slot.best.as_ref().map(|best| best.mark.json()),
        )
    };
    let before = scores(&d.challenge);
    play(&mut d.sim, &mut d.challenge, 1., 30);
    assert_eq!(scores(&d.challenge), before);
    assert!(practice(&app)["review"]["best"].is_null());
    assert!(practice(&app)["review"].get("ghost").is_none());
    app.demo_paused = true;
    ask(&mut app, "challenge.start", json!({"kind":"walk"}));
    let d = app.demo.as_ref().unwrap();
    assert!(d.challenge.active() && d.challenge.walker(HOME).is_some());
    assert_eq!(d.challenge.marks.len(), 1);
    app.start_manual_practice();
    assert!(practice(&app).is_null());
    assert!(app.drill_view().is_some() && app.controller.shared().is_none());
    // Leaving the simulator and coming back keeps them, without the attempt.
    app.toggle_demo();
    app.toggle_demo();
    let game = &app.demo.as_ref().unwrap().challenge;
    assert_eq!(scores(game), before);
    assert!(!game.active() && !game.finished());
    app.demo_paused = true;
    ask(&mut app, "challenge.start", json!({"kind":"pad"}));
    let game = &app.demo.as_ref().unwrap().challenge;
    assert!(game.run.as_ref().unwrap().track.ghost.is_some());
}

#[test]
fn pause_freezes_the_task_and_the_automatic_review_can_retry_on_the_next_gesture() {
    let mut app = isolated_app();
    app.show_settings(crate::menu::SettingsPage::Practice);
    ask(&mut app, "challenge.start", json!({"kind":"walk"}));
    let advance = |app: &mut CometaApp| {
        let next = app.demo.as_ref().unwrap().sim_at + std::time::Duration::from_millis(50);
        app.tick_demo_at(next);
    };
    advance(&mut app);
    assert!(!app.sticks_hold && !app.menu_open && !app.demo_paused);
    app.key_axes[2] = 0.7;
    for _ in 0..10 {
        advance(&mut app);
    }
    let moving = practice(&app);
    assert_eq!(moving["elapsed"], 0.5);
    assert!(moving["figure"]["point"].is_array());
    assert_eq!(moving["canReview"], true);
    assert!(ask(&mut app, "challenge.review", json!({})).is_null());
    ask(&mut app, "challenge.pause", json!({}));
    let review = ask(&mut app, "challenge.review", json!({}));
    assert_eq!(
        review["path"].as_array().unwrap().last().unwrap()[2],
        moving["elapsed"]
    );
    assert_eq!(
        review["reference"].as_array().unwrap().len(),
        review["path"].as_array().unwrap().len()
    );
    let [e, n, ..] = walker(0.5);
    assert_eq!(
        review["reference"].as_array().unwrap().last().unwrap(),
        &json!([round(e), round(n)])
    );
    assert!(review["result"].is_null());
    for _ in 0..100 {
        advance(&mut app);
    }
    assert_eq!(practice(&app), moving);
    app.resume_demo();
    advance(&mut app);
    // Nothing advances while a key carried over from pause remains held.
    // Only the visible instruction changes to explain how to regain control.
    let mut held = moving;
    held["cue"] = json!(t("Suelta las teclas de vuelo"));
    assert_eq!(practice(&app), held);
    app.key_axes = [0.; 5];
    advance(&mut app);
    assert!(app.sim_command(Command::Land));
    for _ in 0..100 {
        advance(&mut app);
    }
    assert!(app.demo_paused && app.demo.as_ref().unwrap().challenge.finished());
    let finished = practice(&app);
    assert_eq!(finished["review"]["result"]["complete"], false);
    assert_eq!(finished["canReview"], false);
    assert!(!finished["cue"].as_str().unwrap().is_empty());
    for _ in 0..20 {
        advance(&mut app);
    }
    assert_eq!(practice(&app), finished);
    // Esc and B resume a pause, never a result: it could not be opened again.
    app.resume_demo();
    assert!(app.demo_paused);
    assert_eq!(practice(&app), finished);
    ask(&mut app, "challenge.retry", json!({}));
    assert!(!app.demo_paused);
    assert!(practice(&app)["review"].is_null());
    assert_eq!(practice(&app)["elapsed"], 0.);
    assert_eq!(app.demo.as_ref().unwrap().sim.pose().time, 0.);
    assert!(app.controller.shared().is_none());
}

#[test]
fn selecting_a_loss_uses_the_previous_sector_and_retry_stays_in_the_same_rehearsal() {
    let mut app = isolated_app();
    ask(&mut app, "challenge.start", json!({"kind":"oak"}));
    let d = app.demo.as_mut().unwrap();
    play(&mut d.sim, &mut d.challenge, 1., 60);
    let run = d.challenge.run.as_mut().unwrap();
    assert_eq!(run.sections.len(), 5);
    let first = &run.sections[1];
    let time = round(first.progress.time);
    let sample = first.sim.pose();
    assert!(run.section(Some(0.)).is_none());
    assert_eq!(run.section(Some(time)).unwrap().progress.levels, 1);
    assert_eq!(run.section(Some(time + 0.5)).unwrap().progress.levels, 1);
    run.track.events = vec![[0., 0., time + 0.5, 0., time + 1.]];
    assert_eq!(run.section(None).unwrap().progress.levels, 1);
    run.track.events.insert(0, [0., 0., 0., 1., 0.2]);
    assert!(run.section(None).is_none());
    // Missing the pad is best reviewed at touchdown. The earlier mistakes
    // can still be selected explicitly, with their own previous checkpoint.
    run.result.as_mut().unwrap().status = End::Outside;
    assert_eq!(run.focus(), Some(round(run.state.time)));
    assert_eq!(run.section(None).unwrap().progress.phase, Phase::Home);
    app.demo_paused = true;
    ask(&mut app, "challenge.section", json!({"at":time + 0.5}));
    let attempt = practice(&app);
    assert_eq!(attempt["elapsed"], time);
    assert_eq!(attempt["practice"], true);
    assert_eq!(attempt["canReview"], false);
    assert_eq!(attempt["framed"], Value::Null);
    let d = app.demo.as_ref().unwrap();
    let p = d.sim.pose();
    assert_eq!(
        [sample.e, sample.n, sample.yaw, sample.time],
        [p.e, p.n, p.yaw, p.time]
    );
    app.demo_paused = true;
    ask(&mut app, "challenge.retry", json!({}));
    assert_eq!(practice(&app), attempt);
}

#[test]
fn a_hard_impact_plays_the_fall_before_pausing_and_counts_only_one_contact() {
    let mut sim = Sim::with_world(&demo_snapshot(), World::bundled());
    sim.set_wind(false);
    sim.reset_at_home(false, false);
    let trial = Trial::new("oak", false).unwrap();
    let mut game = Challenges {
        run: Some(Box::new(Run::new(trial, None, &sim.pose()))),
        ..Default::default()
    };
    let bearing = OAK[0].atan2(OAK[1]) - sim.pose().yaw.to_radians();
    let input = SimInput::from_axes([bearing.sin(), bearing.cos(), 0., 0.], 0.);
    let cfg = DemoState::sim_config(&Default::default());
    // At the launch altitude the crown cushions the blow. Drop below the
    // leaves first, then fly straight at the exposed wood.
    for _ in 0..250 {
        let drop = SimInput::from_axes([0., 0., (0.85 - sim.pose().up).clamp(-0.6, 0.6), 0.], 0.);
        sim.step(0.01, &drop, &cfg);
        game.tick(&sim, 0.01);
    }
    let mut falling = false;
    for _ in 0..600 {
        sim.step(0.01, &input, &cfg);
        game.tick(&sim, 0.01);
        if sim.crashed() && sim.airborne() {
            falling = true;
            assert!(!game.finished());
        }
        if game.finished() {
            break;
        }
    }
    assert!(falling && !sim.airborne(), "{:?}", sim.pose());
    let run = game.run.as_ref().unwrap();
    assert_eq!(run.result.unwrap().status, End::Crash);
    assert_eq!(run.state.contacts, 1);
    let review = run.route(&sim);
    let impact = run
        .track
        .events
        .iter()
        .find(|event| event[3] == 1.)
        .unwrap();
    assert_eq!(review["focus"], impact[2]);
    assert!(impact[2] < run.state.time);
    assert_eq!(
        run.track
            .events
            .iter()
            .filter(|event| event[3] == 1.)
            .count(),
        1
    );
}

#[test]
fn leaving_a_course_restores_the_original_field_even_after_a_retry() {
    for close in [false, true] {
        let mut app = isolated_app();
        app.change_site(Landscape::Alba);
        ask(&mut app, "challenge.start", json!({"kind":"pad"}));
        assert_eq!(app.demo_site, Landscape::Encinar);
        app.demo_paused = true;
        ask(&mut app, "challenge.retry", json!({}));
        app.demo_paused = true;
        if close {
            app.toggle_demo();
            assert!(app.demo.is_none());
        } else {
            ask(&mut app, "challenge.free", json!({}));
            let d = app.demo.as_ref().unwrap();
            assert_eq!(d.sim.world().landscape(), Landscape::Alba);
            assert!(!d.challenge.active());
        }
        assert_eq!(app.demo_site, Landscape::Alba);
    }
}

#[test]
fn returning_automatically_cannot_win_and_the_free_flight_keeps_its_own_weather() {
    let mut app = isolated_app();
    app.demo_wind[0] = false;
    ask(&mut app, "challenge.start", json!({"kind":"pad"}));
    let cfg = DemoState::sim_config(&app.settings);
    let d = app.demo.as_mut().unwrap();
    assert!(d.sim.wind_enabled());
    for _ in 0..800 {
        if d.challenge.run.as_ref().unwrap().state.phase == Phase::Home {
            break;
        }
        let input = steer(d.sim.pose(), OUT, OUT);
        d.sim.step(0.01, &input, &cfg);
        d.challenge.tick(&d.sim, 0.01);
    }
    assert_eq!(d.challenge.run.as_ref().unwrap().state.phase, Phase::Home);
    assert!(d.sim.command(Command::GoHome, &cfg).is_none());
    for _ in 0..3000 {
        d.sim.step(0.01, &SimInput::neutral(), &cfg);
        d.challenge.tick(&d.sim, 0.01);
        if d.challenge.finished() {
            break;
        }
    }
    let result = d.challenge.run.as_ref().unwrap().result.unwrap();
    assert_eq!(result.status, End::Assisted);
    assert!(d.challenge.marks.is_empty());
    app.demo_paused = true;
    ask(&mut app, "challenge.free", json!({}));
    let d = app.demo.as_ref().unwrap();
    assert!(!d.sim.wind_enabled() && !d.sim.engaged() && d.sim.airborne());
    assert!(!app.demo_paused && practice(&app).is_null());
}

#[test]
fn the_track_stays_bounded_and_keeps_the_last_position_and_recent_events() {
    let mut trace = Track::default();
    for n in 0..10_000 {
        let p = Pose {
            e: f64::from(n),
            n: 0.,
            ..Pose::default()
        };
        trace.record(&p, p.e, 0., n == 9_999);
        if n % 32 == 0 {
            trace.observe(&p, p.e, Some(Issue::Framing));
        } else {
            trace.observe(&p, p.e, None);
        }
    }
    assert!(trace.points.len() <= 360);
    assert_eq!(trace.points.first().unwrap()[2], 0.);
    assert_eq!(trace.points.last().unwrap()[2], 9_999.);
    assert_eq!(trace.events.len(), 40);
    assert_eq!(trace.events.last().unwrap()[2], 9_984.);
    let ghost = trace.trace();
    assert!(ghost.len() <= 360);
    assert_eq!(ghost.first(), Some(&[0., 0.]));
    assert_eq!(ghost.last(), Some(&[9_999., 0.]));
}

#[test]
fn going_back_over_a_good_arc_does_not_raise_the_score() {
    let trial = Trial::new("oak", true).unwrap();
    let mut state = Progress::new(trial.course);
    let mut fly = |deg, lost: bool| {
        let mut p = oak_pose(f64::from(deg), 7.5);
        if lost {
            p.yaw += 120.;
        }
        state.update(trial, &p, 0.05, false);
        state.frame_percent()
    };
    for deg in 0..=90 {
        fly(deg, false);
    }
    // Half off frame, flown back and then framed all the way again.
    for deg in 91..=180 {
        fly(deg, true);
    }
    for deg in (90..180).rev() {
        fly(deg, true);
    }
    let before = fly(90, false).unwrap();
    for deg in (0..90).rev().chain(1..=90) {
        assert_eq!(fly(deg, false), Some(before));
    }
}

#[test]
fn the_walker_keeps_going_and_scores_nothing_during_a_cancelled_descent() {
    let mut state = Progress::new(Course::Walk);
    let p = Pose::default();
    state.interrupt(&p, 0.05, false);
    assert_eq!((state.walking, state.frame_percent()), (0., None));
    assert!(state.issue.is_none());
    for _ in 0..500 {
        state.interrupt(&p, 0.05, true);
    }
    assert_eq!((state.walking, state.phase), (WALK_S, Phase::Home));
    assert_eq!(state.frame_percent(), Some(0));
    assert!(!state.followed());
    let mut state = Progress::new(Course::Walk);
    state.interrupt(&p, 0.05, true);
    assert!(state.issue == Some(Issue::Framing));
}

#[test]
fn the_reticle_follows_the_published_pose_not_the_simulators() {
    let mut app = isolated_app();
    ask(&mut app, "challenge.start", json!({"kind":"oak"}));
    let d = app.demo.as_ref().unwrap();
    let state = d.challenge.run.as_ref().unwrap().state;
    let mut shown = d.sim.pose();
    let still = json!(state.sight(&shown).screen);
    shown.yaw += 3.;
    *lock(&d.pose) = shown;
    let moved = state.sight(&shown);
    assert!(moved.visible);
    assert_ne!(json!(moved.screen), still);
    assert_eq!(practice(&app)["point"], json!(moved.screen));
    assert_eq!(practice(&app)["spot"], json!(moved.spot));
}

#[test]
fn the_hints_name_the_controls_of_the_device_that_is_flying() {
    let sim = Sim::with_world(&demo_snapshot(), World::bundled());
    let state = Progress::new(Course::Oak);
    let p = oak_pose(10., 8.);
    for (pad, hint) in [
        (false, t("WASD y flechas · Q/E cámara")),
        (true, t("Palancas · LB/RB cámara")),
    ] {
        assert_eq!(cue(&state, &p, state.sight(&p), &sim, pad), hint);
    }
}
