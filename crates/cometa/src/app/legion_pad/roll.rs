//! Lateral stick check on an independent, offline XInput reader. Consume
//! polls here, before a brief excursion can disappear between two UI frames.
//! No serial port, session, controller writes or learned offsets.
use super::{released, GamepadReading};
use std::time::{Duration, Instant};

// A brief roll pulse (up to 250 ms) must not complete a requested hold.
const HOLD_MS: u64 = 300;
const MAX_RETURN: Duration = Duration::from_millis(350);

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
enum Step {
    #[default]
    Idle,
    Settle,
    Still,
    Throttle,
    ReleaseThrottle,
    Right,
    ReleaseRight,
    Left,
    ReleaseLeft,
    Finished,
    RestMotion,
    Coupling,
    Overshoot,
    ReturnMotion,
    SlowReturn,
    Interrupted,
}

#[derive(Default)]
pub(super) struct RollCheck {
    step: Step,
    since: Option<Instant>,
    held: Option<Instant>,
    last: Option<Instant>,
    zone: f64,
    mode_one: bool,
    inverted: bool,
    returning: Option<Instant>,
    reached_zone: bool,
    closest: f64,
    max_gap: Duration,
    polls: u32,
    left: f64,
    right: f64,
    fault: Option<(Step, Instant)>,
    reported: bool,
}

impl RollCheck {
    pub fn start(&mut self, zone: f64, mode_one: bool, inverted: bool) {
        *self = Self {
            zone,
            mode_one,
            inverted,
            ..Self::default()
        };
        self.step = Step::Settle;
    }

    fn enter(&mut self, step: Step, now: Instant) {
        self.step = step;
        self.since = Some(now);
        self.returning = None;
        self.reached_zone = false;
        self.closest = 1.;
        self.held = None;
    }

    pub fn waiting_for_center(&self) -> bool {
        matches!(
            self.step,
            Step::Settle | Step::ReleaseThrottle | Step::ReleaseLeft | Step::ReleaseRight
        )
    }

    pub fn running(&self) -> bool {
        use Step::*;
        matches!(
            self.step,
            Settle | Still | Throttle | ReleaseThrottle | Right | Left | ReleaseLeft | ReleaseRight
        )
    }

    pub fn interrupt(&mut self) {
        if self.running() {
            self.step = Step::Interrupted;
        }
    }

    pub fn report(&mut self) -> Option<String> {
        if self.step == Step::Idle || self.running() || self.reported {
            return None;
        }
        self.reported = true;
        Some(format!("[pad] roll_check result={:?} polls={} left={:.3} right={:.3} deadzone={:.3} mode_one={} inverted={} max_gap_ms={}",
            self.step,self.polls,-self.left,self.right,self.zone,self.mode_one,self.inverted,self.max_gap.as_millis()))
    }

    fn sustained(&mut self, condition: bool, now: Instant, millis: u64) -> bool {
        if !condition {
            self.held = None;
            return false;
        }
        now.saturating_duration_since(*self.held.get_or_insert(now))
            >= Duration::from_millis(millis)
    }

    // Exclude requested travel, then watch both sides after first centre.
    // Keep a short tail so the report includes the peak, not just the first
    // reading to cross the deadzone.
    fn watch(&mut self, x: f64, issue: Step, now: Instant) -> bool {
        self.left = self.left.min(x);
        self.right = self.right.max(x);
        if x.abs() > self.zone {
            self.fault.get_or_insert((issue, now));
        }
        if let Some((reason, at)) = self.fault {
            if now.duration_since(at) >= Duration::from_millis(350) {
                self.enter(reason, now);
            }
            return true;
        }
        false
    }

    pub fn observe(&mut self, now: Instant, p: GamepadReading) {
        use Step::*;
        if !self.running() {
            return;
        }
        if let Some(last) = self.last {
            if now <= last {
                return;
            }
            self.max_gap = self.max_gap.max(now.duration_since(last));
            if self.max_gap > Duration::from_millis(40) {
                self.interrupt();
                return;
            }
        }
        self.last = Some(now);
        self.polls += 1;
        let elapsed = now.duration_since(*self.since.get_or_insert(now));
        if elapsed > Duration::from_secs(15)
            || ![p.lx, p.ly, p.rx, p.ry, p.lt, p.rt]
                .iter()
                .all(|v| v.is_finite() && v.abs() <= 1.)
        {
            self.interrupt();
            return;
        }
        let quiet = released(p) && p.rx.abs() <= self.zone;
        let free = p.buttons == 0 && p.lt < 0.1 && p.rt < 0.1;
        if self.mode_one
            && matches!(self.step, Right | Left | ReleaseRight | ReleaseLeft)
            && p.ry.abs() > 0.1
        {
            self.interrupt();
            return;
        }
        match self.step {
            Settle => {
                if self.sustained(quiet, now, 500) {
                    self.enter(Still, now);
                }
            }
            Still => {
                if self.watch(p.rx, RestMotion, now) {
                    return;
                }
                if !free || p.lx.abs() > 0.1 || p.ly.abs() > 0.1 || p.ry.abs() > 0.1 {
                    self.interrupt();
                } else if elapsed >= Duration::from_secs(3) {
                    self.enter(if self.mode_one { Right } else { Throttle }, now);
                }
            }
            Throttle | ReleaseThrottle => {
                if self.watch(p.rx, Coupling, now) {
                    return;
                }
                if !free || p.ry.abs() > 0.1 || p.lx.abs() > 0.1 {
                    self.interrupt();
                    return;
                }
                let gas = if self.inverted { -p.ly } else { p.ly };
                if self.step == Throttle {
                    if self.sustained(gas <= -0.95, now, HOLD_MS) {
                        self.enter(ReleaseThrottle, now);
                    }
                } else if self.sustained(quiet, now, 650) {
                    self.enter(Right, now);
                }
            }
            Right | Left => {
                let sign = if self.step == Right { 1. } else { -1. };
                // The user may simply have followed the wrong direction.
                // Do not attribute that to motion at rest.
                if p.rx * sign < -self.zone {
                    self.interrupt();
                    return;
                }
                let endpoint = free
                    && sign * p.rx >= 0.8
                    && p.ry.abs() < 0.3
                    && p.lx.abs() < 0.1
                    && p.ly.abs() < 0.1;
                if self.sustained(endpoint, now, HOLD_MS) {
                    self.enter(
                        if self.step == Right {
                            ReleaseRight
                        } else {
                            ReleaseLeft
                        },
                        now,
                    );
                }
            }
            ReleaseRight | ReleaseLeft => {
                if !free || p.lx.abs() > 0.1 || p.ly.abs() > 0.1 || p.ry.abs() > 0.3 {
                    self.interrupt();
                    return;
                }
                let from_right = self.step == ReleaseRight;
                let along = if from_right { p.rx } else { -p.rx };
                if along < 0.8 {
                    self.returning.get_or_insert(now);
                }
                // A spring can bounce back out on the original side too.
                self.closest = self.closest.min(along);
                self.reached_zone |= p.rx.abs() <= self.zone;
                // Near the endpoint a grip adjustment is not a return.
                let rebound = self.closest <= 0.5 && along - self.closest > self.zone;
                let watched = if along <= 0. || self.reached_zone || rebound {
                    p.rx
                } else {
                    0.
                };
                let reason = if along < 0. { Overshoot } else { ReturnMotion };
                if self.watch(watched, reason, now) {
                    return;
                }
                if self
                    .returning
                    .is_some_and(|at| now.duration_since(at) > MAX_RETURN)
                {
                    self.enter(SlowReturn, now);
                    return;
                }
                if quiet {
                    self.returning = None;
                }
                if self.sustained(quiet, now, 900) {
                    self.enter(if from_right { Left } else { Finished }, now);
                }
            }
            _ => {}
        }
    }

    pub fn view(&self) -> serde_json::Value {
        use crate::i18n::t;
        use Step::*;
        let (status,words)=match self.step {
            Idle=>("idle",""),
            Settle=>("running","Suelta todos los controles para empezar."),
            Still=>("running","Deja las dos palancas quietas durante 3 segundos."),
            Throttle if self.inverted=>("running","Sube solo la palanca izquierda hasta el tope y mantenla ahí."),
            Throttle=>("running","Baja solo la palanca izquierda hasta el tope y mantenla ahí."),
            ReleaseThrottle=>("running","Suelta las palancas, los gatillos y los botones."),
            Right=>("running","Lleva la palanca derecha a la derecha y mantenla ahí."),
            Left=>("running","Lleva la palanca derecha a la izquierda y mantenla ahí."),
            ReleaseRight|ReleaseLeft=>("running","Suelta la palanca derecha y deja que vuelva sola."),
            Finished=>("done","Prueba terminada sin pulsos laterales fuera de la zona muerta."),
            RestMotion=>("warn","Movimiento lateral en reposo. Repite la prueba sin tocar las palancas."),
            Coupling=>("warn","Movimiento lateral durante la prueba del gas. Repite sin tocar la palanca derecha."),
            Overshoot=>("warn","La palanca cruzó el centro al volver. Revisa el rebote."),
            ReturnMotion=>("warn","Al volver, la palanca rebotó hacia el mismo lado."),
            SlowReturn=>("warn","Vuelta al centro lenta o incompleta. Repite dejando la palanca suelta."),
            Interrupted=>("warn","Prueba interrumpida. Suelta los controles y repite."),
        };
        serde_json::json!({"state":status,"prompt":t(words),"polls":self.polls,
          "left":(-self.left*100.).round() as u32,"right":(self.right*100.).round() as u32})
    }
}

#[cfg(test)]
mod tests {
    use super::super::reading;
    use super::*;

    struct Rig {
        check: RollCheck,
        now: Instant,
    }
    impl Rig {
        fn new(mode_one: bool) -> Self {
            let mut check = RollCheck::default();
            check.start(0.1, mode_one, false);
            Self {
                check,
                now: Instant::now(),
            }
        }
        fn feed(&mut self, ms: u64, roll: f64, throttle: f64) {
            for _ in (0..ms).step_by(8) {
                self.now += Duration::from_millis(8);
                let p = GamepadReading {
                    rx: roll,
                    ly: throttle,
                    ..reading(0, 0, [0; 4], [0; 2], 0)
                };
                self.check.observe(self.now, p);
            }
        }
    }

    #[test]
    fn early_rebounds_and_mode_one_throttle_do_not_pass() {
        let mut r = Rig::new(true);
        r.feed(3600, 0., 0.);
        r.feed(380, 1., 0.);
        r.feed(8, 0.12, 0.);
        r.feed(8, 0.99, 0.);
        r.feed(1000, 0., 0.);
        assert_eq!(r.check.step, Step::ReturnMotion);

        let mut r = Rig::new(true);
        r.feed(3600, 0., 0.);
        r.check.observe(
            r.now + Duration::from_millis(8),
            GamepadReading {
                rx: 1.,
                ry: 0.21,
                ..reading(0, 0, [0; 4], [0; 2], 0)
            },
        );
        assert_eq!(r.check.step, Step::Interrupted);
    }

    #[test]
    fn endpoint_adjustment_is_not_a_rebound_and_mode_one_checks_both_directions() {
        let mut r = Rig::new(true);
        r.feed(3600, 0., 0.);
        r.feed(380, 1., 0.);
        r.feed(8, 0.79, 0.);
        r.feed(8, 0.91, 0.);
        r.feed(1000, 0., 0.);
        assert_eq!(r.check.step, Step::Left);
        for step in [
            Step::Left,
            Step::ReleaseLeft,
            Step::Right,
            Step::ReleaseRight,
        ] {
            for ry in [0.1, -0.1, 0.11, -0.11] {
                let mut r = Rig::new(true);
                r.check.enter(step, r.now);
                r.check.observe(
                    r.now,
                    GamepadReading {
                        ry,
                        ..reading(0, 0, [0; 4], [0; 2], 0)
                    },
                );
                assert_eq!(r.check.step == Step::Interrupted, ry.abs() > 0.1);
            }
        }
    }

    #[test]
    fn full_offline_sequence_excludes_the_requested_movements() {
        let mut r = Rig::new(false);
        r.feed(3600, 0., 0.);
        assert_eq!(r.check.step, Step::Throttle);
        r.feed(400, 0.07, -1.);
        r.feed(750, 0., 0.);
        assert_eq!(r.check.step, Step::Right);
        r.feed(380, 1., 0.);
        r.feed(1000, 0., 0.);
        assert_eq!(r.check.step, Step::Left);
        r.feed(380, -1., 0.);
        r.feed(1000, 0., 0.);
        assert_eq!(r.check.step, Step::Finished);
        assert_eq!((r.check.left, r.check.right), (0., 0.07));
        assert!(r.check.report().unwrap().contains("Finished"));
        assert!(r.check.report().is_none());
    }

    #[test]
    fn one_poll_or_short_impulses_between_ui_frames_are_not_lost() {
        for ms in [8, 140, 229] {
            let mut r = Rig::new(false);
            r.feed(850, 0., 0.);
            r.feed(ms, -0.99, 0.);
            r.feed(400, 0., 0.);
            assert_eq!(r.check.step, Step::RestMotion);
            assert_eq!(r.check.left, -0.99);
            assert!(r.check.report().is_some());
            r.check.start(0.1, false, false);
            assert_eq!((r.check.polls, r.check.left), (0, 0.));
            assert!(r.check.report().is_none());
        }
    }

    #[test]
    fn throttle_motion_and_both_rebounds_have_separate_diagnoses() {
        let mut r = Rig::new(false);
        r.feed(3600, 0., 0.);
        r.feed(24, -0.6, -0.9);
        r.feed(380, 0., 0.);
        assert_eq!(r.check.step, Step::Coupling);
        for sign in [1., -1.] {
            let mut r = Rig::new(true);
            r.feed(3600, 0., 0.);
            assert_eq!(r.check.step, Step::Right);
            if sign < 0. {
                r.feed(380, 1., 0.);
                r.feed(1000, 0., 0.);
            }
            r.feed(380, sign, 0.);
            r.feed(16, -sign * 0.16, 0.);
            r.feed(60, -sign * 0.47, 0.);
            r.feed(400, 0., 0.);
            assert_eq!(r.check.step, Step::Overshoot);
            assert_eq!(r.check.left + r.check.right, -sign * 0.47);
        }
    }

    #[test]
    fn a_brief_spike_is_not_a_requested_hold_and_throttle_follows_inversion() {
        for inverted in [false, true] {
            let mut r = Rig::new(false);
            r.check.start(0.1, false, inverted);
            r.feed(3600, 0., 0.);
            let gas = if inverted { 1. } else { -1. };
            r.feed(480, 0., -gas);
            for ms in [8, 140, 229] {
                r.feed(ms, 0., gas);
                r.feed(800, 0., 0.);
                assert_eq!(r.check.step, Step::Throttle);
            }
            r.feed(380, 0., gas);
            assert_eq!(r.check.step, Step::ReleaseThrottle);
            r.feed(800, 0., 0.);
            for ms in [8, 140, 229] {
                r.feed(ms, 1., 0.);
                r.feed(1000, 0., 0.);
                assert_eq!(r.check.step, Step::Right);
            }
        }
    }

    #[test]
    fn a_second_excursion_on_the_original_side_is_not_a_clean_return() {
        for sign in [1., -1.] {
            for ms in [8, 140, 229] {
                let mut r = Rig::new(true);
                r.feed(3600, 0., 0.);
                if sign < 0. {
                    r.feed(380, 1., 0.);
                    r.feed(1000, 0., 0.);
                }
                r.feed(380, sign, 0.);
                r.feed(100, 0., 0.);
                r.feed(ms, sign * 0.99, 0.);
                r.feed(1100, 0., 0.);
                assert_eq!(r.check.step, Step::ReturnMotion);
                assert_eq!(r.check.left + r.check.right, sign * 0.99);
            }
        }
    }

    #[test]
    fn slow_or_incomplete_return_and_missing_samples_never_pass() {
        for residual in [0.05, 0.5] {
            let mut r = Rig::new(true);
            r.check.start(0.03, true, false);
            r.feed(3600, 0., 0.);
            r.feed(380, 1., 0.);
            r.feed(1000, residual, 0.);
            assert_eq!(r.check.step, Step::SlowReturn);
        }
        let mut r = Rig::new(true);
        r.feed(3600, 0., 0.);
        r.feed(380, 1., 0.);
        r.now += Duration::from_millis(40);
        r.feed(1000, 0., 0.);
        assert_eq!(r.check.step, Step::Interrupted);
    }

    #[test]
    fn gaps_timeout_invalid_input_and_wrong_direction_never_pass() {
        let mut r = Rig::new(false);
        r.feed(700, 0., 0.);
        r.now += Duration::from_millis(81);
        r.feed(16, 0., 0.);
        assert_eq!(r.check.step, Step::Interrupted);
        for (ms, x) in [(16, f64::NAN), (16, -1.), (15100, 0.)] {
            let mut r = Rig::new(true);
            r.feed(3600, 0., 0.);
            r.feed(ms, x, 0.);
            assert_eq!(r.check.step, Step::Interrupted);
        }
    }
}
