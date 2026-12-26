use super::super::interaction::{demo_app, isolated_app, key};
use super::*;
use crate::bridge::Outbox;
use crate::keys::Key;

fn connected() -> CometaApp {
    let mut app = isolated_app();
    app.auto_connect = None;
    app.page.out = Some(Arc::new(Outbox::default()));
    app
}

fn say(app: &mut CometaApp, report: &str) {
    message(app, &[&[1u8][..], report.as_bytes()].concat());
}

const DRAWS: &str = r#"{"state":"on","w":1280,"h":720,"fps":60,"gpu":"test","ms":[16.7]}"#;

fn picture(age_ms: u32, shade: u8, bytes: usize) -> Vec<u8> {
    let mut out = vec![2, 0, 0, 0];
    out.extend(age_ms.to_le_bytes());
    out.resize(8 + bytes, shade);
    out
}

fn on_core(app: &CometaApp) -> bool {
    matches!(app.demo.as_ref().unwrap().fpv, Some(DemoFeed::Cpu(_)))
}

#[test]
fn a_breeze_before_the_first_command_does_not_spend_flight_time() {
    let mut app = connected();
    key(&mut app, Key::F9);
    say(&mut app, DRAWS);
    app.tend_camera();
    let start = pose(&mut app);
    let after = |app: &mut CometaApp, ms| {
        let tick = app.demo.as_ref().unwrap().sim_at + Duration::from_millis(ms);
        app.tick_demo_at(tick);
        pose(app)
    };
    let advance = |app: &mut CometaApp| after(app, 100);
    let idle = advance(&mut app);
    assert_eq!(idle["preflight"], 0.1);
    // Its clock is that of the pose, not that of the last whole step.
    assert_eq!(after(&mut app, 7)["preflight"], 0.107);
    let idle = after(&mut app, 3);
    // It sways and asks for a new picture, without starting the flight.
    assert_eq!(idle["time"], start["time"]);
    assert_ne!(idle["drone"], start["drone"]);
    assert_ne!(idle["seq"], start["seq"]);
    assert!(idle["gesture"].is_null());
    assert!(!app.demo.as_ref().unwrap().sim.engaged());
    app.demo_paused = true;
    assert_eq!(advance(&mut app), idle);
    app.resume_demo();
    advance(&mut app);
    app.key_axes[2] = 0.7;
    let flying = advance(&mut app);
    let later = advance(&mut app);
    assert_eq!(later["preflight"], flying["preflight"]);
    assert!(later["time"].as_f64().unwrap() > flying["time"].as_f64().unwrap());
}

#[test]
fn the_ground_observer_is_optional_local_and_never_part_of_a_video_feed() {
    let mut app = connected();
    key(&mut app, Key::C);
    assert!(app.observer_view().is_none());
    key(&mut app, Key::F9);
    say(&mut app, DRAWS);
    app.tend_camera();
    let start = pose(&mut app);
    assert!(start["observer"].is_null());
    let before = app.demo.as_ref().unwrap().sim.pose();
    key(&mut app, Key::C);
    let side = pose(&mut app);
    assert_eq!(before, app.demo.as_ref().unwrap().sim.pose());
    assert_ne!(side["epoch"], start["epoch"]);
    for field in ["at", "f", "r", "u", "tan", "time", "drone"] {
        assert_eq!(start[field], side[field], "{field}");
    }
    let observer = &side["observer"];
    assert_eq!(observer["whoop"], false);
    assert_eq!(observer["eye"][1], -2.7);
    assert_eq!(observer["angles"][0], before.yaw);
    assert_eq!(observer["shafts"].as_array().unwrap().len(), 4);
    app.settings.detect = true;
    assert!(pose(&mut app)["observer"].is_null());
    assert!(app.observer_view().is_none());
    app.settings.detect = false;
    app.change_workshop(true);
    app.set_demo_profile(cometa_core::demo_sim::SimProfile::MeteorElrs);
    app.set_observer_view(true);
    let indoor = pose(&mut app);
    assert_eq!(indoor["observer"]["eye"], json!([0., -2.7, 1.65]));
    assert_eq!(indoor["observer"]["whoop"], true);
    assert_eq!(indoor["observer"]["shafts"], json!([0., 0., 0., 0.]));
    app.hand_camera(false);
    assert!(app.observer_view().is_none());
    assert!(!app.demo.as_ref().unwrap().observer);
    assert!(app.controller.shared().is_none());
}

#[test]
fn the_first_demo_waits_for_the_page_but_not_for_ever() {
    let mut app = connected();
    key(&mut app, Key::F9);
    assert!(app.page_draws() && !app.scene_ready());
    say(&mut app, r#"{"state":"loading"}"#);
    app.tend_camera();
    assert!(app.page_draws());
    // A page that keeps loading does not keep the pilot waiting.
    app.renderer.waiting = Some(Instant::now() - PATIENCE);
    say(&mut app, r#"{"state":"loading"}"#);
    app.tend_camera();
    assert!(on_core(&app) && app.scene_ready());
    // And the good one comes back as soon as it can.
    say(&mut app, DRAWS);
    app.tend_camera();
    assert!(app.page_draws());
    // Letting go of the core's camera can take a while on a busy machine; the
    // page reports again in the meantime.
    say(&mut app, DRAWS);
    assert!(app.scene_ready());
}

#[test]
fn a_page_that_cannot_draw_hands_the_camera_to_the_core() {
    let mut app = connected();
    key(&mut app, Key::F9);
    say(&mut app, DRAWS);
    app.tend_camera();
    let pose = app.demo.as_ref().unwrap().pose.clone();
    say(&mut app, r#"{"state":"off","why":"context lost"}"#);
    app.tend_camera();
    assert!(on_core(&app), "the core paints now");
    assert!(Arc::ptr_eq(&pose, &app.demo.as_ref().unwrap().pose));
    // A page that has gone away is one that cannot draw either.
    say(&mut app, DRAWS);
    app.tend_camera();
    assert!(app.page_draws());
    app.page = Default::default();
    app.tend_camera();
    assert!(on_core(&app));
}

#[test]
fn changing_renderer_starts_the_benchmark_over() {
    let mut app = connected();
    key(&mut app, Key::F9);
    say(&mut app, DRAWS);
    assert_eq!(stage(&mut app)["rest"], 14.);
    app.bench = Some(DemoBench::new(30.));
    assert_eq!(stage(&mut app)["rest"], 0., "it measures the computer");
    let now = Instant::now();
    app.bench.as_mut().unwrap().frame(now);
    app.bench
        .as_mut()
        .unwrap()
        .page_frames(now + Duration::from_millis(16), &[16.]);
    say(&mut app, r#"{"state":"off"}"#);
    app.tend_camera();
    let report = app.bench.as_ref().unwrap();
    let json = report
        .report(String::new(), String::new(), [1, 1])
        .to_json();
    assert!(json.contains(r#""frames":0"#), "{json}");
}

#[test]
fn the_picture_is_live_only_while_the_page_says_it_draws() {
    let mut app = connected();
    key(&mut app, Key::F9);
    assert!(!app.video_live);
    say(&mut app, DRAWS);
    assert!(app.video_live && app.recent_frame());
    assert_eq!(app.shown, Some((1280, 720)));
    app.last_frame_at = Some(Instant::now() - CometaApp::FRAME_MAX_AGE);
    say(&mut app, r#"{"state":"off"}"#);
    assert!(!app.recent_frame(), "nothing is pretended");
}

#[test]
fn pictures_of_the_page_are_only_taken_whole_in_order_and_recent() {
    let mut app = connected();
    key(&mut app, Key::F9);
    say(&mut app, DRAWS);
    app.renderer.since = None;
    let whole = PICTURE_BYTES;
    let taken = |app: &CometaApp| app.last_rgb.as_ref().map(|f| f.rgb[0]);
    message(&mut app, &picture(0, 1, whole));
    assert_eq!(taken(&app), None, "nobody asked for pictures");
    app.settings.detect = true;
    message(&mut app, &picture(0, 2, whole - 4));
    message(&mut app, &picture(0, 2, whole + 4));
    message(&mut app, &picture(5_000, 3, whole));
    message(&mut app, &[2, 0, 0]);
    assert_eq!(taken(&app), None);
    message(&mut app, &picture(10, 4, whole));
    assert_eq!(taken(&app), Some(4));
    let arrives = |app: &mut CometaApp, now: Instant, age: u64, shade: u8| {
        app.page_picture(now, Duration::from_millis(age), &vec![shade; whole]);
    };
    let frame = app.last_rgb.as_ref().unwrap();
    assert_eq!((frame.width, frame.height), FPV_SIZE);
    // One drawn before the one already taken arrives late.
    let newest = app.renderer.newest.unwrap();
    arrives(&mut app, newest + TRANSIT, 1, 5);
    assert_eq!(taken(&app), Some(4));
    // One drawn before the flight started again shows another flight.
    app.restart_demo(false);
    app.last_rgb = None;
    let start = app.renderer.since.unwrap();
    arrives(&mut app, start + TRANSIT, 1, 6);
    assert_eq!(taken(&app), None);
    arrives(&mut app, start + TRANSIT, 0, 6);
    assert_eq!(taken(&app), Some(6));
    // The core camera takes over: the page's pictures no longer count.
    say(&mut app, r#"{"state":"off"}"#);
    app.tend_camera();
    app.last_rgb = None;
    arrives(&mut app, Instant::now() + TRANSIT * 2, 0, 7);
    assert_eq!(taken(&app), None);
}

#[test]
fn a_picture_keeps_its_rows_and_colours_without_the_alpha() {
    let mut rgba = vec![0u8; PICTURE_BYTES];
    rgba[..8].copy_from_slice(&[10, 20, 30, 255, 40, 50, 60, 128]);
    let frame = rgb(&rgba);
    assert_eq!(frame.rgb[..6], [10, 20, 30, 40, 50, 60]);
    assert_eq!(frame.rgb.len(), PICTURE_BYTES / 4 * 3);
}

#[test]
fn the_cpu_override_keeps_the_camera_in_the_core() {
    for renderer in [None, Some(""), Some(" gpu "), Some("Auto")] {
        assert!(allowed(renderer));
    }
    assert!(!allowed(Some(" Cpu ")));
}

/// The page projects with its own code what the core projects with `View`: these
/// are the core's answers, and `ui/test/world.test.ts` must find the same.
#[test]
fn the_page_and_the_core_put_the_same_point_on_the_same_pixel() {
    use cometa_core::demo_guide::Task;
    let (mut app, _dir) = demo_app("world-camera");
    app.prepare_lesson(Task::Watch);
    app.note_frame(FPV_SIZE.0, FPV_SIZE.1, Instant::now());
    app.sticks_hold = false;
    app.start_lesson();
    app.shown = Some(FPV_SIZE);
    let round = |v: f64| (v * 1e6).round() / 1e6;
    let mut cases = Vec::new();
    let mut see = |app: &mut CometaApp| {
        let pose = pose(app);
        let aim = app.lesson_aim().expect("the point is in front");
        let guide = app.demo.as_ref().unwrap().lesson.guide().unwrap();
        let [e, n] = guide.target();
        let ground = cometa_core::demo_world::World::bundled().ground_h(e, n);
        let pose = serde_json::to_string(&pose).unwrap();
        let mut pose: Value = serde_json::from_str(&pose).unwrap();
        for key in ["at", "f", "r", "u"] {
            for v in pose[key].as_array_mut().unwrap() {
                *v = json!(round(v.as_f64().unwrap()));
            }
        }
        cases.push(json!({
            "pose": {"at": pose["at"], "f": pose["f"], "r": pose["r"], "u": pose["u"], "tan": round(pose["tan"].as_f64().unwrap())},
            "point": [round(e), round(n), round(ground)],
            "x": aim["x"],
            "y": aim["y"],
        }));
    };
    see(&mut app);
    // The same from a banked, tilted whoop camera.
    let sim = &mut app.demo.as_mut().unwrap().sim;
    sim.set_profile(cometa_core::demo_sim::SimProfile::WhoopAcro);
    sim.set_whoop_cam_tilt(15.);
    sim.set_whoop_fov(120.);
    let demo = app.demo.as_mut().unwrap();
    *lock(&demo.pose) = demo.sim.pose();
    see(&mut app);
    let body = format!("{}\n", serde_json::to_string_pretty(&cases).unwrap());
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../ui/test/camera.json");
    // Compared as values: the formatter of the page lays the file out its own way.
    let known = std::fs::read_to_string(path).unwrap_or_default();
    if serde_json::from_str::<Value>(&known).ok() != Some(Value::Array(cases)) {
        std::fs::write(path, body).unwrap();
        panic!("ui/test/camera.json was old and has been written again: run `pnpm test` in ui/");
    }
}

#[test]
fn hiding_the_window_stops_both_cameras_without_turning_on_the_cpu() {
    let mut app = connected();
    key(&mut app, Key::F9);
    say(&mut app, DRAWS);
    app.key_axes = [0.0, 0.0, 0.0, 0.6, 0.0];
    let start = app.demo.as_ref().unwrap().sim_at;
    app.tick_demo_at(start + Duration::from_millis(40));
    let before = pose(&mut app);
    assert!(before["seq"].as_u64().unwrap() > 0);
    say(&mut app, r#"{"state":"off","why":"hidden"}"#);
    app.tend_camera();
    app.tick_demo_at(start + Duration::from_secs(3));
    assert!(app.page_draws() && !app.scene_ready());
    assert_eq!(pose(&mut app)["time"], before["time"]);
    assert!(rotors(&mut app).is_null());
    say(&mut app, DRAWS);
    app.tick_demo_at(start + Duration::from_secs(4));
    assert_eq!(pose(&mut app)["seq"], before["seq"]);
    app.key_axes = [0.; 5];
    app.tick_demo_at(start + Duration::from_millis(4020));
    assert!(app.scene_ready());
    assert!(pose(&mut app)["time"].as_f64().unwrap() < 0.07);
}

#[test]
fn only_the_first_ack_of_the_current_gesture_counts() {
    let mut app = connected();
    key(&mut app, Key::F9);
    say(&mut app, DRAWS);
    app.key_axes[2] = 0.5;
    let start = app.demo.as_ref().unwrap().sim_at;
    app.tick_demo_at(start + Duration::from_millis(20));
    let p = pose(&mut app);
    assert_eq!(p["gesture"], 1);
    say(
        &mut app,
        r#"{"state":"painted","seq":1,"gesture":2,"epoch":0}"#,
    );
    say(
        &mut app,
        r#"{"state":"painted","seq":1,"gesture":1,"epoch":4}"#,
    );
    assert!(app.renderer.response_ms.is_none());
    say(
        &mut app,
        r#"{"state":"painted","seq":1,"gesture":1,"epoch":0}"#,
    );
    assert!(app.renderer.response_ms.is_some());
    assert!(pose(&mut app)["gesture"].is_null());
    app.restart_demo(false);
    assert_ne!(pose(&mut app)["epoch"], p["epoch"]);
    assert!(app.renderer.response_ms.is_none());
    say(
        &mut app,
        r#"{"state":"painted","seq":1,"gesture":1,"epoch":0}"#,
    );
    assert!(app.renderer.response_ms.is_none());
}

#[test]
fn sound_is_local_to_the_visible_unpaused_demo_and_works_on_the_cpu() {
    let (mut app, _) = demo_app("rotors");
    app.settings.sound_volume = 0.6;
    if std::env::var("COMETA_NO_AUDIO").as_deref() != Ok("1") {
        assert!(on_core(&app));
        let sample = rotors(&mut app);
        assert!(sample["load"].as_f64().unwrap() > 0.);
        assert!(!sample["inside"].as_bool().unwrap());
        app.change_workshop(true);
        assert_eq!(rotors(&mut app)["inside"], true);
    }
    app.demo_paused = true;
    assert!(rotors(&mut app).is_null());
    app.resume_demo();
    app.demo_sound = false;
    assert!(rotors(&mut app).is_null());
    app.demo_sound = true;
    app.keys.focused = false;
    assert!(rotors(&mut app).is_null());
    app.keys.focused = true;
    app.set_demo_video(String::new());
    assert!(rotors(&mut app).is_null());
    app.toggle_demo();
    assert!(rotors(&mut app).is_null());
}

#[test]
fn a_manoeuvre_prepared_from_outside_waits_for_the_first_picture() {
    let mut app = connected();
    app.prepare_lesson(cometa_core::demo_guide::Task::Follow);
    app.tend_camera();
    assert!(app.page_draws() && !app.scene_ready());
    let at = app.demo.as_ref().unwrap().sim_at + Duration::from_millis(20);
    app.tick_demo_at(at);
    assert!(app.prepared_lesson());
}

#[test]
fn c_changes_the_view_from_the_pause_too() {
    let mut app = connected();
    key(&mut app, Key::F9);
    say(&mut app, DRAWS);
    app.tend_camera();
    app.demo_paused = true;
    key(&mut app, Key::C);
    assert_eq!(app.observer_view(), Some(true));
    assert!(app.demo_paused);
}
