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
        demo("follow", |app| {
            fly(app, "follow", 40, LessonEnd::Stopped);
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
