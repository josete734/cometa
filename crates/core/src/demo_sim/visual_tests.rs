//! Offline image-motion checks. Only RGB pixels and simulated time reach the
//! tracker. The advisory gets synchronized attitude and neutral sticks, never
//! position or velocity. All times are offsets from one synthetic frame clock.

use super::{
    quat_from_euler, render, Pose, Sim, SimInput, SimProfile, WHOOP_DEFAULT_FOV_DEG,
    WHOOP_DEFAULT_TILT_DEG,
};
use crate::video::RgbFrame;
use crate::visual_motion::Tracker;
use crate::visual_watch::{image_candidate, Orientation, Side, State, Watch};
use std::time::{Duration, Instant};

const STEP: Duration = Duration::from_millis(100);
const PAIRS: usize = 4;

fn orientation(p: &Pose, i: usize) -> Orientation {
    Orientation {
        angles: [p.roll, p.pitch, p.yaw],
        seq: i as u64 + 1,
        age_s: 0.,
    }
}

// Each pair gives a candidate, while each sequence gives at most one advisory.
// A pan moves the scene too. Either candidate direction on a non-lateral path
// counts as an alias, even if the attitude veto suppresses the advisory.
#[derive(Debug, Default)]
struct Score {
    matches: usize,
    aliases: usize,
    filtered: usize,
    rejected: usize,
    alerts: usize,
    false_alerts: usize,
    silent: usize,
}

// Disjoint outcomes for the longer survey. Do not count a path leaving
// free space as 1.5 s of silence. Score above still describes only 400 ms.
#[derive(Debug, Default)]
struct Timing {
    immediate: usize,
    by_one_second: usize,
    by_1500_ms: usize,
    interrupted: usize,
    silent: usize,
}

impl Score {
    fn sequence(&mut self, right: f64, noise: bool, pose: impl FnMut(usize) -> Pose) {
        self.observe(right, noise, None, pose);
    }

    fn observe(
        &mut self,
        right: f64,
        noise: bool,
        timing: Option<&mut Timing>,
        mut pose: impl FnMut(usize) -> Pose,
    ) {
        let expected = if right < 0. {
            Some(Side::Left)
        } else if right > 0. {
            Some(Side::Right)
        } else {
            None
        };
        let mut tracker = Tracker::default();
        let mut watch = Watch::default();
        let start = Instant::now();
        let mut first = None;
        let mut interrupted = false;
        let pairs = if timing.is_some() { 15 } else { PAIRS };
        for i in 0..=pairs {
            let at = start + STEP * i as u32;
            let p = pose(i);
            if crate::demo_workshop::collide([p.e, p.n, p.up], super::WHOOP_R).is_some() {
                assert!(i > PAIRS, "invalid baseline path at {i}");
                interrupted = true;
                break;
            }
            let mut frame = render(&p, 320, 180, None, None);
            if noise {
                add_noise(&mut frame, i);
            }
            let motion = tracker.observe(&frame, at);
            let orientation = orientation(&p, i);
            let state = watch.update(at, motion, Some(orientation), true);
            if i == 0 {
                assert!(motion.is_none());
                assert_eq!(state, State::Watching);
                continue;
            }
            if let Some(side) = state.side() {
                assert_eq!(
                    Some(side),
                    expected,
                    "wrong direction at {i}: {orientation:?}"
                );
                first.get_or_insert(i);
            }
            if i > PAIRS {
                continue;
            }
            match motion.and_then(image_candidate) {
                Some(side) if Some(side) == expected => self.matches += 1,
                Some(_) => self.aliases += 1,
                None if motion.is_some() => self.filtered += 1,
                None => self.rejected += 1,
            }
            if i < PAIRS {
                assert_eq!(state.side(), None, "early advisory at {i}: {orientation:?}");
            } else {
                match state.side() {
                    Some(side) if Some(side) == expected => self.alerts += 1,
                    Some(_) => self.false_alerts += 1,
                    None => self.silent += 1,
                }
            }
        }
        if let Some(t) = timing {
            match first {
                Some(PAIRS) => t.immediate += 1,
                Some(i) if STEP * i as u32 <= Duration::from_secs(1) => t.by_one_second += 1,
                Some(_) => t.by_1500_ms += 1,
                None if interrupted => t.interrupted += 1,
                None => t.silent += 1,
            }
        }
    }
}

#[test]
fn lateral_coasting_through_the_workshop_moves_the_picture_the_other_way() {
    for speed in [-2., -1., 1., 2.] {
        let mut sim = Sim::new(&crate::demo::demo_snapshot());
        sim.set_profile(SimProfile::MeteorElrs);
        sim.reset_at_home(false, true);
        sim.engaged = true;
        sim.vel[0] = speed;
        let mut score = Score::default();
        score.sequence(speed, false, |i| {
            if i != 0 {
                let previous = sim.pose();
                super::tests::fly(
                    &mut sim,
                    STEP.as_secs_f64(),
                    &SimInput::neutral(),
                    &super::tests::cfg(),
                );
                assert!((sim.pose().e - previous.e) * speed > 0.);
            }
            sim.pose()
        });
        println!("initial lateral speed {speed} m/s: {score:?}");
        assert_eq!(score.false_alerts + score.aliases, 0, "{speed}: {score:?}");
        assert!(score.matches >= PAIRS / 2, "{speed}: {score:?}");
        if speed.abs() == 1. {
            assert_eq!(score.alerts, 1, "{speed}: {score:?}");
        }
    }
}

#[test]
fn after_stick_release_the_advisory_precedes_a_cancelable_simulator_brake() {
    use super::tests::{cfg, fly};

    let cfg = cfg();
    let center = SimInput::neutral();
    for profile in [SimProfile::MeteorElrs, SimProfile::WhoopAngle] {
        for (roll, expected) in [(-0.6, Side::Left), (0.6, Side::Right)] {
            let mut sim = Sim::new(&crate::demo::demo_snapshot());
            sim.set_profile(profile);
            sim.reset_free_flight(false, true);
            sim.set_wind(false);
            let stick = SimInput::from_axes([roll, 0., 0., 0.], 0.);
            fly(&mut sim, 0.65, &stick, &cfg);
            assert!(!sim.can_brake());

            let mut tracker = Tracker::default();
            let mut watch = Watch::default();
            let start = Instant::now();
            let first = (1..=20).find_map(|i| {
                fly(&mut sim, STEP.as_secs_f64(), &center, &cfg);
                let at = start + STEP * i as u32;
                let pose = sim.pose();
                let frame = render(&pose, 320, 180, None, None);
                let motion = tracker.observe(&frame, at);
                watch
                    .update(at, motion, Some(orientation(&pose, i)), true)
                    .side()
            });
            assert_eq!(first, Some(expected), "{profile:?} roll {roll}");
            assert!(sim.lateral_ground_speed() * roll > 0. && !sim.braking());

            // Request the existing simulator brake explicitly. The camera
            // has no access to the simulator or the pilot's controls.
            let mut coast = sim.clone();
            let east = sim.pose().e;
            assert!(sim.request_brake());
            fly(&mut sim, 0.1, &center, &cfg);
            assert!(sim.braking());
            let mut manual = sim.clone();
            manual.step(0.01, &stick, &cfg);
            assert!(!manual.braking());
            fly(&mut manual, 0.3, &stick, &cfg);
            assert!(manual.pose().roll * roll > 0.);

            fly(&mut sim, 1.9, &center, &cfg);
            fly(&mut coast, 2., &center, &cfg);
            for path in [&sim, &coast, &manual] {
                assert!(path.airborne() && !path.crashed() && !path.in_contact());
            }
            assert!(!sim.braking() && sim.horizontal_speed() < coast.horizontal_speed());
            let travel = |s: &Sim| (s.pose().e - east).abs();
            println!(
                "{profile:?} roll {roll}: brake {:.3} m, coast {:.3} m",
                travel(&sim),
                travel(&coast)
            );
            assert!(travel(&sim) < 0.8 * travel(&coast));
        }
    }
}

fn workshop(e: f64, n: f64, yaw: f64, cam_tilt_deg: f64) -> Pose {
    Pose {
        e,
        n,
        up: 1.2,
        yaw,
        quat: quat_from_euler(yaw, 0., 0.),
        cam_tilt_deg,
        fov_h_deg: WHOOP_DEFAULT_FOV_DEG,
        profile: SimProfile::MeteorElrs,
        workshop: true,
        ..Pose::default()
    }
}

#[test]
fn frozen_video_and_a_featureless_wall_cannot_confirm_motion() {
    let mut frozen = Score::default();
    frozen.sequence(0., false, |_| workshop(0., 0., 0., WHOOP_DEFAULT_TILT_DEG));
    assert_eq!(frozen.rejected, PAIRS, "{frozen:?}");
    assert_eq!(frozen.silent, 1);
    // Slide along the blank south wall, looking straight at it from 25 cm.
    let mut wall = Score::default();
    wall.sequence(-1., false, |i| workshop(i as f64 * 0.1, -3.75, 180., 0.));
    assert_eq!(wall.rejected, PAIRS, "{wall:?}");
    assert_eq!(wall.silent, 1);
}

#[test]
fn panning_in_place_does_not_trigger_a_lateral_advisory() {
    let mut score = Score::default();
    for rate in [-15., 15.] {
        score.sequence(0., false, |i| {
            let yaw = rate * i as f64 * STEP.as_secs_f64();
            workshop(0., 0., yaw, WHOOP_DEFAULT_TILT_DEG)
        });
    }
    assert_eq!(score.silent, 2, "{score:?}");
}

// ±3 brightness levels so duplicate-frame rejection alone cannot pass.
fn add_noise(frame: &mut RgbFrame, i: usize) {
    let mut pixels = std::mem::take(&mut frame.rgb).into_vec();
    for (j, pixel) in pixels.as_chunks_mut::<3>().0.iter_mut().enumerate() {
        let noise = (super::hash(i as i64, j as i64) % 7) as i8 - 3;
        for channel in pixel {
            *channel = channel.saturating_add_signed(noise);
        }
    }
    frame.rgb = pixels.into();
}

#[test]
#[ignore = "offline survey: cargo test -p cometa-core --lib workshop_motion_survey -- --ignored --nocapture"]
fn workshop_motion_survey() {
    survey(
        [
            (0., 0., 1.2, 0.),
            (2.8, 1.6, 1.2, 0.),
            (-2.6, 0., 1.2, -90.),
            (-1., 9., 1.2, 0.),
        ],
        [0., WHOOP_DEFAULT_TILT_DEG],
    );
}

#[test]
#[ignore = "independent views: cargo test -p cometa-core --lib oblique_motion_survey -- --ignored --nocapture"]
fn oblique_motion_survey() {
    // Kept separate from the views used to choose the advisory thresholds.
    survey(
        [
            (-2., -1., 0.75, 35.),
            (1.3, 1.3, 1.62, -25.),
            (1.7, 7.8, 2.1, 130.),
            (0.3, 10., 0.9, -125.),
        ],
        [10., 20.],
    );
}

fn survey(views: [(f64, f64, f64, f64); 4], tilts: [f64; 2]) {
    // Controlled camera paths, not a flight dynamics or control-loop test.
    // Each row has four viewpoints × two camera tilts × four frame pairs.
    for (name, right, forward, yaw, pitch, roll) in [
        ("left 2 m/s", -2., 0., 0., 0., 0.),
        ("left 1 m/s", -1., 0., 0., 0., 0.),
        ("left 0.5 m/s", -0.5, 0., 0., 0., 0.),
        ("left 0.25 m/s", -0.25, 0., 0., 0., 0.),
        ("right 0.25 m/s", 0.25, 0., 0., 0., 0.),
        ("right 0.5 m/s", 0.5, 0., 0., 0., 0.),
        ("right 1 m/s", 1., 0., 0., 0., 0.),
        ("right 2 m/s", 2., 0., 0., 0., 0.),
        ("forward 1 m/s", 0., 1., 0., 0., 0.),
        ("forward 2 m/s", 0., 2., 0., 0., 0.),
        ("yaw -15 deg/s", 0., 0., -15., 0., 0.),
        ("yaw -5 deg/s", 0., 0., -5., 0., 0.),
        ("yaw -2 deg/s", 0., 0., -2., 0., 0.),
        ("yaw 2 deg/s", 0., 0., 2., 0., 0.),
        ("yaw 5 deg/s", 0., 0., 5., 0., 0.),
        ("yaw 15 deg/s", 0., 0., 15., 0., 0.),
        ("pitch 15 deg/s", 0., 0., 0., 15., 0.),
        ("roll 15 deg/s", 0., 0., 0., 0., 15.),
        ("still with noise", 0., 0., 0., 0., 0.),
    ] {
        let mut score = Score::default();
        let mut timing = Timing::default();
        for (east, north, up, heading) in views {
            for tilt in tilts {
                let base = Pose {
                    up,
                    ..workshop(east, north, heading, tilt)
                };
                let (s, c) = heading.to_radians().sin_cos();
                let noise = [right, forward, yaw, pitch, roll] == [0.; 5];
                score.observe(right, noise, Some(&mut timing), |i| {
                    let t = STEP.as_secs_f64() * i as f64;
                    let mut p = base;
                    p.time = t;
                    p.e += (c * right + s * forward) * t;
                    p.n += (-s * right + c * forward) * t;
                    p.yaw += yaw * t;
                    p.pitch += pitch * t;
                    p.roll += roll * t;
                    p.quat = quat_from_euler(p.yaw, p.pitch, p.roll);
                    p
                });
            }
        }
        println!("{name}: {score:?} {timing:?}");
        assert_eq!(timing.immediate, score.alerts);
        assert_eq!(
            timing.immediate
                + timing.by_one_second
                + timing.by_1500_ms
                + timing.silent
                + timing.interrupted,
            views.len() * tilts.len()
        );
        assert_eq!(score.false_alerts, 0, "{name}: {score:?}");
        if right != 0. {
            assert_eq!(score.aliases, 0, "{name}: {score:?}");
        }
        if right.abs() >= 0.5 {
            assert!(score.alerts > 0, "{name}: {score:?}");
        }
    }
}

/// Fresh views, different picture sizes, irregular sample clock and
/// brightness noise. Includes moving vertically and travelling backwards.
#[test]
#[ignore = "extended visual regression on an irregular camera clock"]
fn cadence_motion_survey() {
    let mut hits = 0;
    let mut laterals = 0;
    let mut controls = 0;
    let mut interrupted = 0;
    for (east, north, heading, tilt) in [
        (-0.7, -0.5, 65_f64, 5.),
        (0.25, 0.4, -52., 15.),
        (-0.25, 8.6, 164., 8.),
        (0.35, 9.6, -155., 24.),
    ] {
        let (s, c) = heading.to_radians().sin_cos();
        for (width, height) in [(256, 144), (320, 180)] {
            for (right, forward, climb, pan) in [
                (-1., 0., 0., 0.),
                (-0.5, 0., 0., 0.),
                (0.5, 0., 0., 0.),
                (1., 0., 0., 0.),
                (0., 0., -0.45, 0.),
                (0., 0., 0.45, 0.),
                (0., -1., 0., 0.),
                (0., 1., 0., 0.),
                (0., 0., 0., -1.5),
                (0., 0., 0., 1.5),
                (0., 0., 0., 0.),
                (0., 0., 0., 6.),
            ] {
                let mut tracker = Tracker::default();
                let mut watch = Watch::default();
                let start = Instant::now();
                let mut ms = 0;
                let mut seen = false;
                for i in 0..=15 {
                    if i > 0 {
                        ms += [83, 117, 75, 125, 100][(i - 1) % 5];
                    }
                    let t = ms as f64 / 1000.;
                    let mut p = workshop(
                        east + (c * right + s * forward) * t,
                        north + (c * forward - s * right) * t,
                        heading + pan * t,
                        tilt,
                    );
                    p.time = t;
                    p.up += climb * t;
                    if crate::demo_workshop::collide([p.e, p.n, p.up], super::WHOOP_R).is_some() {
                        interrupted += 1;
                        break;
                    }
                    let at = start + Duration::from_millis(ms);
                    let mut frame = render(&p, width, height, None, None);
                    add_noise(&mut frame, i);
                    let motion = tracker.observe(&frame, at);
                    let state = watch.update(at, motion, Some(orientation(&p, i)), true);
                    if let Some(side) = state.side() {
                        assert!(
                            ms >= 400 && right != 0.,
                            "false alert: {heading} {width} {forward} {climb} {pan} {ms}"
                        );
                        assert_eq!(side == Side::Right, right > 0.);
                        seen = true;
                    }
                }
                if right != 0. {
                    laterals += 1;
                    hits += usize::from(seen);
                } else {
                    controls += 1;
                }
            }
        }
    }
    println!("Variable cadence: {hits}/{laterals} lateral, {controls} controls, {interrupted} truncated paths");
    assert!(hits >= laterals / 2);
}
