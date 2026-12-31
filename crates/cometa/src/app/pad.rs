//! The gamepad: its sticks, its curve and the assistant that learns its buttons.
use super::*;
use crate::bridge::{act, slice, Answer, Args, Zone, DONE};
use crate::i18n::text;
use crate::pad_wizard::Wizard;
use cometa_core::sticks::{XINPUT_LEFT_THUMB, XINPUT_RIGHT_THUMB};
use serde_json::{json, Value};

pub(crate) const ZONE: Zone = Zone {
    open: |_| {},
    slices: &[slice("pad_live", 0, live), slice("pad", 200, pad)],
    command,
    #[cfg(test)]
    scenes,
};

/// The names the page draws the controls by.
const BUTTONS: [(u16, &str); 14] = [
    (XINPUT_A, "a"),
    (XINPUT_B, "b"),
    (XINPUT_X, "x"),
    (XINPUT_Y, "y"),
    (XINPUT_BACK, "back"),
    (XINPUT_START, "start"),
    (cometa_core::sticks::XINPUT_LEFT_SHOULDER, "lb"),
    (cometa_core::sticks::XINPUT_RIGHT_SHOULDER, "rb"),
    (XINPUT_LEFT_THUMB, "ls"),
    (XINPUT_RIGHT_THUMB, "rs"),
    (XINPUT_DPAD_UP, "up"),
    (XINPUT_DPAD_DOWN, "down"),
    (XINPUT_DPAD_LEFT, "left"),
    (XINPUT_DPAD_RIGHT, "right"),
];

/// What the check asks to see besides the buttons, in the order of `PadCheck::axes`.
const MOVES: [&str; 10] = [
    "lx-", "lx+", "ly-", "ly+", "rx-", "rx+", "ry-", "ry+", "lt", "rt",
];

pub(crate) fn held(mask: u16) -> Vec<&'static str> {
    BUTTONS
        .iter()
        .filter(|(bit, _)| mask & bit != 0)
        .map(|(_, name)| *name)
        .collect()
}

/// What each stick does: left up/down, left sideways, right up/down, right sideways.
pub(crate) fn stick_axes(app: &CometaApp) -> [&'static str; 4] {
    match (app.settings.mode, elrs_layout(app)) {
        (1, true) => ["pitch", "yaw", "throttle", "roll"],
        (1, false) => ["pitch", "roll", "throttle", "yaw"],
        _ => ["throttle", "yaw", "pitch", "roll"],
    }
}

fn elrs_layout(app: &CometaApp) -> bool {
    #[cfg(any(windows, test))]
    if app.pad_check.as_ref().is_some_and(|c| c.probe.is_some()) {
        return true;
    }
    app.is_elrs()
}

fn live(app: &mut CometaApp) -> Value {
    let reading = app.pad_reading;
    #[cfg(any(windows, test))]
    let reading = app
        .pad_check
        .as_ref()
        .and_then(|c| c.probe.as_ref())
        .map_or(reading, |probe| probe.last);
    let pad = reading.map(|p| {
        let round = |v: f64| (v * 100.).round() / 100.;
        let sticks = [p.lx, p.ly, p.rx, p.ry].map(round);
        let triggers = [p.lt, p.rt].map(round);
        json!({
            "sticks": sticks,
            "triggers": triggers,
            "held": held(p.buttons),
        })
    });
    json!({ "pad": pad })
}

/// A drone on the link keeps the controller it is flying with.
fn linked(app: &CometaApp) -> bool {
    app.demo.is_none() && (format::in_link(app.snapshot.stage) || app.maybe_flying())
}

fn pad(app: &mut CometaApp) -> Value {
    let direct = app.direct_demo();
    let can_check = app.at_start() || direct;
    let pads = if direct {
        app.pad_reading
            .and_then(|p| p.slot)
            .map(|slot| cometa_core::padmap::PadInfo {
                slot,
                name: format!("XInput #{} · {}", slot + 1, text("Simulador")),
                key: String::new(),
                known: true,
                custom: false,
                active: true,
            })
            .into_iter()
            .collect()
    } else {
        app.controller.gamepad.pads()
    };
    let active = pads.iter().find(|p| p.active);
    let linked = linked(app);
    let why_linked = linked.then(|| text("Desconecta el dron para cambiarlo"));
    let profile = active.map(|p| match (p.custom, p.known) {
        (true, _) => "custom",
        (false, true) => "standard",
        _ => "unknown",
    });
    let check = app.pad_check.as_ref().map(|c| {
        let moves = MOVES
            .iter()
            .enumerate()
            .filter(|(i, _)| c.axes & (1 << i) != 0)
            .map(|(_, name)| *name);
        let seen: Vec<_> = held(c.buttons).into_iter().chain(moves).collect();
        #[cfg(any(windows, test))]
        let elrs = c.probe.as_ref().map(legion_pad::Probe::view);
        #[cfg(not(any(windows, test)))]
        let elrs = Value::Null;
        json!({
            "seen": seen,
            "elrs": elrs,
            "total": BUTTONS.len() + MOVES.len(),
            "neutral": c.neutral,
            "complete": c.complete(),
        })
    });
    json!({
        "source": match app.settings.input_source {
            InputSource::Gamepad => "pad",
            InputSource::Keyboard => "keyboard",
        },
        "switch": app.input_switch_block().map(text),
        "axes": stick_axes(app),
        "elrs": elrs_layout(app),
        "pads": pads.iter().map(|p| json!({
            "slot": p.slot,
            "name": p.name,
            "active": p.active,
        })).collect::<Vec<_>>(),
        "profile": profile,
        "linked": why_linked,
        "steam": (!app.pad_hogs.is_empty()).then(|| app.pad_hogs.join(", ")),
        "mute": app.pad_mute,
        "windows": cfg!(windows),
        "can_wizard": act(&text("Enseñarle mi mando"), active.is_some() && !linked && !direct,
            if direct { Some(text("Solo lectura")) } else { why_linked_or(linked, active.is_some()) }),
        "check": check,
        "can_check": act(&text("Comprobar"),
            active.is_some() && can_check,
            (!can_check).then(|| text("Sal del simulador o desconecta el dron para comprobarlo")),
        ),
        "wizard": app.pad_wizard.as_ref().map(Wizard::view),
    })
}

fn why_linked_or(linked: bool, pad: bool) -> Option<String> {
    if !pad {
        Some(text("Conecta un mando"))
    } else {
        linked.then(|| text("Desconecta el dron para configurar el mando"))
    }
}

impl CometaApp {
    /// The wizard listens to the controller only while its page is up, never with
    /// a drone on the link, and only to the controller it started with.
    pub(super) fn tick_pad_wizard(&mut self) {
        let Some(wizard) = &self.pad_wizard else {
            return;
        };
        let on_page = self.menu_open && self.menu_tab == Tab::Pad && !linked(self);
        let pads = self.controller.gamepad.pads();
        let same = pads.iter().any(|p| p.active && p.key == wizard.key);
        if !on_page || !same {
            self.close_pad_wizard();
            if on_page {
                self.toast(
                    "Asistente cerrado · El mando ha cambiado o se ha desconectado",
                    Tone::Warn,
                );
            }
            return;
        }
        self.controller.gamepad.set_capture(true);
        let raw = self.controller.gamepad.drain_raw();
        if let Some(wizard) = &mut self.pad_wizard {
            wizard.feed(raw);
        }
    }

    fn close_pad_wizard(&mut self) {
        self.pad_wizard = None;
        self.controller.gamepad.set_capture(false);
    }
}

fn wizard(app: &mut CometaApp, step: &str) -> Result<(), String> {
    if step == "start" {
        let pads = app.controller.gamepad.pads();
        let active = pads.into_iter().find(|p| p.active);
        if let Some(p) = active.filter(|_| !linked(app)) {
            app.pad_check = None;
            app.pad_wizard = Some(Wizard::new(p.key, p.name));
        }
        return Ok(());
    }
    let Some(wizard) = &mut app.pad_wizard else {
        return Ok(());
    };
    match step {
        "next" => wizard.advance(),
        "restart" => wizard.restart(),
        "cancel" => app.close_pad_wizard(),
        "save" => {
            let Some(map) = wizard.finished().cloned() else {
                return Ok(());
            };
            let (key, name) = (wizard.key.clone(), wizard.name().to_owned());
            match app.controller.gamepad.set_map(&key, Some(map)) {
                Ok(()) => {
                    app.close_pad_wizard();
                    app.toast(fill("Perfil «~» guardado", &[&name]), Tone::Ok);
                }
                Err(e) => app.toast(fill("No se pudo guardar el perfil: ~", &[&e]), Tone::Danger),
            }
        }
        other => return Err(other.into()),
    }
    Ok(())
}

/// The UI is advisory. Recheck all conditions before launching another app,
/// even for a request queued before connecting or starting a recording.
pub(super) fn space_hint(app: &CometaApp) -> Option<bool> {
    let home =
        app.on_connect_page() || (app.page_shown() == Some("settings") && app.menu_tab == Tab::Pad);
    if app.pad_mute
        && home
        && app.at_start()
        && app.dry
        && !app.maybe_flying()
        && app.confirm.is_none()
        && app.pad_wizard.is_none()
        && !app.banco.active()
        && !app.controller.closing()
        && app.controller.shared.is_none()
    {
        app.legion_space_hint
    } else {
        None
    }
}

fn command(app: &mut CometaApp, name: &str, args: &Args) -> Answer {
    if app.direct_demo() && matches!(name, "pad.select" | "pad.forget" | "pad.wizard") {
        return DONE;
    }
    match name {
        "pad.legion_space" => {
            if app.keys.focused && space_hint(app) == Some(true) && app.pad_source() == "xinput" {
                // Consume before launching. Repeated taps cannot relaunch on this warning.
                app.legion_space_hint = Some(false);
                if !legion_space::open() {
                    app.toast(
                        "No se pudo abrir Legion Space · Ábrelo desde Inicio de Windows",
                        Tone::Warn,
                    );
                }
            }
        }
        "pad.source" => {
            let source = match args.str("to")? {
                "pad" => InputSource::Gamepad,
                "keyboard" => InputSource::Keyboard,
                other => return Err(other.into()),
            };
            app.set_input_source(source);
        }
        "pad.check" => {
            let on = args.bool("on")?;
            // The simulator with direct input has no ELRS reader to test.
            let direct = app.direct_demo();
            app.pad_check = (on
                && (app.at_start() || direct)
                && !app.banco.active()
                && app.pad_wizard.is_none()
                && !app.controller.closing()
                && app.controller.shared.is_none())
            .then(PadCheck::default);
            #[cfg(windows)]
            if let Some(check) = app.pad_check.as_mut().filter(|_| !direct) {
                if let Some(probe) =
                    legion_pad::Probe::start(app.controller.gamepad.clone(), &app.settings)
                {
                    check.probe = Some(probe);
                    app.controller.log.info("[pad] offline_elrs state=waiting");
                }
            }
        }
        #[cfg(any(windows, test))]
        "pad.roll" => {
            if app.at_start()
                && app.menu_open
                && app.menu_tab == Tab::Pad
                && app.keys.focused
                && !app.banco.active()
                && app.pad_wizard.is_none()
                && !app.controller.closing()
                && app.controller.shared.is_none()
            {
                if let Some(p) = app.pad_check.as_ref().and_then(|c| c.probe.as_ref()) {
                    p.start_roll();
                }
            }
        }
        "pad.select" => {
            let slot = args.num("slot")? as u8;
            if !linked(app) && app.pad_wizard.is_none() {
                app.controller.gamepad.select(slot);
            }
        }
        "pad.forget" => {
            let pads = app.controller.gamepad.pads();
            let Some(p) = pads.into_iter().find(|p| p.active && p.custom) else {
                return DONE;
            };
            if linked(app) {
                return DONE;
            }
            match app.controller.gamepad.set_map(&p.key, None) {
                Ok(()) => app.toast("Perfil borrado · Vuelven los botones de serie", Tone::Info),
                Err(e) => app.toast(fill("No se pudo borrar el perfil: ~", &[&e]), Tone::Danger),
            }
        }
        "pad.steam" => app.confirm_steam(),
        "pad.rumble" => app.controller.gamepad.rumble_pattern(&[(0.8, 300)]),
        "pad.wizard" => wizard(app, args.str("do")?)?,
        _ => return Ok(None),
    }
    DONE
}

#[cfg(test)]
fn scenes() -> Vec<CometaApp> {
    let mut checking = super::interaction::isolated_app();
    checking.pad_check = Some(Default::default());
    vec![checking]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legion_space_rechecks_a_silent_pad_and_home_before_opening() {
        let mut app = crate::app::interaction::isolated_app();
        app.legion_space_hint = Some(true);
        assert_eq!(space_hint(&app), None);
        app.pad_mute = true;
        assert_eq!(space_hint(&app), Some(true));
        app.menu_open = true;
        app.menu_tab = Tab::Pad;
        assert_eq!(space_hint(&app), Some(true));
        app.keys.focused = false;
        command(&mut app, "pad.legion_space", &Args::of(json!({}))).unwrap();
        assert_eq!(app.legion_space_hint, Some(true));
        app.keys.focused = true;
        app.menu_tab = Tab::Replay;
        assert_eq!(space_hint(&app), None);
        app.menu_tab = Tab::Pad;
        app.dry = false;
        assert_eq!(space_hint(&app), None);
        app.dry = true;
        app.snapshot.stage = Stage::Live;
        assert_eq!(space_hint(&app), None);
        command(&mut app, "pad.legion_space", &Args::of(json!({}))).unwrap();
        assert_eq!(app.legion_space_hint, Some(true));
    }

    #[test]
    fn closing_and_reopening_between_polls_drops_the_old_check() {
        let mut app = crate::app::interaction::isolated_app();
        for cockpit in [false, true] {
            app.show_tab(Tab::Pad);
            app.pad_check = Some(Default::default());
            if cockpit {
                app.show_cockpit();
            } else {
                app.show_tab(Tab::Connection);
            }
            app.show_tab(Tab::Pad);
            assert!(app.pad_check.is_none());
        }
    }

    #[test]
    fn pad_check_never_opens_on_an_aircraft_link() {
        let mut app = crate::app::interaction::isolated_app();
        let on = Args::of(json!({"on": true}));
        app.snapshot.stage = Stage::Live;
        app.snapshot.method = "crsf".into();
        command(&mut app, "pad.check", &on).unwrap();
        assert!(app.pad_check.is_none());
        assert!(app.controller.shared.is_none() && app.dry);
    }

    #[cfg(windows)]
    #[test]
    #[ignore = "requires one standard Legion Go controller at rest and no radio"]
    fn legion_offline_check_reads_real_neutral_without_opening_a_session() {
        let mut app = crate::app::interaction::isolated_app();
        app.menu_open = true;
        app.menu_tab = Tab::Pad;
        let until = Instant::now() + Duration::from_secs(5);
        while Instant::now() < until {
            app.poll_gamepad(false);
            if app.legion.active() && app.pad_reading.is_some() && !app.legion.waiting_for_center()
            {
                break;
            }
            std::thread::sleep(Duration::from_millis(12));
        }
        assert!(app.legion.active());
        command(&mut app, "pad.check", &Args::of(json!({"on":true}))).unwrap();
        let until = Instant::now() + Duration::from_secs(5);
        while Instant::now() < until {
            app.poll_gamepad(false);
            if pad(&mut app)["check"]["elrs"]["phase"] == "minimum" {
                break;
            }
            std::thread::sleep(Duration::from_millis(12));
        }
        assert_eq!(pad(&mut app)["check"]["elrs"]["phase"], "minimum");
        assert!(live(&mut app)["pad"].is_object());
        command(&mut app, "pad.roll", &Args::of(json!({}))).unwrap();
        let until = Instant::now() + Duration::from_secs(4);
        while Instant::now() < until {
            std::thread::sleep(Duration::from_millis(12));
            app.poll_gamepad(false);
        }
        let check = pad(&mut app);
        let roll = &check["check"]["elrs"]["roll"];
        eprintln!("offline roll at rest {roll}");
        assert_eq!(roll["state"], "running");
        assert!(roll["polls"].as_u64().unwrap() > 50);
        assert_eq!(
            roll["prompt"],
            if app.settings.mode == 1 {
                crate::i18n::t("Lleva la palanca derecha a la derecha y mantenla ahí.")
            } else if app.settings.invert_throttle {
                crate::i18n::t("Sube solo la palanca izquierda hasta el tope y mantenla ahí.")
            } else {
                crate::i18n::t("Baja solo la palanca izquierda hasta el tope y mantenla ahí.")
            }
        );
        assert!(app.controller.shared.is_none() && app.controller.idle_for_demo() && app.dry);
        command(&mut app, "pad.check", &Args::of(json!({"on":false}))).unwrap();
        assert!(app.pad_check.is_none());
    }

    #[test]
    fn stick_axes_follow_the_mode_and_the_link() {
        let mut app = crate::app::interaction::isolated_app();
        assert_eq!(stick_axes(&app), ["throttle", "yaw", "pitch", "roll"]);
        app.settings.mode = 1;
        // Mode 1 swaps both sticks over Wi-Fi and only the vertical ones over ELRS.
        assert_eq!(stick_axes(&app), ["pitch", "roll", "throttle", "yaw"]);
    }

    #[test]
    fn leaving_the_page_ends_the_assistant_and_frees_the_controller() {
        let mut app = crate::app::interaction::isolated_app();
        app.pad_wizard = Some(Wizard::new("pad".into(), "Pad".into()));
        app.menu_open = false;
        app.tick_pad_wizard();
        assert!(app.pad_wizard.is_none());
    }
}
