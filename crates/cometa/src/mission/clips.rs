//! Resolve Cometa's paired recordings from their local folders. Paths supplied
//! by a recording's metadata are never opened.
use super::{entries, local_time, Mission, Sample, SourceFile};
use cometa_core::mp4_reader::{indexed_video_pts_s, probe_duration_s, MAX_TIMELINE_ROWS};
use cometa_core::{sync::lock, update::hex};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    io::{BufRead, BufReader, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, OnceLock},
};

// The recorder stores whole milliseconds. Allow half a tick for rounding
// plus a microsecond for time-base conversions, never a neighbouring tick.
const FRAME_MATCH_S: f64 = 0.000_501;

#[derive(Deserialize)]
struct Row {
    pts_ms: i64,
    received_unix_ms: Option<i64>,
    journal_id: Option<String>,
    gps_lat_lon: Option<[f64; 2]>,
    battery: Option<f64>,
    heading_deg: Option<f64>,
    altitude_m: Option<f64>,
    altitude_ref: Option<cometa_core::flight::AltitudeReference>,
    speed_ms: Option<f64>,
    rx_age_s: Option<f64>,
    osd_age_s: Option<f64>,
    position_age_s: Option<f64>,
    battery_age_s: Option<f64>,
    batt_mv: Option<f64>,
    sats: Option<u8>,
    dropped_pairs: Option<u64>,
    recovered_without_snapshot: Option<bool>,
}
impl Row {
    fn sample(self) -> Sample {
        let mut s = Sample {
            time: self.pts_ms as f64 / 1000.,
            gps: self.gps_lat_lon,
            altitude: self.altitude_m,
            altitude_ref: self.altitude_ref.unwrap_or_default(),
            battery: self.battery,
            batt_mv: self.batt_mv,
            speed: self.speed_ms,
            link_age_ms: [self.rx_age_s, self.osd_age_s]
                .into_iter()
                .flatten()
                .filter(|v| *v >= 0.)
                .reduce(f64::max)
                .map(|age| age * 1000.),
            sats: self.sats,
            yaw: self.heading_deg,
        };
        if !cometa_core::telemetry::current_measurement(self.position_age_s) {
            s.gps = None;
            s.altitude = None;
            s.altitude_ref = Default::default();
            s.speed = None;
            s.yaw = None;
            s.sats = None;
        }
        if !cometa_core::telemetry::current_measurement(self.battery_age_s) {
            s.battery = None;
            s.batt_mv = None;
        }
        s.sanitize();
        s
    }
}

fn file(path: &Path) -> bool {
    path.symlink_metadata().is_ok_and(|m| m.is_file())
}

// If a sensor value cannot be decoded, its journal ID still counts. An
// unreadable ownership claim must not turn into a match by timestamp alone.
#[derive(Deserialize)]
struct Claim {
    pts_ms: i64,
    journal_id: Option<String>,
}

enum RowIssue {
    BadSample(Claim),
    Unverified,
}

fn rows(folder: &Path) -> impl Iterator<Item = Result<Row, RowIssue>> {
    read_rows(folder, None)
}

// Only the selected recording needs a fingerprint. Hash the bytes already
// being parsed, including malformed rows and claims after the sample limit.
fn read_rows<'a>(
    folder: &Path,
    mut snapshot: Option<&'a mut SourceFile>,
) -> impl Iterator<Item = Result<Row, RowIssue>> + 'a {
    let path = folder.join("timeline.jsonl");
    let mut hash = snapshot.as_ref().map(|_| Sha256::new());
    let mut len = 0u64;
    let mut reader = match path.symlink_metadata() {
        Ok(meta) if meta.is_file() => std::fs::File::open(&path).map(BufReader::new).map(Some),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            if let Some(out) = snapshot.take() {
                *out = SourceFile::Missing(path.clone());
            }
            Ok(None)
        }
        _ => Err(std::io::ErrorKind::InvalidData.into()),
    };
    let mut line = Vec::new();
    std::iter::from_fn(move || {
        let n = match &mut reader {
            Ok(None) => return None,
            Ok(Some(input)) => {
                line.clear();
                input.by_ref().take(1_048_576).read_until(b'\n', &mut line)
            }
            Err(_) => Err(std::io::ErrorKind::InvalidData.into()),
        };
        match n {
            Ok(0) => {
                if let (Some(out), Some(digest)) = (snapshot.take(), hash.take()) {
                    *out = SourceFile::recorded(&path, len, hex(digest.finalize()));
                }
                return None;
            }
            Ok(size) if size < 1_048_576 || line.last() == Some(&b'\n') => {
                if let Some(hash) = &mut hash {
                    hash.update(&line);
                    len += size as u64;
                }
            }
            _ => {
                // A failed read or oversized line can hide further journal IDs.
                reader = Ok(None);
                return Some(Err(RowIssue::Unverified));
            }
        }
        Some(match serde_json::from_slice::<Row>(&line) {
            Ok(row) if row.pts_ms >= 0 => Ok(row),
            _ => Err(match serde_json::from_slice::<Claim>(&line) {
                Ok(claim) if claim.pts_ms >= 0 => RowIssue::BadSample(claim),
                _ => RowIssue::Unverified,
            }),
        })
    })
}

#[derive(Clone, Default, PartialEq)]
enum Owner {
    #[default]
    Unknown,
    Journal {
        id: String,
        first_ms: i64,
    },
    Unverified,
}

impl Owner {
    fn observe(&mut self, entry: Result<Row, RowIssue>) -> Option<Row> {
        let (id, pts) = match &entry {
            Ok(row) => (&row.journal_id, row.pts_ms),
            Err(RowIssue::BadSample(claim)) => (&claim.journal_id, claim.pts_ms),
            Err(RowIssue::Unverified) => {
                *self = Self::Unverified;
                return None;
            }
        };
        if let Some(id) = id {
            match self {
                Self::Unknown => {
                    *self = Self::Journal {
                        id: id.clone(),
                        first_ms: pts,
                    }
                }
                Self::Journal { id: first, .. } if first != id => *self = Self::Unverified,
                _ => {}
            }
        }
        entry.ok()
    }

    /// Reads the whole recording, so the answer is kept until the file changes.
    fn scan(folder: &Path) -> Self {
        static SEEN: Mutex<BTreeMap<PathBuf, (TrackStamp, Owner)>> = Mutex::new(BTreeMap::new());
        let path = folder.join("timeline.jsonl");
        let before = TrackStamp::read(&path).ok();
        if let Some((seen, owner)) = lock(&SEEN).get(&path) {
            if Some(seen) == before.as_ref() {
                return owner.clone();
            }
        }
        let mut owner = Self::Unknown;
        for entry in rows(folder) {
            owner.observe(entry);
            if owner == Self::Unverified {
                break;
            }
        }
        // Unverified can be a single failed read, so that one is always asked again.
        let same = |s: &TrackStamp| TrackStamp::read(&path).is_ok_and(|now| now == *s);
        if let Some(stamp) = before.filter(|s| owner != Self::Unverified && same(s)) {
            lock(&SEEN).insert(path, (stamp, owner.clone()));
        }
        owner
    }
}

/// Add clocks in integral milliseconds only when both inputs are already
/// on that grid. Unix subtraction would put a 200 ms clip at 0.200000047…,
/// excluding its first frame and extending its end into a gap. No tolerance
/// is applied to user positions, higher-resolution journals or partial frames.
pub(crate) fn clock_sum(a: f64, b: f64) -> f64 {
    let a_ms = (a * 1000.).round();
    let b_ms = (b * 1000.).round();
    if a == a_ms / 1000. && b == b_ms / 1000. {
        (a_ms + b_ms) / 1000.
    } else {
        a + b
    }
}

#[derive(Clone)]
pub struct Recording {
    folder: PathBuf,
    pub start: f64,
    first_owner: Option<String>,
    owner: OnceLock<Owner>,
    listed: Option<Box<[Option<TrackStamp>; 3]>>,
    estimated: bool,
    partial: bool,
}
impl Recording {
    fn find(folder: PathBuf) -> Option<Self> {
        let name = folder.file_name()?.to_str()?.strip_prefix("video-")?;
        let partial = name.ends_with(".partial");
        let timestamp = name.strip_suffix(".partial").unwrap_or(name);
        if !folder.is_dir() || (!file(&folder.join("clean.mp4")) && !file(&folder.join("hud.mp4")))
        {
            return None;
        }
        // The first complete record may follow a torn line. Keep discovery
        // bounded, even for an archive full of malformed metadata files.
        let first = rows(&folder).take(8).flatten().next();
        let anchor = first
            .as_ref()
            .and_then(|r| r.received_unix_ms?.checked_sub(r.pts_ms))
            .filter(|t| (946_684_800_000..253_402_300_800_000).contains(t))
            .map(|ms| ms as f64 / 1000.);
        let start = anchor.or_else(|| local_time(timestamp, "%Y%m%d-%H%M%S-%3f"))?;
        Some(Self {
            start,
            first_owner: first.and_then(|r| r.journal_id),
            owner: OnceLock::new(),
            listed: None,
            estimated: anchor.is_none(),
            partial,
            folder,
        })
    }
    pub fn all(root: &Path) -> impl Iterator<Item = Self> {
        entries(root).filter_map(Self::find)
    }
    // REC may start before the journal or span a journal restart. Missing
    // IDs are neutral, but two distinct IDs rule out any automatic pairing.
    // Scan only plausible candidates, once per recording, without opening MP4s.
    fn owner(&self) -> &Owner {
        self.owner.get_or_init(|| Owner::scan(&self.folder))
    }
    pub fn belongs(&self, m: &Mission) -> bool {
        if m.standalone.is_some() || m.first() < 946_684_800. || self.start >= m.last() + 1. {
            return false;
        }
        let early = self.start < m.first() - 1.;
        if self.first_owner.as_ref().is_some_and(|id| id != &m.id)
            || (early && m.csv_path.is_some())
        {
            return false;
        }
        match self.owner() {
            Owner::Unverified => return false,
            Owner::Journal { id, first_ms } => {
                let first_claim = self.start + *first_ms as f64 / 1000.;
                return m.csv_path.is_none()
                    && id == &m.id
                    && (!early || (m.first() - 1. ..m.last() + 1.).contains(&first_claim));
            }
            Owner::Unknown if early => return false,
            Owner::Unknown => {}
        }
        // Keep an ownerless clip in History when its timestamp is deep
        // inside a telemetry gap. Preserve one journal tick at the edges.
        let i = m.samples.partition_point(|s| s.time < self.start);
        if let (Some(prev), Some(next)) = (m.samples[..i].last(), m.samples.get(i)) {
            return next.time - prev.time <= cometa_core::replay::MAX_GAP_S
                || self.start - prev.time < 1.
                || next.time - self.start <= 1.;
        }
        true
    }
    pub fn needs_time_match(&self) -> bool {
        *self.owner() == Owner::Unknown
    }
    fn stamps(&self) -> [Option<TrackStamp>; 3] {
        ["clean.mp4", "hud.mp4", "timeline.jsonl"].map(|name| {
            let path = self.folder.join(name);
            if file(&path) {
                TrackStamp::read(&path).ok()
            } else {
                None
            }
        })
    }

    pub fn standalone(mut self) -> Mission {
        // Only independent history entries keep a recording across selections.
        self.listed = Some(Box::new(self.stamps()));
        let hash = cometa_core::update::sha256_hex(
            self.folder
                .file_name()
                .unwrap_or_default()
                .as_encoded_bytes(),
        );
        Mission {
            id: format!("video-{}", &hash[..24]),
            source: "MP4".into(),
            standalone: Some(self),
            ..Default::default()
        }
    }
    pub(super) fn open_for(&self, mission: &Mission) -> Option<Clip> {
        if !self.belongs(mission) {
            return None;
        }
        let expected = self.owner();
        let (mut clip, owner) = self.open(mission.first());
        // A writer may have appended a different owner since discovery.
        if owner == Owner::Unverified || &owner != expected {
            return None;
        }
        // Only a clip outlasting the journal can supply its final coverage.
        if clip.end() > clock_sum(mission.last(), -mission.first()) {
            clip.verified_tail = clip.check_tail();
        }
        Some(clip)
    }
    fn open(&self, origin: f64) -> (Clip, Owner) {
        let track = |name| {
            let path = self.folder.join(name);
            if !file(&path) {
                return None;
            }
            Some(Track {
                stamp: TrackStamp::read(&path).ok(),
                duration: probe_duration_s(&path).unwrap_or_default(),
                path,
            })
        };
        let clean = track("clean.mp4");
        let hud = track("hud.mp4");
        let mut partial = self.partial
            || clean.as_ref().is_none_or(|t| t.duration <= 0.)
            || hud.as_ref().is_none_or(|t| t.duration <= 0.);
        if let (Some(a), Some(b)) = (&clean, &hud) {
            partial |= (a.duration - b.duration).abs() > 0.05;
        }
        let duration = clean
            .iter()
            .chain(&hud)
            .map(|t| t.duration)
            .fold(0., f64::max);
        let mut samples: Vec<Sample> = vec![];
        let mut dropped_pairs = None;
        let mut drop_rows = Vec::new();
        let mut recovered_rows = Vec::new();
        let mut interrupted = Vec::new();
        let mut bad_row = false;
        let mut owner = Owner::Unknown;
        let mut timeline_file = SourceFile::Unreadable;
        for entry in read_rows(&self.folder, Some(&mut timeline_file)) {
            let Some(row) = owner.observe(entry) else {
                partial = true;
                bad_row = true;
                continue;
            };
            // Bound stored measurements, but check IDs through EOF even
            // if the file changed between discovery and opening.
            if samples.len() >= MAX_TIMELINE_ROWS {
                partial = true;
                continue;
            }
            let count = row.dropped_pairs;
            let recovered = row.recovered_without_snapshot == Some(true);
            let s = row.sample();
            if samples.last().is_some_and(|last| last.time >= s.time) {
                partial = true;
                continue;
            }
            if self.listed.is_some() {
                // Only independent recordings copy this timeline to the map.
                // An unreadable row between two usable rows breaks their line
                // even if its PTS was lost. Keep the actual samples untouched.
                interrupted.push(bad_row && !samples.is_empty());
                bad_row = false;
            }
            // Keep the frame itself as a barrier to interpolation. The
            // diagnostic can distinguish it from an explicit telemetry cut.
            if recovered && s.time < duration {
                recovered_rows.push(samples.len() as u32);
            }
            // Both tracks share one cumulative counter. Each increase
            // becomes visible on the next successfully recorded pair.
            // Ignore invalid PTS, trimmed rows and counter regressions.
            if let Some(count) = count.filter(|_| s.time < duration) {
                let previous = dropped_pairs.unwrap_or(0);
                if count > previous {
                    drop_rows.push(samples.len() as u32);
                }
                partial |= count < previous;
                dropped_pairs = Some(previous.max(count));
            }
            samples.push(s);
        }
        partial |= samples.first().is_some_and(|s| s.time > FRAME_MATCH_S);
        if let Some(last) = samples.last() {
            partial |= (last.time - duration).abs() > 0.5;
        }
        if duration > 0. {
            samples.retain(|row| row.time < duration);
        }
        if !interrupted.is_empty() {
            interrupted.truncate(samples.len());
            if samples.len() >= 2 {
                for track in clean.iter().chain(&hud).filter(|t| t.duration > 0.) {
                    // REC is variable-rate. Only an actual intervening frame
                    // without a matching row proves that metadata went missing.
                    let mut i = 1;
                    for pts in indexed_video_pts_s(&track.path) {
                        while i < samples.len() && samples[i].time <= pts {
                            i += 1;
                        }
                        if i == samples.len() {
                            break;
                        }
                        if pts - samples[i - 1].time > FRAME_MATCH_S
                            && samples[i].time - pts > FRAME_MATCH_S
                        {
                            interrupted[i] = true;
                        }
                    }
                }
            }
        }
        let clip = Clip {
            offset: clock_sum(self.start, -origin),
            estimated: self.estimated,
            partial,
            clean,
            hud,
            dropped_pairs,
            drop_rows: drop_rows.into(),
            recovered_rows: recovered_rows.into(),
            interrupted: interrupted.into(),
            timeline: samples.into(),
            timeline_file,
            verified_tail: false,
        };
        (clip, owner)
    }
}

#[derive(Clone, Debug)]
pub struct Track {
    pub path: PathBuf,
    pub duration: f64,
    stamp: Option<TrackStamp>,
}

/// Detect a replaced recording before opening a decoder or writing a subtitle.
/// A bounded sample avoids hashing gigabytes when a session is selected. This
/// is a freshness check, not an authenticity guarantee.
#[derive(Clone, Debug, PartialEq, Eq)]
struct TrackStamp {
    length: u64,
    modified: Option<std::time::SystemTime>,
    created: Option<std::time::SystemTime>,
    sample: String,
}

impl TrackStamp {
    fn read(path: &Path) -> std::io::Result<Self> {
        let mut f = std::fs::File::open(path)?;
        let metadata = f.metadata()?;
        let length = metadata.len();
        const BLOCK: u64 = 4096;
        let mut bytes = vec![0; length.min(3 * BLOCK) as usize];
        if length <= BLOCK * 3 {
            f.read_exact(&mut bytes)?;
        } else {
            let last = length - BLOCK;
            for (chunk, at) in bytes.chunks_mut(BLOCK as usize).zip([0, last / 2, last]) {
                f.seek(SeekFrom::Start(at))?;
                f.read_exact(chunk)?;
            }
        }
        Ok(Self {
            length,
            modified: metadata.modified().ok(),
            created: metadata.created().ok(),
            sample: cometa_core::update::sha256_hex(&bytes),
        })
    }
}

impl Track {
    pub(crate) fn is_current(&self) -> bool {
        file(&self.path)
            && self
                .stamp
                .as_ref()
                .is_some_and(|s| TrackStamp::read(&self.path).is_ok_and(|now| *s == now))
    }
}

#[derive(Clone)]
pub struct Clip {
    pub offset: f64,
    pub estimated: bool,
    pub partial: bool,
    pub clean: Option<Track>,
    pub hud: Option<Track>,
    pub dropped_pairs: Option<u64>,
    // Sparse indices into the bounded timeline, shared across clip clones.
    drop_rows: Arc<[u32]>,
    recovered_rows: Arc<[u32]>,
    // True before the row at this index. No synthetic rows or drop events.
    interrupted: Arc<[bool]>,
    timeline: Arc<[Sample]>,
    pub(crate) timeline_file: SourceFile,
    pub(crate) verified_tail: bool,
}
impl Clip {
    fn duration(&self) -> f64 {
        self.clean
            .iter()
            .chain(&self.hud)
            .map(|t| t.duration)
            .fold(0., f64::max)
    }
    pub fn end(&self) -> f64 {
        clock_sum(self.offset, self.duration())
    }
    pub fn primary(&self) -> Option<&Track> {
        self.clean.iter().chain(&self.hud).find(|t| t.duration > 0.)
    }
    pub fn at(&self, time: f64, hud: bool) -> Option<&Track> {
        let (preferred, fallback) = if hud {
            (&self.hud, &self.clean)
        } else {
            (&self.clean, &self.hud)
        };
        preferred
            .iter()
            .chain(fallback)
            // Compare in mission time. Subtraction can turn a clip's exact
            // right boundary into an instant just inside it (18.95 - 15).
            .find(|t| (self.offset..clock_sum(self.offset, t.duration)).contains(&time))
    }
    /// Match the decoded frame, never the requested slider position. A missing
    /// metadata line is not a reason to use the previous frame's readings.
    pub fn frame_data(&self, pts: f64) -> Option<Sample> {
        let index = self.timeline.partition_point(|s| s.time < pts);
        self.timeline
            .get(index.saturating_sub(1)..)?
            .iter()
            .take(2)
            .min_by(|a, b| (a.time - pts).abs().total_cmp(&(b.time - pts).abs()))
            .copied()
            .filter(|r| (r.time - pts).abs() <= FRAME_MATCH_S)
    }
    /// Validated, ordered PTS rows. This slice is bounded when the clip opens.
    pub fn frame_samples(&self) -> &[Sample] {
        &self.timeline
    }

    pub(crate) fn recovered_without_snapshot(&self, index: usize) -> bool {
        self.recovered_rows.binary_search(&(index as u32)).is_ok()
    }

    /// One local frame at most, including the writer's 33 ms default.
    pub(crate) fn tail_limit(&self) -> f64 {
        match self.frame_samples() {
            [.., a, b] => ((b.time - a.time) * 1.25).clamp(0.034, 0.250),
            _ => 0.034,
        }
    }

    fn check_tail(&self) -> bool {
        let Some(row) = self.timeline.last() else {
            return false;
        };
        let duration = self.duration();
        if duration - row.time > self.tail_limit() + 1e-6 {
            return false;
        }
        // Both views must agree if both extend to this same end time.
        self.clean
            .iter()
            .chain(&self.hud)
            .filter(|t| t.duration == duration)
            .all(|t| {
                cometa_core::mp4_reader::last_video_pts_s(&t.path)
                    .is_some_and(|pts| (pts - row.time).abs() <= FRAME_MATCH_S)
            })
    }

    pub fn recorder_drop_times(&self) -> impl Iterator<Item = f64> + '_ {
        self.drop_rows
            .iter()
            .map(|&i| clock_sum(self.offset, self.timeline[i as usize].time))
    }
}

impl Mission {
    pub(crate) fn frame_breaks(&self) -> &[bool] {
        if self.standalone.is_some() {
            if let Some(clip) = self.videos.first() {
                return &clip.interrupted;
            }
        }
        &[]
    }

    /// A video-only timeline can start before its first surviving row.
    /// Keep that gap on the clock used by both the charts and the player.
    pub fn reading_at(&self, elapsed: f64) -> Option<Sample> {
        if !elapsed.is_finite() || elapsed < 0. {
            return None;
        }
        let origin = self.first();
        let at = |s: &Sample| clock_sum(s.time, -origin);
        let hi = self.samples.partition_point(|s| at(s) < elapsed);
        let neighbors = &self.samples[hi.saturating_sub(1)..(hi + 1).min(self.samples.len())];
        // Charts can still supply the original Unix subtraction. Accept both
        // exact representations, never a tolerance around the edge of a gap.
        if let Some(row) = neighbors
            .iter()
            .find(|r| at(r) == elapsed || r.time - origin == elapsed)
        {
            return Some(row.for_review());
        }
        if hi == self.samples.len() {
            // Only a verified standalone frame can outlast the last row.
            let clip = self.videos.first()?;
            if self.standalone.is_none()
                || !clip.verified_tail
                || !(clip.timeline.last()?.time..=clip.end()).contains(&elapsed)
            {
                return None;
            }
            return Some(self.samples.last()?.for_review());
        }
        let [a, b] = neighbors else {
            return None;
        };
        if self.frame_breaks().get(hi) == Some(&true) {
            return None;
        }
        // Keep the search on the same pair even when the raw Unix span
        // rounds down. Replay still applies its own gap and age checks.
        let delta = clock_sum(elapsed, -at(a)).min((b.time - a.time).next_down());
        cometa_core::replay::sample_at(neighbors, delta)
    }

    fn video_end(&self) -> f64 {
        self.videos.iter().map(Clip::end).fold(0., f64::max)
    }
    pub fn playback_duration(&self) -> f64 {
        self.video_end().max(clock_sum(self.last(), -self.first()))
    }
    pub fn clip_at(&self, time: f64, hud: bool) -> Option<(&Clip, &Track)> {
        self.videos
            .iter()
            .rev()
            .find_map(|clip| Some((clip, clip.at(time, hud)?)))
    }
    /// Only the final stop of the transport holds the last image. Keep the
    /// cursor at the real end for replay, charts and map. A Unix subtraction
    /// can leave a fraction of a microsecond between the two end times.
    pub fn playback_clip_at(&self, time: f64, hud: bool) -> Option<(&Clip, &Track)> {
        self.clip_at(time, hud).or_else(|| {
            let end = self.video_end();
            if end <= 0.
                || time != end.max(clock_sum(self.last(), -self.first()))
                || time - end > 0.000_001
            {
                return None;
            }
            self.clip_at(end.next_down(), hud)
        })
    }
    pub(super) fn open_standalone(&mut self, recording: &Recording) {
        // The same folder can point to a different flight after a card swap.
        // Never combine a listed timestamp with another recording's samples.
        self.samples.clear();
        let Some(listed) = recording.listed.as_deref() else {
            return;
        };
        if *listed != recording.stamps() {
            return;
        }
        let (mut clip, _) = recording.open(recording.start);
        clip.verified_tail = clip.check_tail();
        if *listed != recording.stamps() {
            return;
        }
        self.samples = clip
            .timeline
            .iter()
            .map(|s| Sample {
                time: clock_sum(recording.start, s.time),
                ..*s
            })
            .collect();
        self.videos = vec![clip];
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mission::history;
    use cometa_core::mp4::Writer;
    use std::fs;

    const BASE: i64 = 1_791_794_520;

    fn fixture(root: &Path) -> PathBuf {
        let folder = root.join("video-20261012-090100-000");
        fs::create_dir(&folder).unwrap();
        let mut writer = Writer::new(&folder.join("clean.mp4"), 96, 64).unwrap();
        let pixels = vec![45; 96 * 64 * 3];
        for n in 0..=90 {
            writer.append(&pixels, (n * 1000 + 15) / 30).unwrap();
        }
        writer.finish().unwrap();
        fs::write(
            root.join("unrelated.csv"),
            format!("ts,alt_m\n{BASE},1\n{},2\n", BASE + 3),
        )
        .unwrap();
        folder
    }

    fn journal(root: &Path, id: &str, delay: i64) -> Mission {
        let m = Mission {
            id: id.into(),
            samples: (delay..=3)
                .map(|t| Sample {
                    time: (BASE + t) as f64,
                    altitude: Some(5.),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        };
        m.save(root).unwrap();
        m
    }

    #[test]
    fn independent_frame_clocks_survive_reopening_the_recording() {
        let read = |pos: f64, pack: f64| {
            serde_json::from_value::<Row>(serde_json::json!({
                "pts_ms":10,"position_age_s": pos,"battery_age_s":pack,"rx_age_s":0.01,
                "batt_mv":7650,"battery":68,"altitude_m":12
            }))
            .unwrap()
            .sample()
        };
        let a = read(5., 0.01);
        assert_eq!(a.link_age_ms, Some(10.));
        assert_eq!(
            (a.altitude, a.batt_mv, a.battery),
            (None, Some(7650.), Some(68.))
        );
        let b = read(0.01, 5.);
        assert_eq!((b.altitude, b.batt_mv, b.battery), (Some(12.), None, None));
    }

    fn write_rows(folder: &Path, id: impl Fn(i64) -> Option<&'static str>) {
        let mut rows = String::new();
        for n in 0..=90 {
            let pts = (n * 1000 + 15) / 30;
            let mut row = serde_json::json!({"pts_ms":pts,"received_unix_ms":BASE*1000+pts});
            if let Some(owner) = id(n) {
                row["journal_id"] = owner.into();
                row["altitude_m"] = 777.7.into();
            } else {
                row["recovered_without_snapshot"] = true.into();
            }
            rows.push_str(&format!("{row}\n"));
        }
        fs::write(folder.join("timeline.jsonl"), rows).unwrap();
    }

    #[test]
    fn exact_journal_ticks_on_both_sides_of_a_gap_keep_legacy_chart_positions() {
        let m = Mission {
            samples: [0, 800, 6200, 7600]
                .map(|ms| Sample {
                    time: (BASE * 1000 + ms) as f64 / 1000.,
                    altitude: Some(ms as f64),
                    gps: Some([41., 2.]),
                    ..Default::default()
                })
                .to_vec(),
            ..Default::default()
        };
        for (row, t) in m.samples.iter().zip([0., 0.8, 6.2, 7.6]) {
            assert_eq!(m.reading_at(t), Some(*row));
            assert_eq!(m.reading_at(row.time - m.first()), Some(*row));
        }
        assert!(m.reading_at(0.8_f64.next_up()).is_none());
        assert!(m.reading_at(6.2_f64.next_down()).is_none());
        assert!(m.reading_at(0.8_f64.next_down()).is_some());
        assert!(m.reading_at(6.2_f64.next_up()).is_some());
        assert_eq!(m.playback_duration(), 7.6);
        assert!(m.reading_at(m.playback_duration().next_up()).is_none());
    }

    #[test]
    fn exact_clock_respects_both_edges_of_delayed_video() {
        let tmp = tempfile::tempdir().unwrap();
        let folder = fixture(tmp.path());
        let timeline = folder.join("timeline.jsonl");
        for ms in [200, 666, 800] {
            let row = serde_json::json!({"pts_ms":0,"received_unix_ms":BASE*1000+ms});
            fs::write(&timeline, row.to_string()).unwrap();
            let recording = Recording::find(folder.clone()).unwrap();
            let (mut clip, _) = recording.open(BASE as f64);
            // Isolate both half-open edges, including a non-integral duration.
            clip.clean.as_mut().unwrap().duration = 1.1;
            let start = ms as f64 / 1000.;
            let stop = (ms + 1100) as f64 / 1000.;
            assert_eq!(clip.offset, start);
            assert!(clip.at(start.next_down(), false).is_none());
            assert!(clip.at(start, false).is_some());
            assert_eq!(clip.end(), stop);
            assert!(clip.at(stop.next_down(), false).is_some());
            assert!(clip.at(stop, false).is_none());
            // A higher-resolution journal retains its actual offset.
            let origin = BASE as f64 + 0.0004;
            assert_eq!(recording.open(origin).0.offset, recording.start - origin);
        }
    }

    #[test]
    fn late_owner_keeps_the_video_even_when_recovery_frames_lack_a_journal() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let folder = fixture(root);
        write_rows(&folder, |i| (i >= 60 && i % 2 == 0).then_some("flight-A"));
        let mut csv = Mission::csv(&root.join("unrelated.csv")).unwrap();
        csv.attach(root);
        assert!(csv.videos.is_empty());
        let mut orphan = history(root)
            .into_iter()
            .find(|m| m.standalone.is_some())
            .unwrap();
        orphan.attach(root);
        assert!(orphan.clip_at(2., false).is_some());

        let mut m = journal(root, "flight-A", 2);
        let mut other = journal(root, "flight-B", 0);
        other.attach(root);
        assert!(other.videos.is_empty());
        m.attach(root);
        assert_eq!(m.first(), BASE as f64);
        assert!(m.clip_at(0., false).is_some());
        assert_eq!(m.videos[0].frame_data(2.).unwrap().altitude, Some(777.7));
        assert!(history(root).iter().all(|m| m.standalone.is_none()));
    }

    #[test]
    fn late_first_surviving_row_can_confirm_an_early_clip() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let folder = fixture(root);
        let mut m = journal(root, "flight-A", 2);
        let path = folder.join("timeline.jsonl");
        write_rows(&folder, |_| Some("flight-A"));
        m.attach(root);
        assert!(m.videos.is_empty(), "a claim at t=0 is too early");
        let text = fs::read_to_string(&path).unwrap();
        fs::write(&path, text.lines().skip(60).collect::<Vec<_>>().join("\n")).unwrap();
        m.attach(root);
        assert_eq!(m.first(), BASE as f64);
        assert!(m.videos[0].partial);
        assert!(m.reading_at(1.).is_none());
        assert_eq!(m.videos[0].frame_data(2.).unwrap().altitude, Some(777.7));
        assert!(history(root).iter().all(|m| m.standalone.is_none()));
    }

    #[test]
    fn invalid_sensor_cannot_hide_a_different_journal() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let folder = fixture(root);
        let mut m = journal(root, "flight-A", 0);
        write_rows(&folder, |_| Some("flight-A"));
        let previous = Recording::find(folder.clone()).unwrap();
        assert!(previous.belongs(&m));
        let path = folder.join("timeline.jsonl");
        let text = fs::read_to_string(&path).unwrap();
        let bad = text.lines().nth(30).unwrap();
        for row in [
            r#"{"pts_ms":1000,"journal_id":"flight-B","sats":256}"#,
            r#"{"pts_ms":1000,"journal_id":"flight-B","battery":"N/A"}"#,
            r#"{"pts_ms":-1,"journal_id":"flight-B"}"#,
            r#"{"journal_id":"flight-B"}"#,
            r#"{"pts_ms":1000,"journal_id":123}"#,
        ] {
            fs::write(&path, text.replace(bad, row)).unwrap();
            assert!(previous.open_for(&m).is_none(), "{row}");
            m.attach(root);
            assert!(m.videos.is_empty());
            let mut solo = history(root)
                .into_iter()
                .find(|m| m.standalone.is_some())
                .unwrap();
            solo.attach(root);
            assert!(solo.clip_at(1., false).is_some());
            assert!(solo.videos[0].frame_data(1.).is_none());
            assert_eq!(solo.samples.len(), 90);
            assert!(solo.reading_at(1.).is_none(), "{row}");
            for i in [29, 30] {
                let elapsed = solo.samples[i].time - solo.first();
                for t in [elapsed, solo.videos[0].frame_samples()[i].time] {
                    assert_eq!(solo.reading_at(t).unwrap().altitude, Some(777.7));
                }
            }
        }
        let same = r#"{"pts_ms":1000,"journal_id":"flight-A","sats":256}"#;
        fs::write(&path, text.replace(bad, same)).unwrap();
        m.attach(root);
        assert_eq!(m.videos.len(), 1);
        assert!(m.videos[0].partial);
        assert!(m.videos[0].frame_data(1.).is_none());
        // A linked, independent journal still supplies its own measurement.
        assert_eq!(m.reading_at(1.).unwrap().altitude, Some(5.));
    }

    #[test]
    fn interrupted_owner_scan_never_authorizes_a_time_match() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let folder = fixture(root);
        let mut csv = Mission::csv(&root.join("unrelated.csv")).unwrap();
        let path = folder.join("timeline.jsonl");
        let first = serde_json::json!({"pts_ms":0,"received_unix_ms":BASE*1000});
        fs::write(
            &path,
            format!(
                "{first}\n{}\n{{\"pts_ms\":1000,\"journal_id\":\"flight-B\"}}",
                " ".repeat(1_048_576)
            ),
        )
        .unwrap();
        csv.attach(root);
        assert!(csv.videos.is_empty());
        let mut solo = history(root)
            .into_iter()
            .find(|m| m.standalone.is_some())
            .unwrap();
        solo.attach(root);
        assert!(solo.clip_at(0., false).is_some());
        assert!(solo.videos[0].partial);
    }

    #[test]
    fn an_owner_that_could_not_be_verified_is_asked_again() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("timeline.jsonl");
        let write = |text: &str| {
            fs::write(&path, text).unwrap();
            let file = fs::File::options().write(true).open(&path).unwrap();
            file.set_modified(std::time::UNIX_EPOCH).unwrap();
            TrackStamp::read(&path).unwrap()
        };
        let good: String = (1000..1500)
            .map(|t| format!("{{\"pts_ms\":{t},\"journal_id\":\"flight-A\"}}\n"))
            .collect();
        // One bad row where the stamp does not look: for it, the file is the same.
        let stamp = write(&good.replacen(":1120", ":x120", 1));
        assert!(Owner::scan(tmp.path()) == Owner::Unverified);
        assert!(write(&good) == stamp);
        assert!(matches!(Owner::scan(tmp.path()), Owner::Journal { id, .. } if id == "flight-A"));
    }

    #[test]
    fn standalone_does_not_borrow_replacement_rows_or_video() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let folder = fixture(root);
        write_rows(&folder, |_| Some("flight-A"));
        let first = history(root)
            .into_iter()
            .find(|m| m.standalone.is_some())
            .unwrap();
        let mut selected = first.clone();
        selected.attach(root);
        assert_eq!(selected.samples.len(), 91);
        let path = folder.join("timeline.jsonl");
        let text = fs::read_to_string(&path).unwrap();
        let start = BASE * 1000;
        fs::write(
            &path,
            text.replace(&start.to_string(), &(start + 86_400_000).to_string()),
        )
        .unwrap();
        selected.attach(root);
        assert!(selected.videos.is_empty() && selected.samples.is_empty());
        let mut old = first;
        old.attach(root);
        assert!(old.samples.is_empty() && old.videos.is_empty());
        let mut latest = history(root)
            .into_iter()
            .find(|m| m.standalone.is_some())
            .unwrap();
        assert_eq!(latest.first(), (BASE + 86_400) as f64);
        latest.attach(root);
        assert_eq!(latest.samples.len(), 91);
        fs::copy(folder.join("clean.mp4"), folder.join("hud.mp4")).unwrap();
        latest.attach(root);
        assert!(latest.samples.is_empty() && latest.videos.is_empty());
    }

    #[test]
    fn a_second_owner_mid_recording_keeps_the_clip_standalone() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let folder = fixture(root);
        let mut a = journal(root, "flight-A", 0);
        let mut b = journal(root, "flight-B", 0);
        write_rows(&folder, |_| Some("flight-A"));
        let previous = Recording::find(folder.clone()).unwrap();
        assert!(previous.open_for(&b).is_none());
        assert!(previous.owner.get().is_none());
        assert!(previous.belongs(&a));
        write_rows(&folder, |i| {
            Some(if i == 30 { "flight-B" } else { "flight-A" })
        });
        assert!(previous.open_for(&a).is_none());
        a.attach(root);
        b.attach(root);
        assert!(a.videos.is_empty() && b.videos.is_empty());
        let mut list = history(root);
        assert_eq!(list.len(), 4);
        let solo = list.iter_mut().find(|m| m.standalone.is_some()).unwrap();
        solo.attach(root);
        assert!(solo.clip_at(1., false).is_some());
        assert_eq!(solo.samples.len(), 91);
    }
}
