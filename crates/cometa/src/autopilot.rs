//! What a practice exercise can start from. Nothing here reaches a flight
//! driver: an exercise only ever moves the simulator.
use cometa_core::demo_guide::{orient, End, Guide, Orbit, Sample, SearchArea, Setup, Task, Vertex};
use cometa_core::demo_sim::{Pose, Sim, SimConfig, SimInput, GUST_MAX, START_YAW};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Observation {
    NeedsModel,
    Off,
    NoFrame,
    Waiting,
    Error,
    Live(usize),
}

#[derive(Clone, Copy)]
pub(crate) enum Source {
    Offline,
    // Only the application can establish this from an existing in-memory demo.
    Simulator,
    Connected {
        frame: bool,
        vision: Observation,
        position: bool,
    },
    Blocked(&'static str),
}

/// The exercise the pilot is preparing.
#[derive(Default)]
pub struct Autopilot {
    pub(crate) task: Task,
    pub(crate) area: SearchArea,
    pub(crate) orbit: Orbit,
    /// The manual exercise is chosen instead of a guided task.
    pub(crate) drill: bool,
    /// A shape being drawn. The area keeps its own until it is used.
    pub(crate) draft: Option<Draft>,
    pub(crate) last_drill: Option<u32>,
    /// The last dry run, and what it was run for.
    pub(crate) rehearsed: Option<(Key, Run)>,
    pub(crate) lab: Lab,
}

impl Autopilot {
    pub(crate) fn setup(&self) -> Setup {
        Setup {
            task: self.task,
            area: self.area,
            orbit: self.orbit,
        }
    }
}

/// Where the grid of the clearing falls in the scene, turned as the drone is.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Frame {
    origin: [f64; 2],
    /// Metres above the ground.
    height: f64,
    /// Radians, clockwise from north.
    pub(crate) heading: f64,
    home: [f64; 2],
}

impl Frame {
    pub(crate) fn new(pose: &Pose) -> Self {
        Self {
            origin: [pose.e, pose.n],
            height: pose.up - pose.ground,
            heading: (pose.yaw - START_YAW).to_radians(),
            home: pose.home,
        }
    }

    /// Scene metres of a point given relative to the start, as the drone faces.
    pub(crate) fn scene(&self, local: [f64; 2]) -> [f64; 2] {
        let [e, n] = orient(local, self.heading);
        [self.origin[0] + e, self.origin[1] + n]
    }

    /// `[lon, lat]` of a scene point, for the map.
    pub(crate) fn place(&self, [e, n]: [f64; 2]) -> [f64; 2] {
        let [lat, lon] = self.home;
        let metres = 111_320.;
        let round = |v: f64| (v * 1e7).round() / 1e7;
        [
            round(lon + e / (metres * lat.to_radians().cos())),
            round(lat + n / metres),
        ]
    }

    /// The other way round: a place of the map in the grid's own metres.
    pub(crate) fn local(&self, [lon, lat]: [f64; 2]) -> [f64; 2] {
        let metres = 111_320.;
        let east = (lon - self.home[1]) * metres * self.home[0].to_radians().cos();
        let north = (lat - self.home[0]) * metres;
        orient(
            [east - self.origin[0], north - self.origin[1]],
            -self.heading,
        )
    }

    /// The same place to the eye: half a metre, a metre up and a degree.
    pub(crate) fn like(&self, other: &Self) -> bool {
        let key = |frame: &Self| {
            [
                (frame.origin[0] * 2.).round(),
                (frame.origin[1] * 2.).round(),
                frame.height.round(),
                frame.heading.to_degrees().round(),
            ]
        };
        key(self) == key(other)
    }
}

/// Everything a dry run depends on. Any difference makes the last one stale.
pub(crate) type Key = (
    Setup,
    Pose,
    [bool; 2],
    SimConfig,
    (f64, Option<f64>),
    cometa_core::demo_world::Landscape,
);

pub(crate) fn key(setup: Setup, sim: &Sim, cfg: SimConfig) -> Key {
    (
        setup,
        sim.pose(),
        [sim.wind_enabled(), sim.sport],
        cfg,
        sim.battery_state(),
        sim.world().landscape(),
    )
}

/// Extra wind for a while. Nobody tells the controller: it has to find it out.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Gust {
    pub(crate) from: u16,
    pub(crate) lasts: u16,
    /// m/s on top of the wind of the scene.
    pub(crate) speed: u16,
}

/// For a while, every command arrives this late.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Delay {
    pub(crate) from: u16,
    pub(crate) lasts: u16,
    pub(crate) late: u16,
}

/// The reference is gone. It has no length: finding it again does not resume
/// an exercise that is over.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Loss {
    pub(crate) from: u16,
}

/// What goes wrong in a dry run, in milliseconds of its own clock.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Incidents {
    pub(crate) gust: Option<Gust>,
    pub(crate) delay: Option<Delay>,
    pub(crate) loss: Option<Loss>,
}

impl Incidents {
    /// Least, most and step of each figure: the page draws its rulers with them.
    pub(crate) const FROM: [u16; 3] = [0, 44_000, 500];
    pub(crate) const LASTS: [u16; 3] = [500, 45_000, 500];
    pub(crate) const SPEED: [u16; 3] = [1, GUST_MAX as u16, 1];
    pub(crate) const LATE: [u16; 3] = [50, 1000, 50];
    /// Lost before the first second there would be nothing to see.
    pub(crate) const LOSS: [u16; 3] = [1000, 44_000, 500];
    /// What each one is when the pilot has not touched it.
    pub(crate) const USUAL: Self = Self {
        gust: Some(Gust {
            from: 8000,
            lasts: 4000,
            speed: 6,
        }),
        delay: Some(Delay {
            from: 8000,
            lasts: 4000,
            late: 400,
        }),
        loss: Some(Loss { from: 12_000 }),
    };

    /// Whether the page may ask for this. Only the walker of «Sígueme» can be lost.
    pub(crate) fn fits(&self, task: Task) -> bool {
        let on = |value: u16, [least, most, step]: [u16; 3]| {
            (least..=most).contains(&value) && (value - least).is_multiple_of(step)
        };
        self.gust.is_none_or(|g| {
            on(g.from, Self::FROM) && on(g.lasts, Self::LASTS) && on(g.speed, Self::SPEED)
        }) && self.delay.is_none_or(|d| {
            on(d.from, Self::FROM) && on(d.lasts, Self::LASTS) && on(d.late, Self::LATE)
        }) && self
            .loss
            .is_none_or(|l| task == Task::Follow && on(l.from, Self::LOSS))
    }
}

/// The incident laboratory: what was last tried and what was put aside. It is
/// forgotten when the app closes.
#[derive(Default)]
pub(crate) struct Lab {
    pub(crate) test: Option<Incidents>,
    pub(crate) reference: Incidents,
    pub(crate) saved: Vec<Incidents>,
    /// The last trial: where it started from, what went wrong in the reference and
    /// in the test, and how they went.
    pub(crate) last: Option<(Key, [Incidents; 2], [Vec<Sample>; 2])>,
}

/// A dry run in which things go wrong.
pub(crate) struct Trial {
    pub(crate) guide: Guide,
    /// Milliseconds under guidance: an incident later than this never was.
    pub(crate) flown: u32,
    /// It ended against something.
    pub(crate) hit: bool,
    pub(crate) coast: Option<Coast>,
}

/// From the loss of the reference on, with the sticks let go.
pub(crate) struct Coast {
    /// Seconds, east and north.
    pub(crate) path: Vec<[f64; 3]>,
    pub(crate) stopped: bool,
    /// It ended against something.
    pub(crate) hit: bool,
}

/// The clock of a dry run and the link its commands go through.
struct Link {
    incidents: Incidents,
    sent: Vec<SimInput>,
}

impl Link {
    fn new(incidents: Incidents) -> Self {
        Self {
            incidents,
            sent: Vec::new(),
        }
    }

    /// Milliseconds flown.
    fn clock(&self) -> u32 {
        self.sent.len() as u32 * u32::from(Run::STEP_MS)
    }

    /// One step of the simulator with whatever is going wrong by now. Says how
    /// many of the commands had arrived: it obeys the last of them.
    fn step(&mut self, sim: &mut Sim, input: SimInput, cfg: &SimConfig) -> usize {
        let now = self.clock();
        let blowing = |g: &Gust| within(g.from, g.lasts, now);
        let gust = self.incidents.gust.filter(blowing);
        sim.set_gust(gust.map_or(0., |g| f64::from(g.speed)));
        sim.wake(&input);
        self.sent.push(input);
        let arrived = self.arrived(now);
        let last = arrived.checked_sub(1).map(|i| self.sent[i]);
        sim.step(Run::STEP, &last.unwrap_or_else(SimInput::neutral), cfg);
        arrived
    }

    /// While they come late the drone goes on with the last one it had. Once
    /// they do not the newest wins: those still on their way are never obeyed.
    fn arrived(&self, now: u32) -> usize {
        let sent = self.sent.len();
        match self.incidents.delay {
            Some(d) if within(d.from, d.lasts, now) => sent
                .saturating_sub(usize::from(d.late / Run::STEP_MS))
                .max(usize::from(d.from / Run::STEP_MS)),
            _ => sent,
        }
    }
}

fn within(from: u16, lasts: u16, now: u32) -> bool {
    let from = u32::from(from);
    (from..from + u32::from(lasts)).contains(&now)
}

/// What a manoeuvre would do if it started now: the simulator, run ahead.
#[derive(Clone)]
pub(crate) struct Run {
    pub(crate) path: Vec<[f64; 2]>,
    pub(crate) reference: Vec<[f64; 2]>,
    pub(crate) seconds: f64,
    /// The highest the drone gets above the ground.
    pub(crate) height: f64,
    pub(crate) end: Option<End>,
    pub(crate) battery_landing: bool,
    pub(crate) passes: Option<(usize, usize)>,
}

impl Run {
    const STEP_MS: u16 = 10;
    const STEP: f64 = Self::STEP_MS as f64 / 1000.;
    /// A drone still drifting this long after the sticks are let go is not braking.
    const COAST_S: f64 = 6.;
    /// Slower than 0.2 m/s for this long it has stopped: its speed may just be going
    /// through zero as a gust ends.
    const STILL: usize = 50;

    /// Flies the whole manoeuvre on a copy of the simulator, in the steps the
    /// app takes: from the same start it is the flight that follows.
    pub(crate) fn simulate(setup: Setup, mut sim: Sim, cfg: &SimConfig) -> Guide {
        Self::fly(setup, &mut sim, cfg, &mut Link::new(Incidents::default()))
    }

    /// Delay only the response of a disposable simulator copy. The guide still
    /// sees the current pose, wind and target, and time advances as usual.
    pub(crate) fn delayed(setup: Setup, mut sim: Sim, cfg: &SimConfig, ticks: u8) -> (u16, Guide) {
        let late = u16::from(ticks) * Self::STEP_MS;
        let mut link = Link::new(Incidents {
            delay: Some(Delay {
                from: 0,
                lasts: u16::MAX,
                late,
            }),
            ..Incidents::default()
        });
        (late, Self::fly(setup, &mut sim, cfg, &mut link))
    }

    /// The same flight with things going wrong, on a disposable copy too. The
    /// guide sees where the drone ends up, never why.
    pub(crate) fn upset(setup: Setup, mut sim: Sim, cfg: &SimConfig, what: Incidents) -> Trial {
        let mut link = Link::new(what);
        let guide = Self::fly(setup, &mut sim, cfg, &mut link);
        let flown = link.clock();
        let hit = guide.end() == Some(End::Unavailable) && sim.in_contact();
        let coast = (guide.end() == Some(End::Lost))
            .then(|| Self::let_go(&mut sim, cfg, &mut link, guide.elapsed()));
        Trial {
            guide,
            hit,
            flown,
            coast,
        }
    }

    fn fly(setup: Setup, sim: &mut Sim, cfg: &SimConfig, link: &mut Link) -> Guide {
        let mut guide = Guide::with(setup, sim);
        while guide.end().is_none() {
            let input = guide.step(sim, Self::STEP);
            if guide.end().is_some() {
                break;
            }
            link.step(sim, input, cfg);
            // The last pose first: any other end on this same step keeps its cause.
            guide.after_step(sim);
            if link
                .incidents
                .loss
                .is_some_and(|l| link.clock() >= l.from.into())
            {
                guide.finish(End::Lost);
            }
        }
        guide
    }

    /// Nobody flies it any more. What was already on its way still arrives, and
    /// then the drone brakes by itself.
    fn let_go(sim: &mut Sim, cfg: &SimConfig, link: &mut Link, from: f64) -> Coast {
        let guided = link.sent.len();
        let p = sim.pose();
        let mut path = vec![[from, p.e, p.n]];
        let (mut still, mut hit) = (0, false);
        for tick in 1..=(Self::COAST_S / Self::STEP) as u32 {
            let [_, e, n] = path[path.len() - 1];
            let arrived = link.step(sim, SimInput::neutral(), cfg);
            let p = sim.pose();
            path.push([from + f64::from(tick) * Self::STEP, p.e, p.n]);
            hit = sim.in_contact();
            let slow = (p.e - e).hypot(p.n - n) < 0.2 * Self::STEP;
            still = if arrived > guided && slow {
                still + 1
            } else {
                0
            };
            if hit || still == Self::STILL {
                break;
            }
        }
        let stopped = still == Self::STILL && !hit;
        // It had stopped when it first was that slow.
        let end = path.len() - if stopped { Self::STILL } else { 1 };
        let kept = (0..=end).filter(|i| i % 10 == 0 || *i == end);
        Coast {
            path: kept.map(|i| path[i]).collect(),
            stopped,
            hit,
        }
    }

    pub(crate) fn new(setup: Setup, mut sim: Sim, cfg: &SimConfig) -> Self {
        let guide = Self::fly(setup, &mut sim, cfg, &mut Link::new(Incidents::default()));
        let samples = guide.samples();
        Self {
            path: samples.iter().map(|s| s.drone).collect(),
            reference: samples.iter().map(|s| s.target).collect(),
            seconds: guide.elapsed(),
            height: samples.iter().map(|s| s.height).fold(0., f64::max),
            end: guide.end(),
            battery_landing: guide.end() == Some(End::Unavailable) && sim.battery_landing(),
            passes: guide.coverage(),
        }
    }
}

/// Why the last touch on the grid did nothing.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Refused {
    Outside,
    Taken(usize),
    Full,
}

/// A polygon being drawn on the grid of the clearing. Mouse, keys and gamepad
/// all end here.
pub(crate) struct Draft {
    pub(crate) points: Vec<Vertex>,
    pub(crate) cursor: Vertex,
    pub(crate) refused: Option<Refused>,
}

impl Draft {
    pub(crate) fn new(area: SearchArea) -> Self {
        Self {
            points: area.vertices().map(<[_]>::to_vec).unwrap_or_default(),
            cursor: [4, 10],
            refused: None,
        }
    }

    /// The crossing point of the grid closest to a place in the clearing.
    fn snap([x, y]: [f64; 2]) -> Option<Vertex> {
        let [wide, deep] = SearchArea::GRID.map(f64::from);
        let (x, y) = (x + 4.5, y - 0.5);
        // A finger that misses the edge by a metre still means the edge.
        ((-1. ..=wide + 1.).contains(&x) && (-1. ..=deep + 1.).contains(&y)).then(|| {
            [
                x.round().clamp(0., wide) as u8,
                y.round().clamp(0., deep) as u8,
            ]
        })
    }

    pub(crate) fn tap(&mut self, local: [f64; 2]) {
        match Self::snap(local) {
            Some(vertex) => {
                self.cursor = vertex;
                self.add();
            }
            None => self.refused = Some(Refused::Outside),
        }
    }

    pub(crate) fn add(&mut self) {
        self.refused = if let Some(at) = self.points.iter().position(|&p| p == self.cursor) {
            Some(Refused::Taken(at))
        } else if self.points.len() == SearchArea::MAX_VERTICES {
            Some(Refused::Full)
        } else {
            self.points.push(self.cursor);
            None
        };
    }

    pub(crate) fn drag(&mut self, at: usize, local: [f64; 2]) {
        let moved = Self::snap(local);
        match (moved, self.points.get_mut(at)) {
            (Some(vertex), Some(point)) => {
                *point = vertex;
                self.cursor = vertex;
                self.refused = None;
            }
            _ => self.refused = Some(Refused::Outside),
        }
    }

    pub(crate) fn step(&mut self, dx: i32, dy: i32) {
        let along =
            |at: u8, by: i32, most: u8| by.saturating_add(at.into()).clamp(0, most.into()) as u8;
        self.cursor = [
            along(self.cursor[0], dx, SearchArea::GRID[0]),
            along(self.cursor[1], dy, SearchArea::GRID[1]),
        ];
        self.refused = None;
    }

    pub(crate) fn undo(&mut self) {
        self.points.pop();
        self.refused = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cometa_core::demo_sim::Sim;

    fn frame(heading: f64) -> Frame {
        let mut pose = Sim::new(&cometa_core::demo::demo_snapshot()).pose();
        pose.yaw = START_YAW + heading.to_degrees();
        Frame::new(&pose)
    }

    #[test]
    fn the_same_touches_draw_the_same_area_at_any_heading() {
        for heading in [0., std::f64::consts::FRAC_PI_2, -0.77] {
            let frame = frame(heading);
            let mut draft = Draft::new(SearchArea::FULL);
            for vertex in [[0, 0], [9, 0], [9, 8], [0, 8]] {
                let place = frame.place(frame.scene(SearchArea::local(vertex)));
                draft.tap(frame.local(place));
            }
            assert_eq!(draft.points, [[0, 0], [9, 0], [9, 8], [0, 8]]);
            assert_eq!(
                SearchArea::polygon(&draft.points).unwrap().square_metres(),
                72.
            );
        }
    }

    #[test]
    fn keys_stay_in_the_grid_and_refusals_say_why() {
        let mut draft = Draft::new(SearchArea::FULL);
        assert!(draft.points.is_empty() && draft.cursor == [4, 10]);
        draft.step(-20, i32::MAX);
        assert_eq!(draft.cursor, [0, 20]);
        draft.add();
        draft.add();
        assert_eq!(draft.refused, Some(Refused::Taken(0)));
        draft.tap([20., 3.]);
        assert_eq!(draft.refused, Some(Refused::Outside));
        for x in 1..8 {
            draft.tap(SearchArea::local([x, 1]));
        }
        assert_eq!(draft.points.len(), SearchArea::MAX_VERTICES);
        draft.tap(SearchArea::local([9, 9]));
        assert_eq!(draft.refused, Some(Refused::Full));
        draft.undo();
        assert_eq!((draft.points.len(), draft.refused), (7, None));
        draft.drag(0, SearchArea::local([2, 6]));
        assert_eq!(draft.points[0], [2, 6]);
    }

    #[test]
    fn the_dry_run_says_whether_the_whole_area_can_be_searched() {
        let start = Sim::new(&cometa_core::demo::demo_snapshot());
        let cfg = SimConfig {
            gain: 1.,
            batt_land_soc: 10,
            geofence_alt_m: 120.,
            geofence_dist_m: 500.,
            geofence_land: false,
        };
        let setup = |task| Setup {
            task,
            ..Setup::default()
        };
        let run = Run::new(setup(Task::Search), start.clone(), &cfg);
        assert_eq!((run.end, run.passes), (Some(End::Complete), Some((5, 5))));
        assert!(run.seconds > 10. && run.seconds < 45. && run.height > 9.);
        let follow = Run::new(setup(Task::Follow), start, &cfg);
        assert_eq!(follow.end, Some(End::Complete));
    }

    #[test]
    fn a_late_link_holds_the_last_command_and_then_the_newest_wins() {
        let delay = |from, lasts, late| Incidents {
            delay: Some(Delay { from, lasts, late }),
            ..Incidents::default()
        };
        // How many commands have arrived as each one is sent.
        let arrived = |what| {
            let mut link = Link::new(what);
            let one = |_| {
                let now = link.clock();
                link.sent.push(SimInput::neutral());
                link.arrived(now)
            };
            Vec::from_iter((0..10).map(one))
        };
        assert_eq!(
            arrived(Incidents::default()),
            [1, 2, 3, 4, 5, 6, 7, 8, 9, 10]
        );
        assert_eq!(arrived(delay(30, 40, 20)), [1, 2, 3, 3, 3, 4, 5, 8, 9, 10]);
        // From the start there is none to go on with.
        assert_eq!(arrived(delay(0, 50, 30)), [0, 0, 0, 1, 2, 6, 7, 8, 9, 10]);
        // Shorter than the delay itself: none of its commands is ever obeyed.
        assert_eq!(arrived(delay(20, 30, 90)), [1, 2, 2, 2, 2, 6, 7, 8, 9, 10]);
    }

    /// The simulator waits for a first command. In a copy where it comes late the
    /// breeze and the gust still have to be those of the other one.
    #[test]
    fn a_delay_from_the_start_does_not_hold_back_the_clock() {
        let start = Sim::new(&cometa_core::demo::demo_snapshot());
        let cfg = SimConfig {
            gain: 1.,
            batt_land_soc: 10,
            geofence_alt_m: 120.,
            geofence_dist_m: 500.,
            geofence_land: false,
        };
        let mut copies = [None, Some(150), Some(1000)].map(|late| {
            let delay = late.map(|late| Delay {
                from: 0,
                lasts: 45_000,
                late,
            });
            let link = Link::new(Incidents {
                delay,
                ..Incidents::default()
            });
            (start.clone(), link)
        });
        // Two steps of nothing first: nobody has started the clock yet.
        for tick in 1..=150 {
            let mut input = SimInput::neutral();
            input.pitch = if tick > 2 { 0.4 } else { 0. };
            let times = copies.each_mut().map(|(sim, link)| {
                link.step(sim, input, &cfg);
                sim.pose().time - start.pose().time
            });
            assert_eq!(times, [times[0]; 3], "step {tick}");
            assert_eq!(times[0] > 0., tick > 2, "step {tick}");
        }
        let [soon, late, later] = copies.map(|(sim, _)| {
            let (a, b) = (start.pose(), sim.pose());
            (b.e - a.e).hypot(b.n - a.n)
        });
        assert!(
            soon > late + 0.1 && late > later + 0.1,
            "{soon} {late} {later}"
        );
    }
}
