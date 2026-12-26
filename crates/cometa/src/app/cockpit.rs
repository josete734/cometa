//! What the cockpit shows and what it can ask for (`ui/src/bridge/types.ts`).
//!
//! The slices only put the state into words: every rule is read from the
//! function the keys and the gamepad already use. An order names what the pilot
//! saw («land», never «the main button»), because the page may be a tenth of a
//! second behind: «land» must not become a take-off when the motors stop.
use super::*;
use crate::bridge::{act, act_with, always, slice, tone, Answer, Args, Zone, DONE};
use crate::i18n::{fill, t, text};
use crate::layout;
use cometa_core::enaire::ZoneState;
use cometa_core::flight::AltitudeReference;
use serde_json::{json, Value};

pub(crate) const ZONE: Zone = Zone {
    open: |_| {},
    slices: &[
        always("view", 100, view),
        always("flight", 100, flight),
        always("motion", 0, motion),
        always("deck", 100, deck),
        always("hold", 0, hold),
        always("alerts", 100, alerts),
        always("confirm", 100, confirm),
        always("picture", 100, picture),
        always("boxes", 0, boxes),
        always("aim", 0, aim),
        always("trace", 500, trace),
        always("mini", 100, crate::minimap::sketch),
        always("around", 1000, around),
        always("practice", 33, practice),
        slice("diagnosis", 250, diagnosis),
    ],
    command,
    #[cfg(test)]
    scenes,
};

/// An instrument older than this is a dash, never a frozen figure.
const OLD_S: f64 = 4.0;

const PARTS: [(&str, usize); 8] = [
    ("heading", layout::HEADING),
    ("horizon", layout::HORIZON),
    ("speed", layout::SPEED),
    ("height", layout::ALT),
    ("battery", layout::BATT),
    ("summary", layout::INFO),
    ("link", layout::VIDEO),
    ("map", layout::MAP),
];

const SETTINGS: [(&str, menu::SettingsPage); 9] = [
    ("flight", menu::SettingsPage::Flight),
    ("safety", menu::SettingsPage::Safety),
    ("zones", menu::SettingsPage::Zones),
    ("video", menu::SettingsPage::Video),
    ("practice", menu::SettingsPage::Practice),
    ("links", menu::SettingsPage::Links),
    ("system", menu::SettingsPage::System),
    ("keys", menu::SettingsPage::Keys),
    ("stream", menu::SettingsPage::Stream),
];

impl CometaApp {
    /// Where this flight has been, for the maps.
    pub(crate) fn trail(&self) -> Vec<[f64; 2]> {
        self.trace.trail().collect()
    }

    /// Nothing to fly and nothing to watch: the connection page is home.
    fn at_home(&self) -> bool {
        self.demo.is_none()
            && self.capture.is_none()
            && self.auto_connect.is_none()
            && !self.controller.busy()
            && !self.link_up()
            && !self.maybe_flying()
    }

    /// The page over the cockpit, if any.
    pub(crate) fn page_shown(&self) -> Option<&'static str> {
        if self.map_studio.open {
            return Some("maps");
        }
        if !self.menu_open {
            return self.at_home().then_some("connect");
        }
        Some(match self.menu_tab {
            Tab::Connection => "connect",
            Tab::Fauna => "vision",
            Tab::Replay => "flights",
            Tab::Assistant => "assistant",
            Tab::Autopilot => "autopilot",
            Tab::Settings | Tab::Log | Tab::Pad => "settings",
        })
    }

    pub(crate) fn on_connect_page(&self) -> bool {
        self.page_shown() == Some("connect")
    }
}

fn view(app: &mut CometaApp) -> Value {
    let page = app.page_shown();
    let at = match app.menu_tab {
        _ if page != Some("settings") => None,
        Tab::Log => Some("log"),
        Tab::Pad => Some("pad"),
        _ => SETTINGS
            .iter()
            .find(|(_, page)| *page == app.settings_page)
            .map(|(name, _)| *name),
    };
    let shown = app.layout.current();
    let parts = PARTS.iter().filter(|(_, part)| shown.enabled(*part));
    json!({
        "page": page,
        "at": at,
        "lang": crate::i18n::language_code(),
        "viewer": app.immersive,
        "hud": app.settings.hud,
        "fullscreen": app.fullscreen,
        "parts": parts.map(|(name, _)| *name).collect::<Vec<_>>(),
        "still": app.reduced_motion(),
        "unseen": app.log_counts.1.saturating_sub(app.errs_seen),
        "update": app.update_waiting(),
        "version": cometa_core::VERSION,
        "os": if cfg!(target_os = "macos") { "mac" } else { std::env::consts::OS },
    })
}

fn source(app: &CometaApp) -> &'static str {
    let alive = app.link_up() || app.maybe_flying();
    match &app.demo {
        Some(demo) if demo.video.is_some() => "clip",
        Some(_) => "sim",
        None => match app.snapshot.method.as_str() {
            "ble" | "wifi" | "udp" if alive => "neo",
            "crsf" if alive => "elrs",
            "mavlink" if alive => "mavlink",
            _ if app.capture.is_some() => "capture",
            _ => "none",
        },
    }
}

/// How the link is, in a few words. No words: nothing to say about it.
pub(super) fn link(app: &CometaApp) -> (&'static str, String, Tone) {
    let s = &app.snapshot;
    if app.demo.is_some() {
        return ("live", String::new(), Tone::Ok);
    }
    if format::elrs_lost(s) {
        return ("lost", t("Sin señal").into(), Tone::Danger);
    }
    if s.stage == Stage::Live {
        if s.link_age_s.is_some_and(|age| age > OLD_S) {
            return ("lost", t("Sin señal").into(), Tone::Danger);
        }
        // A MAVLink vehicle may never send its position: it is connected all the same.
        if app.is_elrs() || app.is_mavlink() || s.control_ready() {
            return ("live", String::new(), Tone::Ok);
        }
        let words = t("El dron aún no está listo").into();
        return ("connecting", words, Tone::Info);
    }
    if s.stage == Stage::Error || app.banner_stage == "error" {
        let words = t("No se pudo conectar").into();
        return ("error", words, Tone::Danger);
    }
    if app.banner_stage == "ble_button" {
        let words = t("Pulsa el botón del Neo").into();
        return ("connecting", words, Tone::Warn);
    }
    if format::in_link(s.stage) || format::FLOW_STAGES.contains(&app.banner_stage.as_str()) {
        let words = match app.banner_stage.as_str() {
            "ble_scan" => t("Buscando por Bluetooth"),
            "ble_connect" => t("Conectando por Bluetooth"),
            "ble_pair" => t("Emparejando"),
            "ble_retry" => t("Reintentando por Bluetooth"),
            "ble_approved" => t("Emparejado"),
            "ble_creds" => t("Leyendo la clave de su Wi-Fi"),
            "ble_done" => t("Bluetooth listo"),
            "wifi" => t("Entrando en su Wi-Fi"),
            "retry" => t("Reintentando"),
            _ if app.is_elrs() => t("Esperando al dron"),
            _ if app.is_mavlink() => t("Esperando al vehículo"),
            _ => t("Abriendo el enlace"),
        };
        return ("connecting", words.into(), Tone::Info);
    }
    if let Some(grabber) = &app.capture {
        return if app.video_live {
            ("live", String::new(), Tone::Ok)
        } else {
            let words = crate::capture::phase_title(grabber.phase());
            ("connecting", words, Tone::Info)
        };
    }
    ("off", t("Sin conexión").into(), Tone::Quiet)
}

/// 0…100 where the pilot flies the throttle directly.
fn throttle(app: &CometaApp) -> Option<f64> {
    if app.is_elrs() {
        return Some(f64::from(app.snapshot.crsf_gas.percent));
    }
    app.demo.as_ref()?.sim.meteor_throttle().map(f64::from)
}

fn battery(app: &CometaApp) -> Value {
    let s = &app.snapshot;
    let Some(b) = s.batt.filter(|_| !app.clip_hides_instruments()) else {
        return Value::Null;
    };
    let age = s.link_health.as_ref().and_then(|h| h.age_s);
    let lost = s.stage == Stage::Live && age.or(s.link_age_s).is_some_and(|a| a > OLD_S);
    let stale = app.demo.is_none() && s.stale_neo_battery();
    if lost || stale {
        let tone = if stale { "warn" } else { "idle" };
        return json!({"percent": null, "volts": null, "tone": tone, "stale": true});
    }
    let percent = s.battery_percent();
    let by_volts = app
        .demo
        .as_ref()
        .is_some_and(|d| d.sim.profile().is_whoop())
        && b.cells == 1;
    let level = match (by_volts, b.voltage_mv, battery_state(percent)) {
        (true, 1..=3300, _) | (_, _, "crit") => Tone::Danger,
        (true, 3301..=3450, _) | (_, _, "warn") => Tone::Warn,
        (_, _, "ok") => Tone::Ok,
        _ => Tone::Quiet,
    };
    let volts = (b.voltage_mv > 0).then(|| f64::from(b.voltage_mv) / 1000.);
    json!({"percent": percent, "volts": volts, "tone": tone(level), "stale": false, "byVolts": by_volts})
}

fn flight(app: &mut CometaApp) -> Value {
    let app = &*app;
    let s = &app.snapshot;
    let source = source(app);
    let (stage, words, level) = link(app);
    let clip = app.clip_hides_instruments();
    let osd = app.position_osd().filter(|_| !clip);
    let readings: &[&str] = match source {
        "neo" | "mavlink" => &["height", "speed", "climb", "distance"],
        "sim" if throttle(app).is_some() => &["throttle", "height", "speed", "distance"],
        "sim" => &["height", "speed", "climb", "distance"],
        // Nothing on this link says where home is.
        "elrs" if osd.is_some() => &["throttle", "height", "speed"],
        "elrs" => &["throttle"],
        _ => &[],
    };
    let home = s.home.is_some_and(|h| h.homepoint_set);
    let gps = match osd {
        _ if app
            .demo
            .as_ref()
            .is_some_and(|d| d.sim.workshop() || d.sim.profile().is_whoop()) =>
        {
            Value::Null
        }
        Some(o) => {
            let level = if stage == "lost" {
                Tone::Quiet
            } else if o.sats >= 6 && (home || source == "elrs") {
                Tone::Ok
            } else {
                Tone::Warn
            };
            json!({"satellites": o.sats, "tone": tone(level)})
        }
        None if matches!(source, "neo" | "mavlink") => {
            json!({"satellites": null, "tone": "idle"})
        }
        None => Value::Null,
    };
    let over_takeoff = osd.is_none_or(|o| {
        matches!(
            o.height_ref,
            AltitudeReference::RelativeTakeoff | AltitudeReference::RelativeHome
        )
    });
    json!({
        "source": source,
        "name": match source {
            "sim" | "clip" => t("Simulador"),
            "neo" => "DJI Neo",
            "elrs" => "ELRS",
            "mavlink" => "MAVLink",
            "capture" => "HDMI",
            _ => t("Sin dron"),
        },
        "link": {
            "stage": stage,
            "text": words,
            "tone": tone(level),
            "age": if source == "sim" {
                if app.fps > 0. { format!("{:.0} fps", app.fps) } else { String::new() }
            } else {
                s.link_age_s.map_or(String::new(), |age| flight_deck::sample_age(Some(age)))
            },
        },
        "flying": app.flying() && !clip,
        "airborne": s.flight_time_s.filter(|_| !clip).map(|s| s as u64),
        "battery": battery(app),
        "gps": gps,
        "heightLabel": if over_takeoff && source != "elrs" { t("Altura") } else { t("Altitud") },
        "readings": readings,
    })
}

fn motion(app: &mut CometaApp) -> Value {
    let app = &*app;
    let s = &app.snapshot;
    let elrs = app.is_elrs();
    let fresh = !app.clip_hides_instruments()
        && s.link_age_s.is_none_or(|age| age <= OLD_S)
        && (!elrs || s.stage == Stage::Live);
    let figure = |v: Option<f64>| {
        v.filter(|v| fresh && v.is_finite())
            .map(|v| (v * 100.).round() / 100.)
    };
    // Attitude belongs to the aircraft's own picture. Over CRSF it only counts
    // once attitude frames arrive.
    let own = if app.needs_hdmi() {
        s.osd_age_s.is_some()
    } else {
        !app.recorded_external() && app.pip.instruments_on_main()
    };
    let attitude = s.osd.as_ref().filter(|_| own);
    let osd = app.position_osd();
    let sticks = format::sticks_view(s, app.pad_reading.as_ref(), app.key_axes, app.pad_mute);
    json!({
        "roll": figure(attitude.map(|o| o.roll)),
        "pitch": figure(attitude.map(|o| o.pitch)),
        "heading": figure(s.heading_deg),
        "height": figure(osd.map(|o| o.height_m)),
        "speed": figure(s.speed_ms.map(|v| v * 3.6)),
        "climb": figure(s.vspeed_ms),
        "distance": figure(s.dist_home_m),
        "sticks": sticks.map(|v| (v.clamp(-1., 1.) * 100.).round() / 100.),
        "gimbal": figure(s.gimbal.map(|g| g.pitch).or(Some(app.gimbal_target))),
        "throttle": figure(throttle(app)),
    })
}

fn deck(app: &mut CometaApp) -> Value {
    let app = &*app;
    let s = &app.snapshot;
    let clip = app.clip_hides_instruments();
    let (elrs, mavlink) = (app.is_elrs(), app.is_mavlink());
    let flying = app.flying();
    let flies = !clip && (app.link_up() || app.maybe_flying());
    let assisted = flies && !elrs;
    let rth = (!mavlink || app.controller.link_capabilities.rth)
        && !app
            .demo
            .as_ref()
            .is_some_and(|d| d.sim.workshop() || d.sim.profile().is_whoop());

    let safe = assisted.then(|| {
        let why = if app.demo.is_some() {
            None
        } else if let Some(hold) = app.mavlink_leave_block().filter(|_| app.dry) {
            Some(text(hold.message()))
        } else if s.awaiting_neutral {
            Some(t("Centra las palancas un momento para activar los mandos.").into())
        } else {
            (!app.link_up()).then(|| t("Sin enlace").into())
        };
        let label = if app.dry {
            t("Seguro")
        } else {
            t("Mandos activos")
        };
        act_with(
            label,
            app.safe_toggle_enabled(),
            why,
            json!({"on": app.dry}),
        )
    });
    let main = if !flies {
        None
    } else if elrs {
        elrs_main(app)
    } else if flying || (mavlink && s.land_ready) {
        let more = json!({"does": "land", "kind": "primary"});
        Some(act_with(t("Aterrizar"), true, None, more))
    } else {
        Some(take_off(app))
    };
    let home = (assisted && rth).then(|| {
        let block = app.return_block();
        let why = block.map(|(_, why)| text(why));
        act(t("Volver a casa"), block.is_none(), why)
    });
    let force = (assisted && flying).then(|| {
        let can = app.can_land() && s.osd.as_ref().is_none_or(|o| o.motor_on);
        let why = t("Mantén pulsado un segundo").into();
        act(t("Aterrizar ya"), can, Some(why))
    });
    let input = (assisted && !flying).then(|| {
        let keys = app.settings.input_source == InputSource::Keyboard;
        let why = app.input_switch_block();
        act_with(
            if keys { t("Teclado") } else { t("Mando") },
            why.is_none(),
            why.map(text),
            json!({"now": if keys { "keys" } else { "pad" }}),
        )
    });
    let mode = if mavlink {
        // The autopilot has its own, and Cometa does not change it.
        let named = s.fc_mode.as_deref().filter(|_| assisted);
        named.map(|mode| act_with(&text(mode), true, None, json!({"sport": null})))
    } else {
        (assisted && !app.own_rates()).then(|| {
            let (now, value) = match throttle(app) {
                Some(gas) => ("Gas al ~ %", gas),
                None => ("Velocidad al ~ %", s.gain * 100.),
            };
            act_with(
                if s.sport_mode {
                    t("Modo Sport")
                } else {
                    t("Modo normal")
                },
                true,
                Some(fill(now, &[&value.round()])),
                json!({"sport": s.sport_mode}),
            )
        })
    };

    // These links bring no picture: without a grabber there is nothing to look at.
    let blind = app.needs_hdmi();
    let films = clip || app.capture.is_some() || (flies && !blind);
    let recording = s.recording || app.recorder.active();
    let on_air = app.stream.live() || app.stream.interrupted();
    let record = films.then(|| {
        act_with(
            if recording { t("Parar") } else { t("Grabar") },
            true,
            None,
            json!({"on": recording, "since": app.rec_since.map(|at| at.elapsed().as_secs())}),
        )
    });
    let capture = (blind || app.capture.is_some()).then(|| {
        let why = t("Vídeo externo").into();
        let on = app.capture.is_some();
        act_with("HDMI", true, Some(why), json!({"on": on}))
    });
    let stream = films.then(|| {
        let label = if app.stream.interrupted() {
            t("Corte simulado")
        } else if app.stream.live() {
            t("Directo simulado")
        } else {
            t("Emitir")
        };
        let why = t("Simulación local").into();
        act_with(label, true, Some(why), json!({"on": on_air}))
    });
    let vision = films.then(|| {
        let on = app.settings.detect;
        act_with(t("Visión"), true, vision_note(app), json!({"on": on}))
    });
    // The camera of a Meteor75 does not move. Pressing it on the ground answers with the
    // reason (`gimbal_set`).
    let fixed = app
        .demo
        .as_ref()
        .is_some_and(|d| d.sim.profile().is_whoop());
    let gimbal = (assisted && !mavlink && !fixed && app.capture.is_none()).then(|| {
        // The simulator moves its own camera too: a stale target draws a
        // second mark on the ruler.
        let target = app
            .demo
            .as_ref()
            .map_or(app.gimbal_target, |d| d.sim.gimbal_target());
        json!({"can": flying || s.osd.is_none(), "target": target.round()})
    });
    json!({
        "safe": safe,
        "main": main,
        "arm": (flies && elrs).then(|| elrs_arm(app)),
        "home": home,
        "force": force,
        "input": input,
        "mode": mode,
        "photo": films.then(|| act(t("Foto"), true, None)),
        "record": record,
        "capture": capture,
        "stream": stream,
        "vision": vision,
        "gimbal": gimbal,
    })
}

fn take_off(app: &CometaApp) -> Value {
    let block = app.preflight_block();
    let no_gps = block.is_some() && app.only_gps_blocks();
    let can = block.is_none() || no_gps;
    let label = if throttle(app).is_some() {
        t("Iniciar subida")
    } else if no_gps {
        t("Despegar sin GPS")
    } else {
        t("Despegar")
    };
    let kind = if no_gps {
        "danger"
    } else if can && format::manual_keyboard(&app.snapshot) {
        "warn"
    } else {
        "primary"
    };
    let more = json!({"does": "takeoff", "kind": kind});
    act_with(label, can, block.map(text), more)
}

/// ELRS: the pilot starts the climb and can only cut to the minimum. Neither of
/// the two arms or disarms.
fn elrs_main(app: &CometaApp) -> Option<Value> {
    let s = &app.snapshot;
    let gas = s.crsf_gas;
    if s.dry {
        return None;
    }
    if gas.enabled {
        let can = app.can_land();
        let why = can.then(|| t("El gas mínimo no desarma.").into());
        let more = json!({"does": "land", "kind": "warn"});
        return Some(act_with(t("Gas mínimo"), can, why, more));
    }
    let mode = s
        .betaflight_mode()
        .is_some_and(|mode| mode.can_start(app.crsf_angle_curve));
    let why = if !gas.confirmed || s.fc_armed() != Some(true) {
        Some(t("Sin confirmar"))
    } else if !mode {
        Some(t("Requiere ANGLE"))
    } else if !gas.ready {
        Some(t("Centra las palancas"))
    } else {
        None
    };
    let can = mode && gas.confirmed && gas.ready && s.stage == Stage::Live;
    let more = json!({"does": "takeoff", "kind": "primary"});
    let why = why.map(Into::into);
    Some(act_with(t("Iniciar subida"), can, why, more))
}

fn elrs_arm(app: &CometaApp) -> Value {
    let s = &app.snapshot;
    let pending = s.crsf_gas.awaiting_disarm || s.dry && s.fc_armed() == Some(true);
    let label = if pending {
        t("Sin confirmar")
    } else if s.dry {
        t("Activar control")
    } else {
        t("Desarmar")
    };
    let ready = app.elrs_ready();
    let why = if s.dry {
        (!ready).then(|| t(app.elrs_control_label()).into())
    } else {
        Some("LB + RB, 0,3 s".into())
    };
    act_with(label, !s.dry || ready, why, json!({"on": !s.dry}))
}

fn vision_note(app: &CometaApp) -> Option<String> {
    if !app.settings.detect {
        return None;
    }
    let service = app.detection.as_ref();
    let models = service.map_or(0, |d| d.detector_names().len());
    Some(
        if models == 0 || service.is_some_and(|d| !d.unavailable_reason().is_empty()) {
            t("No disponible").into()
        } else if service.is_some_and(|d| d.latest().1 == 0.0) {
            t("Cargando").into()
        } else if models == 1 {
            t("1 modelo").into()
        } else {
            fill("~ modelos", &[&models])
        },
    )
}

fn hold(app: &mut CometaApp) -> Value {
    json!((app.force_progress() * 100.).round() / 100.)
}

pub(super) fn notice(title: &str, detail: &str, level: Tone) -> Value {
    json!({"title": title, "detail": detail, "tone": tone(level)})
}

/// «Title · detail» and «Title — detail» are one text in two voices.
pub(super) fn split(text: &str) -> (&str, &str) {
    let marks = [" — ", " · "].into_iter();
    let first = marks
        .filter_map(|mark| Some((text.find(mark)?, mark.len())))
        .min();
    first.map_or((text, ""), |(at, len)| (&text[..at], &text[at + len..]))
}

fn alerts(app: &mut CometaApp) -> Value {
    let app = &*app;
    let now = Instant::now();
    let refusal = text(&app.snapshot.takeoff_refusal);
    let control = app.control_warning();
    // A reminder gives way to a refused order and to a problem with the controls. A
    // warning about the aircraft does not.
    let central = format::warning_message(Some(&app.snapshot), &app.settings)
        .filter(|warning| warning.tone != Tone::Info || refusal.is_empty());
    let gives_way = match &central {
        Some(warning) => warning.tone == Tone::Info,
        None => refusal.is_empty(),
    };
    let leads = control.filter(|_| gives_way);
    let main = if let Some((reason, level)) = leads {
        notice(t(reason), "", level)
    } else if let Some(warning) = &central {
        let seen = if warning.lost {
            crate::minimap::lost_line(app)
        } else {
            None
        };
        let detail = match seen {
            Some(line) => format!("{} {}", warning.detail, text(line)),
            None => warning.detail.clone(),
        };
        notice(&warning.title, &detail, warning.tone)
    } else if !refusal.is_empty() {
        let (title, detail) = split(&refusal);
        notice(title, detail, Tone::Warn)
    } else {
        Value::Null
    };
    let quiet = app.page_open() || app.demo.is_some() || app.confirm.is_some();
    // The notice in red already says what that sound is about.
    let told = |cue: &str| {
        central.as_ref().is_some_and(|warning| match cue {
            "Sin respuesta del enlace" => warning.lost,
            "Batería baja" => app
                .snapshot
                .battery_percent()
                .is_some_and(|soc| warning.title == fill("Batería al ~ %", &[&soc])),
            _ => warning.title == t(cue),
        })
    };
    let second = if let Some((reason, level)) = control.filter(|_| leads.is_none()) {
        notice(t(reason), "", level)
    } else if let Some(cue) = app.alerts.recent(now).filter(|cue| !quiet && !told(cue)) {
        notice(t(cue), "", Tone::Info)
    } else if let Some((title, detail)) = how_to_fly(app) {
        notice(title, detail, Tone::Info)
    } else {
        Value::Null
    };
    let toast = app
        .toasts
        .iter()
        .filter(|toast| toast.until > now)
        .max_by_key(|toast| toast.tone == Tone::Danger);
    let toasts = toast.map(|toast| {
        let words = text(&toast.text);
        let (title, detail) = split(&words);
        let mut toast_now = notice(title, detail, toast.tone);
        let born = toast.born.saturating_duration_since(app.started);
        toast_now["id"] = json!(born.as_micros() as u64);
        toast_now
    });
    json!({"main": main, "second": second, "toasts": toasts.into_iter().collect::<Vec<_>>()})
}

/// A held axis can block the start of both a challenge and free flight.
pub(super) fn neutral_hint(app: &CometaApp) -> Option<&'static str> {
    if !app.sticks_hold || !app.keys.focused || app.demo_paused || app.menu_open {
        return None;
    }
    if app
        .pad_reading
        .is_some_and(|p| p.buttons & XINPUT_BACK != 0)
    {
        return Some(t("Centra las palancas y suelta los botones"));
    }
    if app.settings.input_source == InputSource::Gamepad && app.pad_reading.is_some() {
        return Some(t("Centra las palancas"));
    }
    (app.key_axes != [0.; 5]).then(|| t("Suelta las teclas de vuelo"))
}

/// How long the keys stay on screen once the pilot is flying with them.
const KEYS_SHOWN_S: f64 = 8.;

/// The controls of the simulator, until the pilot is flying.
pub(super) fn how_to_fly(app: &CometaApp) -> Option<(&'static str, &'static str)> {
    let demo = app.demo.as_ref().filter(|d| d.fpv.is_some())?;
    if app.demo_paused || app.page_open() || demo.challenge.active() || demo.challenge.finished() {
        return None;
    }
    let pad = app.settings.input_source == InputSource::Gamepad && app.pad_reading.is_some();
    let pause = match (pad, app.immersive) {
        (true, _) => t("Cruceta arriba: pausa"),
        // There the first Esc only leaves the viewer.
        (false, true) => "",
        (false, false) => t("Esc: pausa"),
    };
    if demo.sim.crashed() {
        let back = match (pad, demo.sim.workshop()) {
            (true, true) => t("A vuelve a la H"),
            (true, false) => t("A vuelve al claro"),
            (false, true) => t("Intro vuelve a la H"),
            (false, false) => t("Intro vuelve al claro"),
        };
        return Some((back, pause));
    }
    // After the crash: a guided manoeuvre that ended in one says nothing else.
    if app.lesson_visible() {
        return None;
    }
    if let Some(hint) = neutral_hint(app) {
        return Some((hint, ""));
    }
    let airborne = demo.sim.airborne();
    // In the manual trainer T/Y only starts the motors. Tell the pilot
    // which axis actually adds power until the skids leave the ground.
    if demo.sim.meteor_throttle().is_some() {
        if !airborne {
            return Some((
                if pad {
                    t("Y inicia los motores")
                } else {
                    t("T inicia los motores")
                },
                "",
            ));
        }
        if demo.sim.awaiting_manual_lift() {
            let hint = if pad {
                t("Sube el gas poco a poco")
            } else {
                match (app.settings.mode == 1, app.settings.invert_throttle) {
                    (true, false) => t("Mantén ↑ para subir el gas"),
                    (true, true) => t("Mantén ↓ para subir el gas"),
                    (false, false) => t("Mantén W para subir el gas"),
                    (false, true) => t("Mantén S para subir el gas"),
                }
            };
            return Some((hint, t("Al soltar se mantiene")));
        }
    }
    if demo.sim.engaged() && airborne && (pad || demo.sim.pose().time > KEYS_SHOWN_S) {
        return None;
    }
    Some(match (pad, airborne) {
        (true, true) => (
            t("Mueve las palancas para volar"),
            t("B aterriza. Cruceta arriba: pausa"),
        ),
        (true, false) => (t("Y despega"), pause),
        (false, true) => (
            if app.settings.mode == 1 {
                t("W/S avanzar · ↑/↓ altura · A/D giro · ←/→ de lado")
            } else {
                t("Flechas para moverte · W/S altura · A/D giro")
            },
            if app.immersive {
                ""
            } else {
                t("L aterriza. Esc: pausa")
            },
        ),
        (false, false) => (t("T despega"), pause),
    })
}

fn confirm(app: &mut CometaApp) -> Value {
    let Some(ask) = &app.confirm else {
        return Value::Null;
    };
    let key_check = match &ask.action {
        ConfirmAction::Takeoff {
            consent,
            keyboard_verified,
        } if consent.keyboard => Some(if *keyboard_verified {
            "done"
        } else {
            "waiting"
        }),
        _ => None,
    };
    let lines: Vec<&str> = ask.text.lines().filter(|line| !line.is_empty()).collect();
    let (body, points) = match lines[..] {
        [one] => (one, vec![]),
        _ => ("", lines),
    };
    json!({
        "id": app.confirm_id,
        "title": ask.title,
        "body": body,
        "points": points,
        "yes": ask.ok,
        "no": t("Cancelar"),
        "tone": if ask.danger { "danger" } else { "plain" },
        "keyCheck": key_check,
    })
}

fn picture(app: &mut CometaApp) -> Value {
    let app = &*app;
    let (title, detail) = if app.video_live {
        Default::default()
    } else {
        no_picture(app)
    };
    let ground = app.shown.is_some()
        && app
            .demo
            .as_ref()
            .is_some_and(|d| d.fpv.is_some() && !d.sim.workshop());
    let inset = app
        .pip
        .inset()
        .filter(|_| app.pip.inset_visible())
        .map(|source| json!({"label": source.archive()}));
    json!({
        "live": app.video_live,
        "map": map_instead(app),
        "title": title,
        "detail": detail,
        "fill": app.fill_video(),
        "inset": inset,
        "credit": if ground { "PNOA y MDT, IGN/CNIG, CC BY 4.0 scne.es" } else { "" },
    })
}

/// The link brings no picture but says where the aircraft is: the map takes
/// the place of the camera.
fn map_instead(app: &CometaApp) -> bool {
    !app.video_live
        && app.capture.is_none()
        && app.demo.is_none()
        && app.needs_hdmi()
        && crate::minimap::aircraft(app).is_some()
}

/// What is missing, not only that it is missing.
fn no_picture(app: &CometaApp) -> (String, String) {
    let words = |title: &str, detail: &str| (title.to_owned(), detail.to_owned());
    if let Some(grabber) = &app.capture {
        let title = crate::capture::phase_title(grabber.phase());
        let error = grabber.last_error();
        let detail = if error.is_empty() {
            t("Comprueba el cable HDMI y que las gafas estén encendidas.").into()
        } else {
            text(error)
        };
        return (title, detail);
    }
    if app.clip_hides_instruments() {
        let detail = t("Este equipo no puede abrir el vídeo de ejemplo.");
        return words(t("Sin vídeo"), detail);
    }
    if app.demo.is_some() {
        return words(t("Preparando la escena"), "");
    }
    if app.is_elrs() {
        let detail = t("Abre la capturadora HDMI para ver la imagen de las gafas.");
        return words(t("Sin imagen"), detail);
    }
    if app.is_mavlink() {
        return words(t("Sin imagen"), t("MAVLink solo trae la telemetría."));
    }
    if app.snapshot.stage == Stage::Live {
        return if app.shown.is_some() {
            let detail = t("Intentando recuperarlo. La tecla K pide una imagen nueva.");
            words(t("Vídeo detenido"), detail)
        } else {
            let detail = t("El dron ya responde. La imagen tarda unos segundos.");
            words(t("Esperando el vídeo"), detail)
        };
    }
    let title = link(app).1;
    let banner = text(&app.banner_text);
    let (step, detail) = split(&banner);
    let detail = match step == title {
        true => detail,
        false => &banner,
    };
    (title, detail.into())
}

fn boxes(app: &mut CometaApp) -> Value {
    if let Some(example) = example_box(app) {
        return json!([example]);
    }
    let Some((boxes, confirmed, w, h)) = app.held_detections() else {
        return json!([]);
    };
    let classes = cometa_core::detect::DetectorClasses::shared();
    let mode = app.settings.detect_mode;
    let part = |v: f64, whole: u32| ((v / f64::from(whole)).clamp(0., 1.) * 1e4).round() / 1e4;
    let shown = boxes.iter().enumerate().filter_map(|(i, b)| {
        let class = classes
            .get(b[5].max(0.) as usize)
            .map_or("objeto", String::as_str);
        if !mode.shows(class) {
            return None;
        }
        // A person or a fire keeps its own colour even when it is confirmed.
        let sure = confirmed.contains(&i);
        let level = match class.to_lowercase().as_str() {
            "persona" | "person" | "fuego" | "fire" => Tone::Danger,
            _ if sure => Tone::Ok,
            _ => Tone::Warn,
        };
        let mark = match class.to_lowercase().as_str() {
            _ if sure => "+ ",
            "humo" | "smoke" => "? ",
            _ => "",
        };
        Some(json!({
            "x": part(b[0], w),
            "y": part(b[1], h),
            "w": part(b[2] - b[0], w),
            "h": part(b[3] - b[1], h),
            "label": format!("{mark}{} {:.0} %", crate::i18n::named(class), b[4] * 100.),
            "tone": tone(level),
        }))
    });
    Value::Array(shown.collect())
}

/// The recorded example marks its animal by hand: it is not a detection.
fn example_box(app: &CometaApp) -> Option<Value> {
    let demo = app.demo.as_ref().filter(|d| d.builtin && d.guide)?;
    let video = demo.video.as_ref().filter(|v| !v.fallback())?;
    if app.settings.detect || app.menu_open || app.confirm.is_some() || app.shown.is_none() {
        return None;
    }
    let at = video.seconds();
    let (label, [x1, y1, x2, y2]) = crate::field::annotation(at);
    let level = if crate::field::chapter(at) == 2 {
        Tone::Warn
    } else {
        Tone::Ok
    };
    let round = |v: f32| (f64::from(v) * 1e4).round() / 1e4;
    Some(json!({
        "x": round(x1),
        "y": round(y1),
        "w": round(x2 - x1),
        "h": round(y2 - y1),
        "label": fill("Guía: ~", &[&t(label)]),
        "tone": tone(level),
    }))
}

fn aim(app: &mut CometaApp) -> Value {
    app.lesson_aim().unwrap_or(Value::Null)
}

fn trace(app: &mut CometaApp) -> Value {
    app.trace.view()
}

fn around(app: &mut CometaApp) -> Value {
    if app
        .demo
        .as_ref()
        .is_some_and(|d| d.fpv.is_some() && d.sim.workshop())
    {
        return json!({"wind": null, "zone": null});
    }
    let zone = if app.demo.is_some() {
        Value::Null
    } else {
        let state = crate::enaire::cabin_status(app);
        let words = match state {
            ZoneState::Unchecked => t("Zona sin comprobar"),
            state => crate::enaire::state_label(state),
        };
        let today = chrono::Utc::now().date_naive();
        let old = (app.missions.map.enaire.data.as_ref())
            .filter(|_| state != ZoneState::Unchecked)
            .and_then(|data| data.layer_age_days(today))
            .filter(|days| *days > super::airspace::ZONES_OLD_DAYS);
        match old {
            Some(days) => {
                let words = format!("{words} · {}", fill("hace ~ días", &[&days]));
                json!({"text": words, "tone": tone(Tone::Warn)})
            }
            None => json!({"text": words, "tone": tone(crate::enaire::status_tone(state))}),
        }
    };
    json!({"wind": crate::weather::wind(app), "zone": zone})
}

fn practice(app: &mut CometaApp) -> Value {
    let app = &*app;
    let Some(demo) = &app.demo else {
        return Value::Null;
    };
    let clip = demo.video.as_ref().map(|video| {
        let at = video.seconds();
        let chapters: Vec<_> = if demo.builtin {
            crate::field::SCENES.iter().map(|name| t(name)).collect()
        } else {
            vec![]
        };
        json!({
            "paused": video.paused(),
            "chapter": crate::field::chapter(at),
            "chapters": chapters,
            "at": at as u64,
            "length": demo.builtin.then_some(30),
        })
    });
    json!({
        "paused": app.demo_paused,
        "clip": clip,
        "scene": if demo.sim.workshop() { t("Taller") } else { "El Encinar" },
        "workshop": demo.sim.workshop(),
        "observer": app.observer_view(),
        "challenge": challenge::practice(app),
        "lesson": app.lesson_view(),
        "drill": app.drill_view(),
        "crashed": !app.demo_paused && demo.fpv.is_some() && demo.sim.crashed(),
    })
}

fn diagnosis(app: &mut CometaApp) -> Value {
    use flight_deck::sample_age as age;
    let app = &*app;
    let s = &app.snapshot;
    let warn = |on: bool| if on { Tone::Warn } else { Tone::Quiet };
    let dropped = s.video_dropped.saturating_add(s.video_queue_drops);
    let frame = app.last_frame_at.map(|at| at.elapsed().as_secs_f64());
    let stale = app.demo.is_none() && s.batt.is_some() && s.stale_neo_battery();
    let mut rows = vec![
        (
            t("Enlace"),
            age(s.link_age_s),
            warn(s.link_age_s.is_some_and(|age| age > 1.)),
        ),
        ("OSD", age(s.osd_age_s), Tone::Quiet),
        (t("Batería"), age(s.battery_age_s), warn(stale)),
        (
            t("Vídeo"),
            format!("{:.1} fps", app.fps),
            warn(s.video_recovering),
        ),
        (t("Último fotograma"), age(frame), Tone::Quiet),
        (t("Decodificados"), s.video_decoded.to_string(), Tone::Quiet),
        (
            t("Errores"),
            s.video_decode_errors.to_string(),
            warn(s.video_decode_errors > 0),
        ),
        (t("Descartados"), dropped.to_string(), Tone::Quiet),
    ];
    if app.demo.as_ref().is_some_and(|d| d.fpv.is_some()) {
        // The OSD and link ages in the simulated snapshot are placeholders.
        // Show only timings measured on this computer.
        rows.clear();
        let (engine, w, h) = if app.page_draws() {
            let [w, h] = app.renderer.size;
            ("WebGL", w, h)
        } else {
            let (w, h) = app.video_src.unwrap_or_default();
            ("CPU", w, h)
        };
        if w > 0 && h > 0 {
            rows.push((t("Cámara"), format!("{engine} · {w} × {h}"), Tone::Quiet));
        }
        rows.push((
            t("Imágenes nuevas"),
            format!("{:.0} fps", app.fps),
            Tone::Quiet,
        ));
        rows.push((t("Último fotograma"), age(frame), Tone::Quiet));
    }
    if app.page_draws() {
        let ms = |v: Option<f64>| v.map_or_else(|| "—".into(), |n| format!("{n:.0} ms"));
        rows.extend([
            (
                t("Mayor intervalo entre imágenes"),
                ms(app.renderer.longest_ms),
                Tone::Quiet,
            ),
            (
                t("Del mando a la imagen y vuelta"),
                ms(app.renderer.response_ms),
                Tone::Quiet,
            ),
        ]);
    }
    if let Some(drops) = app.hevc_drops() {
        rows.extend([
            ("HEVC GPU", drops.frames_gpu.to_string(), Tone::Quiet),
            (
                t("En espera de referencia"),
                drops.waiting.to_string(),
                Tone::Quiet,
            ),
            (
                t("Sustituidos antes de mostrar"),
                drops.replaced.to_string(),
                Tone::Quiet,
            ),
        ]);
    }
    if let Some(worker) = app
        .video_worker()
        .filter(|_| app.demo.as_ref().is_none_or(|d| d.fpv.is_none()))
    {
        let graphics = worker.stats.hw_mode.load(Ordering::Relaxed) == 1;
        let name = if graphics {
            cometa_core::decode::GPU_NAME
        } else {
            "CPU"
        };
        rows.push((t("Decodificador"), name.into(), Tone::Quiet));
    }
    if let Some(service) = &app.detection {
        rows.push((
            t("Descartados por antigüedad (>500 ms)"),
            service.late_frames().to_string(),
            Tone::Quiet,
        ));
    }
    let mut notes = Vec::new();
    if app.demo.is_none() && crate::weather::neo_profile(app) && !s.motors_running() {
        notes.extend(app.preflight_block().map(text));
    }
    if app.is_elrs() {
        notes.push(t(app.elrs_control_label()).into());
    } else if app.is_mavlink() {
        notes.push(t("Sin probar en banco. Quitar el seguro no arma ni despega.").into());
    } else if app.dry && app.link_up() {
        notes.push(t("Bloquea el despegue. Un descenso activo continúa.").into());
    }
    let rows: Vec<_> = rows
        .into_iter()
        .map(|(label, value, level)| json!({"label": label, "value": value, "tone": tone(level)}))
        .collect();
    json!({"rows": rows, "notes": notes})
}

fn command(app: &mut CometaApp, name: &str, args: &Args) -> Answer {
    match name {
        "page" => open_page(app, args)?,
        "menu" => app.toggle_menu(),
        "viewer" => app.set_immersive(!app.immersive || app.page_open()),
        "fullscreen" => {
            if args.bool("on")? != app.fullscreen {
                app.toggle_window_fullscreen();
            }
        }
        "quit" => app.request_exit(),
        "safe" => app.request_dry(args.bool("on")?),
        "main" => match args.str("does")? {
            "land" => app.land(),
            "takeoff" if app.is_elrs() => app.enable_manual_gas(),
            "takeoff" if !app.flying() => app.takeoff(),
            // It already took off: nothing left to do.
            "takeoff" => {}
            other => return Err(other.into()),
        },
        "arm" => app.ask_elrs(args.bool("on")?),
        "home" => app.go_home(),
        "input" => app.set_input_source(match args.str("to")? {
            "keys" => InputSource::Keyboard,
            "pad" => InputSource::Gamepad,
            other => return Err(other.into()),
        }),
        "mode" => {
            if args.bool("sport")? != app.snapshot.sport_mode {
                app.toggle_sport();
            }
        }
        "record" => {
            if args.bool("on")? != (app.snapshot.recording || app.recorder.active()) {
                app.toggle_record();
            }
        }
        "photo" => app.take_photo(),
        "vision" => app.request_vision(args.bool("on")?),
        "stream" => app.show_settings(menu::SettingsPage::Stream),
        "gimbal" => app.gimbal_set(args.num("target")?),
        "swap" => app.swap_views(),
        "confirm" => app.answer_confirm(args.num("id")? as u64, args.bool("yes")?),
        _ if name.starts_with("challenge.") => return challenge::command(app, name, args),
        _ if name.starts_with("sim.") || name.starts_with("clip.") => {
            return simulator(app, name, args)
        }
        "lesson.start" => app.start_lesson(),
        "lesson.cancel" => app.stop_lesson(LessonEnd::Stopped),
        "lesson.stop" => app.stop_lesson(LessonEnd::Manual),
        "lesson.lose" => app.stop_lesson(LessonEnd::Lost),
        "lesson.close" => app.close_lesson(),
        "lesson.review" => app.open_lesson_review(),
        "drill.close" => app.close_drill(),
        _ => return Ok(None),
    }
    DONE
}

fn simulator(app: &mut CometaApp, name: &str, args: &Args) -> Answer {
    let Some(demo) = &app.demo else {
        return Ok(None);
    };
    match name {
        "sim.pause" if demo.fpv.is_some() && !app.covered() => {
            app.demo_paused = true;
            app.sticks_hold = true;
        }
        "sim.observer" => app.set_observer_view(args.bool("on")?),
        "sim.resume" => app.resume_demo(),
        "sim.restart" => app.restart_demo(false),
        "sim.landed" => app.restart_demo(true),
        "sim.clearing" => app.return_to_clearing(),
        "sim.fpv" => {
            app.demo_paused = false;
            app.set_demo_fpv();
        }
        "sim.clips" => {
            app.demo_paused = false;
            app.set_demo_video(String::new());
        }
        "sim.exit" => app.toggle_demo(),
        "clip.pause" => {
            if let Some(video) = &demo.video {
                video.pause(args.bool("on")?);
            }
        }
        "clip.chapter" => {
            let to = args.num("to")?;
            if let Some(video) = demo.video.as_ref().filter(|_| demo.builtin) {
                video.seek(to.clamp(0., 2.) as u64 * 10_000);
            }
        }
        _ => return Ok(None),
    }
    DONE
}

/// Without `to`: the cockpit.
fn open_page(app: &mut CometaApp, args: &Args) -> Result<(), String> {
    let at = args.str("at").unwrap_or_default();
    let tab = match args.str("to").unwrap_or_default() {
        "" => {
            app.show_cockpit();
            return Ok(());
        }
        "maps" => {
            if !app.map_studio.open {
                app.map_studio.toggle();
            }
            return Ok(());
        }
        "connect" => {
            if at == "sim" {
                app.connect_brand = "sim".into();
            }
            Tab::Connection
        }
        "flights" => Tab::Replay,
        "vision" => Tab::Fauna,
        "assistant" => Tab::Assistant,
        "autopilot" => Tab::Autopilot,
        "settings" => match at {
            "log" => Tab::Log,
            "pad" => Tab::Pad,
            _ => {
                if let Some((_, page)) = SETTINGS.iter().find(|(name, _)| *name == at) {
                    app.show_settings(*page);
                }
                Tab::Settings
            }
        },
        other => return Err(other.into()),
    };
    app.show_tab(tab);
    Ok(())
}

#[cfg(test)]
fn scenes() -> Vec<CometaApp> {
    use super::interaction::{demo_app, isolated_app};
    use cometa_core::demo::demo_snapshot;
    use cometa_core::demo_guide::Task;
    let real = |set: fn(&mut CometaApp)| {
        let mut app = isolated_app();
        app.snapshot = demo_snapshot();
        app.dry = false;
        set(&mut app);
        app
    };
    let simulated = |tag: &str, set: fn(&mut CometaApp)| {
        let (mut app, _) = demo_app(&format!("scene-{tag}"));
        set(&mut app);
        app
    };
    fn step(app: &mut CometaApp) {
        app.shown = Some((960, 600));
        app.note_frame(960, 600, Instant::now());
        let now = app.demo.as_ref().unwrap().sim_at + Duration::from_millis(50);
        app.tick_demo_at(now);
    }
    fn lesson(app: &mut CometaApp, task: Task) {
        app.prepare_lesson(task);
        step(app);
        app.start_lesson();
        step(app);
        assert!(app.guiding());
    }
    let mut cases = vec![
        isolated_app(),
        real(|app| app.show_settings(menu::SettingsPage::Stream)),
        // The Neo over the field, recording, with something to say about it all.
        real(|app| {
            app.snapshot.method = "wifi".into();
            app.pip.sync(true, super::pip::Source::Neo);
            app.snapshot.recording = true;
            app.rec_since = Some(Instant::now());
            app.toast("Foto guardada · 1920 × 1080", Tone::Ok);
            app.toasts[0].until += Duration::from_secs(600);
            app.snapshot.takeoff_refusal = "Sin GPS · Espera un momento".into();
            for recording in [false, true] {
                app.trace.tick(
                    Instant::now(),
                    super::trace::Reading {
                        flying: true,
                        height: Some(12.),
                        fix: Some([41., 0.4]),
                        recording,
                    },
                );
            }
            app.trace.photo();
        }),
        // The same one on the ground: its battery has gone silent, and it asks
        // for the T key before it takes off.
        real(|app| {
            app.snapshot.method = "ble".into();
            app.dry = true;
            app.snapshot.battery_age_s = Some(60.);
            app.snapshot.home = None;
            if let Some(osd) = &mut app.snapshot.osd {
                (osd.motor_on, osd.in_air, osd.on_ground) = (false, false, true);
            }
            app.open_confirm(
                "Despegar sin GPS",
                "Primera línea\nSegunda línea",
                "Despegar",
                true,
                ConfirmAction::Takeoff {
                    consent: format::TakeoffConsent {
                        keyboard: true,
                        no_gps: true,
                    },
                    keyboard_verified: false,
                },
            );
        }),
        real(|app| {
            app.snapshot.method = "crsf".into();
            app.snapshot.osd = None;
            app.snapshot.crsf_gas.confirmed = true;
        }),
        real(|app| {
            app.snapshot.method = "mavlink".into();
            app.snapshot.fc_mode = Some("Siguiendo el plan".into());
        }),
        // Lost: the last place it was seen.
        real(|app| {
            app.snapshot.method = "wifi".into();
            app.snapshot.link_age_s = Some(30.);
        }),
        simulated("workshop", |app| app.change_workshop(true)),
        simulated("drill", |app| {
            app.start_manual_practice();
            step(app);
        }),
        simulated("ready", |app| {
            app.prepare_lesson(Task::Search);
            step(app);
        }),
        simulated("watch", |app| lesson(app, Task::Watch)),
        simulated("follow", |app| lesson(app, Task::Follow)),
        simulated("clip", |app| {
            app.set_demo_video(String::new());
            app.shown = Some((960, 600));
        }),
        simulated("leave", |app| {
            app.open_confirm(
                "Salir",
                "Una línea",
                "Salir",
                false,
                ConfirmAction::ExitInFlight,
            );
        }),
    ];
    cases.extend(challenge::scenes());
    cases
}

#[cfg(test)]
mod tests {
    use super::super::interaction::{isolated_app, key};
    use super::*;
    use cometa_core::demo::demo_snapshot;

    fn ask(app: &mut CometaApp, name: &str, args: Value) {
        command(app, name, &Args::of(args)).unwrap().unwrap();
    }

    #[test]
    fn a_full_screen_can_be_left_without_a_keyboard() {
        let mut app = isolated_app();
        app.fullscreen = true;
        ask(&mut app, "fullscreen", json!({"on": true}));
        assert!(app.fullscreen, "a late press must not undo itself");
        ask(&mut app, "fullscreen", json!({"on": false}));
        assert!(!app.fullscreen);

        app.snapshot = demo_snapshot();
        assert!(app.maybe_flying());
        ask(&mut app, "quit", json!({}));
        let asked = app.confirm.as_ref().map(|ask| &ask.action);
        assert!(matches!(asked, Some(ConfirmAction::ExitInFlight)));
    }

    #[test]
    fn the_map_takes_the_place_of_a_camera_that_is_not_there() {
        let mut app = isolated_app();
        app.snapshot = demo_snapshot();
        for (method, instead) in [("mavlink", true), ("crsf", true), ("wifi", false)] {
            app.snapshot.method = method.into();
            assert_eq!(picture(&mut app)["map"], instead, "{method}");
        }
        app.snapshot.method = "mavlink".into();
        app.video_live = true;
        assert_eq!(picture(&mut app)["map"], false);
        app.video_live = false;
        app.snapshot.osd = None;
        app.tracker.seen = None;
        assert_eq!(picture(&mut app)["map"], false, "nobody knows where it is");
    }

    #[test]
    fn the_horizon_is_the_one_of_the_aircraft_in_the_picture() {
        let mut app = isolated_app();
        app.snapshot = demo_snapshot();
        let hdmi = VideoWorker::new(|_| unreachable!(), 1);
        app.capture_worker = Some(Arc::new(hdmi));
        for (method, drawn) in [("mavlink", true), ("crsf", true), ("wifi", false)] {
            app.snapshot.method = method.into();
            assert_eq!(motion(&mut app)["roll"].is_number(), drawn, "{method}");
        }
    }

    #[test]
    fn a_link_only_offers_what_it_can_do() {
        let mut app = isolated_app();
        app.snapshot = demo_snapshot();
        app.snapshot.fc_mode = Some("Posición fija".into());
        let picture = ["photo", "record", "stream", "vision"];
        for (method, sees, own) in [
            ("wifi", true, &["home", "gimbal", "mode", "force"][..]),
            ("mavlink", false, &["mode", "force"]),
            ("crsf", false, &[]),
        ] {
            app.snapshot.method = method.into();
            let deck = deck(&mut app);
            for part in picture {
                assert_eq!(!deck[part].is_null(), sees, "{method} {part}");
            }
            // The way to give it a picture.
            assert_eq!(!deck["capture"].is_null(), !sees, "{method}");
            for part in ["home", "gimbal", "mode", "force"] {
                assert_eq!(
                    !deck[part].is_null(),
                    own.contains(&part),
                    "{method} {part}"
                );
            }
        }
        app.snapshot.method = "mavlink".into();
        let mode = &deck(&mut app)["mode"];
        assert!(mode["sport"].is_null() && mode["label"] == text("Posición fija"));
    }

    #[test]
    fn a_mavlink_vehicle_lost_in_flight_still_flies_for_the_pilot() {
        let mut app = isolated_app();
        app.snapshot = demo_snapshot();
        let s = &mut app.snapshot;
        s.method = "mavlink".into();
        (s.osd, s.batt, s.link_health) = (None, None, None);
        (s.flew_this_session, s.land_ready) = (true, false);
        s.link_age_s = Some(6.);
        assert!(app.maybe_flying());
        assert_eq!(link(&app).0, "lost");
        let deck = deck(&mut app);
        assert_eq!(deck["main"]["does"], "land");
        assert!(deck["main"]["can"] == true && deck["force"]["can"] == true);
        let flight = flight(&mut app);
        assert!(flight["flying"] == true && !flight["gps"].is_null());
        let warning = alerts(&mut app)["main"].clone();
        assert_eq!(warning["title"], fill("Sin datos desde hace ~ s", &[&6]));
        app.snapshot.stage = Stage::Live;
        let now = Instant::now();
        app.alerts
            .tick(now, &app.snapshot, &app.settings, false, false, false);
        assert!(app.alerts.recent(now).is_some());
        assert!(alerts(&mut app)["second"].is_null(), "the same thing twice");

        let mut low = isolated_app();
        low.snapshot = demo_snapshot();
        low.snapshot.batt.as_mut().unwrap().soc = low.settings.batt_land_soc;
        low.alerts
            .tick(now, &low.snapshot, &low.settings, false, false, false);
        assert_eq!(low.alerts.recent(now), Some("Batería baja"));
        assert!(alerts(&mut low)["second"].is_null(), "the same thing twice");

        app.land();
        let said = app.toasts.back().map(|toast| toast.text.as_str());
        assert!(said.is_some_and(|said| said.starts_with("Sin enlace")));
        // Heard again, on the ground: nothing left to land.
        app.snapshot.flew_this_session = false;
        app.snapshot.link_age_s = Some(0.1);
        assert!(!app.maybe_flying() && !app.can_land());
    }

    #[test]
    fn a_mavlink_takeoff_can_be_called_off_before_the_motors_turn() {
        let mut app = isolated_app();
        app.snapshot = demo_snapshot();
        let s = &mut app.snapshot;
        s.method = "mavlink".into();
        let osd = s.osd.as_mut().unwrap();
        (osd.motor_on, osd.in_air) = (false, false);
        assert!(!app.can_land());
        assert_eq!(deck(&mut app)["main"]["does"], "takeoff");
        (app.snapshot.land_ready, app.snapshot.taking_off) = (true, true);
        assert!(app.can_land() && !app.maybe_flying());
        assert_eq!(deck(&mut app)["main"]["does"], "land");
        assert_eq!(alerts(&mut app)["main"]["title"], t("Despegando"));

        // The motors turn a little longer. Once it lifts, the takeoff has gone well.
        app.snapshot.taking_off = false;
        for (lifted, told) in [(true, 0), (false, 1)] {
            let osd = app.snapshot.osd.as_mut().unwrap();
            (osd.motor_on, osd.in_air) = (true, lifted);
            app.tell_takeoff_called_off(true);
            assert_eq!(app.toasts.len(), told);
        }
        assert_eq!(app.toasts[0].text, "Despegue cancelado");
        // Out of touch it may be climbing.
        app.snapshot.osd = None;
        app.tell_takeoff_called_off(true);
        assert_eq!(app.toasts.len(), 1);
    }

    #[test]
    fn a_reminder_does_not_hide_a_refused_takeoff() {
        let mut app = isolated_app();
        app.snapshot = demo_snapshot();
        let s = &mut app.snapshot;
        s.input_source = cometa_core::settings::InputSource::Keyboard;
        (s.method, s.pad_connected) = ("mavlink".into(), false);
        assert_eq!(
            alerts(&mut app)["main"]["title"],
            t("Vuelas con el teclado")
        );
        app.snapshot.osd.as_mut().unwrap().in_air = false;
        app.snapshot.takeoff_refusal = "El autopiloto no deja despegar".into();
        assert_eq!(
            alerts(&mut app)["main"]["title"],
            text("El autopiloto no deja despegar")
        );
        app.tell_takeoff_called_off(true);
        assert!(app.toasts.is_empty(), "it was not called off");
    }

    #[test]
    fn a_workshop_shows_a_floor_plan_and_measured_performance_without_a_satellite_link() {
        let mut app = isolated_app();
        app.toggle_demo();
        app.settings.hud = true;
        app.change_workshop(true);
        app.shown = Some((960, 600));
        app.fps = 59.9;
        let hud = flight(&mut app);
        assert!(hud["gps"].is_null());
        assert_eq!(hud["link"]["age"], "60 fps");
        assert_eq!(picture(&mut app)["credit"], "");
        assert_eq!(around(&mut app), json!({"wind":null,"zone":null}));
        assert!(deck(&mut app)["home"].is_null());
        assert!(app.return_block().is_some());
        let map = crate::minimap::sketch(&mut app);
        assert!(map["ground"].is_null());
        assert_eq!(map["workshop"]["height"], 120);
        assert_eq!(map["workshop"]["blocked"], json!([]));
        assert!(map["workshop"]["solid"]
            .as_str()
            .unwrap()
            .contains("M-158 -768"));
        let args = Args::of(json!({}));
        command(&mut app, "sim.pause", &args).unwrap();
        assert!(app.demo_paused);
        command(&mut app, "sim.resume", &args).unwrap();
        assert!(!app.demo_paused);
        app.change_workshop(false);
        assert!(deck(&mut app)["home"].is_object());
        assert!(!flight(&mut app)["gps"].is_null());
        assert!(crate::minimap::sketch(&mut app).get("workshop").is_none());
        app.toggle_demo();
        command(&mut app, "sim.pause", &args).unwrap();
        assert!(!app.demo_paused && app.demo.is_none());
    }

    #[test]
    fn the_manual_trainer_explains_the_selected_throttle_axis_and_has_no_gps() {
        let mut app = isolated_app();
        app.toggle_demo();
        app.set_demo_profile(cometa_core::demo_sim::SimProfile::MeteorElrs);
        assert!(flight(&mut app)["gps"].is_null());
        assert!(deck(&mut app)["home"].is_null());
        assert!(app.return_block().is_some());
        assert_eq!(how_to_fly(&app).unwrap().0, t("T inicia los motores"));
        assert!(app.sim_command(SimCommand::Takeoff));
        for (mode, invert, hint) in [
            (2, false, "Mantén W para subir el gas"),
            (1, false, "Mantén ↑ para subir el gas"),
            (1, true, "Mantén ↓ para subir el gas"),
            (2, true, "Mantén S para subir el gas"),
        ] {
            app.settings.mode = mode;
            app.settings.invert_throttle = invert;
            assert_eq!(how_to_fly(&app).unwrap().0, t(hint));
        }
        app.toggle_demo();
        assert!(how_to_fly(&app).is_none());
    }

    #[test]
    fn the_camera_ruler_marks_where_the_simulated_camera_is_heading() {
        let mut app = isolated_app();
        app.toggle_demo();
        let gimbal = app.demo.as_ref().unwrap().sim.gimbal_target();
        assert_ne!(gimbal, app.gimbal_target);
        assert_eq!(deck(&mut app)["gimbal"]["target"], gimbal.round());
    }

    #[test]
    fn the_keys_of_the_simulator_are_told_in_the_cockpit_and_not_over_a_page() {
        let mut app = isolated_app();
        app.toggle_demo();
        assert!(how_to_fly(&app).is_some());
        app.map_studio.open = true;
        assert!(how_to_fly(&app).is_none());
        app.show_cockpit();
        let (keys, _) = how_to_fly(&app).unwrap();
        assert_eq!(keys, t("Flechas para moverte · W/S altura · A/D giro"));
        app.settings.mode = 1;
        assert_ne!(how_to_fly(&app).unwrap().0, keys);
        app.settings.mode = 2;
        // In the viewer Esc leaves it before it pauses anything.
        app.immersive = true;
        assert_eq!(how_to_fly(&app), Some((keys, "")));
        app.immersive = false;
        // Still there for the first seconds of flight, when they are looked for.
        let cfg = DemoState::sim_config(&Default::default());
        let forward = cometa_core::demo_sim::SimInput::from_axes([0., 0.3, 0., 0.], 0.);
        let mut fly = |s: u32| {
            let sim = &mut app.demo.as_mut().unwrap().sim;
            for _ in 0..s * 100 {
                sim.step(0.01, &forward, &cfg);
            }
            how_to_fly(&app).map(|(title, _)| title)
        };
        assert_eq!(fly(2), Some(keys));
        assert_eq!(fly(7), None);
    }

    #[test]
    fn the_simulator_takes_off_with_the_keyboard_without_asking() {
        let mut app = isolated_app();
        app.settings.input_source = InputSource::Keyboard;
        app.toggle_demo();
        app.restart_demo(true);
        app.snapshot.input_source = InputSource::Keyboard;
        assert!(format::manual_keyboard(&app.snapshot));
        app.takeoff();
        assert!(app.confirm.is_none());
        assert!(app.demo.as_ref().unwrap().sim.airborne());
    }

    #[test]
    fn a_crash_during_a_guided_manoeuvre_still_says_how_to_go_on() {
        use cometa_core::demo_sim::SimInput;
        let mut app = isolated_app();
        app.toggle_demo();
        app.prepare_lesson(cometa_core::demo_guide::Task::Follow);
        assert!(app.lesson_visible());
        app.settings.input_source = InputSource::Gamepad;
        app.pad_reading = Some(cometa_core::sticks::GamepadReading {
            lx: 0.,
            ly: 0.,
            rx: 0.,
            ry: 0.,
            lt: 0.,
            rt: 0.,
            buttons: 0,
            packet: 0,
            slot: None,
        });
        assert!(how_to_fly(&app).is_none());
        // Drop below the leaves, then fly straight at the wood of the big oak.
        let cfg = DemoState::sim_config(&Default::default());
        let sim = &mut app.demo.as_mut().unwrap().sim;
        sim.set_wind(false);
        sim.reset_at_home(false, false);
        for _ in 0..250 {
            let down = (0.85 - sim.pose().up).clamp(-0.6, 0.6);
            sim.step(0.01, &SimInput::from_axes([0., 0., down, 0.], 0.), &cfg);
        }
        let [e, n] = [-8.0_f64, 9.0];
        let bearing = e.atan2(n) - sim.pose().yaw.to_radians();
        let ahead = SimInput::from_axes([bearing.sin(), bearing.cos(), 0., 0.], 0.);
        for _ in 0..600 {
            sim.step(0.01, &ahead, &cfg);
        }
        assert!(sim.crashed());
        assert_eq!(how_to_fly(&app).unwrap().0, t("A vuelve al claro"));
        // The keyboard has its own way back.
        app.settings.input_source = InputSource::Keyboard;
        assert_eq!(how_to_fly(&app).unwrap().0, t("Intro vuelve al claro"));
        app.keys.focused = true;
        key(&mut app, Key::Enter);
        assert!(!app.demo.as_ref().unwrap().sim.crashed());
    }
}
