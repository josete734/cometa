import { describe, expect, it } from 'vitest'
import { enterGap, gaps, leaveGap, makePath, nextGap, playbackDelta, tracePath } from '../src/maps/flyby-path'
import type { Route } from '../src/maps/plan/types'

it('drops excess time when rendering stalls and stops on a suspended clock', () => {
  expect(playbackDelta(-10, 4)).toBe(0)
  expect(playbackDelta(16, 2)).toBe(0.032)
  expect(playbackDelta(550, 8)).toBe(0.96)
  expect(playbackDelta(1001, 1)).toBeNull()
  expect(playbackDelta(Number.NaN, 1)).toBeNull()
})

// One thousandth of a degree at the equator, using the planner's Earth radius.
const leg = 111.1950802335329
const start: Route[number] = [0, 0, 10, 0, false]
const east: Route[number] = [0.001, 0, 30, 0, true]
const north: Route[number] = [0.001, 0.001, 20, 0, false]

function pathOf(points: Route, speed = leg / 10) {
  const path = makePath(points, speed)
  if (!path) throw new Error('Expected a visual route')
  return path
}

describe('contact during route playback', () => {
  it('follows both sides of a turn even when a frame would cut across a building', () => {
    const path = pathOf([start, east, north])
    const turn = path.arrivals[1] as number
    const segments: number[][] = []
    const result = tracePath(path, turn - 0.4, turn + 0.5, (a, b) => {
      segments.push([a, b])
      const [x, y] = path.sample(a).at
      const [u, v] = path.sample(b).at
      return x !== u && y !== v ? { fraction: 0.5 } : null
    })
    expect(segments).toEqual([
      [turn - 0.4, turn],
      [turn, turn + 0.5],
    ])
    expect(result).toEqual({ at: turn + 0.5, hit: null })
  })

  it('stops at the first contact after a wait, including a contact at departure', () => {
    const path = pathOf([start, [0.001, 0, 30, 2, true], north])
    const turn = path.arrivals[1] as number
    const hit = { fraction: 0.25, height: 23 }
    const result = tracePath(path, turn - 1, turn + 4, (a) => (a >= turn + 2 ? hit : null))
    expect(result.hit).toBe(hit)
    expect(result.at).toBeCloseTo(turn + 2.5)
    expect(tracePath(path, turn, turn + 1, () => hit).hit).toBeNull()
    expect(tracePath(path, turn, turn + 3, () => ({ fraction: 0 })).at).toBe(turn + 2)
    expect(tracePath(path, turn, turn, () => hit)).toEqual({ at: turn, hit: null })
  })

  it('defers dense geometry instead of skipping a segment or hanging on duplicate points', () => {
    const route: Route = Array(500).fill(start)
    for (let i = 1; i <= 50; i++) route.push([i * 1e-8, 0, 10, 0, false])
    const path = pathOf(route)
    let segments = 0
    function checkLeg() {
      segments++
      return null
    }
    const partial = tracePath(path, 0, path.duration, checkLeg)
    expect(partial.at).toBeGreaterThan(0)
    expect(partial.at).toBeLessThan(path.duration)
    const complete = tracePath(path, partial.at, path.duration, checkLeg)
    expect(complete.at).toBe(path.duration)
    expect(segments).toBe(50)
  })
})

describe('the local flyby clock', () => {
  it('finds the next gap even when a frame would jump over its entire duration', () => {
    const thin = { start: 5, end: 5.005 }
    const long = { start: 7, end: 9 }
    const spans = [thin, long]
    expect(nextGap([], 0)).toBeUndefined()
    expect(nextGap(spans, 4.9)).toBe(thin)
    expect(nextGap(spans, 5)).toBe(thin)
    expect(nextGap(spans, enterGap(thin))).toBe(thin)
    expect(enterGap(thin)).toBeCloseTo(5.0025)
    expect(nextGap(spans, thin.end)).toBe(long)
    expect(enterGap(long)).toBeCloseTo(7.1)
    expect(nextGap(spans, long.end)).toBeUndefined()
    expect(leaveGap(spans, thin, 50)).toBeCloseTo(thin.end + 0.001, 6)
    expect(leaveGap(spans, long, long.end + 0.0004)).toBeCloseTo(long.end + 0.0002, 6)
    expect(leaveGap([thin, { start: thin.end + 0.0002, end: 9 }], thin, 10)).toBeCloseTo(thin.end + 0.0001, 6)
  })
  it('counts all waits, including those at the origin and destination', () => {
    const path = pathOf([
      [0, 0, 10, 2, false],
      [0.001, 0, 30, 3, true],
      [0.001, 0.001, 20, 5, false],
    ])
    expect(path.distance).toBeCloseTo(2 * leg, 9)
    expect(path.duration).toBeCloseTo(30, 9)
    expect(path.arrivals).toEqual([0, expect.closeTo(12, 9), expect.closeTo(25, 9)])
    expect(path.sample(1)).toMatchObject({ at: [0, 0], waiting: true, index: 0, metres: 0 })
    const moving = path.sample(7)
    expect(moving).toMatchObject({ index: 1, photo: true, waiting: false, bearing: 90 })
    expect(moving.metres).toBeCloseTo(leg / 2)
    expect(moving.at[0]).toBeCloseTo(0.0005, 10)
    expect(moving.height).toBeCloseTo(20)
    const paused = path.sample(14)
    expect(paused).toMatchObject({ at: [0.001, 0], height: 30, waiting: true, index: 1, photo: true })
    expect(paused.metres).toBeCloseTo(leg)
    expect(path.sample(20)).toMatchObject({ index: 2, waiting: false, photo: false, bearing: 0 })
    expect(path.sample(28)).toMatchObject({ index: 2, waiting: true, height: 20 })
    expect(path.sample(path.duration)).toMatchObject({ index: 2, waiting: false, metres: path.distance })
  })

  it('keeps the mark at an exact arrival and supports seeking either way', () => {
    const path = pathOf([start, east, north])
    const at = path.arrivals[1] as number
    expect(path.sample(Infinity)).toEqual(path.sample(path.duration))
    expect(path.sample(at)).toMatchObject({ at: [0.001, 0], index: 1, photo: true, waiting: false })
    expect(path.sample(at + 0.01).index).toBe(2)
    expect(path.sample(at - 0.01).index).toBe(1)
    expect(path.sample(0)).toMatchObject({ index: 0, waiting: false, bearing: 90 })
    for (const t of [-1, -Infinity, NaN]) expect(path.sample(t)).toEqual(path.sample(0))
  })

  it('preserves waits and changes in height at coincident points without adding travel time', () => {
    const path = pathOf([
      start,
      [0, 0, 15, 2, true],
      [0.001, 0, 20, 3, false],
      [0.001, 0, 25, 4, true],
      north,
      [0.001, 0.001, 30, 0, true],
    ])
    expect(path.duration).toBeCloseTo(29)
    expect(path.sample(0)).toMatchObject({ index: 0, bearing: 90 })
    expect(path.sample(1)).toMatchObject({ index: 1, height: 15, waiting: true, bearing: 90 })
    expect(path.sample(13)).toMatchObject({ index: 2, height: 20, waiting: true, bearing: 0 })
    expect(path.sample(16)).toMatchObject({ index: 3, height: 25, waiting: true, bearing: 0 })
    expect(path.sample(path.duration)).toMatchObject({ index: 5, height: 30, photo: true, bearing: 0 })
  })

  it('supports 5000 points and keeps its clock independent of edits to the plan', () => {
    const points: Route = Array.from({ length: 5000 }, (_, i) => [i / 1000, 0, 10, 0, false])
    const path = pathOf(points)
    expect(path.arrivals).toHaveLength(5000)
    expect(path.sample(path.duration).index).toBe(4999)
    expect(path.sample(1234.5).index).toBe(124)
    expect(path.sample(1).index).toBe(1)
    points[0] = east
    path.arrivals[0] = 100
    expect(path.sample(0).at).toEqual([0, 0])
    expect(makePath([...points, north], 5)).toBeNull()
  })

  it('resolves simultaneous arrivals to the last point there before the next leg', () => {
    const path = pathOf([start, east, [0.001, 0, 15, 2, false], north])
    const arrival = path.arrivals[1] as number
    expect(path.arrivals[2]).toBe(arrival)
    expect(path.sample(arrival)).toMatchObject({ index: 2, waiting: true, height: 15, photo: false })
    expect(path.sample(arrival + 2)).toMatchObject({ index: 3, waiting: false, height: 15 })
    expect(path.sample(arrival - 0.01)).toMatchObject({ index: 1, photo: true })
  })
})

describe('the flyby view', () => {
  it('eases the camera into a turn without cutting the corner', () => {
    const path = pathOf([start, east, north])
    const turn = path.arrivals[1] as number
    const before = path.sample(turn - 0.325)
    expect(before.bearing).toBeCloseTo(45)
    expect(before.at[1]).toBe(0)
    expect(before.at[0]).toBeLessThan(0.001)
    expect(path.sample(turn).at).toEqual([0.001, 0])
    expect(path.sample(turn + 0.1).at[0]).toBe(0.001)
  })

  it('turns across north by the smaller angle', () => {
    const path = pathOf([start, [-0.0001, 0.001, 20, 0, false], [0, 0.002, 20, 0, false]])
    const halfway = path.sample((path.arrivals[1] as number) - 0.325).bearing
    expect(Math.min(halfway, 360 - halfway)).toBeLessThan(0.01)
  })

  it('crosses the date line in both directions along the short leg', () => {
    for (const sign of [-1, 1]) {
      const path = pathOf([
        [179.999 * sign, 0, 10, 0, false],
        [-179.999 * sign, 0, 20, 0, false],
      ])
      expect(path.distance).toBeCloseTo(2 * leg, 6)
      const middle = path.sample(path.duration / 2)
      expect(Math.abs(middle.at[0])).toBeCloseTo(180, 9)
      expect(middle.bearing).toBe(sign > 0 ? 90 : 270)
      expect(path.sample(path.duration * 0.75).at[0]).toBeCloseTo(-179.9995 * sign, 9)
    }
  })

  it('rejects missing geometry, invalid numbers and unrepresentable durations', () => {
    expect(makePath([], 5)).toBeNull()
    expect(makePath([start], 5)).toBeNull()
    expect(makePath([start, [0, 0, 30, 10, true]], 5)).toBeNull()
    expect(makePath([[0, 0, 10, Number.MAX_VALUE, false], east], 5)).toBeNull()
    expect(makePath([start, [1, 0, 10, Number.MIN_VALUE, false]], 5)).toBeNull()
    expect(
      makePath(
        [
          [180, 0, 10, 0, true],
          [-180, 0, 10, 0, false],
        ],
        5,
      ),
    ).toBeNull()
    for (const speed of [0, -1, NaN, Infinity, Number.MIN_VALUE]) {
      expect(makePath([start, east], speed)).toBeNull()
    }
    const bad: Route = [
      [181, 2, 20, 0, true],
      [1, -91, 20, 0, true],
      [NaN, 0, 20, 0, true],
      [1, 0, Infinity, 0, true],
      [1, 0, 20, NaN, true],
      [1, 0, 20, -1, false],
    ]
    for (const point of bad) expect(makePath([start, point], 5)).toBeNull()
  })
})

describe('local map coverage along the flyby', () => {
  const seconds = (a: number, b: number) => ({ start: expect.closeTo(a, 7), end: expect.closeTo(b, 7) })

  it('finds a narrow hole between covered endpoints, regardless of order, overlap or touching edges', () => {
    const path = pathOf([start, east])
    const boxes: [number, number, number, number][] = [
      [0.0004001, -1, 0.0008, 1],
      [0.0008, -1, 0.001, 0],
      [0, -1, 0.0003, 1],
      [0.0001, -1, 0.0004, 1],
    ]
    expect(gaps(path, boxes)).toEqual([seconds(4, 4.001)])
    expect(gaps(path, [...boxes, [0.0004, -1, 0.0004001, 1]])).toEqual([])
  })

  it('joins uncovered travel and waits, including coincident points and a final wait', () => {
    const path = pathOf([
      [0, 0, 10, 2, false],
      [0.001, 0, 20, 3, false],
      [0.001, 0, 30, 4, true],
      [0.001, 0.001, 30, 5, true],
    ])
    expect(gaps(path, [])).toEqual([seconds(0, 34)])
    expect(
      gaps(path, [
        [0.00025, -1, 0.00075, 1],
        [0, 0.00025, 1, 0.00075],
      ]),
    ).toEqual([seconds(0, 4.5), seconds(9.5, 21.5), seconds(26.5, 34)])
    expect(gaps(path, [[0.001, -1, 1, 0]])).toEqual([seconds(0, 12), seconds(19, 34)])
  })

  it('clips both axes of a descending diagonal and ignores a point contact', () => {
    const path = pathOf([north, start])
    expect(
      gaps(path, [
        [0.0001, 0.0003, 0.0007, 0.0009],
        [0.0008, 0, 1, 0.0008],
      ]),
    ).toEqual([seconds(0, 0.3 * path.duration), seconds(0.7 * path.duration, path.duration)])
  })

  it('unwraps both ways across the date line, including split and wrapped boxes', () => {
    for (const sign of [-1, 1]) {
      const path = pathOf([
        [179.999 * sign, 0, 10, 0, false],
        [-179.999 * sign, 0, 20, 0, true],
      ])
      expect(
        gaps(path, [
          [179, -1, 180, 1],
          [-180, -1, -179, 1],
        ]),
      ).toEqual([])
      expect(gaps(path, [[179.9995, -1, -179.9995, 1]])).toEqual([seconds(0, 5), seconds(15, 20)])
      expect(
        gaps(path, [
          [179, -1, 179.9995, 1],
          [-179.9995, -1, -179, 1],
        ]),
      ).toEqual([seconds(5, 15)])
    }
  })

  it('uses one seam for a wait and a leg on the date line', () => {
    const path = pathOf([
      [180, 0, 0, 2, false],
      [-180, 0.001, 0, 3, false],
    ])
    expect(gaps(path, [[-180, -1, -179, 1]])).toEqual([])
    expect(gaps(path, [[179, -1, 180, 1]])).toEqual([])
  })

  it('does not report rounding noise at the far edge of a wrapped rectangle', () => {
    const path = pathOf([
      [179.09218, 0, 0, 3, false],
      [-179.09258, 0, 0, 3, false],
    ])
    expect(gaps(path, [[179.09218, -1, -179.09258, 1]])).toEqual([])
  })

  it('ignores malformed bounds and never trusts a changed public arrival list', () => {
    const path = pathOf([start, east])
    path.arrivals[1] = 9999
    expect(
      gaps(path, [
        [0, 1, 1, -1],
        [NaN, -1, 1, 1],
        [-181, -1, 181, 1],
        [0, 0, 0.0005, 1],
      ]),
    ).toEqual([seconds(5, 10)])
    expect(path.sample(5).at[0]).toBeCloseTo(0.0005)
  })

  it('keeps the last hole in a 5000-point route crossing thousands of adjacent tiles', () => {
    const path = pathOf(Array.from({ length: 5000 }, (_, i) => [i / 1000, 0, 0, 0, false]))
    const boxes = Array.from({ length: 4998 }, (_, i): [number, number, number, number] => [
      i / 1000,
      -1,
      (i + 1) / 1000,
      1,
    ])
    expect(gaps(path, boxes)).toEqual([seconds(path.duration - 10, path.duration)])
  })

  it('bounds a fragmented result and never marks the unchecked tail as covered', () => {
    const path = pathOf([start, east, start])
    const boxes = Array.from({ length: 10_000 }, (_, i): [number, number, number, number] => [
      i / 1e7,
      -1,
      (i + 0.5) / 1e7,
      1,
    ])
    const missing = gaps(path, boxes)
    expect(missing.length).toBeLessThanOrEqual(8192)
    expect(missing[0]).toEqual(seconds(0.0005, 0.001))
    expect(missing.at(-1)?.end).toBe(path.duration)
  })
})
