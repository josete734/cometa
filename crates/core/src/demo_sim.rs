//! Demo flight simulator: the demo drone flies with the pilot's own sticks.
//!
//! GPS-mode physics with inertia, wind and battery drain, the safety rules of the Neo
//! engine (battery landing, geofence, RTH, 120 m ceiling) and an FPV camera over IGN's
//! aerial photo (`demo_ortho`), painted on its own thread into the same `frame_slot` a
//! real decoder fills. Away from the photo it draws fields, a road and trees.
//! The clearing and the workshop share flight dynamics. The scene supplies its
//! own surfaces, for both the camera and the contact response.
//! `step` takes the elapsed time, so tests fly it with fixed steps.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tiny_skia::{FillRule, Paint, PathBuilder, Pixmap, Stroke, Transform};

use crate::demo_ortho::{Photo, Placed};
use crate::demo_world::{self, World};
use crate::flight::{GimbalPos, CH_CENTER, CH_MAX, NEUTRAL_STICKS};
use crate::session::Snapshot;
use crate::video::{RgbFrame, VideoWorker};

mod brake;
mod contact;
pub mod hover;
mod motors;
pub mod urban;
use contact::Contacts;
use motors::Motors;

pub(crate) const M_PER_DEG: f64 = 111_320.0;
/// Reference envelope for the game. The real link is untouched. The normal
/// transmitter sends 60% of a horizontal channel and 70% vertically at full
/// deflection, so its physical limits are lower than the per-channel scales.
const MAX_SPEED: f64 = 6.0;
const MAX_CLIMB: f64 = 2.0;
const MAX_SINK: f64 = 2.0;
pub(crate) const SPORT_SPEED: f64 = 8.0;
pub(crate) const SPEED_PER_CHANNEL: f64 = MAX_SPEED / 0.6;
pub(crate) const CLIMB_PER_CHANNEL: f64 = MAX_CLIMB / 0.7;
const MAX_YAW: f64 = 130.0;
const VELOCITY_TAU: f64 = 0.45;
const CLIMB_TAU: f64 = 0.34;
const MAX_ACCEL: f64 = 4.3;
const TAKEOFF_ALT: f64 = 1.2;
const RTH_ALT: f64 = 30.0;
const RTH_SPEED: f64 = 6.0;
const CEILING: f64 = 120.0;
/// Hover endurance from 100 % to 0 %.
const ENDURANCE_S: f64 = 18.0 * 60.0;
const G: f64 = 9.81;
/// Mean wind from the WSW (blowing towards the ENE) at ~3 m/s.
const WIND: [f64; 2] = [2.82, 1.03];
const DOWNWIND: (f64, f64) = (0.940, 0.342);
/// The strongest gust a rehearsal may add to it, in m/s.
pub const GUST_MAX: f64 = 10.0;
/// Rotor guards represented by a sphere for contacts with obstacles.
pub const DRONE_R: f64 = 0.08;
const WHOOP_R: f64 = 0.064;
/// The demo opens hovering this high over the take-off point...
pub const START_AGL: f64 = 3.0;
/// ...facing north-north-west: the track on the left between the two hero oaks.
pub const START_YAW: f64 = 345.0;
/// A swept move never jumps more than this between two collision checks.
const SWEEP_M: f64 = 0.045;

/// BetaFPV Meteor75 Pro P1 / HD · Betaflight 4.5.3 ACTUAL rates & physics constants.
pub const WHOOP_RC_RATE: f64 = 5.0; // 50 °/s at centre
pub const WHOOP_EXPO: f64 = 45.0; // 0.45
pub const WHOOP_SRATE_RP: f64 = 72.0; // 720 °/s roll & pitch
pub const WHOOP_SRATE_YAW: f64 = 54.0; // 540 °/s yaw
pub const WHOOP_ANGLE_LIMIT_DEG: f64 = 60.0;
pub const WHOOP_ANGLE_P_GAIN: f64 = 50.0; // 5.0 s^-1
pub const WHOOP_THR_MID: f64 = 0.45;
pub const WHOOP_THR_EXPO: f64 = 0.50;
/// Approximate post-curve throttle in a level hover on a fresh LiHV pack.
pub const WHOOP_HOVER_THR: f64 = 0.293;
pub const WHOOP_DEFAULT_TILT_DEG: f64 = 25.0;
pub const WHOOP_DEFAULT_FOV_DEG: f64 = 115.0;
/// DJI gives 117.6° across the diagonal of its 4:3 photo, 106° along its width, less what the stabiliser crops.
const NEO_FOV_DEG: f64 = 100.0;
/// The assisted drone spins its props this long on the ground before it lifts.
const SPOOL_S: f64 = 0.8;
/// How late the wind is cancelled: longer holding a point, so gusts move it about 0.25 m
/// (DJI quotes ±0.3 m with vision), shorter under way, where nothing pulls it back.
const WIND_LAG_HOVER_S: f64 = 1.6;
const WIND_LAG_S: f64 = 0.7;
const WHOOP_DRAG_LIN: f64 = 0.35;
const WHOOP_DRAG_QUAD: f64 = 0.045;

/// Simulator-only flight profile (NEVER used in real DJI/ELRS flight).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SimProfile {
    /// GPS-assisted camera drone (Neo-style, stabilised gimbal, 100° FOV).
    #[default]
    Assisted,
    /// ELRS transmitter response, progressive manual throttle, still air by default.
    MeteorElrs,
    /// BetaFPV Meteor75 Pro P1 / HD · Angle mode with assisted hover throttle.
    WhoopAngle,
    /// BetaFPV Meteor75 Pro P1 / HD · Acro mode with pure Betaflight 4.5 ACTUAL rates.
    WhoopAcro,
}

impl SimProfile {
    pub const ALL: [Self; 4] = [
        Self::Assisted,
        Self::MeteorElrs,
        Self::WhoopAngle,
        Self::WhoopAcro,
    ];

    pub fn is_whoop(self) -> bool {
        !matches!(self, Self::Assisted)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Assisted => "Asistido",
            Self::MeteorElrs => "Meteor75 · ELRS manual",
            Self::WhoopAngle => "Meteor75 · Angle asistido",
            Self::WhoopAcro => "Meteor75 Pro P1 / HD · Acro",
        }
    }
}

/// Height the assisted drone keeps over rising ground, as its downward vision does.
const CLEARANCE: f64 = 1.2;
/// Hover sway: metres (horizontal calm and windy, vertical) and degrees of yaw.
const SWAY_CALM: f64 = 0.05;
const SWAY_WIND: f64 = 0.12;
const SWAY_UP: f64 = 0.03;
const SWAY_YAW_CALM: f64 = 0.25;
const SWAY_YAW_WIND: f64 = 0.4;
const SWAY_MIN_AGL: f64 = 0.4;

/// Betaflight 4.5 ACTUAL rates (`src/main/fc/rc.c:209-219`), returning °/s for stick in `[-1, 1]`.
pub fn actual_rate_deg_s(stick: f64, rc_rate: f64, expo: f64, srate: f64) -> f64 {
    let s = stick.clamp(-1.0, 1.0);
    let center = rc_rate * 10.0;
    let max_rate = srate * 10.0;
    let e = (expo / 100.0).clamp(0.0, 1.0);
    let expof = s.abs() * (s.powi(5) * e + s * (1.0 - e));
    s * center + (max_rate - center).max(0.0) * expof
}

/// Betaflight 4.5 `lookupThrottleRC` curve pivoting at `thr_mid` (`rc.c:781-788`).
/// At `u = thr_mid` (0.45), output is `0.45`; at `u = 0.50` with `thr_expo = 0.50`, output is `0.475`.
pub fn lookup_throttle_rc(u: f64, thr_mid: f64, thr_expo: f64) -> f64 {
    let u = u.clamp(0.0, 1.0);
    let mid = thr_mid.clamp(0.05, 0.95);
    let expo = thr_expo.clamp(0.0, 1.0);
    let t = u - mid;
    let y = if t < 0.0 { t / mid } else { t / (1.0 - mid) };
    let curved = mid + t * (1.0 - expo + expo * y * y);
    curved.clamp(0.0, 1.0)
}

// Betaflight 4.5.3, legacy CRSF, min_check 1050, thr_mid 45, thr_expo 50.
// Match fc/rc.c integer truncation, including the negative half of the curve.
// These constants only describe the practice aircraft.
fn meteor_command(channel: u16) -> f64 {
    fn point(i: i32) -> i32 {
        let d = 10 * i - 45;
        let side = if d < 0 { 45 } else { 55 };
        450 + d * (50 + 50 * d * d / (side * side)) / 10
    }
    let us = (f32::from(channel) * 0.624_771_2 + 881.) as i32;
    let t = (us.clamp(1050, 2000) - 1050) * 1000 / 950;
    let i = t / 100;
    let base = point(i);
    f64::from(base + t % 100 * (point(i + 1) - base) / 100) / 1000.
}

fn processed_gas(level: f64) -> f64 {
    meteor_command(crate::crsf::axis_to_channel(2. * level - 1.))
}

// Recorded post-curve values can fall between attainable CRSF steps. Only
// the offline instrument rig interpolates, never the pilot's controls.
fn recorded_gas(level: f64) -> f64 {
    let ch = 172. + level * 1640.;
    let lo = ch.floor() as u16;
    let a = meteor_command(lo);
    a + ch.fract() * (meteor_command(lo + 1) - a)
}

// Scored workshop exercises are tuned for continuous input, without a receiver.
fn workshop_stick_for(throttle: f64) -> f64 {
    let (mut lo, mut hi) = (0., 1.);
    for _ in 0..28 {
        let mid = (lo + hi) / 2.;
        if lookup_throttle_rc(mid, WHOOP_THR_MID, WHOOP_THR_EXPO) < throttle {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    (lo + hi) / 2.
}

fn throttle_stick_for(throttle: f64) -> f64 {
    if !(throttle > 0. && throttle < 1.) {
        return throttle;
    }
    let (mut lo, mut hi) = (172, 1812);
    while hi - lo > 1 {
        let mid = (lo + hi) / 2;
        if meteor_command(mid) < throttle {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let a = meteor_command(lo);
    (f64::from(lo - 172) + (throttle - a) / (meteor_command(hi) - a)) / 1640.
}

/// Unit wander of a hover (east, north, up; yaw), a pure function of time.
/// Each stays within 1, and the horizontal pair within a radius of 1.
fn sway(t: f64) -> ([f64; 3], f64) {
    let wave = |a: f64, pa: f64, b: f64, pb: f64| {
        let w = std::f64::consts::TAU * t;
        0.6 * (w / a + pa).sin() + 0.4 * (w / b + pb).sin()
    };
    let flat = std::f64::consts::FRAC_1_SQRT_2;
    (
        [
            wave(7.3, 0.0, 3.1, 1.0) * flat,
            wave(9.1, 2.0, 4.3, 0.0) * flat,
            wave(5.7, 0.5, 3.7, 2.5),
        ],
        wave(10.9, 1.0, 4.9, 0.0),
    )
}

fn quat_norm(q: [f64; 4]) -> [f64; 4] {
    let l = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
    if l < 1e-12 {
        [1.0, 0.0, 0.0, 0.0]
    } else {
        [q[0] / l, q[1] / l, q[2] / l, q[3] / l]
    }
}

fn quat_mul(a: [f64; 4], b: [f64; 4]) -> [f64; 4] {
    [
        a[0] * b[0] - a[1] * b[1] - a[2] * b[2] - a[3] * b[3],
        a[0] * b[1] + a[1] * b[0] + a[2] * b[3] - a[3] * b[2],
        a[0] * b[2] - a[1] * b[3] + a[2] * b[0] + a[3] * b[1],
        a[0] * b[3] + a[1] * b[2] - a[2] * b[1] + a[3] * b[0],
    ]
}

fn quat_rot(q: [f64; 4], v: [f64; 3]) -> [f64; 3] {
    let qv = [0.0, v[0], v[1], v[2]];
    let qc = [q[0], -q[1], -q[2], -q[3]];
    let r = quat_mul(quat_mul(q, qv), qc);
    [r[1], r[2], r[3]]
}

fn quat_axis_x(rad: f64) -> [f64; 4] {
    let (s, c) = (0.5 * rad).sin_cos();
    [c, s, 0.0, 0.0]
}

fn quat_axis_y(rad: f64) -> [f64; 4] {
    let (s, c) = (0.5 * rad).sin_cos();
    [c, 0.0, s, 0.0]
}

fn quat_axis_z(rad: f64) -> [f64; 4] {
    let (s, c) = (0.5 * rad).sin_cos();
    [c, 0.0, 0.0, s]
}

/// Builds body quaternion `[w, x, y, z]` matching Cometa's `(yaw, pitch, roll)` convention:
/// yaw clockwise from North, +pitch nose up, +roll right wing down.
fn quat_from_euler(yaw_deg: f64, pitch_deg: f64, roll_deg: f64) -> [f64; 4] {
    let qz = quat_axis_z(-yaw_deg.to_radians());
    let qx = quat_axis_x(pitch_deg.to_radians());
    let qy = quat_axis_y(roll_deg.to_radians());
    quat_norm(quat_mul(quat_mul(qz, qx), qy))
}

/// Extracts `(yaw_deg [0, 360), pitch_deg [-90, 90], roll_deg [-180, 180])` from body quaternion.
fn euler_from_quat(q: [f64; 4]) -> (f64, f64, f64) {
    let f = quat_rot(q, [0.0, 1.0, 0.0]);
    let r = quat_rot(q, [1.0, 0.0, 0.0]);
    let u = quat_rot(q, [0.0, 0.0, 1.0]);
    let pitch = f[2].clamp(-1.0, 1.0).asin().to_degrees();
    let yaw = f[0].atan2(f[1]).to_degrees().rem_euclid(360.0);
    let roll = (-r[2]).atan2(u[2]).to_degrees();
    (yaw, pitch, roll)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Landed,
    TakingOff,
    Flying,
    Landing,
    ForceLanding,
    GoingHome,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Reason {
    Pilot,
    Battery,
    Geofence,
    /// The end of a return to home: it holds over the pad while it comes down.
    Home,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Takeoff,
    Land,
    ForceLand,
    GoHome,
}

/// Pilot input, normalised from the DJI channels the link would send.
#[derive(Clone, Copy, Debug)]
pub struct SimInput {
    pub roll: f64,
    pub pitch: f64,
    pub throttle: f64,
    pub yaw: f64,
    /// Gimbal speed, -1 (down) .. 1 (up).
    pub gimbal: f64,
    pub channels: [u16; 4],
    /// Gain already applied to the pilot's channels. Scripted inputs keep the default.
    gain: f64,
    /// Oriented gas before the deadzone. None rejects an invalid raw sample.
    meteor_stick: Option<f64>,
}

impl SimInput {
    /// `channels` in DJI order [roll, pitch, throttle, yaw], as `flight::pilot_channels` gives.
    pub fn from_channels(channels: [u16; 4], gimbal: f64) -> Self {
        let n = |c: u16| {
            ((f64::from(c) - f64::from(CH_CENTER)) / f64::from(CH_MAX - CH_CENTER)).clamp(-1.0, 1.0)
        };
        Self {
            roll: n(channels[0]),
            pitch: n(channels[1]),
            throttle: n(channels[2]),
            yaw: n(channels[3]),
            gimbal: gimbal.clamp(-1.0, 1.0),
            channels,
            gain: 0.6,
            meteor_stick: Some(n(channels[2])),
        }
    }

    /// Stage-1 normalised axes `[roll, pitch, throttle, yaw]` (deadzone, mode & inversion
    /// applied, NO expo or gain) for the whoop simulator profile.
    pub fn from_axes(axes: [f64; 4], gimbal: f64) -> Self {
        let [roll, pitch, throttle, yaw] = axes.map(|v| v.clamp(-1.0, 1.0));
        let channels = [
            crate::flight::axis(roll),
            crate::flight::axis(pitch),
            crate::flight::axis(throttle),
            crate::flight::axis(yaw),
        ];
        Self {
            roll,
            pitch,
            throttle,
            yaw,
            gimbal: gimbal.clamp(-1.0, 1.0),
            channels,
            gain: 0.6,
            meteor_stick: valid_axes(axes).then_some(axes[2]),
        }
    }

    pub fn neutral() -> Self {
        Self::from_channels(NEUTRAL_STICKS, 0.0)
    }

    fn moving(&self) -> bool {
        [self.roll, self.pitch, self.throttle, self.yaw, self.gimbal]
            .iter()
            .any(|v| v.abs() > 0.05)
    }
}

fn valid_axes(axes: [f64; 4]) -> bool {
    axes.into_iter().all(|v| (-1.0..=1.0).contains(&v))
}

/// More than half of pitch or roll takes the aircraft back from «return home».
fn takes_over(i: &SimInput, full: f64) -> bool {
    (i.pitch / full).abs() > 0.5 || (i.roll / full).abs() > 0.5
}

/// Simulate the direct CRSF channel scale. Keep exact centre neutral so that
/// a still-air experiment can isolate drift from firmware rounding.
fn meteor_axis(value: f64) -> f64 {
    let ch = crate::crsf::axis_to_channel(value);
    if ch == crate::crsf::CH_CENTER {
        return 0.;
    }
    let us = f32::from(ch) * 0.624_771_2 + 881.;
    f64::from((us - 1500.) / 500.).clamp(-1., 1.)
}

/// The ELRS profile shares the transmitter mapping. Only the two original
/// whoop profiles intentionally bypass transmitter gain and expo.
#[allow(clippy::too_many_arguments)]
pub fn sim_input_for_profile(
    profile: SimProfile,
    raw: [f64; 4],
    gimbal: f64,
    deadzone: f64,
    control_mode: u8,
    invert: [bool; 4],
    expo: f64,
    gain: f64,
) -> SimInput {
    if profile == SimProfile::MeteorElrs {
        return meteor_input(raw, deadzone, control_mode, invert, expo, gain, false);
    }
    let axes = crate::flight::pilot_axes(raw, deadzone, control_mode, invert);
    if profile.is_whoop() {
        SimInput::from_axes(axes, gimbal)
    } else {
        let channels = crate::flight::axes_to_channels(axes, expo, gain);
        let mut input = SimInput::from_channels(channels, gimbal);
        input.gain = gain;
        // The keyboard can hit both corners at once. Preserve the actual DJI
        // channels for the HUD but give the simulated stick a circular gate.
        let length = input.roll.hypot(input.pitch);
        if length > gain && gain > 0.0 {
            input.roll *= gain / length;
            input.pitch *= gain / length;
        }
        input
    }
}

/// The gas axis controls rate of change. Its integrated value lives in Sim.
pub fn meteor_input(
    raw: [f64; 4],
    deadzone: f64,
    mode: u8,
    invert: [bool; 4],
    expo: f64,
    gain: f64,
    angle_curve: bool,
) -> SimInput {
    use crate::drivers::crsf::{pilot_axes, throttle_input};
    let [roll, pitch, gas, yaw] = pilot_axes(raw, mode, invert, deadzone, gain, expo, angle_curve);
    SimInput {
        meteor_stick: valid_axes(raw).then_some(gas),
        ..SimInput::from_axes(
            [
                meteor_axis(roll),
                meteor_axis(pitch),
                throttle_input(gas, deadzone),
                meteor_axis(yaw),
            ],
            0.,
        )
    }
}

/// The pilot's settings that shape the flight (same clamps as the engine).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SimConfig {
    pub gain: f64,
    pub batt_land_soc: u8,
    pub geofence_alt_m: f64,
    pub geofence_dist_m: f64,
    pub geofence_land: bool,
}

/// Something the pilot should hear about (the app shows it as a toast).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Note {
    pub text: &'static str,
    pub warn: bool,
}

impl Note {
    fn info(text: &'static str) -> Self {
        Self { text, warn: false }
    }
    fn warn(text: &'static str) -> Self {
        Self { text, warn: true }
    }
}

/// Where the camera is: metres from home (east, north, up) and attitude in degrees.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub e: f64,
    pub n: f64,
    pub up: f64,
    pub yaw: f64,
    pub pitch: f64,
    pub roll: f64,
    pub gimbal: f64,
    pub time: f64,
    /// 0 frozen, 1 flying: propwash wobble of the picture.
    pub shake: f64,
    /// Home (lat, lon): where the camera finds the aerial photo.
    pub home: [f64; 2],
    /// Ground under the drone (m above home).
    pub ground: f64,
    /// Body attitude quaternion `[w, x, y, z]` (used by body-fixed whoop camera).
    pub quat: [f64; 4],
    /// Upward camera tilt in degrees for the fixed whoop camera (default 25°).
    pub cam_tilt_deg: f64,
    /// Horizontal field of view in degrees (100° assisted, ~115° whoop).
    pub fov_h_deg: f64,
    /// Active simulator flight/camera profile.
    pub profile: SimProfile,
    /// Interior coordinates have a flat, local floor, independent of the DEM.
    pub workshop: bool,
    pub interior: crate::interiors::Interior,
    /// Degrees a knock shakes the stabilised camera; the whoop's moves with its body.
    pub jolt: f64,
}

impl Default for Pose {
    fn default() -> Self {
        Self {
            e: 0.0,
            n: 0.0,
            up: 0.0,
            yaw: 0.0,
            pitch: 0.0,
            roll: 0.0,
            gimbal: 0.0,
            time: 0.0,
            shake: 0.0,
            home: [0.0, 0.0],
            ground: 0.0,
            quat: [1.0, 0.0, 0.0, 0.0],
            cam_tilt_deg: WHOOP_DEFAULT_TILT_DEG,
            fov_h_deg: NEO_FOV_DEG,
            profile: SimProfile::Assisted,
            workshop: false,
            interior: Default::default(),
            jolt: 0.0,
        }
    }
}

impl Pose {
    /// `tan(fov_h / 2)` for both CPU and GPU projection matrices.
    pub fn hfov_tan(&self) -> f64 {
        (self.fov_h_deg.clamp(60.0, 140.0) * 0.5).to_radians().tan()
    }
}

/// Filtered local disturbance in the simulator. The terrain term is an
/// approximation for practice. It is not a forecast or a measurement.
#[derive(Clone, Copy, Default)]
struct WindShadow {
    at: f64,
    canopy: f64,
    /// Fractions of the ambient horizontal speed, along, across and up.
    terrain: [f64; 3],
    /// What the assisted height controller has already cancelled, in m/s.
    compensated: f64,
}

impl WindShadow {
    fn relief(world: &World, [x, y, z]: [f64; 3], time: f64) -> [f64; 3] {
        if world.landscape() == demo_world::Landscape::Encinar {
            return [0.; 3];
        }
        let base = world.ground_h(x, y);
        let agl = (z - base).max(0.);
        if agl >= 80. {
            return [0.; 3];
        }
        let (e, n) = DOWNWIND;
        let sample = |d: f64, cross: f64| {
            world.ground_h(x + d * e - cross * n, y + d * n + cross * e) - base
        };
        // Flow follows the larger slopes higher up. On a lee face use the
        // highest angle of obstruction, not the sum of overlapping hills.
        let mut slope = 0.;
        let mut sideways = 0.;
        let mut lee = 0.0_f64;
        let mut crest = 0.;
        for (d, weight) in [(4., 0.43), (12., 0.34), (30., 0.23)] {
            let up = sample(-d, 0.);
            let down = sample(d, 0.);
            let gain = weight * (-agl / (1.7 * d)).exp();
            slope += gain * ((down - up) / (2. * d)).clamp(-1., 1.);
            sideways += gain * ((sample(0., d) - sample(0., -d)) / (2. * d)).clamp(-1., 1.);
            crest += gain * (-(down + up) / (2. * d)).clamp(0., 1.);
            lee = lee.max(smoothstep(0.01, 0.64, (up - agl) / d));
        }
        let taper = 1. - smoothstep(42., 80., agl);
        let phase = time * 2.82 - 0.39 * x - 0.14 * y;
        let eddy = lee * (0.62 * phase.sin() + 0.38 * (1.71 * phase + 0.46 * y).sin());
        let cross = -0.36 * sideways * slope.max(0.) + 0.17 * eddy;
        let up = 0.52 * slope * (1. - 0.42 * lee) + 0.13 * eddy;
        [
            taper * (0.23 * crest - 0.64 * lee - 0.14 * slope.max(0.)),
            taper * cross,
            taper * up.clamp(-0.38, 0.43) * smoothstep(0.05, 1.35, agl),
        ]
    }
}

#[derive(Clone)]
pub struct Sim {
    base: Snapshot,
    home: [f64; 2],
    /// East, north, up (m) from home.
    pos: [f64; 3],
    vel: [f64; 3],
    yaw: f64,
    yaw_rate: f64,
    pitch: f64,
    roll: f64,
    gimbal: f64,
    gimbal_target: f64,
    soc: f64,
    phase: Phase,
    reason: Reason,
    /// Keep the result through the frame where a landing becomes Landed.
    automatic_touchdown: bool,
    /// Throttle up cancels a landing only after it was released once: holding it up
    /// when the landing starts must not cancel it on the spot.
    cancel_armed: bool,
    /// Home point and satellites: without them there is no RTH, geofence or position hold.
    gps: bool,
    pub sport: bool,
    engaged: bool,
    time: f64,
    flight_s: f64,
    session_s: f64,
    ground_s: f64,
    takeoff_target: f64,
    /// Seconds of the assisted prop start still to run.
    spool_s: f64,
    rth_alt: f64,
    gohome_state: u8,
    batt_cancel_soc: Option<f64>,
    geo_cancelled: bool,
    ceiling_warned: bool,
    flew: bool,
    channels: [u16; 4],
    world: &'static World,
    workshop: bool,
    interior: crate::interiors::Interior,
    contacts: Contacts,
    /// Start the HUD at the same place as the camera, even before the first input.
    at_start: bool,
    outdoor_wind: bool,
    /// Extra wind of a rehearsal copy, in m/s along the mean wind.
    gust: f64,
    wind_estimate: Option<[f64; 2]>,
    wind_shadow: Option<WindShadow>,
    /// Once the brakes settle, hold this point rather than integrating gusts.
    hold: Option<[f64; 2]>,
    /// `time` when the point was taken: the sway fades in from there.
    hold_since: f64,
    /// Clock of the sway before the first input, apart from the flight's.
    idle_t: f64,
    /// Normalised rotor effort for the assisted aircraft.
    assisted_load: f64,
    /// Active simulator profile (Assisted, Whoop Angle, Whoop Acro).
    profile: SimProfile,
    /// Body attitude quaternion `[w, x, y, z]`.
    quat: [f64; 4],
    /// Body angular velocity `[wx_pitch, wy_roll, wz_yaw]` in rad/s (whoop).
    omega: [f64; 3],
    motors: Motors,
    /// End of a single simulator-only braking pulse, in simulation time.
    brake_until: f64,
    hover: Option<hover::Hover>,
    meteor_level: f64,
    /// Post-curve demand in the map and instrument rig (both Angle and Acro).
    map_gas: Option<f64>,
    meteor_locked: bool,
    pub meteor_wind: bool,
    pub meteor_angle_curve: bool,
    pub meteor_soft_gas: bool,
    /// Fixed upward camera tilt in degrees for whoop profiles (default 25°).
    whoop_cam_tilt_deg: f64,
    /// Horizontal FOV in degrees for whoop profiles (default 115°).
    whoop_fov_deg: f64,
}

impl Sim {
    /// Starts exactly where `start` is (the demo snapshot) and stays frozen until the
    /// pilot moves a stick or gives a command, so captures of the demo do not change.
    pub fn new(start: &Snapshot) -> Self {
        let osd = start.osd.as_ref();
        let here = osd.map_or(crate::demo::START, |o| [o.lat, o.lon]);
        let home = start
            .home
            .filter(|h| h.homepoint_set)
            .map_or(here, |h| [h.lat, h.lon]);
        let cos = home[0].to_radians().cos().max(0.01);
        let flying = osd.is_some_and(|o| o.motors_running());
        let gps = start.home.is_some_and(|h| h.homepoint_set);
        let gimbal = start.gimbal.map_or(-15.0, |g| g.pitch);
        Self {
            base: start.clone(),
            home,
            pos: [
                (here[1] - home[1]) * M_PER_DEG * cos,
                (here[0] - home[0]) * M_PER_DEG,
                osd.map_or(0.0, |o| o.height_m.max(0.0)),
            ],
            vel: osd.map_or([0.0; 3], |o| [o.vgy, o.vgx, -o.vgz]),
            yaw: osd.map_or(0.0, |o| o.yaw.rem_euclid(360.0)),
            yaw_rate: 0.0,
            pitch: osd.map_or(0.0, |o| o.pitch),
            roll: osd.map_or(0.0, |o| o.roll),
            gimbal,
            gimbal_target: gimbal,
            soc: start.batt.map_or(100.0, |b| f64::from(b.soc)),
            phase: if flying { Phase::Flying } else { Phase::Landed },
            reason: Reason::Pilot,
            automatic_touchdown: false,
            cancel_armed: false,
            gps,
            sport: start.sport_mode,
            engaged: false,
            time: 0.0,
            flight_s: if flying {
                start.flight_time_s.unwrap_or(0.0)
            } else {
                0.0
            },
            session_s: start.session_age_s.unwrap_or(0.0),
            ground_s: 0.0,
            takeoff_target: TAKEOFF_ALT,
            spool_s: 0.0,
            rth_alt: RTH_ALT,
            gohome_state: 0,
            batt_cancel_soc: None,
            geo_cancelled: false,
            ceiling_warned: false,
            flew: flying,
            channels: start.last_sticks,
            world: World::flat(),
            workshop: false,
            interior: Default::default(),
            contacts: Contacts::default(),
            at_start: false,
            outdoor_wind: true,
            gust: 0.0,
            wind_estimate: None,
            wind_shadow: None,
            hold: None,
            hold_since: 0.0,
            idle_t: 0.0,
            assisted_load: if flying { 0.46 } else { 0.0 },
            profile: SimProfile::Assisted,
            quat: quat_from_euler(
                osd.map_or(0.0, |o| o.yaw.rem_euclid(360.0)),
                osd.map_or(0.0, |o| o.pitch),
                osd.map_or(0.0, |o| o.roll),
            ),
            omega: [0.0; 3],
            motors: Motors::new(100., false, motors::Drive::Trainer),
            brake_until: 0.,
            hover: None,
            meteor_level: 0.,
            map_gas: None,
            meteor_locked: true,
            meteor_wind: false,
            meteor_angle_curve: false,
            meteor_soft_gas: false,
            whoop_cam_tilt_deg: WHOOP_DEFAULT_TILT_DEG,
            whoop_fov_deg: WHOOP_DEFAULT_FOV_DEG,
        }
    }

    /// As `new`, flying over `world`: relief under it and trees it cannot go through.
    pub fn with_world(start: &Snapshot, world: &'static World) -> Self {
        let mut sim = Self::new(start);
        sim.world = world;
        let ground = sim.ground();
        sim.pos[2] = if sim.airborne() {
            sim.pos[2].max(ground + 0.5)
        } else {
            ground
        };
        sim
    }

    /// Reset the entire attempt (including the clocks, gust phase, battery and camera).
    /// Keep the pilot's choice of aircraft and controls. The original snapshot is
    /// only a source of telemetry defaults, never the start of a new route.
    pub fn reset_at_home(&mut self, landed: bool, workshop: bool) {
        self.reset_with_pack(landed, workshop, 100);
    }

    fn reset_with_pack(&mut self, landed: bool, workshop: bool, charge: u8) {
        let mut next = Self::new(&self.base);
        next.world = self.world;
        next.workshop = workshop;
        if workshop {
            next.interior = self.interior;
        }
        next.profile = self.profile;
        next.outdoor_wind = self.outdoor_wind;
        next.meteor_wind = self.meteor_wind;
        next.meteor_angle_curve = self.meteor_angle_curve;
        next.meteor_soft_gas = self.meteor_soft_gas;
        next.whoop_cam_tilt_deg = self.whoop_cam_tilt_deg;
        next.whoop_fov_deg = self.whoop_fov_deg;
        next.sport = self.sport;
        next.soc = if !workshop && self.profile == SimProfile::MeteorElrs {
            f64::from(charge.clamp(50, 100))
        } else {
            100.
        };
        next.session_s = 0.0;
        next.flight_s = 0.0;
        next.flew = !landed;
        next.place_at_home(landed);
        *self = next;
    }

    /// Keep the far edge of the clearing (or the top of the doorway) in view.
    /// Guided camera exercises have their own prescribed starting composition.
    pub fn reset_free_flight(&mut self, landed: bool, workshop: bool) {
        self.reset_free_flight_with_pack(landed, workshop, 100);
    }

    /// The selected charge only applies to manual outdoor practice. A retry
    /// on the same pack uses return_to_clearing instead.
    pub fn reset_free_flight_with_pack(&mut self, landed: bool, workshop: bool, charge: u8) {
        self.reset_with_pack(landed, workshop, charge);
        if !self.profile.is_whoop() {
            self.gimbal = if landed {
                0.0
            } else if workshop {
                -6.0
            } else {
                -9.0
            };
            self.gimbal_target = self.gimbal;
        }
    }

    /// Hovering over the take-off point until the first stick movement.
    pub fn hover_at_home(&mut self) {
        self.reset_at_home(false, self.workshop);
    }

    fn place_at_home(&mut self, landed: bool) {
        self.pos = [0.0; 3];
        self.pos[2] = self.ground()
            + if landed {
                0.0
            } else if self.workshop {
                1.2
            } else {
                START_AGL
            };
        self.vel = [0.0; 3];
        self.hold = None;
        self.idle_t = 0.0;
        self.wind_estimate = None;
        self.assisted_load = if landed { 0.0 } else { 0.46 };
        self.yaw = if self.workshop { 0.0 } else { START_YAW };
        self.yaw_rate = 0.0;
        self.pitch = 0.0;
        self.roll = 0.0;
        self.quat = quat_from_euler(self.yaw, 0.0, 0.0);
        self.omega = [0.0; 3];
        self.reset_meteor(!landed);
        self.phase = if landed { Phase::Landed } else { Phase::Flying };
        self.reason = Reason::Pilot;
        self.automatic_touchdown = false;
        self.cancel_armed = false;
        self.ground_s = 0.0;
        self.channels = NEUTRAL_STICKS;
        self.engaged = false;
        self.at_start = true;
        self.contacts = Contacts::default();
    }

    pub fn world(&self) -> &'static World {
        self.world
    }

    /// The caller immediately restarts at home, discarding the old pose.
    pub fn set_landscape(&mut self, landscape: demo_world::Landscape) {
        self.world = landscape.world();
        self.wind_shadow = None;
        self.wind_estimate = None;
    }

    pub fn interior(&self) -> crate::interiors::Interior {
        self.interior
    }

    /// Enter a furnished course only as part of a free-flight reset.
    pub fn reset_indoor(&mut self, landed: bool, interior: crate::interiors::Interior) {
        self.reset_free_flight(landed, true);
        self.interior = interior;
    }

    pub fn workshop(&self) -> bool {
        self.workshop
    }

    pub fn profile(&self) -> SimProfile {
        self.profile
    }

    pub fn meteor_throttle(&self) -> Option<u8> {
        (self.profile == SimProfile::MeteorElrs)
            .then(|| crate::drivers::crsf::throttle_percent(self.meteor_level))
    }

    /// Loaded voltage and stick percentage at the level, still-air start.
    /// No feedback to the controller: a given gas level stays fixed on release.
    pub fn meteor_hover(charge: u8) -> (f64, f64) {
        let motors = Motors::new(
            f64::from(charge.clamp(50, 100)),
            true,
            motors::Drive::Receiver,
        );
        let level = throttle_stick_for(motors.throttle_for_lift(1.));
        (motors.volts, Self::stick_percent(level))
    }

    /// The practice strip can show individual receiver steps even when a
    /// short correction would be invisible in the rounded whole percent.
    pub fn meteor_stick_percent(&self) -> Option<f64> {
        (self.profile == SimProfile::MeteorElrs && !self.workshop)
            .then(|| Self::stick_percent(self.meteor_level))
    }

    fn stick_percent(level: f64) -> f64 {
        let channel = crate::crsf::axis_to_channel(2. * level - 1.);
        ((crate::crsf::channel_to_axis(channel) + 1.) * 500.).round() / 10.
    }

    /// Only prompt for power when the motors can actually respond. A workbench
    /// can support an idle quad just like the ground under the home marker.
    pub fn awaiting_manual_lift(&self) -> bool {
        self.profile == SimProfile::MeteorElrs
            && self.phase == Phase::Flying
            && !self.meteor_locked
            && self.pos[2] <= self.landing_surface() + 0.025
    }

    fn reset_meteor(&mut self, airborne: bool) {
        self.cancel_brake();
        let receiver =
            self.map_gas.is_some() || (self.profile == SimProfile::MeteorElrs && !self.workshop);
        let drive = if receiver {
            motors::Drive::Receiver
        } else {
            motors::Drive::Trainer
        };
        self.motors = Motors::new(self.soc, airborne, drive);
        self.wind_shadow = None;
        self.meteor_locked = !airborne;
        self.meteor_level = if airborne {
            let hover = self.motors.throttle_for_lift(1.0);
            if self.workshop {
                workshop_stick_for(hover)
            } else {
                throttle_stick_for(hover)
            }
        } else {
            0.
        };
    }

    pub fn set_profile(&mut self, profile: SimProfile) {
        self.end_hover();
        self.profile = profile;
        self.hold = None;
        self.reset_meteor(self.airborne());
        self.quat = quat_from_euler(self.yaw, self.pitch, self.roll);
        self.omega = [0.0; 3];
    }

    pub fn whoop_cam_tilt(&self) -> f64 {
        self.whoop_cam_tilt_deg
    }

    pub fn set_whoop_cam_tilt(&mut self, deg: f64) {
        self.whoop_cam_tilt_deg = deg.clamp(0.0, 50.0);
    }

    pub fn whoop_fov(&self) -> f64 {
        self.whoop_fov_deg
    }

    pub fn set_whoop_fov(&mut self, deg: f64) {
        self.whoop_fov_deg = deg.clamp(95.0, 130.0);
    }

    /// Recover at the local start without refilling the battery or rewinding time.
    pub fn return_to_clearing(&mut self) {
        self.place_at_home(false);
        self.recenter_hover();
    }

    fn ground(&self) -> f64 {
        if self.workshop {
            0.0
        } else {
            self.world.ground_h(self.pos[0], self.pos[1])
        }
    }

    pub fn phase(&self) -> Phase {
        self.phase
    }

    /// Where the gimbal is heading, before it gets there.
    pub fn gimbal_target(&self) -> f64 {
        self.gimbal_target
    }

    pub fn engaged(&self) -> bool {
        self.engaged
    }

    /// A practice checkpoint keeps its velocities, rotor speeds and gust phase.
    /// Do not integrate any of them until the pilot takes control again.
    pub fn wait_for_input(&mut self) {
        self.cancel_brake();
        self.engaged = false;
        self.at_start = true;
        self.channels = NEUTRAL_STICKS;
    }

    pub fn automatic_landing(&self) -> bool {
        match self.phase {
            Phase::GoingHome | Phase::ForceLanding => true,
            Phase::Landing => self.reason != Reason::Pilot,
            Phase::Landed => self.automatic_touchdown,
            _ => false,
        }
    }

    /// Two otherwise identical forecasts may start with a different charge
    /// or after the pilot cancelled a battery descent.
    pub fn battery_state(&self) -> (f64, Option<f64>) {
        (self.soc, self.batt_cancel_soc)
    }

    /// Read the cause of an actual simulated descent, not a rounded percentage.
    pub fn battery_landing(&self) -> bool {
        (self.phase == Phase::Landing && self.reason == Reason::Battery)
            || (self.phase == Phase::ForceLanding && self.soc <= 3.)
    }

    pub fn airborne(&self) -> bool {
        self.phase != Phase::Landed
    }

    /// The buttons of the flight rail. A refused command says why.
    pub fn command(&mut self, cmd: Command, cfg: &SimConfig) -> Option<Note> {
        if self.crashed() {
            return Some(Note::warn("Vuelve a empezar en el aire desde Pausa."));
        }
        match cmd {
            Command::Takeoff if self.phase == Phase::Landed => {
                if self.soc <= f64::from(cfg.batt_land_soc) {
                    return Some(Note::warn("No puede despegar · Batería baja"));
                }
                if self.profile == SimProfile::MeteorElrs {
                    self.phase = Phase::Flying;
                    self.meteor_level = 0.;
                    self.meteor_locked = false;
                    self.ground_s = 0.;
                } else {
                    self.takeoff_target = (self.pos[2] + TAKEOFF_ALT).min(CEILING);
                    self.phase = Phase::TakingOff;
                    self.spool_s = SPOOL_S;
                }
                self.flight_s = 0.0;
                self.flew = true;
                self.automatic_touchdown = false;
                self.batt_cancel_soc = None;
                self.geo_cancelled = false;
            }
            Command::Land
                if matches!(
                    self.phase,
                    Phase::TakingOff | Phase::Flying | Phase::GoingHome
                ) =>
            {
                self.start_landing(Reason::Pilot);
            }
            Command::ForceLand if self.airborne() => self.phase = Phase::ForceLanding,
            Command::GoHome if self.workshop && self.airborne() => {
                return Some(Note::warn(
                    "La vuelta a casa no está disponible en el taller",
                ));
            }
            Command::GoHome if self.profile.is_whoop() => {
                return Some(Note::warn("Volver a casa no está disponible con este dron"));
            }
            Command::GoHome if !self.gps && self.airborne() => {
                return Some(Note::warn(
                    "No puede volver a casa · Aún no tiene punto de casa",
                ));
            }
            Command::GoHome if matches!(self.phase, Phase::Flying | Phase::Landing) => {
                // Close to home it comes back at the height it has; farther, at 30 m, but
                // never above the geofence height (as DJI caps it at the altitude limit).
                let far = self.pos[0].hypot(self.pos[1]) > 15.0;
                let fence = cfg.geofence_alt_m.clamp(10.0, 120.0);
                self.rth_alt = if self.pos[2] > fence {
                    fence
                } else if far {
                    self.pos[2].max(RTH_ALT.min(fence))
                } else {
                    // Downhill of home the current height can be under its ground.
                    self.pos[2].max(CLEARANCE)
                };
                // Asking for home during a battery landing counts as cancelling it once.
                if self.phase == Phase::Landing && self.reason == Reason::Battery {
                    self.batt_cancel_soc = Some(self.soc);
                }
                self.phase = Phase::GoingHome;
            }
            Command::Takeoff => return Some(Note::info("El dron ya está en el aire")),
            _ if self.phase == Phase::Landed => {
                return Some(Note::info("El dron está en tierra"));
            }
            _ => return None,
        }
        // Solo un comando que actuó suelta el simulador: un rechazo no debe
        // arrastrar la velocidad de partida.
        self.cancel_brake();
        self.engaged = true;
        None
    }

    pub fn set_sport(&mut self, on: bool) {
        self.sport = on;
        self.engaged = true;
    }

    /// A gimbal preset: it turns there at its own speed (only in the air).
    pub fn aim_gimbal(&mut self, pitch: f64) {
        self.gimbal_target = pitch.clamp(-90.0, 60.0);
        self.engaged = true;
    }

    /// The wait before the first input: an assisted drone in the air keeps swaying
    /// around its spot. Nothing else runs (no velocity, battery, wind or clocks).
    pub fn idle(&mut self, dt: f64) {
        if self.engaged
            || !self.airborne()
            || self.crashed()
            || self.profile.is_whoop()
            || self.pos[2] - self.landing_surface() < SWAY_MIN_AGL
        {
            return;
        }
        let next = self.idle_t + dt.clamp(0.0, 0.1);
        let ((a, a_yaw), (b, b_yaw)) = (sway(self.idle_t), sway(next));
        let scale = if self.workshop { 1.0 / 3.0 } else { 1.0 };
        for (k, amp) in [SWAY_CALM, SWAY_CALM, SWAY_UP].into_iter().enumerate() {
            self.pos[k] += (b[k] - a[k]) * amp * scale;
        }
        self.yaw = (self.yaw + (b_yaw - a_yaw) * SWAY_YAW_CALM * scale).rem_euclid(360.0);
        self.quat = quat_from_euler(self.yaw, self.pitch, self.roll);
        self.idle_t = next;
    }

    /// Its clock starts with the first input that moves anything. A rehearsal with a
    /// delay calls this as that input is sent: the air does not wait for it to arrive.
    pub fn wake(&mut self, input: &SimInput) {
        self.engaged |= input.moving();
    }

    /// Advances `dt` seconds (capped at 0.1 s: a stalled window must not teleport it).
    pub fn step(&mut self, dt: f64, input: &SimInput, cfg: &SimConfig) -> Vec<Note> {
        let mut notes = Vec::new();
        // A bad sample must cut even before the first movement or during auto-land.
        let manual = self.profile == SimProfile::MeteorElrs;
        let input = if (manual || self.braking())
            && (input.meteor_stick.is_none()
                || !valid_axes([input.roll, input.pitch, input.throttle, input.yaw]))
        {
            self.cancel_brake();
            if manual {
                self.meteor_level = 0.;
                self.meteor_locked = true;
                self.engaged = true;
            }
            &SimInput::neutral()
        } else {
            if self.braking() && (input.roll != 0. || input.pitch != 0.) {
                self.cancel_brake();
            }
            input
        };
        self.wake(input);
        if !self.engaged {
            return notes;
        }
        self.channels = input.channels;
        let mut left = dt.clamp(0.0, 0.1);
        let max_h = if self.profile.is_whoop() { 0.001 } else { 0.01 };
        while left > 1e-9 {
            let h = left.min(max_h);
            if self.crashed() {
                self.fall(h);
            } else if self.profile.is_whoop() {
                self.substep_whoop(h, input, cfg, &mut notes);
                self.score_hover(h);
                if self.braking() && !self.brake_available() {
                    self.cancel_brake();
                }
            } else {
                self.substep(h, input, cfg, &mut notes);
            }
            left -= h;
        }
        notes
    }

    /// 1 ms 6-DOF quaternion physics for the BetaFPV Meteor75 Pro P1 / HD whoop profile.
    /// Angle mode provides assisted hover throttle and a 60° tilt limit.
    /// Acro mode uses pure Betaflight 4.5 ACTUAL rates.
    fn substep_whoop(&mut self, h: f64, i: &SimInput, cfg: &SimConfig, notes: &mut Vec<Note>) {
        self.time += h;
        self.session_s += h;
        if self.phase == Phase::Landed {
            self.vel = [0.0; 3];
            self.omega = [0.0; 3];
            self.yaw_rate = 0.0;
            self.pitch = 0.0;
            self.roll = 0.0;
            self.quat = quat_from_euler(self.yaw, 0.0, 0.0);
            self.pos[2] = self.landing_surface();
            return;
        }
        self.flight_s += h;
        self.safety(cfg, i, notes);
        let agl = self.pos[2] - self.landing_surface();
        self.update_wind_shadow();
        let manual = self.profile == SimProfile::MeteorElrs;
        let automatic = matches!(
            self.phase,
            Phase::TakingOff | Phase::Landing | Phase::ForceLanding | Phase::GoingHome
        );
        if manual {
            // Full down uses the same ramp through zero, including during landing.
            let bottom = i.meteor_stick.is_some_and(|gas| gas <= -0.95);
            if !self.meteor_locked && (!automatic || bottom) {
                self.meteor_level = crate::drivers::crsf::progressive_level(
                    self.meteor_level,
                    i.throttle,
                    h,
                    self.meteor_soft_gas && !self.workshop,
                );
                if bottom && crate::drivers::crsf::throttle_at_minimum(self.meteor_level) {
                    self.meteor_level = 0.;
                    self.meteor_locked = true;
                }
            }
            self.channels[2] = crate::flight::axis(2. * self.meteor_level - 1.);
        }
        // Auto-land / ForceLand / TakingOff reuse clean vertical guidance while upright.
        // Cut motors stay cut: the guidance would spin them up again.
        if automatic && !(manual && self.meteor_locked) {
            self.substep_whoop_auto(h, agl, i, cfg, notes);
            return;
        }

        // A locked minimum must survive spring return until a fresh start.
        if agl <= 0.002
            && self.vel[2].abs() < 0.10
            && (if manual {
                self.meteor_locked
            } else {
                i.throttle < -0.6
            })
        {
            self.ground_s += h;
            if self.ground_s >= 1.0 {
                self.touch_down(notes);
                return;
            }
        } else {
            self.ground_s = 0.0;
        }

        let sp_roll = actual_rate_deg_s(i.roll, WHOOP_RC_RATE, WHOOP_EXPO, WHOOP_SRATE_RP);
        let sp_pitch = actual_rate_deg_s(i.pitch, WHOOP_RC_RATE, WHOOP_EXPO, WHOOP_SRATE_RP);
        let sp_yaw = actual_rate_deg_s(i.yaw, WHOOP_RC_RATE, WHOOP_EXPO, WHOOP_SRATE_YAW);
        let wind = self.wind();

        let target_omega = match self.profile {
            SimProfile::WhoopAngle | SimProfile::MeteorElrs => {
                let (yaw, pitch, roll) = euler_from_quat(self.quat);
                // Betaflight Angle converts the rate setpoint to a target angle.
                let limit = if self.workshop {
                    18.
                } else {
                    WHOOP_ANGLE_LIMIT_DEG
                };
                let rate = WHOOP_SRATE_RP * 10.;
                let scale = limit / rate.max(sp_roll.hypot(sp_pitch));
                let gain = WHOOP_ANGLE_P_GAIN / 10.;
                let [target_roll, target_pitch] = if self.braking() {
                    self.brake_angles(yaw, wind)
                } else {
                    self.practice_angles(sp_roll * scale, -sp_pitch * scale, limit)
                };
                let roll_rate = ((target_roll - roll) * gain).clamp(-rate, rate);
                let pitch_rate = ((target_pitch - pitch) * gain).clamp(-rate, rate);
                [
                    pitch_rate,
                    roll_rate,
                    -sp_yaw * if self.workshop { 0.40 } else { 1. },
                ]
            }
            SimProfile::WhoopAcro => {
                // In the workshop the same rate stick has shorter travel.
                let rate = if self.workshop { 0.46 } else { 1. };
                [-sp_pitch * rate, sp_roll * rate, -sp_yaw * rate]
            }
            SimProfile::Assisted => unreachable!(),
        }
        .map(f64::to_radians);
        let throttle = if let Some(gas) = self.map_gas {
            gas
        } else {
            match self.profile {
                SimProfile::WhoopAngle => {
                    let target_vz = i.throttle * if self.workshop { 1.2 } else { 4.0 };
                    let az = (target_vz - self.vel[2]) * 3.5;
                    let vertical = quat_rot(self.quat, [0., 0., 1.])[2];
                    self.motors
                        .throttle_for_lift((1.0 + az / G) / vertical.max(0.45))
                }
                SimProfile::MeteorElrs => {
                    if self.workshop {
                        lookup_throttle_rc(self.meteor_level, WHOOP_THR_MID, WHOOP_THR_EXPO)
                    } else {
                        processed_gas(self.meteor_level)
                    }
                }
                SimProfile::WhoopAcro => {
                    // Spring-centred controller, no altitude feedback or tilt
                    // compensation. Centre is the fresh-pack hover setting,
                    // with a continuous slope and full authority at both ends.
                    let stick = i.throttle.clamp(-1., 1.);
                    WHOOP_HOVER_THR * (1. + stick)
                        + (1. - 2. * WHOOP_HOVER_THR) * stick.max(0.).powi(2)
                }
                SimProfile::Assisted => unreachable!(),
            }
        };
        let air = [
            self.vel[0] - wind[0],
            self.vel[1] - wind[1],
            self.vel[2] - self.updraft(),
        ];
        let gaps = self.rotor_clearances(agl);
        self.motors
            .update_inflow(h, gaps, air, quat_rot(self.quat, [0., 0., 1.]));
        // At minimum manual throttle the mixer must not spool up the
        // motors to follow a roll command while sitting on the floor.
        let lift = if manual && self.meteor_locked {
            self.motors.coast(h, &mut self.soc, notes)
        } else {
            let target = if manual && agl <= 0. && self.meteor_level < 0.06 {
                [0.; 3]
            } else {
                target_omega
            };
            self.motors
                .step(h, throttle, target, &mut self.omega, &mut self.soc, notes)
        };
        if manual && !self.workshop && agl <= 1e-8 && self.vel[2].abs() < 0.10 {
            self.supported_rates(h, lift);
        }
        // Quaternion integration: dq = 0.5 * q * [0, wx, wy, wz] * h.
        let dq = quat_mul(
            self.quat,
            [0.0, self.omega[0], self.omega[1], self.omega[2]],
        );
        for k in 0..4 {
            self.quat[k] += 0.5 * dq[k] * h;
        }
        self.quat = quat_norm(self.quat);
        let (yaw, pitch, roll) = euler_from_quat(self.quat);
        self.yaw = yaw;
        self.pitch = pitch;
        self.roll = roll;
        self.yaw_rate = -self.omega[2].to_degrees();

        let bu = quat_rot(self.quat, [0.0, 0.0, 1.0]);
        let thrust = G * lift;
        let air_speed = (air[0] * air[0] + air[1] * air[1] + air[2] * air[2]).sqrt();
        let drag_k = WHOOP_DRAG_LIN + WHOOP_DRAG_QUAD * air_speed;
        let acc = [
            thrust * bu[0] - drag_k * air[0],
            thrust * bu[1] - drag_k * air[1],
            thrust * bu[2] - G - drag_k * air[2],
        ];
        for k in 0..3 {
            self.vel[k] += acc[k] * h;
        }
        self.advance(h, notes);
        if self.crashed() {
            return;
        }
        if self.pos[2] >= CEILING {
            self.pos[2] = CEILING;
            self.vel[2] = self.vel[2].min(0.0);
        }
        self.meet_ground(h, notes);
    }

    fn substep_whoop_auto(
        &mut self,
        h: f64,
        agl: f64,
        i: &SimInput,
        cfg: &SimConfig,
        notes: &mut Vec<Note>,
    ) {
        // Level attitude gently during automated takeoff/landing/RTH.
        self.pitch += -self.pitch * (h / 0.15).min(1.0);
        self.roll += -self.roll * (h / 0.15).min(1.0);
        self.quat = quat_from_euler(self.yaw, self.pitch, self.roll);
        self.omega = [0.0; 3];
        let mut target = [0.0; 2];
        let mut climb = 0.0;
        let mut turn = 0.0;
        match self.phase {
            Phase::TakingOff => climb = self.takeoff_climb(h),
            Phase::Landing => {
                climb = if agl > 3.0 { -2.0 } else { -0.8 };
            }
            Phase::ForceLanding => {
                climb = if agl > 3.0 { -2.5 } else { -1.0 };
            }
            Phase::GoingHome => {
                // The ELRS stick carries the transmitter gain; the other whoops bypass it.
                let manual = self.profile == SimProfile::MeteorElrs;
                let full = if manual { self.gain(cfg) } else { 1.0 };
                if takes_over(i, full) {
                    self.phase = Phase::Flying;
                    // The pilot gets the aircraft hovering, not with the gas it left with.
                    if manual {
                        self.reset_meteor(true);
                    }
                    notes.push(Note::info("Vuelta a casa cancelada"));
                    return;
                }
                (target, climb, turn) = self.homing();
                let at_home = self.pos[0].hypot(self.pos[1]) < 0.8;
                if at_home && self.vel[0].hypot(self.vel[1]) < 0.6 {
                    self.start_landing(Reason::Home);
                    notes.push(Note::info("En casa · Aterrizando"));
                }
            }
            _ => {}
        }
        self.integrate(h, target, climb, turn, false, notes);
        self.quat = quat_from_euler(self.yaw, self.pitch, self.roll);
    }

    fn substep(&mut self, h: f64, i: &SimInput, cfg: &SimConfig, notes: &mut Vec<Note>) {
        self.time += h;
        self.session_s += h;
        if self.phase == Phase::Landed {
            self.vel = [0.0; 3];
            self.yaw_rate = 0.0;
            self.pitch = 0.0;
            self.roll = 0.0;
            self.pos[2] = self.landing_surface();
            return;
        }
        self.flight_s += h;
        self.update_wind_shadow();
        self.tick_gimbal(h, i);
        self.safety(cfg, i, notes);
        let thr = self.throttle_stick(cfg, i);
        let (sy, cy) = self.yaw.to_radians().sin_cos();
        let stick = |scale: f64| {
            let (per_channel, limit) = if self.workshop {
                (3.0, 1.8)
            } else if self.sport {
                (SPORT_SPEED, SPORT_SPEED)
            } else {
                // The whole stick travel stays alive at gains above the default.
                (MAX_SPEED / i.gain.max(0.6), MAX_SPEED)
            };
            let rate = scale * limit / i.roll.hypot(i.pitch).max(limit / per_channel);
            let fwd = i.pitch * rate;
            let right = i.roll * rate;
            [fwd * sy + right * cy, fwd * cy - right * sy]
        };
        let mut target = [0.0; 2];
        let mut climb = 0.0;
        let mut turn = 0.0;
        // Height over the ground under it: what the landing rules look at.
        let agl = self.pos[2] - self.landing_surface();
        match self.phase {
            Phase::Landed => return,
            Phase::TakingOff if self.spool_s > 0.0 => {
                self.spool_s -= h;
                self.assisted_load += (0.46 - self.assisted_load) * (1.0 - (-h / 0.3).exp());
                return;
            }
            Phase::TakingOff => climb = self.takeoff_climb(h),
            Phase::Flying => {
                target = stick(1.0);
                climb = if self.workshop {
                    (i.throttle * 1.25).clamp(-0.9, 0.9)
                } else if self.sport {
                    i.throttle * if i.throttle > 0.0 { 3.0 } else { MAX_SINK }
                } else {
                    let full = crate::flight::throttle_gain(i.gain).max(0.7);
                    (i.throttle * MAX_CLIMB / full).clamp(-MAX_SINK, MAX_CLIMB)
                };
                turn = i.yaw * if self.workshop { 85.0 } else { MAX_YAW };
                if agl < 2.0 {
                    climb = climb.max(-0.8); // landing protection near the ground
                }
                // Flying into rising ground it climbs with it; throttle down still lands.
                if !self.workshop && i.throttle >= 0.0 && self.rising(target) {
                    climb = climb.max((CLEARANCE - agl) * 2.0);
                }
                // On the ground, throttle held down for a second stops the motors.
                if agl <= 0.002 && self.vel[2].abs() < 0.10 && thr < -0.6 {
                    self.ground_s += h;
                    if self.ground_s >= 1.0 {
                        self.touch_down(notes);
                        return;
                    }
                } else {
                    self.ground_s = 0.0;
                }
            }
            Phase::Landing => {
                target = stick(0.5);
                if self.reason == Reason::Home {
                    let pull = [-self.pos[0] * 0.5, -self.pos[1] * 0.5];
                    let k = (2.0 / pull[0].hypot(pull[1]).max(2.0)).min(1.0);
                    target = [target[0] + pull[0] * k, target[1] + pull[1] * k];
                }
                turn = i.yaw * MAX_YAW * 0.5;
                climb = if agl > 3.0 {
                    -2.0
                } else {
                    -(agl * 1.5 + 0.22).min(0.8)
                };
            }
            Phase::ForceLanding => climb = if agl > 3.0 { -2.5 } else { -1.0 },
            Phase::GoingHome => {
                if takes_over(i, self.gain(cfg)) {
                    self.phase = Phase::Flying;
                    notes.push(Note::info("Vuelta a casa cancelada"));
                } else {
                    (target, climb, turn) = self.homing();
                    if !self.workshop && agl < CLEARANCE {
                        climb = climb.max((CLEARANCE - agl) * 2.0);
                    }
                    let at_home = self.pos[0].hypot(self.pos[1]) < 0.8;
                    if at_home && self.vel[0].hypot(self.vel[1]) < 0.6 {
                        self.start_landing(Reason::Home);
                        notes.push(Note::info("En casa · Aterrizando"));
                    }
                }
            }
        }
        let hovering =
            self.phase == Phase::Flying && !i.moving() && agl >= SWAY_MIN_AGL && !self.in_contact();
        self.integrate(h, target, climb, turn, hovering, notes);
    }

    /// Whether the ground climbs where `target` (m/s) is taking the drone.
    fn rising(&self, target: [f64; 2]) -> bool {
        let here = self.ground();
        target != [0.0; 2]
            && [0.05, 0.5].into_iter().any(|secs| {
                let (e, n) = (
                    self.pos[0] + target[0] * secs,
                    self.pos[1] + target[1] * secs,
                );
                self.world.ground_h(e, n) > here + 0.002
            })
    }

    fn takeoff_climb(&mut self, h: f64) -> f64 {
        // With the vertical control at neutral, the remaining distance
        // of a first-order stop is v * (tau - h). Brake before the mark.
        let stopping = self.vel[2].max(0.) * (CLIMB_TAU - h);
        let left = self.takeoff_target - self.pos[2] - stopping;
        if left <= 0.004 {
            if self.vel[2] < 0.08 {
                self.phase = Phase::Flying;
            }
            return 0.;
        }
        (4.0 * left + 0.15).min(1.5)
    }

    /// RTH: climb to the return height, turn to home, cruise and brake over it.
    fn homing(&mut self) -> ([f64; 2], f64, f64) {
        let [e, n, up] = self.pos;
        if up < self.rth_alt - 0.5 {
            self.gohome_state = 3; // ASCENDING
            return ([0.0; 2], MAX_CLIMB, 0.0);
        }
        let climb = (self.rth_alt - up).clamp(-1.0, 1.0);
        let dist = e.hypot(n);
        if dist < 0.8 {
            self.gohome_state = 5; // BRAKING
            return ([0.0; 2], climb, 0.0);
        }
        let bearing = (-e).atan2(-n).to_degrees().rem_euclid(360.0);
        let err = (bearing - self.yaw + 540.0).rem_euclid(360.0) - 180.0;
        let aligned = if err.abs() < 30.0 { 1.0 } else { 0.15 };
        let speed = RTH_SPEED.min(dist * 0.5) * aligned;
        self.gohome_state = if dist < 10.0 { 5 } else { 4 }; // BRAKING / CRUISE
        (
            [-e / dist * speed, -n / dist * speed],
            climb,
            (err * 3.0).clamp(-90.0, 90.0),
        )
    }

    /// Battery and geofence rules of the engine, plus cancelling a landing with throttle.
    fn safety(&mut self, cfg: &SimConfig, i: &SimInput, notes: &mut Vec<Note>) {
        if self.phase == Phase::Landing {
            let limit = match self.reason {
                Reason::Battery | Reason::Geofence => 0.25,
                Reason::Pilot | Reason::Home => 0.5,
            };
            if self.throttle_stick(cfg, i) <= limit {
                self.cancel_armed = true;
            } else if self.cancel_armed {
                if self.reason == Reason::Battery {
                    self.batt_cancel_soc = Some(self.soc);
                }
                self.phase = Phase::Flying;
                self.reason = Reason::Pilot;
                notes.push(Note::info("Aterrizaje cancelado"));
            }
        }
        // A cancelled battery landing comes back 4 % later, or at 6 %.
        if let Some(c) = self.batt_cancel_soc {
            if self.soc <= c - 4.0 || self.soc <= 6.0 {
                self.batt_cancel_soc = None;
            }
        }
        if self.soc <= 3.0 && self.phase != Phase::ForceLanding {
            self.phase = Phase::ForceLanding;
            notes.push(Note::warn("Batería agotada · Aterrizando ya"));
            return;
        }
        // A whoop has neither: it only warns (by voltage and on the HUD) and the
        // pilot decides. The empty pack above still ends the flight.
        if self.profile.is_whoop() {
            return;
        }
        let cruising = matches!(self.phase, Phase::Flying | Phase::GoingHome);
        if cruising && self.batt_cancel_soc.is_none() && self.soc <= f64::from(cfg.batt_land_soc) {
            self.start_landing(Reason::Battery);
            notes.push(Note::warn("Aterrizando · Batería baja"));
            return;
        }
        // Height is watched always; distance needs GPS and a home point (as in the engine).
        // The app says the way back; here only the landing the pilot asked for.
        let [e, n, up] = self.pos;
        let gps = self.gps;
        let alt_max = cfg.geofence_alt_m.clamp(10.0, 120.0);
        let dist_max = cfg.geofence_dist_m.clamp(10.0, 200.0);
        let over = |by: f64| up > alt_max * by || (gps && e.hypot(n) > dist_max * by);
        if !over(1.0) {
            self.geo_cancelled = false;
        }
        // A return to home is already the way back: the fence only watches the pilot.
        if cfg.geofence_land && self.phase == Phase::Flying && over(1.2) && !self.geo_cancelled {
            self.geo_cancelled = true;
            self.start_landing(Reason::Geofence);
            notes.push(Note::warn("Aterrizando · Fuera de la geocerca"));
        }
    }

    /// The gain `pilot_channels` applied to what the app sends. Thresholds belong on the
    /// stick the pilot holds: on the scaled channel a low gain could never reach them.
    fn gain(&self, cfg: &SimConfig) -> f64 {
        if self.sport {
            crate::session::SPORT_GAIN
        } else {
            cfg.gain.max(0.1)
        }
    }

    fn throttle_stick(&self, cfg: &SimConfig, i: &SimInput) -> f64 {
        (i.throttle / crate::flight::throttle_gain(self.gain(cfg))).clamp(-1.0, 1.0)
    }

    fn start_landing(&mut self, reason: Reason) {
        self.phase = Phase::Landing;
        self.reason = reason;
        self.cancel_armed = false;
    }

    fn tick_gimbal(&mut self, h: f64, i: &SimInput) {
        if i.gimbal.abs() > 0.05 {
            self.gimbal = (self.gimbal + i.gimbal * 100.0 * h).clamp(-90.0, 60.0);
            self.gimbal_target = self.gimbal;
        } else {
            let step = 100.0 * h;
            self.gimbal += (self.gimbal_target - self.gimbal).clamp(-step, step);
        }
    }

    fn integrate(
        &mut self,
        h: f64,
        mut target: [f64; 2],
        mut climb: f64,
        mut turn: f64,
        hovering: bool,
        notes: &mut Vec<Note>,
    ) {
        let wind = self.wind();
        // Brake first, and only then hold the point where the aircraft came
        // to rest. Latching on stick release would pull it back several metres.
        let speed = self.vel[0].hypot(self.vel[1]);
        if self.gps && target == [0.; 2] && !self.in_contact() {
            if speed < 0.22 && self.hold.is_none() {
                self.hold = Some([self.pos[0], self.pos[1]]);
                self.hold_since = self.time;
            }
            if let Some(point) = self.hold {
                // A real hover drifts a few centimetres and corrects. Vertical and
                // yaw take the sway's rate, so their mean stays put.
                let fade = if hovering {
                    smoothstep(0.0, 2.0, self.time - self.hold_since)
                } else {
                    0.0
                };
                let scale = fade * if self.workshop { 1.0 / 3.0 } else { 1.0 };
                let (reach, yaw) = if self.still_air() {
                    (SWAY_CALM, SWAY_YAW_CALM)
                } else {
                    (SWAY_WIND, SWAY_YAW_WIND)
                };
                let ((now, now_yaw), (next, next_yaw)) = (sway(self.time), sway(self.time + h));
                climb += (next[2] - now[2]) / h * SWAY_UP * scale;
                turn += (next_yaw - now_yaw) / h * yaw * scale;
                target = std::array::from_fn(|i| {
                    (point[i] + now[i] * reach * scale - self.pos[i]).clamp(-0.65, 0.65)
                });
            }
        } else {
            self.hold = None;
        }
        // In ATTI the pilot commands airspeed, not ground speed.
        if !self.gps {
            for i in 0..2 {
                target[i] += wind[i];
            }
        }
        let braking = target[0] * self.vel[0] + target[1] * self.vel[1] < speed * speed;
        let cap = if self.workshop {
            3.2
        } else if self.sport {
            5.6
        } else if braking {
            5.1
        } else {
            MAX_ACCEL
        };
        let tau = if self.workshop { 0.32 } else { VELOCITY_TAU };
        let error = [target[0] - self.vel[0], target[1] - self.vel[1]];
        let gain = cap / error[0].hypot(error[1]).max(cap * tau);
        // The controller estimates the wind a little behind each gust.
        // Continuous crosswind should not turn into side slip during a pass.
        let lag = if self.hold.is_some() {
            WIND_LAG_HOVER_S
        } else {
            WIND_LAG_S
        };
        let breeze = self.breeze();
        let estimate = self.wind_estimate.get_or_insert(breeze);
        for (estimated, actual) in estimate.iter_mut().zip(wind) {
            *estimated += (actual - *estimated) * (1.0 - (-h / lag).exp());
        }
        let drag = |w: [f64; 2]| {
            let air = [self.vel[0] - w[0], self.vel[1] - w[1]];
            let k = 0.21 + 0.026 * air[0].hypot(air[1]);
            [k * air[0], k * air[1]]
        };
        let estimated = drag(*estimate);
        let resistance = drag(wind);
        let thrust = [
            error[0] * gain + estimated[0],
            error[1] * gain + estimated[1],
        ];
        let az = ((climb - self.vel[2]) / CLIMB_TAU).clamp(-4.3, 4.3);
        self.yaw_rate += (turn - self.yaw_rate) * (h / 0.15).min(1.0);
        self.yaw = (self.yaw + self.yaw_rate * h).rem_euclid(360.0);
        // The motor thrust is along body up. Filter the attitude, then use
        // that actual lean to accelerate, so a reversal has weight and lag.
        let (sy, cy) = self.yaw.to_radians().sin_cos();
        let fwd = thrust[0] * sy + thrust[1] * cy;
        let right = thrust[0] * cy - thrust[1] * sy;
        let vertical = G + az;
        let max_tilt = if self.sport { 35.0 } else { 30.0 };
        let target_pitch = (-fwd)
            .atan2(vertical)
            .to_degrees()
            .clamp(-max_tilt, max_tilt);
        let target_roll = right
            .atan2(vertical.hypot(fwd))
            .to_degrees()
            .clamp(-max_tilt, max_tilt);
        let response = 1.0 - (-h / 0.115).exp();
        self.pitch += (target_pitch - self.pitch) * response;
        self.roll += (target_roll - self.roll) * response;
        self.quat = quat_from_euler(self.yaw, self.pitch, self.roll);
        let up = quat_rot(self.quat, [0.0, 0.0, 1.0]);
        let effort = vertical / up[2].max(0.65);
        self.vel[0] += (up[0] * effort - resistance[0]) * h;
        self.vel[1] += (up[1] * effort - resistance[1]) * h;
        // A gust can lift the craft before the assisted controller catches
        // up. A steady updraft must not integrate into an endless climb.
        let updraft = self.updraft();
        let transient = self.wind_shadow.as_mut().map_or(0., |shadow| {
            shadow.compensated += (updraft - shadow.compensated) * (1. - (-h / 0.55).exp());
            updraft - shadow.compensated
        });
        self.vel[2] += (az + 0.58 * transient) * h;
        let load = (effort / G).powf(1.5)
            + 0.045 * speed
            + 0.10 * self.vel[2].max(0.0)
            + 0.0007 * self.yaw_rate.abs();
        self.assisted_load +=
            (0.46 * load.sqrt() - self.assisted_load) * (1.0 - (-h / 0.055).exp());
        self.advance(h, notes);
        if self.crashed() {
            return;
        }
        if self.pos[2] >= CEILING {
            self.pos[2] = CEILING;
            self.vel[2] = self.vel[2].min(0.0);
            if !self.ceiling_warned {
                self.ceiling_warned = true;
                notes.push(Note::warn("Altura máxima 120 m"));
            }
        } else if self.pos[2] < CEILING - 5.0 {
            self.ceiling_warned = false;
        }
        self.meet_ground(h, notes);
        if self.crashed() || self.phase == Phase::Landed {
            return;
        }
        if self.profile.is_whoop() {
            self.motors.assist(h, effort / G, &mut self.soc, notes);
        } else {
            self.soc = (self.soc - h * load * 100.0 / ENDURANCE_S).max(0.0);
        }
    }

    fn touch_down(&mut self, notes: &mut Vec<Note>) {
        self.reset_meteor(false);
        self.automatic_touchdown = self.automatic_landing();
        self.phase = Phase::Landed;
        self.reason = Reason::Pilot;
        self.pos[2] = self.landing_surface();
        self.vel = [0.0; 3];
        self.assisted_load = 0.0;
        self.hold = None;
        // The breeze changes while it waits on the ground: the next climb feels it afresh.
        self.wind_estimate = None;
        self.yaw_rate = 0.0;
        self.pitch = 0.0;
        self.roll = 0.0;
        self.quat = quat_from_euler(self.yaw, 0.0, 0.0);
        self.omega = [0.0; 3];
        self.ground_s = 0.0;
        notes.push(Note::info("Aterrizado · Motores parados"));
    }

    pub fn still_air(&self) -> bool {
        !self.wind_enabled()
    }

    pub fn set_wind(&mut self, on: bool) {
        if self.workshop {
            return;
        }
        self.wind_estimate = None;
        self.wind_shadow = None;
        if self.profile == SimProfile::MeteorElrs {
            self.meteor_wind = on;
        } else {
            self.outdoor_wind = on;
        }
    }

    /// Blow harder from now on, in m/s, or stop at zero. Unlike `set_wind`, nobody
    /// tells the controller: it finds out as late as with any other change of the air.
    pub fn set_gust(&mut self, speed: f64) {
        self.gust = if speed.is_finite() {
            speed.clamp(0.0, GUST_MAX)
        } else {
            0.0
        };
    }

    pub fn wind_enabled(&self) -> bool {
        !self.workshop
            && if self.profile == SimProfile::MeteorElrs {
                self.meteor_wind
            } else {
                self.outdoor_wind
            }
    }

    /// Sample shelter at 50 Hz, independently of the 1 kHz rotor loop.
    /// Only the strongest upwind obstruction contributes. Intersect the
    /// crown at flight height, so a clear pass above it feels the full wind.
    fn update_wind_shadow(&mut self) {
        if self.still_air() {
            self.wind_shadow = None;
            return;
        }
        let elapsed = self
            .wind_shadow
            .map_or(f64::INFINITY, |shadow| self.time - shadow.at);
        if elapsed < 0.02 - 1e-9 {
            return;
        }
        let [e, n, z] = self.pos;
        let speed = WIND[0].hypot(WIND[1]);
        let mut target = 0.0_f64;
        for tree in self.world.trees_near(e, n, 8.) {
            let (x, y) = (e - tree.e, n - tree.n);
            let along = (x * WIND[0] + y * WIND[1]) / speed;
            if !(0.0..8.).contains(&along) {
                continue;
            }
            let (cz, rz) = tree.crown();
            let h = z - tree.base;
            let slice = 1. - ((h - cz) / rz).powi(2);
            let radius = if slice > 0. {
                tree.crown_r * slice.sqrt()
            } else if (0.0..cz).contains(&h) {
                tree.trunk_r()
            } else {
                continue;
            };
            if radius <= 0. || along > 6. * radius {
                continue;
            }
            let across = (x * WIND[1] - y * WIND[0]).abs() / speed;
            let width = radius + 0.13 * along;
            let shadow = (1. - smoothstep(radius.min(4.), (6. * radius).min(8.), along))
                * (1. - smoothstep(0., width, across));
            target = target.max(0.6 * shadow);
        }
        let k = 1. - (-elapsed / 0.12).exp();
        let last = self.wind_shadow.unwrap_or_default();
        let field = WindShadow::relief(self.world, self.pos, self.time);
        self.wind_shadow = Some(WindShadow {
            at: self.time,
            canopy: last.canopy + (target - last.canopy) * k,
            terrain: std::array::from_fn(|i| last.terrain[i] + (field[i] - last.terrain[i]) * k),
            compensated: last.compensated,
        });
    }

    /// The breeze and, on top of it, the gust of a rehearsal.
    fn wind(&self) -> [f64; 2] {
        let [e, n] = self.breeze();
        [e + self.gust * DOWNWIND.0, n + self.gust * DOWNWIND.1]
    }

    fn updraft(&self) -> f64 {
        self.wind_shadow.map_or(0., |shadow| {
            if shadow.terrain[2] == 0. || self.still_air() {
                return 0.;
            }
            let [east, north] = self.free_breeze();
            east.hypot(north) * shadow.terrain[2]
        })
    }

    /// The actual local airflow at this step, in east, north, up m/s.
    pub fn local_air(&self) -> [f64; 3] {
        let [e, n] = self.wind();
        [e, n, self.updraft()]
    }

    /// The mean wind plus slow gusts, along and across it.
    fn breeze(&self) -> [f64; 2] {
        let [east, north] = self.free_breeze();
        let Some(shadow) = self.wind_shadow else {
            return [east, north];
        };
        let [along, cross, _] = shadow.terrain;
        if along == 0. && cross == 0. {
            return [east, north];
        }
        let (e, n) = DOWNWIND;
        let speed = east.hypot(north);
        [
            east + speed * (e * along - n * cross),
            north + speed * (n * along + e * cross),
        ]
    }

    fn free_breeze(&self) -> [f64; 2] {
        if self.still_air() {
            return [0.; 2];
        }
        // Seeded by simulation time and position. Replaying a checkpoint
        // reproduces the gust. The small quad is sheltered near the floor.
        let t = self.time + 0.022 * self.pos[0] + 0.013 * self.pos[1];
        let along = 1.2 * (0.37 * t).sin() + 0.6 * (1.13 * t + 1.0).sin();
        let across = 0.5 * (0.71 * t + 2.0).sin();
        let (de, dn) = DOWNWIND;
        let scale = if self.profile.is_whoop() {
            let agl = (self.pos[2] - self.ground()).max(0.0);
            let shelter = self.wind_shadow.map_or(0., |shadow| shadow.canopy);
            (0.10 + 0.90 * (1.0 - (-agl / 7.0).exp())) * (1. - shelter)
        } else {
            1.0
        };
        [
            (WIND[0] + along * de + across * dn) * scale,
            (WIND[1] + along * dn - across * de) * scale,
        ]
    }

    /// Writes the simulated telemetry. Until the pilot engages (or `hover_at_home`
    /// places the drone over the clearing), `s` stays as it was.
    pub fn write(&self, s: &mut Snapshot, cfg: &SimConfig) {
        if !self.engaged && !self.at_start {
            return;
        }
        let Some(mut o) = self.base.osd.clone() else {
            return;
        };
        let cos = self.home[0].to_radians().cos().max(0.01);
        let [e, n, up] = self.pos;
        let airborne = self.airborne();
        let speed = self.vel[0].hypot(self.vel[1]);
        if self.gps {
            o.lat = self.home[0] + n / M_PER_DEG;
            o.lon = self.home[1] + e / (M_PER_DEG * cos);
        }
        let agl = up - self.landing_surface();
        o.height_m = up;
        o.vgx = self.vel[1];
        o.vgy = self.vel[0];
        o.vgz = -self.vel[2];
        o.pitch = self.pitch;
        o.roll = self.roll;
        o.yaw = if self.yaw > 180.0 {
            self.yaw - 360.0
        } else {
            self.yaw
        };
        o.motor_on = airborne && !self.crashed();
        o.on_ground = !airborne || agl <= 0.05;
        o.in_air = airborne && agl > 0.05;
        o.flyc_state = match self.phase {
            Phase::TakingOff => 0x0B,
            Phase::Landing => 0x0C,
            Phase::ForceLanding => 0x21,
            Phase::GoingHome => 0x0F,
            _ if !self.gps => 0x01,
            _ if self.sport => 0x1F,
            _ => 0x06,
        };
        o.gohome_state = if self.phase == Phase::GoingHome {
            self.gohome_state
        } else {
            0
        };
        o.batt_req_land = self.soc <= f64::from(cfg.batt_land_soc);
        o.ultrasonic_m = (agl < 8.0).then_some(agl);
        s.dist_home_m = crate::telemetry::distance_to_home_m(Some(&o), s.home.as_ref());
        s.osd = Some(o);
        if let Some(b) = s.batt.as_mut() {
            b.soc = self.soc.round().clamp(0.0, 100.0) as u8;
            if self.profile.is_whoop() {
                b.cells = 1;
                b.full_mah = motors::CAPACITY_MAH;
                b.voltage_mv = (self.motors.volts * 1000.).round() as u32;
                b.current_ma = (self.motors.amps * 1000.).round() as i32;
            } else {
                b.cells = 2;
                b.full_mah = 1435;
                let hover_ma = f64::from(b.full_mah) * 3600. / ENDURANCE_S;
                let current = if airborne && !self.crashed() {
                    hover_ma * (self.assisted_load / 0.46).powi(2)
                } else {
                    0.
                };
                b.current_ma = current.round() as i32;
                b.voltage_mv = (2. * (3460. + 7.4 * self.soc) - 0.035 * current).round() as u32;
            }
            b.remain_mah = (f64::from(b.full_mah) * self.soc / 100.0) as u32;
        }
        s.gimbal = Some(GimbalPos {
            pitch: self.gimbal,
            roll: 0.0,
            yaw: 0.0,
        });
        s.speed_ms = Some(speed);
        s.vspeed_ms = Some(self.vel[2]);
        s.heading_deg = Some(self.yaw);
        // Avoid displaying 00:09 for 10 s after repeated 20 ms integration steps.
        s.flight_time_s = Some((self.flight_s * 1e9).round() / 1e9);
        s.session_age_s = Some(self.session_s);
        s.last_sticks = self.channels;
        s.sport_mode = self.sport;
        s.gain = if self.sport { 1.0 } else { cfg.gain };
        s.landing_active = self.phase == Phase::Landing && self.reason != Reason::Pilot;
        let asked = match self.phase {
            Phase::ForceLanding => self.soc > 3.0,
            phase => phase == Phase::Landing && self.reason == Reason::Pilot,
        };
        s.pilot_descent_age_s = asked.then_some(0.0);
        s.flew_this_session |= self.flew;
        s.pad_connected = true;
        s.takeoff_refusal.clear();
        let ticks = (self.time * 20.0) as u64;
        s.tx_packets = self.base.tx_packets + ticks;
        s.rx_packets = self.base.rx_packets + ticks * 3 / 2;
    }

    pub(crate) fn horizontal_velocity(&self) -> [f64; 2] {
        [self.vel[0], self.vel[1]]
    }

    /// Simulated ground velocity projected onto the aircraft's right axis.
    pub fn lateral_ground_speed(&self) -> f64 {
        let (sin, cos) = self.yaw.to_radians().sin_cos();
        cos * self.vel[0] - sin * self.vel[1]
    }

    pub fn pose(&self) -> Pose {
        Pose {
            e: self.pos[0],
            n: self.pos[1],
            up: self.pos[2],
            yaw: self.yaw,
            pitch: self.pitch,
            roll: self.roll,
            gimbal: self.gimbal,
            time: self.time,
            shake: if self.engaged && self.airborne() {
                1.0
            } else {
                0.0
            },
            home: self.home,
            ground: self.ground(),
            quat: self.quat,
            cam_tilt_deg: self.whoop_cam_tilt_deg,
            fov_h_deg: if self.profile.is_whoop() {
                self.whoop_fov_deg
            } else {
                NEO_FOV_DEG
            },
            profile: self.profile,
            workshop: self.workshop,
            interior: self.interior,
            jolt: self.jolt(),
        }
    }
}

/// The scripted 30 s of `--demo-bench`, as normalised sticks at `t` seconds: forward
/// from the clearing, a turn to face the track, a sideways pass beside the first hero
/// oak (its trunk crosses the track), a climb over the crowns and a slow turn.
pub fn bench_input(t: f64) -> SimInput {
    // (until, roll, pitch, throttle, yaw)
    const ROUTE: [(f64, f64, f64, f64, f64); 7] = [
        (2.0, 0.0, 0.0, 0.0, 0.0),
        (3.3, 0.0, 0.0, 0.0, -0.45),
        (4.5, 0.0, 0.28, 0.0, 0.0),
        (12.0, 0.35, 0.0, 0.0, 0.0),
        (13.0, 0.0, 0.0, 0.0, 0.0),
        (19.0, 0.0, 0.14, 0.8, 0.0),
        (f64::INFINITY, 0.0, 0.21, 0.0, 0.3),
    ];
    let &(_, roll, pitch, throttle, yaw) = ROUTE
        .iter()
        .find(|r| t < r.0)
        .unwrap_or(&ROUTE[ROUTE.len() - 1]);
    let ch = crate::flight::axis;
    SimInput::from_channels([ch(roll), ch(pitch), ch(throttle), ch(yaw)], 0.0)
}

// ---------------------------------------------------------------------------
// FPV camera
// ---------------------------------------------------------------------------

const HAZE: [f64; 3] = [218.0, 222.0, 222.0];
const ZENITH: [f64; 3] = [46.0, 102.0, 162.0];
const FOG_M: f64 = 420.0;
/// Over the aerial photo the air is clearer: the real landscape reaches further.
const FOG_PHOTO_M: f64 = 1100.0;
/// A glancing pixel is filtered over at most this many times its width.
const ANISO: f64 = 4.0;
/// Radius of the take-off pad, painted over the photo too.
const PAD_R: f64 = 2.3;
const SUN: [f64; 3] = crate::demo_world::SUN;
/// A guarded rotor can pass a few centimetres from a leg or a branch.
const NEAR: f64 = 0.02;
/// Trees farther than this are left to the photo (the CPU camera's budget).
const TREE_DRAW_M: f64 = 260.0;
/// March one ray in this many (each axis) and refine at the silhouette.
const COARSE: usize = 4;
/// Asphalt road running east-west, north of home.
const ROAD_Y: f64 = 32.0;
/// Field grid, turned 17° so the furrows do not line up with north.
const FIELD_SIN: f64 = 0.292_371_7;
const FIELD_COS: f64 = 0.956_304_8;
const FIELD: [f64; 2] = [52.0, 37.0];
const TREE_GRID: f64 = 6.0;
const TREE_RANGE: f64 = 170.0;

/// Where the FPV camera is and where it looks: position (east, north, up from home),
/// forward, right and up unit vectors. Both cameras, CPU and GPU, start from it.
#[derive(Clone, Copy, Debug)]
pub struct View {
    pub pos: [f64; 3],
    pub f: [f64; 3],
    pub r: [f64; 3],
    pub u: [f64; 3],
}

impl View {
    /// Camera orientation: fixed to the body (tilted up by `cam_tilt_deg`, no gimbal)
    /// for whoop profiles, or Neo's stabilised gimbal for the assisted profile.
    pub fn new(p: &Pose) -> Self {
        // Keep the lens inside the contact sphere, including beneath furniture.
        let height = if p.profile.is_whoop() { 0.022 } else { 0.032 };
        let pos = [p.e, p.n, p.up.max(p.ground) + height];
        if p.profile.is_whoop() {
            let q_cam = quat_mul(quat_norm(p.quat), quat_axis_x(p.cam_tilt_deg.to_radians()));
            return Self {
                pos,
                f: quat_rot(q_cam, [0.0, 1.0, 0.0]),
                r: quat_rot(q_cam, [1.0, 0.0, 0.0]),
                u: quat_rot(q_cam, [0.0, 0.0, 1.0]),
            };
        }
        // The gimbal stabilises pitch. Horizon correction absorbs the first
        // 30° of bank, but it cannot hide a roll after a hard strike.
        let wobble = p.shake * 0.045;
        let (knock_pitch, knock_roll) = (std::f64::consts::TAU * 12.0 * p.time).sin_cos();
        let pitch = (p.gimbal + p.pitch - p.pitch.clamp(-30., 30.)
            + wobble * (5.1 * p.time).sin()
            + p.jolt * knock_pitch)
            .clamp(-90.0, 60.0);
        let roll =
            p.roll - p.roll.clamp(-30., 30.) + wobble * (7.3 * p.time).sin() + p.jolt * knock_roll;
        let (sy, cy) = p.yaw.to_radians().sin_cos();
        let (sp, cp) = pitch.to_radians().sin_cos();
        let (sr, cr) = roll.to_radians().sin_cos();
        let r0 = [cy, -sy, 0.0];
        let u0 = [-sy * sp, -cy * sp, cp];
        Self {
            pos,
            f: [sy * cp, cy * cp, sp],
            r: std::array::from_fn(|k| r0[k] * cr - u0[k] * sr),
            u: std::array::from_fn(|k| u0[k] * cr + r0[k] * sr),
        }
    }
}

struct Camera {
    pos: [f64; 3],
    f: [f64; 3],
    r: [f64; 3],
    u: [f64; 3],
    /// Tangent units per pixel.
    k: f64,
    w: f64,
    h: f64,
}

impl Camera {
    fn new(p: &Pose, w: u32, h: u32) -> Self {
        let View { pos, f, r, u } = View::new(p);
        Self {
            pos,
            f,
            r,
            u,
            k: 2.0 * p.hfov_tan() / f64::from(w),
            w: f64::from(w),
            h: f64::from(h),
        }
    }

    /// The ray (not normalised) through the centre of pixel (x, y).
    fn ray(&self, x: f64, y: f64) -> [f64; 3] {
        let sx = (x + 0.5 - self.w / 2.0) * self.k;
        let sy = (self.h / 2.0 - y - 0.5) * self.k;
        std::array::from_fn(|i| self.f[i] + self.u[i] * sy + self.r[i] * sx)
    }

    /// The camera's right on the ground plane: billboards stay upright when it rolls.
    fn flat_right(&self) -> [f64; 2] {
        let len = self.f[0].hypot(self.f[1]);
        if len < 1e-3 {
            [self.r[0], self.r[1]]
        } else {
            [self.f[1] / len, -self.f[0] / len]
        }
    }

    /// Screen position and depth of a world point; None behind the camera.
    fn project(&self, q: [f64; 3]) -> Option<(f32, f32, f64)> {
        let v = [q[0] - self.pos[0], q[1] - self.pos[1], q[2] - self.pos[2]];
        let z = dot(v, self.f);
        if z < NEAR {
            return None;
        }
        let sx = dot(v, self.r) / z / self.k;
        let sy = dot(v, self.u) / z / self.k;
        Some(((self.w / 2.0 + sx) as f32, (self.h / 2.0 - sy) as f32, z))
    }
}

/// One FPV frame (RGB24) seen from `p`, over the aerial photo when home is on it.
/// With `world`, the ground has its relief and the trees are drawn solid (trunks as
/// branching cylinders, crowns as overlapping clumps of foliage).
pub fn render(p: &Pose, w: u32, h: u32, photo: Option<&Photo>, world: Option<&World>) -> RgbFrame {
    let (w, h) = (w.max(2), h.max(2));
    if p.workshop {
        return crate::demo_workshop::render(p, w, h);
    }
    let cam = Camera::new(p, w, h);
    let photo = photo.and_then(|ph| ph.around(p.home));
    let Some(mut px) = Pixmap::new(w, h) else {
        return RgbFrame {
            rgb: vec![0; (w * h * 3) as usize].into(),
            width: w,
            height: h,
        };
    };
    let scene = world.map(|world| {
        let mut sc = Scene {
            world,
            trees: visible_trees(&cam, world),
            slope: world.max_slope() * 1.42 + 0.01,
            range: world.height_range(),
            coarse: Vec::new(),
            coarse_w: w as usize / COARSE + 2,
        };
        sc.coarse = coarse_depths(&cam, &sc, h as usize / COARSE + 2);
        sc
    });
    paint_world(
        &cam,
        p.time,
        photo.as_ref(),
        scene.as_ref(),
        px.data_mut(),
        w as usize,
        h as usize,
    );
    if photo.is_none() && world.is_none() {
        paint_trees(&cam, &mut px);
    }
    let rgb = px
        .data()
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|c| [c[0], c[1], c[2]])
        .collect::<Vec<_>>();
    RgbFrame {
        rgb: rgb.into(),
        width: w,
        height: h,
    }
}

/// The world the CPU camera draws: relief to march and the trees in sight.
struct Scene<'a> {
    world: &'a World,
    trees: Vec<VisTree>,
    /// Bound on the ground's rise per metre, bilinear diagonals included.
    slope: f64,
    range: (f64, f64),
    /// Ground for every `COARSE`-th ray, row-major. Infinite depth is sky.
    coarse: Vec<GroundHit>,
    coarse_w: usize,
}

type GroundHit = (f64, [f64; 3]);

impl Scene<'_> {
    fn trace(&self, cam: &Camera, d: [f64; 3], from: f64) -> Option<GroundHit> {
        let t = march(self, cam.pos, d, from)?;
        Some((
            t,
            self.world
                .normal(cam.pos[0] + t * d[0], cam.pos[1] + t * d[1]),
        ))
    }

    /// Interpolate reciprocal depth (exact for a plane) and slope within a
    /// small patch of continuous relief. At ridges or the skyline, trace this
    /// pixel independently so the ground cannot bridge the gap.
    fn ground_at(&self, cam: &Camera, x: usize, y: usize, d: [f64; 3]) -> Option<GroundHit> {
        let w = self.coarse_w;
        let i = (y / COARSE) * w + x / COARSE;
        let (a, b, c, e) = (
            self.coarse[i],
            self.coarse[i + 1],
            self.coarse[i + w],
            self.coarse[i + w + 1],
        );
        let near = a.0.min(b.0).min(c.0).min(e.0);
        if !near.is_finite() {
            return if d[2] > 0. && d[2] * d[2] > 0.0004 * (d[0] * d[0] + d[1] * d[1]) {
                None
            } else {
                self.trace(cam, d, 0.0)
            };
        }
        let far = a.0.max(b.0).max(c.0).max(e.0);
        if near <= 0.0 || far > near * 1.12 {
            return self.trace(cam, d, near * 0.92);
        }
        let u = (x % COARSE) as f64 / COARSE as f64;
        let v = (y % COARSE) as f64 / COARSE as f64;
        let blend = |p, q, r, s| {
            let top = p + u * (q - p);
            let bottom = r + u * (s - r);
            top + v * (bottom - top)
        };
        let depth = 1.0 / blend(1.0 / a.0, 1.0 / b.0, 1.0 / c.0, 1.0 / e.0);
        let normal = std::array::from_fn(|k| blend(a.1[k], b.1[k], c.1[k], e.1[k]));
        Some((depth, normal))
    }
}

/// One branch or leaf cluster, projected once for all scanlines. In its local
/// coordinates the ray intersects a vertical cylinder (stretch = 0) or sphere.
struct VisTree {
    origin: [f64; 3],
    c: f64,
    r2: f64,
    stretch: f64,
    slope: [f64; 2],
    z: f64,
    half_h: f64,
    tint: [f64; 3],
    near: f64,
    x0: usize,
    x1: usize,
    y0: usize,
    y1: usize,
}

/// Sky and ground, one ray per pixel (against the flat plane, or marched over the
/// relief), then the trees with a depth test, in bands of rows.
fn paint_world(
    cam: &Camera,
    time: f64,
    photo: Option<&Placed>,
    scene: Option<&Scene>,
    data: &mut [u8],
    w: usize,
    h: usize,
) {
    // Narrow bands share the work on a mixed CPU. A quarter of the picture
    // can be empty sky while the next quarter contains most of a tree.
    let workers = threads().min(h);
    let band = h.div_ceil(workers * 8).max(1);
    let jobs = Mutex::new(data.chunks_mut(band * w * 4).enumerate());
    std::thread::scope(|s| {
        for _ in 0..workers {
            s.spawn(|| loop {
                let job = crate::sync::lock(&jobs).next();
                let Some((k, rows)) = job else { break };
                paint_rows(cam, time, photo, scene, rows, w, k * band);
            });
        }
    });
}

fn paint_rows(
    cam: &Camera,
    time: f64,
    photo: Option<&Placed>,
    scene: Option<&Scene>,
    rows: &mut [u8],
    w: usize,
    y0: usize,
) {
    let fog = if photo.is_some() { FOG_PHOTO_M } else { FOG_M };
    // Distance along each pixel's ray to what it shows (the trees' depth test).
    let mut depth = vec![f64::INFINITY; w];
    for (dy, line) in rows.chunks_exact_mut(w * 4).enumerate() {
        let y = y0 + dy;
        for x in 0..w {
            let d = cam.ray(x as f64, y as f64);
            let len = dot(d, d).sqrt();
            let hit = match scene {
                Some(sc) => sc.ground_at(cam, x, y, d),
                None => (d[2] < -1e-4 * len).then(|| (-cam.pos[2] / d[2], [0.0, 0.0, 1.0])),
            };
            depth[x] = f64::INFINITY;
            let c = match hit {
                None => sky(d, len, cam.pos, time),
                Some((t, nrm)) => {
                    depth[x] = t;
                    let dist = t * len;
                    let (e, n) = (cam.pos[0] + t * d[0], cam.pos[1] + t * d[1]);
                    let site = scene.map(|s| s.world.landscape()).unwrap_or_default();
                    let g = match photo {
                        _ if site != demo_world::Landscape::Encinar
                            && e * e + n * n >= PAD_R * PAD_R =>
                        {
                            let grain = value_noise(e * 0.49, n * 0.49) - 0.5;
                            let z = cam.pos[2] + t * d[2];
                            site.pigment(z, nrm[2], grain)
                                .map(|c| c * (1. + 0.16 * grain))
                        }
                        Some(ph) if e * e + n * n >= PAD_R * PAD_R => {
                            // Ground under the pixel: its width across the ray, longer
                            // along it at a glancing angle.
                            let across = dist * cam.k / len;
                            let facing = (-dot(d, nrm) / len).max(1e-3);
                            photo_ground(ph, e, n, across.max(across / facing / ANISO))
                        }
                        _ => ground(e, n, dist),
                    };
                    // Slopes facing the sun brighter, the others darker; flat stays as is.
                    let sun = site.sun();
                    let lit = (0.55 + 0.45 * dot(nrm, sun).max(0.0)) / (0.55 + 0.45 * sun[2]);
                    let shadow = if t < 8.0 { ground_shadow(d, t) } else { 0. };
                    mix(
                        shade(g, lit * (1. - shadow) - 1.),
                        HAZE,
                        1.0 - (-dist / fog).exp(),
                    )
                }
            };
            line[x * 4..x * 4 + 4].copy_from_slice(&[c[0] as u8, c[1] as u8, c[2] as u8, 255]);
        }
        if let Some(sc) = scene {
            for v in sc.trees.iter().filter(|v| (v.y0..=v.y1).contains(&y)) {
                for x in v.x0..=v.x1.min(w - 1) {
                    if depth[x] <= v.near {
                        continue;
                    }
                    let d = cam.ray(x as f64, y as f64);
                    let Some((t, color)) = v.sample(cam, d, depth[x]) else {
                        continue;
                    };
                    depth[x] = t;
                    let c = mix(color, HAZE, 1.0 - (-t * dot(d, d).sqrt() / FOG_M).exp());
                    line[x * 4..x * 4 + 3].copy_from_slice(&[c[0] as u8, c[1] as u8, c[2] as u8]);
                }
            }
        }
    }
}

/// Project the aircraft along the same sun direction used for the trees.
/// The penumbra broadens and fades as the aircraft leaves the ground.
fn ground_shadow(ray: [f64; 3], distance: f64) -> f64 {
    let vertical = -ray[2] * distance;
    if !(0.0..5.0).contains(&vertical) {
        return 0.;
    }
    let x = ray[0] * distance + SUN[0] * vertical / SUN[2];
    let y = ray[1] * distance + SUN[1] * vertical / SUN[2];
    let radius = DRONE_R + 0.042 * vertical;
    let r2 = x * x + 0.75 * y * y;
    if r2 >= radius * radius {
        return 0.;
    }
    let cover = 1.0 - smoothstep(0.06 * DRONE_R * DRONE_R, radius * radius, r2);
    0.44 * cover * (1.0 - smoothstep(0., 5., vertical))
}

/// How far along `d` (not normalised) the ray from `o` meets the ground. Steps are as
/// long as the slope bound allows, so no hill is stepped over, but at least 2 % of the
/// way so far (a pixel there is wider than what that could skip); then a few halvings.
fn march(sc: &Scene, o: [f64; 3], d: [f64; 3], from: f64) -> Option<f64> {
    if sc.world.landscape() != demo_world::Landscape::Encinar {
        return sc.world.landscape_ray(o, d);
    }
    let gap = |t: f64| o[2] + t * d[2] - sc.world.ground_h(o[0] + t * d[0], o[1] + t * d[1]);
    // The fastest the gap to the ground can close, per unit of t.
    let close = sc.slope * (d[0] * d[0] + d[1] * d[1]).sqrt() - d[2];
    if close <= 0.0 {
        return None;
    }
    // A start already under the ground was too far: march from the camera instead.
    let (mut t, mut g) = (from, gap(from));
    if g <= 0.0 && from > 0.0 {
        (t, g) = (0.0, gap(0.0));
    }
    if g <= 0.0 {
        return Some(0.0);
    }
    for _ in 0..64 {
        let step = (g / close).max(0.01 + 0.02 * t);
        let next = t + step;
        let gn = gap(next);
        if gn <= 0.0 {
            let (mut lo, mut hi) = (t, next);
            for _ in 0..6 {
                let mid = 0.5 * (lo + hi);
                if gap(mid) > 0.0 {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            return Some(hi);
        }
        (t, g) = (next, gn);
        if g < 0.005 {
            return Some(t);
        }
        // Rising above every hill: it is sky from here on.
        if d[2] >= 0.0 && o[2] + t * d[2] > sc.range.1 {
            return None;
        }
        // Beyond the relief grid the ground is flat at the edge height.
        if t > 1800.0 {
            break;
        }
    }
    if d[2] < -1e-5 {
        let h = sc.world.ground_h(o[0] + t * d[0], o[1] + t * d[1]);
        let rest = (o[2] + t * d[2] - h) / -d[2];
        if rest >= 0.0 {
            return Some(t + rest);
        }
        return Some(t);
    }
    None
}

fn threads() -> usize {
    std::thread::available_parallelism().map_or(1, |n| n.get().clamp(1, 4))
}

/// The march of every `COARSE`-th ray, from the camera, in bands of rows.
fn coarse_depths(cam: &Camera, sc: &Scene, rows: usize) -> Vec<GroundHit> {
    let cw = sc.coarse_w;
    let mut out = vec![(f64::INFINITY, [0.0; 3]); cw * rows];
    let band = rows.div_ceil(threads()).max(1);
    std::thread::scope(|s| {
        for (k, chunk) in out.chunks_mut(band * cw).enumerate() {
            s.spawn(move || {
                for (i, t) in chunk.iter_mut().enumerate() {
                    let (x, y) = (i % cw * COARSE, (k * band + i / cw) * COARSE);
                    let d = cam.ray(x as f64, y as f64);
                    if let Some(hit) = sc.trace(cam, d, 0.0) {
                        *t = hit;
                    }
                }
            });
        }
    });
    out
}

/// Spawn detail in two bands, growing it out of the parent crown rather
/// than swapping the whole silhouette at a fixed distance.
fn visible_trees(cam: &Camera, world: &World) -> Vec<VisTree> {
    let mut parts = Vec::new();
    for t in world.trees_near(cam.pos[0], cam.pos[1], TREE_DRAW_M) {
        let (cz, rz) = t.crown();
        let delta = [t.e - cam.pos[0], t.n - cam.pos[1], t.base + cz - cam.pos[2]];
        let dist = dot(delta, delta).sqrt();
        let r = t.crown_r;
        if dist > TREE_DRAW_M || dot(delta, cam.f) < -t.height - r {
            continue;
        }
        // Past 60 m a bush a few pixels wide is left to the photo underneath.
        if t.kind == demo_world::Kind::Matorral && dist > 60.0 && r < 3.0 * dist * cam.k {
            continue;
        }
        let mut add = |center, radius, height, slope, bark, tint| {
            if let Some(part) = VisTree::project(cam, center, radius, height, slope, bark, tint) {
                parts.push(part);
            }
        };
        let trunk = t.trunk_r();
        let z = t.base + cz;
        let bark_tint = [84.0, 62.0, 45.0];
        if trunk > 0.0 {
            add(
                [t.e, t.n, t.base + cz * 0.5 - 0.1],
                trunk,
                cz * 0.5 + 0.1,
                [0.0; 2],
                true,
                bark_tint,
            );
        }
        let base = match t.kind {
            demo_world::Kind::Encina => [84.0, 98.0, 48.0],
            demo_world::Kind::Pino | demo_world::Kind::Fir => [54.0, 81.0, 53.0],
            demo_world::Kind::Matorral => [112.0, 112.0, 60.0],
        };
        let rand = |i| unit(hash(i, i64::from(t.seed)));
        let tint = shade(base, 0.26 * (rand(0) - 0.5));
        // A bush is about half an oak across, so it loses its leaves at half the
        // distance: the thicket has thousands of them.
        let lod = if trunk == 0.0 { 2.0 * dist } else { dist };
        let detail = 1.0 - smoothstep(48.0, 92.0, lod);
        let fine = 1.0 - smoothstep(18.0, 36.0, lod);
        let core_h = if trunk == 0.0 {
            rz
        } else {
            rz * (1.0 - 0.20 * detail)
        };
        let center_z = if trunk == 0.0 {
            z
        } else {
            z + 0.12 * rz * detail
        };
        add(
            [t.e, t.n, center_z],
            r * (1.0 - 0.34 * detail),
            core_h,
            [0.0; 2],
            false,
            tint,
        );
        if detail == 0.0 {
            continue;
        }
        let turn = std::f64::consts::TAU * rand(1);
        for i in 0..6 {
            let angle = turn + i as f64 * std::f64::consts::TAU / 6.0 + 0.38 * rand(10 + i);
            let (sy, sx) = angle.sin_cos();
            let reach = r * detail * (0.53 + 0.12 * rand(20 + i));
            let (x, y) = (reach * sx, reach * sy);
            let h = z + rz * detail * (0.52 * rand(30 + i) - 0.34);
            let radius = r * (0.37 + 0.13 * rand(40 + i));
            let size_z = rz * (0.46 + 0.24 * rand(50 + i));
            let color = shade(tint, 0.26 * (rand(60 + i) - 0.5));
            add(
                [t.e + x, t.n + y, h],
                radius,
                size_z,
                [0.0; 2],
                false,
                color,
            );
            if fine > 0.0 {
                // Outlying sprays, varied in height and separated by glimpses of sky.
                let side = (rand(70 + i) - 0.5) * radius;
                add(
                    [
                        t.e + x + 0.47 * radius * sx - side * sy,
                        t.n + y + 0.47 * radius * sy + side * sx,
                        h + (1.6 * rand(80 + i) - 0.9) * size_z,
                    ],
                    radius * 0.55 * fine,
                    size_z * 0.52 * fine,
                    [0.0; 2],
                    false,
                    color,
                );
            }
            if trunk > 0.0 {
                // The fork starts below the canopy and ends inside this particular cluster.
                let start = t.base + cz - rz * (1.04 + 0.23 * rand(90 + i));
                let rise = h - start;
                add(
                    [t.e + x * 0.5, t.n + y * 0.5, start + rise * 0.5],
                    trunk * (0.40 + 0.20 * rand(100 + i)) * detail,
                    rise * 0.5,
                    [x / rise, y / rise],
                    true,
                    bark_tint,
                );
            }
        }
    }
    // A front-to-back depth test skips the expensive leaf shader behind opaque pixels.
    parts.sort_unstable_by(|a, b| a.near.total_cmp(&b.near));
    parts
}

impl VisTree {
    fn project(
        cam: &Camera,
        center: [f64; 3],
        radius: f64,
        half_h: f64,
        slope: [f64; 2],
        bark: bool,
        tint: [f64; 3],
    ) -> Option<Self> {
        if radius < 0.004 || half_h < 0.004 {
            return None;
        }
        // Reject parts outside the frustum before projecting the corners.
        // A tree beside the camera can straddle the near plane while lying
        // completely off screen. Such a part must not cost a full-screen pass.
        let delta = std::array::from_fn(|i| center[i] - cam.pos[i]);
        let depth = dot(delta, cam.f);
        let extent = |axis: [f64; 3]| {
            radius * (axis[0].abs() + axis[1].abs())
                + half_h * (axis[2] + slope[0] * axis[0] + slope[1] * axis[1]).abs()
        };
        let far = depth + extent(cam.f);
        if far < NEAR
            || dot(delta, cam.r).abs() > far * cam.k * cam.w * 0.5 + extent(cam.r)
            || dot(delta, cam.u).abs() > far * cam.k * cam.h * 0.5 + extent(cam.u)
        {
            return None;
        }
        let mut bounds = [f64::MAX, f64::MIN, f64::MAX, f64::MIN];
        let mut count = 0;
        for i in 0..8 {
            let dz = if i & 4 == 0 { -half_h } else { half_h };
            let corner = [
                center[0] + slope[0] * dz + if i & 1 == 0 { -radius } else { radius },
                center[1] + slope[1] * dz + if i & 2 == 0 { -radius } else { radius },
                center[2] + dz,
            ];
            if let Some((x, y, _)) = cam.project(corner) {
                count += 1;
                bounds[0] = bounds[0].min(f64::from(x));
                bounds[1] = bounds[1].max(f64::from(x));
                bounds[2] = bounds[2].min(f64::from(y));
                bounds[3] = bounds[3].max(f64::from(y));
            }
        }
        if count == 0 {
            return None;
        }
        let [x0, x1, y0, y1] = if count == 8 {
            bounds
        } else {
            [0.0, cam.w, 0.0, cam.h]
        };
        if x1 < 0.0 || y1 < 0.0 || x0 > cam.w || y0 > cam.h {
            return None;
        }
        let stretch = if bark { 0.0 } else { radius / half_h };
        let z = center[2] - cam.pos[2];
        let origin = [
            cam.pos[0] - center[0] + slope[0] * z,
            cam.pos[1] - center[1] + slope[1] * z,
            -z * stretch,
        ];
        let r2 = radius * radius;
        let c = dot(origin, origin) - r2;
        Some(Self {
            origin,
            c,
            r2,
            stretch,
            slope,
            z,
            half_h,
            tint,
            // A conservative depth bound also covers leaning trunks and
            // crowns viewed from above. This is used to skip occluded rays.
            near: depth - extent(cam.f),
            x0: x0 as usize,
            x1: x1.ceil().min(cam.w - 1.0) as usize,
            y0: y0 as usize,
            y1: y1.ceil().min(cam.h - 1.0) as usize,
        })
    }

    fn sample(&self, cam: &Camera, d: [f64; 3], depth: f64) -> Option<(f64, [f64; 3])> {
        let dir = [
            d[0] - self.slope[0] * d[2],
            d[1] - self.slope[1] * d[2],
            d[2] * self.stretch,
        ];
        let b = dot(self.origin, dir);
        if b >= 0.0 || self.c <= 0.0 {
            return None;
        }
        let a = dot(dir, dir);
        let disc = b * b - a * self.c;
        if disc <= 0.0 || a < 1e-12 {
            return None;
        }
        let t = (-b - disc.sqrt()) / a;
        if t >= depth || (t * d[2] - self.z).abs() > self.half_h {
            return None;
        }
        let q = [
            self.origin[0] + t * dir[0],
            self.origin[1] + t * dir[1],
            self.origin[2] + t * dir[2],
        ];
        let n = [
            q[0],
            q[1],
            q[2] * self.stretch - self.slope[0] * q[0] - self.slope[1] * q[1],
        ];
        let sun = dot(n, SUN) / dot(n, n).sqrt();
        let [x, y, z] = std::array::from_fn(|i| cam.pos[i] + t * d[i]);
        if self.stretch == 0.0 {
            // Long, twisting splits in the bark. Fade the small flakes
            // before a pixel covers more than one, to avoid shimmer.
            let foot = t * cam.k;
            let warp = value_noise(5. * x + 6. * y, z * 1.8);
            let ridge = value_noise(18.0 * x + 24.0 * y + 2. * warp, z * 3.5) - 0.5;
            let mut detail = 0.;
            if foot < 0.036 {
                let fissure = value_noise(43.0 * x - 32.0 * y + 3. * warp, z * 6.0);
                detail = (0.16 - 0.36 * (1. - smoothstep(0.18, 0.53, fissure)))
                    * (1. - smoothstep(0.006, 0.036, foot));
                if foot < 0.012 {
                    let grain = value_noise(145.0 * x + 87.0 * y, z * 108.0);
                    detail += (grain - 0.5) * 0.32 * (1. - smoothstep(0.002, 0.012, foot));
                }
            }
            let base = 1.0 - smoothstep(0., 0.65, t * d[2] - self.z + self.half_h);
            return Some((
                t,
                shade(
                    self.tint,
                    0.52 * sun.max(0.0) - 0.25 + 0.48 * ridge + detail - 0.27 * base,
                ),
            ));
        }
        // All texture coordinates are anchored in the scene. The coarse pattern
        // breaks the outline; the finest layer fades out before it can shimmer.
        let u = x + 0.53 * y + 0.34 * z;
        let v = z + 0.62 * y - 0.32 * x;
        let patch = value_noise(u * 2.35, v * 2.65) - 0.5;
        let tuft = value_noise((x + z) * 6.5, (y - z) * 6.5) - 0.5;
        let foot = t * cam.k;
        let leaf = if foot < 0.085 {
            // Blend adjacent slices of a 3D field. A single projected texture
            // stretches into streaks where a clump curves away from the camera.
            let layer = z * 17.0;
            let slice = layer.floor();
            let at = |i| value_noise(x * 18.0 + i * 31.0, y * 22.0 - i * 17.0);
            let a = at(slice);
            let b = at(slice + 1.0);
            let noise = a + (b - a) * smoothstep(0.0, 1.0, layer - slice);
            (noise - 0.5) * (1.0 - smoothstep(0.018, 0.085, foot))
        } else {
            0.0
        };
        let edge = disc / (a * self.r2);
        let texture = 0.55 * patch + 0.68 * tuft + 0.80 * leaf;
        if edge < 0.22 - texture * 0.86 {
            return None;
        }
        let lit = (0.22 + 0.73 * sun + texture * 0.66).clamp(0.0, 1.0);
        let light = 0.48 + 0.89 * lit + 0.42 * texture;
        let color = [
            self.tint[0] * light * (0.83 + 0.35 * lit),
            self.tint[1] * light,
            self.tint[2] * light * (1.36 - 0.48 * lit),
        ];
        Some((t, color))
    }
}

/// Keep the aerial photo's trails and shadows. Add rough dry pasture and flecks
/// of straw only where a projected pixel resolves them.
fn photo_ground(ph: &Placed, e: f64, n: f64, foot: f64) -> [f64; 3] {
    let c = ph.ground(e, n, foot);
    let zoom = 1.0 - smoothstep(0.018, ph.finest_m(), foot);
    if zoom <= 0.0 {
        return c;
    }
    let patch = value_noise(e * 2.1, n * 2.1) - 0.5;
    let grain = value_noise((e + n) * 8.5, (n - e) * 11.5) - 0.5;
    let straw = if foot < 0.075 {
        (value_noise(e * 34.0 + n * 12.0, n * 21.0 - e * 8.0) - 0.5)
            * (1.0 - smoothstep(0.018, 0.075, foot))
    } else {
        0.0
    };
    let pasture = 1.0 - smoothstep(172.0, 217.0, c[1]);
    let light = (0.16 * patch + 0.23 * grain + 0.33 * straw) * (0.45 + 0.55 * pasture);
    let warm = (0.025 + 0.09 * patch) * pasture;
    [
        c[0] * (1.0 + zoom * (light + warm)),
        c[1] * (1.0 + zoom * light),
        c[2] * (1.0 + zoom * (light - warm * 1.65)),
    ]
}

fn sky(d: [f64; 3], len: f64, pos: [f64; 3], time: f64) -> [f64; 3] {
    let el = (d[2] / len).max(0.0);
    let mut c = mix(HAZE, ZENITH, el.sqrt());
    // Broad soft-edged cloud banks. Fade toward the horizon instead of
    // projecting a stack of narrow white streaks at grazing incidence.
    if el > 0.04 {
        let t = 700.0 / d[2];
        let x = (pos[0] + t * d[0] + time * 3.0) / 650.0;
        let y = (pos[1] + t * d[1] + time) / 650.0;
        let cloud = 0.57 * value_noise(x, y)
            + 0.28 * value_noise(2.4 * x + 1.6 * y, 2.4 * y - 1.6 * x)
            + 0.15 * value_noise(x * 7.5, y * 7.5);
        let cover = smoothstep(0.47, 0.77, cloud) * smoothstep(0.04, 0.32, el);
        c = mix(c, [248.0, 244.0, 233.0], cover * 0.71);
    }
    let s = (dot(d, SUN) / len).max(0.0);
    let glow = s.powi(128) * 0.93 + s.powi(8) * 0.24;
    mix(c, [255.0, 246.0, 224.0], glow.min(1.0))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Pasture,
    Wheat,
    Plowed,
    Crop,
    Dry,
    Forest,
}

struct Cell {
    kind: Kind,
    hash: u32,
    /// Position inside the field (m, along the rotated grid).
    local: [f64; 2],
    /// Distance to the nearest field edge (m).
    edge: f64,
}

fn cell(x: f64, y: f64) -> Cell {
    let u = x * FIELD_COS - y * FIELD_SIN;
    let v = x * FIELD_SIN + y * FIELD_COS;
    let (i, j) = ((u / FIELD[0]).floor(), (v / FIELD[1]).floor());
    let local = [u - i * FIELD[0], v - j * FIELD[1]];
    let edge = local[0]
        .min(FIELD[0] - local[0])
        .min(local[1])
        .min(FIELD[1] - local[1]);
    let hash = hash(i as i64, j as i64);
    // The four fields around the take-off point are open ground.
    let near_home = (-1.0..=0.0).contains(&i) && (-1.0..=0.0).contains(&j);
    let kind = match hash % 100 {
        _ if near_home && hash.is_multiple_of(2) => Kind::Pasture,
        _ if near_home => Kind::Crop,
        0..=27 => Kind::Pasture,
        28..=43 => Kind::Wheat,
        44..=55 => Kind::Plowed,
        56..=67 => Kind::Crop,
        68..=74 => Kind::Dry,
        _ => Kind::Forest,
    };
    Cell {
        kind,
        hash,
        local,
        edge,
    }
}

fn ground(x: f64, y: f64, dist: f64) -> [f64; 3] {
    let detail = (1.0 - dist / 90.0).clamp(0.0, 1.0);
    let grain = if detail > 0.0 {
        (value_noise(x * 0.7, y * 0.7) - 0.5) * 0.16 * detail
    } else {
        0.0
    };
    let r = x.hypot(y);
    if r < PAD_R {
        return pad(x, y, r);
    }
    let dy = (y - ROAD_Y).abs();
    if dy < 3.2 {
        let dash = dy < 0.1 && x.rem_euclid(9.0) < 4.5;
        let edge_line = (dy - 2.9).abs() < 0.08;
        return if dash || edge_line {
            [214.0, 214.0, 206.0]
        } else {
            shade([92.0, 94.0, 98.0], grain * 0.5)
        };
    }
    // Dirt track from the pad to the road.
    if x.abs() < 1.3 && y > 0.0 && y < ROAD_Y {
        return shade([170.0, 148.0, 112.0], grain);
    }
    let c = cell(x, y);
    if c.edge < 0.9 {
        return shade([66.0, 88.0, 50.0], grain); // hedge
    }
    let tone = unit(c.hash.rotate_left(7)) - 0.5;
    let stripes = |period: f64, depth: f64| {
        if detail > 0.0 && (c.local[1] / period).fract() < 0.5 {
            -depth * detail
        } else {
            0.0
        }
    };
    let base = match c.kind {
        Kind::Pasture => shade([84.0, 128.0, 58.0], tone * 0.18),
        Kind::Wheat => shade([196.0, 172.0, 98.0], tone * 0.12 + stripes(1.1, 0.06)),
        Kind::Plowed => shade([128.0, 98.0, 72.0], tone * 0.1 + stripes(1.6, 0.14)),
        Kind::Crop => shade([98.0, 142.0, 66.0], tone * 0.12 + stripes(0.9, 0.12)),
        Kind::Dry => shade([164.0, 152.0, 96.0], tone * 0.14),
        Kind::Forest => shade([50.0, 70.0, 40.0], tone * 0.1),
    };
    shade(base, grain)
}

/// Take-off pad: dark asphalt, white ring and an H pointing north.
fn pad(x: f64, y: f64, r: f64) -> [f64; 3] {
    let white = [232.0, 232.0, 226.0];
    if (1.85..2.05).contains(&r) {
        return white;
    }
    let (ax, ay) = (x.abs(), y.abs());
    let leg = (0.55..0.8).contains(&ax) && ay < 1.0;
    let bar = ax < 0.8 && ay < 0.12;
    if leg || bar {
        white
    } else {
        [64.0, 66.0, 70.0]
    }
}

struct Tree {
    base: [f64; 3],
    height: f64,
    crown: f64,
    pine: bool,
    color: [f64; 3],
}

/// The tree of one lattice cell, if it has one: woods fill forest fields, a few
/// stand along the hedges. The pad, the track and the road stay clear.
fn tree_at(a: i64, b: i64) -> Option<Tree> {
    let hsh = hash(a.wrapping_mul(7919) ^ 0x5bd1, b);
    let x = (a as f64 + unit(hsh)) * TREE_GRID;
    let y = (b as f64 + unit(hsh.rotate_left(11))) * TREE_GRID;
    let clear =
        x.hypot(y) < 14.0 || (y - ROAD_Y).abs() < 6.0 || (x.abs() < 3.5 && y > 0.0 && y < ROAD_Y);
    if clear {
        return None;
    }
    let c = cell(x, y);
    let roll = unit(hsh.rotate_left(23));
    let keep = match c.kind {
        Kind::Forest => c.edge > 1.5 && roll < 0.8,
        _ => c.edge < 2.0 && roll < 0.16,
    };
    if !keep {
        return None;
    }
    let size = unit(hsh.rotate_left(5));
    let pine = unit(hsh.rotate_left(17)) < 0.45;
    Some(Tree {
        base: [x, y, 0.0],
        height: if pine {
            9.0 + 6.0 * size
        } else {
            6.0 + 5.0 * size
        },
        // Pines: half the width of the skirt. Broadleaves: radius of the crown.
        crown: if pine {
            2.2 + 1.4 * size
        } else {
            2.4 + 2.0 * size
        },
        pine,
        color: if pine {
            [38.0, 62.0, 40.0]
        } else {
            [58.0, 92.0, 46.0]
        },
    })
}

/// Trees as billboards, far to near, so nearer crowns cover farther ones.
fn paint_trees(cam: &Camera, px: &mut Pixmap) {
    let ahead = [cam.f[0], cam.f[1]];
    let ahead_len = ahead[0].hypot(ahead[1]);
    let lattice = |c: f64| {
        (
            ((c - TREE_RANGE) / TREE_GRID).floor() as i64,
            ((c + TREE_RANGE) / TREE_GRID).ceil() as i64,
        )
    };
    let (a0, a1) = lattice(cam.pos[0]);
    let (b0, b1) = lattice(cam.pos[1]);
    let mut trees = Vec::new();
    for a in a0..=a1 {
        for b in b0..=b1 {
            let dx = (a as f64 + 0.5) * TREE_GRID - cam.pos[0];
            let dy = (b as f64 + 0.5) * TREE_GRID - cam.pos[1];
            if dx * dx + dy * dy > TREE_RANGE * TREE_RANGE {
                continue;
            }
            // Looking ahead (not straight down): skip what is well behind.
            if ahead_len > 0.2 && (dx * ahead[0] + dy * ahead[1]) / ahead_len < -12.0 {
                continue;
            }
            if let Some(t) = tree_at(a, b) {
                let mid = [t.base[0], t.base[1], t.height * 0.5];
                if let Some((_, _, z)) = cam.project(mid) {
                    trees.push((z, t));
                }
            }
        }
    }
    trees.sort_by(|x, y| y.0.total_cmp(&x.0));
    let mut paint = Paint {
        anti_alias: true,
        ..Paint::default()
    };
    for (_, t) in &trees {
        draw_tree(cam, px, &mut paint, t);
    }
}

fn draw_tree(cam: &Camera, px: &mut Pixmap, paint: &mut Paint, t: &Tree) {
    let [x, y, _] = t.base;
    let side = cam.flat_right();
    // A point of the billboard: `s` metres to the camera's right, `h` up.
    let at = |s: f64, h: f64| [x + side[0] * s, y + side[1] * s, h];
    let Some((_, _, z)) = cam.project(at(0.0, t.height * 0.5)) else {
        return;
    };
    let per_m = (1.0 / z / cam.k) as f32;
    if !(0.6..=cam.w as f32 * 2.0).contains(&(t.crown as f32 * per_m)) {
        return;
    }
    let fog = 1.0 - (-z / FOG_M).exp();
    let tone = |k: f64| mix(shade(t.color, k), HAZE, fog);
    let trunk_top = if t.pine {
        t.height * 0.3
    } else {
        t.height - t.crown
    };
    if let (Some(a), Some(b)) = (cam.project(at(0.0, 0.0)), cam.project(at(0.0, trunk_top))) {
        set_color(paint, mix([84.0, 62.0, 44.0], HAZE, fog));
        let mut pb = PathBuilder::new();
        pb.move_to(a.0, a.1);
        pb.line_to(b.0, b.1);
        if let Some(path) = pb.finish() {
            let stroke = Stroke {
                width: (0.04 * t.height as f32 * per_m).max(1.0),
                ..Stroke::default()
            };
            px.stroke_path(&path, paint, &stroke, Transform::identity(), None);
        }
    }
    let r = t.crown;
    if t.pine {
        // Two stacked cones: a wide skirt and a narrower top.
        cone(
            cam,
            px,
            paint,
            [at(-r, 0.8), at(r, 0.8), at(0.0, t.height * 0.78)],
            tone(-0.15),
        );
        let mid = t.height * 0.42;
        cone(
            cam,
            px,
            paint,
            [at(-r * 0.72, mid), at(r * 0.72, mid), at(0.0, t.height)],
            tone(0.05),
        );
    } else {
        let c = t.height - r;
        let blob = |px: &mut Pixmap, paint: &mut Paint, s: f64, h: f64, k: f64, col: [f64; 3]| {
            if let Some((cx, cy, _)) = cam.project(at(s, h)) {
                fill_circle(px, paint, cx, cy, (r * k) as f32 * per_m, col);
            }
        };
        blob(px, paint, -0.45 * r, c - 0.2 * r, 0.72, tone(-0.2));
        blob(px, paint, 0.45 * r, c - 0.25 * r, 0.68, tone(-0.2));
        blob(px, paint, 0.0, c, 1.0, tone(0.0));
        if r as f32 * per_m > 3.0 {
            blob(px, paint, -0.28 * r, c + 0.3 * r, 0.5, tone(0.3));
        }
    }
}

fn cone(cam: &Camera, px: &mut Pixmap, paint: &mut Paint, q: [[f64; 3]; 3], c: [f64; 3]) {
    let (Some(a), Some(b), Some(top)) = (cam.project(q[0]), cam.project(q[1]), cam.project(q[2]))
    else {
        return;
    };
    set_color(paint, c);
    let mut pb = PathBuilder::new();
    pb.move_to(a.0, a.1);
    pb.line_to(b.0, b.1);
    pb.line_to(top.0, top.1);
    pb.close();
    if let Some(path) = pb.finish() {
        px.fill_path(&path, paint, FillRule::Winding, Transform::identity(), None);
    }
}

fn fill_circle(px: &mut Pixmap, paint: &mut Paint, x: f32, y: f32, r: f32, c: [f64; 3]) {
    set_color(paint, c);
    if let Some(path) = PathBuilder::from_circle(x, y, r) {
        px.fill_path(&path, paint, FillRule::Winding, Transform::identity(), None);
    }
}

fn set_color(paint: &mut Paint, c: [f64; 3]) {
    paint.set_color_rgba8(c[0] as u8, c[1] as u8, c[2] as u8, 255);
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub(crate) fn mix(a: [f64; 3], b: [f64; 3], t: f64) -> [f64; 3] {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

fn shade(c: [f64; 3], k: f64) -> [f64; 3] {
    [c[0] * (1.0 + k), c[1] * (1.0 + k), c[2] * (1.0 + k)]
}

fn smoothstep(a: f64, b: f64, x: f64) -> f64 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn hash(i: i64, j: i64) -> u32 {
    let mut h = (i as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (j as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
    h ^= h >> 29;
    h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h ^= h >> 32;
    h as u32
}

fn unit(h: u32) -> f64 {
    f64::from(h) / f64::from(u32::MAX)
}

/// Smooth 2D value noise in 0..1.
fn value_noise(x: f64, y: f64) -> f64 {
    let (xi, yi) = (x.floor(), y.floor());
    let (fx, fy) = (x - xi, y - yi);
    let (sx, sy) = (fx * fx * (3.0 - 2.0 * fx), fy * fy * (3.0 - 2.0 * fy));
    let (i, j) = (xi as i64, yi as i64);
    let a = unit(hash(i, j));
    let b = unit(hash(i + 1, j));
    let c = unit(hash(i, j + 1));
    let d = unit(hash(i + 1, j + 1));
    let top = a + (b - a) * sx;
    let bottom = c + (d - c) * sx;
    top + (bottom - top) * sy
}

/// Centre-weighted metering for the software feed. Using simulation time
/// keeps exposure frozen during pause and independent of the display rate.
#[derive(Default)]
struct Exposure {
    last: Option<(f64, bool)>,
    gain: f64,
}

impl Exposure {
    fn adjust(&mut self, p: &Pose, frame: &mut RgbFrame) {
        let Some((at, workshop)) = self.last.replace((p.time, p.workshop)) else {
            return;
        };
        let dt = p.time - at;
        if workshop != p.workshop || !(0.0..1.0).contains(&dt) {
            self.gain = 0.;
            return;
        }
        let (w, h) = (frame.width as usize, frame.height as usize);
        let mut sum = 0_u64;
        let mut samples = 0_u64;
        for y in (h / 6..h - h / 6).step_by(12) {
            for x in (w / 6..w - w / 6).step_by(12) {
                let i = (y * w + x) * 3;
                let rgb = &frame.rgb[i..i + 3];
                sum += 2 * u64::from(rgb[0]) + 5 * u64::from(rgb[1]) + u64::from(rgb[2]);
                samples += 1;
            }
        }
        let luma = sum as f64 / (8 * samples.max(1)) as f64;
        let desired = ((108. - luma) / 170.).clamp(-0.15, 0.34);
        let tau = if desired < self.gain { 0.18 } else { 0.42 };
        self.gain += (desired - self.gain) * (1. - (-dt / tau).exp());
        if self.gain.abs() < 0.005 {
            return;
        }
        // Lift midtones gently while keeping both black and white fixed.
        let table: [u8; 256] = std::array::from_fn(|i| {
            let v = i as f64;
            (v * (1.0 + self.gain * (1. - v / 255.))).round() as u8
        });
        let mut pixels = std::mem::take(&mut frame.rgb).into_vec();
        for v in &mut pixels {
            *v = table[*v as usize];
        }
        frame.rgb = pixels.into();
    }
}

/// A stopped simulation still needs a recent picture for the viewer,
/// lessons and detector. Reuse it instead of tracing all rays every tick.
struct Still {
    pose: Pose,
    frame: RgbFrame,
    last: Instant,
}

impl Still {
    fn refresh(&mut self, worker: &VideoWorker, now: Instant) {
        if now.duration_since(self.last) < Duration::from_millis(200)
            && !worker.recording.load(Ordering::Relaxed)
        {
            return;
        }
        let mut slot = crate::sync::lock(&worker.frame_slot);
        if slot.is_none() {
            *slot = Some(self.frame.clone());
            self.last = now;
        }
    }
}

/// The software camera has 33 ms per picture. Prefer a slightly smaller
/// picture to queuing a turn the pilot has already finished. Changing this
/// size leaves the projection and the physics untouched.
#[derive(Default)]
struct SoftwareQuality {
    step: usize,
    slow: u8,
    fast: u8,
}

impl SoftwareQuality {
    const SIZES: [(u32, u32); 4] = [(960, 540), (800, 450), (672, 378), (576, 324)];

    fn size(&self, native: (u32, u32), recording: bool) -> (u32, u32) {
        if recording || native != Self::SIZES[0] {
            native
        } else {
            Self::SIZES[self.step]
        }
    }

    fn observe(&mut self, cost: Duration) {
        if cost > Duration::from_millis(34) {
            self.slow += 1;
            self.fast = 0;
        } else if cost < Duration::from_millis(18) {
            self.fast += 1;
            self.slow = 0;
        } else {
            self.slow = self.slow.saturating_sub(1);
            self.fast = 0;
        }
        // A single slow picture (e.g. the first look at a different room)
        // does not change size. Require ample headroom before going back up.
        if self.slow >= 4 {
            self.step = (self.step + 1).min(Self::SIZES.len() - 1);
            self.slow = 0;
        }
        if self.fast >= 45 {
            self.step = self.step.saturating_sub(1);
            self.fast = 0;
        }
    }
}

/// Paints the FPV view at ~30 fps into the video worker, like a decoder would.
pub struct Feed {
    stop: Arc<AtomicBool>,
    handle: Option<std::thread::JoinHandle<()>>,
}

impl Feed {
    pub fn start(
        pose: Arc<Mutex<Pose>>,
        worker: Arc<VideoWorker>,
        size: (u32, u32),
        world: Option<&'static World>,
    ) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let handle = std::thread::Builder::new()
            .name("cometa-demo-fpv".into())
            .spawn(move || {
                let mut photo = None;
                let mut still: Option<Still> = None;
                let mut exposure = Exposure::default();
                let mut quality = SoftwareQuality::default();
                while !flag.load(Ordering::Acquire) {
                    let t0 = Instant::now();
                    let p = *crate::sync::lock(&pose);
                    if let Some(cached) = still.as_mut().filter(|s| s.pose == p) {
                        cached.refresh(&worker, t0);
                    } else {
                        if !p.workshop
                            && photo.is_none()
                            && world.is_none_or(|w| w.landscape() == demo_world::Landscape::Encinar)
                        {
                            photo = Photo::for_feed(|| flag.load(Ordering::Acquire));
                            if flag.load(Ordering::Acquire) {
                                break;
                            }
                        }
                        let recording = worker.recording.load(Ordering::Relaxed);
                        let (w, h) = quality.size(size, recording);
                        let paint = Instant::now();
                        let mut frame = render(&p, w, h, photo.as_deref(), world);
                        if flag.load(Ordering::Acquire) {
                            break;
                        }
                        exposure.adjust(&p, &mut frame);
                        if !recording {
                            quality.observe(paint.elapsed());
                        }
                        // Do not pay for an RGB copy when the next pose is
                        // already waiting by the time the render finishes.
                        still = (*crate::sync::lock(&pose) == p).then(|| Still {
                            pose: p,
                            frame: frame.clone(),
                            last: Instant::now(),
                        });
                        *crate::sync::lock(&worker.frame_slot) = Some(frame);
                    }
                    std::thread::sleep(Duration::from_millis(33).saturating_sub(t0.elapsed()));
                }
            })
            .ok();
        Self { stop, handle }
    }
}

impl Drop for Feed {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

#[cfg(test)]
mod handling;

#[cfg(test)]
mod visual_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::demo::demo_snapshot;

    pub(super) fn cfg() -> SimConfig {
        SimConfig {
            gain: 0.6,
            batt_land_soc: 15,
            geofence_alt_m: 60.0,
            geofence_dist_m: 60.0,
            geofence_land: false,
        }
    }

    pub(super) fn sticks(roll: f64, pitch: f64, throttle: f64, yaw: f64) -> SimInput {
        let ch = |v: f64| crate::flight::axis(v);
        SimInput::from_channels([ch(roll), ch(pitch), ch(throttle), ch(yaw)], 0.0)
    }

    pub(super) fn fly(sim: &mut Sim, secs: f64, input: &SimInput, cfg: &SimConfig) -> Vec<Note> {
        let mut notes = Vec::new();
        for _ in 0..(secs / 0.05).round() as usize {
            notes.extend(sim.step(0.05, input, cfg));
        }
        notes
    }

    fn landed() -> Snapshot {
        let mut s = demo_snapshot();
        if let Some(o) = s.osd.as_mut() {
            o.motor_on = false;
            o.in_air = false;
            o.height_m = 0.0;
        }
        s
    }

    #[test]
    fn a_refused_takeoff_leaves_the_sim_frozen() {
        // Arranca ya en el aire: despegar no hace nada y no debe soltar el simulador.
        let mut sim = Sim::new(&demo_snapshot());
        let note = sim.command(Command::Takeoff, &cfg()).expect("a refusal");
        assert!(note.text.starts_with("El dron ya está en el aire"));
        assert!(!sim.engaged(), "a refusal must not engage the sim");
        assert_eq!(sim.vel, [0.0; 3], "no residual speed");
        assert_eq!(sim.flight_s, 0.0);
        assert_eq!(sim.soc, 100.0);
        // En tierra, aterrizar tampoco lo suelta.
        let mut sim = Sim::new(&landed());
        let note = sim.command(Command::Land, &cfg()).expect("a refusal");
        assert!(note.text.starts_with("El dron está en tierra"));
        assert!(!sim.engaged());
    }

    #[test]
    fn frozen_until_the_pilot_moves() {
        let start = demo_snapshot();
        let mut sim = Sim::new(&start);
        fly(&mut sim, 5.0, &SimInput::neutral(), &cfg());
        let mut s = start.clone();
        sim.write(&mut s, &cfg());
        assert!(!sim.engaged());
        assert_eq!(s.osd, start.osd, "the demo snapshot stays as it was");
        // Once engaged, the position written matches the start (round trip).
        fly(&mut sim, 0.05, &sticks(0.0, 0.0, 0.0, 0.2), &cfg());
        sim.write(&mut s, &cfg());
        let (a, b) = (s.osd.unwrap(), start.osd.unwrap());
        assert!((a.lat - b.lat).abs() < 2e-6 && (a.lon - b.lon).abs() < 2e-6);
        assert!((s.dist_home_m.unwrap() - 48.0).abs() < 2.0);
    }

    #[test]
    fn forward_stick_flies_along_the_heading_and_noses_down() {
        let mut sim = Sim::new(&demo_snapshot()); // heading 275°: west
        let e0 = sim.pos[0];
        fly(&mut sim, 10.0, &sticks(0.0, 1.0, 0.0, 0.0), &cfg());
        let speed = sim.vel[0].hypot(sim.vel[1]);
        assert!((speed - MAX_SPEED).abs() < 0.6, "speed {speed}");
        assert!(sim.pos[0] < e0 - 50.0, "went west");
        assert!(sim.pitch < -10.0, "nose down: {}", sim.pitch);
        // Let go: it brakes and holds within a few metres.
        fly(&mut sim, 8.0, &SimInput::neutral(), &cfg());
        assert!(sim.vel[0].hypot(sim.vel[1]) < 1.0);
    }

    #[test]
    fn hover_holds_position_in_the_wind() {
        let mut sim = Sim::new(&demo_snapshot());
        fly(&mut sim, 0.1, &sticks(0.0, 0.0, 0.0, 0.1), &cfg());
        let start = sim.pos;
        fly(&mut sim, 60.0, &SimInput::neutral(), &cfg());
        let drift = (sim.pos[0] - start[0]).hypot(sim.pos[1] - start[1]);
        assert!(drift < 4.0, "drift {drift}");
        // It leans into the wind (from the WSW) to hold still.
        let lean = sim.pitch.abs() + sim.roll.abs();
        assert!(lean > 0.2, "lean {lean}");
    }

    /// The gust of a rehearsal: the air changes at once and the controller is not told.
    /// At zero the flight is the one it was, to the last bit.
    #[test]
    fn a_gust_surprises_the_controller_and_zero_changes_nothing() {
        for on in [true, false] {
            let mut sim = Sim::new(&demo_snapshot());
            sim.set_wind(on);
            fly(&mut sim, 5.0, &sticks(0.0, 0.0, 0.0, 0.1), &cfg());
            let mut untouched = sim.clone();
            let (air, believed) = (sim.wind(), sim.wind_estimate);
            assert!(believed.is_some());
            for (asked, speed) in [
                (6.0, 6.0),
                (99.0, GUST_MAX),
                (-1.0, 0.0),
                (f64::NAN, 0.0),
                (f64::INFINITY, 0.0),
                (8.0, 8.0),
                (0.0, 0.0),
            ] {
                sim.set_gust(asked);
                let now = sim.wind();
                let extra = (now[0] - air[0]).hypot(now[1] - air[1]);
                assert!((extra - speed).abs() < 0.01, "{asked}: {extra}");
                assert_eq!(sim.wind_estimate, believed, "{asked}");
            }
            for copy in [&mut sim, &mut untouched] {
                fly(copy, 10.0, &SimInput::neutral(), &cfg());
            }
            assert_eq!(sim.pose(), untouched.pose());
            let from = sim.pos;
            sim.set_gust(8.0);
            let most = (0..80).fold(0.0, |most: f64, _| {
                sim.step(0.05, &SimInput::neutral(), &cfg());
                most.max((sim.pos[0] - from[0]).hypot(sim.pos[1] - from[1]))
            });
            assert!(most > 0.4, "{most}");
            assert_eq!(sim.wind_enabled(), on);
        }
    }

    /// One that is already blowing as the flight starts is news to it too.
    #[test]
    fn a_gust_from_the_first_step_is_not_in_the_first_estimate() {
        for on in [true, false] {
            let mut calm = Sim::new(&demo_snapshot());
            calm.set_wind(on);
            let mut blown = calm.clone();
            blown.set_gust(8.0);
            for sim in [&mut calm, &mut blown] {
                sim.step(0.01, &sticks(0.0, 0.0, 0.0, 0.1), &cfg());
            }
            let [a, b] = [calm, blown].map(|sim| sim.wind_estimate.unwrap());
            let told = (b[0] - a[0]).hypot(b[1] - a[1]);
            assert!(told < 0.5, "{told}");
        }
    }

    #[test]
    fn takeoff_climbs_to_takeoff_height_and_landing_stops_the_motors() {
        let mut sim = Sim::new(&landed());
        assert_eq!(sim.phase(), Phase::Landed);
        assert!(sim.command(Command::Takeoff, &cfg()).is_none());
        fly(&mut sim, 3.0, &SimInput::neutral(), &cfg());
        assert_eq!(sim.phase(), Phase::Flying);
        assert!((sim.pos[2] - TAKEOFF_ALT).abs() < 0.03, "{}", sim.pos[2]);
        sim.command(Command::Land, &cfg());
        let mut s = landed();
        sim.write(&mut s, &cfg());
        assert!(s.pilot_descent_age_s.is_some(), "the pilot asked for it");
        let notes = fly(&mut sim, 6.0, &SimInput::neutral(), &cfg());
        assert_eq!(sim.phase(), Phase::Landed);
        assert!(notes.contains(&Note::info("Aterrizado · Motores parados")));
        sim.write(&mut s, &cfg());
        assert!(!s.osd.unwrap().motor_on);
    }

    #[test]
    fn low_battery_lands_and_throttle_cancels_it_once() {
        let mut sim = Sim::new(&demo_snapshot());
        let mut c = cfg();
        c.batt_land_soc = 99;
        let mut notes = Vec::new();
        for _ in 0..600 {
            notes.extend(sim.step(0.05, &sticks(0.0, 0.0, 0.0, 0.1), &c));
            if sim.phase() == Phase::Landing {
                break;
            }
        }
        assert!(notes.contains(&Note::warn("Aterrizando · Batería baja")));
        assert_eq!(sim.phase(), Phase::Landing);
        let mut s = demo_snapshot();
        sim.write(&mut s, &c);
        assert!(s.landing_active, "the HUD shows the throttle-up hint");
        // Holding the throttle up when it starts does not cancel it; pushing it up again does.
        fly(&mut sim, 0.1, &SimInput::neutral(), &c);
        fly(&mut sim, 0.5, &sticks(0.0, 0.0, 0.6, 0.0), &c);
        assert_eq!(sim.phase(), Phase::Flying);
        // No new automatic landing until 4 % more is gone.
        let notes = fly(&mut sim, 20.0, &SimInput::neutral(), &c);
        assert!(!notes.contains(&Note::warn("Aterrizando · Batería baja")));
    }

    #[test]
    fn go_home_climbs_returns_and_lands_on_the_pad() {
        let mut sim = Sim::new(&demo_snapshot()); // 48 m out at 12.4 m
        sim.command(Command::GoHome, &cfg());
        let mut top: f64 = 0.0;
        for _ in 0..2400 {
            sim.step(0.05, &SimInput::neutral(), &cfg());
            top = top.max(sim.pos[2]);
            if sim.phase() == Phase::Landed {
                break;
            }
        }
        assert_eq!(sim.phase(), Phase::Landed);
        assert!(top > RTH_ALT - 1.0, "climbed to {top}");
        assert!(sim.pos[0].hypot(sim.pos[1]) < 1.5, "on the pad");
    }

    /// What the app sends for a throttle stick `v` at gain `gain` (Mode 2, +Y up).
    fn throttle(v: f64, gain: f64) -> SimInput {
        pilot([0.0, v, 0.0, 0.0], gain)
    }

    /// What the app sends for raw sticks [lx, ly, rx, ry] at this gain (Mode 2, +Y up).
    fn pilot(raw: [f64; 4], gain: f64) -> SimInput {
        let ch = crate::flight::pilot_channels(raw, 0.0, 2, [false; 4], 0.0, gain);
        SimInput::from_channels(ch, 0.0)
    }

    #[test]
    fn a_full_stick_cancels_go_home_at_the_default_gain() {
        let c = cfg();
        let mut sim = Sim::new(&demo_snapshot());
        sim.command(Command::GoHome, &c);
        fly(&mut sim, 0.5, &pilot([0.0, 0.0, 0.0, 0.3], c.gain), &c);
        assert_eq!(
            sim.phase(),
            Phase::GoingHome,
            "a light touch does not cancel it"
        );
        let notes = fly(&mut sim, 0.2, &pilot([0.0, 0.0, 0.0, 1.0], c.gain), &c);
        assert_eq!(sim.phase(), Phase::Flying);
        assert!(notes.contains(&Note::info("Vuelta a casa cancelada")));
    }

    #[test]
    fn the_sticks_take_the_whoops_back_from_go_home() {
        let c = cfg();
        for profile in [
            SimProfile::MeteorElrs,
            SimProfile::WhoopAngle,
            SimProfile::WhoopAcro,
        ] {
            let mut sim = Sim::new(&demo_snapshot());
            sim.hover_at_home();
            sim.pos[1] = 25.0;
            // A Meteor cannot request RTH. If a rehearsal hands one a
            // return already in progress, the pilot must still regain it.
            assert!(sim.command(Command::GoHome, &c).is_none());
            sim.set_profile(profile);
            let stick = |v| {
                sim_input_for_profile(
                    profile,
                    [0.0, 0.0, 0.0, v],
                    0.0,
                    0.05,
                    2,
                    [false; 4],
                    0.0,
                    c.gain,
                )
            };
            let meteor =
                |v| meteor_input([0.0, 0.0, 0.0, v], 0.05, 2, [false; 4], 0.0, c.gain, false);
            let push = |v| {
                if profile == SimProfile::MeteorElrs {
                    meteor(v)
                } else {
                    stick(v)
                }
            };
            fly(&mut sim, 0.2, &push(0.3), &c);
            assert_eq!(sim.phase(), Phase::GoingHome, "{profile:?}: a light touch");
            let notes = fly(&mut sim, 0.05, &push(1.0), &c);
            assert_eq!(sim.phase(), Phase::Flying, "{profile:?}");
            assert!(notes.contains(&Note::info("Vuelta a casa cancelada")));
            if profile == SimProfile::MeteorElrs {
                assert!(sim.meteor_throttle() > Some(20), "it keeps hovering");
            }
        }
    }

    #[test]
    fn the_lowest_gain_still_stops_the_motors_and_cancels_a_landing() {
        let mut c = cfg();
        c.gain = 0.1; // full stick is a fifth of the channel
        let mut sim = Sim::new(&demo_snapshot());
        sim.command(Command::Land, &c);
        fly(&mut sim, 0.1, &SimInput::neutral(), &c);
        fly(&mut sim, 0.3, &throttle(1.0, c.gain), &c);
        assert_eq!(
            sim.phase(),
            Phase::Flying,
            "full throttle cancels the landing"
        );
        let notes = fly(&mut sim, 30.0, &throttle(-1.0, c.gain), &c);
        assert_eq!(
            sim.phase(),
            Phase::Landed,
            "held down on the ground it stops"
        );
        assert!(notes.contains(&Note::info("Aterrizado · Motores parados")));
    }

    #[test]
    fn go_home_stays_under_the_geofence_and_does_not_trip_it() {
        let mut sim = Sim::new(&demo_snapshot()); // 48 m out at 12.4 m
        let mut c = cfg();
        c.geofence_land = true;
        c.geofence_alt_m = 20.0;
        sim.command(Command::GoHome, &c);
        let mut top: f64 = 0.0;
        let mut notes = Vec::new();
        for _ in 0..2400 {
            notes.extend(sim.step(0.05, &SimInput::neutral(), &c));
            top = top.max(sim.pos[2]);
            if sim.phase() == Phase::Landed {
                break;
            }
        }
        assert!(top <= 20.5, "climbed to {top}");
        assert!(notes.iter().all(|n| !n.warn), "{notes:?}");
        assert_eq!(sim.phase(), Phase::Landed);
        assert!(sim.pos[0].hypot(sim.pos[1]) < 1.5, "on the pad");
    }

    #[test]
    fn go_home_says_why_without_gps_and_takes_over_a_battery_landing() {
        let mut snap = demo_snapshot();
        snap.home = None;
        let mut sim = Sim::new(&snap);
        let note = sim.command(Command::GoHome, &cfg()).expect("a refusal");
        assert!(note.warn && note.text.starts_with("No puede volver a casa"));
        assert_eq!(sim.phase(), Phase::Flying);

        let mut sim = Sim::new(&demo_snapshot());
        let mut c = cfg();
        c.batt_land_soc = 100;
        let notes = fly(&mut sim, 0.1, &sticks(0.0, 0.0, 0.0, 0.1), &c);
        assert!(notes.contains(&Note::warn("Aterrizando · Batería baja")));
        sim.command(Command::GoHome, &c);
        let notes = fly(&mut sim, 2.0, &SimInput::neutral(), &c);
        assert_eq!(sim.phase(), Phase::GoingHome, "{notes:?}");
    }

    #[test]
    fn geofence_lands_when_asked() {
        let mut sim = Sim::new(&demo_snapshot());
        let mut c = cfg();
        c.geofence_land = true;
        c.geofence_alt_m = 20.0;
        let notes = fly(&mut sim, 6.5, &sticks(0.0, 0.0, 1.0, 0.0), &c);
        assert!(notes.contains(&Note::warn("Aterrizando · Fuera de la geocerca")));
        assert_eq!(sim.phase(), Phase::Landing);
    }

    #[test]
    fn the_ceiling_holds_at_120_m() {
        let mut sim = Sim::new(&demo_snapshot());
        let notes = fly(&mut sim, 60.0, &sticks(0.0, 0.0, 1.0, 0.0), &cfg());
        assert!(sim.pos[2] <= CEILING + 1e-9);
        assert!(notes.contains(&Note::warn("Altura máxima 120 m")));
    }

    #[test]
    fn software_camera_changes_size_only_after_sustained_load() {
        let native = (960, 540);
        let mut quality = SoftwareQuality::default();
        let slow = Duration::from_millis(51);
        let fast = Duration::from_millis(14);
        for _ in 0..3 {
            quality.observe(slow);
        }
        assert_eq!(quality.size(native, false), native);
        quality.observe(slow);
        assert_eq!(quality.size(native, false), (800, 450));
        for _ in 0..200 {
            quality.observe(slow);
            let (w, h) = quality.size(native, false);
            assert_eq!(w * 9, h * 16);
            assert!(w >= 576 && h >= 324);
        }
        let smallest = quality.size(native, false);
        for _ in 0..44 {
            quality.observe(fast);
        }
        assert_eq!(quality.size(native, false), smallest);
        assert_eq!(quality.size(native, true), native);
        assert_eq!(quality.size((160, 90), false), (160, 90));
        for _ in 0..240 {
            quality.observe(fast);
        }
        assert_eq!(quality.size(native, false), native);
    }

    #[test]
    #[ignore = "timing: cargo test --release -p cometa-core fpv_frame_cost -- --ignored --nocapture"]
    fn fpv_frame_cost() {
        let t = Instant::now();
        let photo = Photo::load();
        println!("photo load: {:.0} ms", t.elapsed().as_secs_f64() * 1000.0);
        let pose = Pose {
            up: 20.0,
            yaw: 300.0,
            gimbal: -20.0,
            home: crate::demo::HOME,
            ..Pose::default()
        };
        let world = Some(World::bundled());
        let close = Pose {
            up: 3.0,
            yaw: 345.0,
            gimbal: -15.0,
            ..pose
        };
        let runs = [
            ("drawn", None, None, pose),
            ("photo", photo.as_ref(), None, pose),
            ("photo+world", photo.as_ref(), world, pose),
            ("near oaks", photo.as_ref(), world, close),
        ];
        for (name, ph, world, pose) in runs {
            render(&pose, 960, 540, ph, world);
            let t = Instant::now();
            for i in 0..30 {
                let time = f64::from(i) / 30.0;
                render(&Pose { time, ..pose }, 960, 540, ph, world);
            }
            let ms = t.elapsed().as_secs_f64() * 1000.0 / 30.0;
            println!("fpv 960x540 {name}: {ms:.1} ms/frame");
        }
    }

    #[test]
    fn a_far_bush_is_drawn_whole_but_without_loose_leaves() {
        let parts = |n: f64| {
            let csv = format!("e_m,n_m,height_m,crown_r_m,kind\n0,{n},2,1.5,matorral\n");
            let bin = crate::demo_world::tests::terrain(200.0, 5.0, |_, _| 0.0);
            let world = World::parse(&bin, &csv).unwrap();
            let pose = Pose {
                up: 3.0,
                yaw: 0.0,
                gimbal: 0.0,
                ..Pose::default()
            };
            // The hero oaks are always there: keep only the bush's own tint.
            let cam = Camera::new(&pose, 960, 540);
            visible_trees(&cam, &world)
                .iter()
                .filter(|p| p.tint[0] > 96.0)
                .count()
        };
        assert!(parts(12.0) > 1);
        assert_eq!(parts(55.0), 1);
    }

    #[test]
    fn over_the_photo_the_camera_sees_the_real_ground_and_still_the_pad() {
        let photo = Photo::load().expect("bundled photo");
        let pose = Pose {
            up: 30.0,
            yaw: 30.0,
            gimbal: -30.0,
            home: crate::demo::HOME,
            ..Pose::default()
        };
        let real = render(&pose, 160, 90, Some(&photo), None);
        let away = Pose {
            home: [0.0, 0.0],
            ..pose
        };
        let drawn = render(&away, 160, 90, None, None);
        assert_eq!(render(&away, 160, 90, Some(&photo), None).rgb, drawn.rgb);
        // The lower half is ground in both: real dehesa against drawn fields.
        let half = 45 * 160 * 3;
        let diff = real.rgb[half..]
            .iter()
            .zip(&drawn.rgb[half..])
            .map(|(a, b)| f64::from(a.abs_diff(*b)))
            .sum::<f64>()
            / (real.rgb.len() - half) as f64;
        assert!(diff > 20.0, "the photo looks like the drawing: {diff:.1}");
        let down = Pose {
            up: 3.0,
            gimbal: -90.0,
            ..pose
        };
        let f = render(&down, 160, 90, Some(&photo), None);
        let i = (45 * 160 + 80) * 3;
        assert!(f.rgb[i] > 200, "the H crossbar is under the drone");
    }

    #[test]
    fn the_camera_sees_sky_above_and_fields_below() {
        let pose = Pose {
            up: 12.0,
            yaw: 30.0,
            gimbal: 0.0,
            ..Pose::default()
        };
        let f = render(&pose, 160, 90, None, None);
        assert_eq!(f.rgb.len(), 160 * 90 * 3);
        let at = |x: usize, y: usize| {
            let i = (y * 160 + x) * 3;
            [f.rgb[i], f.rgb[i + 1], f.rgb[i + 2]]
        };
        let top = at(80, 2);
        assert!(top[2] > top[0], "sky is blue: {top:?}");
        let bottom = at(80, 88);
        assert!(bottom[2] < bottom[1], "ground is not sky: {bottom:?}");
        // Looking straight down from 3 m: the pad and its H.
        let down = Pose {
            up: 3.0,
            gimbal: -90.0,
            ..Pose::default()
        };
        let f = render(&down, 160, 90, None, None);
        let i = (45 * 160 + 80) * 3;
        assert!(f.rgb[i] > 200, "the H crossbar is under the drone");
    }

    /// Flat ground and only the hero oaks, for the whole test run.
    pub(super) fn heroes() -> &'static World {
        static W: std::sync::OnceLock<World> = std::sync::OnceLock::new();
        W.get_or_init(crate::demo_world::tests::heroes_only)
    }

    /// Hovering at `agl` over flat ground at (e, n), facing `yaw`.
    pub(super) fn hovering(world: &'static World, e: f64, n: f64, agl: f64, yaw: f64) -> Sim {
        let mut sim = Sim::with_world(&demo_snapshot(), world);
        sim.hover_at_home();
        sim.pos = [e, n, world.ground_h(e, n) + agl];
        sim.yaw = yaw;
        sim
    }

    #[test]
    fn original_sites_distinguish_surf_cliffs_and_a_soft_landing() {
        use crate::demo_world::Landscape;
        let coast = Landscape::Salina.world();
        let sea = (-340..340)
            .map(f64::from)
            .find(|&x| Landscape::Salina.water(coast.ground_h(x, 0.)))
            .expect("coastline");
        for (x, wet) in [(0., false), (sea, true)] {
            let mut sim = hovering(coast, x, 0., 0., 0.);
            sim.phase = Phase::Landing;
            sim.vel = [0., 0., -0.1];
            sim.meet_ground(0.01, &mut Vec::new());
            assert_eq!(sim.crashed(), wet);
            assert!(!sim.airborne());
        }
        let canyon = Landscape::Cobre.world();
        let (e, n) = (-340..340)
            .step_by(4)
            .flat_map(|x| (-340..340).step_by(4).map(move |y| (x as f64, y as f64)))
            .find(|&(e, n)| canyon.normal(e, n)[2] < 0.6)
            .expect("cliff");
        let mut sim = hovering(canyon, e, n, 0., 0.);
        let [x, y, _] = canyon.normal(e, n);
        sim.vel = [-12. * x, -12. * y, 0.];
        sim.meet_ground(0.01, &mut Vec::new());
        assert!(sim.crashed());
    }

    #[test]
    fn the_demo_opens_hovering_3_m_over_the_clearing_and_holds_there() {
        let mut sim = Sim::with_world(&demo_snapshot(), World::bundled());
        sim.hover_at_home();
        let p = sim.pose();
        assert!(
            (p.up - p.ground - START_AGL).abs() < 1e-9,
            "{} over {}",
            p.up,
            p.ground
        );
        assert_eq!((p.e, p.n, p.yaw), (0.0, 0.0, START_YAW));
        assert!(!sim.engaged() && sim.phase() == Phase::Flying);
        let mut s = demo_snapshot();
        sim.write(&mut s, &cfg());
        let osd = s.osd.unwrap();
        assert!((osd.height_m - p.up).abs() < 1e-9 && s.speed_ms == Some(0.0));
        assert!(s.dist_home_m.unwrap() < 0.1 && s.flight_time_s == Some(0.0));
        fly(&mut sim, 10.0, &SimInput::neutral(), &cfg());
        let p = sim.pose();
        assert!(p.e.hypot(p.n) < 4.0, "drifted to {:.2}, {:.2}", p.e, p.n);
        assert!((p.up - p.ground - START_AGL).abs() < 0.2);
    }

    #[test]
    fn full_speed_into_a_trunk_stops_against_it_without_tunnelling() {
        let tree = heroes().trees()[0];
        let mut sim = hovering(heroes(), tree.e + 30.0, tree.n, 1.5, 270.0);
        sim.set_sport(true); // 8 m/s at full stick
        let reach = tree.trunk_r() + DRONE_R;
        let mut notes = Vec::new();
        // Fly 30 m at up to 8 m/s and keep the stick pinned after impact.
        for _ in 0..100 {
            notes.extend(sim.step(0.05, &sticks(0.0, 1.0, 0.0, 0.0), &cfg()));
            let off = (sim.pos[0] - tree.e).hypot(sim.pos[1] - tree.n);
            assert!(off >= reach - 1e-6, "inside the trunk: {off}");
            assert!(sim.pos[0] > tree.e, "came out the far side");
        }
        assert!(
            sim.pos[0] < tree.e + reach + 0.05,
            "against it: {}",
            sim.pos[0]
        );
        assert!(sim.vel[0].hypot(sim.vel[1]) < 0.5, "stopped against it");
        assert!(notes.contains(&Note::warn("Contacto con un árbol")));
    }

    #[test]
    fn a_sideways_pass_at_trunk_height_is_blocked_by_the_hero_oak() {
        let tree = heroes().trees()[0];
        // Facing west, rolling right: sliding north straight at the trunk.
        let mut sim = hovering(heroes(), tree.e, tree.n - 8.0, 1.5, 270.0);
        let reach = tree.trunk_r() + DRONE_R;
        let mut top: f64 = f64::MIN;
        for _ in 0..80 {
            sim.step(0.05, &sticks(1.0, 0.0, 0.0, 0.0), &cfg());
            top = top.max(sim.pos[1]);
            let off = (sim.pos[0] - tree.e).hypot(sim.pos[1] - tree.n);
            assert!(off >= reach - 1e-6, "inside the trunk: {off}");
        }
        assert!(top < tree.n, "slipped past the trunk: {top}");
        // A metre and a half up it passes under the crown, beside the trunk.
        let mut sim = hovering(heroes(), tree.e + 1.5, tree.n - 8.0, 1.5, 270.0);
        fly(&mut sim, 8.0, &sticks(1.0, 0.0, 0.0, 0.0), &cfg());
        assert!(sim.pos[1] > tree.n + 5.0, "under the crown: {}", sim.pos[1]);
    }

    #[test]
    fn the_crown_stops_a_climb_from_under_it() {
        let tree = heroes().trees()[0];
        let (cz, rz) = tree.crown();
        let mut sim = hovering(heroes(), tree.e + 2.0, tree.n, 1.0, 0.0);
        fly(&mut sim, 3.0, &sticks(0.0, 0.0, 1.0, 0.0), &cfg());
        assert!(sim.pos[2] < tree.base + cz - 0.5 * rz, "{}", sim.pos[2]);
        assert!(sim.pos[2] > tree.base + 1.5, "it did climb: {}", sim.pos[2]);
        assert!(
            heroes().collide(sim.pos, DRONE_R - 1e-6).is_none(),
            "not in the crown"
        );
    }

    #[test]
    fn over_a_hill_the_drone_stays_above_the_ground_and_lands_on_it() {
        static HILL: std::sync::OnceLock<World> = std::sync::OnceLock::new();
        let hill = HILL.get_or_init(|| {
            let bin =
                crate::demo_world::tests::terrain(200.0, 5.0, |_, n| (n / 4.0).clamp(0.0, 12.0));
            World::parse(&bin, "e_m,n_m,height_m,crown_r_m,kind\n").unwrap()
        });
        let mut sim = hovering(hill, 0.0, -10.0, 1.0, 0.0);
        // Sinking into the slope: it meets the ground and stops on it.
        for _ in 0..80 {
            sim.step(0.05, &sticks(0.0, 0.6, -0.2, 0.0), &cfg());
            assert!(sim.pos[2] >= hill.ground_h(sim.pos[0], sim.pos[1]) - 1e-9);
        }
        assert!(sim.pos[1] < 8.0, "stopped at the foot: {}", sim.pos[1]);
        // Climbing as it goes, it gets over.
        for _ in 0..200 {
            sim.step(0.05, &sticks(0.0, 0.6, 1.0, 0.0), &cfg());
            assert!(sim.pos[2] >= hill.ground_h(sim.pos[0], sim.pos[1]) - 1e-9);
        }
        assert!(sim.pos[1] > 50.0, "over the hill: {}", sim.pos[1]);
        sim.command(Command::Land, &cfg());
        fly(&mut sim, 20.0, &SimInput::neutral(), &cfg());
        assert_eq!(sim.phase(), Phase::Landed);
        let p = sim.pose();
        assert!((p.up - 12.0).abs() < 1e-6 && (p.up - p.ground).abs() < 1e-9);
    }

    #[test]
    fn the_same_sticks_fly_the_same_flight() {
        let run = || {
            let mut sim = Sim::with_world(&demo_snapshot(), World::bundled());
            sim.hover_at_home();
            let mut track = Vec::new();
            for k in 0..600 {
                sim.step(0.05, &bench_input(f64::from(k) * 0.05), &cfg());
                track.push(sim.pos);
            }
            track
        };
        assert_eq!(run(), run());
    }

    #[test]
    fn the_bench_route_passes_beside_the_hero_oak_facing_the_track_then_climbs() {
        let tree = heroes().trees()[0];
        let mut sim = Sim::with_world(&demo_snapshot(), heroes());
        sim.hover_at_home();
        let (mut closest, mut beside, mut top) = (f64::MAX, false, 0.0_f64);
        let mut notes = Vec::new();
        for k in 0..600 {
            notes.extend(sim.step(0.05, &bench_input(f64::from(k) * 0.05), &cfg()));
            let off = (sim.pos[0] - tree.e).hypot(sim.pos[1] - tree.n);
            closest = closest.min(off);
            // Level with the trunk, east of it, facing west: the trunk crosses the track.
            let west = (sim.yaw - 270.0).abs() < 25.0;
            beside |= west && (sim.pos[1] - tree.n).abs() < 1.0 && sim.pos[0] > tree.e + 3.0;
            top = top.max(sim.pos[2] - sim.ground());
        }
        assert!(notes.is_empty(), "{notes:?}");
        assert!(beside, "never level with the trunk facing west");
        assert!((3.0..9.0).contains(&closest), "closest {closest:.1} m");
        assert!(top > tree.height + 3.0, "climbed to {top:.1} m");
    }

    #[test]
    fn offscreen_cluster_across_the_near_plane_is_culled() {
        let cam = Camera::new(
            &Pose {
                up: 3.0,
                yaw: 0.0,
                gimbal: 0.0,
                ..Pose::default()
            },
            160,
            90,
        );
        let cluster =
            |x| VisTree::project(&cam, [x, 0.4, 3.0], 1.0, 0.8, [0.0; 2], false, [0.0; 3]);
        assert!(cluster(20.0).is_none());
        assert!(cluster(1.3).is_some());
    }

    #[test]
    fn interpolated_ground_matches_flat_relief_and_refines_a_sky_edge() {
        let cam = Camera::new(
            &Pose {
                up: 5.0,
                yaw: 0.0,
                gimbal: 0.0,
                ..Pose::default()
            },
            160,
            90,
        );
        let mut scene = Scene {
            world: heroes(),
            trees: vec![],
            slope: 0.01,
            range: (0.0, 0.0),
            coarse: vec![],
            coarse_w: 160 / COARSE + 2,
        };
        scene.coarse = coarse_depths(&cam, &scene, 90 / COARSE + 2);
        // Straddle the skyline (44,45) and sample a continuous patch (82).
        for y in [44, 45, 82] {
            let d = cam.ray(81.0, y as f64);
            let hit = scene.ground_at(&cam, 81, y, d);
            if d[2] >= 0.0 {
                assert!(hit.is_none());
            } else {
                let (t, normal) = hit.unwrap();
                assert!((cam.pos[2] + t * d[2]).abs() < 0.01, "y={y} t={t}");
                assert_eq!(normal, [0.0, 0.0, 1.0]);
            }
        }
    }

    #[test]
    fn cpu_canopies_have_depth_and_shed_fine_detail_at_distance() {
        let oak = heroes().trees()[0];
        let camera = |distance| {
            Camera::new(
                &Pose {
                    e: oak.e + distance,
                    n: oak.n,
                    up: oak.crown().0,
                    yaw: 270.0,
                    gimbal: 0.0,
                    ..Pose::default()
                },
                161,
                91,
            )
        };
        let close = camera(13.0);
        let parts = visible_trees(&close, heroes());
        assert!(parts.iter().any(|p| p.slope != [0.0; 2]));
        // A ray between two clusters may miss the leaves. Look across the
        // centre of this crown for actual overlap, then test depth rejection.
        let overlap = (65..=95).any(|x| {
            let d = close.ray(f64::from(x), 45.0);
            let mut hits = parts
                .iter()
                .filter(|p| p.stretch > 0.0)
                .filter_map(|p| p.sample(&close, d, f64::INFINITY).map(|(t, _)| t))
                .collect::<Vec<_>>();
            hits.sort_by(f64::total_cmp);
            hits.len() >= 2
                && hits[0] < hits[1]
                && parts.iter().all(|p| p.sample(&close, d, hits[0]).is_none())
        });
        assert!(overlap);
        let far = visible_trees(&camera(120.0), heroes());
        assert_eq!(
            far.len(),
            2 * heroes().trees().len(),
            "one trunk and crown per distant oak"
        );
        assert!(far.iter().all(|p| p.slope == [0.0; 2]));
    }

    #[test]
    fn the_cpu_camera_draws_the_trunk_in_front_of_it() {
        let tree = heroes().trees()[0];
        let pose = Pose {
            e: tree.e + 5.0,
            n: tree.n,
            up: 1.5,
            yaw: 270.0,
            gimbal: 0.0,
            home: crate::demo::HOME,
            ..Pose::default()
        };
        let photo = Photo::load().expect("bundled photo");
        let with = render(&pose, 160, 90, Some(&photo), Some(heroes()));
        let without = render(&pose, 160, 90, Some(&photo), None);
        let at = |f: &RgbFrame, x: usize, y: usize| {
            let i = (y * 160 + x) * 3;
            [f.rgb[i], f.rgb[i + 1], f.rgb[i + 2]]
        };
        // Straight ahead at eye level: bark, brown and dark, where the photo shows sky.
        let c = at(&with, 80, 45);
        assert!(c[0] > c[2] + 10 && c[0] < 150, "bark: {c:?}");
        assert_ne!(at(&without, 80, 45), c);
        // Above, the crown: green and dark, not sky.
        let c = at(&with, 80, 12);
        assert!(c[1] > c[2] && c[1] < 150, "leaves: {c:?}");
        // Beside the trunk, the same ground with or without the tree.
        let (a, b) = (at(&with, 10, 85), at(&without, 10, 85));
        assert!((0..3).all(|k| a[k].abs_diff(b[k]) <= 4), "{a:?} vs {b:?}");
    }

    #[test]
    fn the_cpu_camera_draws_the_relief() {
        // A ridge 12 m high 40 m north: level eyes at 2 m see it above the horizon.
        let bin = crate::demo_world::tests::terrain(300.0, 5.0, |_, n| {
            12.0 * ((n - 30.0) / 20.0).clamp(0.0, 1.0)
        });
        let ridge = World::parse(&bin, "e_m,n_m,height_m,crown_r_m,kind\n").unwrap();
        let pose = Pose {
            up: 2.0,
            gimbal: 0.0,
            home: crate::demo::HOME,
            ..Pose::default()
        };
        let photo = Photo::load().expect("bundled photo");
        let flat = render(&pose, 160, 90, Some(&photo), None);
        let hill = render(&pose, 160, 90, Some(&photo), Some(&ridge));
        let i = (33 * 160 + 80) * 3;
        let (a, b) = (&flat.rgb[i..i + 3], &hill.rgb[i..i + 3]);
        assert!(a[2] > a[0] + 20, "sky over flat ground: {a:?}");
        assert!(b[2] < b[0] + 20, "ground on the ridge: {b:?}");
    }

    #[test]
    fn whoop_actual_rates_match_betaflight_table() {
        // Betaflight 4.5 ACTUAL table for Meteor75 Pro P1 / HD:
        // rc_rate = 5, expo = 45, srate = 72 (roll/pitch) / 54 (yaw).
        let rp_cases = [(0.25, 35.6), (0.50, 121.8), (0.75, 298.5), (1.00, 720.0)];
        for (s, expected) in rp_cases {
            let r = actual_rate_deg_s(s, WHOOP_RC_RATE, WHOOP_EXPO, WHOOP_SRATE_RP);
            assert!(
                (r - expected).abs() < 0.15,
                "roll/pitch s={s}: got {r:.3}, expected {expected:.1}"
            );
            let neg = actual_rate_deg_s(-s, WHOOP_RC_RATE, WHOOP_EXPO, WHOOP_SRATE_RP);
            assert!((neg + r).abs() < 1e-9, "odd symmetry");
        }
        let yaw_cases = [(0.25, 29.4), (0.50, 95.8), (0.75, 228.4), (1.00, 540.0)];
        for (s, expected) in yaw_cases {
            let r = actual_rate_deg_s(s, WHOOP_RC_RATE, WHOOP_EXPO, WHOOP_SRATE_YAW);
            assert!(
                (r - expected).abs() < 0.15,
                "yaw s={s}: got {r:.3}, expected {expected:.1}"
            );
        }
        assert_eq!(
            actual_rate_deg_s(0.0, WHOOP_RC_RATE, WHOOP_EXPO, WHOOP_SRATE_RP),
            0.0
        );
        // Betaflight throttle curve pivots at thr_mid (45% -> 45%, 50% -> 47.5%).
        assert!((lookup_throttle_rc(0.45, WHOOP_THR_MID, WHOOP_THR_EXPO) - 0.45).abs() < 1e-9);
        assert!((lookup_throttle_rc(0.50, WHOOP_THR_MID, WHOOP_THR_EXPO) - 0.475).abs() < 1e-3);
    }

    #[test]
    fn meteor_tracks_both_elrs_curves_for_every_stick_position() {
        use crate::drivers::crsf::lateral_response;
        for i in -100..=100 {
            let x = f64::from(i) / 100.;
            for angle in [false, true] {
                let input = meteor_input([x, 0., x, -x], 0.2, 2, [false; 4], 0.3, 0.5, angle);
                let expected =
                    |v, progressive| meteor_axis(lateral_response(v, 0.2, 0.5, 0.3, progressive));
                assert_eq!(input.roll, expected(x, angle));
                assert_eq!(input.pitch, expected(-x, angle));
                assert_eq!(input.yaw, expected(x, false));
                assert_eq!(input.throttle, 0.);
                let mode1 = meteor_input([x, -x, x, 0.], 0.2, 1, [true; 4], 0.3, 0.5, angle);
                assert_eq!(mode1.roll, expected(-x, angle));
                assert_eq!(mode1.pitch, expected(x, angle));
                assert_eq!(mode1.yaw, expected(-x, false));
                assert_eq!(mode1.throttle, 0.);
                if i == 50 && !angle {
                    let degrees = actual_rate_deg_s(input.roll, 5., 45., 72.) / 720. * 60.;
                    assert!((degrees - 1.16).abs() < 0.01, "{degrees}");
                }
            }
        }
    }

    #[test]
    fn meteor_manual_start_hold_ramp_and_rearm_are_independent_of_refresh() {
        for hz in [30, 60, 120] {
            let mut sim = Sim::new(&landed());
            sim.set_profile(SimProfile::MeteorElrs);
            assert!(sim.command(Command::Takeoff, &cfg()).is_none());
            let neutral = SimInput::neutral();
            fly(&mut sim, 1., &neutral, &cfg());
            assert_eq!(sim.meteor_throttle(), Some(0));
            assert_eq!(sim.pos[2], sim.ground());
            let up = SimInput::from_axes([0., 0., 1., 0.], 0.);
            for _ in 0..hz {
                sim.step(1. / f64::from(hz), &up, &cfg());
            }
            assert_eq!(sim.meteor_throttle(), Some(20));
            fly(&mut sim, 0.5, &neutral, &cfg());
            assert_eq!(sim.meteor_throttle(), Some(20));
            fly(&mut sim, 0.5, &up, &cfg());
            let height = sim.pos[2];
            fly(&mut sim, 0.25, &neutral, &cfg());
            assert_eq!(sim.meteor_throttle(), Some(30));
            assert!(sim.pos[2] > height);
            let down = meteor_input([0., -1., 0., 0.], 0.2, 2, [false; 4], 0.3, 0.5, false);
            for _ in 0..hz / 5 {
                sim.step(1. / f64::from(hz), &down, &cfg());
            }
            assert!((sim.meteor_level - 0.23).abs() < 1e-9);
            fly(&mut sim, 0.1, &neutral, &cfg());
            assert!((sim.meteor_level - 0.23).abs() < 1e-9);
            fly(&mut sim, 0.7, &down, &cfg());
            assert!(sim.meteor_locked);
            fly(&mut sim, 0.2, &up, &cfg());
            assert_eq!(sim.meteor_throttle(), Some(0));
            fly(&mut sim, 3., &neutral, &cfg());
            assert_eq!(sim.phase(), Phase::Landed);
            sim.command(Command::Takeoff, &cfg());
            fly(&mut sim, 0.5, &up, &cfg());
            assert_eq!(sim.meteor_throttle(), Some(10));
        }
    }

    #[test]
    fn meteor_still_air_removes_wind_but_does_not_brake_drift() {
        let run = |wind, speed| {
            let mut sim = Sim::new(&demo_snapshot());
            sim.set_profile(SimProfile::MeteorElrs);
            sim.hover_at_home();
            sim.meteor_wind = wind;
            sim.engaged = true;
            sim.vel[0] = speed;
            fly(&mut sim, 5., &SimInput::neutral(), &cfg());
            sim.pos[0].hypot(sim.pos[1])
        };
        assert!(run(false, 0.) < 1e-6);
        assert!(run(false, 0.5) > 1.);
        assert!(run(true, 0.) > 3.);
    }

    #[test]
    fn whoop_profile_does_not_apply_expo_twice() {
        let raw = [0.5, 0.5, 0.5, 0.5];
        for profile in [SimProfile::WhoopAngle, SimProfile::WhoopAcro] {
            let a = sim_input_for_profile(profile, raw, 0.0, 0.0, 2, [false; 4], 0.0, 1.0);
            let b = sim_input_for_profile(profile, raw, 0.0, 0.0, 2, [false; 4], 0.8, 0.3);
            assert!((a.roll - 0.5).abs() < 1e-9);
            assert_eq!(
                (a.roll, a.pitch, a.throttle, a.yaw),
                (b.roll, b.pitch, b.throttle, b.yaw),
                "{profile:?} must bypass stage-2 expo and gain"
            );
        }
        // Assisted profile DOES apply stage-2 expo and gain.
        let lin =
            sim_input_for_profile(SimProfile::Assisted, raw, 0.0, 0.0, 2, [false; 4], 0.0, 1.0);
        let soft =
            sim_input_for_profile(SimProfile::Assisted, raw, 0.0, 0.0, 2, [false; 4], 0.6, 0.5);
        assert!(soft.roll < lin.roll * 0.5);
    }

    #[test]
    fn whoop_respects_mode1_inversion_angle_limit_and_fixed_camera() {
        // Mode 1: lx controls roll, ry controls throttle.
        let mut sim = Sim::with_world(&demo_snapshot(), heroes());
        sim.hover_at_home();
        sim.set_profile(SimProfile::WhoopAngle);
        let inp_m1 = sim_input_for_profile(
            SimProfile::WhoopAngle,
            [1.0, 0.0, 0.0, 0.0], // lx = +1 -> full right roll in Mode 1
            0.0,
            0.0,
            1,
            [false; 4],
            0.5,
            0.4,
        );
        fly(&mut sim, 0.8, &inp_m1, &cfg());
        let p = sim.pose();
        assert!(
            p.roll > 35.0 && p.roll <= WHOOP_ANGLE_LIMIT_DEG + 1.0,
            "Mode 1 lx banks right up to 60° limit, got {:.1}°",
            p.roll
        );
        // Fixed body camera tilts with the drone (no gimbal stabilisation).
        let v = View::new(&p);
        assert!(
            v.r[2] < -0.5,
            "body-fixed camera rolls with drone: {:?}",
            v.r
        );
        assert!(p.fov_h_deg >= 110.0, "wide FPV FOV: {}", p.fov_h_deg);

        // Inverted roll in Mode 1 banks left instead of right.
        let mut sim_inv = Sim::with_world(&demo_snapshot(), heroes());
        sim_inv.hover_at_home();
        sim_inv.set_profile(SimProfile::WhoopAngle);
        let inp_inv = sim_input_for_profile(
            SimProfile::WhoopAngle,
            [1.0, 0.0, 0.0, 0.0],
            0.0,
            0.0,
            1,
            [false, false, false, true], // invert roll
            0.5,
            0.4,
        );
        fly(&mut sim_inv, 0.8, &inp_inv, &cfg());
        assert!(
            sim_inv.pose().roll < -35.0,
            "inverted roll in Mode 1 banks left, got {:.1}°",
            sim_inv.pose().roll
        );

        // Acro mode holds roll angle after stick release (pure rate mode).
        let mut acro = Sim::with_world(&demo_snapshot(), heroes());
        acro.hover_at_home();
        acro.set_profile(SimProfile::WhoopAcro);
        let roll_cmd = sim_input_for_profile(
            SimProfile::WhoopAcro,
            [0.0, 0.0, 0.5, 0.0], // Mode 2 rx=0.5 -> ~121.8 °/s roll
            0.0,
            0.0,
            2,
            [false; 4],
            0.0,
            1.0,
        );
        fly(&mut acro, 0.25, &roll_cmd, &cfg());
        let bank_after_cmd = acro.pose().roll;
        assert!(
            bank_after_cmd > 20.0,
            "rolled in acro: {bank_after_cmd:.1}°"
        );
        fly(&mut acro, 0.3, &SimInput::neutral(), &cfg());
        assert!(
            (acro.pose().roll - bank_after_cmd).abs() < 8.0,
            "acro holds bank after stick release: {bank_after_cmd:.1}° -> {:.1}°",
            acro.pose().roll
        );
    }

    #[test]
    fn collision_and_return_to_clearing_restores_clean_hover() {
        let tree = heroes().trees()[0];
        let mut sim = hovering(heroes(), tree.e + 12.0, tree.n, 1.5, 270.0);
        sim.set_profile(SimProfile::WhoopAngle);
        let forward = sim_input_for_profile(
            SimProfile::WhoopAngle,
            [0.0, 0.0, 0.0, 0.9], // Mode 2 pitch forward
            0.0,
            0.0,
            2,
            [false; 4],
            0.0,
            1.0,
        );
        let mut notes = Vec::new();
        for _ in 0..80 {
            notes.extend(sim.step(0.05, &forward, &cfg()));
            if sim.collided_recently() {
                break;
            }
        }
        assert!(
            sim.collided_recently(),
            "should detect collision with hero oak"
        );
        assert!(notes.contains(&Note::warn("Contacto con un árbol")));

        sim.return_to_clearing();
        assert!(!sim.collided_recently());
        assert_eq!(sim.phase(), Phase::Flying);
        let p = sim.pose();
        assert!(p.e.abs() < 1e-9 && p.n.abs() < 1e-9);
        assert!((p.up - p.ground - START_AGL).abs() < 1e-9);
        assert!(p.pitch.abs() < 1e-9 && p.roll.abs() < 1e-9);
        assert!(heroes().collide([p.e, p.n, p.up], DRONE_R).is_none());
        assert_eq!(
            sim.profile(),
            SimProfile::WhoopAngle,
            "profile is preserved"
        );
    }
}
