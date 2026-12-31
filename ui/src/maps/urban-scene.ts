import { clamp } from '../lib/format'
import type { Place } from '../map/MapView'
import type { Volumes } from './Footprints'
import type { BlockHit } from './flyby-blocks'
import { type CameraPose, type Coverage, covers, STREET_HEIGHT } from './flyby-camera'
import { gaps, makePath } from './flyby-path'
import { vicinity } from './footprint-tiles'

/** One sample of the simulated drone. Metres east and north of the start and
 * above the ground there. Degrees: yaw clockwise from north, pitch nose up,
 * roll right wing down. */
export interface UrbanFrame {
  t: number
  east: number
  north: number
  up: number
  yaw: number
  pitch: number
  roll: number
  throttle: number
  voltage: number
  steady: number
  soc: number
  speed: number
  climb: number
  ended: boolean
}

/** The start on the map. A flat session ignores `ground`. */
export interface UrbanOrigin {
  at: Place
  ground: number
  raised: boolean
}

/** `loading` can be tried again with the same sample. The rest are final. */
export type Boundary =
  'loading' | 'map' | 'radius' | 'terrain' | 'ceiling' | 'floor' | 'building' | 'ended' | 'invalid'

/** An accepted pose with the elevation below it. Hand it back untouched, or a
 * later change of the heights will look like a climb or a descent. */
export interface UrbanEye extends CameraPose {
  ground?: number
}

export const RADIUS = 100
const CEILING = 80
// The same metres per degree as the free camera, the building index and Rust.
const METRES = 111320
// The lens cuts walls closer than this. Checking it every metre also proves
// that no building fits between two checks.
const MARGIN = 1
// Roundoff must not refuse a drone exactly on a limit.
const SLACK = 1e-3
// Below this elevation a zero can be the sea and not a missing tile.
const SHORE = 2

const finite = (...values: number[]) => values.every(Number.isFinite)
const wrap = (degrees: number) => (degrees > 180 ? degrees - 360 : degrees < -180 ? degrees + 360 : degrees)

/** Match the workshop's fixed 25° camera on forward runs. MapLibre cannot
 * look above the horizon. Keep a second, downward view for inspecting roofs. */
export function urbanPitch(nose: number, fpv: boolean, still: boolean) {
  return clamp(90 + (fpv ? 25 : -14) + (still ? 0 : nose), 1, 85)
}

/** Move the simulated drone to its next sample only if the whole straight way
 * there is known and clear. Otherwise return the previous pose itself. A local
 * exercise over saved maps: it proves nothing about the actual surroundings. */
export function urbanStep(
  origin: UrbanOrigin,
  from: UrbanEye,
  frame: UrbanFrame,
  coverage: Coverage,
  volumes: Volumes | null,
): { eye: UrbanEye; stop?: Boundary; hit?: BlockHit; partial: boolean } {
  let partial = !volumes || volumes.pending || volumes.partial || volumes.index.limited
  const halt = (stop: Boundary, hit?: BlockHit) => ({ eye: from, stop, ...(hit && { hit }), partial })
  const { t, east, north, up, yaw, pitch, roll } = frame
  const { raised } = origin
  const [lon, lat] = origin.at
  const [x, y] = from.at
  if (
    !finite(t, east, north, up, yaw, pitch, roll) ||
    !finite(lon, lat, origin.ground, x, y, from.height, from.ground ?? 0) ||
    Math.max(Math.abs(lon), Math.abs(x)) > 180 ||
    Math.abs(lat) > 85
  )
    return halt('invalid')
  if (frame.ended) return halt('ended')
  if (Math.hypot(east, north) > RADIUS + SLACK) return halt('radius')

  const scale = METRES * Math.cos((lat * Math.PI) / 180)
  const at: Place = [wrap(lon + east / scale), lat + north / METRES]
  const dx = wrap(at[0] - x)
  const dy = at[1] - y
  const path = makePath(
    [
      [x, y, 0, 0, false],
      [...at, 0, 0, false],
    ],
    1,
  )
  const saved = (boxes: Coverage['buildings']) => covers(boxes, at) && !(path && gaps(path, boxes).length)
  if (!saved(coverage.buildings)) return halt('map')
  // Outside the saved relief the server only draws a smooth transition.
  if (raised && !saved(coverage.example ? [...coverage.relief, coverage.example] : coverage.relief))
    return halt('map')
  const datum = raised ? origin.ground : 0
  if (!volumes || (raised && datum === 0)) return halt('loading')

  const { index, whole } = volumes
  const known = ([px, py]: Place) =>
    whole
      ? [-MARGIN, MARGIN].every((e) =>
          [-MARGIN, MARGIN].every((n) => {
            const [tile] = vicinity([px + e / scale, py + n / METRES])
            return whole.some((w) => w.x === tile?.x && w.y === tile.y)
          }),
        )
      : !volumes.pending && !volumes.partial
  // MapLibre returns 0, not null, until the heights arrive.
  const surface = (p: Place, near: number) => {
    const z = volumes.ground(p)
    if (!raised) return z ? null : 0
    return z == null || !Number.isFinite(z) || (z === 0 && Math.abs(near) > SHORE) ? null : z
  }

  const first = from.ground ?? surface(from.at, datum)
  if (first == null) return halt('loading')
  const start = first + from.height
  const rise = datum + up - start
  const length = Math.hypot(dx * scale, dy * METRES, rise)
  // No real sample crosses the area three times. Bound the search.
  if (length > 3 * RADIUS) return halt('invalid')
  const checks = Math.max(1, Math.ceil(length / MARGIN))
  // The ground at the previous check.
  let here = first
  const below = raised
    ? (p: Place) => {
        const z = surface(p, here)
        if (z == null) partial = true
        return z ?? here
      }
    : undefined
  for (let i = 1; i <= checks; i++) {
    const u = i / checks
    const p: Place = i === checks ? at : [wrap(x + dx * u), y + dy * u]
    if (!known(p)) return halt(volumes.partial && !volumes.pending ? 'map' : 'loading')
    const z = surface(p, here)
    if (z == null) return halt('loading')
    const height = start + rise * u - z
    const near = index.nearest({ at: p, height, bearing: 0 }, MARGIN, below)
    if (near && near.distance < MARGIN - SLACK) {
      const { base, estimated } = near
      return halt('building', { base, height: near.height, estimated, fraction: 1 })
    }
    if (height < STREET_HEIGHT - SLACK) return halt(z - here > -rise / checks ? 'terrain' : 'floor')
    if (height > CEILING + SLACK) return halt('ceiling')
    here = z
  }
  const eye = {
    at,
    height: clamp(datum + up - here, STREET_HEIGHT, CEILING),
    bearing: ((yaw % 360) + 360) % 360,
    ground: here,
  }
  return { eye, partial }
}
