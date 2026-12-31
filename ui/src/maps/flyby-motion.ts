import type { CameraPadSample } from '../bridge/types'
import { clamp } from '../lib/format'
import { type CameraPose, type Direction, STREET_HEIGHT } from './flyby-camera'

/** Normalized local camera controls. Positive y points up on the screen. */
export type Stick = { x: number; y: number }
export type Pads = { left: Stick; right: Stick; mode: 1 | 2 }

/** Free camera only. Velocities are in map axes (m/s), independent of the direction of view. */
export type Motion = CameraPose & {
  east: number
  north: number
  speed: number
  climb: number
  turn: number // degrees per second, clockwise
  roll: number // degrees, right positive
  tilt: number // degrees to add to MapLibre pitch
}

// Camera tuning only, in m/s, m/s², degrees/s and degrees/s². No aircraft
// profile is inferred from these numbers. The slower mode needs 0.9 m to
// stop from cruise on level ground.
const FAST = { cruise: 12, climb: 9, turn: 65, acceleration: 36, brake: 30, lift: 30, slew: 325 }
const FINE = { cruise: 3, climb: 2, turn: 30, acceleration: 5, brake: 5, lift: 3, slew: 90 }
export const cameraSpeed = (precise: boolean) => (precise ? FINE : FAST).cruise
const METRES_PER_DEGREE = 111320
const RAD = Math.PI / 180
const DEAD_ZONE = 0.08
const CENTRED: Stick = { x: 0, y: 0 }

/** This offline viewer alone allows a small SystemTime / WebView clock skew.
 * The deadline never exceeds 250 ms from either sampling or first receipt. */
export const PAD_TTL = 250
const PAD_CLOCK_SKEW = 20
export type CameraControl = {
  sample: CameraPadSample
  expires: number
  state: 'off' | 'neutral' | 'active'
  requested: number
  centred?: number
}

export function freshPad(sample: CameraPadSample | null | undefined, now: number): sample is CameraPadSample {
  return !!(
    sample &&
    Number.isSafeInteger(sample.at) &&
    sample.at <= now + PAD_CLOCK_SKEW &&
    now - sample.at < PAD_TTL &&
    Number.isInteger(sample.slot) &&
    sample.slot >= 0 &&
    sample.slot <= 255 &&
    Number.isInteger(sample.generation) &&
    sample.generation >= 0 &&
    sample.generation <= 0xffffffff &&
    Array.isArray(sample.sticks) &&
    sample.sticks.length === 4 &&
    sample.sticks.every((value) => Number.isFinite(value) && Math.abs(value) <= 1)
  )
}

export function freshControl(control: CameraControl, now: number) {
  return now < control.expires && freshPad(control.sample, now)
}

function centred({ sticks: [lx, ly, rx, ry] }: CameraPadSample) {
  return Math.hypot(lx, ly) <= DEAD_ZONE && Math.hypot(rx, ry) <= DEAD_ZONE
}

/** Only a deliberate press in this free-camera session can request control. */
export function toggleController(prev: CameraControl | null, now: number): CameraControl | null {
  if (!prev || !freshControl(prev, now)) return null
  return {
    sample: prev.sample,
    expires: prev.expires,
    state: prev.state === 'off' ? 'neutral' : 'off',
    requested: Math.max(now, prev.sample.at),
  }
}

/** A new controller or any break in continuity requires a fresh press and
 * fresh, centred samples. A buffered or repeated reading cannot enable it. */
export function readController(
  prev: CameraControl | null,
  sample: CameraPadSample | null | undefined,
  now: number,
): CameraControl | null {
  if (!freshPad(sample, now)) return null
  const captured = Math.min(now, sample.at)
  const expires = prev?.sample.at === sample.at ? prev.expires : captured + PAD_TTL
  if (now >= expires) return null
  if (
    !prev ||
    prev.state === 'off' ||
    !freshControl(prev, now) ||
    sample.generation !== prev.sample.generation ||
    sample.slot !== prev.sample.slot ||
    sample.at < prev.sample.at ||
    (sample.at === prev.sample.at && sample.sticks.some((v, i) => v !== prev.sample.sticks[i]))
  ) {
    return { sample, expires, state: 'off', requested: 0 }
  }
  if (sample.at === prev.sample.at) return prev
  if (prev.state === 'active') return { ...prev, sample, expires }
  const since = captured > prev.requested && centred(sample) ? (prev.centred ?? captured) : undefined
  const state = since != null && captured - since >= 180 ? 'active' : 'neutral'
  return { sample, expires, requested: prev.requested, state, centred: since }
}

export function controllerAxes(control: CameraControl | null, now: number): Pads | undefined {
  if (control?.state !== 'active' || !freshControl(control, now) || centred(control.sample)) return
  // The core already applied the physical controller's assignment. Only
  // touch gestures pass through the viewer's independent layout switch.
  const [turn, climb, slide, forward] = control.sample.sticks
  return { mode: 2, left: { x: turn, y: climb }, right: { x: slide, y: forward } }
}

const compass = (a: number) => (a >= 0 && a < 360 ? a : ((a % 360) + 360) % 360)
// Cardinal headings must not introduce tiny cross-axis velocities or signed zero at rest.
const snapZero = (value: number) => (Math.abs(value) < 1e-12 ? 0 : value)
const approach = (value: number, target: number, step: number) =>
  value < target ? Math.min(value + step, target) : Math.max(value - step, target)

/** Apply one smooth response to the radius, preserving the gesture's angle. */
function deflect(stick?: Stick): Stick {
  if (!stick) return CENTRED
  const x = Number.isFinite(stick.x) ? stick.x : 0
  const y = Number.isFinite(stick.y) ? stick.y : 0
  const scale = Math.max(1, Math.abs(x), Math.abs(y))
  const radius = Math.hypot(x / scale, y / scale)
  if (radius <= DEAD_ZONE) return CENTRED
  const t = (Math.min(radius, 1) - DEAD_ZONE) / (1 - DEAD_ZONE)
  const response = (t * t * (3 - 2 * t)) / radius
  return { x: snapZero((x / scale) * response), y: snapZero((y / scale) * response) }
}

export function resting(eye: CameraPose): Motion {
  return {
    at: [clamp(eye.at[0], -180, 180), clamp(eye.at[1], -85, 85)],
    bearing: compass(eye.bearing),
    height: clamp(eye.height, STREET_HEIGHT, 180),
    east: 0,
    north: 0,
    speed: 0,
    climb: 0,
    turn: 0,
    roll: 0,
    tilt: 0,
  }
}

export function moving(eye: Motion): boolean {
  return eye.speed > 0 || eye.climb !== 0 || eye.turn !== 0 || eye.roll !== 0 || eye.tilt !== 0
}

/** Advance a held direction or a short tap. Keep ticking with empty input until moving() becomes false. */
export function drift(
  from: Motion,
  held: ReadonlySet<Direction>,
  seconds: number,
  pads?: Pads,
  precise = false,
): Motion {
  if (!Number.isFinite(seconds) || seconds <= 0) return from
  // A suspended frame loses momentum. Never replay a stale command on return.
  if (seconds > 0.35) return moving(from) ? resting(from) : from
  const left = deflect(pads?.left)
  const right = deflect(pads?.right)
  const axis = (plus: Direction, minus: Direction, touch: number) => {
    if (!touch) return Number(held.has(plus)) - Number(held.has(minus))
    // Opposite inputs cancel. A matching key must not amplify a fine gesture.
    return held.has(touch > 0 ? minus : plus) ? 0 : touch
  }
  const forward = axis('forward', 'back', pads?.mode === 1 ? left.y : right.y)
  const side = axis('east', 'west', right.x)
  const limits = precise ? FINE : FAST
  const yaw = axis('right', 'left', left.x) * limits.turn
  const vertical = axis('rise', 'sink', pads?.mode === 1 ? right.y : left.y) * limits.climb
  if (!forward && !side && !yaw && !vertical && !moving(from)) return from
  const cruise = limits.cruise / Math.max(1, Math.hypot(forward, side))

  // Integrate in short steps so a 100 ms tap follows the same arc as twelve 120 Hz frames.
  const elapsed = Math.min(seconds, 0.25)
  const steps = Math.ceil(elapsed * 120)
  const dt = elapsed / steps
  const change = (forward || side ? limits.acceleration : limits.brake) * dt
  let { east, north, climb, turn, bearing, height, roll, tilt } = from
  let [lon, lat] = from.at
  for (let i = 0; i < steps; i++) {
    const lastTurn = turn
    turn = approach(turn, yaw, limits.slew * dt)
    bearing = compass(bearing + ((lastTurn + turn) * dt) / 2)
    const sin = Math.sin(bearing * RAD)
    const cos = Math.cos(bearing * RAD)
    const targetEast = snapZero(cruise * (sin * forward + cos * side))
    const targetNorth = snapZero(cruise * (cos * forward - sin * side))

    // Limit the change of the whole velocity vector, including reversals and turns.
    const lastEast = east
    const lastNorth = north
    const delta = Math.hypot(targetEast - east, targetNorth - north)
    if (delta <= change) {
      east = targetEast
      north = targetNorth
    } else {
      east += ((targetEast - east) * change) / delta
      north += ((targetNorth - north) * change) / delta
    }
    const lastClimb = climb
    climb = approach(climb, vertical, limits.lift * dt)
    const scale = METRES_PER_DEGREE * Math.cos(lat * RAD)
    lon = clamp(lon + ((lastEast + east) * dt) / (2 * scale), -180, 180)
    lat = clamp(lat + ((lastNorth + north) * dt) / (2 * METRES_PER_DEGREE), -85, 85)
    height = clamp(height + ((lastClimb + climb) * dt) / 2, STREET_HEIGHT, 180)

    // Stop only the component pushing against an edge. The camera can slide along it.
    if ((lon === 180 && east > 0) || (lon === -180 && east < 0)) east = 0
    if ((lat === 85 && north > 0) || (lat === -85 && north < 0)) north = 0
    if ((height === 180 && climb > 0) || (height === STREET_HEIGHT && climb < 0)) climb = 0
    if (precise) {
      // Lean into acceleration, level out in cruise and pitch back while
      // braking. A stabilised camera shows only part of the tilt.
      const ax = (east - lastEast) / dt
      const ay = (north - lastNorth) / dt
      const bank = Math.atan2(ax * cos - ay * sin, 9.81) / RAD
      const pitch = Math.atan2(ax * sin + ay * cos, 9.81) / RAD
      roll = approach(roll, snapZero(bank * 0.35), 42 * dt)
      tilt = approach(tilt, snapZero(-pitch * 0.25), 30 * dt)
    } else {
      const lateral = (east * cos - north * sin) / limits.cruise
      const ahead = (north * cos + east * sin) / limits.cruise
      roll = approach(roll, snapZero(4 * (lateral + turn / limits.turn)), 30 * dt)
      tilt = approach(tilt, snapZero(-2 * ahead), 12 * dt)
    }
  }
  const speed = Math.min(Math.max(limits.cruise, from.speed), Math.hypot(east, north))
  return { at: [lon, lat], height, bearing, east, north, speed, climb, turn, roll, tilt }
}
