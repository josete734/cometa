import { describe, expect, it } from 'vitest'
import type { LogRow } from '../src/bench/flightlog'
import { compareLog, logWindow } from '../src/bench/log-compare'

describe('log comparison on the recorded clock', () => {
  it('moves the reference later for positive offsets, clipping and interpolating both edges', () => {
    const record = [
      { t: 0, volts: 10 },
      { t: 4, volts: 8 },
    ]
    const reference = [
      { t: 0, volts: 9 },
      { t: 6, volts: 6 },
    ]
    const later = compareLog(record, reference, 'volts', 1)
    expect(later.at(0)).toEqual({ record: 10, reference: undefined, delta: undefined })
    expect(later.at(2)).toEqual({ record: 9, reference: 8.5, delta: 0.5 })
    expect(later.reference.map((p) => [p.t, p.value])).toEqual([
      [1, 9],
      [4, 7.5],
    ])
    expect(later).toMatchObject({ duration: 3, mean: 0.5, peak: { t: 1, value: 0.5 } })
    const earlier = compareLog(record, reference, 'volts', -1)
    expect(earlier.reference.map((p) => [p.t, p.value])).toEqual([
      [0, 8.5],
      [4, 6.5],
    ])
    expect(earlier).toMatchObject({ duration: 4, mean: 1.5 })
    expect(earlier.at(5).delta).toBeUndefined()
  })

  it('weights unequal time intervals, including a reference peak between recorded samples', () => {
    const record = [
      { t: 0, gx: 0 },
      { t: 10, gx: 0 },
    ]
    const reference = [
      { t: 0, gx: 0 },
      { t: 0.2, gx: 100 },
      { t: 1, gx: 0 },
      { t: 10, gx: 0 },
    ]
    const plot = compareLog(record, reference, 'gx', 0)
    expect(plot).toMatchObject({ mean: 5, duration: 10, peak: { t: 0.2, value: 100 } })
    expect(plot.at(0.2).delta).toBe(-100)
  })

  it('integrates across a change of sign instead of averaging the absolute endpoints', () => {
    const record = [
      { t: 1, gy: 2 },
      { t: 5, gy: -6 },
    ]
    const reference = [
      { t: 0, gy: 0 },
      { t: 8, gy: 0 },
    ]
    expect(compareLog(record, reference, 'gy', 0)).toMatchObject({ mean: 2.5, duration: 4 })
  })

  it('breaks both curves independently for missing channels and discontinuities', () => {
    const record = [
      { t: 0, gas: 0 },
      { t: 1, gas: 0 },
      { t: 2, roll: 1 },
      { t: 3, gas: 1 },
      { t: 4, gas: 1 },
      { t: 6, gas: 0.5, gap: true },
      { t: 7, gas: 0.5 },
    ]
    const reference = [
      { t: 0, gas: 0 },
      { t: 3, gas: 0 },
      { t: 3.5, gas: 0, gap: true },
      { t: 7, gas: 0 },
    ]
    const plot = compareLog(record, reference, 'gas', 0)
    expect(plot.record.filter((p) => p.gap).map((p) => p.t)).toEqual([0, 3, 6])
    expect(plot.reference.filter((p) => p.gap).map((p) => p.t)).toEqual([0, 3.5])
    for (const t of [1.01, 2, 2.99, 5]) expect(plot.at(t).record).toBeUndefined()
    expect(plot.at(3.25).reference).toBeUndefined()
    expect(plot.at(3.5).delta).toBe(1)
    expect(plot.at(6).record).toBe(0.5)
    expect(plot).toMatchObject({ duration: 2.5, mean: 0.4, peak: { t: 3, value: 1 } })
    expect(plot.adjacent(4, 1)).toBe(6)
    expect(plot.adjacent(6, -1)).toBe(4)
    expect(plot.adjacent(2, 1)).toBe(3)
    expect(plot.adjacent(2, -1)).toBe(1)
    expect(plot.adjacent(7, 1)).toBe(7)
    expect(plot.adjacent(0, -1)).toBe(0)
  })

  it('never draws the part of a gap that spans the whole window', () => {
    const record = [
      { t: 2, tilt: 5 },
      { t: 3, tilt: 10 },
    ]
    const reference = [
      { t: 0, tilt: 10 },
      { t: 5, tilt: 3, gap: true },
    ]
    expect(compareLog(record, reference, 'tilt', 0)).toMatchObject({
      reference: [],
      duration: 0,
      mean: undefined,
      peak: undefined,
    })
  })

  it('compares isolated common instants without inventing a duration', () => {
    const record = [
      { t: 0, pitch: 0 },
      { t: 0.3, pitch: 0.1 },
    ]
    const reference = [
      { t: 0.2, pitch: 0.5 },
      { t: 1.3, pitch: 0.1 },
    ]
    const plot = compareLog(record, reference, 'pitch', 0.1)
    expect(plot).toMatchObject({ duration: 0, mean: undefined, peak: { t: 0.3, value: 0.4 } })
    expect(plot.at(0.3).delta).toBe(-0.4)
    expect(compareLog(record, reference, 'pitch', 0.2)).toMatchObject({ reference: [], peak: undefined })
  })

  it('keeps controls, rates and attitude separate, and never compares invalid measurements', () => {
    const record = [
      { t: 0, pitch: 0, gy: Number.NaN },
      { t: 1, pitch: 1, gy: Infinity },
    ]
    const reference = [
      { t: 0, tilt: -30, gy: 5 },
      { t: 1, tilt: -45, gy: 10 },
    ]
    for (const key of ['pitch', 'gy', 'tilt', 'yaw', 'volts'] as const) {
      const plot = compareLog(record, reference, key, 0)
      expect(plot.at(0.5).delta).toBeUndefined()
      expect(plot.peak).toBeUndefined()
    }
    expect(compareLog([], [], 'yaw', 0)).toMatchObject({ from: 0, to: 0, record: [], reference: [] })
  })

  it('uses the short arc and breaks the stroke where the angle wraps, in both directions', () => {
    for (const key of ['bank', 'tilt', 'heading'] as const) {
      const record = [
        { t: 0, [key]: 170 },
        { t: 2, [key]: -170 },
      ]
      const reference = [
        { t: 0, [key]: -170 },
        { t: 2, [key]: 170 },
      ]
      const plot = compareLog(record, reference, key, 0)
      expect(plot.at(0).delta).toBe(-20)
      expect(plot.at(1)).toEqual({ record: -180, reference: -180, delta: 0 })
      expect(plot.at(2).delta).toBe(20)
      expect(plot).toMatchObject({ mean: 10, peak: { t: 0, value: 20 } })
      expect(plot.record.map((p) => [p.t, p.value, p.gap])).toEqual([
        [0, 170, true],
        [1, 180, false],
        [1, -180, true],
        [2, -170, false],
      ])
      expect(plot.reference.map((p) => p.value)).toEqual([-170, -180, 180, 170])
    }
  })

  it('breaks the stroke even when the last sample is exactly on the angular seam', () => {
    const record = [
      { t: 0, bank: 76.09 },
      { t: 1, bank: 180 },
    ]
    expect(compareLog(record, [], 'bank', 0).record).toEqual([
      { t: 0, value: 76.09, gap: true },
      { t: 1, value: 180, gap: false },
      { t: 1, value: -180, gap: true },
    ])
  })

  it('detects an interior angular maximum, but never wraps angular rates', () => {
    const record = [
      { t: 0, heading: 150, gz: 150 },
      { t: 3, heading: 210, gz: 210 },
    ]
    const ref = [
      { t: 0, heading: 0, gz: 0 },
      { t: 3, heading: 0, gz: 0 },
    ]
    expect(compareLog(record, ref, 'heading', 0)).toMatchObject({ mean: 165, peak: { t: 1.5, value: 180 } })
    expect(compareLog(record, ref, 'gz', 0)).toMatchObject({ mean: 180, peak: { t: 3, value: 210 } })
  })

  it('bounds drawing even for dense gaps, retaining extrema and full-resolution readings', () => {
    const rows: LogRow[] = Array.from({ length: 18001 }, (_, i) => ({
      t: i / 100,
      gx: i === 751 ? 750 : i === 752 ? -450 : i % 30,
      gap: i % 2 === 0,
    }))
    const ref = rows.map(({ t }) => ({ t, gx: 10 }))
    const plot = compareLog(rows, ref, 'gx', 0, 100)
    expect(plot.record.length).toBeLessThanOrEqual(400)
    expect(plot.reference.length).toBeLessThanOrEqual(400)
    expect(plot.record.map((p) => p.value)).toEqual(expect.arrayContaining([750, -450]))
    expect(plot.record.every((p, i) => p.gap || p.t - (plot.record[i - 1]?.t ?? 0) < 0.011)).toBe(true)
    expect(plot.at(5.03).record).toBe(503 % 30)
    expect(plot.peak).toEqual({ t: 7.51, value: 740 })
    expect(plot.duration).toBeCloseTo(90, 8)
  })
})

describe('visible interval on the absolute log clock', () => {
  it('centres on the cursor without shrinking the interval at either end', () => {
    expect(logWindow(2, 182, 91, 1)).toEqual({ from: 90.5, to: 91.5 })
    expect(logWindow(2, 182, 3, 5)).toEqual({ from: 2, to: 7 })
    expect(logWindow(2, 182, 180, 15)).toEqual({ from: 167, to: 182 })
    expect(logWindow(2, 182, 90, 0)).toEqual({ from: 2, to: 182 })
    expect(logWindow(2, 3, 2, 5)).toEqual({ from: 2, to: 3 })
  })

  it('resolves a 150 ms deviation in a three-minute log and excludes the larger peak outside', () => {
    const rows = Array.from({ length: 18001 }, (_, i) => ({
      t: i / 100,
      gx: i === 11000 ? 120 : i >= 9000 && i < 9015 ? 100 : 0,
    }))
    const reference = [
      { t: 0, gx: 0 },
      { t: 180, gx: 0 },
    ]
    const full = compareLog(rows, reference, 'gx', 0)
    expect(full.peak).toEqual({ t: 110, value: 120 })
    expect(full.mean).toBeCloseTo(0.09)
    const local = compareLog(rows, reference, 'gx', 0, 1, logWindow(0, 180, 90, 1))
    expect(local.peak).toEqual({ t: 90, value: 100 })
    expect(local.mean).toBeCloseTo(15)
    expect(local.duration).toBeCloseTo(1)
    expect(local.record.map((p) => p.value)).toEqual([0, 100, 0])
    expect(local.at(90.145).delta).toBeCloseTo(50)
  })

  it('interpolates both edges between samples after applying the reference offset', () => {
    const rows = [
      { t: 0, gy: -4 },
      { t: 8, gy: 4 },
    ]
    const ref = [
      { t: 0, gy: 0 },
      { t: 4, gy: 0 },
    ]
    const plot = compareLog(rows, ref, 'gy', 2.5, 10, { from: 3.5, to: 4.5 })
    expect(plot).toMatchObject({ duration: 1, mean: 0.25, peak: { t: 3.5, value: 0.5 } })
    expect(plot.record.map((p) => [p.t, p.value])).toEqual([
      [3.5, -0.5],
      [4.5, 0.5],
    ])
    expect(plot.reference.map((p) => [p.t, p.value])).toEqual([
      [3.5, 0],
      [4.5, 0],
    ])
    expect(plot.adjacent(4, -1)).toBe(3.5)
    expect(plot.adjacent(4, 1)).toBe(4.5)
    expect(plot.adjacent(4.5, 1)).toBe(4.5)
  })

  it('respects missing rows, explicit gaps and isolated readings exactly on a boundary', () => {
    const record = [
      { t: 1, gx: 50 },
      { t: 3, gx: 10, gap: true },
      { t: 4, gx: 10 },
      { t: 4.5 },
      { t: 5, gx: 20 },
      { t: 6, gx: 20 },
    ]
    const reference = [
      { t: 2, gx: 0 },
      { t: 7, gx: 0 },
    ]
    const view = (from: number, to: number) => compareLog(record, reference, 'gx', -1, 100, { from, to })
    expect(view(1, 3)).toMatchObject({ duration: 0, mean: undefined, peak: { t: 1, value: 50 } })
    expect(view(1.25, 2.75)).toMatchObject({ record: [], duration: 0, peak: undefined })
    expect(view(4.25, 4.75)).toMatchObject({ record: [], duration: 0, peak: undefined })
    const local = view(2.5, 5.5)
    expect(local.record.map((p) => [p.t, p.gap])).toEqual([
      [3, true],
      [4, false],
      [5, true],
      [5.5, false],
    ])
    expect(local).toMatchObject({ duration: 1.5, peak: { t: 5, value: 20 } })
    expect(local.mean).toBeCloseTo(20 / 1.5)
    expect(local.at(4.9).record).toBeUndefined()
  })

  it('finds an angular peak between two interpolated boundaries in either direction', () => {
    for (const sign of [-1, 1]) {
      const rows = [
        { t: 0, heading: sign * 160 },
        { t: 4, heading: sign * 200 },
      ]
      const ref = [
        { t: 0, heading: 360 },
        { t: 4, heading: 360 },
      ]
      const local = compareLog(rows, ref, 'heading', 0, 20, { from: 1.5, to: 2.5 })
      expect(local.record.map((p) => p.value)).toEqual([175, 180, -180, -175].map((v) => sign * v))
      expect(local).toMatchObject({ duration: 1, mean: 177.5, peak: { t: 2, value: 180 } })
      expect(local.at(2).delta).toBe(-180)
    }
  })
})
