use super::super::interaction::{demo_app, isolated_app};
use super::*;

fn ask(app: &mut CometaApp, name: &str, args: Value) {
    command(app, name, &Args::of(args)).unwrap();
}

/// One frame of the demo, 50 ms after the last one.
fn advance(app: &mut CometaApp) {
    app.note_frame(960, 600, Instant::now());
    let now = app.demo.as_ref().unwrap().sim_at + Duration::from_millis(50);
    app.tick_demo_at(now);
}

/// Prepares, starts and flies a manoeuvre for some frames, then ends it.
fn fly(app: &mut CometaApp, task: &str, frames: usize, end: LessonEnd) {
    ask(app, "pilot.task", json!({ "to": task }));
    ask(app, "pilot.prepare", json!({}));
    advance(app);
    app.start_lesson();
    assert!(app.guiding());
    for _ in 0..frames {
        advance(app);
    }
    app.stop_lesson(end);
    advance(app);
}

/// Where a vertex of the grid falls on the map right now.
fn place(app: &CometaApp, vertex: [u8; 2]) -> Value {
    let frame = Frame::new(&start(app).pose());
    let [lon, lat] = frame.place(frame.scene(SearchArea::local(vertex)));
    json!({ "lon": lon, "lat": lat })
}

fn draw(app: &mut CometaApp, ring: &[[u8; 2]]) {
    ask(app, "pilot.draw", json!({ "on": true }));
    ask(app, "pilot.clear", json!({}));
    for &vertex in ring {
        let at = place(app, vertex);
        ask(app, "pilot.tap", at);
    }
}

#[test]
fn the_planner_changes_to_the_clearing_only_on_an_explicit_start() {
    let (mut app, _) = demo_app("pilot-scenes");
    for (task, offline) in [("follow", true), ("watch", false), ("drill", false)] {
        app.change_workshop(true);
        if offline {
            app.toggle_demo();
        }
        ask(&mut app, "pilot.task", json!({"to": task}));
        let _ = pilot(&mut app);
        assert!(app.demo_workshop);
        assert_eq!(app.demo.is_none(), offline);
        app.keys.focused = false;
        ask(&mut app, "pilot.prepare", json!({}));
        assert!(app.demo_workshop);
        app.keys.focused = true;
        ask(&mut app, "pilot.prepare", json!({}));
        assert!(!app.demo.as_ref().unwrap().sim.workshop());
        assert!(!app.demo_workshop);
        assert_eq!(app.prepared_lesson(), task != "drill");
        assert_eq!(app.drill_view().is_some(), task == "drill");
        assert!(app.controller.shared().is_none());
    }
}

#[test]
fn the_page_offers_the_chosen_task_without_starting_anything() {
    let mut app = isolated_app();
    let view = pilot(&mut app);
    assert_eq!(view["source"], "offline");
    assert_eq!(view["task"], "follow");
    assert!(view["plan"]["path"].as_array().unwrap().len() > 100);
    ask(&mut app, "pilot.task", json!({ "to": "search" }));
    let view = pilot(&mut app);
    assert_eq!(view["plan"]["area"]["size"], "9x20");
    assert!(view["plan"]["warning"].is_null());
    assert!(app.demo.is_none());
    assert!(command(&mut app, "pilot.task", &Args::of(json!({ "to": "land" }))).is_err());
}

#[test]
fn an_unresolved_cut_blocks_the_manual_exercise_as_well_as_guidance() {
    let mut app = isolated_app();
    app.show_tab(Tab::Autopilot);
    app.snapshot.flew_this_session = true;
    app.snapshot.osd = None;
    app.run_confirm(ConfirmAction::DisconnectInFlight);
    app.pre_frame();
    for drill in [false, true] {
        app.autopilot.drill = drill;
        let page = pilot(&mut app);
        assert_eq!(page["source"], "blocked");
        assert_eq!(page["blocked"]["why"], t(FLIGHT_UNRESOLVED));
        assert!(page["blocked"]["fix"].is_null());
        ask(&mut app, "pilot.prepare", json!({}));
        assert!(app.demo.is_none());
    }
}

#[test]
fn losing_the_link_after_flight_does_not_offer_a_new_simulation() {
    let mut app = isolated_app();
    app.show_tab(Tab::Autopilot);
    app.snapshot.stage = Stage::Disconnected;
    app.snapshot.flew_this_session = true;
    app.snapshot.osd = None;
    assert!(app.maybe_flying());
    let page = pilot(&mut app);
    assert_eq!(page["source"], "connected");
    assert!(page["plan"].is_null());
    assert!(page["observed"].is_object());
    ask(&mut app, "pilot.prepare", json!({}));
    assert!(app.demo.is_none());
}

#[test]
fn a_connected_aircraft_gets_no_plan_and_no_exercise() {
    let mut app = isolated_app();
    app.snapshot.stage = Stage::Live;
    let view = pilot(&mut app);
    assert_eq!(view["source"], "connected");
    assert!(view["plan"].is_null() && view["observed"]["rows"][2]["text"].is_string());
    for task in ["follow", "drill"] {
        ask(&mut app, "pilot.task", json!({ "to": task }));
        ask(&mut app, "pilot.prepare", json!({}));
        assert!(app.demo.is_none() && app.dry);
    }
}

#[test]
fn handles_and_steps_resize_the_rectangle_in_its_own_frame() {
    let mut app = isolated_app();
    ask(&mut app, "pilot.task", json!({ "to": "search" }));
    ask(&mut app, "pilot.size", json!({ "to": "6x12" }));
    ask(&mut app, "pilot.nudge", json!({ "width": 1, "depth": 4 }));
    assert_eq!(app.autopilot.area.dimensions(), (7, 16));
    ask(&mut app, "pilot.nudge", json!({ "width": 9, "depth": 40 }));
    assert_eq!(app.autopilot.area, SearchArea::FULL);
    // The far corner of an 8 × 16 m area: 4 m to the side, 16.5 m ahead.
    let frame = Frame::new(&start(&app).pose());
    let [lon, lat] = frame.place(frame.scene([4., 16.5]));
    ask(
        &mut app,
        "pilot.handle",
        json!({ "edge": "corner", "lon": lon, "lat": lat }),
    );
    assert_eq!(app.autopilot.area, SearchArea::ALL[1]);
    let [lon, lat] = frame.place(frame.scene([3., 3.]));
    ask(
        &mut app,
        "pilot.handle",
        json!({ "edge": "width", "lon": lon, "lat": lat }),
    );
    assert_eq!(app.autopilot.area.dimensions(), (6, 16));
}

#[test]
fn a_drawn_shape_only_replaces_the_area_when_used() {
    let mut app = isolated_app();
    ask(&mut app, "pilot.task", json!({ "to": "search" }));
    draw(&mut app, &[[0, 0], [0, 8], [9, 0], [9, 8]]);
    let view = pilot(&mut app);
    assert_eq!(view["plan"]["draw"]["valid"], false);
    assert_eq!(
        view["plan"]["draw"]["badEdges"].as_array().unwrap().len(),
        2
    );
    ask(&mut app, "pilot.use", json!({}));
    assert_eq!(app.autopilot.area, SearchArea::FULL);
    assert!(app.autopilot.draft.is_some());
    // Nothing is prepared while a shape is half drawn.
    ask(&mut app, "pilot.prepare", json!({}));
    assert!(app.demo.is_none());
    draw(&mut app, &[[0, 0], [9, 0], [9, 8], [0, 8]]);
    ask(&mut app, "pilot.use", json!({}));
    assert_eq!(app.autopilot.area.square_metres(), 72.);
    assert!(app.autopilot.draft.is_none());
    ask(&mut app, "pilot.draw", json!({ "on": true }));
    ask(&mut app, "pilot.clear", json!({}));
    ask(&mut app, "pilot.draw", json!({ "on": false }));
    assert_eq!(app.autopilot.area.square_metres(), 72.);
}

#[test]
fn the_exercise_keeps_its_area_until_a_confirmed_delete_clears_it() {
    let (mut app, dir) = demo_app("pilot-area");
    ask(&mut app, "pilot.task", json!({ "to": "search" }));
    draw(&mut app, &[[0, 0], [9, 0], [9, 16], [0, 16]]);
    ask(&mut app, "pilot.use", json!({}));
    let drawn = app.autopilot.area;
    fly(&mut app, "search", 40, LessonEnd::Manual);
    app.open_lesson_review();
    assert_eq!(review(&mut app)["task"], "search");
    // Adjusting it from the review changes the next exercise, not this one.
    ask(&mut app, "pilot.adjust", json!({}));
    ask(&mut app, "pilot.size", json!({ "to": "6x12" }));
    assert!(app.has_lesson() && !app.reviewing_lesson());
    app.open_lesson_review();
    assert_eq!(app.replaying().unwrap().search_area(), Some(drawn));
    ask(&mut app, "pilot.close", json!({}));
    assert!(app.has_lesson() && review(&mut app).is_null());
    ask(&mut app, "pilot.delete", json!({}));
    assert!(!app.has_lesson());
    drop(app);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn replay_starts_at_the_event_and_only_moves_the_review_cursor() {
    let (mut app, dir) = demo_app("pilot-replay");
    fly(&mut app, "follow", 40, LessonEnd::Lost);
    app.open_lesson_review();
    let flown = app.replaying().unwrap().elapsed();
    let now = Instant::now();
    assert_eq!(app.replay_clock(now), (flown, false));
    assert_eq!(review(&mut app)["end"]["text"], "Se perdió la referencia");
    // Playing from the end starts over.
    app.replay_play(true, now);
    let (at, playing) = app.replay_clock(now + Duration::from_millis(300));
    assert!(playing && (at - 0.3).abs() < 1e-9);
    // Moving the cursor pauses, and it does not restart by itself.
    ask(&mut app, "pilot.seek", json!({ "to": 1.0 }));
    assert_eq!(app.replay_clock(now + Duration::from_secs(1)), (1., false));
    // Neither a window without focus nor a page that stopped looking plays on.
    app.replay_play(true, now);
    app.keys.focused = false;
    assert_eq!(
        app.replay_clock(now + Duration::from_millis(100)),
        (1., false)
    );
    app.keys.focused = true;
    app.replay_play(true, now);
    assert_eq!(app.replay_clock(now + Duration::from_secs(5)), (1., false));
    ask(&mut app, "pilot.seek", json!({ "to": 99 }));
    assert_eq!(app.replay_clock(now).0, flown);
    assert_eq!(app.replaying().unwrap().elapsed(), flown);
    assert_eq!(app.replaying().unwrap().end(), Some(LessonEnd::Lost));
    drop(app);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_crossing_is_only_marked_if_the_exercise_reached_it() {
    let (mut app, dir) = demo_app("pilot-crossing");
    let crossing = |app: &mut CometaApp| {
        app.open_lesson_review();
        let all = review(app)["moments"].as_array().unwrap().clone();
        all.iter().find(|m| m["text"] == "Cruce simulado").cloned()
    };
    fly(&mut app, "watch", 20, LessonEnd::Stopped);
    assert!(crossing(&mut app).is_none());
    fly(&mut app, "watch", 140, LessonEnd::Stopped);
    let moment = crossing(&mut app).unwrap();
    assert_eq!(moment["at"], 5.);
    drop(app);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn repeating_prepares_the_same_manoeuvre_and_still_waits_for_a_second_press() {
    let (mut app, dir) = demo_app("pilot-repeat");
    fly(&mut app, "watch", 10, LessonEnd::Manual);
    app.open_lesson_review();
    ask(&mut app, "pilot.task", json!({ "to": "follow" }));
    ask(&mut app, "pilot.repeat", json!({}));
    assert!(app.prepared_lesson() && !app.guiding() && !app.menu_open);
    assert_eq!(app.autopilot.task, Task::Watch);
    // With the orbit it had, not the one chosen since.
    let flown = json!({ "radius": 3, "clockwise": false });
    ask(&mut app, "pilot.orbit", flown);
    fly(&mut app, "orbit", 10, LessonEnd::Manual);
    ask(
        &mut app,
        "pilot.orbit",
        json!({ "radius": 5, "clockwise": true }),
    );
    app.open_lesson_review();
    ask(&mut app, "pilot.repeat", json!({}));
    assert_eq!(app.autopilot.orbit, Orbit::new(3, false));
    let detail = app.lesson_view().unwrap()["detail"].clone();
    assert_eq!(detail, "3\u{a0}m · Antihorario");
    drop(app);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_manoeuvre_that_would_end_in_a_tree_offers_the_way_back_to_the_clearing() {
    let (mut app, dir) = demo_app("pilot-astray");
    ask(&mut app, "pilot.task", json!({ "to": "follow" }));
    assert!(pilot(&mut app)["plan"]["fix"].is_null());
    fly(&mut app, "follow", 120, LessonEnd::Manual);
    let view = pilot(&mut app);
    assert!(view["blocked"].is_null() && !view["plan"]["warning"].is_null());
    assert_eq!(view["plan"]["fix"], "clearing");
    app.return_to_clearing();
    let plan = &pilot(&mut app)["plan"];
    assert!(plan["warning"].is_null() && plan["fix"].is_null());
    drop(app);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_forecast_battery_landing_offers_a_fresh_start_even_at_the_clearing() {
    let mut app = isolated_app();
    app.settings.batt_land_soc = 20;
    app.toggle_demo();
    ask(&mut app, "pilot.task", json!({ "to": "watch" }));
    let d = app.demo.as_mut().unwrap();
    d.snapshot.batt.as_mut().unwrap().soc = 21;
    d.snapshot.osd.as_mut().unwrap().lon += 0.00002;
    d.sim = Sim::with_world(&d.snapshot, World::bundled());
    // The warning is about the predicted descent with this threshold,
    // not about seeing the number 21 on the gauge.
    app.settings.batt_land_soc = 12;
    assert!(pilot(&mut app)["blocked"].is_null());
    app.settings.batt_land_soc = 20;
    for in_clearing in [false, true] {
        if in_clearing {
            app.return_to_clearing();
        }
        let before = app.demo.as_ref().unwrap().sim.pose();
        let view = pilot(&mut app);
        assert_eq!(view["blocked"]["fix"], "air");
        assert_eq!(view["source"], "blocked");
        assert_eq!(
            view["blocked"]["why"],
            t("El dron simulado aterrizaría por batería baja antes de terminar.")
        );
        assert!(view["plan"]["fix"].is_null() && view["plan"]["warning"].is_null());
        let d = app.demo.as_ref().unwrap();
        assert_eq!(d.sim.pose(), before);
        assert_eq!(d.snapshot.batt.unwrap().soc, 21);
        assert!(!app.prepared_lesson() && !app.guiding());
    }
    // The restart, including its charge, needs the pilot's explicit choice.
    let same_pose = app.demo.as_ref().unwrap().sim.pose();
    ask(&mut app, "pilot.fix", json!({}));
    let d = app.demo.as_ref().unwrap();
    assert_eq!(d.snapshot.batt.unwrap().soc, 100);
    assert_eq!(d.sim.pose(), same_pose);
    assert_eq!(app.settings.batt_land_soc, 20);
    assert_eq!(d.sim.phase(), Phase::Flying);
    assert!(!d.sim.engaged() && !app.guiding() && !app.prepared_lesson());
    let view = pilot(&mut app);
    assert_eq!(view["source"], "simulator");
    assert!(view["plan"]["warning"].is_null() && view["blocked"].is_null());
}

#[test]
fn a_forecast_geofence_landing_is_not_a_battery_warning() {
    let mut app = isolated_app();
    app.settings.geofence_land = true;
    app.settings.geofence_dist_m = 10.;
    app.toggle_demo();
    ask(&mut app, "pilot.task", json!({ "to": "follow" }));
    let view = pilot(&mut app);
    let outcome = &app.autopilot.rehearsed.as_ref().unwrap().1;
    assert_eq!(outcome.end, Some(End::Unavailable));
    assert!(!outcome.battery_landing);
    assert!(view["blocked"].is_null() && view["plan"]["warning"].is_string());
    assert_eq!(app.settings.geofence_dist_m, 10.);
    assert!(app.settings.geofence_land);
}

fn start_loss_trial(app: &mut CometaApp) {
    ask(app, "pilot.task", json!({ "to": "follow" }));
    ask(app, "pilot.prepare", json!({ "timedLoss": true }));
    assert_eq!(app.lesson_view().unwrap()["detail"], "Pérdida a los 12 s");
    app.start_lesson();
    assert!(app.prepared_lesson() && !app.guiding());
    advance(app);
    assert_eq!(app.lesson_view().unwrap()["status"], "Pérdida a los 12 s");
    app.start_lesson();
    assert!(app.guiding());
}

#[test]
fn a_scheduled_loss_ends_at_the_last_simulated_pose_and_waits_for_another_confirmation() {
    let (mut app, dir) = demo_app("pilot-loss");
    start_loss_trial(&mut app);
    for _ in 0..239 {
        advance(&mut app);
    }
    assert!(app.guiding() && app.demo.as_ref().unwrap().virtual_pilot().is_some());
    advance(&mut app);
    assert!(!app.guiding() && app.demo.as_ref().unwrap().virtual_pilot().is_none());
    assert_eq!(app.lesson_view().unwrap()["status"], "Referencia perdida");
    app.stop_lesson(End::Manual);
    advance(&mut app);
    app.open_lesson_review();
    let guide = app.replaying().unwrap();
    assert_eq!(guide.end(), Some(End::Lost));
    assert!((guide.elapsed() - 12.).abs() < 1e-9);
    assert_eq!(guide.samples().last().unwrap().t, guide.elapsed());
    let report = review(&mut app);
    assert_eq!(report["lossAt"], report["length"]);
    assert_eq!(report["moments"][0]["at"], report["lossAt"]);
    assert_eq!(report["moments"][0]["text"], "Se perdió la referencia");
    ask(&mut app, "pilot.task", json!({ "to": "watch" }));
    ask(&mut app, "pilot.repeat", json!({}));
    assert!(app.prepared_lesson() && !app.guiding());
    assert_eq!(app.autopilot.task, Task::Follow);
    assert_eq!(app.lesson_view().unwrap()["detail"], "Pérdida a los 12 s");
    assert!(app.controller.shared().is_none());
    drop(app);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn an_earlier_interruption_keeps_its_cause_and_can_repeat_the_same_trial() {
    let (mut app, dir) = demo_app("pilot-loss-cut");
    for reason in [End::Manual, End::Stopped, End::Unavailable, End::Lost] {
        app.restart_demo(false);
        start_loss_trial(&mut app);
        for _ in 0..239 {
            advance(&mut app);
        }
        // The next frame would reach twelve seconds. Each interruption wins.
        assert!(app.guiding());
        let mut missing = None;
        match reason {
            End::Manual => app.key_axes[2] = 0.7,
            End::Stopped => crate::bridge::ask(&mut app, "sim.pause", json!({})),
            End::Unavailable => missing = app.demo.as_mut().unwrap().snapshot.osd.take(),
            End::Lost => crate::bridge::ask(&mut app, "lesson.lose", json!({})),
            _ => unreachable!(),
        }
        advance(&mut app);
        app.key_axes = [0.; 5];
        for _ in 0..2 {
            advance(&mut app);
        }
        app.open_lesson_review();
        let guide = app.replaying().unwrap();
        assert_eq!(guide.end(), Some(reason));
        assert!((guide.elapsed() - 11.95).abs() < 1e-9);
        assert!(review(&mut app).get("lossAt").is_none());
        if let Some(osd) = missing {
            ask(&mut app, "pilot.repeat", json!({}));
            assert!(!app.prepared_lesson() && !app.guiding());
            app.demo.as_mut().unwrap().snapshot.osd = Some(osd);
            advance(&mut app);
            assert!(!app.prepared_lesson() && !app.guiding());
            app.open_lesson_review();
        }
        ask(&mut app, "pilot.repeat", json!({}));
        assert!(app.prepared_lesson() && !app.guiding(), "{reason:?}");
        assert_eq!(app.lesson_view().unwrap()["detail"], "Pérdida a los 12 s");
    }
    drop(app);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn an_ordinary_loss_at_twelve_seconds_is_not_the_trial_even_after_a_cancelled_preparation() {
    let (mut app, dir) = demo_app("pilot-loss-normal");
    fly(&mut app, "follow", 240, End::Lost);
    ask(&mut app, "pilot.prepare", json!({ "timedLoss": true }));
    assert!(app.prepared_lesson());
    crate::bridge::ask(&mut app, "lesson.cancel", json!({}));
    app.open_lesson_review();
    let report = review(&mut app);
    assert!((report["length"].as_f64().unwrap() - 12.).abs() < 1e-9);
    assert_eq!(report["end"]["text"], "Se perdió la referencia");
    assert!(report.get("lossAt").is_none());
    ask(&mut app, "pilot.repeat", json!({ "timedLoss": true }));
    assert_eq!(app.lesson_view().unwrap()["detail"], "");
    drop(app);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn only_a_local_follow_exercise_accepts_a_scheduled_loss() {
    let mut app = isolated_app();
    for task in ["drill", "orbit", "search", "watch", "follow"] {
        if task == "follow" {
            app.snapshot.stage = Stage::Live;
        }
        ask(&mut app, "pilot.task", json!({ "to": task }));
        ask(&mut app, "pilot.prepare", json!({ "timedLoss": true }));
        assert!(app.demo.is_none() && app.dry && app.controller.shared().is_none());
    }
}

#[test]
fn the_manual_exercise_keeps_its_last_mark() {
    let mut app = isolated_app();
    ask(&mut app, "pilot.task", json!({ "to": "drill" }));
    ask(&mut app, "pilot.prepare", json!({}));
    assert!(app.drill_view().is_some() && !app.menu_open && !app.guiding());
    for _ in 0..1201 {
        advance(&mut app);
    }
    let waiting = app.drill_view().unwrap();
    assert_eq!(waiting["progress"], 0.);
    assert_eq!(waiting["done"], false);
    assert_eq!(app.autopilot.last_drill, None);
    app.key_axes[0] = 0.6;
    advance(&mut app);
    app.key_axes = [0.; 5];
    for _ in 0..1201 {
        advance(&mut app);
    }
    assert!(app.autopilot.last_drill.is_some());
}

#[test]
fn the_manual_fpv_map_starts_where_the_pilot_is_and_points_north() {
    for profile in [
        SimProfile::WhoopAngle,
        SimProfile::WhoopAcro,
        SimProfile::MeteorElrs,
    ] {
        let mut app = isolated_app();
        app.toggle_demo();
        ask(&mut app, "pilot.task", json!({ "to": "drill" }));
        let d = app.demo.as_mut().unwrap();
        let osd = d.snapshot.osd.as_mut().unwrap();
        osd.lon += 0.00004;
        osd.lat -= 0.00003;
        osd.yaw = 135.;
        d.sim = Sim::with_world(&d.snapshot, World::bundled());
        d.sim.set_profile(profile);
        let p = d.sim.pose();
        let frame = Frame::new(&p);
        let plan = forecast(&mut app);
        assert_eq!(plan["start"], json!(frame.place([p.e, p.n])));
        assert_eq!(plan["mark"], json!(frame.place([p.e, p.n + 4.])));
        assert_eq!(plan["bearing"], 0);
        assert_eq!(plan["heading"], p.yaw);
        assert_eq!(
            plan["extent"],
            json!(ring(&frame, [p.e, p.n + 2.], WATCH_RADIUS))
        );
        assert!(!app.guiding() && app.drill_view().is_none());
        ask(&mut app, "pilot.prepare", json!({}));
        assert!(app.drill_view().is_some() && !app.guiding());
        assert_eq!(app.demo.as_ref().unwrap().sim.pose(), p);
        assert!(app.controller.shared().is_none());
    }
}

#[test]
fn a_profile_that_cannot_be_guided_says_how_to_fix_it() {
    let (mut app, dir) = demo_app("pilot-blocked");
    app.set_demo_profile(SimProfile::WhoopAngle);
    let view = pilot(&mut app);
    assert_eq!(view["source"], "blocked");
    assert_eq!(view["blocked"]["fix"], "profile");
    ask(&mut app, "pilot.fix", json!({}));
    assert_eq!(pilot(&mut app)["source"], "simulator");
    drop(app);
    let _ = std::fs::remove_dir_all(dir);
}

/// What the page says and draws of the chosen manoeuvre.
fn forecast(app: &mut CometaApp) -> Value {
    pilot(app)["plan"].take()
}

/// Says 99 s in the forecast already made: whoever reads it again gets it back.
fn stamp(app: &mut CometaApp) -> Value {
    let _ = forecast(app);
    app.autopilot.rehearsed.as_mut().unwrap().1.seconds = 99.;
    forecast(app)
}

#[test]
fn the_forecast_is_made_again_whenever_what_it_depends_on_changes() {
    type Change<'a> = (&'a str, &'a dyn Fn(&mut CometaApp, bool));
    let (mut app, dir) = demo_app("pilot-forecast");
    let usual = app.settings.clone();
    ask(&mut app, "pilot.task", json!({ "to": "search" }));
    let first = forecast(&mut app);
    let changes: [Change; 5] = [
        ("wind", &|app, on| {
            app.demo_wind[0] = !on;
            app.demo.as_mut().unwrap().sim.set_wind(!on);
        }),
        ("sport", &|app, _| app.toggle_sport()),
        ("battery", &|app, on| {
            app.settings.batt_land_soc = if on { 100 } else { usual.batt_land_soc };
        }),
        ("fence", &|app, on| {
            app.settings.geofence_land = on || usual.geofence_land;
            app.settings.geofence_dist_m = if on { 10. } else { usual.geofence_dist_m };
        }),
        ("area", &|app, on| {
            app.autopilot.area = SearchArea::ALL[if on { 0 } else { 2 }];
        }),
    ];
    for (what, change) in changes {
        assert_eq!(stamp(&mut app)["facts"][2]["value"], "99\u{a0}s");
        change(&mut app, true);
        let other = forecast(&mut app);
        assert_ne!(other["path"], first["path"], "{what}");
        assert_ne!(other["facts"][2]["value"], "99\u{a0}s", "{what}");
        change(&mut app, false);
        assert_eq!(forecast(&mut app), first, "{what}");
    }
    // The gusts go by the clock: from the same spot, later, it is another flight.
    ask(&mut app, "pilot.prepare", json!({}));
    advance(&mut app);
    app.start_lesson();
    for _ in 0..40 {
        advance(&mut app);
    }
    app.return_to_clearing();
    let later = forecast(&mut app);
    assert_eq!(later["start"], first["start"]);
    assert_ne!(later["path"], first["path"]);
    drop(app);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn opening_the_simulator_keeps_the_forecast_made_before() {
    for wind in [true, false] {
        for task in ["follow", "watch", "search", "orbit"] {
            let mut app = isolated_app();
            app.demo_wind[0] = wind;
            ask(&mut app, "pilot.task", json!({ "to": task }));
            let before = stamp(&mut app);
            app.toggle_demo();
            app.change_workshop(false);
            assert_eq!(forecast(&mut app), before, "{task}, wind {wind}");
        }
    }
}

#[test]
fn from_the_workshop_or_a_challenge_the_forecast_is_already_the_one_of_the_clearing() {
    let mut app = isolated_app();
    app.toggle_demo();
    ask(&mut app, "pilot.task", json!({ "to": "search" }));
    app.change_workshop(true);
    app.toggle_sport();
    let before = stamp(&mut app);
    app.change_workshop(false);
    assert_eq!(forecast(&mut app), before, "workshop");

    let mut app = isolated_app();
    app.demo_wind[0] = false;
    app.toggle_demo();
    app.demo_paused = true;
    ask(&mut app, "pilot.task", json!({ "to": "search" }));
    let args = Args::of(json!({ "kind": "pad" }));
    crate::app::challenge::command(&mut app, "challenge.start", &args).unwrap();
    assert!(app.demo.as_ref().unwrap().sim.wind_enabled());
    let before = stamp(&mut app);
    app.demo.as_mut().unwrap().leave_challenge([false; 2]);
    assert!(!app.demo.as_ref().unwrap().sim.wind_enabled());
    assert_eq!(forecast(&mut app), before, "challenge");
}

#[test]
fn from_the_same_instant_it_flies_exactly_what_was_forecast() {
    let (mut app, dir) = demo_app("pilot-exact");
    for (wind, sport) in [(true, false), (false, false), (true, true), (false, true)] {
        app.demo.as_mut().unwrap().sim.set_sport(sport);
        for (task, name) in TASKS {
            app.demo_wind[0] = wind;
            app.restart_demo(false);
            ask(&mut app, "pilot.task", json!({ "to": name }));
            ask(&mut app, "pilot.prepare", json!({}));
            advance(&mut app);
            let cfg = DemoState::sim_config(&app.settings);
            let foreseen = Run::simulate(app.autopilot.setup(), start(&app), &cfg);
            app.start_lesson();
            while app.guiding() {
                advance(&mut app);
            }
            let flown = app.demo.as_ref().unwrap().lesson.guide().unwrap();
            assert_eq!(flown.task(), task);
            assert_eq!(
                flown.end(),
                Some(End::Complete),
                "{name}, wind {wind}, sport {sport}"
            );
            assert_eq!(
                flown.samples(),
                foreseen.samples(),
                "{name}, wind {wind}, sport {sport}"
            );
            assert!(
                flown.passes().eq(foreseen.passes()),
                "{name}, wind {wind}, sport {sport}"
            );
        }
    }
    drop(app);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn an_orbit_without_an_entry_has_no_radial_error_measurement() {
    let guide = Guide::new(Task::Orbit, &clearing());
    assert_eq!(guide.passes().next().unwrap().entered, None);
    assert_eq!(facts(&guide)[2]["value"], "—");
}

#[test]
fn an_orbit_goes_round_the_way_the_pilot_asks_within_its_limits() {
    let mut app = isolated_app();
    ask(&mut app, "pilot.task", json!({ "to": "orbit" }));
    let plan = forecast(&mut app);
    assert_eq!(
        plan["orbit"],
        json!({ "radius": 4., "radii": [3, 4, 5], "clockwise": true })
    );
    assert_eq!(plan["arrows"].as_array().unwrap().len(), 4);
    // Seen from the drone, clockwise leaves by the left of the centre.
    let side = |plan: &Value| {
        let frame = Frame::new(&clearing().pose());
        let at = |place: &Value| frame.local([0, 1].map(|i| place[i].as_f64().unwrap()));
        let path = plan["path"].as_array().unwrap();
        at(&path[path.len() / 4])[0]
    };
    assert!(side(&plan) < -2.);
    for (radius, taken) in [(-3., 3.), (0., 3.), (4.9, 4.), (99., 5.)] {
        ask(
            &mut app,
            "pilot.orbit",
            json!({ "radius": radius, "clockwise": false }),
        );
        let plan = forecast(&mut app);
        assert_eq!(plan["orbit"]["radius"], taken);
        assert_eq!(plan["orbit"]["clockwise"], false);
        assert!(side(&plan) > 2.);
    }
    for args in [
        json!({}),
        json!({ "radius": 4 }),
        json!({ "radius": "4", "clockwise": true }),
    ] {
        assert!(command(&mut app, "pilot.orbit", &Args::of(args)).is_err());
    }
    assert_eq!(app.autopilot.orbit, Orbit::new(5, false));
    assert!(app.demo.is_none());
}

#[test]
fn the_review_has_the_exact_instants_of_every_pass() {
    let (mut app, dir) = demo_app("pilot-passes");
    for (task, all, words) in [
        ("search", 5, "Pasada ~ de ~"),
        ("orbit", 4, "Cuarto de vuelta ~ de ~"),
    ] {
        app.restart_demo(false);
        fly(&mut app, task, 900, LessonEnd::Stopped);
        app.open_lesson_review();
        let view = review(&mut app);
        assert_eq!(view["end"]["text"], "Maniobra completada", "{task}");
        assert_eq!(view["facts"][1]["value"], format!("{all}/{all}"));
        let rows = view["passes"].as_array().unwrap();
        let guide = app.replaying().unwrap();
        assert_eq!((rows.len(), guide.passes().count()), (all, all));
        let mut last = 0.;
        for (i, (row, pass)) in rows.iter().zip(guide.passes()).enumerate() {
            assert_eq!(row["label"], fill(words, &[&(i + 1), &all]));
            assert_eq!(row["from"].as_f64(), pass.entered);
            assert_eq!(row["to"].as_f64(), pass.completed);
            let (from, to) = (pass.entered.unwrap(), pass.completed.unwrap());
            assert!(last <= from && from < to && to <= guide.elapsed());
            // The quarters of an orbit follow each other without a gap.
            assert!(task == "search" || i == 0 || last == from);
            last = to;
        }
        if task == "search" {
            let rows = rows.clone();
            let mut now = |at: &Value| {
                ask(&mut app, "pilot.seek", json!({ "to": at }));
                playhead(&mut app)["now"].clone()
            };
            assert_eq!(now(&json!(0)), "0 de 5 pasadas");
            assert_eq!(now(&rows[1]["from"]), "Pasada 2 de 5");
            assert_eq!(now(&rows[1]["to"]), "2 de 5 pasadas");
            assert_eq!(now(&json!(99)), "5 de 5 pasadas");
        }
    }
    // Stopped half way: one pass is left open and the rest were never flown.
    app.restart_demo(false);
    fly(&mut app, "orbit", 160, LessonEnd::Manual);
    app.open_lesson_review();
    let view = review(&mut app);
    let state = |row: &Value| [row["from"].is_number(), row["to"].is_number()];
    let rows = view["passes"].as_array().unwrap();
    assert_eq!(
        Vec::from_iter(rows.iter().map(state)),
        [[true, true], [true, false], [false, false], [false, false]]
    );
    assert_eq!(rows[3]["time"], "—");
    drop(app);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_replay_changes_speed_from_where_it_is() {
    let (mut app, dir) = demo_app("pilot-speed");
    fly(&mut app, "orbit", 200, LessonEnd::Stopped);
    app.open_lesson_review();
    assert_eq!(playhead(&mut app)["speed"], 1.);
    let now = Instant::now();
    let later = |ms| now + Duration::from_millis(ms);
    app.replay_play(true, now);
    // What was played until the change keeps the speed it had.
    app.replay_speed(4., later(200));
    let (at, playing) = app.replay_clock(later(300));
    assert!(playing && (at - 0.6).abs() < 1e-9, "{at}");
    app.replay_speed(0.5, later(300));
    assert!((app.replay_clock(later(500)).0 - 0.7).abs() < 1e-9);
    // It never runs past the end, and only the page's four speeds are taken.
    app.replay_speed(4., later(500));
    let end = app.replaying().unwrap().elapsed();
    ask(&mut app, "pilot.seek", json!({ "to": end - 0.1 }));
    app.replay_play(true, later(600));
    assert_eq!(app.replay_clock(later(900)), (end, false));
    for x in [json!(3), json!(0), json!(-1), json!("2")] {
        assert!(command(&mut app, "pilot.speed", &Args::of(json!({ "x": x }))).is_err());
    }
    assert_eq!(playhead(&mut app)["speed"], 4.);
    ask(&mut app, "pilot.speed", json!({ "x": 2 }));
    assert_eq!(playhead(&mut app)["speed"], 2.);
    // The nose is the one it had, not the way it was going.
    let samples = app.replaying().unwrap().samples().to_vec();
    ask(&mut app, "pilot.seek", json!({ "to": samples[40].t }));
    let heading = playhead(&mut app)["heading"].as_f64().unwrap();
    assert!((heading - samples[40].yaw).abs() < 1e-6);
    drop(app);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn replay_keeps_the_weather_of_each_recording() {
    let (mut app, dir) = demo_app("pilot-wind-replay");
    for wind in [true, false] {
        app.restart_demo(false);
        app.demo_wind = [wind; 2];
        app.demo.as_mut().unwrap().sim.set_wind(wind);
        fly(&mut app, "follow", 40, LessonEnd::Stopped);
        app.demo.as_mut().unwrap().sim.set_wind(!wind);
        app.open_lesson_review();
        let camera = command(&mut app, "pilot.camera", &Args::of(json!({})))
            .unwrap()
            .unwrap();
        assert_eq!(camera["wind"], wind);
        assert_eq!(app.demo.as_ref().unwrap().sim.wind_enabled(), !wind);
    }
    drop(app);
    let _ = std::fs::remove_dir_all(dir);
}

/// The page draws the exercise again with these numbers: they must be the ones
/// the simulator's camera had, and asking for them must not touch anything.
#[test]
fn the_camera_of_the_review_is_the_one_the_simulator_had() {
    let (mut app, dir) = demo_app("pilot-camera");
    let get = |app: &mut CometaApp| {
        command(app, "pilot.camera", &Args::of(json!({})))
            .unwrap()
            .unwrap()
    };
    let vector = |v: &Value| -> Vec<f64> { serde_json::from_value(v.clone()).unwrap() };
    let apart = |a: &[f64], b: &[f64]| {
        assert_eq!(a.len(), b.len());
        a.iter()
            .zip(b)
            .map(|(a, b)| (a - b).powi(2))
            .sum::<f64>()
            .sqrt()
    };
    for (task, name) in TASKS {
        app.restart_demo(false);
        ask(&mut app, "pilot.task", json!({ "to": name }));
        ask(&mut app, "pilot.prepare", json!({}));
        advance(&mut app);
        app.start_lesson();
        let mut truth = Vec::new();
        for _ in 0..320 {
            let demo = app.demo.as_ref().unwrap();
            let guide = demo.lesson.guide().unwrap();
            truth.push((guide.elapsed(), demo.sim.pose()));
            advance(&mut app);
        }
        app.stop_lesson(LessonEnd::Stopped);
        assert!(get(&mut app).is_null(), "{name}: only in its review");
        app.open_lesson_review();
        ask(&mut app, "pilot.seek", json!({ "to": 1.5 }));
        let state = |app: &mut CometaApp| {
            let demo = app.demo.as_ref().unwrap();
            let still = (demo.seq, demo.sim.pose(), app.demo_paused, app.menu_open);
            (still, playhead(app), review(app), pilot(app))
        };
        let before = state(&mut app);
        let camera = get(&mut app);
        assert!(state(&mut app) == before, "{name}: it touched the session");

        let guide = app.replaying().unwrap();
        let rows = camera["samples"].as_array().unwrap();
        assert_eq!(rows.len(), guide.samples().len());
        let mut checked = 0;
        for (row, sample) in rows.iter().zip(guide.samples()) {
            assert_eq!(row["t"], sample.t);
            let mark = vector(&row["mark"]);
            assert_eq!(mark[..2], sample.target);
            let drone = vector(&row["drone"]);
            assert_eq!(drone[..2], sample.drone);
            let visitor = guide.visitor_at(sample.t);
            let walker = if task == Task::Follow {
                Some(sample.target)
            } else {
                visitor
            };
            assert_eq!(row["walker"].is_null(), walker.is_none());
            if let Some(at) = walker {
                assert_eq!(vector(&row["walker"])[..2], at);
            }
            // The simulator's own frame at that instant.
            let Some((_, pose)) = truth.iter().find(|(t, _)| (t - sample.t).abs() < 1e-9) else {
                continue;
            };
            let [at, f, u] = ["at", "f", "u"].map(|axis| vector(&row[axis]));
            let real = View::new(pose);
            assert!(apart(&f, &real.f) < 2e-3 && apart(&u, &real.u) < 2e-3);
            // Without its wobble, a tenth of a degree at most, nothing is left.
            let real = View::new(&Pose {
                shake: 0.,
                jolt: 0.,
                ..*pose
            });
            for (drawn, real) in [(at, real.pos), (f, real.f), (u, real.u)] {
                assert!(apart(&drawn, &real) < 1e-9, "{name} at {}", sample.t);
            }
            assert!((drone[2] - pose.up).abs() < 1e-9);
            assert_eq!(camera["tan"], pose.hfov_tan());
            checked += 1;
        }
        assert!(checked > 100, "{name}: {checked} of {}", rows.len());
        app.set_lesson_review(false);
    }
    drop(app);
    let _ = std::fs::remove_dir_all(dir);
    let mut real = isolated_app();
    real.snapshot.stage = Stage::Live;
    assert!(get(&mut real).is_null(), "never with an aircraft");
}

#[test]
fn only_a_clock_that_ran_out_says_so() {
    let (mut app, dir) = demo_app("pilot-late");
    ask(&mut app, "pilot.task", json!({ "to": "orbit" }));
    for cut in [true, false] {
        // From so high that coming down leaves no time for the whole turn.
        app.show_cockpit();
        app.restart_demo(false);
        advance(&mut app);
        app.key_axes[1] = 1.;
        for _ in 0..600 {
            advance(&mut app);
        }
        app.key_axes = [0.; 5];
        let plan = forecast(&mut app);
        assert_eq!(plan["warning"], "Desde aquí la maniobra no llega al final");
        assert_eq!(plan["fix"], "clearing");
        ask(&mut app, "pilot.prepare", json!({}));
        advance(&mut app);
        app.start_lesson();
        for _ in 0..899 {
            advance(&mut app);
        }
        assert!(app.guiding());
        if cut {
            // The telemetry goes a twentieth of a second before the time does.
            app.demo.as_mut().unwrap().snapshot.osd = None;
        }
        for _ in 0..3 {
            advance(&mut app);
        }
        let words = if cut {
            "Simulación interrumpida"
        } else {
            "Se acabó el tiempo"
        };
        assert_eq!(app.lesson_view().unwrap()["status"], words);
        app.open_lesson_review();
        let view = review(&mut app);
        assert_eq!(view["end"]["text"], words);
        let last = view["moments"].as_array().unwrap().last().unwrap();
        assert_eq!(last["text"], words);
        assert!(view["length"].as_f64().unwrap() > 44.9);
    }
    drop(app);
    let _ = std::fs::remove_dir_all(dir);
}

/// Every shape the three slices can take.
pub(super) fn scenes() -> Vec<CometaApp> {
    let bare = |set: fn(&mut CometaApp)| {
        let mut app = isolated_app();
        set(&mut app);
        app
    };
    let demo = |tag: &str, set: fn(&mut CometaApp)| {
        let (mut app, _) = demo_app(&format!("pilot-scene-{tag}"));
        set(&mut app);
        app
    };
    vec![
        bare(|_| {}),
        bare(|app| ask(app, "pilot.task", json!({ "to": "watch" }))),
        bare(|app| {
            app.autopilot.last_drill = Some(95);
            ask(app, "pilot.task", json!({ "to": "drill" }));
        }),
        bare(|app| {
            ask(app, "pilot.task", json!({ "to": "search" }));
            draw(app, &[[0, 0], [0, 8], [9, 0], [9, 8], [0, 8]]);
        }),
        bare(|app| {
            ask(app, "pilot.task", json!({ "to": "search" }));
            draw(app, &[[0, 0], [9, 0], [9, 8]]);
        }),
        bare(|app| ask(app, "pilot.task", json!({ "to": "orbit" }))),
        bare(|app| app.snapshot.stage = Stage::Live),
        demo("blocked", |app| {
            app.set_demo_profile(SimProfile::WhoopAngle)
        }),
        demo("search", |app| {
            fly(app, "search", 300, LessonEnd::Manual);
            app.open_lesson_review();
        }),
        demo("watch", |app| {
            fly(app, "watch", 140, LessonEnd::Lost);
            app.open_lesson_review();
        }),
        demo("orbit", |app| {
            fly(app, "orbit", 160, LessonEnd::Manual);
            app.open_lesson_review();
        }),
        demo("follow", |app| {
            fly(app, "follow", 40, LessonEnd::Stopped);
            app.open_lesson_review();
        }),
        demo("trial", |app| {
            start_loss_trial(app);
            for _ in 0..240 {
                advance(app);
            }
            app.open_lesson_review();
        }),
    ]
}

#[test]
fn the_review_is_laid_out_as_it_was_flown_not_as_the_drone_faces_now() {
    let (mut app, dir) = demo_app("pilot-heading");
    ask(&mut app, "pilot.task", json!({ "to": "search" }));
    let planned = pilot(&mut app)["plan"]["bearing"].clone();
    // The search ends with the drone facing another way than it started.
    fly(&mut app, "search", 900, LessonEnd::Stopped);
    assert!((app.demo.as_ref().unwrap().sim.pose().yaw - 345.).abs() > 1.);
    app.open_lesson_review();
    assert_eq!(review(&mut app)["bearing"], planned);
    drop(app);
    let _ = std::fs::remove_dir_all(dir);
}

/// A local restart must not carry the simulator's controls into a real session.
#[test]
fn starting_again_only_releases_the_virtual_vehicle() {
    let (mut app, dir) = demo_app("review-safety");
    advance(&mut app);
    app.set_dry(true);
    assert_eq!(pilot(&mut app)["blocked"]["fix"], "air");
    ask(&mut app, "pilot.fix", json!({}));
    ask(&mut app, "pilot.prepare", json!({}));
    advance(&mut app);
    assert!(app.prepared_lesson(), "the card went away by itself");
    app.start_lesson();
    assert!(app.guiding());
    app.toggle_demo();
    assert!(app.demo.is_none() && !app.guiding());
    assert!(app.dry && app.snapshot.dry);
    drop(app);
    std::fs::remove_dir_all(dir).ok();
}

fn leaning(lx: f64) -> Option<GamepadReading> {
    Some(GamepadReading {
        lx,
        ly: 0.,
        rx: 0.,
        ry: 0.,
        lt: 0.,
        rt: 0.,
        buttons: 0,
        packet: 1,
        slot: Some(0),
    })
}

#[test]
fn a_stick_off_centre_keeps_the_prepared_exercise_waiting() {
    let (mut app, dir) = demo_app("review-stick");
    app.settings.input_source = InputSource::Gamepad;
    app.pad_reading = leaning(0.3);
    ask(&mut app, "pilot.prepare", json!({}));
    for _ in 0..3 {
        advance(&mut app);
    }
    assert!(app.prepared_lesson(), "the card went away by itself");
    app.start_lesson();
    assert!(!app.guiding());
    app.pad_reading = leaning(0.);
    advance(&mut app);
    app.start_lesson();
    assert!(app.guiding());
    // Under way, the same stick takes over.
    app.pad_reading = leaning(0.3);
    advance(&mut app);
    assert!(!app.guiding());
    drop(app);
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn the_start_button_is_only_on_when_it_would_start() {
    for (drift, can) in [(0.05, true), (0.08, false)] {
        let (mut app, dir) = demo_app("review-drift");
        app.settings.input_source = InputSource::Keyboard;
        app.pad_reading = leaning(drift);
        ask(&mut app, "pilot.prepare", json!({}));
        advance(&mut app);
        assert_eq!(app.lesson_view().unwrap()["start"]["can"], can, "{drift}");
        app.start_lesson();
        assert_eq!(app.guiding(), can, "{drift}");
        drop(app);
        std::fs::remove_dir_all(dir).ok();
    }
}

/// With the wind already on, «Con viento» is the flight that the page forecasts.
#[test]
fn the_windy_copy_is_the_flight_that_follows() {
    let (mut app, dir) = demo_app("review-wind");
    advance(&mut app);
    app.key_axes = [0., 0., 0., 1., 0.];
    for _ in 0..12 {
        advance(&mut app);
    }
    app.key_axes = [0.; 5];
    app.show_tab(Tab::Autopilot);
    ask(&mut app, "pilot.task", json!({ "to": "orbit" }));
    let run = rehearse(&mut app).1;
    let shown = wind_trial::compare(&app).unwrap();
    assert_eq!(shown["wind"]["seconds"], run.seconds);
    drop(app);
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn preview_on_each_landscape_is_an_offline_flight_on_a_copy() {
    let mut app = isolated_app();
    app.show_tab(Tab::Autopilot);
    for site in Landscape::NEW {
        app.change_site(site);
        assert!(app.demo.is_none());
        let view = pilot(&mut app);
        assert_eq!(view["site"], site.id());
        assert_eq!(view["chart"]["corners"].as_array().unwrap().len(), 4);
        for (_, id) in TASKS {
            ask(&mut app, "pilot.task", json!({"to":id}));
            app.demo_wind[0] = false;
            let calm = preview(&app, false).expect("calm camera");
            assert_eq!(calm["complete"], true, "calm {site:?}/{id}");
            assert!(calm["samples"]
                .as_array()
                .unwrap()
                .iter()
                .all(|s| s["air"] == json!([0.0, 0.0, 0.0])));
            app.demo_wind[0] = true;
            let film = preview(&app, false).expect("forecast camera");
            assert!(film["samples"]
                .as_array()
                .unwrap()
                .iter()
                .any(|s| s["air"][0].as_f64().unwrap() > 0.1));
            assert_eq!(film["site"], site.id());
            assert!(film["samples"].as_array().unwrap().len() > 40);
            assert_eq!(film["complete"], true, "{site:?}/{id}");
            if id == "follow" {
                let lost = preview(&app, true).expect("loss rehearsal");
                assert_eq!(lost["lost"], true);
                assert_eq!(lost["complete"], false);
                let end = lost["samples"].as_array().unwrap().last().unwrap()["t"]
                    .as_f64()
                    .unwrap();
                assert!((end - 12.).abs() < 0.051);
            } else {
                assert!(preview(&app, true).is_none());
            }
            assert!(app.demo.is_none() && app.dry && !app.guiding());
        }
    }
    app.snapshot.stage = Stage::Live;
    assert!(preview(&app, false).is_none());
    assert!(pilot(&mut app).get("chart").is_none());
}

#[test]
#[ignore = "exports local Autopilot plans for the offline UI integration test"]
fn export_simulator_fields_for_autopilot() {
    let root = std::path::PathBuf::from(std::env::var_os("COMETA_SCENE_EXPORT").unwrap());
    let mut app = isolated_app();
    app.show_tab(Tab::Autopilot);
    for (site, task) in Landscape::NEW
        .into_iter()
        .zip(["orbit", "follow", "search"])
    {
        let dir = root.join(site.id());
        std::fs::create_dir_all(&dir).unwrap();
        app.change_site(site);
        ask(&mut app, "pilot.task", json!({"to":task}));
        app.demo_wind[0] = true;
        let mut indoors = json!({});
        if site == Landscape::Salina {
            for room in ["room", "loft", "museum", "garage"] {
                let args = Args::of(
                    json!({"room":room,"points":indoor::routes(None)[room][0],"speed":1.15}),
                );
                indoors[room] = indoor::trial(&app, &args).unwrap();
            }
        }
        let fixtures = json!({"pilot":pilot(&mut app),"forecast":preview(&app,false).unwrap(),"indoors":indoors});
        std::fs::write(
            dir.join("trial.json"),
            serde_json::to_vec(&fixtures).unwrap(),
        )
        .unwrap();
    }
}

#[test]
fn assisted_rehearsals_include_terrain_lift_on_all_new_landscapes() {
    let mut app = isolated_app();
    app.show_tab(Tab::Autopilot);
    for (site, task) in Landscape::NEW
        .into_iter()
        .zip(["orbit", "follow", "search"])
    {
        app.change_site(site);
        app.demo_wind[0] = true;
        ask(&mut app, "pilot.task", json!({"to":task}));
        let film = preview(&app, false).unwrap();
        assert_eq!(film["complete"], true, "{site:?}");
        assert!(
            film["samples"]
                .as_array()
                .unwrap()
                .iter()
                .any(|s| s["air"][2].as_f64().unwrap().abs() > 1e-6),
            "{site:?}"
        );
    }
}

#[test]
fn changing_sites_discards_the_old_flight_and_rehearses_in_the_new_world() {
    let (mut app, _dir) = demo_app("landscape-change");
    for site in Landscape::NEW {
        app.change_site(site);
        let before = app.demo.as_ref().unwrap().sim.pose();
        let (_, run) = rehearse(&mut app);
        assert_eq!(run.end, Some(End::Complete));
        assert_eq!(app.autopilot.rehearsed.as_ref().unwrap().0 .5, site);
        assert_eq!(app.demo.as_ref().unwrap().sim.pose(), before);
        fly(&mut app, "orbit", 40, LessonEnd::Stopped);
        assert_eq!(app.demo.as_ref().unwrap().sim.world().landscape(), site);
    }
}

#[test]
fn indoor_flights_use_feedback_clear_the_solids_and_never_prepare_an_order() {
    let mut app = isolated_app();
    app.show_tab(Tab::Autopilot);
    let plans = indoor::routes(None);
    let mut wrong = vec![];
    for room in ["loft", "museum", "garage", "room"] {
        for (i, points) in plans[room].as_array().unwrap().iter().enumerate() {
            for speed in [0.5, 1.15, 1.6] {
                let args = Args::of(json!({"room":room,"points":points,"speed":speed}));
                let film = command(&mut app, "pilot.indoor", &args).unwrap().unwrap();
                if film["complete"] != true {
                    wrong.push(format!(
                        "{room} {i} {speed} {:?} {} {}",
                        film["end"],
                        film["reached"],
                        film["samples"]
                            .as_array()
                            .and_then(|s| s.last())
                            .unwrap_or(&Value::Null)["drone"]
                    ));
                    continue;
                }
                assert_eq!(film["interior"], room);
                assert!(film["nearest"].as_f64().unwrap() > 0.09);
                assert_eq!(film["reached"], points.as_array().unwrap().len());
                let shots = film["samples"].as_array().unwrap();
                assert!(shots
                    .windows(2)
                    .all(|p| p[1]["t"].as_f64() > p[0]["t"].as_f64()));
                assert!(app.demo.is_none() && app.dry && !app.guiding());
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
#[test]
fn indoor_plan_stops_at_obstacles_rejects_bad_data_and_requires_a_local_session() {
    let mut app = isolated_app();
    app.show_tab(Tab::Autopilot);
    let route = |points: Value| Args::of(json!({"room":"garage","points":points,"speed":1.1}));
    for bad in [
        json!([]),
        json!([[0, 15, 2]]),
        json!([[0, 0, -1]]),
        json!([[1, 2]]),
        json!([[0, 1, "1"]]),
        json!(vec![[1, 2, 3]; 9]),
    ] {
        assert!(command(&mut app, "pilot.indoor", &route(bad)).is_err());
    }
    let wall = route(json!([[0, 10, 1.12]]));
    let film = indoor::trial(&app, &wall).unwrap();
    assert_eq!(film["end"], "clearance");
    assert_eq!(film["complete"], false);
    assert_eq!(film["reached"], 0);
    assert!(film["nearest"].as_f64().unwrap() > 0.);
    app.snapshot.stage = Stage::Live;
    assert!(indoor::trial(&app, &wall).unwrap().is_null());
    assert!(app.demo.is_none());
    let (active, _dir) = demo_app("indoor-preview");
    let sim = &active.demo.as_ref().unwrap().sim;
    let before = sim.pose();
    assert_eq!(indoor::trial(&active, &wall).unwrap()["end"], "clearance");
    assert_eq!(active.demo.as_ref().unwrap().sim.pose(), before);
    assert!(!active.guiding());
}
