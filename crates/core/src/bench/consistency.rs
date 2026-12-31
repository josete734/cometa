//! A missing, old or contradictory answer must not certify a bench check.
use super::checks::{self, tests_support::reading};
use super::failsafe::{FailsafeResult, FailsafeStep, FailsafeTest, FailsafeWhy};
use super::mock::{MockFc, Scenario};
use super::*;

fn at(r: &Reading, id: &str) -> Estado {
    checks::run(r, &METEOR75_PRO)
        .into_iter()
        .find(|c| c.id == id)
        .unwrap()
        .estado
}

fn drive(t: &mut FailsafeTest, flags: u32, throttle: u16, s: f32) {
    let st = proto::Status {
        arming_flags: flags,
        arming_flag_count: 26,
        ..Default::default()
    };
    for _ in 0..(s / 0.12).ceil() as usize {
        t.observe(
            Some(&st),
            &[vec![1500, 1500, 1500, throttle, 1000]],
            Some(700),
            0.12,
        );
    }
}

#[test]
fn the_overall_verdict_needs_every_answer() {
    let mut clean = reading(&Scenario::usb_only());
    (clean.version, clean.api) = (Some((26, 12, 2)), Some((1, 49)));
    clean.features = Some(METEOR75_PRO.features | proto::feature::TELEMETRY);
    let mut p = METEOR75_PRO;
    p.firmware = (26, 12, 2);
    let all = |r: &Reading| checks::overall(&checks::run(r, &p));
    assert_eq!(all(&clean), Estado::Pass);
    let b = reading(&Scenario::with_battery());
    let powered = |motors| {
        let mut r = clean.clone();
        (r.battery, r.analog, r.status, r.motors) = (b.battery, b.analog, b.status.clone(), motors);
        r
    };
    assert_eq!(all(&powered(b.motors.clone())), Estado::Pass);
    assert_eq!(all(&powered(None)), Estado::Na);
    let mut mute = Scenario::with_battery();
    mute.esc_temp_c = 0;
    let mut r = powered(reading(&mute).motors);
    r.dshot_telem_seen = false;
    assert_eq!(all(&r), Estado::Na);
    let mut r = clean.clone();
    let bat = r.battery.as_mut().unwrap();
    (bat.cells, bat.state) = (0, proto::BATTERY_INIT);
    assert_eq!(all(&r), Estado::Na);
    let mut blind = Scenario::usb_only();
    blind.meters = [0, 0];
    let mut r = clean.clone();
    r.battery_config = reading(&blind).battery_config;
    assert_eq!(all(&r), Estado::Na);
}

#[test]
fn lost_frames_warn_above_one_per_cent() {
    for (bad, want) in [
        (0, Estado::Pass),
        (100, Estado::Pass),
        (101, Estado::Warn),
        (9_999, Estado::Warn),
        (10_000, Estado::Warn),
    ] {
        let mut r = reading(&Scenario::with_battery());
        r.motors.as_mut().unwrap()[2].invalid_centi_pct = bad;
        assert_eq!(at(&r, "B18"), want, "{bad}");
    }
}

#[test]
fn only_a_confirmed_usb_alone_excuses_mute_escs() {
    let mut s = Scenario::with_battery();
    (s.arming_flags, s.motors_invalid_centi_pct, s.esc_temp_c) =
        (s.arming_flags | 1 << 20, 10_000, 0);
    let mut r = reading(&s);
    r.battery = None;
    r.flag_age_s[20] = 600.0;
    assert_eq!((at(&r, "B08"), at(&r, "B18")), (Estado::Na, Estado::Na));
    assert_eq!(at(&reading(&Scenario::usb_only()), "B08"), Estado::Pass);
}

#[test]
fn an_impossible_throttle_never_passes_and_a_real_one_still_does() {
    for us in [0, 1, 749, 2251, 65_535] {
        let mut t = FailsafeTest::default();
        t.start();
        drive(&mut t, 0, 988, 2.0);
        drive(&mut t, 1 << 2, us, 20.0);
        assert_eq!(
            t.result,
            Some(FailsafeResult::Inconclusive(FailsafeWhy::NoData)),
            "{us}"
        );
    }
    for us in [750, 885, 988] {
        let mut t = FailsafeTest::default();
        t.start();
        drive(&mut t, 0, 1200, 2.0);
        drive(&mut t, 1 << 2, us, 3.0);
        drive(&mut t, 0, 1200, 2.0);
        assert_eq!(t.result, Some(FailsafeResult::Passed), "{us}");
    }
}

#[test]
fn a_failure_stands_until_it_passes() {
    let mut r = reading(&Scenario::with_battery().with_radio(1200));
    let t = &mut r.failsafe_test;
    t.start();
    drive(t, 0, 1200, 2.0);
    drive(t, 1 << 2, 1200, 4.0);
    t.reset();
    t.start();
    t.interrupt(FailsafeWhy::Unplugged);
    assert_eq!(at(&r, "B22"), Estado::Fail);
    let configuration = r.failsafe.take();
    assert_eq!(at(&r, "B22"), Estado::Fail);
    r.failsafe = configuration;
    let t = &mut r.failsafe_test;
    t.start();
    drive(t, 0, 1200, 2.0);
    drive(t, 1 << 2, 885, 3.0);
    assert_eq!(t.step, Some(FailsafeStep::TurnOnTx));
    drive(t, 0, 1200, 2.0);
    assert_eq!(t.result, Some(FailsafeResult::Passed));
    assert_eq!(at(&r, "B22"), Estado::Pass);
}

#[test]
fn empty_or_inconsistent_flash_sizes_do_not_prove_available_space() {
    let mut r = reading(&Scenario::usb_only());
    assert_eq!(at(&r, "B19"), Estado::Pass);
    let mut d = vec![3];
    d.extend([0u8; 12]);
    r.flash = proto::dataflash_summary(&d);
    assert_eq!(at(&r, "B19"), Estado::Na);
    let mut odd = Scenario::usb_only();
    odd.flash_used = odd.flash_total + 1;
    let mut link = FcLink::new(Box::new(MockFc::new(odd)));
    let mut r = Reading::default();
    read_static(&mut link, &mut r).unwrap();
    read_live(&mut link, &mut r, 0, 0.04).unwrap();
    assert_eq!(at(&r, "B19"), Estado::Na);
}

#[test]
fn escs_are_unconfirmed_after_a_battery_swap() {
    let on = Scenario::with_battery();
    let first = Scenario::usb_only();
    let mut off = on.clone();
    (off.cells, off.vbat_cv) = (0, 69);
    let fc = MockFc::new(first);
    let log = fc.log();
    let mut link = FcLink::new(Box::new(fc));
    let mut r = Reading::default();
    read_static(&mut link, &mut r).unwrap();
    let mut look = |board: Option<Scenario>| {
        lock(&log).next = board;
        (0..2).for_each(|_| read_live(&mut link, &mut r, 0, 0.4).unwrap());
        at(&r, "B18")
    };
    // USB first, then the battery: the order it asks for.
    assert_eq!(look(None), Estado::Na);
    assert_eq!(look(Some(on.clone())), Estado::Pass);
    assert_eq!(look(Some(off)), Estado::Na);
    assert_eq!(look(Some(on)), Estado::Na);
}

#[test]
fn the_file_only_gets_its_name_when_it_is_right() {
    let mut board = Scenario::usb_only();
    board.flash_data = (0..20_000u32).map(|i| i as u8).collect();
    board.flash_used = 20_000;
    let want = board.flash_data.clone();
    let mut link = FcLink::new(Box::new(MockFc::new(board)));
    let status = proto::Status {
        arming_flag_count: 26,
        ..Default::default()
    };
    let flash = proto::FlashSummary {
        supported: true,
        ready: true,
        sectors: 4096,
        used_bytes: 20_000,
        total_bytes: 16_777_216,
    };
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.bbl");
    blackbox::download_to_file(
        &mut link,
        Some(&status),
        Some(flash),
        &path,
        &AtomicBool::new(false),
        |_, _| {},
    )
    .unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), want);
    assert_eq!(
        std::fs::read_dir(dir.path()).unwrap().count(),
        1,
        "left a temporary copy"
    );
}

#[test]
fn axis_prompt_requires_a_disarmed_board_and_verified_usb_power() {
    let mut r = reading(&Scenario::usb_only());
    assert_eq!(r.axes_block(), None);
    let level = r.attitude.unwrap();
    r.axis_test.start(level);
    r.push_status(None);
    assert!(!r.axis_test.is_running());
    assert!(r.axis_test.interrupted);
    assert!(r.axes_block().is_some());

    r.axis_test.start(level);
    assert!(!r.axis_test.interrupted);
    r.push_status(reading(&Scenario::armed()).status);
    assert!(!r.axis_test.is_running());
    assert!(r.axes_block().is_some());

    for mut board in [
        reading(&Scenario::usb_only()),
        reading(&Scenario::with_battery()),
    ] {
        board.battery_config = None;
        assert!(board.axes_block().is_some());
    }
    let mut r = reading(&Scenario::usb_only());
    r.power_age_s = 10.0;
    assert!(r.axes_block().is_some());
    let mut r = reading(&Scenario::usb_only());
    r.battery.as_mut().unwrap().state = 255;
    assert!(r.axes_block().is_some());
    assert_eq!(at(&r, "B08"), Estado::Na);
    let mut r = reading(&Scenario::with_battery());
    assert!(r.axes_block().is_some());
    assert!(r.guided_block().is_none());
    r.motors.as_mut().unwrap()[2].rpm = 10;
    assert!(r.guided_block().is_some());
    assert_eq!((at(&r, "B08"), at(&r, "B18")), (Estado::Fail, Estado::Fail));
}

#[test]
fn only_a_sustained_loss_of_status_prompts_a_reconnect() {
    let mut r = reading(&Scenario::usb_only());
    let status = r.status.clone();
    for i in 1..=8 {
        r.status_age_s = 0.5;
        r.push_status(None);
        assert_eq!(r.status_stalled(), i >= 6);
        assert!(r.guided_block().is_some());
    }
    r.push_status(status);
    assert!(!r.status_stalled());
    assert!(r.guided_block().is_none());
}

#[test]
fn a_copy_cannot_keep_live_answers_or_a_movement_prompt_on_screen() {
    let mut r = reading(&Scenario::usb_only());
    r.axis_test.start(r.attitude.unwrap());
    r.forget_live();
    assert_eq!(at(&r, "B08"), Estado::Na);
    assert!(r.status.is_none() && r.attitude.is_none() && r.imu.is_none());
    assert!(r.rc.is_none() && r.battery.is_none() && r.motors.is_none());
    assert!(!r.axis_test.is_running());
    assert!(r.axes_block().is_some());
}
