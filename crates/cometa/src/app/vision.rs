//! The vision page: what the camera sees now and how sure it has to be.
use super::*;
use crate::bridge::{act, slice, tone, Answer, Args, Zone, DONE};
use crate::i18n::{named, t, text};
use crate::models;
use cometa_core::detect::{DetectMode, DetectorClasses};
use serde_json::{json, Value};

pub(crate) const ZONE: Zone = Zone {
    open: |_| {},
    slices: &[slice("vision", 200, vision)],
    command,
    #[cfg(test)]
    scenes,
};

const MODES: [(DetectMode, &str, &str); 3] = [
    (
        DetectMode::Surveillance,
        "surveillance",
        "Para ver qué hay: personas, animales y vehículos.",
    ),
    (
        DetectMode::Census,
        "census",
        "Para contar árboles desde arriba, mirando las copas.",
    ),
    (
        DetectMode::Fire,
        "fire",
        "Para buscar humo y llamas en el monte.",
    ),
];

/// What went wrong, in plain words: the engine's own message can carry a path of the disk.
pub(super) fn plain(why: &str) -> String {
    let words = if why.starts_with("onnxruntime no carga") {
        "No se pudo cargar el motor de visión. Reinstala Cometa."
    } else {
        "No se pudo usar el modelo. Compruébalo en Modelos."
    };
    text(crate::i18n::readable(why, words))
}

/// The models that can look for what the mode asks, and how their engines are.
fn engines(app: &CometaApp) -> Vec<Value> {
    let mode = app.settings.detect_mode;
    let selected = models::selected(app);
    let running = models::active(app);
    let status = app.detection.as_ref().filter(|_| app.settings.detect);
    let status = status.map(|d| d.status()).unwrap_or_default();
    let usable = app.library.catalog.models.iter();
    usable
        .filter(|m| models::supports(m, mode))
        .map(|m| {
            let engine = running
                .iter()
                .position(|id| *id == m.spec.id)
                .and_then(|i| status.get(i));
            let (state, detail) = match engine {
                None => ("off", String::new()),
                Some((provider, why)) if !provider.is_empty() && why.is_empty() => {
                    // "CoreMLExecutionProvider" is the runtime's name for CoreML.
                    let name = provider.replace("ExecutionProvider", "");
                    ("ready", name.replace("Dml", "DirectML"))
                }
                Some((_, why)) if why.is_empty() || why == "sin cargar" => {
                    ("loading", String::new())
                }
                Some((_, why)) => ("error", plain(why)),
            };
            json!({
                "id": m.spec.id,
                "name": t(&m.spec.display_name),
                "on": selected.contains(&m.spec.id),
                "state": state,
                "detail": detail,
            })
        })
        .collect()
}

/// What is in the picture now, one line for each kind of thing.
fn seen(app: &CometaApp) -> Vec<Value> {
    let Some((boxes, confirmed, ..)) = app.held_detections() else {
        return Vec::new();
    };
    let classes = DetectorClasses::current();
    let mode = app.settings.detect_mode;
    let mut kinds: Vec<(String, u32, f64, bool)> = Vec::new();
    for (i, b) in boxes.iter().enumerate() {
        let class = classes
            .get(b[5].max(0.) as usize)
            .map_or("objeto", String::as_str);
        if !mode.shows(class) {
            continue;
        }
        let sure = confirmed.contains(&i);
        match kinds.iter_mut().find(|(name, ..)| name == class) {
            Some(kind) => {
                kind.1 += 1;
                kind.2 = kind.2.max(b[4]);
                kind.3 |= sure;
            }
            None => kinds.push((class.into(), 1, b[4], sure)),
        }
    }
    kinds
        .into_iter()
        .map(|(class, count, conf, sure)| {
            let level = match class.to_lowercase().as_str() {
                "persona" | "person" | "fuego" | "fire" => Tone::Danger,
                _ if sure => Tone::Ok,
                _ => Tone::Warn,
            };
            json!({
                "label": named(&class),
                "count": count,
                "conf": (conf * 100.).round() as u32,
                "sure": sure,
                "tone": tone(level),
            })
        })
        .collect()
}

/// Classes the running models know and this mode leaves out.
fn hidden(app: &CometaApp) -> Vec<String> {
    let mode = app.settings.detect_mode;
    let classes = DetectorClasses::current();
    let mut out: Vec<String> = classes
        .iter()
        .filter(|class| app.settings.detect && !mode.shows(class))
        .map(|class| named(class).to_owned())
        .collect();
    out.truncate(6);
    out
}

fn mark(app: &CometaApp) -> Value {
    let why = if app.demo.is_some() {
        Some("El simulador no guarda avistamientos")
    } else if app.sightings.is_none() {
        Some("No se puede guardar · Falta la carpeta de avistamientos")
    } else if app.camera_frame().is_none() {
        Some("Requiere vídeo real")
    } else {
        None
    };
    act(t("Marcar avistamiento"), why.is_none(), why.map(text))
}

fn vision(app: &mut CometaApp) -> Value {
    let on = app.settings.detect;
    let mode = app.settings.detect_mode;
    let has_model = !models::active(app).is_empty();
    let result = app.current_detection();
    let problem = app
        .detection
        .as_ref()
        .map(|d| d.unavailable_reason())
        .unwrap_or_default();
    let (state, words, level) = if !has_model {
        ("needs_model", t("Falta un modelo"), Tone::Warn)
    } else if !on {
        ("off", t("Apagada"), Tone::Quiet)
    } else if !problem.is_empty() {
        ("error", t("El motor de visión ha fallado"), Tone::Danger)
    } else if !app.video_live {
        ("no_video", t("Esperando el vídeo"), Tone::Info)
    } else if result.is_none() {
        ("starting", t("Preparando el análisis"), Tone::Info)
    } else {
        ("live", t("Analizando"), Tone::Ok)
    };
    let service = app.detection.as_ref().filter(|_| on);
    let rate = service
        .filter(|_| result.is_some())
        .map(|d| (d.latest().2 * 10.).round() / 10.)
        .filter(|rate| *rate > 0.);
    let recommended = app.library.catalog.by_id(mode.default_model());
    let modes: Vec<Value> = MODES
        .iter()
        .map(|(one, id, hint)| json!({"id": id, "label": t(one.label()), "hint": t(hint)}))
        .collect();
    let chosen = MODES.iter().find(|(one, ..)| *one == mode).unwrap().1;
    json!({
        "tab": if app.library.browsing { "models" } else { "live" },
        "on": on,
        "state": state,
        "words": words,
        "tone": tone(level),
        "problem": if problem.is_empty() { String::new() } else { plain(&problem) },
        "mode": chosen,
        "modes": modes,
        "confidence": (app.settings.detect_conf * 100.).round() / 100.,
        "sound": app.settings.detect_sound,
        "muted": !app.settings.alert_sound,
        "vibration": app.settings.detect_vibration,
        "models": engines(app),
        "gpu": super::models::graphics(app),
        "others": app.library.catalog.models.iter().any(|m| m.is_available()),
        "recommended": recommended.map(|m| json!({"id": m.spec.id, "name": t(&m.spec.display_name)})),
        "rate": rate,
        "late": service.map_or(0, |d| d.late_frames()),
        "seen": seen(app),
        "hidden": hidden(app),
        "mark": mark(app),
        // The recorded clips of the simulator, when nothing real is connected.
        "examples": app.demo.is_some() || (app.capture.is_none() && !app.update_blocked()),
    })
}

/// Looking for something else needs a model that can find it.
fn look_for(app: &mut CometaApp, mode: DetectMode) {
    app.edit_settings(|s| s.detect_mode = mode);
    if !models::active(app).is_empty() {
        app.reload_vision();
        return;
    }
    let catalog = app.library.catalog.clone();
    let usable = catalog
        .by_id(mode.default_model())
        .filter(|m| models::supports(m, mode))
        .or_else(|| catalog.models.iter().find(|m| models::supports(m, mode)));
    match usable {
        Some(m) => app.set_vision_models(std::slice::from_ref(&m.spec.id)),
        None => app.reload_vision(),
    }
}

/// One model alone, looking for what it finds, with vision on.
fn watch_with(app: &mut CometaApp, id: &str) {
    let catalog = app.library.catalog.clone();
    let Some(model) = catalog.by_id(id) else {
        return;
    };
    let current = app.settings.detect_mode;
    let mode = std::iter::once(current)
        .chain(DetectMode::ALL)
        .find(|mode| models::supports(model, *mode));
    let Some(mode) = mode else { return };
    app.edit_settings(|s| s.detect_mode = mode);
    app.set_vision_models(std::slice::from_ref(&model.spec.id));
    if !app.settings.detect {
        app.request_vision(true);
    }
    app.library.browsing = false;
}

/// Adds or takes one of the models that run together. One has to stay.
fn keep_model(app: &mut CometaApp, id: &str, on: bool) -> bool {
    let mode = app.settings.detect_mode;
    let catalog = app.library.catalog.clone();
    let usable = |id: &str| catalog.by_id(id).is_some_and(|m| models::supports(m, mode));
    if !usable(id) {
        return false;
    }
    let mut ids = models::selected(app);
    ids.retain(|one| one != id);
    if on {
        ids.push(id.into());
    }
    if !ids.iter().any(|id| usable(id)) {
        app.toast(
            "Mantén al menos un modelo seleccionado o apaga Visión",
            Tone::Info,
        );
        return true;
    }
    app.set_vision_models(&ids);
    true
}

fn command(app: &mut CometaApp, name: &str, args: &Args) -> Answer {
    match name {
        "vision.tab" => {
            app.library.browsing = match args.str("tab")? {
                "live" => false,
                "models" => true,
                other => return Err(other.into()),
            }
        }
        "vision.set" => {
            let on = args.bool("on")?;
            app.request_vision(on);
        }
        "vision.mode" => {
            let id = args.str("mode")?;
            let found = MODES.iter().find(|(_, one, _)| *one == id);
            look_for(app, found.ok_or_else(|| id.to_owned())?.0);
        }
        "vision.confidence" => {
            // Steps of 0.05, inside what the engines accept.
            let value = (args.num("value")? * 20.).round().clamp(1., 19.) / 20.;
            app.edit_settings(|s| s.detect_conf = value);
            app.apply_vision();
        }
        "vision.model" => {
            let (id, on) = (args.str("id")?, args.bool("on")?);
            if !keep_model(app, id, on) {
                return Err("id".into());
            }
        }
        "vision.use" => watch_with(app, args.str("id")?),
        "vision.sound" => {
            let on = args.bool("on")?;
            app.edit_settings(|s| s.detect_sound = on);
        }
        "vision.vibration" => {
            let on = args.bool("on")?;
            app.edit_settings(|s| s.detect_vibration = on);
        }
        "vision.mark" => app.mark_sighting(),
        _ => return Ok(None),
    }
    DONE
}

#[cfg(test)]
fn scenes() -> Vec<CometaApp> {
    use super::interaction::isolated_app;
    use cometa_core::detect::gpu::Gpu;
    let empty = isolated_app();
    let mut windows = isolated_app();
    windows.library.gpu = || Some(Gpu::Off);
    let mut adding = isolated_app();
    adding.library.gpu = || Some(Gpu::Off);
    let job = || Err(String::new());
    adding.library.start(models::Kind::Gpu, job);
    // The last one: every new app forgets the class names, which all of them share.
    let mut ready = isolated_app();
    tests::install(&mut ready, "yolo26n-coco");
    ready.settings.detect = true;
    tests::see(&mut ready);
    vec![empty, windows, adding, ready]
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::app::interaction::isolated_app;
    use cometa_core::detect::{
        manifest::Availability, Catalog, DetectionService, Detector, Discovered,
    };

    struct Fake;
    impl Detector for Fake {
        fn load(&self) -> bool {
            true
        }
        fn reason(&self) -> String {
            String::new()
        }
        fn provider(&self) -> String {
            "CPU".into()
        }
        fn detect(&self, _: &[u8], w: u32, h: u32, _: f64) -> Result<Vec<[f64; 6]>, String> {
            Ok(vec![[
                0.,
                0.,
                f64::from(w) / 2.,
                f64::from(h) / 2.,
                0.9,
                0.,
            ]])
        }
    }

    /// Pretends that these catalogue models are on this computer.
    pub(crate) fn install(app: &mut CometaApp, id: &str) {
        let mut models = app.library.catalog.models.clone();
        if models.is_empty() || !models.iter().any(|m| m.spec.id == id) {
            models = cometa_core::detect::manifest::builtin_manifest()
                .models
                .into_iter()
                .map(|spec| Discovered {
                    spec,
                    path: Default::default(),
                    available: Availability::Missing,
                })
                .collect();
        }
        for m in models.iter_mut().filter(|m| m.spec.id == id) {
            m.available = Availability::Available;
        }
        app.library.catalog = std::sync::Arc::new(Catalog {
            models,
            warning: String::new(),
        });
    }

    /// A live picture with a detector that always finds one person.
    pub(crate) fn see(app: &mut CometaApp) {
        let frame = Arc::new(RgbFrame {
            width: 64,
            height: 36,
            rgb: vec![0; 64 * 36 * 3].into(),
        });
        app.video_live = true;
        app.last_frame_at = Some(Instant::now());
        app.video_src = Some((64, 36));
        app.last_rgb = Some(frame.clone());
        DetectorClasses::set(vec!["persona".into()]);
        let provider = {
            let frame = frame.clone();
            Arc::new(move || Some((Arc::new(frame.rgb.to_vec()), 64, 36)))
        };
        let service = Arc::new(DetectionService::new(provider, vec![Arc::new(Fake)]));
        service.apply(true, 0.25);
        let until = Instant::now() + Duration::from_secs(3);
        // Wait for the steady state: rate measured and the person confirmed (3 of 5
        // frames). Neither field changes afterwards, so slow runners see the same shape.
        let steady = || {
            service.latest().2 > 0.0
                && service
                    .latest_result()
                    .is_some_and(|r| !r.confirmed.is_empty())
        };
        while !steady() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(5));
        }
        app.last_frame_at = Some(Instant::now());
        app.detection = Some(service);
    }

    fn run(app: &mut CometaApp, name: &str, args: Value) -> Answer {
        command(app, name, &Args::of(args))
    }

    #[test]
    fn without_a_model_turning_it_on_opens_the_recommended_one() {
        let mut app = isolated_app();
        app.library.catalog = Arc::new(Catalog {
            models: Vec::new(),
            warning: String::new(),
        });
        // A bundled detector can already be live even with an empty catalogue.
        if let Some(service) = &app.detection {
            service.set_detectors(Vec::new());
            assert!(service.detector_names().is_empty());
        }
        run(&mut app, "vision.set", json!({"on": true})).unwrap();
        assert!(!app.settings.detect && app.library.browsing);
        assert_eq!(app.library.shown, "yolo26n-coco");
        run(&mut app, "vision.mode", json!({"mode": "fire"})).unwrap();
        run(&mut app, "vision.set", json!({"on": true})).unwrap();
        assert_eq!(app.library.shown, "forest-fire");
        assert_eq!(vision(&mut app)["state"], "needs_model");
    }

    #[test]
    fn one_model_stays_and_the_confidence_moves_in_steps() {
        let mut app = isolated_app();
        install(&mut app, "yolo26n-coco");
        install(&mut app, "megadetector-mit");
        app.settings.vision_models = vec!["yolo26n-coco".into()];
        run(
            &mut app,
            "vision.model",
            json!({"id": "megadetector-mit", "on": true}),
        )
        .unwrap();
        assert_eq!(models::active(&app).len(), 2);
        for id in ["megadetector-mit", "yolo26n-coco"] {
            run(&mut app, "vision.model", json!({"id": id, "on": false})).unwrap();
        }
        assert_eq!(models::active(&app), ["yolo26n-coco"]);
        let wrong = json!({"id": "tree-photo", "on": true});
        assert!(run(&mut app, "vision.model", wrong).is_err());
        for (asked, kept) in [(0.0, 0.05), (0.333, 0.35), (2.0, 0.95)] {
            run(&mut app, "vision.confidence", json!({"value": asked})).unwrap();
            assert_eq!(app.settings.detect_conf, kept);
        }
        assert!(run(&mut app, "vision.mode", json!({"mode": "nope"})).is_err());
    }

    #[test]
    fn a_new_mode_brings_a_model_that_can_do_it_and_use_picks_the_mode() {
        let mut app = isolated_app();
        install(&mut app, "yolo26n-coco");
        install(&mut app, "forest-fire");
        app.settings.vision_models = vec!["yolo26n-coco".into()];
        run(&mut app, "vision.mode", json!({"mode": "fire"})).unwrap();
        assert_eq!(app.settings.vision_models, ["forest-fire"]);
        app.library.browsing = true;
        run(&mut app, "vision.use", json!({"id": "yolo26n-coco"})).unwrap();
        assert_eq!(app.settings.detect_mode, DetectMode::Surveillance);
        assert_eq!(app.settings.vision_models, ["yolo26n-coco"]);
        assert!(!app.library.browsing);
    }

    #[test]
    fn errors_reach_the_page_without_paths() {
        for why in [
            "onnxruntime no carga: failed to load from `/Users/someone/x.dylib`",
            "Load model from C:\\Users\\someone\\m.onnx failed",
        ] {
            assert!(!plain(why).contains("someone"), "{why}");
        }
        assert_eq!(plain("Descarga cancelada"), text("Descarga cancelada"));
    }

    #[test]
    fn what_is_seen_is_counted_and_only_real_video_can_be_marked() {
        let mut app = isolated_app();
        install(&mut app, "yolo26n-coco");
        app.settings.detect = true;
        see(&mut app);
        // The class names are shared by the whole process and other tests set theirs.
        DetectorClasses::set(vec!["persona".into()]);
        let now = vision(&mut app);
        assert_eq!(now["state"], "live", "{now}");
        assert_eq!(now["seen"][0]["count"], 1, "{now}");
        // The picture comes from no camera: it cannot become a sighting.
        assert_eq!(now["mark"]["can"], false);
        app.last_frame_at = Some(Instant::now() - Duration::from_secs(5));
        assert_eq!(vision(&mut app)["seen"], json!([]));
    }
}
