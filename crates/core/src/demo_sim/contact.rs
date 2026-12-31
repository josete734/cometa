//! Contact response is local to the game. Scoring observes individual touches,
//! independently of how long a sound or message remains on screen.

use super::{dot, quat_from_euler, quat_rot, Note, Phase, Sim, DRONE_R, G, SWEEP_M, WHOOP_R};
use crate::demo_world::{Hit, TreePart};

const WHOOP_CRASH_SPEED: f64 = 6.8;
/// How far under the centre of mass the guards take a knock (m).
const KNOCK_DROP: f64 = 0.03;
/// Turn per metre of arm and m/s of impulse: 1 m/s head-on gives about 105 °/s.
const KNOCK_GAIN: f64 = 60.0;
const KNOCK_MAX_DEG_S: f64 = 400.0;

/// Values sent to the synthesizer in the page.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Surface {
    Leaves = 1,
    Wood = 2,
    Floor = 3,
    Fabric = 4,
    Metal = 5,
}

impl Surface {
    fn indoor(room: crate::interiors::Interior, material: f64) -> Self {
        use crate::interiors::{
            Interior, BOOKS, BRASS, EMBER, IRON, LEAVES, LINEN, OAK, PIPE, RUG, SAGE, SHUTTER,
            SIENNA,
        };
        // Preserve the scored workshop, including its legacy material IDs.
        if room == Interior::Workshop {
            return Self::Wood;
        }
        match material {
            LEAVES => Self::Leaves,
            LINEN | RUG => Self::Fabric,
            SIENNA if room == Interior::Loft => Self::Fabric,
            OAK | BOOKS | SAGE => Self::Wood,
            IRON | BRASS | PIPE | SHUTTER | EMBER => Self::Metal,
            _ => Self::Floor,
        }
    }
}

#[derive(Clone, Default)]
pub(super) struct Contacts {
    count: u32,
    touch: Option<(f64, Surface)>,
    sound: Option<(f64, Surface, f64)>,
    crashed: bool,
}

impl Contacts {
    /// Merge successive physics samples against the same surface. A scrape
    /// lasts until separation, not a series of impacts at rotor frequency.
    fn touch(&mut self, now: f64, surface: Surface, speed: f64) -> bool {
        let fresh = self
            .touch
            .is_none_or(|(at, previous)| previous != surface || now - at > 0.12);
        self.touch = Some((now, surface));
        if fresh {
            self.count = self.count.saturating_add(1);
            self.strike(now, surface, speed);
        }
        fresh
    }

    fn strike(&mut self, now: f64, surface: Surface, speed: f64) {
        self.sound = Some((now, surface, (0.09 + speed * 0.16).min(1.0)));
    }

    fn impact(&self, now: f64) -> [f64; 2] {
        let Some((at, surface, energy)) = self.sound else {
            return [0.0; 2];
        };
        let age = now - at;
        if age >= 0.55 {
            return [0.0; 2];
        }
        [energy * (-age / 0.115).exp(), surface as u8 as f64]
    }
}

impl Sim {
    /// A loss of flight, cleared only by a recovery or a fresh attempt.
    pub fn crashed(&self) -> bool {
        self.contacts.crashed
    }

    pub fn contact_count(&self) -> u32 {
        self.contacts.count
    }

    pub fn in_contact(&self) -> bool {
        self.crashed()
            || self
                .contacts
                .touch
                .is_some_and(|(at, _)| self.time - at <= 0.12)
    }

    /// A short indication for the UI, never the timer of a manual exercise.
    pub fn collided_recently(&self) -> bool {
        self.crashed()
            || self
                .contacts
                .touch
                .is_some_and(|(at, _)| self.time - at < 0.75)
    }

    /// Motor load, airspeed and impact envelope in 0..1, then the material id.
    /// No source of recorded audio and no connection to a real aircraft.
    pub fn sound_state(&self) -> [f64; 4] {
        let [impact, material] = self.contacts.impact(self.time);
        if !self.airborne() {
            return [0.0, 0.0, impact, material];
        }
        let wind = self.wind();
        let air = (self.vel[0] - wind[0])
            .hypot(self.vel[1] - wind[1])
            .hypot(self.vel[2] - self.updraft());
        let load = if self.crashed() {
            0.
        } else if self.profile.is_whoop() {
            self.motors.load()
        } else {
            self.assisted_load
        };
        [load.clamp(0., 1.), (air / 14.).min(1.), impact, material]
    }

    /// Peak degrees the knock shakes the stabilised camera of the assisted drone.
    pub(super) fn jolt(&self) -> f64 {
        if self.profile.is_whoop() || !self.airborne() {
            return 0.0;
        }
        1.5 * self.contacts.impact(self.time)[0]
    }

    /// A knock below the centre of mass turns the whoop: `dv` is what the hit
    /// does to its velocity, taken at the edge of the hull facing the surface.
    fn knock_turn(&mut self, normal: [f64; 3], dv: [f64; 3], softness: f64) {
        let [w, x, y, z] = self.quat;
        let body = |v| quat_rot([w, -x, -y, -z], v);
        let n = body(normal);
        let dv = body(dv);
        let arm = [
            -n[0] * WHOOP_R,
            -n[1] * WHOOP_R,
            -n[2] * WHOOP_R - KNOCK_DROP,
        ];
        let turn = [
            arm[1] * dv[2] - arm[2] * dv[1],
            arm[2] * dv[0] - arm[0] * dv[2],
            arm[0] * dv[1] - arm[1] * dv[0],
        ]
        .map(|t| t * KNOCK_GAIN * softness);
        let total: f64 = turn.iter().map(|t| t.abs()).sum();
        let scale = (KNOCK_MAX_DEG_S.to_radians() / total.max(1e-9)).min(1.0);
        for (rate, t) in self.omega.iter_mut().zip(turn) {
            *rate += t * scale;
        }
    }

    /// Only the whoop has four individually modelled motors.
    pub fn shaft_hz(&self) -> Option<[f64; 4]> {
        self.profile.is_whoop().then(|| self.motors.shaft_hz())
    }

    /// Distance, closing speed and pan as heard by a listener looking in
    /// the launch direction. A soft centre avoids a left/right snap overhead.
    pub fn listener(&self) -> [f64; 3] {
        let [x, y, z] = self.pos;
        let delta = [x, y, z - 1.65];
        let distance = dot(delta, delta).sqrt();
        let (sin, cos) = if self.workshop {
            (0., 1.)
        } else {
            super::START_YAW.to_radians().sin_cos()
        };
        let closing = -dot(delta, self.vel) / distance.max(0.5);
        let pan = (cos * x - sin * y) / distance.hypot(2.);
        [distance, closing, pan]
    }

    /// Diffuse first return at the pad (delay in seconds, gain), plus the
    /// fraction of the direct path masked by terrain. This is purely acoustic.
    pub fn acoustics(&self) -> Option<[f64; 3]> {
        use crate::demo_world::Landscape;
        use std::sync::OnceLock;
        let site = self.world.landscape();
        if self.workshop || site == Landscape::Encinar {
            return None;
        }
        // The pad and field never move. Keep the delay stable as the source
        // moves so the echo doesn't chirp when a different cliff comes into view.
        static RETURNS: [OnceLock<[f64; 2]>; 3] = [const { OnceLock::new() }; 3];
        let &[seconds, gain] = RETURNS[site as usize - 1].get_or_init(|| {
            let (mut sum, mut metres) = (0., 0.);
            for i in 0..32 {
                let (e, n) = (std::f64::consts::TAU * f64::from(i) / 32.).sin_cos();
                // Look a few degrees up to avoid treating a level field as a wall.
                let Some(t) = self.world.landscape_ray([0., 0., 1.65], [e, n, 0.085]) else {
                    continue;
                };
                if t > 100. {
                    continue;
                }
                let normal = self.world.normal(t * e, t * n);
                let facing = (-e * normal[0] - n * normal[1]).max(0.);
                let weight = facing * (1. - t / 110.);
                sum += weight;
                metres += t * weight;
            }
            if sum > 0. {
                [2. * metres / (343. * sum), (sum / 32.).sqrt() * 0.22]
            } else {
                [0., 0.]
            }
        });
        // Only queried at audio publication rate. Sample every two metres
        // and soften the transition as the aircraft skims a ridge.
        let [x, y, z] = self.pos;
        let steps = (x.hypot(y) / 2.).ceil().min(512.) as usize;
        let mut mask: f64 = 0.;
        for i in 1..steps {
            let k = i as f64 / steps as f64;
            let gap = self.world.ground_h(k * x, k * y) - (1.65 + k * (z - 1.65));
            mask = mask.max((gap / 2.).min(1.));
            if mask == 1. {
                break;
            }
        }
        Some([seconds, gain, mask])
    }

    /// Radius used for both contact and the workshop floor plan.
    pub fn hull_radius(&self) -> f64 {
        if self.profile.is_whoop() {
            WHOOP_R
        } else {
            DRONE_R
        }
    }

    fn obstacle(&self) -> Option<(Hit, Surface)> {
        let radius = self.hull_radius();
        if self.workshop {
            return crate::demo_workshop::collide_in(self.interior.boxes(), self.pos, radius)
                .map(|(hit, material)| (hit, Surface::indoor(self.interior, material)));
        }
        self.world
            .tree_contact(self.pos, radius)
            .map(|(hit, part)| {
                let surface = match part {
                    TreePart::Foliage => Surface::Leaves,
                    TreePart::Trunk => Surface::Wood,
                };
                (hit, surface)
            })
    }

    /// Height at contact with a horizontal face, using the same clearance
    /// as the sphere solver. The floor is the zero mark of the altimeter.
    /// Query the geometry at the current XY, never a remembered tabletop.
    fn vertical_limits(&self, x: f64, y: f64) -> [f64; 2] {
        if !self.workshop {
            return [self.world.ground_h(x, y), f64::INFINITY];
        }
        let radius = self.hull_radius();
        let mut floor = 0.0_f64;
        let mut ceiling = f64::INFINITY;
        for b in &self.interior.boxes()[1..] {
            if x < b[0] || x > b[3] || y < b[1] || y > b[4] {
                continue;
            }
            if b[5] + radius <= self.pos[2] + 1e-8 {
                floor = floor.max(b[5] + radius);
            } else if b[2] - radius >= self.pos[2] - 1e-8 {
                ceiling = ceiling.min(b[2] - radius);
            }
        }
        [floor, ceiling]
    }

    pub(super) fn landing_surface(&self) -> f64 {
        self.vertical_limits(self.pos[0], self.pos[1])[0]
    }

    /// Distance from each guard to a firm surface below and above it.
    /// Over the edge of a bench the two sides can see different floors.
    pub(super) fn rotor_clearances(&self, agl: f64) -> [[f64; 2]; 4] {
        if !self.workshop && agl > 0.32 {
            return [[f64::INFINITY; 2]; 4];
        }
        let arm = 0.0286;
        [[arm, -arm], [arm, arm], [-arm, -arm], [-arm, arm]].map(|[dx, dy]| {
            let [x, y, z] = quat_rot(self.quat, [dx, dy, 0.]);
            let [below, above] = self.vertical_limits(self.pos[0] + x, self.pos[1] + y);
            let height = self.pos[2] + z;
            [(height - below).max(0.), (above - height).max(0.)]
        })
    }

    /// A sweep cannot skip a thin leg of a table, even when a frame is late.
    /// Carry the tangential part of the velocity through the remaining steps.
    pub(super) fn advance(&mut self, h: f64, notes: &mut Vec<Note>) {
        // On a firm support, the step's downward momentum is the normal
        // impulse available for friction. As the rotors unload the guards,
        // grip disappears continuously and is zero immediately on lift-off.
        if self.profile.is_whoop()
            && self.vel[2] < 0.
            && self.pos[2] <= self.landing_surface() + 1e-8
        {
            let grip = 0.5 * -self.vel[2];
            let speed = self.vel[0].hypot(self.vel[1]);
            let slip = 1. - grip / speed.max(grip);
            self.vel[0] *= slip;
            self.vel[1] *= slip;
        }
        let speed = dot(self.vel, self.vel).sqrt();
        let hops = (speed * h / SWEEP_M).ceil().max(1.0) as usize;
        let dt = h / hops as f64;
        for _ in 0..hops {
            for (p, v) in self.pos.iter_mut().zip(self.vel) {
                *p += v * dt;
            }
            let Some((hit, surface)) = self.obstacle() else {
                continue;
            };
            for (p, correction) in self.pos.iter_mut().zip(hit.push) {
                *p += correction;
            }
            let closing = -dot(self.vel, hit.normal);
            if closing <= 0.0 {
                continue;
            }
            let on_top = self.workshop
                && hit.normal[2] > 0.999
                && (self.pos[2] - self.landing_surface()).abs() < 1e-6;
            let tipped =
                on_top && self.profile.is_whoop() && quat_rot(self.quat, [0., 0., 1.])[2] < 0.4;
            if on_top && !tipped && closing <= 1.65 {
                // A gentle arrival or idling on a workbench is support,
                // not an impact at every gravity step after arming.
                if closing > 0.16 {
                    self.contacts.strike(self.time, surface, closing);
                }
                if matches!(self.phase, Phase::Landing | Phase::ForceLanding) {
                    self.touch_down(notes);
                    return;
                }
                self.vel[2] = 0.;
                let glide = (1. - dt * 7.).max(0.);
                self.vel[0] *= glide;
                self.vel[1] *= glide;
                self.rest_on_guards(dt);
                continue;
            }
            let soft = surface == Surface::Leaves;
            let fresh = self.contacts.touch(self.time, surface, closing);
            if fresh {
                notes.push(Note::warn(if self.workshop {
                    "Contacto con un obstáculo"
                } else {
                    "Contacto con un árbol"
                }));
            }
            // Only the component into the surface dictates the severity. A
            // fast pass grazing a trunk leaves plenty of control to recover.
            // A whoop landing on a tabletop takes what it takes on the floor.
            let limit = if on_top && self.profile.is_whoop() {
                WHOOP_CRASH_SPEED
            } else if self.workshop {
                3.2
            } else {
                4.2
            };
            if !soft && closing > limit {
                self.knock_down();
                return;
            }
            if on_top {
                if tipped {
                    self.knock_down();
                    self.settle(surface);
                    return;
                }
                if matches!(self.phase, Phase::Landing | Phase::ForceLanding) {
                    self.touch_down(notes);
                    return;
                }
            }
            if self.phase == Phase::TakingOff && hit.normal[2] < -0.5 {
                // Under a shelf the requested height is unreachable. Give
                // control back instead of pushing up against it forever.
                self.phase = Phase::Flying;
            }
            // Apply the impulse once. Repeating a fixed friction factor at
            // every 1 ms rotor step would turn even a gentle brush into a stop.
            let (slide, rebound) = if !fresh {
                (1.0 - 1.8 * dt, 0.0)
            } else if soft {
                (0.91, 0.02)
            } else if surface == Surface::Fabric {
                (0.58, 0.035)
            } else if surface == Surface::Metal {
                (0.84, 0.22)
            } else {
                (0.78, 0.18)
            };
            if fresh && self.profile.is_whoop() {
                // The push away, plus the friction that drags on the side that rubs.
                let dv = std::array::from_fn(|i| {
                    let tangent = self.vel[i] + closing * hit.normal[i];
                    closing * hit.normal[i] - (1.0 - slide) * tangent
                });
                self.knock_turn(hit.normal, dv, if soft { 0.5 } else { 1.0 });
            }
            for (v, n) in self.vel.iter_mut().zip(hit.normal) {
                let tangent = *v + closing * n;
                *v = tangent * slide + closing * rebound * n;
            }
        }
    }

    /// Normal landings make a small sound, but don't penalise the pilot.
    pub(super) fn meet_ground(&mut self, h: f64, notes: &mut Vec<Note>) {
        let floor = self.ground();
        if self.pos[2] > floor {
            return;
        }
        self.pos[2] = floor;
        let mut down = -self.vel[2];
        if !self.workshop && self.world.landscape() != crate::demo_world::Landscape::Encinar {
            // Water does not support a landing, even at idle thrust.
            if self.world.landscape().water(floor) {
                self.contacts.touch(self.time, Surface::Floor, down.max(0.));
                self.knock_down();
                self.settle(Surface::Floor);
                return;
            }
            // A level run into a cliff has zero vertical speed.
            down = down.max(-dot(self.vel, self.world.normal(self.pos[0], self.pos[1])));
        }
        let tipped =
            self.profile.is_whoop() && quat_rot(self.quat, [0., 0., 1.])[2] < 0.4 && down > 0.;
        if down > 1.65 || tipped {
            self.contacts.touch(self.time, Surface::Floor, down);
            // A light ducted quad can bounce from a low throttle cut.
            // A higher drop still ends the attempt.
            let crash_speed = if self.profile.is_whoop() {
                WHOOP_CRASH_SPEED
            } else {
                4.5
            };
            if tipped || down > crash_speed {
                self.knock_down();
                self.settle(Surface::Floor);
                return;
            }
        } else if down > 0.16 {
            self.contacts.strike(self.time, Surface::Floor, down);
        }
        if matches!(self.phase, Phase::Landing | Phase::ForceLanding) {
            self.touch_down(notes);
            return;
        }
        let glide = if self.profile.is_whoop() {
            (1. - h * 7.).max(0.)
        } else {
            0.
        };
        self.vel[0] *= glide;
        self.vel[1] *= glide;
        self.vel[2] = if down > 1.65 {
            down * 0.13
        } else {
            self.vel[2].max(0.0)
        };
        self.rest_on_guards(h);
    }

    /// Near level, a quad resting on its guards cannot bank freely. Model
    /// small deflections as damped springs. These effective stiffnesses are
    /// rough fits from quiet, low-power differential RPM and accelerometer
    /// changes. They are not measurements of frame or motor stiffness.
    pub(super) fn supported_rates(&mut self, h: f64, lift: f64) {
        let load = (1. - lift).max(0.);
        if load <= 0. || self.pitch.abs().max(self.roll.abs()) > 10. {
            return;
        }
        // The support can only push upwards. Limit its moment to the
        // normal load acting at one arm. No reaction once airborne.
        for (i, (angle, k)) in [(self.pitch, 3500.0_f64), (self.roll, 11500.)]
            .into_iter()
            .enumerate()
        {
            let rate = self.omega[i].to_degrees();
            let reaction = -k * angle - 2. * k.sqrt() * rate;
            let limit = load * super::motors::moment_per_g(i);
            self.omega[i] += (h * reaction.clamp(-limit, limit)).to_radians();
        }
    }

    /// Without the thrust to carry it, a whoop tips back onto its four guards.
    fn rest_on_guards(&mut self, dt: f64) {
        if !self.profile.is_whoop()
            || self.motors.lift() >= 1.0
            || quat_rot(self.quat, [0., 0., 1.])[2] <= 0.4
        {
            return;
        }
        // The receiver model already integrates the restoring moment
        // through its measured rates. Do not silently rotate it again.
        if self.profile == super::SimProfile::MeteorElrs
            && !self.workshop
            && self.pitch.abs().max(self.roll.abs()) <= 10.
        {
            return;
        }
        let keep = 1.0 - (dt / 0.15).min(1.0);
        self.pitch *= keep;
        self.roll *= keep;
        self.omega[0] *= keep;
        self.omega[1] *= keep;
        self.quat = quat_from_euler(self.yaw, self.pitch, self.roll);
    }

    fn knock_down(&mut self) {
        self.contacts.crashed = true;
        self.reset_meteor(false);
        self.vel = [0.0, 0.0, self.vel[2].min(0.0)];
        self.yaw_rate = 0.0;
        self.omega = [0.0; 3];
    }

    fn settle(&mut self, surface: Surface) {
        self.contacts.strike(self.time, surface, self.vel[2].abs());
        self.phase = Phase::Landed;
        self.vel = [0.0; 3];
    }

    /// No thrust or fresh input after a hard strike. The aircraft can come to
    /// rest on furniture as well as terrain. Do not count the fall as a second
    /// mistake, or let a command restart the motors while it is tumbling.
    pub(super) fn fall(&mut self, h: f64) {
        self.time += h;
        self.session_s += h;
        if !self.airborne() {
            return;
        }
        self.flight_s += h;
        self.roll += (73.0 - self.roll) * (h * 5.0).min(1.);
        self.pitch += (-32.0 - self.pitch) * (h * 3.0).min(1.);
        self.quat = quat_from_euler(self.yaw, self.pitch, self.roll);
        self.vel[2] = (self.vel[2] - G * h).max(-16.);
        let distance = -self.vel[2] * h;
        let hops = (distance / SWEEP_M).ceil().max(1.0) as usize;
        for _ in 0..hops {
            self.pos[2] -= distance / hops as f64;
            if let Some((hit, surface)) = self.obstacle() {
                for (p, correction) in self.pos.iter_mut().zip(hit.push) {
                    *p += correction;
                }
                if hit.normal[2] > 0.35 {
                    self.settle(surface);
                    break;
                }
            }
            let floor = self.ground();
            if self.pos[2] <= floor {
                self.pos[2] = floor;
                self.settle(Surface::Floor);
                break;
            }
        }
    }
}
