//! The connection page: which aircraft, how to reach it and how it is going.
//!
//! A press authorizes only the devices named on the page. Looking for them,
//! changing family and repainting never open a port.
use super::cockpit::{link, notice, split};
use super::*;
use crate::bridge::{act, slice, tone, Answer, Args, Zone, DONE};
use crate::devices::{capture_choice, radio_choice, DevicePicker, DeviceScan};
use crate::i18n::text;
use cometa_core::bench::Phase;
use cometa_core::crsf::{BAUD_ALT, BAUD_DEFAULT};
use cometa_core::demo_sim::SimProfile;
use cometa_core::drivers::{capture, crsf, mavlink};
use serde_json::{json, Value};

pub(crate) const ZONE: Zone = Zone {
    open: |_| {},
    slices: &[slice("connect", 200, connect)],
    command,
    #[cfg(test)]
    scenes,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Family {
    Neo,
    Fpv,
    Bench,
    Mav,
    Sim,
}

/// Each family, its name on the page and the one kept in `connect_brand`.
const FAMILIES: [(Family, &str, &str); 5] = [
    (Family::Neo, "neo", "dji"),
    (Family::Fpv, "fpv", "betafpv"),
    (Family::Bench, "usb", "betaflight"),
    (Family::Mav, "mav", "mavlink"),
    (Family::Sim, "sim", "sim"),
];

const CRAFTS: [(SimProfile, &str); 4] = [
    (SimProfile::Assisted, "neo"),
    (SimProfile::MeteorElrs, "gas"),
    (SimProfile::WhoopAngle, "angle"),
    (SimProfile::WhoopAcro, "acro"),
];

impl Family {
    fn id(self) -> &'static str {
        FAMILIES.iter().find(|(one, ..)| *one == self).unwrap().1
    }

    fn brand(self) -> &'static str {
        FAMILIES.iter().find(|(one, ..)| *one == self).unwrap().2
    }

    fn of(kind: &ConnectKind) -> Self {
        match kind {
            ConnectKind::Crsf { .. } => Self::Fpv,
            ConnectKind::Mavlink { .. } => Self::Mav,
            _ => Self::Neo,
        }
    }
}

/// The page opens on the last aircraft used.
pub(super) fn brand_for(last_transport: &str) -> &'static str {
    match last_transport {
        "crsf" => Family::Fpv.brand(),
        "mavlink" => Family::Mav.brand(),
        _ => Family::Neo.brand(),
    }
}

/// The link that is open or being opened.
pub(super) fn current_link(app: &CometaApp) -> Option<Family> {
    if app.demo.is_some() {
        return Some(Family::Sim);
    }
    if app.banco.active() {
        return Some(Family::Bench);
    }
    if app.controller.busy() {
        let kind = app.controller.last_connect_kind.as_ref();
        return Some(kind.map_or(Family::Neo, Family::of));
    }
    if format::in_link(app.snapshot.stage) || app.maybe_flying() {
        return Some(match app.snapshot.method.as_str() {
            "crsf" => Family::Fpv,
            "mavlink" => Family::Mav,
            _ => Family::Neo,
        });
    }
    app.auto_connect.is_some().then_some(Family::Neo)
}

/// What the page is about: the link there is, or the aircraft chosen for the next.
fn shown(app: &CometaApp) -> Family {
    let chosen = || {
        let brand = app.connect_brand.as_str();
        FAMILIES.iter().find(|(.., one)| *one == brand)
    };
    current_link(app)
        .or_else(|| chosen().map(|(family, ..)| *family))
        .unwrap_or(Family::Neo)
}

impl CometaApp {
    pub(super) fn simulator_tab(&self) -> bool {
        shown(self) == Family::Sim && stage(self, Family::Sim) == "idle"
    }
}

fn stage(app: &CometaApp, family: Family) -> &'static str {
    if family == Family::Bench {
        return match app.banco.state().phase {
            Phase::Idle => "idle",
            Phase::Connecting | Phase::Waiting => "connecting",
            Phase::Live => "live",
            Phase::Failed(_) => "error",
        };
    }
    if app.controller.closing() || app.banner_stage == "disconnecting" {
        return "closing";
    }
    if current_link(app) == Some(family) {
        let opening = app.controller.busy() || app.auto_connect.is_some();
        return if opening || link(app).0 == "connecting" {
            "connecting"
        } else {
            "live"
        };
    }
    let failed = app.snapshot.stage == Stage::Error || app.banner_stage == "error";
    let last = app.controller.last_connect_kind.as_ref().map(Family::of);
    if failed && last == Some(family) {
        "error"
    } else {
        "idle"
    }
}

/// The way to the aircraft: each step, what it does and whether it is behind.
fn path(app: &CometaApp, family: Family, stage: &str) -> Vec<(&'static str, &'static str, bool)> {
    let s = &app.snapshot;
    match family {
        Family::Neo => {
            let banner = app.banner_stage.as_str();
            let joined = matches!(s.stage, Stage::Init | Stage::Engaging | Stage::Live);
            let paired = joined
                || matches!(banner, "wifi" | "connecting")
                || matches!(banner, "ble_approved" | "ble_creds" | "ble_done")
                || s.method == "ble" && format::in_link(s.stage);
            let flying = s.stage == Stage::Live && s.control_ready() && app.video_live;
            let mut path = vec![
                ("Bluetooth", t("Buscar el dron y pedirle la clave"), paired),
                ("Wi-Fi", t("Unirse a la red del dron"), joined),
                (t("Vídeo y mandos"), t("Recibir su primera imagen"), flying),
            ];
            // By hand there is no Bluetooth, and already on its network no Wi-Fi.
            let skipped = match &app.controller.last_connect_kind {
                Some(ConnectKind::Wifi { .. }) if stage != "idle" => 1,
                Some(ConnectKind::Udp) if stage != "idle" => 2,
                _ => 0,
            };
            path.drain(..skipped);
            path
        }
        Family::Fpv => vec![
            (
                t("Radio"),
                t("Abrir el puerto USB"),
                s.stage == Stage::Live || format::in_link(s.stage) && s.rx_packets > 0,
            ),
            (
                t("Dron"),
                t("Recibir su telemetría"),
                s.stage == Stage::Live,
            ),
        ],
        Family::Mav => vec![
            (
                t("Enlace"),
                t("Abrir la dirección UDP"),
                format::in_link(s.stage),
            ),
            (
                t("Dron"),
                t("Recibir su primer latido"),
                s.stage == Stage::Live,
            ),
        ],
        Family::Bench => {
            let bench = app.banco.state();
            let live = bench.phase == Phase::Live;
            vec![
                (t("Puerto"), t("Buscar la placa"), live),
                (
                    t("Lectura"),
                    t("Leer versión, sensores y batería"),
                    live && !bench.checks.is_empty(),
                ),
            ]
        }
        Family::Sim => vec![],
    }
}

fn steps(app: &CometaApp, family: Family, stage: &str) -> Vec<Value> {
    let path = path(app, family, stage);
    let behind = match stage {
        // The failure has already wiped the state: this is where it stopped.
        "error" => app.link_steps,
        _ => path.iter().take_while(|(.., done)| *done).count(),
    };
    let steps = path.iter().enumerate().map(|(i, (label, detail, _))| {
        let state = match stage {
            "idle" | "closing" => "todo",
            _ if i < behind => "done",
            _ if i > behind => "todo",
            "error" => "failed",
            _ => "now",
        };
        json!({"label": label, "detail": detail, "state": state})
    });
    steps.collect()
}

fn words(app: &CometaApp, family: Family, stage: &str) -> (String, Tone) {
    let s = &app.snapshot;
    match stage {
        "idle" => {
            let what = match family {
                Family::Neo => t("Enciéndelo y ponlo en el suelo. Cometa se conecta sola."),
                Family::Fpv => t("Conecta la radio por USB y enciende el dron."),
                Family::Bench => t(
                    "Conecta la placa por USB, sin hélices. La calibración requiere confirmación.",
                ),
                Family::Mav => t("Escucha a cualquier dron con ArduPilot o PX4."),
                Family::Sim => t("Elige un dron y vuela con el mando o el teclado."),
            };
            (what.into(), Tone::Quiet)
        }
        "closing" => (t("Devolviendo el Wi-Fi al ordenador").into(), Tone::Info),
        "error" => (t("No se pudo conectar").into(), Tone::Danger),
        _ if family == Family::Bench => crate::banco::phase_text(&app.banco.state()),
        "live" if family == Family::Sim => (t("En marcha.").into(), Tone::Ok),
        _ => match link(app) {
            ("live", ..) if family == Family::Fpv => (text(&s.status_text), Tone::Ok),
            ("live", words, level) if words.is_empty() => (t("Conectado.").into(), level),
            ("off", ..) => (t("Abriendo el enlace").into(), Tone::Info),
            (_, words, level) => (words, level),
        },
    }
}

/// The port the page shows for the radio. Never one it does not show.
fn radio(app: &CometaApp) -> Option<&str> {
    let picker = &app.crsf_ports;
    picker
        .selection()
        .or_else(|| radio_choice(picker.devices()))
}

/// What is still missing before the link can be opened.
fn missing(app: &CometaApp, family: Family) -> Option<&'static str> {
    match family {
        Family::Neo => None,
        Family::Fpv if radio(app).is_some() => None,
        Family::Fpv if app.crsf_ports.devices().is_empty() => Some(t("Conecta la radio por USB.")),
        Family::Fpv => Some(t("Elige el puerto de la radio.")),
        Family::Bench => {
            let none = app.banco.ports.is_empty();
            none.then(|| t("Conecta la placa por USB."))
        }
        Family::Mav => {
            let address = app.mavlink_endpoint.trim();
            let known = address.starts_with("udpin:") || address.starts_with("udpout:");
            (!known).then(|| t("La dirección empieza por udpin: o udpout:"))
        }
        Family::Sim if !app.interrupted_flights.is_empty() => Some(t(FLIGHT_UNRESOLVED)),
        Family::Sim if app.capture.is_some() => Some(t("Cierra antes el vídeo HDMI.")),
        Family::Sim => (!app.can_start_demo())
            .then(|| t("Desconecta el dron y la capturadora antes de abrir el simulador")),
    }
}

fn go(app: &CometaApp, family: Family, stage: &str) -> Value {
    match stage {
        "live" if family == Family::Bench => Value::Null,
        "live" => act(t("Ir a la cabina"), true, None),
        "connecting" => act(t("Conectando"), false, None),
        "closing" => act(t("Desconectando"), false, None),
        _ => {
            let label = if family == Family::Sim {
                t("Volar")
            } else if stage == "error" {
                t("Reintentar")
            } else {
                t("Conectar")
            };
            let why = missing(app, family);
            act(label, why.is_none(), why.map(Into::into))
        }
    }
}

fn stop(family: Family, stage: &str) -> Value {
    match stage {
        "connecting" => act(t("Cancelar"), true, None),
        "live" if family == Family::Sim => act(t("Salir del simulador"), true, None),
        "live" => act(t("Desconectar"), true, None),
        _ => Value::Null,
    }
}

fn no_address(app: &CometaApp) -> bool {
    let s = &app.snapshot;
    [&s.error, &s.status_text, &app.banner_text]
        .iter()
        .any(|text| text.contains("El dron no da dirección de red"))
}

/// What the pilot has to know or do about this link, if there is something.
fn problem(app: &CometaApp, family: Family, stage: &str) -> Value {
    let s = &app.snapshot;
    match (family, stage) {
        (Family::Sim, _) => Value::Null,
        (_, "error") => failure(app, family),
        (Family::Neo, "connecting") if app.banner_stage == "ble_button" => notice(
            t("Pulsa el botón del Neo"),
            t("Mantenlo pulsado 2-3 s, hasta que parpadeen sus luces. Cometa espera hasta 35 s y sigue sola en cuanto el dron lo confirme."),
            Tone::Warn,
        ),
        (Family::Neo, _) if format::cold_recovery_required(Some(s)) && no_address(app) => notice(
            t("El dron no da dirección de red"),
            t("Apaga el Wi-Fi y el Bluetooth del móvil. Olvida la Wi-Fi del dron en el ordenador, vuelve a unirte y pulsa «Ya estoy en su red». Si sigue igual, reinicia el Neo y espera 20 s."),
            Tone::Warn,
        ),
        (Family::Neo, _) if format::cold_recovery_required(Some(s)) => notice(
            t("El dron no cede el control"),
            t("Apaga el Wi-Fi y el Bluetooth del móvil y empareja de nuevo. Si vuelve a fallar, reinicia el Neo y espera 20 s."),
            Tone::Warn,
        ),
        (Family::Fpv, "idle") => {
            let ports = app.crsf_ports.devices();
            let board = |(_, label): &(String, String)| crate::lab::flight_controller(label);
            if ports.is_empty() || !ports.iter().all(board) {
                return Value::Null;
            }
            notice(
                t("Eso es la controladora, no la radio"),
                t("Para revisarla por USB, elige Betaflight."),
                Tone::Info,
            )
        }
        (Family::Fpv, "connecting") if s.status_text == crsf::WAITING_FOR_MODULE => {
            let left = crsf::FIRST_FRAME_GRACE.as_secs_f64() - s.session_age_s.unwrap_or_default();
            notice(
                t("Esperando a la radio"),
                &fill("Quedan ~ s para que responda.", &[&left.ceil().max(0.)]),
                Tone::Info,
            )
        }
        // The receiver is linked: what is missing is the aircraft's telemetry.
        (Family::Fpv, "connecting") if telemetry_hint(s).is_some() => {
            let hint = text(telemetry_hint(s).unwrap_or_default());
            let (title, detail) = split(&hint);
            notice(title, detail, Tone::Warn)
        }
        (Family::Fpv, "connecting") if s.rx_packets > 0 => notice(
            t("La radio responde, el dron todavía no"),
            t("Enciende el dron y comprueba que está emparejado con esta radio."),
            Tone::Info,
        ),
        // A mode nobody confirms any more would say that all is well.
        (Family::Fpv | Family::Mav, "live") if link(app).0 == "lost" => {
            let lost = text(telemetry_hint(s).unwrap_or(&s.status_text));
            let (title, detail) = split(&lost);
            notice(title, detail, Tone::Danger)
        }
        (Family::Fpv, "live") => radio_note(app),
        (Family::Mav, "connecting") if s.status_text == mavlink::OLD_PROTOCOL => notice(
            t("El vehículo habla MAVLink 1"),
            t("Cometa necesita MAVLink 2. En ArduPilot, pon SERIALx_PROTOCOL en 2; en PX4, MAV_PROTO_VER en 2."),
            Tone::Warn,
        ),
        (Family::Mav, "connecting") => notice(
            t("El vehículo aún no responde"),
            t("Enciéndelo y comprueba la dirección. Conecta solo en cuanto responde."),
            Tone::Info,
        ),
        (Family::Mav, "live") => {
            let Some(hold) = app.mavlink_leave_block().filter(|_| app.dry) else {
                return Value::Null;
            };
            // Every vehicle goes through this one while it connects.
            let level = match hold {
                format::MavlinkHold::NoPosition => Tone::Info,
                _ => Tone::Warn,
            };
            let why = text(hold.message());
            let (title, detail) = split(&why);
            notice(title, detail, level)
        }
        _ => Value::Null,
    }
}

/// What to change on the radio when the aircraft is there but its telemetry is not.
fn telemetry_hint(s: &Snapshot) -> Option<&'static str> {
    [crsf::TELEMETRY_SLOW, crsf::TELEMETRY_NONE]
        .into_iter()
        .find(|hint| s.status_text.ends_with(hint))
}

/// Betaflight decides what the sticks do: the pilot must know which mode it is in.
fn radio_note(app: &CometaApp) -> Value {
    let floor = t("El gas mínimo no desarma. LB + RB durante 0,3 s desarma si están asignados. En vuelo, el dron cae.");
    if let Some(level) = app
        .snapshot
        .crsf_level
        .filter(|_| app.snapshot.dry && app.elrs_ready())
    {
        return notice(
            t(level.message()),
            floor,
            if level.block().is_some() {
                Tone::Warn
            } else {
                Tone::Info
            },
        );
    }
    match app.snapshot.betaflight_mode().map(|mode| mode.name) {
        None => notice(
            t("Esperando el modo de Betaflight"),
            t("Hasta entonces no se puede armar."),
            Tone::Warn,
        ),
        Some("STAB" | "ANGL") => notice(
            t("El dron se nivela solo, la altura la llevas tú"),
            floor,
            Tone::Info,
        ),
        Some("POSH" | "ALTH" | "PHFL") => notice(
            t("No podemos confirmar que mantenga la posición"),
            floor,
            Tone::Warn,
        ),
        Some(_) => notice(t("El dron no se nivela solo"), floor, Tone::Warn),
    }
}

fn failure(app: &CometaApp, family: Family) -> Value {
    let s = &app.snapshot;
    let why = match app.banco.state().phase {
        Phase::Failed(why) if family == Family::Bench => why,
        _ if s.stage != Stage::Error => app.banner_text.clone(),
        _ if s.error.is_empty() => s.status_text.clone(),
        _ => s.error.clone(),
    };
    let help = match family {
        Family::Fpv if why == crsf::NO_RESPONSE => t("Si la radio muestra 10.0.0.1, reiníciala y vuelve a conectar en cuanto aparezca el puerto."),
        Family::Fpv => t("Comprueba el puerto, su velocidad y que el cable USB transmite datos."),
        Family::Neo => t("Comprueba que está encendido, a menos de 5 m, y que la app de DJI está cerrada."),
        Family::Mav => t("Comprueba la dirección y que el dron está encendido."),
        Family::Bench => t("Cierra Betaflight Configurator y comprueba que el cable USB transmite datos."),
        Family::Sim => "",
    };
    let why = text(why);
    let (title, detail) = split(&why);
    notice(
        title,
        if detail.is_empty() { help } else { detail },
        Tone::Danger,
    )
}

// A failed attempt can leave an error banner with no driver attached.
// Only its acknowledgement is local. Never clear a session or a cut here.
fn can_dismiss_failure(app: &CometaApp) -> bool {
    app.on_connect_page()
        && app.simulator_tab()
        && !app.leaving
        && !app.asking()
        && app.banner_stage == "error"
        && app.snapshot.stage == Stage::Idle
        && app.can_start_demo()
        && app.controller.banner().0 == "error"
}

// A port or handshake failure can leave a stopped driver attached. Check
// the driver as well as the displayed state. A late click must never close
// a new connection, a retry, or a link that may be in flight.
fn can_release_failure(app: &CometaApp) -> bool {
    matches!(app.snapshot.stage, Stage::Error | Stage::Disconnected)
        && app.on_connect_page()
        && app.simulator_tab()
        && !app.leaving
        && !app.asking()
        && app.controller.snapshot().is_some_and(|s| {
            s.stage == app.snapshot.stage
                && s.method == app.snapshot.method
                && s.serial_hex == app.snapshot.serial_hex
                && !s.motors_running()
                && !s.taking_off
                && !s.landing_active
                && !s.flew_this_session
                && (s.method != "crsf"
                    || (s.dry && !s.crsf_gas.awaiting_disarm && s.fc_armed() != Some(true)))
        })
}

/// Other ways in when the usual one has failed.
fn offers(app: &CometaApp, family: Family, stage: &str) -> Vec<Value> {
    if family == Family::Sim && can_release_failure(app) {
        return vec![json!({
            "does": "connect.release",
            "label": t("Cerrar la conexión fallida")
        })];
    }
    if family == Family::Sim && can_dismiss_failure(app) {
        return vec![json!({
            "does": "connect.dismiss",
            "label": t("Cerrar el aviso para practicar")
        })];
    }
    let stuck = format::cold_recovery_required(Some(&app.snapshot));
    if family != Family::Neo || stage != "error" && !stuck {
        return vec![];
    }
    vec![
        json!({"does": "connect.repair", "label": t("Emparejar de nuevo")}),
        json!({"does": "connect.udp", "label": t("Ya estoy en su red")}),
    ]
}

fn grabber(app: &CometaApp) -> Value {
    let picker = &app.capture_devices;
    let items = picker.devices();
    let nothing = matches!(picker.scan, DeviceScan::Failed)
        || matches!(&picker.scan, DeviceScan::Ready(items) if items.is_empty());
    let (note, level) = if !capture::AVAILABLE {
        let words = t("Esta versión no trae FFmpeg y no puede abrir capturadoras.");
        (words.into(), Tone::Warn)
    } else if let Some(source) = &app.capture {
        let (words, live) = crate::capture::status_detail(source, app.video_live, app.fps);
        if crate::capture::low_space_warning() {
            (crate::capture::low_space_text().into(), Tone::Danger)
        } else {
            let late = t("Llega con retraso: para pilotar, usa las gafas.");
            match live {
                true => (format!("{words} · {late}"), Tone::Ok),
                false => (words, Tone::Warn),
            }
        }
    } else if picker.scanning() && items.is_empty() {
        (t("Buscando capturadoras").into(), Tone::Info)
    } else if nothing && cfg!(windows) {
        let words = t("No aparece ninguna. Conéctala y revisa que Windows deja usar la cámara a las aplicaciones de escritorio, o escribe su nombre.");
        (words.into(), Tone::Warn)
    } else if nothing {
        (
            t("No hay ninguna capturadora conectada.").into(),
            Tone::Quiet,
        )
    } else {
        let words = t("Llega con retraso: para pilotar, usa las gafas.");
        (words.into(), Tone::Quiet)
    };
    let devices = items.iter().enumerate().map(|(i, (id, label))| {
        json!({
            "value": id,
            "label": DevicePicker::video_text(i, id, label),
            // Two of them with the same name cannot be told apart.
            "disabled": DevicePicker::video_name(items, id).is_none(),
        })
    });
    json!({
        "devices": devices.collect::<Vec<_>>(),
        "device": picker.selection().unwrap_or_default(),
        "open": app.capture.is_some(),
        "can": capture::AVAILABLE && (app.capture.is_some() || picker.selection().is_some()),
        "note": note,
        "tone": tone(level),
        "manual": (nothing && cfg!(windows)).then_some(&picker.manual),
    })
}

fn can_change_response(app: &CometaApp) -> bool {
    confirmed_rest(app)
        && app
            .controller
            .shared
            .as_ref()
            .is_some_and(|s| s.gamepad.read_sample().is_some())
}

fn confirmed_rest(app: &CometaApp) -> bool {
    let s = &app.snapshot;
    app.is_elrs()
        && app.dry
        && !app.controller.closing()
        && s.stage == Stage::Live
        && s.link_health.is_some()
        && s.dry
        && !s.crsf_gas.awaiting_disarm
        && s.fc_armed() == Some(false)
}

fn connect(app: &mut CometaApp) -> Value {
    let app = &*app;
    let family = shown(app);
    let stage = stage(app, family);
    let (note, level) = words(app, family, stage);
    let s = &app.snapshot;

    let ports = app.crsf_ports.devices().iter().map(|(id, label)| {
        let board = crate::lab::flight_controller(label);
        let name = if label.is_empty() || id == label {
            id.clone()
        } else {
            format!("{id} · {label}")
        };
        json!({"value": id, "label": name, "disabled": board})
    });
    let mut channels: Vec<u8> = (5..=8).collect();
    if !channels.contains(&app.crsf_arm_channel) {
        channels.push(app.crsf_arm_channel);
    }
    let bauds = [
        (BAUD_DEFAULT, "921k"),
        (BAUD_ALT, "400k"),
        (115_200, "115k"),
    ];
    let one = |value: String, label: String| json!({"value": value, "label": label});
    let resting = can_change_response(app);
    let reach = resting.then(|| {
        [false, true].map(|curve| {
            let cfg = &app.settings;
            let command = cometa_core::drivers::crsf::lateral_response(
                1.,
                cfg.deadzone,
                cfg.gain,
                cfg.expo,
                curve,
            );
            (command * 10_000.).round() / 100.
        })
    });
    let level_check = s
        .osd
        .as_ref()
        .filter(|_| confirmed_rest(app) && s.osd_age_s.is_some());

    let address = &app.mavlink_endpoint;
    let bridge = if app.dronebridge_host.trim().is_empty() {
        "192.168.2.1"
    } else {
        app.dronebridge_host.trim()
    };
    let presets = [
        ("DroneBridge", format::dronebridge_endpoint(bridge)),
        (t("Simulador SITL"), Some("udpin:0.0.0.0:14550".into())),
    ];
    let presets = presets
        .into_iter()
        .filter_map(|(label, endpoint)| Some(one(endpoint?, label.into())));
    let (mav_note, mav_level) = match format::mavlink_profile(address) {
        format::MavlinkProfile::DroneBridge => (t("Cometa llama al puente del dron."), Tone::Quiet),
        format::MavlinkProfile::Sitl => (t("Cometa escucha en ese puerto."), Tone::Quiet),
        format::MavlinkProfile::Unvalidated => (
            t("Dirección sin comprobar: verás la telemetría, sin control."),
            Tone::Warn,
        ),
    };
    let boards = app.banco.ports.iter().map(|port| {
        let name = port.product.as_deref().unwrap_or("Betaflight");
        one(port.name.clone(), format!("{} · {name}", port.name))
    });
    let craft = CRAFTS.iter().find(|(craft, _)| *craft == app.sim_craft);
    let crafts = CRAFTS.iter().map(|(craft, id)| {
        let (label, detail) = match craft {
            SimProfile::Assisted => (
                t("Neo, estable"),
                t("Se queda quieto al soltar los mandos."),
            ),
            SimProfile::MeteorElrs => (
                t("Meteor75, gas manual"),
                t("Gas progresivo hasta el tope, como en la Legion Go con XInput estándar. En vuelo real con otros mandos, bajar a fondo corta el gas de golpe."),
            ),
            SimProfile::WhoopAngle => (
                t("Meteor75, Angle"),
                t("Se nivela solo y ayuda a mantener la altura."),
            ),
            SimProfile::WhoopAcro => (
                t("Meteor75, Acro"),
                t("Sin nivelar: para practicar freestyle."),
            ),
        };
        json!({"value": id, "label": label, "detail": detail})
    });

    json!({
        "family": family.id(),
        "stage": stage,
        "note": note,
        "tone": tone(level),
        "go": go(app, family, stage),
        "stop": stop(family, stage),
        "steps": steps(app, family, stage),
        "problem": problem(app, family, stage),
        "offers": offers(app, family, stage),
        "neo": {"ssid": app.ssid, "hasKey": !app.psk.is_empty()},
        "fpv": {
            "ports": ports.collect::<Vec<_>>(),
            "port": radio(app).unwrap_or_default(),
            "searching": app.crsf_ports.scanning() && app.crsf_ports.devices().is_empty(),
            "channel": app.crsf_arm_channel.to_string(),
            "channels": channels
                .iter()
                .map(|n| one(n.to_string(), format!("CH{n}")))
                .collect::<Vec<_>>(),
            "baud": app.crsf_baud.to_string(),
            "bauds": bauds.map(|(baud, label)| one(baud.to_string(), label.into())),
            "angle": resting.then_some(app.crsf_angle_curve),
            "reach": reach,
            "soft": (resting && app.full_travel_descent()).then_some(app.crsf_soft_gas),
            "level": level_check.map(|o| {
                [o.roll, o.pitch].map(|angle| (angle * 10.).round() / 10.)
            }),
        },
        "video": grabber(app),
        "mav": {
            "endpoint": address,
            "presets": presets.collect::<Vec<_>>(),
            "note": mav_note,
            "tone": tone(mav_level),
        },
        "usb": {
            // The page of the bench replaces this one, also while a pulled cable comes back.
            "open": family == Family::Bench
                && matches!(app.banco.state().phase, Phase::Live | Phase::Waiting),
            "ports": boards.collect::<Vec<_>>(),
            "port": app.banco.ports.get(app.banco.selected).map_or("", |port| &port.name),
        },
        "sim": {
            "craft": craft.map_or("", |(_, id)| id),
            "crafts": crafts.collect::<Vec<_>>(),
        },
    })
}

/// Opens the link the page shows. The only place that does.
fn open(app: &mut CometaApp) {
    let family = shown(app);
    match stage(app, family) {
        // The cockpit, or the page of the bench, is already there.
        "live" => {
            app.menu_open = family == Family::Bench;
            return;
        }
        "idle" | "error" => {}
        _ => return,
    }
    if let Some(why) = missing(app, family) {
        app.toast(why, Tone::Warn);
        return;
    }
    app.connect_brand = family.brand().into();
    match family {
        Family::Neo => {
            let last = app.controller.last_connect_kind.clone();
            let same = last.filter(|kind| Family::of(kind) == Family::Neo);
            let again = same.filter(|_| stage(app, family) == "error");
            app.connect(again.unwrap_or(ConnectKind::Ble));
        }
        Family::Fpv => {
            // The page looks again every second, so a recent list is the truth.
            // Never enumerate the ports here: it can take seconds.
            if !app
                .crsf_ports
                .scanned_within(crate::devices::PORT_SCAN_MAX_AGE)
            {
                app.crsf_ports.start(crsf::candidates);
                app.toast(t("Elige el puerto de la radio."), Tone::Warn);
                return;
            }
            let Some(port) = radio(app).map(str::to_owned) else {
                return;
            };
            app.connect(ConnectKind::Crsf {
                port,
                baud: app.crsf_baud,
                arm_channel: app.crsf_arm_channel,
            });
            if app.capture.is_none() && capture::AVAILABLE {
                if let Some(id) = capture_choice(&app.capture_devices).map(str::to_owned) {
                    app.toggle_capture(id, true);
                } else {
                    // The first search may still be running. A grabber plugged in
                    // later is never opened by itself.
                    app.capture_devices.open_after_scan =
                        matches!(app.capture_devices.scan, DeviceScan::Searching(_));
                }
            }
        }
        Family::Bench => app.banco.connect(),
        Family::Mav => app.connect(ConnectKind::Mavlink {
            endpoint: app.mavlink_endpoint.trim().into(),
        }),
        Family::Sim => app.toggle_demo(),
    }
}

fn command(app: &mut CometaApp, name: &str, args: &Args) -> Answer {
    match name {
        "connect.go" => open(app),
        "connect.dismiss" => {
            if can_dismiss_failure(app) {
                app.controller.set_banner("idle", "");
                (app.banner_stage, app.banner_text) = app.controller.banner();
            }
        }
        "connect.release" => {
            if can_release_failure(app) {
                app.disconnect();
            }
        }
        "connect.stop" => match current_link(app) {
            Some(Family::Sim) => app.toggle_demo(),
            Some(Family::Bench) => app.banco.disconnect(),
            Some(_) => app.disconnect(),
            None => {}
        },
        "connect.family" => {
            let to = args.str("to")?;
            let (_, _, brand) = FAMILIES
                .iter()
                .find(|(_, id, _)| *id == to)
                .ok_or_else(|| to.to_owned())?;
            if current_link(app).is_none() {
                app.connect_brand = (*brand).into();
            }
        }
        "connect.wifi" => {
            let key = crate::controller::manual_psk(args.str("key")?);
            let ssid = args.str("ssid")?.trim().to_owned();
            // An empty field keeps the key Bluetooth brought.
            let psk = if key.is_empty() { app.psk.clone() } else { key };
            app.connect(ConnectKind::Wifi { ssid, psk });
        }
        "connect.udp" => app.connect(ConnectKind::Udp),
        "connect.repair" => app.repair_ble(),
        "connect.fpv" => radio_settings(app, args)?,
        "connect.mav" => app.mavlink_endpoint = args.str("endpoint")?.trim().into(),
        "connect.usb" => {
            let port = args.str("port")?;
            let found = app.banco.ports.iter().position(|one| one.name == port);
            if let Some(i) = found.filter(|_| !app.banco.active()) {
                app.banco.selected = i;
            }
        }
        "sim.set" => {
            let craft = args.str("craft")?;
            let (craft, _) = CRAFTS
                .iter()
                .find(|(_, id)| *id == craft)
                .ok_or_else(|| craft.to_owned())?;
            app.set_demo_profile(*craft);
        }
        "capture" => match args.bool("on") {
            Ok(false) => app.toggle_capture(String::new(), false),
            Ok(true) => {
                let id = app.capture_devices.selection().unwrap_or_default();
                app.toggle_capture(id.to_owned(), true);
            }
            // The button of the cockpit: to the page that has the grabber.
            Err(_) => app.show_betafpv_equipment(),
        },
        "capture.find" => app.capture_devices.start(capture::candidates),
        "capture.pick" => {
            let picker = &mut app.capture_devices;
            if let Ok(name) = args.str("name") {
                picker.manual = name.chars().take(256).collect();
            } else {
                let id = args.str("device")?;
                if let Some(label) = DevicePicker::video_name(picker.devices(), id) {
                    picker.video_label = label.to_owned();
                    picker.selected = id.to_owned();
                    picker.lost = false;
                }
            }
        }
        _ => return Ok(None),
    }
    DONE
}

fn radio_settings(app: &mut CometaApp, args: &Args) -> Result<(), String> {
    if let Ok(port) = args.str("port") {
        let picker = &mut app.crsf_ports;
        let radio =
            |(id, label): &&(String, String)| id == port && !crate::lab::flight_controller(label);
        if picker.devices().iter().find(radio).is_some() {
            picker.selected = port.to_owned();
            picker.lost = false;
        }
    } else if let Ok(channel) = args.str("channel") {
        let channel = channel.parse().ok().filter(|n| (5..=16).contains(n));
        app.crsf_arm_channel = channel.ok_or("channel")?;
    } else if let Ok(baud) = args.str("baud") {
        let baud = baud.parse().ok();
        let known = [BAUD_DEFAULT, BAUD_ALT, 115_200];
        app.crsf_baud = baud.filter(|n| known.contains(n)).ok_or("baud")?;
    } else if can_change_response(app) {
        if let Ok(soft) = args.bool("soft") {
            if app.full_travel_descent() {
                app.crsf_soft_gas = soft;
            }
        } else {
            app.crsf_angle_curve = args.bool("angle")?;
        }
    }
    Ok(())
}

/// What goes on by itself while the page is there.
pub(super) fn tick(app: &mut CometaApp) {
    // Only the search that was already running when the pilot pressed Connect.
    if app.capture_devices.open_after_scan && !app.capture_devices.scanning() {
        app.capture_devices.cancel_auto_open();
        if app.capture.is_none() {
            if let Some(id) = capture_choice(&app.capture_devices).map(str::to_owned) {
                app.toggle_capture(id, true);
            }
        }
    }
    if crate::banco::visible(app) {
        app.banco.refresh_ports();
    }
    if let Some(family) = current_link(app) {
        if stage(app, family) == "connecting" {
            let path = path(app, family, "connecting");
            app.link_steps = path.iter().take_while(|(.., done)| *done).count();
        }
    }
}

#[cfg(test)]
fn scenes() -> Vec<CometaApp> {
    use super::interaction::isolated_app;
    let of = |family: &str, set: fn(&mut CometaApp)| {
        let mut app = isolated_app();
        let args = Args::of(json!({ "to": family }));
        command(&mut app, "connect.family", &args).unwrap();
        set(&mut app);
        app
    };
    fn found(picker: &mut DevicePicker, items: &[(&str, &str)]) {
        let items = items
            .iter()
            .map(|(id, name)| ((*id).into(), (*name).into()));
        picker.scan = DeviceScan::Ready(items.collect());
        picker.last_scan = Some(Instant::now());
    }
    vec![
        of("neo", |app| {
            app.controller.last_connect_kind = Some(ConnectKind::Ble);
            app.link_steps = 1;
            app.banner_stage = "error".into();
            app.banner_text = "El dron no da dirección de red · Comprueba que está encendido y con la app de DJI cerrada".into();
        }),
        of("fpv", |app| {
            found(
                &mut app.crsf_ports,
                &[
                    ("COM4", "Silicon Labs CP210x (10c4:ea60)"),
                    ("COM5", "ELRS"),
                ],
            );
            found(&mut app.capture_devices, &[("0", "USB Video")]);
        }),
        of("fpv", |app| {
            app.snapshot = cometa_core::demo::demo_snapshot();
            app.snapshot.method = "crsf".into();
            app.snapshot.dry = true;
            app.snapshot.fc_mode = Some("ANGL*".into());
            app.snapshot.link_health = Some(cometa_core::link_health::LinkHealth::evaluate(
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
        }),
        of("usb", |_| {}),
        of("mav", |app| app.banner_stage = "mavlink".into()),
        of("sim", |_| {}),
    ]
}

#[cfg(test)]
mod tests {
    use super::super::interaction::{isolated_app, with_reading};
    use super::*;
    use crate::devices::PORT_SCAN_MAX_AGE;

    const TX: &str = "Silicon Labs CP210x (10c4:ea60)";

    #[test]
    fn response_switches_are_ground_only_and_do_not_queue_thrust() {
        use cometa_core::driver::DriverSession;
        use std::sync::atomic::{AtomicBool, Ordering};
        struct SpringPad(AtomicBool);
        impl cometa_core::sticks::GamepadProvider for SpringPad {
            fn read_full(&self) -> Option<cometa_core::sticks::GamepadReading> {
                self.0
                    .load(Ordering::Relaxed)
                    .then_some(cometa_core::sticks::GamepadReading {
                        lx: 0.,
                        ly: 0.,
                        rx: 0.,
                        ry: 0.,
                        lt: 0.,
                        rt: 0.,
                        buttons: 0,
                        packet: 1,
                        slot: Some(0),
                    })
            }
            fn rumble(&self, _: f64, _: u32) {}
            fn full_travel_descent(&self) -> bool {
                true
            }
        }
        let mut app = isolated_app();
        let pad = std::sync::Arc::new(SpringPad(AtomicBool::new(true)));
        let mut cfg =
            cometa_core::session::SessionConfig::new(app.controller.log.clone(), pad.clone());
        cfg.dry = true;
        let session = crsf::CrsfSession::for_test(cfg);
        app.controller.shared = Some(session.shared());
        app.settings.gain = 0.5;
        app.settings.expo = 0.3;
        app.settings.deadzone = 0.2;
        app.snapshot = cometa_core::demo::demo_snapshot();
        app.snapshot.method = "crsf".into();
        app.snapshot.stage = Stage::Live;
        app.snapshot.dry = true;
        app.snapshot.fc_mode = Some("STAB*".into());
        app.snapshot.link_health = Some(cometa_core::link_health::LinkHealth::evaluate(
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
        let v = connect(&mut app);
        assert_eq!(v["fpv"]["soft"], true);
        assert_eq!(v["fpv"]["angle"], false);
        assert_eq!(v["fpv"]["reach"], json!([38.75, 50.0]));
        ask(&mut app, "connect.fpv", json!({"soft":false}));
        ask(&mut app, "connect.fpv", json!({"angle":true}));
        assert!(app.crsf_angle_curve && !app.crsf_soft_gas);
        // The arm command can precede the next snapshot by a frame.
        for (dry, connected) in [(false, true), (true, false)] {
            app.dry = dry;
            pad.0.store(connected, Ordering::Relaxed);
            assert!(connect(&mut app)["fpv"]["soft"].is_null());
            ask(&mut app, "connect.fpv", json!({"soft":true}));
            ask(&mut app, "connect.fpv", json!({"angle":false}));
            assert!(app.crsf_angle_curve && !app.crsf_soft_gas);
        }
        pad.0.store(true, Ordering::Relaxed);
        for (dry, pending, mode) in [
            (false, false, "STAB*"),
            (true, true, "STAB*"),
            (true, false, "STAB"),
        ] {
            app.snapshot.dry = dry;
            app.snapshot.crsf_gas.awaiting_disarm = pending;
            app.snapshot.fc_mode = Some(mode.into());
            assert!(connect(&mut app)["fpv"]["soft"].is_null());
            ask(&mut app, "connect.fpv", json!({"soft":true}));
            ask(&mut app, "connect.fpv", json!({"angle":false}));
            assert!(app.crsf_angle_curve && !app.crsf_soft_gas);
        }
        assert!(session.shared().controls.lock().unwrap().pending.is_empty());
    }

    fn ask(app: &mut CometaApp, name: &str, args: Value) {
        command(app, name, &Args::of(args)).unwrap().unwrap();
    }

    fn with_ports(app: &mut CometaApp, ports: &[(&str, &str)], at: Instant) {
        let ports = ports
            .iter()
            .map(|(id, label)| ((*id).into(), (*label).into()));
        app.crsf_ports.scan = DeviceScan::Ready(ports.collect());
        app.crsf_ports.last_scan = Some(at);
    }

    #[test]
    fn changing_family_never_touches_an_open_link_or_starts_another() {
        let mut app = isolated_app();
        app.snapshot.stage = Stage::Live;
        app.snapshot.method = "crsf".into();
        app.snapshot.dry = true;
        ask(&mut app, "connect.family", json!({"to": "neo"}));
        assert_eq!(shown(&app), Family::Fpv);
        ask(&mut app, "connect.go", json!({}));
        assert!(app.controller.last_connect_kind.is_none() && app.capture.is_none());
        assert_eq!(app.snapshot.stage, Stage::Live);
        assert!(app.snapshot.dry);

        app.snapshot = Snapshot::default();
        for to in ["fpv", "mav", "usb", "sim", "neo"] {
            ask(&mut app, "connect.family", json!({ "to": to }));
            assert_eq!(shown(&app).id(), to);
        }
        assert!(app.controller.last_connect_kind.is_none() && app.demo.is_none());
    }

    #[test]
    fn a_recent_scan_is_trusted_and_an_old_one_is_not_without_enumerating() {
        let mut app = isolated_app();
        ask(&mut app, "connect.family", json!({"to": "fpv"}));
        with_ports(&mut app, &[("COM4", TX)], Instant::now());
        ask(&mut app, "connect.go", json!({}));
        assert!(matches!(
            &app.controller.last_connect_kind,
            Some(ConnectKind::Crsf { port, .. }) if port == "COM4"
        ));

        let mut app = isolated_app();
        ask(&mut app, "connect.family", json!({"to": "fpv"}));
        let old = Instant::now() - PORT_SCAN_MAX_AGE * 2;
        with_ports(&mut app, &[("COM4", TX)], old);
        ask(&mut app, "connect.go", json!({}));
        assert!(app.controller.last_connect_kind.is_none());
    }

    #[test]
    fn several_ports_wait_for_a_choice_and_never_fall_back_to_bluetooth() {
        let mut app = isolated_app();
        ask(&mut app, "connect.family", json!({"to": "fpv"}));
        let ports = [("COM4", TX), ("COM5", "ELRS"), ("COM6", "Betaflight STM32")];
        with_ports(&mut app, &ports, Instant::now());
        assert_eq!(connect(&mut app)["go"]["can"], false);
        ask(&mut app, "connect.go", json!({}));
        assert!(app.controller.last_connect_kind.is_none() && app.capture.is_none());
        // A flight controller is never a radio, not even when asked for.
        ask(&mut app, "connect.fpv", json!({"port": "COM6"}));
        assert!(app.crsf_ports.selection().is_none());
        ask(&mut app, "connect.fpv", json!({"port": "COM5"}));
        assert_eq!(connect(&mut app)["go"]["can"], true);
    }

    #[test]
    fn a_failed_link_says_where_it_stopped_and_what_to_do() {
        let mut app = isolated_app();
        app.connect_brand = "dji".into();
        app.controller.last_connect_kind = Some(ConnectKind::Ble);
        app.link_steps = 1;
        app.banner_stage = "error".into();
        app.banner_text = "El dron no da dirección de red · Comprueba que está encendido y con la app de DJI cerrada".into();
        let page = connect(&mut app);
        assert_eq!(page["stage"], "error");
        let states: Vec<_> = page["steps"].as_array().unwrap().iter().collect();
        assert_eq!(states[0]["state"], "done");
        assert_eq!(states[1]["state"], "failed");
        assert_eq!(states[2]["state"], "todo");
        assert_eq!(page["offers"].as_array().unwrap().len(), 2);
        assert!(!page["problem"]["detail"].as_str().unwrap().is_empty());
        // Another aircraft has nothing to do with that failure.
        app.connect_brand = "mavlink".into();
        assert_eq!(connect(&mut app)["stage"], "idle");
    }

    #[test]
    fn an_armed_elrs_drone_that_goes_quiet_says_what_fails() {
        let mut app = isolated_app();
        app.dry = false;
        let s = &mut app.snapshot;
        (s.method, s.stage, s.dry) = ("crsf".into(), Stage::Connecting, false);
        s.status_text = format!("ELRS 90 % · {}", crsf::TELEMETRY_NONE);
        let page = connect(&mut app);
        let hint = text(crsf::TELEMETRY_NONE);
        assert_eq!(page["problem"]["title"], split(&hint).0);
        assert_eq!(page["problem"]["tone"], "danger");
    }

    #[test]
    fn a_vehicle_that_answers_without_a_position_is_connected() {
        let mut app = isolated_app();
        app.dry = true;
        app.mavlink_endpoint = "udpin:127.0.0.1:14550".into();
        app.controller.link_capabilities.telemetry = true;
        let s = &mut app.snapshot;
        (s.method, s.stage) = ("mavlink".into(), Stage::Connecting);
        let page = connect(&mut app);
        assert_eq!(page["stage"], "connecting");
        assert_eq!(page["problem"]["title"], t("El vehículo aún no responde"));

        let s = &mut app.snapshot;
        (s.stage, s.serial_hex) = (Stage::Live, "sys1".into());
        s.link_age_s = Some(0.1);
        let page = connect(&mut app);
        assert_eq!(page["stage"], "live");
        assert_eq!(page["go"]["can"], true);
        assert_eq!(page["problem"]["title"], t("Aún no envía su posición"));
        assert_eq!(page["problem"]["tone"], "info");
    }

    #[test]
    fn a_failed_driver_session_can_be_closed_before_practice() {
        for method in ["crsf", "mavlink", "ble"] {
            let mut app = isolated_app();
            app.show_tab(Tab::Connection);
            let failed = Snapshot {
                method: method.into(),
                stage: Stage::Error,
                dry: true,
                ..Default::default()
            };
            with_reading(&mut app, failed);
            app.controller.set_banner(
                if method == "ble" {
                    "error"
                } else {
                    "connecting"
                },
                "",
            );
            app.pre_frame();
            ask(&mut app, "connect.family", json!({"to": "sim"}));
            let page = connect(&mut app);
            assert_eq!(page["family"], "sim");
            assert_eq!(page["go"]["can"], false);
            assert_eq!(page["offers"][0]["does"], "connect.release");
            ask(&mut app, "connect.dismiss", json!({}));
            assert!(app.controller.session.is_some());
            ask(&mut app, "connect.release", json!({}));
            app.pre_frame();
            assert!(app.controller.idle_for_demo() && app.demo.is_none());
            assert!(maps::offline_for_maps(&app));
            assert_eq!(connect(&mut app)["offers"], json!([]));
        }
    }

    #[test]
    fn an_ended_ground_session_can_be_released_but_a_stale_neo_landing_cannot() {
        let mut app = isolated_app();
        app.show_tab(Tab::Connection);
        ask(&mut app, "connect.family", json!({"to": "sim"}));
        let mut ended = cometa_core::demo::demo_snapshot();
        ended.stage = Stage::Disconnected;
        ended.method = "wifi".into();
        ended.serial_hex = "abcd".into();
        ended.link_age_s = Some(22.);
        ended.osd_age_s = Some(22.);
        ended.flew_this_session = false;
        let osd = ended.osd.as_mut().unwrap();
        osd.on_ground = true;
        osd.in_air = false;
        osd.motor_on = false;
        with_reading(&mut app, ended.clone());
        app.pre_frame();
        assert_eq!(connect(&mut app)["offers"][0]["does"], "connect.release");
        ask(&mut app, "connect.release", json!({}));
        app.pre_frame();
        assert!(app.can_start_demo());

        // After a flight the last motor flags might predate a further
        // takeoff. Powering down the Neo cannot confirm a landing.
        ended.flew_this_session = true;
        with_reading(&mut app, ended);
        app.pre_frame();
        assert!(app.maybe_flying());
        ask(&mut app, "connect.release", json!({}));
        assert!(app.controller.session.is_some());
        app.disconnect();
        assert!(app.asking());
        app.answer_confirm(app.confirm_id, true);
        app.pre_frame();
        assert!(!app.can_start_demo());
    }

    #[test]
    fn a_late_release_never_detaches_a_replacement_or_unsafe_session() {
        let mut app = isolated_app();
        app.show_tab(Tab::Connection);
        ask(&mut app, "connect.family", json!({"to": "sim"}));
        let failed = Snapshot {
            method: "crsf".into(),
            stage: Stage::Error,
            dry: true,
            ..Default::default()
        };
        with_reading(&mut app, failed.clone());
        app.pre_frame();
        assert!(can_release_failure(&app));
        // The view still shows the old error when the command arrives.
        let changes: [fn(&mut Snapshot); 10] = [
            |s| s.stage = Stage::Connecting,
            |s| s.stage = Stage::Live,
            |s| s.method = "mavlink".into(),
            |s| s.serial_hex = "abcd".into(),
            |s| s.flew_this_session = true,
            |s| s.landing_active = true,
            |s| s.taking_off = true,
            |s| s.dry = false,
            |s| s.fc_mode = Some("STAB".into()),
            |s| s.crsf_gas.awaiting_disarm = true,
        ];
        for change in changes {
            let mut current = failed.clone();
            change(&mut current);
            with_reading(&mut app, current);
            ask(&mut app, "connect.release", json!({}));
            assert!(app.controller.session.is_some() && !app.asking());
        }
        with_reading(&mut app, failed);
        app.show_tab(Tab::Settings);
        ask(&mut app, "connect.release", json!({}));
        assert!(app.controller.session.is_some());
        app.show_tab(Tab::Connection);
        ask(&mut app, "connect.family", json!({"to": "mav"}));
        ask(&mut app, "connect.release", json!({}));
        assert!(app.controller.session.is_some());
    }

    #[test]
    fn closing_a_failed_retry_keeps_the_original_flight_hold() {
        let mut app = isolated_app();
        app.show_tab(Tab::Connection);
        app.snapshot.method = "ble".into();
        app.snapshot.flew_this_session = true;
        app.snapshot.osd = None;
        app.run_confirm(ConfirmAction::DisconnectInFlight);
        let failed = Snapshot {
            stage: Stage::Error,
            method: "ble".into(),
            ..Default::default()
        };
        with_reading(&mut app, failed);
        app.controller.set_banner("error", "");
        app.pre_frame();
        ask(&mut app, "connect.family", json!({"to": "sim"}));
        assert_eq!(connect(&mut app)["offers"][0]["does"], "connect.release");
        ask(&mut app, "connect.release", json!({}));
        app.pre_frame();
        assert!(app.controller.idle_for_demo());
        assert_eq!(connect(&mut app)["go"]["why"], t(FLIGHT_UNRESOLVED));
        assert!(!maps::offline_for_maps(&app));
    }

    #[test]
    fn only_a_finished_attempt_can_be_dismissed_before_practice() {
        let mut app = isolated_app();
        app.show_tab(Tab::Connection);
        ask(&mut app, "connect.family", json!({"to": "sim"}));
        app.controller.set_banner("error", "test");
        app.pre_frame();
        assert_eq!(connect(&mut app)["offers"][0]["does"], "connect.dismiss");
        assert!(!maps::offline_for_maps(&app));
        // The worker has already moved on. A stale button cannot erase it.
        app.controller.set_banner("connecting", "test");
        ask(&mut app, "connect.dismiss", json!({}));
        assert_eq!(app.controller.banner().0, "connecting");
        app.controller.set_banner("error", "test");
        app.snapshot.stage = Stage::Error;
        ask(&mut app, "connect.dismiss", json!({}));
        assert_eq!(app.controller.banner().0, "error");
        app.pre_frame();
        ask(&mut app, "connect.dismiss", json!({}));
        assert!(maps::offline_for_maps(&app));
        assert!(app.controller.idle_for_demo() && app.demo.is_none());
        app.snapshot.flew_this_session = true;
        app.snapshot.osd = None;
        app.run_confirm(ConfirmAction::DisconnectInFlight);
        app.controller.set_banner("error", "test");
        app.pre_frame();
        assert_eq!(connect(&mut app)["offers"], json!([]));
        ask(&mut app, "connect.dismiss", json!({}));
        assert_eq!(app.controller.banner().0, "error");
        assert!(!maps::offline_for_maps(&app));
    }

    #[test]
    fn the_sim_tab_explains_why_an_unresolved_flight_is_blocking_practice() {
        let mut app = isolated_app();
        app.snapshot.flew_this_session = true;
        app.snapshot.osd = None;
        app.run_confirm(ConfirmAction::DisconnectInFlight);
        app.pre_frame();
        ask(&mut app, "connect.family", json!({"to": "sim"}));
        let page = connect(&mut app);
        assert_eq!(page["go"]["can"], false);
        assert_eq!(page["go"]["why"], t(FLIGHT_UNRESOLVED));
        ask(&mut app, "connect.go", json!({}));
        assert!(app.demo.is_none());
    }

    #[test]
    fn the_craft_chosen_on_the_ground_is_the_one_that_flies() {
        let mut app = isolated_app();
        ask(&mut app, "sim.set", json!({"craft": "acro"}));
        ask(&mut app, "connect.family", json!({"to": "sim"}));
        ask(&mut app, "connect.go", json!({}));
        let demo = app.demo.as_ref().expect("the simulator is open");
        assert_eq!(demo.sim.profile(), SimProfile::WhoopAcro);
        ask(&mut app, "connect.stop", json!({}));
        assert!(app.demo.is_none());
        assert_eq!(connect(&mut app)["sim"]["craft"], "acro");
    }
}
