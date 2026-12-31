use super::super::interaction::isolated_app;
use super::*;
use cometa_core::bench::{
    blackbox::parse_bbl_headers, mock::Scenario, mock_state, BlackboxDownload,
};
use FailsafeResult::{Failed, Inconclusive, Passed};

fn plugged(scenario: Scenario) -> CometaApp {
    let mut app = isolated_app();
    app.connect_brand = "betaflight".into();
    app.banco.pretend = Some(mock_state(scenario));
    app
}

fn ask(app: &mut CometaApp, name: &str, args: Value) {
    command(app, name, &Args::of(args)).unwrap().unwrap();
}

fn board(app: &mut CometaApp) -> &mut BenchState {
    app.banco.pretend.as_mut().unwrap()
}

fn awaiting_confirmation() -> CometaApp {
    let mut app = plugged(Scenario::usb_only());
    app.keys.focused = true;
    app.menu_open = true;
    app.menu_tab = Tab::Connection;
    board(&mut app).level = bench::Level {
        state: LevelState::Ready,
        angles: Some([2.1, -0.3]),
        ticket: Some(12),
    };
    app
}

#[test]
fn calibration_is_a_separate_question_with_one_current_ticket() {
    let mut app = awaiting_confirmation();
    assert_eq!(bench(&mut app)["level"]["ticket"], "12");
    ask(&mut app, "bench.calibrate", json!({"ticket":"11"}));
    assert!(!app.asking());
    ask(&mut app, "bench.calibrate", json!({"ticket":"12"}));
    assert!(app.asking() && app.confirm.as_ref().unwrap().danger);
    app.answer_confirm(app.confirm_id + 1, true);
    assert!(app.asking());
    app.answer_confirm(app.confirm_id, false);
    assert!(!app.asking());
    ask(&mut app, "bench.calibrate", json!({"ticket":"12"}));
    board(&mut app).level.ticket = Some(13);
    tick(&mut app);
    assert!(!app.asking());
}

#[test]
fn calibration_expires_on_blur_busy_bench_cable_loss_page_change_or_timeout() {
    for invalidate in [
        (|app: &mut CometaApp| app.keys.focused = false) as fn(&mut CometaApp),
        |app| board(app).reading.failsafe_test.start(),
        |app| {
            board(app).blackbox = BlackboxState::Downloading {
                done: 0,
                total: 100,
            }
        },
        |app| board(app).reading.axis_test.start(Default::default()),
        |app| board(app).phase = Phase::Waiting,
        |app| app.menu_tab = Tab::Settings,
        |app| app.leaving = true,
    ] {
        let mut app = awaiting_confirmation();
        ask(&mut app, "bench.calibrate", json!({"ticket":"12"}));
        assert!(app.asking());
        invalidate(&mut app);
        assert!(bench(&mut app)["level"]["ticket"].is_null());
        tick(&mut app);
        assert!(!app.asking());
    }
    let app = awaiting_confirmation();
    assert!(!current_offer(
        &app,
        12,
        Instant::now() - Duration::from_secs(31)
    ));
}

/// A failsafe check that ended at that step, with what it had seen by then.
fn ended(step: FailsafeStep, result: FailsafeResult, throttle: [u16; 2]) -> FailsafeTest {
    let mut test = FailsafeTest::default();
    (test.step, test.result) = (Some(step), Some(result));
    test.disarmed_reads = 120;
    test.linked = step > FailsafeStep::CheckRcLink;
    test.lost = step > FailsafeStep::TurnOffTx;
    test.throttle_before = Some(throttle[0]);
    test.throttle_lost = test.lost.then_some(throttle[1]);
    test.throttle_fell = step == FailsafeStep::TurnOnTx && throttle[1] < throttle[0];
    test.recovered = result == Passed;
    test
}

fn pad(rx: f64) -> cometa_core::sticks::GamepadReading {
    cometa_core::sticks::GamepadReading {
        lx: 0.,
        ly: 0.,
        rx,
        ry: 0.,
        lt: 0.,
        rt: 0.,
        buttons: 0,
        packet: 0,
        slot: None,
    }
}

pub(super) fn scenes() -> Vec<CometaApp> {
    let mut idle = isolated_app();
    idle.connect_brand = "betaflight".into();

    let mut busy = plugged(Scenario::cli_open());
    let state = board(&mut busy);
    let level = state.reading.attitude.unwrap_or_default();
    state.reading.axis_test.start(level);
    state.reading.failsafe_test.start();
    state.reading.power_age_s = 6.;
    state.blackbox = BlackboxState::Downloading {
        done: 4096,
        total: 400_000,
    };
    state.checks = bench::checks::run(&state.reading, &METEOR75_PRO);
    busy.pad_reading = Some(pad(0.));

    let mut armed = plugged(Scenario::armed());
    let state = board(&mut armed);
    state.blackbox = BlackboxState::Failed("La flash está vacía (0 B).".into());
    let kept = Failed(FailsafeWhy::KeepsSending);
    state.reading.failsafe_test = ended(FailsafeStep::TurnOffTx, kept, [988, 988]);

    // Held in the hand, and it has not said whether it is armed.
    let mut unsure = plugged(Scenario::usb_only());
    let state = board(&mut unsure);
    state.reading.attitude.as_mut().unwrap().roll_deg = 40.;
    state.reading.status = None;
    let unseen = Inconclusive(FailsafeWhy::ThrottleUnseen);
    state.reading.failsafe_test = ended(FailsafeStep::TurnOnTx, unseen, [988, 988]);

    let mut waiting = plugged(Scenario::usb_only());
    let state = board(&mut waiting);
    state.phase = Phase::Waiting;
    state.reading = Reading::default();
    state.checks.clear();

    let mut done = plugged(Scenario::with_battery().with_radio(988));
    let state = board(&mut done);
    state.reading.radio.dropouts = 2;
    state.reading.radio.channels[1].rest = None;
    state.reading.failsafe_test = ended(FailsafeStep::TurnOnTx, Passed, [988, 885]);
    state.reading.axis_test.phase = AxisTestPhase::Finished;
    state.reading.axis_test.outcomes = [
        AxisStepOutcome::Pass,
        AxisStepOutcome::Pass,
        AxisStepOutcome::Inverted,
        AxisStepOutcome::Crossed,
        AxisStepOutcome::NoResponse,
        AxisStepOutcome::NotMoved,
    ];
    state.checks = bench::checks::run(&state.reading, &METEOR75_PRO);
    state.blackbox = BlackboxState::Done(BlackboxDownload {
        path: "blackbox.bbl".into(),
        bytes: 400_000,
        sha256: "3f2a".repeat(16),
        verified: true,
        logs: parse_bbl_headers(&Scenario::demo().flash_data),
    });

    vec![idle, busy, armed, unsure, waiting, done]
}

#[test]
fn opening_the_bench_starts_no_flight_engine_and_a_flight_closes_it() {
    let mut app = plugged(Scenario::usb_only());
    ask(&mut app, "bench.axes", json!({"do": "start"}));
    (crate::app::connect::ZONE.command)(&mut app, "connect.go", &Args::of(json!({}))).unwrap();
    assert!(app.controller.last_connect_kind.is_none() && app.demo.is_none());
    app.snapshot.stage = Stage::Live;
    app.snapshot.method = "crsf".into();
    tick(&mut app);
    assert!(!app.banco.active(), "a flight session closes the bench");
}

/// The states of a list of the page, in order.
fn states(list: &Value) -> Vec<&str> {
    let steps = list.as_array().unwrap().iter();
    steps.map(|step| step["state"].as_str().unwrap()).collect()
}

#[test]
fn the_failsafe_check_says_what_it_saw_and_what_it_did_not() {
    use FailsafeStep::{CheckRcLink, ConfirmFailsafe, TurnOffTx, TurnOnTx};
    let mut app = plugged(Scenario::usb_only());
    let page = bench(&mut app)["failsafe"].clone();
    assert_eq!(
        (&page["state"], &page["evidence"]),
        (&json!("idle"), &json!([]))
    );
    assert_eq!(states(&page["steps"]), ["todo"; 4]);
    let mut unseen = ended(
        TurnOnTx,
        Inconclusive(FailsafeWhy::ThrottleUnseen),
        [988, 988],
    );
    unseen.recovered = true;
    for (test, state, evidence) in [
        (
            ended(TurnOnTx, Passed, [988, 885]),
            "passed",
            ["seen", "seen", "seen", "seen", "seen", "missing"],
        ),
        (
            ended(
                ConfirmFailsafe,
                Failed(FailsafeWhy::ThrottleUp),
                [1500, 1500],
            ),
            "failed",
            ["seen", "seen", "seen", "wrong", "missing", "missing"],
        ),
        (
            ended(TurnOffTx, Failed(FailsafeWhy::KeepsSending), [988, 988]),
            "failed",
            ["seen", "seen", "wrong", "missing", "missing", "missing"],
        ),
        // The throttle was already down: the link was seen to go and come back.
        (
            unseen,
            "unsure",
            ["seen", "seen", "seen", "missing", "seen", "missing"],
        ),
        // Pulled out in the middle: neither passed nor failed.
        (
            ended(TurnOffTx, Inconclusive(FailsafeWhy::Unplugged), [988, 988]),
            "unsure",
            ["seen", "seen", "missing", "missing", "missing", "missing"],
        ),
        (
            ended(CheckRcLink, Inconclusive(FailsafeWhy::Armed), [988, 988]),
            "unsure",
            [
                "wrong", "missing", "missing", "missing", "missing", "missing",
            ],
        ),
    ] {
        board(&mut app).reading.failsafe_test = test;
        let page = bench(&mut app)["failsafe"].clone();
        assert_eq!(page["state"], state, "{page:#}");
        assert_eq!(states(&page["evidence"]), evidence, "{page:#}");
        assert_eq!(page["steps"], json!([]));
    }
}

/// While it waits for the link to come back, the step nobody saw stays undone.
#[test]
fn a_throttle_nobody_saw_fall_leaves_its_step_undone() {
    let mut app = plugged(Scenario::usb_only());
    let mut test = ended(FailsafeStep::TurnOnTx, Passed, [988, 988]);
    (test.result, test.recovered) = (None, false);
    board(&mut app).reading.failsafe_test = test;
    let page = bench(&mut app)["failsafe"].clone();
    assert_eq!(page["state"], "running");
    assert_eq!(states(&page["steps"]), ["done", "done", "todo", "now"]);
    assert!(!page["detail"].as_str().unwrap().contains("bajado solo"));
}

#[test]
fn the_failsafe_check_never_asks_for_throttle() {
    use FailsafeWhy::*;
    let causes = [
        NoLink,
        Armed,
        Switch,
        NoLoss,
        KeepsSending,
        ThrottleUp,
        ThrottleUnseen,
        NotBack,
        NoData,
        Unplugged,
    ];
    let ends = causes.map(|why| ended(FailsafeStep::TurnOffTx, Inconclusive(why), [988, 988]));
    let running = (0..4).map(|i| {
        let mut test = FailsafeTest::default();
        test.start();
        for _ in 0..i {
            test.step = match test.step {
                Some(FailsafeStep::CheckRcLink) => Some(FailsafeStep::TurnOffTx),
                Some(FailsafeStep::TurnOffTx) => Some(FailsafeStep::ConfirmFailsafe),
                _ => Some(FailsafeStep::TurnOnTx),
            };
        }
        test
    });
    for test in ends.into_iter().chain(running) {
        let (_, title, detail, _) = failsafe_words(&test);
        let words = format!("{title} {detail}").to_lowercase();
        assert!(!words.contains('~'), "a gap without its figure: {words}");
        for asked in ["sube el gas", "subir el gas", "acelera", "da gas"] {
            assert!(!words.contains(asked), "{words}");
        }
    }
}

#[test]
fn a_guided_check_only_starts_when_it_can_be_trusted() {
    let mut app = plugged(Scenario::usb_only());
    let page = bench(&mut app);
    for test in ["axes", "failsafe"] {
        assert_eq!(page[test]["start"]["can"], true, "{test}");
        assert_eq!(page[test]["start"]["why"], Value::Null, "{test}");
    }
    // Nobody says it is disarmed, and it is not on a table.
    let r = &mut board(&mut app).reading;
    let status = r.status.take();
    r.attitude.as_mut().unwrap().pitch_deg = -40.;
    let page = bench(&mut app);
    // Both checks put the unknown arming state ahead of any movement.
    for (test, why) in [("axes", "armada"), ("failsafe", "armada")] {
        assert_eq!(page[test]["start"]["can"], false, "{test}");
        let said = page[test]["start"]["why"].as_str().unwrap();
        assert!(said.contains(why), "{said}");
    }
    board(&mut app).reading.status = status;
    let axes = &bench(&mut app)["axes"];
    assert_eq!(axes["start"]["can"], false);
    assert!(axes["start"]["why"].as_str().unwrap().contains("plana"));
    board(&mut app).reading.status.as_mut().unwrap().mode_flags = 1;
    let page = bench(&mut app);
    assert_eq!(page["failsafe"]["start"]["why"], "El dron está armado.");
}

#[test]
fn never_offer_a_hand_movement_without_a_disarmed_usb_only_board() {
    let mut app = plugged(Scenario::usb_only());
    assert_eq!(bench(&mut app)["axes"]["start"]["can"], true);
    board(&mut app).reading.status = None;
    assert_eq!(bench(&mut app)["axes"]["start"]["can"], false);
    for scenario in [Scenario::armed(), Scenario::with_battery()] {
        let mut app = plugged(scenario);
        let page = bench(&mut app);
        assert_eq!(page["axes"]["start"]["can"], false);
        assert!(page["axes"]["start"]["why"].is_string());
    }
}

#[test]
fn the_page_separates_center_travel_hold_and_the_next_step() {
    let mut app = plugged(Scenario::usb_only());
    let home = proto::Attitude::default();
    let right = proto::Attitude {
        roll_deg: 23.,
        ..home
    };
    let read = |app: &mut CometaApp, pose, n| {
        for _ in 0..n {
            board(app).reading.axis_test.update(pose, 0.04);
        }
        bench(app)["axes"].clone()
    };
    board(&mut app).reading.axis_test.start(home);
    assert_eq!(read(&mut app, home, 5)["stage"], "center");
    assert_eq!(read(&mut app, home, 12)["stage"], "move");
    let hold = read(&mut app, right, 4);
    assert_eq!(hold["stage"], "hold");
    assert_eq!(hold["degrees"], 23);
    assert_eq!(hold["target"], 18);
    let next = read(&mut app, right, 20);
    assert_eq!(next["stage"], "center");
    assert_eq!(next["index"], 1);
    assert_eq!(next["peaks"], json!([23, 0, 0, 0, 0, 0]));
    assert_eq!(next["seconds"], 12);
    let r = &mut board(&mut app).reading;
    r.axis_test.phase = AxisTestPhase::Running(AxisStep::YawLeft);
    r.attitude = Some(proto::Attitude {
        yaw_deg: 25.,
        ..home
    });
    assert_eq!(bench(&mut app)["axes"]["homeTurn"], -25);
}

#[test]
fn a_crossed_pitch_names_the_actual_axis_relative_to_home() {
    let mut app = plugged(Scenario::usb_only());
    let test = &mut board(&mut app).reading.axis_test;
    let home = proto::Attitude {
        roll_deg: 1.,
        pitch_deg: -1.,
        yaw_deg: 355.,
    };
    test.start(home);
    test.phase = AxisTestPhase::Running(AxisStep::PitchUp);
    for _ in 0..16 {
        test.update(home, 0.04);
    }
    for _ in 0..16 {
        test.update(
            proto::Attitude {
                roll_deg: -23.,
                ..home
            },
            0.04,
        );
    }
    let diagnosis = "Se mueve otro eje · Alabeo -24°";
    assert_eq!(bench(&mut app)["axes"]["steps"][2]["detail"], diagnosis);
    let r = &mut board(&mut app).reading;
    r.axis_test.phase = AxisTestPhase::Finished;
    assert!(guided_report(r).contains(diagnosis));
}

#[test]
fn a_movement_nobody_made_is_not_a_fault() {
    let mut app = plugged(Scenario::usb_only());
    let test = &mut board(&mut app).reading.axis_test;
    test.phase = AxisTestPhase::Finished;
    test.outcomes = [AxisStepOutcome::NotMoved; 6];
    (test.reached_deg[0], test.reached_deg[1]) = (7.6, 24.);
    let steps = bench(&mut app)["axes"]["steps"].clone();
    let md = guided_report(&board(&mut app).reading);
    assert!(md.contains(
        "Inclinar a la derecha · Solo se ha movido 7° de 18° · Máximo en el sentido pedido 7°"
    ));
    assert_eq!(states(&steps), ["todo"; 6]);
    assert_eq!(steps[0]["detail"], "Solo se ha movido 7° de 18°");
    assert!(!steps[1]["detail"].as_str().unwrap().contains('°'));
}

#[test]
fn the_receiver_says_how_far_the_sticks_go_and_what_is_wrong() {
    let mut app = plugged(Scenario::with_battery().with_radio(988));
    let rc = bench(&mut app)["rc"].clone();
    assert_eq!(rc["sticks"].as_array().unwrap().len(), 4);
    assert_eq!(rc["sticks"][3]["label"], "Gas");
    let gas = rc["sticks"][3]["detail"].as_str().unwrap();
    assert_eq!(gas, "De 988 a 988 µs · reposo 988, temblor 0");
    assert_eq!(rc["channels"][3]["min"], 988);
    assert_eq!(rc["alerts"], json!([]));
    assert!(rc["quality"].as_str().unwrap().ends_with("0 sin respuesta"));

    let radio = &mut board(&mut app).reading.radio;
    radio.channels[0].rest.as_mut().unwrap().at_us = 1540;
    radio.channels[2].rest = None;
    let rc = bench(&mut app)["rc"].clone();
    let alert = rc["alerts"][0].as_str().unwrap();
    assert!(alert.starts_with("Alabeo: suelta da 1540"), "{alert}");
    assert!(rc["sticks"][2]["detail"]
        .as_str()
        .unwrap()
        .contains("sin ver"));

    // Nothing linked yet: the bars move, but nothing is known of the sticks.
    let rc = bench(&mut plugged(Scenario::usb_only()))["rc"].clone();
    assert_eq!(rc["channels"][0]["min"], Value::Null);
    assert_eq!(rc["sticks"], json!([]));
}

#[test]
fn a_figure_nobody_measures_is_not_shown() {
    let mut app = plugged(Scenario::with_battery());
    let power = bench(&mut app)["power"].clone();
    assert!(power["volts"].is_number() && power["amps"].is_number());
    let config = board(&mut app).reading.battery_config.as_mut().unwrap();
    (config.voltage_source, config.current_source) = (0, 2);
    let power = bench(&mut app)["power"].clone();
    assert!(power["volts"].is_null() && power["amps"].is_null());
}

#[test]
fn all_in_order_needs_everything_looked_at() {
    let mut app = plugged(Scenario::usb_only());
    let says = |state: &BenchState| verdict(state).0;
    let mut state = app.banco.state();
    state.checks.retain(|c| c.estado <= Estado::Pass);
    assert_eq!(says(&state), "Lo comprobado, bien");
    state.checks.retain(|c| c.estado == Estado::Pass);
    assert_eq!(says(&state), "Todo en orden");

    let state = board(&mut app);
    state.reading.failsafe = None;
    state.checks = bench::checks::run(&state.reading, &METEOR75_PRO);
    state.checks.retain(|c| c.estado <= Estado::Pass);
    assert_eq!(verdict(state), ("Faltan datos".into(), "idle"));
}

#[test]
fn the_report_carries_what_was_seen_and_what_was_not() {
    let mut app = plugged(Scenario::with_battery().with_radio(988));
    let md = guided_report(&board(&mut app).reading);
    assert!(md.contains("- Gas: De 988 a 988 µs"), "{md}");
    assert!(md.ends_with("Sin probar\n"), "{md}");

    board(&mut app).reading.failsafe_test = ended(FailsafeStep::TurnOnTx, Passed, [988, 885]);
    let md = guided_report(&board(&mut app).reading);
    for line in [
        "**Superada en la mesa.**",
        "- Visto: Placa desarmada (En 120 lecturas)",
        "- Visto: El gas baja solo (De 988 a 885 µs)",
        "- Sin ver: Motores en vuelo (Desde la mesa no se puede ver)",
    ] {
        assert!(md.contains(line), "{line}: {md}");
    }
    assert!(guided_report(&Reading::default()).contains("Estado del enlace · Sin confirmar"));
}

#[test]
fn channel_values_alone_never_confirm_a_live_radio() {
    let mut app = plugged(Scenario::usb_only().with_radio(1200));
    assert_eq!(bench(&mut app)["rc"]["lost"], false);
    board(&mut app).reading.status = None;
    let rc = bench(&mut app)["rc"].clone();
    assert!(rc["channels"].as_array().is_some_and(|c| !c.is_empty()));
    assert_eq!(rc["lost"], Value::Null);
    assert!(guided_report(&board(&mut app).reading).contains("Estado del enlace · Sin confirmar"));
}

#[test]
fn the_previous_failure_remains_visible_without_inventing_a_throttle_reading() {
    let mut app = plugged(Scenario::usb_only());
    board(&mut app).reading.failsafe_test = ended(
        FailsafeStep::ConfirmFailsafe,
        Failed(FailsafeWhy::ThrottleUp),
        [1430, 1420],
    );
    board(&mut app).reading.failsafe_test.start();
    let running = bench(&mut app)["failsafe"].clone();
    assert_eq!(running["state"], "running");
    assert_eq!(running["tone"], "danger");
    assert!(running["detail"]
        .as_str()
        .unwrap()
        .contains("Fallo anterior sin resolver"));
    board(&mut app).reading.failsafe_test.reset();
    let saved = bench(&mut app)["failsafe"].clone();
    assert_eq!(saved["state"], "failed");
    assert_eq!(saved["evidence"], json!([]));
    let md = guided_report(&board(&mut app).reading);
    for words in [md.as_str(), saved["detail"].as_str().unwrap()] {
        assert!(words.contains("El gas no bajó"), "{words}");
        assert!(
            !words.contains("en 0 µs") && !words.contains("1420") && !words.contains("Sin probar")
        );
    }
    let t = &mut board(&mut app).reading.failsafe_test;
    t.start();
    t.interrupt(FailsafeWhy::NoData);
    let retry = bench(&mut app)["failsafe"].clone();
    assert_eq!(retry["state"], "unsure");
    assert_eq!(retry["tone"], "danger");
    assert!(guided_report(&board(&mut app).reading).contains("Fallo anterior sin resolver"));
}

#[test]
fn another_board_on_the_cable_starts_from_nothing() {
    let mut app = plugged(Scenario::with_battery());
    tick(&mut app);
    let first = app.banco.yaw0;
    assert!(first.is_some());
    let r = &mut board(&mut app).reading;
    r.uid_hash = Some("another".into());
    r.attitude.as_mut().unwrap().yaw_deg += 90.;
    tick(&mut app);
    assert_ne!(app.banco.yaw0, first);

    (crate::app::connect::ZONE.command)(&mut app, "connect.stop", &Args::of(json!({}))).unwrap();
    tick(&mut app);
    assert!(!app.banco.active() && app.banco.board.is_none());
}

#[test]
fn recorded_flights_are_only_read_from_a_disarmed_board() {
    let mut app = plugged(Scenario::armed());
    let page = bench(&mut app);
    assert_eq!(page["blackbox"]["start"]["can"], false);
    assert!(page["blackbox"]["start"]["why"]
        .as_str()
        .unwrap()
        .contains("armado"));
    ask(&mut app, "bench.blackbox", json!({"do": "download"}));
    assert!(app.toasts.iter().any(|t| t.text.contains("armado")));

    board(&mut app).reading.v2 = Some(false);
    assert_eq!(bench(&mut app)["blackbox"]["start"]["can"], false);
    let mut app = plugged(Scenario::usb_only());
    assert_eq!(bench(&mut app)["blackbox"]["start"]["can"], true);
}

#[test]
fn the_page_says_what_to_look_at_first() {
    let mut app = plugged(Scenario::cli_open());
    let page = bench(&mut app);
    assert_eq!(page["review"][0]["tone"], "warn");
    let all = ["review", "good", "skipped"]
        .map(|list| page[list].as_array().unwrap().len())
        .iter()
        .sum::<usize>();
    assert_eq!(all, 22);
    let flags = page["review"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "B08")
        .unwrap();
    assert!(flags["flags"].as_array().unwrap().len() >= 2);
    assert_eq!(page["rc"]["channels"].as_array().unwrap().len(), 12);
    assert_eq!(page["rc"]["channels"][3]["name"], "Gas");
    assert!(page["rc"]["channels"][4]["does"].as_str().unwrap() == "ARM");
}

#[test]
fn the_dry_run_shows_the_radio_response_and_nothing_while_flying() {
    let mut app = isolated_app();
    assert!(sticks(&mut app)["pad"].is_null());
    app.pad_reading = Some(pad(0.5));
    let axes = sticks(&mut app)["pad"]["axes"].clone();
    assert!(axes[0]["plain"].as_f64().unwrap() > 0.);
    assert_ne!(axes[0]["plain"], axes[0]["angle"]);

    app.snapshot.stage = Stage::Live;
    app.snapshot.method = "crsf".into();
    app.snapshot.dry = false;
    assert!(app.is_elrs());
    assert!(sticks(&mut app).is_null());
}
