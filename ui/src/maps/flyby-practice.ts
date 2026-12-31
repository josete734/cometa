import { clamp } from '../lib/format'
import type { Place } from '../map/MapView'
import { type CameraPose, clearance, PLAN_FLOOR, STREET_HEIGHT } from './flyby-camera'
import type { Motion } from './flyby-motion'
import type { FlybyPath } from './flyby-path'
import type { Profile, Route } from './plan/types'

export type Gate = { at: Place; height: number; index: number }
export type Course = { start: CameraPose; gates: Gate[] }
export type Attempt = {
  next: number
  elapsed: number
  held: number
  score: number
  best?: number
  /** Unrounded points for the completed stops and the current uninterrupted hold. */
  total?: number
  credit?: number
}

const RAD = Math.PI / 180
const RADIUS = 3
const VERTICAL = 2
const MAX_SPEED = 1.5
// Allow for rounding when subtracting longitudes on opposite sides of the date line.
const EPS_METRES = 1e-8

function reachable([lon, lat]: Place) {
  return Number.isFinite(lon) && Number.isFinite(lat) && Math.abs(lon) <= 180 && Math.abs(lat) <= 85
}

/** Match the path's horizontal distance and the camera's compass, even when
 * the first leg points somewhere other than the first retained destination. */
function leg([lon, lat]: Place, [x, y]: Place) {
  const delta = x - lon
  const east = delta > 180 ? delta - 360 : delta < -180 ? delta + 360 : delta
  const north = y - lat
  const h =
    Math.sin((north * RAD) / 2) ** 2 +
    Math.cos(lat * RAD) * Math.cos(y * RAD) * Math.sin((east * RAD) / 2) ** 2
  const distance = 2 * 6_371_008.8 * Math.asin(Math.sqrt(Math.min(1, h)))
  const bearing = Math.atan2(east * Math.cos(((lat + y) * RAD) / 2), north) / RAD
  return { distance, bearing }
}

/** A detached copy for the free camera. Holds, photo marks and plan heights
 * remain untouched. Sampling the original arrivals preserves the profile's
 * distance even when the practice skips close points. */
export function course(
  points: Route,
  path: FlybyPath,
  profile: Profile | null,
  patternStops?: readonly boolean[],
): Course | null {
  if (points.length < 2 || points.length > 5000 || points.length !== path.arrivals.length) return null
  if (patternStops && patternStops.length !== points.length) return null
  const floor = patternStops ? STREET_HEIGHT : PLAN_FLOOR
  function gate(index: number): Gate | null {
    const point = points[index]
    const arrival = path.arrivals[index]
    if (
      !Array.isArray(point) ||
      point.length !== 5 ||
      !Number.isFinite(point[2]) ||
      !Number.isFinite(point[3]) ||
      point[3] < 0 ||
      typeof point[4] !== 'boolean' ||
      arrival == null ||
      !Number.isFinite(arrival) ||
      arrival < 0 ||
      arrival > path.duration
    )
      return null
    const at: Place = [point[0], point[1]]
    if (!reachable(at)) return null
    const metres = path.sample(arrival).metres
    if (!Number.isFinite(metres)) return null
    const above = clearance(profile, metres)
    const height = above != null && Number.isFinite(above) ? above : point[2]
    return { at, height: clamp(height, floor, 180), index }
  }

  const origin = gate(0)
  if (!origin) return null
  const start = { at: origin.at, height: origin.height, bearing: 0 }
  const gates: Gate[] = []
  let last = origin.at
  let previous = origin.at
  for (let i = 1; i < points.length; i++) {
    const target = gate(i)
    // The free camera stops at ±180°. Check every original leg as well as
    // shortcuts over close points before offering a course.
    if (!target || Math.abs(target.at[0] - previous[0]) > 180 || Math.abs(target.at[0] - last[0]) > 180)
      return null
    previous = target.at
    // Keep interpolation points in the line and in the coverage checks.
    // Only the designated ends of turns and passes are practice stops.
    if (patternStops && !patternStops[i]) continue
    const { distance, bearing } = leg(last, target.at)
    if (distance + EPS_METRES < 4) continue
    if (!gates.length) start.bearing = (bearing + 360) % 360
    gates.push(target)
    last = target.at
  }
  return gates.length ? { start, gates } : null
}

export function begin(): Attempt {
  return { next: 0, elapsed: 0, held: 0, score: 0 }
}

function measure(eye: Motion, gate: Gate) {
  const rise = gate.height - eye.height
  if (
    !reachable(eye.at) ||
    !reachable(gate.at) ||
    !Number.isFinite(rise) ||
    eye.speed < 0 ||
    ![eye.bearing, eye.east, eye.north, eye.speed, eye.climb, eye.turn, eye.roll, eye.tilt].every(
      Number.isFinite,
    )
  )
    return null
  const { distance, bearing } = leg(eye.at, gate.at)
  const turn = distance === 0 ? 0 : ((bearing - (eye.bearing % 360) + 540) % 360) - 180
  const horizontal = Math.max(eye.speed, Math.hypot(eye.east, eye.north))
  const fast = Math.hypot(horizontal, eye.climb) > MAX_SPEED
  const inside = distance <= RADIUS + EPS_METRES && Math.abs(rise) <= VERTICAL
  return { distance, rise, turn, fast, inside }
}

/** Positive turn looks right, positive rise looks up. Proximity is independent
 * of braking, so the view can distinguish arriving from holding still. */
export function approach(eye: Motion, gate: Gate) {
  return measure(eye, gate) ?? { distance: 0, rise: 0, turn: 0, fast: true, inside: false }
}

// Keep exact half points on the same side of rounding at different frame rates.
const rounded = (score: number) => Math.round(clamp(score + 1e-10, 0, 100))

/** Credit the full second, not just its best frame. Both axes have the same
 * weight and every completed stop contributes equally, however long it took. */
export function advance(course: Course, state: Attempt, eye: Motion, dt: number): Attempt {
  const gate = course.gates[state.next]
  if (!gate) return state
  const cue = Number.isFinite(dt) && dt > 0 && dt <= 0.25 ? measure(eye, gate) : null
  if (!cue) {
    return state.held ? { ...state, held: 0, credit: 0 } : state
  }
  const { distance, rise, inside, fast } = cue
  if (!inside || fast) return { ...state, elapsed: state.elapsed + dt, held: 0, credit: 0 }

  // End exactly on the second, including at 60/120 Hz. Never spend the
  // remainder of this sample on another stop.
  const complete = state.held + dt >= 1 - 1e-12
  const used = complete ? 1 - state.held : dt
  const elapsed = state.elapsed + used
  const accuracy = clamp(100 - 50 * (distance / RADIUS + Math.abs(rise) / VERTICAL), 0, 100)
  const credit = (state.held ? (state.credit ?? 0) : 0) + used * accuracy
  if (!complete) return { ...state, elapsed, held: state.held + used, credit }

  const next = state.next + 1
  const total = (state.total ?? state.score * state.next) + credit
  return {
    next,
    elapsed,
    held: 0,
    score: rounded(total / next),
    best: Math.max(state.best ?? 0, rounded(credit)),
    total,
  }
}
