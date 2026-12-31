import { describe, expect, it } from 'vitest'
import type { LogRow } from '../src/bench/flightlog'
import { compareLog } from '../src/bench/log-compare'
import { estimateOffset, exampleLog, exampleSticks } from '../src/bench/log-sync'

// Two sweeps of different frequencies. No repeat within the search window.
const wave = (t: number) => 22 * Math.sin(1.7 * t + 0.15 * t * t) + 16 * Math.cos(4.5 * t - 0.25 * t * t)
const rows = (read: (time: number, index: number) => Partial<LogRow>, seconds = 12, hz = 100) =>
  Array.from({ length: seconds * hz + 1 }, (_, i): LogRow => ({ t: i / hz, ...read(i / hz, i) }))
const gyro = (delay = 0) => rows((t) => ({ gx: wave(t - delay) }))

describe('conservative alignment of like instruments', () => {
  it('uses the chart convention in both directions, including the limits and a nonzero origin', () => {
    const ref = gyro()
    for (const delay of [0, 0.15, -0.13, 1.8, -1.7, 2, -2]) {
      const log = gyro(delay)
      const result = estimateOffset(log, ref, 0)
      expect(result?.offset).toBeCloseTo(delay, 8)
      expect(result?.channel).toBe('gx')
      expect(result?.confidence).toBeGreaterThan(0.999)
      expect(result?.confidence).toBeLessThanOrEqual(1)
      expect(compareLog(log, ref, 'gx', result?.offset ?? 0).mean).toBeCloseTo(0, 8)
    }
    const later = gyro(0.35).map((r) => ({ ...r, t: 12.037 + r.t }))
    expect(estimateOffset(later, ref, 12.037)?.offset).toBeCloseTo(12.387, 8)
    expect(estimateOffset(later, ref, 0)).toBeNull()
    expect(estimateOffset(gyro(2.2), ref, 0)).toBeNull()
  })

  it('handles clock jitter, unequal rates, sensor gain, bias, noise and a gyro spike', () => {
    const log = rows((t, i) => ({
      gx: i === 450 ? 10000 : 0.7 * wave(t - 0.157) + 8 + Math.cos(i * 0.84) * 5,
    }))
    const ref = rows(
      (t, i) => {
        const when = t + 0.002 * Math.sin(i)
        return { t: when, gx: wave(when) }
      },
      12,
      40,
    )
    const result = estimateOffset(log, ref, 0)
    expect(Math.abs((result?.offset ?? 0) - 0.157)).toBeLessThanOrEqual(0.01)
    expect(result?.confidence).toBeGreaterThan(0.99)
  })

  it('unwraps angle increments across north and ignores a different initial heading', () => {
    const log = rows((t) => ({ heading: (wave(t + 0.277) + 370) % 360 }))
    const ref = rows((t) => ({ heading: wave(t) - 120 }), 12, 40)
    expect(estimateOffset(log, ref, 0)).toMatchObject({ channel: 'heading', offset: -0.28 })
    const rotation = rows((t) => ({ heading: (t * 210) % 360 }))
    expect(estimateOffset(rotation, rotation, 0)).toBeNull()
  })

  it('keeps large body rates as rates and excludes interruptions in either series', () => {
    const log = rows((t) => ({ gz: t > 3 && t < 5 ? undefined : 35 * wave(t - 0.28) }))
    const ref = rows((t) => ({ gz: 35 * wave(t), gap: t === 7.5 })).filter(({ t }) => t <= 6 || t >= 7.5)
    expect(estimateOffset(log, ref, 0)).toMatchObject({ channel: 'gz', offset: 0.28 })
  })

  it('rejects short, disconnected, sparse and invalid samples instead of bridging gaps', () => {
    const ref = gyro()
    for (const log of [
      [],
      ref.slice(0, 240),
      ref.map((r, i) => ({ ...r, gap: i % 9 === 0 })),
      ref.map((r, i) => (i % 8 ? r : { t: r.t })),
      ref.filter((_, i) => i % 25 === 0),
      ref.map((r) => ({ t: r.t, gx: NaN })),
    ]) {
      expect(estimateOffset(log, ref, 0)).toBeNull()
      expect(estimateOffset(ref, log, 0)).toBeNull()
    }
    expect(estimateOffset(ref, ref, NaN)).toBeNull()
  })

  it('cannot infer timing from commands, voltage, unrelated axes or different quantities', () => {
    const sticks = rows((t) => ({ roll: wave(t) / 40, gas: 0.3 + wave(t) / 500, volts: 4 + wave(t) / 500 }))
    expect(estimateOffset(sticks, sticks, 0)).toBeNull()
    expect(
      estimateOffset(
        gyro(),
        rows((t) => ({ gy: wave(t), bank: wave(t) })),
        0,
      ),
    ).toBeNull()
  })

  it('declines steady, nearly flat, isolated and ambiguous periodic movement', () => {
    for (const read of [
      () => 5,
      (t: number) => 0.001 * wave(t),
      (t: number) => 30 * t,
      (t: number) => (t === 2 ? 5000 : 0),
      (t: number) => 50 * Math.cos((2 * Math.PI * t) / 0.7),
      (t: number) => 20 * Math.sin(Math.PI * t),
    ]) {
      const log = rows((t) => ({ gy: read(t - 0.16) }))
      const ref = rows((t) => ({ gy: read(t) }))
      expect(estimateOffset(log, ref, 0)).toBeNull()
    }
  })

  it('uses an unambiguous second channel but declines conflicting reliable estimates', () => {
    const trace = (x: number, y: number, periodic: boolean) =>
      rows((t) => ({ gx: periodic ? 40 * Math.sin((t - x) * 9) : wave(t - x), tilt: 0.5 * wave(t - y) }))
    const good = estimateOffset(trace(0.45, -0.32, true), trace(0, 0, true), 0)
    expect(good).toMatchObject({ channel: 'tilt', offset: -0.32 })
    expect(estimateOffset(trace(0.45, -0.32, false), trace(0, 0, false), 0)).toBeNull()
  })

  it('finds a 10 ms step on a full log with six sensors', () => {
    const trace = (delay: number) =>
      rows((t) => {
        const x = wave(t - delay)
        return { gx: x, gy: 2 * x, gz: -3 * x, bank: x, tilt: x, heading: (360 + x) % 360 }
      }, 180)
    const record = trace(-0.19)
    expect(record.length).toBe(18001)
    expect(estimateOffset(record, trace(0), 0)?.offset).toBe(-0.19)
  })
})

describe('synthetic Blackbox exercise', () => {
  it('generates twelve seconds of smooth multi-axis commands around hover and no readings', () => {
    const sticks = exampleSticks()
    expect(sticks).toHaveLength(1201)
    expect(sticks[0]).toEqual({ t: 0, roll: 0, pitch: 0, yaw: 0, gas: 0.2931 })
    expect(sticks.at(-1)).toEqual({ t: 12, roll: 0, pitch: 0, yaw: 0, gas: 0.2931 })
    expect(sticks.every((r, i) => r.t === i / 100 && Object.keys(r).length === 5)).toBe(true)
    expect(sticks.every((r) => Math.abs((r.gas ?? 0) - 0.2931) < 0.01)).toBe(true)
    for (const key of ['roll', 'pitch', 'yaw'] as const) {
      const values = sticks.map((r) => r[key] as number)
      expect(Math.min(...values)).toBeLessThan(-0.15)
      expect(Math.max(...values)).toBeGreaterThan(0.15)
      expect(values.every((v, i) => Math.abs(v - (values[i - 1] ?? 0)) < 0.01)).toBe(true)
    }
  })

  it('delays only actual motion readings, preserves clocks and commands, and recovers 150 ms', () => {
    const sticks = exampleSticks()
    const ref = sticks.map(({ t, roll = 0, pitch = 0, yaw = 0 }) => ({
      t,
      bank: roll * 45,
      tilt: pitch * -45,
      heading: (360 + yaw * 100) % 360,
      gx: roll * 200,
      gy: pitch * 150,
      gz: yaw * -100,
      volts: 4.1 - t / 100,
    }))
    const originals = structuredClone([sticks, ref])
    const log = exampleLog(sticks, ref)
    expect([sticks, ref]).toEqual(originals)
    expect(log).toHaveLength(sticks.length)
    expect(
      log.every(({ t, roll, pitch, yaw, gas, volts, gap }, i) => {
        const s = sticks[i]
        return (
          t === s?.t &&
          roll === s.roll &&
          pitch === s.pitch &&
          yaw === s.yaw &&
          gas === s.gas &&
          volts === ref[i]?.volts &&
          !gap
        )
      }),
    ).toBe(true)
    for (const k of ['bank', 'tilt', 'heading', 'gx', 'gy', 'gz'] as const) {
      expect(log.every((r, i) => r[k] === (i >= 575 && i < 625 ? undefined : ref[i - 15]?.[k]))).toBe(true)
    }
    expect(estimateOffset(log, ref, 0)?.offset).toBe(0.15)
    expect(compareLog(log, ref, 'bank', 0).mean).toBeGreaterThan(1)
    expect(compareLog(log, ref, 'bank', 0.15).mean).toBeCloseTo(0)
    expect(compareLog(log, ref, 'volts', 0).mean).toBe(0)
  })

  it('leaves channels missing outside a short reference and at absent observations', () => {
    const sticks = exampleSticks()
    const ref = [
      { t: 0, bank: 6, volts: 4 },
      { t: 0.02, bank: 7 },
    ]
    const log = exampleLog(sticks, ref)
    expect(log[0]?.volts).toBe(4)
    expect(log.filter((r) => r.bank != null).map((r) => [r.t, r.bank])).toEqual([
      [0.15, 6],
      [0.17, 7],
    ])
    expect(log.some((r) => r.gx != null)).toBe(false)
    expect(exampleLog(sticks, [])).toEqual(sticks)
  })
})
