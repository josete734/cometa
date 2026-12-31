//! Local mission review. The only clock is the elapsed time shared with Charts.
//! One worker holds one decoder. Changing mission, track or clip retires the
//! receiver, so a late reply can never appear in a different session.
use crate::mission::{clock_sum, Mission, Sample, Track};
use cometa_core::mp4_reader::{VideoFrame, VideoReader};
use cometa_core::video::RgbFrame;
use std::{
    path::PathBuf,
    sync::{mpsc, Arc},
    time::Instant,
};

pub(crate) mod clock;
mod review;
pub(crate) use review::{Cause, Review};
mod share;
pub(crate) use share::Export;
mod subtitles;

struct Worker {
    path: PathBuf,
    tx: mpsc::SyncSender<f64>,
    rx: mpsc::Receiver<Result<VideoFrame, String>>,
    pending: Option<f64>,
}

impl Worker {
    fn new(track: &Track) -> Result<Self, String> {
        let path = track.path.clone();
        let track = track.clone();
        let (tx, requests) = mpsc::sync_channel::<f64>(1);
        let (done, rx) = mpsc::sync_channel(1);
        std::thread::Builder::new()
            .name("cometa-player".into())
            .spawn(move || {
                let mut reader = None;
                while let Ok(at) = requests.recv() {
                    let frame = (|| {
                        if reader.is_none() {
                            let changed = "El vídeo ha cambiado. Vuelve a abrir la sesión.";
                            if !track.is_current() {
                                return Err(changed.to_owned());
                            }
                            let opened = VideoReader::open(&track.path)?;
                            if !track.is_current() {
                                return Err(changed.to_owned());
                            }
                            reader = Some(opened);
                        }
                        reader.as_mut().unwrap().frame_at(at)
                    })();
                    if frame.is_err() {
                        reader = None;
                    }
                    if done.send(frame).is_err() {
                        break;
                    }
                }
            })
            .map_err(|_| "No se pudo arrancar el decodificador de vídeo")?;
        Ok(Self {
            path,
            tx,
            rx,
            pending: None,
        })
    }
}

#[derive(Default)]
pub struct MissionPlayer {
    identity: Option<(String, u64)>,
    pub(crate) share: share::Share,
    pub(crate) playing: bool,
    /// Times the recorded speed; zero until chosen.
    pub(crate) speed: f64,
    pub(crate) hud: bool,
    last_tick: Option<Instant>,
    /// Half-open interval on the mission clock, local to this selection.
    pub(crate) repeat: Option<[f64; 2]>,
    worker: Option<Worker>,
    /// The decoded image of the instant shown.
    pub(crate) picture: Option<Arc<RgbFrame>>,
    shown_pts: Option<f64>,
    completed: Option<f64>,
    pub(crate) error: Option<String>,
}

pub(crate) const SPEEDS: [f64; 5] = [0.25, 0.5, 1., 2., 4.];

fn stale_age(s: &Sample) -> Option<f64> {
    s.link_age_ms.filter(|ms| *ms > review::STALE_MS)
}

/// Keep timing markers in the recording, but never render them as measurements.
/// A stale row only supplies the diagnostic, as in the exported subtitles.
fn visible_reading(s: Sample) -> Option<Sample> {
    let empty = Sample {
        time: s.time,
        ..Default::default()
    };
    let s = s.for_review();
    (s != empty).then_some(s)
}

/// A blank frame can only be replaced by an independent observation at the
/// same instant. Subtracting a Unix origin loses a fraction of a microsecond.
fn simultaneous_reading(m: &Mission, elapsed: f64) -> Option<Sample> {
    const EPS: f64 = 0.000_001;
    let at = clock_sum(m.first(), elapsed);
    let i = m.samples.partition_point(|s| s.time < at - EPS);
    m.samples
        .get(i)
        .copied()
        .filter(|s| (s.time - at).abs() <= EPS)
        .and_then(visible_reading)
}

impl MissionPlayer {
    /// What a finished export left: where it was written, or what went wrong.
    pub(crate) fn poll_export(&mut self, revision: u64) -> Option<Result<PathBuf, &'static str>> {
        let same = self.identity.as_ref().is_some_and(|(_, r)| *r == revision);
        self.share.poll(same)
    }

    /// Waits for a write that was already started.
    pub(crate) fn finish_export(&mut self) {
        self.share.finish();
    }

    fn clear(&mut self) {
        self.picture = None;
        self.shown_pts = None;
        self.completed = None;
        self.error = None;
    }
    pub fn suspend(&mut self) {
        self.repeat = None;
        self.playing = false;
        self.last_tick = None;
        self.release_film();
    }
    /// Drops the decoder and its picture; the clock goes on.
    pub(crate) fn release_film(&mut self) {
        self.worker = None;
        self.clear();
    }
    pub(crate) fn select(&mut self, mission: &Mission, revision: u64) {
        if self
            .identity
            .as_ref()
            .is_none_or(|(id, r)| id != &mission.id || *r != revision)
        {
            self.suspend();
            self.identity = Some((mission.id.clone(), revision));
            self.share.reset();
            self.hud = false;
        }
    }
    pub(crate) fn repeat_range(
        &mut self,
        time: &mut f64,
        duration: f64,
        from: f64,
        to: f64,
    ) -> Result<(), String> {
        // Reject malformed or sub-second intervals before changing playback.
        if !(from >= 0. && to <= duration && to - from >= 1. - 1e-9) {
            return Err("range".into());
        }
        self.repeat = Some([from, to]);
        self.seek(time, from);
        self.playing = true;
        Ok(())
    }

    pub(crate) fn advance(&mut self, time: &mut f64, duration: f64) {
        self.advance_at(time, duration, Instant::now());
    }

    fn advance_at(&mut self, time: &mut f64, duration: f64, now: Instant) {
        *time = time.clamp(0., duration);
        if !self.playing {
            self.last_tick = None;
            return;
        }
        let delta = self.last_tick.replace(now).map_or(0., |last| {
            now.saturating_duration_since(last).as_secs_f64() * self.speed()
        });
        if let Some([a, b]) = self.repeat {
            if b <= duration && (a..b).contains(time) {
                let next = *time + delta;
                if next >= b {
                    // Carry excess time over the boundary, even after several
                    // laps. Clear the last image before the new decoder reply.
                    let wrapped = a + (next - a).rem_euclid(b - a);
                    *time = if wrapped < b { wrapped } else { a };
                    self.clear();
                } else {
                    *time = next;
                }
                return;
            }
            self.repeat = None;
        }
        *time = (*time + delta).min(duration);
        self.playing = *time < duration;
    }
    pub(crate) fn speed(&self) -> f64 {
        if self.speed > 0. {
            self.speed
        } else {
            1.
        }
    }
    pub(crate) fn seek(&mut self, time: &mut f64, target: f64) {
        self.playing = false;
        self.last_tick = None;
        if self.repeat.is_some_and(|[a, b]| !(a..b).contains(&target)) {
            self.repeat = None;
        }
        *time = target;
        self.clear();
    }
    fn load(&mut self, track: &Track, at: f64) -> Result<(), String> {
        if self.worker.as_ref().is_none_or(|w| w.path != track.path) {
            self.clear();
            self.worker = Some(Worker::new(track)?);
        }
        let worker = self.worker.as_mut().unwrap();
        let tolerance = if self.playing { 0.20 } else { 0.000_001 };
        if let Some(request) = worker.pending {
            match worker.rx.try_recv() {
                Ok(result) => {
                    worker.pending = None;
                    if (at - request).abs() <= tolerance {
                        self.completed = Some(request);
                        let frame = result?;
                        self.error = None;
                        self.shown_pts = Some(frame.time_s);
                        self.picture = Some(Arc::new(frame.into()));
                    }
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    return Err("No se puede leer esta grabación".into())
                }
                Err(mpsc::TryRecvError::Empty) => (),
            }
        }
        if self
            .completed
            .is_some_and(|last| (last - at).abs() > tolerance)
        {
            self.picture = None;
            self.shown_pts = None;
            self.error = None;
        }
        let interval = if self.error.is_some() && self.playing {
            0.2
        } else {
            0.000_001
        };
        if worker.pending.is_none()
            && self
                .completed
                .is_none_or(|last| (last - at).abs() > interval)
        {
            worker
                .tx
                .try_send(at)
                .map_err(|_| "No se puede leer esta grabación")?;
            worker.pending = Some(at);
        }
        Ok(())
    }
    pub(crate) fn poll(&mut self, m: &Mission, at: f64) {
        let Some((clip, track)) = m.playback_clip_at(at, self.hud) else {
            self.worker = None;
            self.clear();
            return;
        };
        // The transport can stop exactly at the end. FFmpeg needs the
        // presentation time inside the selected track's half-open interval.
        let local = clock_sum(at, -clip.offset).min(track.duration.next_down());
        if let Err(message) = self.load(track, local) {
            self.clear();
            self.completed = Some(local);
            self.error = Some(message);
        }
    }
    pub(crate) fn reading(&self, m: &Mission, at: f64) -> (Option<Sample>, bool) {
        if let Some((clip, _)) = m.playback_clip_at(at, self.hud) {
            if m.standalone.is_some() {
                // Standalone samples are copies of the frame rows. They can
                // never fill gaps, even while the decoder is catching up.
                let pts = self.shown_pts.or_else(|| {
                    (self.worker.is_none() && self.error.is_none())
                        .then_some(clock_sum(at, -clip.offset))
                });
                let frame = pts
                    .and_then(|t| clip.frame_data(t))
                    .and_then(visible_reading);
                return (frame, frame.is_some());
            }
            if let Some(pts) = self.shown_pts {
                if let Some(row) = clip.frame_data(pts) {
                    // A decoded frame can use a finer time base than its
                    // metadata. Compare the matched row on the review clock.
                    let elapsed = clock_sum(clip.offset, row.time);
                    let Some(frame) = visible_reading(row) else {
                        return (simultaneous_reading(m, elapsed), false);
                    };
                    if frame.link_age_ms.is_none() {
                        // A coincident journal can supply a stale warning, but
                        // its age must never be labelled as a frame reading.
                        if let Some(stale) =
                            simultaneous_reading(m, elapsed).filter(|s| stale_age(s).is_some())
                        {
                            return (Some(stale), false);
                        }
                    }
                    return (Some(frame), true);
                }
                return (
                    m.reading_at(clock_sum(clip.offset, pts))
                        .and_then(visible_reading),
                    false,
                );
            }
        }
        if m.standalone.is_some() {
            return (None, false);
        }
        (m.reading_at(at).and_then(visible_reading), false)
    }
}

/// The clip and view whose subtitles go with what is on screen.
pub(crate) fn subtitle_track(mission: &Mission, time: f64, hud: bool) -> Option<(usize, bool)> {
    let (clip, track) = mission.playback_clip_at(time, hud)?;
    let index = mission.videos.iter().position(|v| std::ptr::eq(v, clip))?;
    let hud = clip.hud.as_ref().is_some_and(|h| h.path == track.path);
    Some((index, hud))
}

#[cfg(test)]
mod tests;
