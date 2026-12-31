//! The settings: each one with its limits, its value and its effect.
use super::*;
use crate::bridge::{act, slice, Answer, Args, Zone, DONE};
use crate::i18n::text;
use cometa_core::batteries::BatteryHealth;
use cometa_core::demo_sim::SimProfile;
use cometa_core::settings::{FlightProfile, LIMITS};
use serde_json::{json, Map, Value};

pub(crate) const ZONE: Zone = Zone {
    open: |_| {},
    slices: &[
        slice("settings", 250, settings),
        slice("flight_setup", 100, flight),
        slice("safety", 250, safety),
        slice("video_setup", 250, video),
        slice("sim_setup", 100, simulator),
    ],
    command,
    #[cfg(test)]
    scenes,
};

/// What these pages keep between visits: the profiles, so no slice reads the disk.
pub(crate) struct State {
    profiles: Vec<FlightProfile>,
    own: Vec<String>,
    /// Times the log was cleared: a page holding its lines drops them.
    pub(crate) cleared: u32,
}

impl State {
    pub(crate) fn new(settings_path: &std::path::Path) -> Self {
        Self {
            profiles: cometa_core::settings::load_profiles(settings_path),
            own: cometa_core::settings::custom_profile_names(settings_path),
            cleared: 0,
        }
    }
}

/// Points of the response curve, from full left to full right.
const CURVE: i32 = 100;

/// What any page may change by its key. The rest have rules of their own, or do
/// more than change a value, and go through their own commands.
const PLAIN: [&str; 35] = [
    "gain",
    "expo",
    "deadzone",
    "mode",
    "invert_throttle",
    "invert_yaw",
    "invert_pitch",
    "invert_roll",
    "batt_land_soc",
    "geofence_alt_m",
    "geofence_dist_m",
    "geofence_land",
    "gps_takeoff_min",
    "gps_stable_s",
    "alert_sound",
    "sound_volume",
    "hud",
    "video_fill",
    "performance",
    "fast_render",
    "capture_link",
    "reduced_motion",
    "ui_zoom",
    "check_updates",
    "detect_conf",
    "detect_mode",
    "detect_sound",
    "detect_vibration",
    "enaire_show",
    "enaire_aero",
    "enaire_urbano",
    "enaire_infra",
    "weather_enabled",
    "weather_block_takeoff",
    "traffic_enabled",
];

fn settings(app: &mut CometaApp) -> Value {
    let all = serde_json::to_value(&app.settings).unwrap_or_default();
    let values: Map<_, _> = PLAIN
        .iter()
        .map(|key| ((*key).to_owned(), all[key].clone()))
        .collect();
    let limits: Map<_, _> = LIMITS
        .iter()
        .filter(|(key, _)| PLAIN.contains(key))
        .map(|(key, limits)| ((*key).to_owned(), json!(limits)))
        .collect();
    json!({"values": values, "limits": limits})
}

/// The stick's answer as the drone gets it, sampled from the functions that fly it.
fn response(app: &CometaApp, x: f64) -> f64 {
    let s = &app.settings;
    if app.is_elrs() {
        return cometa_core::drivers::crsf::lateral_response(
            x,
            s.deadzone,
            s.gain,
            s.expo,
            app.crsf_angle_curve,
        );
    }
    let axis = cometa_core::flight::apply_deadzone(x, s.deadzone);
    if app.own_rates() {
        return axis;
    }
    let channel = cometa_core::flight::axes_to_channels([axis, 0., 0., 0.], s.expo, s.gain)[0];
    let reach = cometa_core::flight::CH_MAX - cometa_core::flight::CH_CENTER;
    (f64::from(channel) - f64::from(cometa_core::flight::CH_CENTER)) / f64::from(reach)
}

/// The built-in profiles are kept by an id; the pilot reads a name.
fn profile_name(name: &str) -> String {
    match name {
        "primer-vuelo" => text("Primer vuelo"),
        "fauna" => text("Fauna"),
        "bosque" => text("Bosque"),
        other => other.to_owned(),
    }
}

fn flight(app: &mut CometaApp) -> Value {
    let curve: Vec<f64> = (-CURVE / 2..=CURVE / 2)
        .map(|i| response(app, f64::from(i) * 2. / f64::from(CURVE)))
        .map(|y| (y * 1000.).round() / 1000.)
        .collect();
    let now = app.settings.flight_profile().fields;
    let profiles: Vec<_> = app
        .panel
        .profiles
        .iter()
        .map(|p| {
            let f = p.fields;
            json!({
                "id": p.name,
                "name": profile_name(&p.name),
                "own": app.panel.own.contains(&p.name),
                "current": f == now,
                "gain": f.gain,
                "battery": f.batt_land_soc,
                "height": f.geofence_alt_m,
                "distance": f.geofence_dist_m,
                "vision": f.detect,
            })
        })
        .collect();
    json!({
        "curve": curve,
        "axes": super::pad::stick_axes(app),
        "profiles": profiles,
        "own_rates": app.own_rates(),
        "demo": app.demo.is_some(),
    })
}

fn safety(app: &mut CometaApp) -> Value {
    let active = app.batteries.active().map(|p| p.id.clone());
    let batteries: Vec<_> = app
        .batteries
        .packs
        .iter()
        .map(|p| {
            json!({
                "id": p.id,
                "name": p.name,
                "cells": p.cells,
                "mah": p.capacity_mah,
                "cycles": p.cycles,
                "chemistry": p.chemistry,
                "charge": p.charge,
                "reminder": p.full_for_two_days(),
                "min_cell": p.min_cell_mv.map(|mv| f64::from(mv) / 1000.),
                "health": text(p.health().label()),
                "resistance": p.resistance().map(|(mohm, change)| json!({"mohm": mohm, "change": change})),
                "runs": p.runs,
                "measurements": p.measurements,
                "tone": match p.health() {
                    BatteryHealth::Good => "ok",
                    BatteryHealth::Watch => "warn",
                    BatteryHealth::Retire => "danger",
                },
                "active": active.as_deref() == Some(p.id.as_str()),
            })
        })
        .collect();
    json!({
        "no_gps": app.settings.allow_no_gps_flight,
        "batteries": batteries,
        "battery_locked": app.battery_locked(),
        "demo": app.demo.is_some(),
    })
}

/// The names the cockpit gives the parts of the viewer, in the order `Layout` keeps.
const PARTS: [&str; 8] = [
    "heading", "horizon", "speed", "height", "battery", "summary", "link", "map",
];

fn video(app: &mut CometaApp) -> Value {
    let layout = app.layout.current();
    let parts: Vec<_> = PARTS
        .iter()
        .enumerate()
        .map(|(i, id)| {
            let [x, y] = layout.anchor(i);
            json!({"id": id, "name": text(crate::layout::NAMES[i]), "x": x, "y": y, "on": layout.enabled(i)})
        })
        .collect();
    let drops = app.hevc_drops().map(|d| {
        json!({"original": d.original, "queue": d.queue, "waiting": d.waiting, "replaced": d.replaced})
    });
    json!({
        "parts": parts,
        "dual": app.layout.dual,
        "csv": app.snapshot.csv_active,
        "drops": drops,
        "viewer": act(
            &text("Ver a pantalla completa"),
            app.video_live,
            (!app.video_live).then(|| text("Esperando señal de vídeo")),
        ),
    })
}

fn pack_practice(d: &DemoState) -> bool {
    d.sim.profile() == SimProfile::MeteorElrs && !d.sim.workshop() && d.free_brake_profile()
}

fn simulator(app: &mut CometaApp) -> Value {
    let linked = app.demo.is_none() && super::connect::current_link(app).is_some();
    let grabbing = app.demo.is_none() && app.capture.is_some();
    let demo = app.demo.as_ref();
    let craft = demo.map_or(app.sim_craft, |d| d.sim.profile());
    let crafts = [
        (SimProfile::Assisted, "neo", "Neo, estable"),
        (SimProfile::MeteorElrs, "gas", "Meteor75, gas manual"),
        (SimProfile::WhoopAngle, "angle", "Meteor75, Angle"),
        (SimProfile::WhoopAcro, "acro", "Meteor75, Acro"),
    ];
    let detail = match craft {
        SimProfile::Assisted => "Vuelo estabilizado por GPS con la cámara nivelada",
        SimProfile::MeteorElrs => {
            "Empieza en tierra. Al centrar el gas se mantiene. No retiene la posición"
        }
        SimProfile::WhoopAngle => "Gas asistido, con la inclinación limitada a 60°",
        SimProfile::WhoopAcro => "Sin estabilizar, con las tasas de Betaflight y la cámara fija",
    };
    let video = demo.filter(|d| !d.builtin).and_then(|d| {
        let path = &d.video.as_ref()?.path;
        let name = std::path::Path::new(path).file_name()?;
        Some(name.to_string_lossy().into_owned())
    });
    json!({
        "running": demo.is_some(),
        "start": act(
            &text("Volar en el simulador"),
            !linked && !grabbing,
            if linked {
                Some(text("Desconecta el dron para abrir el simulador"))
            } else {
                grabbing.then(|| text("Cierra antes el vídeo HDMI."))
            },
        ),
        "craft": crafts.iter().find(|c| c.0 == craft).map(|c| c.1),
        "crafts": crafts.iter().map(|(_, id, name)| json!({"id": id, "name": text(name)})).collect::<Vec<_>>(),
        "detail": text(detail),
        "workshop": app.demo_workshop,
        "interior": app.demo_interior.id(),
        "site": app.demo_site.id(),
        "woodsCredit": cometa_core::demo_world::SCENE_CREDIT,
        "sound": app.demo_sound,
        "wind": !app.demo_workshop && demo.map_or(
            app.demo_wind[usize::from(craft == SimProfile::MeteorElrs)],
            |d| d.sim.wind_enabled(),
        ),
        "attempt": demo.is_some_and(|d| d.challenge.active() || d.challenge.finished()),
        "meteor": demo.filter(|d| d.sim.profile() == SimProfile::MeteorElrs).map(|d| {
            let pack = pack_practice(d).then(|| {
                let (volts, hover) = cometa_core::demo_sim::Sim::meteor_hover(d.meteor_charge);
                json!({"charge":d.meteor_charge, "volts":volts, "hover":hover})
            });
            json!({"wind": d.sim.meteor_wind, "angle": d.sim.meteor_angle_curve,
                   "soft": d.sim.meteor_soft_gas, "pack": pack})
        }),
        "camera": demo.filter(|d| d.sim.profile().is_whoop()).map(|d| {
            json!({"tilt": d.sim.whoop_cam_tilt(), "fov": d.sim.whoop_fov()})
        }),
        "quality": (app.gpu_quality_scale * 100.).round(),
        "video": video,
        "external": demo.is_some_and(|d| d.fpv.is_none()),
        "guide": demo.filter(|d| d.builtin && d.video.is_some()).map(|d| d.guide),
    })
}

/// The simulator never writes the pilot's real files.
fn real(app: &mut CometaApp) -> bool {
    let demo = app.demo.is_some();
    if demo {
        app.toast("Sal del simulador para cambiarlo", Tone::Warn);
    }
    !demo
}

fn profile(app: &mut CometaApp, name: &str, args: &Args) -> Result<(), String> {
    let chosen = args.str("name")?;
    if name == "profile.apply" {
        let found = app.panel.profiles.iter().find(|p| p.name == chosen);
        if let Some(found) = found.cloned() {
            app.edit_settings(|s| s.apply_flight_profile(&found));
            app.toast(
                fill("Perfil «~» aplicado", &[&profile_name(&found.name)]),
                Tone::Ok,
            );
        }
        return Ok(());
    }
    if !real(app) {
        return Ok(());
    }
    let path = app.settings_path.clone();
    let saved = if name == "profile.save" {
        cometa_core::settings::save_custom_profile(&app.settings, &path, chosen)
    } else {
        cometa_core::settings::delete_custom_profile(&path, chosen)
    };
    match saved {
        Ok(_) => {
            let cleared = app.panel.cleared;
            app.panel = State::new(&path);
            app.panel.cleared = cleared;
            let done = if name == "profile.save" {
                "Perfil «~» guardado"
            } else {
                "Perfil «~» borrado"
            };
            app.toast(fill(done, &[&chosen.trim()]), Tone::Ok);
        }
        Err(e) => app.toast(fill("No se pudo guardar el perfil: ~", &[&e]), Tone::Danger),
    }
    Ok(())
}

fn battery(app: &mut CometaApp, name: &str, args: &Args) -> Result<(), String> {
    if !real(app) {
        return Ok(());
    }
    let dir = cometa_core::cred::config_dir();
    if app.battery_locked() {
        app.toast(t("Desarma antes de cambiar la batería"), Tone::Warn);
        return Ok(());
    }
    // A failed disk write must not leave the UI claiming a mark was saved.
    let mut store = app.batteries.clone();
    match name {
        "battery.add" => {
            let pack = args.str("name")?.trim().to_owned();
            let cells = args.num("cells")?.clamp(1., 6.) as u8;
            let mah = args.num("mah")?.clamp(100., 20_000.) as u32;
            if pack.is_empty() {
                return Err("name".into());
            }
            let chemistry = if args.str("chemistry").is_ok() {
                args.get("chemistry")?
            } else {
                Default::default()
            };
            let id = store.add_pack(&pack, cells, mah);
            if let Some(new) = store.packs.last_mut() {
                new.chemistry = chemistry;
            }
            store.active_id.get_or_insert(id);
        }
        "battery.charge" | "battery.chemistry" => {
            let id = args.str("id")?;
            let pack = store.packs.iter_mut().find(|p| p.id == id).ok_or("id")?;
            if name == "battery.charge" {
                pack.mark_charge(args.get("charge")?);
            } else {
                pack.chemistry = args.get("chemistry")?;
            }
        }
        "battery.use" => {
            let id = args.str("id")?;
            if store.packs.iter().any(|p| p.id == id) {
                store.active_id = Some(id.to_owned());
            }
        }
        "battery.measure" => {
            let id = args.str("id")?;
            let pack = store.packs.iter_mut().find(|p| p.id == id).ok_or("id")?;
            let mah = args.num("mah")?;
            if mah.fract() != 0. || !pack.measure(mah as u32) {
                return Err("mah".into());
            }
        }
        "battery.cycle" => {
            store.log_cycle(args.str("id")?, None);
        }
        "battery.remove" => {
            store.remove_pack(args.str("id")?);
        }
        other => return Err(other.into()),
    }
    if let Err(e) = store.save(&dir) {
        app.toast(
            fill("No se pudo guardar la batería: ~", &[&e]),
            Tone::Danger,
        );
    } else {
        app.batteries = store;
        app.retry_battery_save = None;
        if name == "battery.charge" {
            app.power.forget(args.str("id")?);
        }
    }
    Ok(())
}

/// In the simulator a change of the viewer lasts until it closes.
fn keep_layout(app: &mut CometaApp) {
    if app.demo.is_some() {
        return;
    }
    if let Err(e) = app.layout.save() {
        app.toast(fill("No se pudo guardar la vista: ~", &[&e]), Tone::Danger);
    }
}

fn command(app: &mut CometaApp, name: &str, args: &Args) -> Answer {
    match name {
        "settings.set" => {
            let key = args.str("key")?;
            let plain = PLAIN.contains(&key);
            let next = app.settings.with(key, args.get("value")?);
            let next = next.filter(|_| plain).ok_or(key)?;
            app.edit_settings(|settings| *settings = next);
            if key == "performance" {
                app.apply_vision();
            }
        }
        "profile.apply" | "profile.save" | "profile.delete" => profile(app, name, args)?,
        "battery.add" | "battery.use" | "battery.cycle" | "battery.remove" | "battery.charge"
        | "battery.chemistry" | "battery.measure" => battery(app, name, args)?,
        // Only ever takes the permission away: granting it is part of taking off.
        "safety.require_gps" => app.edit_settings(|s| s.allow_no_gps_flight = false),
        "safety.sound" => {
            let (on, volume) = (app.settings.alert_sound, app.settings.sound_volume);
            app.alerts.test(Instant::now(), on, volume);
        }
        "video.part" => {
            let part = args.str("part")?;
            let index = PARTS.iter().position(|id| *id == part).ok_or(part)?;
            app.layout.set_part(index, args.bool("on")?);
            keep_layout(app);
        }
        "video.dual" => {
            app.layout.dual = args.bool("on")?;
            keep_layout(app);
        }
        "video.csv" => {
            if args.bool("on")? != app.snapshot.csv_active {
                app.toggle_csv();
            }
        }
        "video.viewer" => {
            if app.video_live {
                app.set_immersive(true);
            }
        }
        "sim.start" => {
            if app.demo.is_none() && super::connect::current_link(app).is_none() {
                app.toggle_demo();
            }
        }
        "sim.quality" => {
            let to = args.num("to")?;
            if ![50., 75., 100., 200.].contains(&to) {
                return Err("to".into());
            }
            app.gpu_quality_scale = to as f32 / 100.;
        }
        "sim.video" => app.host.dialog(
            |d| {
                d.add_filter("Vídeo", &["mp4", "mkv", "mov", "hevc", "webm"])
                    .pick_file()
            },
            |app, path| app.set_demo_video(path.to_string_lossy().into_owned()),
        ),
        "sim.original" => app.set_demo_fpv(),
        "sim.site" | "sim.workshop" => {
            let id = if name == "sim.workshop" {
                if args.bool("on")? {
                    "room"
                } else {
                    "woods"
                }
            } else {
                args.str("id")?
            };
            if app.confirm.is_none()
                && app.bench.is_none()
                && (app.demo.is_some() || app.can_start_demo())
                && !app
                    .demo
                    .as_ref()
                    .is_some_and(|d| d.lesson.active() || d.lesson.has_drill())
            {
                if let Some(room) = cometa_core::interiors::Interior::from_id(id) {
                    app.select_room(true, room)
                } else {
                    app.change_site(Landscape::from_id(id).ok_or("site")?);
                }
            }
        }
        "sim.sound" => app.demo_sound = args.bool("on")?,
        "sim.wind" => {
            let on = args.bool("on")?;
            let trial = app
                .demo
                .as_ref()
                .is_some_and(|d| d.challenge.active() || d.challenge.finished());
            // A retry and an attempt on the leaderboard must use the same weather.
            if !app.demo_workshop && !trial {
                app.demo_wind[usize::from(app.sim_craft == SimProfile::MeteorElrs)] = on;
                if let Some(d) = &mut app.demo {
                    d.sim.set_wind(on);
                }
            }
        }
        "sim.pack" => {
            let charge = args.num("to")?;
            if !(50.0..=100.0).contains(&charge) || charge % 5. != 0. {
                return Err("to".into());
            }
            if let Some(d) = app.demo.as_mut().filter(|d| pack_practice(d)) {
                d.meteor_charge = charge as u8;
            }
        }
        "sim.hoverStart" => {
            let angle = |key: &str| -> Result<i8, String> {
                let v = args.num(key)?;
                if !(-20.0..=20.0).contains(&v) || v.fract() != 0. {
                    return Err(key.into());
                }
                Ok(v as i8)
            };
            let (roll, pitch) = (angle("roll")?, angle("pitch")?);
            let landed = args.bool("landed")?;
            if app.menu_open && app.demo.as_ref().is_some_and(pack_practice) {
                app.restart_demo(landed);
                if let Some(d) = app.demo.as_mut() {
                    d.sim.start_hover(roll, pitch);
                }
                app.show_cockpit();
            }
        }
        "sim.packStart" => {
            let landed = args.bool("landed")?;
            if app.demo.as_ref().is_some_and(pack_practice) && app.menu_open {
                app.restart_demo(landed);
                app.show_cockpit();
            }
        }
        "sim.soft" => {
            let on = args.bool("on")?;
            if let Some(demo) = &mut app.demo {
                if !demo.sim.workshop() && !demo.challenge.active() && !demo.challenge.finished() {
                    demo.sim.meteor_soft_gas = on;
                }
            }
        }
        "sim.angle" => {
            let on = args.bool("on")?;
            if let Some(demo) = &mut app.demo {
                demo.sim.meteor_angle_curve = on;
            }
        }
        "sim.tilt" => app.set_demo_whoop_tilt(args.num("to")?.clamp(0., 50.)),
        "sim.fov" => app.set_demo_whoop_fov(args.num("to")?.clamp(95., 130.)),
        "sim.guide" => {
            let on = args.bool("on")?;
            if let Some(demo) = &mut app.demo {
                demo.guide = on;
            }
        }
        _ => return Ok(None),
    }
    DONE
}

#[cfg(test)]
fn scenes() -> Vec<CometaApp> {
    let empty = super::interaction::isolated_app();
    let mut full = super::interaction::demo_app("settings-scene").0;
    full.batteries.add_pack("Neo 1", 2, 1435);
    // The real id is a hash of the clock: the contract needs a fixed one.
    full.batteries.packs[0].id = "scene".into();
    vec![empty, full]
}

#[cfg(test)]
mod tests {
    use super::super::interaction::isolated_app;
    use super::*;
    use cometa_core::driver::DriverSession;
    use cometa_core::session::{Session, SessionConfig};
    use cometa_core::sticks::NullSticks;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;

    #[test]
    fn site_and_uhd_controls_stay_local_and_reject_unknown_values() {
        let mut app = isolated_app();
        let select =
            |app: &mut CometaApp, id: &str| command(app, "sim.site", &Args::of(json!({"id":id})));
        assert!(select(&mut app, "../alba").is_err());
        assert!(select(&mut app, "../loft").is_err());
        select(&mut app, "loft").unwrap();
        assert_eq!(app.demo_interior.id(), "loft");
        assert!(app.demo_workshop && app.demo.is_none());
        assert_eq!(app.demo_site, Landscape::Encinar);
        select(&mut app, "cobre").unwrap();
        assert_eq!(app.demo_site, Landscape::Cobre);
        assert!(app.demo.is_none());
        app.snapshot.stage = Stage::Live;
        select(&mut app, "alba").unwrap();
        select(&mut app, "garage").unwrap();
        assert!(!app.demo_workshop);
        assert_eq!(app.demo_site, Landscape::Cobre);
        assert!(app.demo.is_none());
        command(&mut app, "sim.quality", &Args::of(json!({"to":200}))).unwrap();
        assert_eq!(app.gpu_quality_scale, 2.);
        assert!(command(&mut app, "sim.quality", &Args::of(json!({"to":201}))).is_err());
    }

    #[test]
    fn a_paused_flight_can_change_rooms_without_carrying_over_the_previous_scene() {
        let mut app = isolated_app();
        app.toggle_demo();
        app.demo_paused = true;
        for id in ["loft", "museum", "garage", "room", "woods"] {
            command(&mut app, "sim.site", &Args::of(json!({"id":id}))).unwrap();
            let sim = &app.demo.as_ref().unwrap().sim;
            assert_eq!(sim.workshop(), id != "woods");
            if sim.workshop() {
                assert_eq!(sim.pose().interior.id(), id);
            }
            assert!(app.demo_paused);
        }
    }

    #[test]
    fn hover_exercise_starts_only_from_outdoor_manual_settings() {
        let mut app = isolated_app();
        let launch = |app: &mut CometaApp, roll: f64| {
            command(
                app,
                "sim.hoverStart",
                &Args::of(json!({"roll":roll,"pitch":4,"landed":false})),
            )
        };
        launch(&mut app, -8.).unwrap();
        assert!(app.demo.is_none());
        app.toggle_demo();
        app.set_demo_profile(SimProfile::MeteorElrs);
        app.menu_open = false;
        launch(&mut app, 8.).unwrap();
        assert!(app.demo.as_ref().unwrap().sim.hover_reading().is_none());
        app.menu_open = true;
        assert!(launch(&mut app, 21.).is_err());
        assert!(launch(&mut app, 0.5).is_err());
        command(&mut app, "sim.pack", &Args::of(json!({"to":60}))).unwrap();
        launch(&mut app, -8.).unwrap();
        let sample = app.demo.as_ref().unwrap().sim.hover_reading().unwrap();
        assert_eq!(sample.bias, [-0.8, 0.4]);
        assert!(sample.gas > 30. && !sample.running);
        assert_eq!(app.snapshot.batt.unwrap().soc, 60);
        assert!(!app.menu_open && app.sticks_hold);
        app.menu_open = true;
        command(
            &mut app,
            "sim.hoverStart",
            &Args::of(json!({"roll":8,"pitch":0,"landed":true})),
        )
        .unwrap();
        let ground = app.demo.as_ref().unwrap().sim.hover_reading().unwrap();
        assert!(ground.landed && ground.height_error == -3.);
        app.restart_demo(false);
        assert!(app.demo.as_ref().unwrap().sim.hover_reading().is_none());
        app.change_workshop(true);
        app.menu_open = true;
        launch(&mut app, 0.).unwrap();
        assert!(app.demo.as_ref().unwrap().sim.hover_reading().is_none());
    }

    #[test]
    fn pack_selection_is_local_to_manual_practice_and_only_applied_on_restart() {
        let mut app = isolated_app();
        let select = Args::of(json!({"to": 75}));
        let air = Args::of(json!({"landed":false}));
        command(&mut app, "sim.packStart", &air).unwrap();
        assert!(app.demo.is_none());
        app.toggle_demo();
        app.set_demo_profile(SimProfile::MeteorElrs);
        app.menu_open = true;
        for to in [0., 45., 52.5, 101.] {
            assert!(command(&mut app, "sim.pack", &Args::of(json!({"to":to}))).is_err());
        }
        assert_eq!(simulator(&mut app)["meteor"]["pack"]["charge"], 100);
        command(&mut app, "sim.pack", &select).unwrap();
        let pack = simulator(&mut app)["meteor"]["pack"].clone();
        assert_eq!(pack["charge"], 75);
        assert_eq!(app.snapshot.batt.unwrap().soc, 100);
        command(&mut app, "sim.packStart", &air).unwrap();
        assert!(!app.menu_open && app.sticks_hold);
        assert_eq!(app.snapshot.batt.unwrap().soc, 75);
        let d = app.demo.as_ref().unwrap();
        assert!(d.sim.airborne());
        assert_eq!(d.sim.meteor_stick_percent(), pack["hover"].as_f64());
        app.menu_open = true;
        command(&mut app, "sim.packStart", &Args::of(json!({"landed":true}))).unwrap();
        assert_eq!(app.snapshot.batt.unwrap().soc, 75);
        assert_eq!(app.demo.as_ref().unwrap().sim.meteor_throttle(), Some(0));
        app.change_workshop(true);
        assert!(simulator(&mut app)["meteor"]["pack"].is_null());
        assert_eq!(app.snapshot.batt.unwrap().soc, 100);
        app.menu_open = true;
        command(&mut app, "sim.packStart", &air).unwrap();
        assert!(!app.demo.as_ref().unwrap().sim.airborne());
        app.toggle_demo();
        app.toggle_demo();
        assert_eq!(app.demo.as_ref().unwrap().meteor_charge, 100);
    }

    #[test]
    fn a_crosswind_attempt_keeps_its_weather_until_returning_to_free_flight() {
        let mut app = isolated_app();
        let off = Args::of(json!({"on":false}));
        command(&mut app, "sim.wind", &off).unwrap();
        let pad = Args::of(json!({"kind":"pad"}));
        challenge::command(&mut app, "challenge.start", &pad).unwrap();
        assert!(app.demo.as_ref().unwrap().sim.wind_enabled());
        app.demo_paused = true;
        command(&mut app, "sim.wind", &off).unwrap();
        assert!(app.demo.as_ref().unwrap().sim.wind_enabled());
        challenge::command(&mut app, "challenge.free", &Args::of(json!({}))).unwrap();
        assert!(!app.demo.as_ref().unwrap().sim.wind_enabled());
    }

    #[test]
    fn a_demo_cannot_edit_the_real_pack_log_even_through_a_direct_command() {
        let (mut app, _) = super::super::interaction::demo_app("battery-isolation");
        app.batteries = Default::default();
        let id = app.batteries.add_pack("A", 1, 680);
        app.batteries.add_pack("B", 1, 680);
        let before = safety(&mut app);
        for (name, args) in [
            (
                "battery.add",
                json!({"name":"C", "cells":1, "mah":680, "chemistry":"lihv"}),
            ),
            ("battery.chemistry", json!({"id":id, "chemistry":"lihv"})),
            ("battery.charge", json!({"id":id, "charge":"full"})),
            ("battery.measure", json!({"id":id, "mah":400})),
            ("battery.use", json!({"id":app.batteries.packs[1].id})),
            ("battery.cycle", json!({"id":id})),
            ("battery.remove", json!({"id":id})),
        ] {
            command(&mut app, name, &Args::of(args)).unwrap();
            assert_eq!(safety(&mut app), before, "changed by {name}");
        }
        assert!(app.controller.shared().is_none());
    }

    /// A link that only remembers whether it was told to fly without GPS.
    struct GpsGate(Box<dyn DriverSession>, Arc<AtomicBool>);

    impl DriverSession for GpsGate {
        fn snapshot(&self) -> cometa_core::session::Snapshot {
            self.0.snapshot()
        }
        fn shared(&self) -> Arc<cometa_core::session::Shared> {
            self.0.shared()
        }
        fn start(&mut self) {}
        fn stop(&mut self) {}
        fn is_running(&self) -> bool {
            false
        }
        fn request_takeoff(&self) -> bool {
            false
        }
        fn set_allow_no_gps_flight(&self, allow: bool) {
            self.1.store(allow, Ordering::SeqCst);
        }
    }

    /// An autopilot only gets the dead zone: speed and smoothness would draw a lie.
    #[test]
    fn a_link_with_rates_of_its_own_draws_a_straight_answer() {
        let mut app = isolated_app();
        app.settings.gain = 0.3;
        app.settings.expo = 0.6;
        assert!(response(&app, 1.) < 0.5);
        app.snapshot.method = "mavlink".into();
        assert!((response(&app, 1.) - 1.).abs() < 1e-9);
        assert_eq!(response(&app, app.settings.deadzone / 2.), 0.);
        assert_eq!(flight(&mut app)["own_rates"], true);
    }

    #[test]
    fn taking_back_flight_without_gps_reaches_the_link_that_flies() {
        let mut app = isolated_app();
        let cfg = SessionConfig::new(app.controller.log.clone(), Arc::new(NullSticks));
        let inner = Box::new(Session::new(cfg));
        let allowed = Arc::new(AtomicBool::new(true));
        app.controller.session = Some(Box::new(GpsGate(inner, allowed.clone())));
        app.settings.allow_no_gps_flight = true;
        command(&mut app, "safety.require_gps", &Args::of(json!({}))).unwrap();
        assert!(!app.settings.allow_no_gps_flight && !allowed.load(Ordering::SeqCst));
    }

    #[test]
    fn a_page_changes_plain_settings_and_nothing_else() {
        let mut app = isolated_app();
        let mut set = |key: &str, value: Value| {
            let args = Args::of(json!({"key": key, "value": value}));
            let answer = command(&mut app, "settings.set", &args);
            (answer.is_ok(), app.settings.clone())
        };
        let (ok, now) = set("geofence_alt_m", json!(500));
        assert!(ok && now.geofence_alt_m == 120., "inside its limits");
        assert!(set("detect_mode", json!("Census")).0);
        // Each of these has its own rules: consent, ground, or a connection.
        for (key, value) in [
            ("allow_no_gps_flight", json!(true)),
            ("input_source", json!("keyboard")),
            ("detect", json!(true)),
            ("cloud_api_base", json!("https://example.org")),
            ("gain", json!("fast")),
        ] {
            let before = app.settings.clone();
            let args = Args::of(json!({"key": key, "value": value}));
            assert!(command(&mut app, "settings.set", &args).is_err());
            let same = serde_json::to_value(&app.settings).unwrap()
                == serde_json::to_value(&before).unwrap();
            assert!(same, "{key}");
        }
        let shown = settings(&mut app);
        for key in PLAIN {
            assert!(!shown["values"][key].is_null(), "{key}");
        }
    }

    #[test]
    fn every_shortcut_is_documented() {
        let source = include_str!("../app.rs");
        let body = &source[source.find("fn handle_keys(").unwrap()..];
        let body = &body[..body.find("\n    fn ").unwrap()];
        let sheet = include_str!("../../../../ui/src/settings/shortcuts.ts");
        let keys: Vec<_> = body
            .split("Key::")
            .skip(1)
            .filter_map(|rest| rest.split(|c: char| !c.is_ascii_alphanumeric()).next())
            .collect();
        assert!(keys.len() > 20, "{keys:?}");
        for key in keys {
            let cap = match key {
                "ArrowUp" => "↑",
                "ArrowDown" => "↓",
                "ArrowLeft" => "←",
                "ArrowRight" => "→",
                "Num1" => "1",
                "Num2" => "2",
                "Num3" => "3",
                "Escape" => "Esc",
                key => key,
            };
            assert!(
                sheet.contains(&format!("'{cap}'")),
                "{key} is not in the sheet"
            );
        }
    }
}
