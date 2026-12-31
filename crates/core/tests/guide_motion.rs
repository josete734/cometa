//! Deterministic local motion scenarios for the assisted rehearsal. No transport,
//! renderer or wall clock. Run with --nocapture for the per-case evidence.
//!
//! The scene supplies its own ~3 m/s wind and time-dependent gusts. A FIFO
//! delays only the application of each simulated input. The scene's walker
//! cannot disappear, so a response outage lets it walk beyond the loss radius.
//! The outage and the observation of a lost reference are different instants.
//!
//! Regression cases from the original rectangle guide (34bef77). In the
//! 9 × 20 m area, even with no delay, the scan centre first left the area
//! at 6.550 s and returned a Complete result. The largest observed overrun
//! was 0.933 m in the 7 × 8 m area at 150 ms. Both are in the matrix below.
use cometa_core::demo::demo_snapshot;
use cometa_core::demo_guide::{preview, End, Guide, Orbit, SearchArea, Setup, Task};
use cometa_core::demo_sim::{Sim, SimConfig, SimInput};
use cometa_core::demo_world::World;
use std::collections::VecDeque;

const STEP_MS: u32 = 25;
const DT: f64 = STEP_MS as f64 / 1000.;
const CFG: SimConfig = SimConfig {
    gain: 0.6,
    batt_land_soc: 20,
    geofence_alt_m: 60.,
    geofence_dist_m: 60.,
    geofence_land: false,
};

// Acceptance envelope fixed before the run, for the bundled clearing only:
// * Reuse the standalone guide's 7..9.5 m tracking, 0.5 m watch drift,
//   >2 m above terrain, <15 m above home and 60 m radius limits.
// * Follow the preview within 1 m. For search that's one quarter of a
//   4 m strip spacing. The scan centre must never leave the selected area;
//   the simulator itself starts 2.5 m behind that centre.
// * An orbit keeps that same 1 m from its circle, so that is also how far
//   its radius may go from the one asked for, whatever the delay.
// * Expect the first centimetre of motion within one simulated vertical
//   response time constant (350 ms) after the input queue fills.
// * During a response outage, only the increasing separation is expected:
//   the 8 m lead stretches to 12 m and the guide must give up at the next
//   sample. 4 m at 1.2 m/s plus braking and gusts gets a 6 s outage budget.
// * In 45 s, nominal 18 min endurance costs 4.17 percentage points. Allow
//   50% extra load and round up for the integer charge exposed by Sim::write.
const LOSS_M: f64 = 12.;
const MAX_OUTAGE_MS: u32 = 6000;
const MAX_DRAIN: u8 = 7;

type Point = [f64; 2];

fn cross_track([x, y]: Point, path: &[Point]) -> f64 {
    path.windows(2)
        .map(|pair| {
            let [a, b] = pair[0];
            let (dx, dy) = (pair[1][0] - a, pair[1][1] - b);
            let f = (((x - a) * dx + (y - b) * dy) / (dx * dx + dy * dy)).clamp(0., 1.);
            (x - a - f * dx).hypot(y - b - f * dy)
        })
        .fold(f64::INFINITY, f64::min)
}

#[derive(Clone, Copy, Debug)]
struct Case {
    setup: Setup,
    lag_ms: u32,
    outage_ms: Option<u32>,
}

fn run(case: Case) -> bool {
    let Case {
        setup: setup @ Setup { task, area, orbit },
        lag_ms,
        outage_ms,
    } = case;
    let mut snapshot = demo_snapshot();
    let mut sim = Sim::with_world(&snapshot, World::bundled());
    sim.hover_at_home();
    let mut guide = Guide::with(setup, &sim);
    let mut queue = VecDeque::from(vec![SimInput::neutral(); (lag_ms / STEP_MS) as usize]);
    // Approach the first preview point directly from the clearing. Measure
    // distance to the whole polyline, including the turns between strips.
    let mut path = match task {
        Task::Search => area.strips().flatten().collect(),
        Task::Orbit => orbit.quarters().concat(),
        Task::Follow | Task::Watch => preview(task),
    };
    let [[left, bottom], _, [right, top], _] = area.corners();
    let first = guide.samples()[0];
    path.insert(
        0,
        if task == Task::Search {
            first.target
        } else {
            first.drone
        },
    );
    let initial_height = sim.pose().up;
    let mut first_cm_ms = None;
    let mut max_overrun: f64 = 0.;
    let mut outside_ms = 0;
    let start_soc = snapshot.batt.unwrap().soc;
    let mut nearest = f64::INFINITY;
    let mut farthest: f64 = 0.;
    let mut max_error: f64 = 0.;
    let mut outside = false;
    let mut exits = 0;
    let mut observed_loss = None;
    let mut reaction_ms = None;
    let mut first_violation = None;
    let mut stop_ms = 0;
    for frame in 0..=45_000 / STEP_MS {
        let now = frame * STEP_MS;
        stop_ms = now;
        let outage = outage_ms.is_some_and(|at| now >= at);
        let input = guide.step(&sim, DT);
        if guide.end().is_some() {
            if let Some(at) = observed_loss {
                // Charge a full sampling interval from the preceding good
                // reading, even if the crossing was only just observed.
                reaction_ms = Some(now - at + STEP_MS);
            }
            assert_eq!(input.channels, SimInput::neutral().channels, "{case:?}");
            assert_eq!(
                [
                    input.roll,
                    input.pitch,
                    input.throttle,
                    input.yaw,
                    input.gimbal
                ],
                [0.; 5],
                "{case:?}"
            );
            break;
        }
        queue.push_back(input);
        let applied = queue.pop_front().unwrap();
        let held = SimInput::neutral();
        let notes = sim.step(DT, if outage { &held } else { &applied }, &CFG);
        guide.after_step(&sim);
        let p = sim.pose();
        if p.e.hypot(p.n).hypot(p.up - initial_height) >= 0.01 {
            first_cm_ms.get_or_insert(now + STEP_MS);
        }
        // Reconstruct the scan centre from the simulated pose. Clipping a
        // displayed target to the outline cannot conceal a physical overrun.
        let target = if task == Task::Search {
            [p.e, p.n + 2.5]
        } else {
            guide.target()
        };
        let sep = (target[0] - p.e).hypot(target[1] - p.n);
        let error = match task {
            Task::Follow => cross_track([p.e, p.n], &path),
            Task::Watch => p.e.hypot(p.n),
            Task::Search => cross_track(target, &path),
            Task::Orbit => cross_track([p.e, p.n], &path),
        };
        nearest = nearest.min(sep);
        farthest = farthest.max(sep);
        max_error = max_error.max(error);
        let left_area = task == Task::Search
            && (!(left..=right).contains(&target[0]) || !(bottom..=top).contains(&target[1]));
        if left_area {
            let dx = target[0] - target[0].clamp(left, right);
            let dy = target[1] - target[1].clamp(bottom, top);
            max_overrun = max_overrun.max(dx.hypot(dy));
        }
        let out = left_area
            || p.e.hypot(p.n) > CFG.geofence_dist_m
            || p.up - p.ground <= 2.
            || p.up >= 15.;
        if out {
            exits += u32::from(!outside);
            outside_ms += STEP_MS;
        }
        outside = out;
        if task == Task::Follow && sep > LOSS_M {
            observed_loss.get_or_insert(now + STEP_MS);
        }
        let on_track = match task {
            Task::Follow => sep >= 7. && (outage || sep < 9.5) && error <= 1.,
            Task::Watch => error < 0.5,
            Task::Search => error <= 1.,
            Task::Orbit => error <= 1. && (sep - orbit.radius()).abs() <= 1.,
        };
        if out
            || !on_track
            || !notes.is_empty()
            || !sep.is_finite()
            || !(p.up - p.ground).is_finite()
            || target != guide.target()
        {
            first_violation.get_or_insert((
                now + STEP_MS,
                target,
                [p.e, p.n, p.up - p.ground],
                sep,
                error,
                notes,
            ));
        }
    }

    sim.write(&mut snapshot, &CFG);
    let soc = snapshot.batt.unwrap().soc;
    let drain = start_soc.checked_sub(soc).expect("charge increased");
    let expected_end = match outage_ms {
        Some(at) => {
            guide.end() == Some(End::Lost)
                && observed_loss.is_some_and(|lost| lost >= at)
                && reaction_ms.is_some_and(|ms| ms <= STEP_MS)
                && stop_ms <= at + MAX_OUTAGE_MS
        }
        None => {
            guide.end() == Some(End::Complete)
                && guide.coverage()
                    == match task {
                        Task::Follow | Task::Watch => None,
                        Task::Search => Some((area.rows(), area.rows())),
                        Task::Orbit => Some((4, 4)),
                    }
        }
    };
    let ok = expected_end
        && first_cm_ms.is_some_and(|at| at > lag_ms && at <= lag_ms + 350)
        && first_violation.is_none()
        && exits == 0
        && soc > CFG.batt_land_soc
        && (1..=MAX_DRAIN).contains(&drain);
    let outage_to_stop_ms = outage_ms.map(|at| stop_ms.saturating_sub(at));
    println!(
        "{case:?} end={:?} at_ms={stop_ms} sep_m={nearest:.3}..{farthest:.3} \
         deviation_m={max_error:.3} first_cm_ms={first_cm_ms:?} loss_ms={observed_loss:?} \
         outage_to_stop_ms={outage_to_stop_ms:?} reaction_upper_ms={reaction_ms:?} \
         soc_pct={soc} drain_pp={drain} exits={exits} outside_ms={outside_ms} \
         overrun_m={max_overrun:.3} first_violation={first_violation:?} ok={ok}",
        guide.end()
    );
    ok
}

#[test]
fn windy_scene_with_delayed_motion_and_reference_loss() {
    // 3 lags × (2 nominal tasks + 2 losses + 24 rectangle sizes + 6 orbits) = 102 cases.
    let of = |task| Setup {
        task,
        ..Setup::default()
    };
    let mut plans = vec![
        (of(Task::Follow), None),
        (of(Task::Watch), None),
        (of(Task::Follow), Some(10_000)),
        (of(Task::Follow), Some(24_000)),
    ];
    for width in 4..=9 {
        for depth in (8..=20).step_by(4) {
            let area = SearchArea::FULL.resized(f64::from(width), f64::from(depth));
            plans.push((
                Setup {
                    area,
                    ..of(Task::Search)
                },
                None,
            ));
        }
    }
    let [least, most] = Orbit::RADIUS;
    for radius in least..=most {
        for clockwise in [true, false] {
            let orbit = Orbit::new(radius, clockwise);
            plans.push((
                Setup {
                    orbit,
                    ..of(Task::Orbit)
                },
                None,
            ));
        }
    }
    let mut failures = Vec::new();
    for lag_ms in [0, 50, 150] {
        for &(setup, outage_ms) in &plans {
            let case = Case {
                setup,
                lag_ms,
                outage_ms,
            };
            if !run(case) {
                failures.push(case);
            }
        }
    }
    assert_eq!(3 * plans.len(), 102);
    assert!(failures.is_empty(), "failed motion scenarios: {failures:?}");
}
