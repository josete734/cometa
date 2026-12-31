//! A manual exercise in the workshop. Observe committed physics steps only,
//! never camera interpolation, elapsed wall time or the pilot's controls.
use super::{round, t, Flight, Issue, Pose, Sim, SimProfile, Trace, Track};
use serde_json::{json, Value};

// The orange trim spans n=3.84..4.16. Count the crossing only once the
// whole prop guard has cleared it. The near edge of the table is n=6.32.
const FRONT: f64 = 3.84;
const BACK: f64 = 4.16;
const TABLE: f64 = 6.32;
const LOW: f64 = 0.7;
const HIGH: f64 = 1.7;
const HALF_WIDTH: f64 = 0.95;
const HOLD_S: f64 = 1.;

pub(super) fn eligible(sim: &Sim) -> bool {
    sim.workshop()
        && sim.interior() == cometa_core::interiors::Interior::Workshop
        && sim.profile() == SimProfile::MeteorElrs
}

// One indoor Meteor course, always still air. Keep the two stick curves
// separate. All clean stops tie, so the first completion keeps the record.
pub(super) type Bests = [Option<Trace>; 2];

#[derive(Default, Debug, PartialEq, Eq, Clone, Copy)]
enum Step {
    #[default]
    Lift,
    Door,
    Brake,
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
enum Outcome {
    Complete,
    Contact,
    Early,
    OffCenter,
    Height,
    Overshot,
    Landed,
}

impl Outcome {
    fn detail(self) -> &'static str {
        match self {
            Self::Complete => t("Has cruzado sin tocar nada y has frenado antes de la mesa."),
            Self::Contact => t("Has tocado un obstáculo. Entra más despacio."),
            Self::Early => t("Mantén la altura sobre la H antes de avanzar."),
            Self::OffCenter => t("Pasa por el centro de la puerta naranja."),
            Self::Height => t("Cruza entre 0,7 y 1,7 m de altura."),
            Self::Overshot => t("Has llegado hasta la mesa. Empieza a frenar en la puerta."),
            Self::Landed => t("El ejercicio termina en el aire, antes de la mesa."),
        }
    }
}

#[derive(Default)]
pub(super) struct Crossing {
    step: Step,
    held: f64,
    previous: [f64; 3],
    outcome: Option<Outcome>,
    track: Track,
    angle: bool,
    rehearsal: bool,
}

impl Crossing {
    pub(super) fn new(sim: &Sim, bests: &Bests) -> Self {
        let angle = sim.meteor_angle_curve;
        let mut track = Track {
            ghost: bests[usize::from(angle)].clone(),
            ..Default::default()
        };
        let p = sim.pose();
        track.record(&p, p.time, 0., false);
        Self {
            track,
            angle,
            ..Default::default()
        }
    }

    pub(super) fn finished(&self) -> bool {
        self.outcome.is_some()
    }

    fn comparable(&self, sim: &Sim) -> bool {
        !self.rehearsal
            && !sim.automatic_landing()
            && !sim.wind_enabled()
            && !sim.sport
            && self.angle == sim.meteor_angle_curve
    }

    pub(super) fn observe(&mut self, sim: &Sim, dt: f64, bests: &mut Bests) {
        if self.finished() || !dt.is_finite() || dt <= 0. || !sim.engaged() {
            return;
        }
        self.rehearsal = !self.comparable(sim);
        let p = sim.pose();
        let contact = sim.crashed() || sim.in_contact() || sim.contact_count() > 0;
        // A crash can be followed by a fall. Pin the contact where it
        // happened, even though we wait for the ground to end the attempt.
        if contact && self.track.events.is_empty() {
            self.track.observe(&p, p.time, Some(Issue::Contact));
        }
        self.update(sim, &p, dt, contact);
        self.track.record(&p, p.time, 0., self.finished());
        if self.outcome == Some(Outcome::Complete) && !self.rehearsal {
            bests[usize::from(self.angle)].get_or_insert_with(|| self.track.trace());
        }
    }

    fn update(&mut self, sim: &Sim, p: &Pose, dt: f64, contact: bool) {
        // Let the simulated fall finish before the results take over.
        if sim.crashed() && sim.airborne() {
            return;
        }
        if contact {
            self.outcome = Some(Outcome::Contact);
            return;
        }
        // Moving a stick on the pad is not a takeoff. In manual mode the
        // motors can be running on the floor even in the Flying phase.
        if sim.phase() == Flight::Landed && self.step == Step::Lift {
            return;
        }
        if sim.phase() != Flight::Flying || (self.step != Step::Lift && p.up <= 0.025) {
            self.outcome = Some(Outcome::Landed);
            return;
        }
        self.sample([p.e, p.n, p.up], sim.hull_radius(), dt.min(0.1));
    }

    fn can_review(&self, sim: &Sim) -> bool {
        eligible(sim)
            && (self.finished() || self.previous[2] > 0.025)
            && self.track.points.len() > 1
    }

    pub(super) fn route(&self, sim: &Sim) -> Value {
        if !self.can_review(sim) {
            return Value::Null;
        }
        let p = sim.pose();
        let samples = self.track.samples(&p, p.time, 0.);
        self.track.review(
            &samples,
            &[[0., (FRONT + BACK) / 2.]],
            &[],
            self.comparable(sim),
        )
    }

    fn sample(&mut self, pos: [f64; 3], radius: f64, dt: f64) {
        let [e, n, z] = pos;
        let [x, y, h] = std::mem::replace(&mut self.previous, pos);
        let front = FRONT - radius;
        let back = BACK + radius;
        let level = (LOW..=HIGH).contains(&z);
        // Keep a slow fly-through from counting as a stop. A correction that
        // leaves the pocket resets just the current hold, never the crossing.
        let steady = (e - x).hypot(n - y) <= 0.5 * dt && (z - h).abs() <= 0.6 * dt;
        match self.step {
            Step::Lift => {
                if n >= front {
                    self.outcome = Some(Outcome::Early);
                } else if self.hold(level && e.hypot(n) <= 1. && steady, dt) {
                    self.step = Step::Door;
                    self.held = 0.;
                }
            }
            Step::Door => {
                // Check both ends of the part of this segment inside the
                // doorway, even if a single step spans the whole frame.
                if n.max(y) < front {
                    return;
                }
                for plane in [front, back] {
                    let a = if n == y {
                        1.
                    } else {
                        ((plane - y) / (n - y)).clamp(0., 1.)
                    };
                    if (x + a * (e - x)).abs() > HALF_WIDTH {
                        self.outcome = Some(Outcome::OffCenter);
                        return;
                    }
                    if !(LOW..=HIGH).contains(&(h + a * (z - h))) {
                        self.outcome = Some(Outcome::Height);
                        return;
                    }
                }
                if n >= back {
                    self.step = Step::Brake;
                }
            }
            Step::Brake => {
                if n < back {
                    self.step = Step::Door;
                    self.held = 0.;
                } else if n >= TABLE - radius {
                    self.outcome = Some(Outcome::Overshot);
                } else if self.hold(
                    level && e.abs() <= 0.8 && (4.6..=5.8).contains(&n) && steady,
                    dt,
                ) {
                    self.outcome = Some(Outcome::Complete);
                }
            }
        }
    }

    fn hold(&mut self, ok: bool, dt: f64) -> bool {
        self.held = if ok { self.held + dt } else { 0. };
        self.held + 1e-9 >= HOLD_S
    }

    fn cue(&self) -> &'static str {
        let [e, n, z] = self.previous;
        if z < LOW {
            return t("Sube un poco");
        }
        if z > HIGH {
            return t("Baja un poco");
        }
        match self.step {
            Step::Lift if e.hypot(n) > 1. => t("Vuelve a la H"),
            Step::Lift => t("Mantén la altura sobre la H durante 1 s."),
            Step::Door if e.abs() > HALF_WIDTH => t("Pasa por el centro de la puerta naranja."),
            Step::Door if n < 3. => t("Cruza despacio entre 0,7 y 1,7 m."),
            Step::Door => t("Empieza a frenar"),
            Step::Brake if n > 5.8 => t("Aléjate un poco de la mesa"),
            Step::Brake if n < 4.6 => t("Acércate un poco a la mesa"),
            Step::Brake if e.abs() > 0.8 => t("Céntrate frente a la mesa"),
            Step::Brake if self.held > 0. => t("Quieto aquí"),
            Step::Brake => t("Frena y mantén la altura durante 1 s."),
        }
    }

    pub(super) fn view(&self, sim: &Sim, hint: Option<&str>) -> Value {
        let p = sim.pose();
        let progress = if self.step == Step::Door {
            (p.n / (BACK + sim.hull_radius())).clamp(0., 0.99)
        } else {
            (self.held / HOLD_S).min(1.)
        };
        let cue = if let Some(outcome) = self.outcome {
            outcome.detail()
        } else if sim.crashed() {
            t("El dron ha chocado")
        } else {
            hint.unwrap_or_else(|| self.cue())
        };
        json!({
            "step": self.step as u8,
            "canReview": self.can_review(sim),
            "progress": round(progress),
            "height": round(p.up),
            "cue": cue,
            "complete": self.outcome.map(|end| end == Outcome::Complete),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RADIUS: f64 = 0.064;

    #[test]
    fn a_stick_curve_never_borrows_the_other_curves_record() {
        let mut sim = Sim::new(&cometa_core::demo::demo_snapshot());
        sim.set_profile(SimProfile::MeteorElrs);
        sim.reset_at_home(true, true);
        let records: Bests = [Some(Trace::from([[0., 0.], [0.2, 5.]])), None];
        let first = Crossing::new(&sim, &records);
        assert!(first.track.ghost.is_some());
        sim.meteor_angle_curve = true;
        assert!(!first.comparable(&sim));
        let alternate = Crossing::new(&sim, &records);
        assert!(alternate.comparable(&sim));
        assert!(alternate.track.ghost.is_none());
    }

    fn approach() -> Crossing {
        let mut run = Crossing::default();
        for _ in 0..100 {
            run.sample([0., 0., 1.2], RADIUS, 0.01);
        }
        assert_eq!(run.step, Step::Lift);
        run.sample([0., 0., 1.2], RADIUS, 0.01);
        assert_eq!(run.step, Step::Door);
        run
    }

    #[test]
    fn the_entire_guard_must_pass_through_the_frame_at_the_right_height() {
        let mut early = Crossing::default();
        early.sample([0., FRONT, 1.2], RADIUS, 0.01);
        assert_eq!(early.outcome, Some(Outcome::Early));
        for (point, reason) in [
            ([1., 4., 1.2], Outcome::OffCenter),
            ([0., 4., 1.75], Outcome::Height),
            ([0., 4., 0.65], Outcome::Height),
        ] {
            let mut run = approach();
            run.sample(point, RADIUS, 0.01);
            assert_eq!(run.outcome, Some(reason));
        }
        let mut run = approach();
        run.sample([0., BACK, 1.2], RADIUS, 0.01);
        assert_eq!(run.step, Step::Door);
        run.sample([0., BACK + RADIUS, 1.2], RADIUS, 0.01);
        assert_eq!(run.step, Step::Brake);
        run.sample([0., 4., 1.2], RADIUS, 0.01);
        assert_eq!(run.step, Step::Door);
        run.sample([1., BACK + RADIUS, 1.2], RADIUS, 0.01);
        assert_eq!(run.outcome, Some(Outcome::OffCenter));
    }

    #[test]
    fn braking_requires_an_uninterrupted_stop_in_the_zone() {
        let mut run = approach();
        run.sample([0., 4.5, 1.2], RADIUS, 0.01);
        for i in 0..120 {
            run.sample([0., 4.6 + f64::from(i) * 0.009, 1.2], RADIUS, 0.01);
        }
        assert_eq!(run.held, 0.);
        for _ in 0..80 {
            run.sample([0., 5., 1.2], RADIUS, 0.01);
        }
        assert!(run.held > 0.7 && !run.finished());
        run.sample([0., 5., 1.8], RADIUS, 0.01);
        assert_eq!(run.held, 0.);
        assert_eq!(run.step, Step::Brake);
        for _ in 0..100 {
            run.sample([0., 5., 1.2], RADIUS, 0.01);
        }
        assert!(!run.finished());
        run.sample([0., 5., 1.2], RADIUS, 0.01);
        assert_eq!(run.outcome, Some(Outcome::Complete));

        let mut late = approach();
        late.sample([0., 4.5, 1.2], RADIUS, 0.01);
        late.sample([0., TABLE - RADIUS, 1.2], RADIUS, 0.01);
        assert_eq!(late.outcome, Some(Outcome::Overshot));
    }
}
