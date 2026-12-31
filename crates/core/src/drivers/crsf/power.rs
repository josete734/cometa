//! Passive monitor of 1S current at minimum throttle or during sustained
//! steep tilt in ANGLE. An incident inhibits a *new* arm only. Neither current,
//! attitude nor the camera can establish contact with the ground.

use super::{Shared, Snapshot, Stage};
use std::time::{Duration, Instant};

/// Longest pause between two readings of the same run.
const MAX_GAP: Duration = Duration::from_millis(600);
const DWELL: Duration = Duration::from_millis(300);
const MAX_ANGLE_GAP: Duration = Duration::from_millis(250);
const STEEP_DEG: f64 = 40.;
/// With AIRMODE a Meteor75 Pro draws 7 to 9 A after a level landing, until it is
/// disarmed: worth a notice, never a reason to refuse the next arm.
const NOTICE_MA: i32 = 8_000;
/// Betaflight filters the current it sends (1 Hz). Landings stay below this and
/// motors that push against something do not. It is not an ESC rating.
const INSPECT_MA: i32 = 10_000;

/// Consecutive readings over a limit. A burst of frames is not elapsed time.
#[derive(Default, Debug, Clone, Copy)]
struct Over {
    since: Option<Instant>,
    last: Option<Instant>,
    count: u8,
}

impl Over {
    fn add(&mut self, now: Instant) {
        self.since.get_or_insert(now);
        self.last = Some(now);
        self.count = self.count.saturating_add(1);
    }
    fn sustained(&self) -> bool {
        self.count >= 3
            && self
                .last
                .zip(self.since)
                .is_some_and(|(last, since)| last.saturating_duration_since(since) >= DWELL)
    }
}

#[derive(Default, Debug, Clone, Copy)]
pub struct Power {
    /// FC counter since power-up, not remaining capacity.
    pub drawn_mah: Option<u32>,
    pub at: Option<Instant>,
    /// Latched until the pilot confirms an inspection.
    pub inspect: bool,
    tilt: Over,
    loaded_tilt: Over,
    notice: Over,
    lock: Over,
}

impl Power {
    fn fresh(&self, now: Instant) -> bool {
        self.at
            .is_some_and(|at| now.checked_duration_since(at).is_some_and(|d| d <= MAX_GAP))
    }
    pub fn high(&self, now: Instant) -> bool {
        self.fresh(now) && (self.notice.sustained() || self.tilt_load(now))
    }
    fn recent_tilt(&self, now: Instant) -> bool {
        self.tilt.last.is_some_and(|t| {
            now.checked_duration_since(t)
                .is_some_and(|gap| gap <= MAX_ANGLE_GAP)
        })
    }
    pub fn steep(&self, now: Instant) -> bool {
        self.recent_tilt(now) && self.tilt.sustained()
    }
    pub fn tilt_load(&self, now: Instant) -> bool {
        self.steep(now) && self.fresh(now) && self.loaded_tilt.sustained()
    }
    pub(super) fn clear_tilt(&mut self) {
        self.tilt = Over::default();
        self.loaded_tilt = Over::default();
    }
    pub(super) fn attitude(&mut self, now: Instant, roll: f64, pitch: f64) {
        if !self.recent_tilt(now) {
            self.clear_tilt();
        }
        if !roll.is_finite()
            || !pitch.is_finite()
            || roll.abs() > 180.1
            || pitch.abs() > 90.1
            || roll.abs().max(pitch.abs()) < STEEP_DEG
        {
            self.clear_tilt();
        } else if self.tilt.last != Some(now) {
            self.tilt.add(now);
        }
    }
    pub(super) fn leave_floor(&mut self) {
        self.notice = Over::default();
        self.lock = Over::default();
    }
    pub(super) fn break_run(&mut self) {
        self.leave_floor();
        self.clear_tilt();
    }
    pub(super) fn forget_battery(&mut self) {
        self.leave_floor();
        self.loaded_tilt = Over::default();
        self.drawn_mah = None;
        self.at = None;
    }
    pub(super) fn sample(&mut self, now: Instant, mah: u32, mv: u32, ma: i32, armed_floor: bool) {
        if self.drawn_mah.is_some_and(|old| mah < old) {
            self.break_run();
        } else if !self.fresh(now) {
            self.forget_battery();
        }
        let distinct = self.at.is_none_or(|at| now > at);
        self.at = Some(now);
        self.drawn_mah = (mah < 0xff_ffff).then_some(mah);
        // Reject unavailable readings and other pack sizes.
        let valid = (2000..=4500).contains(&mv) && (0..=80_000).contains(&ma);
        // Require independent sequences of current and attitude. A single
        // frozen angle, or one big current spike, cannot latch an inspection.
        if !valid || armed_floor || !self.recent_tilt(now) || ma < INSPECT_MA {
            self.loaded_tilt = Over::default();
        } else if distinct {
            self.loaded_tilt.add(now);
        }
        for (run, limit) in [(&mut self.notice, NOTICE_MA), (&mut self.lock, INSPECT_MA)] {
            if !valid || !armed_floor || ma < limit {
                *run = Over::default();
            } else if distinct {
                run.add(now);
            }
        }
        self.inspect |= self.lock.sustained() || self.tilt_load(now);
    }
}

pub fn inspection_ready(s: &Snapshot, now: Instant) -> bool {
    s.method == "crsf"
        && s.dry
        && s.stage == Stage::Live
        && s.link_health.is_some()
        && s.fc_armed() == Some(false)
        && !s.crsf_gas.awaiting_disarm
        && s.crsf_power.fresh(now)
        && s.batt.is_some_and(|b| (0..=2500).contains(&b.current_ma))
}

/// The pilot has explicitly confirmed a physical inspection. No command
/// is queued here. Normal arming checks still have to pass on a later action.
pub fn acknowledge_inspection(shared: &Shared) -> bool {
    if !crate::sync::lock(&shared.controls).dry {
        return false;
    }
    let mut snap = crate::sync::lock(&shared.snapshot);
    if !inspection_ready(&snap, Instant::now()) {
        return false;
    }
    snap.crsf_power.inspect = false;
    snap.crsf_power.break_run();
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn loaded_tilt_needs_two_fresh_sustained_signals_and_a_single_cell() {
        let start = Instant::now();
        for (roll, pitch, mv, ma, steep, load) in [
            (-94., -45., 3500, 13800, true, true),
            (0., 40., 3500, 10000, true, true),
            (-39.99, 0., 3500, 15000, false, false),
            (0., -40., 3500, 9900, true, false),
            (85., 0., 7400, 14000, true, false),
            (85., 0., 3500, 6553500, true, false),
            (f64::NAN, 85., 3500, 14000, false, false),
            (0., 92., 3500, 14000, false, false),
        ] {
            let mut p = Power::default();
            for ms in [0, 0, 100, 200, 300] {
                let t = start + Duration::from_millis(ms);
                p.attitude(t, roll, pitch);
                p.sample(t, 3, mv, ma, false);
                p.leave_floor();
                assert_eq!(p.steep(t), steep && ms == 300);
                assert_eq!(p.high(t), load && ms == 300);
                assert_eq!(p.inspect, load && ms == 300);
            }
            assert!(!p.steep(start + Duration::from_millis(551)));
            p.break_run();
            assert_eq!(p.inspect, load);
        }
    }

    #[test]
    fn frozen_angles_and_interrupted_load_do_not_combine_into_an_incident() {
        let mut p = Power::default();
        let start = Instant::now();
        for ms in [0, 100, 200, 300, 400, 500, 600, 700, 800, 900] {
            let t = start + Duration::from_millis(ms);
            if ms == 0 || ms >= 300 {
                p.attitude(t, -60., 0.);
            }
            if ms == 500 {
                p.forget_battery();
            } else {
                p.sample(t, 5, 3600, 12000, false);
            }
            assert_eq!(p.steep(t), ms >= 600);
            assert_eq!(p.inspect, ms == 900);
        }
    }

    #[test]
    fn only_sustained_measured_load_at_the_floor_latches() {
        let start = Instant::now();
        // (mV, mA, armed at the floor, notice, inspection)
        for (mv, ma, armed, high, inspect) in [
            (3500, 15000, true, true, true),
            (3500, 10000, true, true, true),
            // A level landing with AIRMODE: say so, but let the pilot arm again.
            (3500, 9900, true, true, false),
            (3500, 8000, true, true, false),
            (3500, 7900, true, false, false),
            (3500, 15000, false, false, false),
            (8000, 16000, true, false, false),
            (3500, 6553500, true, false, false),
        ] {
            let mut p = Power::default();
            for ms in [0, 0, 0, 100, 200, 300] {
                let t = start + Duration::from_millis(ms);
                p.sample(t, 42, mv, ma, armed);
                assert_eq!(p.high(t), high && ms == 300, "{ma} mA at {ms} ms");
            }
            assert_eq!(p.inspect, inspect, "{ma} mA");
            assert!(!p.high(start + Duration::from_secs(2)));
            p.sample(start + Duration::from_secs(3), 0, mv, 300, false);
            assert_eq!(p.inspect, inspect);
            assert!(!p.high(start + Duration::from_secs(3)));
        }
    }

    #[test]
    fn a_dip_below_the_lock_restarts_only_the_lock() {
        let mut p = Power::default();
        let start = Instant::now();
        for (ms, ma) in [
            (0, 12000),
            (150, 12000),
            (300, 9000),
            (450, 12000),
            (600, 12000),
        ] {
            let t = start + Duration::from_millis(ms);
            p.sample(t, 10, 3400, ma, true);
            assert_eq!(p.high(t), ms >= 300);
        }
        assert!(!p.inspect);
        p.sample(start + Duration::from_millis(750), 10, 3400, 12000, true);
        assert!(p.inspect);
    }

    #[test]
    fn bursts_gaps_and_throttle_changes_cannot_complete_a_run() {
        let mut p = Power::default();
        let now = Instant::now();
        for ms in [0, 200, 1000, 1000, 1250, 2200, 2400] {
            p.sample(now + Duration::from_millis(ms), 10, 3400, 11000, true);
        }
        p.break_run();
        p.sample(now + Duration::from_millis(2600), 11, 3400, 11000, true);
        assert!(!p.inspect);
    }
}
