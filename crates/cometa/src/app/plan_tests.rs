use super::super::interaction::{demo_app, isolated_app};
use super::*;
use crate::bridge::Outbox;
use cometa_core::sticks::{GamepadReading, XINPUT_A, XINPUT_B, XINPUT_DPAD_DOWN};
use std::sync::Arc;
use std::time::{Duration, Instant};

fn run(app: &mut CometaApp, name: &str, args: Value) -> Answer {
    command(app, name, &Args::of(args))
}

fn blank() -> CometaApp {
    let mut app = isolated_app();
    app.map_studio.saved_plans.clear();
    app.map_studio.active_plan = app.map_studio.new_plan();
    app
}

fn add(app: &mut CometaApp, lat: f64, lon: f64) {
    run(app, "plan.add", json!({ "lat": lat, "lon": lon })).unwrap();
}

fn settle(app: &mut CometaApp) {
    let start = Instant::now();
    while app.map_studio.survey.done.is_none() {
        tick(app);
        assert!(start.elapsed().as_secs() < 10);
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn said(app: &CometaApp) -> Vec<String> {
    app.toasts.iter().map(|t| t.text.clone()).collect()
}

#[test]
fn the_page_edits_a_plan_one_change_at_a_time() {
    let mut app = blank();
    add(&mut app, 40., -3.);
    add(&mut app, 40.001, -3.);
    add(&mut app, 40.002, -3.);
    let at = |index: f64| json!({ "index": index, "lat": 40.0015, "lon": -3.001 });
    run(&mut app, "plan.move", at(1.)).unwrap();
    assert_eq!(app.map_studio.active_plan.waypoints[1].lon, -3.001);
    run(
        &mut app,
        "plan.point",
        json!({ "index": 1, "alt": 900, "hold": 5, "photo": true }),
    )
    .unwrap();
    let w = &app.map_studio.active_plan.waypoints[1];
    assert_eq!((w.alt_m, w.hold_s, w.photo), (120., 5., true));
    let shown = plan(&mut app);
    assert_eq!(shown["count"], 3);
    assert_eq!(shown["highest"], 120.);
    assert!(shown["seconds"].as_f64().unwrap() > 5.);
    let points = run(&mut app, "plan.points", json!({})).unwrap().unwrap();
    assert_eq!(points["points"].as_array().unwrap().len(), 3);
    assert_eq!(points["rev"], shown["rev"]);
    run(&mut app, "plan.remove", json!({ "index": 1 })).unwrap();
    assert_eq!(app.map_studio.selected_point, Some(1));
    // Clearing asks first and only a yes does it.
    // Laying points keeps the list open; with a point open, the new one is shown.
    run(&mut app, "plan.select", json!({ "index": -1 })).unwrap();
    run(&mut app, "plan.add", json!({ "lat": 40.02, "lon": -3 })).unwrap();
    assert_eq!(app.map_studio.selected_point, None);
    run(&mut app, "plan.select", json!({ "index": 0 })).unwrap();
    run(&mut app, "plan.add", json!({ "lat": 40.03, "lon": -3 })).unwrap();
    assert_eq!(app.map_studio.selected_point, Some(3));
    run(&mut app, "plan.remove", json!({ "index": 3 })).unwrap();
    run(&mut app, "plan.remove", json!({ "index": 2 })).unwrap();
    run(&mut app, "plan.clear", json!({})).unwrap();
    assert_eq!(plan(&mut app)["ask"], "clear");
    run(&mut app, "plan.answer", json!({ "yes": false })).unwrap();
    assert_eq!(app.map_studio.active_plan.waypoints.len(), 2);
    run(&mut app, "plan.clear", json!({})).unwrap();
    run(&mut app, "plan.answer", json!({ "yes": true })).unwrap();
    assert!(app.map_studio.active_plan.waypoints.is_empty());
    // Out of the map, out of range or half an order.
    run(&mut app, "plan.add", json!({ "lat": 89, "lon": 0 })).unwrap();
    assert!(app.map_studio.active_plan.waypoints.is_empty());
    assert!(run(&mut app, "plan.add", json!({ "lat": 1 })).is_err());
    assert!(run(&mut app, "plan.remove", json!({ "index": -1 })).is_err());
    assert!(run(&mut app, "plan.point", json!({ "index": 0 })).is_err());
    assert!(run(&mut app, "plan.set", json!({})).is_err());
}

#[test]
fn a_grid_over_points_asks_and_a_huge_one_is_refused() {
    let mut app = blank();
    let area = |half: f64| {
        json!({ "area": [
            [-3. - half, 40. - half], [-3. + half, 40. - half],
            [-3. + half, 40. + half], [-3. - half, 40. + half],
        ] })
    };
    run(&mut app, "plan.grid", area(0.001)).unwrap();
    let grid = app.map_studio.active_plan.waypoints.len();
    assert!(grid > 4);
    run(&mut app, "plan.grid", area(0.002)).unwrap();
    assert_eq!(plan(&mut app)["ask"], "grid");
    assert_eq!(app.map_studio.active_plan.waypoints.len(), grid);
    run(&mut app, "plan.answer", json!({ "yes": true })).unwrap();
    assert!(app.map_studio.active_plan.waypoints.len() > grid);
    let before = app.map_studio.active_plan.waypoints.len();
    run(&mut app, "plan.grid", area(20.)).unwrap();
    assert_eq!(app.map_studio.active_plan.waypoints.len(), before);
    assert!(said(&app)
        .iter()
        .any(|t| t.contains("Rejilla demasiado grande")));
}

#[test]
fn without_a_mavlink_aircraft_nothing_is_reviewed_or_sent() {
    let mut app = blank();
    add(&mut app, 40., -3.);
    settle(&mut app);
    assert_eq!(plan(&mut app)["upload"], "other");
    run(&mut app, "plan.review", json!({})).unwrap();
    assert!(app.map_studio.survey.review.is_none());
    run(&mut app, "plan.upload", json!({ "id": 1 })).unwrap();
    assert!(app.map_studio.upload_rx.is_none());
    assert!(said(&app).iter().any(|t| t.contains("desarmado")));
}

#[test]
fn a_review_counts_the_points_beyond_the_geofence() {
    let mut app = blank();
    app.settings.geofence_dist_m = 30.;
    app.settings.geofence_alt_m = 30.;
    app.settings.geofence_land = true;
    // Over the take-off, 100 m away and over the take-off again but too high.
    add(&mut app, 40., -3.);
    add(&mut app, 40.0009, -3.);
    add(&mut app, 40., -3.);
    for (index, alt) in [(0, 20), (1, 20), (2, 35)] {
        run(
            &mut app,
            "plan.point",
            json!({ "index": index, "alt": alt }),
        )
        .unwrap();
    }
    let mut fence = |home: Option<[f64; 2]>| {
        app.snapshot.home = home.map(|[lat, lon]| cometa_core::flight::HomePoint {
            lat,
            lon,
            ..cometa_core::demo::demo_snapshot().home.unwrap()
        });
        app.map_studio.survey.done = None;
        settle(&mut app);
        assert!(app.map_studio.review(home, &None));
        plan(&mut app)["review"]["fence"].clone()
    };
    assert_eq!(
        fence(Some([40., -3.])),
        json!({ "out": 2, "far": 30., "high": 30., "lands": true })
    );
    // Without the take-off point only the heights can be judged.
    assert_eq!(fence(None)["out"], 1);
}

#[test]
fn a_file_becomes_an_unsaved_plan_and_says_what_it_lacks() {
    let mut app = blank();
    add(&mut app, 40., -3.);
    let points = app.map_studio.active_plan.waypoints.clone();
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("Dehesa.gpx");
    write(&app.map_studio.active_plan, true, &file, None).unwrap();
    assert_eq!(read_gpx(&file).unwrap(), points);
    // The plan on screen is unsaved: the import waits for the pilot.
    imported(&mut app, Some("Dehesa"), read_gpx(&file));
    assert_eq!(plan(&mut app)["ask"], "discard");
    run(&mut app, "plan.answer", json!({ "yes": true })).unwrap();
    assert_eq!(app.map_studio.active_plan.name, "Dehesa");
    assert!(app.map_studio.edited() && !app.map_studio.saved());
    std::fs::write(&file, "<gpx><wpt lat=\"1\" lon=\"1\"></wpt></gpx>").unwrap();
    imported(&mut app, None, read_gpx(&file));
    imported(&mut app, None, mission_plan::import_gpx("<gpx></gpx>"));
    let high = r#"<rtept lat="1" lon="1"><extensions><cometa:relativeHeightM>150</cometa:relativeHeightM></extensions></rtept>"#;
    imported(&mut app, None, mission_plan::import_gpx(high));
    let said = said(&app);
    assert!(said.iter().any(|t| t.contains("falta la altura")));
    assert!(said.iter().any(|t| t.contains("recorridos grabados")));
    assert!(said
        .iter()
        .any(|t| t.contains("1") && t.contains("150") && t.contains("120")));
    assert_eq!(app.map_studio.active_plan.waypoints, points);
    assert_eq!(file_name(&app.map_studio.active_plan, "gpx"), "Dehesa.gpx");
}

#[test]
fn comparing_takes_only_known_sources_and_keeps_both_sides_visible() {
    let mut app = blank();
    let set = |side: &str, source: &str| json!({ "side": side, "source": source });
    run(&mut app, "compare.set", set("a", "topo")).unwrap();
    assert!(run(&mut app, "compare.set", set("a", "../../x")).is_err());
    assert!(run(&mut app, "compare.set", set("c", "topo")).is_err());
    assert_eq!(app.map_studio.compare_a.as_deref(), Some("topo"));
    run(&mut app, "compare.split", json!({ "to": 400 })).unwrap();
    assert_eq!(compare(&mut app)["split"], 95.);
    let step = json!({ "step": -1, "coarse": true });
    run(&mut app, "compare.split", step).unwrap();
    assert_eq!(compare(&mut app)["split"], 85.);
}

#[test]
fn a_saved_sheet_is_lent_by_its_id_and_analysed() {
    let mut app = blank();
    let dir = tempfile::tempdir().unwrap();
    app.missions.map.root = dir.path().to_owned();
    let sheet = Sheet::from_center(
        Layer::Aerial,
        atlas::project([40., -3.]),
        500.,
        atlas::PX,
        atlas::SheetFormat::Png,
    );
    let id = sheet.export_stem();
    image::RgbImage::from_pixel(atlas::PX, atlas::PX, image::Rgb([20, 200, 20]))
        .save_with_format(
            sheet.base(dir.path()).with_extension("map"),
            image::ImageFormat::Png,
        )
        .unwrap();
    std::fs::write(
        sheet.base(dir.path()).with_extension("json"),
        serde_json::to_string(&sheet).unwrap(),
    )
    .unwrap();
    assert!(lend(dir.path(), &id).is_some());
    assert!(lend(dir.path(), "../secret").is_none());
    assert!(lend(dir.path(), &format!("forest-{id}")).is_none());
    let start = Instant::now();
    while app.map_studio.sheets.is_empty() {
        tick(&mut app);
        assert!(start.elapsed().as_secs() < 10);
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(forest(&mut app)["sheets"][0]["id"], id);
    run(&mut app, "forest.analyze", json!({ "sheet": "nope" })).unwrap();
    assert!(app.map_studio.forest_job.is_none());
    run(&mut app, "forest.analyze", json!({ "sheet": id })).unwrap();
    while app.map_studio.forest_result.is_none() {
        tick(&mut app);
        assert!(start.elapsed().as_secs() < 20, "{:?}", said(&app));
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(forest(&mut app)["result"]["fraction"], 1.);
    assert!(lend(dir.path(), &format!("forest-{id}")).is_some());
    run(&mut app, "forest.clear", json!({})).unwrap();
    assert!(forest(&mut app)["result"].is_null());
}

fn reading(buttons: u16) -> GamepadReading {
    GamepadReading {
        lx: 0.6,
        ly: -0.5,
        rx: 0.,
        ry: 0.8,
        lt: 0.,
        rt: 0.,
        buttons,
        packet: 1,
        slot: Some(0),
    }
}

#[test]
fn returning_focus_requires_a_new_accept_press() {
    let mut app = blank();
    let out = Arc::new(Outbox::default());
    app.page.out = Some(Arc::clone(&out));
    app.map_studio.open = true;
    app.keys.focused = true;
    app.apply_pad_reading(Some(reading(0)), false);
    app.keys.focused = false;
    app.apply_pad_reading(Some(reading(0)), false);
    let old = Instant::now();
    app.keys.focused = true;
    app.apply_pad_reading_at(Some(reading(0)), false, Some(old));
    app.apply_pad_reading_at(Some(reading(0)), false, Some(old));
    app.apply_pad_reading(Some(reading(XINPUT_A)), false);
    app.apply_pad_reading(Some(reading(XINPUT_A)), false);
    assert!(out.said().is_empty());
    app.apply_pad_reading(Some(reading(0)), false);
    app.apply_pad_reading(Some(reading(XINPUT_A)), false);
    let events = out.said();
    assert_eq!(events.len(), 1);
    assert!(events[0].contains("ok"));
}

#[test]
fn studio_pad_never_shares_axes_or_buttons_with_a_physical_session() {
    let mut app = blank();
    let out = Arc::new(Outbox::default());
    app.page.out = Some(Arc::clone(&out));
    app.map_studio.open = true;
    app.keys.focused = true;
    let press = |app: &mut CometaApp, buttons| {
        app.apply_pad_reading(Some(reading(0)), false);
        app.apply_pad_reading(Some(reading(buttons)), false);
    };
    for buttons in [XINPUT_A, XINPUT_B, XINPUT_DPAD_DOWN] {
        press(&mut app, buttons);
    }
    let steered = out.said();
    assert!(
        steered.len() == 3 && steered.iter().all(|line| line.contains("nav")),
        "{steered:?}"
    );
    app.snapshot.stage = cometa_core::session::Stage::Live;
    for buttons in [XINPUT_A, XINPUT_B, XINPUT_DPAD_DOWN] {
        press(&mut app, buttons);
    }
    assert!(out.said().is_empty());
    // A question over the map is answered with A and B, whoever is on the link.
    app.snapshot = cometa_core::demo::demo_snapshot();
    app.request_exit();
    assert!(app.confirm.is_some() && app.map_studio.open);
    press(&mut app, XINPUT_B);
    let steered = out.said();
    assert!(
        steered.iter().any(|line| line.contains("back")),
        "{steered:?}"
    );
}

#[cfg(debug_assertions)]
#[test]
fn the_simulator_is_not_flown_with_the_buttons_that_steer_the_map() {
    let (mut app, dir) = demo_app("planpad");
    app.map_studio.open = true;
    app.menu_open = false;
    app.keys.focused = true;
    let flying = app.flying();
    for buttons in [0, cometa_core::sticks::XINPUT_Y, 0, XINPUT_B, 0] {
        app.apply_pad_reading(Some(reading(buttons)), false);
    }
    assert_eq!(app.flying(), flying);
    assert!(!app.demo_paused && app.map_studio.open);
    let _ = std::fs::remove_dir_all(dir);
}

/// Situations that together show every shape of the three slices.
pub(super) fn scenes() -> Vec<CometaApp> {
    let sheet = |layer| {
        let sheet = Sheet::from_center(
            layer,
            atlas::project([40., -3.]),
            800.,
            atlas::PX,
            atlas::SheetFormat::Jpeg,
        );
        (sheet.export_stem(), sheet)
    };
    // Ids are hashes of the clock: fixed ones keep the written file still.
    let still = || {
        let mut app = blank();
        app.map_studio.active_plan.id = "plan".into();
        app
    };
    let empty = still();
    let mut full = still();
    add(&mut full, 40., -3.);
    add(&mut full, 40.001, -3.);
    full.map_studio.dem_store = None;
    settle_alone(&mut full);
    let plans = tempfile::tempdir().unwrap();
    full.map_studio.save_plan(plans.path()).unwrap();
    full.map_studio.touched();
    settle_alone(&mut full);
    assert!(full.map_studio.review(None, &None));
    full.map_studio.compare_a = Some("topo".into());
    full.map_studio.compare_b = Some("aerial".into());
    full.map_studio.sheets = vec![sheet(Layer::Aerial), sheet(Layer::Topo)];
    full.map_studio.forest_result = Some(Forest {
        sheet: sheet(Layer::Aerial).1,
        cover: vegetation::GreenCover {
            green_cells: 3,
            total_cells: 9,
            fraction: 0.33,
            approximate_area_m2: 1200.,
            cell_side_m: 12.,
        },
        png: PathBuf::new(),
    });
    let mut asking = still();
    add(&mut asking, 40., -3.);
    run(&mut asking, "plan.clear", json!({})).unwrap();
    vec![empty, full, asking]
}

/// A survey without waiting for the maps folder.
fn settle_alone(app: &mut CometaApp) {
    let start = Instant::now();
    while app.map_studio.survey.done.is_none() {
        app.map_studio.poll_survey(None, None);
        assert!(start.elapsed().as_secs() < 10);
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn an_interrupted_upload_stops_waiting_without_retrying() {
    let mut app = blank();
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    app.map_studio.upload_rx = Some(rx);
    tick(&mut app);
    assert_eq!(upload_state(&app), "sending");
    drop(tx);
    tick(&mut app);
    assert_eq!(upload_state(&app), "other");
    assert!(app.map_studio.upload_rx.is_none());
    assert!(app.map_studio.survey.review.is_none());
}
