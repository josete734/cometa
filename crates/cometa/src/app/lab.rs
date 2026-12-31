//! Two consumers of the same offline F9 model. A map has its own visual
//! bounds. A log has a recorded clock and post-curve stick samples. Neither
//! one owns a driver, the cockpit's simulator, an input device or a timer.
use super::{maps, CometaApp};
use crate::bridge::{Answer, Args, Zone, DONE};
use crate::minimap::maps_revision;
use cometa_core::demo_sim::urban::{stick_for_gas, Frame, Urban};
use serde_json::{json, Value};

const MAP: &str = "maps.meteor";
const LOG: &str = "blackbox.reference";

pub(crate) const ZONE: Zone = Zone {
    open: |_| {},
    slices: &[],
    command,
    #[cfg(test)]
    scenes: Vec::new,
};

pub(crate) fn is_step(name: &str) -> bool {
    matches!(name, MAP | LOG)
}

#[derive(Default)]
pub(super) struct State {
    generation: u32,
    running: Option<Box<Exercise>>,
}

struct Exercise {
    origin: Origin,
    sequence: u32,
    model: Urban,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Origin {
    Map(u64),
    Log,
}

impl Origin {
    fn allowed(self, app: &CometaApp) -> bool {
        if app.asking() || app.capture_devices.open_after_scan {
            return false;
        }
        match self {
            Self::Map(revision) => maps::can_rehearse(app) && revision == maps_revision(),
            Self::Log => {
                app.on_connect_page() && app.simulator_tab() && maps::offline_for_maps(app)
            }
        }
    }
}

impl CometaApp {
    /// A page replacement also retires the old sequence, even on the same tab.
    pub(crate) fn leave_lab(&mut self) {
        self.lab.running = None;
    }
}

pub(crate) fn invalidate(app: &mut CometaApp) {
    if app
        .lab
        .running
        .as_ref()
        .is_some_and(|run| !run.origin.allowed(app))
    {
        app.leave_lab();
    }
}

fn display(f: Frame) -> Value {
    json!({
        "t": f.t, "east": f.east, "north": f.north, "up": f.up,
        "yaw": f.yaw, "pitch": f.pitch, "roll": f.roll,
        "gx": f.gx, "gy": f.gy, "gz": f.gz,
        "throttle": f.throttle, "voltage": f.voltage, "steady": f.steady_volts, "soc": f.soc,
        "rc": f.rc, "gas": f.rc[1],
        "speed": f.speed, "climb": f.climb, "ended": f.ended,
    })
}

/// No coordinates, stick echoes or headers are needed to draw a log.
fn instruments(f: Frame) -> [f64; 8] {
    [f.t, f.roll, f.pitch, f.yaw, f.voltage, f.gx, f.gy, f.gz]
}

fn begin(args: &Args, origin: Origin) -> Result<Option<Urban>, String> {
    let angle = args.bool("angle")?;
    let yaw = args.num("yaw")?;
    if yaw.abs() > 360. {
        return Ok(None);
    }
    Ok(match origin {
        Origin::Map(_) => Urban::new(args.num("height")?, yaw, angle),
        // The recording can seed attitude, never GPS, altitude or identity.
        Origin::Log => Urban::instruments(yaw, args.num("pitch")?, args.num("roll")?, angle),
    })
}

fn command(app: &mut CometaApp, name: &str, args: &Args) -> Answer {
    let origin = match name {
        MAP => Origin::Map(maps_revision()),
        LOG => Origin::Log,
        _ => return Ok(None),
    };
    invalidate(app);
    if !origin.allowed(app) {
        return DONE;
    }
    let op = args.str("op")?;
    if op == "start" {
        if let Origin::Map(revision) = origin {
            if args.get::<u64>("revision")? != revision {
                return DONE;
            }
        }
        let Some(model) = begin(args, origin)? else {
            return DONE;
        };
        app.lab.generation = app.lab.generation.wrapping_add(1).max(1);
        let frame = model.frame();
        app.lab.running = Some(Box::new(Exercise {
            origin,
            sequence: 0,
            model,
        }));
        let initial = match origin {
            Origin::Map(_) => display(frame),
            Origin::Log => json!(instruments(frame)),
        };
        return Ok(Some(
            json!({"run": app.lab.generation, "seq": 0, "frame": initial}),
        ));
    }
    let run = args.get::<u32>("run")?;
    let Some(exercise) = app
        .lab
        .running
        .as_mut()
        .filter(|x| x.origin == origin && run == app.lab.generation)
    else {
        return DONE;
    };
    if op == "close" {
        app.leave_lab();
        return DONE;
    }
    let seq = args.get::<u32>("seq")?;
    if op != "advance"
        || exercise.sequence.checked_add(1) != Some(seq)
        || exercise.model.frame().ended
    {
        return DONE;
    }
    let reply = match origin {
        Origin::Map(_) => {
            let dt = args.num("dt")?;
            let controls = args.get::<[f64; 4]>("sticks")?;
            let Some(frame) = exercise.model.advance(dt, controls) else {
                return DONE;
            };
            json!({"run": run, "seq": seq, "frame": display(frame)})
        }
        Origin::Log => {
            // Validate the entire packet *before* changing the model. Bound
            // both the response and simulated work per turn of the event loop.
            if !matches!(args.list_len("steps"), Some(1..=128)) {
                return DONE;
            }
            let rows = args.get::<Vec<[f64; 5]>>("steps")?;
            let seconds: f64 = rows.iter().map(|r| r[0]).sum();
            if seconds > 1.25
                || exercise.model.frame().t + seconds > 180.000001
                || !rows.iter().all(|&[dt, yaw, gas, roll, pitch]| {
                    dt > 0.
                        && dt <= 0.1
                        && (0.0..=1.0).contains(&gas)
                        && [yaw, roll, pitch].iter().all(|n| (-1.0..=1.0).contains(n))
                })
            {
                return DONE;
            }
            let mut out = Vec::with_capacity(rows.len());
            for [dt, yaw, gas, roll, pitch] in rows {
                let Some(next) = exercise
                    .model
                    .advance(dt, [yaw, stick_for_gas(gas), roll, pitch])
                else {
                    app.leave_lab();
                    return DONE;
                };
                out.push(instruments(next));
                if next.ended {
                    break;
                }
            }
            json!({"run":run,"seq":seq,"rows":out,"ended":exercise.model.frame().ended})
        }
    };
    exercise.sequence = seq;
    Ok(Some(reply))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::interaction::{isolated_app, with_reading};
    use crate::app::Tab;
    use cometa_core::session::{Snapshot, Stage};

    fn ask(app: &mut CometaApp, name: &str, a: Value) -> Value {
        command(app, name, &Args::of(a)).unwrap().unwrap()
    }

    fn city() -> Value {
        json!({"op":"start","revision":maps_revision(),"angle":true,"height":18.,"yaw":35.})
    }

    fn log() -> Value {
        json!({"op":"start","angle":true,"roll":0.,"pitch":0.,"yaw":0.})
    }

    fn open_sim_tab() -> CometaApp {
        let mut app = isolated_app();
        app.connect_brand = "sim".into();
        app.menu_open = true;
        app.menu_tab = Tab::Connection;
        app
    }

    #[test]
    fn log_replay_works_on_the_home_screen_until_the_visible_page_changes() {
        let mut app = open_sim_tab();
        // Home also shows Connection when the overlay is closed, whatever
        // page the menu last had selected.
        app.menu_open = false;
        app.menu_tab = Tab::Settings;
        assert!(app.on_connect_page());
        let run = ask(&mut app, LOG, log());
        assert!(run["run"].is_u64());
        let step = json!({
            "op": "advance", "run": run["run"], "seq": 1,
            "steps": [[0.01, 0., 0.4, 0., 0.]]
        });
        assert_eq!(ask(&mut app, LOG, step.clone())["seq"], 1);
        app.menu_open = true;
        assert!(!app.on_connect_page());
        assert!(ask(&mut app, LOG, log()).is_null());
        assert!(app.lab.running.is_none());
        app.menu_open = false;
        assert!(ask(&mut app, LOG, step).is_null());
        app.snapshot.stage = Stage::Connecting;
        assert!(ask(&mut app, LOG, log()).is_null());
    }

    #[test]
    fn an_explicit_ground_disconnect_returns_to_offline_practice() {
        let mut app = open_sim_tab();
        app.disconnect();
        app.pre_frame();
        assert_eq!(app.banner_stage, "disconnected");
        assert!(app.controller.idle_for_demo() && !app.maybe_flying());
        assert!(matches!(
            app.lesson_source(),
            crate::autopilot::Source::Offline
        ));
        app.banner_stage = "disconnecting".into();
        assert!(ask(&mut app, LOG, log()).is_null());
        app.toggle_demo();
        assert!(app.demo.is_none());
        app.pre_frame();
        assert!(ask(&mut app, LOG, log())["run"].is_number());
        app.map_studio.open = true;
        assert!(ask(&mut app, MAP, city())["run"].is_number());
        app.map_studio.open = false;
        app.toggle_demo();
        assert!(app.demo.is_some() && app.controller.idle_for_demo());
        invalidate(&mut app);
        assert!(app.lab.running.is_none());
        app.toggle_demo();
        assert!(app.demo.is_none() && app.dry && app.snapshot.dry);
    }

    #[test]
    fn detaching_with_unknown_flight_state_does_not_authorise_a_demo() {
        let mut app = open_sim_tab();
        app.snapshot.stage = Stage::Disconnected;
        app.snapshot.flew_this_session = true;
        app.snapshot.osd = None;
        assert!(app.maybe_flying());
        app.toggle_demo();
        assert!(app.demo.is_none());
        app.disconnect_controller();
        app.pre_frame();
        assert!(app.controller.idle_for_demo());
        app.disconnect();
        app.pre_frame();
        assert!(!matches!(
            app.lesson_source(),
            crate::autopilot::Source::Offline
        ));
        assert!(ask(&mut app, LOG, log()).is_null());
        app.map_studio.open = true;
        assert!(ask(&mut app, MAP, city()).is_null());
        app.map_studio.open = false;
        app.toggle_demo();
        assert!(app.demo.is_none());
    }

    #[test]
    fn a_cancelled_or_failed_retry_cannot_clear_an_inflight_cut() {
        for cancel in [true, false] {
            let mut app = open_sim_tab();
            app.snapshot.stage = Stage::Disconnected;
            app.snapshot.flew_this_session = true;
            app.snapshot.osd = None;
            assert!(app.maybe_flying());
            app.run_confirm(crate::app::ConfirmAction::DisconnectInFlight);
            app.pre_frame();
            assert!(!app.can_start_demo());
            // Only replay controller states. No network session is created.
            app.controller.set_banner("connecting", "");
            app.pre_frame();
            if cancel {
                app.disconnect();
            } else {
                app.controller.set_banner("error", "");
            }
            app.pre_frame();
            assert!(app.controller.idle_for_demo() && !app.maybe_flying());
            assert!(!app.can_start_demo(), "cancel = {cancel}");
            assert!(!matches!(
                app.lesson_source(),
                crate::autopilot::Source::Offline
            ));
            assert!(ask(&mut app, LOG, log()).is_null());
            app.map_studio.open = true;
            assert!(ask(&mut app, MAP, city()).is_null());
            app.map_studio.open = false;
            app.toggle_demo();
            assert!(app.demo.is_none());
        }
    }

    #[test]
    fn a_first_cancel_still_allows_practice() {
        let mut app = open_sim_tab();
        app.controller.set_banner("connecting", "");
        app.pre_frame();
        assert!(!app.can_start_demo());
        app.disconnect();
        app.pre_frame();
        assert!(app.can_start_demo());
        assert!(ask(&mut app, LOG, log())["run"].is_number());
    }

    #[test]
    fn clearing_a_cut_needs_fresh_ground_evidence_from_the_interrupted_link() {
        let mut app = open_sim_tab();
        let mut ground = cometa_core::demo::demo_snapshot();
        ground.method = "wifi".into();
        ground.serial_hex = "abcd".into();
        ground.stage = Stage::Live;
        ground.osd_age_s = Some(0.1);
        ground.link_age_s = Some(0.1);
        ground.taking_off = false;
        let osd = ground.osd.as_mut().unwrap();
        osd.on_ground = true;
        osd.in_air = false;
        osd.motor_on = false;
        app.snapshot = ground.clone();
        app.snapshot.osd.as_mut().unwrap().in_air = true;
        app.run_confirm(crate::app::ConfirmAction::DisconnectInFlight);
        let cut = app.interrupted_flights.first().unwrap();
        assert!(cut.grounded(&ground));
        // The Neo can return through another transport. Its on_ground bit is
        // unreliable, so the driver uses the fresh air and motor flags.
        let mut neo = ground.clone();
        neo.osd.as_mut().unwrap().on_ground = false;
        assert!(cut.grounded(&neo));
        for transport in ["ble", "udp"] {
            neo.method = transport.into();
            assert!(cut.grounded(&neo));
            neo.serial_hex.clear();
            assert!(!cut.grounded(&neo));
            neo.serial_hex = ground.serial_hex.clone();
        }
        let unidentified = crate::app::InterruptedFlight {
            method: "wifi".into(),
            serial: String::new(),
        };
        assert!(!unidentified.grounded(&neo));
        let mav = crate::app::InterruptedFlight {
            method: "mavlink".into(),
            serial: ground.serial_hex.clone(),
        };
        neo.method = "mavlink".into();
        assert!(!mav.grounded(&neo));
        neo.osd.as_mut().unwrap().on_ground = true;
        assert!(mav.grounded(&neo));
        for bad in [None, Some(-0.1), Some(f64::NAN), Some(60.)] {
            let mut s = ground.clone();
            s.link_age_s = bad;
            assert!(!cut.grounded(&s));
            let mut s = ground.clone();
            s.osd_age_s = bad;
            assert!(!cut.grounded(&s));
        }
        let changes: [fn(&mut Snapshot); 9] = [
            |s| s.stage = Stage::Disconnected,
            |s| s.method = "mavlink".into(),
            |s| s.serial_hex.clear(),
            |s| s.serial_hex = "1234".into(),
            |s| s.landing_active = true,
            |s| s.taking_off = true,
            |s| s.osd = None,
            |s| s.osd.as_mut().unwrap().motor_on = true,
            |s| s.osd.as_mut().unwrap().in_air = true,
        ];
        for change in changes {
            let mut s = ground.clone();
            change(&mut s);
            assert!(!cut.grounded(&s));
        }
        // A cached view is never a substitute for a current driver reading.
        app.snapshot = ground.clone();
        app.disconnect();
        app.pre_frame();
        assert!(!app.can_start_demo());

        // The previous view on screen can be newer than the link's OSD.
        for stale in [true, false] {
            let mut current = ground.clone();
            if stale {
                current.osd_age_s = None;
            }
            with_reading(&mut app, current);
            app.snapshot = ground.clone();
            app.disconnect();
            app.pre_frame();
            assert_eq!(app.can_start_demo(), !stale);
        }
        assert!(ask(&mut app, LOG, log())["run"].is_number());
    }

    #[test]
    fn practice_waits_for_each_interrupted_aircraft_in_either_order() {
        let mut neo = cometa_core::demo::demo_snapshot();
        neo.method = "wifi".into();
        neo.stage = Stage::Live;
        neo.serial_hex = "abcd".into();
        neo.link_age_s = Some(0.1);
        neo.osd_age_s = Some(0.1);
        let osd = neo.osd.as_mut().unwrap();
        osd.on_ground = true;
        osd.in_air = false;
        osd.motor_on = false;
        let mut other = neo.clone();
        other.serial_hex = "dcba".into();
        let meteor = Snapshot {
            method: "crsf".into(),
            stage: Stage::Live,
            link_age_s: Some(0.1),
            dry: true,
            fc_mode: Some("STAB*".into()),
            ..Default::default()
        };
        for second in [other, meteor] {
            for reverse in [false, true] {
                let mut app = open_sim_tab();
                for aircraft in [&neo, &second] {
                    app.snapshot = aircraft.clone();
                    app.snapshot.flew_this_session = true;
                    app.snapshot.osd = None;
                    assert!(app.maybe_flying());
                    app.run_confirm(crate::app::ConfirmAction::DisconnectInFlight);
                    app.pre_frame();
                }
                let (first, last) = if reverse {
                    (&second, &neo)
                } else {
                    (&neo, &second)
                };
                for (aircraft, ready) in [(first, false), (first, false), (last, true)] {
                    with_reading(&mut app, aircraft.clone());
                    app.pre_frame();
                    app.disconnect();
                    app.pre_frame();
                    assert_eq!(app.can_start_demo(), ready);
                    if !ready {
                        assert!(ask(&mut app, LOG, log()).is_null());
                        app.toggle_demo();
                        assert!(app.demo.is_none());
                    }
                }
            }
        }
    }

    #[test]
    fn a_named_neo_and_an_unknown_link_need_separate_ground_reports() {
        let mut app = open_sim_tab();
        let mut ground = cometa_core::demo::demo_snapshot();
        ground.method = "wifi".into();
        ground.serial_hex = "abcd".into();
        ground.stage = Stage::Live;
        ground.link_age_s = Some(0.1);
        ground.osd_age_s = Some(0.1);
        let osd = ground.osd.as_mut().unwrap();
        osd.on_ground = true;
        osd.in_air = false;
        osd.motor_on = false;
        // The same known Neo can be interrupted on two transports. The
        // later unidentified interruption cannot be attributed to it.
        for (method, serial) in [("wifi", "abcd"), ("ble", "abcd"), ("wifi", "")] {
            app.snapshot = ground.clone();
            app.snapshot.method = method.into();
            app.snapshot.serial_hex = serial.into();
            app.snapshot.flew_this_session = true;
            app.snapshot.osd = None;
            app.run_confirm(crate::app::ConfirmAction::DisconnectInFlight);
            app.pre_frame();
        }
        assert_eq!(app.interrupted_flights.len(), 2);
        with_reading(&mut app, ground.clone());
        app.pre_frame();
        app.disconnect();
        app.pre_frame();
        assert!(!app.can_start_demo());
        assert_eq!(app.interrupted_flights.len(), 1);
        assert!(app.interrupted_flights[0].serial.is_empty());
        ground.serial_hex.clear();
        with_reading(&mut app, ground);
        app.pre_frame();
        app.disconnect();
        app.pre_frame();
        assert!(app.can_start_demo());
    }

    #[test]
    fn a_lost_mavlink_heartbeat_does_not_forget_the_observed_system() {
        let mut app = open_sim_tab();
        let mut ground = cometa_core::demo::demo_snapshot();
        ground.method = "mavlink".into();
        ground.serial_hex = "sys1".into();
        ground.stage = Stage::Live;
        ground.osd_age_s = Some(0.1);
        ground.link_age_s = Some(0.1);
        ground.flew_this_session = false;
        let osd = ground.osd.as_mut().unwrap();
        osd.on_ground = true;
        osd.in_air = false;
        osd.motor_on = false;
        let mut flight = ground.clone();
        flight.flew_this_session = true;
        let osd = flight.osd.as_mut().unwrap();
        osd.on_ground = false;
        osd.in_air = true;
        with_reading(&mut app, flight.clone());
        app.pre_frame();
        assert!(app.maybe_flying());
        // The MAVLink driver hides the system id while the heartbeat is lost.
        flight.stage = Stage::Connecting;
        flight.link_age_s = Some(8.);
        flight.serial_hex.clear();
        flight.osd = None;
        let session = app.controller.session.as_ref().unwrap().shared();
        *cometa_core::sync::lock(&session.snapshot) = flight;
        app.pre_frame();
        app.pre_frame();
        assert!(app.snapshot.serial_hex.is_empty());
        app.disconnect();
        assert!(app.asking());
        app.answer_confirm(app.confirm_id, true);
        app.pre_frame();
        let mut other = ground.clone();
        other.serial_hex = "sys2".into();
        with_reading(&mut app, other);
        app.pre_frame();
        app.disconnect();
        app.pre_frame();
        assert!(!app.can_start_demo());
        with_reading(&mut app, ground);
        app.pre_frame();
        app.disconnect();
        app.pre_frame();
        assert!(app.can_start_demo());
        // A later unidentified session cannot inherit the earlier identity.
        app.snapshot.method = "mavlink".into();
        app.snapshot.flew_this_session = true;
        app.run_confirm(crate::app::ConfirmAction::DisconnectInFlight);
        assert!(app.interrupted_flights[0].serial.is_empty());
    }

    #[test]
    fn dropping_the_radio_cannot_replace_a_disarmed_fc_report() {
        let mut app = open_sim_tab();
        let mut drone = Snapshot {
            method: "crsf".into(),
            stage: Stage::Live,
            dry: true,
            fc_mode: Some("STAB".into()),
            link_age_s: Some(0.05),
            ..Default::default()
        };
        with_reading(&mut app, drone.clone());
        app.pre_frame();
        assert!(app.maybe_flying());
        let session = app.controller.session.as_ref().unwrap().shared();
        drone.stage = Stage::Error;
        drone.link_age_s = None;
        drone.fc_mode = None;
        *cometa_core::sync::lock(&session.snapshot) = drone.clone();
        app.pre_frame();
        assert!(app.maybe_flying());
        (crate::app::connect::ZONE.command)(&mut app, "connect.release", &Args::of(json!({})))
            .unwrap();
        assert!(app.controller.session.is_some());
        app.disconnect();
        assert!(app.asking());
        app.answer_confirm(app.confirm_id, true);
        app.pre_frame();
        assert!(!app.can_start_demo());
        drone.stage = Stage::Live;
        drone.link_age_s = Some(0.1);
        drone.fc_mode = Some("STAB*".into());
        with_reading(&mut app, drone);
        app.pre_frame();
        app.disconnect();
        app.pre_frame();
        assert!(app.can_start_demo());
    }

    #[test]
    fn only_a_current_fc_report_can_replace_an_observed_arm() {
        let mut app = open_sim_tab();
        let mut drone = Snapshot {
            method: "crsf".into(),
            stage: Stage::Live,
            dry: true,
            fc_mode: Some("STAB".into()),
            link_age_s: Some(0.1),
            ..Default::default()
        };
        with_reading(&mut app, drone.clone());
        app.pre_frame();
        assert!(app.maybe_flying());
        let session = app.controller.session.as_ref().unwrap().shared();
        drone.fc_mode = Some("STAB*".into());
        for age in [None, Some(12.), Some(0.1)] {
            drone.link_age_s = age;
            *cometa_core::sync::lock(&session.snapshot) = drone.clone();
            app.pre_frame();
            assert_eq!(app.maybe_flying(), age != Some(0.1));
        }
        app.disconnect();
        app.pre_frame();
        assert!(app.can_start_demo());
    }

    #[test]
    fn cancellation_before_the_first_banner_is_still_a_ground_cancel() {
        let mut app = open_sim_tab();
        app.controller.set_banner("disconnected", "");
        app.controller
            .connecting
            .store(true, std::sync::atomic::Ordering::SeqCst);
        app.pre_frame();
        assert!(!app.can_start_demo());
        app.disconnect();
        app.pre_frame();
        assert!(app.can_start_demo());
    }

    #[test]
    fn a_late_confirmation_uses_the_current_live_ground_report() {
        let mut app = open_sim_tab();
        app.snapshot = cometa_core::demo::demo_snapshot();
        app.snapshot.method = "wifi".into();
        app.snapshot.stage = Stage::Live;
        app.snapshot.serial_hex = "abcd".into();
        app.snapshot.link_age_s = Some(0.1);
        app.snapshot.osd_age_s = Some(0.1);
        let osd = app.snapshot.osd.as_mut().unwrap();
        osd.on_ground = true;
        osd.motor_on = false;
        osd.in_air = false;
        let current = app.snapshot.clone();
        with_reading(&mut app, current);
        assert!(!app.maybe_flying());
        app.run_confirm(crate::app::ConfirmAction::DisconnectInFlight);
        app.pre_frame();
        assert!(app.can_start_demo());
    }

    #[test]
    fn elrs_cut_needs_an_explicit_disarmed_mode_and_a_safe_link() {
        let mut app = open_sim_tab();
        app.snapshot.method = "crsf".into();
        app.snapshot.dry = false;
        app.run_confirm(crate::app::ConfirmAction::DisconnectInFlight);
        let cut = app.interrupted_flights.first().unwrap();
        let mut s = app.snapshot.clone();
        s.stage = Stage::Live;
        s.link_age_s = Some(0.02);
        s.fc_mode = Some("STAB*".into());
        assert!(!cut.grounded(&s));
        s.dry = true;
        assert!(cut.grounded(&s));
        s.crsf_gas.awaiting_disarm = true;
        assert!(!cut.grounded(&s));
        s.crsf_gas.awaiting_disarm = false;
        for mode in [Some("STAB"), Some("!FS!"), None] {
            s.fc_mode = mode.map(str::to_owned);
            assert!(!cut.grounded(&s));
        }
    }

    #[test]
    fn one_model_only_on_the_right_offline_page_and_revision() {
        let mut app = open_sim_tab();
        assert_eq!(ask(&mut app, MAP, city()), Value::Null);
        let id = ask(&mut app, LOG, log())["run"].as_u64().unwrap();
        app.menu_open = false;
        app.map_studio.open = true;
        assert_eq!(ask(&mut app, LOG, log()), Value::Null);
        assert!(app.lab.running.is_none());
        let mut old = city();
        old["revision"] = json!(maps_revision() + 100);
        assert_eq!(ask(&mut app, MAP, old), Value::Null);
        let run = ask(&mut app, MAP, city());
        assert_ne!(run["run"], id);
        let mut advance = json!({
            "op":"advance","run":run["run"],"seq":1,"dt":0.025,
            "sticks":[0.0,run["frame"]["throttle"],0.0,0.2]
        });
        let mut stale = advance.clone();
        stale["run"] = id.into();
        assert!(ask(&mut app, MAP, stale).is_null());
        let next = ask(&mut app, MAP, advance.clone());
        assert!(next["frame"]["t"].as_f64().unwrap() > 0.);
        assert!(next["frame"]["pitch"].as_f64().unwrap() < 0.);
        assert!(ask(&mut app, MAP, advance.clone()).is_null());
        advance["seq"] = 2.into();
        advance["dt"] = 0.101.into();
        assert!(ask(&mut app, MAP, advance.clone()).is_null());
        advance["dt"] = 0.02.into();
        assert_eq!(ask(&mut app, MAP, advance)["seq"], 2);
        assert!(app.demo.is_none());
        assert!(!app.controller.busy());
        assert!(app.snapshot.dry);
        assert!(app.map_studio.open);
        app.map_studio.open = false;
        invalidate(&mut app);
        assert!(app.lab.running.is_none());
    }

    #[test]
    fn neither_simulator_can_cross_a_pending_or_open_link() {
        for name in [MAP, LOG] {
            for stage in [Stage::Connecting, Stage::Live, Stage::Error] {
                let mut app = open_sim_tab();
                app.map_studio.open = name == MAP;
                app.menu_open = name == LOG;
                let start = if name == LOG { log() } else { city() };
                assert!(ask(&mut app, name, start.clone())["run"].is_number());
                app.snapshot.stage = stage;
                invalidate(&mut app);
                assert!(app.lab.running.is_none());
                assert!(ask(&mut app, name, start.clone()).is_null());
                app.snapshot.stage = Stage::Disconnected;
                app.banner_stage = "connecting".into();
                assert!(ask(&mut app, name, start.clone()).is_null());
                app.banner_stage = "idle".into();
                app.capture_devices.open_after_scan = true;
                assert!(ask(&mut app, name, start.clone()).is_null());
                app.capture_devices.open_after_scan = false;
                app.leaving = true;
                assert!(ask(&mut app, name, start).is_null());
                assert!(app.demo.is_none());
                assert!(!app.controller.busy());
            }
        }
    }

    #[test]
    fn invalid_and_repeated_packets_never_advance_the_log_model() {
        let mut app = open_sim_tab();
        let start = ask(&mut app, LOG, log());
        let id = &start["run"];
        assert!(id.is_number());
        assert_eq!(start["frame"].as_array().unwrap().len(), 8);
        let good = [0.01, 0., 0.293, 0., 0.15];
        let packet = |steps: Vec<[f64; 5]>| json!({"op":"advance","run":id,"seq":1,"steps":steps});
        for steps in [
            vec![],
            vec![good; 129],
            vec![good; 126],
            vec![good, [0.01, 0., 1.1, 0., 0.]],
            vec![good, [0.01, 0., 0.1, -2., 0.]],
            vec![[0.101, 0., 0., 0., 0.]],
        ] {
            assert!(ask(&mut app, LOG, packet(steps)).is_null());
            assert_eq!(app.lab.running.as_ref().unwrap().model.frame().t, 0.);
        }
        let a = ask(&mut app, LOG, packet(vec![good; 100]));
        let first = &a["rows"][0];
        let last = &a["rows"][99];
        assert!((first[0].as_f64().unwrap() - 0.01).abs() < 1e-8);
        assert!((last[0].as_f64().unwrap() - 1.).abs() < 1e-8);
        assert!(last[2].as_f64().unwrap() < 0.);
        assert_eq!(last.as_array().unwrap().len(), 8);
        assert!(ask(&mut app, LOG, packet(vec![good; 100])).is_null());
        let again = ask(&mut app, LOG, log());
        assert_ne!(again["run"], *id);
        assert!(ask(&mut app, LOG, json!({"op":"close","run":id})).is_null());
        let mut b = packet(vec![good; 100]);
        b["run"] = again["run"].clone();
        assert_eq!(a["rows"], ask(&mut app, LOG, b)["rows"]);
        app.leave_lab();
        assert!(app.lab.running.is_none());
        assert!(!app.controller.busy());
    }

    #[test]
    fn idle_log_lead_in_is_not_a_fall_from_an_invented_height() {
        let mut app = open_sim_tab();
        for angle in [true, false] {
            let mut start = log();
            start["angle"] = angle.into();
            let id = ask(&mut app, LOG, start)["run"].clone();
            for seq in 1..=12 {
                let gas = if seq <= 11 { 0. } else { 0.3 };
                let steps = vec![[0.1, 0., gas, 0., 0.]; 10];
                let reply = ask(
                    &mut app,
                    LOG,
                    json!({"op":"advance","run":id,"seq":seq,"steps":steps}),
                );
                assert_eq!(reply["ended"], false);
                assert_eq!(reply["rows"].as_array().unwrap().len(), 10);
                assert!((reply["rows"][9][0].as_f64().unwrap() - f64::from(seq)).abs() < 1e-6);
                for sample in reply["rows"].as_array().unwrap() {
                    for axis in [5, 6] {
                        assert!(sample[axis].as_f64().unwrap().abs() < 0.5);
                    }
                }
            }
        }
    }

    #[test]
    fn log_replay_is_never_an_action_on_the_usb_bench() {
        let mut app = open_sim_tab();
        for brand in ["betaflight", "betafpv", "mavlink", "dji"] {
            app.connect_brand = brand.into();
            assert!(ask(&mut app, LOG, log()).is_null());
        }
        app.connect_brand = "sim".into();
        for angle in [true, false] {
            let mut start = log();
            start["angle"] = angle.into();
            start["yaw"] = 361.0.into();
            assert!(ask(&mut app, LOG, start.clone()).is_null());
            start["yaw"] = 0.into();
            start["roll"] = 181.into();
            assert!(ask(&mut app, LOG, start).is_null());
        }
        let run = ask(&mut app, LOG, log());
        assert_eq!(run["seq"], 0);
        app.menu_tab = Tab::Autopilot;
        invalidate(&mut app);
        assert!(app.lab.running.is_none());
        assert!(app.demo.is_none());
    }
}
