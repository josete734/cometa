//! Minimap for the immersive HUD and the drone's last known position.
//! Drone, pilot and take-off point over the offline map, north up. It only
//! paints: every touch still reaches the flight controls underneath.
use crate::{
    app::CometaApp,
    bridge::{Host, Loan},
    i18n::{fill, t},
    theme::Tone,
};
use cometa_core::{
    atlas::{self, cartography, Point},
    cred,
    position::{self, Beacon, Fix, LastSeen, Pilot},
    session::Stage,
    Settings, Snapshot,
};
use serde_json::{json, Value};
use std::{
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc,
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};
/// Goes up when a map is saved, imported or deleted: whoever draws from the folder
/// compares it with the one it read.
static MAPS: AtomicU64 = AtomicU64::new(0);

pub(crate) fn maps_revision() -> u64 {
    MAPS.load(Ordering::Acquire)
}

pub(crate) fn maps_changed() {
    MAPS.fetch_add(1, Ordering::Release);
}

type Drawing = JoinHandle<(cartography::View, Option<Vec<u8>>)>;

pub struct Tracker {
    pub pilot: Arc<Pilot>,
    beacon: Beacon,
    /// The pilot already knows the last position is not being saved.
    warned: bool,
    /// Where the drone was when its position began to arrive.
    first: Option<Point>,
    /// This session: last good drone fix and when it arrived.
    pub seen: Option<(LastSeen, Instant)>,
    /// Left on disk by an earlier session.
    pub previous: Option<LastSeen>,
    /// A view the renderer rejected: asked once, not every frame.
    failed: Option<cartography::View>,
    /// The chart under the aircraft, as the page asks for it.
    sheet: Option<(cartography::View, String)>,
    drawing: Option<Drawing>,
    drawn: u32,
    searching: Option<JoinHandle<Option<String>>>,
    /// Revision of the map packs on disk; `packs::list` re-runs only when the
    /// bus moves. Scanning on every redraw made the HUD stutter.
    maps_gen: Option<u64>,
    packs_cache: Vec<cometa_core::atlas::packs::Pack>,
}

/// Packs snapshot shared by render jobs: re-scanned only when a download or a
/// delete calls `maps_changed`.
fn refresh_packs(tracker: &mut Tracker) {
    let revision = maps_revision();
    if tracker.maps_gen != Some(revision) {
        tracker.maps_gen = Some(revision);
        let dir = cometa_core::cred::config_dir().join("maps");
        tracker.packs_cache = cometa_core::atlas::packs::list(&dir);
        // The empty list is also a valid snapshot. Never paint a deleted
        // map, or re-use its in-flight texture, after the revision changes.
        tracker.failed = None;
        tracker.sheet = None;
        tracker.drawing = None;
    }
}

impl Tracker {
    pub fn new(s: &Settings) -> Self {
        let dir = cred::flights_dir();
        Self {
            pilot: Pilot::start(
                s.pilot_gnss_port.clone(),
                s.pilot_windows_location,
                s.pilot_ip_location,
            ),
            beacon: Beacon::new(dir.clone()),
            warned: false,
            first: None,
            seen: None,
            previous: position::last_seen(&dir),
            failed: None,
            sheet: None,
            drawing: None,
            drawn: 0,
            searching: None,
            maps_gen: None,
            packs_cache: Vec::new(),
        }
    }
    pub(crate) fn searching(&self) -> bool {
        self.searching.is_some()
    }
    /// Listens to the serial ports for a receiver; `track` takes the answer.
    pub(crate) fn find_receiver(&mut self, skip: Vec<String>) {
        if self.searching.is_none() {
            self.pilot.stop();
            self.searching = Some(std::thread::spawn(move || position::probe(&skip)));
        }
    }
    pub(crate) fn restart(&mut self, s: &Settings) {
        self.pilot.stop();
        self.pilot = Pilot::start(
            s.pilot_gnss_port.clone(),
            s.pilot_windows_location,
            s.pilot_ip_location,
        );
    }
    pub fn pilot_fix(&self) -> Option<Fix> {
        self.pilot.latest().filter(Fix::is_fresh)
    }
}

/// The minimap of the page is 4:3 and its height is the scale of the map.
const ASPECT: f64 = 4. / 3.;
/// Pixels of a chart, which covers twice the width and the height of the box.
/// Enough for its 176×132 points on a screen with twice the density.
const SHEET: (u32, u32) = (704, 528);

impl Tracker {
    /// The chart around `center` for a box `span` wide, both in projected
    /// metres. It keeps the previous one until the next is ready: the page
    /// slides the picture under the aircraft.
    fn chart(
        &mut self,
        host: &Host,
        center: Point,
        span: f64,
    ) -> Option<(String, Point, f64, f64)> {
        if self.drawing.as_ref().is_some_and(JoinHandle::is_finished) {
            match self.drawing.take().map(JoinHandle::join) {
                Some(Ok((view, Some(png)))) => {
                    self.drawn += 1;
                    let name = format!("{}.png", self.drawn);
                    let png = Arc::<[u8]>::from(png);
                    self.sheet = Some((view, format!("mini/{name}")));
                    self.failed = None;
                    host.lend("mini", move |asked, _| {
                        (asked == name).then(|| Loan::Bytes("image/png", png.to_vec().into()))
                    });
                }
                Some(Ok((view, None))) => self.failed = Some(view),
                _ => {}
            }
        }
        let fits = self.sheet.as_ref().is_some_and(|(v, _)| {
            (v.span - 2. * span).abs() < 1.
                && (v.center[0] - center[0]).abs() < span * 0.3
                && (v.center[1] - center[1]).abs() < span / ASPECT * 0.3
        });
        let view = cartography::View {
            center,
            span: 2. * span,
            width: SHEET.0,
            height: SHEET.1,
        };
        if !fits && self.drawing.is_none() && self.failed != Some(view) {
            let packs = self.packs_cache.clone();
            self.drawing = Some(std::thread::spawn(move || {
                let png = cartography::render_scaled(view, &packs, 2.).and_then(|chart| {
                    let mut png = Vec::new();
                    image::write_buffer_with_format(
                        &mut std::io::Cursor::new(&mut png),
                        &chart.rgba,
                        chart.width,
                        chart.height,
                        image::ExtendedColorType::Rgba8,
                        image::ImageFormat::Png,
                    )
                    .ok()?;
                    Some(png)
                });
                (view, png)
            }));
        }
        let (v, src) = self.sheet.as_ref()?;
        let high = v.span / ASPECT;
        let corner = [v.center[0] - v.span / 2., v.center[1] + high / 2.];
        Some((src.clone(), corner, v.span, high))
    }
}

/// Where everyone is. Without signal, the aircraft is where it was last seen.
struct Whereabouts {
    drone: Option<Point>,
    turn: Option<f64>,
    lost: Option<Instant>,
    pilot: Option<Point>,
    home: Option<Point>,
}

/// Something a map of the page draws.
struct Mark {
    kind: &'static str,
    at: Point,
    turn: Option<f64>,
    label: String,
    stale: bool,
}

impl Mark {
    fn json(&self) -> Value {
        json!({
            "kind": self.kind,
            "turn": self.turn.map(f64::round),
            "label": self.label,
            "stale": self.stale,
        })
    }
}

impl Whereabouts {
    fn now(app: &CometaApp) -> Self {
        let live = crate::record::fix(&app.snapshot);
        let seen = app.tracker.seen.as_ref();
        let lost = seen.filter(|_| live.is_none() && app.demo.is_none());
        Self {
            drone: live.or(lost.map(|(seen, _)| [seen.lat, seen.lon])),
            turn: lost.map_or(app.snapshot.heading_deg, |(seen, _)| seen.heading_deg),
            lost: lost.map(|(_, at)| *at),
            pilot: pilot_point(app),
            home: home(&app.snapshot).or(lost.and_then(|(seen, _)| seen.home)),
        }
    }

    /// In drawing order: the aircraft goes over everything else.
    fn marks(&self, app: &CometaApp) -> Vec<Mark> {
        let mut marks = Vec::new();
        let mut add = |kind, at, turn, label, stale| {
            marks.push(Mark {
                kind,
                at,
                turn,
                label,
                stale,
            });
        };
        if crate::traffic::overlay_visible(&app.traffic.snapshot) {
            for contact in crate::traffic::ranked(&app.traffic.snapshot.contacts) {
                let old = contact.age != cometa_core::traffic::FixAge::Fresh;
                let at = [contact.lat, contact.lon];
                let label = crate::traffic::label(contact);
                add("traffic", at, contact.track_deg, label, old);
            }
        }
        if let Some(home) = self.home {
            add("home", home, None, String::new(), false);
        }
        if let Some(at) = self.pilot {
            let label = self.drone.map_or_else(String::new, |drone| {
                let way = crate::i18n::compass(position::bearing(at, drone));
                format!("{} {way}", distance(atlas::distance(at, drone)))
            });
            add("pilot", at, None, label, false);
        }
        if let Some(at) = self.drone {
            let lost = self.lost.is_some();
            let kind = if lost { "last" } else { "drone" };
            add(kind, at, self.turn, String::new(), lost);
        }
        marks
    }

    fn silence(&self) -> String {
        self.lost.map_or_else(String::new, |at| {
            fill("Sin enlace, hace ~ s", &[&at.elapsed().as_secs()])
        })
    }
}

/// Where the aircraft is, or where it was when the signal went.
pub(crate) fn aircraft(app: &CometaApp) -> Option<Point> {
    Whereabouts::now(app).drone
}

/// The moment it was seen, for the page to write as the pilot does.
pub(crate) fn when(seen: &LastSeen) -> Option<i64> {
    let when = chrono::DateTime::parse_from_rfc3339(&seen.time).ok()?;
    Some(when.timestamp())
}

/// The large maps of the page: everyone in degrees, longitude first.
pub(crate) fn spots(app: &mut CometaApp) -> Value {
    let app = &*app;
    // A recorded clip is another flight.
    if app.clip_hides_instruments() {
        return json!({"marks": [], "trail": []});
    }
    let who = Whereabouts::now(app);
    let turned = |[lat, lon]: Point| [lon, lat].map(|n| (n * 1e7).round() / 1e7);
    let mut marks = who.marks(app);
    if let Some(mark) = marks.last_mut().filter(|mark| mark.kind == "last") {
        mark.label = who.silence();
    }
    let on_map = |mark: &Mark| {
        let mut out = mark.json();
        out["at"] = json!(turned(mark.at));
        out
    };
    let mut marks: Vec<_> = marks.iter().map(on_map).collect();
    // Where an earlier flight ended, while nothing newer is known.
    let earlier = app.tracker.previous.as_ref();
    if let Some(seen) = earlier.filter(|_| who.drone.is_none() && app.demo.is_none()) {
        let mut last = on_map(&Mark {
            kind: "last",
            at: [seen.lat, seen.lon],
            turn: seen.heading_deg,
            label: String::new(),
            stale: true,
        });
        last["when"] = json!(when(seen));
        marks.push(last);
    }
    json!({
        "marks": marks,
        "trail": app.trail().into_iter().map(turned).collect::<Vec<_>>(),
    })
}

/// A horizontal slice through the guards and a vertical slice below/above
/// them. The worktop disappears from the first when flying under it, but
/// remains in the second so the pilot can see how far they can climb.
fn workshop(sim: &cometa_core::demo_sim::Sim) -> Value {
    use std::fmt::Write;
    let p = sim.pose();
    let radius = sim.hull_radius();
    let (mut solid, mut outline) = (String::new(), String::new());
    let mut blocked = Vec::new();
    let cm = |m: f64| (m * 100.).round() as i32;
    for &[west, south, bottom, east, north, top, _] in sim.interior().boxes() {
        // Floor and ceiling are the limits of the altitude tape.
        if top <= 0. || bottom >= 4. {
            continue;
        }
        let dx = p.e - p.e.clamp(west, east);
        let dy = p.n - p.n.clamp(south, north);
        if dx * dx + dy * dy <= radius * radius {
            blocked.push([cm(bottom), cm(top)]);
        }
        let path = if p.up + radius >= bottom && p.up - radius <= top {
            &mut solid
        } else if bottom < 2.7 && (east - west) * (north - south) >= 0.25 {
            &mut outline
        } else {
            continue;
        };
        // Two paths, not a component (or a DOM node) per piece of furniture.
        let _ = write!(
            path,
            "M{} {}H{}V{}H{}Z",
            cm(west),
            -cm(north),
            cm(east),
            -cm(south),
            cm(west)
        );
    }
    blocked.sort_unstable();
    blocked.dedup_by(|b, a| {
        if a[1] < b[0] {
            return false;
        }
        a[1] = a[1].max(b[1]);
        true
    });
    json!({
        "ground": null, "scale": "", "note": "", "lost": "", "trail": [], "route": [], "marks": [],
        "workshop": {
            "interior": sim.interior().id(),
            "x": cm(p.e), "y": -cm(p.n), "yaw": p.yaw.round(), "height": cm(p.up),
            "solid": solid, "outline": outline, "blocked": blocked,
        }
    })
}

/// The minimap for the page: a picture larger than the box and the marks over
/// it, everything in 0…1 of the box with north up.
pub(crate) fn sketch(app: &mut CometaApp) -> Value {
    if app.clip_hides_instruments() || !app.settings.hud {
        return Value::Null;
    }
    if let Some(d) = app.demo.as_ref().filter(|d| d.sim.workshop()) {
        return workshop(&d.sim);
    }
    let who = Whereabouts::now(app);
    let Whereabouts { pilot, home, .. } = who;
    let demo = app.demo.is_some();
    let Some(focus) = who.drone.or(pilot) else {
        // Without an aircraft there is nothing to miss.
        return if app.snapshot.osd.is_some() {
            json!({"ground": null, "scale": "", "note": t("Sin GPS"), "lost": "",
                "trail": [], "route": [], "marks": []})
        } else {
            Value::Null
        };
    };
    let far = [pilot, home]
        .into_iter()
        .flatten()
        .map(|q| atlas::distance(focus, q))
        .fold(0., f64::max);
    // Following the walker, frame the two of them: in 200 m their 8 m apart
    // would be a few pixels.
    let near = app
        .demo
        .as_ref()
        .is_some_and(|d| d.virtual_pilot().is_some())
        && pilot.is_some_and(|q| atlas::distance(focus, q) <= 16.);
    // Under a third of the way to the edge: past it are the lines on the zone
    // and the wind.
    let ground = if near || (demo && far <= 16.) {
        50.
    } else if demo && far <= 32. {
        100.
    } else {
        scale(far * 3.2)
    };
    // Web Mercator stretches by 1/cos(latitude).
    let high = ground / focus[0].to_radians().cos().max(0.05);
    let wide = high * ASPECT;
    let c = atlas::project(focus);
    let round = |n: f64| (n * 1e4).round() / 1e4;
    let place = |[x, y]: Point| {
        [
            round(0.5 + (x - c[0]) / wide),
            round(0.5 + (c[1] - y) / high),
        ]
    };
    let on_box = |q: Point| place(atlas::project(q));

    let local = app
        .demo
        .as_ref()
        .map(|d| d.sim.world().landscape())
        .filter(|&s| s != cometa_core::demo_world::Landscape::Encinar);
    let photo = (demo && local.is_none())
        .then(|| crate::map_studio::bundled::photo(c, wide, high))
        .flatten();
    let sheet = if let Some(site) = local {
        let origin = cometa_core::demo::HOME;
        let [x, y] = atlas::project(origin);
        let half = 384. / origin[0].to_radians().cos();
        Some((
            format!("scene/{}/{}/map.jpg", env!("CARGO_PKG_VERSION"), site.id()),
            [x - half, y + half],
            2. * half,
            2. * half,
        ))
    } else {
        match photo {
            Some((name, corner, side)) => Some((format!("world/{name}"), corner, side, side)),
            None => {
                refresh_packs(&mut app.tracker);
                let host = app.host.clone();
                app.tracker.chart(&host, c, wide)
            }
        }
    };
    let sheet = sheet.map(|(src, corner, w, h)| {
        let [x, y] = place(corner);
        json!({"src": src, "x": x, "y": y, "w": round(w / wide), "h": round(h / high)})
    });

    let marks = who.marks(app).into_iter().filter_map(|mark| {
        let [x, y] = on_box(mark.at);
        let inside = (0.0..=1.0).contains(&x) && (0.0..=1.0).contains(&y);
        (inside || mark.kind != "traffic").then(|| {
            let mut out = mark.json();
            out["x"] = json!(x);
            out["y"] = json!(y);
            out
        })
    });
    let marks: Vec<_> = marks.collect();
    let route = &app.map_studio.active_plan.waypoints;
    let route: Vec<_> = route.iter().map(|w| on_box([w.lat, w.lon])).collect();
    json!({
        "ground": sheet,
        "scale": distance(ground / 4.),
        "note": "",
        "lost": who.silence(),
        "trail": app.trail().into_iter().map(on_box).collect::<Vec<_>>(),
        "route": if route.len() > 1 { route } else { Vec::new() },
        "marks": marks,
    })
}

impl Drop for Tracker {
    fn drop(&mut self) {
        self.pilot.stop();
    }
}

pub(crate) fn home(s: &Snapshot) -> Option<[f64; 2]> {
    s.home
        .filter(|h| {
            h.homepoint_set
                && h.lat.abs() <= 90.
                && h.lon.abs() <= 180.
                && (h.lat != 0. || h.lon != 0.)
        })
        .map(|h| [h.lat, h.lon])
}

/// The pilot on the map. In the demo they stand a few metres from its take-off
/// point, not at their real position, which may be kilometres away.
pub(crate) fn pilot_point(app: &CometaApp) -> Option<Point> {
    if let Some(d) = &app.demo {
        if d.reference_lost() {
            return None;
        }
        if let Some(point) = d.virtual_pilot() {
            return Some(point);
        }
        return home(&app.snapshot).map(|[lat, lon]| [lat - 4e-5, lon - 4e-5]);
    }
    app.tracker.pilot.precise().map(|f| f.point())
}

/// Where the app is, for what depends on the place: the weather, the zones, the traffic
/// to ask for.
#[derive(Clone, Debug, PartialEq)]
pub struct AppLocation {
    pub lat: f64,
    pub lon: f64,
    pub label: String,
}

pub fn app_location(app: &CometaApp) -> Option<AppLocation> {
    located(app, app.tracker.pilot_fix())
}

/// The spot of the takeoff goes first, or where the drone was first seen when it does not say
/// it: nothing is asked for again along the flight. An internet position, good to kilometres,
/// goes after any of this session.
fn located(app: &CometaApp, pilot: Option<Fix>) -> Option<AppLocation> {
    let at = |[lat, lon]: Point, label: String| AppLocation { lat, lon, label };
    let last = |s: &LastSeen| at([s.lat, s.lon], "Última posición del dron".into());
    let demo = app.demo.as_ref();
    // Never center the simulator on the real pilot.
    let pilot = pilot.filter(|_| demo.is_none());
    let precise = pilot.filter(Fix::is_precise);
    let rough = pilot.filter(|f| !f.is_precise());
    demo.and_then(|d| d.virtual_pilot())
        .map(|p| at(p, "Piloto virtual".into()))
        .or_else(|| precise.map(|f| at(f.point(), f.label())))
        .or_else(|| home(&app.snapshot).map(|p| at(p, "Despegue".into())))
        .or_else(|| app.tracker.first.map(|p| at(p, "Dron".into())))
        .or_else(|| app.tracker.seen.as_ref().map(|(s, _)| last(s)))
        .or_else(|| rough.map(|f| at(f.point(), f.label())))
        .or_else(|| app.tracker.previous.as_ref().map(last))
}

/// Where the drone is, or what is nearest to it: good enough to measure from.
pub fn here(app: &CometaApp) -> Option<Point> {
    crate::record::fix(&app.snapshot)
        .or_else(|| home(&app.snapshot))
        .or_else(|| pilot_point(app))
        .or_else(|| app.tracker.seen.as_ref().map(|(s, _)| [s.lat, s.lon]))
}

pub fn distance(m: f64) -> String {
    if m < 1000. {
        format!("{m:.0} m")
    } else {
        crate::format::quantity(Some(m / 1000.), 1, "km")
    }
}

/// Every frame: remembers the drone's last good fix and logs it once per second.
pub fn track(app: &mut CometaApp) {
    if let Some(job) = app.tracker.searching.take_if(|j| j.is_finished()) {
        match job.join().ok().flatten() {
            Some(port) => {
                app.toast(fill("Receptor GNSS encontrado en ~", &[&port]), Tone::Info);
                app.edit_settings(|s| s.pilot_gnss_port = port);
                app.tracker.restart(&app.settings);
            }
            None => {
                app.toast("No se ha encontrado un receptor GNSS", Tone::Warn);
                // The search stopped the previous source: bring it back.
                app.tracker.restart(&app.settings);
            }
        }
    }
    if app.demo.is_some() {
        return;
    }
    let s = &app.snapshot;
    let fix = crate::record::fix(s);
    // It outlives a gap in the data, not the session.
    let over = matches!(s.stage, Stage::Idle | Stage::Disconnected | Stage::Error);
    app.tracker.first = app.tracker.first.or(fix).filter(|_| !over);
    let Some([lat, lon]) = fix else {
        return;
    };
    let o = s.osd.as_ref();
    // The fix stays valid up to 4 s without data: date it by its data, not by now.
    // CRSF attitude, battery and link statistics can keep arriving after GPS stops.
    let osd_age = if s.method == "crsf" {
        s.gps_age_s
    } else {
        s.osd_age_s
    };
    let age = [s.link_age_s, osd_age]
        .into_iter()
        .flatten()
        .fold(0., f64::max);
    let age = Duration::from_secs_f64(age.clamp(0., 60.));
    let seen = LastSeen {
        lat,
        lon,
        alt_m: o.map_or(0., |o| o.height_m),
        heading_deg: s.heading_deg,
        speed_ms: s.speed_ms,
        battery: s.battery_percent(),
        sats: o.map_or(0, |o| o.sats),
        home: home(s),
        pilot: app.tracker.pilot.precise().map(|f| f.point()),
        time: position::stamp(age),
    };
    app.tracker.beacon.offer(&seen);
    let failed = app.tracker.beacon.failed.load(Ordering::Relaxed);
    if failed && !std::mem::replace(&mut app.tracker.warned, true) {
        app.toast(
            "No se guarda la última posición del dron · Revisa si queda espacio en el disco",
            Tone::Warn,
        );
    }
    let at = Instant::now().checked_sub(age).unwrap_or_else(Instant::now);
    app.tracker.seen = Some((seen, at));
}

/// Second line of the lost-link warning: where to look for the drone.
pub fn lost_line(app: &CometaApp) -> Option<String> {
    let (s, at) = app.tracker.seen.as_ref()?;
    let drone = [s.lat, s.lon];
    let mut parts = vec![format!("Última posición hace {} s", at.elapsed().as_secs())];
    let from = |q: [f64; 2]| {
        let (d, b) = (atlas::distance(q, drone), position::bearing(q, drone));
        format!("{} {}", distance(d), crate::i18n::compass(b))
    };
    if let Some(q) = app.tracker.pilot.precise() {
        parts.push(format!("{} de ti", from(q.point())));
    } else if let Some(h) = s.home {
        parts.push(format!("{} del despegue", from(h)));
    }
    parts.push(format!("{:.5}, {:.5}", s.lat, s.lon));
    Some(parts.join(" · "))
}

/// Smallest of these widths (metres on the ground) that holds everything.
fn scale(ground: f64) -> f64 {
    [
        200., 300., 500., 800., 1200., 2000., 3000., 5000., 8000., 12000.,
    ]
    .into_iter()
    .find(|s| *s >= ground)
    .unwrap_or(12000.)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tracker() -> Tracker {
        // A temp dir so the test beacon never touches the real config.
        let dir = std::env::temp_dir().join(format!("cometa-minimap-{}", std::process::id()));
        Tracker {
            pilot: Pilot::start(String::new(), false, false),
            beacon: Beacon::new(dir),
            warned: false,
            first: None,
            seen: None,
            previous: None,
            failed: None,
            sheet: None,
            drawing: None,
            drawn: 0,
            searching: None,
            maps_gen: None,
            packs_cache: Vec::new(),
        }
    }

    #[test]
    fn the_page_gets_a_new_chart_only_when_the_aircraft_leaves_the_old_one() {
        let mut tracker = tracker();
        let host = Host::idle();
        let mut chart = |center: Point, span: f64| {
            let found = tracker.chart(&host, center, span);
            if let Some(job) = &tracker.drawing {
                while !job.is_finished() {
                    std::thread::sleep(Duration::from_millis(5));
                }
            }
            found.map(|(src, ..)| src)
        };
        assert_eq!(chart([0., 0.], 1000.), None);
        assert_eq!(chart([0., 0.], 1000.).as_deref(), Some("mini/1.png"));
        assert_eq!(chart([200., 0.], 1000.).as_deref(), Some("mini/1.png"));
        // The old one stays on screen while the next is drawn.
        assert_eq!(chart([400., 0.], 1000.).as_deref(), Some("mini/1.png"));
        assert_eq!(chart([400., 0.], 1000.).as_deref(), Some("mini/2.png"));
    }

    /// Good to kilometres, it used to be where the distance to an aircraft was measured from.
    #[test]
    fn a_position_from_the_internet_is_a_last_resort_and_measures_nothing() {
        use cometa_core::position::Source;
        let mut app = crate::app::interaction::isolated_app();
        let place = |app: &CometaApp, source, accuracy_m| {
            let pilot = Fix {
                lat: 41.,
                lon: 2.,
                alt_m: None,
                accuracy_m,
                reported: false,
                quality: 1,
                sats: None,
                source,
                at: Instant::now(),
            };
            located(app, Some(pilot)).unwrap().label
        };
        assert_eq!(located(&app, None), None);
        let town = place(&app, Source::Internet, 5_000.);
        assert!(town.starts_with("Ubicación por internet"), "{town}");
        assert_eq!(here(&app), None);

        app.snapshot = cometa_core::demo::demo_snapshot();
        assert_eq!(place(&app, Source::Internet, 5_000.), "Despegue");
        assert!(place(&app, Source::Receiver, 2.).starts_with("Receptor GNSS"));
        assert_eq!(here(&app), crate::record::fix(&app.snapshot));
        app.snapshot.home = None;
        track(&mut app);
        assert_eq!(place(&app, Source::Internet, 5_000.), "Dron");
        // It moves off, and the weather and the traffic are not asked for again.
        let start = app_location(&app);
        app.snapshot.osd.as_mut().unwrap().lat += 0.05;
        track(&mut app);
        assert_eq!(app_location(&app), start);
        assert_eq!(here(&app), crate::record::fix(&app.snapshot));
        for (stage, stays) in [(Stage::Connecting, true), (Stage::Disconnected, false)] {
            app.snapshot.stage = stage;
            track(&mut app);
            assert_eq!(app_location(&app) == start, stays, "{stage:?}");
        }
    }

    /// The lines on the zone and the wind take the edges of the box.
    #[test]
    fn everyone_is_framed_clear_of_the_edges() {
        let mut app = crate::app::interaction::isolated_app();
        app.snapshot = cometa_core::demo::demo_snapshot();
        let from = app.snapshot.home.as_ref().unwrap();
        let (lat, lon) = (from.lat, from.lon);
        for metres in [30., 62., 156., 375., 1_000., 3_700.] {
            let osd = app.snapshot.osd.as_mut().unwrap();
            (osd.lat, osd.lon) = (lat + metres / 111_320., lon);
            let map = sketch(&mut app);
            let mut marks = map["marks"].as_array().unwrap().iter();
            let home = marks.find(|mark| mark["kind"] == "home").unwrap();
            let off = home["y"].as_f64().unwrap() - 0.5;
            assert!((0.04..0.33).contains(&off), "{metres} m: {off}");
        }
    }

    #[test]
    fn a_position_that_cannot_be_saved_is_said_once() {
        let mut app = crate::app::interaction::isolated_app();
        // A file where the folder should be: nothing can be written there.
        let file = tempfile::NamedTempFile::new().unwrap();
        app.tracker.beacon = Beacon::new(file.path().join("flights"));
        app.snapshot = cometa_core::demo::demo_snapshot();
        track(&mut app);
        assert!(app.tracker.seen.is_some());
        while !app.tracker.beacon.failed.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(2));
        }
        track(&mut app);
        track(&mut app);
        let said = |t: &&crate::app::Toast| t.text.starts_with("No se guarda la última posición");
        assert_eq!(app.toasts.iter().filter(said).count(), 1);
    }
}
