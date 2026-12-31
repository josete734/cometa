import type { Place } from '../map/MapView'

export type Tile = { z: 15; x: number; y: number }

const COUNT = 2 ** 15
const RAD = Math.PI / 180
const MAX_LAT = Math.atan(Math.sinh(Math.PI)) / RAD
// Match the local decoder. The collision index has its own, smaller budget.
const MAX_PARTS = 16384
const MAX_VERTICES = 160000

/** The stored z15 tiles touching a 90 m disk around the camera, closest
 * first. Even at the Mercator limit a tile is over 105 m wide. */
export function vicinity(at: Place): Tile[] {
  if (!Array.isArray(at) || !Number.isFinite(at[0]) || !Number.isFinite(at[1]) || Math.abs(at[1]) > 90)
    return []
  const lat = Math.max(-MAX_LAT, Math.min(MAX_LAT, at[1])) * RAD
  const cx = COUNT * (0.5 + (at[0] % 360) / 360)
  const cy = COUNT * (0.5 - Math.asinh(Math.tan(lat)) / (2 * Math.PI))
  const radius = (90 * COUNT) / (111320 * 360 * Math.cos(lat))
  const row = Math.max(0, Math.min(COUNT - 1, Math.floor(cy)))
  const column = Math.floor(cx)
  const hits: { tile: Tile; distance: number }[] = []
  for (const y of [row, row - 1, row + 1]) {
    if (y < 0 || y >= COUNT) continue
    for (const x of [column, column - 1, column + 1]) {
      const distance = Math.hypot(Math.max(0, x - cx, cx - x - 1), Math.max(0, y - cy, cy - y - 1))
      if (distance <= radius) hits.push({ tile: { z: 15, x: (x + COUNT) % COUNT, y }, distance })
    }
  }
  return hits.sort((a, b) => a.distance - b.distance).map((hit) => hit.tile)
}

interface Packed {
  data: Int32Array
  x0: number
  y0: number
  size: number
}

/** One polygon per feature. Share the tile and keep the original integer
 * coordinates packed until blockIndex actually requests the geometry. */
class Part {
  readonly tile: Tile
  readonly id: string | undefined
  readonly packedVertices: number
  readonly properties: { kind: string; height: number | null; min_height: number }
  readonly #source: Packed
  readonly #first: number
  readonly #end: number

  constructor(
    tile: Tile,
    source: Packed,
    first: number,
    end: number,
    vertices: number,
    id: string | null,
    height: number | null,
    base: number,
  ) {
    this.tile = tile
    this.id = id ?? undefined
    this.packedVertices = vertices
    this.properties = { kind: 'building', height, min_height: base }
    this.#source = source
    this.#first = first
    this.#end = end
  }

  /** Does the polygon box meet this disk in normalised Mercator units?
   * Choose the world copy nearest the centre of its box at the dateline. */
  withinMercator(u: number, v: number, radius: number) {
    const { data, x0, y0, size } = this.#source
    const i = this.#first
    const left = data[i] as number
    const top = data[i + 1] as number
    const right = data[i + 2] as number
    const bottom = data[i + 3] as number
    const px = u * size - x0
    const x = px - size * Math.round((px - (left + right) / 2) / size)
    const y = v * size - y0
    const dx = Math.max(0, left - x, x - right)
    const dy = Math.max(0, top - y, y - bottom)
    return dx * dx + dy * dy <= ((radius + Number.EPSILON) * size) ** 2
  }

  get geometry() {
    const { data, x0, y0, size } = this.#source
    const coordinates: Place[][] = []
    let i = this.#first + 4
    while (i < this.#end) {
      const count = data[i++] as number
      const ring: Place[] = []
      for (let j = 0; j < count; j++) {
        const x = x0 + (data[i++] as number)
        const y = y0 + (data[i++] as number)
        // Match MapLibre's GeoJSONFeature, including buffered coordinates
        // beyond a tile edge. The index handles the nearest world copy.
        ring.push([
          (x * 360) / size - 180,
          (360 / Math.PI) * Math.atan(Math.exp((1 - (y * 2) / size) * Math.PI)) - 90,
        ])
      }
      coordinates.push(ring)
    }
    return { type: 'Polygon' as const, coordinates }
  }
}

const index = (n: number) => Number.isInteger(n) && n >= 0 && n < COUNT
const ordinate = (n: number) => Number.isInteger(n) && n >= -2147483648 && n <= 2147483647

/** Decode the local JSON payload. Each part is [decimal u64 id or null, height
 * or null, minimum height, [outer ring, ...holes]]. An empty tile is valid.
 * Reject malformed or oversized input as a whole and relay Rust's limit flag. */
export function readTile(tile: Tile, raw: unknown): { features: Part[]; limited: boolean } | null {
  if (tile?.z !== 15 || !index(tile.x) || !index(tile.y) || !raw || typeof raw !== 'object') return null
  const { extent, limited, parts } = raw as { extent?: number; limited?: boolean; parts?: unknown }
  if (
    extent == null ||
    !Number.isInteger(extent) ||
    extent <= 0 ||
    extent > 0xffffffff ||
    typeof limited !== 'boolean' ||
    !Array.isArray(parts) ||
    parts.length > MAX_PARTS
  )
    return null

  // Count first, so sparse arrays or a malicious ring size cannot influence
  // the allocation. Each ring stores its length followed by signed x/y pairs.
  let vertices = 0
  let rings = 0
  for (const part of parts) {
    if (!Array.isArray(part) || part.length !== 4) return null
    const [id, height, base, polygon] = part
    if (
      (id !== null && (typeof id !== 'string' || id.length > 20)) ||
      (height !== null && (!Number.isFinite(height) || height <= 0)) ||
      !Number.isFinite(base) ||
      !Array.isArray(polygon) ||
      !polygon.length
    )
      return null
    for (const ring of polygon) {
      if (!Array.isArray(ring) || ring.length < 3) return null
      vertices += ring.length
      if (vertices > MAX_VERTICES) return null
      rings++
    }
  }
  // Four signed bounds per polygon, then lengths and coordinate pairs.
  // Even with triangular rings the packed buffer stays below 1.7 MiB.
  const data = new Int32Array(parts.length * 4 + vertices * 2 + rings)
  const source = { data, x0: tile.x * extent, y0: tile.y * extent, size: extent * COUNT }
  const features: Part[] = []
  let i = 0
  for (const [id, height, base, polygon] of parts) {
    const first = i
    i += 4
    let count = 0
    let left = Infinity
    let top = Infinity
    let right = -Infinity
    let bottom = -Infinity
    for (const ring of polygon) {
      data[i++] = ring.length
      count += ring.length
      for (const point of ring) {
        if (!Array.isArray(point) || point.length !== 2 || !ordinate(point[0]) || !ordinate(point[1]))
          return null
        data[i++] = point[0]
        data[i++] = point[1]
        left = Math.min(left, point[0])
        top = Math.min(top, point[1])
        right = Math.max(right, point[0])
        bottom = Math.max(bottom, point[1])
      }
    }
    data[first] = left
    data[first + 1] = top
    data[first + 2] = right
    data[first + 3] = bottom
    features.push(new Part(tile, source, first, i, count, id, height, base))
  }
  return { features, limited }
}
