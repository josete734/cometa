//! Optional challenges for the local demo. The exercise only observes the pose.
//! A trial and its checkpoints die with DemoState. The marks and one bounded
//! map trace per record last until Cometa closes.
use super::{lock, CometaApp, DemoState, Landscape, Pose, Sim};
use crate::{
    autopilot::Source,
    bridge::{Answer, Args, DONE},
    i18n::{fill, t},
};
use cometa_core::{
    demo_sim::{Phase as Flight, SimProfile},
    settings::InputSource,
};
use serde_json::{json, Value};

mod flight;
mod workshop;
use flight::{distance, walker, Issue, Phase, Progress, Sight, HOME, OAK, OUT, PAD, WALK_S};

type Point = [f64; 2];
type Trace = std::sync::Arc<[Point]>;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Course {
    Oak,
    Walk,
    Pad,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Trial {
    course: Course,
    wind: bool,
    quarter: bool,
    profile: SimProfile,
}

impl Trial {
    fn new(name: &str, wind: bool) -> Result<Self, String> {
        let course = match name {
            "oak" | "quarter" => Course::Oak,
            "walk" => Course::Walk,
            "pad" | "calm" => Course::Pad,
            _ => return Err("kind".into()),
        };
        Ok(Self {
            course,
            quarter: name == "quarter",
            wind: if course == Course::Pad {
                name == "pad"
            } else {
                wind
            },
            profile: SimProfile::Assisted,
        })
    }

    fn key(self) -> &'static str {
        match self.course {
            Course::Oak => "oak",
            Course::Walk => "walk",
            Course::Pad => "pad",
        }
    }

    fn fence(self) -> f64 {
        match self.course {
            Course::Oak if self.quarter => 18.,
            Course::Oak => 25.,
            Course::Walk => 31.,
            Course::Pad => 10.,
        }
    }
}

#[derive(Clone)]
struct Checkpoint {
    sim: Sim,
    progress: Progress,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum End {
    Complete,
    Crash,
    Assisted,
    Incomplete,
    Outside,
    Lost,
}

impl End {
    fn title(self) -> &'static str {
        match self {
            Self::Complete => t("Reto completado"),
            Self::Crash => t("El dron ha chocado"),
            Self::Assisted => t("Aterrizaje automático"),
            Self::Incomplete => t("Faltaba un tramo"),
            Self::Outside => t("Fuera del aro"),
            Self::Lost => t("Poco tiempo en plano"),
        }
    }
}

#[derive(Clone, Copy)]
struct Mark {
    status: End,
    framed: Option<u32>,
    error: Option<f64>,
    contacts: u32,
}

impl Mark {
    fn json(self) -> Value {
        json!({
            "complete": self.status == End::Complete,
            "title": self.status.title(),
            "framed": self.framed,
            "error": self.error.map(round),
            "contacts": self.contacts,
        })
    }

    fn beats(self, other: Self) -> bool {
        // Time is for review only. Prefer the better frame, then the closer
        // landing, then fewer contacts. Only completed attempts compete.
        self.framed
            .cmp(&other.framed)
            .then_with(|| {
                round(other.error.unwrap_or(f64::INFINITY))
                    .total_cmp(&round(self.error.unwrap_or(f64::INFINITY)))
            })
            .then_with(|| other.contacts.cmp(&self.contacts))
            .is_gt()
    }
}

struct Marks {
    trial: Trial,
    previous: Option<Mark>,
    best: Option<Best>,
}

struct Best {
    mark: Mark,
    trace: Trace,
}

impl Marks {
    fn record(&mut self, run: &mut Run, result: Mark) {
        run.previous = self.previous.replace(result);
        if result.status == End::Complete
            && self.best.as_ref().is_none_or(|old| result.beats(old.mark))
        {
            self.best = Some(Best {
                mark: result,
                trace: run.track.trace(),
            });
        }
        run.best = self.best.as_ref().map(|best| best.mark);
    }
}

fn round(n: f64) -> f64 {
    (n * 100.).round() / 100.
}

// Keep a bounded, map-sized track even for a long practice flight. The last
// sample always comes from the current tick, independently of decimation.
#[derive(Default)]
struct Track {
    // Both clocks travel with the sample. A cancelled descent or a fall can
    // advance the flight clock while the subject stands still.
    points: Vec<[f64; 4]>,
    // East, north, onset, issue code, last affected second.
    events: Vec<[f64; 5]>,
    open: Option<Issue>,
    spacing: f64,
    // Frozen at the start. Even a new record can only compare with its predecessor.
    ghost: Option<Trace>,
}

impl Track {
    fn record(&mut self, p: &Pose, time: f64, walking: f64, final_sample: bool) {
        if self.points.len() == 360 {
            let mut keep = false;
            self.points.retain(|_| {
                keep = !keep;
                keep
            });
            self.spacing *= 2.;
        }
        let point = [round(p.e), round(p.n), round(time), walking];
        if final_sample
            || self
                .points
                .last()
                .is_none_or(|last| time - last[2] >= self.spacing)
        {
            self.points.push(point);
            self.spacing = self.spacing.max(0.2);
        }
    }

    fn observe(&mut self, p: &Pose, time: f64, issue: Option<Issue>) {
        // Retain a whole interval even if it straddles two checkpoints. A
        // change of cause starts a different event, including at the same spot.
        if self.open.is_some() {
            if let Some(last) = self.events.last_mut() {
                last[4] = round(time);
            }
        }
        if self.open == issue {
            return;
        }
        self.open = issue;
        let Some(reason) = issue else { return };
        if self.events.len() == 40 {
            self.events.remove(0);
        }
        self.events.push([
            round(p.e),
            round(p.n),
            round(time),
            reason as u8 as f64,
            round(time),
        ]);
    }

    fn trace(&self) -> Trace {
        self.points.iter().map(|&[e, n, ..]| [e, n]).collect()
    }

    fn samples(&self, p: &Pose, time: f64, walking: f64) -> Vec<[f64; 4]> {
        let mut samples = self.points.clone();
        let time = round(time);
        if samples.last().is_none_or(|last| last[2] < time) {
            samples.push([round(p.e), round(p.n), time, walking]);
        }
        samples
    }

    fn review(
        &self,
        samples: &[[f64; 4]],
        reference: &[Point],
        sections: &[Checkpoint],
        comparable: bool,
    ) -> Value {
        let path: Vec<_> = samples.iter().map(|&[e, n, t, _]| [e, n, t]).collect();
        let mut route = json!({
            "path": path,
            "events": self.events,
            "sections": sections.iter().map(|save| round(save.progress.time)).collect::<Vec<_>>(),
            "reference": reference,
        });
        if let Some(trace) = self.ghost.as_deref().filter(|_| comparable) {
            route["ghost"] = json!(trace);
        }
        route
    }
}

struct Run {
    trial: Trial,
    state: Progress,
    // Snapshot for another try at this same section.
    origin: Option<Box<Checkpoint>>,
    // At most the approach, three quarters of the orbit, and the trip home.
    // Only the first crossing of a sector is saved, even if the player doubles back.
    sections: Vec<Checkpoint>,
    rehearsal: bool,
    track: Track,
    result: Option<Mark>,
    previous: Option<Mark>,
    best: Option<Mark>,
}

impl Run {
    fn new(trial: Trial, origin: Option<Box<Checkpoint>>, p: &Pose) -> Self {
        let state = origin.as_ref().map_or_else(
            || Progress::new(trial.course),
            |saved| saved.progress.rehearsal(),
        );
        let mut track = Track::default();
        track.record(p, state.time, state.walking, false);
        Self {
            trial,
            state,
            rehearsal: origin.is_some()
                || trial.quarter
                || (trial.course == Course::Pad && !trial.wind),
            origin,
            sections: Vec::new(),
            track,
            result: None,
            previous: None,
            best: None,
        }
    }

    /// For an ordinary debrief start at the first error. A failed landing or
    /// impact should open on the failure, even after an earlier loss of frame.
    fn focus(&self) -> Option<f64> {
        let events = &self.track.events;
        match self.result.map(|mark| mark.status) {
            Some(End::Crash) => Some(
                events
                    .iter()
                    .rev()
                    .find(|event| event[3] == Issue::Contact as u8 as f64)
                    .map_or_else(|| round(self.state.time), |event| event[2]),
            ),
            Some(End::Outside | End::Assisted) => Some(round(self.state.time)),
            None => events.last().map(|event| event[2]),
            _ => None,
        }
    }

    fn section(&self, at: Option<f64>) -> Option<&Checkpoint> {
        let last = |time| {
            self.sections
                .iter()
                .rev()
                .find(|save| round(save.progress.time) <= time)
        };
        // Never offer a checkpoint after the instant selected for rehearsal.
        at.or_else(|| self.focus())
            .or_else(|| self.track.events.first().map(|event| event[2]))
            .map_or_else(|| self.sections.last(), last)
    }

    fn comparable(&self, sim: &Sim) -> bool {
        !self.rehearsal
            && !self.state.assisted
            && !sim.automatic_landing()
            && !sim.workshop()
            && sim.profile() == self.trial.profile
            && sim.wind_enabled() == self.trial.wind
            && !sim.sport
    }

    /// Generated only for a finished run or on an explicit pause review.
    fn route(&self, sim: &Sim) -> Value {
        let samples = self
            .track
            .samples(&sim.pose(), self.state.time, self.state.walking);
        let reference = match self.trial.course {
            Course::Oak => vec![OAK],
            Course::Walk => samples
                .iter()
                .map(|sample| {
                    let [e, n, ..] = walker(sample[3]);
                    [round(e), round(n)]
                })
                .collect(),
            Course::Pad => vec![OUT],
        };
        let mut route =
            self.track
                .review(&samples, &reference, &self.sections, self.comparable(sim));
        if let Some(time) = self.focus() {
            route["focus"] = json!(time);
        }
        route
    }

    fn advice(&self, status: End) -> String {
        match status {
            End::Complete => return String::new(),
            End::Crash => t("Frena antes del obstáculo. Repasa el punto de contacto."),
            End::Assisted => t("Vuelve a la H a mano y pulsa Aterrizar."),
            End::Outside => {
                return fill(
                    "Frena antes. Aterriza a ~ del centro como máximo.",
                    &[&crate::format::quantity(Some(PAD), 2, "m")],
                )
            }
            End::Lost => t(
                "Avanza a 4–12 m del caminante y mantenlo en plano al menos un 65 % del tiempo.",
            ),
            End::Incomplete => match self.state.phase {
                Phase::Approach => t("Rodea el tronco a 6–10 m sin perderlo de vista."),
                Phase::Orbit => {
                    return fill(
                        "Llevabas ~° de ~°. Cierra el arco antes de volver.",
                        &[
                            &(self.state.degrees().floor() as u32),
                            &if self.trial.quarter { 90 } else { 360 },
                        ],
                    )
                }
                Phase::Follow => t(
                    "Síguelo a 4–12 m durante 24 s. Mantenlo en plano al menos un 65 % del tiempo.",
                ),
                Phase::Outbound | Phase::Home => t("Alcanza la marca antes de regresar a la H."),
            },
        }
        .to_owned()
    }

    fn end(&self, landed: bool, crash: bool, here: Point) -> Option<Mark> {
        if !landed && !crash {
            return None;
        }
        let error = distance(here, HOME);
        let status = if crash {
            End::Crash
        } else if self.state.assisted {
            End::Assisted
        } else if self.state.phase != Phase::Home {
            End::Incomplete
        } else if self.trial.course == Course::Walk && !self.state.followed() {
            End::Lost
        } else if error > PAD {
            End::Outside
        } else {
            End::Complete
        };
        Some(Mark {
            status,
            framed: self.state.frame_percent(),
            error: (landed && !crash).then_some(error),
            contacts: self.state.contacts,
        })
    }

    fn advance(&mut self, sim: &Sim, dt: f64) {
        let p = sim.pose();
        let was = self.state;
        let prior = self
            .origin
            .as_ref()
            .map_or(0, |save| save.sim.contact_count());
        self.state.contacts = sim.contact_count().saturating_sub(prior);
        // A brief brush may start and finish between two samples. The
        // counter still sees it, so it cannot earn a sector or the mark.
        let contact = sim.in_contact() || self.state.contacts > was.contacts;
        self.state.assisted |= sim.automatic_landing();
        // A switch of wind or sport during a run makes it a rehearsal.
        self.rehearsal = !self.comparable(sim);
        if sim.phase() == Flight::Flying && !sim.crashed() {
            self.state.update(self.trial, &p, dt, contact);
        } else {
            self.state
                .interrupt(&p, dt, sim.airborne() && !sim.crashed());
        }
        let issue = if contact {
            Some(Issue::Contact)
        } else {
            self.state.issue
        };
        self.track.observe(&p, self.state.time, issue);
        let last = self.sections.last().or(self.origin.as_deref());
        if (self.state.phase != was.phase || self.state.levels > 0)
            && last.is_none_or(|last| {
                last.progress.phase != self.state.phase || last.progress.levels < self.state.levels
            })
            && sim.phase() == Flight::Flying
            && issue.is_none()
            && !self.state.gap()
            && !self.state.assisted
        {
            self.sections.push(Checkpoint {
                sim: sim.clone(),
                progress: self.state,
            });
        }
        // A major impact first cuts the motors. Let the camera and the sound
        // follow the fall before showing the debrief on the ground.
        self.result = self.end(
            sim.phase() == Flight::Landed,
            sim.crashed() && !sim.airborne(),
            [p.e, p.n],
        );
        self.track.record(
            &p,
            self.state.time,
            self.state.walking,
            self.result.is_some(),
        );
    }
}

#[derive(Default)]
pub(super) struct Challenges {
    pub(super) previous_field: Option<(Landscape, bool, cometa_core::interiors::Interior)>,
    run: Option<Box<Run>>,
    crossing: Option<workshop::Crossing>,
    marks: Vec<Marks>,
    crossing_bests: workshop::Bests,
}

impl Challenges {
    fn start(&mut self, trial: Trial, checkpoint: Option<Box<Checkpoint>>, p: &Pose) {
        let mut run = Run::new(trial, checkpoint, p);
        if !run.rehearsal {
            run.track.ghost = self
                .marks
                .iter()
                .find(|slot| slot.trial == trial)
                .and_then(|slot| slot.best.as_ref())
                .map(|best| best.trace.clone());
        }
        self.run = Some(Box::new(run));
    }

    pub(super) fn reset(&mut self) {
        self.previous_field = None;
        self.run = None;
        self.crossing = None;
    }

    pub(super) fn active(&self) -> bool {
        self.crossing.as_ref().is_some_and(|c| !c.finished())
            || self.run.as_ref().is_some_and(|r| r.result.is_none())
    }

    pub(super) fn finished(&self) -> bool {
        self.crossing
            .as_ref()
            .is_some_and(workshop::Crossing::finished)
            || self.run.as_ref().is_some_and(|r| r.result.is_some())
    }

    pub(super) fn walker(&self, _eye: Point) -> Option<[f64; 4]> {
        let run = self
            .run
            .as_ref()
            .filter(|r| r.trial.course == Course::Walk)?;
        let mut person = walker(run.state.walking);
        if run.result.is_some() {
            person[3] = person[3].round();
        }
        Some(person)
    }

    pub(super) fn tick(&mut self, sim: &Sim, dt: f64) {
        if let Some(crossing) = &mut self.crossing {
            if workshop::eligible(sim) {
                crossing.observe(sim, dt, &mut self.crossing_bests);
            } else {
                self.reset();
            }
            return;
        }
        let Some(run) = &mut self.run else { return };
        if sim.workshop() || sim.profile() != run.trial.profile {
            self.reset();
            return;
        }
        if run.result.is_some() || !sim.engaged() || !dt.is_finite() || dt <= 0. {
            return;
        }
        run.advance(sim, dt.min(0.1));
        let Some(result) = run.result else { return };
        if run.rehearsal || run.state.assisted {
            return;
        }
        let slot = match self.marks.iter_mut().find(|m| m.trial == run.trial) {
            Some(m) => m,
            None => {
                self.marks.push(Marks {
                    trial: run.trial,
                    previous: None,
                    best: None,
                });
                self.marks.last_mut().expect("just added")
            }
        };
        slot.record(run, result);
    }
}

fn begin(app: &mut CometaApp, trial: Trial, checkpoint: Option<Box<Checkpoint>>) -> Answer {
    if app.settings.geofence_land && app.settings.geofence_dist_m < trial.fence() {
        return Ok(Some(
            json!({"reason": t("Con esta geocerca, prueba el aterrizaje de precisión.")}),
        ));
    }
    if app.demo.is_none() {
        // Only the explicit choice on the offline simulator page can enter a
        // demo. Never start, restart or reconfigure a connected aircraft.
        if !matches!(app.lesson_source(), Source::Offline)
            || !matches!(app.page_shown(), Some("connect" | "settings"))
        {
            return DONE;
        }
        app.toggle_demo();
    }
    if app.demo.is_none() {
        return DONE;
    }
    // Retrying either a whole course or one section must keep the original field.
    let previous_field = app
        .demo
        .as_ref()
        .and_then(|d| d.challenge.previous_field)
        .unwrap_or((app.demo_site, app.demo_workshop, app.demo_interior));
    // Recorded gates and best times belong to El Encinar.
    app.change_site(Landscape::Encinar);
    app.set_demo_profile(trial.profile);
    app.restart_demo(false);
    app.show_cockpit();
    app.key_axes = [0.; 5];
    app.sticks_hold = true;
    let Some(d) = app.demo.as_mut() else {
        return DONE;
    };
    d.lesson = Default::default();
    if let Some(saved) = &checkpoint {
        d.sim = saved.sim.clone();
        d.sim.wait_for_input();
    } else {
        d.sim.set_wind(trial.wind);
        d.sim.set_sport(false);
        d.sim.reset_at_home(false, false);
    }
    let p = d.sim.pose();
    d.cut();
    d.sim
        .write(&mut d.snapshot, &DemoState::sim_config(&app.settings));
    app.snapshot = d.snapshot.clone();
    d.challenge.start(trial, checkpoint, &p);
    d.challenge.previous_field = Some(previous_field);
    DONE
}

pub(super) fn command(app: &mut CometaApp, name: &str, args: &Args) -> Answer {
    if !app.keys.focused
        || app.confirm.is_some()
        || app.bench.is_some()
        || app.map_studio.open
        || app.capture.is_some()
        || app.banco.active()
    {
        return DONE;
    }
    match name {
        "challenge.crossing" => {
            // This exercise can only restart an existing, paused indoor demo.
            if app.demo_paused
                && !app.menu_open
                && !app.dry
                && app.demo_workshop
                && app.controller.idle_for_demo()
                && app.demo.as_ref().is_some_and(|d| {
                    workshop::eligible(&d.sim)
                        && !d.snapshot.dry
                        && d.fpv.is_some()
                        && d.video.is_none()
                })
            {
                app.restart_demo(true);
                if let Some(d) = app.demo.as_mut() {
                    d.challenge.crossing =
                        Some(workshop::Crossing::new(&d.sim, &d.challenge.crossing_bests));
                }
            }
            DONE
        }
        "challenge.start" => {
            if app.demo.is_some() && !app.demo_paused && !app.menu_open {
                return DONE;
            }
            let trial = Trial::new(args.str("kind")?, app.demo_wind[0])?;
            begin(app, trial, None)
        }
        "challenge.retry" | "challenge.section" => {
            let Some(run) = app
                .demo
                .as_ref()
                .and_then(|d| d.challenge.run.as_ref())
                .filter(|_| app.demo_paused)
            else {
                return DONE;
            };
            let checkpoint = if name == "challenge.section" {
                let Some(saved) = run.section(args.num("at").ok()) else {
                    return DONE;
                };
                Some(Box::new(saved.clone()))
            } else {
                run.origin.clone()
            };
            begin(app, run.trial, checkpoint)
        }
        "challenge.pause" => {
            if app.demo.as_ref().is_some_and(|d| d.challenge.active()) && !app.menu_open {
                app.demo_paused = true;
            }
            DONE
        }
        "challenge.review" => {
            let Some(d) = app.demo.as_ref().filter(|_| app.demo_paused) else {
                return DONE;
            };
            if let Some(crossing) = &d.challenge.crossing {
                return Ok(Some(crossing.route(&d.sim)));
            }
            if !d.challenge.active() || !d.sim.engaged() {
                return DONE;
            }
            Ok(Some(
                d.challenge
                    .run
                    .as_ref()
                    .map_or(Value::Null, |run| run.route(&d.sim)),
            ))
        }
        "challenge.free" => {
            if app.demo_paused
                && app
                    .demo
                    .as_ref()
                    .is_some_and(|d| d.challenge.crossing.is_some())
            {
                app.restart_demo(true);
                return DONE;
            }
            if let Some(d) = app
                .demo
                .as_mut()
                .filter(|d| app.demo_paused && d.challenge.run.is_some())
            {
                let previous = d.challenge.previous_field;
                d.challenge.reset();
                if let Some((site, workshop, interior)) =
                    previous.filter(|(site, workshop, _)| *site != Landscape::Encinar || *workshop)
                {
                    app.demo_site = site;
                    app.select_room(workshop, interior);
                    app.resume_demo();
                    return DONE;
                }
                // The precision trial chooses its own crosswind. Give free
                // flight the pilot's selection back on leaving the course.
                d.sim.set_wind(app.demo_wind[0]);
                if d.sim.crashed() || !d.sim.airborne() {
                    app.restart_demo(false);
                }
                app.resume_demo();
            }
            DONE
        }
        _ => Ok(None),
    }
}

pub(super) fn crossing(app: &CometaApp) -> Option<Value> {
    let demo = app.demo.as_ref()?;
    let run = demo.challenge.crossing.as_ref()?;
    let pad = app.settings.input_source == InputSource::Gamepad && app.pad_reading.is_some();
    let hint = super::cockpit::neutral_hint(app)
        .or_else(|| super::cockpit::manual_launch_hint(app, demo, pad).map(|(hint, _)| hint));
    Some(run.view(&demo.sim, hint))
}

/// The controls of the device that is flying, before the first input.
pub(super) fn controls_hint(pad: bool) -> &'static str {
    if pad {
        t("Palancas · LB/RB cámara")
    } else {
        t("WASD y flechas · Q/E cámara")
    }
}

fn cue(state: &Progress, p: &Pose, target: Sight, sim: &Sim, pad: bool) -> &'static str {
    if sim.crashed() {
        return t("El dron ha chocado");
    }
    if !sim.engaged() {
        // A trial starts in the air: nothing else names the controls.
        return controls_hint(pad);
    }
    if sim.phase() == Flight::GoingHome {
        return t("Volviendo a casa");
    }
    if sim.phase() == Flight::Landing || sim.phase() == Flight::ForceLanding {
        return t("Aterrizando");
    }
    let here = [p.e, p.n];
    let [e, n] = state.target().0;
    let (s, c) = p.yaw.to_radians().sin_cos();
    let ahead = (e - p.e) * s + (n - p.n) * c;
    let right = (e - p.e) * c - (n - p.n) * s;
    if matches!(state.phase, Phase::Home | Phase::Outbound) {
        if state.phase == Phase::Home && distance(here, HOME) <= PAD {
            return if pad {
                t("Frena y aterriza con B")
            } else {
                t("Frena y aterriza con L")
            };
        }
        // See the route home before committing to a long leg. In the last
        // metres switch back to local translation cues for fine corrections.
        if state.phase == Phase::Home && target.distance > 4. && ahead < right.abs() {
            return if right > 0. {
                t("Gira a la derecha")
            } else {
                t("Gira a la izquierda")
            };
        }
        // Guide the sticks in the drone's frame, even when the mark is
        // directly underneath the camera or behind it.
        if state.phase == Phase::Outbound && distance(here, OUT) <= 1.5 {
            return if p.up - p.ground > 7. {
                t("Baja un poco")
            } else {
                t("Sube un poco")
            };
        }
        return if right.abs() > ahead.abs() {
            if right > 0. {
                t("Desplázate a la derecha")
            } else {
                t("Desplázate a la izquierda")
            }
        } else if ahead > 0. {
            t("Avanza")
        } else {
            t("Retrocede")
        };
    }
    if !target.centered {
        if target.screen.is_some() && !target.visible {
            return t("Busca un hueco entre las ramas");
        }
        return if target.turn.abs() > target.pitch.abs() {
            if target.turn > 0. {
                t("Gira a la derecha")
            } else {
                t("Gira a la izquierda")
            }
        } else {
            match (target.pitch > 0., pad) {
                (true, true) => t("Sube la cámara (RB)"),
                (true, false) => t("Sube la cámara (E)"),
                (false, true) => t("Baja la cámara (LB)"),
                (false, false) => t("Baja la cámara (Q)"),
            }
        };
    }
    if p.up - p.ground > 7. {
        return t("Baja un poco");
    }
    if p.up - p.ground < 0.5 {
        return t("Sube un poco");
    }
    let following = state.phase == Phase::Follow;
    if target.distance < if following { 4. } else { 6. } {
        return t("Aléjate un poco");
    }
    if target.distance > if following { 12. } else { 10. } {
        return t("Acércate un poco");
    }
    if state.gap() {
        return if state.recover_right(p) {
            t("Recupera el arco por la derecha")
        } else {
            t("Recupera el arco por la izquierda")
        };
    }
    if following {
        t("Mantén al caminante en plano")
    } else {
        t("Vuela de lado y gira")
    }
}

pub(super) fn practice(app: &CometaApp) -> Value {
    let Some(d) = &app.demo else {
        return Value::Null;
    };
    let Some(run) = &d.challenge.run else {
        return Value::Null;
    };
    let state = &run.state;
    // What is drawn follows the published pose, which the picture is made from
    // and which runs a few milliseconds ahead of the simulator's.
    let pose = *lock(&d.pose);
    // The device that is flying, chosen as the demo tick chooses it.
    let pad = app.settings.input_source == InputSource::Gamepad && app.pad_reading.is_some();
    let target = state.sight(&pose);
    let at = target.screen.filter(|_| target.visible && !d.sim.crashed());
    let figure = if run.trial.course == Course::Walk && !app.page_draws() {
        // The CPU's base camera has no moving meshes. A projected figure stays
        // visible only when the same ray that scores the walk is unobstructed.
        let [e, n, _, steps] = walker(state.walking);
        let subject = if state.phase == Phase::Follow {
            target
        } else {
            Sight::new(&pose, [e, n], 1.1, false)
        };
        subject.screen.filter(|_| subject.visible).map(|point| {
            let height = 1.75 / subject.depth * (8. / 9.) / pose.hfov_tan();
            json!({"point":point, "height":height.clamp(0.02,2.), "steps":steps})
        })
    } else {
        None
    };
    let progress = match state.phase {
        Phase::Approach => 0.,
        Phase::Orbit => state.degrees() / if run.trial.quarter { 90. } else { 360. },
        Phase::Follow => state.walking / WALK_S,
        Phase::Outbound => 1. - target.distance / distance(HOME, OUT),
        Phase::Home => 1.,
    };
    let phase = match state.phase {
        Phase::Approach => "approach",
        Phase::Orbit => "orbit",
        Phase::Follow => "follow",
        Phase::Outbound => "outbound",
        Phase::Home => "home",
    };
    let review = run.result.map(|mark| {
        let mut review = run.route(&d.sim);
        review["result"] = mark.json();
        review["previous"] = run.previous.map_or(Value::Null, Mark::json);
        review["best"] = run.best.map_or(Value::Null, Mark::json);
        review
    });
    let advice = run.result.map(|mark| run.advice(mark.status));
    json!({
        "kind": run.trial.key(),
        "quarter": run.trial.quarter,
        "wind": d.sim.wind_enabled(),
        "practice": run.rehearsal,
        "canReview": d.sim.engaged() && run.result.is_none(),
        "section": run.section(None).is_some(),
        "phase": phase,
        "progress": (progress.clamp(0., 1.) * 1000.).round() / 1000.,
        "elapsed": round(state.time),
        "framed": state.frame_percent(),
        "distance": round(target.distance),
        "centered": target.centered,
        "point": at,
        "spot": at.map(|_| target.spot),
        "figure": figure,
        "cue": advice.as_deref().or_else(|| super::cockpit::neutral_hint(app))
            .unwrap_or_else(|| cue(state, &pose, target, &d.sim, pad)),
        "review": review,
    })
}

#[cfg(test)]
pub(super) fn scenes() -> Vec<CometaApp> {
    use super::interaction::isolated_app;
    let mut walking = isolated_app();
    begin(&mut walking, Trial::new("walk", true).unwrap(), None).unwrap();
    let mut reviewed = isolated_app();
    begin(&mut reviewed, Trial::new("oak", true).unwrap(), None).unwrap();
    let run = reviewed
        .demo
        .as_mut()
        .unwrap()
        .challenge
        .run
        .as_mut()
        .unwrap();
    let mark = Mark {
        status: End::Complete,
        framed: Some(87),
        error: Some(0.7),
        contacts: 0,
    };
    run.state.phase = Phase::Home;
    run.track.events.push([-4., 7., 8., 0., 9.]);
    run.track.ghost = Some(Trace::from([
        HOME,
        [-4., 5.],
        [-10., 3.],
        [-18., 11.],
        [-10., 19.],
        [-2., 11.],
        [-4., 5.],
        [0.7, 0.],
    ]));
    run.result = Some(mark);
    run.previous = Some(mark);
    run.best = Some(mark);
    reviewed.demo_paused = true;
    vec![walking, reviewed]
}

#[cfg(test)]
mod tests;
