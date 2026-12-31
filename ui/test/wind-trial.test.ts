import { describe, expect, it } from 'vitest'
import { type Trial, windPlot, windView } from '../src/autopilot/WindTrial'

describe('paired simulator runs', () => {
  it('distinguishes a late pass from a sideways departure, including stops', () => {
    const rows: Trial['profile'] = [
      [0, 0, 5, 5, 0, 0, 0, 0],
      [1, 4, 5, 5, 7, 0, 3, 0],
      [2, 1, 5, 5, 7, 0, 7, 1],
      [3, 2, 5, 5, 7, 5, 9, 5],
    ]
    const plot = windPlot(rows)
    expect(plot.peak).toBe(rows[1])
    expect(rows.map(plot.distance)).toEqual([0, 0, 0, 2])
    expect(plot.farthest).toBe(rows[3])
  })

  it('uses the closest endpoint beyond the track and handles a stationary reference', () => {
    const only: Trial['profile'][0] = [0, 5, 6, 8, 1, 1, 4, 5]
    expect(windPlot([only]).distance(only)).toBe(5)
    const graph = windPlot([only, [1, 5, 6, 7, 0, 0, 3, 4]])
    expect(graph.distance(only)).toBe(5)
  })

  it('scales the graph by observation time, including a partial last frame', () => {
    const graph = windPlot([
      [0, 0, 8, 8, 0, 0, 0, 0],
      [1, 0.5, 7.9, 8.2, 0, 1, 0.5, 1],
      [1.05, 0.3, 8, 8.2, 0, 2, 0.3, 2],
    ])
    expect(graph.points).toBe('0.00,96.00 952.38,4.00 1000.00,40.80')
    expect(graph.at(1.02)).toBe(graph.peak)
    expect(graph.at(1.03)[0]).toBe(1.05)
    expect(graph.at(-1)[0]).toBe(0)
    expect(graph.at(999)[0]).toBe(1.05)
  })

  it('keeps the first peak, including a stop before the second observation', () => {
    const graph = windPlot([
      [0, 0, 8, 8, 0, 0, 0, 0],
      [1, 0.5, 7.9, 8.2, 0, 1, 0.5, 1],
      [2, 0.5, 8, 8.2, 0, 2, 0.5, 2],
    ])
    expect(graph.peak[0]).toBe(1)
    const single = windPlot([[0, 0, 8, 8, 0, 0, 0, 0]])
    expect(single.points).toBe('0.00,96.00')
    expect(single.x(single.peak)).toBe(0)
    expect(single.y(single.peak)).toBe(96)
  })

  it('puts north at the top and keeps scale and distances when the cursor moves', () => {
    const profile: Trial['profile'] = [
      [0, 0, 6, 6, 0, 0, 0, 0],
      [1, 5, 6, 6, 9, 10, 12, 14],
      [2, 1, 6, 6, 10, 30, 11, 30],
    ]
    for (const detail of [false, true]) {
      const { scale, a, b } = windView(profile, windPlot(profile).peak, detail)
      expect(b.x - a.x).toBeCloseTo(scale * 3)
      expect(a.y - b.y).toBeCloseTo(scale * 4)
      expect(windView(profile, profile[0], detail).scale).toBe(scale)
      if (detail) {
        expect((a.x + b.x) / 2).toBeCloseTo(100)
        expect((a.y + b.y) / 2).toBeCloseTo(62)
      }
    }
  })

  it('plots stationary and coincident aircraft without an infinite magnification', () => {
    const row: Trial['profile'][0] = [0, 0, 8, 8, 0, 0, 0, 0]
    for (const detail of [false, true]) {
      const result = windView([row], row, detail)
      expect(Number.isFinite(result.scale)).toBe(true)
      expect(result.a).toEqual(result.b)
      expect(result.tracks).toEqual(['100.00,62.00', '100.00,62.00'])
    }
  })
})
