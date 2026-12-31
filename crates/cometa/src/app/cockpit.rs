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
use cometa_core::drivers::crsf::Balance;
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
    pub(super) fn at_home(&self) -> bool {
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

    pub(crate) fn stop_covered_lesson(&mut self) {
        if (self.guiding() || self.prepared_lesson()) && self.covered() {
            self.stop_lesson(LessonEnd::Stopped);
        }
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
        "legion_space": pad::space_hint(app),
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
    // The worst of the two decides the colour. The alarm keeps the board's percentage.
    let fuel = app.fuel().map(|(left, _)| left);
    let worst = percent.into_iter().chain(fuel).min();
    let level = match (by_volts, b.voltage_mv, battery_state(worst)) {
        (true, 1..=3300, _) | (_, _, "crit") => Tone::Danger,
        (true, 3301..=3450, _) | (_, _, "warn") => Tone::Warn,
        (_, _, "ok") => Tone::Ok,
        _ => Tone::Quiet,
    };
    let volts = (b.voltage_mv > 0).then(|| f64::from(b.voltage_mv) / 1000.);
    json!({"percent": fuel.or(percent), "volts": volts, "tone": tone(level), "stale": false,
           "byVolts": by_volts, "estimated": fuel.is_some()})
}

// This instrument reads the FC even if the primary picture comes from a grabber.
// GPS, battery and link traffic must never bring old angles back to life.
fn fresh_angles(s: &Snapshot) -> Option<[f64; 2]> {
    let o = s.osd.as_ref()?;
    (s.stage == Stage::Live
        && s.link_health.is_some()
        && s.osd_age_s.is_some_and(|age| (0.0..=0.4).contains(&age))
        && o.roll.is_finite()
        && o.pitch.is_finite())
    .then_some([o.roll, o.pitch])
}

fn level_instrument(s: &Snapshot) -> Value {
    let angles = fresh_angles(s);
    let angle_mode = s
        .betaflight_mode()
        .is_some_and(|m| matches!(m.name, "STAB" | "ANGL") && m.armed().is_some());
    let state = if angles.is_none() {
        "Sin actitud reciente"
    } else if !angle_mode {
        "ANGLE sin confirmar"
    } else if s.dry {
        s.crsf_level
            .map_or("ANGLE · Control inactivo", |level| level.message())
    } else {
        match s.crsf_monitor.balance {
            Balance::Inactive => "ANGLE · Control inactivo",
            Balance::Steering => "ANGLE · Mando fuera del centro",
            Balance::Measuring => "ANGLE · Midiendo con el mando centrado",
            Balance::Level => "ANGLE · Dentro de 1°",
            _ => "ANGLE · Inclinación persistente",
        }
    };
    let warn = angles.is_none()
        || !angle_mode
        || s.crsf_monitor.balance.warning().is_some()
        || s.crsf_level
            .is_some_and(|level| s.dry && level.block().is_some());
    json!({"angles":angles,"state":t(state),"warn":warn})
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
        "sim"
            if app
                .demo
                .as_ref()
                .is_some_and(|d| d.sim.meteor_stick_percent().is_some()) =>
        {
            &["throttle", "height", "climb", "speed"]
        }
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
        "airborne": match source {
            "elrs" => app.armed_s(),
            _ => s.flight_time_s.filter(|_| !clip),
        }
        .map(|s| s as u64),
        "battery": battery(app),
        "power": app.power_instrument(source),
        "gps": gps,
        "heightLabel": if over_takeoff && source != "elrs" { t("Altura") } else { t("Altitud") },
        "readings": readings,
        "level": (source=="elrs").then(||level_instrument(s)),
        "motion": app.visual_instrument(source),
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
        "throttle": figure(app.demo.as_ref().and_then(|d| d.sim.meteor_stick_percent()).or_else(|| throttle(app))),
    })
}

fn sim_brake_available(app: &CometaApp) -> bool {
    !app.covered()
        && app.keys.focused
        && !app.dry
        && !app.sticks_hold
        && !app.pad_hold_frame
        && app.bench.is_none()
        && app.controller.shared.is_none()
        && app.scene_ready()
        && (app.settings.input_source == InputSource::Keyboard
            || (app.pad_reading.is_some() && !app.pad_mute))
        && app
            .demo
            .as_ref()
            .is_some_and(|d| d.free_brake_profile() && !d.frozen && !d.snapshot.dry)
}

fn sim_brake(app: &CometaApp) -> Option<Value> {
    let d = app
        .demo
        .as_ref()
        .filter(|d| d.free_brake_profile() && d.sim.airborne() && !d.sim.crashed())?;
    let on = d.sim.braking();
    let can = on || (sim_brake_available(app) && d.sim.can_brake());
    let why = if can {
        "El gas sigue en tus manos. Mover la palanca de dirección cancela el freno."
    } else {
        "Solo en vuelo libre. Centra el alabeo y el cabeceo mientras el dron se desplaza."
    };
    Some(act_with(
        if on {
            t("Soltar freno")
        } else {
            t("Frenar en SIM")
        },
        can,
        Some(t(why).into()),
        json!({"on":on,"speed":(d.sim.horizontal_speed()*100.).round()/100.}),
    ))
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
        "brake": sim_brake(app),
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
    if !pending && s.dry && app.inspection_needed() {
        let ready = cometa_core::drivers::crsf::inspection_ready(s, Instant::now());
        return act_with(
            t("Revisar motores"),
            ready,
            (!ready).then(|| t("Espera el desarmado y consumo bajo").into()),
            json!({"on":false,"review":true}),
        );
    }
    let label = if pending {
        t("Sin confirmar")
    } else if s.dry {
        t("Activar control")
    } else {
        t("Desarmar")
    };
    let why = if s.dry {
        app.elrs_enable_block().map(text)
    } else {
        Some("LB + RB, 0,3 s".into())
    };
    act_with(label, !s.dry || why.is_none(), why, json!({"on": !s.dry}))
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

// A successful write at the exact CRSF floor says nothing about motor
// speed. Trust only a current, independent FC report for the armed state.
fn minimum_notice(app: &CometaApp) -> Option<Value> {
    let s = &app.snapshot;
    if source(app) != "elrs"
        || s.stage != Stage::Live
        || s.dry
        || s.link_health.is_none()
        || s.crsf_gas.awaiting_disarm
        || s.crsf_gas.holding_cut
        || s.fc_armed() != Some(true)
    {
        return None;
    }
    if s.last_sticks[2] != cometa_core::crsf::axis_to_channel(-1.) {
        let now = Instant::now();
        return (s.crsf_gas.enabled
            && s.crsf_power.steep(now)
            && fresh_angles(s).is_some()
            && s.betaflight_mode().is_some_and(|m| m.can_start(true)))
        .then(|| {
            notice(
                if s.crsf_power.tilt_load(now) {
                    t("Consumo alto · Inclinación fuerte")
                } else {
                    t("Inclinación fuerte · Dron armado")
                },
                if app.full_travel_descent() {
                    t("Si está atrapado, LB + RB 0,3 s para desarmar. En vuelo caería.")
                } else {
                    t("Si está atrapado, desarma. En vuelo, el dron caería.")
                },
                Tone::Danger,
            )
        });
    }
    if !s.crsf_gas.confirmed {
        return None;
    }
    if s.crsf_power.high(Instant::now()) {
        return Some(notice(
            t("Consumo alto con gas mínimo"),
            t("En tierra, desarma. En vuelo, el dron caería."),
            Tone::Danger,
        ));
    }
    let tilted = fresh_angles(s).is_some_and(|[roll, pitch]| roll.abs().max(pitch.abs()) >= 30.);
    Some(notice(
        t("Gas mínimo · Dron armado"),
        if tilted {
            t("Inclinación fuerte. Las hélices pueden girar.")
        } else {
            t("Las hélices pueden girar.")
        },
        if tilted { Tone::Danger } else { Tone::Warn },
    ))
}

fn level_notice(app: &CometaApp) -> Option<Value> {
    let s = &app.snapshot;
    if source(app) != "elrs"
        || s.stage != Stage::Live
        || s.link_health.is_none()
        || s.dry
        || !s.crsf_gas.confirmed
        || !s.crsf_gas.enabled
        || s.crsf_gas.holding_cut
        || !s.betaflight_mode().is_some_and(|m| m.can_start(true))
    {
        return None;
    }
    if let Some(title) = s
        .crsf_monitor
        .balance
        .warning()
        .filter(|_| fresh_angles(s).is_some())
    {
        return Some(notice(t(title), "", Tone::Warn));
    }
    let Some(pulse) = s.crsf_monitor.pulse else {
        return app.visual_warning().map(|message| {
            notice(
                t(message),
                t("Movimiento visual · Sin corrección automática"),
                Tone::Info,
            )
        });
    };
    let title = if pulse.peak < 0 {
        t("Orden breve a la izquierda")
    } else {
        t("Orden breve a la derecha")
    };
    Some(notice(
        title,
        &fill("~ ms de alabeo", &[&pulse.millis]),
        Tone::Info,
    ))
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
    } else if let Some(minimum) = minimum_notice(app).filter(|_| !quiet && control.is_none()) {
        minimum
    } else if let Some(hot) = app.temperature_notice(now) {
        hot
    } else if !quiet && app.p1_offline(now) {
        notice(
            t("P1 · Unidad aérea desconectada"),
            t("El receptor indica que no hay señal de vídeo."),
            Tone::Danger,
        )
    } else if !quiet && app.repeated_hdmi(now) {
        notice(
            t("Imagen sin cambios"),
            t("Comprueba la señal de vídeo. La imagen podría estar congelada."),
            Tone::Warn,
        )
    } else if let Some(cue) = app.alerts.recent(now).filter(|cue| !quiet && !told(cue)) {
        notice(t(cue), "", Tone::Info)
    } else if app.demo.as_ref().is_some_and(|d| d.sim.braking()) && !app.covered() {
        notice(t("Frenando · Solo simulador"), "", Tone::Info)
    } else if let Some((title, detail)) = how_to_fly(app) {
        notice(title, detail, Tone::Info)
    } else if !quiet && main.is_null() {
        level_notice(app).unwrap_or(Value::Null)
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

/// Free flight and the manual workshop exercise share the same control hints.
pub(super) fn manual_launch_hint(
    app: &CometaApp,
    demo: &DemoState,
    pad: bool,
) -> Option<(&'static str, &'static str)> {
    // In the manual trainer T/Y only starts the motors. Tell the pilot
    // which axis actually adds power until the skids leave the ground.
    if demo.sim.meteor_throttle().is_some() {
        if !demo.sim.airborne() {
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
    None
}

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
    if let Some(hint) = manual_launch_hint(app, demo, pad) {
        return Some(hint);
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
        "credit": if ground && app.demo_site==Landscape::Encinar { cometa_core::demo_world::SCENE_CREDIT } else { "" },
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
    let mut practice = json!({
        "paused": app.demo_paused,
        "clip": clip,
        "scene": if demo.sim.workshop() { t("Taller") } else { demo.sim.world().landscape().name() },
        "workshop": demo.sim.workshop(),
        "observer": app.observer_view(),
        "challenge": challenge::practice(app),
        "lesson": app.lesson_view(),
        "drill": app.drill_view(),
        "crashed": !app.demo_paused && demo.fpv.is_some() && demo.sim.crashed(),
    });
    if let Some(h) = demo
        .sim
        .hover_reading()
        .filter(|_| demo.free_brake_profile())
    {
        // Keep sub-tenth changes from rounding up to a completed five seconds.
        let seconds = |value: f64| (value * 10. + 1e-8).floor() / 10.;
        let rounded = |v: f64| (v * 100.).round() / 100.;
        practice["hover"] = json!({
            "bias":h.bias, "offset":h.offset.map(rounded), "velocity":h.velocity.map(rounded),
            "heightError":rounded(h.height_error), "running":h.running, "landed":h.landed,
            "streak":seconds(h.streak), "best":seconds(h.best),
            "gas":rounded(h.gas), "rpm": h.rpm,
            "rewind":demo.hover_history.seconds(),
            "canCompare":demo.sim.hover_active() && !demo.sim.braking(),
        });
    }
    if let Some(crossing) = challenge::crossing(app) {
        practice["crossing"] = crossing;
    }
    practice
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
        "inspect" => app.ask_inspection(),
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
        "sim.flow" if demo.free_brake_profile() => {
            let on = args.bool("on")?;
            if demo.visual_open != on
                && (!on
                    || (!app.covered()
                        && app.bench.is_none()
                        && !demo.observer
                        && app.controller.shared.is_none()))
            {
                if let Some(d) = &mut app.demo {
                    d.visual_open = on;
                    d.visual_brake = false;
                }
                app.visual.clear();
            }
        }
        "sim.flowBrake" if demo.free_brake_profile() && demo.visual_open => {
            let on = args.bool("on")?;
            if !on
                || (sim_brake_available(app)
                    && !demo.sim.braking()
                    && demo.sim.airborne()
                    && !demo.sim.in_contact()
                    && !demo.sim.automatic_landing()
                    && !demo.sim.crashed())
            {
                if let Some(d) = &mut app.demo {
                    if d.visual_brake != on {
                        d.visual_brake = on;
                        app.visual.clear();
                    }
                }
            } else {
                app.toast("Solo en vuelo libre. Centra el alabeo y el cabeceo mientras el dron se desplaza.", Tone::Info);
            }
        }
        "sim.brake" => {
            let on = args.bool("on")?;
            if let Some(d) = &mut app.demo {
                d.visual_brake = false;
            }
            if !on {
                if let Some(d) = &mut app.demo {
                    d.sim.cancel_brake();
                }
            } else if app.demo.as_ref().is_some_and(|d| !d.sim.braking())
                && sim_brake_available(app)
            {
                if let Some(d) = &mut app.demo {
                    if !d.sim.request_brake() {
                        app.toast("Solo en vuelo libre. Centra el alabeo y el cabeceo mientras el dron se desplaza.", Tone::Info);
                    }
                }
            }
        }
        "sim.pause" if demo.fpv.is_some() && !app.covered() => {
            if let Some(d) = &mut app.demo {
                d.sim.cancel_brake();
                d.visual_brake = false;
            }
            app.visual.clear();
            app.demo_paused = true;
            app.sticks_hold = true;
        }
        "sim.observer" => app.set_observer_view(args.bool("on")?),
        "sim.resume" => app.resume_demo(),
        "sim.restart" => app.restart_demo(false),
        "sim.landed" => app.restart_demo(true),
        "sim.clearing" => app.return_to_clearing(),
        "sim.hoverCompare" | "sim.driftCompare"
            if app.demo_paused && demo.free_brake_profile() && app.bench.is_none() =>
        {
            return Ok(Some(hover::compare(
                &demo.sim,
                &DemoState::sim_config(&app.settings),
                name == "sim.driftCompare",
            )));
        }
        "sim.hoverBack" => app.rewind_hover(),
        "sim.hoverEnd" if demo.free_brake_profile() && demo.sim.hover_reading().is_some() => {
            if let Some(d) = app.demo.as_mut() {
                d.sim.end_hover();
                d.hover_history = Default::default();
            }
        }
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
fn step(app: &mut CometaApp) {
    app.shown = Some((960, 600));
    app.note_frame(960, 600, Instant::now());
    let now = app.demo.as_ref().unwrap().sim_at + Duration::from_millis(50);
    app.tick_demo_at(now);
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
    use super::super::interaction::{demo_app, isolated_app, key};
    use super::*;
    use crate::bridge::ask;
    use cometa_core::demo::demo_snapshot;
    use cometa_core::demo_guide::Task;

    #[test]
    fn opening_and_closing_a_page_between_ticks_interrupts_the_lesson() {
        let (mut app, _) = demo_app("cockpit-brief-page");
        for (open, args, close) in [
            ("menu", json!({}), "menu"),
            ("page", json!({"to": "maps"}), "page"),
            ("page", json!({"to": "settings"}), "page"),
            ("pilot.vision", json!({}), "page"),
        ] {
            for running in [false, true] {
                app.prepare_lesson(Task::Watch);
                step(&mut app);
                assert!(app.prepared_lesson());
                if running {
                    ask(&mut app, "lesson.start", json!({}));
                    step(&mut app);
                    assert!(app.guiding());
                }
                ask(&mut app, open, args.clone());
                assert!(app.page_open());
                assert!(
                    !app.prepared_lesson() && !app.guiding(),
                    "{open} {args} running={running}"
                );
                ask(&mut app, close, json!({}));
                assert!(!app.page_open());
                step(&mut app);
                assert!(!app.prepared_lesson() && !app.guiding());
            }
        }
    }

    #[test]
    fn pause_between_ticks_cancels_a_prepared_lesson() {
        let (mut app, _) = demo_app("cockpit-pause-ready");
        app.prepare_lesson(Task::Watch);
        step(&mut app);
        assert!(app.prepared_lesson());
        ask(&mut app, "sim.pause", json!({}));
        assert!(app.demo_paused && !app.prepared_lesson());
        ask(&mut app, "sim.resume", json!({}));
        step(&mut app);
        ask(&mut app, "lesson.start", json!({}));
        assert!(!app.prepared_lesson() && !app.guiding() && !app.has_lesson());
    }

    #[test]
    fn pause_between_ticks_ends_a_running_lesson_and_preserves_its_recording() {
        let (mut app, _) = demo_app("cockpit-pause-running");
        app.prepare_lesson(Task::Follow);
        step(&mut app);
        ask(&mut app, "lesson.start", json!({}));
        step(&mut app);
        assert!(app.guiding());
        let recording = |app: &CometaApp| {
            let guide = app.demo.as_ref().unwrap().lesson.guide().unwrap();
            (guide.elapsed(), guide.samples().len(), guide.end())
        };
        let (elapsed, samples, _) = recording(&app);
        ask(&mut app, "sim.pause", json!({}));
        assert!(app.demo_paused && !app.guiding());
        ask(&mut app, "sim.resume", json!({}));
        step(&mut app);
        assert!(!app.demo_paused && !app.guiding() && app.has_lesson());
        assert_eq!(
            recording(&app),
            (elapsed, samples, Some(LessonEnd::Stopped))
        );
    }

    #[test]
    fn inspection_only_replaces_the_arm_button_after_disarm() {
        let mut app = isolated_app();
        app.snapshot = demo_snapshot();
        app.snapshot.method = "crsf".into();
        app.snapshot.fc_mode = Some("ANGL*".into());
        app.batteries.inspect_elrs = true;
        app.snapshot.dry = true;
        let action = elrs_arm(&app);
        assert_eq!(action["review"], true);
        app.ask_inspection();
        assert!(app.confirm.is_none());
        app.snapshot.dry = false;
        assert_ne!(elrs_arm(&app)["review"], true);
        app.snapshot.dry = true;
        app.snapshot.crsf_gas.awaiting_disarm = true;
        assert_ne!(elrs_arm(&app)["review"], true);
    }

    #[test]
    fn minimum_is_not_disarm_even_if_the_motors_have_no_telemetry() {
        use cometa_core::link_health::LinkHealth;
        let mut app = isolated_app();
        app.menu_open = false;
        app.snapshot = demo_snapshot();
        let s = &mut app.snapshot;
        s.method = "crsf".into();
        s.dry = false;
        s.fc_mode = Some("STAB".into());
        s.link_health = Some(LinkHealth::evaluate(
            Some(0.1),
            None,
            None,
            0,
            0,
            0,
            0,
            0,
            None,
            None,
        ));
        s.crsf_gas.confirmed = true;
        s.last_sticks[2] = cometa_core::crsf::axis_to_channel(-1.);
        s.osd = None;
        assert_eq!(
            alerts(&mut app)["second"]["title"],
            t("Gas mínimo · Dron armado")
        );
        let s = &mut app.snapshot;
        s.crsf_gas.enabled = true;
        s.osd = demo_snapshot().osd;
        s.osd.as_mut().unwrap().roll = -51.;
        s.osd_age_s = Some(0.09);
        assert_eq!(
            minimum_notice(&app).unwrap()["detail"],
            t("Inclinación fuerte. Las hélices pueden girar.")
        );
        app.snapshot.osd_age_s = Some(0.41);
        assert_eq!(
            minimum_notice(&app).unwrap()["detail"],
            t("Las hélices pueden girar.")
        );
        app.snapshot.last_sticks[2] += 1;
        assert_eq!(app.snapshot.crsf_gas.percent, 0);
        assert!(minimum_notice(&app).is_none());
        app.snapshot.last_sticks[2] -= 1;
        app.snapshot.crsf_gas.holding_cut = true;
        assert!(minimum_notice(&app).is_none());
        app.snapshot.crsf_gas.holding_cut = false;
        app.snapshot.crsf_gas.awaiting_disarm = true;
        assert!(minimum_notice(&app).is_none());
        app.snapshot.crsf_gas.awaiting_disarm = false;
        for mode in [Some("STAB*"), Some("STAB!"), None] {
            app.snapshot.fc_mode = mode.map(str::to_owned);
            assert!(minimum_notice(&app).is_none());
        }
        app.snapshot.fc_mode = Some("STAB".into());
        app.snapshot.link_health = None;
        assert!(minimum_notice(&app).is_none());
    }

    #[test]
    fn elrs_level_is_an_observation_and_yields_to_control_alerts() {
        use cometa_core::drivers::crsf::RollPulse;
        use cometa_core::link_health::LinkHealth;
        let mut app = isolated_app();
        app.menu_open = false;
        app.snapshot = demo_snapshot();
        let s = &mut app.snapshot;
        s.method = "crsf".into();
        s.dry = false;
        s.fc_mode = Some("STAB".into());
        s.link_health = Some(LinkHealth::evaluate(
            Some(0.1),
            None,
            None,
            0,
            0,
            0,
            0,
            0,
            None,
            None,
        ));
        s.crsf_gas.confirmed = true;
        s.crsf_gas.enabled = true;
        s.osd_age_s = Some(0.1);
        let o = s.osd.as_mut().unwrap();
        o.motor_on = false;
        o.sats = 0;
        o.roll = -2.2;
        s.crsf_monitor.balance = Balance::Left;
        let a = alerts(&mut app);
        assert_eq!(
            a["second"]["title"],
            t("Mando centrado · Inclinación a la izquierda"),
            "{a}"
        );
        assert_eq!(flight(&mut app)["level"]["angles"][0], -2.2);
        assert!(deck(&mut app)["brake"].is_null());
        for action in ["sim.flow", "sim.flowBrake"] {
            assert!(command(&mut app, action, &Args::of(json!({"on":true})))
                .unwrap()
                .is_none());
        }
        assert_eq!(flight(&mut app)["motion"]["autoBrake"], false);
        assert!(flight(&mut app)["motion"]["truth"].is_null());
        assert!(
            command(&mut app, "sim.brake", &Args::of(json!({"on":true})))
                .unwrap()
                .is_none()
        );
        assert!(app.snapshot.crsf_gas.enabled);
        app.snapshot.osd_age_s = Some(0.41);
        assert!(flight(&mut app)["level"]["angles"].is_null());
        assert!(level_notice(&app).is_none());
        app.snapshot.crsf_monitor.pulse = Some(RollPulse {
            peak: -320,
            millis: 130,
        });
        let pulse = level_notice(&app).unwrap();
        assert_eq!(pulse["title"], t("Orden breve a la izquierda"));
        assert!(pulse["detail"].as_str().unwrap().contains("130"));
        app.snapshot.takeoff_refusal = "Link".into();
        assert!(alerts(&mut app)["second"].is_null());
        app.snapshot.fc_mode = Some("ACRO".into());
        assert!(level_notice(&app).is_none());
        app.snapshot.fc_mode = Some("STAB".into());
        app.snapshot.link_health = None;
        assert!(level_notice(&app).is_none());
    }

    #[test]
    fn hover_instruments_are_local_and_can_be_closed_without_resetting() {
        let mut app = isolated_app();
        assert!(practice(&mut app).is_null());
        app.toggle_demo();
        app.set_demo_profile(cometa_core::demo_sim::SimProfile::MeteorElrs);
        app.restart_demo(false);
        assert!(practice(&mut app)["hover"].is_null());
        app.demo.as_mut().unwrap().sim.start_hover(8, 0);
        let sample = practice(&mut app)["hover"].clone();
        assert_eq!(sample["bias"], json!([0.8, 0.]));
        assert_eq!(sample["running"], false);
        assert_eq!(sample["rpm"].as_array().unwrap().len(), 4);
        assert_eq!(sample["heightError"], 0.);
        let level = motion(&mut app)["throttle"].clone();
        command(&mut app, "sim.hoverEnd", &Args::of(json!({}))).unwrap();
        assert!(practice(&mut app)["hover"].is_null());
        assert_eq!(motion(&mut app)["throttle"], level);
        assert!(app.demo.as_ref().unwrap().sim.airborne());
    }

    #[test]
    fn hover_comparison_and_rewind_require_a_paused_exercise() {
        use cometa_core::demo_sim::{SimInput, SimProfile};
        let mut app = isolated_app();
        let args = Args::of(json!({}));
        assert!(command(&mut app, "sim.hoverCompare", &args)
            .unwrap()
            .is_none());
        app.toggle_demo();
        app.set_demo_profile(SimProfile::MeteorElrs);
        app.restart_demo(false);
        let cfg = DemoState::sim_config(&app.settings);
        let d = app.demo.as_mut().unwrap();
        d.sim.set_wind(false);
        d.sim.start_hover(8, -4);
        d.sim.wake(&SimInput::from_axes([0., 0., 0.1, 0.], 0.));
        for _ in 0..120 {
            d.hover_history.remember(&d.sim);
            d.sim.step(0.01, &SimInput::neutral(), &cfg);
        }
        app.demo_paused = false;
        assert!(command(&mut app, "sim.driftCompare", &args)
            .unwrap()
            .is_none());
        assert!(command(&mut app, "sim.hoverCompare", &args)
            .unwrap()
            .is_none());
        command(&mut app, "sim.hoverBack", &args).unwrap();
        assert_eq!(practice(&mut app)["hover"]["rewind"], 1.2);
        app.demo_paused = true;
        let drift = command(&mut app, "sim.driftCompare", &args)
            .unwrap()
            .unwrap();
        assert_eq!(drift[2]["branches"].as_array().unwrap().len(), 3);
        let branches = command(&mut app, "sim.hoverCompare", &args)
            .unwrap()
            .unwrap();
        assert_eq!(branches.as_array().unwrap().len(), 3);
        assert_eq!(branches[0]["ticks"], 20);
        assert_eq!(branches[0]["branches"].as_array().unwrap().len(), 3);
        command(&mut app, "sim.hoverBack", &args).unwrap();
        assert!(app.demo_paused && app.sticks_hold);
        assert_eq!(practice(&mut app)["hover"]["rewind"], 0.);
    }

    #[test]
    fn the_simulator_brake_requires_free_practice_and_cancels_on_pause() {
        use cometa_core::demo_sim::{SimInput, SimProfile};
        let mut app = isolated_app();
        app.toggle_demo();
        app.set_demo_profile(SimProfile::WhoopAngle);
        app.settings.input_source = InputSource::Keyboard;
        app.keys.focused = true;
        app.sticks_hold = false;
        app.pad_hold_frame = false;
        app.dry = false;
        app.menu_open = false;
        app.demo_paused = false;
        let cfg = DemoState::sim_config(&app.settings);
        let d = app.demo.as_mut().unwrap();
        d.frozen = false;
        d.snapshot.dry = false;
        d.sim.reset_free_flight(false, false);
        d.sim.set_wind(false);
        for _ in 0..30 {
            d.sim
                .step(0.01, &SimInput::from_axes([0.6, 0., 0., 0.], 0.), &cfg);
        }
        d.sim.step(0.01, &SimInput::neutral(), &cfg);
        assert!(d.sim.can_brake());
        app.keys.focused = false;
        ask(&mut app, "sim.brake", json!({"on":true}));
        assert!(!app.demo.as_ref().unwrap().sim.braking());
        app.keys.focused = true;
        assert!(sim_brake_available(&app));
        use cometa_core::visual_watch::Side;
        assert_eq!(flight(&mut app)["motion"]["on"], false);
        ask(&mut app, "sim.flow", json!({"on":true}));
        assert!(app.need_gpu_readback());
        assert_eq!(flight(&mut app)["motion"]["autoBrake"], false);
        ask(&mut app, "sim.flowBrake", json!({"on":true}));
        assert_eq!(flight(&mut app)["motion"]["autoBrake"], true);
        let d = app.demo.as_mut().unwrap();
        assert!(d.sim.lateral_ground_speed() > 0.15);
        d.visual_centered = false;
        d.try_visual_brake(Side::Right);
        assert!(!d.sim.braking(), "manual input");
        d.visual_centered = true;
        d.try_visual_brake(Side::Left);
        assert!(!d.sim.braking(), "wrong side");
        d.try_visual_brake(Side::Right);
        assert!(d.sim.braking() && !d.visual_brake);
        ask(&mut app, "sim.brake", json!({"on":false}));
        assert!(!app.demo.as_ref().unwrap().sim.braking());
        ask(&mut app, "sim.flowBrake", json!({"on":true}));
        ask(&mut app, "sim.flow", json!({"on":false}));
        assert_eq!(flight(&mut app)["motion"]["autoBrake"], false);
        ask(&mut app, "sim.brake", json!({"on":true}));
        assert_eq!(deck(&mut app)["brake"]["on"], true);
        ask(&mut app, "sim.pause", json!({}));
        assert!(!app.demo.as_ref().unwrap().sim.braking());
        ask(&mut app, "sim.brake", json!({"on":true}));
        assert!(!app.demo.as_ref().unwrap().sim.braking());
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
    fn the_scene_credit_follows_the_outdoor_camera() {
        let mut app = isolated_app();
        assert_eq!(picture(&mut app)["credit"], "");
        app.toggle_demo();
        app.shown = Some((640, 400));
        assert_eq!(
            picture(&mut app)["credit"],
            cometa_core::demo_world::SCENE_CREDIT
        );
        app.change_workshop(true);
        app.shown = Some((640, 400));
        assert_eq!(picture(&mut app)["credit"], "");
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
        assert_eq!(
            flight(&mut app)["readings"],
            json!(["throttle", "height", "climb", "speed"])
        );
        assert_eq!(motion(&mut app)["throttle"], 0.);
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
