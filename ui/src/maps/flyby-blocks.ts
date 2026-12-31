import type { Place } from '../map/MapView'
import type { CameraPose } from './flyby-camera'

/** Volumes in one snapshot of the rehearsal map. A miss says nothing about
 * unloaded tiles, omitted buildings or the actual surroundings. */
export interface BlockHit {
  estimated: boolean
  base: number
  height: number
  fraction: number
}

type Ground = (at: Place) => number | null

interface Footprint {
  rings: Point[][]
  estimated: boolean
}

export interface BlockIndex {
  readonly size: number
  /** The budget may have omitted local volumes. This does not track tile loading. */
  readonly limited: boolean
  /** Whole outlines whose bounds overlap a square of half-width radius (up to 300 m).
   * Points are metres east and north. Close each ring and fill each footprint even-odd. */
  nearby(at: Place, radius: number): Footprint[]
  /** Distance in metres to the closest closed solid within a local radius (up to 300 m). */
  nearest(eye: CameraPose, radius: number, ground?: Ground): (BlockHit & { distance: number }) | null
  /** Keep a metre around the free camera at the new pose. Use crossing for the path itself. */
  clearance(from: CameraPose, to: CameraPose, ground?: Ground): BlockHit | null
  /** Strictly inside a visible volume. A wall or roof touch alone is not inside. */
  at(eye: CameraPose, ground?: Ground): BlockHit | null
  /** First newly entered volume. A pose already inside a shell is free to leave. */
  crossing(from: CameraPose, to: CameraPose, ground?: Ground): BlockHit | null
}

interface Feature {
  id?: string | number
  tile?: unknown
  /** Packed local tiles can reject distant boxes without unpacking geometry. */
  withinMercator?(u: number, v: number, radius: number): boolean
  packedVertices?: number
  properties?: Record<string, unknown> | null
  geometry: { type: string; coordinates?: unknown } | null
}

type Point = [number, number]
interface Block {
  group?: string
  estimated: boolean
  height: number
  base: number
  rings: Point[][]
  centre: Place
  x0: number
  x1: number
  y0: number
  y1: number
  count: number
  distance: number
}

// Web Mercator at z15 in MapLibre's 8192 units per tile. The grid wraps in x.
const WORLD = 2 ** 15 * 8192
const CELL = 256
const COLUMNS = WORLD / CELL
const MAX_BLOCKS = 4096
const MAX_FEATURES = MAX_BLOCKS * 4
const MAX_VERTICES = 80000
const MAX_POLYGON_POINTS = 1024
const MAX_OUTLINES = 100
const MAX_DRAW_POINTS = 1600
const RAD = Math.PI / 180
const unit = (lat: number) => (111320 * 360 * Math.cos(lat * RAD)) / WORLD
const align = (x: number, ref: number) => x - Math.round((x - ref) / WORLD) * WORLD
const cellKey = (x: number, y: number) => y * COLUMNS + ((x + COLUMNS) % COLUMNS)

function project(at: unknown): Point | null {
  if (!Array.isArray(at)) return null
  const [lon, lat] = at
  if (!Number.isFinite(lon) || !Number.isFinite(lat) || Math.abs(lat) > 85.1 || Math.abs(lon) > 540)
    return null
  return [(WORLD * lon) / 360, (-WORLD * Math.asinh(Math.tan(lat * RAD))) / (2 * Math.PI)]
}

// MapLibre 6.23 attaches canonical coordinates to source query results. The
// worker can subdivide a stored z15 tile, so use the reported zoom for its box.
function tileDistance(raw: unknown, [cx, cy]: Point): number | null {
  if (!raw || typeof raw !== 'object') return null
  const { z, x, y } = raw as { z?: number; x?: number; y?: number }
  if (z == null || !Number.isInteger(z) || z < 0 || z > 30) return null
  const count = 2 ** z
  if (
    x == null ||
    !Number.isInteger(x) ||
    x < 0 ||
    x >= count ||
    y == null ||
    !Number.isInteger(y) ||
    y < 0 ||
    y >= count
  )
    return null
  const size = WORLD / count
  const left = x * size - WORLD / 2
  const top = y * size - WORLD / 2
  const px = align(cx, left + size / 2)
  return Math.hypot(Math.max(0, left - px, px - left - size), Math.max(0, top - cy, cy - top - size))
}

/** Source queries can put the closest tile last. MapLibre shares one
 * coordinate object across the consecutive features of a tile. Saved
 * polygons also have their own bounds, including the tile buffer. */
function closest(features: readonly Feature[], origin: Point, reach: number) {
  const runs = []
  for (let start = 0; start < features.length; ) {
    const tile = features[start]?.tile
    let end = start + 1
    while (end < features.length && features[end]?.tile === tile) end++
    const distance = tileDistance(tile, origin)
    if (distance == null || distance <= reach || features[start]?.withinMercator)
      runs.push({ start, end, distance: distance ?? Infinity })
    start = end
  }
  runs.sort((a, b) => a.distance - b.distance)
  const u = origin[0] / WORLD + 0.5
  const v = origin[1] / WORLD + 0.5
  const radius = reach / WORLD
  const kept: Feature[] = []
  for (const { start, end } of runs) {
    for (let i = start; i < end; i++) {
      const feature = features[i] as Feature
      // Check the polygon BEFORE charging it. A crowded tile near a corner
      // must not exhaust the budget ahead of a wall in the next tile.
      if (feature?.withinMercator && !feature.withinMercator(u, v, radius)) continue
      if (kept.length === MAX_FEATURES) return { kept, limited: true }
      kept.push(feature)
    }
  }
  return { kept, limited: false }
}

function polygon(raw: unknown[], near: Point | null, feature: Feature): Block | null {
  const props = feature.properties
  const recorded = Number(props?.height)
  // Keep the passage under elevated parts open. An absent or contradictory
  // roof gets the same estimated storey as the map in facades.ts.
  const base = Math.min(1000, Math.max(0, Number(props?.min_height) || 0))
  const estimated = !(recorded > base && Number.isFinite(recorded))
  const height = Math.min(1000, estimated ? Math.max(7, base + 3) : recorded)
  if (base >= height) return null
  const rings: Point[][] = []
  let x0 = Infinity
  let x1 = -Infinity
  let y0 = Infinity
  let y1 = -Infinity
  let sx = 0
  let sy = 0
  let count = 0
  for (const coordinates of raw) {
    if (!Array.isArray(coordinates)) return null
    const ring: Point[] = []
    for (const coord of coordinates) {
      const p = project(coord)
      if (!p) return null
      if (count) p[0] = align(p[0], x0)
      ring.push(p)
      x0 = Math.min(x0, p[0])
      x1 = Math.max(x1, p[0])
      y0 = Math.min(y0, p[1])
      y1 = Math.max(y1, p[1])
      count++
    }
    const first = ring[0]
    const last = ring.at(-1)
    if (first && last && first[0] === last[0] && first[1] === last[1]) {
      ring.pop()
      count--
    }
    if (ring.length < 3) return null
    // The extrusion shader samples the DEM at the mean of the unclosed
    // vertices, including holes. Each polygon of a MultiPolygon has its own.
    for (const [x, y] of ring) {
      sx += x
      sy += y
    }
    rings.push(ring)
  }
  if (x1 <= x0 || y1 <= y0 || x1 - x0 >= WORLD / 2) return null
  const centre: Place = [
    (align(Math.floor(sx / count), 0) * 360) / WORLD,
    Math.atan(Math.sinh((-Math.floor(sy / count) * 2 * Math.PI) / WORLD)) / RAD,
  ]
  const x = near ? align(near[0], x0) : x0
  const y = near?.[1] ?? y0
  const distance = Math.max(0, x0 - x, x - x1) ** 2 + Math.max(0, y0 - y, y - y1) ** 2
  const group = feature.id == null ? undefined : `${props?.kind}/${feature.id}/${base}/${height}`
  return { group, height, base, estimated, centre, rings, x0, x1, y0, y1, count, distance }
}

// Buffers can repeat a complete feature. Never deduplicate by ID alone:
// clipped fragments on opposite sides of a tile usually share that ID.
function sameVolume(a: Block, b: Block) {
  return (
    a.height === b.height &&
    a.base === b.base &&
    a.estimated === b.estimated &&
    a.rings.length === b.rings.length &&
    a.rings.every((ring, i) => {
      const other = b.rings[i]
      return (
        other?.length === ring.length && ring.every(([x, y], j) => x === other[j]?.[0] && y === other[j]?.[1])
      )
    })
  )
}

/** Grid keys for a small bounding box. Keep large polygons separately and
 * use a bounded linear scan for long seeks instead of walking the world. */
function cells(x0: number, y0: number, x1: number, y1: number): number[] | null {
  const left = Math.floor(x0 / CELL)
  const right = Math.floor(x1 / CELL)
  const top = Math.floor(y0 / CELL)
  const bottom = Math.floor(y1 / CELL)
  if ((right - left + 1) * (bottom - top + 1) > 64) return null
  const keys: number[] = []
  for (let y = top; y <= bottom; y++) for (let x = left; x <= right; x++) keys.push(cellKey(x, y))
  return keys
}

// Even-odd across all rings preserves courtyards. A touch along a wall or
// roof must not trap a camera that is moving tangentially or leaving.
function inside(block: Block, x: number, y: number) {
  let inRing = false
  for (const ring of block.rings) {
    let [a, b] = ring[ring.length - 1] as Point
    for (const [c, d] of ring) {
      const side = (x - a) * (d - b) - (y - b) * (c - a)
      if (side === 0 && (x - a) * (x - c) <= 0 && (y - b) * (y - d) <= 0) return false
      if (b > y !== d > y && (d > b ? side < 0 : side > 0)) inRing = !inRing
      a = c
      b = d
    }
  }
  return inRing
}

// Squared distance in grid units to the filled polygon, including the edges
// of its courtyards. Closing each ring here also covers unclosed input.
function footprintDistance2(block: Block, x: number, y: number) {
  if (x >= block.x0 && x <= block.x1 && y >= block.y0 && y <= block.y1 && inside(block, x, y)) return 0
  let best = Infinity
  for (const ring of block.rings) {
    let [a, b] = ring[ring.length - 1] as Point
    for (const [c, d] of ring) {
      const dx = c - a
      const dy = d - b
      const length2 = dx * dx + dy * dy
      const t = length2 ? Math.max(0, Math.min(1, ((x - a) * dx + (y - b) * dy) / length2)) : 0
      best = Math.min(best, (x - a - t * dx) ** 2 + (y - b - t * dy) ** 2)
      a = c
      b = d
    }
  }
  return best
}

interface Span {
  block: Block
  enter: number
  leave: number
  startsInside: boolean
}

/** Split the camera segment at every facade and floor crossing. Sampling
 * the intervals catches narrow volumes even when both endpoints are outside. */
function spans(
  out: Span[],
  block: Block,
  x: number,
  y: number,
  dx: number,
  dy: number,
  z: number,
  dz: number,
  floor: number,
) {
  const cuts = [0, 1]
  if (dz) {
    for (const plane of [floor, block.height]) {
      const t = (plane - z) / dz
      if (t > 0 && t < 1) cuts.push(t)
    }
  }
  if (dx || dy) {
    for (const ring of block.rings) {
      let [a, b] = ring[ring.length - 1] as Point
      for (const [c, d] of ring) {
        const det = dx * (d - b) - dy * (c - a)
        if (det) {
          const t = ((a - x) * (d - b) - (b - y) * (c - a)) / det
          const u = ((a - x) * dy - (b - y) * dx) / det
          if (t > 0 && t < 1 && u >= 0 && u <= 1) cuts.push(t)
        }
        a = c
        b = d
      }
    }
  }
  cuts.sort((a, b) => a - b)
  const within = (t: number) => {
    const h = z + dz * t
    return h > floor && h < block.height && inside(block, x + dx * t, y + dy * t)
  }
  let enter = 0
  let start = within(0)
  // Exactly on a tile cut, neither fragment contains the starting point.
  // Continue across the cut only if the same feature ends just behind us.
  if (!start && block.group && (dx || dy) && within(-1e-4 / Math.max(1, Math.abs(dx), Math.abs(dy)))) {
    out.push({ block, enter: 0, leave: 0, startsInside: true })
  }
  for (const leave of cuts) {
    if (leave - enter < 1e-10) continue
    if (within((enter + leave) / 2)) out.push({ block, enter, leave, startsInside: start })
    else start = false
    enter = leave
  }
}

export function blockIndex(features: readonly Feature[], near?: Place): BlockIndex {
  const origin = project(near)
  const reach = origin && near ? 300 / unit(near[1]) : Infinity
  const selection = origin ? closest(features, origin, reach) : null
  const selected = selection?.kept ?? features
  const blocks: Block[] = []
  const seen = new Map<string | number, Block>()
  let limited = selection?.limited ?? false
  let budget = MAX_VERTICES * 2
  let scanned = 0
  scan: for (let i = 0; i < selected.length; i++) {
    if (i >= MAX_FEATURES) {
      limited = true
      break
    }
    const feature = selected[i]
    const kind = feature?.properties?.kind
    if (!feature || (kind !== 'building' && kind !== 'building_part')) continue
    // A single saved polygon can exhaust a tile. Never materialise thousands
    // of coordinate arrays for an outline we already know we must omit.
    if (feature.packedVertices != null && feature.packedVertices > MAX_POLYGON_POINTS) {
      limited = true
      continue
    }
    const geometry = feature.geometry
    if (!geometry || !Array.isArray(geometry.coordinates)) continue
    const parts =
      geometry.type === 'Polygon'
        ? [geometry.coordinates]
        : geometry.type === 'MultiPolygon'
          ? geometry.coordinates
          : []
    for (const part of parts) {
      if (++scanned > MAX_FEATURES) {
        limited = true
        break scan
      }
      if (!Array.isArray(part)) continue
      const n =
        part.length > MAX_POLYGON_POINTS / 3
          ? Infinity
          : part.reduce((sum, ring) => sum + (Array.isArray(ring) ? ring.length : 0), 0)
      if (n > MAX_POLYGON_POINTS) {
        limited = true
        continue
      }
      budget -= n
      if (budget < 0) {
        limited = true
        break scan
      }
      const block = polygon(part, origin, feature)
      if (!block) continue
      const key = feature.id ?? `${block.x0}/${block.y0}`
      const previous = seen.get(key)
      if (previous && sameVolume(previous, block)) continue
      seen.set(key, block)
      blocks.push(block)
    }
  }
  if (origin && (blocks.length > MAX_BLOCKS || budget < MAX_VERTICES))
    blocks.sort((a, b) => a.distance - b.distance)
  const grid = new Map<number, Block[]>()
  const wide: Block[] = []
  let used = 0
  for (const [i, block] of blocks.entries()) {
    used += block.count
    if (i >= MAX_BLOCKS || used > MAX_VERTICES) {
      // The sorted tail may belong to a large tile whose closest edge is
      // nearby but whose remaining buildings all lie beyond the local radius.
      if (block.distance <= reach * reach) limited = true
      blocks.length = i
      break
    }
    const keys = cells(block.x0, block.y0, block.x1, block.y1)
    if (!keys) wide.push(block)
    else
      for (const key of keys) {
        const list = grid.get(key)
        if (list) list.push(block)
        else grid.set(key, [block])
      }
  }

  function nearby(at: Place, radius: number): Footprint[] {
    const centre = project(at)
    if (!centre || Math.abs(at[0]) > 180 || !blocks.length || !Number.isFinite(radius) || radius <= 0)
      return []
    // Same local metres per degree as the camera. Mercator y increases south.
    const scale = unit(at[1])
    const half = Math.min(300, radius) / scale
    const [cx, cy] = centre
    // Expand locally instead of scanning the city for a dense plan. Once
    // 100 bounds touch the inscribed circle, no unseen block can be closer.
    const local = new Set(wide)
    const candidates = []
    for (let reach = Math.min(half, CELL / 2); ; reach = Math.min(half, reach * 2)) {
      const left = Math.floor((cx - reach) / CELL)
      const right = Math.floor((cx + reach) / CELL)
      const bottom = Math.floor((cy + reach) / CELL)
      for (let y = Math.floor((cy - reach) / CELL); y <= bottom; y++) {
        for (let x = left; x <= right; x++) {
          const list = grid.get(cellKey(x, y))
          if (list) for (const block of list) local.add(block)
        }
      }
      const complete = reach === half || local.size === blocks.length
      if (!complete && local.size < MAX_OUTLINES) continue
      candidates.length = 0
      for (const block of local) {
        const x = align(cx, block.x0)
        const dx = Math.max(0, block.x0 - x, x - block.x1)
        const dy = Math.max(0, block.y0 - cy, cy - block.y1)
        if (dx > half || dy > half) continue
        const distance = dx * dx + dy * dy
        if (complete || distance <= reach * reach) candidates.push({ block, x, distance })
      }
      if (complete || candidates.length >= MAX_OUTLINES) break
    }
    candidates.sort((a, b) => a.distance - b.distance)
    const result: Footprint[] = []
    let remaining = MAX_DRAW_POINTS
    for (const { block, x } of candidates) {
      // Discard the whole polygon if its courtyards would be cut off.
      if (block.count > remaining) continue
      const rings = block.rings.map((ring) =>
        ring.map(([px, py]): Point => [(px - x) * scale, (cy - py) * scale]),
      )
      result.push({ rings, estimated: block.estimated })
      remaining -= block.count
      if (result.length === MAX_OUTLINES || remaining < 3) break
    }
    return result
  }

  function candidates(x0: number, y0: number, x1: number, y1: number) {
    const keys = cells(x0, y0, x1, y1)
    if (!keys) return blocks
    const local = new Set(wide)
    for (const key of keys) for (const block of grid.get(key) ?? []) local.add(block)
    return local
  }

  function nearest(eye: CameraPose, radius: number, ground?: Ground) {
    if (!blocks.length || !Number.isFinite(radius) || radius <= 0 || !Number.isFinite(eye.height)) return null
    const centre = project(eye.at)
    if (!centre || Math.abs(eye.at[0]) > 180) return null
    const [cx, y] = centre
    const scale = unit(eye.at[1])
    const reach = Math.min(300, radius)
    const half = reach / scale
    let best: Block | undefined
    let best2 = reach ** 2
    let surface: number | null | undefined = ground ? undefined : null
    for (const block of candidates(cx - half, y - half, cx + half, y + half)) {
      const x = align(cx, block.x0)
      const dx = Math.max(0, block.x0 - x, x - block.x1)
      const dy = Math.max(0, block.y0 - y, y - block.y1)
      if ((dx * dx + dy * dy) * scale * scale > best2) continue
      // On a flat map the eye may be far above a whole district.
      if (surface === null && eye.height > block.height && (eye.height - block.height) ** 2 > best2) continue
      const horizontal2 = footprintDistance2(block, x, y) * scale * scale
      if (horizontal2 > best2) continue
      // Match the extrusion's centroid and its below-ground skirt. Ask for
      // elevations only after rejecting distant walls, including courtyard edges.
      if (ground && surface === undefined) surface = ground(eye.at)
      const datum = surface == null ? null : ground?.(block.centre)
      let z = eye.height
      let floor = block.base
      if (surface != null && datum != null && Number.isFinite(surface + datum)) {
        z += surface - datum
        if (floor === 0) floor = -10
      }
      const distance2 = horizontal2 + Math.max(0, floor - z, z - block.height) ** 2
      if (distance2 > best2 || (distance2 === best2 && best && (!best.estimated || block.estimated))) continue
      best2 = distance2
      best = block
      if (best2 === 0 && !best.estimated) break
    }
    if (!best) return null
    const { base, height, estimated } = best
    return { base, height, estimated, fraction: 0, distance: Math.sqrt(best2) }
  }

  function clearance(from: CameraPose, to: CameraPose, ground?: Ground): BlockHit | null {
    if (from.height === to.height && from.at[0] === to.at[0] && from.at[1] === to.at[1]) return null
    if (!Number.isFinite(from.height) || !project(from.at) || Math.abs(from.at[0]) > 180) return null
    const next = nearest(to, 1, ground)
    // Compare the distance to the union, so a camera already in a narrow gap
    // or across a tile seam can turn, slide along a wall and move out again.
    const tolerance = 1e-5
    if (!next || next.distance >= 1 - tolerance || nearest(from, next.distance + tolerance, ground))
      return null
    const { base, height, estimated } = next
    return { base, height, estimated, fraction: 1 }
  }

  function query(from: CameraPose, to: CameraPose | null, ground?: Ground): BlockHit | null {
    if (!blocks.length) return null
    const end = to ?? from
    const a = project(from.at)
    const b = project(end.at)
    if (!a || !b || !Number.isFinite(from.height) || !Number.isFinite(end.height)) return null
    b[0] = align(b[0], a[0])
    const dx = b[0] - a[0]
    const dy = b[1] - a[1]
    const local = candidates(
      Math.min(a[0], b[0]),
      Math.min(a[1], b[1]),
      Math.max(a[0], b[0]),
      Math.max(a[1], b[1]),
    )
    const contacts: Span[] = []
    let point: BlockHit | null = null
    let g0: number | null | undefined
    let g1: number | null | undefined
    for (const block of local) {
      const x = align(a[0], block.x0)
      if (
        Math.max(x, x + dx) < block.x0 ||
        Math.min(x, x + dx) > block.x1 ||
        Math.max(a[1], b[1]) < block.y0 ||
        Math.min(a[1], b[1]) > block.y1
      )
        continue
      if (!to && !inside(block, x, a[1])) continue
      // Only ask the renderer for DEM samples after the horizontal tests.
      if (ground && g0 === undefined) {
        g0 = ground(from.at)
        g1 = to ? ground(end.at) : g0
      }
      const centre = ground?.(block.centre)
      let z = from.height
      let dz = end.height - from.height
      let floor = block.base
      if (centre != null && g0 != null && g1 != null && Number.isFinite(centre + g0 + g1)) {
        z += g0 - centre
        dz += g1 - g0
        // MapLibre extends zero-base walls ten metres into slopes.
        if (floor === 0) floor = -10
      }
      if (Math.min(z, z + dz) >= block.height || Math.max(z, z + dz) <= floor) continue
      if (!to) {
        const { base, height, estimated } = block
        point = { base, height, estimated, fraction: 0 }
        if (!estimated) return point
        continue
      }
      spans(contacts, block, x, a[1], dx, dy, z, dz, floor)
    }
    if (!contacts.length) return point
    // A clipped feature may resume on the other side of a tile. Allow
    // exiting its contiguous fragments, but keep separate buildings solid.
    const exits = new Map<string, number>()
    contacts.sort(
      (a, b) =>
        a.enter - b.enter ||
        Number(b.startsInside) - Number(a.startsInside) ||
        Number(a.block.estimated) - Number(b.block.estimated),
    )
    for (const { block, enter, leave, startsInside } of contacts) {
      const { group, base, height, estimated } = block
      if (to && (startsInside || (group && enter <= (exits.get(group) ?? -1) + 1e-10))) {
        if (group) exits.set(group, Math.max(leave, exits.get(group) ?? 0))
        continue
      }
      return { base, height, estimated, fraction: enter }
    }
    return null
  }
  return {
    size: blocks.length,
    limited,
    nearby,
    nearest,
    clearance,
    at: (eye, ground) => query(eye, null, ground),
    crossing: (from, to, ground) => query(from, to, ground),
  }
}
