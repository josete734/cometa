import { describe, expect, it } from 'vitest'
import type { Place } from '../src/map/MapView'
import { drift, type Motion, resting } from '../src/maps/flyby-motion'
import { makePath } from '../src/maps/flyby-path'
import {
  type Attempt,
  advance,
  approach,
  begin,
  type Course,
  course,
  type Gate,
} from '../src/maps/flyby-practice'
import type { Profile, Route } from '../src/maps/plan/types'

const degree = (6_371_008.8 * Math.PI) / 180
const place = (east: number, north = 0): Place => [east / degree, north / degree]
const point = (east: number, north = 0, height = 30): Route[number] => [
  ...place(east, north),
  height,
  0,
  false,
]

function pathOf(points: Route) {
  const path = makePath(points, 5)
  if (!path) throw new Error('Expected a visual path')
  return path
}

describe('practice on a detached local plan', () => {
  it('uses the original profile distances, keeps indices and never edits a waypoint', () => {
    const points: Route = [
      [0, 0, 14, 2, true],
      point(0, 3),
      [...place(10), 80, 5, true],
      point(20, 0, 37),
      point(30, 0, 25),
    ]
    const original = structuredClone(points)
    const path = pathOf(points)
    const profile: Profile = {
      rev: 1,
      dist: path.arrivals.map((time) => path.sample(time).metres),
      ground: [10, 10, 10, null, 10],
      route: [5, 20, 51, 85, 300],
      low: [],
      at: [],
      lowPoints: [],
    }
    const track = course(points, path, profile)
    expect(track).toEqual({
      start: { at: place(0), height: 6, bearing: 90 },
      gates: [
        { at: place(10), height: 41, index: 2 },
        { at: place(20), height: 37, index: 3 },
        { at: place(30), height: 180, index: 4 },
      ],
    })
    expect(points).toEqual(original)
    points[0] = point(99)
    const destination = points[2] as Route[number]
    destination[0] = 90
    profile.route[2] = 7
    expect(track?.start.at).toEqual(place(0))
    expect(track?.gates[0]).toEqual({ at: place(10), height: 41, index: 2 })
  })

  it('measures spacing from the last retained stop regardless of height, including exactly 4 m', () => {
    const points = [point(0, 0, -1), point(0, 0, 40), point(3.99), point(4, 0, 400), point(7), point(8)]
    const track = course(points, pathOf(points), null)
    expect(track?.start.height).toBe(6)
    expect(track?.gates.map((gate) => [gate.index, gate.height])).toEqual([
      [3, 180],
      [5, 30],
    ])
    const tiny = points.slice(0, 3)
    expect(course(tiny, pathOf(tiny), null)).toBeNull()
  })

  it('rejects the whole course if even one point is beyond the camera limits or malformed', () => {
    const points: Route = [
      [0, 85, 30, 0, false],
      [0, 85.1, 30, 0, false],
      [0, 84.9, 30, 0, false],
    ]
    const path = pathOf(points)
    expect(course(points, path, null)).toBeNull()
    expect(course(points.slice(0, 2), pathOf(points.slice(0, 2)), null)).toBeNull()
    expect(course(points.slice(1), pathOf(points.slice(1)), null)).toBeNull()
    expect(course([], path, null)).toBeNull()
    const invalid: Route = [
      [NaN, 0, 20, 0, false],
      [Infinity, 0, 20, 0, false],
      [-181, 0, 20, 0, false],
      [0, -85.1, 20, 0, false],
      [0, 0, NaN, 0, false],
      [0, 0, 20, -1, false],
    ]
    for (const bad of invalid) {
      expect(course([point(0), bad, point(8)], path, null)).toBeNull()
    }
    const limits: Route = [
      [180, 85, 30, 0, false],
      [180, -85, 30, 0, false],
    ]
    expect(course(limits, pathOf(limits), null)?.start.bearing).toBe(180)
  })

  it('declines antimeridian crossings even on an otherwise skipped leg, but still gives short cues', () => {
    const west: Place = [180 - 5 / degree, 0]
    const east: Place = [-180 + 5 / degree, 0]
    for (const [from, to, turn] of [
      [west, east, 90],
      [east, west, -90],
    ] as const) {
      const points: Route = [
        [...from, 30, 0, false],
        [...to, 30, 0, false],
      ]
      expect(course(points, pathOf(points), null)).toBeNull()
      const cue = approach(resting({ at: from, height: 30, bearing: 0 }), { at: to, height: 30, index: 1 })
      expect(cue.distance).toBeCloseTo(10, 6)
      expect(cue.turn).toBe(turn)
    }
    const detour: Route = [
      [180 - 1 / degree, 0, 30, 0, false],
      [-180 + 1 / degree, 0, 30, 0, false],
      [180 - 9 / degree, 0, 30, 0, false],
    ]
    expect(course(detour, pathOf(detour), null)).toBeNull()
  })
})

const first: Gate = { at: place(0), height: 30, index: 1 }
const second: Gate = { at: place(10), height: 55, index: 3 }
const track: Course = { start: { at: place(-10), height: 30, bearing: 90 }, gates: [first, second] }
const here = resting({ ...first, bearing: 0 })
const there = resting({ ...second, bearing: 270 })

function wait(state: Attempt, eye: Motion, frames: number, dt: number) {
  for (let i = 0; i < frames; i++) state = advance(track, state, eye, dt)
  return state
}

describe('local camera cues', () => {
  it('turns right clockwise through north and shows the signed height difference', () => {
    const north = { ...first, at: place(0, 10) }
    expect(approach({ ...here, bearing: 350 }, north).turn).toBe(10)
    expect(approach({ ...here, bearing: 10 }, north).turn).toBe(-10)
    expect(approach(here, second).turn).toBe(90)
    expect(approach(there, first).turn).toBe(0)
    expect(approach(here, second).rise).toBe(25)
    expect(approach(there, first).rise).toBe(-25)
    expect(approach({ ...here, bearing: 270 }, first).turn).toBe(0)
  })

  it('separates the inclusive proximity limits from total three-dimensional speed', () => {
    const edge = { ...here, at: place(3), height: 32, speed: 0.9, climb: -1.2 }
    expect(approach(edge, first)).toMatchObject({ inside: true, fast: false })
    expect(approach({ ...edge, at: place(3.001) }, first).inside).toBe(false)
    expect(approach({ ...edge, height: 27.999 }, first).inside).toBe(false)
    expect(approach({ ...edge, climb: -1.201 }, first)).toMatchObject({ inside: true, fast: true })
    expect(approach({ ...here, climb: 1.501 }, first).fast).toBe(true)
    expect(approach({ ...here, north: 1, east: 1.2 }, first).fast).toBe(true)
    expect(approach({ ...here, speed: 1.5 }, first).fast).toBe(false)
  })

  it('never counts a malformed frame or returns a non-finite cue', () => {
    const partial = wait(begin(), here, 3, 0.25)
    const invalid: Motion[] = [
      { ...here, at: [NaN, 0] },
      { ...here, at: [0, Infinity] },
      { ...here, height: NaN },
      { ...here, bearing: Infinity },
      { ...here, speed: NaN },
      { ...here, climb: -Infinity },
      { ...here, east: NaN },
    ]
    for (const eye of invalid) {
      const cue = approach(eye, first)
      expect([cue.distance, cue.rise, cue.turn].every(Number.isFinite)).toBe(true)
      expect(advance(track, partial, eye, 0.25)).toMatchObject({ next: 0, elapsed: 0.75, held: 0 })
    }
    expect(approach(here, { ...first, height: NaN }).inside).toBe(false)
  })
})

describe('one uninterrupted second per stop', () => {
  it('only credits the next stop and freezes a finished attempt without mutating inputs', () => {
    const initial = Object.freeze(begin())
    const wrong = wait(initial, there, 8, 0.25)
    expect(wrong).toMatchObject({ next: 0, elapsed: 2, held: 0 })
    const firstDone = wait(wrong, here, 4, 0.25)
    expect(firstDone).toMatchObject({ next: 1, elapsed: 3, held: 0, score: 100 })
    expect(wait(firstDone, here, 4, 0.25).next).toBe(1)
    const done = wait(firstDone, there, 4, 0.25)
    expect(done).toMatchObject({ next: 2, elapsed: 4, held: 0, score: 100 })
    expect(advance(track, done, here, 0.25)).toBe(done)
    expect(initial).toEqual(begin())
    expect(wrong.elapsed).toBe(2)
    expect(firstDone.next).toBe(1)
  })

  it('does not lose a frame to clock rounding or carry excess time into the next stop', () => {
    for (const hz of [4, 10, 30, 60, 120]) {
      const short = wait(begin(), here, hz - 1, 1 / hz)
      expect(short.next).toBe(0)
      const done = advance(track, short, here, 1 / hz)
      expect(done).toMatchObject({ next: 1, held: 0, score: 100 })
      expect(done.elapsed).toBeCloseTo(1, 10)
    }
    const partial = wait(begin(), here, 4, 0.24)
    expect(advance(track, partial, here, 0.25)).toMatchObject({ next: 1, elapsed: 1, held: 0 })
  })

  it('breaks a hold on a suspended clock, overspeed or either position error', () => {
    const partial = wait(begin(), here, 3, 0.25)
    for (const dt of [0, -1, 0.25001, 5, NaN, Infinity, -Infinity]) {
      const interrupted = advance(track, partial, here, dt)
      expect(interrupted).toMatchObject({ next: 0, elapsed: 0.75, held: 0, score: 0 })
      expect(advance(track, interrupted, here, 0.25).next).toBe(0)
    }
    for (const eye of [
      { ...here, climb: 2 },
      { ...here, at: place(3.1) },
      { ...here, height: 27 },
    ]) {
      const interrupted = advance(track, partial, eye, 0.25)
      expect(interrupted).toMatchObject({ next: 0, elapsed: 1, held: 0 })
      expect(wait(interrupted, here, 3, 0.25).next).toBe(0)
    }
  })

  it('lets the free camera coast down before starting the hold', () => {
    const moving = { ...here, east: 6, speed: 6, at: place(-0.6) }
    const braking = drift(moving, new Set(), 0.1)
    const slowing = advance(track, begin(), braking, 0.1)
    expect(slowing.held).toBe(0)
    const stopped = drift(braking, new Set(), 0.1)
    expect(wait(slowing, stopped, 10, 0.1)).toMatchObject({ next: 1, score: 100 })
  })

  it('averages accuracy over the whole hold and gives each completed stop equal weight', () => {
    const edge = { ...here, at: place(3), height: 32 }
    const partial = wait(begin(), edge, 2, 0.25)
    const one = wait(partial, here, 5, 0.1)
    expect(one).toMatchObject({ next: 1, score: 50, best: 50 })
    const slow = wait(one, here, 400, 0.25)
    expect(wait(slow, there, 4, 0.25)).toMatchObject({ next: 2, score: 75, best: 100 })
    expect(wait(begin(), edge, 4, 0.25).score).toBe(0)
    const restart = advance(track, partial, here, 0)
    expect(wait(restart, here, 4, 0.25).score).toBe(100)
  })

  it('rounds only the displayed mean, never the running sum', () => {
    const a = wait(begin(), { ...here, height: 30.7396 }, 4, 0.25)
    const b = wait(a, { ...there, height: 55.7556 }, 4, 0.25)
    expect(a.score).toBe(82)
    expect(b.score).toBe(81)
  })

  it('rounds a half-point hold consistently at different frame rates', () => {
    for (const hz of [4, 10, 30, 60, 120, 240]) {
      const state = wait(begin(), { ...here, height: 30.5 }, hz, 1 / hz)
      expect(state).toMatchObject({ next: 1, score: 88, best: 88 })
    }
  })
})
