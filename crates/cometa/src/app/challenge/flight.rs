//! Geometry and scoring for an entirely manual flight. Only the simulator's
//! pose is observed. No commands, flight controller, pixels or wall clock.
use super::{Course, Point, Trial};
use cometa_core::{
    demo_guide::{preview, Task},
    demo_sim::{Pose, View},
    demo_world::{World, HEROES},
};
use std::f64::consts::{PI, TAU};
use std::sync::OnceLock;

pub(super) const OAK: Point = [HEROES[0].0, HEROES[0].1];
pub(super) const OUT: Point = [-1.6, 8.];
pub(super) const HOME: Point = [0., 0.];
pub(super) const PAD: f64 = 1.85;
pub(super) const WALK_S: f64 = 24.;

pub(super) fn distance(a: Point, b: Point) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

fn wrap(angle: f64) -> f64 {
    (angle + PI).rem_euclid(TAU) - PI
}

/// Same path and gait as the guided walk, sampled a second apart. Only the
/// walker uses it. The player has to work out where to fly.
pub(super) fn walker(t: f64) -> [f64; 4] {
    static PATH: OnceLock<Vec<Point>> = OnceLock::new();
    let path = PATH.get_or_init(|| preview(Task::Follow));
    let t = t.clamp(0., WALK_S);
    let at = (t as usize).min(path.len() - 2);
    let [e, n] = path[at];
    let [de, dn] = [path[at + 1][0] - e, path[at + 1][1] - n];
    let part = t - at as f64;
    let steps = t / 1.12;
    [
        e + part * de,
        n + part * dn,
        de.atan2(dn),
        if t < WALK_S { steps } else { steps.round() },
    ]
}

/// Ray to the subject. Check trunks and crown ellipsoids analytically, including
/// the target tree's own crown. Its trunk is the subject, not an obstruction.
fn clear(from: [f64; 3], to: [f64; 3], tree: bool) -> bool {
    let world = World::bundled();
    let [dx, dy, dz] = std::array::from_fn(|i| to[i] - from[i]);
    let length = dx.hypot(dy);
    if length > 80. {
        return false;
    }
    let count = length.ceil() as usize;
    for i in 1..count {
        let t = i as f64 / count as f64;
        if world.ground_h(from[0] + dx * t, from[1] + dy * t) > from[2] + dz * t {
            return false;
        }
    }
    let [e, n, z] = from;
    for item in world.trees_near(e + dx * 0.5, n + dy * 0.5, length * 0.5) {
        let (x, y) = (e - item.e, n - item.n);
        let nearest = (-(x * dx + y * dy) / length.powi(2).max(1e-8)).clamp(0., 1.);
        let near = (x + dx * nearest).hypot(y + dy * nearest);
        if near > item.crown_r {
            continue;
        }
        let (cz, rz) = item.crown();
        let top = item.base + cz;
        if !(tree && item.hero == 1)
            && near < item.trunk_r()
            && (item.base..=top).contains(&(z + dz * nearest))
        {
            return false;
        }
        let ratio = item.crown_r / rz;
        let (a, b) = ((z - top) * ratio, dz * ratio);
        let along =
            (-(x * dx + y * dy + a * b) / (dx * dx + dy * dy + b * b).max(1e-8)).clamp(0., 1.);
        if (x + dx * along).hypot(y + dy * along).hypot(a + b * along) < item.crown_r {
            return false;
        }
    }
    true
}

#[derive(Clone, Copy)]
pub(super) struct Sight {
    /// East, north and up, in metres.
    pub spot: [f64; 3],
    pub screen: Option<Point>,
    pub depth: f64,
    pub distance: f64,
    pub centered: bool,
    pub visible: bool,
    pub turn: f64,
    pub pitch: f64,
}

impl Sight {
    /// Codes shared with the debrief. A valid camera angle alone is not
    /// enough to fly a useful pass at the requested distance and height.
    fn issue(&self, agl: f64, follow: bool, contact: bool) -> Option<Issue> {
        let limits = if follow { 4.0..=12. } else { 6.0..=10. };
        if contact {
            Some(Issue::Contact)
        } else if self.screen.is_some() && !self.visible {
            Some(Issue::Hidden)
        } else if !self.centered {
            Some(Issue::Framing)
        } else if !(0.5..=7.).contains(&agl) {
            Some(Issue::Height)
        } else if !limits.contains(&self.distance) {
            Some(Issue::Distance)
        } else {
            None
        }
    }

    /// Aspect ratio of both simulator cameras. The UI places the overlay
    /// inside the same video rectangle, including any crop or letterbox.
    pub fn new(p: &Pose, at: Point, height: f64, tree: bool) -> Self {
        let view = View::new(p);
        let [e, n] = at;
        let to = [e, n, World::bundled().ground_h(e, n) + height];
        let dir: [f64; 3] = std::array::from_fn(|i| to[i] - view.pos[i]);
        let along = |axis: [f64; 3]| dir[0] * axis[0] + dir[1] * axis[1] + dir[2] * axis[2];
        let depth = along(view.f);
        let tan = p.hfov_tan();
        let right = along(view.r);
        let up = along(view.u);
        let screen = (depth > 0.1)
            .then(|| {
                [
                    0.5 + 0.5 * right / (depth * tan),
                    0.5 - 8. / 9. * up / (depth * tan),
                ]
            })
            .filter(|xy| xy.iter().all(|v| (0.0..=1.0).contains(v)));
        let visible = screen.is_some() && clear(view.pos, to, tree);
        Self {
            spot: to,
            depth,
            distance: distance([p.e, p.n], at),
            centered: visible
                && screen.is_some_and(|xy| xy.iter().all(|v| (0.3..=0.7).contains(v))),
            screen,
            visible,
            turn: right.atan2(depth),
            pitch: up.atan2(depth.hypot(right)),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub(super) enum Issue {
    Framing = 0,
    Contact = 1,
    Distance = 2,
    Height = 3,
    Hidden = 4,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Phase {
    Approach,
    Orbit,
    Follow,
    Outbound,
    Home,
}

#[derive(Clone, Copy, Default)]
struct Orbit {
    /// Bearing at the last accepted frontier and the ordered, signed sweep.
    frontier: f64,
    net: f64,
    previous: f64,
    gap: bool,
    /// Widest sweep reached: only arc beyond it can raise the score.
    peak: f64,
}

impl Orbit {
    fn new(angle: f64) -> Self {
        Self {
            frontier: angle,
            previous: angle,
            ..Self::default()
        }
    }

    /// The frontier freezes while the subject is lost. Re-enter the same
    /// sector before progressing. Never join two distant points through the
    /// trunk, or count turning the camera as turning around the tree.
    fn advance(&mut self, angle: f64, valid: bool) -> f64 {
        let step = wrap(angle - self.previous);
        self.previous = angle;
        if !valid || step.abs() > 0.35 {
            self.gap = true;
        } else {
            let delta = wrap(angle - self.frontier);
            // After a gap, the last accepted bearing must lie *inside* the
            // current step. Simply reappearing a few degrees ahead and moving
            // on would let many small skips masquerade as one clean orbit.
            if !self.gap
                || delta.abs() < 1e-9
                || (step * delta >= 0. && delta.abs() <= step.abs() + 1e-9)
            {
                self.net += delta;
                self.frontier = angle;
                self.gap = false;
            }
        }
        let reached = self.net.abs();
        let fresh = (reached - self.peak).max(0.);
        self.peak = self.peak.max(reached);
        // Going over good arc again neither counts nor costs. Off frame does.
        if valid {
            fresh
        } else {
            step.abs().min(0.35)
        }
    }
}

/// A snapshot of the objective can be resumed with a matching copy of the
/// simulator for a section rehearsal. Scores from such runs never compete.
#[derive(Clone, Copy)]
pub(super) struct Progress {
    pub phase: Phase,
    pub time: f64,
    pub walking: f64,
    pub levels: u8,
    pub issue: Option<Issue>,
    pub contacts: u32,
    pub assisted: bool,
    orbit: Orbit,
    good: f64,
    observed: f64,
    max_walk: f64,
}

impl Progress {
    pub fn new(course: Course) -> Self {
        Self {
            phase: match course {
                Course::Oak => Phase::Approach,
                Course::Walk => Phase::Follow,
                Course::Pad => Phase::Outbound,
            },
            time: 0.,
            walking: 0.,
            levels: 0,
            issue: None,
            contacts: 0,
            assisted: false,
            orbit: Orbit::default(),
            good: 0.,
            observed: 0.,
            max_walk: 0.,
        }
    }

    /// Resume the actual bearing, target, phase and simulation clock. Only
    /// movements since this checkpoint count in the new practice debrief.
    pub fn rehearsal(mut self) -> Self {
        self.contacts = 0;
        self.observed = 0.;
        self.good = 0.;
        self.max_walk = 0.;
        self.issue = None;
        self
    }

    pub fn target(&self) -> (Point, f64) {
        match self.phase {
            Phase::Approach | Phase::Orbit => (OAK, 1.5),
            Phase::Follow => {
                let [e, n, ..] = walker(self.walking);
                ([e, n], 1.1)
            }
            Phase::Outbound => (OUT, 1.),
            Phase::Home => (HOME, 0.03),
        }
    }

    pub fn sight(&self, p: &Pose) -> Sight {
        let (at, height) = self.target();
        Sight::new(
            p,
            at,
            height,
            matches!(self.phase, Phase::Approach | Phase::Orbit),
        )
    }

    pub fn frame_percent(&self) -> Option<u32> {
        // A displayed 65% must never conceal a failing 64.6% walk.
        (self.observed > 1e-6).then(|| (self.good / self.observed * 100. + 1e-6).floor() as u32)
    }

    pub fn followed(&self) -> bool {
        // A section that begins on the journey home only rehearses landing.
        self.phase == Phase::Home
            && self.walking >= WALK_S
            && (self.observed == 0.
                || (self.good + 1e-6 >= 0.65 * self.observed && self.max_walk >= 8.))
    }

    pub fn degrees(&self) -> f64 {
        self.orbit.net.abs().to_degrees()
    }

    pub fn gap(&self) -> bool {
        self.phase == Phase::Orbit && self.orbit.gap
    }

    /// Local left/right movement needed to rejoin the unfinished arc.
    pub fn recover_right(&self, p: &Pose) -> bool {
        let [e, n] = OAK;
        // Same radius: adjusting the distance to the tree must not reverse
        // the cue when the camera is angled slightly off centre.
        let radius = distance(OAK, [p.e, p.n]);
        let target = [
            e + radius * self.orbit.frontier.sin(),
            n + radius * self.orbit.frontier.cos(),
        ];
        let (s, c) = p.yaw.to_radians().sin_cos();
        (target[0] - p.e) * c - (target[1] - p.n) * s > 0.
    }

    fn observe(&mut self, increment: f64, issue: Option<Issue>) {
        self.observed += increment;
        if issue.is_none() {
            self.good += increment;
        }
        self.issue = issue;
    }

    /// Cancelling a descent must not complete the unseen length of an arc.
    /// The walker does not wait either: a descent in mid-air is time off frame.
    pub fn interrupt(&mut self, p: &Pose, dt: f64, airborne: bool) {
        self.time += dt;
        self.issue = None;
        if self.phase == Phase::Follow && airborne {
            let step = dt.min(WALK_S - self.walking);
            self.walking += step;
            self.observed += step;
            // Time off frame, so the debrief marks it too.
            self.issue = Some(Issue::Framing);
            self.arrive();
        }
        if self.phase == Phase::Orbit {
            self.orbit.gap = true;
            self.orbit.previous = (p.e - OAK[0]).atan2(p.n - OAK[1]);
        }
    }

    fn arrive(&mut self) {
        self.levels = (self.walking / 8.).floor() as u8;
        if self.walking >= WALK_S - 1e-9 {
            // Keep the last sample's issue for this tick. Dropping
            // it here would silently erase a loss at the finish.
            self.walking = WALK_S;
            self.phase = Phase::Home;
        }
    }

    pub fn update(&mut self, trial: Trial, p: &Pose, dt: f64, contact: bool) {
        let here = [p.e, p.n];
        self.time += dt;
        let high = p.up - p.ground;
        self.issue = None;
        match self.phase {
            Phase::Approach | Phase::Orbit => {
                let sight = self.sight(p);
                let angle = (p.e - OAK[0]).atan2(p.n - OAK[1]);
                let issue = sight.issue(high, false, contact);
                let valid = issue.is_none();
                if self.phase == Phase::Approach {
                    if valid {
                        self.phase = Phase::Orbit;
                        self.orbit = Orbit::new(angle);
                    }
                    return;
                }
                let angle_flown = self.orbit.advance(angle, valid);
                // Weight by new arc flown. Waiting still never raises a score.
                self.observe(angle_flown, issue);
                let goal = if trial.quarter { 90. } else { 350. };
                self.levels = (self.degrees() / 90.).floor().min(3.) as u8;
                if valid && !self.orbit.gap && self.degrees() + 1e-6 >= goal {
                    self.levels = if trial.quarter { 1 } else { 4 };
                    self.phase = Phase::Home;
                }
            }
            Phase::Follow => {
                let step = dt.min(WALK_S - self.walking);
                self.walking += step;
                let sight = self.sight(p);
                self.observe(step, sight.issue(high, true, contact));
                self.max_walk = self.max_walk.max(distance(here, HOME));
                self.arrive();
            }
            Phase::Outbound => {
                if !contact && (0.5..=7.).contains(&high) && distance(here, OUT) <= 1.5 {
                    self.phase = Phase::Home;
                }
            }
            Phase::Home => {}
        }
    }
}
