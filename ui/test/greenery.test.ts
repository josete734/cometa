import type { Map as MapLibreMap } from 'maplibre-gl'
import { h, render } from 'preact'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { useMap } from '../src/map/MapView'
import { Canopy, photos } from '../src/maps/Canopy'
import { groveCache } from '../src/maps/canopy-cache'
import type { Coverage } from '../src/maps/flyby-camera'
import { CELLS, type Grove, greenery, measured } from '../src/maps/greenery'

const setCrowns = vi.hoisted(() => vi.fn<(trees: Grove[]) => void>())
vi.mock('../src/map/MapView', () => ({ useMap: vi.fn() }))
vi.mock('../src/maps/canopy-layer', () => ({ canopyLayer: () => ({ id: 'trees', setCrowns }) }))

const SIZE = 512
const TILES = 2 ** 17
const X = TILES / 2 - 1
const Y = 49600
type RGB = [number, number, number]
const LEAF: RGB = [45, 82, 40]

function photo() {
  const pixels = new Uint8ClampedArray(SIZE * SIZE * 4)
  const pixel = (u: number, v: number, [r, g, b]: RGB, shade = 0, alpha = 255) => {
    const i = (u + SIZE * v) * 4
    pixels[i] = r + shade
    pixels[i + 1] = g + shade
    pixels[i + 2] = b + shade
    pixels[i + 3] = alpha
  }
  const disk = (x: number, y: number, radius: number) => {
    for (let v = Math.max(0, y - radius); v <= Math.min(SIZE - 1, y + radius); v++)
      for (let u = Math.max(0, x - radius); u <= Math.min(SIZE - 1, x + radius); u++)
        if ((u - x) ** 2 + (v - y) ** 2 <= radius ** 2) pixel(u, v, LEAF, texture(u, v))
  }
  return { pixels, pixel, disk }
}

function texture(u: number, v: number) {
  let n = Math.imul(u, 0x737e23) ^ Math.imul(v, 0x985ea1)
  n = Math.imul(n ^ (n >>> 16), 0x6ab23979)
  return ((n >>> 24) / 255 - 0.5) * 36
}

function local({ at: [lon, lat] }: Grove, x = X, y = Y) {
  const u = (((lon + 180) * TILES) / 360 - x) * SIZE - 0.5
  const v = (((1 - Math.asinh(Math.tan((lat * Math.PI) / 180)) / Math.PI) * TILES) / 2 - y) * SIZE - 0.5
  return { u, v }
}

describe('decorative greenery on a local z17 aerial tile', () => {
  it('finds individual crowns along an avenue and sizes them in metres', () => {
    const { pixels, disk } = photo()
    const radii = [3, 4, 5, 6, 7, 8, 9]
    radii.forEach((radius, i) => {
      disk(31 + 40 * i, 200, radius)
    })
    const original = pixels.slice()
    const found = greenery(pixels, X, Y)
    expect(found).toHaveLength(radii.length)
    expect(greenery(pixels, X, Y)).toEqual(found)
    expect(pixels.every((p, i) => p === original[i])).toBe(true)
    const sorted = found.toSorted((a, b) => a.at[0] - b.at[0])
    sorted.forEach((tree, i) => {
      expect(local(tree).u).toBeCloseTo(31 + 40 * i, 5)
      expect(local(tree).v).toBeCloseTo(200, 5)
      expect(tree.radius).toBeCloseTo((radii[i] as number) * 0.46, 0)
    })
    expect(sorted.at(-1)?.height).toBeGreaterThan(sorted[0]?.height ?? 0)
    expect(new Set(found.map((tree) => tree.seed)).size).toBe(found.length)
    expect(greenery(pixels, X + 1, Y).map((tree) => tree.seed)).not.toEqual(found.map((tree) => tree.seed))
  })

  it('does not turn a textured grey city, shaded asphalt, water or painted surfaces into trees', () => {
    const { pixels, pixel } = photo()
    const surfaces: RGB[] = [
      [98, 102, 98],
      [39, 43, 41],
      [63, 107, 134],
      [30, 75, 63],
      [16, 95, 11],
      [88, 132, 82],
      [91, 104, 100],
      [141, 103, 73],
    ]
    for (let v = 0; v < SIZE; v++) {
      for (let u = 0; u < SIZE; u++) pixel(u, v, surfaces[u >> 6] as RGB, texture(u, v))
    }
    expect(greenery(pixels, X, Y)).toEqual([])
  })

  it('requires varied light in both directions inside the same green patch', () => {
    const { pixels, pixel, disk } = photo()
    for (let v = 0; v < 410; v++) {
      for (let u = 0; u < SIZE; u++) {
        let shade: number
        if (v < 100)
          shade = texture(u, v) / 6 // smooth lawn
        else if (v < 200)
          shade = ((u >> 2) % 4) * 10 - 15 // stripes
        else if (v < 300)
          shade = (u + v) % 20 < 10 ? -14 : 14 // diagonal markings
        else shade = 18 * Math.sin((u + v) / 40) // broad changes in shade
        if (u % 80 > 2) pixel(u, v, LEAF, shade)
      }
    }
    disk(120, 470, 7)
    const found = greenery(pixels, X, Y)
    expect(found).toHaveLength(1)
    expect(local(found[0] as Grove).v).toBeCloseTo(470, 5)
  })

  it('rejects speckles, long narrow markings and transparent data outside the sheet', () => {
    const { pixels, pixel } = photo()
    for (let v = 0; v < SIZE; v++) {
      for (let u = 0; u < SIZE; u++) {
        const opaque = (u % 10 === 0 && v % 10 === 0) || Math.abs(u - v) < 3 || v % 50 < 2
        pixel(u, v, LEAF, texture(u, v), opaque ? 255 : u % 2 ? 0 : 127)
      }
    }
    expect(greenery(pixels, X, Y)).toEqual([])
  })

  it('keeps dense parks bounded, well spaced and scattered across the tile', () => {
    const { pixels, pixel } = photo()
    for (let v = 0; v < SIZE; v++) for (let u = 0; u < SIZE; u++) pixel(u, v, LEAF, texture(u, v))
    const trees = greenery(pixels, X, Y)
    expect(trees).toHaveLength(240)
    const offsets = trees.map((tree) => local(tree))
    const metre =
      (2 * Math.PI * 6378137) / (SIZE * TILES * Math.cosh(Math.PI * (1 - (2 * (Y + 0.5)) / TILES)))
    let gap = Infinity
    for (const [i, tree] of trees.entries()) {
      expect(tree.height).toBeGreaterThanOrEqual(4)
      expect(tree.height).toBeLessThanOrEqual(12)
      expect(tree.height).toBeLessThanOrEqual(tree.radius * 4.5)
      expect(tree.radius).toBeGreaterThanOrEqual(1)
      expect(tree.radius).toBeLessThanOrEqual(4)
      expect(tree.seed >>> 0).toBe(tree.seed)
      const { u, v } = offsets[i] as { u: number; v: number }
      for (let j = 0; j < i; j++) {
        const other = offsets[j] as { u: number; v: number }
        gap = Math.min(gap, Math.hypot(u - other.u, v - other.v) * metre)
      }
    }
    expect(gap).toBeGreaterThan(3.79)
    const quarters = new Set(offsets.map(({ u, v }) => Number(u >= 256) + 2 * Number(v >= 256)))
    expect(quarters.size).toBe(4)
  })

  it('does not double a split crown between two independently loaded tiles', () => {
    for (const vertical of [false, true]) {
      const first = photo()
      const second = photo()
      first.disk(vertical ? 200 : SIZE, vertical ? SIZE : 200, 8)
      second.disk(vertical ? 200 : 0, vertical ? 0 : 200, 8)
      const left = greenery(first.pixels, X, Y)
      const right = greenery(second.pixels, X + Number(!vertical), Y + Number(vertical))
      expect([...left, ...right]).toHaveLength(1)
    }
  })

  it('converts north-down XYZ rows and scales the same physical patch at high latitudes', () => {
    const { pixels, disk } = photo()
    disk(310, 120, 42)
    for (const [x, y] of [
      [0, 0],
      [TILES - 1, TILES - 1],
    ] as const) {
      const found = greenery(pixels, x, y)
      expect(found).toHaveLength(1)
      const tree = found[0] as Grove
      expect(local(tree, x, y).v).toBeCloseTo(120, 4)
      expect(local(tree, x, y).u).toBeCloseTo(310, 4)
      expect(Math.abs(tree.at[0])).toBeLessThan(180)
      expect(Math.sign(tree.at[1])).toBe(y === 0 ? 1 : -1)
      expect(tree.radius).toBeCloseTo(2, 0)
    }
  })

  it('ignores malformed addresses, short reads and empty tiles', () => {
    const { pixels, disk } = photo()
    expect(greenery(pixels, X, Y)).toEqual([])
    disk(45, 45, 7)
    expect(greenery(pixels.subarray(0, -4), X, Y)).toEqual([])
    for (const invalid of [-1, 0.1, TILES, Infinity, Number.NaN]) {
      expect(greenery(pixels, invalid, Y)).toEqual([])
      expect(greenery(pixels, X, invalid)).toEqual([])
    }
  })
})

/** Decimetres for each cell of the same square, by column and row from its north-west corner. */
const survey = (height: (col: number, row: number) => number) =>
  Uint8Array.from({ length: CELLS * CELLS }, (_, i) => height(i % CELLS, Math.floor(i / CELLS)))

const corner = (col: number, row: number): Grove['at'] => [
  ((X + col / CELLS) * 360) / TILES - 180,
  (Math.atan(Math.sinh(Math.PI * (1 - (2 * (Y + row / CELLS)) / TILES))) * 180) / Math.PI,
]

describe('measured vegetation under the decorative crowns', () => {
  // A cell is 1.83 m wide here: 9 of them lie under a crown of 3 m and 13 under one of 4 m.
  const stand = (col: number, row: number, radius = 3): Grove => ({
    at: corner(col, row),
    height: 7.7,
    radius,
    seed: 42,
  })
  const middle = 60.5
  /** The height drawn at the middle of the square, where the synthetic tree is 7.7 m tall. */
  const drawn = (radius: number, height: (col: number, row: number) => number) => {
    const [tree] = measured(
      [stand(middle, middle, radius)],
      survey((col, row) => height(col - 60, row - 60)),
      X,
      Y,
    )
    return tree?.height
  }

  it('takes heights from the cells under each crown, north up, and changes nothing else', () => {
    const trees = [stand(30, 30), stand(90, 30), stand(30, 90), stand(90, 90, 3.5)]
    const original = structuredClone(trees)
    const quarters = survey((col, row) => 50 + 20 * Number(col >= 64) + 40 * Number(row >= 64))
    const found = measured(trees, quarters, X, Y)
    expect(found.map((tree) => tree.height)).toEqual([5, 7, 9, 11])
    expect(found.map((tree, i) => ({ ...tree, height: original[i]?.height }))).toEqual(original)
    expect(trees).toEqual(original)
    // Five cells in a cross are the least that decides. One cell to any side they are four.
    const cross = (col: number, row: number) => (Math.abs(col) + Math.abs(row) <= 1 ? 80 : 0)
    expect(drawn(3, cross)).toBe(8)
    for (const [east, south] of [
      [1, 0],
      [-1, 0],
      [0, 1],
      [0, -1],
    ] as const)
      expect(drawn(3, (col, row) => cross(col - east, row - south))).toBe(7.7)
  })

  it('does not follow a spike as wide as one square of the survey, alone or inside a crown', () => {
    const spike = (col: number, row: number) => (col >> 1 === 0 && row >> 1 === 0 ? 250 : 0)
    for (const radius of [2, 3, 4]) {
      expect(drawn(radius, spike)).toBe(7.7)
      expect(drawn(radius, (col, row) => spike(col, row) || 65)).toBe(6.5)
    }
  })

  it('keeps the drawn tree over grass, scrub, unknown ground and bytes that are not a height', () => {
    for (const height of [0, 1, 6, 19, 251, 255]) expect(drawn(3, () => height)).toBe(7.7)
    expect(drawn(3, () => 250)).toBe(13.5)
    // A lawn or a gap around a real crown neither lowers it nor hides it.
    const around = (rest: number) => drawn(3, (col) => (col < 1 ? 80 : rest))
    expect([around(0), around(4), around(255)]).toEqual([8, 8, 8])
  })

  it('needs most of the crown to agree on one height', () => {
    // From the west: 1, 3, 5, 3 and 1 cells under a crown of 4 m. Seven of the 13 decide, six do not.
    const east = (first: number) => (col: number, row: number) =>
      col > 0 || (col === 0 && row >= first) ? 90 : 0
    expect(drawn(4, east(0))).toBe(9)
    expect(drawn(4, east(1))).toBe(7.7)
    const steps = (west: number, centre: number, east: number) =>
      drawn(4, (col) => (col < 0 ? west : col > 0 ? east : centre))
    expect(steps(60, 60, 150)).toBe(6)
    expect(steps(50, 100, 160)).toBe(7.7)
  })

  it('prefers the top of a rounded crown and keeps the proportions of the drawing', () => {
    const dome = (col: number, row: number) => 90 - 8 * (col * col + row * row)
    expect(drawn(4, dome)).toBe(8.2)
    for (const radius of [1, 2, 4]) {
      expect(drawn(radius, () => 250)).toBe(4.5 * radius)
      expect(drawn(radius, () => 20)).toBe(Math.max(2, 1.5 * radius))
    }
  })

  it('judges a crown next to an edge by the cells of its own square', () => {
    // Six of the eleven on this side. Counting the four beyond they would not be most of it.
    for (const edge of [0, CELLS - 1]) {
      const inner = Math.abs(edge - 1)
      const heights = survey((col, row) => (row === edge || (row === inner && col === 60) ? 60 : 0))
      const tree = stand(middle, edge ? CELLS - 0.6 : 0.6, 4)
      expect(measured([tree], heights, X, Y)[0]?.height).toBe(6)
    }
    // A corner has too little of a small crown to tell. The cell before the first of
    // a row is at the other side of the square.
    const full = survey(() => 60)
    for (const edge of [0.6, CELLS - 0.6]) {
      const lone = stand(edge, edge)
      expect(measured([lone], full, X, Y)).toEqual([lone])
    }
  })
})

describe('heights saved next to a photo', () => {
  afterEach(() => {
    vi.useRealTimers()
    vi.unstubAllGlobals()
  })

  const box = (west: number, east: number): Coverage['aerial'][number] => {
    const [w, n] = corner(west, 0)
    const [e, s] = corner(east, CELLS)
    return [w, s, e, n]
  }
  const everywhere = [box(0, CELLS)]
  const sixty = () => survey(() => 60)
  type Answer = (init: RequestInit) => Response | Promise<Response>
  const stuck: Answer = ({ signal }) =>
    new Promise((_, reject) => signal?.addEventListener('abort', () => reject(new Error('abort'))))

  /** A photo with a tree on each side, a local server for it and this answer for its heights. */
  function square(answer: Answer) {
    const { pixels, disk } = photo()
    disk(100, 200, 8)
    disk(400, 200, 8)
    const context = { clearRect() {}, drawImage() {}, getImageData: () => ({ data: pixels }) }
    const fetcher = vi.fn(async (url: URL, init: RequestInit) =>
      url.pathname.includes('/crowns/') ? answer(init) : new Response('photo'),
    )
    vi.stubGlobal('window', globalThis)
    vi.stubGlobal('document', {
      baseURI: 'http://localhost/secret/',
      createElement: () => ({ getContext: () => context }),
    })
    vi.stubGlobal('createImageBitmap', async () => ({ width: 512, height: 512, close() {} }))
    vi.stubGlobal('fetch', fetcher)
    const leaving = new AbortController()
    const read = (areas?: Coverage['aerial']) => photos(7, () => areas)({ x: X, y: Y }, leaving.signal)
    const asked = () => fetcher.mock.calls.map(([url]) => url.pathname)
    const reading = () => fetcher.mock.calls.find(([url]) => url.pathname.includes('/crowns/'))?.[1]
    return { read, asked, reading, leaving, plain: greenery(pixels, X, Y) }
  }

  it('asks for them only where a tree of the square is inside a saved area', async () => {
    const { read, asked, reading, plain } = square(() => new Response(sixty()))
    expect(plain).toHaveLength(2)
    // Beyond the square, touching its edge, and over the part of it that has no trees.
    const beyond = [box(CELLS, 2 * CELLS), box(-CELLS, 0), box(45, 80)]
    for (const areas of [undefined, [], beyond]) expect(await read(areas)).toEqual(plain)
    expect(asked()).toEqual(Array(3).fill(`/secret/tiles/aerial/7/17/${X}/${Y}`))
    const found = await read([...beyond, box(-40, 45)])
    expect(asked().slice(3)).toEqual([
      `/secret/tiles/aerial/7/17/${X}/${Y}`,
      `/secret/tiles/crowns/7/17/${X}/${Y}`,
    ])
    expect(reading()).toMatchObject({ mode: 'same-origin', redirect: 'error' })
    expect(found).toEqual(plain.map((tree) => ({ ...tree, height: 6 })))
  })

  it('leaves the trees without data as they were in a square that is only partly covered', async () => {
    const { read, plain } = square(() => new Response(survey((col) => (col < 64 ? 60 : 0))))
    const found = await read([box(-40, 64)])
    expect(found.map((tree) => tree.height)).toEqual(
      plain.map((tree) => (local(tree).u < 256 ? 6 : tree.height)),
    )
    expect(new Set(found.map((tree) => tree.height)).size).toBe(2)
  })

  it('keeps the synthetic trees for any answer that is not exactly one square', async () => {
    const answers: Answer[] = [
      () => new Response(null, { status: 204 }),
      () => new Response(sixty(), { status: 404 }),
      () => new Response(sixty(), { status: 206 }),
      () => new Response(null),
      () => new Response(sixty().subarray(1)),
      () => new Response(Uint8Array.from([...sixty(), 60])),
      () => Promise.reject(new TypeError('refused')),
    ]
    for (const answer of answers) {
      const { read, plain, reading } = square(answer)
      expect(await read(everywhere)).toEqual(plain)
      expect(reading()?.signal?.aborted).toBe(true)
    }
  })

  it('stops reading an answer that does not end', async () => {
    const chunks = vi.fn((stream: ReadableStreamDefaultController) => stream.enqueue(new Uint8Array(4096)))
    const { read, plain, reading } = square(() => new Response(new ReadableStream({ pull: chunks })))
    expect(await read(everywhere)).toEqual(plain)
    expect(chunks.mock.calls.length).toBeLessThan(8)
    expect(reading()?.signal?.aborted).toBe(true)
  })

  it('gives up after three seconds, before or during the answer', async () => {
    vi.useFakeTimers()
    const halfway: Answer = ({ signal }) =>
      new Response(
        new ReadableStream({
          start(stream) {
            stream.enqueue(new Uint8Array(100))
            signal?.addEventListener('abort', () => stream.error(new Error('abort')))
          },
        }),
      )
    for (const answer of [stuck, halfway]) {
      const { read, plain } = square(answer)
      const done = vi.fn()
      void read(everywhere).then(done)
      await vi.advanceTimersByTimeAsync(2900)
      expect(done).not.toHaveBeenCalled()
      await vi.advanceTimersByTimeAsync(200)
      expect(done).toHaveBeenCalledWith(plain)
      expect(vi.getTimerCount()).toBe(0)
    }
  })

  it('cancels the read and its clock when the camera leaves or closes', async () => {
    vi.useFakeTimers()
    const { read, reading, leaving } = square(stuck)
    const done = vi.fn()
    void read(everywhere).then(done)
    await vi.advanceTimersByTimeAsync(10)
    expect(reading()?.signal?.aborted).toBe(false)
    leaving.abort()
    await vi.advanceTimersByTimeAsync(0)
    expect(reading()?.signal?.aborted).toBe(true)
    expect(done).toHaveBeenCalledOnce()
    expect(vi.getTimerCount()).toBe(0)
  })

  it('lets the next cell draw if the photo or its decoder stalls and closes a late bitmap', async () => {
    vi.useFakeTimers()
    const { leaving, plain } = square(() => new Response(sixty()))
    const reader = photos(7, () => undefined)
    const read = () => reader({ x: X, y: Y }, leaving.signal)
    const decoded = vi.fn()
    const close = vi.fn()
    vi.stubGlobal(
      'createImageBitmap',
      vi
        .fn()
        .mockImplementationOnce(
          () => new Promise((resolve) => setTimeout(() => resolve({ width: 512, height: 512, close }), 8000)),
        )
        .mockResolvedValue({ width: 512, height: 512, close() {} }),
    )
    vi.mocked(fetch).mockImplementationOnce(() => new Promise<Response>(() => {}))
    for (const [i, budget] of [12000, 3000].entries()) {
      void read().then(decoded)
      await vi.advanceTimersByTimeAsync(budget - 100)
      expect(decoded).toHaveBeenCalledTimes(i)
      await vi.advanceTimersByTimeAsync(200)
      expect(decoded).toHaveBeenNthCalledWith(i + 1, [])
    }
    expect(await read()).toEqual(plain)
    expect(close).not.toHaveBeenCalled()
    await vi.runAllTimersAsync()
    expect(close).toHaveBeenCalledOnce()
    expect(vi.getTimerCount()).toBe(0)
  })

  it('recovers the central grove without moving after a temporary local photo stall', async () => {
    vi.useFakeTimers()
    const { plain } = square(() => new Response(sixty()))
    vi.mocked(fetch).mockImplementationOnce(() => new Promise<Response>(() => {}))
    const [west, north] = corner(1, 1)
    const [east, south] = corner(CELLS - 1, CELLS - 1)
    const cache = groveCache(
      [[west, south, east, north]],
      photos(7, () => undefined),
      vi.fn(),
    )
    cache.move(corner(CELLS / 2, CELLS / 2))
    await vi.advanceTimersByTimeAsync(12100)
    expect([...cache.values()].flat()).toEqual([])
    await vi.runAllTimersAsync()
    expect([...cache.values()].flat()).toEqual(plain)
    expect(fetch).toHaveBeenCalledTimes(2)
    cache.close()
    expect(vi.getTimerCount()).toBe(0)
  })

  it('can open the central photo when the first map render takes more than 3 s', async () => {
    vi.useFakeTimers()
    const { read, plain } = square(() => new Response(sixty()))
    vi.mocked(fetch).mockImplementationOnce(
      () => new Promise((resolve) => setTimeout(() => resolve(new Response('photo')), 5800)),
    )
    const first = read()
    await vi.advanceTimersByTimeAsync(6000)
    expect(await first).toEqual(plain)
    expect(vi.getTimerCount()).toBe(0)
  })

  it('uses the synthetic crowns after one timeout instead of waiting for each neighbour', async () => {
    vi.useFakeTimers()
    const { leaving, asked, plain } = square(stuck)
    const reader = photos(7, () => [box(-1, CELLS * 4)])
    const first = reader({ x: X, y: Y }, leaving.signal)
    await vi.advanceTimersByTimeAsync(3100)
    expect(await first).toEqual(plain)
    const next = await reader({ x: X + 1, y: Y }, leaving.signal)
    expect(next.length).toBe(plain.length)
    expect(asked().filter((path) => path.includes('crowns'))).toHaveLength(1)
    await vi.advanceTimersByTimeAsync(3001)
    const retry = reader({ x: X + 1, y: Y }, leaving.signal)
    await vi.advanceTimersByTimeAsync(0)
    expect(asked().filter((path) => path.includes('crowns'))).toHaveLength(2)
    leaving.abort()
    expect(await retry).toEqual(next)
    expect(vi.getTimerCount()).toBe(0)
  })

  it('keeps nine recent squares at most and never reuses a different revision', async () => {
    const { leaving, asked } = square(() => new Response(sixty()))
    const reader = photos(7, () => undefined)
    const visit = (n: number) => reader({ x: X + n, y: Y }, leaving.signal)
    for (let i = 0; i < 9; i++) await visit(i)
    await visit(0)
    await visit(9)
    await visit(0)
    expect(asked()).toHaveLength(10)
    await visit(1)
    expect(asked()).toHaveLength(11)
    await photos(8, () => undefined)({ x: X, y: Y }, leaving.signal)
    expect(asked().at(-1)).toContain('/aerial/8/17/')
  })

  /** The real overlay on a map that only keeps count, with a camera that never stands quite still. */
  function overlay() {
    vi.useFakeTimers()
    const layers = new Set<string>()
    const map = {
      on: vi.fn(),
      off: vi.fn(),
      getTerrain: () => null,
      isStyleLoaded: () => true,
      getLayer: (id: string) => layers.has(id),
      addLayer: ({ id }: { id: string }) => layers.add(id),
      removeLayer: (id: string) => layers.delete(id),
    }
    vi.mocked(useMap).mockReturnValue(map as unknown as MapLibreMap)
    setCrowns.mockClear()
    const page = { childNodes: [] } as unknown as Element
    const bounds = [box(1, CELLS - 1)]
    let step = 0
    const show = (surfaces?: Coverage['aerial'], wait = 500) => {
      const at = corner(64 + ++step / 1000, 64)
      render(h(Canopy, { at, bounds, revision: 7, surfaces }), page)
      return vi.advanceTimersByTimeAsync(wait)
    }
    const close = () => {
      render(null, page)
      return vi.advanceTimersByTimeAsync(0)
    }
    return { show, close, layers }
  }

  it('reads nothing again for the same areas in a new array, and lets go of it all on closing', async () => {
    const { asked, reading } = square(stuck)
    const { show, close } = overlay()
    for (let i = 0; i < 5; i++) await show([...everywhere], 16)
    expect(asked()).toHaveLength(2)
    expect(reading()?.signal?.aborted).toBe(false)
    await close()
    expect(reading()?.signal?.aborted).toBe(true)
    expect(vi.getTimerCount()).toBe(0)
    expect(setCrowns).not.toHaveBeenCalled()
  })

  it('switches between measured and synthetic heights without taking the trees away', async () => {
    const { asked, plain } = square(() => new Response(sixty()))
    const { show, close, layers } = overlay()
    const drawn = () => setCrowns.mock.lastCall?.[0].map((tree) => tree.height).toSorted()
    const synthetic = plain.map((tree) => tree.height).toSorted()
    await show(everywhere)
    expect(drawn()).toEqual([6, 6])
    const initial = asked()
    expect(new Set(initial).size).toBe(initial.length)
    await show()
    expect(drawn()).toEqual(synthetic)
    expect(asked().filter((path) => path.includes('crowns'))).toHaveLength(1)
    await show(everywhere)
    expect(drawn()).toEqual([6, 6])
    expect(asked()).toEqual(initial)
    expect(setCrowns.mock.calls.every(([trees]) => trees.length === plain.length)).toBe(true)
    await close()
    expect(layers.size).toBe(0)
    expect(vi.getTimerCount()).toBe(0)
  })

  it('asks for nothing more once the camera has left', async () => {
    const { read, asked, leaving } = square(() => new Response(sixty()))
    const trees = read(everywhere)
    leaving.abort()
    expect(await trees).toEqual([])
    expect(asked()).toHaveLength(1)
  })
})
