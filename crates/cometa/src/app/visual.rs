//! Analyse a copy of the displayed frame handle. Neither the video worker
//! nor the control loop ever waits for an estimate. Closing a source drops
//! its channel, so a late answer cannot be reused by its replacement.
use super::{CometaApp, DemoState};
use crate::i18n::t;
use crate::record::FrameReading;
use cometa_core::video::RgbFrame;
use cometa_core::visual_motion::Tracker;
use cometa_core::visual_watch::{Orientation, Side, State, Watch, EXPIRY, STRIDE};
use serde_json::{json, Value};
use std::sync::{mpsc, Arc, Mutex};
use std::time::Instant;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Source {
    Hdmi,
    Sim(u32),
}

struct Frame {
    image: Arc<RgbFrame>,
    at: Instant,
    orientation: Option<Orientation>,
    centered: bool,
}

#[derive(Clone, Copy)]
struct Observation {
    state: State,
    progress: Option<[[u16; 2]; 3]>,
}

impl From<State> for Observation {
    fn from(state: State) -> Self {
        Self {
            state,
            progress: None,
        }
    }
}

#[derive(Clone, Copy)]
struct ResultAt {
    at: Instant,
    observation: Observation,
    pose: Option<Orientation>,
}

struct Worker {
    tx: mpsc::SyncSender<Frame>,
    latest: Arc<Mutex<Option<ResultAt>>>,
    source: Source,
    size: (u32, u32),
}

impl Worker {
    fn start(source: Source, size: (u32, u32)) -> Option<Self> {
        let (tx, rx) = mpsc::sync_channel::<Frame>(1);
        let latest = Arc::new(Mutex::new(None));
        let out = latest.clone();
        std::thread::Builder::new()
            .name("visual-watch".into())
            .spawn(move || {
                let mut tracker = Tracker::default();
                let mut watch = Watch::default();
                for frame in rx {
                    if frame.at.elapsed() > EXPIRY {
                        tracker.reset();
                        watch = Watch::default();
                        continue;
                    }
                    let motion = tracker.observe(&frame.image, frame.at);
                    let state = watch.update(frame.at, motion, frame.orientation, frame.centered);
                    *cometa_core::sync::lock(&out) = Some(ResultAt {
                        at: frame.at,
                        observation: Observation {
                            state: state.with_repetition(tracker.repeated()),
                            progress: watch.progress(),
                        },
                        pose: frame.orientation,
                    });
                }
            })
            .ok()?;
        Some(Self {
            tx,
            latest,
            source,
            size,
        })
    }
}

#[derive(Default)]
pub(super) struct Feed {
    worker: Option<Worker>,
    last: Option<Instant>,
    seq: u64,
    centered: bool,
    pose: Option<Orientation>,
    rotating: bool,
}

impl Feed {
    pub(super) fn clear(&mut self) {
        *self = Self::default();
    }
    fn submit(&mut self, source: Source, mut f: Frame) {
        let size = (f.image.width, f.image.height);
        if self
            .worker
            .as_ref()
            .is_some_and(|w| w.size != size || w.source != source)
            || self
                .last
                .is_some_and(|last| f.at.saturating_duration_since(last) > EXPIRY)
        {
            self.clear();
        }
        if self.last.is_some_and(|at| f.at <= at) || f.at.elapsed() > EXPIRY {
            return;
        }
        // Drop the evidence as soon as manual input or a sensor outage is
        // visible, even between two frames selected for processing.
        let valid = f.orientation.is_some_and(Orientation::current);
        // Check every incoming pose before downsampling. A short turn and
        // return between selected frames must invalidate the old result too.
        let inconsistent = source == Source::Hdmi
            && self
                .pose
                .zip(f.orientation)
                .is_some_and(|(old, p)| valid && p.discontinuous(old));
        if inconsistent {
            self.clear();
            return;
        }
        let turning = self
            .pose
            .zip(f.orientation)
            .is_some_and(|(old, p)| valid && p.turned_since(old));
        if turning || (self.centered && !f.centered) || (self.pose.is_some() && !valid) {
            self.clear();
        }
        self.rotating = turning;
        self.centered = f.centered;
        self.pose = f.orientation.filter(|p| p.current());
        if !valid || !f.centered || turning {
            return;
        }
        if self.last.is_some_and(|at| f.at.duration_since(at) < STRIDE) {
            return;
        }
        self.last = Some(f.at);
        if matches!(source, Source::Sim(_)) {
            self.seq = self.seq.saturating_add(1);
            if let Some(p) = &mut f.orientation {
                p.seq = self.seq;
            }
        }
        if self.worker.is_none() {
            self.worker = Worker::start(source, size);
        }
        if let Some(w) = &self.worker {
            if let Err(mpsc::TrySendError::Disconnected(_)) = w.tx.try_send(f) {
                self.clear();
            }
        }
    }
    fn state(&self, source: Source, now: Instant) -> Option<State> {
        Some(self.observation(source, now)?.state)
    }
    fn observation(&self, source: Source, now: Instant) -> Option<Observation> {
        let pose = self.pose?;
        if !self.centered {
            return Some(State::Steering.into());
        }
        if self.rotating {
            return Some(State::Rotating.into());
        }
        let w = self.worker.as_ref().filter(|w| w.source == source)?;
        let result = (*w.latest.try_lock().ok()?)?;
        if now.checked_duration_since(result.at)? > EXPIRY {
            return None;
        }
        if pose.turned_since(result.pose?) {
            return Some(State::Rotating.into());
        }
        Some(result.observation)
    }
    pub(super) fn sim_side(&self, d: &DemoState, now: Instant) -> Option<Side> {
        self.state(Source::Sim(d.epoch), now)?.side()
    }
}

fn message(s: State) -> &'static str {
    match s {
        State::Repeated => "Imagen repetida",
        State::NoReference => "Imagen sin referencias fiables",
        State::NoAttitude => "Sin orientación reciente",
        State::Rotating => "Giro o cambio de inclinación",
        State::Steering => "Mando fuera del centro",
        State::Watching => "Observando el fondo",
        State::Possible(Side::Left) => "Posible desplazamiento a la izquierda",
        State::Possible(Side::Right) => "Posible desplazamiento a la derecha",
    }
}

impl DemoState {
    pub(super) fn try_visual_brake(&mut self, side: Side) {
        if !self.visual_brake
            || !self.visual_open
            || !self.free_brake_profile()
            || self.frozen
            || self.snapshot.dry
            || !self.visual_centered
        {
            return;
        }
        // Only the simulation has independent ground truth. Never let a
        // visual hypothesis alone trigger even the simulated brake.
        let right = self.sim.lateral_ground_speed();
        let same_way = match side {
            Side::Left => right < -0.15,
            Side::Right => right > 0.15,
        };
        if same_way && right.abs() >= 0.6 * self.sim.horizontal_speed() && self.sim.request_brake()
        {
            self.visual_brake = false; // one shot, the pilot must opt in again
        }
    }
}

impl CometaApp {
    pub(super) fn observe_motion(&mut self, at: Instant, reading: Option<FrameReading>) {
        let Some(image) = &self.last_rgb else {
            self.visual.clear();
            return;
        };
        let (source, orientation, centered) = if let Some(d) = &self.demo {
            if !d.visual_open
                || !d.free_brake_profile()
                || d.frozen
                || self.covered()
                || self.controller.shared.is_some()
                || self.bench.is_some()
                || d.observer
            {
                self.visual.clear();
                return;
            }
            let p = d.sim.pose();
            (
                Source::Sim(d.epoch),
                Some(Orientation {
                    angles: [p.roll, p.pitch, p.yaw],
                    age_s: at.elapsed().as_secs_f64(),
                    seq: 1,
                }),
                d.visual_centered,
            )
        } else if self.snapshot.method == "crsf"
            && self.recorded_external()
            && self.capture.is_some()
            && self.file_capture_current(at)
        {
            (
                Source::Hdmi,
                reading.and_then(|r| r.orientation),
                reading.and_then(|r| r.motion_centered).unwrap_or(false),
            )
        } else {
            self.visual.clear();
            return;
        };
        self.visual.submit(
            source,
            Frame {
                image: image.clone(),
                at,
                orientation,
                centered,
            },
        );
    }

    fn hdmi_state(&self, now: Instant) -> Option<Observation> {
        if self.demo.is_some()
            || self.snapshot.method != "crsf"
            || !self.recorded_external()
            || self.capture.is_none()
            || !self.video_live
            || !self.recent_frame()
        {
            return None;
        }
        let Some(pose) = crate::record::frame_reading(self, now)
            .and_then(|f| f.orientation)
            .filter(|p| p.current())
        else {
            return Some(State::NoAttitude.into());
        };
        if self.visual.pose.is_some_and(|p| pose.discontinuous(p)) {
            return Some(State::NoAttitude.into());
        }
        if self.visual.pose.is_some_and(|p| pose.turned_since(p)) {
            return Some(State::Rotating.into());
        }
        if !crate::record::motion_centered(&self.snapshot) {
            return Some(State::Steering.into());
        }
        self.visual.observation(Source::Hdmi, now)
    }

    pub(super) fn visual_warning(&self) -> Option<&'static str> {
        let state = self.hdmi_state(Instant::now())?.state;
        state.side().map(|_| message(state))
    }

    pub(super) fn visual_instrument(&self, source: &str) -> Value {
        let now = Instant::now();
        let (observation, open, auto, truth, waiting) = if source == "elrs" {
            let video = self.recorded_external() && self.capture.is_some() && self.recent_frame();
            (
                self.hdmi_state(now),
                true,
                false,
                None,
                if video {
                    "Esperando imagen"
                } else {
                    "Sin vídeo HDMI"
                },
            )
        } else if let Some(d) = self.demo.as_ref().filter(|d| {
            source == "sim" && d.free_brake_profile() && !d.observer && self.bench.is_none()
        }) {
            let state = if d.visual_open && !d.frozen && !self.covered() {
                self.visual.observation(Source::Sim(d.epoch), now)
            } else {
                None
            };
            (
                state,
                d.visual_open,
                d.visual_brake,
                Some(d.sim.lateral_ground_speed()),
                "Esperando imagen",
            )
        } else {
            return Value::Null;
        };
        let state = observation.map(|o| o.state);
        let progress = observation.and_then(|o| o.progress);
        let side = state.and_then(State::side).map(|side| match side {
            Side::Left => "left",
            Side::Right => "right",
        });
        json!({"progress":progress,"simulated":source=="sim","state":t(state.map_or(waiting,message)),"side":side,"truth":truth,"on":open,"autoBrake":auto})
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn sample(at: Instant, step: u32) -> Frame {
        // A leftward shift of the entire background, unrelated to the
        // simulator's velocity and the aircraft's channels.
        let mut pixels = Vec::new();
        for y in 0..90u32 {
            for x in 0..160u32 {
                let v = ((x + 2 * step) / 2).wrapping_mul(123456789) ^ (y / 3).wrapping_mul(827873);
                let shade = (v.wrapping_mul(0x86ee46ab) >> 24) as u8;
                pixels.extend([shade; 3]);
            }
        }
        Frame {
            image: Arc::new(RgbFrame {
                width: 160,
                height: 90,
                rgb: pixels.into(),
            }),
            at,
            orientation: Some(Orientation {
                angles: [0.; 3],
                seq: step as u64 + 1,
                age_s: 0.01,
            }),
            centered: true,
        }
    }

    #[test]
    fn a_turn_in_a_skipped_picture_discards_the_in_flight_result() {
        let start = Instant::now();
        let mut feed = Feed::default();
        feed.submit(Source::Hdmi, sample(start, 0));
        let previous = feed.worker.as_ref().unwrap().latest.clone();
        let at = start + Duration::from_millis(25);
        let mut middle = sample(at, 1);
        middle.orientation.as_mut().unwrap().angles[2] = 2.;
        feed.submit(Source::Hdmi, middle);
        assert_eq!(feed.state(Source::Hdmi, at), Some(State::Rotating));
        assert!(feed.worker.is_none());
        feed.submit(Source::Hdmi, sample(start + Duration::from_millis(50), 2));
        feed.submit(Source::Hdmi, sample(start + Duration::from_millis(100), 3));
        assert!(!Arc::ptr_eq(
            &previous,
            &feed.worker.as_ref().unwrap().latest
        ));
    }

    #[test]
    fn a_changed_pose_with_the_same_message_number_discards_pending_images() {
        let start = Instant::now();
        let mut feed = Feed::default();
        feed.submit(Source::Hdmi, sample(start, 1));
        assert!(feed.worker.is_some());
        let mut repeated = sample(start + Duration::from_millis(30), 1);
        repeated.orientation.as_mut().unwrap().angles[1] = 0.1;
        feed.submit(Source::Hdmi, repeated);
        assert!(feed.worker.is_none() && feed.pose.is_none());
    }

    #[test]
    fn only_a_current_result_from_the_same_camera_can_reach_the_instrument() {
        let mut feed = Feed::default();
        let start = Instant::now();
        for i in 0..=4 {
            let at = start + Duration::from_millis(i as u64 * 100);
            feed.submit(Source::Sim(42), sample(at, i));
            let out = &feed.worker.as_ref().unwrap().latest;
            let deadline = Instant::now() + Duration::from_secs(3);
            while !cometa_core::sync::lock(out).is_some_and(|r| r.at == at) {
                assert!(Instant::now() < deadline);
                std::thread::sleep(Duration::from_millis(2));
            }
        }
        let end = start + Duration::from_millis(400);
        assert_eq!(
            feed.state(Source::Sim(42), end),
            Some(State::Possible(Side::Right))
        );
        assert_eq!(
            feed.observation(Source::Sim(42), end).unwrap().progress,
            Some([[4, 4], [3, 3], [400, 400]])
        );
        assert_eq!(feed.state(Source::Sim(41), end), None);
        assert_eq!(feed.state(Source::Hdmi, end), None);
        assert_eq!(
            feed.state(Source::Sim(42), end + Duration::from_millis(221)),
            None
        );
        let mut steering = sample(end + Duration::from_millis(1), 5);
        steering.centered = false;
        feed.submit(Source::Sim(42), steering);
        assert!(feed.worker.is_none());
        assert_eq!(feed.state(Source::Sim(42), end), Some(State::Steering));
    }
}
