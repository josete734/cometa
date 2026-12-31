import type { Flight } from '../bridge/types'
import { clamp } from '../lib/format'
import type { Place } from '../map/MapView'
import type { Look } from '../map/style'
import type { FlybyFrame } from './flyby-path'
import type { Profile } from './plan/types'
import type { Choice } from './types'

type Box = [number, number, number, number]
export interface Coverage {
  revision: number
  saver?: boolean
  mode?: 1 | 2
  aerial: Box[]
  /** Imagery detailed enough to place simulated vegetation locally. */
  canopy?: Box[]
  /** Optional, local above-ground data. Never used as the terrain profile. */
  surfaces?: Box[]
  streets: Box[]
  buildings: Box[]
  relief: Box[]
  example?: Box
  origins?: {
    bundled: number[]
    photo: string
    terrain: string
    surface?: string
    examplePhoto: string
    exampleTerrain: string
  }
}

/** The map preview owns no session, flight controls, or plan mutations. */
export function offline(linked: boolean, flight?: Flight, allowed?: boolean) {
  return !!(
    linked &&
    allowed &&
    flight &&
    flight.source === 'none' &&
    flight.link.stage === 'off' &&
    !flight.flying
  )
}

/** Selecting a preset only estimates disk use. The normal download button still confirms it. */
export function scenery(reach: 'view' | 'route', center?: Place): Choice {
  return {
    reach,
    ...(reach === 'view' && center && { center }),
    aerial: true,
    streets: true,
    relief: true,
    topo: false,
    detail: 2,
    px: null,
    cell_m: null,
    street_zoom: null,
    relief_zoom: null,
    png: false,
  }
}

export function covers(boxes: Box[], [x, y]: Place): boolean {
  return boxes.some(([w, s, e, n]) => (w <= e ? x >= w && x <= e : x >= w || x <= e) && y >= s && y <= n)
}

/** Attribute the visible region, including both origins at a seam. A pitched
 * camera can see sheets ahead even with the lens outside their rectangle. */
export function tourCredits(info: Coverage, view: Box, look: Look, street?: string): string | undefined {
  const { origins, example } = info
  if (!origins || !view.every(Number.isFinite)) return
  const [west, south, east, north] = view
  const last = east < west ? east + 360 : east
  const visible = ([w, s, e, n]: Box) => {
    if (n < south || s > north) return false
    const right = e < w ? e + 360 : e
    // Include a sheet across the date line, even in an unwrapped viewport.
    return w + 360 * Math.ceil((west - right) / 360) <= last
  }
  const labels = new Set<string>()
  if (street && info.streets.some(visible)) labels.add(street)
  if (look.base === 'aerial') {
    info.aerial.forEach((box, i) => {
      if (visible(box)) labels.add(origins.bundled.includes(i) ? origins.examplePhoto : origins.photo)
    })
  }
  if (look.relief || look.raised) {
    if (example && visible(example)) labels.add(origins.exampleTerrain)
    if (info.relief.some(visible)) labels.add(origins.terrain)
  }
  if (look.lidar && origins.surface && info.surfaces?.some(visible)) labels.add(origins.surface)
  return [...labels].join(' · ') || undefined
}

export const CAMERA_FOV = 55

/** Vertical distance to the map's reference plane. MapLibre puts the near
 * plane at 1/50 of the viewport height at the reference point. At low angles
 * that can cut metres off a roof. Pull the reference closer along the optical
 * axis, keeping the actual eye, orientation and field of view unchanged. */
export function referenceDrop(
  height: number,
  pitch: number,
  aspect: number,
  distance?: (radius: number) => number | undefined,
) {
  if (!distance || pitch <= 0 || !Number.isFinite(aspect) || aspect <= 0) return height
  const t = Math.tan((CAMERA_FOV * Math.PI) / 360)
  // The bounding sphere of all four corners also covers a banked camera.
  const ratio = ((t / 25) * Math.hypot(1, t, t * aspect)) / Math.cos((pitch * Math.PI) / 180)
  const range = (ratio * height) / 0.8
  if (range <= 1) return height
  const near = distance(range)
  return near == null ? height : Math.min(height, (0.8 * Math.max(1, near)) / ratio)
}

export function landscape(info: Coverage, at: Place, photo: boolean, blocks: boolean): Look | null {
  const aerial = covers(info.aerial, at)
  const streets = covers(info.streets, at)
  if (!aerial && !streets) return null
  return {
    base: aerial && (photo || !streets) ? 'aerial' : 'streets',
    raised: true,
    flyby: blocks && streets && covers(info.buildings, at) ? 'buildings' : 'ground',
  }
}

/** Clearance is from this revision's profile, never from the renderer, whose
 * terrain also includes interpolated edges and the bundled example field. */
export function clearance(profile: Profile | null, metres: number): number | null {
  if (!profile || !Number.isFinite(metres)) return null
  const { dist, ground, route } = profile
  let lo = 0
  let hi = dist.length - 1
  if (hi < 0 || metres < (dist[lo] as number) || metres > (dist[hi] as number) + 1e-4) return null
  while (hi - lo > 1) {
    const mid = (hi + lo) >>> 1
    if ((dist[mid] as number) <= metres) lo = mid
    else hi = mid
  }
  const margin = (i: number) => {
    const z = ground[i]
    const h = route[i]
    return z == null || h == null || !Number.isFinite(h - z) ? null : h - z
  }
  const start = dist[lo] as number
  const end = dist[hi] as number
  if (metres >= end) return margin(hi)
  if (metres === start) return margin(lo)
  const a = margin(lo)
  const b = margin(hi)
  return a == null || b == null || end <= start ? null : a + ((b - a) * (metres - start)) / (end - start)
}

export type Direction = 'forward' | 'back' | 'left' | 'right' | 'rise' | 'sink' | 'west' | 'east'
export interface CameraPose {
  at: Place
  height: number
  bearing: number
}

/** Only the local camera and the patterns drawn from it may go down to street level. */
export const STREET_HEIGHT = 2
export const PLAN_FLOOR = 6

/** A downward street view on a tall screen can exceed the renderer's zoom
 * limit. Move the reference plane along the same ray before it gets clipped.
 * Doubling the distance costs one zoom level. The eye stays in place. */
export function zoomDrop(drop: number, zoom: number | undefined, limit: number) {
  return zoom != null && Number.isFinite(zoom) && zoom > limit ? drop * 2 ** (zoom - limit) : drop
}

export function cameraPose(frame: FlybyFrame, above: number | null, pattern = false): CameraPose {
  // Keep the eye above the drawing even if a planned leg crosses the ground.
  // Never replace the plan height, clearance or warning with the clipped value.
  const floor = pattern ? STREET_HEIGHT : PLAN_FLOOR
  const height = pattern ? frame.height : (above ?? frame.height)
  return { at: frame.at, bearing: frame.bearing, height: clamp(height, floor, 2000) }
}
