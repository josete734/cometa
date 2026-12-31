//! Guided rehearsals in the local, assisted simulator. Distances are relative to
//! its scene in metres. The reference is synthetic and the trace lives in RAM.
//! No device input, telemetry, transport, wall clock or file I/O belongs here.

use crate::demo_sim::{
    Phase, Pose, Sim, SimInput, SimProfile, CLIMB_PER_CHANNEL, SPEED_PER_CHANNEL, SPORT_SPEED,
    START_YAW,
};

const DURATION: f64 = 45.0;
const WALK_SPEED: f64 = 1.2;
const LEAD: f64 = 8.0;
/// A scripted walker crosses the fixed watch point once. The observation
/// never feeds the controller, uses pixels or represents a real detection.
const CROSSING_CENTER: f64 = 7.;
const CROSSING_HALF_TIME: f64 = 2.;
pub const WATCH_RADIUS: f64 = WALK_SPEED * CROSSING_HALF_TIME;

/// Metres above the ground at which it goes round the point.
const ORBIT_HEIGHT: f64 = 4.;

const STRIP_M: usize = 4;
const SCAN_OFFSET_M: f64 = 2.5;
const SAMPLE_INTERVAL: f64 = 0.1;
// One extra point for an interruption between regular samples.
const MAX_SAMPLES: usize = (DURATION / SAMPLE_INTERVAL) as usize + 2;

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub enum Task {
    #[default]
    Follow,
    Watch,
    Search,
    Orbit,
}

/// What the pilot chose for an exercise. Each task reads only its own part.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Setup {
    pub task: Task,
    pub area: SearchArea,
    pub orbit: Orbit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    Manual,
    Lost,
    Stopped,
    Unavailable,
    /// The time was up with part of the route still to fly.
    Timeout,
    Complete,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sample {
    pub t: f64,
    /// East, north in the same scene coordinates as `Sim::pose()`.
    pub drone: [f64; 2],
    /// The walker, fixed observation point or centre of the virtual swath.
    pub target: [f64; 2],
    /// Metres of the drone above the ground of the scene.
    pub height: f64,
    /// Air velocity at the aircraft, in the same east/north/up frame.
    pub air: [f64; 3],
    /// Degrees clockwise from north: where the nose points, not where it goes.
    pub yaw: f64,
}

/// A row of the search or a quarter of the orbit, and when it was really flown.
#[derive(Clone, Debug, PartialEq)]
pub struct Pass {
    pub line: Vec<[f64; 2]>,
    pub entered: Option<f64>,
    pub completed: Option<f64>,
}

// The path passes through the opening between the two oaks near the clearing.
fn trail(n: f64) -> [f64; 2] {
    [-5.0 * (1.0 - (-n / 12.0).exp()) + 0.7 * (n * 0.27).sin(), n]
}

mod area;
pub use area::{AreaError, SearchArea, Vertex};
mod orbit;
pub use orbit::Orbit;

/// Reference geometry from the clearing, with the simulator's default heading.
/// These are drawing points, not a flight plan or recorded observations.
pub fn preview(task: Task) -> Vec<[f64; 2]> {
    match task {
        Task::Follow => (0..=DURATION as usize)
            .map(|s| trail(LEAD + s as f64 * WALK_SPEED))
            .collect(),
        Task::Watch => vec![trail(LEAD)],
        Task::Search => SearchArea::default().strips().flatten().collect(),
        Task::Orbit => Orbit::default().quarters().concat(),
    }
}

#[derive(Debug)]
pub struct Guide {
    site: crate::demo_world::Landscape,
    setup: Setup,
    wind: bool,
    origin: [f64; 2],
    heading: f64,
    elapsed: f64,
    engaged: bool,
    end: Option<End>,
    leg: usize,
    /// Signed radians in the chosen direction, unwrapped from entry into the orbit.
    orbit_progress: f64,
    /// Last credible bearing before cutting through the inner half of the circle.
    orbit_resume: Option<f64>,
    first_orbit_cut: Option<f64>,
    /// What has to be flown whole, in order. Empty in the tasks that only last.
    lines: Vec<Vec<[f64; 2]>>,
    entered_at: Vec<f64>,
    completed_at: Vec<f64>,
    samples: Vec<Sample>,
    /// Pitch, roll and gimbal at each sample, in degrees.
    leans: Vec<[f64; 3]>,
}

/// Horizontal rotation used by the preview and the simulator reference.
pub fn orient([x, y]: [f64; 2], heading: f64) -> [f64; 2] {
    let (s, c) = heading.sin_cos();
    [x * c + y * s, y * c - x * s]
}

impl Guide {
    pub fn new(task: Task, sim: &Sim) -> Self {
        Self::with(
            Setup {
                task,
                ..Setup::default()
            },
            sim,
        )
    }

    pub fn with(setup: Setup, sim: &Sim) -> Self {
        let p = sim.pose();
        let mut guide = Self {
            site: sim.world().landscape(),
            setup,
            wind: sim.wind_enabled(),
            origin: [p.e, p.n],
            heading: (p.yaw - START_YAW).to_radians(),
            elapsed: 0.0,
            engaged: sim.engaged(),
            end: None,
            leg: 0,
            orbit_progress: 0.,
            orbit_resume: None,
            first_orbit_cut: None,
            lines: match setup.task {
                Task::Follow | Task::Watch => Vec::new(),
                Task::Search => setup.area.strips().map(Vec::from).collect(),
                Task::Orbit => setup.orbit.quarters(),
            },
            entered_at: Vec::new(),
            completed_at: Vec::new(),
            samples: Vec::with_capacity(MAX_SAMPLES),
            leans: Vec::with_capacity(MAX_SAMPLES),
        };
        if available(sim, &p) {
            guide.observe(&p, sim.local_air());
        } else {
            guide.finish(End::Unavailable);
        }
        guide
    }

    pub fn task(&self) -> Task {
        self.setup.task
    }

    /// The scenery of this recording, independent of later simulator settings.
    pub fn recorded_wind(&self) -> bool {
        self.wind
    }

    /// Radians: how the exercise was laid out, whatever the drone faces now.
    pub fn heading(&self) -> f64 {
        self.heading
    }

    pub fn elapsed(&self) -> f64 {
        self.elapsed
    }

    pub fn end(&self) -> Option<End> {
        self.end
    }

    /// The first terminal event is permanent, even after input is restored.
    pub fn finish(&mut self, why: End) {
        self.end.get_or_insert(why);
    }

    pub fn target(&self) -> [f64; 2] {
        self.samples.last().map_or([0.0; 2], |s| s.target)
    }

    pub fn samples(&self) -> &[Sample] {
        &self.samples
    }

    /// Every sample with the pitch, roll and gimbal it had, in degrees: all it
    /// takes to draw again what the camera saw.
    pub fn views(&self) -> impl Iterator<Item = (&Sample, [f64; 3])> + '_ {
        self.samples.iter().zip(self.leans.iter().copied())
    }

    /// Local scene coordinates at a recorded instant. Do not extrapolate
    /// into a future frame or show this visitor in a different exercise.
    pub fn visitor_at(&self, at: f64) -> Option<[f64; 2]> {
        if self.task() != Task::Watch
            || !(0.0..=self.elapsed).contains(&at)
            || at > 2. * CROSSING_CENTER
        {
            return None;
        }
        let [e, n] = trail(LEAD);
        Some(self.point([e + (at - CROSSING_CENTER) * WALK_SPEED, n]))
    }

    pub fn watch_entry(&self) -> Option<f64> {
        let entry = CROSSING_CENTER - CROSSING_HALF_TIME;
        (self.task() == Task::Watch && self.elapsed >= entry).then_some(entry)
    }

    pub fn visitor_inside(&self, at: f64) -> bool {
        self.visitor_at(at).is_some() && (at - CROSSING_CENTER).abs() <= CROSSING_HALF_TIME
    }

    /// Simulated passes flown whole, never an assertion of image quality or detections.
    pub fn coverage(&self) -> Option<(usize, usize)> {
        self.coverage_at(self.elapsed)
    }

    /// Replay uses actual end-of-pass events, independent of sample decimation.
    pub fn coverage_at(&self, at: f64) -> Option<(usize, usize)> {
        let done = self.completed_at.partition_point(|&t| t <= at);
        (!self.lines.is_empty()).then_some((done, self.lines.len()))
    }

    /// Every pass of the route, flown or not, in the order it is flown.
    pub fn passes(&self) -> impl Iterator<Item = Pass> + '_ {
        self.lines.iter().enumerate().map(|(i, line)| Pass {
            line: line.iter().map(|&p| self.point(p)).collect(),
            entered: self.entered_at.get(i).copied(),
            completed: self.completed_at.get(i).copied(),
        })
    }

    pub fn search_area(&self) -> Option<SearchArea> {
        (self.task() == Task::Search).then_some(self.setup.area)
    }

    pub fn orbit(&self) -> Option<Orbit> {
        (self.task() == Task::Orbit).then_some(self.setup.orbit)
    }

    /// Seconds to the first shortcut, excluding the initial approach.
    pub fn first_orbit_cut(&self) -> Option<f64> {
        self.first_orbit_cut
    }

    pub fn search_outline(&self) -> Option<Vec<[f64; 2]>> {
        Some(
            self.search_area()?
                .outline()
                .into_iter()
                .map(|p| self.point(p))
                .collect(),
        )
    }

    fn search_goal(&self, inset: f64) -> [f64; 2] {
        let segment = &self.lines[self.leg / 2];
        let index = self.leg % 2;
        let [x, y] = segment[index];
        let inward = (segment[1 - index][0] - x).signum();
        self.point([x + inset * inward, y - SCAN_OFFSET_M])
    }

    /// Rotate the local scene if the pilot has turned before opening a rehearsal.
    fn path_point(&self, n: f64) -> [f64; 2] {
        use crate::demo_world::Landscape;
        let x = match self.site {
            Landscape::Encinar => return self.point(trail(n)),
            Landscape::Cobre => -0.18 * n - 9. * (n * 0.046).sin(),
            Landscape::Alba => 4.8 * (n * 0.126).sin(),
            Landscape::Salina => 0.12 * n + 3. * (n * 0.12).sin(),
        };
        self.point([x, n])
    }

    fn point(&self, [x, y]: [f64; 2]) -> [f64; 2] {
        let [e, n] = orient([x, y], self.heading);
        [self.origin[0] + e, self.origin[1] + n]
    }

    /// One step round the point. `None` once the turn is complete.
    fn orbit_goal(&mut self, p: &Pose, agl: f64, [ve, vn]: [f64; 2]) -> Option<[f64; 2]> {
        use std::f64::consts::{FRAC_PI_2, PI, TAU};
        let orbit = self.setup.orbit;
        let here = [p.e - self.origin[0], p.n - self.origin[1]];
        let local = orient(here, -self.heading);
        let turned = orbit.turned(local);
        if self.entered_at.is_empty() {
            // From higher or lower it first gets to its height, over the start.
            // Started on the move it stops there first: a drift past the centre
            // would count as quarters that nobody flew.
            let settled = here[0].hypot(here[1]) < 0.5 && ve.hypot(vn) < 0.5;
            if !settled || (agl - ORBIT_HEIGHT).abs() > 1.5 {
                return Some(self.origin);
            }
            self.entered_at.push(self.elapsed);
        }
        let inside = local[0].hypot(local[1] - orbit.radius()) < 0.5 * orbit.radius();
        if inside {
            self.orbit_resume.get_or_insert(self.orbit_progress);
            self.first_orbit_cut.get_or_insert(self.elapsed);
        }
        // Only the step is circular. Counting quadrants from the wrapped
        // bearing credits an entire lap when a gust pushes us far enough back.
        // At entry we are within half a metre of the start, near zero radians.
        self.orbit_progress += (turned - self.orbit_progress + PI).rem_euclid(TAU) - PI;
        if !inside {
            // Near the centre a straight line can sweep almost 180 degrees.
            // Resume on the actual bearing, at or behind the last good one.
            // Removing whole turns keeps the four gates fixed on the map.
            if let Some(last) = self.orbit_resume.take() {
                let gained = self.orbit_progress - last;
                if gained > 1e-9 {
                    self.orbit_progress -= (gained / TAU).ceil() * TAU;
                }
            }
        }
        if !inside && self.orbit_progress >= (self.leg + 1) as f64 * FRAC_PI_2 {
            self.completed_at.push(self.elapsed);
            self.leg += 1;
            if self.leg == self.lines.len() {
                return None;
            }
            self.entered_at.push(self.elapsed);
        }
        // A second ahead at walking pace, from where the drone really is.
        Some(self.point(orbit.at(turned + WALK_SPEED / orbit.radius())))
    }

    fn observe(&mut self, p: &Pose, air: [f64; 3]) {
        let target = match self.task() {
            Task::Follow => self.path_point(LEAD + self.elapsed * WALK_SPEED),
            Task::Watch => self.point(trail(LEAD)),
            Task::Search => {
                let (s, c) = self.heading.sin_cos();
                [p.e + SCAN_OFFSET_M * s, p.n + SCAN_OFFSET_M * c]
            }
            Task::Orbit => self.point(self.setup.orbit.centre()),
        };
        let sample = Sample {
            t: self.elapsed,
            drone: [p.e, p.n],
            target,
            height: p.up - p.ground,
            air,
            yaw: p.yaw,
        };
        // At most ten archived samples per second, plus the latest observation.
        // Keep the actual pose, never extrapolate across a stop or a lost signal.
        let archive = match self.samples.as_slice() {
            [] => true,
            [last] => sample.t > last.t,
            [.., prev, last] => sample.t > last.t && last.t - prev.t >= SAMPLE_INTERVAL - 1e-9,
        };
        let lean = [p.pitch, p.roll, p.gimbal];
        if archive && self.samples.len() < MAX_SAMPLES {
            self.samples.push(sample);
            self.leans.push(lean);
        } else if let Some((tail, last)) = self.samples.last_mut().zip(self.leans.last_mut()) {
            *tail = sample;
            *last = lean;
        }
    }

    /// Include the result of the physics step in the same frame as the HUD.
    /// A stop between frames must keep that last actual pose and timestamp.
    pub fn after_step(&mut self, sim: &Sim) {
        if self.end.is_none() {
            self.record_pose(sim, &sim.pose());
        }
    }

    fn record_pose(&mut self, sim: &Sim, p: &Pose) {
        // A simulator step advances at most 0.1 s at 8 m/s. A jump to
        // another clearing is a reset, never a traversed search strip.
        let jumped = self
            .samples
            .last()
            .is_some_and(|last| (p.e - last.drone[0]).hypot(p.n - last.drone[1]) > 2.0);
        let reset = self.engaged && !sim.engaged();
        if !available(sim, p) || jumped || reset {
            self.finish(End::Unavailable);
            return;
        }
        self.engaged = sim.engaged();
        self.observe(p, sim.local_air());
    }

    /// Supply the input for one simulated frame only. Call before `Sim::step`
    /// and give both the same interval. A stop cannot be undone by calling step.
    pub fn step(&mut self, sim: &Sim, dt: f64) -> SimInput {
        if self.end.is_some() {
            return SimInput::neutral();
        }
        let p = sim.pose();
        if !dt.is_finite() || dt < 0.0 {
            self.finish(End::Unavailable);
            return SimInput::neutral();
        }
        self.record_pose(sim, &p);
        if self.end.is_some() {
            return SimInput::neutral();
        }
        if self.elapsed >= DURATION - 1e-9 {
            self.finish(if self.lines.is_empty() {
                End::Complete
            } else {
                End::Timeout
            });
            return SimInput::neutral();
        }
        if dt == 0.0 {
            return SimInput::neutral();
        }
        let agl = p.up - p.ground;
        let (goal, height) = match self.task() {
            Task::Follow => {
                // Aim a short way along the walker's trail instead of cutting corners.
                (self.path_point((self.elapsed + 1.) * WALK_SPEED), 3.2)
            }
            Task::Watch => (self.origin, 4.0),
            Task::Search => {
                let [e, n] = self.search_goal(0.);
                if agl >= 8.5 && (e - p.e).hypot(n - p.n) < 0.6 {
                    if self.leg % 2 == 1 {
                        self.completed_at.push(self.elapsed);
                    } else {
                        self.entered_at.push(self.elapsed);
                    }
                    self.leg += 1;
                    if self.leg == self.lines.len() * 2 {
                        self.finish(End::Complete);
                        return SimInput::neutral();
                    }
                }
                (self.search_goal(0.28), 9.5)
            }
            Task::Orbit => match self.orbit_goal(&p, agl, sim.horizontal_velocity()) {
                Some(goal) => (goal, ORBIT_HEIGHT),
                None => {
                    self.finish(End::Complete);
                    return SimInput::neutral();
                }
            },
        };
        let [e, n] = self.target();
        let (de, dn) = (e - p.e, n - p.n);
        if self.task() == Task::Follow && de.hypot(dn) > 1.5 * LEAD {
            self.finish(End::Lost);
            return SimInput::neutral();
        }
        let (ahead_e, ahead_n) = if self.task() == Task::Orbit {
            // The nose answers half a second late, and round a point it never
            // stops turning: aim from where the drone will be by then.
            let [ve, vn] = sim.horizontal_velocity();
            (de - 0.46 * ve, dn - 0.46 * vn)
        } else {
            (de, dn)
        };
        let turn = (ahead_e.atan2(ahead_n).to_degrees() - p.yaw + 180.0).rem_euclid(360.0) - 180.0;
        let aim_height = if self.task() == Task::Follow {
            1.2
        } else {
            0.0
        };
        let tilt = (aim_height - agl).atan2(de.hypot(dn)).to_degrees();

        // Assisted simulator integrator only. Translation is relative to the
        // current view, independent of which way the virtual camera is turning.
        let (s, c) = p.yaw.to_radians().sin_cos();
        let (x, y) = (goal[0] - p.e, goal[1] - p.n);
        let (x, y) = if self.task() == Task::Search {
            // The simulator carries momentum through a turn. Begin braking
            // before reaching the edge, using its measured horizontal velocity.
            let [ve, vn] = sim.horizontal_velocity();
            (1.65 * x - 0.85 * ve, 1.65 * y - 0.85 * vn)
        } else {
            (x, y)
        };
        // The script requests metres per second. A full horizontal channel
        // in Sport has a different scale, even below the 3 m/s guidance cap.
        let per_channel = if sim.sport {
            SPORT_SPEED
        } else {
            SPEED_PER_CHANNEL
        };
        let scale = (3.0 / x.hypot(y).max(3.0)) / per_channel;
        self.elapsed = (self.elapsed + dt.min(0.1)).min(DURATION);
        SimInput::from_axes(
            [
                (x * c - y * s) * scale,
                (x * s + y * c) * scale,
                ((height - agl) / CLIMB_PER_CHANNEL).clamp(-0.5, 0.7),
                (turn / 60.0).clamp(-0.45, 0.45),
            ],
            ((tilt - p.gimbal) / 20.0).clamp(-0.8, 0.8),
        )
    }
}

fn available(sim: &Sim, p: &Pose) -> bool {
    sim.phase() == Phase::Flying
        && p.profile == SimProfile::Assisted
        && !p.workshop
        && !sim.in_contact()
        && [p.e, p.n, p.up, p.ground, p.yaw, p.gimbal]
            .into_iter()
            .all(f64::is_finite)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::demo::demo_snapshot;
    use crate::demo_sim::{Command, SimConfig, View};
    use crate::demo_world::World;

    const CFG: SimConfig = SimConfig {
        gain: 0.6,
        batt_land_soc: 20,
        geofence_alt_m: 60.0,
        geofence_dist_m: 60.0,
        geofence_land: false,
    };

    fn scene() -> Sim {
        let mut sim = Sim::with_world(&demo_snapshot(), World::bundled());
        sim.hover_at_home();
        sim
    }

    fn assert_neutral(input: SimInput) {
        assert_eq!(input.channels, SimInput::neutral().channels);
        assert_eq!(
            [
                input.roll,
                input.pitch,
                input.throttle,
                input.yaw,
                input.gimbal
            ],
            [0.0; 5]
        );
    }

    fn searching(area: SearchArea) -> Setup {
        Setup {
            task: Task::Search,
            area,
            ..Setup::default()
        }
    }

    fn orbiting(radius: u8, clockwise: bool) -> Setup {
        Setup {
            task: Task::Orbit,
            orbit: Orbit::new(radius, clockwise),
            ..Setup::default()
        }
    }

    fn run(task: Task, dt: f64) -> Guide {
        run_with(
            Setup {
                task,
                ..Setup::default()
            },
            dt,
            scene(),
        )
    }

    fn run_with(setup: Setup, dt: f64, mut sim: Sim) -> Guide {
        let task = setup.task;
        let mut guide = Guide::with(setup, &sim);
        assert_eq!(guide.task(), task);
        assert_eq!(guide.end(), None);
        for _ in 0..=(DURATION / dt).ceil() as usize + 1 {
            let input = guide.step(&sim, dt);
            if guide.end().is_some() {
                assert_neutral(input);
                break;
            }
            let p = sim.pose();
            let [e, n] = guide.target();
            let separation = (e - p.e).hypot(n - p.n);
            if task == Task::Follow {
                assert!((7.0..9.5).contains(&separation), "{separation} at {p:?}");
                // Verify the walker remains in the FPV view, including terrain,
                // stabilisation and the renderer's simulated camera shake.
                let v = View::new(&p);
                let z = World::bundled().ground_h(e, n) + 1.2;
                let dot = |axis: [f64; 3]| {
                    (e - v.pos[0]) * axis[0] + (n - v.pos[1]) * axis[1] + (z - v.pos[2]) * axis[2]
                };
                assert!(dot(v.r).abs() < 0.5 * dot(v.f));
                assert!(dot(v.u).abs() < 0.36 * dot(v.f));
            }
            if task == Task::Watch {
                assert!(p.e.hypot(p.n) < 0.5);
            }
            assert!(p.up - p.ground > 2.0 && p.up < 15.0);
            let notes = sim.step(dt, &input, &CFG);
            guide.after_step(&sim);
            let (latest, lean) = guide.views().last().unwrap();
            let now = sim.pose();
            assert_eq!(latest.t, guide.elapsed());
            assert_eq!(latest.drone, [now.e, now.n]);
            assert_eq!(lean, [now.pitch, now.roll, now.gimbal]);
            assert!(notes.is_empty(), "{task:?} at {p:?}: {notes:?}");
        }
        assert_eq!(guide.end(), Some(End::Complete), "{task:?}, dt={dt}");
        assert!(guide.samples().len() <= MAX_SAMPLES);
        assert_eq!(guide.views().count(), guide.samples().len());
        assert!(guide.samples().windows(2).all(|s| s[0].t < s[1].t));
        assert_eq!(guide.samples().last().unwrap().t, guide.elapsed());
        guide
    }

    /// Keep in step with keep_clear() in scripts/build-demo-world.py: the thicket
    /// must not grow into anywhere the game or a guided manoeuvre flies.
    #[test]
    fn no_crown_stands_where_the_game_and_the_guided_manoeuvres_fly() {
        let world = World::bundled();
        let oak = crate::demo_world::HEROES[0];
        // Take-off and landing pad, the walker's path from the H, the precision
        // mark and every guided route from the clearing.
        let mut route = vec![[0., 0.], [-1.6, 8.]];
        route.extend((0..=62).map(|n| trail(f64::from(n))));
        for task in [Task::Follow, Task::Watch, Task::Search] {
            route.extend(preview(task));
        }
        let [_, widest] = Orbit::RADIUS;
        route.extend(Orbit::new(widest, true).quarters().concat());
        // The arc around the oak, flown 6 to 10 m from its trunk.
        route.extend((0..72).map(|k| {
            let (s, c) = (f64::from(k) * 5.).to_radians().sin_cos();
            [oak.0 + 10. * s, oak.1 + 10. * c]
        }));
        // Two crowns of the photo that were there before the thicket: the search
        // flies over the first at 9.5 m and only the walker gets near the second.
        let photo = |e: f64, n: f64| [(2.1, 18.3), (-9.4, 67.3)].contains(&(e, n));
        for tree in world.trees() {
            let top = tree.base + tree.height;
            if (tree.e, tree.n) == (2.1, 18.3) {
                assert!(top < 9.5 - 1.5, "{top:.1} m at {tree:?}");
            }
            if tree.hero != 0 || photo(tree.e, tree.n) {
                continue;
            }
            for &[e, n] in &route {
                let gap = (tree.e - e).hypot(tree.n - n) - tree.crown_r;
                assert!(gap >= 1.5, "{gap:.1} m at [{e:.1}, {n:.1}]: {tree:?}");
            }
        }
        // A return to home flies 30 m over home. Forty crowns of the photo on the
        // hills already stand that high; the thicket adds none.
        let high = world
            .trees()
            .iter()
            .filter(|t| t.base + t.height > 28.6)
            .count();
        assert!(high <= 40, "{high} crowns in the way home");
    }

    #[test]
    fn walker_stays_in_frame_and_replays_identically() {
        let first = run(Task::Follow, 1.0 / 60.0);
        let second = run(Task::Follow, 1.0 / 60.0);
        assert_eq!(first.samples(), second.samples());
        assert_eq!(first.coverage(), None);
        assert!(first.samples().last().unwrap().drone[1] > 50.0);
        run(Task::Follow, 0.1);
    }

    #[test]
    fn watch_event_has_one_timeline_and_never_steers_towards_the_visitor() {
        for dt in [0.1, 0.025] {
            let g = run(Task::Watch, dt);
            assert_eq!(g.watch_entry(), Some(5.));
            for (at, inside) in [
                (0., false),
                (4.99, false),
                (5., true),
                (7., true),
                (9., true),
                (9.01, false),
                (14., false),
            ] {
                let [vx, vy] = g.visitor_at(at).unwrap();
                let [x, y] = g.target();
                assert_eq!(g.visitor_inside(at), inside);
                assert_eq!((vx - x).hypot(vy - y) <= WATCH_RADIUS + 1e-8, inside);
            }
            assert!(g.samples().iter().all(|s| s.target == g.target()));
            assert_eq!(g.visitor_at(15.), None);
        }
        let sim = scene();
        let mut short = Guide::new(Task::Watch, &sim);
        short.finish(End::Stopped);
        assert!(short.watch_entry().is_none() && short.visitor_at(5.).is_none());
        for task in [Task::Search, Task::Follow, Task::Orbit] {
            assert!(Guide::new(task, &sim).visitor_at(0.).is_none());
        }
    }

    #[test]
    fn watch_observes_one_fixed_point_and_search_completes_each_sweep() {
        let watch = run(Task::Watch, 1.0 / 30.0);
        let point = preview(Task::Watch)[0];
        assert!(watch.samples().iter().all(|s| s.target == point));
        for dt in [0.1, 1.0 / 60.0] {
            let notch = SearchArea::polygon(&[
                [0, 0],
                [9, 0],
                [9, 16],
                [6, 16],
                [6, 7],
                [3, 7],
                [3, 16],
                [0, 16],
            ])
            .unwrap();
            let triangle = SearchArea::polygon(&[[0, 0], [9, 0], [5, 16]]).unwrap();
            let fork = SearchArea::polygon(&[
                [0, 0],
                [9, 0],
                [9, 20],
                [7, 20],
                [7, 1],
                [2, 1],
                [2, 20],
                [0, 20],
            ])
            .unwrap();
            for area in SearchArea::ALL.into_iter().chain([notch, triangle, fork]) {
                let search = run_with(searching(area), dt, scene());
                let total = area.rows();
                assert_eq!(search.coverage(), Some((total, total)));
                assert_eq!(search.coverage_at(0.), Some((0, total)));
                assert_eq!(search.search_outline(), Some(area.outline()));
                let passes: Vec<_> = search.passes().collect();
                assert_eq!(passes.len(), total);
                for (i, pass) in passes.iter().enumerate() {
                    let t = pass.completed.unwrap();
                    assert!(pass.entered.unwrap() < t);
                    assert_eq!(search.coverage_at(t - 0.001), Some((i, total)));
                    assert_eq!(search.coverage_at(t), Some((i + 1, total)));
                }
                for [e, n] in area.strips().flatten() {
                    assert!(search
                        .samples()
                        .iter()
                        .any(|s| { (s.target[0] - e).hypot(s.target[1] - n) < 0.8 }));
                }
            }
        }
    }

    #[test]
    fn every_resized_rectangle_fits_the_rehearsal_and_finishes() {
        let start = SearchArea::FULL;
        assert_eq!(start.resized(1., -5.).dimensions(), (4, 8));
        assert_eq!(start.resized(200., 1200.), start);
        assert_eq!(start.resized(f64::NAN, 8.), start);
        assert_eq!(start.resized(4., f64::INFINITY), start);
        for w in 4..=9 {
            for depth in (8..=20).step_by(4) {
                let area = start.resized(w as f64 + 0.1, depth as f64 - 0.1);
                assert_eq!(area.dimensions(), (w, depth));
                let g = run_with(searching(area), 0.05, scene());
                assert_eq!(g.coverage(), Some((depth / 4, depth / 4)));
                assert_eq!(g.search_outline(), Some(area.outline()));
            }
        }
    }

    #[test]
    fn a_partial_pass_remains_pending_even_if_the_review_skips_to_the_end() {
        let mut sim = scene();
        let area = SearchArea::ALL[1];
        let mut guide = Guide::with(searching(area), &sim);
        while guide.leg < 3 && guide.end().is_none() {
            let input = guide.step(&sim, 0.05);
            sim.step(0.05, &input, &CFG);
            guide.after_step(&sim);
        }
        guide.finish(End::Manual);
        assert_eq!(guide.coverage_at(0.), Some((0, 4)));
        assert_eq!(guide.coverage_at(guide.elapsed()), Some((1, 4)));
        assert_eq!(guide.coverage_at(1_000.), Some((1, 4)));
        let flown: Vec<_> = guide
            .passes()
            .map(|pass| (pass.entered.is_some(), pass.completed.is_some()))
            .collect();
        assert_eq!(
            flown,
            [(true, true), (true, false), (false, false), (false, false)]
        );
    }

    #[test]
    fn timeout_alone_cannot_mark_any_row_complete() {
        let sim = scene();
        let mut guide = Guide::new(Task::Search, &sim);
        for _ in 0..500 {
            guide.step(&sim, 0.1);
        }
        assert_eq!(guide.coverage(), Some((0, 5)));
        assert_eq!(guide.end(), Some(End::Timeout));
    }

    fn bearing([e, n]: [f64; 2], [x, y]: [f64; 2]) -> f64 {
        (x - e).atan2(y - n).to_degrees()
    }

    fn apart(a: f64, b: f64) -> f64 {
        ((a - b + 180.).rem_euclid(360.) - 180.).abs()
    }

    #[test]
    fn a_guided_orbit_keeps_walking_pace_in_sport() {
        let mut worst = 0_f64;
        for radius in 3..=5 {
            for clockwise in [true, false] {
                for wind in [true, false] {
                    let [normal, sport] = [false, true].map(|sport| {
                        let mut sim = scene();
                        sim.set_sport(sport);
                        sim.set_wind(wind);
                        let guide = run_with(orbiting(radius, clockwise), 0.01, sim);
                        assert_eq!(guide.coverage(), Some((4, 4)));
                        guide.elapsed()
                    });
                    // A standing start takes a little longer than a steady
                    // circle, even in still air.
                    let steady = std::f64::consts::TAU * f64::from(radius) / WALK_SPEED;
                    assert!((sport - steady).abs() < 1., "r={radius}, {sport:.2} s");
                    worst = worst.max((sport - normal).abs());
                }
            }
        }
        assert!(worst < 0.1, "Sport changes orbit time by {worst:.2} s");
    }

    #[test]
    fn reversing_across_the_angle_wrap_never_advances_an_orbit() {
        let sim = scene();
        for clockwise in [true, false] {
            let setup = orbiting(3, clockwise);
            let mut guide = Guide::with(setup, &sim);
            let mut pose = sim.pose();
            // Go backwards through the cut at -π, return to the start, fly
            // through the first gate twice, then finish the lap.
            for (degrees, done) in [
                (0., 0),
                (-75., 0),
                (-140., 0),
                (-205., 0),
                (-140., 0),
                (-75., 0),
                (0., 0),
                (91., 1),
                (60., 1),
                (105., 1),
                (181., 2),
                (271., 3),
                (361., 4),
            ] {
                [pose.e, pose.n] = guide.point(setup.orbit.at(f64::to_radians(degrees)));
                let goal = guide.orbit_goal(&pose, ORBIT_HEIGHT, [0., 0.]);
                assert_eq!(guide.leg, done, "at {degrees}°, clockwise={clockwise}");
                assert_eq!(goal.is_none(), done == 4);
            }
        }
    }

    #[test]
    fn a_cut_through_the_centre_has_to_rejoin_the_missing_arc() {
        let sim = scene();
        for clockwise in [true, false] {
            let setup = orbiting(4, clockwise);
            let mut guide = Guide::with(setup, &sim);
            let mut pose = sim.pose();
            // A gust cuts across two gates. Even after emerging on the
            // circle, the first gate only counts on the next real crossing.
            for (degrees, distance, done) in [
                (0., 4., 0),
                (45., 4., 0),
                (60., 2., 0),
                (110., 1.99, 0),
                (190., 0.1, 0),
                (225., 3., 0),
                (300., 4., 0),
                (359., 4., 0),
                (61., 4., 0),
                (91., 4., 1),
                (181., 4., 2),
                (271., 4., 3),
                (361., 4., 4),
            ] {
                let [x, y] = setup.orbit.at(f64::to_radians(degrees));
                let scale = distance / setup.orbit.radius();
                [pose.e, pose.n] = guide.point([x * scale, 4. + (y - 4.) * scale]);
                let goal = guide.orbit_goal(&pose, ORBIT_HEIGHT, [0., 0.]);
                assert_eq!(guide.leg, done, "at {degrees}°, clockwise={clockwise}");
                assert_eq!(goal.is_none(), done == 4);
            }
        }
    }

    #[test]
    fn an_orbit_goes_once_round_the_point_without_losing_sight_of_it() {
        for (radius, clockwise) in [(3, true), (4, false), (5, true), (3, false), (5, false)] {
            for (dt, wind) in [(0.1, true), (0.01, true), (0.01, false)] {
                let mut sim = scene();
                sim.set_wind(wind);
                let guide = run_with(orbiting(radius, clockwise), dt, sim);
                assert_eq!(guide.coverage(), Some((4, 4)));
                assert!(guide.elapsed() < 35., "{:.1} s", guide.elapsed());
                let centre = [0., f64::from(radius)];
                let (mut away, mut aside) = (0_f64, 0_f64);
                for s in guide.samples() {
                    assert_eq!(s.target, centre);
                    let [e, n] = s.drone;
                    let off = e.hypot(n - centre[1]) - centre[1];
                    away = away.max(off.abs());
                    if s.t > 3. {
                        aside = aside.max(apart(s.yaw, bearing(s.drone, centre)));
                        assert!((s.height - ORBIT_HEIGHT).abs() < 0.3, "{s:?}");
                    }
                }
                assert!(away < 0.3, "{away:.2} m off the circle");
                assert!(aside < 1., "looks {aside:.1} degrees aside");
                let passes: Vec<_> = guide.passes().collect();
                for (i, pass) in passes.iter().enumerate() {
                    let left = pass.completed.unwrap();
                    assert!(pass.entered.unwrap() < left);
                    // It leaves a quarter where the next one starts.
                    let next = passes.get(i + 1).and_then(|p| p.entered);
                    assert_eq!(next.unwrap_or(left), left);
                    let at = guide.samples().iter().rfind(|s| s.t <= left).unwrap();
                    let [e, n] = *pass.line.last().unwrap();
                    assert!((at.drone[0] - e).hypot(at.drone[1] - n) < 0.7);
                }
            }
        }
    }

    #[test]
    fn an_orbit_from_high_above_comes_down_first_and_says_if_it_runs_out_of_time() {
        // Where a pilot had left it: fifteen metres up, then sixty.
        for (climb, end) in [(15., End::Complete), (60., End::Timeout)] {
            let mut sim = scene();
            let up = SimInput::from_axes([0., 0., 0.7, 0.], 0.);
            while sim.pose().up < climb {
                sim.step(0.1, &up, &CFG);
            }
            for _ in 0..30 {
                sim.step(0.1, &SimInput::neutral(), &CFG);
            }
            let from = [sim.pose().e, sim.pose().n];
            let mut guide = Guide::with(orbiting(4, true), &sim);
            while guide.end().is_none() {
                let input = guide.step(&sim, 0.05);
                sim.step(0.05, &input, &CFG);
                guide.after_step(&sim);
            }
            assert_eq!(guide.end(), Some(end));
            let started = guide.passes().next().unwrap().entered.unwrap();
            for s in guide.samples().iter().filter(|s| s.t < started) {
                assert!((s.drone[0] - from[0]).hypot(s.drone[1] - from[1]) < 0.5);
            }
            assert!(started > 5.);
            let whole = guide.coverage() == Some((4, 4));
            assert_eq!(whole, end == End::Complete);
        }
    }

    /// Letting go at full speed, the drone drifts past the centre: that is no turn.
    #[test]
    fn an_orbit_started_on_the_move_is_still_flown_all_the_way_round() {
        use std::f64::consts::{PI, TAU};
        for (sport, clockwise) in [(false, false), (true, true), (true, false)] {
            for azimuth in (0..360).step_by(20) {
                let mut sim = Sim::new(&demo_snapshot());
                sim.hover_at_home();
                sim.set_sport(sport);
                let (s, c) = f64::from(azimuth).to_radians().sin_cos();
                let push = SimInput::from_axes([s, c, 0., 0.], 0.);
                for _ in 0..300 {
                    sim.step(0.01, &push, &CFG);
                }
                let mut guide = Guide::with(orbiting(3, clockwise), &sim);
                while guide.end().is_none() {
                    let input = guide.step(&sim, 0.01);
                    sim.step(0.01, &input, &CFG);
                    guide.after_step(&sim);
                }
                assert_eq!(guide.end(), Some(End::Complete));
                let around =
                    |s: &Sample| (s.drone[0] - s.target[0]).atan2(s.drone[1] - s.target[1]);
                let turned: f64 = guide
                    .samples()
                    .windows(2)
                    .map(|w| (around(&w[1]) - around(&w[0]) + PI).rem_euclid(TAU) - PI)
                    .sum();
                assert!(
                    turned.abs() > 0.95 * TAU,
                    "sport {sport}, clockwise {clockwise}, {azimuth}: {:.0} degrees",
                    turned.to_degrees()
                );
            }
        }
    }

    #[test]
    fn a_stopped_orbit_keeps_the_quarter_it_was_in_unfinished() {
        let mut sim = scene();
        let mut guide = Guide::new(Task::Orbit, &sim);
        while guide.leg < 2 {
            let input = guide.step(&sim, 0.01);
            sim.step(0.01, &input, &CFG);
            guide.after_step(&sim);
        }
        guide.finish(End::Manual);
        assert_neutral(guide.step(&sim, 0.01));
        let flown: Vec<_> = guide
            .passes()
            .map(|pass| (pass.entered.is_some(), pass.completed.is_some()))
            .collect();
        assert_eq!(
            flown,
            [(true, true), (true, true), (true, false), (false, false)]
        );
        assert_eq!(
            (guide.orbit(), guide.search_area()),
            (Some(Orbit::default()), None)
        );
    }

    #[test]
    fn stationary_drone_cannot_claim_it_followed_the_walker() {
        let sim = scene();
        let mut guide = Guide::new(Task::Follow, &sim);
        for _ in 0..50 {
            guide.step(&sim, 0.1);
        }
        assert_eq!(guide.end(), Some(End::Lost));
        assert_neutral(guide.step(&sim, 0.1));
    }

    #[test]
    fn scene_reset_cannot_fill_in_a_missing_sweep() {
        let mut sim = scene();
        let mut guide = Guide::new(Task::Search, &sim);
        for _ in 0..50 {
            let input = guide.step(&sim, 0.1);
            sim.step(0.1, &input, &CFG);
        }
        let previous = guide.samples().to_vec();
        sim.return_to_clearing();
        assert_neutral(guide.step(&sim, 0.1));
        assert_eq!(guide.end(), Some(End::Unavailable));
        assert_eq!(guide.samples(), previous);
    }

    #[test]
    fn simulator_owns_landing_and_profile_changes() {
        let mut sim = scene();
        let mut guide = Guide::new(Task::Follow, &sim);
        sim.command(Command::Land, &CFG);
        assert_neutral(guide.step(&sim, 0.02));
        assert_eq!(guide.end(), Some(End::Unavailable));
        assert_eq!(sim.phase(), Phase::Landing);
        sim.hover_at_home();
        for profile in [SimProfile::WhoopAngle, SimProfile::WhoopAcro] {
            sim.set_profile(profile);
            let mut other = Guide::new(Task::Follow, &sim);
            assert_eq!(other.end(), Some(End::Unavailable));
            assert_neutral(other.step(&sim, 0.02));
        }
    }

    #[test]
    fn ten_thousand_seeded_interruptions_cannot_resume_or_rewrite_history() {
        let tasks = [Task::Follow, Task::Watch, Task::Search, Task::Orbit];
        let reasons = [End::Manual, End::Lost, End::Stopped, End::Unavailable];
        for seed in 1_u32..=10_000 {
            let mut state = seed;
            let mut next = || {
                state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                state as usize
            };
            let mut sim = Sim::new(&demo_snapshot());
            sim.hover_at_home();
            let mut guide = Guide::new(tasks[next() % tasks.len()], &sim);
            for _ in 0..1 + next() % 16 {
                let dt = (1 + next() % 130) as f64 / 1000.0;
                let input = guide.step(&sim, dt);
                sim.step(dt, &input, &CFG);
            }
            let why = reasons[(next() >> 12) % reasons.len()];
            let event = (next() >> 8) % 6;
            match event {
                0 => sim.set_profile(SimProfile::WhoopAcro),
                1 => {
                    sim.command(Command::GoHome, &CFG);
                }
                2 => {
                    assert_neutral(guide.step(&sim, f64::NAN));
                }
                _ => guide.finish(why),
            }
            assert_neutral(guide.step(&sim, 0.1));
            let end = if event < 3 { End::Unavailable } else { why };
            assert_eq!(guide.end(), Some(end), "seed {seed}");
            let elapsed = guide.elapsed();
            let trace = guide.samples().to_vec();
            sim.set_profile(SimProfile::Assisted);
            sim.hover_at_home();
            for dt in [0.0, 0.05, 0.3, f64::INFINITY] {
                guide.finish(reasons[next() % reasons.len()]);
                assert_neutral(guide.step(&sim, dt));
            }
            assert_eq!(guide.end(), Some(end), "seed {seed}");
            assert_eq!(guide.elapsed(), elapsed);
            assert_eq!(guide.samples(), trace);
        }
    }
}
