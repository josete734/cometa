//! The maps page: finding a place, what is known about a point, the maps on
//! this computer and downloading more.
use super::*;
use crate::bridge::{slice, tone, Answer, Args, Zone, DONE};
use crate::i18n::{compass, fill, text};
use crate::minimap::{maps_changed, maps_revision};
use crate::offline::{self, Choice, Estimate, Monitor, Part, Reach, Target};
use cometa_core::atlas::dem::{self, DemStore};
use cometa_core::atlas::packs::{self, Area, Pack};
use cometa_core::atlas::{self, cartography, surfaces, Layer, Point, Sheet};
use cometa_core::demo::HOME;
use cometa_core::enaire::{self, AssessQuery, Assessment, CraftDatum, Dataset, FixSample};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::thread::JoinHandle;

pub(crate) const ZONE: Zone = Zone {
    open: |_| {},
    slices: &[
        slice("maps", 500, library),
        slice("cameraPad", 50, camera_pad),
        slice("download", 250, download),
        slice("here", 500, here),
    ],
    command,
    #[cfg(test)]
    scenes,
};

/// A forecast says little about a place farther than this from where it was made.
const WIND_REACH_M: f64 = 25_000.;

#[derive(Default)]
pub(crate) struct State {
    camera_pad: CameraPad,
    saved: Arc<Vec<Saved>>,
    /// Revision of the maps folder that `saved` was read at.
    scanned: Option<u64>,
    scanning: Option<(u64, JoinHandle<Vec<Saved>>)>,
    choice: Choice,
    frame: Option<Area>,
    /// The last sizes, and what they were worked out for.
    sizes: Option<(Asked, Estimate)>,
    sizing: Option<(Asked, JoinHandle<Estimate>)>,
    job: Option<Job>,
    done: Option<Vec<(Part, Result<(), String>)>>,
    spot: Option<Spot>,
    exporting: Option<(String, JoinHandle<Result<usize, String>>)>,
}

impl State {
    fn withdraw_surface(&mut self) {
        self.choice.surface = false;
        if let Some(job) = &self.job {
            job.monitor.withdraw_surface();
        }
    }
}

#[derive(Clone, PartialEq)]
struct Asked {
    choice: Choice,
    target: Target,
    revision: u64,
}

struct Job {
    monitor: Arc<Monitor>,
    /// Each step with what it was expected to take.
    steps: Vec<(Part, u64)>,
    handle: JoinHandle<Vec<(Part, Result<(), String>)>>,
}

impl Drop for Job {
    fn drop(&mut self) {
        self.monitor.cancel();
    }
}

#[derive(Clone)]
enum What {
    Streets(Box<Pack>),
    Photo(Vec<Sheet>),
    Heights(PathBuf, u8),
    Surface(PathBuf),
}

#[derive(Clone)]
struct Saved {
    id: String,
    what: What,
    /// A hint from the bundled town list, never a reverse-geocoding request.
    near: Option<&'static str>,
    /// `YYYY-MM-DD`
    date: Option<String>,
    bytes: u64,
    area: Area,
    /// Projected centre of a real sheet. The extent of a group can have holes.
    anchor: Point,
}

struct Ground {
    height: Option<f64>,
    zones: Option<Assessment>,
}

struct Spot {
    at: Point,
    looking: Option<JoinHandle<Ground>>,
    found: Option<Ground>,
    /// Zones data the answer was made with.
    data: Option<Arc<Dataset>>,
}

fn id_of(names: &[String]) -> String {
    let mut id = cometa_core::update::sha256_hex(names.join("\n").as_bytes());
    id.truncate(12);
    id
}

fn name_of(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn around(a: Area, b: Area) -> Area {
    let (Area([w, s, e, n]), Area([w2, s2, e2, n2])) = (a, b);
    Area([w.min(w2), s.min(s2), e.max(e2), n.max(n2)])
}

fn square(sheet: &Sheet) -> Area {
    Area::from_view(sheet.center, sheet.span, sheet.span)
}

/// Pick a usable starting point before publishing the group to the page. A
/// corridor shaped like a U or a loop may have nothing at its geometric centre.
fn photo_anchor(area: Area, sheets: &[Sheet]) -> Point {
    let [x, y] = area.center();
    let distance = |p: &Point| (p[0] - x).hypot(p[1] - y);
    sheets
        .iter()
        .map(|s| s.center)
        .min_by(|a, b| distance(a).total_cmp(&distance(b)))
        .unwrap_or([x, y])
}

/// Sheets of one layer and detail that touch are one map for the pilot, who
/// asked for an area and not for its squares.
fn gather(mut sheets: Vec<Sheet>) -> Vec<Vec<Sheet>> {
    let alike = |a: &Sheet, b: &Sheet| a.layer == b.layer && a.width == b.width && a.span == b.span;
    let touch = |a: &Sheet, b: &Sheet| {
        let reach = (a.span + b.span) / 2. + 1.;
        (a.center[0] - b.center[0]).abs() <= reach && (a.center[1] - b.center[1]).abs() <= reach
    };
    let mut maps = Vec::new();
    while let Some(first) = sheets.pop() {
        let mut map = vec![first];
        let mut next = 0;
        while next < map.len() {
            let (near, rest) = sheets
                .into_iter()
                .partition(|sheet| alike(sheet, &map[next]) && touch(sheet, &map[next]));
            sheets = rest;
            map.extend::<Vec<_>>(near);
            next += 1;
        }
        maps.push(map);
    }
    maps
}

fn day(seconds: i64) -> Option<String> {
    chrono::DateTime::from_timestamp(seconds, 0).map(|at| {
        at.with_timezone(&chrono::Local)
            .format("%Y-%m-%d")
            .to_string()
    })
}

/// The maps folder as the pilot knows it: newest first.
fn read(dir: &Path) -> Vec<Saved> {
    let mut saved: Vec<Saved> = packs::list(dir)
        .into_iter()
        .filter_map(|pack| {
            // The whole country is framed on the peninsula, not on the box
            // that also holds the Canaries.
            let area = *pack.selection.areas.first()?;
            Some(Saved {
                id: id_of(&[name_of(&pack.path)]),
                near: None,
                date: Some(pack.date.chars().take(10).collect::<String>()).map(|d| {
                    if d.len() == 8 {
                        format!("{}-{}-{}", &d[..4], &d[4..6], &d[6..])
                    } else {
                        d
                    }
                }),
                bytes: pack.size,
                area,
                anchor: area.center(),
                what: What::Streets(Box::new(pack)),
            })
        })
        .collect();
    saved.extend(gather(atlas::list(dir)).into_iter().map(|mut sheets| {
        sheets.sort_by_key(Sheet::cache_key);
        let area = sheets
            .iter()
            .map(square)
            .reduce(around)
            .unwrap_or_else(|| square(&sheets[0]));
        let names: Vec<_> = sheets.iter().map(Sheet::cache_key).collect();
        let bytes = sheets
            .iter()
            .map(|sheet| {
                let file = sheet.base(dir).with_extension("map");
                std::fs::metadata(file).map_or(0, |meta| meta.len())
            })
            .sum();
        Saved {
            id: id_of(&names),
            near: None,
            date: sheets
                .iter()
                .filter_map(|sheet| sheet.downloaded_at)
                .max()
                .and_then(day),
            bytes,
            area,
            anchor: photo_anchor(area, &sheets),
            what: What::Photo(sheets),
        }
    }));
    saved.extend(
        std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|entry| {
                let path = entry.path();
                let name = name_of(&path);
                if !(name.starts_with("dem-") && name.ends_with(".pmtiles")) {
                    return None;
                }
                let store = DemStore::open(&path).ok()?;
                let meta = entry.metadata().ok()?;
                let stamp = meta.modified().ok()?;
                let stamp = stamp.duration_since(std::time::UNIX_EPOCH).ok()?;
                Some(Saved {
                    id: id_of(&[name]),
                    near: None,
                    date: day(stamp.as_secs() as i64),
                    bytes: meta.len(),
                    area: store.area(),
                    anchor: store.area().center(),
                    what: What::Heights(path, store.zoom()),
                })
            }),
    );
    saved.extend(surfaces::list(dir).into_iter().map(|entry| Saved {
        id: id_of(&[name_of(&entry.path)]),
        near: None,
        date: entry.date.and_then(day),
        bytes: entry.bytes,
        area: entry.area,
        anchor: entry.area.center(),
        what: What::Surface(entry.path),
    }));
    saved.sort_by(|a, b| b.date.cmp(&a.date).then_with(|| a.id.cmp(&b.id)));
    let anchors: Vec<_> = saved.iter().map(|map| map.anchor).collect();
    for (map, town) in saved.iter_mut().zip(cartography::nearby_towns(&anchors)) {
        if !matches!(&map.what, What::Streets(pack) if pack.selection.spain) {
            map.near = town;
        }
    }
    saved
}

fn remove(dir: &Path, saved: &Saved) -> Result<(), String> {
    match &saved.what {
        What::Streets(pack) => pack.remove(dir),
        What::Photo(sheets) => sheets
            .iter()
            .try_for_each(|sheet| atlas::delete_sheet(dir, sheet)),
        What::Heights(path, _) | What::Surface(path) => {
            std::fs::remove_file(path).map_err(|e| e.to_string())
        }
    }
}

/// Every sheet as a georeferenced picture, named by where it is and never by
/// the address it came from.
fn export(dir: &Path, sheets: &[Sheet], to: &Path) -> Result<usize, String> {
    for sheet in sheets {
        let format = sheet.effective_format();
        let path = to.join(format!("{}.{}", sheet.export_stem(), format.ext()));
        atlas::export_sheet(dir, sheet, &path, format)?;
    }
    Ok(sheets.len())
}

/// Degrees in `[west, south]`, `[east, north]` order, as the page draws.
fn corners(Area([w, s, e, n]): Area) -> [[f64; 2]; 2] {
    let [south, west] = atlas::unproject([w, s]);
    let [north, east] = atlas::unproject([e, n]);
    [[west, south], [east, north]]
}

fn turned([lat, lon]: Point) -> [f64; 2] {
    [lon, lat].map(|n| (n * 1e7).round() / 1e7)
}

/// «40.4, -3.7», «40,4 -3,7» or «40° 25' N, 3° 42' W» as `[lat, lon]`.
fn coordinates(typed: &str) -> Option<Point> {
    let typed = typed.trim().to_uppercase();
    let allowed = |c: char| c.is_ascii_digit() || " .,;+-°º'’′\"”″NSEWO".contains(c);
    if !typed.chars().any(|c| c.is_ascii_digit()) || !typed.chars().all(allowed) {
        return None;
    }
    // A comma between digits is a decimal one only when something else parts
    // the two coordinates.
    let decimal_commas = !typed.contains('.')
        && (typed.contains(';') || typed.split_whitespace().count() > 1)
        && typed
            .as_bytes()
            .windows(3)
            .any(|w| w[0].is_ascii_digit() && w[1] == b',' && w[2].is_ascii_digit());
    let mut numbers = Vec::new();
    let mut sides = Vec::new();
    let mut separator = None;
    let mut word = String::new();
    let chars: Vec<_> = typed.chars().chain(std::iter::once(' ')).collect();
    for (i, &c) in chars.iter().enumerate() {
        let decimal = c == ','
            && decimal_commas
            && i > 0
            && chars[i - 1].is_ascii_digit()
            && chars.get(i + 1).is_some_and(char::is_ascii_digit);
        if c.is_ascii_digit() || c == '.' || decimal || (matches!(c, '-' | '+') && word.is_empty())
        {
            word.push(if c == ',' { '.' } else { c });
            continue;
        }
        if matches!(c, '-' | '+') {
            return None;
        }
        if !word.is_empty() {
            let n = word.parse::<f64>().ok()?;
            numbers.push((n, word.starts_with(['-', '+'])));
            word.clear();
        }
        if matches!(c, ',' | ';') && separator.replace(numbers.len()).is_some() {
            return None;
        }
        if "NSEWO".contains(c) {
            sides.push((c, numbers.len()));
        }
    }
    // A hemisphere suffix ends an axis, a prefix starts one. The axes
    // need not have the same number of minutes and seconds fields.
    let (split, hemispheres) = match sides.as_slice() {
        [] => (
            separator.or_else(|| (numbers.len() == 2).then_some(1))?,
            None,
        ),
        &[(a, 0), (b, k)] if k > 0 => (k, Some([a, b])),
        &[(a, k), (b, end)] if end == numbers.len() => (k, Some([a, b])),
        _ => return None,
    };
    if separator.is_some_and(|k| k != split) {
        return None;
    }
    let degrees = |part: &[(f64, bool)], side: Option<char>| {
        if !(1..=3).contains(&part.len()) {
            return None;
        }
        let (first, signed) = part[0];
        let negative = side.map_or(first.is_sign_negative(), |c| "SWO".contains(c));
        if signed && negative != first.is_sign_negative() {
            return None;
        }
        let mut value = first.abs();
        for (i, &(n, sign)) in part.iter().enumerate().skip(1) {
            if sign || n >= 60. || part[i - 1].0.fract() != 0. {
                return None;
            }
            value += n / 60f64.powi(i as i32);
        }
        Some(if negative { -value } else { value })
    };
    let mut pair = [
        degrees(&numbers[..split], hemispheres.map(|s| s[0]))?,
        degrees(&numbers[split..], hemispheres.map(|s| s[1]))?,
    ];
    if let Some([first, second]) = hemispheres {
        let latitude = |c| matches!(c, 'N' | 'S');
        if latitude(first) == latitude(second) {
            return None;
        }
        if !latitude(first) {
            pair.swap(0, 1);
        }
    }
    let [lat, lon] = pair;
    (lat.abs() <= 85. && lon.abs() <= 180.).then_some(pair)
}

fn find(query: &str) -> Value {
    if let Some(at) = coordinates(query) {
        let name = format!("{:.5}, {:.5}", at[0], at[1]);
        return json!([{"name": name, "at": turned(at)}]);
    }
    let found = cartography::search(query).into_iter();
    found
        .map(|(name, xy, span)| {
            json!({"name": name, "bounds": corners(Area::from_view(xy, span, span))})
        })
        .collect()
}

/// Initial course from `a` to `b`, degrees from north.
fn bearing([a, b]: Point, [c, d]: Point) -> f64 {
    let (a, c, turn) = (a.to_radians(), c.to_radians(), (d - b).to_radians());
    let east = turn.sin() * c.cos();
    let north = a.cos() * c.sin() - a.sin() * c.cos() * turn.cos();
    east.atan2(north).to_degrees().rem_euclid(360.)
}

/// Where the pilot can be taken: each place only when it really is somewhere.
fn places(app: &CometaApp) -> Vec<Value> {
    // A recorded clip is another flight.
    let live = !app.clip_hides_instruments();
    let now = live.then(|| crate::record::fix(&app.snapshot)).flatten();
    let earlier = app
        .demo
        .is_none()
        .then(|| {
            let seen = app.tracker.seen.as_ref().map(|(seen, _)| seen);
            seen.or(app.tracker.previous.as_ref())
        })
        .flatten();
    let pilot = crate::minimap::pilot_point(app);
    let home = live.then(|| crate::minimap::home(&app.snapshot)).flatten();
    let far = |at: Point| pilot.map(|p| crate::minimap::distance(atlas::distance(p, at)));
    let place = |id: &str, name: &str, at: Option<Point>, why: &str| {
        json!({
            "id": id,
            "name": text(name),
            "at": at.map(turned),
            "detail": match at {
                None => Some(text(why)),
                Some(at) if id != "pilot" => far(at),
                Some(_) => None,
            },
        })
    };
    let drone = match (now, earlier) {
        (None, Some(seen)) => {
            let at = Some([seen.lat, seen.lon]);
            let mut last = place("drone", "Última posición del dron", at, "");
            last["when"] = json!(crate::minimap::when(seen));
            last["height"] = json!(seen.alt_m.round());
            last
        }
        _ => place(
            "drone",
            "Dron",
            now,
            "Sin posición: conecta un dron con GPS",
        ),
    };
    let mut you = place(
        "pilot",
        "Tú",
        pilot,
        "Sin tu posición: mira Ajustes, Espacio aéreo",
    );
    // Knowing the town is enough to take the map there, as long as it is said.
    let near = app.tracker.pilot_fix().filter(|_| app.demo.is_none());
    if let Some(near) = near.filter(|_| pilot.is_none()) {
        you["at"] = json!(turned(near.point()));
        you["detail"] = json!(format!("±{}", crate::minimap::distance(near.accuracy_m)));
    }
    vec![
        drone,
        you,
        place("home", "Despegue", home, "Aún no hay punto de casa"),
        place(
            "encinar",
            "El Encinar, el campo del simulador",
            Some(HOME),
            "",
        ),
    ]
}

/// The one thread that reads the folder, and its answer once ready.
fn scan(app: &mut CometaApp) {
    let dir = app.missions.map.root.clone();
    let state = &mut app.maps_page;
    if let Some((revision, job)) = state.scanning.take_if(|(_, job)| job.is_finished()) {
        state.saved = Arc::new(job.join().unwrap_or_default());
        state.scanned = Some(revision);
    }
    let revision = maps_revision();
    if state.scanning.is_none() && state.scanned != Some(revision) {
        state.scanning = Some((revision, std::thread::spawn(move || read(&dir))));
    }
}

/// A pending download may outlive the page, but its optional survey must
/// never start or continue across a device connection.
pub(super) fn offline_for_maps(app: &CometaApp) -> bool {
    !app.leaving
        // lesson_source also checks that a disconnect happened on the ground.
        && matches!(app.banner_stage.as_str(), "idle" | "disconnected")
        && matches!(app.snapshot.stage, Stage::Idle | Stage::Disconnected)
        && app.bench.is_none()
        && matches!(app.lesson_source(), crate::autopilot::Source::Offline)
        && !app.maybe_flying()
}

/// A flyby moves a map camera only. Do not offer that view during link setup,
/// a flight, a USB test, another simulation or a mission confirmation.
pub(super) fn can_rehearse(app: &CometaApp) -> bool {
    app.map_studio.open
        && app.confirm.is_none()
        && offline_for_maps(app)
        && app.map_studio.survey.review.is_none()
        && app.map_studio.upload_rx.is_none()
        && app.map_studio.pending_plan.is_none()
}

// A map-only copy of the four axes already sampled by the app. A bridge
// subscription or command can refresh a slice between turns, so only tick()
// may timestamp a reading. The device packet need not change on a held stick.
const CAMERA_PAD_TTL: Duration = Duration::from_millis(250);

#[derive(Default)]
struct CameraPad {
    generation: u32,
    sample: Option<CameraSample>,
}

struct CameraSample {
    read: Instant,
    at: i64,
    slot: u8,
    mapping: CameraMapping,
    sticks: [f64; 4],
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct CameraMapping {
    mode: u8,
    invert: [bool; 4],
}

impl CameraMapping {
    fn from_settings(settings: &Settings) -> Self {
        Self {
            mode: if settings.mode == 1 { 1 } else { 2 },
            invert: [
                settings.invert_throttle,
                settings.invert_yaw,
                settings.invert_pitch,
                settings.invert_roll,
            ],
        }
    }
}

impl CameraPad {
    fn observe(&mut self, pad: GamepadReading, settings: &Settings, now: Instant, at: i64) {
        let Some(slot) = pad.slot else {
            self.sample = None;
            return;
        };
        let raw = [pad.lx, pad.ly, pad.rx, pad.ry];
        if !raw.iter().all(|v| v.is_finite()) {
            self.sample = None;
            return;
        }
        // Use Cometa's non-ELRS assignment and signs. The free camera applies
        // its own radial dead zone and curve once, after this permutation.
        let mapping = CameraMapping::from_settings(settings);
        let [roll, pitch, throttle, yaw] =
            cometa_core::flight::pilot_axes(raw, 0., mapping.mode, mapping.invert);
        // A brief loss and return may be coalesced into a single bridge frame.
        if self.sample.as_ref().is_none_or(|old| {
            old.slot != slot
                || old.mapping != mapping
                || now.duration_since(old.read) >= CAMERA_PAD_TTL
                || at < old.at
        }) {
            self.generation = self.generation.wrapping_add(1);
        }
        self.sample = Some(CameraSample {
            read: now,
            at,
            slot,
            mapping,
            sticks: [yaw, throttle, roll, pitch].map(|v| (v * 1000.).round() / 1000.),
        });
    }

    fn value(&self, now: Instant) -> Value {
        let Some(sample) = &self.sample else {
            return Value::Null;
        };
        if now.duration_since(sample.read) >= CAMERA_PAD_TTL {
            return Value::Null;
        }
        json!({
            "at": sample.at,
            "generation": self.generation,
            "slot": sample.slot,
            "sticks": sample.sticks,
        })
    }
}

fn camera_reading(app: &CometaApp) -> Option<GamepadReading> {
    let pad = app.pad_reading?;
    // Maps can cover a menu that will still be open when the pilot returns.
    (app.page_shown() == Some("maps")
        && app.keys.focused
        && app.keys.front
        && !app.page.typing
        && app.send_diag.is_none()
        && app.pad_wizard.is_none()
        && app.pad_check.is_none()
        && !app.pad_mute
        && !app.map_pad_reserved()
        && can_rehearse(app))
    .then_some(pad)
}

fn camera_pad(app: &mut CometaApp) -> Value {
    // Permission may have changed since the last turn, e.g. on a command.
    let sample = &app.maps_page.camera_pad.sample;
    let mapping = CameraMapping::from_settings(&app.settings);
    if camera_reading(app).is_none() || sample.as_ref().is_some_and(|s| s.mapping != mapping) {
        app.maps_page.camera_pad.sample = None;
    }
    app.maps_page.camera_pad.value(Instant::now())
}

fn library(app: &mut CometaApp) -> Value {
    scan(app);
    let state = &app.maps_page;
    let pilot = crate::minimap::pilot_point(app);
    let saved: Vec<Value> = state
        .saved
        .iter()
        .map(|saved| {
            let (kind, layer, zoom, sheets, metres) = match &saved.what {
                What::Streets(pack) => {
                    let zoom = Some(pack.selection.zoom);
                    let kind = if pack.selection.spain {
                        "spain"
                    } else {
                        "streets"
                    };
                    (kind, None, zoom, None, None)
                }
                What::Photo(sheets) => {
                    let layer = match sheets[0].layer {
                        Layer::Topo => "topo",
                        Layer::Forest => "forest",
                        Layer::Aerial | Layer::Satellite => "aerial",
                    };
                    let [lat, _] = atlas::unproject(sheets[0].center);
                    let metres = sheets[0].resolution_m_per_px() * lat.to_radians().cos();
                    ("photo", Some(layer), None, Some(sheets.len()), Some(metres))
                }
                What::Heights(_, zoom) => ("relief", None, Some(*zoom), None, None),
                What::Surface(_) => ("surface", None, None, None, None),
            };
            let bounds = corners(saved.area);
            let anchor = atlas::unproject(saved.anchor);
            json!({
                "id": saved.id,
                "kind": kind,
                "layer": layer,
                "zoom": zoom,
                "sheets": sheets,
                "metres": metres.map(|m| (m * 100.).round() / 100.),
                "date": saved.date,
                "bytes": saved.bytes,
                "bounds": bounds,
                "anchor": turned(anchor),
                "near": saved.near,
                // Two maps of the same day and kind are told apart by where they are.
                "away": pilot.map(|p| crate::minimap::distance(atlas::distance(p, anchor))),
            })
        })
        .collect();
    json!({
        "places": places(app),
        "canRehearse": can_rehearse(app),
        "saved": state.scanned.map(|_| saved),
        "exporting": state.exporting.as_ref().map(|(id, _)| id),
        "busy": state.job.is_some(),
    })
}

fn target(app: &CometaApp) -> Target {
    let route = &app.map_studio.active_plan.waypoints;
    Target {
        view: app.maps_page.choice.centered_view().or(app.maps_page.frame),
        route: if route.len() < 2 {
            Vec::new()
        } else {
            route.iter().map(|w| [w.lat, w.lon]).collect()
        },
    }
}

fn asked(app: &CometaApp) -> Asked {
    Asked {
        choice: app.maps_page.choice.clone(),
        target: target(app),
        revision: maps_revision(),
    }
}

/// Works the sizes out on a thread, one at a time, until they match the question.
fn measure(app: &mut CometaApp, now: &Asked) {
    let dir = app.missions.map.root.clone();
    let state = &mut app.maps_page;
    if let Some((asked, job)) = state.sizing.take_if(|(_, job)| job.is_finished()) {
        if let Ok(estimate) = job.join() {
            state.sizes = Some((asked, estimate));
        }
    }
    let known = state.sizes.as_ref().is_some_and(|(asked, _)| asked == now);
    if !known && state.sizing.is_none() {
        let asked = now.clone();
        let job = std::thread::spawn(move || offline::estimate(&asked.choice, &asked.target, &dir));
        state.sizing = Some((now.clone(), job));
    }
}

/// The steps a press of the button would take, and whether they fit.
fn steps(choice: &Choice, estimate: &Estimate) -> Vec<(Part, u64)> {
    estimate
        .iter()
        .filter(|(part, _)| choice.wants(*part))
        .filter_map(|(part, size)| {
            let size = size.as_ref().ok()?;
            // Sheets and heights that are here are not asked for again; a
            // street map is, to bring it up to date.
            (size.bytes > 0).then_some((*part, size.bytes))
        })
        .collect()
}

fn fraction(job: &Job) -> (Part, f64) {
    let (step, received, total) = job.monitor.state();
    let step = step.min(job.steps.len() - 1);
    let (part, expected) = job.steps[step];
    let all: u64 = job.steps.iter().map(|(_, bytes)| bytes).sum();
    let before: u64 = job.steps[..step].iter().map(|(_, bytes)| bytes).sum();
    // Only the streets say beforehand how much they are; the rest are counted
    // against what was expected, and never finish before they do.
    let of_step = if part == Part::Streets && total > 0 {
        received as f64 / total as f64
    } else {
        received as f64 / expected.max(1) as f64
    };
    let done = before as f64 + of_step.min(0.98) * expected as f64;
    (part, done / all.max(1) as f64)
}

fn download(app: &mut CometaApp) -> Value {
    let viewer = can_rehearse(app);
    if !viewer && app.maps_page.choice.surface && !offline_for_maps(app) {
        app.maps_page.withdraw_surface();
    }
    let now = asked(app);
    measure(app, &now);
    let free = offline::free_space(&app.missions.map.root);
    let route = &now.target.route;
    let state = &app.maps_page;
    let choice = &state.choice;
    let sizes = state.sizes.as_ref().filter(|(asked, _)| *asked == now);
    // Old sizes stay on screen while the new ones are worked out.
    let shown = state.sizes.as_ref().map(|(_, estimate)| estimate);
    let total: u64 = shown.map_or(0, |e| steps(choice, e).iter().map(|s| s.1).sum());
    let parts: Vec<Value> = choice
        .parts()
        .filter(|part| viewer || *part != Part::Surface)
        .map(|part| {
            let size = shown.and_then(|e| e.iter().find(|(p, _)| *p == part));
            let size = size.map(|(_, size)| size);
            json!({
                "part": part,
                "bytes": size.and_then(|s| s.as_ref().ok()).map(|s| s.bytes),
                "have": size.and_then(|s| s.as_ref().ok()).is_some_and(|s| s.have),
                "why": size.and_then(|s| s.as_ref().err()).map(|e| why(e, "No se pudo calcular")),
            })
        })
        .collect();
    let (cell, px) = choice.sheet(Layer::Aerial);
    let lat = now
        .target
        .view
        .map_or(40., |view| atlas::unproject(view.center())[0]);
    let metres = cell / f64::from(px) * lat.to_radians().cos();
    let centered = choice.centered_view().map(|Area([w, s, e, n])| {
        let bounds = [
            turned(atlas::unproject([w, s])),
            turned(atlas::unproject([e, n])),
        ];
        json!({ "bounds": bounds, "metres": (cell * lat.to_radians().cos()).round() })
    });
    let corridor = if choice.reach == Reach::Route {
        // Enough to draw the line: the page does not fly it.
        let every = route.len().div_ceil(500).max(1);
        route
            .iter()
            .step_by(every)
            .chain(route.last())
            .map(|&p| turned(p))
            .collect()
    } else {
        Vec::new()
    };
    let job = state.job.as_ref().map(|job| {
        let (part, value) = fraction(job);
        let done = (value * total_of(job) as f64) as u64;
        json!({"part": part, "value": (value * 1000.).round() / 1000.,
            "bytes": done, "of": total_of(job), "stopping": job.monitor.cancelled()})
    });
    let done = state.done.as_ref().map(|done| {
        done.iter()
            .map(|(part, result)| {
                let why = result
                    .as_ref()
                    .err()
                    .map(|e| why(e, "No se pudo descargar"));
                json!({"part": part, "why": why})
            })
            .collect::<Vec<_>>()
    });
    json!({
        "choice": choice,
        "centered": centered,
        "route": route.len(),
        "corridor": corridor,
        "parts": parts,
        "ready": sizes.is_some(),
        "total": total,
        "free": free,
        "fits": free.is_none_or(|free| total < free),
        "with": {
            "streetZoom": choice.street_zoom(),
            "reliefZoom": choice.relief_zoom(),
            "cell": cell,
            "px": px,
            "metres": (metres * 100.).round() / 100.,
        },
        "job": job,
        "done": done,
    })
}

fn why(cause: &str, plain: &str) -> String {
    text(crate::i18n::readable(cause, plain))
}

fn total_of(job: &Job) -> u64 {
    job.steps.iter().map(|(_, bytes)| bytes).sum()
}

/// Answers what was asked about the point of the mark, off the app's thread.
fn look(app: &mut CometaApp) {
    let dir = app.missions.map.root.clone();
    let data = app.missions.map.enaire.data.clone();
    let Some(spot) = &mut app.maps_page.spot else {
        return;
    };
    if let Some(job) = spot.looking.take_if(|job| job.is_finished()) {
        spot.found = job.join().ok();
    }
    let same = match (&spot.data, &data) {
        (Some(a), Some(b)) => Arc::ptr_eq(a, b),
        (a, b) => a.is_none() && b.is_none(),
    };
    if spot.looking.is_none() && (spot.found.is_none() || !same) {
        let [lat, lon] = spot.at;
        spot.data = data.clone();
        spot.looking = Some(std::thread::spawn(move || {
            let ground = dem::cached_ground(&dir, lat, lon);
            let zones = data.filter(|data| data.has_layer()).map(|data| {
                let now = chrono::Utc::now();
                let sample = [FixSample {
                    lat,
                    lon,
                    height_m: None,
                    datum: CraftDatum::Unknown,
                    role: enaire::SampleRole::Craft,
                }];
                let query = AssessQuery {
                    now,
                    today: now.date_naive(),
                    ground: enaire::needs_terrain(&data, &sample).then(|| {
                        ground
                            .unwrap_or_else(|| dem::ZoneGround::missing(dem::Z12_NOMINAL_M_PER_PX))
                    }),
                    from_ip: false,
                };
                enaire::assess(&data, &sample, query)
            });
            Ground {
                height: ground.and_then(|ground| ground.egm96_m),
                zones,
            }
        }));
    }
}

/// The wind of the forecast, only where it says something about that place.
fn wind_at(app: &CometaApp, at: Point) -> Value {
    let demo = app.demo.is_some();
    let now = chrono::Utc::now().timestamp();
    let none = |why: String| json!({"wind": null, "why": why});
    if !demo && !app.settings.weather_enabled {
        return none(text("El tiempo está desactivado"));
    }
    let Some(data) = app.weather.data_for(demo, now) else {
        return none(text("Aún no hay previsión"));
    };
    let away = atlas::distance([data.latitude, data.longitude], at);
    if !demo && away > WIND_REACH_M {
        let far = crate::minimap::distance(away);
        return none(fill("La previsión es de otro sitio, a ~", &[&far]));
    }
    json!({"wind": crate::weather::wind(app), "why": null})
}

fn zones_at(found: Option<&Ground>, data: Option<&Dataset>) -> Value {
    let Some(data) = data.filter(|data| data.has_layer()) else {
        return json!({"data": false});
    };
    let Some(zones) = found.and_then(|found| found.zones.as_ref()) else {
        return Value::Null;
    };
    let level = crate::enaire::status_tone(zones.state);
    // Nothing published here is never a clearance: only what these data say.
    let (title, level) = if zones.hits.is_empty() && zones.state == enaire::ZoneState::Review {
        (text("Sin zonas en estos datos"), Tone::Quiet)
    } else {
        let level = if level == Tone::Info {
            Tone::Warn
        } else {
            level
        };
        (crate::enaire::state_label(zones.state).to_owned(), level)
    };
    let hits: Vec<Value> = zones
        .hits
        .iter()
        .take(12)
        .map(|hit| {
            json!({
                "title": hit.title,
                "layer": hit.layer as u8,
                "kind": text(hit.kind.label()),
                "group": text(hit.layer.label()),
                "limits": hit.limits,
                "reason": text(crate::enaire::reason_label(&hit.reason)),
                "message": hit.message,
                "contact": hit.contact,
                "active": hit.active,
            })
        })
        .collect();
    json!({
        "data": true,
        "title": title,
        "tone": tone(level),
        "hits": hits,
        "more": zones.hits.len().saturating_sub(12),
        "date": data.downloaded.get(..10),
    })
}

fn here(app: &mut CometaApp) -> Value {
    look(app);
    let Some(spot) = &app.maps_page.spot else {
        return Value::Null;
    };
    let [lat, lon] = spot.at;
    let pilot = crate::minimap::pilot_point(app);
    let from = pilot.map(|p| {
        let far = crate::minimap::distance(atlas::distance(p, spot.at));
        fill("A ~ de ti, al ~", &[&far, &compass(bearing(p, spot.at))])
    });
    let found = spot.found.as_ref();
    json!({
        "at": turned(spot.at),
        "coords": format!("{lat:.5}, {lon:.5}"),
        "from": from,
        "looking": found.is_none(),
        "height": found.and_then(|found| found.height).map(f64::round),
        "zones": zones_at(found, app.missions.map.enaire.data.as_deref()),
        "wind": wind_at(app, spot.at),
    })
}

/// Every turn: finished work reaches the app whether or not a screen is open.
pub(crate) fn tick(app: &mut CometaApp) {
    // The download panel may be hidden throughout a connection or a demo.
    // Don't carry its optional selection into a later offline session.
    if app.maps_page.choice.surface
        && (!offline_for_maps(app) || (app.maps_page.job.is_none() && !app.map_studio.open))
    {
        app.maps_page.withdraw_surface();
    }
    if let Some(pad) = camera_reading(app) {
        app.maps_page.camera_pad.observe(
            pad,
            &app.settings,
            Instant::now(),
            chrono::Utc::now().timestamp_millis(),
        );
    } else {
        app.maps_page.camera_pad.sample = None;
    }
    if let Some(mut job) = app.maps_page.job.take_if(|job| job.handle.is_finished()) {
        let handle = std::mem::replace(&mut job.handle, std::thread::spawn(Vec::new));
        let done = handle.join().unwrap_or_else(|_| {
            job.steps
                .iter()
                .map(|&(part, _)| (part, Err("panic".into())))
                .collect()
        });
        for (part, why) in done
            .iter()
            .filter_map(|(p, r)| Some((p, r.as_ref().err()?)))
        {
            cometa_core::logbuf::warn("atlas", &format!("save_failed part={part:?} err=\"{why}\""));
        }
        // What arrived is on disk even if the rest failed.
        maps_changed();
        if job.monitor.cancelled() {
            app.toast(text("Descarga cancelada"), Tone::Info);
        } else if done.iter().all(|(_, result)| result.is_ok()) {
            app.toast(text("Mapa guardado sin conexión"), Tone::Ok);
        } else {
            app.toast(text("Una parte del mapa no se ha descargado"), Tone::Warn);
        }
        app.maps_page.done = Some(done);
    }
    if let Some((_, job)) = app
        .maps_page
        .exporting
        .take_if(|(_, job)| job.is_finished())
    {
        match job.join().unwrap_or_else(|_| Err("panic".into())) {
            Ok(count) => app.toast(fill("Mapa exportado: ~ archivos", &[&count]), Tone::Ok),
            Err(e) => {
                cometa_core::logbuf::warn("atlas", &format!("export_failed err=\"{e}\""));
                app.toast(why(&e, "No se pudo exportar el mapa"), Tone::Warn);
            }
        }
    }
}

fn start(app: &mut CometaApp) {
    let now = asked(app);
    if now.choice.surface && !can_rehearse(app) {
        app.maps_page.withdraw_surface();
        app.toast(text("Solo disponible sin un dron conectado"), Tone::Info);
        return;
    }
    let dir = app.missions.map.root.clone();
    let state = &mut app.maps_page;
    if state.job.is_some() {
        return;
    }
    let Some((_, estimate)) = state.sizes.as_ref().filter(|(asked, _)| *asked == now) else {
        app.toast(text("Espera a que se calcule el tamaño"), Tone::Info);
        return;
    };
    let steps = steps(&now.choice, estimate);
    let total: u64 = steps.iter().map(|(_, bytes)| bytes).sum();
    if steps.is_empty() {
        return;
    }
    if offline::free_space(&dir).is_some_and(|free| free <= total) {
        app.toast(text("No cabe en el disco"), Tone::Warn);
        return;
    }
    let monitor = Arc::<Monitor>::default();
    let watch = monitor.clone();
    let parts: Vec<Part> = steps.iter().map(|(part, _)| *part).collect();
    let handle =
        std::thread::spawn(move || offline::run(&parts, &now.choice, &now.target, &dir, &watch));
    state.done = None;
    state.job = Some(Job {
        monitor,
        steps,
        handle,
    });
}

fn command(app: &mut CometaApp, name: &str, args: &Args) -> Answer {
    match name {
        "maps.flyby" => {
            return Ok(Some(if can_rehearse(app) {
                crate::basemap::flyby_coverage(app)
            } else {
                Value::Null
            }));
        }
        "maps.find" => {
            let query = args.str("q")?;
            if query.len() > 100 {
                return Err("q".into());
            }
            return Ok(Some(find(query)));
        }
        "maps.here" => {
            let at: Option<[f64; 2]> = args.get("at")?;
            app.maps_page.spot = match at {
                None => None,
                Some([lon, lat]) if lat.abs() <= 85. && lon.abs() <= 180. => Some(Spot {
                    at: [lat, lon],
                    looking: None,
                    found: None,
                    data: None,
                }),
                Some(_) => return Err("at".into()),
            };
        }
        "maps.copy" => {
            if let Some(spot) = &app.maps_page.spot {
                let [lat, lon] = spot.at;
                if crate::clipboard::copy_text(&format!("{lat:.5}, {lon:.5}")) {
                    app.toast(text("Coordenadas copiadas"), Tone::Ok);
                } else {
                    app.toast(text("No se han podido copiar"), Tone::Warn);
                }
            }
        }
        "maps.choose" => {
            let mut choice: Choice = args.get("choice")?;
            if choice.center.is_some() && choice.centered_view().is_none() {
                return Err("center".into());
            }
            // A new area needs a new opt-in. The 3D preset itself remains local.
            if !can_rehearse(app)
                || choice.surface_area().is_none()
                || choice.surface_area() != app.maps_page.choice.surface_area()
                || (app.maps_page.job.is_some() && !app.maps_page.choice.surface)
            {
                choice.surface = false;
            }
            if !choice.surface && app.maps_page.choice.surface {
                app.maps_page.withdraw_surface();
            }
            app.maps_page.choice = choice;
            app.maps_page.done = None;
        }
        "maps.frame" => {
            let [[w, s], [e, n]]: [[f64; 2]; 2] = args.get("bounds")?;
            let inside = |lon: f64, lat: f64| lon.abs() <= 180. && lat.abs() <= 85.;
            if !(inside(w, s) && inside(e, n) && w < e && s < n) {
                return Err("bounds".into());
            }
            app.maps_page.frame = Some(Area::gps(w, s, e, n));
        }
        "maps.download" => start(app),
        "maps.cancel" => {
            if let Some(job) = &app.maps_page.job {
                job.monitor.cancel();
            }
        }
        "maps.dismiss" => app.maps_page.done = None,
        "maps.delete" => {
            let id = args.str("id")?;
            // A download may be writing the very files.
            if app.maps_page.job.is_some() {
                app.toast(text("Espera a que termine la descarga"), Tone::Info);
                return DONE;
            }
            let dir = app.missions.map.root.clone();
            let saved = app.maps_page.saved.iter().find(|saved| saved.id == id);
            let result = remove(&dir, saved.ok_or("id")?);
            if result.is_err() {
                app.toast(text("No se ha podido borrar el mapa"), Tone::Danger);
            }
            maps_changed();
        }
        "maps.export" => {
            let id = args.str("id")?.to_owned();
            let saved = app.maps_page.saved.iter().find(|saved| saved.id == id);
            let Some(What::Photo(sheets)) = saved.map(|saved| saved.what.clone()) else {
                return Err("id".into());
            };
            let dir = app.missions.map.root.clone();
            app.host.dialog(
                |dialog| dialog.pick_folder(),
                move |app, to| {
                    if app.maps_page.exporting.is_none() {
                        let job = std::thread::spawn(move || export(&dir, &sheets, &to));
                        app.maps_page.exporting = Some((id, job));
                    }
                },
            );
        }
        _ => return Ok(None),
    }
    DONE
}

#[cfg(test)]
fn scenes() -> Vec<CometaApp> {
    let mut quiet = super::interaction::isolated_app();
    quiet.missions.map.root = tempfile::tempdir().unwrap().keep();
    quiet.tracker.previous = Some(tests::left_behind());
    let mut full = tests::stocked();
    full.toggle_demo();
    // Keep this contract scene fresh across the 30-day boundary. The
    // airspace scene covers old data and map export tests use the fixed date.
    let mut zone = tests::zone();
    zone.downloaded = chrono::Utc::now().date_naive().to_string();
    full.missions.map.enaire.data = Some(Arc::new(zone));
    command(
        &mut full,
        "maps.here",
        &Args::of(json!({"at": [-3.64, 40.62]})),
    )
    .unwrap();
    full.maps_page.done = Some(vec![
        (Part::Streets, Ok(())),
        (Part::Aerial, Err("x".into())),
    ]);
    full.maps_page.job = Some(Job {
        monitor: Arc::default(),
        steps: vec![(Part::Streets, 10)],
        handle: std::thread::spawn(Vec::new),
    });
    tests::settle(&mut full);
    vec![quiet, full]
}

#[cfg(test)]
mod tests {
    use super::super::interaction::isolated_app;
    use super::*;
    use cometa_core::atlas::SheetFormat;

    fn camera_sample() -> GamepadReading {
        GamepadReading {
            slot: Some(0),
            packet: 7,
            lx: -1.2,
            ly: 0.1251,
            rx: 1.25,
            ry: -0.5,
            lt: 0.9,
            rt: 0.8,
            buttons: XINPUT_A,
        }
    }

    #[test]
    fn camera_pad_publishes_only_finite_axes_and_a_fresh_stamp_for_a_held_stick() {
        let mut feed = CameraPad::default();
        let settings = Settings::default();
        let now = Instant::now();
        assert!(feed.value(now).is_null());
        let mut pad = camera_sample();
        feed.observe(pad, &settings, now, 1000);
        let shown = json!({
            "at": 1000, "generation": 1, "slot": 0, "sticks": [-1., 0.125, 1., -0.5]
        });
        assert_eq!(feed.value(now), shown);
        let next = now + Duration::from_millis(50);
        assert_eq!(feed.value(next), shown);
        feed.observe(pad, &settings, next, 1050);
        assert_eq!(feed.value(next)["at"], 1050);
        assert_eq!(feed.value(next)["generation"], 1);
        assert!(feed.value(next + CAMERA_PAD_TTL).is_null());
        for invalid in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            pad.rx = invalid;
            feed.observe(pad, &settings, next, 1050);
            assert!(feed.value(next).is_null());
        }
        pad = camera_sample();
        pad.slot = None;
        feed.observe(pad, &settings, next, 1050);
        assert!(feed.value(next).is_null());
    }

    #[test]
    fn camera_pad_obeys_non_elrs_modes_and_inversions_independent_of_flight_input() {
        let now = Instant::now();
        let pad = GamepadReading {
            lx: 0.25,
            ly: 0.5,
            rx: -0.75,
            ry: -1.,
            ..camera_sample()
        };
        let mut feed = CameraPad::default();
        let mut generation = 0;
        // The bridge always carries turn, height, sideways and forward.
        for (mode, axes) in [(2, [0.25, 0.5, -0.75, -1.]), (1, [-0.75, -1., 0.25, 0.5])] {
            for mask in 0..16 {
                generation += 1;
                let expected: [f64; 4] = std::array::from_fn(|i| {
                    if mask & (1 << i) == 0 {
                        axes[i]
                    } else {
                        -axes[i]
                    }
                });
                for input_source in [InputSource::Gamepad, InputSource::Keyboard] {
                    let settings = Settings {
                        input_source,
                        mode,
                        invert_yaw: mask & 1 != 0,
                        invert_throttle: mask & 2 != 0,
                        invert_roll: mask & 4 != 0,
                        invert_pitch: mask & 8 != 0,
                        ..Settings::default()
                    };
                    feed.observe(pad, &settings, now, generation);
                    let value = feed.value(now);
                    assert_eq!(value["sticks"], json!(expected));
                    assert_eq!(value["generation"], generation);
                }
            }
        }
    }

    #[test]
    fn camera_pad_interruptions_survive_a_coalesced_disconnect_or_slot_change() {
        let mut feed = CameraPad::default();
        let settings = Settings::default();
        let now = Instant::now();
        let mut pad = camera_sample();
        feed.observe(pad, &settings, now, 1000);
        feed.sample = None;
        feed.observe(pad, &settings, now, 1001);
        assert_eq!(feed.value(now)["generation"], 2);
        pad.slot = Some(2);
        feed.observe(pad, &settings, now, 1002);
        assert_eq!(feed.value(now)["slot"], 2);
        assert_eq!(feed.value(now)["generation"], 3);
        pad.slot = Some(0);
        feed.observe(pad, &settings, now, 1003);
        assert_eq!(feed.value(now)["generation"], 4);
        let late = now + CAMERA_PAD_TTL;
        feed.observe(pad, &settings, late, 1253);
        assert_eq!(feed.value(late)["generation"], 5);
        feed.observe(pad, &settings, late, 1100);
        assert_eq!(feed.value(late)["generation"], 6);
    }

    fn run(app: &mut CometaApp, name: &str, args: Value) -> Value {
        command(app, name, &Args::of(args))
            .expect(name)
            .expect(name)
    }

    #[test]
    fn the_flyby_preserves_its_center_when_the_map_moves_and_starts_no_job() {
        let mut app = isolated_app();
        let choice = Choice {
            center: Some([1., 2.]),
            detail: 2,
            ..Choice::default()
        };
        run(&mut app, "maps.choose", json!({"choice": choice}));
        let pinned = target(&app).view;
        assert!(pinned.is_some());
        let frame = json!({"bounds": [[0.,0.],[1.,1.]]});
        run(&mut app, "maps.frame", frame);
        assert_eq!(target(&app).view, pinned);
        assert!(download(&mut app)["centered"]["bounds"].is_array());
        assert!(app.maps_page.job.is_none());
        let mut bad = choice.clone();
        bad.center = Some([181., 5.]);
        let args = Args::of(json!({"choice": bad}));
        assert!(command(&mut app, "maps.choose", &args).is_err());
        assert_eq!(app.maps_page.choice, choice);
        run(
            &mut app,
            "maps.choose",
            json!({"choice": Choice::default()}),
        );
        assert_eq!(target(&app).view, app.maps_page.frame);
        assert_ne!(target(&app).view, pinned);
        assert!(download(&mut app)["centered"].is_null());
        assert!(app.maps_page.job.is_none());
    }

    #[test]
    fn switching_areas_or_connecting_resets_the_surface_request_before_download() {
        let mut app = isolated_app();
        app.map_studio.open = true;
        let [lat, lon] = HOME;
        let mut choice = Choice {
            center: Some([lon, lat]),
            detail: 2,
            surface: true,
            streets: false,
            aerial: false,
            relief: false,
            ..Choice::default()
        };
        let choose = |app: &mut CometaApp, c: &Choice| {
            run(app, "maps.choose", json!({"choice": c}));
            app.maps_page.choice.surface
        };
        assert!(!choose(&mut app, &choice));
        assert!(choose(&mut app, &choice));
        assert_eq!(
            app.maps_page
                .choice
                .parts()
                .filter(|p| app.maps_page.choice.wants(*p))
                .collect::<Vec<_>>(),
            vec![Part::Surface]
        );
        choice.cell_m = Some(500);
        assert!(!choose(&mut app, &choice));
        assert!(choose(&mut app, &choice));
        app.banner_stage = "connecting".into();
        run(&mut app, "maps.download", json!({}));
        assert!(!app.maps_page.choice.surface);
        assert!(!choose(&mut app, &choice));
        assert!(download(&mut app)["parts"]
            .as_array()
            .unwrap()
            .iter()
            .all(|p| p["part"] != "surface"));
        assert!(app.maps_page.job.is_none());
    }

    #[test]
    fn a_hidden_download_form_forgets_its_opt_in_when_leaving_the_viewer() {
        let mut app = isolated_app();
        app.map_studio.open = true;
        let [lat, lon] = HOME;
        let pending = Choice {
            center: Some([lon, lat]),
            detail: 2,
            surface: true,
            ..Choice::default()
        };
        assert!(pending.wants(Part::Surface));
        app.maps_page.choice = pending.clone();
        tick(&mut app);
        assert!(app.maps_page.choice.surface);
        app.map_studio.open = false;
        tick(&mut app);
        app.map_studio.open = true;
        tick(&mut app);
        assert!(!app.maps_page.choice.surface);
        for banner in ["connecting", "error"] {
            app.maps_page.choice = pending.clone();
            app.banner_stage = banner.into();
            tick(&mut app);
            assert!(!app.maps_page.choice.surface);
            assert_eq!(run(&mut app, "maps.flyby", json!({})), Value::Null);
        }
        app.banner_stage = "idle".into();
        app.snapshot.stage = Stage::Error;
        assert!(!can_rehearse(&app));
        app.snapshot.stage = Stage::Disconnected;
        assert!(can_rehearse(&app));
        assert_eq!(app.maps_page.choice.center, pending.center);
        assert!(app.maps_page.job.is_none());
    }

    #[test]
    fn a_queued_survey_can_be_withdrawn_without_stopping_the_photo() {
        let [lat, lon] = HOME;
        for action in ["uncheck", "move", "connect", "refresh"] {
            let mut app = isolated_app();
            app.map_studio.open = true;
            let selected = Choice {
                center: Some([lon, lat]),
                detail: 2,
                surface: true,
                ..Choice::default()
            };
            app.maps_page.choice = selected.clone();
            // Hold the first step without a real request or a clock race.
            let (hold, waiting) = std::sync::mpsc::channel::<()>();
            let monitor = Arc::<Monitor>::default();
            app.maps_page.job = Some(Job {
                monitor: monitor.clone(),
                steps: vec![(Part::Aerial, 1000), (Part::Surface, 1000)],
                handle: std::thread::spawn(move || {
                    let _ = waiting.recv();
                    Vec::new()
                }),
            });
            app.map_studio.open = false;
            tick(&mut app);
            assert!(!monitor.surface_withdrawn());
            app.map_studio.open = true;
            if matches!(action, "uncheck" | "move") {
                let mut changed = selected.clone();
                if action == "move" {
                    changed.center = Some([lon + 0.001, lat]);
                } else {
                    changed.surface = false;
                }
                run(&mut app, "maps.choose", json!({"choice": changed}));
            } else {
                app.banner_stage = "connecting".into();
                if action == "refresh" {
                    download(&mut app);
                } else {
                    tick(&mut app);
                }
                app.banner_stage = "idle".into();
            }
            assert!(monitor.surface_withdrawn(), "{action}");
            assert!(!monitor.cancelled());
            assert!(!app.maps_page.choice.surface);
            run(&mut app, "maps.choose", json!({"choice": selected}));
            assert!(!app.maps_page.choice.surface);
            assert!(monitor.surface_withdrawn());
            drop(hold);
            while !app.maps_page.job.as_ref().unwrap().handle.is_finished() {
                std::thread::yield_now();
            }
        }
    }

    #[test]
    fn a_map_camera_is_offline_only_and_never_opens_a_session() {
        let mut app = isolated_app();
        assert_eq!(run(&mut app, "maps.flyby", json!({})), Value::Null);
        app.map_studio.open = true;
        assert!(can_rehearse(&app));
        let info = run(&mut app, "maps.flyby", json!({}));
        assert!(info["aerial"].is_array() && info["buildings"].is_array());
        assert!(app.controller.session.is_none());
        assert!(app.demo.is_none());
        app.toggle_demo();
        app.map_studio.open = true;
        assert!(!can_rehearse(&app));
        assert_eq!(run(&mut app, "maps.flyby", json!({})), Value::Null);
        assert!(app.demo.is_some());
        let mut connecting = isolated_app();
        connecting.map_studio.open = true;
        connecting.banner_stage = "connecting".into();
        assert_eq!(run(&mut connecting, "maps.flyby", json!({})), Value::Null);
        assert!(connecting.controller.session.is_none());
    }

    fn put(dir: &Path, sheet: &Sheet) {
        image::RgbImage::new(sheet.width, sheet.width)
            .save_with_format(
                sheet.base(dir).with_extension("map"),
                image::ImageFormat::Png,
            )
            .unwrap();
        std::fs::write(
            sheet.base(dir).with_extension("json"),
            serde_json::to_vec(sheet).unwrap(),
        )
        .unwrap();
    }

    /// What an earlier session wrote before the link was lost.
    pub(super) fn left_behind() -> cometa_core::position::LastSeen {
        cometa_core::position::LastSeen {
            lat: 40.4168,
            lon: -3.7038,
            alt_m: 34.6,
            heading_deg: None,
            speed_ms: None,
            battery: Some(12),
            sats: 12,
            home: None,
            pilot: None,
            time: "2026-12-13T11:00:00+01:00".into(),
        }
    }

    fn sheet(east: f64) -> Sheet {
        let [x, y] = atlas::project(HOME);
        Sheet::from_center(
            Layer::Aerial,
            [x + east, y],
            1000.,
            atlas::PX,
            SheetFormat::Png,
        )
    }

    #[test]
    fn a_map_with_a_hole_opens_on_one_of_its_actual_sheets() {
        let mut ring = Vec::new();
        for x in -2..=2_i32 {
            for y in -2..=2_i32 {
                if x.abs().max(y.abs()) == 2 {
                    let mut tile = sheet(f64::from(x) * 1000.);
                    tile.center[1] += f64::from(y) * 1000.;
                    ring.push(tile);
                }
            }
        }
        let area = ring.iter().map(square).reduce(around).unwrap();
        let middle = area.center();
        let pin = photo_anchor(area, &ring);
        assert!(ring.iter().any(|tile| tile.center == pin));
        assert!(((pin[0] - middle[0]).hypot(pin[1] - middle[1]) - 2000.).abs() < 1e-6);
        assert_eq!(photo_anchor(square(&ring[0]), &ring[..1]), ring[0].center);
    }

    /// An app with two neighbouring sheets and a far one on its own disk.
    pub(super) fn stocked() -> CometaApp {
        let mut app = isolated_app();
        let dir = tempfile::tempdir().unwrap().keep();
        for east in [0., 1000., 50_000.] {
            put(&dir, &sheet(east));
        }
        app.missions.map.root = dir;
        app
    }

    pub(super) fn zone() -> Dataset {
        let mut data = Dataset::default();
        data.downloaded.push_str("2026-12-01");
        data.zones.push(enaire::Zone {
            id: "LE".into(),
            name: "CTR de prueba".into(),
            layer: enaire::Layer::Aero,
            kind: enaire::ZoneKind::Conditional,
            reason: "AIR_TRAFFIC".into(),
            lower: 0.,
            lower_ref: enaire::VerticalDatum::Agl,
            upper: None,
            upper_ref: enaire::VerticalDatum::Agl,
            message: "Coordinar".into(),
            contact: "Torre".into(),
            limited: false,
            schedule_unreadable: false,
            windows: Vec::new(),
            geometry: vec![enaire::Polygon {
                outer: vec![[-4., 40.], [-3., 40.], [-3., 41.], [-4., 41.], [-4., 40.]],
                holes: Vec::new(),
            }],
            bbox: [-4., 40., -3., 41.],
        });
        data
    }

    /// Waits for the threads of the three screens.
    pub(super) fn settle(app: &mut CometaApp) {
        let start = std::time::Instant::now();
        loop {
            library(app);
            download(app);
            here(app);
            let state = &app.maps_page;
            let spot =
                (state.spot.as_ref()).is_none_or(|s| s.looking.is_none() && s.found.is_some());
            if state.scanned.is_some() && state.scanning.is_none() && state.sizing.is_none() && spot
            {
                return;
            }
            assert!(start.elapsed().as_secs() < 20);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    #[test]
    fn neighbouring_sheets_are_one_map_that_is_deleted_whole_and_by_id_only() {
        let mut app = stocked();
        settle(&mut app);
        let saved = library(&mut app)["saved"].as_array().unwrap().clone();
        assert_eq!(saved.len(), 2);
        let pair = saved.iter().find(|s| s["sheets"] == 2).unwrap();
        assert_eq!(pair["layer"], "aerial");
        assert!(pair["bytes"].as_u64().unwrap() > 0);
        for id in ["../etc", "nothing"] {
            let args = Args::of(json!({ "id": id }));
            assert!(command(&mut app, "maps.delete", &args).is_err());
        }
        assert_eq!(atlas::list(&app.missions.map.root).len(), 3);
        run(&mut app, "maps.delete", json!({"id": pair["id"]}));
        assert_eq!(atlas::list(&app.missions.map.root).len(), 1);
        settle(&mut app);
        assert_eq!(library(&mut app)["saved"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn an_export_goes_to_the_chosen_folder_under_a_name_of_its_own() {
        let dir = tempfile::tempdir().unwrap();
        let to = tempfile::tempdir().unwrap();
        let one = sheet(0.);
        put(dir.path(), &one);
        assert_eq!(
            export(dir.path(), std::slice::from_ref(&one), to.path()),
            Ok(1)
        );
        let picture = to.path().join(format!("{}.png", one.export_stem()));
        assert!(picture.is_file() && picture.with_extension("prj").is_file());
        assert!(!picture.to_string_lossy().contains("http"));
    }

    #[test]
    fn coordinates_are_read_as_people_write_them() {
        let close = |typed: &str, lat: f64, lon: f64| {
            let got = coordinates(typed).expect(typed);
            assert!(
                (got[0] - lat).abs() < 1e-4 && (got[1] - lon).abs() < 1e-4,
                "{typed} {got:?}"
            );
        };
        close("40.4, -3.7", 40.4, -3.7);
        close("40.4 -3.7", 40.4, -3.7);
        close("40.4,-3.7", 40.4, -3.7);
        close("40,4; -3,7", 40.4, -3.7);
        close("40,4 -3,7", 40.4, -3.7);
        close("40, -3", 40., -3.);
        close("40° 25′ 20″ N, 3° W", 40.422222, -3.);
        close("3° W 40° 25′ 20″ N", 40.422222, -3.);
        close("N 40° 25′ 20″ W 3°", 40.422222, -3.);
        close("40° 25′ 20″; -3°", 40.422222, -3.);
        close("40° 25.5' N, 3° 42' W", 40.425, -3.7);
        close("40°25'30\"N 3°42'0\"O", 40.425, -3.7);
        close("3° 42' W, 40° 25' N", 40.41667, -3.7);
        close("-0° 30', 10° 0'", -0.5, 10.);
        for wrong in [
            "",
            "Madrid",
            "40.4",
            "91, 0",
            "40, 200",
            "1, 2, 3",
            "40° 75' N, 3° W",
            "40 N, 3 N",
            "-40° N, 3° W",
            "40 N, +3 W",
            "40.5° 30′ N, 3° W",
            "40 25 20 3",
            "40 N, 3 62 W",
        ] {
            assert_eq!(coordinates(wrong), None, "{wrong}");
        }
        let found = find("40.4, -3.7");
        assert_eq!(found[0]["at"], json!([-3.7, 40.4]));
        assert!(!find("Madrid")[0]["bounds"].is_null());
    }

    // M21: «go to the drone» with no position used to take the pilot elsewhere.
    #[test]
    fn a_place_that_does_not_exist_says_why_instead_of_taking_you_elsewhere() {
        let mut app = isolated_app();
        let shown = places(&app);
        for place in &shown[..3] {
            assert!(place["at"].is_null(), "{place}");
            assert!(!place["detail"].as_str().unwrap().is_empty());
        }
        assert_eq!(shown[3]["at"], json!(turned(HOME)));
        app.toggle_demo();
        app.snapshot.home = None;
        assert!(places(&app)[2]["at"].is_null());
    }

    #[test]
    fn a_lost_drone_leaves_where_when_and_how_high_it_was_seen() {
        let mut app = isolated_app();
        app.tracker.previous = Some(left_behind());
        let drone = &places(&app)[0];
        assert_eq!(drone["name"], text("Última posición del dron"));
        assert_eq!(drone["at"], json!([-3.7038, 40.4168]));
        assert_eq!(drone["when"], 1_797_156_000);
        assert_eq!(drone["height"], 35.);
        // A place that is there now has no past.
        assert_eq!(places(&app)[3].get("when"), None);
    }

    #[test]
    fn a_mark_tells_what_covers_it_and_never_says_it_is_free() {
        let mut app = isolated_app();
        app.missions.map.root = tempfile::tempdir().unwrap().keep();
        app.missions.map.enaire.data = None;
        run(&mut app, "maps.here", json!({"at": [-3.64, 40.62]}));
        settle(&mut app);
        let shown = here(&mut app);
        assert_eq!(shown["coords"], "40.62000, -3.64000");
        assert_eq!(shown["zones"]["data"], false);
        // No relief on disk: no height, not a made up one.
        assert!(shown["height"].is_null());

        app.missions.map.enaire.data = Some(Arc::new(zone()));
        settle(&mut app);
        let zones = here(&mut app)["zones"].clone();
        assert_eq!(zones["hits"][0]["title"], "CTR de prueba");

        run(&mut app, "maps.here", json!({"at": [2., 48.]}));
        settle(&mut app);
        let zones = here(&mut app)["zones"].clone();
        assert_eq!(zones["title"], "Sin zonas en estos datos");
        assert_eq!(zones["tone"], "idle");
        assert_eq!(zones["date"], "2026-12-01");
        run(&mut app, "maps.here", json!({"at": null}));
        assert_eq!(here(&mut app), Value::Null);
        let outside = Args::of(json!({"at": [0, 89]}));
        assert!(command(&mut app, "maps.here", &outside).is_err());
    }

    #[test]
    fn the_button_takes_what_is_ticked_and_missing_and_cancel_stops_it() {
        let mut app = stocked();
        let [x, y] = atlas::project(HOME);
        let frame = corners(Area::from_view([x, y], 2_000., 2_000.));
        run(&mut app, "maps.frame", json!({ "bounds": frame }));
        // Nothing to press before the sizes are in.
        run(&mut app, "maps.download", json!({}));
        assert!(app.maps_page.job.is_none());
        settle(&mut app);
        let shown = download(&mut app);
        assert_eq!(shown["ready"], true);
        let part = |i: usize| shown["parts"][i]["bytes"].as_u64().unwrap();
        // Streets, photo and relief are ticked; topographic is not.
        assert_eq!(
            shown["total"].as_u64().unwrap(),
            part(0) + part(1) + part(3)
        );
        let mut none = app.maps_page.choice.clone();
        (none.streets, none.aerial, none.relief) = (false, false, false);
        run(&mut app, "maps.choose", json!({ "choice": none }));
        settle(&mut app);
        assert_eq!(download(&mut app)["total"], 0);
        run(&mut app, "maps.download", json!({}));
        assert!(app.maps_page.job.is_none());

        // A job that is cancelled reports each part and leaves the disk alone.
        let monitor = Arc::<Monitor>::default();
        monitor.cancel();
        let (choice, target, dir) = (
            Choice::default(),
            target(&app),
            app.missions.map.root.clone(),
        );
        let watch = monitor.clone();
        app.maps_page.job = Some(Job {
            monitor,
            steps: vec![(Part::Streets, 1)],
            handle: std::thread::spawn(move || {
                offline::run(&[Part::Streets], &choice, &target, &dir, &watch)
            }),
        });
        let id = library(&mut app)["saved"][0]["id"].clone();
        run(&mut app, "maps.delete", json!({ "id": id }));
        assert_eq!(
            atlas::list(&app.missions.map.root).len(),
            3,
            "not while downloading"
        );
        while !app.maps_page.job.as_ref().unwrap().handle.is_finished() {
            std::thread::yield_now();
        }
        tick(&mut app);
        assert!(app.maps_page.job.is_none());
        let done = download(&mut app)["done"].clone();
        assert_eq!(done[0]["why"], "Descarga cancelada");
    }
}
