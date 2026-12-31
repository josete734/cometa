//! Two local video tracks and one timestamped metadata stream. Never wait for
//! an encoder on the UI thread. Congestion drops a pair, not a single track.
use crate::{app::CometaApp, format::needs_hdmi, layout::*};
use ab_glyph::{Font, FontRef, ScaleFont};
use cometa_core::{
    flight::AltitudeReference,
    mp4::Writer,
    session::{Snapshot, Stage},
    telemetry::{current_measurement, recording_age_s},
    video::{RgbFrame, VideoWorker, PAIR_FRAME_LIMIT},
};
use serde::Serialize;
use std::{
    io::Write,
    path::PathBuf,
    sync::{
        atomic::{AtomicUsize, Ordering},
        mpsc, Arc,
    },
    thread,
    time::{Duration, Instant},
};

#[derive(Serialize)]
struct Mark {
    label: String,
    xyxy: [f64; 4],
    confidence: f64,
    confirmed: bool,
}
#[derive(Default, Serialize)]
struct Sample {
    // An image the viewer skipped has no corresponding UI snapshot.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    recovered_without_snapshot: bool,
    pts_ms: i64,
    // UTC when Cometa received this display frame, not camera capture time.
    received_unix_ms: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    journal_id: Option<String>,
    sats: Option<u8>,
    dropped_pairs: u64,
    source: &'static str,
    battery: Option<u8>,
    heading_deg: Option<f64>,
    // Betaflight's relative yaw and its own clock. GPS course is independent.
    #[serde(skip_serializing_if = "Option::is_none")]
    attitude_yaw_deg: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    attitude_age_s: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    attitude_seq: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    motion_centered: Option<bool>,
    altitude_m: Option<f64>,
    #[serde(default, skip_serializing_if = "alt_ref_unknown")]
    altitude_ref: AltitudeReference,
    speed_ms: Option<f64>,
    roll: Option<f64>,
    pitch: Option<f64>,
    gps_lat_lon: Option<[f64; 2]>,
    rx_age_s: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    osd_age_s: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    position_age_s: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    battery_age_s: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    batt_mv: Option<f64>,
    vision_age_ms: Option<u128>,
    models: Vec<String>,
    marks: Vec<Mark>,
    layout: Layout,
    hud: bool,
    fps: f32,
}
fn alt_ref_unknown(r: &AltitudeReference) -> bool {
    *r == AltitudeReference::Unknown
}

/// Recording warns before the video filesystem is exhausted (Capture v2).
pub const LOW_SPACE_BYTES: u64 = 1_900_000_000;

pub fn low_space_bytes(available: Option<u64>) -> bool {
    available.is_some_and(|bytes| bytes < LOW_SPACE_BYTES)
}

pub fn low_space(dir: &std::path::Path) -> bool {
    low_space_bytes(cometa_core::cred::available_space(dir))
}

pub fn fix(s: &Snapshot) -> Option<[f64; 2]> {
    let o = s.osd.as_ref()?;
    (s.stage == Stage::Live
        && o.sats > 0
        && (s.method == "crsf" || o.gps_used)
        && !s.link_age_s.is_some_and(|age| age > 4.)
        && (s.method == "crsf" || !s.osd_age_s.is_some_and(|age| age > 4.))
        && (-90.0..=90.0).contains(&o.lat)
        && (-180.0..=180.0).contains(&o.lon)
        && (o.lat != 0. || o.lon != 0.))
        .then_some([o.lat, o.lon])
}

/// One policy for the journal, the picture and both recorded tracks. An
/// external capture and a simultaneous Wi-Fi session may be different flights;
/// a link with no picture of its own is the aircraft that HDMI shows.
pub(crate) fn reading(s: &Snapshot, external: bool, time: f64) -> crate::mission::Sample {
    let crsf = s.method == "crsf";
    let mut sample = crate::mission::Sample {
        time,
        ..Default::default()
    };
    if s.stage != Stage::Live || (external && !needs_hdmi(s)) {
        return sample;
    }
    let age = recording_age_s(s);
    sample.link_age_ms = age.map(|a| a * 1000.);
    if !current_measurement(age) {
        return sample;
    }
    let position_current = s.method != "mavlink" || current_measurement(s.osd_age_s);
    let gps_current = position_current && current_measurement(s.gps_age_s);
    let battery = s.batt.filter(|_| current_measurement(s.battery_age_s));
    sample.battery = battery.and(s.battery_percent()).map(f64::from);
    sample.batt_mv = battery.and_then(|b| b.measured_voltage_mv()).map(f64::from);
    sample.gps = fix(s).filter(|_| gps_current);
    sample.sats = s.osd.as_ref().filter(|_| gps_current).map(|o| o.sats);
    sample.altitude = s
        .osd
        .as_ref()
        .filter(|_| !crsf && position_current)
        .map(|o| o.height_m);
    sample.altitude_ref = if sample.altitude.is_some() {
        s.osd
            .as_ref()
            .map(|o| o.height_ref)
            .unwrap_or(AltitudeReference::Unknown)
    } else {
        AltitudeReference::Unknown
    };
    // Over ELRS both come with the position.
    let moving = if crsf { gps_current } else { position_current };
    sample.speed = s.speed_ms.filter(|_| moving);
    sample.yaw = s.heading_deg.filter(|_| moving);
    sample.sanitize();
    sample
}

// Keep a sensor that predates a delayed picture. Never attach a newer fix
// just because the UI consumed both at the same time. Allow one nominal
// 30 Hz frame for the unsynchronised video and sensor polling loops.
const FRAME_SKEW_S: f64 = 1. / 30.;

#[derive(Clone, Copy)]
pub(crate) struct FrameReading {
    pub sample: crate::mission::Sample,
    rx_age_s: Option<f64>,
    osd_age_s: Option<f64>,
    position_age_s: Option<f64>,
    battery_age_s: Option<f64>,
    attitude: Option<(f64, f64)>,
    pub(crate) orientation: Option<cometa_core::visual_watch::Orientation>,
    pub(crate) motion_centered: Option<bool>,
}

/// Recording the source of the observation never changes the controls.
pub(crate) fn motion_centered(s: &Snapshot) -> bool {
    use cometa_core::drivers::crsf::Balance;
    if s.method != "crsf" || s.stage != Stage::Live || s.link_health.is_none() {
        return false;
    }
    if s.dry {
        return matches!(s.fc_mode.as_deref(), Some("STAB*" | "ANGL*"));
    }
    s.crsf_gas.confirmed
        && s.crsf_gas.enabled
        && !s.crsf_gas.holding_cut
        && s.betaflight_mode().is_some_and(|m| m.can_start(true))
        && s.crsf_monitor.settled
        && matches!(s.crsf_monitor.balance, Balance::Measuring | Balance::Level)
}

fn picture_reading(s: &Snapshot, external: bool, lag_s: f64) -> Option<FrameReading> {
    let mut sample = reading(s, external, 0.);
    let crsf = s.method == "crsf";
    let related = s.stage == Stage::Live && (!external || needs_hdmi(s));
    let known_at_frame = |age: Option<f64>| {
        lag_s <= FRAME_SKEW_S
            || age.is_some_and(|age| age.is_finite() && age + FRAME_SKEW_S >= lag_s)
    };
    let mavlink = s.method == "mavlink";
    let osd_known = known_at_frame(s.osd_age_s);
    // The Neo carries GPS with its OSD. CRSF has separate sensors.
    let fix_known = known_at_frame(s.gps_age_s.or(if crsf { None } else { s.osd_age_s }));
    if !fix_known || (mavlink && !osd_known) {
        sample.gps = None;
        sample.sats = None;
    }
    if !known_at_frame(s.battery_age_s) {
        sample.battery = None;
        sample.batt_mv = None;
    }
    if !osd_known {
        sample.altitude = None;
        sample.altitude_ref = AltitudeReference::Unknown;
    }
    if !(if crsf { fix_known } else { osd_known }) {
        sample.yaw = None;
        sample.speed = None;
    }
    let rx_age_s = s
        .link_age_s
        .filter(|_| sample.link_age_ms.is_some() && known_at_frame(s.link_age_s));
    let position_age_s = s.osd_age_s.filter(|_| mavlink && related && osd_known);
    let battery_age_s = s
        .battery_age_s
        .filter(|_| related && known_at_frame(s.battery_age_s));
    let osd_age_s = s
        .osd_age_s
        .filter(|_| !crsf && !mavlink && sample.link_age_ms.is_some() && osd_known);
    let attitude = s
        .osd
        .as_ref()
        .filter(|_| {
            related
                && osd_known
                && !sample.stale()
                && (!(crsf || mavlink)
                    || s.osd_age_s
                        .is_some_and(|age| current_measurement(Some(age))))
        })
        .map(|o| (o.roll, o.pitch))
        .filter(|(roll, pitch)| roll.is_finite() && pitch.is_finite());
    sample.link_age_ms = rx_age_s
        .into_iter()
        .chain(osd_age_s)
        .reduce(f64::max)
        .map(|age| age * 1000.);
    if lag_s > FRAME_SKEW_S && sample == crate::mission::Sample::default() && attitude.is_none() {
        return None;
    }
    let orientation = (crsf && external && rx_age_s.is_some())
        .then(|| {
            let (roll, pitch) = attitude?;
            let yaw = s.osd.as_ref()?.yaw;
            let age_s = s.osd_age_s?;
            if !yaw.is_finite() || !(0.0..=1.0).contains(&age_s) || s.crsf_attitude_seq == 0 {
                return None;
            }
            Some(cometa_core::visual_watch::Orientation {
                angles: [roll, pitch, yaw],
                seq: s.crsf_attitude_seq,
                age_s: (age_s - lag_s).max(0.0),
            })
        })
        .flatten();
    Some(FrameReading {
        sample,
        rx_age_s,
        osd_age_s,
        position_age_s,
        battery_age_s,
        attitude,
        orientation,
        motion_centered: orientation.map(|_| motion_centered(s)),
    })
}

pub(crate) fn frame_reading(app: &CometaApp, received: Instant) -> Option<FrameReading> {
    if !current_measurement(Some(received.elapsed().as_secs_f64())) {
        return None;
    }
    let observed = app.snapshot_at.unwrap_or_else(Instant::now);
    if received > observed {
        // A stall can also happen between polling the sensors and picking
        // up a newer frame. Advance each known age without mutating the UI.
        let elapsed = received.duration_since(observed).as_secs_f64();
        if !current_measurement(Some(elapsed)) {
            return None;
        }
        let mut s = app.snapshot.clone();
        for age in [
            &mut s.link_age_s,
            &mut s.osd_age_s,
            &mut s.gps_age_s,
            &mut s.battery_age_s,
        ]
        .into_iter()
        .flatten()
        {
            *age += elapsed;
        }
        return picture_reading(&s, app.recorded_external(), 0.);
    }
    picture_reading(
        &app.snapshot,
        app.recorded_external(),
        observed.saturating_duration_since(received).as_secs_f64(),
    )
}
struct Pair {
    frame: Arc<RgbFrame>,
    data: Sample,
    /// A signal gap writes a timeline-only row; no stale video frame is appended.
    gap_ms: Option<u64>,
    /// Slots charged to `pending` for this queue entry.
    cost: usize,
}
// One queued image of more than 3 MiB costs two slots, so the encoder
// still holds at most four of them. Small frames can absorb a longer burst.
fn slots(frame: &RgbFrame) -> usize {
    if frame.rgb.held() <= 3 * 1024 * 1024 {
        1
    } else {
        2
    }
}

type Outcome = Result<(PathBuf, u64), String>;
/// The one failure that keeps a finished recording.
pub const RESIZED: &str =
    "La grabación se ha cortado al cambiar la resolución · Lo anterior está guardado";
struct NetworkPair {
    // The session can release a stopped worker before the UI reads its final losses.
    worker: Arc<VideoWorker>,
    source: &'static str,
    journal_id: Option<String>,
    max_age: Duration,
}

/// One UTC anchor per active session. System clock adjustments after that
/// anchor must not shift the journal relative to either MP4 track.
#[derive(Clone, Copy)]
pub(crate) struct SessionClock {
    origin: Instant,
    unix_ms: i64,
}

impl Default for SessionClock {
    fn default() -> Self {
        Self {
            origin: Instant::now(),
            unix_ms: chrono::Utc::now().timestamp_millis(),
        }
    }
}

impl SessionClock {
    pub(crate) fn at(self, instant: Instant) -> i64 {
        // A pending picture may predate the first journal tick.
        if instant < self.origin {
            // Floor signed time on both sides. Truncating a negative offset
            // towards zero shortens intervals crossing the anchor by 1 ms.
            self.unix_ms
                - self
                    .origin
                    .duration_since(instant)
                    .as_nanos()
                    .div_ceil(1_000_000) as i64
        } else {
            self.unix_ms + instant.duration_since(self.origin).as_millis() as i64
        }
    }
}

#[derive(Default)]
pub struct Recorder {
    clock: SessionClock,
    network: Option<NetworkPair>,
    // Only the native stream we started alongside this pair can be stopped with it.
    pub native: Option<PathBuf>,
    tx: Option<mpsc::SyncSender<Pair>>,
    worker: Option<thread::JoinHandle<Outcome>>,
    pending: Arc<AtomicUsize>,
    epoch: Option<Instant>,
    pts: i64,
    lost: u64,
    last_hdmi: Option<Instant>,
    last_hdmi_pts: Option<i64>,
    /// Enabled only while a real capture source is open; a delayed-frame test
    /// without a capture device keeps its original timeline.
    capture_gaps: bool,
    /// First source written into the open file. A later picture from the other
    /// camera is dropped instead of mixed into the same clip.
    bound: Option<String>,
}

/// Recording cap for the external capture path. Network REC keeps its existing cadence.
const HDMI_MIN_FRAME_MS: u64 = 33;
/// A short signal dropout keeps the MP4 open; metadata records the hole.
const HDMI_GAP_MS: u64 = 500;
impl Recorder {
    pub fn active(&self) -> bool {
        self.tx.is_some()
    }
    pub fn clock(&self) -> Option<SessionClock> {
        self.active().then_some(self.clock)
    }

    pub fn start(
        &mut self,
        root: PathBuf,
        journal_clock: Option<SessionClock>,
    ) -> Result<(), String> {
        if self.worker.is_some() {
            return Err("Aún se está guardando la grabación anterior".into());
        }
        let (tx, rx) = mpsc::sync_channel::<Pair>(PAIR_FRAME_LIMIT);
        let pending = self.pending.clone();
        let frames = rx.into_iter().inspect(move |pair| {
            pending.fetch_sub(pair.cost, Ordering::Relaxed);
        });
        self.worker = Some(
            thread::Builder::new()
                .name("cometa-video-pair".into())
                .spawn(move || encode(root, frames).map_err(|e| e.to_string()))
                .map_err(|e| e.to_string())?,
        );
        self.begin(tx, journal_clock.unwrap_or_default());
        Ok(())
    }

    fn begin(&mut self, tx: mpsc::SyncSender<Pair>, clock: SessionClock) {
        self.clock = clock;
        self.pending.store(0, Ordering::Relaxed);
        self.epoch = None;
        self.pts = -1;
        self.lost = 0;
        self.last_hdmi = None;
        self.last_hdmi_pts = None;
        self.capture_gaps = false;
        self.bound = None;
        self.tx = Some(tx);
    }

    pub(crate) fn bound_source(&self) -> Option<&str> {
        self.bound.as_deref()
    }
    pub fn buffer_network(
        &mut self,
        worker: &Arc<VideoWorker>,
        test: bool,
        journal_id: Option<String>,
        max_age: Duration,
    ) {
        if !self.active() || self.network.is_some() {
            return;
        }
        worker.set_pair_buffering(true);
        self.network = Some(NetworkPair {
            worker: worker.clone(),
            source: if test { "TEST" } else { "LIVE" },
            journal_id,
            max_age,
        });
    }

    pub fn network_worker(&self) -> Option<&Arc<VideoWorker>> {
        self.network.as_ref().map(|net| &net.worker)
    }

    /// Keep the presentation path latest-only. Never feed an earlier frame
    /// into detection, photos or the live telemetry overlay.
    pub fn take_frame(
        &mut self,
        worker: &Arc<VideoWorker>,
        max_age: Duration,
    ) -> Option<(RgbFrame, Instant)> {
        let Some(active) = self.network_worker() else {
            return worker.take_recent_frame(max_age);
        };
        if !Arc::ptr_eq(active, worker) {
            return None;
        }
        let batch = worker.take_recent_for_pair(max_age)?;
        self.recover(batch.earlier, batch.dropped);
        Some(batch.latest)
    }

    fn recover(&mut self, frames: Vec<(RgbFrame, Instant)>, dropped: u64) {
        self.lost = self.lost.saturating_add(dropped);
        for (frame, at) in frames {
            let Some(net) = &self.network else { return };
            let data = Sample {
                recovered_without_snapshot: true,
                journal_id: net.journal_id.clone(),
                source: net.source,
                ..Default::default()
            };
            self.submit(Arc::new(frame), data, at);
        }
    }

    pub fn stop(&mut self) {
        if let Some(net) = &self.network {
            let (frames, dropped) = net.worker.finish_pair_buffering(net.max_age);
            self.recover(frames, dropped);
            self.network = None;
        }
        self.tx = None;
    }
    pub fn poll(&mut self) -> Option<Outcome> {
        if !self.worker.as_ref()?.is_finished() {
            return None;
        }
        self.stop();
        let result = self
            .worker
            .take()?
            .join()
            .unwrap_or_else(|_| Err("the encoder thread has panicked".into()));
        Some(result.map(|(path, _)| (path, self.lost)))
    }
    pub fn close(&mut self) {
        self.stop();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
    fn submit(&mut self, frame: Arc<RgbFrame>, mut data: Sample, now: Instant) {
        let Some(tx) = &self.tx else { return };
        if !data.source.is_empty() {
            if self
                .bound
                .as_deref()
                .is_some_and(|bound| bound != data.source)
            {
                self.lost = self.lost.saturating_add(1);
                cometa_core::logbuf::info("record", "dropped frame from a different source");
                return;
            }
            if self.bound.is_none() {
                self.bound = Some(data.source.to_string());
            }
        }
        let hdmi = data.source == "HDMI" && self.capture_gaps;
        if hdmi
            && self.last_hdmi.is_some_and(|last| {
                now.saturating_duration_since(last) < Duration::from_millis(HDMI_MIN_FRAME_MS)
            })
        {
            return;
        }
        let base = *self.epoch.get_or_insert(now);
        data.received_unix_ms = self.clock.at(now);
        self.pts = (data.received_unix_ms - self.clock.at(base)).max(self.pts + 1);
        data.pts_ms = self.pts;
        data.dropped_pairs = self.lost;
        let gap_ms = hdmi
            .then(|| {
                self.last_hdmi
                    .map(|last| now.saturating_duration_since(last))
            })
            .flatten()
            .filter(|gap| gap.as_millis() as u64 >= HDMI_GAP_MS)
            .map(|gap| gap.as_millis() as u64);
        if let (Some(gap_ms), Some(previous_pts)) = (gap_ms, self.last_hdmi_pts) {
            // A metadata-only row between two real frames marks the hole. The
            // encoder never appends the previous picture again.
            let gap_pts = previous_pts + (self.pts - previous_pts) / 2;
            let gap = Sample {
                pts_ms: gap_pts,
                received_unix_ms: self.clock.at(now),
                dropped_pairs: self.lost,
                source: "HDMI",
                ..Default::default()
            };
            let cost = 1;
            let previous = self.pending.fetch_add(cost, Ordering::Relaxed);
            if previous + cost > PAIR_FRAME_LIMIT
                || tx
                    .try_send(Pair {
                        frame: Arc::clone(&frame),
                        data: gap,
                        gap_ms: Some(gap_ms),
                        cost,
                    })
                    .is_err()
            {
                self.pending.fetch_sub(cost, Ordering::Relaxed);
                self.lost = self.lost.saturating_add(1);
            }
        }
        let cost = slots(&frame);
        let previous = self.pending.fetch_add(cost, Ordering::Relaxed);
        if previous + cost > PAIR_FRAME_LIMIT
            || tx
                .try_send(Pair {
                    frame,
                    data,
                    gap_ms: None,
                    cost,
                })
                .is_err()
        {
            self.pending.fetch_sub(cost, Ordering::Relaxed);
            self.lost = self.lost.saturating_add(1);
        } else if hdmi {
            self.last_hdmi = Some(now);
            self.last_hdmi_pts = Some(self.pts);
        }
    }
}
impl Drop for Recorder {
    fn drop(&mut self) {
        self.close();
    }
}

pub fn capture(app: &mut CometaApp, now: Instant, reading: Option<FrameReading>) {
    if !app.recorder.active() {
        return;
    }
    app.recorder.capture_gaps = app.capture.is_some();
    let Some(f) = app.last_rgb.clone() else {
        return;
    };
    let source = app.recorded_label();
    let Some(frame) = reading else {
        app.recorder.submit(
            f,
            Sample {
                recovered_without_snapshot: true,
                journal_id: app.journal.live.as_ref().map(|m| m.id.clone()),
                source,
                ..Default::default()
            },
            now,
        );
        return;
    };
    let reading = frame.sample;
    let mut data = Sample {
        recovered_without_snapshot: false,
        pts_ms: 0,
        received_unix_ms: 0, // filled from the recording clock on submission
        journal_id: app.journal.live.as_ref().map(|m| m.id.clone()),
        sats: reading.sats,
        dropped_pairs: 0,
        source,
        heading_deg: reading.yaw,
        attitude_yaw_deg: frame.orientation.map(|o| o.angles[2]),
        attitude_age_s: frame.orientation.map(|o| o.age_s),
        attitude_seq: frame.orientation.map(|o| o.seq),
        motion_centered: frame.motion_centered,
        speed_ms: reading.speed,
        altitude_m: reading.altitude,
        altitude_ref: if reading.altitude.is_some() {
            reading.altitude_ref
        } else {
            AltitudeReference::Unknown
        },
        battery: reading.battery.map(|b| b as u8),
        roll: frame.attitude.map(|a| a.0),
        pitch: frame.attitude.map(|a| a.1),
        gps_lat_lon: reading.gps,
        rx_age_s: frame.rx_age_s,
        osd_age_s: frame.osd_age_s,
        position_age_s: frame.position_age_s,
        battery_age_s: frame.battery_age_s,
        batt_mv: reading.batt_mv,
        marks: vec![],
        models: vec![],
        vision_age_ms: None,
        layout: app.layout.current(),
        hud: app.settings.hud,
        fps: app.fps,
    };
    if app.settings.detect {
        data.models = crate::models::active(app);
        if let Some(res) = app
            .detection
            .as_ref()
            .and_then(|d| d.latest_result())
            .filter(|r| {
                r.sampled_at.elapsed().as_millis() <= 500
                    && r.sampled_at.saturating_duration_since(now).as_secs_f64() <= FRAME_SKEW_S
                    && (r.w, r.h) == (f.width, f.height)
            })
        {
            let names = cometa_core::detect::DetectorClasses::shared();
            data.vision_age_ms = Some(res.sampled_at.elapsed().as_millis());
            for (i, b) in res.boxes.iter().enumerate() {
                let Some(name) = names.get(b[5] as usize) else {
                    continue;
                };
                if app.settings.detect_mode.shows(name) {
                    data.marks.push(Mark {
                        label: name.clone(),
                        xyxy: [b[0], b[1], b[2], b[3]],
                        confidence: b[4],
                        confirmed: res.confirmed.contains(&i),
                    });
                }
            }
        }
    }
    app.recorder.submit(f, data, now);
}
fn encode(
    root: PathBuf,
    frames: impl IntoIterator<Item = Pair>,
) -> Result<(PathBuf, u64), Box<dyn std::error::Error>> {
    let mut rx = frames.into_iter();
    let first = rx.next().ok_or("no llegó ninguna imagen")?;
    let (w, h) = (first.frame.width, first.frame.height);
    let name = chrono::Local::now()
        .format("video-%Y%m%d-%H%M%S-%3f")
        .to_string();
    std::fs::create_dir_all(&root)?;
    // History reads .partial recordings directly. Only finalize the folder
    // this encoder created, never a recovered or concurrently written clip.
    let dir = root.join(format!("{name}.partial"));
    std::fs::create_dir(&dir)?;
    let mut plain = Writer::new(&dir.join("clean.mp4"), w, h)?;
    let mut hud = Writer::new(&dir.join("hud.mp4"), w, h)?;
    let mut meta = std::io::BufWriter::new(std::fs::File::create(dir.join("timeline.jsonl"))?);
    let font = FontRef::try_from_slice(include_bytes!("../assets/fonts/GeistMono-SemiBold.ttf"))?;
    let mut pixels = Vec::new();
    let mut changed = false;
    let mut dropped = 0;
    for Pair {
        frame,
        data,
        gap_ms,
        ..
    } in std::iter::once(first).chain(rx)
    {
        if let Some(gap_ms) = gap_ms {
            let mut row = serde_json::to_value(&data)?;
            if let Some(obj) = row.as_object_mut() {
                obj.insert("kind".into(), "gap".into());
                obj.insert("gap_ms".into(), gap_ms.into());
            }
            serde_json::to_writer(&mut meta, &row)?;
            meta.write_all(b"\n")?;
            continue;
        }
        if (w, h) != (frame.width, frame.height) {
            changed = true;
            break;
        }
        plain.append(&frame.rgb, data.pts_ms)?;
        pixels.clone_from(&frame.rgb);
        Painter {
            pixels: &mut pixels,
            w: w as i32,
            h: h as i32,
            font: &font,
        }
        .draw(&data);
        hud.append(&pixels, data.pts_ms)?;
        serde_json::to_writer(&mut meta, &data)?;
        meta.write_all(b"\n")?;
        dropped = data.dropped_pairs;
    }
    plain.finish()?;
    hud.finish()?;
    meta.flush()?;
    drop(meta);
    let target = root.join(name);
    // The antivirus or the file indexer may hold the new files for a moment.
    cometa_core::update::rename_retry(&dir, &target)?;
    if changed {
        return Err(RESIZED.into());
    }
    Ok((target, dropped))
}

struct Painter<'a> {
    pixels: &'a mut [u8],
    w: i32,
    h: i32,
    font: &'a FontRef<'static>,
}
// The same tokens as `ui/src/app.css`.
const MINT: [u8; 3] = [0x8f, 0xe3, 0xb0];
const ICE: [u8; 3] = [0x9c, 0xcb, 0xff];
const TEXT: [u8; 3] = [0xf7, 0xf6, 0xf2];
const INK: [u8; 3] = [0x0b, 0x0b, 0x0b];
impl Painter<'_> {
    fn dot(&mut self, x: i32, y: i32, color: [u8; 3]) {
        if x >= 0 && y >= 0 && x < self.w && y < self.h {
            let i = ((y * self.w + x) * 3) as usize;
            self.pixels[i..i + 3].copy_from_slice(&color);
        }
    }
    fn label(&mut self, x: i32, y: i32, text: &str, color: [u8; 3]) {
        let px = (self.h as f32 / 36.).clamp(12., 32.);
        let font = self.font.as_scaled(px);
        let width = (text.chars().count() as f32 * font.h_advance(font.glyph_id('M'))) as i32;
        // Preserve the outer eight pixels on small captures too. The label
        // backing and 4:2:0 bleed otherwise reach the first block of the image.
        let left = (x - width / 2).clamp(12, (self.w - width - 12).max(12));
        let top = (y - px as i32 / 2).clamp(10, (self.h - px as i32 - 10).max(10));
        for y in top - 2..top + px as i32 + 2 {
            for x in left - 4..left + width + 4 {
                self.dot(x, y, INK);
            }
        }
        let mut cursor = left as f32;
        for c in text.chars() {
            let id = font.glyph_id(c);
            if let Some(shape) = font.outline_glyph(
                id.with_scale_and_position(px, ab_glyph::point(cursor, top as f32 + font.ascent())),
            ) {
                let bb = shape.px_bounds();
                shape.draw(|x, y, v| {
                    self.dot(
                        bb.min.x as i32 + x as i32,
                        bb.min.y as i32 + y as i32,
                        color.map(|n| (n as f32 * v) as u8),
                    )
                });
            }
            cursor += font.h_advance(id);
        }
    }
    fn draw(&mut self, d: &Sample) {
        let w = self.w;
        let h = self.h;
        for mark in &d.marks {
            let color = if mark.confirmed { MINT } else { ICE };
            let [x, y, u, v] = mark.xyxy.map(|n| n as i32);
            for i in x.max(0)..u.min(w) {
                self.dot(i, y, color);
                self.dot(i, v, color);
            }
            for j in y.max(0)..v.min(h) {
                self.dot(x, j, color);
                self.dot(u, j, color);
            }
        }
        // Paint labels after every outline so adjacent boxes don't cross the text.
        let margin = (h / 36).clamp(12, 32);
        for mark in &d.marks {
            let color = if mark.confirmed { MINT } else { ICE };
            let [x, y, u, v] = mark.xyxy.map(|n| n as i32);
            let above = y - margin;
            let label_y = if above < h / 9 && v + margin < h {
                v + margin
            } else {
                above
            };
            self.label(
                x + (u - x) / 2,
                label_y,
                &format!(
                    "{}{} {:.0}%",
                    if mark.confirmed { "+ " } else { "" },
                    mark.label,
                    mark.confidence * 100.
                ),
                color,
            );
        }
        let center = |i| {
            let [x, y] = d.layout.anchor(i);
            ((x * w as f32) as i32, (y * h as f32) as i32)
        };
        if d.hud && d.layout.enabled(HORIZON) {
            if let (Some(roll), Some(pitch)) = (d.roll, d.pitch) {
                let (x, y) = center(HORIZON);
                let (s, c) = (-roll).to_radians().sin_cos();
                let offset = (pitch / 60. * h as f64) as i32;
                for i in -w / 7..=w / 7 {
                    if i.abs() > w / 55 {
                        let a = x + (i as f64 * c) as i32;
                        let b = y + offset + (i as f64 * s) as i32;
                        self.dot(a, b, [0; 3]);
                        self.dot(a, b + 1, MINT);
                    }
                }
            }
        }
        for (i, value) in [
            (HEADING, d.heading_deg.map(|n| format!("HDG {n:03.0}°"))),
            (
                ALT,
                d.altitude_m.map(|n| {
                    if d.altitude_ref == AltitudeReference::Unknown {
                        format!("{n:.1} m")
                    } else {
                        format!("{n:.1} m {}", d.altitude_ref.label_es())
                    }
                }),
            ),
            (SPEED, d.speed_ms.map(|n| format!("{:.1} km/h", n * 3.6))),
            (BATT, d.battery.map(|n| format!("BAT {n}%"))),
            (VIDEO, Some(format!("{h}p  {:.0} fps", d.fps))),
            (
                INFO,
                d.rx_age_s.map(|age| format!("RX {:.0} ms", age * 1000.)),
            ),
        ] {
            if let Some(text) = value.filter(|_| d.hud && d.layout.enabled(i)) {
                let (x, y) = center(i);
                self.label(x, y, &text, MINT);
            }
        }
        self.label(
            w / 11,
            h / 24,
            &format!(
                "{}  {:02}:{:02}",
                d.source,
                d.pts_ms / 60000,
                d.pts_ms / 1000 % 60
            ),
            TEXT,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_centered_snapshot_alone_does_not_authorize_visual_evidence() {
        use cometa_core::drivers::crsf::Balance;
        use cometa_core::link_health::LinkHealth;
        let mut s = cometa_core::demo::demo_snapshot();
        s.method = "crsf".into();
        s.fc_mode = Some("ANGL".into());
        s.dry = false;
        s.link_health = Some(LinkHealth::evaluate(
            Some(0.1),
            None,
            None,
            0,
            0,
            0,
            0,
            0,
            None,
            None,
        ));
        s.crsf_gas.confirmed = true;
        s.crsf_gas.enabled = true;
        s.crsf_monitor.balance = Balance::Measuring;
        assert!(!motion_centered(&s));
        s.crsf_monitor.settled = true;
        assert!(motion_centered(&s));
        s.crsf_monitor.balance = Balance::Left;
        assert!(!motion_centered(&s));
        s.crsf_monitor.balance = Balance::Level;
        s.crsf_gas.holding_cut = true;
        assert!(!motion_centered(&s));
    }

    #[test]
    fn hdmi_preserves_relative_yaw_without_inventing_a_gps_heading() {
        let mut s = cometa_core::demo::demo_snapshot();
        s.method = "crsf".into();
        s.crsf_attitude_seq = 5;
        s.fc_mode = Some("STAB*".into());
        s.dry = true;
        s.gps_age_s = None;
        s.link_age_s = Some(0.11);
        s.osd_age_s = Some(0.1);
        s.osd.as_mut().unwrap().yaw = -35.;
        let frame = picture_reading(&s, true, 0.06).unwrap();
        let imu = frame.orientation.unwrap();
        assert_eq!(imu.seq, 5);
        assert_eq!(imu.angles[2], -35.);
        assert!((imu.age_s - 0.04).abs() < 1e-6);
        assert!(frame.sample.yaw.is_none());
        assert!(picture_reading(&s, false, 0.)
            .unwrap()
            .orientation
            .is_none());
        s.osd_age_s = Some(0.01);
        s.link_age_s = Some(0.31);
        assert!(picture_reading(&s, true, 0.30).is_none_or(|f| f.orientation.is_none()));
        s.osd_age_s = Some(0.08);
        s.osd.as_mut().unwrap().yaw = f64::NAN;
        assert!(picture_reading(&s, true, 0.).unwrap().orientation.is_none());
    }

    #[test]
    fn hdmi_ignores_unrelated_wifi_and_keeps_crsf_sensor_clocks_separate() {
        let mut s = cometa_core::demo::demo_snapshot();
        let hdmi = reading(&s, true, 12.);
        assert_eq!(
            hdmi,
            crate::mission::Sample {
                time: 12.,
                ..Default::default()
            }
        );
        s.method = "crsf".into();
        s.osd_age_s = None; // A GPS update can arrive without attitude.
        s.gps_age_s = Some(0.5);
        s.battery_age_s = Some(1.2);
        let fix_only = reading(&s, true, 12.);
        assert_eq!(
            (fix_only.gps, fix_only.sats),
            (Some(cometa_core::demo::START), Some(14))
        );
        assert!(fix_only.battery.is_none() && fix_only.batt_mv.is_none());
        assert!(fix_only.yaw.is_some() && fix_only.altitude.is_none());
        s.osd_age_s = Some(0.025);
        s.battery_age_s = Some(0.6);
        s.gps_age_s = Some(1.01);
        let other = reading(&s, true, 13.);
        assert!(other.gps.is_none() && other.sats.is_none());
        assert_eq!((other.battery, other.yaw), (Some(100.), None));
    }

    #[test]
    fn a_mavlink_flight_filmed_over_hdmi_keeps_its_readings() {
        let mut s = cometa_core::demo::demo_snapshot();
        s.method = "mavlink".into();
        let alone = reading(&s, false, 12.);
        assert!(alone.gps.is_some() && alone.altitude.is_some() && alone.battery.is_some());
        assert_eq!(reading(&s, true, 12.), alone);
        assert!(picture_reading(&s, true, 0.).unwrap().attitude.is_some());
        // Position without attitude: no horizon rather than a level one.
        s.osd.as_mut().unwrap().roll = f64::NAN;
        assert_eq!(picture_reading(&s, true, 0.).unwrap().attitude, None);
    }

    #[test]
    fn delayed_frame_uses_only_sensors_known_when_it_arrived() {
        let mut s = cometa_core::demo::demo_snapshot();
        s.method = "crsf".into();
        s.link_age_s = Some(0.01);
        s.gps_age_s = Some(0.85);
        s.osd_age_s = Some(0.02);
        s.battery_age_s = Some(0.02);
        let gps_only = picture_reading(&s, true, 0.8).unwrap();
        assert_eq!(gps_only.sample.gps, Some(cometa_core::demo::START));
        assert_eq!(gps_only.sample.sats, Some(14));
        assert_eq!(gps_only.sample.battery, None);
        assert_eq!(gps_only.attitude, None);
        assert_eq!(gps_only.rx_age_s, None);

        s.gps_age_s = Some(0.);
        s.osd_age_s = Some(0.85);
        s.battery_age_s = Some(0.82);
        let other = picture_reading(&s, true, 0.8).unwrap();
        assert_eq!(other.sample.gps, None);
        assert_eq!(other.sample.sats, None);
        assert_eq!(other.sample.battery, Some(100.));
        assert!(other.attitude.is_some());

        let boundary = |lag| picture_reading(&s, true, lag).unwrap().sample.gps;
        assert!(boundary(FRAME_SKEW_S).is_some());
        assert_eq!(boundary(FRAME_SKEW_S.next_up()), None);
    }

    #[test]
    fn an_open_file_keeps_one_source_and_repeats() {
        let once = || {
            let mut rec = Recorder::default();
            let (tx, rx) = mpsc::sync_channel(4);
            rec.begin(tx, SessionClock::default());
            let frame = Arc::new(cometa_core::demo::gradient_frame(8, 8));
            let now = Instant::now();
            rec.submit(
                frame.clone(),
                Sample {
                    source: "LIVE",
                    ..Default::default()
                },
                now,
            );
            rec.submit(
                frame,
                Sample {
                    source: "HDMI",
                    ..Default::default()
                },
                now,
            );
            assert_eq!(rec.bound_source(), Some("LIVE"));
            assert_eq!(rec.lost, 1);
            assert_eq!(rx.recv().unwrap().data.source, "LIVE");
            assert!(rx.try_recv().is_err());
        };
        once();
        once();
    }

    #[test]
    fn recorder_keeps_one_utc_anchor_across_delays_and_clock_corrections() {
        let origin = Instant::now();
        let unix_ms = 1_791_794_520_000;
        let clock = SessionClock { origin, unix_ms };
        let mut rec = Recorder::default();
        let (tx, rx) = mpsc::sync_channel(4);
        rec.begin(tx, clock);
        let first = origin - Duration::from_micros(80_250);
        let frame = Arc::new(cometa_core::demo::gradient_frame(32, 24));
        for (elapsed, wall_shift) in [(0, 0), (80, 60_000), (800, -60_000), (6_200, 0)] {
            let at = first + Duration::from_millis(elapsed);
            rec.submit(
                frame.clone(),
                Sample {
                    received_unix_ms: clock.at(at) + wall_shift,
                    ..Default::default()
                },
                at,
            );
            let row = rx.recv().unwrap().data;
            assert_eq!(row.pts_ms, elapsed as i64);
            assert_eq!(row.received_unix_ms, unix_ms - 81 + elapsed as i64);
        }
    }

    #[test]
    fn mavlink_position_gaps_do_not_age_the_link_or_hide_a_fresh_pack() {
        let mut s = cometa_core::demo::demo_snapshot();
        s.method = "mavlink".into();
        s.link_age_s = Some(0.01);
        s.battery_age_s = Some(0.01);
        s.osd_age_s = Some(5.);
        s.gps_age_s = Some(0.);
        let frame = picture_reading(&s, false, 0.).unwrap();
        assert_eq!(frame.position_age_s, Some(5.));
        assert!(frame.osd_age_s.is_none() && frame.attitude.is_none());
        let sample = frame.sample;
        assert_eq!(sample.link_age_ms, Some(10.));
        assert_eq!(sample.batt_mv, Some(7650.));
        assert!(
            sample.battery.is_some()
                && sample.gps.is_none()
                && sample.altitude.is_none()
                && sample.speed.is_none()
        );
        s.osd_age_s = Some(0.01);
        s.battery_age_s = Some(3.);
        let sample = reading(&s, false, 0.);
        assert!(sample.altitude.is_some() && sample.batt_mv.is_none());
        s.battery_age_s = Some(0.01);
        s.link_age_s = Some(3.);
        assert!(reading(&s, false, 0.).battery.is_none());
    }

    #[test]
    fn recording_expires_on_either_clock_only_after_the_boundary() {
        for (link, osd) in [(1.0, 0.02), (0.02, 1.0), (1.001, 0.02), (0.02, 1.001)] {
            let mut s = cometa_core::demo::demo_snapshot();
            s.link_age_s = Some(link);
            s.osd_age_s = Some(osd);
            let sample = reading(&s, false, 0.);
            assert_eq!(sample.link_age_ms, Some(link.max(osd) * 1000.));
            let current = link.max(osd) <= 1.;
            assert_eq!(sample.altitude.is_some(), current);
            assert_eq!(sample.battery.is_some(), current);
            assert_eq!(sample.gps.is_some(), current);
        }
    }
    #[test]
    fn no_fix_from_a_lonely_coordinate() {
        let mut s = cometa_core::demo::demo_snapshot();
        s.stage = Stage::Live;
        let o = s.osd.as_mut().unwrap();
        o.lon = 0.;
        o.lat = 43.;
        o.gps_used = true;
        o.sats = 6;
        assert_eq!(fix(&s), Some([43., 0.]));
        s.osd.as_mut().unwrap().sats = 0;
        assert_eq!(fix(&s), None);
    }
    #[test]
    fn recovered_frames_share_the_clock_but_never_borrow_a_snapshot() {
        let (tx, rx) = mpsc::sync_channel(3);
        let mut rec = Recorder::default();
        rec.begin(tx, SessionClock::default());
        let worker = Arc::new(VideoWorker::new(|_| unreachable!(), 2));
        rec.buffer_network(&worker, true, Some("flight".into()), Duration::from_secs(1));
        let base = Instant::now() - Duration::from_millis(300);
        let frame = || cometa_core::demo::gradient_frame(32, 24);
        rec.recover(
            vec![(frame(), base), (frame(), base + Duration::from_millis(50))],
            2,
        );
        rec.submit(
            Arc::new(frame()),
            Sample {
                battery: Some(81),
                ..Default::default()
            },
            base + Duration::from_millis(100),
        );
        // A full encoder queue must never block the caller.
        rec.recover(vec![(frame(), base + Duration::from_millis(150))], 0);
        rec.stop();
        assert!(rec.network.is_none() && !rec.active());
        assert_eq!(rec.lost, 3);
        let rows: Vec<_> = rx.into_iter().map(|p| p.data).collect();
        assert_eq!(
            rows.iter().map(|r| r.pts_ms).collect::<Vec<_>>(),
            [0, 50, 100]
        );
        for row in &rows[..2] {
            assert!(row.recovered_without_snapshot && !row.hud);
            assert!(row.gps_lat_lon.is_none() && row.battery.is_none() && row.marks.is_empty());
            assert_eq!(row.source, "TEST");
            assert_eq!(row.journal_id.as_deref(), Some("flight"));
            assert_eq!(row.dropped_pairs, 2);
        }
        assert!(!rows[2].recovered_without_snapshot);
        assert_eq!(rows[2].battery, Some(81));
    }

    #[test]
    fn small_frame_bursts_can_use_eight_slots_but_large_frames_stay_at_four() {
        for (capacity, count) in [(3 * 1024 * 1024, 8), (3 * 1024 * 1024 + 1, 4)] {
            let frame = Arc::new(RgbFrame {
                width: 1,
                height: 1,
                rgb: Vec::with_capacity(capacity).into(),
            });
            let (tx, rx) = mpsc::sync_channel(8);
            let mut recorder = Recorder::default();
            recorder.begin(tx, SessionClock::default());
            for _ in 0..10 {
                recorder.submit(frame.clone(), Sample::default(), Instant::now());
            }
            recorder.stop();
            assert_eq!(recorder.lost, 10 - count);
            assert_eq!(rx.into_iter().count(), count as usize);
        }
    }

    fn test_pairs() -> mpsc::Receiver<Pair> {
        let (tx, rx) = mpsc::channel();
        let f = Arc::new(cometa_core::demo::gradient_frame(640, 360));
        for n in 0..24 {
            let data = Sample {
                recovered_without_snapshot: false,
                pts_ms: n * 40 + if n > 10 { 50 } else { 0 },
                received_unix_ms: 1_791_794_520_000 + n * 40 + if n > 10 { 50 } else { 0 },
                journal_id: None,
                sats: None,
                dropped_pairs: 0,
                source: "TEST",
                battery: Some(73),
                heading_deg: Some(53.),
                attitude_yaw_deg: None,
                attitude_age_s: None,
                attitude_seq: None,
                motion_centered: None,
                altitude_m: Some(10.),
                altitude_ref: AltitudeReference::Unknown,
                speed_ms: Some(4.),
                roll: Some(4.),
                pitch: Some(0.),
                gps_lat_lon: None,
                rx_age_s: Some(0.078),
                osd_age_s: Some(0.078),
                position_age_s: None,
                battery_age_s: None,
                batt_mv: None,
                vision_age_ms: Some(67),
                models: vec!["test".into()],
                marks: vec![Mark {
                    label: "copa".into(),
                    xyxy: [180., 90., 350., 170.],
                    confidence: 0.83,
                    confirmed: true,
                }],
                layout: Layout::default(),
                hud: true,
                fps: 25.,
            };
            tx.send(Pair {
                frame: f.clone(),
                data,
                gap_ms: None,
                cost: slots(&f),
            })
            .unwrap();
        }
        rx
    }
    #[test]
    fn starting_a_recording_preserves_other_partial_folders_and_files() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let (first, _) = encode(root.to_owned(), test_pairs()).unwrap();
        let partial = root.join("video-20261012-090115-000.partial");
        std::fs::rename(first, &partial).unwrap();
        let file = root.join("video-notes.partial");
        std::fs::write(&file, "keep").unwrap();

        let (next, _) = encode(root.to_owned(), test_pairs()).unwrap();
        assert!(next.join("clean.mp4").is_file());
        assert!(partial.join("clean.mp4").is_file());
        assert_eq!(std::fs::read_to_string(file).unwrap(), "keep");
        let mut archive = crate::mission::history(root);
        assert_eq!(archive.len(), 2);
        for session in &mut archive {
            session.attach(root);
            let (clip, track) = session.clip_at(0., false).unwrap();
            assert_eq!(clip.partial, track.path.starts_with(&partial));
        }
    }
    #[test]
    fn mp4_tracks_share_a_single_clock_and_metadata() {
        let dir = std::env::var_os("COMETA_PAIR_TEST").map(PathBuf::from);
        let root = dir.clone().unwrap_or_else(|| {
            std::env::temp_dir().join(format!("cometa-pair-{}", std::process::id()))
        });
        let (path, _) = encode(root.clone(), test_pairs()).unwrap();
        let lines = std::fs::read_to_string(path.join("timeline.jsonl")).unwrap();
        assert_eq!(lines.lines().count(), 24);
        assert!(lines.contains("\"pts_ms\":970"));
        assert_ne!(
            std::fs::read(path.join("clean.mp4")).unwrap(),
            std::fs::read(path.join("hud.mp4")).unwrap()
        );
        if dir.is_none() {
            std::fs::remove_dir_all(root).unwrap();
        }
    }

    #[test]
    fn hdmi_recording_caps_at_30_fps_and_marks_a_short_gap() {
        let origin = Instant::now();
        let frame = Arc::new(cometa_core::demo::gradient_frame(32, 24));
        let (tx, rx) = mpsc::sync_channel(8);
        let mut rec = Recorder::default();
        rec.begin(tx, SessionClock::default());
        rec.capture_gaps = true;
        let sample = || Sample {
            source: "HDMI",
            ..Default::default()
        };
        for ms in [0u64, 10, 40, 440, 444] {
            rec.submit(frame.clone(), sample(), origin + Duration::from_millis(ms));
        }
        // 10 ms is below the 30 fps cap; 444 ms is below the 500 ms gap mark.
        drop(rec.tx.take());
        let rows: Vec<_> = rx.into_iter().collect();
        assert_eq!(
            rows.iter().map(|p| p.data.pts_ms).collect::<Vec<_>>(),
            [0, 40, 440]
        );
        assert!(rows.iter().all(|p| p.gap_ms.is_none()));

        let (tx, rx) = mpsc::sync_channel(8);
        let mut rec = Recorder::default();
        rec.begin(tx, SessionClock::default());
        rec.capture_gaps = true;
        rec.submit(frame.clone(), sample(), origin);
        rec.submit(frame, sample(), origin + Duration::from_millis(2_000));
        drop(rec.tx.take());
        let rows: Vec<_> = rx.into_iter().collect();
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].gap_ms, None);
        assert_eq!(rows[1].gap_ms, Some(2_000));
        assert_eq!(rows[1].data.source, "HDMI");
        assert!(rows[1].data.pts_ms > rows[0].data.pts_ms);
        assert!(rows[1].data.pts_ms < rows[2].data.pts_ms);
        assert_eq!(rows[2].gap_ms, None);
    }

    #[test]
    fn gap_metadata_row_keeps_the_mp4_playable_without_stale_frames() {
        let dir = tempfile::tempdir().unwrap();
        let frame = Arc::new(cometa_core::demo::gradient_frame(640, 360));
        let base = 1_791_794_520_000i64;
        let pair = |pts: i64, gap_ms: Option<u64>| Pair {
            frame: frame.clone(),
            data: Sample {
                pts_ms: pts,
                received_unix_ms: base + pts,
                source: "HDMI",
                fps: 30.,
                ..Default::default()
            },
            gap_ms,
            cost: slots(&frame),
        };
        let (tx, rx) = mpsc::channel();
        tx.send(pair(0, None)).unwrap();
        tx.send(pair(1_000, Some(2_000))).unwrap();
        tx.send(pair(2_000, None)).unwrap();
        drop(tx);
        let (path, _) = encode(dir.path().to_owned(), rx).unwrap();
        let lines = std::fs::read_to_string(path.join("timeline.jsonl")).unwrap();
        let rows: Vec<serde_json::Value> = lines
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[1]["kind"], "gap");
        assert_eq!(rows[1]["gap_ms"], 2_000);
        assert_eq!(
            cometa_core::mp4_reader::probe_duration_s(&path.join("clean.mp4")).unwrap(),
            cometa_core::mp4_reader::probe_duration_s(&path.join("hud.mp4")).unwrap()
        );
        let mut archive = crate::mission::history(dir.path());
        assert_eq!(archive.len(), 1);
        archive[0].attach(dir.path());
        assert_eq!(archive[0].videos.len(), 1);
    }

    #[test]
    fn low_space_threshold_is_1_9_gb() {
        assert!(!low_space_bytes(None));
        assert!(low_space_bytes(Some(0)));
        assert!(low_space_bytes(Some(LOW_SPACE_BYTES - 1)));
        assert!(!low_space_bytes(Some(LOW_SPACE_BYTES)));
    }

    #[test]
    fn hdmi_gap_1080p_sized_frame_releases_pending_slots_without_underflow() {
        let dir = tempfile::tempdir().unwrap();
        let origin = Instant::now();
        let mut rgb = vec![0u8; 8 * 8 * 3];
        rgb.reserve(3 * 1024 * 1024 + 1_000);
        let big = Arc::new(RgbFrame {
            width: 8,
            height: 8,
            rgb: rgb.into(),
        });
        assert_eq!(slots(&big), 2);
        let sample = || Sample {
            source: "HDMI",
            ..Default::default()
        };
        let mut rec = Recorder::default();
        rec.start(dir.path().to_path_buf(), None).unwrap();
        rec.capture_gaps = true;
        rec.submit(big.clone(), sample(), origin);
        rec.submit(big, sample(), origin + Duration::from_millis(1_000));
        rec.stop();
        let deadline = Instant::now() + Duration::from_secs(10);
        let (path, _) = loop {
            if let Some(result) = rec.poll() {
                break result.unwrap();
            }
            assert!(Instant::now() < deadline, "el codificador no terminó");
            std::thread::sleep(Duration::from_millis(10));
        };
        assert_eq!(rec.pending.load(Ordering::Relaxed), 0);
        let lines = std::fs::read_to_string(path.join("timeline.jsonl")).unwrap();
        let rows: Vec<serde_json::Value> = lines
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[1]["kind"], "gap");
        assert_eq!(rows[1]["gap_ms"], 1_000);
    }
}
