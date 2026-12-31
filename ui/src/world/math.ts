import { signal } from '@preact/signals'
import type { Camera, Pose, Site, Sky, Vec } from './types'

/** Camera-only practice conditions. A preview may override these on its own copy. */
export const practiceSky = signal<Sky>('day')
export function skyView(pose: Pose, site: Site | undefined, sky = pose.sky ?? practiceSky.peek()): Pose {
  if (pose.workshop || !site || site === 'woods') return pose
  return sky === pose.sky ? pose : { ...pose, sky }
}

/** Where trees change from the near mesh to the far one, and where they end (m). */
export const NEAR = [85, 95] as const
export const FAR = [240, 265] as const
// The camera can sit a few centimetres off the floor after a landing.
const CLIP = [0.02, 4500] as const

export const dot = (a: Vec, b: Vec) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
export const cross = (a: Vec, b: Vec): Vec => [
  a[1] * b[2] - a[2] * b[1],
  a[2] * b[0] - a[0] * b[2],
  a[0] * b[1] - a[1] * b[0],
]
export const unit = (a: Vec): Vec => {
  const length = Math.hypot(...a) || 1
  return [a[0] / length, a[1] / length, a[2] / length]
}

/** Column-major rows: right, up, depth, and w = distance ahead. */
function rows(x: Vec, y: Vec, z: Vec, w: Vec, t: [number, number, number, number]) {
  // biome-ignore format: a matrix reads as a matrix
  return new Float32Array([
    x[0], y[0], z[0], w[0],
    x[1], y[1], z[1], w[1],
    x[2], y[2], z[2], w[2],
    t[0], t[1], t[2], t[3],
  ])
}

const scaled = (a: Vec, k: number): Vec => [a[0] * k, a[1] * k, a[2] * k]

/** View and projection of the core's camera, for a picture of that width over height. */
export function viewProjection({ at, f, r, u, tan }: Camera, aspect: number, indoor = false) {
  const [near, far] = indoor ? [0.006, 28] : CLIP
  const a = (far + near) / (far - near)
  const x = scaled(r, 1 / tan)
  const y = scaled(u, aspect / tan)
  return rows(x, y, scaled(f, a), f, [
    -dot(x, at),
    -dot(y, at),
    -dot(f, at) * a - (2 * far * near) / (far - near),
    -dot(f, at),
  ])
}

/** The camera of the picture on screen, for whoever marks something on it. */
export const camera = signal<Camera | null>(null)

/** Where a point of the world falls, in fractions of the picture; `null` behind. */
export function project(camera: Camera, point: Vec, aspect: number): [number, number] | null {
  const m = viewProjection(camera, aspect)
  const at = (i: number) => m[i] as number
  const [x = 0, y = 0, w = 0] = [0, 1, 3].map(
    (row) => at(row) * point[0] + at(4 + row) * point[1] + at(8 + row) * point[2] + at(12 + row),
  )
  if (w <= 0) return null
  return [0.5 + (0.5 * x) / w, 0.5 - (0.5 * y) / w]
}

/** The static shadow of the sun over ±`half` metres around `centre`: home unless told otherwise. */
export function sunMatrix(sun: Vec, half: number, centre: Vec = [0, 0, 0]) {
  const eye: Vec = [centre[0] + sun[0] * 300, centre[1] + sun[1] * 300, centre[2] + sun[2] * 300]
  const f = unit(scaled(sun, -1))
  const r = unit(cross(f, [0, 0, 1]))
  const u = cross(r, f)
  const [near, far] = [10, 700]
  const depth = 2 / (far - near)
  return rows(
    scaled(r, 1 / half),
    scaled(u, 1 / half),
    scaled(f, depth),
    [0, 0, 0],
    [-dot(r, eye) / half, -dot(u, eye) / half, -dot(f, eye) * depth - (far + near) / (far - near), 1],
  )
}

const lerp = (a: number, b: number, t: number) => a + (b - a) * t

function same(a: Vec, b: Vec) {
  return a[0] === b[0] && a[1] === b[1] && a[2] === b[2]
}

/** Clock and geometry drive the scene. The IPC sequence can advance in a pause. */
export function sameFrame(a: Pose | null, b: Pose) {
  if (!a) return false
  if (a === b) return true
  return (
    a.time === b.time &&
    a.preflight === b.preflight &&
    a.epoch === b.epoch &&
    a.workshop === b.workshop &&
    a.interior === b.interior &&
    a.site === b.site &&
    a.sky === b.sky &&
    a.whoop === b.whoop &&
    a.wind === b.wind &&
    (a.air === b.air || (!!a.air && !!b.air && same(a.air, b.air))) &&
    a.tan === b.tan &&
    same(a.at, b.at) &&
    same(a.f, b.f) &&
    same(a.r, b.r) &&
    same(a.u, b.u) &&
    same(a.drone, b.drone) &&
    (a.observer === b.observer ||
      (!a.observer && !b.observer) ||
      (!!a.observer &&
        !!b.observer &&
        a.observer.floor === b.observer.floor &&
        a.observer.whoop === b.observer.whoop &&
        same(a.observer.eye, b.observer.eye) &&
        same(a.observer.angles, b.observer.angles) &&
        a.observer.shafts.every((v, i) => v === b.observer?.shafts[i]))) &&
    (a.walker === b.walker ||
      (a.walker !== null && b.walker !== null && a.walker.every((v, i) => v === b.walker?.[i])))
  )
}

/** Somewhere between two poses of one flight. What cannot be halved comes from the later one. */
function between(a: Pose, b: Pose, k: number): Pose {
  const mix = (p: Vec, q: Vec): Vec => [lerp(p[0], q[0], k), lerp(p[1], q[1], k), lerp(p[2], q[2], k)]
  const f = unit(mix(a.f, b.f))
  const u = unit(cross(mix(a.r, b.r), f))
  const turn = (p: number, q: number) => {
    const swing = ((q - p + 540) % 360) - 180
    // Standing on its nose, a drone changes yaw and roll by half a turn at once.
    return Math.abs(swing) > 90 ? q : p + swing * k
  }
  const [from, to] = [a.observer?.angles, b.observer?.angles]
  return {
    ...b,
    at: mix(a.at, b.at),
    f,
    r: cross(f, u),
    u,
    drone: mix(a.drone, b.drone),
    air: a.air && b.air ? mix(a.air, b.air) : b.air,
    time: lerp(a.time ?? 0, b.time ?? 0, k),
    preflight: lerp(a.preflight ?? 0, b.preflight ?? 0, k),
    walker: a.walker &&
      b.walker && [
        lerp(a.walker[0], b.walker[0], k),
        lerp(a.walker[1], b.walker[1], k),
        b.walker[2],
        lerp(a.walker[3], b.walker[3], k),
      ],
    observer:
      b.observer && from && to
        ? { ...b.observer, angles: [turn(from[0], to[0]), turn(from[1], to[1]), turn(from[2], to[2])] }
        : b.observer,
  }
}

/**
 * The core has a clock and the screen another. Drawn from the newest pose, the flight comes
 * out now a little early, now a little late: it trembles. This shows it always equally late,
 * by as much as the newest pose has lately been at its oldest.
 */
export function steady() {
  /** One turn of the core and what a busy computer adds to it, in milliseconds. */
  const spread = 20
  const forget = 0.0005
  let past: Pose[] = []
  let heard = 0
  let [youngest, oldest] = [Infinity, -Infinity]
  const clock = (pose: Pose) => 1000 * ((pose.time ?? 0) + (pose.preflight ?? 0))
  return {
    /** A pose arrives. */
    hear(pose: Pose | null | undefined, now: number) {
      const last = past.at(-1)
      // Nothing joins two flights, two places, two cameras or the two sides of a pause.
      if (
        !pose ||
        !last ||
        now - heard > 100 ||
        clock(pose) < clock(last) ||
        pose.epoch !== last.epoch ||
        pose.workshop !== last.workshop ||
        pose.interior !== last.interior ||
        pose.site !== last.site ||
        !pose.observer !== !last.observer
      ) {
        past = []
        youngest = Infinity
        oldest = -Infinity
      } else if (clock(pose) === clock(last)) past.pop()
      if (!pose) return
      heard = now
      past = past.filter((old) => clock(old) > clock(pose) - 80)
      past.push(pose)
    },
    /** What to draw in the picture of `now`: never ahead of the core, which knows the walls. */
    at(now: number) {
      const newest = past.at(-1)
      if (!newest) return null
      const age = now - clock(newest)
      youngest = age < youngest ? age : youngest + (age - youngest) * forget
      oldest = age > oldest ? age : oldest + (age - oldest) * forget
      const moment = now - Math.min(oldest, youngest + spread)
      const next = past.findIndex((pose) => clock(pose) > moment)
      const [a, b = newest] = [past[next - 1], past[next]]
      return a ? between(a, b, (moment - clock(a)) / (clock(b) - clock(a))) : b
    },
  }
}

/**
 * Splits trees (8 numbers each, east and north first) into the near and the far
 * mesh by their distance to the camera; in the band between, a tree is in both.
 * Returns how many went to each.
 */
export function sortTrees(
  stand: Float32Array,
  at: Vec,
  near: Float32Array,
  far: Float32Array,
  camera?: Camera,
  aspect = 16 / 9,
) {
  let close = 0
  let distant = 0
  const horizontal = camera?.tan ?? 1
  const vertical = horizontal / aspect
  const edgeX = Math.hypot(1, horizontal)
  const edgeY = Math.hypot(1, vertical)
  for (let i = 0; i < stand.length; i += 8) {
    const x = (stand[i] as number) - at[0]
    const y = (stand[i + 1] as number) - at[1]
    const d = Math.hypot(x, y)
    if (d > FAR[1]) continue
    // Keep a generous sphere for overhanging branches, even with the trunk
    // behind the pilot. Only the camera culls trees, never the sun.
    if (camera) {
      const height = stand[i + 3] as number
      const z = (stand[i + 2] as number) + height * 0.5 - at[2]
      const radius = Math.hypot(height * 0.62, (stand[i + 4] as number) * 1.4)
      const along = (v: Vec) => v[0] * x + v[1] * y + v[2] * z
      const depth = along(camera.f)
      if (
        depth < -radius ||
        Math.abs(along(camera.r)) > horizontal * depth + radius * edgeX ||
        Math.abs(along(camera.u)) > vertical * depth + radius * edgeY
      )
        continue
    }
    if (d <= NEAR[1]) {
      for (let k = 0; k < 8; k++) near[close * 8 + k] = stand[i + k] as number
      close++
    }
    if (d >= NEAR[0]) {
      for (let k = 0; k < 8; k++) far[distant * 8 + k] = stand[i + k] as number
      distant++
    }
  }
  return [close, distant] as const
}

export interface Grid {
  nx: number
  ny: number
  cell: number
  west: number
  south: number
  heights: Float32Array<ArrayBuffer>
}

/**
 * Redistribute the 160-cell inner mesh on the bundled 5 m elevation grid.
 * Eight samples per cell under the lens bring the maximum height error from
 * triangulating a bilinear cell below 2 mm. Keep the same ±240 m footprint.
 */
export function terrainOffset(value: number) {
  const i = Math.abs(value) / 3
  const metres =
    i <= 16 ? i * 0.625 : i <= 32 ? 10 + (i - 16) * 1.25 : i <= 44 ? 30 + (i - 32) * 2.5 : 60 + (i - 44) * 5
  return Math.sign(value) * metres
}

/** Height of the ground (m above home), as the core computes it. */
export function groundHeight({ nx, ny, cell, west, south, heights }: Grid, e: number, n: number) {
  if (nx < 2 || ny < 2) return 0
  const x = Math.min(Math.max((e - west) / cell, 0), nx - 1)
  const y = Math.min(Math.max((n - south) / cell, 0), ny - 1)
  const i = Math.min(Math.floor(x), nx - 2)
  const j = Math.min(Math.floor(y), ny - 2)
  const at = (di: number, dj: number) => heights[(j + dj) * nx + i + di] as number
  return lerp(lerp(at(0, 0), at(1, 0), x - i), lerp(at(0, 1), at(1, 1), x - i), y - j)
}

/** Native-resolution terrain blocks. Cull against all four side planes with
 * conservative elevation bounds, including the shared row at each edge.
 * Outside the grid the flight model extends the border up to the haze. */
export function terrainTiles(grid: Grid, span: number) {
  const { west, south, heights, nx, ny, cell } = grid
  const cells = Math.round(span / cell)
  const half = span * 0.5
  const reach = 810
  const radius = Math.ceil(reach / span)
  const offsets = new Float32Array((2 * radius + 1) ** 2 * 2)
  const ranges = new Map<number, [number, number]>()
  const limit = (i: number, n: number) => Math.min(n - 1, Math.max(i, 0))
  function bounds(i: number, j: number): [number, number] {
    const x = limit(i * cells, nx)
    const y = limit(j * cells, ny)
    const endX = limit((i + 1) * cells, nx)
    const endY = limit((j + 1) * cells, ny)
    const key = ((y * nx + x) * 2 + Number(x === endX)) * 2 + Number(y === endY)
    const cached = ranges.get(key)
    if (cached) return cached
    let low = Infinity
    let high = -Infinity
    for (let row = y; row <= endY; row++) {
      for (let col = x; col <= endX; col++) {
        const h = heights[row * nx + col] as number
        low = Math.min(low, h)
        high = Math.max(high, h)
      }
    }
    const pair: [number, number] = [low, high]
    ranges.set(key, pair)
    return pair
  }
  return (vp: Float32Array, [east, north]: Vec) => {
    const planes = [1, -1, 2, -2].map((s) => {
      const term = (k: number) => (vp[k + 3] as number) + Math.sign(s) * (vp[k + Math.abs(s) - 1] as number)
      const x = term(0)
      const y = term(4)
      return { x, y, z: term(8), w: term(12) + half * (Math.abs(x) + Math.abs(y)) }
    })
    let used = 0
    const a = Math.floor((east - west) / span)
    const b = Math.floor((north - south) / span)
    for (let j = b - radius; j <= b + radius; j++) {
      const y = south + j * span + half
      for (let i = a - radius; i <= a + radius; i++) {
        const x = west + i * span + half
        if (
          Math.hypot(Math.max(0, Math.abs(x - east) - half), Math.max(0, Math.abs(y - north) - half)) > reach
        )
          continue
        const [low, high] = bounds(i, j)
        if (planes.some((p) => p.x * x + p.y * y + p.z * (p.z > 0 ? high : low) + p.w < -0.01)) continue
        offsets[used++] = x
        offsets[used++] = y
      }
    }
    return offsets.subarray(0, used)
  }
}

/** Give a UHD rehearsal its own budget. A deliberate hold, a seek or a
 * trip through the background is not a slow frame. A paused view only
 * needs to pay the full-resolution cost once, even as the sky changes. */
export function rehearsalScale() {
  let adapt = governor()
  let budget = 0
  let moving = 1
  let previous: number | undefined
  let changed = 0
  let paused = false
  return (now: number, time: number | undefined, rest: number) => {
    const target = Math.max(1000 / 60, rest)
    if (budget !== target) {
      budget = target
      adapt = governor(24, target)
      moving = 1
      previous = undefined
    }
    const wait = now - changed
    if (time != null && previous === time) {
      if (wait >= 160) paused = true
      return paused ? 1 : moving
    }
    if (
      time != null &&
      previous != null &&
      !paused &&
      time > previous &&
      time - previous < 0.3 &&
      wait > 0 &&
      wait < 250
    ) {
      moving = adapt(wait)
    }
    paused = false
    previous = time
    changed = now
    return moving
  }
}

/** Pixels to draw: the screen's times the quality, up to 1080p or UHD. A separate cap keeps adaptive scaling effective at 4K. */
export function pictureSize(width: number, height: number, ratio: number, scale: number, uhd = false) {
  const fraction = Math.min(Math.max(scale, 0.3), 1)
  let w = Math.max(width, 1) * Math.min(Math.max(ratio, 0.5), 4) * (uhd ? 1 : fraction)
  let h = (w * Math.max(height, 1)) / Math.max(width, 1)
  const k = uhd ? fraction * Math.min(1, 3840 / w, 2160 / h) : Math.min(1, 1920 / w, 1080 / h)
  w *= k
  h *= k
  const even = (v: number, min: number) => Math.max(min, Math.round(v / 2) * 2)
  return [even(w, 320), even(h, 180)] as const
}

/**
 * Lowers the resolution when the computer does not keep up, and raises it again
 * slowly. Fed with the milliseconds each drawn frame waited for its turn.
 */
export function governor(period = 90, budget = 1000 / 60) {
  let factor = 1
  let calm = 0
  let held = 0
  let window: number[] = []
  return (ms: number) => {
    window.push(ms)
    if (window.length < period) return factor
    const typical = window.sort((a, b) => a - b)[Math.floor((period * 2) / 3)] as number
    window = []
    if (held > 0) held--
    // Over budget by 20%: down at once, and stay down for a while.
    if (typical > 1.2 * budget && factor > 0.5) {
      factor = Math.max(0.5, factor * 0.85)
      held = 20
      calm = 0
    } else if (typical < 1.05 * budget && factor < 1 && !held && ++calm >= 4) {
      factor = Math.min(1, factor * 1.1)
      calm = 0
    }
    return factor
  }
}
