import { expect, it } from 'vitest'
import { type Branch, type Hover, hoverGauge, hoverPlot } from '../src/cockpit/hover'

const centre: Hover = {
  bias: [0, 0],
  rewind: 0,
  canCompare: false,
  offset: [0, 0],
  velocity: [0, 0],
  heightError: 0,
  running: false,
  landed: false,
  best: 0,
  streak: 0,
  gas: 30,
  rpm: [20000, 20000, 20000, 20000],
}

it('keeps the aircraft centred on the pad and moves the height marker up for excess height', () => {
  expect(hoverGauge(centre)).toMatchObject({ x: 40, y: 40, endX: 40, endY: 40, height: 40, progress: 0 })
  expect(hoverGauge({ ...centre, offset: [0.3, 0.4], heightError: 0.25 })).toMatchObject({
    x: 52,
    y: 24,
    distance: 0.5,
    height: 28,
  })
  expect(hoverGauge({ ...centre, velocity: [-0.5, 0.25], heightError: -0.25 })).toMatchObject({
    endX: 28,
    endY: 34,
    height: 52,
  })
})

it('preserves direction at the rim and keeps best time distinct from current time', () => {
  for (const sign of [-1, 1]) {
    const p = hoverGauge({
      ...centre,
      offset: [30 * sign, 40 * sign],
      velocity: [8 * sign, 10 * sign],
      best: 5,
      streak: 1,
    })
    expect(p.distance).toBe(50)
    expect(p.x).toBeCloseTo(40 + 18 * sign)
    expect(p.y).toBeCloseTo(40 - 24 * sign)
    expect(Math.hypot(p.endX - 40, p.endY - 40)).toBeCloseTo(37)
    expect(p.progress).toBe(0.2)
    expect(p.complete).toBe(true)
  }
  expect(hoverGauge({ ...centre, best: 4.9, streak: 4.9 }).complete).toBe(false)
})

it('projects vertical speed on the same horizon without moving the actual height or score', () => {
  expect(hoverGauge(centre).heightLead).toBeNull()
  for (const sign of [-1, 1]) {
    const sample = { ...centre, heightError: 0.15 * sign, streak: 2 }
    const g = hoverGauge(sample, -sign * 0.25)
    expect(g.heightLead).toBeCloseTo(40)
    expect(g.height).toBeCloseTo(40 - sign * 7.2)
    expect(g.progress).toBe(0.4)
    expect(hoverGauge(sample, sign * 9).heightLead).toBe(40 - sign * 34)
  }
})

it('shares a height scale across gas trials and stops at first contact', () => {
  const branches: Branch[] = [
    {
      path: [
        [0, -1, 0, 20, 1],
        [10, -1.1, -1, 19, 1],
        [12, -1.25, 0, 18, 1],
      ],
      stopped: true,
      touchdown: true,
    },
    {
      path: [
        [0, -1, 0, 20, 1],
        [10, -1, 0, 20, 1],
        [100, -0.5, 1, 20, 2],
      ],
      stopped: false,
      arrest: [47, -0.07],
    },
  ]
  const chart = hoverPlot(branches, 100)
  expect(chart.range).toBe(0.5)
  expect(chart.lines[0]).toMatchObject({ touchdown: true, arrest: null })
  expect(chart.lines[1]?.arrest).toEqual([47, -0.07])
  expect(hoverPlot(branches, 40).lines[1]?.arrest).toBeNull()
  expect(chart.lines[0]).toMatchObject({ ended: true, x: 72, y: 105, delta: -0.25 })
  expect(chart.lines[1]).toMatchObject({ ended: false, x: 600, y: 6, delta: 0.5 })
  expect(hoverPlot(branches, 10).lines[0]).toMatchObject({ ended: false, x: 60 })
  expect(hoverPlot([{ path: [[0, 0, 0, 0, 0]], stopped: false }], 0).range).toBe(0.1)
})

it('compares signed drift from the same paused position and preserves the height cost', () => {
  const starts = [0, -0.75, -0.12, 0, 0.75] as [number, number, number, number, number]
  const branches: Branch[] = [-0.1, 0, 0.15].map((delta) => ({
    path: [starts, [10, -0.75 + delta, delta, -0.03, 0.7]],
    stopped: false,
  }))
  const chart = hoverPlot(branches, 10)
  expect(chart.range).toBe(0.2)
  expect(chart.lines[0]?.y).toBeGreaterThan(72)
  expect(chart.lines[1]?.y).toBe(72)
  expect(chart.lines[2]?.y).toBeLessThan(72)
  expect(chart.lines[2]?.sample[3]).toBe(-0.03)
  expect(hoverPlot(branches, 0).lines.every((line) => line.delta === 0)).toBe(true)
})
