//! Máquina de estados pura para **B13 (Test guiado de ejes)** sobre `MSP_ATTITUDE`.
//!
//! Comprueba paso a paso que inclinar el dron en roll, pitch y yaw mueve el eje
//! esperado con el signo correcto, detectando ejes invertidos, cruzados o sin
//! respuesta. Sin I/O ni hilos: testeable directamente con actitudes sintéticas.

use super::proto::Attitude;
use serde::Serialize;

/// Umbral de inclinación para roll y pitch (grados).
pub const TILT_THRESHOLD_DEG: f32 = 18.0;
/// Umbral de giro para yaw (grados).
pub const YAW_THRESHOLD_DEG: f32 = 20.0;
// Wait for a new, stationary starting pose, not just a crossing of zero.
const CENTER_BAND: f32 = 6.0;
pub const HEADING_BAND: f32 = 8.0;
const STILL_BAND: f32 = 2.0;
const CENTER_S: f32 = 0.50;
const HOLD_S: f32 = 0.20;
const WRONG_S: f32 = 0.40;
const MAX_GAP_S: f32 = 0.18;
/// Umbral máximo del eje esperado cuando se detecta un eje cruzado.
const CROSSED_EXPECTED_MAX_DEG: f32 = 8.0;
/// Time for each movement. Past it the step was not seen, which is no fault of
/// the board: perhaps nobody moved it.
pub const STEP_TIMEOUT_S: f32 = 12.0;
/// More tilted than this it is not on a table, and every angle would be
/// measured from a wrong base.
const FLAT_DEG: f32 = 15.0;
/// Readings in a row that settle a step: one alone can be a knock.
const SURE: u8 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum AxisStep {
    RollRight,
    RollLeft,
    PitchUp,
    PitchDown,
    YawRight,
    YawLeft,
}

impl AxisStep {
    pub const ALL: [Self; 6] = [
        Self::RollRight,
        Self::RollLeft,
        Self::PitchUp,
        Self::PitchDown,
        Self::YawRight,
        Self::YawLeft,
    ];

    pub fn index(self) -> usize {
        match self {
            Self::RollRight => 0,
            Self::RollLeft => 1,
            Self::PitchUp => 2,
            Self::PitchDown => 3,
            Self::YawRight => 4,
            Self::YawLeft => 5,
        }
    }

    pub fn next(self) -> Option<Self> {
        Self::ALL.get(self.index() + 1).copied()
    }

    /// Etiqueta corta del paso (se traduce con `ui.tsv`).
    pub fn label(self) -> &'static str {
        match self {
            Self::RollRight => "Roll derecha",
            Self::RollLeft => "Roll izquierda",
            Self::PitchUp => "Pitch morro arriba",
            Self::PitchDown => "Pitch morro abajo",
            Self::YawRight => "Yaw horario",
            Self::YawLeft => "Yaw antihorario",
        }
    }

    /// Instrucción guiada para el usuario (se traduce con `ui.tsv`).
    pub fn prompt(self) -> &'static str {
        match self {
            Self::RollRight => "Inclina el dron a la derecha (unos 25°).",
            Self::RollLeft => "Inclina el dron a la izquierda (unos 25°).",
            Self::PitchUp => "Levanta el morro (unos 25°).",
            Self::PitchDown => "Baja el morro (unos 25°).",
            Self::YawRight => "Gira el dron en sentido horario (unos 30°).",
            Self::YawLeft => "Gira el dron en sentido antihorario (unos 30°).",
        }
    }

    pub fn threshold_deg(self) -> f32 {
        match self {
            Self::YawRight | Self::YawLeft => YAW_THRESHOLD_DEG,
            _ => TILT_THRESHOLD_DEG,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum AxisStepOutcome {
    Pending,
    Pass,
    Inverted,
    Crossed,
    /// The pilot moved it and says that nothing changed.
    NoResponse,
    /// Its time went by without the movement.
    NotMoved,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
pub enum AxisTestPhase {
    #[default]
    Idle,
    Running(AxisStep),
    Finished,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AxisTest {
    pub phase: AxisTestPhase,
    pub outcomes: [AxisStepOutcome; 6],
    /// Actitud de reposo tomada al iniciar el test (referencia para roll y pitch).
    pub base_attitude: Attitude,
    /// Heading established at rest, never at the peak of the preceding turn.
    pub yaw_base_deg: f32,
    /// Tiempo transcurrido en el paso actual.
    pub step_elapsed_s: f32,
    /// Último progreso relativo del eje esperado (0.0..=1.0).
    pub step_progress: f32,
    /// The furthest each movement went the right way, in degrees.
    pub reached_deg: [f32; 6],
    /// Relative angles at the moment an inverted or crossed gesture was confirmed.
    pub deviations: [Option<Attitude>; 6],
    /// An external interruption, as distinct from the user resetting the check.
    pub interrupted: bool,
    /// Set between gestures. Never score or spend the movement timer here.
    pub centering: bool,
    pub hold_progress: f32,
    pub displacement_deg: f32,
    #[serde(skip)]
    anchor: Option<Attitude>,
    #[serde(skip)]
    held_s: f32,
    #[serde(skip)]
    seen: Option<(AxisStepOutcome, u8)>,
}

impl Default for AxisTest {
    fn default() -> Self {
        Self {
            phase: AxisTestPhase::Idle,
            outcomes: [AxisStepOutcome::Pending; 6],
            base_attitude: Attitude::default(),
            yaw_base_deg: 0.0,
            step_elapsed_s: 0.0,
            step_progress: 0.0,
            reached_deg: [0.0; 6],
            deviations: [None; 6],
            interrupted: false,
            seen: None,
            centering: false,
            hold_progress: 0.,
            displacement_deg: 0.,
            anchor: None,
            held_s: 0.,
        }
    }
}

/// Is it lying on the table, as every movement has to start?
pub fn is_flat(at: &Attitude) -> bool {
    at.roll_deg.abs().max(at.pitch_deg.abs()) <= FLAT_DEG
}

/// Diferencia angular envuelta en `(-180, 180]`.
pub fn wrap_deg(mut delta: f32) -> f32 {
    while delta > 180.0 {
        delta -= 360.0;
    }
    while delta <= -180.0 {
        delta += 360.0;
    }
    delta
}

impl AxisTest {
    /// Arranca el test guiado tomando `baseline` como postura de referencia.
    pub fn start(&mut self, baseline: Attitude) {
        *self = Self {
            phase: AxisTestPhase::Running(AxisStep::RollRight),
            centering: true,
            base_attitude: baseline,
            yaw_base_deg: baseline.yaw_deg,
            ..Self::default()
        };
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn interrupt(&mut self) {
        if self.is_running() {
            self.reset();
            self.interrupted = true;
        }
    }

    pub fn is_running(&self) -> bool {
        matches!(self.phase, AxisTestPhase::Running(_))
    }

    pub fn passed_count(&self) -> usize {
        self.outcomes
            .iter()
            .filter(|&&o| o == AxisStepOutcome::Pass)
            .count()
    }

    pub fn has_no_response(&self) -> bool {
        self.outcomes.contains(&AxisStepOutcome::NoResponse)
    }

    pub fn has_not_moved(&self) -> bool {
        self.outcomes.contains(&AxisStepOutcome::NotMoved)
    }

    pub fn has_misaligned(&self) -> bool {
        self.outcomes
            .iter()
            .any(|o| matches!(o, AxisStepOutcome::Inverted | AxisStepOutcome::Crossed))
    }

    pub fn mark_no_response(&mut self) {
        if let AxisTestPhase::Running(step) = self.phase {
            if !self.centering {
                self.finish_step(step, AxisStepOutcome::NoResponse);
            }
        }
    }

    pub fn candidate(&self) -> Option<AxisStepOutcome> {
        self.seen.map(|(result, _)| result)
    }

    fn clear_hold(&mut self) {
        self.seen = None;
        self.held_s = 0.;
        self.hold_progress = 0.;
        self.anchor = None;
    }

    fn center(&mut self, step: AxisStep, att: Attitude, dt: f32) {
        let roll = att.roll_deg - self.base_attitude.roll_deg;
        let pitch = att.pitch_deg - self.base_attitude.pitch_deg;
        // The second turn starts only after returning to the first turn's origin.
        let heading = if step == AxisStep::YawLeft {
            wrap_deg(att.yaw_deg - self.yaw_base_deg)
        } else {
            0.
        };
        self.displacement_deg = roll.abs().max(pitch.abs()).max(heading.abs());
        if roll.abs().max(pitch.abs()) > CENTER_BAND || heading.abs() > HEADING_BAND {
            self.clear_hold();
            return;
        }
        let stable = self.anchor.is_some_and(|a| {
            (att.roll_deg - a.roll_deg).abs() <= STILL_BAND
                && (att.pitch_deg - a.pitch_deg).abs() <= STILL_BAND
                && wrap_deg(att.yaw_deg - a.yaw_deg).abs() <= STILL_BAND
        });
        if !stable {
            self.clear_hold();
            self.anchor = Some(att);
            return;
        }
        self.held_s += dt;
        self.hold_progress = (self.held_s / CENTER_S).min(1.);
        if self.held_s >= CENTER_S {
            self.centering = false;
            self.clear_hold();
            self.displacement_deg = 0.;
            self.yaw_base_deg = att.yaw_deg;
        }
    }

    pub fn miss(&mut self, dt_s: f32) {
        if let AxisTestPhase::Running(step) = self.phase {
            self.clear_hold();
            self.step_progress = 0.;
            self.displacement_deg = 0.;
            if !self.centering {
                self.step_elapsed_s += dt_s.max(0.);
                if self.step_elapsed_s >= STEP_TIMEOUT_S {
                    self.finish_step(step, AxisStepOutcome::NotMoved);
                }
            }
        }
    }

    pub fn update(&mut self, att: Attitude, dt_s: f32) {
        let AxisTestPhase::Running(step) = self.phase else {
            return;
        };
        if ![att.roll_deg, att.pitch_deg, att.yaw_deg, dt_s]
            .iter()
            .all(|x| x.is_finite())
            || dt_s <= 0.
            || dt_s > MAX_GAP_S
        {
            self.miss(dt_s);
            return;
        }
        if self.centering {
            self.center(step, att, dt_s);
            return;
        }
        let roll = att.roll_deg - self.base_attitude.roll_deg;
        let pitch = att.pitch_deg - self.base_attitude.pitch_deg;
        let yaw = wrap_deg(att.yaw_deg - self.yaw_base_deg);
        let (expected, other, limit) = match step {
            AxisStep::RollRight => (roll, pitch.abs(), TILT_THRESHOLD_DEG),
            AxisStep::RollLeft => (-roll, pitch.abs(), TILT_THRESHOLD_DEG),
            AxisStep::PitchUp => (pitch, roll.abs(), TILT_THRESHOLD_DEG),
            AxisStep::PitchDown => (-pitch, roll.abs(), TILT_THRESHOLD_DEG),
            AxisStep::YawRight => (yaw, roll.abs().max(pitch.abs()), 25.),
            AxisStep::YawLeft => (-yaw, roll.abs().max(pitch.abs()), 25.),
        };
        let target = step.threshold_deg();
        self.displacement_deg = expected;
        self.step_progress = (expected / target).clamp(0., 1.);
        let peak = &mut self.reached_deg[step.index()];
        *peak = peak.max(expected);
        self.step_elapsed_s += dt_s;
        let outcome = if expected >= target && expected >= other * 1.2 {
            Some(AxisStepOutcome::Pass)
        } else if -expected >= target && -expected >= other * 1.2 {
            Some(AxisStepOutcome::Inverted)
        } else if other >= limit && expected.abs() < CROSSED_EXPECTED_MAX_DEG {
            Some(AxisStepOutcome::Crossed)
        } else {
            None
        };
        if let Some(result) = outcome {
            let count = match self.seen {
                Some((last, n)) if last == result => {
                    self.held_s += dt_s;
                    n.saturating_add(1)
                }
                _ => {
                    self.held_s = 0.;
                    1
                }
            };
            self.seen = Some((result, count));
            let duration = if result == AxisStepOutcome::Pass {
                HOLD_S
            } else {
                WRONG_S
            };
            self.hold_progress = (self.held_s / duration).min(1.);
            if count >= SURE && self.held_s >= duration {
                if result != AxisStepOutcome::Pass {
                    self.deviations[step.index()] = Some(Attitude {
                        roll_deg: roll,
                        pitch_deg: pitch,
                        yaw_deg: yaw,
                    });
                }
                self.finish_step(step, result);
                return;
            }
        } else {
            self.clear_hold();
        }
        if self.step_elapsed_s >= STEP_TIMEOUT_S {
            self.finish_step(step, AxisStepOutcome::NotMoved);
        }
    }

    fn finish_step(&mut self, step: AxisStep, outcome: AxisStepOutcome) {
        self.outcomes[step.index()] = outcome;
        self.step_elapsed_s = 0.;
        self.step_progress = 0.;
        self.displacement_deg = 0.;
        self.clear_hold();
        if let Some(next) = step.next() {
            self.phase = AxisTestPhase::Running(next);
            self.centering = true;
        } else {
            self.phase = AxisTestPhase::Finished;
            self.centering = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn att(roll: f32, pitch: f32, yaw: f32) -> Attitude {
        Attitude {
            roll_deg: roll,
            pitch_deg: pitch,
            yaw_deg: yaw,
        }
    }

    /// A pose held for as many readings as it takes to believe it.
    fn hold(t: &mut AxisTest, at: Attitude) {
        (0..16).for_each(|_| t.update(at, 0.04));
    }

    #[test]
    fn guided_six_step_happy_path_passes_including_yaw_wrap() {
        let mut t = AxisTest::default();
        t.start(att(0.5, -0.5, 350.0));
        assert_eq!(t.phase, AxisTestPhase::Running(AxisStep::RollRight));

        hold(&mut t, att(0., 0., 350.));
        // Paso 1: roll derecha (+22°)
        hold(&mut t, att(22.5, -0.5, 350.0));
        assert_eq!(t.outcomes[0], AxisStepOutcome::Pass);
        assert_eq!(t.phase, AxisTestPhase::Running(AxisStep::RollLeft));

        // Todavía inclinado a +22° al entrar en RollLeft: NO debe marcar invertido.
        hold(&mut t, att(22.0, -0.5, 350.0));
        assert_eq!(t.phase, AxisTestPhase::Running(AxisStep::RollLeft));

        // Paso 2: vuelve y se inclina a la izquierda (-22°)
        hold(&mut t, att(0.0, 0.0, 350.0));
        hold(&mut t, att(-20.0, 0.0, 350.0));
        assert_eq!(t.outcomes[1], AxisStepOutcome::Pass);
        assert_eq!(t.phase, AxisTestPhase::Running(AxisStep::PitchUp));

        hold(&mut t, att(0., 0., 350.));
        // Paso 3: pitch morro arriba (+21°)
        hold(&mut t, att(0.0, 21.0, 350.0));
        assert_eq!(t.outcomes[2], AxisStepOutcome::Pass);
        assert_eq!(t.phase, AxisTestPhase::Running(AxisStep::PitchDown));

        hold(&mut t, att(0., 0., 350.));
        // Paso 4: pitch morro abajo (-21°)
        hold(&mut t, att(0.0, -21.0, 350.0));
        assert_eq!(t.outcomes[3], AxisStepOutcome::Pass);
        assert_eq!(t.phase, AxisTestPhase::Running(AxisStep::YawRight));

        hold(&mut t, att(0., 0., 350.));
        // Paso 5: yaw horario cruzando 360° (350° -> 15° = +25°)
        hold(&mut t, att(0.0, 0.0, 15.0));
        assert_eq!(t.outcomes[4], AxisStepOutcome::Pass);
        assert_eq!(t.phase, AxisTestPhase::Running(AxisStep::YawLeft));

        // Returning to 350° cannot answer step six. Turn left again from there.
        hold(&mut t, att(0.0, 0.0, 350.0));
        assert_eq!(t.outcomes[5], AxisStepOutcome::Pending);
        assert!(!t.centering);
        hold(&mut t, att(0.0, 0.0, 325.0));
        assert_eq!(t.outcomes[5], AxisStepOutcome::Pass);
        assert_eq!(t.phase, AxisTestPhase::Finished);
        assert_eq!(t.passed_count(), 6);
        assert!(!t.has_misaligned());
        assert!(!t.has_no_response());
    }

    #[test]
    fn detects_inverted_crossed_and_no_response() {
        let mut t = AxisTest::default();
        t.start(att(0.0, 0.0, 90.0));
        hold(&mut t, att(0., 0., 90.));
        // Paso 1 (RollRight): se mueve en sentido opuesto (-22°) -> Inverted.
        hold(&mut t, att(-22.0, 0.0, 90.0));
        assert_eq!(t.outcomes[0], AxisStepOutcome::Inverted);
        assert_eq!(t.phase, AxisTestPhase::Running(AxisStep::RollLeft));

        // Paso 2 (RollLeft): vuelve a neutro, luego se mueve Pitch (+24°) -> Crossed.
        hold(&mut t, att(0.0, 0.0, 90.0));
        hold(&mut t, att(1.0, 24.0, 90.0));
        assert_eq!(t.outcomes[1], AxisStepOutcome::Crossed);
        assert_eq!(t.deviations[0], Some(att(-22., 0., 0.)));
        assert_eq!(t.deviations[1], Some(att(1., 24., 0.)));
        assert_eq!(t.phase, AxisTestPhase::Running(AxisStep::PitchUp));

        // Paso 3 (PitchUp): nadie lo mueve en 12 s. No es un fallo de la placa.
        hold(&mut t, att(0., 0., 90.));
        hold(&mut t, att(0., 7., 90.));
        assert_eq!(t.phase, AxisTestPhase::Running(AxisStep::PitchUp));
        t.miss(STEP_TIMEOUT_S);
        assert_eq!(t.outcomes[2], AxisStepOutcome::NotMoved);
        assert_eq!(t.reached_deg[2], 7.0);
        assert_eq!(t.phase, AxisTestPhase::Running(AxisStep::PitchDown));
        assert!(t.has_misaligned() && t.has_not_moved() && !t.has_no_response());

        // Paso 4 (PitchDown): el piloto lo mueve y dice que no responde.
        hold(&mut t, att(0., 0., 90.));
        t.mark_no_response();
        assert_eq!(t.outcomes[3], AxisStepOutcome::NoResponse);
        assert!(t.has_no_response());
    }

    #[test]
    fn a_knock_settles_nothing() {
        let mut t = AxisTest::default();
        t.start(att(0.0, 0.0, 90.0));
        hold(&mut t, att(0., 0., 90.));
        for _ in 0..5 {
            t.update(att(25.0, 0.0, 90.0), 0.04);
            t.update(att(25.0, 0.0, 90.0), 0.04);
            t.update(att(-25.0, 0.0, 90.0), 0.04);
        }
        assert_eq!(t.phase, AxisTestPhase::Running(AxisStep::RollRight));
        hold(&mut t, att(25.0, 0.0, 90.0));
        assert_eq!(t.outcomes[0], AxisStepOutcome::Pass);
    }

    #[test]
    fn one_gesture_never_answers_two_questions() {
        for peak in [23., 25., 28.] {
            let mut t = AxisTest::default();
            let home = att(0., 0., 355.);
            t.start(home);
            for (i, pose) in [
                att(peak, 0., 355.),
                att(-peak, 0., 355.),
                att(0., peak, 355.),
                att(0., -peak, 355.),
                att(0., 0., 25.),
                att(0., 0., 325.),
            ]
            .into_iter()
            .enumerate()
            {
                assert!(t.centering);
                hold(&mut t, home);
                assert!(!t.centering);
                assert_eq!(t.passed_count(), i);
                let ramp = |i: f32| {
                    att(
                        pose.roll_deg * i,
                        pose.pitch_deg * i,
                        wrap_deg(home.yaw_deg + wrap_deg(pose.yaw_deg - home.yaw_deg) * i),
                    )
                };
                for k in 1..=10 {
                    t.update(ramp(k as f32 / 10.), 0.04);
                }
                hold(&mut t, pose);
                // The old test charged both pitch steps to a lingering left tilt.
                hold(&mut t, pose);
                for k in (0..10).rev() {
                    t.update(ramp(k as f32 / 10.), 0.04);
                }
                assert_eq!(t.passed_count(), i + 1);
                assert!(!t.has_misaligned());
                if i < 5 {
                    assert!(t.centering);
                    assert_eq!(t.outcomes[i + 1], AxisStepOutcome::Pending);
                    assert_eq!(t.reached_deg[i + 1], 0.);
                }
            }
            assert_eq!(t.phase, AxisTestPhase::Finished);
        }
    }

    #[test]
    fn center_must_be_continuous_and_the_clock_starts_after_it() {
        let mut t = AxisTest::default();
        let home = att(0., 0., 0.);
        t.start(home);
        for _ in 0..400 {
            t.update(att(20., 0., 0.), 0.04);
        }
        t.mark_no_response();
        assert_eq!(t.outcomes, [AxisStepOutcome::Pending; 6]);
        for _ in 0..12 {
            t.update(home, 0.04);
        }
        t.miss(0.04);
        for _ in 0..12 {
            t.update(home, 0.04);
        }
        assert!(t.centering);
        t.update(att(4., 0., 0.), 0.04);
        assert_eq!(t.hold_progress, 0.);
        hold(&mut t, home);
        assert!(!t.centering);
        assert!(t.step_elapsed_s < 0.2);
        t.interrupt();
        assert!(t.interrupted && !t.is_running());
    }

    #[test]
    fn no_credit_for_missing_samples_or_a_brief_wrong_axis() {
        let mut t = AxisTest::default();
        t.start(Attitude::default());
        hold(&mut t, Attitude::default());
        let target = att(22., 0., 0.);
        for _ in 0..5 {
            t.update(target, 0.04);
        }
        t.update(target, 0.25);
        for _ in 0..5 {
            t.update(target, 0.04);
        }
        for _ in 0..8 {
            t.update(att(0., 25., 0.), 0.04);
        }
        assert_eq!(t.outcomes[0], AxisStepOutcome::Pending);
        hold(&mut t, target);
        assert_eq!(t.outcomes[0], AxisStepOutcome::Pass);
    }

    #[test]
    fn previous_turn_is_not_the_next_origin_even_after_a_long_pause() {
        let mut t = AxisTest::default();
        t.start(att(0., 0., 350.));
        t.phase = AxisTestPhase::Running(AxisStep::YawRight);
        hold(&mut t, att(0., 0., 350.));
        hold(&mut t, att(0., 0., 25.));
        hold(&mut t, att(0., 0., 10.));
        assert!(t.centering);
        for i in 0..18 {
            t.update(att(0., 0., if i % 2 == 0 { 349. } else { 350. }), 0.04);
        }
        assert!(!t.centering);
        assert_eq!(t.outcomes[5], AxisStepOutcome::Pending);
        hold(&mut t, att(0., 0., 320.));
        assert_eq!(t.outcomes[5], AxisStepOutcome::Pass);
    }

    #[test]
    fn it_only_starts_from_a_table() {
        assert!(is_flat(&att(-3.0, 4.0, 200.0)));
        assert!(!is_flat(&att(0.0, -40.0, 0.0)) && !is_flat(&att(170.0, 0.0, 0.0)));
    }
}
