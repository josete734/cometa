//! The flight plan, the comparison of two maps and the vegetation analysis: the
//! orders of the page and what it is shown. The rules live in `map_studio`.
use super::*;
use crate::bridge::{slice, Answer, Args, Host, Loan, Zone, DONE};
use crate::i18n::{fill, text};
use crate::map_studio::{plans, plans::Change, Forest, MapStudio};
use cometa_core::atlas::{self, vegetation, Layer, Sheet};
use cometa_core::enaire;
use cometa_core::mission_plan::{
    self, GpxError, MissionPlan, Waypoint, ALT_RANGE_M, HOLD_RANGE_S, MAX_GPX_BYTES,
};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

pub(crate) const ZONE: Zone = Zone {
    open: |app| {
        let dir = app.missions.map.root.clone();
        app.host
            .lend("sheet", move |address, _| lend(&dir, address));
    },
    slices: &[
        slice("plan", 200, plan),
        slice("compare", 200, compare),
        slice("forest", 200, forest),
    ],
    command,
    #[cfg(test)]
    scenes: tests::scenes,
};

const NO_CANOPY: &str = "No se pudo analizar el arbolado";
/// The largest picture a page is given: what every graphics card can hold.
const LENT_PX: u32 = 4096;
const BASES: [&str; 4] = ["streets", "aerial", "topo", "forest"];

/// Collects what the threads finished and keeps the survey of the plan current.
pub(super) fn tick(app: &mut CometaApp) {
    let revision = crate::minimap::maps_revision();
    let home = home(app);
    let data = app.missions.map.enaire.data.clone();
    let dir = app.missions.map.root.clone();
    let studio = &mut app.map_studio;
    studio.read_library(&dir, revision);
    if studio.library_read() {
        studio.poll_survey(home, data);
    }
    let result = studio
        .upload_rx
        .as_ref()
        .and_then(|rx| match rx.try_recv() {
            Ok(result) => Some(result),
            Err(std::sync::mpsc::TryRecvError::Empty) => None,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => Some(Err(
                "Subida sin confirmar. Revisa el plan en el dron antes de volver a enviarlo."
                    .into(),
            )),
        });
    if let Some(result) = result {
        studio.upload_rx = None;
        studio.survey.review = None;
        match result {
            Ok(n) => app.toast(fill("Plan subido al dron: ~ puntos", &[&n]), Tone::Ok),
            Err(e) => app.toast(text(e), Tone::Warn),
        }
    }
    let studio = &mut app.map_studio;
    if studio.forest_job.as_ref().is_some_and(|j| j.is_finished()) {
        match studio.forest_job.take().unwrap().join() {
            Ok(Ok(found)) => studio.forest_result = Some(found),
            failed => {
                let why = failed.map_or("panic".into(), |r| r.err().unwrap_or_default());
                cometa_core::logbuf::warn("atlas", &format!("canopy_failed err=\"{why}\""));
                app.toast(crate::i18n::readable(&why, NO_CANOPY), Tone::Warn);
            }
        }
    }
}

impl CometaApp {
    /// A real aircraft is on the link or on its way to it.
    pub(super) fn map_pad_reserved(&self) -> bool {
        !self.controller.idle_for_demo()
            || (self.demo.is_none() && crate::format::in_link(self.snapshot.stage))
    }
}

/// The take-off point the aircraft has set.
fn home(app: &CometaApp) -> Option<[f64; 2]> {
    app.snapshot
        .home
        .filter(|h| {
            h.homepoint_set
                && h.lat.abs() <= 90.
                && h.lon.abs() <= 180.
                && (h.lat != 0. || h.lon != 0.)
        })
        .map(|h| [h.lat, h.lon])
}

/// How the plan could reach the aircraft right now.
fn upload_state(app: &CometaApp) -> &'static str {
    let snap = &app.snapshot;
    if app.map_studio.upload_rx.is_some() {
        "sending"
    } else if app.controller.session.is_none() || snap.method != "mavlink" {
        "other"
    } else if crate::enaire::vehicle_upload_gate(app) {
        "ready"
    } else if snap.osd.is_none() {
        "position"
    } else {
        "blocked"
    }
}

fn totals(plan: &MissionPlan) -> (f64, f64, f64) {
    let distance = plans::distances(&plan.waypoints)
        .last()
        .copied()
        .unwrap_or(0.);
    let holds: f64 = plan.waypoints.iter().map(|w| w.hold_s).sum();
    let highest = plan.waypoints.iter().map(|w| w.alt_m).fold(0., f64::max);
    (distance, distance / plan.cruise_speed_ms + holds, highest)
}

fn point(index: usize, w: &Waypoint) -> Value {
    json!({
        "index": index,
        "lat": w.lat,
        "lon": w.lon,
        "alt": w.alt_m,
        "hold": w.hold_s,
        "photo": w.photo,
    })
}

fn plan(app: &mut CometaApp) -> Value {
    let home = home(app);
    let upload = upload_state(app);
    let data = app.missions.map.enaire.data.clone();
    let studio = &app.map_studio;
    let plan = &studio.active_plan;
    let (distance, seconds, highest) = totals(plan);
    let selected = studio
        .selected_point
        .and_then(|i| plan.waypoints.get(i).map(|w| point(i, w)));
    let done = studio.survey.done.as_ref();
    let terrain = match done {
        _ if plan.waypoints.is_empty() => "empty",
        None => "computing",
        Some(s) if s.example => "example",
        Some(s) if s.no_terrain => "none",
        Some(_) if studio.profile.points.is_empty() => "error",
        Some(_) if studio.profile.incomplete() => "partial",
        Some(_) => "checked",
    };
    let low = done.map_or(&[][..], |s| &s.low);
    let worst = low
        .iter()
        .min_by(|a, b| a.clearance.total_cmp(&b.clearance));
    // The heights of a plan count from the take-off, as those of the geofence do.
    let (far, high) = (app.settings.geofence_dist_m, app.settings.geofence_alt_m);
    let out = |w: &&Waypoint| {
        w.alt_m > high || home.is_some_and(|home| atlas::distance(home, [w.lat, w.lon]) > far)
    };
    let review = studio.survey.review.as_ref().map(|review| {
        let zones = done.map_or(&[][..], |s| &s.zones);
        json!({
            "id": review.id,
            "zones": {
                "state": crate::enaire::state_label(review.state),
                "tone": crate::bridge::tone(crate::enaire::status_tone(review.state)),
                "names": zones.iter().take(3).collect::<Vec<_>>(),
                "more": zones.len().saturating_sub(3),
                "age": data.as_ref()
                    .and_then(|d| d.layer_age_days(chrono::Utc::now().date_naive())),
            },
            "photos": plan.waypoints.iter().filter(|w| w.photo).count(),
            "fence": {
                "out": plan.waypoints.iter().filter(out).count(),
                "far": far,
                "high": high,
                "lands": app.settings.geofence_land,
            },
        })
    });
    json!({
        "rev": studio.plan_rev,
        "id": plan.id,
        "name": plan.name,
        "count": plan.waypoints.len(),
        "distance": distance,
        "seconds": seconds,
        "highest": highest,
        "speed": plan.cruise_speed_ms,
        "alt": studio.default_wp_alt,
        "margin": studio.clearance_margin_m,
        "spacing": studio.grid_spacing_m,
        "heading": studio.grid_heading_deg,
        "selected": selected,
        "dirty": studio.edited(),
        "saved": studio.saved(),
        "ask": studio.pending_plan.as_ref().map(|change| match change {
            Change::Select(_) => "discard",
            Change::Clear => "clear",
            Change::Grid(_) => "grid",
        }),
        "plans": studio.saved_plans.iter().rev().map(|p| json!({
            "id": p.id,
            "name": p.name,
            "count": p.waypoints.len(),
        })).collect::<Vec<_>>(),
        "terrain": terrain,
        "terrainRev": studio.dem_generation,
        "surveyRev": studio.survey.rev,
        "low": low.len(),
        "worst": worst.map(|w| json!({ "point": w.point, "clearance": w.clearance })),
        "fromHome": home.is_some(),
        "upload": upload,
        "review": review,
    })
}

fn sheet_card((id, sheet): &(String, Sheet)) -> Value {
    let [x, y] = sheet.center;
    let half = sheet.span / 2.;
    let corner = |dx: f64, dy: f64| {
        let [lat, lon] = atlas::unproject([x + dx * half, y + dy * half]);
        [lon, lat]
    };
    let [lat, _] = atlas::unproject(sheet.center);
    json!({
        "id": id,
        "layer": match sheet.layer {
            Layer::Topo => "topo",
            Layer::Forest => "forest",
            _ => "aerial",
        },
        // North-west, north-east, south-east, south-west, as MapLibre lays images.
        "corners": [corner(-1., 1.), corner(1., 1.), corner(1., -1.), corner(-1., -1.)],
        "metres": sheet.span * lat.to_radians().cos(),
        "perPixel": sheet.resolution_m_per_px(),
        "date": sheet.downloaded_at,
    })
}

fn compare(app: &mut CometaApp) -> Value {
    let studio = &app.map_studio;
    json!({
        "a": studio.compare_a,
        "b": studio.compare_b,
        "split": studio.split,
        "sheets": studio.sheets.iter().map(sheet_card).collect::<Vec<_>>(),
    })
}

/// The aerial photos among the sheets: only those can be analysed.
fn photos(studio: &MapStudio) -> impl Iterator<Item = &(String, Sheet)> {
    studio
        .sheets
        .iter()
        .filter(|(_, s)| matches!(s.layer, Layer::Aerial | Layer::Satellite))
}

fn forest(app: &mut CometaApp) -> Value {
    let studio = &app.map_studio;
    let result = studio.forest_result.as_ref().map(|found| {
        let card = sheet_card(&(found.sheet.export_stem(), found.sheet.clone()));
        json!({
            "sheet": card,
            "fraction": found.cover.fraction,
            "area": found.cover.approximate_area_m2,
            "green": found.cover.green_cells,
            "total": found.cover.total_cells,
            "cell": found.cover.cell_side_m,
        })
    });
    json!({
        "busy": studio.forest_job.is_some(),
        "sheets": photos(studio).map(sheet_card).collect::<Vec<_>>(),
        "result": result,
        "read": studio.library_read(),
    })
}

/// `sheet/<id>` is a saved sheet and `sheet/forest-<id>` its vegetation map.
/// The id is looked up: no address ever becomes a path.
fn lend(dir: &Path, address: &str) -> Option<Loan> {
    let (forest, id) = match address.strip_prefix("forest-") {
        Some(id) => (true, id),
        None => (false, address),
    };
    let sheet = atlas::list(dir)
        .into_iter()
        .find(|s| s.export_stem() == id)?;
    let path = if forest {
        let name = format!("exg-{}.png", sheet.export_stem());
        atlas::default_exports_dir(dir).join("forest").join(name)
    } else {
        sheet.base(dir).with_extension("map")
    };
    let file = std::fs::read(path).ok()?;
    if sheet.width <= LENT_PX {
        return Some(Loan::Bytes(
            image::guess_format(&file).ok()?.to_mime_type(),
            file.into(),
        ));
    }
    let picture = image::load_from_memory(&file).ok()?;
    let picture = image::imageops::thumbnail(&picture.into_rgb8(), LENT_PX, LENT_PX);
    let mut body = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut body, 88)
        .encode_image(&picture)
        .ok()?;
    Some(Loan::Bytes("image/jpeg", body.into()))
}

fn index(args: &Args) -> Result<usize, String> {
    let index = args.num("index")?;
    if index >= 0. && index.fract() == 0. {
        Ok(index as usize)
    } else {
        Err("index".into())
    }
}

fn command(app: &mut CometaApp, name: &str, args: &Args) -> Answer {
    if name.starts_with("plan.") {
        return plan_command(app, name, args);
    }
    let studio = &mut app.map_studio;
    match name {
        "compare.set" => {
            let source = args.str("source")?;
            if !BASES.contains(&source) && !studio.sheets.iter().any(|(id, _)| id == source) {
                return Err("source".into());
            }
            let side = match args.str("side")? {
                "a" => &mut studio.compare_a,
                "b" => &mut studio.compare_b,
                _ => return Err("side".into()),
            };
            *side = Some(source.into());
        }
        "compare.split" => {
            let to = match args.num("step") {
                Ok(step) => {
                    let by = if args.bool("coarse")? { 10. } else { 1. };
                    studio.split + step.signum() * by
                }
                Err(_) => args.num("to")?.round(),
            };
            studio.split = to.clamp(5., 95.);
        }
        "forest.analyze" => {
            let id = args.str("sheet")?;
            let found = photos(studio).find(|(one, _)| one == id).cloned();
            let Some((_, sheet)) = found.filter(|_| studio.forest_job.is_none()) else {
                return DONE;
            };
            let dir = app.missions.map.root.clone();
            studio.forest_result = None;
            let job = std::thread::Builder::new()
                .name("cometa-exg".into())
                .spawn(move || {
                    let found = vegetation::analyze(sheet, &dir)?;
                    Ok(Forest {
                        sheet: found.sheet,
                        cover: found.cover,
                        png: found.png,
                    })
                });
            match job {
                Ok(job) => studio.forest_job = Some(job),
                Err(_) => app.toast(NO_CANOPY, Tone::Warn),
            }
        }
        "forest.clear" => studio.forest_result = None,
        "forest.open" => {
            if let Some(found) = &studio.forest_result {
                open_path(&found.png);
            }
        }
        _ => return Ok(None),
    }
    DONE
}

fn plan_command(app: &mut CometaApp, order: &str, args: &Args) -> Answer {
    let flights = cometa_core::cred::flights_dir();
    let studio = &mut app.map_studio;
    let failed = match order {
        // The two answers that carry data.
        "plan.points" => {
            let points: Vec<_> = studio
                .active_plan
                .waypoints
                .iter()
                .map(|w| json!([w.lon, w.lat, w.alt_m, w.hold_s, w.photo]))
                .collect();
            return Ok(Some(json!({ "rev": studio.plan_rev, "points": points })));
        }
        "plan.profile" => return Ok(Some(profile(studio))),
        "plan.add" => studio
            .add_point(args.num("lat")?, args.num("lon")?)
            .err()
            .map(str::to_owned),
        "plan.move" => studio
            .move_point(index(args)?, args.num("lat")?, args.num("lon")?)
            .err()
            .map(str::to_owned),
        "plan.point" => {
            let i = index(args)?;
            let alt = args
                .num("alt")
                .ok()
                .map(|alt| alt.clamp(*ALT_RANGE_M.start(), *ALT_RANGE_M.end()));
            let hold = args
                .num("hold")
                .ok()
                .map(|hold| hold.clamp(*HOLD_RANGE_S.start(), *HOLD_RANGE_S.end()));
            let photo = args.bool("photo").ok();
            if alt.is_none() && hold.is_none() && photo.is_none() {
                return Err("point".into());
            }
            if let Some(w) = studio.active_plan.waypoints.get_mut(i) {
                w.alt_m = alt.unwrap_or(w.alt_m);
                w.hold_s = hold.unwrap_or(w.hold_s);
                w.photo = photo.unwrap_or(w.photo);
                studio.touched();
            }
            None
        }
        "plan.remove" => {
            studio.remove_point(index(args)?);
            None
        }
        // -1 lets go of the selection.
        "plan.select" => {
            let i = args.num("index")?;
            let count = studio.active_plan.waypoints.len();
            studio.selected_point = (i >= 0. && (i as usize) < count).then_some(i as usize);
            None
        }
        "plan.nextLow" => {
            let after = studio.selected_point;
            let low = studio.survey.done.as_ref().map_or(&[][..], |s| &s.low);
            let next = low
                .iter()
                .find(|w| after.is_none_or(|i| w.point > i))
                .or_else(|| low.first());
            studio.selected_point = next.map(|w| w.point).or(after);
            None
        }
        "plan.set" => {
            set(studio, args)?;
            None
        }
        "plan.allAlt" => {
            let alt = studio.default_wp_alt;
            for w in &mut studio.active_plan.waypoints {
                w.alt_m = alt;
            }
            studio.touched();
            None
        }
        "plan.clear" => {
            studio.request_plan(Change::Clear);
            None
        }
        "plan.grid" => {
            let corners: Vec<[f64; 2]> = args.get("area")?;
            let area: Vec<_> = corners.iter().map(|[lon, lat]| [*lat, *lon]).collect();
            match mission_plan::generate_survey_grid(
                &area,
                studio.grid_spacing_m,
                studio.grid_heading_deg,
                studio.default_wp_alt,
            ) {
                Ok(points) => {
                    studio.request_plan(Change::Grid(points));
                    None
                }
                Err(e) => Some(e),
            }
        }
        "plan.answer" => {
            if args.bool("yes")? {
                studio.apply_plan();
            } else {
                studio.pending_plan = None;
            }
            None
        }
        "plan.new" => {
            let fresh = studio.new_plan();
            studio.request_plan(Change::Select(fresh));
            None
        }
        "plan.open" => {
            let id = args.str("id")?;
            if let Some(plan) = studio.saved_plans.iter().find(|p| p.id == id).cloned() {
                studio.request_plan(Change::Select(plan));
            }
            None
        }
        "plan.delete" => studio.delete_plan(&flights, args.str("id")?).err(),
        "plan.save" | "plan.copy" => {
            let saved = if order == "plan.save" {
                studio.save_plan(&flights)
            } else {
                studio.save_copy(&flights)
            };
            if saved.is_ok() {
                app.toast(text("Plan guardado"), Tone::Ok);
            }
            saved.err()
        }
        "plan.import" => {
            import(&app.host);
            None
        }
        "plan.export" => {
            let gpx = match args.str("format")? {
                "gpx" => true,
                "kml" => false,
                _ => return Err("format".into()),
            };
            export(app, gpx);
            None
        }
        "plan.review" => {
            review(app);
            None
        }
        "plan.cancel" => {
            studio.survey.review = None;
            None
        }
        "plan.upload" => {
            upload(app, args.num("id")? as u64);
            None
        }
        _ => return Ok(None),
    };
    if let Some(why) = failed {
        app.toast(text(why), Tone::Warn);
    }
    DONE
}

/// The figures of the plan and of the tools around it.
fn set(studio: &mut MapStudio, args: &Args) -> Result<(), String> {
    let mut any = false;
    if let Ok(name) = args.str("name") {
        let name: String = name.chars().filter(|c| !c.is_control()).take(80).collect();
        if !name.trim().is_empty() {
            studio.active_plan.name = name.trim().into();
        }
        any = true;
    }
    let mut number = |name: &str, low: f64, high: f64, to: &mut f64| {
        if let Ok(value) = args.num(name) {
            *to = value.clamp(low, high);
            any = true;
        }
    };
    number("speed", 1., 15., &mut studio.active_plan.cruise_speed_ms);
    number(
        "alt",
        *ALT_RANGE_M.start(),
        *ALT_RANGE_M.end(),
        &mut studio.default_wp_alt,
    );
    number("margin", 2., 50., &mut studio.clearance_margin_m);
    number("spacing", 15., 200., &mut studio.grid_spacing_m);
    number("heading", 0., 175., &mut studio.grid_heading_deg);
    // What was read before sending no longer describes the plan.
    studio.survey.review = None;
    any.then_some(()).ok_or("set".into())
}

fn profile(studio: &MapStudio) -> Value {
    let done = studio.survey.done.as_ref();
    let columns = done.map_or(&[][..], |s| &s.columns);
    json!({
        "rev": studio.survey.rev,
        "dist": columns.iter().map(|c| c.dist).collect::<Vec<_>>(),
        "ground": columns.iter().map(|c| c.ground).collect::<Vec<_>>(),
        "route": columns.iter().map(|c| c.route).collect::<Vec<_>>(),
        "low": columns.iter().map(|c| c.low).collect::<Vec<_>>(),
        "at": columns.iter().map(|c| c.at).collect::<Vec<_>>(),
        "lowPoints": done.map_or(&[][..], |s| &s.low).iter().map(|w| w.point).collect::<Vec<_>>(),
    })
}

/// The first step of an upload: Rust seals what the pilot is about to read.
fn review(app: &mut CometaApp) {
    if upload_state(app) != "ready" {
        let why = text("Se sube solo con el dron en tierra y desarmado.");
        app.toast(why, Tone::Warn);
        return;
    }
    let home = home(app);
    let data = app.missions.map.enaire.data.clone();
    if app.map_studio.active_plan.waypoints.is_empty() || !app.map_studio.review(home, &data) {
        app.toast(
            text("Espera a que termine de calcularse el perfil"),
            Tone::Warn,
        );
    }
}

/// The second step. Everything is checked again at the last moment.
fn upload(app: &mut CometaApp, id: u64) {
    if upload_state(app) != "ready" {
        app.map_studio.survey.review = None;
        let why = text("Se sube solo con el dron en tierra y desarmado.");
        app.toast(why, Tone::Warn);
        return;
    }
    let home = home(app);
    let data = app.missions.map.enaire.data.clone();
    if !app.map_studio.still_reviewed(id, home, &data) {
        cometa_core::logbuf::info("enaire", "mission_seal_rejected reason=changed");
        app.toast(
            text("La evaluación ya no coincide con la misión."),
            Tone::Warn,
        );
        return;
    }
    cometa_core::logbuf::info(
        "enaire",
        &format!(
            "mission_seal_confirmed legs={}",
            enaire::leg_count(app.map_studio.active_plan.waypoints.len())
        ),
    );
    let Some(session) = &app.controller.session else {
        return;
    };
    let plan = &app.map_studio.active_plan;
    match session.upload_mission(&plan.waypoints, plan.cruise_speed_ms) {
        Ok(rx) => app.map_studio.upload_rx = Some(rx),
        Err(e) => app.toast(text(e), Tone::Warn),
    }
}

/// A file name from the name of the plan.
fn file_name(plan: &MissionPlan, extension: &str) -> String {
    let safe: String = plan
        .name
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '-' })
        .take(60)
        .collect();
    let safe = safe.trim_matches('-');
    let safe = if safe.is_empty() { "plan" } else { safe };
    format!("{safe}.{extension}")
}

fn export(app: &mut CometaApp, gpx: bool) {
    let plan = app.map_studio.active_plan.clone();
    // Heights above sea level only from a real take-off point on real terrain.
    let origin = home(app).and(app.map_studio.profile.origin_m);
    let extension = if gpx { "gpx" } else { "kml" };
    let name = file_name(&plan, extension);
    let host = app.host.clone();
    app.host.dialog(
        move |d| {
            d.add_filter(extension.to_uppercase(), &[extension])
                .set_file_name(name)
                .save_file()
        },
        move |_, path| {
            std::thread::spawn(move || {
                let written = write(&plan, gpx, &path, origin);
                host.on_app(move |app| match written {
                    Ok(()) => app.toast(text("Plan exportado"), Tone::Ok),
                    Err(e) => app.toast(text(e), Tone::Warn),
                });
            });
        },
    );
}

fn write(plan: &MissionPlan, gpx: bool, path: &Path, origin: Option<f64>) -> Result<(), String> {
    if gpx {
        plan.export_gpx(path, origin)
    } else {
        plan.export_kml(path, origin)
    }
    .map(drop)
}

fn import(host: &Host) {
    let back = host.clone();
    host.dialog(
        |d| d.add_filter("GPX", &["gpx"]).pick_file(),
        move |_, path: PathBuf| {
            std::thread::spawn(move || {
                let name = path.file_stem().map(|n| n.to_string_lossy().into_owned());
                let points = read_gpx(&path);
                back.on_app(move |app| imported(app, name.as_deref(), points));
            });
        },
    );
}

fn read_gpx(path: &Path) -> Result<Vec<Waypoint>, GpxError> {
    use std::io::Read as _;
    let mut bytes = String::new();
    std::fs::File::open(path)
        .and_then(|file| {
            file.take(MAX_GPX_BYTES as u64 + 1)
                .read_to_string(&mut bytes)
        })
        .map_err(|_| "No se ha podido leer el archivo")?;
    mission_plan::import_gpx(&bytes)
}

/// The points of a file arrive as a new plan, still unsaved.
fn imported(app: &mut CometaApp, name: Option<&str>, points: Result<Vec<Waypoint>, GpxError>) {
    match points {
        Ok(points) => {
            let studio = &mut app.map_studio;
            let mut plan = studio.new_plan();
            if let Some(name) = name {
                plan.name = name.chars().take(80).collect();
            }
            plan.waypoints = points;
            studio.request_plan(Change::Select(plan));
        }
        Err(e) => {
            // Say what the file lacks, not only that it failed.
            let why = match e.why {
                "Falta la altura relativa al origen" => {
                    "A este GPX le falta la altura de cada punto sobre el despegue. Cometa solo importa los que la llevan, como los que exporta."
                }
                "El GPX no contiene puntos" => {
                    "Este GPX no tiene puntos de ruta. Los recorridos grabados no sirven como plan."
                }
                other => other,
            };
            let figures: Vec<&dyn std::fmt::Display> = e
                .figures
                .iter()
                .map(|f| f as &dyn std::fmt::Display)
                .collect();
            app.toast(fill(why, &figures), Tone::Warn);
        }
    }
}

#[cfg(test)]
#[path = "plan_tests.rs"]
mod tests;
