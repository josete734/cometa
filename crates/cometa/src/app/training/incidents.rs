//! The incident laboratory. Two disposable copies of the simulator fly the chosen
//! manoeuvre from the same instant and by the same clock, and all that differs is
//! what goes wrong in each. Neither becomes the simulator of the cockpit, and
//! nothing here can reach an aircraft or a file.
use super::*;
use crate::autopilot::{Coast, Incidents, Trial};

/// How many configurations can be put aside.
const SAVED: usize = 6;

pub(super) fn command(app: &mut CometaApp, name: &str, args: &Args) -> Answer {
    if !wind_trial::allowed(app) {
        return Ok(Some(Value::Null));
    }
    let task = app.autopilot.task;
    let asked = |name: &str| {
        let what: Incidents = args.get(name)?;
        what.fits(task).then_some(what).ok_or(name.to_owned())
    };
    Ok(Some(match name {
        "pilot.trial" => trial(app, asked("reference")?, asked("test")?).unwrap_or(Value::Null),
        "pilot.keep" => {
            let what = asked("what")?;
            let saved = &mut app.autopilot.lab.saved;
            if saved.len() < SAVED && !saved.contains(&what) {
                saved.push(what);
            }
            json!(saved)
        }
        "pilot.forget" => {
            // Only one of the list: its loss may belong to another manoeuvre.
            let what: Incidents = args.get("what")?;
            let saved = &mut app.autopilot.lab.saved;
            saved.retain(|one| *one != what);
            json!(saved)
        }
        _ => {
            let lab = &app.autopilot.lab;
            let usual = Incidents::USUAL;
            // The first time, one of them is already on: there is something to see.
            let first = Incidents {
                gust: usual.gust,
                ..Incidents::default()
            };
            let here = |what: Incidents| Incidents {
                loss: what.loss.filter(|_| task == Task::Follow),
                ..what
            };
            json!({
                "limits": {
                    "from": Incidents::FROM,
                    "lasts": Incidents::LASTS,
                    "speed": Incidents::SPEED,
                    "late": Incidents::LATE,
                    "loss": Incidents::LOSS,
                    "saved": SAVED,
                },
                "usual": usual,
                "test": here(lab.test.unwrap_or(first)),
                "reference": here(lab.reference),
                "saved": lab.saved,
            })
        }
    }))
}

fn trial(app: &mut CometaApp, reference: Incidents, test: Incidents) -> Option<Value> {
    let setup = app.autopilot.setup();
    let cfg = DemoState::sim_config(&app.settings);
    let from = start(app);
    let key = key(setup, &from, cfg);
    let a = Run::upset(setup, from.clone(), &cfg, reference);
    let b = Run::upset(setup, from, &cfg, test);
    let profile = wind_trial::profile(a.guide.samples(), b.guide.samples())?;
    let until = profile.last()?[0];
    // The way on of the one that outlives the other, where the profile ends.
    let rest = [&a, &b].map(|run| {
        let samples = run.guide.samples();
        let [e, n] = samples[0].drone;
        let later = samples.iter().filter(|s| s.t > until);
        Vec::from_iter(later.map(|s| [s.drone[0] - e, s.drone[1] - n]))
    });
    let lab = &mut app.autopilot.lab;
    let last = lab.last.take();
    let asked = [reference, test];
    let flown = [&a, &b].map(|run| run.guide.samples().to_vec());
    let answer = json!({
        // Both have just been flown from here, so the two always compare. What
        // no longer does is what the pilot saw before.
        "moved": last.as_ref().is_some_and(|(before, ..)| *before != key),
        // The same trial again: whether every sample is the one it was.
        "same": last
            .filter(|(before, what, _)| *before == key && *what == asked)
            .map(|(_, _, before)| before == flown),
        "orbit": setup.task == Task::Orbit,
        "reference": outcome(&a, reference),
        "test": outcome(&b, test),
        "profile": profile,
        "rest": rest,
    });
    lab.last = Some((key, asked, flown));
    lab.test = Some(test);
    lab.reference = reference;
    Some(answer)
}

/// How one of the copies went, and which of its incidents came to happen.
fn outcome(trial: &Trial, what: Incidents) -> Value {
    let Trial {
        guide,
        flown,
        hit,
        coast,
    } = trial;
    let seconds = |ms: u32| f64::from(ms) / 1000.;
    // One still going on when the exercise ends is cut there.
    let happened = |from: u16, lasts: u16| {
        let until = (u32::from(from) + u32::from(lasts)).min(*flown);
        (u32::from(from) < *flown).then(|| [seconds(from.into()), seconds(until)])
    };
    let lost = guide.end() == Some(End::Lost);
    let mut out = wind_trial::summary(guide);
    if *hit {
        out["result"] = json!(t("Contacto con un obstáculo"));
    }
    out["what"] = json!(what);
    out["facts"] = json!(facts(guide));
    out["cut"] = json!(guide.first_orbit_cut());
    out["happened"] = json!({
        "gust": what.gust.and_then(|g| happened(g.from, g.lasts)),
        "delay": what.delay.and_then(|d| happened(d.from, d.lasts)),
        "loss": what.loss.filter(|l| lost && *flown >= l.from.into()).map(|_| guide.elapsed()),
    });
    // In metres from the start, as the profile is.
    let [e, n] = guide.samples()[0].drone;
    out["coast"] = json!(coast.as_ref().map(|Coast { path, stopped, hit }| json!({
        "path": Vec::from_iter(path.iter().map(|[t, x, y]| [*t, x - e, y - n])),
        "stopped": stopped,
        "hit": hit,
    })));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::interaction::{demo_app, isolated_app};
    use crate::autopilot::{Delay, Gust, Loss};

    const NONE: Incidents = Incidents {
        gust: None,
        delay: None,
        loss: None,
    };

    fn gust(from: u16, lasts: u16, speed: u16) -> Incidents {
        Incidents {
            gust: Some(Gust { from, lasts, speed }),
            ..NONE
        }
    }

    fn chooser(task: Task) -> CometaApp {
        let mut app = isolated_app();
        app.show_tab(Tab::Autopilot);
        app.autopilot.task = task;
        app
    }

    fn ask(app: &mut CometaApp, name: &str, args: Value) -> Answer {
        training::command(app, name, &Args::of(args))
    }

    fn fly(app: &mut CometaApp, reference: Incidents, test: Incidents) -> Value {
        let args = json!({ "reference": reference, "test": test });
        ask(app, "pilot.trial", args).unwrap().unwrap()
    }

    fn peak(trial: &Value) -> f64 {
        let rows = trial["profile"].as_array().unwrap();
        rows.iter()
            .map(|r| r[1].as_f64().unwrap())
            .fold(0., f64::max)
    }

    #[test]
    fn two_incidents_share_one_flight_and_only_what_differs_is_compared() {
        for (task, _) in TASKS {
            let mut app = chooser(task);
            let blown = gust(8000, 4000, 6);
            let both = Incidents {
                delay: Incidents::USUAL.delay,
                ..blown
            };
            let alone = fly(&mut app, NONE, blown);
            let together = fly(&mut app, NONE, both);
            assert!(peak(&alone) > 0.1, "{task:?}: {}", peak(&alone));
            assert_ne!(alone["test"], together["test"], "{task:?}");
            assert_eq!(together["test"]["happened"]["gust"], json!([8., 12.]));
            assert_eq!(together["test"]["happened"]["delay"], json!([8., 12.]));
            // Until something goes wrong the two are the same flight.
            for row in together["profile"].as_array().unwrap() {
                if row[0].as_f64().unwrap() <= 8. {
                    assert_eq!(row[1], 0., "{task:?} at {}", row[0]);
                }
            }
            // With the gust in both, what is left is the work of the delay.
            let late = fly(&mut app, blown, both);
            assert_eq!(late["reference"], {
                let mut same = alone["test"].clone();
                same["what"] = json!(blown);
                same
            });
            assert_eq!(late["test"], together["test"]);
            assert!(app.demo.is_none() && app.dry && !app.has_lesson());
        }
    }

    /// Nobody tells the controller of a gust, whether the flight has begun or not.
    #[test]
    fn a_gust_from_the_start_surprises_as_much_as_one_later() {
        // In «Buscar» it is still climbing away from the start by then.
        for task in [Task::Follow, Task::Watch, Task::Orbit] {
            let mut app = chooser(task);
            let mut most = |from| {
                let trial = fly(&mut app, NONE, gust(from, 4000, 6));
                let rows: Vec<[f64; 8]> = serde_json::from_value(trial["profile"].clone()).unwrap();
                let blowing = rows.iter().filter(|r| r[0] <= f64::from(from) / 1000. + 4.);
                blowing.map(|r| r[1]).fold(0., f64::max)
            };
            let (first, later) = (most(0), most(500));
            assert!(first > 0.7 * later, "{task:?}: {first} m, {later} m");
        }
    }

    #[test]
    fn the_same_trial_again_is_the_same_flight_to_the_last_sample() {
        let mut app = chooser(Task::Follow);
        let what = Incidents::USUAL;
        let first = fly(&mut app, NONE, what);
        assert_eq!(
            (&first["same"], &first["moved"]),
            (&Value::Null, &json!(false))
        );
        let mut again = fly(&mut app, NONE, what);
        assert_eq!(again["same"], true);
        again["same"] = Value::Null;
        assert_eq!(again, first);
        // Against another reference it is another result, whatever the test is.
        let other = fly(&mut app, gust(8000, 4000, 6), what);
        assert_ne!(peak(&other), peak(&first));
        assert_eq!(
            (&other["same"], &other["moved"]),
            (&Value::Null, &json!(false))
        );
        // Nothing wrong in either: no distance at all, and the forecast of the page.
        let clean = fly(&mut app, NONE, NONE);
        assert_eq!((peak(&clean), &clean["same"]), (0., &Value::Null));
        assert_eq!(clean["test"], clean["reference"]);
        let foreseen = rehearse(&mut app).1;
        assert_eq!(clean["test"]["seconds"], foreseen.seconds);
    }

    /// The page may keep a result on screen. The core says when the next one
    /// starts from somewhere else, and flies the reference again from there.
    #[test]
    fn another_start_is_said_and_never_compared_with_the_last_one() {
        type Change = (&'static str, fn(&mut CometaApp));
        let changes: [Change; 5] = [
            ("task", |app| app.autopilot.task = Task::Orbit),
            ("shape", |app| app.autopilot.orbit = Orbit::new(3, false)),
            ("wind", |app| app.demo_wind[0] = !app.demo_wind[0]),
            ("settings", |app| app.settings.gain = 0.3),
            ("nothing", |_| {}),
        ];
        let mut app = chooser(Task::Follow);
        let what = gust(3000, 4000, 6);
        fly(&mut app, NONE, what);
        for (name, change) in changes {
            change(&mut app);
            let trial = fly(&mut app, NONE, what);
            assert_eq!(trial["moved"], name != "nothing", "{name}");
            assert_eq!(trial["same"].is_null(), name != "nothing", "{name}");
            let fresh = Run::upset(
                app.autopilot.setup(),
                start(&app),
                &DemoState::sim_config(&app.settings),
                NONE,
            );
            assert_eq!(trial["reference"], outcome(&fresh, NONE), "{name}");
        }
    }

    #[test]
    fn a_lost_reference_ends_it_there_and_a_late_link_brakes_later() {
        let mut app = chooser(Task::Follow);
        let lost = |delay| Incidents {
            loss: Some(Loss { from: 12_000 }),
            delay,
            ..NONE
        };
        let usual = fly(&mut app, NONE, lost(None));
        let run = &usual["test"];
        let at = run["happened"]["loss"].as_f64().unwrap();
        assert!((at - 12.).abs() < 1e-9);
        assert_eq!(run["seconds"], at);
        assert_eq!(run["result"], "Se perdió la referencia");
        assert_eq!((peak(&usual), &run["complete"]), (0., &json!(false)));
        let rows = usual["profile"].as_array().unwrap();
        assert_eq!(rows.last().unwrap()[0], at, "nobody flies past its end");
        let braking = |run: &Value| {
            assert_eq!(run["coast"]["stopped"], true);
            let path: Vec<[f64; 3]> = serde_json::from_value(run["coast"]["path"].clone()).unwrap();
            assert_eq!(path[0][0], run["seconds"].as_f64().unwrap());
            let way = |step: &[[f64; 3]]| (step[1][1] - step[0][1]).hypot(step[1][2] - step[0][2]);
            let way: f64 = path.windows(2).map(way).sum();
            (path[path.len() - 1][0] - path[0][0], way)
        };
        let (soon, near) = braking(run);
        assert!(
            soon < 2. && (0.1..1.5).contains(&near),
            "{soon} s, {near} m"
        );
        let delay = Some(Delay {
            from: 8000,
            lasts: 10_000,
            late: 1000,
        });
        let (later, further) = braking(&fly(&mut app, NONE, lost(delay))["test"]);
        assert!(
            later > soon + 0.8 && further > near + 0.5,
            "{later} s, {further} m"
        );
        // Its speed goes through zero as the gust ends: that is not stopping.
        let blown = |lasts, speed, from| Incidents {
            loss: Some(Loss { from }),
            ..gust(8000, lasts, speed)
        };
        let (later, further) = braking(&fly(&mut app, NONE, blown(2000, 8, 8500))["test"]);
        assert!(later > 2.5 && further > 1.5, "{later} s, {further} m");
        // And one that ends against a tree has not stopped by itself.
        let run = &fly(&mut app, NONE, blown(4000, 10, 11_000))["test"];
        assert_eq!(run["result"], "Se perdió la referencia");
        let coast = &run["coast"];
        assert_eq!(
            (&coast["hit"], &coast["stopped"]),
            (&json!(true), &json!(false))
        );
    }

    #[test]
    fn what_comes_after_the_end_never_happened_and_is_cut_where_it_ended() {
        let mut app = chooser(Task::Follow);
        let what = Incidents {
            gust: Some(Gust {
                from: 20_000,
                lasts: 4000,
                speed: 6,
            }),
            delay: Some(Delay {
                from: 10_000,
                lasts: 9000,
                late: 200,
            }),
            loss: Some(Loss { from: 12_000 }),
        };
        let trial = fly(&mut app, what, NONE);
        // It is over by then; the other one goes on, from where the profile stops.
        assert_eq!(trial["rest"][0], json!([]));
        let rest = trial["rest"][1].as_array().unwrap();
        let common = trial["profile"].as_array().unwrap().last().unwrap();
        let step = |i: usize| rest[0][i].as_f64().unwrap() - common[6 + i].as_f64().unwrap();
        assert!(rest.len() > 300 && step(0).hypot(step(1)) < 0.5);
        let happened = &trial["reference"]["happened"];
        assert_eq!(happened["gust"], Value::Null);
        assert_eq!(happened["delay"], json!([10., 12.]));
        // Blown against a tree before the reference could be lost.
        let what = Incidents {
            gust: Some(Gust {
                from: 8000,
                lasts: 4000,
                speed: 10,
            }),
            loss: Some(Loss { from: 30_000 }),
            ..NONE
        };
        let run = &fly(&mut app, NONE, what)["test"];
        assert_eq!(run["result"], "Contacto con un obstáculo");
        assert_eq!(
            (&run["happened"]["loss"], &run["coast"]),
            (&Value::Null, &Value::Null)
        );
    }

    #[test]
    fn only_a_few_known_figures_get_as_far_as_the_simulator() {
        let mut app = chooser(Task::Follow);
        let good = json!({ "gust": { "from": 0, "lasts": 500, "speed": 1 } });
        for (wrong, bad) in [
            (
                "early",
                json!({ "gust": { "from": -500, "lasts": 500, "speed": 1 } }),
            ),
            (
                "late",
                json!({ "gust": { "from": 44_500, "lasts": 500, "speed": 1 } }),
            ),
            (
                "huge",
                json!({ "gust": { "from": 1e300, "lasts": 500, "speed": 1 } }),
            ),
            (
                "long",
                json!({ "delay": { "from": 0, "lasts": 60_000, "late": 100 } }),
            ),
            (
                "between",
                json!({ "delay": { "from": 0, "lasts": 510, "late": 100 } }),
            ),
            (
                "fraction",
                json!({ "delay": { "from": 0, "lasts": 500, "late": 100.5 } }),
            ),
            (
                "none",
                json!({ "delay": { "from": 0, "lasts": 500, "late": 0 } }),
            ),
            (
                "gale",
                json!({ "gust": { "from": 0, "lasts": 500, "speed": 11 } }),
            ),
            (
                "text",
                json!({ "gust": { "from": "0", "lasts": 500, "speed": 1 } }),
            ),
            ("short", json!({ "gust": { "from": 0, "speed": 1 } })),
            ("at once", json!({ "loss": { "from": 0 } })),
            ("unknown", json!({ "rain": {} })),
            ("a list", json!([])),
        ] {
            for args in [
                json!({ "reference": good, "test": bad }),
                json!({ "reference": bad, "test": good }),
            ] {
                assert!(ask(&mut app, "pilot.trial", args).is_err(), "{wrong}");
            }
            assert!(
                ask(&mut app, "pilot.keep", json!({ "what": bad })).is_err(),
                "{wrong}"
            );
        }
        assert!(ask(&mut app, "pilot.trial", json!({ "test": good })).is_err());
        assert!(app.autopilot.lab.last.is_none() && app.autopilot.lab.saved.is_empty());
        // Only the walker of «Sígueme» can be lost.
        let lost = json!({ "loss": { "from": 12_000 } });
        for (task, _) in TASKS {
            app.autopilot.task = task;
            let args = json!({ "reference": good, "test": lost });
            let answer = ask(&mut app, "pilot.trial", args);
            assert_eq!(answer.is_ok(), task == Task::Follow, "{task:?}");
        }
    }

    #[test]
    fn a_backwards_drift_cannot_complete_an_orbit() {
        use std::f64::consts::{PI, TAU};

        let mut app = chooser(Task::Orbit);
        let cfg = DemoState::sim_config(&app.settings);
        let mut failures = Vec::new();
        for clockwise in [true, false] {
            app.autopilot.orbit = Orbit::new(3, clockwise);
            for lasts in (3000..=8000).step_by(1000) {
                let incidents = Incidents {
                    delay: Some(Delay {
                        from: 0,
                        lasts: 45_000,
                        late: 1000,
                    }),
                    ..gust(0, lasts, 10)
                };
                let trial = Run::upset(app.autopilot.setup(), start(&app), &cfg, incidents);
                let guide = &trial.guide;
                if guide.coverage() != Some((4, 4)) {
                    continue;
                }
                let around = |i: usize| {
                    let s = &guide.samples()[i];
                    (s.drone[0] - s.target[0]).atan2(s.drone[1] - s.target[1])
                };
                let net: f64 = (1..guide.samples().len())
                    .map(|i| (around(i) - around(i - 1) + PI).rem_euclid(TAU) - PI)
                    .sum();
                if (if clockwise { net } else { -net }) < 0.95 * TAU {
                    failures.push((clockwise, lasts, net.to_degrees()));
                }
            }
        }
        assert!(failures.is_empty(), "false completions: {failures:?}");
    }

    #[test]
    fn a_gust_across_the_centre_does_not_skip_two_quarters() {
        let mut app = chooser(Task::Orbit);
        app.demo_wind[0] = true;
        for (radius, from) in [(5, 3000), (4, 2000)] {
            app.autopilot.orbit = Orbit::new(radius, true);
            let trial = fly(&mut app, NONE, gust(from, 4000, 10));
            let run = &trial["test"];
            // The unperturbed copy goes around once. The other crosses the
            // centre and must return to the missed arc before claiming a lap.
            let clean = trial["reference"]["seconds"].as_f64().unwrap();
            assert_eq!(trial["reference"]["passes"], json!([4, 4]));
            assert!(run["seconds"].as_f64().unwrap() > clean, "{radius} m");
            assert!(run["cut"].as_f64().is_some_and(|t| t < clean));
            assert!(trial["reference"]["cut"].is_null());
        }
    }

    /// The worst that can be asked for still ends, is finite and stays small.
    #[test]
    fn the_strongest_incidents_still_end_within_their_time_and_their_size() {
        let worst = Incidents {
            gust: Some(Gust {
                from: 0,
                lasts: 45_000,
                speed: 10,
            }),
            delay: Some(Delay {
                from: 0,
                lasts: 45_000,
                late: 1000,
            }),
            loss: None,
        };
        for (task, _) in TASKS {
            for wind in [true, false] {
                let mut app = chooser(task);
                app.demo_wind[0] = wind;
                let trial = fly(&mut app, NONE, worst);
                assert!(
                    trial["test"]["seconds"].as_f64().unwrap() < 45.02,
                    "{task:?}"
                );
                assert!(
                    trial["profile"].as_array().unwrap().len() <= 904,
                    "{task:?}"
                );
                assert!(trial.to_string().len() < 200_000, "{task:?}");
            }
        }
    }

    #[test]
    fn it_remembers_the_last_trial_and_a_few_put_aside_until_the_app_closes() {
        let mut app = chooser(Task::Follow);
        let open = |app: &mut CometaApp| ask(app, "pilot.incidents", json!({})).unwrap().unwrap();
        let first = open(&mut app);
        assert!(first["test"]["gust"].is_object() && first["test"]["delay"].is_null());
        assert_eq!(first["reference"], json!(NONE));
        let mut what = Incidents::USUAL;
        fly(&mut app, gust(0, 1000, 3), what);
        for speed in 1..=8 {
            let args = json!({ "what": gust(1000, 2000, speed) });
            ask(&mut app, "pilot.keep", args.clone()).unwrap();
            ask(&mut app, "pilot.keep", args).unwrap();
        }
        let kept = open(&mut app);
        assert_eq!(kept["test"], json!(what));
        assert_eq!(kept["reference"], json!(gust(0, 1000, 3)));
        assert_eq!(kept["saved"].as_array().unwrap().len(), SAVED);
        assert_eq!(kept["saved"][5]["gust"]["speed"], 6);
        let args = json!({ "what": gust(1000, 2000, 2) });
        let left = ask(&mut app, "pilot.forget", args).unwrap().unwrap();
        assert_eq!(
            (
                left[0]["gust"]["speed"].clone(),
                left[1]["gust"]["speed"].clone()
            ),
            (json!(1), json!(3))
        );
        // Elsewhere there is nobody to lose, and what was tried is not forgotten.
        app.autopilot.task = Task::Watch;
        what.loss = None;
        assert_eq!(open(&mut app)["test"], json!(what));
        app.autopilot.task = Task::Follow;
        assert_eq!(open(&mut app)["test"], json!(Incidents::USUAL));
    }

    #[test]
    fn nothing_is_flown_or_told_outside_the_chooser_or_with_anything_connected() {
        type Change = (&'static str, fn(&mut CometaApp));
        let cases: [Change; 7] = [
            ("another page", |app| app.show_tab(Tab::Settings)),
            ("the exercise by hand", |app| app.autopilot.drill = true),
            ("a shape half drawn", |app| {
                app.autopilot.draft = Some(Draft::new(SearchArea::FULL))
            }),
            ("a link in progress", |app| {
                app.banner_stage = "connecting".into()
            }),
            ("an aircraft", |app| app.snapshot.stage = Stage::Live),
            ("a lost link after a flight", |app| {
                app.snapshot.stage = Stage::Disconnected;
                app.snapshot.flew_this_session = true;
                app.snapshot.osd = None;
            }),
            ("sticks that are sent", |app| {
                app.snapshot.stage = Stage::Live;
                app.dry = false;
                app.snapshot.dry = false;
            }),
        ];
        for (name, change) in cases {
            let mut app = chooser(Task::Follow);
            change(&mut app);
            for order in [
                "pilot.incidents",
                "pilot.trial",
                "pilot.keep",
                "pilot.forget",
            ] {
                let what = Incidents::USUAL;
                let args = json!({ "reference": NONE, "test": what, "what": what });
                assert_eq!(
                    ask(&mut app, order, args),
                    Ok(Some(Value::Null)),
                    "{name}, {order}"
                );
            }
            let lab = &app.autopilot.lab;
            assert!(lab.last.is_none() && lab.saved.is_empty(), "{name}");
            assert!(
                app.demo.is_none() && app.controller.shared().is_none(),
                "{name}"
            );
        }
    }

    #[test]
    fn a_running_simulator_does_not_notice() {
        let (mut app, dir) = demo_app("incidents");
        app.show_tab(Tab::Autopilot);
        for wind in [true, false] {
            app.demo_wind[0] = wind;
            let state = |app: &CometaApp| {
                let demo = app.demo.as_ref().unwrap();
                let sim = &demo.sim;
                (
                    (sim.pose(), sim.wind_enabled(), sim.battery_state()),
                    (demo.seq, app.demo_paused, app.menu_open, app.has_lesson()),
                )
            };
            let before = state(&app);
            let trial = fly(&mut app, NONE, Incidents::USUAL);
            assert_eq!(state(&app), before);
            assert!(!app.prepared_lesson() && !app.guiding());
            let pose = before.0 .0;
            assert_eq!(trial["profile"][0][2], pose.up - pose.ground);
        }
        drop(app);
        std::fs::remove_dir_all(dir).ok();
    }
}
