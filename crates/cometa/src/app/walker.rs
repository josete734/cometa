//! Where the hiker of the guided lessons stands and walks. The page draws it
//! inside the scene, so that trees and hills hide it.

use cometa_core::demo_guide::{End, Guide, Task};

/// `[east, north, heading (radians clockwise from north), steps taken]`.
pub(super) fn hiker(guide: &Guide, drone: [f64; 2]) -> Option<[f64; 4]> {
    // Without the reference nobody knows where they are.
    if matches!(guide.end(), Some(End::Lost | End::Unavailable)) {
        return None;
    }
    let [e, n] = match guide.task() {
        Task::Follow => guide.target(),
        Task::Watch => guide.visitor_at(guide.elapsed())?,
        Task::Search | Task::Orbit => return None,
    };
    let samples = guide.samples();
    let from = match samples {
        [.., previous, _] => guide.visitor_at(previous.t).unwrap_or(previous.target),
        _ => drone,
    };
    let heading = (e - from[0]).atan2(n - from[1]);
    let steps = samples.last().map_or(0., |s| s.t) / 1.12;
    // Once it is over they stand there, with both feet on the ground.
    let steps = if guide.end().is_some() {
        steps.round()
    } else {
        steps
    };
    Some([e, n, heading, steps])
}

#[cfg(test)]
mod tests {
    use super::*;
    use cometa_core::{demo::demo_snapshot, demo_sim::Sim, demo_world::World};

    #[test]
    fn hiker_uses_the_scene_camera_during_follow_and_the_scripted_crossing() {
        let mut sim = Sim::with_world(&demo_snapshot(), World::bundled());
        sim.hover_at_home();
        let drone = |sim: &Sim| [sim.pose().e, sim.pose().n];
        let mut guide = Guide::new(Task::Follow, &sim);
        assert_eq!(
            hiker(&guide, drone(&sim)).map(|h| [h[0], h[1]]),
            Some(guide.target())
        );
        let mut done = Guide::new(Task::Follow, &sim);
        done.finish(End::Complete);
        let [e, n, _, steps] = hiker(&done, drone(&sim)).expect("still there once it is over");
        assert_eq!(([e, n], steps.fract()), (guide.target(), 0.));
        guide.finish(End::Lost);
        assert_eq!(hiker(&guide, drone(&sim)), None);
        assert_eq!(hiker(&Guide::new(Task::Search, &sim), drone(&sim)), None);
        let mut watch = Guide::new(Task::Watch, &sim);
        let mut seen = 0;
        for _ in 0..400 {
            let input = watch.step(&sim, 0.025);
            sim.step(
                0.025,
                &input,
                &crate::app::DemoState::sim_config(&Default::default()),
            );
            watch.after_step(&sim);
            if let Some([e, n, heading, _]) = hiker(&watch, drone(&sim)) {
                assert_eq!(watch.visitor_at(watch.elapsed()), Some([e, n]));
                assert!(heading.is_finite());
                seen += 1;
            }
        }
        assert!(seen > 20, "the crossing was seen {seen} times");
    }
}
