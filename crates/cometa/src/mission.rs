//! Local mission journal. Flight and media writes never wait on the UI.
use crate::{app::CometaApp, record};
use chrono::{DateTime, Local, NaiveDateTime};
use cometa_core::{
    atlas::{self, Point},
    cred,
    file_set::{self, Group},
    session::{Shared, Stage},
    sightings::{clean_pos, Sighting},
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::{
    path::{Path, PathBuf},
    sync::{mpsc, Arc, Weak},
    thread,
    time::Instant,
};

use cometa_core::replay;
mod clips;
mod source;
use source::SourceFile;
#[cfg(test)]
mod playback_tests;
pub(crate) use clips::{clock_sum, Track};
use clips::{Clip, Recording};
pub use cometa_core::replay::ReplaySample as Sample;

const FIRST_DATE_S: f64 = 946_684_800.;

#[derive(Clone)]
pub struct Photo {
    pub path: PathBuf,
    pub gps: Option<Point>,
    pub model: String,
    pub confidence: Option<f64>,
    pub time: f64,
}
#[derive(Default, Clone, Serialize, Deserialize)]
pub struct Mission {
    pub id: String,
    pub source: String,
    pub samples: Vec<Sample>,
    #[serde(skip)]
    pub photos: Vec<Photo>,
    #[serde(skip)]
    pub videos: Vec<Clip>,
    /// A playable recording can precede the journal's first 1 Hz sample.
    /// Recompute this clock from the available media on every attachment.
    #[serde(skip)]
    pub(crate) playback_origin: Option<f64>,
    #[serde(skip)]
    pub standalone: Option<Recording>,
    #[serde(skip)]
    pub csv_path: Option<PathBuf>,
    #[serde(skip)]
    pub(crate) telemetry_file: Option<SourceFile>,
    #[serde(skip)]
    pub skipped: usize,
    /// What the list of flights draws of it, worked out off the app's thread.
    #[serde(skip)]
    pub(crate) card: Option<Arc<crate::missions_ui::Card>>,
}

fn pos(a: Option<f64>, b: Option<f64>) -> Option<Point> {
    let (a, b) = clean_pos(a.zip(b));
    Some([a?, b?])
}
fn local_time(s: &str, fmt: &str) -> Option<f64> {
    Some(
        NaiveDateTime::parse_from_str(s, fmt)
            .ok()?
            .and_local_timezone(Local)
            .earliest()?
            .timestamp_millis() as f64
            / 1000.,
    )
}
pub fn display(time: f64) -> String {
    if time < FIRST_DATE_S {
        return cometa_core::telemetry::fmt_clock(Some(time));
    }
    DateTime::from_timestamp_millis((time * 1000.) as i64)
        .map(|d| {
            d.with_timezone(&Local)
                .format("%d.%m.%Y  %H:%M:%S")
                .to_string()
        })
        .unwrap_or_default()
}
/// Round once so a timestamp such as 1.001 cannot be shown as 1.000, and a
/// carried fraction updates the seconds, minutes and hours together.
pub(crate) fn dt_text_ms(seconds: f64) -> String {
    if !seconds.is_finite() || seconds < 0. {
        return "—".into();
    }
    let ms = (seconds * 1000.).round() as u64;
    let clock = cometa_core::telemetry::fmt_clock(Some((ms / 1000) as f64));
    format!("{clock}.{:03}", ms % 1000)
}

/// Compact labels for history, chart ticks and map pins.
pub fn dt_text(seconds: f64) -> String {
    let mut text = dt_text_ms(seconds);
    if text.contains('.') {
        text.truncate(text.trim_end_matches('0').trim_end_matches('.').len());
    }
    text
}

impl Mission {
    pub fn title(&self) -> String {
        self.csv_path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| display(self.first()))
    }
    pub fn first(&self) -> f64 {
        if let Some(start) = self.playback_origin {
            return start;
        }
        self.standalone
            .as_ref()
            .map_or_else(|| self.samples.first().map_or(0., |s| s.time), |r| r.start)
    }
    pub fn last(&self) -> f64 {
        self.samples.last().map_or_else(|| self.first(), |s| s.time)
    }
    pub fn sightings(&self) -> usize {
        self.photos
            .iter()
            .filter(|f| f.confidence.is_some())
            .count()
    }
    pub(crate) fn mixed_altitudes(&self) -> bool {
        let mut refs = self
            .samples
            .iter()
            .filter(|s| !s.stale() && s.altitude.is_some())
            .map(|s| s.altitude_ref);
        refs.next()
            .is_some_and(|first| refs.any(|next| next != first))
    }

    pub fn max_alt(&self) -> Option<f64> {
        if self.mixed_altitudes() {
            return None;
        }
        self.samples
            .iter()
            .filter(|s| !s.stale())
            .filter_map(|s| s.altitude)
            .reduce(f64::max)
    }
    pub fn min_battery(&self) -> Option<f64> {
        self.samples
            .iter()
            .filter(|s| !s.stale())
            .filter_map(|s| s.battery)
            .reduce(f64::min)
    }
    pub fn max_speed(&self) -> Option<f64> {
        self.samples
            .iter()
            .filter(|s| !s.stale())
            .filter_map(|s| s.speed)
            .reduce(f64::max)
    }
    pub fn duration(&self) -> String {
        if self.standalone.is_some() && self.videos.is_empty() {
            return "—".into();
        }
        dt_text(self.playback_duration())
    }
    pub fn segments(&self) -> Vec<Vec<Point>> {
        let mut lines = Vec::new();
        let mut line = Vec::new();
        let mut last = None;
        let breaks = self.frame_breaks();
        for (i, s) in self.samples.iter().enumerate() {
            let s = s.for_review();
            if (s.gps.is_none()
                || breaks.get(i) == Some(&true)
                || last.is_some_and(|t| s.time - t > replay::MAX_GAP_S))
                && !line.is_empty()
            {
                lines.push(std::mem::take(&mut line));
            }
            if let Some(p) = s.gps {
                line.push(p)
            }
            last = Some(s.time);
        }
        if !line.is_empty() {
            lines.push(line);
        }
        lines
    }
    pub fn points(&self) -> impl Iterator<Item = Point> + '_ {
        self.samples
            .iter()
            .filter(|s| !s.stale())
            .filter_map(|s| s.gps)
            .chain(self.photos.iter().filter_map(|p| p.gps))
    }
    pub fn distance(&self) -> Option<f64> {
        self.segments()
            .iter()
            .flat_map(|line| line.windows(2))
            .map(|pair| atlas::distance(pair[0], pair[1]))
            .reduce(|a, b| a + b)
    }
    pub fn geojson(&self) -> serde_json::Value {
        let mut features = vec![];
        for line in self.segments() {
            let coords: Vec<_> = line.iter().map(|&[a, b]| [b, a]).collect();
            let geom = if coords.len() > 1 {
                json!({"type":"LineString","coordinates":coords})
            } else {
                json!({"type":"Point","coordinates":coords[0]})
            };
            features.push(json!({"type":"Feature","geometry":geom,"properties":{"type":"track","source":self.source}}));
        }
        for f in &self.photos {
            if let Some([lat, lon]) = f.gps {
                features.push(json!({"type":"Feature","geometry":{"type":"Point","coordinates":[lon,lat]},
                    "properties":{"type":"observation","model":f.model,"time":f.time,"confidence":f.confidence}}));
            }
        }
        json!({"type":"FeatureCollection","features":features})
    }
    pub fn csv(path: &Path) -> Option<Self> {
        let data = replay::load_csv(path);
        if data.is_empty() {
            return None;
        }
        Some(Self {
            id: format!("csv-{}", &data.digest[..32]),
            source: "CSV".into(),
            csv_path: Some(path.to_owned()),
            telemetry_file: Some(SourceFile::recorded(path, data.source_bytes, data.digest)),
            samples: data.samples,
            skipped: data.skipped,
            ..Default::default()
        })
    }
    pub(crate) fn save(&self, root: &Path) -> Result<(), String> {
        let path = root.join("missions").join(format!("{}.json", self.id));
        cred::atomic_write_text(
            &path,
            &serde_json::to_string(self).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())
    }
    /// Camera filenames have milliseconds. A sighting records only the local
    /// second, which can start just before its first matching sample.
    fn photo_sample(&self, ts: f64, whole_second: bool) -> Option<&Sample> {
        let first = self.samples.first()?.time;
        let last = self.samples.last()?;
        if first < FIRST_DATE_S || ts < first.floor() || ts >= last.time + 1. {
            return None;
        }
        let i = self.samples.partition_point(|s| s.time < ts);
        let Some(next) = self.samples.get(i) else {
            // A 1 Hz journal can finish in the second before the photo.
            return Some(last);
        };
        if next.time == ts || (whole_second && next.time.floor() == ts) {
            return Some(next);
        }
        let prev = self.samples.get(i.checked_sub(1)?)?;
        if next.time - prev.time > replay::MAX_GAP_S {
            return None;
        }
        Some(if ts - prev.time <= next.time - ts {
            prev
        } else {
            next
        })
    }

    /// What of the folder's dated photos falls inside this flight.
    fn photo_candidates(&self, root: &Path) -> Vec<Photo> {
        // A relative or mixed clock cannot establish ownership of dated media.
        if self.samples.first().is_none_or(|s| s.time < FIRST_DATE_S) {
            return Vec::new();
        }
        dated_media(root)
            .into_iter()
            .filter_map(|mut photo| {
                let sighting = photo.confidence.is_some();
                let sample = self.photo_sample(photo.time, sighting)?;
                if !sighting {
                    photo.gps = sample
                        .for_review()
                        .gps
                        .filter(|_| (sample.time - photo.time).abs() < 1.5);
                }
                Some(photo)
            })
            .collect()
    }

    pub fn attach(&mut self, root: &Path) {
        // Never pair an external CSV with unrelated files from the user's archive.
        let root = self
            .csv_path
            .as_deref()
            .and_then(Path::parent)
            .unwrap_or(root);
        self.photos.clear();
        self.videos.clear();
        self.playback_origin = None;
        if let Some(recording) = self.standalone.clone() {
            self.open_standalone(&recording);
            return;
        }
        let mut photos = self.photo_candidates(root);
        let mut recordings: Vec<_> = Recording::all(root).filter(|v| v.belongs(self)).collect();
        // The sighting store's session names a folder, not a flight. Check
        // time-based matches per item, scanning sibling missions at most once.
        if !photos.is_empty() || recordings.iter().any(Recording::needs_time_match) {
            for other in telemetry(root, self.csv_path.as_deref()) {
                if other.id != self.id {
                    photos.retain(|p| other.photo_sample(p.time, p.confidence.is_some()).is_none());
                    recordings.retain(|v| !v.belongs(&other));
                    if photos.is_empty() && !recordings.iter().any(Recording::needs_time_match) {
                        break;
                    }
                }
            }
        }
        let mut videos: Vec<_> = recordings
            .into_iter()
            .filter_map(|r| r.open_for(self))
            .collect();
        photos.sort_by(|a, b| a.time.total_cmp(&b.time));
        self.photos = photos;
        videos.sort_by(|a, b| a.offset.total_cmp(&b.offset));
        // Keep ownership and photo matching on the original journal clock.
        // Shift all clips together, preserving their gaps and overlaps.
        if let Some(offset) = videos
            .iter()
            .take_while(|clip| clip.offset < 0.)
            .find(|clip| clip.primary().is_some())
            .map(|clip| clip.offset)
        {
            self.playback_origin = Some(clock_sum(self.first(), offset));
            for clip in &mut videos {
                clip.offset = clock_sum(clip.offset, -offset);
            }
        }
        self.videos = videos;
    }
}

/// Manual photos and sightings of a folder with the time written in them.
fn dated_media(root: &Path) -> Vec<Photo> {
    let mut photos = vec![];
    for entry in entries(root) {
        let Some(file) = entry.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if let Some(time) = file
            .strip_prefix("foto-")
            .and_then(|n| n.strip_suffix(".png"))
            .and_then(|v| local_time(v, "%Y%m%d-%H%M%S-%3f"))
        {
            photos.push(Photo {
                time,
                gps: None,
                path: entry,
                model: String::new(),
                confidence: None,
            });
        }
    }
    for folder in entries(&root.join("avistamientos")) {
        // JSON is published last. A transaction for one sighting
        // must not hide all other observations in the same folder.
        for path in entries(&folder) {
            if path.extension().is_none_or(|e| e != "json") {
                continue;
            }
            let Some(event) =
                read_json(&path).and_then(|b| serde_json::from_slice::<Sighting>(&b).ok())
            else {
                continue;
            };
            let Some(time) = local_time(&event.ts, "%Y-%m-%d %H:%M:%S") else {
                continue;
            };
            photos.push(Photo {
                time,
                gps: pos(event.lat, event.lon),
                path: path.with_extension("png"),
                confidence: Some(event.conf),
                model: event.model,
            });
        }
    }
    photos
}

/// For the list: how many recordings, photos and sightings of the folder each
/// flight would take with it. As in `attach`, what two flights could claim
/// belongs to neither. Missions outside `root` are counted when they are opened.
pub(crate) fn media_counts(root: &Path, list: &[Mission]) -> Vec<(bool, usize, usize)> {
    let mut counts = vec![(false, 0, 0); list.len()];
    let local: Vec<_> = list
        .iter()
        .enumerate()
        .filter(|(_, m)| {
            m.standalone.is_none()
                && m.csv_path
                    .as_deref()
                    .and_then(Path::parent)
                    .is_none_or(|folder| folder == root)
        })
        .collect();
    let only = |claims: &mut dyn Iterator<Item = usize>| {
        let first = claims.next()?;
        claims.next().is_none().then_some(first)
    };
    for recording in Recording::all(root) {
        let mut claims = local
            .iter()
            .filter(|(_, m)| recording.belongs(m))
            .map(|(i, _)| *i);
        if let Some(i) = only(&mut claims) {
            counts[i].0 = true;
        }
    }
    for photo in dated_media(root) {
        let sighting = photo.confidence.is_some();
        let mut claims = local
            .iter()
            .filter(|(_, m)| m.photo_sample(photo.time, sighting).is_some())
            .map(|(i, _)| *i);
        if let Some(i) = only(&mut claims) {
            counts[i].1 += 1;
            counts[i].2 += usize::from(sighting);
        }
    }
    counts
}

fn entries(root: &Path) -> impl Iterator<Item = PathBuf> {
    std::fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| !t.is_symlink()))
        .map(|e| e.path())
}
fn read_json(p: &Path) -> Option<Vec<u8>> {
    if p.metadata().ok()?.len() > 32_000_000 {
        return None;
    }
    std::fs::read(p).ok()
}

// Stream sibling data during attachment so checking a folder does not
// duplicate the full in-memory journal. Content-identical CSVs share an ID.
fn telemetry(root: &Path, skip_csv: Option<&Path>) -> impl Iterator<Item = Mission> {
    let journals = entries(&root.join("missions")).filter_map(|p| {
        if p.extension().is_none_or(|ext| ext != "json") || !p.is_file() {
            return None;
        }
        let bytes = read_json(&p)?;
        let mut mission = serde_json::from_slice::<Mission>(&bytes).ok().filter(|m| {
            !m.samples.is_empty()
                && m.id.starts_with("flight-")
                && p.file_stem().and_then(|s| s.to_str()) == Some(&m.id)
        })?;
        mission.telemetry_file = Some(SourceFile::recorded(
            &p,
            bytes.len() as u64,
            cometa_core::update::sha256_hex(&bytes),
        ));
        mission.skipped = replay::validate(&mut mission.samples);
        (!mission.samples.is_empty()).then_some(mission)
    });
    let mut files: Vec<_> = entries(root)
        .filter(|p| Some(p.as_path()) != skip_csv)
        .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("csv")) && p.is_file())
        .collect();
    files.sort();
    journals.chain(files.into_iter().filter_map(|p| Mission::csv(&p)))
}

// This worker lists the configured flight directory only. Never repair files
// beside a CSV opened from another directory.
fn recover_local_files(root: &Path) {
    if file_set::check_path(root, true).is_err() {
        return;
    }
    for (name, group) in [
        ("reports", Group::Report),
        ("avistamientos", Group::Sighting),
    ] {
        let base = root.join(name);
        if file_set::check_path(&base, true).is_err() {
            continue;
        }
        for folder in entries(&base) {
            if file_set::check_path(&folder, true).is_ok() {
                // In-use or modified sets stay intact for retry on refresh.
                let _ = file_set::recover(&folder, group);
            }
        }
    }
}

type Stamp = Vec<(PathBuf, Option<std::time::SystemTime>, u64)>;

/// Path, modification time and size of everything `history_readonly` reads:
/// the folder, `missions/` and each `video-*` folder with its files.
fn stamp(root: &Path) -> Stamp {
    let mut out = Stamp::new();
    let mut add = |p: PathBuf| {
        let meta = p.symlink_metadata().ok();
        out.push((
            p,
            meta.as_ref().and_then(|m| m.modified().ok()),
            meta.map_or(0, |m| m.len()),
        ));
    };
    add(root.to_path_buf());
    for p in entries(root) {
        let nested = p.is_dir()
            && p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n == "missions" || n.starts_with("video-"));
        add(p.clone());
        if nested {
            entries(&p).for_each(&mut add);
        }
    }
    out.sort();
    out
}

type HistoryCache =
    std::sync::Mutex<std::collections::HashMap<PathBuf, (Stamp, Arc<Vec<Mission>>)>>;

/// Read-only view of the same history for the local web panel. It never
/// repairs, renames or writes anything beside the configured flight folder.
/// Every panel request lists it, so the result is reused until the folder's
/// files change in modification time or size.
pub fn history_readonly(root: &Path) -> Arc<Vec<Mission>> {
    static CACHE: std::sync::OnceLock<HistoryCache> = std::sync::OnceLock::new();
    let cache = CACHE.get_or_init(Default::default);
    let before = stamp(root);
    if let Some((seen, list)) = cache.lock().unwrap_or_else(|e| e.into_inner()).get(root) {
        if *seen == before {
            return list.clone();
        }
    }
    let mut seen = std::collections::HashSet::new();
    let mut list: Vec<_> = telemetry(root, None)
        .filter(|m| seen.insert(m.id.clone()))
        .collect();
    let sessions = list.len();
    for recording in Recording::all(root) {
        let mut matches = list[..sessions].iter().filter(|m| recording.belongs(m));
        if matches.next().is_none() || (recording.needs_time_match() && matches.next().is_some()) {
            list.push(recording.standalone());
        }
    }
    list.sort_by(|a, b| {
        b.first()
            .total_cmp(&a.first())
            .then_with(|| a.id.cmp(&b.id))
    });
    let list = Arc::new(list);
    // shortcut: a file written in the last 2 s may share its mtime and size with the next write, so skip caching then.
    let recent = std::time::SystemTime::now() - std::time::Duration::from_secs(2);
    if before
        .iter()
        .all(|(_, mtime, _)| mtime.is_some_and(|t| t < recent))
        && stamp(root) == before
    {
        cache
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(root.to_path_buf(), (before, list.clone()));
    }
    list
}

pub fn history(root: &Path) -> Vec<Mission> {
    recover_local_files(root);
    let mut seen = std::collections::HashSet::new();
    let mut list: Vec<_> = telemetry(root, None)
        .filter(|m| seen.insert(m.id.clone()))
        .collect();
    let sessions = list.len();
    for recording in Recording::all(root) {
        // Keep ambiguous and orphaned recordings accessible independently.
        let mut matches = list[..sessions].iter().filter(|m| recording.belongs(m));
        if matches.next().is_none() || (recording.needs_time_match() && matches.next().is_some()) {
            list.push(recording.standalone());
        }
    }
    list.sort_by(|a, b| {
        b.first()
            .total_cmp(&a.first())
            .then_with(|| a.id.cmp(&b.id))
    });
    list
}

enum Action {
    Save(Mission, bool),
    Export(Mission, u64),
}
pub struct SavedReport {
    pub(crate) completed: Option<std::sync::Arc<Mission>>,
    path: PathBuf,
    // Automatic journal completion does not come from a history selection.
    selection: Option<u64>,
}

impl SavedReport {
    pub fn apply(self, center: &mut crate::atlas_ui::Center) {
        // The same CSV can be reopened after its associated media change.
        // Its report path is identical, but the old snapshot no longer applies.
        if self.selection.is_some_and(|id| id != center.selection) {
            return;
        }
        center.report = Some(self.path);
        center.refresh = true;
    }
}

type ResultPath = Result<Option<SavedReport>, String>;
#[derive(Default)]
pub struct Journal {
    pub(crate) clock: Option<record::SessionClock>,
    pub live: Option<Mission>,
    pub enabled: bool,
    session: Option<Weak<Shared>>,
    last: Option<Instant>,
    queue: Option<mpsc::Sender<Action>>,
    worker: Option<thread::JoinHandle<()>>,
    results: Option<mpsc::Receiver<ResultPath>>,
}
impl Journal {
    pub fn new() -> Self {
        Self {
            clock: None,
            enabled: !cred::config_dir().join("missions-off").exists(),
            live: None,
            last: None,
            session: None,
            queue: None,
            worker: None,
            results: None,
        }
    }
    pub fn set(&mut self, enable: bool) -> std::io::Result<()> {
        let path = cred::config_dir().join("missions-off");
        if enable {
            if path.exists() {
                std::fs::remove_file(path)?;
            }
        } else {
            std::fs::write(path, "off")?;
        }
        if !enable {
            self.finish();
        }
        self.enabled = enable;
        Ok(())
    }
    pub fn poll(&self) -> Option<ResultPath> {
        self.results.as_ref()?.try_recv().ok()
    }
    fn send(&mut self, action: Action) {
        let queue = self.queue.get_or_insert_with(|| {
            let (tx, rx) = mpsc::channel();
            let (done, results) = mpsc::channel();
            self.results = Some(results);
            self.worker = Some(thread::spawn(move || {
                for action in rx {
                    let root = cred::flights_dir();
                    let result = (|| -> ResultPath {
                        let (mission, selection) = match action {
                            Action::Save(mut m, finish) => {
                                m.save(&root)?;
                                if !finish {
                                    return Ok(None);
                                }
                                m.attach(&root);
                                (m, None)
                            }
                            Action::Export(m, id) => (m, Some(id)),
                        };
                        crate::report::export(&mission, &root).map(|path| {
                            Some(SavedReport {
                                path,
                                selection,
                                completed: selection
                                    .is_none()
                                    .then(|| std::sync::Arc::new(mission)),
                            })
                        })
                    })();
                    if !matches!(result, Ok(None)) {
                        let _ = done.send(result);
                    }
                }
            }));
            tx
        });
        let _ = queue.send(action);
    }
    pub fn export(&mut self, m: Mission, selection: u64) {
        self.send(Action::Export(m, selection));
    }
    fn finish(&mut self) {
        self.clock = None;
        self.session = None;
        if let Some(m) = self.live.take() {
            self.send(Action::Save(m, true));
        }
        self.last = None;
    }
    pub fn close(&mut self) {
        self.finish();
        self.queue = None;
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
impl Drop for Journal {
    fn drop(&mut self) {
        self.close();
    }
}
fn source(app: &CometaApp) -> &'static str {
    match app.snapshot.method.as_str() {
        "crsf" => "ELRS",
        "mavlink" => "MAVLink",
        _ if app.capture.is_some() => "HDMI",
        "msp" => "MSP",
        _ => "Wi-Fi",
    }
}

/// Run before consuming a queued picture. A new connection can replace the
/// old one inside the 1 Hz sample interval, even with the same transport.
pub fn prepare_source(app: &mut CometaApp) {
    let Some(m) = app.journal.live.as_ref() else {
        return;
    };
    let next = source(app);
    if next != "HDMI" && app.snapshot.stage != Stage::Live {
        return;
    }
    let previous = m.source.as_str();
    // HDMI can continue filming if the link of that same aircraft disappears.
    let same_capture = matches!(
        (previous, next),
        ("ELRS" | "MAVLink", "HDMI") | ("HDMI", "ELRS" | "MAVLink")
    );
    let replaced = next != "HDMI"
        && app
            .journal
            .session
            .as_ref()
            .zip(app.controller.shared.as_ref())
            .is_some_and(|(old, current)| !std::ptr::eq(old.as_ptr(), Arc::as_ptr(current)));
    if replaced || (previous != next && !same_capture) {
        app.journal.finish();
    }
}

pub fn tick(app: &mut CometaApp) {
    let s = &app.snapshot;
    let active = app.journal.enabled
        && app.demo.is_none()
        && ((s.stage == Stage::Live && (app.capture.is_none() || app.needs_hdmi()))
            || (app.capture.is_some() && app.video_live));
    let now = Instant::now();
    if !active {
        if app.demo.is_some() || app.journal.last.is_some_and(|t| t.elapsed().as_secs() >= 4) {
            app.journal.finish();
        }
        return;
    }
    if app
        .journal
        .last
        .is_some_and(|t| t.elapsed().as_millis() < 1000)
    {
        return;
    }
    app.journal.last = Some(now);
    let source = source(app);
    let clock = app
        .journal
        .clock
        .get_or_insert_with(|| app.recorder.clock().unwrap_or_default());
    let sample = record::reading(s, app.capture.is_some(), clock.at(now) as f64 / 1000.);
    let hdmi_link = app.needs_hdmi();
    let journal = &mut app.journal;
    if let Some(m) = journal.live.as_mut() {
        if hdmi_link && m.source == "HDMI" {
            m.source = source.into();
        }
        if let Some(prev) = m.samples.last() {
            if sample.time <= prev.time {
                // A backwards wall-clock adjustment must not break binary search.
                journal.finish();
            } else if sample.time - prev.time > 1.8 {
                m.samples.push(Sample {
                    time: prev.time + 1.,
                    ..Default::default()
                });
            }
        }
    }
    if source != "HDMI" && journal.session.is_none() {
        journal.session = app.controller.shared.as_ref().map(Arc::downgrade);
    }
    let m = journal.live.get_or_insert_with(|| Mission {
        // Local time can repeat after a clock adjustment or a fast reconnect.
        id: format!(
            "flight-{}-{:016x}",
            Local::now().format("%Y%m%d-%H%M%S-%3f"),
            rand::random::<u64>()
        ),
        source: source.into(),
        ..Default::default()
    });
    m.samples.push(sample);
    if m.samples.len() % 15 == 1 {
        let copy = m.clone();
        journal.send(Action::Save(copy, false));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delayed_report_cannot_restore_an_old_link_after_reopening_the_same_csv() {
        let mut center = crate::atlas_ui::Center::default();
        let report = |selection| SavedReport {
            completed: None,
            path: PathBuf::from("reports/same-flight"),
            selection,
        };
        let old = center.selection;
        center.clear_selection();
        center.refresh = false;
        report(Some(old)).apply(&mut center);
        assert!(center.report.is_none() && !center.refresh);
        report(Some(center.selection)).apply(&mut center);
        assert_eq!(center.report, Some(PathBuf::from("reports/same-flight")));
        assert!(center.refresh);
        center.refresh = false;
        report(None).apply(&mut center);
        assert!(center.refresh);
    }

    #[test]
    fn history_recovers_local_files_while_external_csv_attachment_is_read_only() {
        use cometa_core::update::sha256_hex;
        use std::fs;
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let track = root.join("reports/flight-A");
        let photo = root.join("avistamientos/session");
        // Simulate exit after the first payload of a new set was installed.
        for (dir, names) in [
            (&track, &["track.geojson", "report.pdf"][..]),
            (&photo, &["001.png", "001-mini.png", "001.json"][..]),
        ] {
            let txn = dir.join(".cometa-pending");
            fs::create_dir_all(&txn).unwrap();
            let mut manifest = vec![];
            for (index, name) in names.iter().enumerate() {
                let dst = if index == 0 {
                    dir.join(name)
                } else {
                    txn.join(format!("new-{index}"))
                };
                fs::write(dst, name.as_bytes()).unwrap();
                manifest.push(
                    json!({"name": name, "next": sha256_hex(name.as_bytes()), "previous": null}),
                );
            }
            fs::write(txn.join("set-v1"), serde_json::to_vec(&manifest).unwrap()).unwrap();
        }
        let mut external = Mission {
            csv_path: Some(root.join("external.csv")),
            samples: vec![Sample {
                time: FIRST_DATE_S + 1.,
                ..Default::default()
            }],
            ..Default::default()
        };
        external.attach(&root.join("different-root"));
        assert!(file_set::pending(&photo).unwrap());
        assert!(file_set::pending(&track).unwrap());
        let _ = history(root);
        assert_eq!(fs::read(track.join("report.pdf")).unwrap(), b"report.pdf");
        assert_eq!(
            fs::read(photo.join("001-mini.png")).unwrap(),
            b"001-mini.png"
        );
        assert_eq!(fs::read(photo.join("001.json")).unwrap(), b"001.json");
        assert!(!file_set::pending(&photo).unwrap());
        assert!(!file_set::pending(&track).unwrap());
    }

    #[test]
    fn reconnect_within_one_tick_finishes_the_previous_journal() {
        use cometa_core::{
            session::{Session, SessionConfig},
            sticks::NullSticks,
        };
        let mut app = crate::app::interaction::isolated_app();
        let log = app.controller.log.clone();
        let connect =
            || Session::new(SessionConfig::new(log.clone(), Arc::new(NullSticks))).shared();
        let (tx, rx) = mpsc::channel();
        app.journal.queue = Some(tx);
        app.journal.enabled = true;
        app.snapshot = cometa_core::demo::demo_snapshot();
        app.controller.shared = Some(connect());
        prepare_source(&mut app);
        tick(&mut app);
        let first = app.journal.live.as_ref().unwrap().id.clone();
        assert!(matches!(rx.try_recv(), Ok(Action::Save(_, false))));
        app.snapshot.stage = Stage::Connecting;
        prepare_source(&mut app);
        tick(&mut app);
        app.snapshot.stage = Stage::Live;
        prepare_source(&mut app);
        assert_eq!(app.journal.live.as_ref().unwrap().id, first);
        assert!(rx.try_recv().is_err());
        app.controller.shared = Some(connect());
        prepare_source(&mut app);
        assert!(app.journal.live.is_none());
        assert!(matches!(rx.try_recv(), Ok(Action::Save(m, true)) if m.id == first));
        tick(&mut app);
        let second = app.journal.live.as_ref().unwrap();
        assert_ne!(second.id, first);
        assert_eq!(second.samples.len(), 1);
        assert!(matches!(rx.try_recv(), Ok(Action::Save(m, false)) if m.id == second.id));
    }

    /// The capture card may be waiting for its signal, or go on filming after the link.
    #[test]
    fn a_flight_with_a_capture_card_open_is_still_that_aircraft() {
        use cometa_core::{drivers::capture::CaptureSource, video::VideoWorker};
        let mut app = crate::app::interaction::isolated_app();
        let (tx, _rx) = mpsc::channel();
        app.journal.queue = Some(tx);
        app.journal.enabled = true;
        let worker = Arc::new(VideoWorker::new(|_| unreachable!(), 1));
        app.capture = Some(CaptureSource::start("nothing plugged in".into(), worker).unwrap());
        for (method, source) in [
            ("wifi", None),
            ("crsf", Some("ELRS")),
            ("mavlink", Some("MAVLink")),
        ] {
            app.journal.finish();
            app.snapshot = cometa_core::demo::demo_snapshot();
            app.snapshot.method = method.into();
            tick(&mut app);
            let live = app.journal.live.as_ref();
            assert_eq!(live.map(|m| m.source.as_str()), source, "{method}");
            assert!(
                live.is_none_or(|m| m.samples[0].battery.is_some()),
                "{method}"
            );
        }
        let flight = app.journal.live.as_ref().unwrap().id.clone();
        app.snapshot = Default::default();
        app.video_live = true;
        prepare_source(&mut app);
        assert_eq!(app.journal.live.as_ref().unwrap().id, flight);
    }

    #[test]
    fn old_journal_skips_bad_rows_and_keeps_unrecorded_fields_missing() {
        let root = std::env::temp_dir().join(format!("cometa-legacy-{}", std::process::id()));
        std::fs::create_dir_all(root.join("missions")).unwrap();
        let data = br#"{"id":"flight-old","source":"Wi-Fi","samples":[{"time":2,"altitude":0},{"time":1},{"time":2},{"time":3,"battery":78}]}"#;
        let path = root.join("missions/flight-old.json");
        std::fs::write(&path, data).unwrap();
        for file in ["1.csv", "2.CSV"] {
            std::fs::write(root.join(file), "ts,alt_m\n1,10").unwrap();
        }
        let list = history(&root);
        assert_eq!(list.len(), 2);
        let m = &list[0];
        assert_eq!(m.id, "flight-old");
        assert_eq!(m.skipped, 2);
        assert_eq!(m.samples.len(), 2);
        assert_eq!(m.samples[0].altitude, Some(0.));
        assert!(m
            .samples
            .iter()
            .all(|s| s.link_age_ms.is_none() && s.sats.is_none()));
        assert_eq!(std::fs::read(path).unwrap(), data);
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn no_fabricated_line_across_missing_fixes() {
        let path = std::env::temp_dir().join(format!("cometa-gps-{}.csv", std::process::id()));
        std::fs::write(&path,"ts,lat,lon,sats,link_age_ms\n1,41,0,9,13\n2,41.1,0,6,40\n3,41,0,0,20\n4,42,1,7,10\n5,41,0,9,7000\n").unwrap();
        let m = Mission::csv(&path).unwrap();
        let geo = m.geojson();
        assert_eq!(
            geo["features"][0]["geometry"]["coordinates"][0],
            json!([0., 41.])
        );
        assert_eq!(geo["features"][1]["geometry"]["type"], "Point");
        assert_eq!(m.segments().len(), 2);
        assert!(m.distance().unwrap() < 12000.);
        std::fs::remove_file(path).unwrap();
    }
    fn add_sighting(root: &Path, second: u8) {
        let folder = root.join("avistamientos/test");
        std::fs::create_dir_all(&folder).unwrap();
        let data = json!({
            "id":second, "session":"test", "ts":format!("2026-01-21 11:24:{second:02}"),
            "lat":41., "lon":2., "height_m":14., "conf":0.84, "threshold":0.3,
            "source":"test", "model":"test"
        });
        std::fs::write(folder.join(format!("{second}.json")), data.to_string()).unwrap();
    }

    #[test]
    fn mixed_clocks_cannot_claim_dated_media_or_export_its_location() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let end = local_time("2026-01-21 11:24:25", "%Y-%m-%d %H:%M:%S").unwrap();
        let path = root.join("mixed.csv");
        std::fs::write(&path, format!("ts,alt_m\n0,10\n{end},20\n")).unwrap();
        add_sighting(root, 18);
        add_sighting(root, 25);
        std::fs::write(root.join("foto-20260121-112425-000.png"), []).unwrap();
        let mut m = Mission::csv(&path).unwrap();
        assert_eq!(m.samples.len(), 2);
        m.attach(root);
        assert!(m.photos.is_empty());
        assert_eq!(m.geojson()["features"], json!([]));
    }

    #[test]
    fn photo_matches_respect_gaps_timestamp_precision_and_final_second() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let t = local_time("2026-01-21 11:24:00", "%Y-%m-%d %H:%M:%S").unwrap();
        let mut m = Mission {
            samples: [10.5, 11.5, 24.5, 25.5]
                .map(|s| Sample {
                    time: t + s,
                    gps: Some([42., 1.]),
                    ..Default::default()
                })
                .into(),
            ..Default::default()
        };
        for second in [10, 18, 24, 26, 27] {
            add_sighting(root, second);
        }
        for stamp in ["10-499", "10-500", "18-000", "26-499", "26-500"] {
            std::fs::write(root.join(format!("foto-20260121-1124{stamp}.png")), []).unwrap();
        }
        m.attach(root);
        assert_eq!(m.sightings(), 3);
        assert_eq!(
            m.photos.iter().map(|p| p.time).collect::<Vec<_>>(),
            [t + 10., t + 10.5, t + 24., t + 26., t + 26.499]
        );
        assert_eq!(m.photos[0].gps, Some([41., 2.]));
        assert_eq!(m.photos[4].gps, Some([42., 1.]));
    }

    #[test]
    fn only_overlapping_distinct_sessions_make_a_photo_ambiguous() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let t = local_time("2026-01-21 11:24:10", "%Y-%m-%d %H:%M:%S").unwrap();
        let csv = root.join("one.csv");
        std::fs::write(&csv, format!("ts,alt_m\n{t},10\n{},20\n", t + 4.)).unwrap();
        std::fs::copy(&csv, root.join("copy.csv")).unwrap();
        let photo = root.join("foto-20260121-112410-600.png");
        std::fs::write(&photo, []).unwrap();
        add_sighting(root, 10);
        add_sighting(root, 13);
        let mut m = Mission::csv(&csv).unwrap();
        m.attach(root);
        assert_eq!(m.photos.len(), 3);

        let mut sibling = Mission {
            id: "flight-other".into(),
            samples: [t + 0.5, t + 1.5, t + 12.]
                .map(|time| Sample {
                    time,
                    ..Default::default()
                })
                .into(),
            ..Default::default()
        };
        sibling.save(root).unwrap();
        m.attach(root);
        sibling.attach(root);
        assert!(sibling.photos.is_empty());
        assert!(photo.exists());
        // Second 13 is in a gap of the other flight and still belongs to this CSV.
        assert_eq!(m.photos.len(), 1);
        assert_eq!(m.photos[0].time, t + 3.);
    }

    #[test]
    fn mission_report_roundtrip() {
        let output = std::env::var_os("COMETA_REPORT_TEST").map(PathBuf::from);
        let dir = output.clone().unwrap_or_else(|| {
            std::env::temp_dir().join(format!("cometa-report-{}", std::process::id()))
        });
        let start = local_time("2026-01-21 11:24:16", "%Y-%m-%d %H:%M:%S").unwrap();
        let mut m = Mission {
            id: "flight-20260121-112416-000".into(),
            source: "TEST".into(),
            ..Default::default()
        };
        for i in 0..247 {
            let v = i as f64 / 246.;
            m.samples.push(Sample {
                time: start + i as f64,
                gps: Some([
                    41.470 + (v * std::f64::consts::TAU).sin() * 0.0016,
                    2.041 + v * 0.008,
                ]),
                speed: Some(v * 5.),
                altitude: Some(10. + v * 15.),
                battery: Some(92. - (v * 43.).round()),
                ..Default::default()
            });
        }
        m.save(&dir).unwrap();
        let sightings = dir.join("avistamientos/test");
        std::fs::create_dir_all(&sightings).unwrap();
        for (i, picture) in ["2", "13", "27"].iter().enumerate() {
            let image = image::open(format!(
                "{}/assets/demo/frame-{picture}.jpg",
                env!("CARGO_MANIFEST_DIR")
            ))
            .unwrap();
            let point = &m.samples[45 + 75 * i];
            let ts = DateTime::from_timestamp(point.time as i64, 0)
                .unwrap()
                .with_timezone(&Local)
                .format("%Y-%m-%d %H:%M:%S")
                .to_string();
            let [lat, lon] = point.gps.unwrap();
            let data = json!({"id":i+1,"session":"test","ts":ts,"lat":lat,"lon":lon,"height_m":14.0,"conf":0.84,"threshold":0.3,"source":"test","model":(["DeepForest","YOLO26n","Fire & Smoke"][i])});
            std::fs::write(sightings.join(format!("{i:03}.json")), data.to_string()).unwrap();
            image.save(sightings.join(format!("{i:03}.png"))).unwrap();
        }
        let mut m = history(&dir).into_iter().find(|f| f.id == m.id).unwrap();
        m.attach(&dir);
        assert_eq!(m.sightings(), 3);
        let path = crate::report::export(&m, &dir).unwrap();
        assert_eq!(m.geojson()["features"].as_array().unwrap().len(), 4);
        let data = std::fs::read(path.join("report.pdf")).unwrap();
        assert!(data.starts_with(b"%PDF-1.4") && data.ends_with(b"%%EOF\n"));
        if output.is_none() {
            std::fs::remove_dir_all(dir).unwrap();
        }
    }
}
