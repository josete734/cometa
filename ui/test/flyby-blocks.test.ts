import type { Map as MapLibreMap } from 'maplibre-gl'
import { afterEach, describe, expect, it, vi } from 'vitest'
import type { Place } from '../src/map/MapView'
import { type Volumes, watchFootprints } from '../src/maps/Footprints'
import { blockIndex } from '../src/maps/flyby-blocks'
import type { CameraPose } from '../src/maps/flyby-camera'

vi.mock('../src/map/MapView', () => ({ useMap: vi.fn() }))

// A synthetic street near the origin. One unit is about one metre.
const point = (x: number, y: number): Place => [x / 100000, y / 100000]
const eye = (x: number, height = 6, y = 0): CameraPose => ({ at: point(x, y), height, bearing: 0 })
const ring = (w: number, e: number, s = -2, n = 2) => [
  point(w, s),
  point(e, s),
  point(e, n),
  point(w, n),
  point(w, s),
]
const box = (w: number, e: number, height: unknown = 12, min = 0, id?: number) => ({
  id,
  properties: { kind: 'building', height, min_height: min },
  geometry: { type: 'Polygon', coordinates: [ring(w, e)] },
})

describe('visible tile priorities', () => {
  const tile = (x: number, y: number, z = 15) => ({ z, x, y })

  it('finds all 324 local buildings even when 17000 distant results precede them', () => {
    const far = {
      tile: tile(16390, 16383),
      properties: { kind: 'building' },
      get geometry(): never {
        throw new Error('Distant geometry should remain lazy')
      },
    }
    const near = tile(16384, 16383)
    const street = Array.from({ length: 324 }, (_, i) => {
      const x = 1 + (i % 18) * 5
      const y = 1 + Math.floor(i / 18) * 5
      return {
        ...box(x, x + 3),
        tile: near,
        geometry: { type: 'Polygon', coordinates: [ring(x, x + 3, y, y + 3)] },
      }
    })
    const index = blockIndex([...Array<typeof far>(17000).fill(far), ...street], [0, 0])
    expect(index).toMatchObject({ size: 324, limited: false })
    for (let i = 0; i < 324; i++)
      expect(index.at(eye(2 + (i % 18) * 5, 6, 2 + Math.floor(i / 18) * 5))).not.toBeNull()
  })

  it.each([14, 16, 17, 18, 19, 20, 30])('uses the canonical z%i box for the local cutoff', (z) => {
    const half = 2 ** (z - 1)
    const west = { ...box(-4, -1), tile: tile(half - 1, half, z) }
    expect(blockIndex([west], [299 / 111320, 0])).toMatchObject({ size: 1, limited: false })
    expect(blockIndex([west], [301 / 111320, 0])).toMatchObject({ size: 0, limited: false })
  })

  it('keeps nearby overzoomed fragments ahead of a dense neighbouring tile at a different zoom', () => {
    const neighbour = { ...box(-12, -9), tile: tile(16383, 16383) }
    const local = [0, 14, 16, 17, 18, 19, 20].map((z, i) => {
      const half = 2 ** (z - 1)
      return { ...box(2 * i, 2 * i + 1), tile: z === 0 ? tile(0, 0, z) : tile(half, half - 1, z) }
    })
    const crowded = Array<typeof neighbour>(17000).fill(neighbour)
    const index = blockIndex([...crowded, ...local], point(7, 1))
    expect(index).toMatchObject({ size: local.length + 1, limited: true })
    for (let i = 0; i < local.length; i++) expect(index.at(eye(2 * i + 0.5))).not.toBeNull()
  })

  it('does not warn when the only omitted volumes of a local tile lie beyond 300 m', () => {
    const source = tile(16384, 16383)
    const far = Array.from({ length: 4200 }, (_, i) => ({
      ...box(500 + i / 10, 500.05 + i / 10),
      tile: source,
    }))
    const input = [...far, { ...box(1, 3), tile: source }]
    const index = blockIndex(input, [0, 0])
    expect(index).toMatchObject({ size: 4096, limited: false })
    expect(index.at(eye(2))).not.toBeNull()
    // Without a reference position the index cannot rule out local loss.
    expect(blockIndex(input).limited).toBe(true)
  })

  it('orders adjacent tiles before decoding and preserves the 16384 feature budget', () => {
    let decoded = 0
    const other = {
      tile: tile(16383, 16383),
      properties: { kind: 'building' },
      get geometry() {
        decoded++
        return { type: 'Polygon', coordinates: [ring(-10, -5, 1, 5)] }
      },
    }
    const near = { ...box(5, 10), tile: tile(16384, 16383) }
    const index = blockIndex([...Array<typeof other>(17000).fill(other), near], point(7, 1))
    expect(index.at(eye(7, 6, 1))).not.toBeNull()
    expect(index.limited).toBe(true)
    expect(decoded).toBe(16383)
  })

  it('measures 300 m from the nearest edge or corner, even at high latitude', () => {
    const west = { ...box(-4, -1), tile: tile(16383, 16384) }
    expect(blockIndex([west], [300 / 111320, 0]).size).toBe(1)
    expect(blockIndex([west], [301 / 111320, 0]).size).toBe(0)
    expect(blockIndex([west], [215 / 111320, 215 / 111320]).size).toBe(0)
    const polar = { ...box(2250, 2260), tile: tile(16386, 53) }
    polar.geometry.coordinates = [ring(2250, 2260, 8499990, 8500000)]
    expect(blockIndex([polar], [0, 85]).size).toBe(1)
    expect(blockIndex([{ ...polar, tile: tile(16387, 53) }], [0, 85]).size).toBe(0)
  })

  it.each([15, 20])('wraps tiles on both sides of the dateline at z%i', (z) => {
    const count = 2 ** z
    for (const [lon, col] of [
      [179.999, 0],
      [-179.999, count - 1],
    ] as const) {
      const x = Math.sign(-lon) * 17999990
      const index = blockIndex([{ ...box(x, x + 2), tile: tile(col, count / 2, z) }], [lon, 0])
      expect(index.size).toBe(1)
      expect(index.nearby([lon, 0], 150)).toHaveLength(1)
    }
  })

  it('keeps unknown or invalid metadata eligible', () => {
    const unknown = [
      undefined,
      null,
      {},
      tile(0.5, 1),
      tile(1, -1),
      tile(32768, 0),
      tile(1, 0, 0),
      tile(2 ** 30, 0, 30),
      tile(0, 2 ** 20, 20),
      tile(1, 1, -1),
      tile(1, 1, 31),
      tile(1, 1, 15.5),
      tile(1, 1, NaN),
    ]
    const features = unknown.map((tile, i) => ({ ...box(i, i + 1), tile }))
    expect(blockIndex(features, [0, 0])).toMatchObject({ size: features.length, limited: false })
  })

  it('keeps the warning if the budget excludes results of uncertain location', () => {
    const known = { ...box(1, 3), tile: tile(2 ** 19, 2 ** 19 - 1, 20) }
    const missing = { ...box(5, 7), tile: { z: 31, x: 1, y: 1 } }
    const full = Array<typeof known>(16384).fill(known)
    const distant = { ...missing, tile: tile(1, 1, 20) }
    expect(blockIndex([distant, ...full], point(2, 1)).limited).toBe(false)
    const index = blockIndex([missing, ...full], point(2, 1))
    expect(index).toMatchObject({ size: 1, limited: true })
    expect(index.at(eye(2))).not.toBeNull()
  })
})

describe('cached footprint snapshots', () => {
  afterEach(() => {
    vi.useRealTimers()
    vi.unstubAllGlobals()
  })

  const tileCentre: Place = [180 / 32768, (Math.atan(Math.sinh(Math.PI / 32768)) * 180) / Math.PI]
  const origin = { at: tileCentre, height: 60, bearing: 0, pitch: 83 }
  const roof = {
    extent: 4096,
    limited: false,
    parts: [
      [
        '1',
        18,
        0,
        [
          [
            [2020, 2020],
            [2076, 2020],
            [2076, 2076],
            [2020, 2076],
            [2020, 2020],
          ],
        ],
      ],
    ],
  }
  const response = (data: unknown) => ({ status: 200, json: async () => data })
  function local(fetcher: typeof fetch | ReturnType<typeof vi.fn>, lidar = false) {
    vi.useFakeTimers()
    vi.stubGlobal('window', globalThis)
    vi.stubGlobal('document', { baseURI: 'http://localhost/preview/' })
    vi.stubGlobal('fetch', fetcher)
    const query = vi.fn(() => [])
    const map = {
      getSource: () => ({}),
      getTerrain: () => null,
      querySourceFeatures: query,
      on: vi.fn(),
      off: vi.fn(),
    } as unknown as MapLibreMap
    const publish = vi.fn<(v: Volumes | null) => void>()
    const watch = watchFootprints(map, publish, 7, lidar)
    watch.move(origin)
    return { ...watch, query, latest: () => publish.mock.calls.at(-1)?.[0] }
  }

  it('switches the proximity index with the roof source without reusing the previous height', async () => {
    const revised = { ...roof, parts: roof.parts.map(([id, , base, rings]) => [id, 28.5, base, rings]) }
    const fetcher = vi.fn(async (url: URL) =>
      response(url.pathname.includes('/structures/') ? revised : roof),
    )
    for (const enabled of [true, false, true]) {
      const { latest, dispose, query } = local(fetcher, enabled)
      expect(latest()?.pending).toBe(true)
      await vi.advanceTimersByTimeAsync(1)
      expect(latest()?.index.crossing(origin, { ...origin, height: 6 })?.height).toBe(enabled ? 28.5 : 18)
      expect(query).not.toHaveBeenCalled()
      dispose()
      expect(latest()).toBeNull()
    }
    expect(fetcher.mock.calls.map(([url]) => url.pathname)).toEqual([
      '/preview/tiles/structures/7/15/16384/16383',
      '/preview/tiles/footprints/7/15/16384/16383',
      '/preview/tiles/structures/7/15/16384/16383',
    ])
  })

  it('catches a vertical descent onto a roof outside the rendered view and reuses it after a turn', async () => {
    const fetcher = vi.fn(async () => response(roof))
    const { latest, query, move, dispose } = local(fetcher)
    expect(latest()?.pending).toBe(true)
    await vi.advanceTimersByTimeAsync(1)
    expect(fetcher).toHaveBeenCalledWith(
      new URL('http://localhost/preview/tiles/footprints/7/15/16384/16383'),
      expect.objectContaining({ mode: 'same-origin', redirect: 'error' }),
    )
    expect(latest()).toMatchObject({ pending: false, partial: false })
    const stop = latest()?.index.crossing(origin, { ...origin, height: 6 })
    expect(stop).toMatchObject({ height: 18 })
    expect(stop?.fraction).toBeCloseTo((60 - 18) / (60 - 6), 4)
    move({ ...origin, pitch: 72, height: 19, bearing: 180 })
    await vi.advanceTimersByTimeAsync(250)
    expect(fetcher).toHaveBeenCalledTimes(1)
    expect(query).not.toHaveBeenCalled()
    dispose()
  })

  it('does not let a late tile replace a different saved area or revive a closed camera', async () => {
    const pending: Array<(r: ReturnType<typeof response>) => void> = []
    const fetcher = vi.fn(
      (_url: URL, init: RequestInit) =>
        new Promise((resolve) => {
          expect(init.signal?.aborted).toBe(false)
          pending.push(resolve)
        }),
    )
    const { latest, move, dispose } = local(fetcher)
    const east = (i: number): Place => [tileCentre[0] * (1 + 2 * i), tileCentre[1]]
    move({ ...origin, at: east(1) })
    expect(fetcher.mock.calls[0]?.[1].signal?.aborted).toBe(true)
    pending[1]?.(response(roof))
    await vi.advanceTimersByTimeAsync(2)
    const second = latest()
    expect(second?.index.at({ ...origin, height: 8, at: east(1) })?.height).toBe(18)
    pending[0]?.(response({ ...roof, parts: [] }))
    await vi.advanceTimersByTimeAsync(2)
    expect(latest()).toBe(second)
    move({ ...origin, at: east(2) })
    dispose()
    expect(fetcher.mock.calls[2]?.[1].signal?.aborted).toBe(true)
    pending[2]?.(response(roof))
    await vi.advanceTimersByTimeAsync(2)
    expect(latest()).toBeNull()
    expect(vi.getTimerCount()).toBe(0)
  })

  it('distinguishes an empty local cell from a missing or incomplete one', async () => {
    for (const [result, partial, fallback] of [
      [response({ ...roof, parts: [] }), false, false],
      [response({ ...roof, limited: true }), true, false],
      [{ status: 404 }, true, true],
      [response({ ...roof, extent: 0 }), true, true],
    ] as const) {
      const { latest, dispose, query } = local(vi.fn(async () => result))
      await vi.advanceTimersByTimeAsync(1)
      expect(latest()).toMatchObject({ pending: false, partial })
      expect(query).toHaveBeenCalledTimes(Number(fallback))
      dispose()
    }
  })

  it('falls back to available outlines when the local reader times out', async () => {
    const { latest, dispose, query } = local(
      vi.fn(
        (_url, init: RequestInit) =>
          new Promise((_resolve, reject) =>
            init.signal?.addEventListener('abort', () => reject(new Error('abort'))),
          ),
      ),
    )
    await vi.advanceTimersByTimeAsync(10005)
    expect(latest()).toMatchObject({ pending: false, partial: true })
    expect(query).toHaveBeenCalledTimes(1)
    dispose()
  })

  function watch() {
    vi.useFakeTimers()
    vi.stubGlobal('window', globalThis)
    const events = new Map<string, (event: { sourceId: string }) => void>()
    const query = vi.fn(() => [box(-1, 1)])
    const publish = vi.fn<(v: Volumes | null) => void>()
    const map = {
      getSource: () => ({}),
      querySourceFeatures: query,
      on: (name: string, handler: (event: { sourceId: string }) => void) => events.set(name, handler),
      off: (name: string) => events.delete(name),
    } as unknown as MapLibreMap
    const observer = watchFootprints(map, publish)
    const start = { ...eye(0, 35), pitch: 72 }
    observer.move(start)
    vi.advanceTimersByTime(200)
    return { ...observer, start, events, query, publish, latest: () => publish.mock.calls.at(-1)?.[0] }
  }

  it('re-reads after a half turn and a 240 m round trip with no source events', () => {
    const { move, start, query, latest, dispose } = watch()
    for (const bearing of [180, 0]) {
      move({ ...start, bearing })
      vi.advanceTimersByTime(200)
    }
    expect(query).toHaveBeenCalledTimes(3)
    for (const x of [216, 0]) {
      query.mockReturnValue([box(x - 1, x + 1)])
      move({ ...start, at: point(x, 0) })
      expect(latest()).toBeNull()
      vi.advanceTimersByTime(200)
      expect(latest()?.index.at(eye(x))).toMatchObject({ height: 12 })
    }
    expect(query).toHaveBeenCalledTimes(5)
    dispose()
  })

  it('uses the latest location when a seek overtakes a pending source read', () => {
    const { move, start, events, query, latest, dispose } = watch()
    const east = { ...box(499, 501), tile: { z: 15, x: 16384, y: 16383 } }
    const west = { ...box(-501, -499), tile: { z: 15, x: 16383, y: 16383 } }
    query.mockReturnValue([east, west])
    events.get('sourcedata')?.({ sourceId: 'footprints' })
    vi.advanceTimersByTime(75)
    move({ ...start, at: point(500, 1) })
    move({ ...start, at: point(-500, 1) })
    expect(latest()).toBeNull()
    vi.advanceTimersByTime(125)
    expect(query).toHaveBeenCalledTimes(2)
    expect(latest()?.index.at(eye(-500))).toMatchObject({ height: 12 })
    expect(latest()?.index.at(eye(500))).toBeNull()
    dispose()
  })

  it('accumulates movement, wraps bearings, and refreshes on height and pitch changes', () => {
    const { move, start, query, dispose } = watch()
    for (let i = 0; i < 30; i++) move({ ...start, at: [i / 111320, 0], bearing: 346, height: 38 })
    vi.advanceTimersByTime(500)
    expect(query).toHaveBeenCalledTimes(1)
    const shifted = { ...start, at: [30 / 111320, 0] as Place }
    for (const view of [
      shifted,
      { ...shifted, bearing: 345 },
      { ...shifted, bearing: 345, pitch: 83 },
      { ...shifted, bearing: 345, pitch: 83, height: 39 },
    ]) {
      move(view)
      vi.advanceTimersByTime(200)
    }
    expect(query).toHaveBeenCalledTimes(5)
    dispose()
  })

  it('uses the short displacement when a camera crosses the dateline', () => {
    const { move, start, query, latest, dispose } = watch()
    move({ ...start, at: [179.99995, 0] })
    vi.advanceTimersByTime(200)
    move({ ...start, at: [-179.99995, 0] })
    vi.advanceTimersByTime(200)
    expect(query).toHaveBeenCalledTimes(2)
    expect(latest()).not.toBeNull()
    dispose()
  })

  it('bounds refreshes during a turn, keeps the first deadline and cancels pending work on disposal', () => {
    const { move, start, events, query, latest, dispose } = watch()
    events.get('sourcedata')?.({ sourceId: 'other' })
    vi.advanceTimersByTime(200)
    expect(query).toHaveBeenCalledTimes(1)
    for (let i = 0; i < 100; i++) {
      move({ ...start, bearing: i * 2 })
      events.get('sourcedata')?.({ sourceId: 'footprints' })
      vi.advanceTimersByTime(10)
    }
    expect(query).toHaveBeenCalledTimes(6)
    events.get('style.load')?.({ sourceId: '' })
    dispose()
    vi.advanceTimersByTime(200)
    expect(query).toHaveBeenCalledTimes(6)
    expect(events.size).toBe(0)
    expect(latest()).toBeNull()
  })
})

describe('volumes in a map camera snapshot', () => {
  it('accepts a source query and ignores addresses, other layers and malformed rings', () => {
    const empty: ReturnType<MapLibreMap['querySourceFeatures']> = []
    expect(blockIndex(empty).at(eye(0))).toBeNull()
    const building = box(-1, 1)
    const map = blockIndex([
      { ...building, properties: { kind: 'address' } },
      { ...building, properties: null },
      { ...building, geometry: null },
      { ...building, geometry: { type: 'LineString', coordinates: ring(-1, 1) } },
      {
        ...building,
        geometry: {
          type: 'Polygon',
          coordinates: [
            [
              [1, 2],
              [1, Number.NaN],
              [0, 3],
            ],
          ],
        },
      },
      box(-1, 1, 15, 1000),
    ])
    expect(map.size).toBe(0)
    expect(map.crossing(eye(-3), eye(3))).toBeNull()
  })

  it('keeps an elevated part with no usable roof in the index, without filling the street below', () => {
    for (const height of [0, null, 'unknown', 11, 12]) {
      const part = box(-1, 1, height, 12)
      part.properties.kind = 'building_part'
      const map = blockIndex([part])
      expect(map.at(eye(0, 9))).toBeNull()
      expect(map.at(eye(0, 13))).toEqual({ base: 12, height: 15, estimated: true, fraction: 0 })
      expect(map.crossing(eye(0, 2.5), eye(0, 40))).toMatchObject({ base: 12, height: 15, estimated: true })
      expect(map.at(eye(0, 16))).toBeNull()
    }
  })

  it('uses the same fallback, height cap and floor as the extrusions', () => {
    for (const height of [0, -1, null, 'unknown']) {
      const map = blockIndex([box(-1, 1, height, -2)])
      expect(map.at(eye(0))).toEqual({ base: 0, height: 7, estimated: true, fraction: 0 })
      expect(map.at(eye(0, 7))).toBeNull()
    }
    const part = box(-1, 1, '1200', 8)
    part.properties.kind = 'building_part'
    const map = blockIndex([part])
    expect(map.at(eye(0, 9))).toEqual({ base: 8, height: 1000, estimated: false, fraction: 0 })
    expect(map.at(eye(0, 8))).toBeNull()
    expect(map.at(eye(0, 1001))).toBeNull()
  })

  it('finds the first entry even if a single step passes entirely through a narrow wall', () => {
    const map = blockIndex([box(7, 9), box(2, 2.03, null)])
    const first = map.crossing(eye(0), eye(10))
    expect(first?.estimated).toBe(true)
    expect(first?.fraction).toBeCloseTo(0.2)
    expect(map.crossing(eye(10), eye(0))?.fraction).toBeCloseTo(0.1)
    expect(map.crossing(eye(0, 6, 2), eye(10, 6, 2))).toBeNull()
    expect(map.crossing(eye(0, 12), eye(10, 12))).toBeNull()
  })

  it('lets a camera leave its starting volume without passing into a different one', () => {
    const map = blockIndex([box(-2, 4), box(2, 6, 20)])
    expect(map.crossing(eye(0), eye(1))).toBeNull()
    expect(map.crossing(eye(0), eye(-5))).toBeNull()
    expect(map.crossing(eye(0), eye(0, 15))).toBeNull()
    expect(map.crossing(eye(0), eye(8))?.fraction).toBeCloseTo(0.25)
    expect(map.crossing(eye(-2), eye(-1))?.fraction).toBe(0)
    expect(map.crossing(eye(-2), eye(-3))).toBeNull()
  })

  it('joins contiguous clips of one feature while leaving a gap between disjoint parts', () => {
    const map = blockIndex([box(3, 5, 10, 0, 5), box(-1, 3, 10, 0, 5), box(7, 8, 10, 0, 5)])
    expect(map.crossing(eye(0), eye(6))).toBeNull()
    expect(map.crossing(eye(3), eye(4))).toBeNull()
    expect(map.crossing(eye(3), eye(2))).toBeNull()
    expect(map.crossing(eye(-1), eye(1))?.fraction).toBe(0)
    const adjacent = blockIndex([box(3, 5, 10, 0, 6), box(-1, 3, 10, 0, 5)])
    expect(adjacent.crossing(eye(3), eye(4))?.fraction).toBe(0)
    expect(map.crossing(eye(0), eye(10))?.fraction).toBeCloseTo(0.7)
  })

  it('discards repeated geometry without merging distinct elevations or neighbouring footprints', () => {
    const repeated = box(0, 5, 7, 0, 3)
    const map = blockIndex([repeated, structuredClone(repeated), box(5, 8, 7, 0, 3), box(0, 5, 18, 8, 3)])
    expect(map.size).toBe(3)
    expect(map.at(eye(2, 9))?.height).toBe(18)
    expect(map.at(eye(6))?.height).toBe(7)
    const overlap = blockIndex([box(0, 5, null), repeated])
    expect(overlap.at(eye(2))?.estimated).toBe(false)
    expect(overlap.crossing(eye(-1), eye(2))?.estimated).toBe(false)
  })

  it('keeps independent snapshots and skips terrain work on empty ground', () => {
    const source = box(1, 4)
    const before = blockIndex([source])
    source.geometry.coordinates = [ring(6, 9)]
    const after = blockIndex([source])
    expect(before.at(eye(2))).not.toBeNull()
    const ground = vi.fn(() => 5)
    expect(after.at(eye(2), ground)).toBeNull()
    expect(after.crossing(eye(2), eye(5), ground)).toBeNull()
    expect(ground).not.toHaveBeenCalled()
    expect(after.at(eye(7))).not.toBeNull()
  })

  it('preserves courtyards, disconnected polygons and re-entry into a wall across a hole', () => {
    const parts = [[ring(-6, 6), ring(-2, 2, -1, 1)], [ring(9, 10)]]
    const map = blockIndex([{ ...box(-6, 6), geometry: { type: 'MultiPolygon', coordinates: parts } }])
    expect(map.size).toBe(2)
    expect(map.at(eye(0))).toBeNull()
    expect(map.at(eye(5))).not.toBeNull()
    expect(map.at(eye(9.5))).not.toBeNull()
    expect(map.crossing(eye(-4), eye(4))?.fraction).toBeCloseTo(0.75)
    expect(map.crossing(eye(-1), eye(1))).toBeNull()
  })

  it('checks both vertical planes and interpolates height during horizontal travel', () => {
    const map = blockIndex([box(1, 9, 18, 10)])
    expect(map.crossing(eye(5, 22), eye(5, 6))?.fraction).toBeCloseTo(0.25)
    expect(map.crossing(eye(5, 6), eye(5, 22))?.fraction).toBeCloseTo(0.25)
    expect(map.crossing(eye(0, 6), eye(10, 14))?.fraction).toBeCloseTo(0.5)
    expect(map.crossing(eye(0, 6), eye(10, 9))).toBeNull()
  })

  it('raises each extrusion at the vertex centroid and the eye at its own position', () => {
    const map = blockIndex([box(-4, 4, 10)])
    const hill = ([x]: Place) => (x > 0.00001 ? 106 : 100)
    expect(map.at(eye(2), hill)).toBeNull()
    expect(map.at(eye(2), () => null)).not.toBeNull()
    expect(map.crossing(eye(2), eye(0), hill)?.fraction).toBeCloseTo(1 / 3)
    // The short skirt that MapLibre draws below a zero base on slopes.
    const slope = ([x]: Place) => (x > 0.00001 ? 100 : 110)
    expect(map.at(eye(2), slope)).not.toBeNull()
    expect(blockIndex([box(-4, 4, 10, 1)]).at(eye(2), slope)).toBeNull()
  })

  it('takes the short way across the dateline in either direction', () => {
    const edge = 180 * 100000
    const map = blockIndex([box(edge - 2, -edge + 2)])
    expect(map.at(eye(-edge + 1))).not.toBeNull()
    expect(map.at(eye(edge - 1))).not.toBeNull()
    expect(map.at(eye(0))).toBeNull()
    expect(map.crossing(eye(edge - 5), eye(-edge + 5))?.fraction).toBeCloseTo(0.3)
    expect(map.crossing(eye(-edge + 5), eye(edge - 5))?.fraction).toBeCloseTo(0.3)
    expect(blockIndex([box(-2, 2)]).crossing(eye(edge - 5), eye(-edge + 5))).toBeNull()
  })

  it('bounds large queries and keeps the nearest footprints when the snapshot is limited', () => {
    const nearby = Array.from({ length: 4200 }, (_, i) => box(20 + i / 20, 20.04 + i / 20))
    const map = blockIndex([...nearby, box(-1, 1)], [0, 0])
    expect(map.limited).toBe(true)
    expect(map.size).toBeLessThan(nearby.length)
    const ground = vi.fn(() => 0)
    expect(map.at(eye(0), ground)).not.toBeNull()
    expect(ground).toHaveBeenCalledTimes(2)
    const wide = blockIndex([box(-10000, 10000)])
    expect(wide.crossing(eye(-20000), eye(20000))?.fraction).toBeCloseTo(0.25)
    const huge = box(-2, 2)
    huge.geometry.coordinates = [Array.from({ length: 2000 }, (_, i) => point(i, 1))]
    expect(blockIndex([huge])).toMatchObject({ limited: true, size: 0 })
  })
})

describe('free camera lens clearance', () => {
  const metres = 1.1132 // point() uses one hundred thousandth of a degree.

  it('rests a metre over a roof without changing the exact volume or the swept crossing', () => {
    const map = blockIndex([box(-3, 3, 14)])
    expect(map.nearest(eye(0, 15), 1)).toEqual({
      height: 14,
      base: 0,
      estimated: false,
      distance: 1,
      fraction: 0,
    })
    expect(map.nearest(eye(0, 15.01), 1)).toBeNull()
    expect(map.clearance(eye(0, 16), eye(0, 15))).toBeNull()
    expect(map.clearance(eye(0, 15), eye(0, 14.99))).toEqual({
      height: 14,
      base: 0,
      estimated: false,
      fraction: 1,
    })
    expect(map.at(eye(0, 14))).toBeNull()
    expect(map.nearest(eye(0, 14), 1)?.distance).toBe(0)
    expect(map.crossing(eye(0, 15), eye(0, 14.01))).toBeNull()
    expect(map.crossing(eye(0, 15), eye(0, 13))?.fraction).toBe(0.5)
  })

  it('uses the distance to the solid, not the closest box, centroid or vertex', () => {
    const slope = box(0, 4)
    slope.geometry.coordinates = [[point(4, 0), point(0, 4), point(0, 4), point(6, 6)]]
    const map = blockIndex([box(-1, 1, 2), slope])
    expect(map.nearest(eye(0), 3)).toBeNull()
    expect(map.nearest(eye(0), 5)?.distance).toBeCloseTo(Math.sqrt(8) * metres, 7)
    const corner = blockIndex([box(1, 4, 8)])
    expect(corner.nearest(eye(0, 9, 3), 2)?.distance).toBeCloseTo(Math.hypot(metres, metres, 1), 7)
    expect(corner.nearest(eye(0, 9, 3), 1.6)).toBeNull()
  })

  it('respects courtyards, overhangs and the underside of an elevated part', () => {
    const courtyard = box(-8, 8, 18, 8)
    courtyard.geometry.coordinates = [ring(-8, 8, -8, 8), ring(-2, 2, -3, 3)]
    const map = blockIndex([courtyard])
    expect(map.nearest(eye(0, 12), 4)?.distance).toBeCloseTo(2 * metres, 6)
    expect(map.clearance(eye(0, 12), eye(1.2, 12))?.height).toBe(18)
    expect(map.nearest(eye(4, 7.25), 1)?.distance).toBe(0.75)
    expect(map.clearance(eye(4, 7), eye(4, 7.25))?.base).toBe(8)
    expect(map.clearance(eye(4, 7.25), eye(4, 7))).toBeNull()
    expect(map.clearance(eye(0, 6), eye(4, 6))).toBeNull()
  })

  it('allows yaw, tangential movement and leaving after a tile loads over the camera', () => {
    const map = blockIndex([box(0, 4), box(4, 8)])
    const near = eye(-0.5)
    expect(map.clearance(eye(-1), near)?.height).toBe(12)
    expect(map.clearance(near, { ...near, bearing: 180 })).toBeNull()
    expect(map.clearance(near, eye(-0.5, 6, 1))).toBeNull()
    expect(map.clearance(near, eye(-0.6))).toBeNull()
    expect(map.clearance(near, eye(-0.4))).not.toBeNull()
    expect(map.clearance(eye(3.9), eye(4.1))).toBeNull()
    expect(map.clearance(eye(2), near)).toBeNull()
    expect(map.clearance(eye(2, 11), eye(2, 12.1))).toBeNull()
    // Both endpoints are far enough away. The exact segment check still matters.
    expect(map.clearance(eye(-2), eye(10))).toBeNull()
    expect(map.crossing(eye(-2), eye(10))).not.toBeNull()
  })

  it('lets the camera increase its minimum gap between two walls', () => {
    const map = blockIndex([box(-3, 0), box(1, 4)])
    expect(map.clearance(eye(0.1), eye(0.65))).toBeNull()
    expect(map.clearance(eye(0.65), eye(0.85))).not.toBeNull()
    expect(map.clearance(eye(0.5), eye(0.5, 6, 1))).toBeNull()
    expect(map.clearance(eye(0.5), eye(0.5, 6, 4))).toBeNull()
  })

  it('matches centroid terrain elevation, skirting and fallback without usable samples', () => {
    const map = blockIndex([box(-4, 4, 10)])
    const hill = ([x]: Place) => (x > 0.00001 ? 106 : 100)
    expect(map.nearest(eye(2, 6), 3, hill)?.distance).toBe(2)
    expect(map.clearance(eye(2, 6), eye(2, 4.5), hill)?.height).toBe(10)
    const slope = ([x]: Place) => (x > 0.00001 ? 100 : 118)
    expect(map.nearest(eye(2, 7.5), 1, slope)?.distance).toBe(0.5)
    expect(blockIndex([box(-4, 4, 10, 1)]).nearest(eye(2, 7.5), 1, slope)).toBeNull()
    for (const sample of [null, Infinity, Number.NaN]) {
      expect(map.nearest(eye(2, 11), 1, () => sample)?.distance).toBe(1)
    }
  })

  it('prefers known heights on ties and uses the estimated roof for an unknown height', () => {
    const map = blockIndex([box(0, 4, null), box(-4, 0, 7)])
    expect(map.nearest(eye(0, 7.3), 1)?.estimated).toBe(false)
    expect(map.nearest(eye(3, 7.3), 1)).toMatchObject({ height: 7, estimated: true })
    expect(map.clearance(eye(3, 8), eye(3, 7.8))?.estimated).toBe(true)
  })

  it('wraps the dateline and measures metres at the latitude of the camera', () => {
    const edge = 180 * 100000
    const map = blockIndex([box(edge - 1, -edge + 1)])
    for (const sign of [-1, 1]) {
      expect(map.nearest(eye(sign * (edge - 1.5)), 1)?.distance).toBeCloseTo(metres / 2, 6)
    }
    const west = blockIndex([box(-edge + 0.2, -edge + 1)])
    expect(west.clearance(eye(edge - 1), eye(edge - 0.5))).not.toBeNull()
    const lat = 60 * 100000
    const farNorth = box(1, 3)
    farNorth.geometry.coordinates = [ring(1, 3, lat - 2, lat + 2)]
    expect(blockIndex([farNorth]).nearest(eye(0, 6, lat), 1)?.distance).toBeCloseTo(metres / 2, 6)
  })

  it('skips terrain reads outside the search radius and deduplicates indexed cells', () => {
    const street = Array.from({ length: 4000 }, (_, i) => box(20 + i / 20, 20.04 + i / 20))
    const map = blockIndex([...street, box(-50, 0)], [0, 0])
    const ground = vi.fn(() => 0)
    expect(map.nearest(eye(5), 2, ground)).toBeNull()
    expect(map.clearance(eye(3), eye(4), ground)).toBeNull()
    expect(ground).not.toHaveBeenCalled()
    expect(map.nearest(eye(0.5), 4, ground)?.distance).toBeCloseTo(metres / 2, 6)
    expect(ground).toHaveBeenCalledTimes(2)
    expect(blockIndex([box(-10000, 10000)]).nearest(eye(0, 12.5), 1)?.distance).toBe(0.5)
  })

  it('caps the search radius and ignores invalid poses and queries', () => {
    const map = blockIndex([box(0, 2)])
    expect(map.nearest(eye(300), 1e9)).toBeNull()
    expect(map.nearest(eye(250), 1e9)?.distance).toBeCloseTo(248 * metres, 5)
    for (const radius of [0, -1, Infinity, Number.NaN]) expect(map.nearest(eye(1), radius)).toBeNull()
    for (const invalid of [eye(0, Infinity), eye(Number.NaN), eye(0, 6, 9e6), eye(19e6)]) {
      expect(map.nearest(invalid, 1)).toBeNull()
      expect(map.clearance(invalid, eye(-0.1))).toBeNull()
      expect(map.clearance(eye(-0.1), invalid)).toBeNull()
    }
  })
})

describe('local orientation plan', () => {
  it('uses east and north in metres at the camera latitude, including corners of the square', () => {
    const lat = 60 * 100000
    const corner = box(150, 195, null)
    corner.geometry.coordinates = [ring(150, 195, lat + 75, lat + 110)]
    const map = blockIndex([corner])
    const at = point(0, lat)
    expect(map.nearby(at, 80)).toEqual([])
    const outlines = map.nearby(at, 100)
    expect(outlines).toHaveLength(1)
    expect(outlines[0]?.estimated).toBe(true)
    const vertices = outlines[0]?.rings[0]
    expect(vertices).toHaveLength(4)
    expect(vertices?.[0]?.[0]).toBeCloseTo(83.49, 2)
    expect(vertices?.[0]?.[1]).toBeCloseTo(83.49, 2)
    // Let the canvas clip complete rings. Cropping here would invent walls.
    expect(vertices?.[2]?.[0]).toBeGreaterThan(100)
    expect(vertices?.[2]?.[1]).toBeGreaterThan(100)
  })

  it('keeps courtyards with their shells and distinct tile fragments, once each', () => {
    const courtyard = box(-50, 0, 10, 0, 12)
    courtyard.geometry.coordinates = [ring(-50, 0, -50, 50), ring(-20, -10, -5, 5)]
    const map = blockIndex([courtyard, structuredClone(courtyard), box(0, 50, 10, 0, 12)])
    const outlines = map.nearby([0, 0], 65)
    expect(outlines).toHaveLength(2)
    expect(outlines.map((outline) => outline.rings.length).sort()).toEqual([1, 2])
    expect(outlines.every((outline) => !outline.estimated)).toBe(true)
    const shells = outlines.find((outline) => outline.rings.length === 2)
    expect(shells?.rings.map((r) => r.length)).toEqual([4, 4])
    shells?.rings[0]?.splice(0)
    expect(map.nearby([0, 0], 65).flatMap((outline) => outline.rings.flat())).toHaveLength(12)
    expect(map.at(eye(-30))).not.toBeNull()
    expect(map.at(eye(-15))).toBeNull()
  })

  it('uses the nearest world copy at either side of the dateline', () => {
    const edge = 180 * 100000
    const map = blockIndex([box(edge - 2, -edge + 2), box(-edge + 5, -edge + 6), box(-2, 2)])
    for (const x of [edge - 1, -edge + 1]) {
      const outlines = map.nearby(point(x, 0), 65)
      expect(outlines).toHaveLength(2)
      expect(outlines[0]?.rings[0]?.[0]?.[0]).toBeLessThan(0)
      expect(outlines[0]?.rings[0]?.[1]?.[0]).toBeGreaterThan(0)
      expect(outlines[1]?.rings[0]?.[0]?.[0]).toBeGreaterThan(0)
      expect(outlines.flatMap((outline) => outline.rings.flat()).every(([dx]) => Math.abs(dx) < 8)).toBe(true)
    }
  })

  it('rejects invalid queries and caps the half-width at 300 m, including wide buildings', () => {
    const map = blockIndex([box(-10000, 10000), box(255, 258), box(275, 280), box(0, Number.NaN)])
    for (const radius of [0, -5, Number.NaN, Infinity]) expect(map.nearby([0, 0], radius)).toEqual([])
    for (const at of [
      [181, 0],
      [0, 90],
      [Number.NaN, 0],
      [0, Infinity],
    ] as Place[])
      expect(map.nearby(at, 100)).toEqual([])
    expect(map.nearby([0, 0], 65)).toHaveLength(1)
    expect(map.nearby([0, 0], 300)).toHaveLength(2)
    expect(map.nearby([0, 0], 1e9)).toEqual(map.nearby([0, 0], 300))
  })

  it('favours the nearest 100 footprints from the current viewpoint without limiting collision queries', () => {
    const boxes = Array.from({ length: 200 }, (_, x) => box(x, x + 0.75))
    const map = blockIndex(boxes, [0, 0])
    const outlines = map.nearby(point(200, 0), 300)
    expect(outlines).toHaveLength(100)
    expect(outlines[0]?.rings[0]?.[0]?.[0]).toBeCloseTo(-1.1132)
    expect(outlines.at(-1)?.rings[0]?.[0]?.[0]).toBeCloseTo(-111.32)
    expect(map.limited).toBe(false)
    expect(map.at(eye(0.5))).not.toBeNull()
  })

  it('looks past a crowded corner when the next search square contains a nearer outline', () => {
    const corner = Array.from({ length: 100 }, (_, i) => {
      const x = 15 + i / 100
      const building = box(x, x + 0.005)
      building.geometry.coordinates = [ring(x, x + 0.005, 15, 16)]
      return building
    })
    const outlines = blockIndex([...corner, box(18, 19, null)]).nearby([0, 0], 65)
    expect(outlines).toHaveLength(100)
    expect(outlines[0]?.estimated).toBe(true)
  })

  it('limits vertices without truncating individual shells or their holes', () => {
    const boxes = Array.from({ length: 90 }, (_, i) => {
      const x = 2 * i
      const building = box(x - 1, x + 1)
      const shell = Array.from({ length: 17 }, (_, j) => {
        const angle = (2 * Math.PI * j) / 17
        return point(x + Math.cos(angle), Math.sin(angle))
      })
      building.geometry.coordinates = [shell, ring(x - 0.2, x + 0.2, -0.2, 0.2)]
      return building
    })
    const outlines = blockIndex(boxes).nearby([0, 0], 300)
    expect(outlines).toHaveLength(Math.floor(1600 / 21))
    for (const outline of outlines) expect(outline.rings.map((r) => r.length)).toEqual([17, 4])
  })
})
