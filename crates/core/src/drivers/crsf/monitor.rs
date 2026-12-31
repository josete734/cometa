//! Observations only. This module owns no controller, session or transmitter.
//! A short roll order is evidence of an input, not a diagnosis of a bad stick.
//! Tilt relative to the FC's own estimate cannot prove horizontal motion.
use std::time::{Duration, Instant};

const TX_GAP: Duration = Duration::from_millis(80);
const RX_GAP: Duration = Duration::from_millis(400);
const QUIET: Duration = Duration::from_millis(500);
const DWELL: Duration = Duration::from_millis(350);
const SHORT: Duration = Duration::from_millis(250);
const SHOW_PULSE: Duration = Duration::from_secs(2);
// Absolute CRSF channel excursion, in the same units as actual writes.
const STRONG: u16 = 300;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Balance {
    #[default]
    Inactive,
    Steering,
    Measuring,
    Level,
    Left,
    Right,
    NoseUp,
    NoseDown,
}

impl Balance {
    pub fn warning(self) -> Option<&'static str> {
        Some(match self {
            Self::Left => "Mando centrado · Inclinación a la izquierda",
            Self::Right => "Mando centrado · Inclinación a la derecha",
            Self::NoseUp => "Mando centrado · Morro arriba",
            Self::NoseDown => "Mando centrado · Morro abajo",
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RollPulse {
    pub peak: i16,
    pub millis: u16,
}

// Keep the evidence for one excursion across 250 ms log boundaries. This
// describes writes to the module, not movement intent or receiver timing.
#[derive(Default)]
pub(super) struct Excursion {
    peak: i16,
    stick: f64,
    writes: u32,
    polls: u32,
    last_poll: Option<Instant>,
    max_age: Duration,
    millis: u16,
}

impl Excursion {
    fn observe(&mut self, now: Instant, roll: i16, sample: Option<(Instant, f64)>) {
        self.writes = self.writes.saturating_add(1);
        if roll.unsigned_abs() > self.peak.unsigned_abs() {
            self.peak = roll;
        }
        if let Some((at, x)) = sample.filter(|(at, x)| *at <= now && x.abs() <= 1.) {
            if self.last_poll.is_none_or(|old| at > old) {
                self.polls = self.polls.saturating_add(1);
                self.last_poll = Some(at);
            }
            self.max_age = self.max_age.max(now.duration_since(at));
            if x.abs() > self.stick.abs() {
                self.stick = x;
            }
        }
    }

    fn channel_pulse(&self) -> Option<RollPulse> {
        (self.peak.unsigned_abs() >= STRONG).then_some(RollPulse {
            peak: self.peak,
            millis: self.millis,
        })
    }

    pub(super) fn log_line(&self, elapsed: Duration) -> String {
        let event = if self.channel_pulse().is_some() {
            "roll_pulse"
        } else {
            "stick_pulse"
        };
        format!("[crsf] {event} t_ms={} duration_ms={} peak_delta={} stick_x={:.5} writes={} polls={} max_age_ms={}",
            elapsed.as_millis(), self.millis, self.peak, self.stick, self.writes, self.polls, self.max_age.as_millis())
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LevelReport {
    pub balance: Balance,
    pub pulse: Option<RollPulse>,
    /// Based on all successful writes, including those between video frames.
    pub settled: bool,
}

#[derive(Default)]
struct Evidence {
    start: Option<Instant>,
    count: u16,
    kind: Balance,
}

impl Evidence {
    fn push(&mut self, now: Instant, kind: Balance) -> bool {
        if self.kind != kind {
            self.start = None;
            self.count = 0;
            self.kind = kind;
        }
        self.count = self.count.saturating_add(1);
        let start = *self.start.get_or_insert(now);
        self.count >= 3 && now.saturating_duration_since(start) >= DWELL
    }
}

#[derive(Default)]
pub(super) struct Monitor {
    last_tx: Option<Instant>,
    centered: Option<Instant>,
    roll: Option<(Instant, Excursion)>,
    pulse: Option<(Instant, RollPulse)>,
    last_rx: Option<Instant>,
    // Independent runs: alternating axes or directions cannot add up to a warning.
    evidence: [Evidence; 3],
    observed: Option<Balance>,
}

impl Monitor {
    pub fn forget_angles(&mut self) {
        self.last_rx = None;
        self.evidence = Default::default();
        self.observed = None;
    }

    fn continuous(&self, now: Instant) -> bool {
        self.last_tx
            .is_some_and(|at| now.saturating_duration_since(at) <= TX_GAP)
    }

    #[cfg(test)]
    fn sent(&mut self, now: Instant, axes: [i16; 3]) -> Option<RollPulse> {
        self.written(now, axes, None)?.channel_pulse()
    }

    /// Signed A/E/R offsets and the accepted physical poll for this write.
    pub(super) fn written(
        &mut self,
        now: Instant,
        [roll, pitch, yaw]: [i16; 3],
        sample: Option<(Instant, f64)>,
    ) -> Option<Excursion> {
        if !self.continuous(now) {
            *self = Self::default();
        }
        self.last_tx = Some(now);
        let quiet = self
            .centered
            .is_some_and(|t| now.saturating_duration_since(t) >= QUIET);
        if roll == 0 && pitch == 0 && yaw == 0 {
            self.centered.get_or_insert(now);
        } else {
            self.centered = None;
            self.forget_angles();
        }
        if roll == 0 {
            let (start, mut trace) = self.roll.take()?;
            let elapsed = now.saturating_duration_since(start);
            if elapsed > SHORT {
                return None;
            }
            trace.millis = elapsed.as_millis() as u16;
            if let Some(pulse) = trace.channel_pulse() {
                self.pulse = Some((now, pulse));
                return Some(trace);
            }
            // A low-gain profile may never reach STRONG, even at full travel.
            // Keep the stick excursion for review without adding a cockpit alert.
            return (trace.stick.abs() >= 0.8).then_some(trace);
        } else if quiet {
            let mut trace = Excursion::default();
            trace.observe(now, roll, sample);
            self.roll = Some((now, trace));
        } else if let Some((at, trace)) = &mut self.roll {
            if now.saturating_duration_since(*at) > SHORT || trace.peak.signum() != roll.signum() {
                self.roll = None;
            } else {
                trace.observe(now, roll, sample);
            }
        }
        None
    }

    /// Only actual received attitude frames count. Repeated UI snapshots do not.
    pub fn attitude(&mut self, now: Instant, [roll, pitch]: [f64; 2]) {
        if !self.continuous(now)
            || !roll.is_finite()
            || !pitch.is_finite()
            || !self
                .centered
                .is_some_and(|t| now.saturating_duration_since(t) >= QUIET)
        {
            self.forget_angles();
            return;
        }
        if let Some(at) = self.last_rx {
            if now <= at || now.saturating_duration_since(at) > RX_GAP {
                // A batch can invalidate a run but cannot supply extra dwell.
                self.forget_angles();
            }
        }
        self.last_rx = Some(now);
        let kind = |axis: f64, negative, positive| {
            if axis <= -2.0 {
                negative
            } else if axis >= 2.0 {
                positive
            } else {
                Balance::Measuring
            }
        };
        let candidates = [
            kind(roll, Balance::Left, Balance::Right),
            kind(pitch, Balance::NoseDown, Balance::NoseUp),
            if roll.abs().max(pitch.abs()) < 1.0 {
                Balance::Level
            } else {
                Balance::Measuring
            },
        ];
        self.observed = None;
        for (run, candidate) in self.evidence.iter_mut().zip(candidates) {
            if run.push(now, candidate)
                && candidate != Balance::Measuring
                && self.observed.is_none()
            {
                self.observed = Some(candidate);
            }
        }
    }

    pub fn report(&self, now: Instant) -> LevelReport {
        if !self.continuous(now) {
            return LevelReport::default();
        }
        let balance = if self.centered.is_none() {
            Balance::Steering
        } else if self
            .last_rx
            .is_some_and(|t| now.saturating_duration_since(t) <= RX_GAP)
        {
            self.observed.unwrap_or(Balance::Measuring)
        } else {
            Balance::Measuring
        };
        LevelReport {
            balance,
            settled: self
                .centered
                .zip(self.last_tx)
                .is_some_and(|(start, end)| end.saturating_duration_since(start) >= QUIET),
            pulse: self
                .pulse
                .filter(|(t, _)| now.saturating_duration_since(*t) < SHOW_PULSE)
                .map(|(_, p)| p),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn at(start: Instant, ms: u64) -> Instant {
        start + Duration::from_millis(ms)
    }
    fn neutral(m: &mut Monitor, start: Instant, from: u64, to: u64) {
        for t in (from..=to).step_by(10) {
            m.sent(at(start, t), [0; 3]);
        }
    }

    #[test]
    fn short_roll_is_signed_and_timed_on_the_writes_even_between_ui_samples() {
        let start = Instant::now();
        for (peak, end) in [(-310, 750), (340, 860)] {
            let mut m = Monitor::default();
            neutral(&mut m, start, 0, 620);
            for t in (630..end).step_by(10) {
                let x = if t == 670 { peak } else { peak / 2 };
                assert!(m.sent(at(start, t), [x, 0, 0]).is_none());
            }
            let pulse = m.sent(at(start, end), [0; 3]).unwrap();
            assert_eq!(
                pulse,
                RollPulse {
                    peak,
                    millis: (end - 630) as u16
                }
            );
            neutral(&mut m, start, end + 10, end + 1990);
            assert_eq!(m.report(at(start, end + 1990)).pulse, Some(pulse));
            assert_eq!(m.report(at(start, end + 2000)).pulse, None);
        }
    }

    #[test]
    fn a_control_between_pictures_restarts_the_quiet_window_on_every_axis() {
        let t = Instant::now();
        for axes in [[-320, 0, 0], [0, 1, 0], [0, 0, -1]] {
            let mut m = Monitor::default();
            neutral(&mut m, t, 0, 500);
            assert!(m.report(at(t, 500)).settled);
            neutral(&mut m, t, 510, 520);
            for ms in [530, 540, 550] {
                m.sent(at(t, ms), axes);
            }
            neutral(&mut m, t, 560, 600);
            let next_picture = m.report(at(t, 600));
            assert_eq!(next_picture.balance, Balance::Measuring);
            assert!(!next_picture.settled);
            neutral(&mut m, t, 610, 1050);
            // Time passing without another confirmed write is not evidence.
            assert!(!m.report(at(t, 1060)).settled);
            m.sent(at(t, 1060), [0; 3]);
            assert!(m.report(at(t, 1060)).settled);
            assert!(!m.report(at(t, 1150)).settled);
            m.sent(at(t, 1160), [0; 3]);
            assert!(!m.report(at(t, 1160)).settled);
        }
    }

    #[test]
    fn a_low_gain_excursion_stays_in_the_log_and_distinguishes_reused_polls() {
        let t = Instant::now();
        for repeated in [false, true] {
            let mut m = Monitor::default();
            neutral(&mut m, t, 0, 690);
            for ms in (700..840).step_by(10) {
                let at_poll = if repeated { 699 } else { ms - 1 };
                assert!(m
                    .written(at(t, ms), [-237, 0, 0], Some((at(t, at_poll), -0.99)))
                    .is_none());
            }
            let trace = m
                .written(at(t, 840), [0; 3], Some((at(t, 839), 0.)))
                .unwrap();
            let line = trace.log_line(Duration::from_millis(840));
            assert!(line.starts_with("[crsf] stick_pulse t_ms=840 duration_ms=140 peak_delta=-237 stick_x=-0.99000 writes=14"));
            assert!(line.ends_with(if repeated {
                "polls=1 max_age_ms=131"
            } else {
                "polls=14 max_age_ms=1"
            }));
            assert_eq!(m.report(at(t, 840)).pulse, None);
        }
    }

    #[test]
    fn no_short_pulse_for_steering_a_small_peak_a_hold_a_gap_or_a_reversal() {
        let t = Instant::now();
        for (prior, peak, delta, flip) in [
            (200, -350, 80, false),
            (600, 299, 80, false),
            (600, -330, 260, false),
            (600, 350, 90, true),
        ] {
            let mut m = Monitor::default();
            neutral(&mut m, t, 0, prior - 10);
            for i in (0..delta).step_by(10) {
                let x = if flip && i > 30 { -peak } else { peak };
                m.sent(at(t, prior + i), [x, 0, 0]);
            }
            assert!(m.sent(at(t, prior + delta), [0; 3]).is_none());
        }
        let mut m = Monitor::default();
        neutral(&mut m, t, 0, 600);
        m.sent(at(t, 610), [-310, 0, 0]);
        assert!(m.sent(at(t, 710), [0; 3]).is_none());
    }

    #[test]
    fn wait_out_the_last_order_then_require_one_axis_and_direction_to_persist() {
        let start = Instant::now();
        for (axes, expected) in [
            ([-2.3, 0.], Balance::Left),
            ([2.4, 0.], Balance::Right),
            ([0., -2.1], Balance::NoseDown),
            ([0., 3.], Balance::NoseUp),
            ([0.6, 0.3], Balance::Level),
        ] {
            let mut m = Monitor::default();
            for ms in (0..=900).step_by(10) {
                let now = at(start, ms);
                m.sent(now, [0; 3]);
                if ms % 100 == 0 {
                    m.attitude(now, axes);
                }
                if ms < 900 {
                    assert_eq!(m.report(now).balance, Balance::Measuring);
                }
            }
            assert_eq!(m.report(at(start, 900)).balance, expected);
            m.sent(at(start, 910), [0, 1, 0]);
            assert_eq!(m.report(at(start, 910)).balance, Balance::Steering);
            m.sent(at(start, 920), [0; 3]);
            m.attitude(at(start, 920), axes);
            assert_eq!(m.report(at(start, 920)).balance, Balance::Measuring);
        }
    }

    #[test]
    fn contradictory_samples_repaint_gaps_and_frozen_tx_cannot_show_a_level_or_tilt() {
        let t = Instant::now();
        let mut m = Monitor::default();
        for ms in (0..=2000).step_by(10) {
            let now = at(t, ms);
            m.sent(now, [0; 3]);
            if ms % 100 == 0 {
                m.attitude(
                    now,
                    [[3., 0.], [-3., 0.], [0., 3.]][(ms as usize / 100) % 3],
                );
            }
            assert_eq!(m.report(now).balance, Balance::Measuring);
        }
        for _ in 0..50 {
            m.attitude(at(t, 2000), [-3., 0.]);
        }
        neutral(&mut m, t, 2010, 2600);
        assert_eq!(m.report(at(t, 2600)).balance, Balance::Measuring);
        for ms in (2700..=3100).step_by(100) {
            neutral(&mut m, t, ms - 90, ms);
            m.attitude(at(t, ms), [-3., 0.]);
        }
        assert_eq!(m.report(at(t, 3100)).balance, Balance::Left);
        assert_eq!(
            m.report(at(t, 3100) + TX_GAP + Duration::from_millis(1))
                .balance,
            Balance::Inactive
        );
        neutral(&mut m, t, 3110, 3510);
        assert_eq!(m.report(at(t, 3510)).balance, Balance::Measuring);
        m.attitude(at(t, 3510), [0., f64::NAN]);
        assert_eq!(m.report(at(t, 3510)).balance, Balance::Measuring);
    }
}
