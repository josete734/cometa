//! Observational pre-arm check for a spring-centred Legion in ANGLE.
//! Only a decoded 0x1e advances it. Link statistics and UI repaints cannot.
//! No feedback into pilot axes and no decision about an existing uplink.
use std::time::{Duration, Instant};

const MAX_GAP: Duration = Duration::from_millis(400);
const WINDOW: Duration = Duration::from_secs(2);

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum AngleLevel {
    #[default]
    Waiting,
    Measuring,
    Tilted,
    Stable,
}

impl AngleLevel {
    pub fn message(self) -> &'static str {
        match self {
            Self::Waiting=>"ANGLE · Esperando lecturas recientes de inclinación",
            Self::Measuring=>"ANGLE · Deja el dron quieto y nivelado durante 2 segundos",
            Self::Tilted=>"ANGLE · Inclinación de 1° o más. Comprueba el apoyo y el nivel por USB antes de armar.",
            Self::Stable=>"ANGLE · Nivel estable en reposo. No mantiene la posición.",
        }
    }

    pub fn block(self) -> Option<&'static str> {
        (self != Self::Stable).then(|| self.message())
    }
}

#[derive(Default)]
pub(super) struct Window {
    last: Option<Instant>,
    start: Option<Instant>,
    low: [f64; 2],
    high: [f64; 2],
    count: u32,
    result: AngleLevel,
}

impl Window {
    pub fn sample(&mut self, now: Instant, axes: [f64; 2]) {
        if !axes.iter().all(|v| v.is_finite()) {
            *self = Self::default();
            return;
        }
        let previous = self.last.replace(now);
        if axes.iter().any(|v| v.abs() >= 1.) {
            self.start = None;
            self.result = AngleLevel::Tilted;
            return;
        }
        for (i, &v) in axes.iter().enumerate() {
            self.low[i] = self.low[i].min(v);
            self.high[i] = self.high[i].max(v);
        }
        // A batch of frames in a single USB read represents one observation.
        // Still check each frame for a tilt or an excessive range.
        if self.start.is_none()
            || previous.is_none_or(|t| now.saturating_duration_since(t) > MAX_GAP)
            || (0..2).any(|i| self.high[i] - self.low[i] > 0.5)
        {
            self.start = Some(now);
            self.low = axes;
            self.high = axes;
            self.count = 1;
            self.result = AngleLevel::Measuring;
            return;
        }
        if previous == Some(now) {
            return;
        }
        self.count = self.count.saturating_add(1);
        if self.count >= 8
            && self
                .start
                .is_some_and(|t| now.saturating_duration_since(t) >= WINDOW)
        {
            self.result = AngleLevel::Stable;
        }
    }

    pub fn status(&self, now: Instant) -> AngleLevel {
        if self
            .last
            .is_none_or(|t| now.saturating_duration_since(t) > MAX_GAP)
        {
            AngleLevel::Waiting
        } else {
            self.result
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stable_requires_fresh_independent_frames_over_two_seconds() {
        let start = Instant::now();
        let mut w = Window::default();
        for _ in 0..50 {
            w.sample(start, [0., 0.]);
        }
        assert_eq!(w.status(start), AngleLevel::Measuring);
        assert_eq!(w.status(start + WINDOW), AngleLevel::Waiting);
        for i in 0..20 {
            let at = start + WINDOW + Duration::from_millis(i * 100);
            w.sample(at, [0.25, 0.]);
            assert!(w.status(at).block().is_some());
        }
        let now = start + WINDOW * 2;
        w.sample(now, [0.25, 0.]);
        assert_eq!(w.status(now), AngleLevel::Stable);
        assert_eq!(
            w.status(now + Duration::from_millis(401)),
            AngleLevel::Waiting
        );
        w.sample(now + Duration::from_millis(420), [0.25, 0.]);
        assert_eq!(
            w.status(now + Duration::from_millis(420)),
            AngleLevel::Measuring
        );
    }

    #[test]
    fn both_axes_motion_and_partial_or_bad_samples_invalidate_level() {
        let start = Instant::now();
        for tilt in [[2.1, -0.3], [0., -1.], [-1., 0.], [0.2, 1.]] {
            let mut w = Window::default();
            for i in 0..=20 {
                w.sample(start + Duration::from_millis(100 * i), [0., 0.]);
            }
            let now = start + WINDOW;
            assert_eq!(w.status(now).block(), None);
            w.sample(now, tilt);
            assert_eq!(w.status(now), AngleLevel::Tilted);
            w.sample(now, [0., 0.]);
            assert_eq!(w.status(now), AngleLevel::Measuring);
            for i in 1..=30 {
                w.sample(
                    now + Duration::from_millis(100 * i),
                    [0., if i % 2 == 0 { 0.4 } else { -0.4 }],
                );
            }
            let end = now + Duration::from_secs(3);
            assert_eq!(w.status(end), AngleLevel::Measuring);
            w.sample(end, [0., f64::NAN]);
            assert_eq!(w.status(end), AngleLevel::Waiting);
        }
    }
}
