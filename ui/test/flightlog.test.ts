import { afterEach, describe, expect, it, vi } from 'vitest'
import {
  LOG_BYTES,
  LOG_GAP,
  LOG_HZ,
  LOG_ROWS,
  LOG_SECONDS,
  LOG_SESSIONS,
  LogCollector,
  type LogRow,
} from '../src/bench/flightlog'
import {
  forgetPractice,
  type InstrumentFrame,
  lastPractice,
  PracticeRecorder,
  requestPracticeReview,
  takePracticeReview,
} from '../src/bench/practice-log'

function collect(rows: readonly LogRow[]) {
  const log = new LogCollector()
  for (const row of rows) log.push(row)
  return log
}

describe('bounded, measurement-only log collection', () => {
  it('starts on the first usable observation and never returns headers, names, locations or the source clock', () => {
    const raw = Object.freeze({
      t: 500.125,
      gx: 0,
      volts: 4.1,
      header: 'fixture',
      deviceName: 'fixture',
      path: 'fixture',
      position: { lat: null, lon: null },
      id: 8,
    })
    const log = collect([{ t: NaN, gx: 12 }, { t: 499 }, raw, { ...raw, t: 500.25, gx: 1 }])
    expect(log.finish()).toStrictEqual({
      rows: [
        { t: 0, gx: 0, volts: 4.1 },
        { t: 0.125, gx: 1, volts: 4.1 },
      ],
      skipped: 2,
      truncated: false,
    })
    expect(raw.t).toBe(500.125)
  })

  it('keeps the actual last observation and carries losses between downsampled readings forward once', () => {
    const log = collect([
      { t: 0, gy: 0 },
      { t: 0.003, gy: 3, gap: true },
      { t: 0.006, gy: 6 },
      { t: 0.01, gy: 10 },
      { t: 0.016, gy: NaN },
      { t: 0.019, gy: 19 },
      { t: 0.02, gy: 20 },
      { t: 0.024, gz: 24 },
    ])
    const expected = {
      rows: [
        { t: 0, gy: 0 },
        { t: 0.01, gy: 10, gap: true },
        { t: 0.02, gy: 20, gap: true },
        { t: 0.024, gz: 24 },
      ],
      skipped: 1,
      truncated: false,
    }
    expect(log.finish()).toStrictEqual(expected)
    expect(log.finish()).toStrictEqual(expected)
  })

  it('carries a missing command between retained readings into the next interval', () => {
    const row = { t: 0, gas: 0.3, roll: 0, pitch: 0, yaw: 0, gx: 2 }
    const log = collect([row, { ...row, t: 0.001, gas: undefined }, { ...row, t: 0.01 }, { ...row, t: 0.02 }])
    expect(log.finish()?.rows.map((r) => r.gap)).toEqual([undefined, true, undefined])
  })

  it('never interpolates a bad clock and adds decoder losses to its own', () => {
    const log = collect([
      { t: 0, roll: 0 },
      { t: LOG_GAP, roll: 0.1 },
      { t: 0.4001, roll: 0.2 },
      { t: 0.4001, roll: 1 },
      { t: 0.3, roll: 1 },
      { t: Infinity, roll: 1 },
      { t: 0.42, roll: 0.3 },
      { t: 0.44, roll: 0.4 },
    ])
    expect(log.finish(4, true)).toStrictEqual({
      rows: [
        { t: 0, roll: 0 },
        { t: 0.2, roll: 0.1 },
        { t: 0.4001, roll: 0.2, gap: true },
        { t: 0.42, roll: 0.3, gap: true },
        { t: 0.44, roll: 0.4 },
      ],
      skipped: 7,
      truncated: true,
    })
  })

  it('counts each clipped stick, including overshoot between retained samples and exact 5% margins', () => {
    const log = collect([
      { t: 0, roll: 1.008, pitch: -1.05, yaw: 1.05, gas: -0.015 },
      { t: 0.003, gas: 1.05, pitch: 1.001 },
      { t: 0.01, yaw: -1.05, gas: 1.007 },
      { t: 0.02, roll: 1, pitch: -1, gas: -0.05, yaw: 0 },
      { t: 0.03, roll: 1.0501, pitch: -1.0501, gas: -0.0501, yaw: 2, volts: 4 },
    ])
    expect(log.finish()).toStrictEqual({
      rows: [
        { t: 0, roll: 1, pitch: -1, yaw: 1, gas: 0 },
        { t: 0.01, yaw: -1, gas: 1 },
        { t: 0.02, roll: 1, pitch: -1, gas: 0, yaw: 0 },
        { t: 0.03, volts: 4 },
      ],
      clipped: 9,
      partial: 1,
      skipped: 0,
      truncated: false,
    })
  })

  it('drops invalid readings independently and never clips a sensor or invents a channel', () => {
    const edges = { bank: -360, tilt: 360, heading: 360, volts: 120, gx: -10000, gy: 10000, gz: 0 }
    const log = collect([
      { t: 0, ...edges },
      { t: 0.01, gas: 1.051, volts: -0.001, tilt: 360.001, gy: Infinity },
      { t: 0.02, gx: 10000.001, volts: 120.001, bank: -360.01, heading: NaN, gas: 0 },
    ])
    expect(log.finish()).toStrictEqual({
      rows: [
        { t: 0, ...edges },
        { t: 0.02, gas: 0, gap: true },
      ],
      skipped: 1,
      partial: 1,
      truncated: false,
    })
    expect(collect([]).finish()).toBeUndefined()
    expect(collect([{ t: 2, bank: 0 }, { t: 3 }]).finish()).toBeUndefined()
  })

  it('reports a row with out-of-range readings once even if two channels are lost before sampling', () => {
    const log = collect([
      { t: 0, gas: 0.1 },
      { t: 0.001, roll: 1.07, gx: 20000, gas: 0.1 },
      { t: 0.01, roll: 1.04, gas: 0.2 },
      { t: 0.02, roll: -1.07, gas: 0.2 },
    ]).finish()
    expect(log).toMatchObject({ partial: 2, skipped: 0, clipped: 1 })
    expect(log?.rows.at(-1)).toEqual({ t: 0.02, gas: 0.2 })
  })

  it('accepts the complete 180 s at 100 Hz and stops retaining data at the first excess row', () => {
    expect([LOG_BYTES, LOG_SESSIONS, LOG_SECONDS, LOG_HZ, LOG_ROWS]).toEqual([
      256 * 1024 * 1024,
      8,
      180,
      100,
      18001,
    ])
    const log = new LogCollector()
    for (let i = 0; i < LOG_ROWS; i++) log.push({ t: i / LOG_HZ, roll: 0 })
    expect(log.finish()?.truncated).toBe(false)
    log.push({ t: 180.01, roll: 1 })
    expect(log.full).toBe(true)
    log.push({ t: 180.02, roll: 1.02 })
    const result = log.finish()
    expect(result?.rows).toHaveLength(18001)
    expect(result?.rows.at(-1)).toEqual({ t: 180, roll: 0 })
    expect(result?.truncated).toBe(true)
    expect(result?.limited).toBe(true)
    expect(result?.clipped).toBeUndefined()
  })

  it('caps elapsed time independently of density and retains the true final sample before truncation', () => {
    const log = collect([
      { t: 20, gas: 0.4 },
      { t: 20.005, gas: 0.5 },
      { t: 200.01, gas: 0.9 },
    ])
    const result = log.finish()
    expect(result?.truncated).toBe(true)
    expect(result?.rows).toHaveLength(2)
    expect(result?.rows[1]?.t).toBeCloseTo(0.005)
    expect(result?.rows[1]?.gas).toBe(0.5)
  })
})

const frame = (t: number, rc: InstrumentFrame['rc'] = [0, 0.3, 0, 0]): InstrumentFrame => ({
  t,
  rc,
  gas: rc[1],
  throttle: 0.2,
  east: 3,
  north: 4,
  up: 20,
  yaw: 6,
  pitch: -2,
  roll: 4 + t,
  gx: 12,
  gy: 7,
  gz: -2,
  voltage: 4.1,
  steady: 4.1,
  soc: 90,
  speed: 5,
  climb: 0,
  ended: false,
})

describe('last simulated rehearsal', () => {
  afterEach(() => {
    forgetPractice()
    vi.unstubAllGlobals()
  })

  it('associates post-curve commands with interval starts and retains the last demand at closure', () => {
    const persist = vi.fn()
    vi.stubGlobal('localStorage', { setItem: persist })
    vi.stubGlobal('sessionStorage', { setItem: persist })
    vi.stubGlobal('indexedDB', { open: persist })
    vi.stubGlobal('fetch', persist)
    const initial = { ...frame(0), file: 'fixture', origin: 'fixture' }
    const recorder = new PracticeRecorder(initial)
    const first = frame(0.125, [0.102, 0.31, 0.204, -0.306])
    recorder.add(first)
    first.rc.fill(0)
    recorder.add(frame(0.25, [-0.5, 0.36, 0.4, 0.55]))
    expect(lastPractice()).toBeUndefined()
    recorder.finish(true)
    const sensors = { tilt: -2, heading: 6, volts: 4.1, gx: 12, gy: 7, gz: -2 }
    const final = { yaw: -0.5, roll: 0.4, pitch: 0.55, gas: 0.36 }
    expect(lastPractice()).toStrictEqual({
      rows: [
        { ...sensors, t: 0, bank: 4, yaw: 0.102, roll: 0.204, pitch: -0.306, gas: 0.31 },
        { ...sensors, t: 0.125, bank: 4.125, ...final },
        { ...sensors, t: 0.25, bank: 4.25, ...final },
      ],
      angle: true,
      skipped: 0,
      truncated: false,
    })
    forgetPractice()
    expect(lastPractice()).toBeUndefined()
    expect(persist).not.toHaveBeenCalled()
  })

  it('only opens a review once and only for the run that requested it', () => {
    const save = () => {
      const recorder = new PracticeRecorder(frame(0))
      recorder.add(frame(0.25))
      recorder.finish(false)
    }
    forgetPractice()
    requestPracticeReview(0)
    expect(takePracticeReview(1)).toBe(false)
    save()
    const cancelOlder = requestPracticeReview(0)
    requestPracticeReview(1)
    cancelOlder()
    expect(takePracticeReview(2)).toBe(true)
    expect(takePracticeReview(3)).toBe(false)
    requestPracticeReview(0)()
    expect(takePracticeReview(1)).toBe(false)
    requestPracticeReview(0)
    expect(takePracticeReview(5000)).toBe(false)
    requestPracticeReview(0)
    save()
    expect(takePracticeReview(1)).toBe(false)
    requestPracticeReview(0)
    forgetPractice()
    expect(takePracticeReview(1)).toBe(false)
  })

  it('keeps only the latest useful run and ignores previews and accidental taps', () => {
    const rehearse = (duration: number, angle: boolean) => {
      const recorder = new PracticeRecorder(frame(0))
      for (let i = 1; i <= 4; i++) recorder.add(frame((i * duration) / 4))
      recorder.finish(angle)
    }
    rehearse(0.25, false)
    const saved = lastPractice()
    expect(saved?.angle).toBe(false)
    new PracticeRecorder(frame(0)).finish(true)
    rehearse(0.249, true)
    expect(lastPractice()).toBe(saved)
    rehearse(0.4, true)
    expect(lastPractice()).not.toBe(saved)
    expect(lastPractice()?.angle).toBe(true)
    expect(lastPractice()?.rows.at(-1)?.t).toBe(0.4)
  })
})
