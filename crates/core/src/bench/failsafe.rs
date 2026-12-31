//! Guided failsafe check on the bench. It only watches: it sends nothing, never
//! asks for throttle and concludes nothing the board has not said.
//!
//! What Betaflight does without the radio (`rx.c` and `failsafe.c`, the same in
//! 4.5.3 and 2026.12.2):
//! - 100 to 150 ms after the last packet it raises the arming flag RXLOSS, and
//!   drops it once the signal has been good for `failsafe_recovery_delay`;
//! - it holds the channels for 300 ms and then makes them up;
//! - a switch in failsafe mode does the same, with BOXFAILSAFE raised too;
//! - to drop, land or come home (stage 2) it has to be armed: a bench never
//!   sees that part.

use super::proto::Status;
use serde::Serialize;

// Arming flags (`runtime_config.h`).
const FAILSAFE: u32 = 1 << 1;
const RXLOSS: u32 = 1 << 2;
const BOXFAILSAFE: u32 = 1 << 4;

/// Time to switch the transmitter on, off, and on again.
pub const LINK_S: f32 = 60.0;
pub const LOSS_S: f32 = 30.0;
pub const RETURN_S: f32 = 60.0;
/// When the channels are no longer the held ones.
const FALLBACK_S: f32 = 0.5;
/// The throttle has until here to come down.
const THROTTLE_S: f32 = 2.0;
/// Longer than this without answers, what happened in between is unknown.
const SILENCE_S: f32 = 3.0;
/// How long the RSSI has to be zero for the radio to be really gone.
const RSSI_ZERO_S: f32 = 2.0;
/// Answers in a row that settle something: one alone can be a glitch.
const SURE: u32 = 3;
/// Highest throttle that counts as cut.
pub const LOW_US: u16 = 1050;
/// A smaller fall than this is not told apart from a stick that settles.
const FALL_US: u16 = 50;
/// A stick is still if it moves less than this, for this many readings.
const STILL_US: u16 = 12;
pub(super) const STILL_READS: u32 = 6;

/// What one status answer says about the link.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Signal {
    Live,
    Lost,
    /// A switch in failsafe mode: the radio may be perfectly well.
    Switch,
}

impl Signal {
    pub(crate) fn of(status: &Status) -> Option<Self> {
        let on = |flag| status.arming_flags & flag != 0;
        if on(BOXFAILSAFE) {
            Some(Self::Switch)
        } else if on(RXLOSS) {
            Some(Self::Lost)
        } else if on(FAILSAFE) {
            None // still getting over a failsafe: neither lost nor back
        } else {
            Some(Self::Live)
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub enum FailsafeStep {
    /// The transmitter is on and the board receives it.
    CheckRcLink,
    /// It is switched off and the board has to notice.
    TurnOffTx,
    /// The throttle has to come down by itself.
    ConfirmFailsafe,
    /// It is switched on again and the link has to come back.
    TurnOnTx,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum FailsafeWhy {
    /// The transmitter never came in.
    NoLink,
    /// The board says it is armed.
    Armed,
    /// A switch raised the failsafe: that is not a lost radio.
    Switch,
    /// No loss reported: a transmitter still on, or a receiver that hides it.
    NoLoss,
    /// The RSSI fell to zero and the channels kept coming as if nothing.
    KeepsSending,
    /// The throttle stayed up without the radio.
    ThrottleUp,
    /// It was already down, or moving: nobody knows if the board brings it down.
    ThrottleUnseen,
    /// The link has not come back.
    NotBack,
    /// The board was not read for a while.
    NoData,
    /// The cable came out.
    Unplugged,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum FailsafeResult {
    /// Everything a bench can see was seen, and it was right.
    Passed,
    /// Something was seen to go wrong.
    Failed(FailsafeWhy),
    /// Nothing went wrong, but something was not seen.
    Inconclusive(FailsafeWhy),
}

impl FailsafeResult {
    /// What kept it from passing.
    pub fn why(self) -> Option<FailsafeWhy> {
        match self {
            Self::Passed => None,
            Self::Failed(why) | Self::Inconclusive(why) => Some(why),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct FailsafeTest {
    /// The step it is on, or the one where it ended. `None` until it is run.
    pub step: Option<FailsafeStep>,
    pub result: Option<FailsafeResult>,
    /// The last failure of an earlier run that no later one has passed.
    pub failed: Option<FailsafeWhy>,
    /// Answers that said "disarmed". One that says "armed" ends the check.
    pub disarmed_reads: u32,
    pub linked: bool,
    pub lost: bool,
    pub recovered: bool,
    /// The last throttle with the radio, and the one the board has without it.
    pub throttle_before: Option<u16>,
    pub throttle_lost: Option<u16>,
    /// It came down by itself: the stick was still, and higher.
    pub throttle_fell: bool,
    #[serde(skip)]
    now: Track,
}

/// Where the answers stand. Nothing here is worth reporting.
#[derive(Debug, Clone, Default, PartialEq)]
struct Track {
    signal: Option<Signal>,
    /// Answers in a row with that signal, and the seconds they span.
    answers: u32,
    signal_s: f32,
    step_s: f32,
    silent_s: f32,
    still: u32,
    low: u32,
    rssi_seen: bool,
    rssi_zero_s: f32,
}

impl FailsafeTest {
    pub fn start(&mut self) {
        *self = Self {
            step: Some(FailsafeStep::CheckRcLink),
            failed: self.unresolved(),
            ..Self::default()
        };
    }

    pub fn reset(&mut self) {
        *self = Self {
            failed: self.unresolved(),
            ..Self::default()
        };
    }

    /// A failure stands until the check is passed: neither repeating it nor
    /// clearing it says that the board does it well now.
    pub fn unresolved(&self) -> Option<FailsafeWhy> {
        match self.result {
            Some(FailsafeResult::Failed(why)) => Some(why),
            Some(FailsafeResult::Passed) => None,
            _ => self.failed,
        }
    }

    pub fn is_running(&self) -> bool {
        self.step.is_some() && self.result.is_none()
    }

    /// Ends a check that can no longer watch. What it had seen stays.
    pub fn interrupt(&mut self, why: FailsafeWhy) {
        if self.is_running() {
            self.result = Some(FailsafeResult::Inconclusive(why));
        }
    }

    /// A new status answer (`None` if it did not come), the channels read since
    /// the one before and the seconds between both. Each answer comes once.
    pub(crate) fn observe(
        &mut self,
        status: Option<&Status>,
        channels: &[Vec<u16>],
        rssi: Option<u16>,
        dt_s: f32,
    ) {
        use FailsafeStep::*;
        let Some(step) = self.step.filter(|_| self.is_running()) else {
            return;
        };
        // Betaflight never sends a pulse outside 750-2250 us (`rx.c`,
        // `PWM_PULSE_MIN` and `PWM_PULSE_MAX`): channels like that are no data.
        let pulses =
            |c: &Vec<u16>| c.len() >= 4 && c[..4].iter().all(|us| (750..=2250).contains(us));
        let channels = if channels.iter().all(pulses) {
            channels
        } else {
            &[]
        };
        let now = &mut self.now;
        now.step_s += dt_s;
        let silent = status.is_none() || channels.is_empty();
        now.silent_s = if silent { now.silent_s + dt_s } else { 0.0 };
        if now.silent_s > SILENCE_S || (now.signal.is_some() && dt_s > SILENCE_S) {
            return self.interrupt(FailsafeWhy::NoData);
        }
        let Some(status) = status else {
            now.signal = None;
            return;
        };
        if status.armed() {
            return self.interrupt(FailsafeWhy::Armed);
        }
        self.disarmed_reads += 1;
        let signal = Signal::of(status);
        // Channels read across a change belong to neither side.
        let channels = if signal.is_some() && signal == now.signal {
            now.answers += 1;
            now.signal_s += dt_s;
            channels
        } else {
            (now.signal, now.answers, now.signal_s) = (signal, 1, 0.0);
            &[]
        };
        let sure = now.answers >= SURE && !channels.is_empty();
        let (live, lost) = match signal {
            Some(Signal::Switch) => return self.interrupt(FailsafeWhy::Switch),
            Some(Signal::Live) => (sure && channels.iter().all(|c| plausible(c)), false),
            Some(Signal::Lost) => (false, sure),
            None => (false, false),
        };
        if signal == Some(Signal::Live) && step <= TurnOffTx {
            self.follow(channels, rssi, dt_s);
        }
        let now = &self.now;
        match step {
            CheckRcLink if live => {
                self.linked = true;
                self.enter(TurnOffTx);
            }
            CheckRcLink if now.step_s > LINK_S => self.interrupt(FailsafeWhy::NoLink),
            TurnOffTx if lost => {
                self.lost = true;
                self.enter(ConfirmFailsafe);
            }
            TurnOffTx if now.step_s > LOSS_S && signal != Some(Signal::Lost) => {
                self.result = Some(if now.rssi_zero_s >= RSSI_ZERO_S {
                    FailsafeResult::Failed(FailsafeWhy::KeepsSending)
                } else {
                    FailsafeResult::Inconclusive(FailsafeWhy::NoLoss)
                });
            }
            // A dropout, not the transmitter switched off: wait for the real one.
            ConfirmFailsafe if live => {
                (self.lost, self.throttle_lost, self.now.low) = (false, None, 0);
                self.enter(TurnOffTx);
            }
            ConfirmFailsafe if lost && now.signal_s >= FALLBACK_S => {
                if let Some(&throttle) = channels.last().and_then(|c| c.get(3)) {
                    self.judge_throttle(throttle);
                }
            }
            ConfirmFailsafe if now.step_s > LOSS_S => self.interrupt(FailsafeWhy::NoData),
            TurnOnTx if live => {
                self.recovered = true;
                self.result = Some(if self.throttle_fell {
                    FailsafeResult::Passed
                } else {
                    FailsafeResult::Inconclusive(FailsafeWhy::ThrottleUnseen)
                });
            }
            TurnOnTx if now.step_s > RETURN_S => self.interrupt(FailsafeWhy::NotBack),
            _ => {}
        }
    }

    fn enter(&mut self, step: FailsafeStep) {
        self.step = Some(step);
        self.now.step_s = 0.0;
    }

    /// Where the throttle is while the radio is there, and whether it is still.
    fn follow(&mut self, channels: &[Vec<u16>], rssi: Option<u16>, dt_s: f32) {
        for &throttle in channels.iter().filter_map(|c| c.get(3)) {
            let here = |at: u16| at.abs_diff(throttle) <= STILL_US;
            if self.throttle_before.is_some_and(here) {
                self.now.still += 1;
            } else {
                (self.throttle_before, self.now.still) = (Some(throttle), 1);
            }
        }
        match rssi {
            Some(0) if self.now.rssi_seen => self.now.rssi_zero_s += dt_s,
            Some(1..) => (self.now.rssi_seen, self.now.rssi_zero_s) = (true, 0.0),
            _ => {}
        }
    }

    fn judge_throttle(&mut self, throttle: u16) {
        self.throttle_lost = Some(throttle);
        if throttle > LOW_US {
            self.now.low = 0;
            if self.now.signal_s > THROTTLE_S {
                self.result = Some(FailsafeResult::Failed(FailsafeWhy::ThrottleUp));
            }
            return;
        }
        self.now.low += 1;
        if self.now.low >= SURE {
            let fall = self.throttle_before.unwrap_or(0).saturating_sub(throttle);
            self.throttle_fell = fall >= FALL_US && self.now.still >= STILL_READS;
            self.enter(FailsafeStep::TurnOnTx);
        }
    }
}

/// Four sticks inside what Betaflight takes for a pulse (`rx_min_usec` and
/// `rx_max_usec`).
fn plausible(channels: &[u16]) -> bool {
    let sticks = channels.get(..4).unwrap_or_default();
    !sticks.is_empty() && sticks.iter().all(|us| (885..=2115).contains(us))
}

#[cfg(test)]
mod tests {
    use super::*;
    use FailsafeResult::*;
    use FailsafeStep::*;

    const LIVE: u32 = 0;
    /// Seconds between two status answers of the worker.
    const DT: f32 = 0.12;

    fn status(arming_flags: u32) -> Status {
        Status {
            arming_flags,
            ..Default::default()
        }
    }

    fn sticks(throttle: u16) -> Vec<u16> {
        vec![1500, 1500, 1500, throttle, 1000]
    }

    fn started() -> FailsafeTest {
        let mut test = FailsafeTest::default();
        test.start();
        test
    }

    /// `seconds` of answers that say the same.
    fn feed(test: &mut FailsafeTest, flags: u32, throttle: u16, seconds: f32) {
        feed_rssi(test, flags, throttle, None, seconds);
    }

    fn feed_rssi(
        test: &mut FailsafeTest,
        flags: u32,
        throttle: u16,
        rssi: Option<u16>,
        seconds: f32,
    ) {
        for _ in 0..(seconds / DT).round() as usize {
            test.observe(Some(&status(flags)), &[sticks(throttle)], rssi, DT);
        }
    }

    /// Linked, switched off, and with the throttle already judged.
    fn off(before: u16, without: u16) -> FailsafeTest {
        let mut test = started();
        feed(&mut test, LIVE, before, 2.0);
        assert_eq!(test.step, Some(TurnOffTx));
        feed(&mut test, RXLOSS, before, 0.36); // held
        feed(&mut test, RXLOSS, without, 2.4);
        test
    }

    #[test]
    fn the_offline_lesson_matches_the_bench_evidence() {
        #[derive(serde::Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Case<'a> {
            id: &'a str,
            before: u16,
            lost: u16,
            // A missing reading is an explicit null in the lesson.
            #[serde(deserialize_with = "serde::Deserialize::deserialize")]
            back: Option<u16>,
            verdict: &'a str,
        }

        let cases: [Case; 4] =
            serde_json::from_str(include_str!("../../../../ui/src/bench/lesson.json")).unwrap();
        let expected = [
            ("fall", Passed),
            ("small", Inconclusive(FailsafeWhy::ThrottleUnseen)),
            ("high", Failed(FailsafeWhy::ThrottleUp)),
            ("absent", Inconclusive(FailsafeWhy::NotBack)),
        ];
        for (case, (id, result)) in cases.into_iter().zip(expected) {
            assert_eq!(case.id, id);
            let back = matches!(id, "fall" | "small").then_some(case.before);
            assert_eq!(case.back, back, "{id}");
            let mut test = off(case.before, case.lost);
            assert!(!test.recovered, "{id}");
            if id == "high" {
                // Persistent high throttle ends the check before any return.
                assert_eq!(test.step, Some(ConfirmFailsafe));
            } else {
                assert_eq!((test.step, test.result), (Some(TurnOnTx), None), "{id}");
                if let Some(throttle) = case.back {
                    feed(&mut test, LIVE, throttle, 1.0);
                } else {
                    // The board keeps answering RXLOSS across the 60 s deadline.
                    let remaining = 60.0 - test.now.step_s;
                    feed(&mut test, RXLOSS, case.lost, remaining - DT);
                    assert!(test.is_running());
                    feed(&mut test, RXLOSS, case.lost, 2.0 * DT);
                }
            }
            assert!(test.disarmed_reads > 0 && test.linked && test.lost, "{id}");
            assert_eq!(test.throttle_before, Some(case.before), "{id}");
            assert_eq!(test.throttle_lost, Some(case.lost), "{id}");
            assert_eq!(test.throttle_fell, matches!(id, "fall" | "absent"), "{id}");
            assert_eq!(test.recovered, back.is_some(), "{id}");
            assert_eq!(test.result, Some(result), "{id}");
            let verdict = match result {
                Passed => "passed",
                Inconclusive(_) => "inconclusive",
                Failed(_) => "failed",
            };
            assert_eq!(case.verdict, verdict, "{id}");
        }
    }

    #[test]
    fn the_whole_sequence_passes_and_says_what_it_saw() {
        let mut test = off(988, 885);
        assert_eq!((test.step, test.result), (Some(TurnOnTx), None));
        feed(&mut test, LIVE, 988, 1.0);
        assert_eq!(test.result, Some(Passed));
        assert!(test.linked && test.lost && test.throttle_fell && test.recovered);
        assert_eq!(
            (test.throttle_before, test.throttle_lost),
            (Some(988), Some(885))
        );
        assert!(test.disarmed_reads > 20);
        // Nothing changes it afterwards.
        let end = test.clone();
        feed(&mut test, RXLOSS | BOXFAILSAFE, 2000, 9.0);
        test.interrupt(FailsafeWhy::Unplugged);
        assert_eq!(test, end);
    }

    #[test]
    fn it_does_nothing_until_it_is_started() {
        let mut test = FailsafeTest::default();
        feed(&mut test, LIVE, 988, 5.0);
        test.interrupt(FailsafeWhy::Unplugged);
        assert_eq!(test, FailsafeTest::default());
    }

    #[test]
    fn one_answer_alone_never_moves_it() {
        let mut test = started();
        feed(&mut test, LIVE, 988, DT);
        assert_eq!(test.step, Some(CheckRcLink));
        feed(&mut test, LIVE, 988, 2.0);
        for _ in 0..20 {
            feed(&mut test, RXLOSS, 885, DT);
            feed(&mut test, LIVE, 988, DT);
        }
        assert_eq!((test.step, test.lost), (Some(TurnOffTx), false));
    }

    #[test]
    fn missing_answers_are_neither_a_loss_nor_a_link_nor_a_return() {
        // No status: no link to start from.
        let mut test = started();
        for _ in 0..20 {
            test.observe(None, &[sticks(988)], None, DT);
        }
        assert_eq!((test.step, test.result), (Some(CheckRcLink), None));

        // No channels, or neither: not a transmitter switched off.
        for with_status in [true, false] {
            let mut test = started();
            feed(&mut test, LIVE, 988, 2.0);
            let answer = status(LIVE);
            for _ in 0..20 {
                test.observe(with_status.then_some(&answer), &[], None, DT);
            }
            assert_eq!((test.step, test.lost), (Some(TurnOffTx), false));
            for _ in 0..10 {
                test.observe(None, &[], None, DT);
            }
            assert_eq!(test.result, Some(Inconclusive(FailsafeWhy::NoData)));
        }

        // Without a status the link has not come back.
        let mut test = off(988, 885);
        for _ in 0..20 {
            test.observe(None, &[sticks(988)], None, DT);
        }
        assert!(!test.recovered && test.is_running());
    }

    #[test]
    fn a_hole_in_the_answers_ends_it_without_a_verdict() {
        let mut test = started();
        feed(&mut test, LIVE, 988, 2.0);
        test.observe(Some(&status(RXLOSS)), &[sticks(885)], None, 8.0);
        assert_eq!(test.result, Some(Inconclusive(FailsafeWhy::NoData)));
    }

    #[test]
    fn a_throttle_already_down_is_not_a_fall() {
        for (before, without) in [(1000, 1000), (988, 1000), (1000, 960)] {
            let mut test = off(before, without);
            assert_eq!(test.step, Some(TurnOnTx), "{before} -> {without}");
            feed(&mut test, LIVE, before, 1.0);
            assert_eq!(
                test.result,
                Some(Inconclusive(FailsafeWhy::ThrottleUnseen)),
                "{before} -> {without}"
            );
            // The rest was seen, and it says so.
            assert!(test.lost && test.recovered && !test.throttle_fell);
        }
    }

    #[test]
    fn a_fall_only_counts_from_a_still_stick() {
        let mut test = started();
        feed(&mut test, LIVE, 1300, 2.0);
        for throttle in [1250, 1200, 1150, 1100] {
            feed(&mut test, LIVE, throttle, DT);
        }
        feed(&mut test, RXLOSS, 1000, 2.0);
        feed(&mut test, LIVE, 1000, 1.0);
        assert_eq!(test.result, Some(Inconclusive(FailsafeWhy::ThrottleUnseen)));
    }

    #[test]
    fn a_throttle_that_stays_up_fails() {
        let test = off(1500, 1500);
        assert_eq!(test.result, Some(Failed(FailsafeWhy::ThrottleUp)));
        assert_eq!(test.step, Some(ConfirmFailsafe));
        assert_eq!(test.throttle_lost, Some(1500));
        // The board gets its 300 ms before being judged.
        let mut test = started();
        feed(&mut test, LIVE, 1500, 2.0);
        feed(&mut test, RXLOSS, 1500, 0.6);
        assert_eq!(test.result, None);
        feed(&mut test, RXLOSS, 885, 0.6);
        assert_eq!((test.step, test.throttle_fell), (Some(TurnOnTx), true));
    }

    #[test]
    fn an_armed_board_ends_it_at_any_step() {
        let armed = Status {
            mode_flags: 1,
            ..Default::default()
        };
        for mut test in [started(), off(988, 885)] {
            test.observe(Some(&armed), &[sticks(988)], None, DT);
            assert_eq!(test.result, Some(Inconclusive(FailsafeWhy::Armed)));
        }
    }

    #[test]
    fn a_failsafe_switch_is_not_a_lost_radio() {
        let mut test = started();
        feed(&mut test, LIVE, 988, 2.0);
        feed(&mut test, RXLOSS | BOXFAILSAFE, 885, DT);
        assert_eq!(test.result, Some(Inconclusive(FailsafeWhy::Switch)));
        assert!(!test.lost);
    }

    #[test]
    fn a_failsafe_still_clearing_is_not_a_link() {
        let mut test = started();
        feed(&mut test, FAILSAFE, 988, 5.0);
        assert_eq!((test.step, test.linked), (Some(CheckRcLink), false));
    }

    #[test]
    fn a_loss_nobody_reports_is_a_failure_only_if_the_signal_went() {
        // Perhaps nobody switched the transmitter off.
        let mut test = started();
        feed_rssi(&mut test, LIVE, 988, Some(700), LOSS_S + 1.0);
        assert_eq!(test.result, Some(Inconclusive(FailsafeWhy::NoLoss)));
        // A radio that never gave an RSSI proves nothing with a zero.
        let mut test = started();
        feed_rssi(&mut test, LIVE, 988, Some(0), LOSS_S + 1.0);
        assert_eq!(test.result, Some(Inconclusive(FailsafeWhy::NoLoss)));
        // It was there, it went, and the channels kept coming.
        let mut test = started();
        feed_rssi(&mut test, LIVE, 988, Some(700), 5.0);
        feed_rssi(&mut test, LIVE, 988, Some(0), LOSS_S);
        assert_eq!(test.result, Some(Failed(FailsafeWhy::KeepsSending)));
        assert_eq!(test.step, Some(TurnOffTx));
    }

    #[test]
    fn a_dropout_goes_back_to_waiting_for_the_switch_off() {
        let mut test = started();
        feed(&mut test, LIVE, 988, 2.0);
        feed(&mut test, RXLOSS, 988, 0.48);
        assert_eq!(test.step, Some(ConfirmFailsafe));
        feed(&mut test, LIVE, 988, 0.6);
        assert_eq!((test.step, test.lost), (Some(TurnOffTx), false));
        feed(&mut test, RXLOSS, 885, 2.0);
        feed(&mut test, LIVE, 988, 1.0);
        assert_eq!(test.result, Some(Passed));
    }

    #[test]
    fn every_wait_has_an_end() {
        let mut test = started();
        feed(&mut test, RXLOSS, 885, LINK_S + 1.0);
        assert_eq!(test.result, Some(Inconclusive(FailsafeWhy::NoLink)));
        let mut test = off(988, 885);
        feed(&mut test, RXLOSS, 885, RETURN_S + 1.0);
        assert_eq!(test.result, Some(Inconclusive(FailsafeWhy::NotBack)));
        assert!(test.lost && test.throttle_fell && !test.recovered);
    }

    #[test]
    fn channels_out_of_range_are_not_a_link() {
        let mut test = started();
        for _ in 0..20 {
            test.observe(Some(&status(LIVE)), &[vec![0; 16]], None, DT);
            test.observe(Some(&status(LIVE)), &[vec![1500, 1500]], None, DT);
        }
        assert_eq!((test.step, test.linked), (Some(CheckRcLink), false));
    }
}
