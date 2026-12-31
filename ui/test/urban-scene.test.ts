import { describe, expect, it } from 'vitest'
import type { Place } from '../src/map/MapView'
import type { Volumes } from '../src/maps/Footprints'
import { blockIndex } from '../src/maps/flyby-blocks'
import { CAMERA_FOV, type CameraPose, type Coverage } from '../src/maps/flyby-camera'
import { vicinity } from '../src/maps/footprint-tiles'
import {
  type Boundary,
  type UrbanFrame,
  type UrbanOrigin,
  urbanPitch,
  urbanStep,
} from '../src/maps/urban-scene'

const M = 111320
const SQUARE = 360 / 32768
const cos = (lat: number) => Math.cos((lat * Math.PI) / 180)

// A synthetic start, 600 m inside the z15 square north-east of [0, 0].
const HOME: Place = [600 / M, 600 / M]
const FLAT: UrbanOrigin = { at: HOME, ground: 0, raised: false }
const RAISED: UrbanOrigin = { at: HOME, ground: 300, raised: true }

const place = (east: number, north: number, [lon, lat] = HOME): Place => [
  lon + east / (M * cos(lat)),
  lat + north / M,
]
const metres = ([x, y]: Place, [lon, lat] = HOME): Place => [(x - lon) * M * cos(lat), (y - lat) * M]

/** West, south, east, north, roof and underside, in metres from the start. */
type Block = [number, number, number, number, (number | null)?, number?]
const block = ([w, s, e, n, height = 12, base = 0]: Block, home = HOME) => {
  const corners: Place[] = [
    [w, s],
    [e, s],
    [e, n],
    [w, n],
    [w, s],
  ]
  return {
    properties: { kind: 'building', height, min_height: base },
    geometry: { type: 'Polygon', coordinates: [corners.map(([x, y]) => place(x, y, home))] },
  }
}
const world = (blocks: Block[] = [], more: Partial<Volumes> = {}, home = HOME): Volumes => ({
  index: blockIndex(
    blocks.map((b) => block(b, home)),
    home,
  ),
  ground: () => null,
  pending: false,
  partial: false,
  whole: vicinity(home),
  ...more,
})
const hills = (height: (east: number, north: number) => number | null, blocks: Block[] = []) =>
  world(blocks, { ground: (p) => height(...metres(p)) })

const ALL: [number, number, number, number] = [-180, -85, 180, 85]
const SAVED: Coverage = { revision: 1, aerial: [], streets: [ALL], buildings: [ALL], relief: [ALL] }

type Point = [east: number, north: number, up: number]
const sample = ([east, north, up]: Point, more: Partial<UrbanFrame> = {}): UrbanFrame => ({
  t: 1,
  east,
  north,
  up,
  yaw: 0,
  pitch: 0,
  roll: 0,
  throttle: 0.4,
  voltage: 4.1,
  steady: 4.1,
  soc: 90,
  speed: 0,
  climb: 0,
  ended: false,
  ...more,
})

interface Setup {
  origin?: UrbanOrigin
  volumes?: Volumes | null
  coverage?: Coverage
  from?: CameraPose
}

/** Hand over one sample per point until something stops the drone. */
function fly(points: Point[], { origin = FLAT, volumes = world(), coverage = SAVED, from }: Setup = {}) {
  let eye = from ?? { at: origin.at, height: points[0]?.[2] ?? 0, bearing: 0 }
  let last: ReturnType<typeof urbanStep> = { eye, partial: false }
  let accepted = 0
  for (const point of points) {
    last = urbanStep(origin, eye, sample(point), coverage, volumes)
    // A refused sample never moves the drone, not even part of the way.
    if (last.stop) expect(last.eye).toBe(eye)
    if (last.stop) break
    eye = last.eye
    accepted++
  }
  return { ...last, accepted }
}
/** The same straight line in equal parts. */
const line = (a: Point, b: Point, parts: number): Point[] =>
  Array.from({ length: parts + 1 }, (_, i) => {
    const at = (k: 0 | 1 | 2) => a[k] + ((b[k] - a[k]) * i) / parts
    return [at(0), at(1), at(2)]
  })
const stops = (points: Point[], setup?: Setup) => fly(points, setup).stop

describe('local frame', () => {
  it('keeps the horizon in the FPV frame when pitched forward, with a second view for the ground', () => {
    expect(urbanPitch(-25, true, false) + CAMERA_FOV / 2).toBeGreaterThanOrEqual(90)
    expect(urbanPitch(-40, true, false)).toBe(75)
    expect(urbanPitch(0, false, false)).toBe(76)
    expect(urbanPitch(-30, false, false)).toBe(46)
    expect(urbanPitch(-30, false, true)).toBe(76)
    expect(urbanPitch(-90, false, false)).toBe(1)
    expect(urbanPitch(90, true, false)).toBe(85)
  })

  it('follows a 15% slope past the original ground level until the radius limit', () => {
    const result = fly(line([0, 0, 10], [0, 101, 10 - 101 * 0.15], 101), {
      origin: RAISED,
      volumes: hills((_, n) => 300 - n * 0.15),
    })
    expect(result.stop).toBe('radius')
    expect(result.accepted).toBe(101)
    expect(result.eye.height).toBeCloseTo(10)
    expect(result.eye.ground).toBeCloseTo(285)
  })
  it.each([0.002, 60, -60, 84.9])('places metres around a start at latitude %f', (lat) => {
    const at: Place = [10.004, lat]
    const { eye, stop, partial } = fly([[30, -40, 12]], {
      origin: { ...FLAT, at },
      volumes: world([], {}, at),
    })
    expect({ stop, partial }).toEqual({ stop: undefined, partial: false })
    expect(eye.at[0]).toBeCloseTo(10.004 + 30 / (M * cos(lat)), 10)
    expect(eye.at[1]).toBeCloseTo(lat - 40 / M, 10)
    expect(eye.height).toBe(12)
  })

  it.each([
    [0, 0],
    [90, 90],
    [-90, 270],
    [360, 0],
    [725, 5],
  ])('turns a yaw of %d into a bearing of %d', (yaw, bearing) => {
    const from = { at: HOME, height: 10, bearing: 0 }
    expect(urbanStep(FLAT, from, sample([0, 0, 10], { yaw }), SAVED, world()).eye.bearing).toBe(bearing)
  })

  it.each([
    [180 - 20 / M, 1],
    [-180 + 20 / M, -1],
  ])('crosses the date line from %f and still sees the wall behind it', (lon, way) => {
    const at: Place = [lon, 600 / M]
    const origin = { ...FLAT, at }
    const coverage = { ...SAVED, buildings: [[179, -1, -179, 1]] as Coverage['buildings'] }
    const across: Point[] = [
      [0, 0, 10],
      [50 * way, 0, 10],
    ]
    const { eye, stop } = fly(across, { origin, coverage, volumes: world([], {}, at) })
    expect(stop).toBeUndefined()
    expect(eye.at[0]).toBeCloseTo(-lon + (10 * way) / M, 10)
    const wall: Block = way > 0 ? [30, -9, 30.2, 9] : [-30.2, -9, -30, 9]
    expect(stops(across, { origin, coverage, volumes: world([wall], {}, at) })).toBe('building')
  })

  it('stays within 100 m of the start, the edge included', () => {
    for (const [east, north, stop] of [
      [100, 0, undefined],
      [0, -100, undefined],
      [70.7, 70.7, undefined],
      [100.1, 0, 'radius'],
      [71, -71, 'radius'],
    ] as const)
      expect(
        stops([
          [0, 0, 10],
          [east, north, 10],
        ]),
      ).toBe(stop)
  })
})

describe('first sample', () => {
  it.each([
    [2, undefined],
    [80, undefined],
    [1.9, 'floor'],
    [80.1, 'ceiling'],
  ] as const)('starts at %f m: %s', (up, stop) => {
    expect(stops([[0, 0, up]])).toBe(stop)
  })

  it('needs a metre to every building, and none around the drone', () => {
    expect(stops([[0, 0, 5]], { volumes: world([[1, -9, 9, 9]]) })).toBeUndefined()
    for (const near of [
      [0.9, -9, 9, 9],
      [-9, -9, 9, 9],
    ] as Block[]) {
      const { stop, hit } = fly([[0, 0, 5]], { volumes: world([near]) })
      expect({ stop, hit }).toEqual({
        stop: 'building',
        hit: { base: 0, height: 12, estimated: false, fraction: 1 },
      })
    }
  })

  it('waits for the shapes and for the ground', () => {
    expect(fly([[0, 0, 10]], { volumes: null })).toMatchObject({ stop: 'loading', partial: true })
    const raised = (origin: UrbanOrigin, z: number | null) =>
      stops([[0, 0, 10]], { origin, volumes: hills(() => z) })
    expect(raised(RAISED, 300)).toBeUndefined()
    expect(raised(RAISED, null)).toBe('loading')
    expect(raised(RAISED, Number.NaN)).toBe('loading')
    // MapLibre reads 0 where the heights have not arrived.
    expect(raised(RAISED, 0)).toBe('loading')
    expect(raised({ ...RAISED, ground: 0 }, 0)).toBe('loading')
  })
})

describe('buildings', () => {
  const wall: Block = [30, -50, 30.2, 50]

  it.each([1, 2, 7, 60, 600])('does not jump a 20 cm wall in %d samples', (parts) => {
    const { stop, eye, accepted } = fly(line([0, 0, 10], [60, 0, 10], parts), { volumes: world([wall]) })
    expect(stop).toBe('building')
    const [east] = metres(eye.at)
    expect(east).toBeLessThanOrEqual(29.001)
    expect(east).toBeGreaterThan(29 - 60 / parts - 0.001)
    expect(accepted).toBeGreaterThan(0)
  })

  it('passes under an arch and over a roof with a metre to spare', () => {
    const arch: Block = [30, -5, 34, 5, 20, 6]
    const cross = (up: number) => stops(line([0, 0, up], [60, 0, up], 1), { volumes: world([arch]) })
    expect([4, 4.9, 5.5, 12, 20.5, 21.1].map(cross)).toEqual([
      undefined,
      undefined,
      'building',
      'building',
      'building',
      undefined,
    ])
  })

  it('does not fall through a roof or climb through an overhang in one sample', () => {
    const drop = { volumes: world([[-5, -5, 5, 5, 12]]) }
    expect(
      stops(
        [
          [0, 0, 30],
          [0, 0, 13.5],
        ],
        drop,
      ),
    ).toBeUndefined()
    expect(
      stops(
        [
          [0, 0, 30],
          [0, 0, 4],
        ],
        drop,
      ),
    ).toBe('building')
    const slab = { volumes: world([[-5, -5, 5, 5, 20.1, 20]]) }
    expect(
      stops(
        [
          [0, 0, 10],
          [0, 0, 40],
        ],
        slab,
      ),
    ).toBe('building')
  })

  it('clears a corner by a metre and refuses to clip it', () => {
    const volumes = world([[10, 10, 20, 20]])
    const diagonal = (k: number) =>
      stops(
        [
          [0, 0, 5],
          [0, k, 5],
          [k, 0, 5],
        ],
        { volumes },
      )
    expect(diagonal(18.5)).toBeUndefined()
    expect(diagonal(19.5)).toBe('building')
    expect(diagonal(23)).toBe('building')
  })

  it('flies down an alley only if both walls leave a metre', () => {
    const alley = (half: number) =>
      stops(line([0, 0, 5], [60, 0, 5], 4), {
        volumes: world([
          [10, half, 50, half + 10],
          [10, -half - 10, 50, -half],
        ]),
      })
    expect(alley(1.1)).toBeUndefined()
    expect(alley(0.8)).toBe('building')
  })

  it('leaves a courtyard over the roof, never through it', () => {
    const outer = block([-20, -20, 20, 20])
    const inner = block([-10, -10, 10, 10]).geometry.coordinates
    const patio = {
      ...outer,
      geometry: { type: 'Polygon', coordinates: [...outer.geometry.coordinates, ...inner] },
    }
    const volumes = world([], { index: blockIndex([patio], HOME) })
    expect(
      stops(
        [
          [0, 0, 5],
          [8, 8, 5],
        ],
        { volumes },
      ),
    ).toBeUndefined()
    expect(
      stops(
        [
          [0, 0, 5],
          [30, 0, 5],
        ],
        { volumes },
      ),
    ).toBe('building')
    expect(
      stops(
        [
          [0, 0, 5],
          [0, 0, 14],
          [30, 0, 14],
          [30, 0, 5],
        ],
        { volumes },
      ),
    ).toBeUndefined()
  })

  it('tells an estimated outline from a recorded one', () => {
    const { hit, partial } = fly(
      [
        [0, 0, 5],
        [20, 0, 5],
      ],
      { volumes: world([[10, -5, 15, 5, null]]) },
    )
    expect(hit).toEqual({ base: 0, height: 7, estimated: true, fraction: 1 })
    expect(partial).toBe(false)
  })

  it('notices a building that arrives around the drone, and one that goes', () => {
    const { eye } = fly([
      [0, 0, 5],
      [12, 0, 5],
    ])
    const hover = (volumes: Volumes) => urbanStep(FLAT, eye, sample([12, 0, 5]), SAVED, volumes)
    expect(hover(world([[10, -5, 15, 5]]))).toMatchObject({ eye, stop: 'building' })
    expect(hover(world()).stop).toBeUndefined()
  })
})

describe('ground', () => {
  it('keeps the altitude of the drone while the ground changes below it', () => {
    const volumes = hills((east) => 300 + east / 10)
    const { eye } = fly(
      [
        [0, 0, 10],
        [50, 0, 10],
      ],
      { origin: RAISED, volumes },
    )
    expect(eye.height).toBeCloseTo(5, 6)
    const over = fly(
      [
        [0, 0, 10],
        [50, 0, 15],
      ],
      { origin: RAISED, volumes },
    )
    expect(over.eye.height).toBeCloseTo(10, 6)
    // A plain camera pose, without the elevation of the last check, will also do.
    const from = { at: eye.at, height: eye.height, bearing: 0 }
    expect(fly([[51, 0, 10]], { origin: RAISED, volumes, from })).toMatchObject({ accepted: 1 })
  })

  it('stops before a slope, at the same place however long the samples are', () => {
    const volumes = hills((east) => 300 + east / 10)
    const { stop, accepted } = fly(line([0, 0, 10], [100, 0, 10], 100), { origin: RAISED, volumes })
    expect({ stop, accepted }).toEqual({ stop: 'terrain', accepted: 81 })
    expect(stops(line([0, 0, 10], [100, 0, 10], 1), { origin: RAISED, volumes })).toBe('terrain')
  })

  it('does not jump a ridge between two clear samples', () => {
    const volumes = hills((east) => 300 + Math.max(0, 12 - 3 * Math.abs(east - 30)))
    expect(
      stops(
        [
          [0, 0, 10],
          [60, 0, 10],
        ],
        { origin: RAISED, volumes },
      ),
    ).toBe('terrain')
    expect(
      stops(
        [
          [0, 0, 15],
          [60, 0, 15],
        ],
        { origin: RAISED, volumes },
      ),
    ).toBeUndefined()
  })

  it('tells descending from a rising ground', () => {
    const down: Point[] = [
      [0, 0, 5],
      [1, 0, 1.2],
    ]
    expect(stops(down)).toBe('floor')
    for (const slope of [0, -0.5, 0.5])
      expect(stops(down, { origin: RAISED, volumes: hills((east) => 300 + slope * east) })).toBe('floor')
    expect(stops(down, { origin: RAISED, volumes: hills((east) => 300 + 4 * east) })).toBe('terrain')
  })

  it('measures the ceiling from the ground below, not from the start', () => {
    const climb = line([0, 0, 70], [0, 0, 90], 20)
    expect(fly(climb)).toMatchObject({ stop: 'ceiling', accepted: 11 })
    const valley = { origin: RAISED, volumes: hills((east) => 300 - east) }
    expect(fly(line([0, 0, 10], [100, 0, 10], 100), valley)).toMatchObject({ stop: 'ceiling', accepted: 71 })
    const hill = { origin: RAISED, volumes: hills((east) => 300 + east) }
    expect(
      stops(
        [
          [0, 0, 70],
          [60, 0, 130],
        ],
        hill,
      ),
    ).toBeUndefined()
  })

  it('rests on the revised ground when finer heights arrive', () => {
    const { eye } = fly([[0, 0, 10]], { origin: RAISED, volumes: hills(() => 300) })
    const hover = (z: number) =>
      urbanStep(
        RAISED,
        eye,
        sample([0, 0, 10]),
        SAVED,
        hills(() => z),
      )
    expect(hover(304)).toMatchObject({ eye: { height: 6 }, partial: false })
    expect(hover(304).stop).toBeUndefined()
    expect(hover(309)).toMatchObject({ eye, stop: 'terrain' })
    expect(hover(200)).toMatchObject({ eye, stop: 'ceiling' })
  })

  it('waits for heights that have not arrived and goes on when they do', () => {
    const { eye } = fly(
      [
        [0, 0, 10],
        [15, 0, 10],
      ],
      { origin: RAISED, volumes: hills(() => 300) },
    )
    const next = (z: number | null) =>
      urbanStep(
        RAISED,
        eye,
        sample([25, 0, 10]),
        SAVED,
        hills((east) => (east < 20 ? 300 : z)),
      )
    for (const missing of [0, null]) expect(next(missing)).toMatchObject({ eye, stop: 'loading' })
    expect(next(300).stop).toBeUndefined()
  })

  it('accepts a real zero where the land reaches the sea', () => {
    const origin = { ...RAISED, ground: 5 }
    const shore = hills((east) => Math.max(0, 5 - east / 2))
    const { eye, stop } = fly(
      [
        [0, 0, 10],
        [40, 0, 10],
      ],
      { origin, volumes: shore },
    )
    expect(stop).toBeUndefined()
    expect(eye.height).toBeCloseTo(15, 6)
    // Back from the water, and for as long as the drone stays over it.
    expect(
      stops(
        [
          [20, 0, 10],
          [40, 0, 10],
          [0, 0, 10],
        ],
        { origin, volumes: shore },
      ),
    ).toBeUndefined()
  })

  it('stands each building on its own ground', () => {
    // The base is 9 m above the start. The ground beside the wall is 8 m above.
    const volumes = hills((east) => 300 + east / 5, [[40, -5, 50, 5, 10]])
    const cross = (up: number) =>
      stops(
        [
          [0, 0, up],
          [60, 0, up],
        ],
        { origin: RAISED, volumes },
      )
    expect([18.5, 19.5, 20.5].map(cross)).toEqual(['building', 'building', undefined])
  })

  it('assumes the nearby ground for a building whose own heights are missing', () => {
    const volumes = hills((east) => (east < 60 ? 300 : 0), [[50, -5, 90, 5, 12]])
    const beside = fly(
      [
        [0, 0, 5],
        [48, 0, 5],
      ],
      { origin: RAISED, volumes },
    )
    expect(beside.stop).toBeUndefined()
    const nearer = fly(
      [
        [0, 0, 5],
        [49.5, 0, 5],
      ],
      { origin: RAISED, volumes },
    )
    expect(nearer).toMatchObject({ stop: 'building', partial: true })
  })

  it('waits when a flat session is shown over relief', () => {
    expect(stops([[0, 0, 10]], { volumes: hills(() => 640) })).toBe('loading')
    expect(stops([[0, 0, 10]], { volumes: hills(() => 0) })).toBeUndefined()
  })
})

describe('saved area', () => {
  const box = (w: number, e: number): [number, number, number, number] => {
    const [west, south] = place(w, -200)
    const [east, north] = place(e, 200)
    return [west, south, east, north]
  }
  const across: Point[] = [
    [0, 0, 10],
    [60, 0, 10],
  ]

  it('finds a strip without buildings between two samples', () => {
    const over = (...buildings: Coverage['buildings']) => stops(across, { coverage: { ...SAVED, buildings } })
    expect(over(box(-200, 30), box(30, 200))).toBeUndefined()
    expect(over(box(-200, 30), box(30.05, 200))).toBe('map')
    expect(over(box(-200, 30))).toBe('map')
    // Streets without detailed buildings prove nothing.
    expect(over()).toBe('map')
  })

  it('includes the edge of the area', () => {
    const coverage = { ...SAVED, buildings: [box(-200, 40)] }
    expect(
      stops(
        [
          [0, 0, 10],
          [40, 0, 10],
        ],
        { coverage },
      ),
    ).toBeUndefined()
    expect(
      stops(
        [
          [0, 0, 10],
          [40, 0, 10],
          [40.1, 0, 10],
        ],
        { coverage },
      ),
    ).toBe('map')
    // Not even to hover where nothing was saved.
    const beyond = { ...SAVED, buildings: [box(0.1, 200)] }
    expect(stops([[0, 0, 10]], { coverage: beyond })).toBe('map')
  })

  it('needs saved relief only below a raised session', () => {
    const volumes = hills(() => 300)
    const raised = (coverage: Coverage) => stops(across, { origin: RAISED, volumes, coverage })
    expect(raised({ ...SAVED, relief: [box(-200, 30)] })).toBe('map')
    expect(raised({ ...SAVED, relief: [], example: box(-200, 200) })).toBeUndefined()
    expect(raised({ ...SAVED, relief: [box(-200, 30)], example: box(30, 200) })).toBeUndefined()
    expect(stops(across, { coverage: { ...SAVED, relief: [] } })).toBeUndefined()
  })
})

describe('squares around the drone', () => {
  // The next z15 square starts 40 m east.
  const at: Place = [SQUARE - 40 / M, 600 / M]
  const origin = { ...FLAT, at }
  const [own, east] = vicinity(at)
  if (!own || !east) throw new Error('The start should be near two squares')
  const over = (more: Partial<Volumes>, ...points: Point[]) =>
    fly([[0, 0, 10], ...points], { origin, volumes: world([], more, at) })

  it('flies beside a missing square and stops a metre before it', () => {
    const missing = { whole: [own], partial: true }
    expect(over(missing, [38.9, 0, 10])).toMatchObject({ accepted: 2, partial: true })
    expect(over(missing, [39.1, 0, 10])).toMatchObject({ stop: 'map', accepted: 1, partial: true })
    expect(over(missing, [60, 0, 10]).stop).toBe('map')
  })

  it('waits at a square that is still being read', () => {
    const reading = { whole: [own], pending: true }
    const beside = over(reading, [38.9, 0, 10])
    expect(beside).toMatchObject({ accepted: 2, partial: true })
    const next = (more: Partial<Volumes>) =>
      urbanStep(origin, beside.eye, sample([45, 0, 10]), SAVED, world([], more, at))
    expect(next(reading)).toMatchObject({ eye: beside.eye, stop: 'loading' })
    // Another square may have failed already. The one ahead can still arrive.
    expect(next({ ...reading, partial: true }).stop).toBe('loading')
    expect(next({})).toMatchObject({ partial: false })
    expect(next({}).stop).toBeUndefined()
  })

  it('never takes its own missing square for an empty one', () => {
    expect(over({ whole: [east], partial: true }).stop).toBe('map')
    expect(over({ whole: [east], pending: true }).stop).toBe('loading')
    expect(over({ whole: [], partial: true }).stop).toBe('map')
    // Nobody has asked for it yet.
    expect(over({ whole: [east] }).stop).toBe('loading')
  })

  it('needs every square that meets at a corner', () => {
    const corner: Place = [SQUARE - 0.5 / M, 0.5 / M]
    const squares = vicinity(corner)
    expect(squares).toHaveLength(4)
    const start = (whole: typeof squares) =>
      stops([[0, 0, 10]], {
        origin: { ...FLAT, at: corner },
        volumes: world([], { whole, partial: true }, corner),
      })
    expect(start(squares)).toBeUndefined()
    for (const lost of squares) expect(start(squares.filter((s) => s !== lost))).toBe('map')
  })

  it('stays put on any doubt when the squares are not listed', () => {
    const whole = undefined
    expect(over({ whole }).stop).toBeUndefined()
    expect(over({ whole, pending: true }).stop).toBe('loading')
    expect(over({ whole, partial: true }).stop).toBe('map')
  })

  it('reports an index that left outlines out', () => {
    const index = { ...blockIndex([], at), limited: true }
    expect(over({ index })).toMatchObject({ accepted: 1, partial: true })
  })
})

describe('samples it cannot trust', () => {
  const from = { at: HOME, height: 10, bearing: 0 }
  const step = (frame: UrbanFrame, more: Partial<UrbanOrigin> = {}, eye: CameraPose = from) =>
    urbanStep({ ...FLAT, ...more }, eye, frame, SAVED, world())
  const here = sample([0, 0, 10])

  it.each(['t', 'east', 'north', 'up', 'yaw', 'pitch', 'roll'] as const)('refuses a broken %s', (key) => {
    for (const value of [Number.NaN, Number.POSITIVE_INFINITY])
      expect(step({ ...here, [key]: value })).toEqual({ eye: from, stop: 'invalid', partial: false })
  })

  it('refuses an impossible start or previous pose without searching the way there', () => {
    const invalid: Boundary = 'invalid'
    for (const at of [
      [Number.NaN, 0],
      [181, 0],
      [0, 86],
    ] as Place[])
      expect(step(here, { at }).stop).toBe(invalid)
    expect(step(here, { raised: true, ground: Number.NaN }).stop).toBe(invalid)
    for (const eye of [
      { ...from, at: [120, 40] as Place },
      { ...from, at: [181, 0] as Place },
      { ...from, height: Number.NaN },
      { ...from, height: 1e12 },
      { ...from, ground: Number.NaN },
    ])
      expect(step(here, {}, eye).stop).toBe(invalid)
    expect(step(sample([0, 0, 1e12])).stop).toBe(invalid)
    // The search for unsaved strips does not take a longitude past the date line.
    const at: Place = [180 - 5 / M, 0.001]
    expect(step(here, { at }, { ...from, at: [180 + 5 / M, 0.001] }).stop).toBe(invalid)
  })

  it('ends with the simulation before looking at the map', () => {
    expect(step({ ...here, ended: true })).toEqual({ eye: from, stop: 'ended', partial: false })
    expect(urbanStep(FLAT, from, { ...here, ended: true }, SAVED, null).stop).toBe('ended')
  })
})

describe('random streets', () => {
  it('agrees with a plain distance to every box', () => {
    let seed = 20261228
    const random = (from: number, to: number) => {
      seed = (seed * 16807) % 2147483647
      return from + ((to - from) * seed) / 2147483647
    }
    // Fences and slabs as thin as 5 cm, up to whole city blocks.
    const side = () => 0.05 + random(0, 1) ** 3 * 45
    let passed = 0
    let refused = 0
    for (let round = 0; round < 40; round++) {
      const boxes = Array.from({ length: 40 }, (): [...Point, ...Point] => {
        const w = random(-70, 70)
        const s = random(-70, 70)
        const base = random(0, 1) < 0.3 ? random(3, 9) : 0
        return [w, s, w + side(), s + side(), base + random(0.05, 30), base]
      })
      const away = ([x, y, z]: Point) =>
        Math.min(
          ...boxes.map(([w, s, e, n, roof, base]) =>
            Math.hypot(Math.max(0, w - x, x - e), Math.max(0, s - y, y - n), Math.max(0, base - z, z - roof)),
          ),
        )
      const volumes = world(boxes)
      let at: Point = [0, 0, random(2, 30)]
      const start = fly([at], { volumes })
      expect(start.stop).toBe(away(at) < 0.999 ? 'building' : undefined)
      let { eye } = start
      for (let i = 0; !start.stop && i < 25; i++) {
        const move = (k: 0 | 1 | 2, low: number, high: number) =>
          Math.min(high, Math.max(low, at[k] + random(-12, 12)))
        const to: Point = [move(0, -65, 65), move(1, -65, 65), move(2, 2, 35)]
        // Every 10 cm or less.
        const closest = Math.min(...line(at, to, 210).map(away))
        const result = urbanStep(FLAT, eye, sample(to), SAVED, volumes)
        if (result.stop) {
          expect(result.stop).toBe('building')
          expect(closest).toBeLessThan(1.05)
          refused++
          continue
        }
        expect(closest).toBeGreaterThan(0.49)
        expect(away(to)).toBeGreaterThan(0.99)
        passed++
        eye = result.eye
        at = to
      }
    }
    expect(Math.min(passed, refused)).toBeGreaterThan(100)
  })
})
