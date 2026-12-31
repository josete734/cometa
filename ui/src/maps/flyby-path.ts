import type { Place } from '../map/MapView'
import type { Route } from './plan/types'

// Keep the exact departures private. Inferring them from sampled frames misses short waits.
const timeline = Symbol('timeline')

export interface FlybyPath {
  readonly [timeline]?: readonly Stop[]
  duration: number
  distance: number
  /** Seconds at each point before its wait, including the origin. */
  arrivals: number[]
  sample(seconds: number): FlybyFrame
}

export interface FlybyFrame {
  at: Place
  /** Metres above the plan origin. */
  height: number
  bearing: number
  /** The current point at rest, the destination while travelling. */
  index: number
  waiting: boolean
  /** The photo mark of that point. */
  photo: boolean
  metres: number
}

/** A slow map must not fast-forward the tour to make up for a missed frame.
 * A suspended tab needs an explicit restart. This clock is for playback only. */
export function playbackDelta(milliseconds: number, factor: number): number | null {
  if (!Number.isFinite(milliseconds) || milliseconds > 1000) return null
  return (Math.min(120, Math.max(0, milliseconds)) * factor) / 1000
}

interface Stop {
  lon: number
  lat: number
  height: number
  photo: boolean
  arrival: number
  departure: number
  metres: number
  bearing: number
}

const RAD = Math.PI / 180
const wrap = (degrees: number) => (degrees > 180 ? degrees - 360 : degrees < -180 ? degrees + 360 : degrees)
const compass = (degrees: number) => (degrees + 360) % 360

/** Match atlas::distance, taking the short way across the date line. */
function length(lat: number, next: number, deltaLon: number) {
  if (lat === next && Math.abs(lat) === 90) return 0
  const h =
    Math.sin(((next - lat) * RAD) / 2) ** 2 +
    Math.cos(lat * RAD) * Math.cos(next * RAD) * Math.sin((deltaLon * RAD) / 2) ** 2
  return 2 * 6_371_008.8 * Math.asin(Math.sqrt(Math.min(1, h)))
}

/** A visual timeline only. The planner counts horizontal distance and every wait. */
export function makePath(points: Route, speed: number): FlybyPath | null {
  if (!Array.isArray(points) || points.length < 2 || points.length > 5000) return null
  if (!Number.isFinite(speed) || speed <= 0) return null
  const stops: Stop[] = []
  let distance = 0
  let waits = 0
  let bearing = 0
  for (const point of points) {
    if (!Array.isArray(point) || point.length !== 5) return null
    const [lon, lat, height, hold, photo] = point
    if (
      ![lon, lat, height, hold].every(Number.isFinite) ||
      Math.abs(lon) > 180 ||
      Math.abs(lat) > 90 ||
      hold < 0 ||
      typeof photo !== 'boolean'
    )
      return null
    const last = stops.at(-1)
    if (last) {
      const dx = wrap(lon - last.lon)
      const leg = length(last.lat, lat, dx)
      if (leg > 0) {
        const east = dx * Math.cos(((lat + last.lat) * RAD) / 2)
        bearing = compass(Math.atan2(east, lat - last.lat) / RAD)
        last.bearing = bearing
        distance += leg
      }
    }
    const travel = distance / speed
    const arrival = travel + waits
    waits += hold
    const departure = travel + waits
    // Reject a clock whose precision would silently erase a leg or a wait.
    if (!Number.isFinite(departure) || (hold > 0 && departure === arrival)) return null
    if (last && distance > last.metres && arrival === last.departure) return null
    stops.push({ lon, lat, height, photo, arrival, departure, metres: distance, bearing })
  }
  const duration = distance / speed + waits
  if (!distance || !duration) return null

  // Coincident points keep their own waits and share the next real leg's direction.
  for (let i = stops.length - 2; i >= 0; i--) {
    const here = stops[i] as Stop
    const next = stops[i + 1] as Stop
    if (here.metres === next.metres) here.bearing = next.bearing
  }

  function sample(seconds: number): FlybyFrame {
    const t = seconds > 0 ? Math.min(seconds, duration) : 0
    // Last arrival at or before t. Always show the origin at the very start.
    let lo = 0
    let hi = t === 0 ? 1 : stops.length
    while (lo + 1 < hi) {
      const mid = (lo + hi) >>> 1
      if ((stops[mid] as Stop).arrival <= t) lo = mid
      else hi = mid
    }
    const from = stops[lo] as Stop
    const to = stops[lo + 1]
    const waiting = t < from.departure
    if (!to || waiting || t === from.arrival) {
      return {
        at: [from.lon, from.lat],
        height: from.height,
        bearing: from.bearing,
        index: lo,
        waiting,
        photo: from.photo,
        metres: from.metres,
      }
    }
    const span = to.arrival - from.departure
    const u = (t - from.departure) / span
    // Ease only the view into the turn, keeping the route and clock exact.
    const turn = Math.max(0, 1 - (to.arrival - t) / Math.min(0.65, span / 3))
    const eased = turn * turn * (3 - 2 * turn)
    return {
      at: [wrap(from.lon + wrap(to.lon - from.lon) * u), from.lat + (to.lat - from.lat) * u],
      height: from.height * (1 - u) + to.height * u,
      bearing: compass(from.bearing + wrap(to.bearing - from.bearing) * eased),
      index: lo + 1,
      waiting: false,
      photo: to.photo,
      metres: from.metres + (to.metres - from.metres) * u,
    }
  }

  return { duration, distance, arrivals: stops.map((stop) => stop.arrival), sample, [timeline]: stops }
}

/** A fast frame can contain several turns. Test each moving leg separately
 * so a straight line between frames cannot cut across the inside of a corner.
 * The hit fraction is relative to the moving part, never to a waypoint wait. */
export function tracePath<T extends { fraction: number }>(
  path: FlybyPath,
  from: number,
  to: number,
  test: (start: number, end: number) => T | null,
): { at: number; hit: T | null } {
  const stops = path[timeline]
  if (!stops || from >= to) return { at: to, hit: null }
  let at = from
  // With a very dense import, defer the remaining distance to a later frame.
  // Binary search skips any number of coincident zero-duration points.
  for (let count = 0; count < 32 && at < to; count++) {
    let lo = 1
    let hi = stops.length
    while (lo < hi) {
      const mid = (lo + hi) >>> 1
      if ((stops[mid] as Stop).arrival <= at) lo = mid + 1
      else hi = mid
    }
    const next = stops[lo]
    if (!next) return { at: to, hit: null }
    const start = Math.max(at, (stops[lo - 1] as Stop).departure)
    const end = Math.min(to, next.arrival)
    const hit = start < end ? test(start, end) : null
    if (hit) return { at: start + (end - start) * hit.fraction, hit }
    at = end
  }
  return { at, hit: null }
}

type Box = [number, number, number, number]
export type Span = { start: number; end: number }

/** First gap still ahead of the playhead. A fast frame must not step across
 * a whole missing strip without the operator noticing. */
export function nextGap(spans: readonly Span[], at: number) {
  let lo = 0
  let hi = spans.length
  while (lo < hi) {
    const mid = (lo + hi) >>> 1
    if ((spans[mid] as Span).end <= at) lo = mid + 1
    else hi = mid
  }
  return spans[lo]
}

/** Stop just inside a hole, not on the inclusive edge of the last sheet. */
export function enterGap({ start, end }: Span) {
  return start + Math.min((end - start) / 2, 0.1)
}

/** Re-enter within the next sheet, avoiding roundoff at its exact border
 * without ever jumping over a very short mapped interval. */
export function leaveGap(spans: readonly Span[], gap: Span, duration: number) {
  const until = nextGap(spans, gap.end)?.start ?? duration
  return gap.end + Math.min((until - gap.end) / 2, 0.001)
}

type Tile = { box: Box; children?: Tile[] }

// A route can repeatedly cross thousands of tiny disjoint strips. Bound the
// work at opening and the number of intervals the viewer will have to draw.
const MAX_BOXES = 32_768
const MAX_VISITS = 750_000
const MAX_GAPS = 8192

// Pack nearby rectangles together so a long route can discard whole groups at once.
function coverageIndex(covered: readonly Box[]) {
  let tiles: Tile[] = []
  for (const box of covered.slice(0, MAX_BOXES)) {
    if (!Array.isArray(box) || box.length !== 4) continue
    const [w, s, e, n] = box
    if (![w, s, e, n].every(Number.isFinite)) continue
    if (Math.abs(w) > 180 || Math.abs(e) > 180 || s < -90 || n > 90 || s > n) continue
    if (w <= e) tiles.push({ box })
    else tiles.push({ box: [w, s, 180, n] }, { box: [-180, s, e, n] })
  }
  tiles.sort((a, b) => a.box[0] - b.box[0] || a.box[1] - b.box[1])
  while (tiles.length > 1) {
    const parents: Tile[] = []
    for (let i = 0; i < tiles.length; i += 8) {
      const children = tiles.slice(i, i + 8)
      const box: Box = [180, 90, -180, -90]
      for (const {
        box: [w, s, e, n],
      } of children) {
        box[0] = Math.min(box[0], w)
        box[1] = Math.min(box[1], s)
        box[2] = Math.max(box[2], e)
        box[3] = Math.max(box[3], n)
      }
      parents.push({ box, children })
    }
    tiles = parents
  }
  return tiles[0]
}

/** Seconds without proven map coverage. Rectangles are west, south, east, north.
 * Cap both indexing and intersecting work. Unchecked areas remain gaps. */
export function gaps(path: FlybyPath, covered: readonly Box[]): Span[] {
  const stops = path[timeline]
  const root = coverageIndex(covered)
  if (!stops || !root) return [{ start: 0, end: path.duration }]
  const result: Span[] = []
  let remaining = MAX_VISITS
  function missing(start: number, end: number) {
    if (start >= end) return
    const last = result.at(-1)
    if (last && last.end === start) last.end = end
    else if (last && result.length >= MAX_GAPS) {
      last.end = path.duration
      remaining = -1
    } else result.push({ start, end })
  }

  const check = (from: Stop, to: Stop, start: number, end: number) => {
    if (start === end) return
    const x = from.lon
    const y = from.lat
    // Shift the endpoint before subtracting, just like a shifted tile edge.
    // Otherwise an edge at the destination can leave a rounding-sized gap.
    const delta = to.lon - x
    const target = to.lon + (delta > 180 ? -360 : delta < -180 ? 360 : 0)
    const dx = target - x
    const dy = to.lat - y
    const hits: Span[] = []
    let full = false
    // Clip the same linear interpolation as sample() on both axes. A wait
    // has two constant coordinates and either hits for its full span or misses.
    function visit(tile: Tile, shift: number) {
      if (full || --remaining < 0) return
      const [w, s, e, n] = tile.box
      let a = 0
      let b = 1
      if (dx === 0) {
        if (x < w + shift || x > e + shift) return
      } else {
        a = Math.max(a, ((dx > 0 ? w : e) + shift - x) / dx)
        b = Math.min(b, ((dx > 0 ? e : w) + shift - x) / dx)
      }
      if (dy === 0) {
        if (y < s || y > n) return
      } else {
        a = Math.max(a, ((dy > 0 ? s : n) - y) / dy)
        b = Math.min(b, ((dy > 0 ? n : s) - y) / dy)
      }
      if (a >= b) return
      if (tile.children) {
        for (const child of tile.children) visit(child, shift)
        return
      }
      // Neighbouring tiles often overlap or touch. Combine before sorting.
      const last = hits.at(-1)
      if (last && a <= last.end && b >= last.start) {
        a = Math.min(a, last.start)
        b = Math.max(b, last.end)
        hits.pop()
      }
      if (a === 0 && b === 1) full = true
      else hits.push({ start: a, end: b })
    }
    visit(root, 0)
    // Move the opposite side's boxes into the unwrapped longitude of this leg.
    if (target >= 180) visit(root, 360)
    if (target <= -180) visit(root, -360)
    if (full) return
    if (remaining < 0) return missing(start, path.duration)
    const at = (u: number) => (u === 1 ? end : start + (end - start) * u)
    let through = 0
    for (const hit of hits.sort((a, b) => a.start - b.start)) {
      if (hit.start > through) missing(at(through), at(hit.start))
      if (remaining < 0) return
      through = Math.max(through, hit.end)
    }
    missing(at(through), end)
  }

  for (const [i, stop] of stops.entries()) {
    check(stop, stop, stop.arrival, stop.departure)
    if (remaining < 0) break
    const next = stops[i + 1]
    if (next) check(stop, next, stop.departure, next.arrival)
    if (remaining < 0) break
  }
  return result
}
