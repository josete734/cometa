import { cross, dot, type Grid, groundHeight, unit } from './math'
import type { Pose, Vec, WorkshopBox } from './types'

type Pilot = NonNullable<Pose['observer']>
export type Four = Pilot['shafts']

/** Metres. The outermost edge of the guards fits the solver's contact sphere. */
export function airframeSize(whoop: boolean) {
  return whoop
    ? { x: 0.0265, y: 0.0265, guard: 0.0238, bottom: 0.015, hull: 0.064 }
    : { x: 0.0335, y: 0.033, guard: 0.0317, bottom: 0.018, hull: 0.08 }
}

/** Columns of Rz(-yaw) Rx(pitch) Ry(roll), the same basis as quat_from_euler. */
export function aircraftBasis([yaw, pitch, roll]: Vec): [Vec, Vec, Vec] {
  const rad = Math.PI / 180
  const sy = Math.sin(yaw * rad)
  const cy = Math.cos(yaw * rad)
  const sp = Math.sin(pitch * rad)
  const cp = Math.cos(pitch * rad)
  const sr = Math.sin(roll * rad)
  const cr = Math.cos(roll * rad)
  const right: Vec = [cy * cr + sy * sp * sr, -sy * cr + cy * sp * sr, -cp * sr]
  const forward: Vec = [sy * cp, cy * cp, sp]
  return [right, forward, cross(right, forward)]
}

function combine(a: Vec, b: Vec, x: number, y: number): Vec {
  return [a[0] * x + b[0] * y, a[1] * x + b[1] * y, a[2] * x + b[2] * y]
}

/** The ground contact in the simulator is at zero AGL. A table, in contrast,
 * supports the spherical hull at one radius above its actual top. Ease out that
 * clearance near a tabletop, using the layout that also draws the surfaces. */
function centreOf(pose: Pose, pilot: Pilot, basis: [Vec, Vec, Vec], grid: Grid, boxes: WorkshopBox[]): Vec {
  const [x, y, z] = pose.drone
  const shape = airframeSize(pilot.whoop)
  let floor = pilot.floor
  let tabletop = false
  let normal: Vec = [0, 0, 1]
  if (pose.workshop) {
    for (const [x0, y0, , x1, y1, top] of boxes) {
      if (top > floor && z >= top && x >= x0 && x <= x1 && y >= y0 && y <= y1) {
        floor = top
        tabletop = true
      }
    }
  } else if (z - floor < 0.1) {
    const dx = groundHeight(grid, x + 0.08, y) - groundHeight(grid, x - 0.08, y)
    const dy = groundHeight(grid, x, y + 0.08) - groundHeight(grid, x, y - 0.08)
    normal = [-dx / 0.16, -dy / 0.16, 1]
  }
  if (z - floor > 0.18) return pose.drone
  const a = Math.abs(dot(normal, basis[0]))
  const b = Math.abs(dot(normal, basis[1]))
  const up = dot(normal, basis[2])
  const axles = shape.x * a + shape.y * b
  const guard = axles + shape.guard * Math.hypot(a, b) + 0.007 * Math.abs(up)
  const feet = axles + shape.bottom * up
  const top = 0.018 * a + 0.031 * b - 0.022 * up
  const clearance = Math.max(guard, feet, top)
  const fade = tabletop ? Math.max(0, Math.min(1, (shape.hull + 0.08 - (z - floor)) / 0.08)) : 0
  const height = z - fade * fade * (3 - 2 * fade) * Math.max(0, shape.hull - clearance)
  return [x, y, Math.max(height, floor + clearance)]
}

export interface Observation {
  view: Pose
  centre: Vec
  basis: Float32Array<ArrayBuffer>
  turns: Four
  /** Cosine and sine of the onboard lens tilt relative to the body. */
  lens: [number, number]
}

/**
 * A pilot stays put. The head follows the aircraft with a short, bounded lag
 * and a slower optical zoom. Carry the last right axis across the zenith, where
 * a world-up look-at matrix would flip upside-down in one frame.
 */
export function observerCamera(grid: Grid, boxes: WorkshopBox[]) {
  let last: Observation | null = null
  let bankSign = 1
  return (pose: Pose, aspect: number): Observation | null => {
    const pilot = pose.observer
    if (!pilot) {
      last = null
      return null
    }
    const before = last?.view
    const dt =
      pose.time === undefined || before?.time === undefined
        ? 1 / 60
        : pose.time - before.time + ((pose.preflight ?? 0) - (before.preflight ?? 0))
    if (
      !before?.observer ||
      pose.epoch !== before.epoch ||
      pose.workshop !== before.workshop ||
      pose.interior !== before.interior ||
      pilot.whoop !== before.observer.whoop ||
      dt < 0 ||
      dt > 0.5 ||
      pilot.eye.some((v, i) => v !== before.observer?.eye[i])
    ) {
      last = null
      bankSign = 1
    }
    const basis = aircraftBasis(pilot.angles)
    const centre = centreOf(pose, pilot, basis, grid, boxes)
    const aim = combine(centre, pilot.eye, 1, -1)
    const distance = Math.max(0.001, Math.hypot(...aim))
    const target = distance <= 0.001 ? (last?.view.f ?? ([0, 1, 0] as Vec)) : unit(aim)
    const targetTan = Math.min(1.38, Math.max(0.079, (pilot.whoop ? 0.177 : 0.206) * (3 / distance) ** 0.54))
    const zoom = last ? targetTan + (last.view.tan - targetTan) * Math.exp(-dt / 0.24) : targetTan
    const tan = Math.max(zoom, Math.min(1.55, airframeSize(pilot.whoop).hull / (0.32 * distance)))

    let f = target
    let r: Vec =
      Math.hypot(f[0], f[1]) < 0.0001
        ? unit([Math.abs(f[2]), 0, -f[0] * Math.sign(f[2])])
        : unit([f[1], -f[0], 0])
    const turns: Four = [0.07, 0.34, 0.57, 0.83]
    if (last) {
      const prev = last.view
      const cos = Math.min(1, Math.max(-1, dot(prev.f, target)))
      const side = combine(prev.f, target, 1, -cos)
      if (dot(side, side) > 1e-12) {
        const lag = Math.min(
          Math.acos(cos) * Math.exp(-dt / 0.045),
          Math.atan((0.44 * tan) / Math.max(1, aspect)),
        )
        f = combine(target, unit(side), Math.cos(lag), Math.sin(lag))
      }
      const carried = combine(prev.r, f, 1, -dot(prev.r, f))
      r = unit(dot(carried, carried) > 1e-9 ? carried : cross(f, prev.u))
      const horizontal = Math.hypot(f[0], f[1])
      if (horizontal > 0.012) {
        const level = unit([f[1], -f[0], 0])
        const u = cross(r, f)
        const roll = Math.atan2(dot(level, u), dot(level, r))
        if (Math.abs(roll) < 3.04 && roll !== 0) bankSign = Math.sign(roll)
        const correction =
          bankSign * Math.min(2.35 * dt, Math.abs(roll) * (1 - Math.exp(-dt * horizontal * 14)))
        r = combine(r, u, Math.cos(correction), Math.sin(correction))
      }
      const old = prev.observer?.shafts
      for (const i of [0, 1, 2, 3] as const) {
        // Rear right and front left spin clockwise seen from above.
        const sign = i === 0 || i === 3 ? -1 : 1
        const hz = (pilot.shafts[i] + (old?.[i] ?? 0)) * 0.5
        const phase = last.turns[i] + sign * hz * dt
        turns[i] = phase - Math.floor(phase)
      }
    }
    const lateral = dot(pose.f, basis[1])
    const vertical = dot(pose.f, basis[2])
    const length = Math.hypot(lateral, vertical)
    const lens: [number, number] = length < 1e-8 ? [1, 0] : [lateral / length, vertical / length]
    const view = { ...pose, at: pilot.eye, f, r, u: cross(r, f), tan }
    last = { view, centre, basis: new Float32Array(basis.flat()), turns, lens }
    return last
  }
}
