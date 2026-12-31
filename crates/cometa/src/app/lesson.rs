//! A lesson belongs to a DemoState and cannot outlive it. The only output is
//! SimInput consumed by Sim::step. No controller, device or flight recorder.
use super::*;
use crate::{
    autopilot::{Observation, Source},
    bridge::{act, tone},
    format::quantity,
    i18n::{fill, t},
};
use cometa_core::demo_guide::{End, Guide, Setup, Task, WATCH_RADIUS};
use cometa_core::demo_sim::{Phase, View};
use cometa_core::demo_world::World;
use serde_json::{json, Value};

// Only observes the simulated pose. There is deliberately no command output.
struct Drill {
    origin: [f64; 3],
    started: bool,
    stage: usize,
    held: f64,
    elapsed: f64,
    misses: u32,
    collision: bool,
    offset: [f64; 3],
}

impl Drill {
    fn new(pos: [f64; 3]) -> Self {
        Self {
            origin: pos,
            started: false,
            stage: 0,
            held: 0.,
            elapsed: 0.,
            misses: 0,
            collision: false,
            offset: [0.; 3],
        }
    }
    fn observe(&mut self, pos: [f64; 3], collision: bool, dt: f64) {
        if self.finished() || !dt.is_finite() || dt <= 0. {
            return;
        }
        self.started = true;
        let dt = dt.min(0.1).min(60. - self.elapsed);
        self.elapsed += dt;
        let [e, n, up] = self.origin;
        let dx = e - pos[0];
        let dy = n - pos[1] + if self.stage == 1 { 4. } else { 0. };
        let dz = up - pos[2];
        self.offset = [dx, dy, dz];
        if !collision && dx.hypot(dy) <= 1. && dz.abs() <= 0.75 {
            self.held += dt;
            if self.held >= 3. {
                self.stage += 1;
                self.held = 0.;
                // The new instruction and its offset must change in the same frame.
                self.offset[1] = n - pos[1] + if self.stage == 1 { 4. } else { 0. };
            }
        } else {
            if self.held > 0. || (collision && !self.collision) {
                self.misses += 1;
            }
            self.held = 0.;
        }
        self.collision = collision;
    }
    fn finished(&self) -> bool {
        self.stage == 3 || self.elapsed >= 60.
    }
    fn progress(&self) -> f32 {
        ((self.stage as f64 + self.held / 3.) / 3.).clamp(0., 1.) as f32
    }
    fn score(&self) -> u32 {
        [0u32, 30, 65, 100][self.stage].saturating_sub(self.misses.saturating_mul(5))
    }
    /// The step, the way to it as the pilot flies it (not as a compass has it)
    /// and what is left of the minute.
    fn view(&self, yaw: f64, pad: bool) -> Value {
        let done = self.finished();
        let [east, north, up] = self.offset;
        let (label, detail) = if !self.started {
            (
                t("Mantén posición").to_owned(),
                challenge::controls_hint(pad).to_owned(),
            )
        } else if done {
            let score = fill("~ de 100 puntos", &[&self.score()]);
            let steps = fill("Posiciones ~ de 3, errores ~", &[&self.stage, &self.misses]);
            (score, steps)
        } else {
            let (sin, cos) = yaw.to_radians().sin_cos();
            let ahead = east * sin + north * cos;
            let right = east * cos - north * sin;
            let away = |by: f64, plus: &str, minus: &str| {
                let words = if by > 0. { plus } else { minus };
                (by.abs() >= 0.3).then(|| format!("{} {words}", quantity(Some(by.abs()), 1, "m")))
            };
            let way: Vec<_> = [
                away(ahead, t("adelante"), t("atrás")),
                away(right, t("a la derecha"), t("a la izquierda")),
                away(up, t("arriba"), t("abajo")),
            ]
            .into_iter()
            .flatten()
            .collect();
            let way = if self.held > 0. || way.is_empty() {
                t("Quieto aquí").to_owned()
            } else {
                way.join(", ")
            };
            let label = [
                t("Mantén posición"),
                t("Avanza 4 m al norte"),
                t("Vuelve al inicio"),
            ][self.stage];
            (label.to_owned(), way)
        };
        let clock = if done {
            self.elapsed
        } else {
            60. - self.elapsed
        };
        json!({
            "step": self.stage,
            "label": label,
            "detail": detail,
            "time": quantity(Some(clock), 0, "s"),
            "progress": self.progress(),
            "done": done,
        })
    }
}

#[test]
fn manual_drill_scores_hold_travel_and_return_without_commands() {
    let mut d = Drill::new([0.; 3]);
    d.observe([0.; 3], false, 0.1);
    d.observe([3.; 3], true, 0.1);
    d.observe([3.; 3], true, 0.1);
    assert_eq!(d.misses, 1);
    for north in [0., 4., 0.] {
        for _ in 0..30 {
            d.observe([0., north, 0.], false, 0.1);
        }
    }
    assert!(d.finished());
    assert_eq!(d.view(0., false)["label"], "95 de 100 puntos");
    let mut d = Drill::new([0.; 3]);
    for _ in 0..601 {
        d.observe([2.; 3], false, 0.1);
    }
    assert!(d.finished() && d.stage == 0);
}

#[test]
fn the_exercise_points_the_way_the_pilot_flies_it() {
    let way = |pos: [f64; 3], yaw: f64| {
        let mut drill = Drill::new([0.; 3]);
        drill.observe(pos, false, 0.1);
        drill.view(yaw, false)["detail"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    for (pad, hint) in [
        (false, t("WASD y flechas · Q/E cámara")),
        (true, t("Palancas · LB/RB cámara")),
    ] {
        assert_eq!(Drill::new([0.; 3]).view(0., pad)["detail"], hint);
    }
    // Three metres south of the mark: ahead looking north, behind looking south.
    assert_eq!(way([0., -3., 0.], 0.), "3,0\u{a0}m adelante");
    assert_eq!(way([0., -3., 0.], 180.), "3,0\u{a0}m atrás");
    assert_eq!(way([0., -3., 0.], 90.), "3,0\u{a0}m a la izquierda");
    assert_eq!(way([0., 0., 2.], 90.), "2,0\u{a0}m abajo");
    assert_eq!(way([0.1, 0., 0.], 90.), "Quieto aquí");
}

// Keep a new choice separate from the last recording until the pilot confirms.
#[derive(Clone, Copy)]
struct Preparation {
    setup: Setup,
    timed_loss: bool,
}

#[derive(Default, PartialEq)]
enum LossTrial {
    #[default]
    Off,
    Scheduled,
    Fired,
}

#[derive(Default)]
pub(super) struct Lesson {
    drill: Option<Drill>,
    pending: Option<Preparation>,
    run: Option<Guide>,
    loss: LossTrial,
    banner: bool,
    review: bool,
    /// The clock of the review: where it is and, while playing, when it last moved.
    cursor: Option<f64>,
    playing: Option<Instant>,
    /// How many times faster than it was flown. As flown, if not chosen.
    pub(super) speed: Option<f64>,
}

impl Lesson {
    /// The manoeuvre under way or just ended, for the scene to show it.
    pub(super) fn guide(&self) -> Option<&Guide> {
        self.run.as_ref()
    }

    /// Repeat the choice even if the pilot stopped before the scheduled event.
    pub(super) fn timed_loss(&self) -> bool {
        self.loss != LossTrial::Off
    }

    /// Neither an ordinary loss nor a manual cut at the same time is the trial.
    pub(super) fn loss_at(&self) -> Option<f64> {
        let run = self.run.as_ref()?;
        (self.loss == LossTrial::Fired
            && run.task() == Task::Follow
            && run.end() == Some(End::Lost))
        .then(|| run.elapsed())
    }
}

fn name(task: Task) -> &'static str {
    match task {
        Task::Follow => "Sígueme",
        Task::Watch => "Vigilar",
        Task::Search => "Buscar",
        Task::Orbit => "Órbita",
    }
}

impl Lesson {
    pub(super) fn active(&self) -> bool {
        self.run.as_ref().is_some_and(|g| g.end().is_none())
    }
    fn recorded(&self) -> bool {
        self.run
            .as_ref()
            .is_some_and(|g| g.end().is_some() && !g.samples().is_empty())
    }
    /// Moves the review on, and returns where it is and whether it goes on.
    /// It stops by itself when the window loses focus or the page stops
    /// looking: it never runs ahead unseen.
    fn clock(&mut self, now: Instant, focused: bool) -> (f64, bool) {
        let length = self.run.as_ref().map_or(0., Guide::elapsed);
        let mut at = self.cursor.unwrap_or(length).clamp(0., length);
        if let Some(last) = self.playing.take() {
            let passed = now.saturating_duration_since(last);
            if focused && passed < Duration::from_millis(500) {
                let speed = self.speed.unwrap_or(1.);
                at = (at + passed.as_secs_f64() * speed).min(length);
                self.playing = (at < length).then_some(now);
            }
        }
        self.cursor = Some(at);
        (at, self.playing.is_some())
    }
    pub(super) fn finish(&mut self, reason: End) {
        self.pending = None;
        if let Some(run) = &mut self.run {
            run.finish(reason);
        }
    }
    pub(super) fn waiting(&self) -> bool {
        self.pending.is_some()
    }
    pub(super) fn has_drill(&self) -> bool {
        self.drill.is_some()
    }

    pub(super) fn drill_score(&self) -> Option<u32> {
        self.drill
            .as_ref()
            .filter(|d| d.finished())
            .map(Drill::score)
    }
    pub(super) fn after_step(&mut self, sim: &Sim, manual_dt: f64) {
        let flown = manual_dt > 0. && sim.phase() == Phase::Flying;
        if let Some(drill) = self.drill.as_mut().filter(|d| d.started && flown) {
            let p = sim.pose();
            drill.observe(
                [p.e, p.n, p.up],
                sim.in_contact() || sim.crashed(),
                manual_dt,
            );
        }
        if let Some(run) = &mut self.run {
            run.after_step(sim);
            // Count simulated time only. Record the last pose first and let any
            // interruption on this same physics step keep its original cause.
            if self.loss == LossTrial::Scheduled
                && run.end().is_none()
                && run.elapsed() >= 12. - 1e-9
            {
                run.finish(End::Lost);
                self.loss = LossTrial::Fired;
            }
        }
    }
    // A held control can interrupt a lesson but must never re-start one.
    pub(super) fn input(
        &mut self,
        sim: &Sim,
        dt: f64,
        manual: SimInput,
        blocked: bool,
        idle: bool,
    ) -> SimInput {
        if let Some(drill) = &mut self.drill {
            let flying = sim.phase() == Phase::Flying;
            if !drill.started {
                // A hover frozen at launch is not a 30-point manoeuvre. Require
                // a real flight axis after the input gates, not a camera adjustment.
                let p = sim.pose();
                drill.origin = [p.e, p.n, p.up];
                drill.started = flying
                    && [manual.roll, manual.pitch, manual.throttle, manual.yaw]
                        .iter()
                        .any(|v| v.abs() > 0.05);
            } else if !drill.finished() && !(flying && sim.engaged()) {
                // A return, a landing or the jump back to the clearing is not the
                // pilot's flying: it ends the exercise without a mark.
                self.drill = None;
            }
        }
        if blocked || !idle {
            self.finish(if blocked { End::Stopped } else { End::Manual });
        }
        if let Some(g) = self.run.as_mut().filter(|g| g.end().is_none()) {
            return g.step(sim, dt);
        }
        manual
    }
}

/// Chosen or not, a pad that drifts would take over at once.
fn off_centre(pad: Option<GamepadReading>) -> bool {
    pad.is_some_and(|p| {
        [p.lx, p.ly, p.rx, p.ry]
            .iter()
            .any(|v| !v.is_finite() || v.abs() >= 0.06)
    })
}

impl DemoState {
    pub(super) fn reason(&self) -> Option<&'static str> {
        if self.video.is_some() || self.fpv.is_none() {
            Some("Vuelve a la cámara del simulador para practicar.")
        } else if self.sim.profile().is_whoop() {
            Some("Estas maniobras se hacen con el perfil asistido.")
        } else if !self.snapshot.control_ready() {
            Some("Telemetría del simulador no disponible")
        } else if self.snapshot.dry
            || self.sim.phase() != Phase::Flying
            || self.sim.in_contact()
            || self.sim.crashed()
            || !self.snapshot.home.is_some_and(|h| h.homepoint_set)
            || self.snapshot.osd.as_ref().is_none_or(|o| o.sats == 0)
        {
            Some("Vuelve a empezar en el aire desde Pausa.")
        } else {
            None
        }
    }

    pub(crate) fn virtual_pilot(&self) -> Option<[f64; 2]> {
        let run = self.lesson.run.as_ref()?;
        if run.task() != Task::Follow || self.reference_lost() {
            return None;
        }
        // Keep the walker's last known point after manual takeover. Reverting
        // to the default pilot near home would draw a fictitious jump.
        let [e, n] = run.samples().last()?.target;
        let [lat, lon] = self.sim.pose().home;
        Some([
            lat + n / 111_320.,
            lon + e / (111_320. * lat.to_radians().cos()),
        ])
    }
    pub(crate) fn reference_lost(&self) -> bool {
        self.lesson.run.as_ref().is_some_and(|g| {
            g.task() == Task::Follow && matches!(g.end(), Some(End::Lost | End::Unavailable))
        })
    }
}

impl CometaApp {
    pub(super) fn lesson_source(&self) -> Source {
        if let Some(d) = &self.demo {
            if let Some(msg) = d.reason() {
                return Source::Blocked(msg);
            }
            return Source::Simulator;
        }
        if !self.can_start_demo() {
            if !self.interrupted_flights.is_empty() && self.snapshot.stage != Stage::Live {
                return Source::Blocked(FLIGHT_UNRESOLVED);
            }
            let frame = self.video_live && self.recent_frame() && !self.snapshot.video_recovering;
            let vision = if !self
                .library
                .catalog
                .models
                .iter()
                .any(|d| crate::models::supports(d, self.settings.detect_mode))
            {
                Observation::NeedsModel
            } else if !self.settings.detect {
                Observation::Off
            } else if crate::models::active(self).is_empty()
                || self
                    .detection
                    .as_ref()
                    .is_some_and(|d| !d.unavailable_reason().is_empty())
            {
                Observation::Error
            } else if !frame {
                Observation::NoFrame
            } else if let Some(result) = self.current_detection() {
                Observation::Live(result.confirmed.len())
            } else {
                Observation::Waiting
            };
            let position = crate::record::reading(&self.snapshot, self.capture.is_some(), 0.)
                .gps
                .is_some();
            return Source::Connected {
                frame,
                vision,
                position,
            };
        }
        Source::Offline
    }

    pub(crate) fn start_manual_practice(&mut self) {
        if let Some(d) = self.demo.as_mut().filter(|d| !d.sim.workshop()) {
            d.leave_challenge(self.demo_wind);
            let p = d.sim.pose();
            d.lesson.drill = Some(Drill::new([p.e, p.n, p.up]));
            self.show_cockpit();
        }
    }

    #[cfg(test)]
    pub(super) fn prepare_lesson(&mut self, task: Task) {
        self.prepare_guided_lesson(task, false);
    }

    pub(super) fn prepare_guided_lesson(&mut self, task: Task, timed_loss: bool) {
        if self.confirm.is_some() || self.bench.is_some() || !self.keys.focused {
            return;
        }
        let setup = Setup {
            task,
            ..self.autopilot.setup()
        };
        if matches!(self.lesson_source(), Source::Offline) {
            self.toggle_demo();
        }
        let Some(d) = self.demo.as_mut().filter(|d| !d.sim.workshop()) else {
            return;
        };
        if let Some(reason) = d.reason() {
            self.toast(t(reason), Tone::Warn);
            return;
        }
        d.lesson.finish(End::Stopped);
        d.leave_challenge(self.demo_wind);
        d.lesson.drill = None;
        d.lesson.pending = Some(Preparation {
            setup,
            timed_loss: task == Task::Follow && timed_loss,
        });
        d.lesson.review = false;
        d.lesson.banner = false;
        self.show_cockpit();
        self.demo_paused = false;
        self.sticks_hold = true;
        self.key_axes = [0.; 5];
    }

    pub(super) fn prepared_lesson(&self) -> bool {
        self.demo
            .as_ref()
            .is_some_and(|d| d.lesson.pending.is_some())
    }
    pub(super) fn lesson_frame_ready(&self) -> bool {
        self.video_live && self.recent_frame() && self.scene_ready()
    }
    pub(super) fn start_lesson(&mut self) {
        if !self.lesson_frame_ready()
            || self.menu_open
            || !self.keys.focused
            || self.demo_paused
            || self.confirm.is_some()
            || self.map_studio.open
            || self.dry
            || self.sticks_hold
            || self.pad_hold_frame
            || self.bench.is_some()
            || self.key_axes.iter().any(|a| a.abs() > 0.0)
            || off_centre(self.pad_reading)
        {
            return;
        }
        let Some(d) = &mut self.demo else { return };
        if d.reason().is_some() {
            return;
        }
        let Some(Preparation { setup, timed_loss }) = d.lesson.pending.take() else {
            return;
        };
        d.lesson = Lesson {
            run: Some(Guide::with(setup, &d.sim)),
            loss: if timed_loss {
                LossTrial::Scheduled
            } else {
                LossTrial::Off
            },
            banner: true,
            ..Default::default()
        };
        d.sim_at = Instant::now();
    }

    pub(super) fn stop_lesson(&mut self, reason: End) {
        if let Some(d) = &mut self.demo {
            d.lesson.finish(reason);
        }
    }
    pub(super) fn guiding(&self) -> bool {
        self.demo.as_ref().is_some_and(|d| d.lesson.active())
    }
    pub(crate) fn has_lesson(&self) -> bool {
        self.demo.as_ref().is_some_and(|d| d.lesson.recorded())
    }
    pub(crate) fn reviewing_lesson(&self) -> bool {
        self.demo
            .as_ref()
            .is_some_and(|d| d.lesson.review && d.lesson.recorded())
    }
    pub(crate) fn set_lesson_review(&mut self, open: bool) {
        if let Some(d) = &mut self.demo {
            d.lesson.review = open && d.lesson.recorded();
            d.lesson.cursor = None;
            d.lesson.playing = None;
        }
    }
    /// The finished exercise, while its review is open.
    pub(super) fn replaying(&self) -> Option<&Guide> {
        let demo = self.demo.as_ref()?;
        demo.lesson.run.as_ref().filter(|_| self.reviewing_lesson())
    }
    pub(super) fn replay_clock(&mut self, now: Instant) -> (f64, bool) {
        let focused = self.keys.focused;
        match &mut self.demo {
            Some(d) => d.lesson.clock(now, focused),
            None => (0., false),
        }
    }
    pub(super) fn replay_play(&mut self, on: bool, now: Instant) {
        if !self.reviewing_lesson() {
            return;
        }
        let focused = self.keys.focused;
        let Some(d) = &mut self.demo else { return };
        let (at, _) = d.lesson.clock(now, focused);
        if on && at >= d.lesson.run.as_ref().map_or(0., Guide::elapsed) {
            d.lesson.cursor = Some(0.);
        }
        d.lesson.playing = on.then_some(now);
    }
    pub(super) fn replay_seek(&mut self, to: f64) {
        if let Some(d) = &mut self.demo {
            d.lesson.cursor = Some(to);
            d.lesson.playing = None;
        }
    }
    pub(super) fn replay_speed(&mut self, speed: f64, now: Instant) {
        if let Some(d) = &mut self.demo {
            // What has been played so far counts at the speed it had.
            d.lesson.clock(now, self.keys.focused);
            d.lesson.speed = Some(speed);
        }
    }
    /// Forgets the recorded exercise. The page asks first.
    pub(super) fn delete_lesson(&mut self) {
        if !self.has_lesson() {
            return;
        }
        if let Some(d) = &mut self.demo {
            let drill = d.lesson.drill.take();
            d.lesson = Lesson {
                drill,
                ..Default::default()
            };
        }
    }
    pub(super) fn open_lesson_review(&mut self) {
        if !self.has_lesson() {
            return;
        }
        self.set_lesson_review(true);
        self.show_tab(Tab::Autopilot);
    }

    /// A guided manoeuvre for the page: waiting for the pilot, flying or over.
    pub(super) fn lesson_view(&self) -> Option<Value> {
        let lesson = &self.demo.as_ref()?.lesson;
        if !self.lesson_visible() {
            return None;
        }
        if let Some(Preparation { setup, timed_loss }) = lesson.pending {
            let Setup { task, area, orbit } = setup;
            let hold = self.sticks_hold || off_centre(self.pad_reading);
            let ready = !hold && self.lesson_frame_ready();
            let local = t("Simulación local");
            let loss = t("Pérdida a los 12 s");
            return Some(json!({
                "state": "ready",
                "title": t(name(task)),
                "status": if hold { t("Centra los mandos") } else if timed_loss { loss } else { local },
                "detail": match task {
                    Task::Follow if timed_loss => if hold { loss } else { local }.to_owned(),
                    Task::Search => area.to_string(),
                    Task::Orbit => {
                        let way = if orbit.clockwise { t("Horario") } else { t("Antihorario") };
                        format!("{} · {way}", quantity(Some(orbit.radius()), 0, "m"))
                    }
                    Task::Follow | Task::Watch => String::new(),
                },
                "tone": tone(if hold { Tone::Warn } else { Tone::Info }),
                "start": act(t("Iniciar simulación"), ready, None),
            }));
        }
        let run = lesson.run.as_ref()?;
        let (state, status, level) = match run.end() {
            None => ("running", t("Simulación local"), Tone::Info),
            Some(End::Complete) => ("ended", t("Maniobra completada"), Tone::Ok),
            Some(End::Manual) => ("ended", t("Control manual"), Tone::Info),
            Some(End::Stopped) => ("ended", t("Maniobra detenida"), Tone::Info),
            Some(End::Lost) => ("ended", t("Referencia perdida"), Tone::Warn),
            Some(End::Unavailable) => ("ended", t("Simulación interrumpida"), Tone::Warn),
            Some(End::Timeout) => ("ended", t("Se acabó el tiempo"), Tone::Warn),
        };
        let time = quantity(Some(run.elapsed()), 1, "s");
        Some(json!({
            "state": state,
            "title": t(name(run.task())),
            "status": status,
            "detail": match run.coverage() {
                Some((done, all)) if run.task() == Task::Orbit => {
                    fill("~, cuartos de vuelta ~ de ~", &[&time, &done, &all])
                }
                Some((done, all)) => fill("~, pasadas ~ de ~", &[&time, &done, &all]),
                None => time,
            },
            "tone": tone(level),
            "start": null,
        }))
    }

    pub(super) fn drill_view(&self) -> Option<Value> {
        let demo = self.demo.as_ref()?;
        let drill = demo.lesson.drill.as_ref()?;
        // The device that is flying, chosen as the demo tick chooses it.
        let pad = self.settings.input_source == InputSource::Gamepad && self.pad_reading.is_some();
        Some(drill.view(demo.sim.pose().yaw, pad))
    }

    pub(super) fn close_lesson(&mut self) {
        if let Some(demo) = &mut self.demo {
            demo.lesson.banner = false;
        }
    }

    pub(super) fn close_drill(&mut self) {
        if let Some(demo) = &mut self.demo {
            demo.lesson.drill = None;
        }
    }

    /// Where the reference of the manoeuvre falls in the picture, in parts of
    /// it. It comes from the same pose and projection as the simulated camera:
    /// never a vision detection nor a place in the real world.
    pub(super) fn lesson_aim(&self) -> Option<Value> {
        let demo = self.demo.as_ref().filter(|demo| demo.video.is_none())?;
        let guide = demo.lesson.run.as_ref().filter(|g| g.end().is_none())?;
        let (w, h) = self.shown?;
        // The ring goes over the picture: same pose as the camera.
        let pose = *lock(&demo.pose);
        let view = View::new(&pose);
        let world = World::bundled();
        let place = |east: f64, north: f64, above: f64| {
            let point = [east, north, world.ground_h(east, north) + above];
            let to: [f64; 3] = std::array::from_fn(|i| point[i] - view.pos[i]);
            let along = |axis: [f64; 3]| axis[0] * to[0] + axis[1] * to[1] + axis[2] * to[2];
            let depth = along(view.f);
            let scale = 0.5 / (depth * pose.hfov_tan());
            let down = scale * f64::from(w) / f64::from(h);
            let part = |v: f64| (v * 1e4).round() / 1e4;
            (depth >= 0.2).then(|| {
                [
                    part(0.5 + along(view.r) * scale),
                    part(0.5 - along(view.u) * down),
                ]
            })
        };
        let task = guide.task();
        let [east, north] = guide.target();
        let [x, y] = place(east, north, if task == Task::Follow { 1.2 } else { 0. })?;
        let inside = task == Task::Watch && guide.visitor_inside(guide.elapsed());
        let what = match task {
            Task::Follow => t("Piloto virtual"),
            Task::Watch if inside => t("Cruce simulado"),
            Task::Watch => t("Punto de observación"),
            Task::Search => t("Centro del barrido"),
            Task::Orbit => t("Centro de la órbita"),
        };
        // Half a ring behind the camera is not a ring.
        let ring: Option<Vec<_>> = (task == Task::Watch)
            .then(|| {
                (0..48)
                    .map(|i| {
                        let (sin, cos) = (std::f64::consts::TAU * f64::from(i) / 48.).sin_cos();
                        place(east + cos * WATCH_RADIUS, north + sin * WATCH_RADIUS, 0.)
                    })
                    .collect()
            })
            .flatten();
        let away = (pose.e - east).hypot(pose.n - north);
        Some(json!({
            "x": x,
            "y": y,
            "label": format!("{what}, {}", quantity(Some(away), 1, "m")),
            "tone": tone(if inside { Tone::Warn } else { Tone::Info }),
            "ring": ring,
        }))
    }

    pub(super) fn lesson_visible(&self) -> bool {
        self.demo
            .as_ref()
            .is_some_and(|d| d.video.is_none() && (d.lesson.pending.is_some() || d.lesson.banner))
    }
}
