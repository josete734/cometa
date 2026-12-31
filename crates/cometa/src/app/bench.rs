//! The page of the USB bench: what the flight controller says, its guided tests,
//! recorded flights and report. Calibrating needs an explicit confirmation.
//! The ELRS pad preview never transmits.
use super::*;
use crate::bridge::{act, slice, tone, Answer, Args, Zone, DONE};
use crate::i18n::{fill, text};
use cometa_core::bench::{
    self,
    blackbox::DownloadError,
    failsafe::{LOSS_S, RETURN_S},
    firmware, proto,
    radio::RadioAlert,
    AxisStep, AxisStepOutcome, AxisTestPhase, BenchState, BlackboxState, Check, Estado,
    FailsafeResult, FailsafeStep, FailsafeTest, FailsafeWhy, FirmwareCheckState, LevelState, Phase,
    Reading, METEOR75_PRO,
};
use cometa_core::drivers::crsf::pilot_axes;
use cometa_core::sticks::{XINPUT_LEFT_SHOULDER, XINPUT_RIGHT_SHOULDER};
use serde_json::{json, Value};

pub(crate) const ZONE: Zone = Zone {
    open: |_| {},
    slices: &[slice("bench", 60, bench), slice("sticks", 50, sticks)],
    command,
    #[cfg(all(test, debug_assertions))]
    scenes: tests::scenes,
    #[cfg(all(test, not(debug_assertions)))]
    scenes: Vec::new,
};

/// Keeps the bench out of a flight and the drawing facing forward.
pub(super) fn tick(app: &mut CometaApp) {
    if let Some(ConfirmAction::Calibrate { ticket, opened }) =
        app.confirm.as_ref().map(|q| &q.action)
    {
        if !current_offer(app, *ticket, *opened) {
            app.answer_confirm(app.confirm_id, false);
            cancelled(app);
        }
    }
    // Never next to a flight: the port and the pad belong to it.
    if (format::in_link(app.snapshot.stage) || app.demo.is_some()) && app.banco.active() {
        app.banco.disconnect();
        app.toast(
            text("Banco USB cerrado · Hay una sesión de vuelo"),
            Tone::Warn,
        );
    }
    if !app.banco.active() {
        app.banco.board = None;
        app.banco.yaw0 = None;
        return;
    }
    let state = app.banco.state();
    let checked = app.banco.firmware.state();
    if state.reading.firmware_check != checked {
        app.banco.bench.set_firmware_check(checked);
    }
    if state.phase == Phase::Live {
        // Another board on the same cable starts from nothing.
        if app.banco.board != state.reading.uid_hash {
            if app.banco.board.is_some() {
                app.banco.yaw0 = None;
            }
            app.banco.board = state.reading.uid_hash.clone();
        }
        if app.banco.yaw0.is_none() {
            app.banco.yaw0 = state.reading.attitude.map(|a| a.yaw_deg);
        }
    }
}

fn step(label: &str, detail: impl Into<String>, state: &str) -> Value {
    json!({"label": label, "detail": detail.into(), "state": state})
}

fn state_tone(state: Estado) -> &'static str {
    tone(match state {
        Estado::Pass => Tone::Ok,
        Estado::Warn => Tone::Warn,
        Estado::Fail => Tone::Danger,
        Estado::Na => Tone::Quiet,
    })
}

/// The figure behind a check, without the codes that mean nothing to the pilot.
fn value(check: &Check, r: &Reading) -> String {
    match check.id {
        "B08" | "B09" | "B14" => String::new(),
        "B12" => r.attitude.map_or_else(String::new, |a| {
            fill(
                "alabeo ~° · cabeceo ~°",
                &[
                    &format!("{:.1}", a.roll_deg),
                    &format!("{:.1}", a.pitch_deg),
                ],
            )
        }),
        "B13" => check.valor.split(" · ").next().unwrap_or_default().into(),
        _ if check.valor == "—" => String::new(),
        _ => text(&check.valor),
    }
}

fn check(found: &Check, r: &Reading) -> Value {
    // Every arming flag says what it means: the check alone only counts them.
    let flags = if found.id == "B08" { r.flags() } else { vec![] };
    let flags = flags.iter().map(|name| {
        let (state, why) = bench::checks::flag_verdict(name, r);
        json!({"name": name, "why": text(why), "tone": state_tone(state)})
    });
    json!({
        "id": found.id,
        "title": text(found.titulo),
        "value": value(found, r),
        "why": text(found.explicacion),
        "action": text(found.accion),
        "tone": state_tone(found.estado),
        "flags": flags.collect::<Vec<_>>(),
    })
}

fn checks(state: &BenchState, wanted: fn(Estado) -> bool) -> Vec<Value> {
    let mut found: Vec<_> = state.checks.iter().filter(|c| wanted(c.estado)).collect();
    found.sort_by_key(|c| std::cmp::Reverse(c.estado));
    found.iter().map(|c| check(c, &state.reading)).collect()
}

fn verdict(state: &BenchState) -> (String, &'static str) {
    if state.checks.is_empty() {
        return (crate::i18n::t("Leyendo la placa").into(), "idle");
    }
    let overall = bench::checks::overall(&state.checks);
    let any = |estado| state.checks.iter().any(|c| c.estado == estado);
    let count = state
        .checks
        .iter()
        .filter(|c| matches!(c.estado, Estado::Warn | Estado::Fail))
        .count();
    let words = match count {
        0 if overall == Estado::Na => crate::i18n::t("Faltan datos").into(),
        // Without a transmitter or a battery there is still a lot to look at.
        0 if any(Estado::Na) => crate::i18n::t("Lo comprobado, bien").into(),
        0 => crate::i18n::t("Todo en orden").into(),
        1 => crate::i18n::t("1 cosa por revisar").into(),
        n => fill("~ cosas por revisar", &[&n]),
    };
    (words, state_tone(overall))
}

fn axis_label(axis: AxisStep) -> &'static str {
    crate::i18n::t(match axis {
        AxisStep::RollRight => "Inclinar a la derecha",
        AxisStep::RollLeft => "Inclinar a la izquierda",
        AxisStep::PitchUp => "Subir el morro",
        AxisStep::PitchDown => "Bajar el morro",
        AxisStep::YawRight => "Girar a la derecha",
        AxisStep::YawLeft => "Girar a la izquierda",
    })
}

const AXES: [&str; 6] = [
    "rollRight",
    "rollLeft",
    "pitchUp",
    "pitchDown",
    "yawRight",
    "yawLeft",
];

fn axis_result(test: &bench::AxisTest, axis: AxisStep) -> (String, &'static str) {
    let (reached, wanted) = (test.reached_deg[axis.index()], axis.threshold_deg());
    let (found, mark) = match test.outcomes[axis.index()] {
        AxisStepOutcome::Pending => ("", "todo"),
        AxisStepOutcome::Pass => ("Responde bien", "done"),
        AxisStepOutcome::Inverted => ("Responde al revés", "failed"),
        AxisStepOutcome::Crossed => ("Se mueve otro eje", "failed"),
        AxisStepOutcome::NoResponse => ("Sin respuesta", "failed"),
        // Not seen is not wrong.
        AxisStepOutcome::NotMoved if reached < wanted => {
            let moved = fill("Solo se ha movido ~° de ~°", &[&reached.floor(), &wanted]);
            return (moved, "todo");
        }
        AxisStepOutcome::NotMoved => ("No se ha visto claro: repítelo despacio", "todo"),
    };
    let mut detail = text(found);
    if let Some(delta) = test.deviations[axis.index()] {
        let crossed = test.outcomes[axis.index()] == AxisStepOutcome::Crossed;
        let (name, degrees) = match axis {
            AxisStep::RollRight | AxisStep::RollLeft if crossed => ("Cabeceo", delta.pitch_deg),
            AxisStep::PitchUp | AxisStep::PitchDown if crossed => ("Alabeo", delta.roll_deg),
            AxisStep::RollRight | AxisStep::RollLeft => ("Alabeo", delta.roll_deg),
            AxisStep::PitchUp | AxisStep::PitchDown => ("Cabeceo", delta.pitch_deg),
            _ if !crossed => ("Giro", delta.yaw_deg),
            _ if delta.roll_deg.abs() >= delta.pitch_deg.abs() => ("Alabeo", delta.roll_deg),
            _ => ("Cabeceo", delta.pitch_deg),
        };
        detail.push_str(&format!(" · {} {degrees:+.0}°", text(name)));
    }
    (detail, mark)
}

fn axes(state: &BenchState) -> Value {
    let test = &state.reading.axis_test;
    let now = match test.phase {
        AxisTestPhase::Running(axis) => Some(axis),
        _ => None,
    };
    let done = test.phase == AxisTestPhase::Finished;
    let steps = AxisStep::ALL.map(|axis| {
        let (detail, mark) = axis_result(test, axis);
        let mark = if now == Some(axis) && !test.centering {
            "now"
        } else {
            mark
        };
        step(axis_label(axis), detail, mark)
    });
    let stage = match test.candidate() {
        _ if test.centering => "center",
        Some(AxisStepOutcome::Pass) => "hold",
        Some(AxisStepOutcome::Inverted) => "reverse",
        Some(AxisStepOutcome::Crossed) => "cross",
        _ => "move",
    };
    let progress = if stage == "move" {
        test.step_progress
    } else {
        test.hold_progress
    };
    let at = state.reading.attitude;
    let tilted = at.is_some_and(|at| !bench::axes::is_flat(&at));
    let why =
        state.reading.axes_block().map(text).or_else(|| {
            (tilted && now.is_none()).then(|| text("Pon la placa plana para empezar."))
        });
    let start = if done {
        "Repetir la prueba"
    } else {
        "Empezar la prueba"
    };
    json!({
        "state": match test.phase {
            AxisTestPhase::Idle => "idle",
            AxisTestPhase::Running(_) => "running",
            AxisTestPhase::Finished => "done",
        },
        "interrupted": test.interrupted,
        "move": now.map(|axis| AXES[axis.index()]),
        "prompt": now.map(|axis| text(axis.prompt())),
        "stage": stage,
        "index": now.map_or(0,AxisStep::index),
        "degrees": test.displacement_deg.trunc() as i32,
        "target": now.map_or(0., AxisStep::threshold_deg) as i32,
        "peaks": test.reached_deg.map(|d| d.floor() as i32),
        "seconds": (bench::axes::STEP_TIMEOUT_S - test.step_elapsed_s).ceil() as u32,
        "homeTurn": at.filter(|_| test.centering && now == Some(AxisStep::YawLeft))
            .map(|a| bench::axes::wrap_deg(test.yaw_base_deg - a.yaw_deg))
            .filter(|turn| turn.abs() > bench::axes::HEADING_BAND)
            .map_or(0, |turn| turn.round() as i32),
        "progress": now.map(|_| (progress * 100.).round() / 100.),
        "passed": test.passed_count(),
        "steps": steps,
        "start": act(crate::i18n::t(start), at.is_some() && why.is_none() && free(state), why),
    })
}

/// Why the check did not pass. A `~` is the only figure its text needs.
fn failsafe_why(why: FailsafeWhy, throttle: Option<u16>) -> String {
    if why == FailsafeWhy::ThrottleUp && throttle.is_none() {
        return text("El gas no bajó a 1050 µs o menos al perder la señal.");
    }
    let figure = match why {
        FailsafeWhy::NoLoss => LOSS_S,
        FailsafeWhy::NotBack => RETURN_S,
        _ => f32::from(throttle.unwrap_or_default()),
    };
    let words = match why {
        FailsafeWhy::NoLink => "La placa no recibe la emisora. Si el receptor es ExpressLRS y llevaba un minuto encendido, habrá abierto su Wi-Fi: desenchufa la placa, enciende la emisora y vuelve a enchufarla.",
        FailsafeWhy::Armed => "La placa dice que está armada. Desármala y repite la prueba.",
        FailsafeWhy::Switch => "Un interruptor ha puesto el modo failsafe. Quítalo y repite la prueba: hay que apagar la emisora.",
        FailsafeWhy::NoLoss => "En ~ s la placa no ha notado ninguna pérdida. Si la emisora estaba apagada, no vueles: el receptor sigue mandando canales sin señal.",
        FailsafeWhy::KeepsSending => "La señal ha caído a cero y el receptor sigue mandando canales: la placa no se entera. Configúralo para que no mande nada al perder la señal.",
        FailsafeWhy::ThrottleUp => "El gas se ha quedado en ~ µs. Tiene que bajar a 1050 o menos.",
        FailsafeWhy::ThrottleUnseen => "La placa nota la pérdida y recupera el enlace, pero no se ha visto bajar el gas: ya estaba abajo o se movía. Mira en la pestaña Failsafe del Configurator que el gas no esté en «Hold».",
        FailsafeWhy::NotBack => "El enlace no ha vuelto en ~ s. Mira que la emisora esté encendida y con el mismo modelo, y repite la prueba.",
        FailsafeWhy::NoData => "La placa ha dejado de dar datos durante la prueba. Repítela.",
        FailsafeWhy::Unplugged => "Se perdió la conexión con la placa: repite la prueba.",
    };
    fill(words, &[&figure])
}

/// The state of the guided failsafe check, its title, what to do or what came
/// out of it, and its tone.
fn failsafe_words(test: &FailsafeTest) -> (&'static str, &'static str, String, &'static str) {
    // A previous failure has no readings from this attempt. Do not mix the
    // current throttle, readings or timestamps with its remembered cause.
    let pending = test
        .unresolved()
        .filter(|_| !matches!(test.result, Some(FailsafeResult::Failed(_))));
    if let Some(why) = pending.filter(|_| test.result.is_none() && !test.is_running()) {
        return (
            "failed",
            crate::i18n::t("Fallo anterior sin resolver"),
            failsafe_why(why, None),
            "danger",
        );
    }
    let (state, title, detail, level) = match (test.result, test.step) {
        (Some(FailsafeResult::Passed), _) => (
            "passed",
            "Superada en la mesa",
            "Sin emisora, la placa lo nota y baja el gas sola. Al volver la señal, recupera el enlace. Lo que harían los motores en vuelo no se ha probado.",
            "ok",
        ),
        (Some(FailsafeResult::Failed(_)), _) => ("failed", "El failsafe ha fallado", "", "danger"),
        (Some(FailsafeResult::Inconclusive(_)), _) => ("unsure", "Sin concluir", "", "warn"),
        (None, None) => (
            "idle",
            "Qué hace si pierde la emisora",
            "Quita las hélices. Apagarás y encenderás la emisora mientras Cometa mira.",
            "idle",
        ),
        (None, Some(FailsafeStep::CheckRcLink)) => (
            "running",
            "Enciende la emisora",
            "Con las hélices quitadas, enciende la emisora.",
            "info",
        ),
        (None, Some(FailsafeStep::TurnOffTx)) => (
            "running",
            "Apaga la emisora",
            "Hay enlace. Ahora apaga la emisora y espera.",
            "warn",
        ),
        (None, Some(FailsafeStep::ConfirmFailsafe)) => (
            "running",
            "Comprobando el gas",
            "Señal perdida. Comprobando que el gas baja.",
            "warn",
        ),
        (None, Some(FailsafeStep::TurnOnTx)) => (
            "running",
            "Vuelve a encenderla",
            if test.throttle_fell {
                "El gas ha bajado solo. Ahora enciende la emisora."
            } else {
                "El gas está abajo. Ahora enciende la emisora."
            },
            "info",
        ),
    };
    let mut detail = match test.result.and_then(FailsafeResult::why) {
        Some(why) => failsafe_why(why, test.throttle_lost),
        None => text(detail),
    };
    if let Some(why) = pending {
        detail.push_str(&format!(
            " {}. {}",
            crate::i18n::t("Fallo anterior sin resolver"),
            failsafe_why(why, None)
        ));
        return (state, crate::i18n::t(title), detail, "danger");
    }
    (state, crate::i18n::t(title), detail, level)
}

/// What a finished check saw, what it did not and what went wrong: the words
/// above never claim more than this list. A bench never sees the last one.
fn evidence(test: &FailsafeTest) -> [(&'static str, String, &'static str); 6] {
    let why = test.result.and_then(FailsafeResult::why);
    let state = |seen: bool, wrong: Option<FailsafeWhy>| match seen {
        _ if wrong.is_some() && wrong == why => "wrong",
        true => "seen",
        false => "missing",
    };
    let throttle = match (test.throttle_before, test.throttle_lost) {
        (Some(before), Some(lost)) => fill("De ~ a ~ µs", &[&before, &lost]),
        _ => String::new(),
    };
    let disarmed = state(test.disarmed_reads > 0, Some(FailsafeWhy::Armed));
    let reads = match disarmed {
        "seen" => fill("En ~ lecturas", &[&test.disarmed_reads]),
        _ => String::new(),
    };
    let lost = state(test.lost, Some(FailsafeWhy::KeepsSending));
    let fell = state(test.throttle_fell, Some(FailsafeWhy::ThrottleUp));
    [
        ("Placa desarmada", reads, disarmed),
        (
            "Enlace con la emisora",
            String::new(),
            state(test.linked, None),
        ),
        ("Aviso de señal perdida", String::new(), lost),
        ("El gas baja solo", throttle, fell),
        (
            "Enlace recuperado",
            String::new(),
            state(test.recovered, None),
        ),
        (
            "Motores en vuelo",
            text("Desde la mesa no se puede ver"),
            "missing",
        ),
    ]
    .map(|(label, detail, state)| (crate::i18n::t(label), detail, state))
}

fn failsafe(state: &BenchState) -> Value {
    let test = &state.reading.failsafe_test;
    let (phase, title, detail, level) = failsafe_words(test);
    let names = [
        ("Comprobar el enlace", "Con la emisora encendida"),
        ("Apagar la emisora", "La placa tiene que notar que no está"),
        ("El gas baja solo", "Lo hace la placa, sin tocar la palanca"),
        ("Encender la emisora", "El enlace tiene que volver"),
    ];
    let seen = [test.linked, test.lost, test.throttle_fell, test.recovered];
    let steps = names.iter().zip(seen).enumerate().map(|(i, (name, seen))| {
        let mark = match test.step {
            _ if seen => "done",
            Some(now) if now as usize == i => "now",
            _ => "todo",
        };
        step(crate::i18n::t(name.0), crate::i18n::t(name.1), mark)
    });
    let seen = evidence(test).map(|(label, detail, state)| step(label, detail, state));
    // The steps say what to do, and once it ends, the evidence what came of it.
    let ended = test.result.is_some();
    let start = if ended || test.unresolved().is_some() {
        "Repetir la prueba"
    } else {
        "Empezar la prueba"
    };
    let why = state.reading.guided_block();
    json!({
        "state": phase,
        "title": title,
        "detail": detail,
        "tone": level,
        "steps": if ended { vec![] } else { steps.collect() },
        "evidence": if ended { seen.to_vec() } else { vec![] },
        "start": act(crate::i18n::t(start), why.is_none() && free(state), why.map(text)),
    })
}

fn stick_name(stick: usize) -> &'static str {
    crate::i18n::t(["Alabeo", "Cabeceo", "Guiñada", "Gas"][stick])
}

/// How far each stick has gone and how it sits once let go.
fn sticks_seen(r: &Reading) -> Vec<(&'static str, String)> {
    let seen = r.radio.channels.iter().take(4).enumerate();
    seen.map(|(stick, seen)| {
        let travel = fill("De ~ a ~ µs", &[&seen.min_us, &seen.max_us]);
        let rest = match seen.rest {
            Some(rest) => fill("reposo ~, temblor ~", &[&rest.at_us, &rest.tremble_us]),
            None => crate::i18n::t("sin ver en reposo").into(),
        };
        (stick_name(stick), format!("{travel} · {rest}"))
    })
    .collect()
}

fn radio_alerts(r: &Reading) -> Vec<String> {
    let alerts = r.radio.alerts(r.rx.as_ref()).into_iter();
    alerts
        .map(|alert| match alert {
            RadioAlert::OffCentre {
                stick,
                at_us,
                centre_us,
            } => fill(
                "~: suelta da ~ µs y el centro es ~. Revisa el trim o calibra la palanca en la emisora.",
                &[&stick_name(stick), &at_us, &centre_us],
            ),
            RadioAlert::Trembles { stick, by_us } => fill(
                "~: tiembla ~ µs con la palanca quieta. Calíbrala en la emisora o sube la banda muerta en el Configurator.",
                &[&stick_name(stick), &by_us],
            ),
            RadioAlert::ThrottleHigh {
                lowest_us,
                limit_us,
            } => fill(
                "El gas no ha bajado de ~ µs y la placa pide menos de ~ para armar. Si ya está abajo del todo, ajusta su recorrido en la emisora.",
                &[&lowest_us, &limit_us],
            ),
            RadioAlert::Dropouts(times) => fill(
                "Cortes del enlace que han vuelto solos: ~. Acerca la emisora y revisa las antenas.",
                &[&times],
            ),
        })
        .collect()
}

/// How much the figures of the receiver rest on.
fn radio_quality(r: &Reading) -> Option<String> {
    let (reads, missed) = (r.radio.reads, r.radio.missed);
    (reads + missed > 0).then(|| fill("~ lecturas con enlace, ~ sin respuesta", &[&reads, &missed]))
}

/// Can a guided check start? The download has the port to itself.
fn free(state: &BenchState) -> bool {
    state.phase == Phase::Live && !downloading(state)
}

fn downloading(state: &BenchState) -> bool {
    matches!(state.blackbox, BlackboxState::Downloading { .. })
}

fn occupied(state: &BenchState) -> bool {
    downloading(state)
        || state.reading.axis_test.is_running()
        || state.reading.failsafe_test.is_running()
}

fn offer(app: &CometaApp, state: &BenchState) -> Option<u64> {
    if state.phase == Phase::Live
        && state.level.state == LevelState::Ready
        && !occupied(state)
        && app.keys.focused
        && app.at_home()
        && !app.leaving
        && crate::banco::visible(app)
    {
        state.level.ticket
    } else {
        None
    }
}

fn current_offer(app: &CometaApp, ticket: u64, opened: Instant) -> bool {
    opened.elapsed() < Duration::from_secs(30) && offer(app, &app.banco.state()) == Some(ticket)
}

fn cancelled(app: &mut CometaApp) {
    app.toast(
        text("Se canceló la calibración. Comprueba el nivel y vuelve a intentarlo."),
        Tone::Warn,
    );
}

pub(super) fn answer_calibration(app: &mut CometaApp, ticket: u64, opened: Instant) {
    let valid = current_offer(app, ticket, opened);
    app.banco.bench.answer_calibration(ticket, valid);
    if !valid {
        cancelled(app);
    }
}

fn level_view(app: &CometaApp, state: &BenchState) -> Value {
    use LevelState::*;
    let status = if occupied(state) && matches!(state.level.state, Checking | Ready | Level) {
        Busy
    } else {
        state.level.state
    };
    let (name,detail)=match status {
        Checking=>("checking","Midiendo el nivel. Deja el dron quieto."),
        Level=>("level","El nivel está dentro de 1° en ambos ejes. No hace falta calibrar."),
        Unsupported=>("blocked","Calibración disponible solo en la BETAFPVG473 con Betaflight 4.5.3 y MSP v2."),
        Busy=>("blocked","Espera a que termine la otra prueba o descarga."),
        Unsafe=>("blocked","Sin batería, sin hélices y con la emisora apagada. Nivela el plano de los motores y deja el cable holgado."),
        ReviewSensor=>("blocked","Revisa el sensor y los ajustes de nivel en Betaflight."),
        Ready=>("ready","Comprueba el apoyo y la posición de la placa antes de calibrar."),
        Pending=>("pending","Calibración solicitada. No muevas el dron mientras se verifica el nivel."),
        Verified=>("verified","Nivel verificado tras calibrar. Comprueba los ejes antes de desconectar."),
        Review=>("review","El nivel sigue desviado. Revisa el apoyo y el montaje de la placa."),
        Unknown=>("unknown","No se pudo verificar el resultado. Revisa la placa antes de volver a calibrar."),
    };
    let angles = state
        .level
        .angles
        .map(|a| a.map(|v| (v * 10.).round() / 10.));
    json!({"state":name, "detail":text(detail), "roll":angles.map(|a|a[0]),
      "pitch":angles.map(|a|a[1]), "ticket":offer(app,state).map(|id| id.to_string())})
}

/// Why the recorded flights cannot be read now, if they cannot.
fn blackbox_block(state: &BenchState) -> Option<DownloadError> {
    let r = &state.reading;
    let flash = r.flash.filter(|f| f.supported);
    if r.v2 != Some(true) {
        Some(DownloadError::V1Fallback)
    } else if r.status.is_none() {
        Some(DownloadError::UnknownArmState)
    } else if r.status.as_ref().is_some_and(|s| s.armed()) {
        Some(DownloadError::Armed)
    } else if !flash.is_some_and(|f| f.ready) {
        Some(DownloadError::NotReady)
    } else if flash.is_some_and(|f| f.used_bytes == 0) {
        Some(DownloadError::Empty)
    } else {
        None
    }
}

fn blackbox(state: &BenchState) -> Value {
    let flash = state.reading.flash.filter(|f| f.supported);
    let why = blackbox_block(state).map(|e| text(e.message()));
    let can = why.is_none() && state.phase == Phase::Live && !downloading(state);
    let (phase, done, total, message) = match &state.blackbox {
        BlackboxState::Idle => ("idle", 0, 0, String::new()),
        BlackboxState::Downloading { done, total } => ("downloading", *done, *total, String::new()),
        BlackboxState::Done(_) => ("done", 0, 0, String::new()),
        BlackboxState::Cancelled => ("cancelled", 0, 0, String::new()),
        BlackboxState::Failed(why) => ("failed", 0, 0, text(why)),
    };
    let saved = match &state.blackbox {
        BlackboxState::Done(saved) => Some(saved),
        _ => None,
    };
    let logs = saved.iter().flat_map(|s| &s.logs).map(|log| {
        json!({
            "index": log.index + 1,
            "bytes": log.size_bytes,
            "date": log.log_start_datetime,
            "volts": log.vbatref_cv.map(|cv| f32::from(cv) / 100.),
        })
    });
    json!({
        // The chip is there or not; before the first answer nobody knows.
        "supported": state.reading.flash.map(|f| f.supported),
        "used": flash.map(|f| f.used_bytes),
        "total": flash.map(|f| f.total_bytes),
        "state": phase,
        "done": done,
        "size": total,
        "message": message,
        "file": saved.and_then(|s| s.path.file_name()).map(|n| n.to_string_lossy()),
        "sha": saved.map(|s| s.sha256.get(..16).unwrap_or(&s.sha256).to_string()),
        "logs": logs.collect::<Vec<_>>(),
        "start": act(crate::i18n::t("Descargar la caja negra"), can, why),
    })
}

fn update(app: &CometaApp, state: &BenchState) -> Value {
    let checked = app.banco.firmware.state();
    let installed = state.reading.version;
    let version = |v: Option<(u8, u8, u8)>| v.map(proto::version_text);
    let (note, level) = match &checked {
        FirmwareCheckState::NotChecked => (
            crate::i18n::t(
                "Sin comprobar en internet: se compara con las versiones que trae Cometa.",
            )
            .into(),
            "idle",
        ),
        FirmwareCheckState::Checking => (crate::i18n::t("Preguntando en GitHub").into(), "info"),
        FirmwareCheckState::Offline => (
            crate::i18n::t("Sin conexión: no se ha podido comprobar.").into(),
            "warn",
        ),
        FirmwareCheckState::Error(why) => (text(why), "warn"),
        FirmwareCheckState::Checked {
            catalog,
            from_cache,
        } => {
            let latest =
                installed.map(|v| firmware::compare_firmware(v, state.reading.api, catalog));
            let dash = || "—".to_string();
            let mut words = fill(
                "Publicadas: ~ en la rama 4.5 y ~ la última",
                &[
                    &version(catalog.latest_45).unwrap_or_else(dash),
                    &version(catalog.latest_general).unwrap_or_else(dash),
                ],
            );
            if *from_cache {
                words = format!("{words} · {}", crate::i18n::t("dato guardado de hoy"));
            }
            let newer = latest.is_some_and(|c| c.same_branch_update.is_some());
            (words, if newer { "warn" } else { "ok" })
        }
    };
    json!({
        "note": note,
        "tone": level,
        "busy": checked == FirmwareCheckState::Checking,
    })
}

fn bench(app: &mut CometaApp) -> Value {
    let state = app.banco.state();
    let r = &state.reading;
    let board = r.board.as_ref().map(|b| b.board_name.clone());
    let product = state.port.as_ref().and_then(|p| p.product.clone());
    let (summary, level) = verdict(&state);
    let yaw0 = app.banco.yaw0.unwrap_or_default();
    let round = |v: f32| (v * 10.).round() / 10.;
    let rxlost = r.receiver_lost();
    let modes = r.modes.as_deref().unwrap_or_default();
    let channels = r.rc.iter().flatten().take(12).enumerate().map(|(i, &us)| {
        let name = match i {
            0..4 => stick_name(i).to_string(),
            _ => format!("AUX{}", i - 3),
        };
        // What the switch does, by the names of the Configurator.
        let does: Vec<_> = modes
            .iter()
            .filter(|m| i >= 4 && usize::from(m.aux) == i - 4)
            .map(|m| proto::box_name(m.permanent_id))
            .collect();
        let seen = r.radio.channels.get(i);
        json!({
            "name": name,
            "does": does.join(", "),
            "us": us,
            "min": seen.map(|seen| seen.min_us),
            "max": seen.map(|seen| seen.max_us),
        })
    });
    let sticks = sticks_seen(r).into_iter();
    let battery = r.battery;
    // A figure nobody measures is not shown: it would be 0, or a guess.
    let meters = r.battery_config.unwrap_or_default();
    json!({
        "board": board.filter(|n| !n.is_empty()).or(product),
        "firmware": r.version.map(|v| {
            let variant = match r.variant.as_deref() {
                Some("BTFL") | None => "Betaflight",
                Some(other) => other,
            };
            format!("{variant} {}", proto::version_text(v))
        }),
        "waiting": (state.phase == Phase::Waiting).then(|| crate::banco::phase_text(&state).0),
        "statusStalled": free(&state) && r.status_stalled(),
        "attitude": r.attitude.map(|a| json!({
            "roll": round(a.roll_deg),
            "pitch": round(a.pitch_deg),
            "yaw": a.yaw_deg.round(),
            "turn": round(bench::axes::wrap_deg(a.yaw_deg - yaw0)),
        })),
        "verdict": summary,
        "tone": level,
        "review": checks(&state, |e| matches!(e, Estado::Warn | Estado::Fail)),
        "good": checks(&state, |e| e == Estado::Pass),
        "skipped": checks(&state, |e| e == Estado::Na),
        "power": {
            "cells": battery.map(|b| b.cells),
            "volts": battery.filter(|_| meters.measures_voltage()).map(|b| b.vbat_v),
            "amps": battery.filter(|_| meters.measures_current()).map(|b| b.amps),
            // Only worth saying once the figure is old.
            "age": (r.power_age_s > 2.).then(|| r.power_age_s.floor()),
            "load": r.status.as_ref().map(|s| s.load_pct),
            "celsius": r.status.as_ref().and_then(|s| s.cpu_temp_c).filter(|&c| c > 0),
        },
        "level": level_view(app,&state),
        "axes": axes(&state),
        "rc": {
            "channels": channels.collect::<Vec<_>>(),
            "lost": rxlost,
            "mode": app.settings.mode,
            "sticks": sticks.map(|(label, detail)| json!({"label": label, "detail": detail})).collect::<Vec<_>>(),
            "alerts": radio_alerts(r),
            "quality": radio_quality(r),
        },
        "failsafe": failsafe(&state),
        "blackbox": blackbox(&state),
        "update": update(app, &state),
        "report": act(crate::i18n::t("Guardar el informe"), !state.checks.is_empty(), None),
        "reads": fill("~ lecturas pedidas, ~ rechazadas", &[&state.sent, &state.refused]),
    })
}

/// The pad as an ELRS radio would send it, without sending it. Nothing while
/// the sticks are really going out.
fn sticks(app: &mut CometaApp) -> Value {
    let flying = app.is_elrs() && format::in_link(app.snapshot.stage) && !app.snapshot.dry;
    if flying {
        return Value::Null;
    }
    let Some(pad) = app.pad_reading else {
        return json!({ "pad": Value::Null });
    };
    let cfg = &app.settings;
    let invert = [
        cfg.invert_throttle,
        cfg.invert_yaw,
        cfg.invert_pitch,
        cfg.invert_roll,
    ];
    let [plain, angle] = [false, true].map(|curve| {
        let raw = [pad.lx, pad.ly, pad.rx, pad.ry];
        pilot_axes(
            raw,
            cfg.mode,
            invert,
            cfg.deadzone,
            cfg.gain,
            cfg.expo,
            curve,
        )
    });
    let percent = |v: f64| (v * 100.).round();
    let axis = |name: &str, i: usize| json!({"name": crate::i18n::t(name), "plain": percent(plain[i]), "angle": percent(angle[i])});
    let buttons = app
        .controller
        .gamepad
        .read_sample()
        .map_or(pad.buttons, |s| s.cut_buttons);
    let round = |v: f64| (v * 100.).round() / 100.;
    json!({
        "pad": {
            "left": [round(pad.lx), round(pad.ly)],
            "right": [round(pad.rx), round(pad.ry)],
            "axes": [axis("Alabeo", 0), axis("Cabeceo", 1), axis("Guiñada", 3)],
            "lb": buttons & XINPUT_LEFT_SHOULDER != 0,
            "rb": buttons & XINPUT_RIGHT_SHOULDER != 0,
        }
    })
}

/// What the report says of the receiver and of the failsafe check: the same as
/// the page, with what was seen and what was not.
fn guided_report(r: &Reading) -> String {
    use crate::i18n::t;
    let mut md = String::new();
    if r.axis_test.phase == AxisTestPhase::Finished {
        md.push_str(&format!("\n## {}\n\n", t("Ejes")));
        for axis in AxisStep::ALL {
            let (detail, _) = axis_result(&r.axis_test, axis);
            let peak = r.axis_test.reached_deg[axis.index()].floor();
            md.push_str(&format!(
                "- {} · {detail} · {}\n",
                axis_label(axis),
                fill("Máximo en el sentido pedido ~°", &[&peak])
            ));
        }
    }
    md.push_str(&format!("\n## {}\n\n", t("Receptor")));
    let sticks = sticks_seen(r).into_iter();
    let lines = sticks.map(|(label, detail)| format!("{label}: {detail}"));
    let lines: Vec<_> = lines
        .chain(radio_quality(r))
        .chain(radio_alerts(r))
        .collect();
    if r.receiver_lost().is_none() {
        md.push_str(&format!(
            "- {} · {}\n",
            t("Estado del enlace"),
            t("Sin confirmar")
        ));
    } else if lines.is_empty() || r.receiver_lost() == Some(true) {
        md.push_str(&format!("- {}\n", t("Sin emisora")));
    }
    for line in lines {
        md.push_str(&format!("- {line}\n"));
    }
    md.push_str(&format!("\n## {}\n\n", t("Failsafe")));
    let test = &r.failsafe_test;
    if test.result.is_none() && test.unresolved().is_none() && !test.is_running() {
        md.push_str(&format!("{}\n", t("Sin probar")));
        return md;
    }
    let (_, title, detail, _) = failsafe_words(test);
    md.push_str(&format!("**{title}.** {detail}\n\n"));
    if test.result.is_none() {
        return md;
    }
    for (label, detail, state) in evidence(test) {
        let mark = t(match state {
            "seen" => "Visto",
            "wrong" => "Mal",
            _ => "Sin ver",
        });
        let detail = if detail.is_empty() {
            detail
        } else {
            format!(" ({detail})")
        };
        md.push_str(&format!("- {mark}: {label}{detail}\n"));
    }
    md
}

/// Saves the report, Markdown and JSON side by side, where the pilot says.
fn save_report(app: &mut CometaApp) {
    let state = app.banco.state();
    if state.checks.is_empty() {
        app.toast(
            text("Conecta la placa antes de guardar el informe"),
            Tone::Warn,
        );
        return;
    }
    let now = chrono::Local::now();
    let when = now.format("%Y-%m-%d %H:%M:%S").to_string();
    let mut md = bench::report_markdown(&state, &METEOR75_PRO, &when, &|x| text(x));
    md.push_str(&guided_report(&state.reading));
    let json = bench::report_json(&state, &METEOR75_PRO, &when);
    let name = format!("banco-{}.md", now.format("%Y%m%d-%H%M%S"));
    let host = app.host.clone();
    app.host.dialog(
        move |d| {
            d.add_filter("Markdown", &["md"])
                .set_file_name(name)
                .save_file()
        },
        move |_, path| {
            std::thread::spawn(move || {
                let json = serde_json::to_string_pretty(&json).unwrap_or_default();
                let written = std::fs::write(&path, md)
                    .and_then(|()| std::fs::write(path.with_extension("json"), json));
                host.on_app(move |app| match written {
                    Ok(()) => app.toast(text("Informe guardado"), Tone::Ok),
                    Err(e) => {
                        app.toast(fill("No se pudo guardar el informe: ~", &[&e]), Tone::Warn)
                    }
                });
            });
        },
    );
}

fn download(app: &mut CometaApp) {
    let session = app.banco.bench.blackbox_session();
    let state = app.banco.state();
    if let Some(why) = blackbox_block(&state) {
        app.toast(text(why.message()), Tone::Warn);
        return;
    }
    let Some(session) = session else { return };
    let name = format!(
        "blackbox-{}.bbl",
        chrono::Local::now().format("%Y%m%d-%H%M%S")
    );
    app.host.dialog(
        move |d| {
            d.add_filter("Blackbox", &["bbl"])
                .set_file_name(name)
                .save_file()
        },
        move |app, path| {
            if !app.banco.bench.start_blackbox_download(session, path) {
                app.toast(
                    text("La sesión del banco ha cambiado. Inicia de nuevo la descarga."),
                    Tone::Warn,
                );
            }
        },
    );
}

fn command(app: &mut CometaApp, name: &str, args: &Args) -> Answer {
    let live = || {
        let state = app.banco.state();
        state.phase == Phase::Live && state.level.state != LevelState::Pending
    };
    match name {
        "bench.calibrate" => {
            use crate::i18n::t;
            let Ok(ticket) = args.str("ticket")?.parse::<u64>() else {
                return DONE;
            };
            if app.asking() {
                return DONE;
            }
            let opened = Instant::now();
            if !current_offer(app, ticket, opened) {
                app.banco.bench.answer_calibration(ticket, false);
                cancelled(app);
                return DONE;
            }
            app.open_confirm(
                t("¿Calibrar el acelerómetro?"),
                t("Betaflight guardará el nivel de esta posición y pondrá a cero los ajustes finos de alabeo y cabeceo. Mantén el dron quieto y nivelado, sin hélices ni batería y con la emisora apagada."),
                t("Calibrar y guardar"),true,ConfirmAction::Calibrate {ticket,opened});
        }
        "bench.axes" => match args.str("do")? {
            "start" if live() => app.banco.bench.start_axis_test(),
            "skip" => app.banco.bench.skip_axis_step(),
            "reset" => app.banco.bench.reset_axis_test(),
            "start" => {}
            other => return Err(other.into()),
        },
        "bench.failsafe" => match args.str("do")? {
            "start" if live() => app.banco.bench.start_failsafe_test(),
            "reset" => app.banco.bench.reset_failsafe_test(),
            "start" => {}
            other => return Err(other.into()),
        },
        // Forgets how far the sticks have gone, to measure them again.
        "bench.radio" => match args.str("do")? {
            "reset" => app.banco.bench.reset_radio(),
            other => return Err(other.into()),
        },
        "bench.blackbox" => match args.str("do")? {
            "download" if live() => download(app),
            "cancel" => app.banco.bench.cancel_blackbox_download(),
            "download" => {}
            other => return Err(other.into()),
        },
        // The only thing here that goes to the network, and only when pressed.
        "bench.update" => {
            let again = matches!(
                app.banco.firmware.state(),
                FirmwareCheckState::Checked { .. }
            );
            app.banco.firmware.check(again);
        }
        "bench.report" => save_report(app),
        _ => return Ok(None),
    }
    DONE
}

#[cfg(all(test, debug_assertions))]
mod tests;
