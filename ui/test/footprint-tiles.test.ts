import { describe, expect, it } from 'vitest'
import type { Place } from '../src/map/MapView'
import { blockIndex } from '../src/maps/flyby-blocks'
import { readTile, type Tile, vicinity } from '../src/maps/footprint-tiles'

const COUNT = 2 ** 15
const tile: Tile = { z: 15, x: COUNT / 2, y: COUNT / 2 }
const position = (x: number, y: number): Place => [
  (360 * x) / COUNT - 180,
  (Math.atan(Math.sinh(Math.PI * (1 - (2 * y) / COUNT))) * 180) / Math.PI,
]
const metres = (east: number, north: number): Place => [east / 111320, north / 111320]

describe('saved tiles around the camera', () => {
  it('uses the distance to the edges and corners, nearest first', () => {
    expect(vicinity(metres(400, -400))).toEqual([tile])
    const west = { ...tile, x: tile.x - 1 }
    const north = { ...tile, y: tile.y - 1 }
    const corner = { ...west, y: north.y }
    expect(vicinity(metres(40, -70))).toEqual([tile, west, north, corner])
    expect(vicinity(metres(80, -70))).toEqual([tile, north, west])
    expect(vicinity(metres(89, -400))).toEqual([tile, west])
    expect(vicinity(metres(91, -400))).toEqual([tile])
  })

  it('wraps longitude in both directions and clips only latitude at the Mercator poles', () => {
    const edge = [
      { ...tile, x: 0 },
      { ...tile, x: COUNT - 1 },
    ]
    for (const lon of [-540, -180, 180, 540]) expect(vicinity([lon, -0.003])).toEqual(edge)
    expect(vicinity([-179.9999, -0.003])).toEqual(edge)
    expect(vicinity([179.9999, -0.003])).toEqual([...edge].reverse())
    for (const lat of [-90, 90]) {
      const tiles = vicinity([0, lat])
      expect(tiles).toHaveLength(2)
      expect(tiles.every(({ y }) => y === (lat > 0 ? 0 : COUNT - 1))).toBe(true)
    }
  })

  it('includes all nine touching tiles near the latitude limit without duplicates', () => {
    const tiles = vicinity(position(0.5, 1.5))
    expect(tiles[0]).toEqual({ z: 15, x: 0, y: 1 })
    expect(tiles).toHaveLength(9)
    expect(new Set(tiles.map(({ x, y }) => y * COUNT + x)).size).toBe(9)
    for (const at of [[NaN, 0], [0, Infinity], [0, 91], []] as Place[]) expect(vicinity(at)).toEqual([])
  })
})

const ring = (lo: number, hi: number) => [
  [lo, lo],
  [hi, lo],
  [hi, hi],
  [lo, hi],
  [lo, lo],
]
const payload = (parts: unknown[], limited = false) => ({ extent: 4096, parts, limited })
const eye = (p: number, height: number) => ({
  at: position(tile.x + p / 4096, tile.y + p / 4096),
  height,
  bearing: 0,
})

// 110 × 100 roofs with 99,000 vertices including closing points.
function district() {
  const outline = [
    [2, 0],
    [8, 0],
    [10, 2],
    [10, 8],
    [8, 10],
    [2, 10],
    [0, 8],
    [0, 2],
    [2, 0],
  ] as const
  return payload(
    Array.from({ length: 11000 }, (_, i) => {
      const x = (i % 110) * 36
      const y = Math.floor(i / 110) * 40
      const roof = outline.map(([dx, dy]) => [x + dx, y + dy])
      return [String(i), 12, 0, [roof]]
    }),
  )
}

function street(offset: number) {
  return Array.from({ length: 4097 }, (_, i) => {
    const x = offset + (i % 65) * 10
    const y = offset + Math.floor(i / 65) * 10
    const triangle = [
      [x, y],
      [x + 5, y],
      [x, y + 5],
      [x, y],
    ]
    return [null, 8, 0, [triangle]]
  })
}

function corner() {
  const tiles = vicinity(eye(5, 6).at)
  const distant = street(1200)
  const wall = [null, 25, 0, [ring(4056, 4076)]]
  return tiles.flatMap((which, i) => {
    const data = readTile(which, payload(i === 3 ? [...distant, wall] : distant))
    if (!data || data.limited) throw new Error('Expected complete saved tiles')
    return data.features
  })
}

describe('local footprint payload', () => {
  it('shares one tile, preserves exact 64-bit IDs, heights and holes and catches a vertical crossing', () => {
    const id = '18446744073709551615'
    const data = readTile(
      tile,
      payload([
        [id, 14.5, 3, [ring(1, 21), ring(9, 13).reverse()]],
        [null, null, 0, [ring(25, 34)]],
      ]),
    )
    if (!data) throw new Error('Expected a valid tile')
    expect(data.features).toHaveLength(2)
    expect(data.features[0]?.tile).toBe(data.features[1]?.tile)
    expect(data.features[0]?.id).toBe(id)
    expect(data.features[1]?.id).toBeUndefined()
    const index = blockIndex(data.features, [0, 0])
    expect(index.at(eye(5, 6))).toMatchObject({ height: 14.5, base: 3, estimated: false })
    expect(index.at(eye(5, 2))).toBeNull()
    expect(index.at(eye(10, 6))).toBeNull()
    expect(index.crossing(eye(5, 18), eye(5, 2))?.fraction).toBeCloseTo(3.5 / 16)
    expect(index.at(eye(28, 6))).toMatchObject({ height: 7, estimated: true })
  })

  it('uses the supplied extent and keeps buffered coordinates across the dateline', () => {
    const edge: Tile = { ...tile, x: COUNT - 1 }
    const points = ring(8190, 8194)
    const input = { ...payload([['1', 18, 0, [points]]]), extent: 8192 }
    const data = readTile(edge, input)
    if (!data) throw new Error('Expected a buffered tile')
    points.length = 0
    const ring1 = data.features[0]?.geometry.coordinates[0]
    expect(ring1?.[0]?.[0]).toBeLessThan(180)
    expect(ring1?.[2]?.[0]).toBeGreaterThan(180)
    expect(ring1?.[2]?.[1]).toBeCloseTo(position(COUNT, tile.y + 8194 / 8192)[1], 11)
    const camera = { at: position(1 / 8192, tile.y + 1), height: 12, bearing: 0 }
    expect(blockIndex(data.features, camera.at).at(camera)).toMatchObject({ height: 18 })
  })

  it('keeps negative coordinates and converts only the requested geometry without caching copies', () => {
    const input = payload([[null, 8, 0, [ring(-10, 4)]]])
    const feature = readTile(tile, input)?.features[0]
    if (!feature) throw new Error('Expected a polygon')
    const geometry = feature.geometry
    expect(geometry.coordinates[0]?.[0]?.[0]).toBeLessThan(0)
    expect(geometry.coordinates[0]?.[0]?.[1]).toBeGreaterThan(0)
    geometry.coordinates.length = 0
    expect(feature.geometry.coordinates[0]).toHaveLength(5)
    // The tile edge itself is out of range, but its buffer reaches the disk.
    expect(blockIndex([feature], metres(-301, 0)).size).toBe(1)
  })

  it('uses ground metres at high latitudes for the packed polygon cutoff', () => {
    const polar = { ...tile, y: 1 }
    const data = readTile(polar, payload([[null, 8, 0, [ring(3900, 4000)]]]))
    if (!data) throw new Error('Expected a polar tile')
    const index = blockIndex(data.features, position(polar.x, polar.y))
    expect(index.nearest({ at: position(polar.x, polar.y), height: 6, bearing: 0 }, 150)?.height).toBe(8)
  })

  it('keeps a wall in the last of four crowded tiles even when it follows 16,388 distant roofs', () => {
    const start = eye(5, 6)
    const features = corner()
    expect(features).toHaveLength(4 * 4097 + 1)
    // Neither the feature cap nor the projection work should count distant polygons.
    for (const feature of features.slice(0, -1)) {
      Object.defineProperty(feature, 'geometry', {
        get() {
          throw new Error('Unpacked a distant roof')
        },
      })
    }
    for (const input of [features, features.toReversed()]) {
      const index = blockIndex(input, start.at)
      expect(index).toMatchObject({ limited: false, size: 1 })
      expect(index.at(eye(-30, 6))?.height).toBe(25)
      expect(index.crossing(start, eye(-46, 6))?.fraction).toBeCloseTo(25 / 51, 6)
    }
  })

  it('keeps a dense tile complete when only the nearby roofs fit in the index', () => {
    const data = readTile(tile, district())
    if (!data) throw new Error('Expected a dense tile')
    expect(data.features).toHaveLength(11000)
    expect(data.limited).toBe(false)
    const at = position(tile.x + 2021 / 4096, tile.y + 2005 / 4096)
    const index = blockIndex(data.features, at)
    expect(index.limited).toBe(false)
    expect(index.size).toBeGreaterThan(2000)
    expect(index.size).toBeLessThan(2500)
    expect(index.at({ at, height: 6, bearing: 0 })?.height).toBe(12)
  })

  it('uses the nearest edge and both axes, including the tree radius after moving 30 m', () => {
    const strip = [
      [900, 0],
      [2700, 0],
      [2700, 10],
      [900, 10],
      [900, 0],
    ]
    const data = readTile(
      tile,
      payload([
        [null, 16, 0, [strip]],
        [null, 12, 0, [ring(550, 555)]],
        [null, 8, 0, [ring(730, 735)]],
      ]),
    )
    if (!data) throw new Error('Expected saved roofs')
    const index = blockIndex(data.features, [0, 0])
    expect(index).toMatchObject({ limited: false, size: 2 })
    expect(index.at({ ...eye(0, 5), at: position(tile.x + 950 / 4096, tile.y + 5 / 4096) })?.height).toBe(16)
    expect(index.at(eye(552, 6))?.height).toBe(12)
    expect(index.at(eye(732, 6))).toBeNull()
  })

  it('reports an incomplete index when even the local roofs exceed its independent budget', () => {
    const data = readTile(tile, payload(street(0)))
    if (!data) throw new Error('Expected dense local roofs')
    expect(data.limited).toBe(false)
    expect(blockIndex(data.features, [0, 0])).toMatchObject({ limited: true, size: 4096 })
  })

  it('only flags an oversized polygon in reach and never allocates its floating-point geometry', () => {
    const huge = Array.from({ length: 160000 }, (_, i) => [i % 16, i % 33])
    const part = readTile(tile, payload([[null, 9, 0, [huge]]]))?.features[0]
    if (!part) throw new Error('Expected a packed polygon')
    Object.defineProperty(part, 'geometry', {
      get() {
        throw new Error('Unpacked an oversized roof')
      },
    })
    expect(blockIndex([part], [0, 0])).toMatchObject({ size: 0, limited: true })
    expect(blockIndex([part], metres(400, -400))).toMatchObject({ size: 0, limited: false })
  })

  it('distinguishes an empty tile from missing or malformed data and relays the limit flag', () => {
    expect(readTile(tile, payload([]))).toEqual({ features: [], limited: false })
    expect(readTile(tile, payload([], true))).toEqual({ features: [], limited: true })
    for (const raw of [
      null,
      {},
      false,
      { parts: [], extent: 4096 },
      { ...payload([]), limited: 1 },
      { ...payload([]), parts: {} },
    ])
      expect(readTile(tile, raw)).toBeNull()
    for (const extent of [0, -1, 1.5, NaN, Infinity, 2 ** 32, '4096'])
      expect(readTile(tile, { ...payload([]), extent })).toBeNull()
    for (const bad of [
      { ...tile, z: 16 },
      { ...tile, x: -1 },
      { ...tile, y: COUNT },
      { ...tile, x: 0.1 },
    ])
      expect(readTile(bad as Tile, payload([]))).toBeNull()
  })

  it('rejects invalid fields or a corrupt interior without treating a courtyard as solid', () => {
    const valid = ring(0, 100)
    for (const part of [
      null,
      [],
      [123, 8, 0, [valid]],
      ['1'.repeat(21), 8, 0, [valid]],
      ['1', -1, 0, [valid]],
      [null, 0, 0, [valid]],
      [null, Infinity, 0, [valid]],
      [null, 10, '0', [valid]],
      [null, 10, NaN, [valid]],
      [null, 8, 0, []],
      [null, 8, 0, [valid, []]],
      [null, 8, 0, [valid, [[], []]]],
    ])
      expect(readTile(tile, payload([part]))).toBeNull()
    for (const bad of [
      null,
      [1],
      [1, 2, 3],
      ['1', 2],
      [1, NaN],
      [Infinity, 2],
      [1.5, 1],
      [2 ** 31, 0],
      [0, -(2 ** 31) - 1],
    ])
      expect(readTile(tile, payload([[null, 8, 0, [valid, [[1, 2], bad, [3, 5]]]]]))).toBeNull()
  })

  it('enforces both limits before allocating projection buffers', () => {
    const part = [null, 9, 0, [ring(1, 4)]]
    const full = Array<typeof part>(16384).fill(part)
    expect(readTile(tile, payload(full))?.features).toHaveLength(16384)
    expect(readTile(tile, payload([...full, part]))).toBeNull()
    const courtyard = [null, 9, 0, [ring(1, 10), ring(3, 6)]]
    const dense = Array<typeof courtyard>(16000).fill(courtyard)
    expect(readTile(tile, payload(dense, true))).toMatchObject({ limited: true })
    expect(readTile(tile, payload([...dense, part]))).toBeNull()
    expect(readTile(tile, payload([[null, 9, 0, [new Array(2 ** 30)]]]))).toBeNull()
  })
})

// VITE_BENCH_FOOTPRINTS=1 pnpm exec vitest run test/footprint-tiles.test.ts -t benchmark --silent=false
if (import.meta.env.VITE_BENCH_FOOTPRINTS === '1') {
  it('benchmarks packing and rebuilding synthetic camera snapshots', () => {
    const raw = district()
    const dense = readTile(tile, raw)
    if (!dense) throw new Error('Expected a dense tile')
    const at = position(tile.x + 2021 / 4096, tile.y + 2005 / 4096)
    const junction = corner()
    const start = eye(5, 6)
    const measure = (name: string, run: () => number) => {
      const count = run()
      const times: number[] = []
      for (let i = 0; i < 36; i++) {
        const before = performance.now()
        const n = run()
        const elapsed = performance.now() - before
        if (i >= 5) times.push(elapsed)
        expect(n).toBe(count)
      }
      times.sort((a, b) => a - b)
      console.info(name, { count, medianMs: times[15], p95Ms: times[29] })
    }
    measure('Pack 99,000 vertices', () => readTile(tile, raw)?.features.length ?? 0)
    measure('Index 11,000 roofs', () => blockIndex(dense.features, at).size)
    measure('Index four tiles', () => blockIndex(junction, start.at).size)
  })
}
