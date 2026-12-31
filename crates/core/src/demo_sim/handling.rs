//! Behavioural tests through the same Sim interface used by Demo.
//! Coordinates in these cases are local. No device input or wall clock.

use super::tests::{cfg, fly, heroes, hovering, sticks};
use super::*;
use crate::demo::demo_snapshot;

fn launch(profile: SimProfile, workshop: bool) -> Sim {
    let mut sim = Sim::new(&demo_snapshot());
    sim.set_profile(profile);
    sim.reset_at_home(false, workshop);
    sim.set_wind(false);
    sim
}

#[test]
fn manual_pack_preview_matches_each_restart_and_never_chases_height() {
    let mut sim = launch(SimProfile::MeteorElrs, false);
    let mut previous = 0.;
    let mut full = 0.;
    for charge in (50..=100).rev().step_by(5) {
        let (voltage, gas) = Sim::meteor_hover(charge);
        assert!(gas > previous && (24.0..34.).contains(&gas));
        previous = gas;
        sim.reset_free_flight_with_pack(true, false, charge);
        assert_eq!(sim.meteor_stick_percent(), Some(0.));
        assert!(sim.motors.volts > voltage && sim.meteor_locked);
        sim.reset_free_flight_with_pack(false, false, charge);
        assert_eq!(sim.meteor_stick_percent(), Some(gas));
        assert_eq!(sim.motors.volts, voltage);
        assert_eq!(sim.soc, f64::from(charge));
        assert!((sim.motors.lift() - 1.).abs() < 1e-10);
        if charge == 100 {
            full = sim.meteor_level;
        }
        sim.engaged = true;
        let level = sim.meteor_level;
        fly(&mut sim, 0.25, &SimInput::neutral(), &cfg());
        assert_eq!(sim.meteor_level, level);
        assert!(sim.vel[2].abs() < 0.025, "{charge}: {:?}", sim.vel);
        assert!(sim.soc < f64::from(charge));
        let remaining = sim.soc;
        sim.return_to_clearing();
        assert_eq!(sim.soc, remaining);
    }
    // The full-pack setting cannot keep the half-used aircraft level.
    sim.engaged = true;
    sim.meteor_level = full;
    fly(&mut sim, 0.5, &SimInput::neutral(), &cfg());
    assert!(sim.vel[2] < -0.6 && sim.meteor_level == full);
    sim.reset_free_flight_with_pack(false, true, 50);
    assert_eq!(sim.soc, 100.);
    assert_eq!(sim.meteor_stick_percent(), None);
    for legacy in [
        SimProfile::WhoopAngle,
        SimProfile::WhoopAcro,
        SimProfile::Assisted,
    ] {
        sim.set_profile(legacy);
        sim.reset_free_flight_with_pack(false, false, 50);
        assert_eq!(sim.soc, 100.);
        assert_eq!(sim.meteor_stick_percent(), None);
    }
}

fn control(raw: [f64; 4], gain: f64) -> SimInput {
    sim_input_for_profile(
        SimProfile::Assisted,
        raw,
        0.,
        0.05,
        2,
        [false; 4],
        0.35,
        gain,
    )
}

#[test]
fn normal_and_sport_have_circular_gates_without_overriding_sensitivity() {
    for (sport, gain, expected) in [(false, 0.3, 3.0), (false, 0.6, 6.0), (true, 1.0, 8.0)] {
        for x in [-1., 0., 1.] {
            let mut sim = launch(SimProfile::Assisted, false);
            sim.set_sport(sport);
            let input = control([0., 1., x, 1.], gain);
            fly(&mut sim, 6., &input, &cfg());
            let speed = sim.vel[0].hypot(sim.vel[1]);
            assert!(
                (speed - expected).abs() < 0.05,
                "gain {gain} x {x}: {speed}"
            );
            let climb = if sport {
                3.
            } else {
                (gain + 0.1) * CLIMB_PER_CHANNEL
            };
            assert!((sim.vel[2] - climb).abs() < 0.01);
            let mut snapshot = demo_snapshot();
            sim.write(&mut snapshot, &cfg());
            assert_eq!(snapshot.last_sticks, input.channels);
        }
    }
}

#[test]
fn brakes_after_release_then_holds_without_pulling_back_to_release_point() {
    let mut sim = launch(SimProfile::Assisted, false);
    let forward = control([0., 0., 0., 1.], 0.6);
    let original = View::new(&sim.pose());
    sim.step(0.05, &forward, &cfg());
    assert!(sim.pitch < -2. && sim.vel[0].hypot(sim.vel[1]) < 0.15);
    fly(&mut sim, 0.45, &forward, &cfg());
    let in_motion = View::new(&sim.pose());
    assert!(sim.pitch < -15.);
    assert!(
        dot(in_motion.f, original.f) > 0.99999,
        "gimbal is stabilised"
    );
    fly(&mut sim, 4.5, &forward, &cfg());
    let released = sim.pos;
    let mut brake_time = 0.;
    let mut max_pitch = 0.0_f64;
    while sim.vel[0].hypot(sim.vel[1]) >= 0.5 && brake_time < 5. {
        sim.step(0.01, &SimInput::neutral(), &cfg());
        brake_time += 0.01;
        max_pitch = max_pitch.max(sim.pitch);
    }
    let distance = (sim.pos[0] - released[0]).hypot(sim.pos[1] - released[1]);
    println!("Neo 6 m/s to 0.5 m/s: {distance:.3} m in {brake_time:.3} s");
    assert!((3.0..5.5).contains(&distance) && (1.0..2.2).contains(&brake_time));
    assert!(max_pitch > 12.);
    let braking_end = sim.pos;
    fly(&mut sim, 6., &SimInput::neutral(), &cfg());
    assert!((sim.pos[0] - braking_end[0]).hypot(sim.pos[1] - braking_end[1]) < 0.45);
    // The hover sways a few centimetres, it is not frozen.
    assert!(sim.vel[0].hypot(sim.vel[1]) < 0.1);
}

#[test]
fn acro_centre_is_level_hover_on_a_fresh_pack_without_altitude_hold() {
    let mut sim = launch(SimProfile::WhoopAcro, false);
    sim.engaged = true;
    fly(&mut sim, 2., &SimInput::neutral(), &cfg());
    assert!(
        (sim.pos[2] - START_AGL).abs() < 0.15,
        "centre: {:?}",
        sim.pos
    );
    let level = sim.pos[2];
    let neutral = SimInput::neutral();
    sim.quat = quat_from_euler(0., 0., 42.);
    fly(&mut sim, 0.8, &neutral, &cfg());
    assert!((sim.roll - 42.).abs() < 1.);
    assert!(
        sim.pos[2] < level - 0.5,
        "bank without adding power loses height"
    );
}

#[test]
fn reset_waits_for_a_gesture_and_restores_the_selected_scene() {
    for profile in SimProfile::ALL {
        let mut sim = launch(profile, false);
        sim.set_wind(true);
        sim.reset_at_home(true, true);
        assert!(sim.workshop() && sim.still_air());
        assert_eq!(sim.phase(), Phase::Landed);
        assert_eq!((sim.pos, sim.yaw), ([0.; 3], 0.));
        assert!(View::new(&sim.pose()).pos[2] < WHOOP_R);
        sim.reset_at_home(false, true);
        assert_eq!(sim.pos, [0., 0., 1.2]);
        assert!(crate::demo_workshop::collide(sim.pos, DRONE_R).is_none());
        assert!(sim.command(Command::GoHome, &cfg()).is_some());
        fly(&mut sim, 0.2, &sticks(0., 0.35, 0.1, 0.), &cfg());
        let checkpoint = sim.clone();
        sim.wait_for_input();
        fly(&mut sim, 2., &SimInput::neutral(), &cfg());
        assert_eq!(
            (sim.pos, sim.vel, sim.time, sim.soc),
            (
                checkpoint.pos,
                checkpoint.vel,
                checkpoint.time,
                checkpoint.soc
            )
        );
        assert_eq!(sim.sound_state(), checkpoint.sound_state());
        sim.reset_at_home(false, false);
        assert!(!sim.workshop() && sim.wind_enabled());
        assert_eq!(sim.profile(), profile);
        assert_eq!((sim.contact_count(), sim.time, sim.soc), (0, 0., 100.));
    }
}

#[test]
fn listener_stays_at_the_pad_and_hears_the_actual_motor_mix() {
    let mut sim = launch(SimProfile::Assisted, true);
    assert!(sim.shaft_hz().is_none());
    sim.pos = [-3., 0., 1.65];
    sim.vel = [2., 0., 0.];
    let [distance, closing, pan] = sim.listener();
    assert_eq!((distance, closing), (3., 2.));
    assert!((-1.0..-0.8).contains(&pan));
    sim.pos[0] = 3.;
    assert_eq!(sim.listener(), [distance, -closing, -pan]);
    sim.pos[0] = 0.;
    assert_eq!(sim.listener(), [0., 0., 0.]);
    let mut meteor = launch(SimProfile::WhoopAngle, false);
    let hover = meteor.shaft_hz().unwrap();
    assert!(hover.iter().all(|hz| (325.0..345.0).contains(hz)));
    fly(&mut meteor, 0.04, &sticks(0.7, 0., 0., 0.), &cfg());
    let turning = meteor.shaft_hz().unwrap();
    assert!((turning[0] - turning[2]).abs() > 1.);
    meteor.reset_free_flight(true, true);
    assert_eq!(meteor.shaft_hz(), Some([0.; 4]));
}

#[test]
fn hills_screen_the_rotors_without_moving_the_listeners_echo() {
    let mut sim = launch(SimProfile::Assisted, false);
    assert_eq!(sim.acoustics(), None);
    let mut screened = 0;
    let mut echoes = 0;
    for site in demo_world::Landscape::NEW {
        sim.set_landscape(site);
        sim.pos = [0., 0., 3.];
        let [time, gain, mask] = sim.acoustics().unwrap();
        assert_eq!(mask, 0.);
        assert!((0.0..0.6).contains(&time) && (0.0..0.23).contains(&gain));
        if gain > 0. {
            assert!(time > 0.07);
            echoes += 1;
        }
        for i in 0..40 {
            let (e, n) = (i as f64 * 0.157).sin_cos();
            sim.pos = [
                e * 320.,
                n * 320.,
                sim.world.ground_h(e * 320., n * 320.) + 5.,
            ];
            let [delay, level, obstruction] = sim.acoustics().unwrap();
            assert_eq!((delay, level), (time, gain));
            assert!((0.0..=1.0).contains(&obstruction));
            if obstruction > 0.8 {
                screened += 1;
            }
        }
    }
    assert!(screened > 0 && echoes > 0);
    sim.reset_free_flight(true, true);
    assert_eq!(sim.acoustics(), None);
}

#[test]
fn workshop_lens_stays_below_ceiling_and_can_clear_the_table() {
    let mut sim = launch(SimProfile::Assisted, true);
    fly(&mut sim, 5., &sticks(0., 0., 1., 0.), &cfg());
    assert!(sim.in_contact() && !sim.crashed());
    assert_eq!(sim.contact_count(), 1);
    let view = View::new(&sim.pose());
    assert!(view.pos[2] > 3. && view.pos[2] < 4.);
    sim.reset_at_home(false, true);
    fly(&mut sim, 0.65, &sticks(0., 0., -0.75, 0.), &cfg());
    fly(&mut sim, 5.5, &sticks(0., 1., 0., 0.), &cfg());
    assert_eq!(sim.contact_count(), 0, "door and table: {:?}", sim.pos);
    assert!(sim.pos[1] > 8. && (0.45..0.95).contains(&sim.pos[2]));
    assert!((sim.vel[1] - 1.8).abs() < 0.03);
}

#[test]
fn soft_brush_scrape_and_direct_impact_have_different_consequences() {
    let tree = heroes().trees()[0];
    let mut notes = Vec::new();
    let mut brush = hovering(
        heroes(),
        tree.e + tree.crown_r + DRONE_R + 0.005,
        tree.n,
        tree.crown().0,
        0.,
    );
    brush.vel = [-6., 1., 0.];
    brush.advance(0.01, &mut notes);
    assert!(brush.in_contact() && !brush.crashed());
    assert_eq!(brush.sound_state()[3], 1.);
    assert!(brush.vel[1] > 0.8);
    let mut sim = launch(SimProfile::Assisted, true);
    sim.pos = [0., -4. + DRONE_R + 0.005, 1.];
    sim.vel = [5., -1., 0.];
    sim.advance(0.01, &mut notes);
    assert!(!sim.crashed() && sim.vel[0] > 3. && sim.vel[1] > 0.);
    assert_eq!(sim.contact_count(), 1);
    let [_, _, impulse, material] = sim.sound_state();
    assert_eq!(material, 2.);
    sim.time += 0.16;
    assert!(!sim.in_contact() && sim.collided_recently());
    assert!(sim.sound_state()[2] < 0.4 * impulse);
    sim.vel = [0., -8., 0.];
    sim.advance(0.1, &mut notes);
    assert!(sim.crashed() && sim.pos[1] >= -4. + DRONE_R - 1e-8);
    assert_eq!(sim.sound_state()[0], 0.);
    sim.engaged = true;
    fly(&mut sim, 0.5, &sticks(0., 0., 1., 0.), &cfg());
    assert_eq!(sim.phase(), Phase::Landed);
    assert_eq!(sim.contact_count(), 2);
    assert_eq!(sim.sound_state()[3], 3.);
    assert!(sim.command(Command::Takeoff, &cfg()).is_some());
    sim.return_to_clearing();
    assert!(!sim.crashed() && !sim.in_contact());
    assert_eq!(sim.contact_count(), 0);
    assert_eq!(sim.pos, [0., 0., 1.2]);
}

#[test]
fn automatic_landing_status_survives_the_final_step_without_penalising_a_soft_landing() {
    for cmd in [Command::Land, Command::GoHome, Command::ForceLand] {
        let mut sim = launch(SimProfile::Assisted, false);
        sim.command(cmd, &cfg());
        fly(&mut sim, 8., &SimInput::neutral(), &cfg());
        assert_eq!(sim.phase(), Phase::Landed);
        assert_eq!(sim.automatic_landing(), cmd != Command::Land);
        assert_eq!(sim.contact_count(), 0);
        sim.command(Command::Takeoff, &cfg());
        assert!(!sim.automatic_landing());
    }
}

#[test]
fn telemetry_and_audio_follow_the_motor_load_and_fresh_pack() {
    let mut snapshot = demo_snapshot();
    let mut sim = launch(SimProfile::WhoopAcro, false);
    sim.reset_at_home(true, false);
    sim.write(&mut snapshot, &cfg());
    let full = snapshot.batt.unwrap();
    assert_eq!(
        (full.cells, full.voltage_mv, full.full_mah, full.current_ma),
        (1, 4350, 680, 0)
    );
    sim.reset_at_home(false, false);
    sim.write(&mut snapshot, &cfg());
    let hover = snapshot.batt.unwrap();
    let sound = sim.sound_state();
    fly(&mut sim, 0.35, &sticks(0., 0., 1., 0.), &cfg());
    sim.write(&mut snapshot, &cfg());
    let high = snapshot.batt.unwrap();
    assert!(high.voltage_mv < hover.voltage_mv && high.current_ma > hover.current_ma);
    assert!(high.remain_mah < hover.remain_mah);
    assert!(sim.sound_state()[0] > sound[0] && sim.sound_state()[1] > sound[1]);
}

#[test]
fn the_struck_material_drives_the_bounce_and_impact_sound_in_each_room() {
    use crate::interiors::Interior;
    let mut sim = launch(SimProfile::Assisted, false);
    for (room, pos, id, rebound) in [
        (Interior::Loft, [-4.2, -1.92, 0.56], 4., 0.035),
        (Interior::Loft, [-2.6, -1.05, 0.4], 2., 0.18),
        (Interior::Museum, [1.62, 3.41, 0.56], 3., 0.18),
        (Interior::Garage, [0., 7.44, 1.12], 5., 0.22),
    ] {
        sim.reset_indoor(false, room);
        sim.pos = pos;
        sim.vel = [0., 2., 0.];
        sim.engaged = true;
        sim.advance(0.1, &mut vec![]);
        assert_eq!(sim.contact_count(), 1, "{room:?}");
        assert_eq!(sim.sound_state()[3], id);
        assert!((sim.vel[1] + 2. * rebound).abs() < 1e-6);
        sim.reset_at_home(true, true);
        assert_eq!(sim.pose().interior, room);
        assert_eq!(sim.contact_count(), 0);
    }
}

#[test]
fn crash_below_a_table_falls_to_floor_but_a_crash_on_top_stays_on_wood() {
    for profile in [SimProfile::WhoopAngle, SimProfile::WhoopAcro] {
        for (height, vz, resting, sound) in [(0.8, 6., 0., 3.), (1.5, -8., 1.18 + WHOOP_R, 2.)] {
            let mut sim = launch(profile, true);
            sim.pos = [0., 7., height];
            sim.vel[2] = vz;
            sim.engaged = true;
            sim.advance(0.1, &mut vec![]);
            assert!(sim.crashed());
            fly(&mut sim, 0.5, &SimInput::neutral(), &cfg());
            assert_eq!(sim.phase(), Phase::Landed);
            assert!(
                (sim.pos[2] - resting).abs() < 1e-8,
                "{profile:?} {height}: {:?}",
                sim.pos
            );
            assert_eq!(sim.sound_state()[3], sound);
            assert_eq!(sim.contact_count(), 1);
            let mut snapshot = demo_snapshot();
            sim.write(&mut snapshot, &cfg());
            let osd = snapshot.osd.unwrap();
            assert!(osd.on_ground && !osd.in_air && !osd.motor_on);
        }
    }
}

#[test]
fn angle_and_acro_distinguish_touchdown_bounce_and_upside_down_crash() {
    for profile in [SimProfile::WhoopAngle, SimProfile::WhoopAcro] {
        for (down, bank, touches, crash) in [
            (0.6, 0., 0, false),
            (2., 0., 1, false),
            (8., 0., 1, true),
            (0.6, 180., 1, true),
        ] {
            let mut sim = launch(profile, false);
            sim.quat = quat_from_euler(0., 0., bank);
            sim.pos[2] = 0.0001;
            sim.vel[2] = -down;
            sim.engaged = true;
            sim.step(0.001, &SimInput::neutral(), &cfg());
            assert_eq!(sim.contact_count(), touches);
            assert_eq!(sim.crashed(), crash);
            assert_eq!(sim.phase() == Phase::Landed, crash);
            assert_eq!(sim.sound_state()[3], 3.);
            assert_eq!(sim.vel[2] > 0., !crash && touches != 0);
        }
    }
}

#[test]
fn nearby_solid_parts_and_shadow_survive_the_last_centimetres() {
    let pose = Pose {
        up: 0.7,
        ..Pose::default()
    };
    let cam = Camera::new(&pose, 160, 90);
    let branch = VisTree::project(
        &cam,
        [0., 0.14, 0.75],
        0.04,
        0.15,
        [0.; 2],
        true,
        [84., 62., 45.],
    )
    .expect("a 4 cm branch inside the old 50 cm clipping plane");
    let (near, _) = branch.sample(&cam, cam.f, f64::INFINITY).unwrap();
    assert!((near - 0.10).abs() < 1e-8);
    let down = SUN.map(|v| -v);
    assert!(ground_shadow(down, 0.1) > ground_shadow(down, 3.));
    assert_eq!(ground_shadow(down, 10.), 0.);
}

#[test]
fn a_paused_view_keeps_exposure_and_refreshes_only_consumed_frames() {
    use crate::video::NullDecoder;
    let mut meter = Exposure::default();
    let mut pose = Pose::default();
    let dark = || RgbFrame {
        width: 4,
        height: 4,
        rgb: vec![40; 4 * 4 * 3].into(),
    };
    meter.adjust(&pose, &mut dark());
    pose.time = 0.05;
    let mut first = dark();
    meter.adjust(&pose, &mut first);
    assert!(first.rgb[0] > 40 && first.rgb[0] < 48);
    let mut frozen = dark();
    meter.adjust(&pose, &mut frozen);
    assert_eq!(first.rgb, frozen.rgb);
    pose.time = 0.55;
    let mut adapted = dark();
    meter.adjust(&pose, &mut adapted);
    assert!(adapted.rgb[0] > frozen.rgb[0]);
    let worker = VideoWorker::new(|stats| Box::new(NullDecoder { stats }), 1);
    let now = Instant::now();
    let mut still = Still {
        pose,
        frame: adapted,
        last: now,
    };
    still.refresh(&worker, now + Duration::from_millis(33));
    assert!(crate::sync::lock(&worker.frame_slot).is_none());
    still.refresh(&worker, now + Duration::from_millis(220));
    assert!(crate::sync::lock(&worker.frame_slot).is_some());
    *crate::sync::lock(&worker.frame_slot) = Some(dark());
    still.refresh(&worker, now + Duration::from_millis(450));
    let frame = crate::sync::lock(&worker.frame_slot).take().unwrap();
    assert_eq!(frame.rgb[0], 40, "don't overwrite an unread frame");
}

#[test]
fn landing_on_a_workbench_and_taking_off_underneath_both_return_control() {
    for profile in [
        SimProfile::Assisted,
        SimProfile::WhoopAngle,
        SimProfile::WhoopAcro,
    ] {
        let radius = if profile.is_whoop() { WHOOP_R } else { DRONE_R };
        let mut sim = launch(profile, true);
        sim.pos = [0., 7., 2.7];
        sim.command(Command::Land, &cfg());
        fly(&mut sim, 4., &SimInput::neutral(), &cfg());
        assert_eq!(sim.phase(), Phase::Landed, "{profile:?} on the bench");
        let top = 1.18 + radius;
        assert!(
            (sim.pos[2] - top).abs() < 1e-8,
            "{profile:?} at {:?}",
            sim.pos
        );
        sim.command(Command::Takeoff, &cfg());
        fly(&mut sim, 2.5 + SPOOL_S, &SimInput::neutral(), &cfg());
        assert_eq!(sim.phase(), Phase::Flying);
        assert!(
            (sim.pos[2] - top - TAKEOFF_ALT).abs() < 0.1,
            "{profile:?}: {:?}",
            sim.pos
        );
        sim.reset_at_home(true, true);
        sim.pos[1] = 7.;
        sim.command(Command::Takeoff, &cfg());
        fly(&mut sim, 3., &SimInput::neutral(), &cfg());
        assert_eq!(
            sim.phase(),
            Phase::Flying,
            "{profile:?} stuck under the bench"
        );
        assert!(sim.pos[2] <= 1.04 - radius + 1e-8);
        assert!(!sim.crashed() && sim.contact_count() > 0);
        assert!(View::new(&sim.pose()).pos[2] < 1.04);
        let refused = sim.command(Command::GoHome, &cfg()).unwrap();
        assert_eq!(
            refused.text,
            "La vuelta a casa no está disponible en el taller"
        );
        assert_eq!(sim.phase(), Phase::Flying);
    }
}

#[test]
fn invalid_input_cuts_immediately_and_roll_cannot_spin_motors_up() {
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1.001, 1.001] {
        let raw = [0., bad, 0., 0.];
        for input in [
            meteor_input(raw, 0.2, 2, [false; 4], 0.3, 0.6, false),
            SimInput::from_axes([0., 0., bad, 0.], 0.),
        ] {
            let mut sim = launch(SimProfile::MeteorElrs, false);
            let load = sim.sound_state()[0];
            sim.step(0.01, &input, &cfg());
            assert!(sim.meteor_locked && sim.meteor_level == 0.);
            assert!(sim.sound_state()[0] < load && sim.sound_state()[0] > load * 0.65);
            fly(&mut sim, 0.35, &sticks(1., -1., 1., 1.), &cfg());
            assert_eq!(sim.meteor_throttle(), Some(0));
            assert!(sim.sound_state()[0] < 0.002, "no idle RPM after cut");
            assert!(!sim.crashed() && sim.pos[2] < START_AGL - 0.3);
        }
    }
}

#[test]
fn cancelling_an_automatic_landing_does_not_inherit_a_hidden_partial_descent() {
    let mut sim = launch(SimProfile::MeteorElrs, false);
    let level = sim.meteor_level;
    assert!(level > 0.);
    sim.phase = Phase::Landing;
    sim.reason = Reason::Battery;
    sim.cancel_armed = false;
    fly(&mut sim, 0.4, &sticks(0., 0., -0.9, 0.), &cfg());
    assert_eq!(sim.phase(), Phase::Landing);
    assert_eq!(sim.meteor_level, level);
    sim.step(0.01, &sticks(0., 0., 1., 0.), &cfg());
    assert_eq!(sim.phase(), Phase::Flying);
    assert!(sim.meteor_level >= level);
}

#[test]
fn soft_gas_matches_the_transmitter_in_free_flight_and_keeps_workshop_scoring() {
    let mut sim = launch(SimProfile::MeteorElrs, false);
    sim.meteor_soft_gas = true;
    for workshop in [false, true, false] {
        sim.reset_free_flight(false, workshop);
        let initial = sim.meteor_level;
        sim.step(0.05, &sticks(0., 0., 0.5, 0.), &cfg());
        let expected = crate::drivers::crsf::progressive_level(initial, 0.5, 0.05, !workshop);
        assert!((sim.meteor_level - expected).abs() < 1e-9);
        sim.step(0.05, &sticks(0., 0., -0.5, 0.), &cfg());
        let expected = if workshop {
            (initial - 0.00375).max(0.)
        } else {
            initial
        };
        assert!((sim.meteor_level - expected).abs() < 1e-9);
    }
}

#[test]
fn encoded_minimum_requires_a_fresh_start_at_both_stick_positions() {
    for (soft, up, down, steps) in [
        (true, 0.010, 0.010, 12),
        (true, 0.011, 0.010, 1),
        (false, 0.018, 0.010, 1),
    ] {
        for mode in [1, 2] {
            let mut sim = launch(SimProfile::MeteorElrs, false);
            sim.meteor_level = 0.;
            sim.meteor_soft_gas = soft;
            let input = |gas: f64| {
                let pad = if mode == 1 {
                    [0., 0., 0., -gas]
                } else {
                    [0., gas, 0., 0.]
                };
                meteor_input(pad, 0.2, mode, [mode == 1; 4], 0.3, 0.6, false)
            };
            for (gas, duration) in [(1., up), (-1., down)] {
                for _ in 0..steps {
                    sim.step(duration, &input(gas), &cfg());
                }
            }
            assert_eq!(sim.meteor_throttle(), Some(0));
            assert!(sim.meteor_locked);
            sim.step(0.01, &input(0.), &cfg());
            sim.step(0.01, &input(1.), &cfg());
            assert_eq!(sim.meteor_level, 0.);
        }
    }
}

#[test]
fn only_the_raw_bottom_latches_zero_after_the_ramp() {
    let mut sim = launch(SimProfile::MeteorElrs, false);
    // Mode 1 with inverted throttle. The threshold is before the deadzone.
    let input = |y| meteor_input([0., 0., 0., y], 0.2, 1, [true; 4], 0.3, 0.6, false);
    sim.meteor_level = 0.02;
    sim.step(0.1, &input(0.949), &cfg());
    assert_eq!(sim.meteor_level, 0.);
    assert!(!sim.meteor_locked);
    sim.step(0.1, &input(-1.), &cfg());
    assert!((sim.meteor_level - 0.02).abs() < 1e-9);
    sim.step(0.05, &input(0.95), &cfg());
    assert!((sim.meteor_level - (0.02 - 0.35 * 0.9375 * 0.05)).abs() < 1e-9);
    assert!(!sim.meteor_locked);
    sim.step(0.05, &input(0.95), &cfg());
    assert!(sim.meteor_locked && sim.meteor_level == 0.);
    sim.step(0.1, &input(-1.), &cfg());
    assert_eq!(sim.meteor_level, 0.);
}

#[test]
fn pilot_keeps_manual_control_and_outdoor_guides_do_not_start_in_workshop() {
    use crate::demo_guide::{End, Guide, Task};
    let sim = launch(SimProfile::Assisted, true);
    for task in [Task::Follow, Task::Watch, Task::Search, Task::Orbit] {
        let mut guide = Guide::new(task, &sim);
        assert_eq!(guide.end(), Some(End::Unavailable));
        assert_eq!(guide.step(&sim, 0.01).channels, NEUTRAL_STICKS);
    }
}

#[test]
fn a_cleared_brush_does_not_hold_a_guide_until_the_toast_disappears() {
    use crate::demo_guide::{End, Guide, Task};
    let tree = heroes().trees()[0];
    let mut sim = hovering(
        heroes(),
        tree.e + tree.trunk_r() + DRONE_R + 0.001,
        tree.n,
        1.5,
        0.,
    );
    sim.vel[0] = -1.;
    sim.advance(0.01, &mut vec![]);
    assert_eq!(Guide::new(Task::Watch, &sim).end(), Some(End::Unavailable));
    sim.time += 0.15;
    assert!(!sim.in_contact() && sim.collided_recently());
    assert_eq!(Guide::new(Task::Watch, &sim).end(), None);
}

#[test]
fn the_three_meteors_reject_a_direct_request_for_return_to_home() {
    for profile in [
        SimProfile::MeteorElrs,
        SimProfile::WhoopAngle,
        SimProfile::WhoopAcro,
    ] {
        let mut sim = launch(profile, false);
        sim.pos[1] = 25.;
        assert_eq!(
            sim.command(Command::GoHome, &cfg()),
            Some(Note::warn("Volver a casa no está disponible con este dron"))
        );
        assert!(!sim.engaged() && !sim.automatic_landing());
        assert_eq!(sim.phase(), Phase::Flying);
        assert_eq!(sim.pos, [0., 25., START_AGL]);
    }
}

#[test]
fn manual_keyboard_can_lift_and_ramp_down_on_the_floor_and_on_a_table() {
    // Mode 2. W and S drive the left vertical channel at full travel.
    let key = |y| meteor_input([0., y, 0., 0.], 0.20, 2, [false; 4], 0.3, 0.6, false);
    let mut snapshot = demo_snapshot();
    for (north, height) in [(0., 0.), (7., 1.18 + WHOOP_R)] {
        let mut sim = launch(SimProfile::MeteorElrs, true);
        sim.pos = [0., north, height + 0.5];
        sim.command(Command::Land, &cfg());
        fly(&mut sim, 2., &key(0.), &cfg());
        assert_eq!(sim.phase(), Phase::Landed);
        assert!((sim.pos[2] - height).abs() < 1e-8);
        assert_eq!(sim.contact_count(), 0, "safe landing");
        assert!(!sim.awaiting_manual_lift());
        assert_eq!(sim.command(Command::Takeoff, &cfg()), None);
        let notes = fly(&mut sim, 0.3, &key(0.), &cfg());
        assert!(notes.is_empty(), "idle on support: {notes:?}");
        assert!(sim.awaiting_manual_lift());
        assert_eq!(sim.contact_count(), 0);
        sim.write(&mut snapshot, &cfg());
        let osd = snapshot.osd.as_ref().unwrap();
        assert!(osd.motor_on && osd.on_ground && !osd.in_air);
        fly(&mut sim, 1.45, &key(1.), &cfg());
        fly(&mut sim, 0.2, &key(0.), &cfg());
        let rise = sim.pos[2] - height;
        assert!(rise > 0.08 && sim.vel[2] > 0.);
        assert!(!sim.awaiting_manual_lift());
        assert_eq!(sim.meteor_throttle(), Some(29));
        assert_eq!(key(-1.).throttle, -1.);
        fly(&mut sim, 0.2, &key(-1.), &cfg());
        assert_eq!(sim.meteor_throttle(), Some(22));
        fly(&mut sim, 0.65, &key(-1.), &cfg());
        assert_eq!(sim.meteor_throttle(), Some(0));
        let mut locked = sim.clone();
        locked.pos[2] = height;
        assert!(!locked.awaiting_manual_lift(), "minimum locked");
        assert_ne!(
            sim.phase(),
            Phase::Landed,
            "minimum alone must not report touchdown"
        );
        fly(&mut sim, 2.5, &key(0.), &cfg());
        assert_eq!(sim.phase(), Phase::Landed);
        assert_eq!(sim.shaft_hz(), Some([0.; 4]));
        assert!(!sim.crashed() && (sim.pos[2] - height).abs() < 1e-8);
        sim.write(&mut snapshot, &cfg());
        let osd = snapshot.osd.as_ref().unwrap();
        assert!(!osd.motor_on && osd.on_ground && !osd.in_air);
        println!(
            "manual, support {height:.3} m: rose {rise:.3} m then settled at {:.3} m",
            sim.pos[2]
        );
    }
}

#[test]
fn slipping_off_a_bench_invalidates_support_before_disarm() {
    let mut sim = launch(SimProfile::MeteorElrs, true);
    let z = 1.16 + WHOOP_R;
    sim.pos = [1.579, 7., z + 0.0001];
    sim.vel = [0.4, 0., -0.5];
    sim.advance(0.001, &mut vec![]);
    assert_eq!(sim.landing_surface(), z);
    sim.ground_s = 0.9995;
    sim.pos[0] += 0.1;
    assert_eq!(sim.landing_surface(), 0.);
    sim.step(0.01, &sticks(0., 0., -1., 0.), &cfg());
    assert_eq!(sim.phase(), Phase::Flying);
    assert_eq!(sim.ground_s, 0.);
    fly(&mut sim, 1.25, &sticks(0., 0., -1., 0.), &cfg());
    fly(&mut sim, 2.5, &SimInput::neutral(), &cfg());
    assert_eq!(sim.phase(), Phase::Landed);
    assert_eq!(sim.pos[2], 0.);
}

#[test]
fn close_to_a_bench_the_prop_disks_see_different_surfaces() {
    let mut sim = launch(SimProfile::WhoopAcro, true);
    sim.pos = [0., 7., 1.18 + WHOOP_R + 0.01];
    let level = sim.rotor_clearances(0.01);
    assert!(level.iter().all(|v| (v[0] - 0.01).abs() < 1e-8));
    sim.pos = [1.579, 7., 1.16 + WHOOP_R + 0.01];
    let gaps = sim.rotor_clearances(0.01);
    assert!(gaps[0][0] > 1. && gaps[1][0] > 1.);
    assert!(gaps[2][0] < 0.011 && gaps[3][0] < 0.011);
    sim.engaged = true;
    sim.step(0.025, &SimInput::neutral(), &cfg());
    assert!(
        sim.roll > 0.015 && sim.roll < 2.,
        "differential lift: {}",
        sim.roll
    );
    assert_eq!(sim.contact_count(), 0);
    sim.pos = [0., 7., 1.04 - WHOOP_R - 0.01];
    assert_eq!(sim.landing_surface(), 0.);
    let gap = sim.rotor_clearances(sim.pos[2])[0];
    assert!(gap[0] > 0.9 && (gap[1] - 0.01).abs() < 0.002);
}

#[test]
fn hills_screen_the_breeze_and_deflect_it_without_drifting_above_the_ridge() {
    for site in demo_world::Landscape::NEW {
        let w = site.world();
        let mut min = [0.0_f64; 3];
        let mut max = [0.0_f64; 3];
        for i in -28..=28 {
            for j in -28..=28 {
                let (x, y) = (i as f64 * 4., j as f64 * 4.);
                let base = w.ground_h(x, y);
                let local = |h| WindShadow::relief(w, [x, y, base + h], 1.2);
                for (k, v) in local(2.5).into_iter().enumerate() {
                    min[k] = min[k].min(v);
                    max[k] = max[k].max(v);
                    assert!(v.abs() <= 0.8);
                }
                assert_eq!(local(0.)[2], 0.);
                assert_eq!(local(100.), [0.; 3]);
            }
        }
        println!("{site:?}: wind fractions {min:?} to {max:?}");
        assert!(min[0] < -0.1 && max[2] > 0.05 && min[2] < -0.05);
    }
}

#[test]
fn terrain_wind_replays_exactly_and_switching_it_off_clears_the_wake() {
    let w = demo_world::Landscape::Cobre.world();
    let mut sim = hovering(w, 27., 39., 5., 0.);
    sim.set_wind(true);
    sim.engaged = true;
    sim.step(0.02, &SimInput::neutral(), &cfg());
    let air = sim.local_air();
    assert!(air[2].abs() > 1e-6);
    let mut replay = sim.clone();
    for _ in 0..50 {
        for s in [&mut sim, &mut replay] {
            s.step(0.02, &SimInput::neutral(), &cfg());
        }
        assert_eq!(sim.pos, replay.pos);
        assert_eq!(sim.local_air(), replay.local_air());
    }
    assert!(sim.airborne());
    sim.set_wind(false);
    assert_eq!(sim.local_air(), [0.; 3]);
    assert!(sim.wind_shadow.is_none());
    sim.set_gust(2.);
    assert_eq!(sim.local_air(), [2. * DOWNWIND.0, 2. * DOWNWIND.1, 0.]);
}

#[test]
fn wind_shadow_is_local_downwind_and_below_the_crown() {
    let tree = heroes().trees()[0];
    let shelter = |east, north, height| {
        let mut sim = hovering(heroes(), tree.e + east, tree.n + north, height, 0.);
        sim.set_profile(SimProfile::WhoopAngle);
        sim.set_wind(true);
        let length = |v: [f64; 2]| v[0].hypot(v[1]);
        let free = length(sim.wind());
        sim.update_wind_shadow();
        let ratio = length(sim.wind()) / free;
        sim.set_wind(false);
        assert_eq!(sim.wind(), [0., 0.]);
        ratio
    };
    let (x, y) = (0.20 * WIND[0], 0.20 * WIND[1]);
    let lee = shelter(x, y, 1.30);
    assert!((0.39..0.65).contains(&lee), "{lee}");
    assert_eq!(shelter(-x, -y, 1.30), 1.);
    assert_eq!(shelter(x, y, tree.height + 0.2), 1.);
    assert_eq!(shelter(x - y * 2., y + x * 2., 1.30), 1.);
    println!(
        "wind behind the trunk: {:.1}% of the open-air value",
        100. * lee
    );
}

#[test]
fn descending_into_the_same_still_air_gives_the_same_motion_at_any_clock_time() {
    // The wake follows inflow and rotor load. Shifting the start time must
    // not shift some independent source of shake or alter the trajectory.
    let run = |start, sideways| {
        let mut sim = launch(SimProfile::WhoopAcro, false);
        sim.engaged = true;
        sim.time = start;
        sim.pos[2] = 12.;
        sim.vel = [sideways, 0., -4.];
        fly(&mut sim, 0.6, &SimInput::neutral(), &cfg());
        sim
    };
    let vertical = run(0., 0.);
    let delayed = run(9.71, 0.);
    let crossing = run(0., 4.);
    assert_eq!(vertical.vel, delayed.vel);
    assert_eq!(vertical.pos, delayed.pos);
    assert_eq!(vertical.quat, delayed.quat);
    assert_eq!(vertical.shaft_hz(), delayed.shaft_hz());
    assert_eq!(vertical.soc, delayed.soc);
    assert!(crossing.vel[2] > vertical.vel[2] + 0.20);
}

#[test]
fn the_breeze_does_not_slide_an_armed_meteor_across_the_pad() {
    let mut sim = launch(SimProfile::MeteorElrs, false);
    sim.reset_at_home(true, false);
    sim.set_wind(true);
    sim.command(Command::Takeoff, &cfg());
    fly(&mut sim, 10., &SimInput::neutral(), &cfg());
    let drift = sim.pos[0].hypot(sim.pos[1]);
    assert!(drift < 1e-6, "armed drift in 10 s: {drift:.4} m");
    assert_eq!(sim.phase(), Phase::Flying);
    assert_eq!(sim.meteor_throttle(), Some(0));
    assert_eq!(sim.pos[2], sim.ground());
    sim.reset_at_home(false, false);
    sim.engaged = true;
    fly(&mut sim, 5., &SimInput::neutral(), &cfg());
    assert!(
        sim.pos[0].hypot(sim.pos[1]) > 3.,
        "wind must still act off the ground"
    );
}

#[test]
fn flying_into_rising_ground_climbs_over_it_and_throttle_down_still_lands() {
    let mut sim = Sim::with_world(&demo_snapshot(), crate::demo_world::World::bundled());
    sim.hover_at_home();
    sim.yaw = 90.;
    fly(&mut sim, 9., &sticks(0., 1., 0., 0.), &cfg());
    assert!(sim.pos[0] > 35., "stuck on the slope: {:?}", sim.pos);
    assert!(!sim.crashed() && sim.pos[2] - sim.ground() > 0.2);
    // Pushing down with the other stick forward, it takes the ground.
    fly(&mut sim, 8., &sticks(0., 0.3, -1., 0.), &cfg());
    assert!(
        sim.pos[2] - sim.ground() < 0.01,
        "{}",
        sim.pos[2] - sim.ground()
    );
    fly(&mut sim, 3., &sticks(0., 0., -1., 0.), &cfg());
    assert_eq!(sim.phase(), Phase::Landed);
    // Low over flat ground the throttle at centre does not lift it.
    let mut low = hovering(heroes(), 0., -20., 0.6, 0.);
    fly(&mut low, 2., &sticks(0., 0.5, 0., 0.), &cfg());
    assert!((low.pos[2] - 0.6).abs() < 0.05, "{}", low.pos[2]);
}

#[test]
fn a_low_go_home_from_downhill_reaches_the_pad() {
    static SLOPE: std::sync::OnceLock<crate::demo_world::World> = std::sync::OnceLock::new();
    let slope = SLOPE.get_or_init(|| {
        let bin =
            crate::demo_world::tests::terrain(200.0, 5.0, |_, n| (n * 0.15 + 3.0).clamp(0.0, 3.0));
        crate::demo_world::World::parse(&bin, "e_m,n_m,height_m,crown_r_m,kind\n").unwrap()
    });
    let mut sim = hovering(slope, 0., -14., 0.5, 0.);
    sim.command(Command::GoHome, &cfg());
    fly(&mut sim, 30., &SimInput::neutral(), &cfg());
    assert_eq!(sim.phase(), Phase::Landed, "{:?}", sim.pos);
    assert!(sim.pos[0].hypot(sim.pos[1]) < 1., "{:?}", sim.pos);
}

#[test]
fn every_gain_uses_the_whole_stick_travel() {
    let mut c = cfg();
    c.gain = 1.0;
    let run = |travel: f64| {
        let mut sim = launch(SimProfile::Assisted, false);
        let input = sim_input_for_profile(
            SimProfile::Assisted,
            [0., travel, 0., travel],
            0.,
            0.05,
            2,
            [false; 4],
            0.2,
            1.0,
        );
        fly(&mut sim, 6., &input, &c);
        (sim.vel[0].hypot(sim.vel[1]), sim.vel[2])
    };
    let (most, full) = (run(0.85), run(1.0));
    assert!(most.0 < full.0 - 0.5, "forward {most:?} {full:?}");
    assert!(most.1 < full.1 - 0.15, "climb {most:?} {full:?}");
    assert!((full.0 - MAX_SPEED).abs() < 0.05 && (full.1 - MAX_CLIMB).abs() < 0.01);
}

#[test]
fn full_down_ramps_to_a_locked_minimum_during_a_meteor_landing() {
    let mut sim = launch(SimProfile::MeteorElrs, false);
    sim.pos[2] = 8.;
    sim.command(Command::Land, &cfg());
    fly(&mut sim, 0.5, &SimInput::neutral(), &cfg());
    let level = sim.meteor_level;
    fly(&mut sim, 0.2, &sticks(0., 0., -1., 0.), &cfg());
    assert!((sim.meteor_level - (level - 0.07)).abs() < 1e-9);
    fly(&mut sim, 1.3, &sticks(0., 0., -1., 0.), &cfg());
    assert!(sim.meteor_locked);
    assert!(sim.sound_state()[0] < 0.01, "{:?}", sim.sound_state());
    // Asking to land again must not spin them up.
    sim.command(Command::Land, &cfg());
    fly(&mut sim, 0.3, &SimInput::neutral(), &cfg());
    assert!(sim.sound_state()[0] < 0.01);
}

#[test]
fn a_low_pack_or_the_fence_do_not_take_a_whoop_from_the_pilot() {
    let mut c = cfg();
    c.geofence_land = true;
    for profile in [
        SimProfile::MeteorElrs,
        SimProfile::WhoopAngle,
        SimProfile::WhoopAcro,
    ] {
        let mut sim = launch(profile, false);
        sim.engaged = true;
        sim.soc = 8.;
        sim.pos = [90., 0., 20.];
        sim.step(0.05, &SimInput::neutral(), &c);
        assert_eq!(sim.phase(), Phase::Flying, "{profile:?}");
        sim.soc = 2.;
        sim.step(0.05, &SimInput::neutral(), &c);
        assert_eq!(sim.phase(), Phase::ForceLanding, "{profile:?}");
    }
}

#[test]
fn a_cut_low_over_the_bench_does_not_crash() {
    let mut sim = launch(SimProfile::MeteorElrs, true);
    sim.pos = [0., 7., 1.18 + WHOOP_R + 0.7];
    sim.engaged = true;
    fly(&mut sim, 2.5, &sticks(0., 0., -1., 0.), &cfg());
    assert!(!sim.crashed(), "{:?}", sim.pos);
    assert_eq!(sim.phase(), Phase::Landed);
    assert!((sim.pos[2] - 1.18 - WHOOP_R).abs() < 1e-8);
}

#[test]
fn a_banked_whoop_settles_on_its_guards_at_low_throttle() {
    for north in [0., 7.] {
        let mut sim = launch(SimProfile::WhoopAcro, true);
        sim.pos = [0., north, if north > 0. { 1.18 } else { 0. } + WHOOP_R];
        sim.quat = quat_from_euler(0., 0., 40.);
        sim.engaged = true;
        fly(&mut sim, 0.8, &sticks(0., 0., -0.4, 0.), &cfg());
        assert!(sim.roll.abs() < 2., "at {north}: {}", sim.roll);
    }
}

#[test]
fn the_hover_sways_a_little_and_never_wanders() {
    for wind in [false, true] {
        let mut sim = launch(SimProfile::Assisted, false);
        sim.set_wind(wind);
        sim.engaged = true;
        fly(&mut sim, 4., &SimInput::neutral(), &cfg());
        let point = sim.hold.expect("holding");
        let (height, yaw) = (sim.pos[2], sim.yaw);
        let (mut far, mut fast, mut turned, mut lift) = (0.0_f64, 0.0_f64, 0.0_f64, 0.0_f64);
        for _ in 0..30_000 {
            sim.step(0.01, &SimInput::neutral(), &cfg());
            far = far.max((sim.pos[0] - point[0]).hypot(sim.pos[1] - point[1]));
            fast = fast.max(dot(sim.vel, sim.vel).sqrt());
            turned = turned.max((sim.yaw - yaw).abs());
            lift = lift.max((sim.pos[2] - height).abs());
        }
        let reach = if wind { 0.3 } else { 0.07 };
        assert!(far > 0.015 && far < reach, "wind {wind}: {far}");
        assert!((0.005..0.1).contains(&lift), "wind {wind}: {lift}");
        assert!((0.05..1.0).contains(&turned), "wind {wind}: {turned}");
        assert!(fast < 0.25, "wind {wind}: {fast}");
    }
}

#[test]
fn idle_sways_before_the_first_input_without_starting_the_flight() {
    let mut sim = launch(SimProfile::Assisted, false);
    let (start, yaw) = (sim.pos, sim.yaw);
    let (mut last, mut far) = (sim.pos, 0.0_f64);
    for _ in 0..18_000 {
        sim.idle(1. / 60.);
        let step: [f64; 3] = std::array::from_fn(|k| sim.pos[k] - last[k]);
        assert!(dot(step, step).sqrt() < 0.005, "jump: {step:?}");
        last = sim.pos;
        let off: [f64; 3] = std::array::from_fn(|k| sim.pos[k] - start[k]);
        far = far.max(dot(off, off).sqrt());
    }
    assert!((0.02..0.13).contains(&far), "{far}");
    assert!((sim.yaw - yaw).abs() <= 2. * SWAY_YAW_CALM);
    assert!(!sim.engaged() && sim.vel == [0.; 3]);
    assert_eq!((sim.time, sim.flight_s, sim.soc), (0., 0., 100.));
    for mut still in [launch(SimProfile::WhoopAngle, false), {
        let mut s = launch(SimProfile::Assisted, false);
        s.reset_at_home(true, false);
        s
    }] {
        let pos = still.pos;
        still.idle(0.1);
        assert_eq!(still.pos, pos);
    }
}

#[test]
fn descending_into_its_own_wash_rocks_the_meteor_and_nothing_else_does() {
    for profile in [SimProfile::WhoopAngle, SimProfile::WhoopAcro] {
        let tilt = |vel: [f64; 3]| {
            let mut sim = launch(profile, false);
            sim.engaged = true;
            let (mut pitch, mut roll) = (Vec::new(), Vec::new());
            for k in 0..2000 {
                sim.vel = vel;
                sim.pos[2] = 60.;
                sim.step(0.001, &sticks(0., 0., -0.4, 0.), &cfg());
                if k >= 800 {
                    pitch.push(sim.pitch);
                    roll.push(sim.roll);
                }
            }
            [pitch, roll].map(|v| {
                let mean = v.iter().sum::<f64>() / v.len() as f64;
                v.iter().map(|x| (x - mean).abs()).fold(0.0, f64::max)
            })
        };
        let [pitch, roll] = tilt([0., 0., -4.]);
        println!("{profile:?} in its wash: pitch {pitch:.2}°, roll {roll:.2}°");
        assert!((1.0..2.5).contains(&pitch.max(roll)));
        assert_eq!(tilt([0.; 3]), [0.; 2], "hover");
        assert_eq!(tilt([8., 0., -4.]), [0.; 2], "fast forward descent");
    }
}

#[test]
fn a_knock_turns_the_meteor_and_shakes_the_assisted_camera_then_both_recover() {
    // A wall behind, rubbed while sliding right.
    let knocked = |profile| {
        let mut sim = launch(profile, true);
        let radius = sim.hull_radius();
        sim.pos = [0., -4. + radius + 0.0005, 1.];
        sim.vel = [1., -1., 0.];
        sim.engaged = true;
        sim.advance(0.001, &mut vec![]);
        assert_eq!(sim.contact_count(), 1);
        sim
    };
    let mut meteor = knocked(SimProfile::WhoopAngle);
    let [pitch, roll, yaw] = meteor.omega.map(f64::to_degrees);
    assert!(pitch > 0. && roll > 0. && yaw < 0., "{pitch} {roll} {yaw}");
    let total = pitch.abs() + roll.abs() + yaw.abs();
    assert!((100.0..180.0).contains(&total), "{total}");
    assert_eq!(meteor.pose().jolt, 0.);
    meteor.vel = [0.; 3];
    fly(&mut meteor, 0.45, &SimInput::neutral(), &cfg());
    assert!(
        meteor.pitch.abs() < 1. && meteor.roll.abs() < 1.,
        "{} {}",
        meteor.pitch,
        meteor.roll
    );

    let mut neo = knocked(SimProfile::Assisted);
    neo.time += 0.02;
    let pose = neo.pose();
    assert!(pose.jolt > 0.2 && pose.jolt <= 1.5, "{}", pose.jolt);
    let still = View::new(&Pose { jolt: 0., ..pose });
    assert_ne!(View::new(&pose).f, still.f);
    neo.time += 0.6;
    assert_eq!(neo.pose().jolt, 0.);
}

#[test]
fn the_assisted_drone_spins_up_before_it_lifts_and_can_be_stopped() {
    let mut sim = launch(SimProfile::Assisted, false);
    sim.reset_at_home(true, false);
    let ground = sim.pos;
    sim.command(Command::Takeoff, &cfg());
    fly(&mut sim, 0.75, &SimInput::neutral(), &cfg());
    assert_eq!((sim.pos, sim.phase()), (ground, Phase::TakingOff));
    assert!((0.35..0.46).contains(&sim.sound_state()[0]));
    let mut stopped = sim.clone();
    stopped.command(Command::Land, &cfg());
    fly(&mut stopped, 0.1, &SimInput::neutral(), &cfg());
    assert_eq!((stopped.pos, stopped.phase()), (ground, Phase::Landed));
    assert_eq!(stopped.sound_state()[0], 0.);
    assert_eq!(stopped.pose().jolt, 0.);
    fly(&mut sim, 0.5, &SimInput::neutral(), &cfg());
    assert!(sim.pos[2] > ground[2]);
}
