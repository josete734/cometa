//! Conservative visual advisory. No heading, altitude, velocity or trim is
//! derived from pixels. Platform rotation is a veto, never an inferred speed.
use crate::visual_motion::Estimate;
use std::time::{Duration, Instant};

pub const STRIDE: Duration = Duration::from_millis(70);
pub const EXPIRY: Duration = Duration::from_millis(220);
const DWELL: Duration = Duration::from_millis(400);
const MAX_TURN: f64 = 0.7;
const MIN_PAIRS: u16 = 4;
const MIN_POSES: u16 = 3;

#[derive(Clone, Copy, PartialEq, Debug, Eq)]
pub enum Side {
    Left,
    Right,
}

#[derive(Clone, Copy, PartialEq, Debug, Eq)]
pub enum State {
    NoReference,
    Repeated,
    NoAttitude,
    Rotating,
    Steering,
    Watching,
    Possible(Side),
}
impl State {
    pub fn with_repetition(self, repeated: bool) -> Self {
        if repeated && self == Self::NoReference {
            Self::Repeated
        } else {
            self
        }
    }

    pub fn side(self) -> Option<Side> {
        if let State::Possible(side) = self {
            Some(side)
        } else {
            None
        }
    }
}

/// A discrete attitude message, separate from the GPS course over ground.
#[derive(Clone, Copy, Debug)]
pub struct Orientation {
    pub angles: [f64; 3], // degrees, roll/pitch/yaw
    pub seq: u64,
    pub age_s: f64,
}
impl Orientation {
    pub fn current(self) -> bool {
        self.seq > 0
            && (0.0..=EXPIRY.as_secs_f64()).contains(&self.age_s)
            && self.angles.iter().all(|v| v.is_finite() && v.abs() <= 360.)
            && self.angles[0].abs() < 30.
            && self.angles[1].abs() < 30.
    }
    /// The same sensor message cannot have two different poses.
    pub fn discontinuous(self, old: Self) -> bool {
        self.seq < old.seq || (self.seq == old.seq && self.angles != old.angles)
    }
    pub fn turned_since(self, old: Self) -> bool {
        self.angles
            .into_iter()
            .zip(old.angles)
            .any(|(a, b)| ((a - b + 180.).rem_euclid(360.) - 180.).abs() > MAX_TURN)
    }
}

/// Image-only candidate for replay diagnostics, never a cockpit advisory.
pub fn image_candidate(e: Estimate) -> Option<Side> {
    if !(0.020..=EXPIRY.as_secs_f64()).contains(&e.dt_s)
        || !(0.5..=1.).contains(&e.confidence)
        || e.support < 12
        || !e.dy.is_finite()
        || !(0.0016..=0.05).contains(&e.dx.abs())
        || e.dx.abs() / e.dt_s < 0.019
        || e.dx.abs() < 1.25 * e.dy.abs()
    {
        return None;
    }
    // A front-facing camera travelling left sees a static background move right.
    Some(if e.dx > 0. { Side::Left } else { Side::Right })
}

struct Run {
    side: Side,
    start: Instant,
    base: Orientation,
    frames: u16,
    sensors: u16,
}
#[derive(Default)]
pub struct Watch {
    last: Option<(Instant, Orientation)>,
    run: Option<Run>,
}
impl Watch {
    /// Completed and required pairs, distinct poses and elapsed milliseconds.
    /// No side or speed is exposed while the observation is incomplete.
    pub fn progress(&self) -> Option<[[u16; 2]; 3]> {
        let r = self.run.as_ref()?;
        let elapsed = self.last?.0.saturating_duration_since(r.start).min(DWELL);
        Some([
            [r.frames.min(MIN_PAIRS), MIN_PAIRS],
            [r.sensors.min(MIN_POSES), MIN_POSES],
            [elapsed.as_millis() as u16, DWELL.as_millis() as u16],
        ])
    }

    pub fn update(
        &mut self,
        now: Instant,
        motion: Option<Estimate>,
        pose: Option<Orientation>,
        centered: bool,
    ) -> State {
        let run = self.run.take();
        let last = self.last.take();
        let Some(pose) = pose.filter(|p| p.current()) else {
            return State::NoAttitude;
        };
        if !centered {
            return State::Steering;
        }
        self.last = Some((now, pose));
        let Some((then, old)) = last else {
            return State::Watching;
        };
        let Some(dt) = now
            .checked_duration_since(then)
            .filter(|dt| !dt.is_zero() && *dt <= EXPIRY)
        else {
            return State::Watching;
        };
        if pose.discontinuous(old) {
            self.last = None;
            return State::NoAttitude;
        }
        if pose.turned_since(old) || run.as_ref().is_some_and(|r| pose.turned_since(r.base)) {
            return State::Rotating;
        }
        let Some(e) = motion.filter(|e| (e.dt_s - dt.as_secs_f64()).abs() < 0.002) else {
            return State::NoReference;
        };
        let Some(side) = image_candidate(e) else {
            return State::Watching;
        };
        let mut r = run.filter(|r| r.side == side).unwrap_or(Run {
            side,
            start: then,
            base: old,
            frames: 0,
            sensors: 1,
        });
        r.frames = r.frames.saturating_add(1);
        r.sensors = r.sensors.saturating_add(u16::from(pose.seq > old.seq));
        let sustained = r.frames >= MIN_PAIRS
            && r.sensors >= MIN_POSES
            && now.saturating_duration_since(r.start) >= DWELL;
        self.run = Some(r);
        if sustained {
            State::Possible(side)
        } else {
            State::Watching
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn pose(seq: u64) -> Orientation {
        Orientation {
            angles: [0.; 3],
            seq,
            age_s: 0.01,
        }
    }
    fn motion(dx: f64) -> Estimate {
        Estimate {
            dx,
            dy: 0.,
            confidence: 0.82,
            support: 24,
            dt_s: 0.1,
        }
    }
    #[test]
    fn stable_motion_needs_both_clocks_and_opposes_the_background() {
        let start = Instant::now();
        for (x, expected) in [(-0.006, Side::Right), (0.007, Side::Left)] {
            let mut w = Watch::default();
            for i in 0..=5 {
                let state = w.update(
                    start + Duration::from_millis(i * 100),
                    Some(motion(x)),
                    Some(pose(1 + i / 2)),
                    true,
                );
                assert_eq!(state.side(), (i >= 4).then_some(expected));
            }
            assert_eq!(
                w.update(
                    start + Duration::from_millis(600),
                    Some(motion(-x)),
                    Some(pose(8)),
                    true
                ),
                State::Watching
            );
        }
    }
    #[test]
    fn rejects_turns_slow_pans_stale_sensors_duplicates_and_mixed_sequences() {
        let start = Instant::now();
        for scenario in 0..12 {
            let mut w = Watch::default();
            for i in 0..=20 {
                let mut p = pose(i + 1);
                let mut e = motion(0.008);
                match scenario {
                    0 => p.angles[2] = i as f64 * 0.4,
                    1 => p.angles[0] = -(i as f64) * 1.1,
                    2 => p.angles[1] = f64::NAN,
                    3 => p.age_s = 0.23,
                    4 => p.seq = 1,
                    5 => e.dy = 0.014,
                    6 => e.confidence = 0.49,
                    7 => e.support = 9,
                    8 => e.dx = f64::INFINITY,
                    9 => e.dt_s = 0.2,
                    10 => p.seq = 22 - i,
                    _ => {}
                }
                let s = w.update(
                    start + Duration::from_millis(i * 100),
                    Some(e),
                    Some(p),
                    scenario != 11,
                );
                assert!(s.side().is_none(), "case {scenario} at {i}");
            }
        }
    }
    #[test]
    fn no_carry_over_after_a_gap_a_frozen_picture_or_steering() {
        let start = Instant::now();
        for reason in 0..4 {
            let mut w = Watch::default();
            let mut now = start;
            for i in 1..=6 {
                now += Duration::from_millis(100);
                w.update(now, Some(motion(0.01)), Some(pose(i)), true);
            }
            now += Duration::from_millis(if reason == 0 { 300 } else { 100 });
            let s = w.update(
                now,
                (reason != 1).then(|| motion(0.01)),
                (reason != 2).then(|| pose(7)),
                reason != 3,
            );
            assert!(s.side().is_none());
            assert!(w
                .update(
                    now + Duration::from_millis(100),
                    Some(motion(0.01)),
                    Some(pose(8)),
                    true
                )
                .side()
                .is_none());
        }
    }
    #[test]
    fn progress_waits_for_independent_poses_and_resets_on_inconsistent_messages() {
        let mut w = Watch::default();
        let start = Instant::now();
        for i in 0..=4 {
            let at = start + Duration::from_millis(i * 100);
            let state = w.update(at, Some(motion(-0.006)), Some(pose(9 + i / 3)), true);
            assert_eq!(state, State::Watching);
        }
        assert_eq!(w.progress(), Some([[4, 4], [2, 3], [400, 400]]));
        let at = |i| start + Duration::from_millis(i * 100);
        let mut p = pose(10);
        p.angles[0] = 0.01;
        assert_eq!(
            w.update(at(5), Some(motion(-0.006)), Some(p), true),
            State::NoAttitude
        );
        assert!(w.progress().is_none());
        for i in 6..=10 {
            let s = w.update(at(i), Some(motion(-0.006)), Some(pose(12 + i)), true);
            assert_eq!(s.side(), (i == 10).then_some(Side::Right));
        }
        assert_eq!(
            w.update(at(11), Some(motion(-0.006)), Some(pose(2)), true),
            State::NoAttitude
        );
        assert!(w.progress().is_none());
    }

    #[test]
    fn yaw_wrap_is_not_a_turn() {
        let mut a = pose(1);
        a.angles[2] = 359.7;
        assert!(!pose(2).turned_since(a));
    }
}
