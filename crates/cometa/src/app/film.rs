//! The film of a recorded flight and the clock its charts, map and marks follow.
use super::*;
use crate::bridge::{slice, Answer, Args, Zone, DONE};
use crate::player::{clock, subtitle_track, SPEEDS};
use serde_json::{json, Value};

pub(crate) const ZONE: Zone = Zone {
    open: |_| {},
    slices: &[slice("film", 30, film)],
    command,
    #[cfg(test)]
    scenes,
};

/// The steps of the arrows, in seconds.
const STEPS: [f64; 6] = [-10., -1., -0.1, 0.1, 1., 10.];

/// Every turn. `watching`: the page shows the chosen flight.
pub(super) fn tick(app: &mut CometaApp, watching: bool) {
    let chosen = app
        .missions
        .chosen
        .clone()
        .zip(app.missions.review.as_ref());
    let Some((m, review)) = chosen.filter(|_| watching) else {
        app.player.suspend();
        app.flights.sent = Default::default();
        return;
    };
    let length = review.duration_s;
    app.player.select(&m, app.missions.selection);
    app.player.advance(&mut app.missions.cursor_s, length);
    // In the air every core of the computer belongs to the flight.
    if app.maybe_flying() {
        app.player.release_film();
    } else {
        app.player.poll(&m, app.missions.cursor_s);
    }
    super::flights::send_picture(app);
}

fn film(app: &mut CometaApp) -> Value {
    let center = &app.missions;
    let Some((m, review)) = center.chosen.as_deref().zip(center.review.as_deref()) else {
        return Value::Null;
    };
    let at = center.cursor_s;
    let player = &app.player;
    let video = if m.videos.is_empty() {
        "absent"
    } else if app.maybe_flying() {
        "flying"
    } else if player.picture.is_some() {
        "shown"
    } else if player.error.is_some() {
        "error"
    } else if m.playback_clip_at(at, player.hud).is_none() {
        "gap"
    } else {
        "loading"
    };
    let reading = player.reading(m, at).0.map(|s| {
        json!({
            "alt": s.altitude,
            "datum": s.altitude.map(|_| crate::i18n::text(s.altitude_ref.label_es())),
            "speed": s.speed,
            "battery": s.battery,
            "sats": s.sats,
            "age": s.link_age_ms,
        })
    });
    // Only the row of this very instant, and only if it can be trusted.
    let here = m.reading_at(at).map(|mut s| {
        s.sanitize();
        s.for_review()
    });
    let position = here.and_then(|s| s.gps).map(|[lat, lon]| [lon, lat]);
    let track = subtitle_track(m, at, player.hud);
    let clip = track.and_then(|(n, _)| m.videos.get(n));
    json!({
        "at": at,
        "length": review.duration_s,
        "playing": player.playing,
        "speed": player.speed(),
        "repeat": player.repeat,
        "video": video,
        "why": player.error.as_deref().map(crate::i18n::t),
        "clip": track.map(|(n, _)| n),
        "hud": track.map(|(_, hud)| hud),
        "both": clip.is_some_and(|c| c.hud.is_some() && c.clean.is_some()),
        "warning": review.current_event(at).map(|e| e.kind),
        "reading": reading,
        "position": position,
        "heading": here.filter(|_| position.is_some()).and_then(|s| s.yaw),
    })
}

fn command(app: &mut CometaApp, name: &str, args: &Args) -> Answer {
    if !name.starts_with("film.") {
        return Ok(None);
    }
    let Some(length) = app.missions.review.as_ref().map(|r| r.duration_s) else {
        return DONE;
    };
    let player = &mut app.player;
    let cursor = &mut app.missions.cursor_s;
    match name {
        "film.play" => {
            let on = args.bool("on")?;
            // Playing at the end starts over.
            if on && *cursor >= length {
                player.seek(cursor, 0.);
            }
            player.playing = on;
        }
        "film.seek" => {
            let to = args.num("to")?.clamp(0., length);
            player.seek(cursor, to);
        }
        "film.loop" => {
            player.repeat_range(cursor, length, args.num("from")?, args.num("to")?)?;
        }
        "film.unloop" => player.repeat = None,
        "film.step" => {
            let by = args.num("by")?;
            if !STEPS.contains(&by) {
                return Err("by".into());
            }
            let to = (*cursor + by).clamp(0., length);
            player.seek(cursor, to);
        }
        "film.goto" => {
            let to = clock::parse(args.str("text")?, length);
            if let Some(to) = to {
                player.seek(cursor, to);
            }
            return Ok(Some(json!(to.is_some())));
        }
        "film.event" => {
            let index = args.num("n")?;
            if index < 0. || index.fract() != 0. {
                return Err("n".into());
            }
            let n = index as usize;
            let review = app.missions.review.as_ref();
            let at = review.and_then(|r| r.events().get(n)).ok_or("n")?.inspect();
            player.seek(cursor, at);
        }
        "film.speed" => {
            let speed = args.num("x")?;
            if !SPEEDS.contains(&speed) {
                return Err("x".into());
            }
            player.speed = speed;
        }
        "film.hud" => player.hud = args.bool("on")?,
        // A screen that has just been drawn asks for the picture again.
        "film.look" => app.flights.sent = Default::default(),
        _ => return Ok(None),
    }
    DONE
}

#[cfg(test)]
fn scenes() -> Vec<CometaApp> {
    let of = |m: crate::mission::Mission, at: f64| {
        let mut app = super::interaction::isolated_app();
        super::flights::tests::open(&mut app, m);
        app.missions.cursor_s = at;
        app
    };
    let mut blind = super::flights::tests::flight(30);
    for row in &mut blind.samples[10..20] {
        *row = crate::mission::Sample {
            time: row.time,
            link_age_ms: Some(5000.),
            ..Default::default()
        };
    }
    vec![
        super::interaction::isolated_app(),
        of(super::flights::tests::flight(8), 2.),
        of(blind, 12.),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::flights::tests::{flight, open};
    use crate::app::interaction::isolated_app;
    use crate::mission::Sample;

    fn run(app: &mut CometaApp, name: &str, args: Value) -> Answer {
        command(app, name, &Args::of(args))
    }

    #[test]
    fn steps_and_the_exact_clock_never_pass_either_end() {
        let mut app = isolated_app();
        open(&mut app, flight(26));
        for (name, args, at) in [
            ("film.seek", json!({"to": 0.3}), 0.3),
            ("film.step", json!({"by": -1}), 0.),
            ("film.step", json!({"by": 10}), 10.),
            ("film.step", json!({"by": 10}), 20.),
            ("film.step", json!({"by": 10}), 25.),
            ("film.step", json!({"by": -10}), 15.),
            ("film.seek", json!({"to": -4}), 0.),
            ("film.seek", json!({"to": 1e12}), 25.),
            ("film.goto", json!({"text": " 0:11,9 "}), 11.9),
            ("film.goto", json!({"text": "25.000"}), 25.),
        ] {
            run(&mut app, name, args.clone()).unwrap();
            assert_eq!(app.missions.cursor_s, at, "{name} {args}");
        }
        // A time that cannot be read is said, never clamped into another one.
        for bad in ["25.001", "1e1", "0:60", "", "-0"] {
            let said = run(&mut app, "film.goto", json!({"text": bad}));
            assert_eq!(said, Ok(Some(json!(false))), "{bad}");
            assert_eq!(app.missions.cursor_s, 25.);
        }
        for bad in [
            ("film.step", json!({"by": 2})),
            ("film.speed", json!({"x": 100})),
            ("film.seek", json!({"to": null})),
            ("film.event", json!({"n": 0})),
        ] {
            assert!(run(&mut app, bad.0, bad.1).is_err(), "{}", bad.0);
        }
    }

    #[test]
    fn playback_range_is_local_bounded_and_cancelled_when_seeking_outside() {
        let mut app = isolated_app();
        open(&mut app, flight(11));
        tick(&mut app, true);
        run(&mut app, "film.speed", json!({"x":0.25})).unwrap();
        run(&mut app, "film.loop", json!({"from":2.25,"to":4.5})).unwrap();
        for (from, to) in [(-1., 2.), (2., 2.8), (3., 1.), (3., 11.)] {
            assert!(run(&mut app, "film.loop", json!({"from":from,"to":to})).is_err());
        }
        assert_eq!(film(&mut app)["repeat"], json!([2.25, 4.5]));
        assert_eq!(app.missions.cursor_s, 2.25);
        assert!(app.player.playing);
        run(&mut app, "film.step", json!({"by":0.1})).unwrap();
        assert_eq!(app.missions.cursor_s, 2.35);
        assert!(!app.player.playing && app.player.repeat.is_some());
        run(&mut app, "film.seek", json!({"to":4.5})).unwrap();
        assert!(app.player.repeat.is_none());
        run(&mut app, "film.loop", json!({"from":1.1,"to":2.1})).unwrap();
        run(&mut app, "film.unloop", json!({})).unwrap();
        assert!(app.player.playing && app.player.repeat.is_none());
        run(&mut app, "film.loop", json!({"from":1.,"to":10.})).unwrap();
        tick(&mut app, false);
        assert!(app.player.repeat.is_none() && !app.player.playing);
    }

    #[test]
    fn playing_stops_at_the_end_starts_over_and_pauses_on_leaving_the_page() {
        let mut app = isolated_app();
        open(&mut app, flight(4));
        tick(&mut app, true);
        run(&mut app, "film.seek", json!({"to": 3})).unwrap();
        run(&mut app, "film.play", json!({"on": true})).unwrap();
        assert_eq!(app.missions.cursor_s, 0., "3 s is the end of this flight");
        tick(&mut app, true);
        assert!(app.player.playing);
        tick(&mut app, false);
        assert!(!app.player.playing);
        run(&mut app, "film.speed", json!({"x": 4})).unwrap();
        run(&mut app, "film.play", json!({"on": true})).unwrap();
        assert_eq!(film(&mut app)["speed"], 4.);
        assert_eq!(film(&mut app)["playing"], true);
    }

    #[test]
    fn a_stale_or_missing_fix_is_never_shown_as_where_the_aircraft_is() {
        let mut app = isolated_app();
        let mut m = flight(12);
        m.samples[3].link_age_ms = Some(5000.);
        m.samples[4].gps = None;
        m.samples[5].sats = Some(0);
        m.samples[6].gps = Some([91., 5.]);
        open(&mut app, m);
        let at = |app: &mut CometaApp, s: f64| {
            run(app, "film.seek", json!({"to": s})).unwrap();
            film(app)
        };
        let good = at(&mut app, 1.);
        assert_eq!(good["position"], json!([-3.64, 40.62001]));
        assert_eq!(good["reading"]["alt"], 1.);
        for s in [3., 4., 5., 6.] {
            assert_eq!(at(&mut app, s)["position"], Value::Null, "{s}");
        }
        // The stale row says how old it is and nothing else.
        let stale = at(&mut app, 3.);
        assert_eq!(stale["reading"]["alt"], Value::Null);
        assert_eq!(stale["reading"]["age"], 5000.);
        assert_eq!(stale["warning"], "stale_telemetry");
        // Looking for the aircraft on the map moves nothing: the clock is where it was.
        assert_eq!(app.missions.cursor_s, 3.);
    }

    #[test]
    fn a_moment_pauses_and_a_gap_is_inspected_in_its_interior() {
        let mut app = isolated_app();
        let mut m = flight(4);
        for s in [10., 11.] {
            m.samples.push(Sample {
                time: m.samples[0].time + s,
                altitude: Some(9.),
                ..Default::default()
            });
        }
        open(&mut app, m);
        run(&mut app, "film.play", json!({"on": true})).unwrap();
        for n in [-1., 0.5] {
            assert!(run(&mut app, "film.event", json!({"n":n})).is_err());
            assert!(app.player.playing);
        }
        run(&mut app, "film.event", json!({"n": 0})).unwrap();
        assert!(!app.player.playing);
        assert_eq!(app.missions.cursor_s, 6.5);
        let shown = film(&mut app);
        assert_eq!(shown["warning"], "no_telemetry");
        assert_eq!(shown["reading"], Value::Null);
        assert_eq!(shown["position"], Value::Null);
    }

    #[test]
    fn flying_for_real_releases_the_film() {
        let mut app = isolated_app();
        open(&mut app, flight(4));
        app.player.picture = Some(Arc::new(cometa_core::video::RgbFrame {
            rgb: vec![0; 3].into(),
            width: 1,
            height: 1,
        }));
        app.snapshot.landing_active = true;
        assert!(app.maybe_flying());
        tick(&mut app, true);
        assert!(app.player.picture.is_none());
    }
}
