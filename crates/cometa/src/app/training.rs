//! The Autopilot page: guided tasks in the simulator, and nothing else.
use super::*;
use crate::autopilot::{Draft, Frame, Observation, Refused, Run, Source};
use crate::bridge::{slice, tone, Answer, Args, Zone, DONE};
use crate::format::quantity;
use crate::guide_replay::interpolate;
use crate::i18n::{fill, t};
use cometa_core::demo_guide::{AreaError, End, Guide, SearchArea, Task, WATCH_RADIUS};
use cometa_core::demo_sim::{Phase, SimProfile, START_YAW};
use cometa_core::demo_world::World;
use serde_json::{json, Value};

pub(crate) const ZONE: Zone = Zone {
    open: |_| {},
    slices: &[
        slice("pilot", 100, pilot),
        slice("flown", 200, review),
        slice("playhead", 33, playhead),
    ],
    command,
    #[cfg(test)]
    scenes: tests::scenes,
};

const TASKS: [(Task, &str); 3] = [
    (Task::Follow, "follow"),
    (Task::Watch, "watch"),
    (Task::Search, "search"),
];

fn id(task: Task) -> &'static str {
    TASKS.iter().find(|(one, _)| *one == task).unwrap().1
}

fn metres(value: f64, decimals: usize) -> String {
    quantity(Some(value), decimals, "m")
}

fn fact(label: &str, value: String) -> Value {
    json!({ "label": label, "value": value })
}

fn length(path: &[[f64; 2]]) -> f64 {
    path.windows(2)
        .map(|p| (p[1][0] - p[0][0]).hypot(p[1][1] - p[0][1]))
        .sum()
}

fn places(frame: &Frame, points: &[[f64; 2]]) -> Vec<[f64; 2]> {
    points.iter().map(|&p| frame.place(p)).collect()
}

/// The corners of the whole grid: what the map keeps in sight while the area
/// changes.
fn grid_corners(frame: &Frame) -> Vec<[f64; 2]> {
    let [wide, deep] = SearchArea::GRID;
    [[0, 0], [wide, 0], [wide, deep], [0, deep]]
        .map(|v| frame.place(frame.scene(SearchArea::local(v))))
        .into()
}

fn ring(frame: &Frame, [e, n]: [f64; 2], radius: f64) -> Vec<[f64; 2]> {
    (0..=48)
        .map(|i| {
            let (sin, cos) = (std::f64::consts::TAU * f64::from(i) / 48.).sin_cos();
            frame.place([e + cos * radius, n + sin * radius])
        })
        .collect()
}

/// The clearing as the demo opens it.
fn clearing() -> Sim {
    let mut sim = Sim::with_world(&cometa_core::demo::demo_snapshot(), World::bundled());
    sim.hover_at_home();
    sim
}

/// The simulator the next manoeuvre would start from: the one running, or else
/// the clearing.
fn start(app: &CometaApp) -> Sim {
    match &app.demo {
        Some(demo) if !demo.sim.workshop() && demo.reason().is_none() => demo.sim.clone(),
        _ => clearing(),
    }
}

/// Runs the chosen manoeuvre ahead once for each place it can start from.
fn rehearse(app: &mut CometaApp) -> (Frame, Run) {
    let sim = start(app);
    let frame = Frame::new(&sim.pose());
    let key = (app.autopilot.task, app.autopilot.area, frame.key());
    if app.autopilot.rehearsed.as_ref().map(|(k, _)| *k) != Some(key) {
        let cfg = DemoState::sim_config(&app.settings);
        app.autopilot.rehearsed = Some((key, Run::new(key.0, key.1, sim, &cfg)));
    }
    (frame, app.autopilot.rehearsed.as_ref().unwrap().1.clone())
}

fn observed(frame: bool, vision: Observation, position: bool) -> Value {
    let row = |label: &str, text: &str, level: Tone| json!({ "label": label, "text": text, "tone": tone(level) });
    let (state, level) = match vision {
        Observation::NeedsModel => (t("Falta un modelo"), Tone::Warn),
        Observation::Off => (t("Desactivada"), Tone::Quiet),
        Observation::NoFrame => (t("Sin vídeo"), Tone::Warn),
        Observation::Waiting => (t("Sin muestra reciente"), Tone::Warn),
        Observation::Error => (t("Revisar el modelo"), Tone::Danger),
        Observation::Live(_) => (t("Activa"), Tone::Ok),
    };
    let video = if frame {
        row(t("Vídeo"), t("Con imagen"), Tone::Ok)
    } else {
        row(t("Vídeo"), t("Sin vídeo"), Tone::Warn)
    };
    let gps = if position {
        row(t("GPS"), t("Con posición"), Tone::Ok)
    } else {
        row(t("GPS"), t("Sin posición"), Tone::Warn)
    };
    json!({
        "picture": frame,
        "rows": [video, gps, row(t("Visión"), state, level)],
        "seen": match vision {
            Observation::Live(n) => Some(n),
            _ => None,
        },
        "needsModel": vision == Observation::NeedsModel,
    })
}

/// What stands between the pilot and a guided task, and the button that fixes it.
fn fix(demo: &DemoState) -> Option<&'static str> {
    if demo.video.is_some() || demo.fpv.is_none() {
        Some("camera")
    } else if demo.sim.profile().is_whoop() {
        Some("profile")
    } else {
        demo.snapshot.control_ready().then_some("air")
    }
}

fn pilot(app: &mut CometaApp) -> Value {
    let drill = app.autopilot.drill;
    let task = if drill {
        "drill"
    } else {
        id(app.autopilot.task)
    };
    let review = app.has_lesson();
    let (source, blocked) = match app.lesson_source() {
        Source::Connected {
            frame,
            vision,
            position,
        } => {
            return json!({
                "source": "connected",
                "observed": observed(frame, vision, position),
                "task": task,
                "blocked": null,
                "plan": null,
                "review": review,
            })
        }
        Source::Offline => ("offline", None),
        Source::Simulator => ("simulator", None),
        // The manual exercise is flown by hand: any profile will do.
        Source::Blocked(_) if drill => ("simulator", None),
        Source::Blocked(why) => ("blocked", Some(why)),
    };
    let blocked = blocked.map(|why| {
        let fix = app.demo.as_ref().and_then(fix);
        json!({ "why": t(why), "fix": fix })
    });
    json!({
        "source": source,
        "observed": null,
        "task": task,
        "blocked": blocked,
        "plan": plan(app),
        "review": review,
    })
}

/// What is going to happen, in figures and on the map.
fn plan(app: &mut CometaApp) -> Value {
    if app.autopilot.drill {
        let frame = Frame::new(&start(app).pose());
        let last = app.autopilot.last_drill;
        let here = frame.scene([0.; 2]);
        return json!({
            "facts": [
                fact(t("Tiempo"), "60 s".into()),
                fact(t("Última vez"), last.map_or("—".into(), |s| format!("{s}/100"))),
            ],
            "warning": null,
            "fix": null,
            // The mark is true north, so north stays up.
            "bearing": 0,
            "start": frame.place(here),
            "path": [frame.place(here), frame.place([here[0], here[1] + 4.])],
            "reference": [],
            // The mark counts from a metre around it.
            "ring": ring(&frame, here, 1.),
            "extent": ring(&frame, frame.scene([0., 2.]), WATCH_RADIUS),
            "outline": null,
            "mark": frame.place([here[0], here[1] + 4.]),
            "area": null,
            "draw": null,
        });
    }
    let (frame, run) = rehearse(app);
    let task = app.autopilot.task;
    let area = app.autopilot.area;
    let seconds = |s: f64| quantity(Some(s), 0, "s");
    let facts = match task {
        Task::Follow => vec![
            fact(t("Recorrido"), metres(length(&run.path), 0)),
            fact(t("Altura"), metres(run.height, 1)),
            fact(t("Duración"), seconds(run.seconds)),
        ],
        Task::Watch => vec![
            fact(t("Altura"), metres(run.height, 1)),
            fact(t("El cruce empieza"), fill("a los ~ s", &[&5])),
            fact(t("Duración"), seconds(run.seconds)),
        ],
        Task::Search => vec![
            fact(t("Superficie"), format!("{} m²", area.square_metres())),
            fact(t("Pasadas"), area.rows().to_string()),
            fact(t("Tarda unos"), seconds(run.seconds)),
            fact(t("Altura"), metres(run.height, 1)),
        ],
    };
    let short = run.end != Some(End::Complete);
    let late = task == Task::Search && run.seconds >= 44.9;
    // Where the last manoeuvre left it there may be trees in the way.
    let astray = short && !late && frame.key() != Frame::new(&clearing().pose()).key();
    let warning = short.then(|| {
        if late {
            let (done, all) = run.passes.unwrap_or_default();
            fill(
                "No da tiempo en 45 s: llega a ~ de ~ pasadas",
                &[&done, &all],
            )
        } else {
            t("Desde aquí la maniobra no llega al final").to_owned()
        }
    });
    let watch = task == Task::Watch;
    let point = run.reference.first().copied().unwrap_or_default();
    // The visitor's way across the point, from the start of the script to its end.
    let reference = if watch {
        vec![
            [point[0] - 2. * WATCH_RADIUS, point[1]],
            [point[0] + 2. * WATCH_RADIUS, point[1]],
        ]
    } else if task == Task::Follow {
        run.reference.clone()
    } else {
        Vec::new()
    };
    let search = task == Task::Search;
    let outline: Option<Vec<_>> = search.then(|| {
        let ring = area.outline();
        ring.iter()
            .chain(ring.first())
            .map(|&p| frame.place(frame.scene(p)))
            .collect()
    });
    let extent = match task {
        Task::Follow => places(&frame, &[run.path.clone(), reference.clone()].concat()),
        Task::Watch => ring(&frame, point, WATCH_RADIUS),
        Task::Search => grid_corners(&frame),
    };
    json!({
        "facts": facts,
        "extent": extent,
        "warning": warning,
        "fix": astray.then_some("clearing"),
        "bearing": frame.heading.to_degrees(),
        "start": frame.place(frame.scene([0.; 2])),
        "path": places(&frame, &run.path),
        "reference": places(&frame, &reference),
        "ring": watch.then(|| ring(&frame, point, WATCH_RADIUS)),
        "outline": outline,
        "mark": null,
        "area": search.then(|| shape(app, &frame)),
        "draw": search.then(|| drawing(app, &frame)).flatten(),
    })
}

fn size_id(area: SearchArea) -> String {
    let (width, depth) = area.dimensions();
    format!("{width}x{depth}")
}

fn shape(app: &CometaApp, frame: &Frame) -> Value {
    let area = app.autopilot.area;
    let rect = area.vertices().is_none();
    let (width, depth) = area.dimensions();
    let [_, right, far, left] = area.corners();
    let handle =
        |edge: &str, at: [f64; 2]| json!({ "edge": edge, "at": frame.place(frame.scene(at)) });
    let handles = rect.then(|| {
        vec![
            handle("width", [right[0], (right[1] + far[1]) / 2.]),
            handle("depth", [(far[0] + left[0]) / 2., far[1]]),
            handle("corner", far),
        ]
    });
    json!({
        "label": area.to_string(),
        // Short, without the unit: three of them share the width of the column.
        "sizes": SearchArea::ALL.map(|a| {
            let (w, d) = a.dimensions();
            json!({ "value": size_id(a), "label": format!("{w} × {d}") })
        }),
        "size": if rect { size_id(area) } else { String::new() },
        "rect": rect.then(|| json!({ "width": width, "depth": depth })),
        "handles": handles.unwrap_or_default(),
    })
}

fn drawing(app: &CometaApp, frame: &Frame) -> Option<Value> {
    let draft = app.autopilot.draft.as_ref()?;
    let place = |v: [u8; 2]| frame.place(frame.scene(SearchArea::local(v)));
    let [wide, deep] = SearchArea::GRID;
    let across = (0..=deep).map(|y| [place([0, y]), place([wide, y])]);
    let up = (0..=wide).map(|x| [place([x, 0]), place([x, deep])]);
    let shape = SearchArea::polygon(&draft.points);
    let count = draft.points.len();
    let crossing = (shape == Err(AreaError::Crossing))
        .then(|| SearchArea::crossing(&draft.points))
        .flatten();
    let bad_edges: Vec<_> = crossing
        .into_iter()
        .flatten()
        .map(|i| [place(draft.points[i]), place(draft.points[(i + 1) % count])])
        .collect();
    let bad_points: Vec<usize> = match draft.refused {
        Some(Refused::Taken(at)) => vec![at],
        _ => Vec::new(),
    };
    let (status, level) = match (draft.refused, &shape) {
        (Some(Refused::Outside), _) => (
            t("Ese punto queda fuera de la cuadrícula").to_owned(),
            Tone::Warn,
        ),
        (Some(Refused::Taken(at)), _) => {
            (fill("Ahí ya está el vértice ~", &[&(at + 1)]), Tone::Warn)
        }
        (Some(Refused::Full), _) => (t("Ya están los 8 vértices").to_owned(), Tone::Warn),
        (None, Ok(area)) => (
            fill("~ m², pasadas: ~", &[&area.square_metres(), &area.rows()]),
            Tone::Ok,
        ),
        (None, Err(error)) => {
            let (words, level) = match error {
                AreaError::VertexCount => ("Marca al menos tres vértices", Tone::Info),
                AreaError::Repeated => ("Dos vértices en el mismo sitio. Mueve uno", Tone::Warn),
                AreaError::Crossing => (
                    "Los lados en rojo se cruzan. Mueve un vértice",
                    Tone::Danger,
                ),
                AreaError::Outside => ("Hay vértices fuera de la cuadrícula", Tone::Warn),
                AreaError::TooNarrow => ("Demasiado estrecha. Separa los vértices", Tone::Danger),
            };
            (t(words).to_owned(), level)
        }
    };
    let strips: Vec<_> = shape
        .iter()
        .flat_map(|area| area.strips())
        .map(|ends| ends.map(|p| frame.place(frame.scene(p))))
        .collect();
    Some(json!({
        "grid": across.chain(up).collect::<Vec<_>>(),
        "vertices": draft.points.iter().map(|&v| place(v)).collect::<Vec<_>>(),
        "cursor": place(draft.cursor),
        "at": draft.cursor,
        "status": status,
        "tone": tone(level),
        "badEdges": bad_edges,
        "badPoints": bad_points,
        "strips": strips,
        "valid": shape.is_ok(),
    }))
}

fn reason(end: Option<End>, out_of_time: bool) -> (&'static str, Tone) {
    match end {
        Some(End::Manual) => ("Tomaste el mando", Tone::Info),
        Some(End::Lost) => ("Se perdió la referencia", Tone::Warn),
        Some(End::Stopped) => ("Maniobra detenida", Tone::Info),
        Some(End::Unavailable) if out_of_time => ("Se acabó el tiempo", Tone::Warn),
        Some(End::Unavailable) => ("Simulación interrumpida", Tone::Warn),
        Some(End::Complete) | None => ("Maniobra completada", Tone::Ok),
    }
}

/// Instants at which something happened, in the order it did.
fn moments(guide: &Guide) -> Vec<Value> {
    let time = |s: f64| quantity(Some(s), 1, "s");
    let moment = |at: f64, to: Option<f64>, level: Tone, text: String| json!({ "at": at, "to": to, "tone": tone(level), "text": text, "time": time(at) });
    let mut out = Vec::new();
    if let Some(entry) = guide.watch_entry() {
        let leaves = guide.elapsed().min(entry + 4.);
        out.push(moment(
            entry,
            Some(leaves),
            Tone::Info,
            t("Cruce simulado").into(),
        ));
    }
    let mut passes = 0;
    for sample in guide.samples() {
        if let Some((done, all)) = guide.coverage_at(sample.t) {
            if done > passes {
                passes = done;
                let words = fill("Pasada ~ de ~", &[&done, &all]);
                out.push(moment(sample.t, None, Tone::Quiet, words));
            }
        }
    }
    let (words, level) = reason(guide.end(), out_of_time(guide));
    out.push(moment(guide.elapsed(), None, level, t(words).into()));
    out
}

fn out_of_time(guide: &Guide) -> bool {
    guide.task() == Task::Search && guide.elapsed() >= 44.9
}

/// The frame of a finished exercise, from where it started.
fn recorded_frame(app: &CometaApp, guide: &Guide) -> Frame {
    let mut pose = app.demo.as_ref().unwrap().sim.pose();
    let [e, n] = guide.samples()[0].drone;
    (pose.e, pose.n) = (e, n);
    pose.yaw = guide.heading().to_degrees() + START_YAW;
    Frame::new(&pose)
}

/// «What happened»: the finished exercise. It only changes when it does.
fn review(app: &mut CometaApp) -> Value {
    let Some(guide) = app.replaying() else {
        return Value::Null;
    };
    let frame = recorded_frame(app, guide);
    let samples = guide.samples();
    let task = guide.task();
    let drone: Vec<_> = samples.iter().map(|s| s.drone).collect();
    let apart = samples
        .iter()
        .map(|s| (s.drone[0] - s.target[0]).hypot(s.drone[1] - s.target[1]));
    let most = apart.clone().fold(0., f64::max);
    let mean = apart.sum::<f64>() / samples.len() as f64;
    let duration = guide.elapsed();
    let lasted = fact(t("Duración"), quantity(Some(duration), 1, "s"));
    let facts = match task {
        Task::Follow => vec![
            lasted,
            fact(t("Distancia media al piloto"), metres(mean, 1)),
            fact(t("Lo más lejos"), metres(most, 1)),
        ],
        Task::Watch => {
            let [e, n] = drone[0];
            let moved = drone
                .iter()
                .map(|p| (p[0] - e).hypot(p[1] - n))
                .fold(0., f64::max);
            vec![lasted, fact(t("Se movió del sitio"), metres(moved, 1))]
        }
        Task::Search => {
            let (done, all) = guide.coverage().unwrap_or_default();
            let area = guide.search_area().unwrap_or_default();
            vec![
                lasted,
                fact(t("Pasadas completas"), format!("{done}/{all}")),
                fact(t("Superficie"), format!("{} m²", area.square_metres())),
            ]
        }
    };
    // Evenly spaced, as the time bar draws them.
    let heights: Vec<f64> = (0..=180)
        .filter_map(|i| interpolate(samples, duration * f64::from(i) / 180.))
        .map(|s| (s.height * 10.).round() / 10.)
        .collect();
    let top = heights.iter().copied().fold(1., f64::max) * 1.15;
    let strips: Vec<_> = guide
        .search_strips()
        .map(|ends| ends.map(|p| frame.place(p)))
        .collect();
    let reference: Vec<_> = match task {
        Task::Follow => samples.iter().map(|s| frame.place(s.target)).collect(),
        _ => Vec::new(),
    };
    let outline = guide.search_outline().map(|ring| {
        ring.iter()
            .chain(ring.first())
            .map(|&p| frame.place(p))
            .collect::<Vec<_>>()
    });
    let (words, level) = reason(guide.end(), out_of_time(guide));
    let (title, followed) = match task {
        Task::Follow => (t("Sígueme"), t("Piloto virtual")),
        Task::Watch => (t("Vigilar"), t("Punto de observación")),
        Task::Search => (t("Buscar"), t("Pasadas previstas")),
    };
    json!({
        "task": id(task),
        "title": title,
        "end": { "text": t(words), "tone": tone(level) },
        "length": duration,
        "heights": heights,
        "top": top,
        "moments": moments(guide),
        "facts": facts,
        "followed": followed,
        "bearing": frame.heading.to_degrees(),
        "path": places(&frame, &drone),
        "reference": reference,
        "strips": strips,
        "ring": (task == Task::Watch).then(|| ring(&frame, samples[0].target, WATCH_RADIUS)),
        "extent": match task {
            Task::Search => grid_corners(&frame),
            Task::Watch => ring(&frame, samples[0].target, WATCH_RADIUS),
            Task::Follow => places(&frame, &[drone.clone(), samples.iter().map(|s| s.target).collect()].concat()),
        },
        "outline": outline,
        "note": (task == Task::Search)
            .then(|| t("Se mide el recorrido. La simulación no detecta objetos")),
    })
}

/// Where the player of the review is.
fn playhead(app: &mut CometaApp) -> Value {
    let (at, playing) = app.replay_clock(Instant::now());
    let Some(guide) = app.replaying() else {
        return Value::Null;
    };
    let Some(sample) = interpolate(guide.samples(), at) else {
        return Value::Null;
    };
    let frame = recorded_frame(app, guide);
    let now = match (guide.task(), guide.coverage_at(at)) {
        (Task::Search, Some((done, all))) => fill("~ de ~ pasadas", &[&done, &all]),
        (task, _) => {
            let [e, n] = sample.drone;
            let away = metres((e - sample.target[0]).hypot(n - sample.target[1]), 1);
            match task {
                Task::Watch => fill("A ~ del punto", &[&away]),
                _ => fill("A ~ del piloto virtual", &[&away]),
            }
        }
    };
    let visitor = guide.visitor_at(at).map(|p| frame.place(p));
    json!({
        "at": at,
        "playing": playing,
        "drone": frame.place(sample.drone),
        "reference": (guide.task() != Task::Search).then(|| frame.place(sample.target)),
        "visitor": visitor,
        "now": now,
    })
}

/// Preparing an outdoor exercise is an explicit scene choice on the planner
/// page. A running lesson can neither start nor reset the workshop.
fn prepare(app: &mut CometaApp, task: Task) {
    if app.confirm.is_some() || app.bench.is_some() || !app.keys.focused {
        return;
    }
    if app.demo_workshop && (app.demo.is_some() || matches!(app.lesson_source(), Source::Offline)) {
        app.change_workshop(false);
    }
    app.prepare_lesson(task);
}

/// The manual exercise: the same two confirmations are not needed, the pilot
/// flies it and nothing moves by itself.
fn practise(app: &mut CometaApp) {
    if app.confirm.is_some() || app.bench.is_some() || !app.keys.focused {
        return;
    }
    if matches!(app.lesson_source(), Source::Offline) {
        app.toggle_demo();
    }
    if app.demo.is_some() && app.demo_workshop {
        app.change_workshop(false);
    }
    let Some(demo) = &app.demo else { return };
    let why = if demo.video.is_some() || demo.fpv.is_none() {
        Some("Vuelve a la cámara del simulador para practicar.")
    } else if demo.sim.phase() != Phase::Flying {
        Some("Vuelve a empezar en el aire desde Pausa.")
    } else {
        None
    };
    if let Some(why) = why {
        app.toast(t(why), Tone::Warn);
        return;
    }
    app.stop_lesson(LessonEnd::Stopped);
    app.close_lesson();
    app.demo_paused = false;
    app.start_manual_practice();
}

fn command(app: &mut CometaApp, name: &str, args: &Args) -> Answer {
    let at = || Ok::<_, String>([args.num("lon")?, args.num("lat")?]);
    let here = |app: &CometaApp, place| Frame::new(&start(app).pose()).local(place);
    match name {
        "pilot.task" => {
            let to = args.str("to")?;
            if to == "drill" {
                app.autopilot.drill = true;
            } else {
                let task = TASKS.iter().find(|(_, one)| *one == to).ok_or("to")?.0;
                app.autopilot.drill = false;
                app.autopilot.task = task;
            }
            app.autopilot.draft = None;
        }
        "pilot.size" => {
            let to = args.str("to")?;
            app.autopilot.area = SearchArea::ALL
                .into_iter()
                .find(|&a| size_id(a) == to)
                .ok_or("to")?;
        }
        "pilot.nudge" => {
            let (width, depth) = app.autopilot.area.dimensions();
            app.autopilot.area = app.autopilot.area.resized(
                width as f64 + args.num("width")?,
                depth as f64 + args.num("depth")?,
            );
        }
        "pilot.handle" => {
            let edge = args.str("edge")?;
            let [x, y] = here(app, at()?);
            let area = app.autopilot.area;
            let (width, depth) = area.dimensions();
            // The rectangle stays centred on the drone and starts 0.5 m ahead.
            let wide = 2. * x.abs();
            let deep = y - 0.5;
            app.autopilot.area = match edge {
                "width" => area.resized(wide, depth as f64),
                "depth" => area.resized(width as f64, deep),
                "corner" => area.resized(wide, deep),
                _ => return Err("edge".into()),
            };
        }
        "pilot.draw" => {
            app.autopilot.draft = args.bool("on")?.then(|| Draft::new(app.autopilot.area));
        }
        "pilot.tap" | "pilot.vertex" | "pilot.cursor" | "pilot.add" | "pilot.undo"
        | "pilot.clear" => {
            let local = if matches!(name, "pilot.tap" | "pilot.vertex") {
                Some(here(app, at()?))
            } else {
                None
            };
            let Some(draft) = &mut app.autopilot.draft else {
                return DONE;
            };
            match name {
                "pilot.tap" => draft.tap(local.unwrap_or_default()),
                "pilot.vertex" => draft.drag(args.num("i")? as usize, local.unwrap_or_default()),
                "pilot.cursor" => draft.step(args.num("x")? as i32, args.num("y")? as i32),
                "pilot.add" => draft.add(),
                "pilot.undo" => draft.undo(),
                _ => {
                    draft.points.clear();
                    draft.refused = None;
                }
            }
        }
        "pilot.use" => {
            let shape = app
                .autopilot
                .draft
                .as_ref()
                .and_then(|d| SearchArea::polygon(&d.points).ok());
            if let Some(area) = shape {
                app.autopilot.area = area;
                app.autopilot.draft = None;
            }
        }
        "pilot.prepare" => {
            if app.autopilot.draft.is_some() {
                return DONE;
            }
            if app.autopilot.drill {
                practise(app);
            } else {
                prepare(app, app.autopilot.task);
            }
        }
        "pilot.fix" => match app.demo.as_ref().and_then(fix) {
            Some("camera") => app.set_demo_fpv(),
            Some("profile") => app.set_demo_profile(SimProfile::Assisted),
            Some(_) => app.restart_demo(false),
            None => {}
        },
        "pilot.vision" | "pilot.models" => {
            app.library.browsing = name == "pilot.models";
            app.show_tab(Tab::Fauna);
        }
        "pilot.close" => app.set_lesson_review(false),
        "pilot.play" => app.replay_play(args.bool("on")?, Instant::now()),
        "pilot.seek" => app.replay_seek(args.num("to")?),
        "pilot.repeat" | "pilot.adjust" => {
            let Some(guide) = app.replaying() else {
                return DONE;
            };
            let (task, area) = (guide.task(), guide.search_area());
            app.autopilot.task = task;
            app.autopilot.drill = false;
            app.autopilot.draft = None;
            if let Some(area) = area {
                app.autopilot.area = area;
            }
            app.set_lesson_review(false);
            if name == "pilot.repeat" {
                prepare(app, task);
            }
        }
        "pilot.delete" => app.delete_lesson(),
        _ => return Ok(None),
    }
    DONE
}

#[cfg(test)]
#[path = "training_tests.rs"]
mod tests;
