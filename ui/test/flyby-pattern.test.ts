import { describe, expect, it } from 'vitest'
import type { Place } from '../src/map/MapView'
import { gaps, tracePath } from '../src/maps/flyby-path'
import { type Pattern, pattern } from '../src/maps/flyby-pattern'

const RAD = Math.PI / 180
const METRES = 6_371_008.8 * RAD
const delta = (a: number, b: number) => ((b - a + 540) % 360) - 180

function local(centre: Place, at: Place, bearing = 0): Place {
  const east = delta(centre[0], at[0]) * METRES * Math.cos(centre[1] * RAD)
  const north = (at[1] - centre[1]) * METRES
  const cos = Math.cos(bearing * RAD)
  const sin = Math.sin(bearing * RAD)
  return [east * cos - north * sin, north * cos + east * sin]
}

function track(...args: Parameters<typeof pattern>) {
  const result = pattern(...args)
  if (!result) throw new Error('Expected a local camera track')
  return result
}

describe('local camera patterns', () => {
  it.each([20, 40, 80])('circles clockwise at %i m with the reference in view', (radius) => {
    const centre: Place = [0, 60]
    const { path, line, pitch } = track('orbit', centre, -35, 6, radius, false)
    expect(line).toHaveLength(97)
    expect(line[0]).toEqual(line.at(-1))
    expect(path.sample(0).bearing).toBe(325)
    expect(path.sample(path.duration).bearing).toBe(325)
    expect(pitch).toBeCloseTo(Math.min(85, Math.atan(radius / 6) / RAD))
    expect(Math.abs(path.distance - 2 * Math.PI * radius)).toBeLessThan(0.1)
    let turn = 0
    let last = 325
    for (let i = 0; i <= 100; i++) {
      const { at, bearing } = path.sample((path.duration * i) / 100)
      const [x, y] = local(centre, at)
      expect(Math.abs(Math.hypot(x, y) - radius)).toBeLessThan(0.05)
      expect(Math.abs(delta(Math.atan2(-x, -y) / RAD, bearing))).toBeLessThan(0.001)
      turn += delta(last, bearing)
      last = bearing
    }
    expect(turn).toBeCloseTo(360)
  })

  it('joins five parallel full-length passes with four tangent semicircles', () => {
    const centre: Place = [0, 0]
    const { path, line, pitch } = track('sweep', centre, 137, 180, 40, false)
    expect(pitch).toBe(0)
    expect(Math.abs(path.distance - 40 * (10 + Math.PI))).toBeLessThan(0.1)
    const points = line.map((at) => local(centre, at, 137))
    const lanes: number[] = []
    for (const [i, [x, y]] of points.entries()) {
      const prev = points[i - 1]
      if (!prev || Math.abs(y - prev[1]) < 40) continue
      expect(x).toBeCloseTo(prev[0])
      expect(y - prev[1]).toBeCloseTo(lanes.length % 2 ? -80 : 80)
      lanes.push(Math.round(x))
    }
    expect(lanes).toEqual([-40, -20, 0, 20, 40])
    expect(Math.max(...points.map(([, y]) => Math.abs(y)))).toBeCloseTo(50)
    const edge = 40.1 / METRES
    expect(gaps(path, [[-1, -1, 1, 1]])).toEqual([])
    const north = track('sweep', centre, 0, 35, 40, false)
    expect(gaps(north.path, [[-edge, -edge, edge, edge]])).toHaveLength(4)
  })

  it.each(['orbit', 'sweep'] as const)('reverses the entire %s without changing its clock', (kind) => {
    const forward = track(kind, [0, 30], 348, 60, 40, false)
    const back = track(kind, [0, 30], 348, 60, 40, true)
    expect(back.line).toEqual([...forward.line].reverse())
    expect(back.path.duration).toBeCloseTo(forward.path.duration, 9)
    for (let i = 0; i <= 50; i++) {
      const a = forward.path.sample((forward.path.duration * i) / 50)
      const b = back.path.sample((back.path.duration * (50 - i)) / 50)
      expect(a.at[0]).toBeCloseTo(b.at[0], 10)
      expect(a.at[1]).toBeCloseTo(b.at[1], 10)
      expect(Math.abs(delta(a.bearing, b.bearing))).toBeCloseTo(kind === 'orbit' ? 0 : 180, 8)
    }
  })

  it.each(['orbit', 'sweep'] as const)('keeps constant speed, height and smooth yaw on the %s', (kind) => {
    const { path, line } = track(kind, [0, 0], -12, 35, 20, true)
    const speed = path.distance / path.duration
    expect(path.arrivals).toHaveLength(line.length)
    let last = path.sample(0)
    let start = 0
    for (const [i, end] of path.arrivals.entries()) {
      if (!i) continue
      const next = path.sample(end)
      const mid = path.sample((start + end) / 2)
      expect(next.at).toEqual(line[i])
      expect(mid).toMatchObject({ height: 35, waiting: false, photo: false, index: i })
      expect(mid.metres).toBeCloseTo((speed * (start + end)) / 2, 8)
      const turn = delta(last.bearing, next.bearing)
      expect(Math.abs(turn) / (end - start)).toBeLessThan(30)
      expect(delta(last.bearing, mid.bearing)).toBeCloseTo(turn / 2, 8)
      last = next
      start = end
    }
  })

  it.each(['orbit', 'sweep'] as const)('uses only meaningful %s stops for local practice', (kind) => {
    for (const radius of [20, 40, 80]) {
      for (const reverse of [false, true]) {
        const { practice, line } = track(kind, [0, 60], 137, 25, radius, reverse)
        if (!practice) throw new Error('Missing local course')
        expect(practice.start.at).toEqual(line[0])
        expect(practice.start.height).toBe(25)
        const indices = kind === 'orbit' ? [24, 48, 72, 96] : [1, 25, 26, 50, 51, 75, 76, 100, 101]
        expect(practice.gates).toEqual(indices.map((index) => ({ index, at: line[index], height: 25 })))
        const first = practice.gates[0]
        if (!first) throw new Error('Missing first stop')
        const [right, ahead] = local(practice.start.at, first.at, practice.start.bearing)
        expect(Math.abs(right)).toBeLessThan(0.01)
        expect(ahead).toBeCloseTo(radius * (kind === 'orbit' ? Math.SQRT2 : 2), 1)
      }
    }
  })

  it.each(['orbit', 'sweep'] as const)('keeps private %s stops for tracing and wrapped coverage', (kind) => {
    for (const sign of [-1, 1]) {
      const { path, line, practice } = track(kind, [sign * 179.9999, sign * 84.998], 45, 80, 80, false)
      expect(practice).toBeNull()
      expect(line.some(([x]) => x < 0)).toBe(true)
      expect(line.some(([x]) => x > 0)).toBe(true)
      expect(line.every(([x, y]) => Math.abs(x) <= 180 && Math.abs(y) <= 85)).toBe(true)
      expect(gaps(path, [[179.98, -85, -179.98, 85]])).toEqual([])
      const start = path.arrivals[1] as number
      const end = path.arrivals[2] as number
      const middle = path.sample((start + end) / 2)
      path.arrivals[1] = -1
      line[1] = [0, 0]
      const result = tracePath(path, 0, path.duration, (a) => (a === start ? { fraction: 0.5 } : null))
      expect(result.at).toBeCloseTo((start + end) / 2, 10)
      expect(path.sample((start + end) / 2)).toEqual(middle)
    }
  })

  it.each(['orbit', 'sweep'] as const)('keeps street height in the %s and its practice gates', (kind) => {
    const { path, practice } = track(kind, [0, 0], 0, 2, 20, false)
    expect(path.sample(path.duration / 2).height).toBe(2)
    expect(practice?.start.height).toBe(2)
    expect(practice?.gates.every((g) => g.height === 2)).toBe(true)
  })

  it('rejects invalid parameters and geometry beyond the local camera limits', () => {
    for (const centre of [[181, 0], [0, 85], [0, -85], [0, 90], [NaN, 0], [0, Infinity], []] as Place[])
      expect(pattern('orbit', centre, 0, 35, 20, false)).toBeNull()
    for (const height of [1.9, 180.1, NaN, Infinity])
      expect(pattern('sweep', [0, 0], 0, height, 20, false)).toBeNull()
    for (const radius of [-20, 0, 30, 81, NaN, Infinity])
      expect(pattern('orbit', [0, 0], 0, 35, radius, false)).toBeNull()
    expect(pattern('other' as Pattern, [0, 0], 0, 35, 20, false)).toBeNull()
    expect(pattern('orbit', [0, 0], NaN, 35, 20, false)).toBeNull()
    expect(pattern('sweep', [0, 0], Infinity, 35, 20, false)).toBeNull()
  })
})
