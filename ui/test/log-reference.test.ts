import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { decodeCsv } from '../src/bench/blackbox-csv'
import { LOG_GAP, LOG_ROWS, type LogRow } from '../src/bench/flightlog'
import { compareLog } from '../src/bench/log-compare'
import { controlGaps, nextSegment, replayLog } from '../src/bench/log-reference'

type Request = { op: string; run?: number; seq?: number; steps?: [number, number, number, number, number][] }
const bridge = vi.hoisted(() => vi.fn<(name: string, args: Request) => Promise<unknown>>())
vi.mock('../src/bridge/client', () => ({ call: bridge }))

const row = (t: number, patch: Partial<LogRow> = {}): LogRow => ({
  t,
  yaw: -0.5,
  gas: 0.293,
  roll: 0.1,
  pitch: 0.6,
  ...patch,
})
const record = (count: number, hz = 100) => Array.from({ length: count }, (_, i) => row(i / hz))
const frame = (t: number) => [t, 10, -5, 20, 4.12, Math.min(100 * t, 500), -5, 17]
const start = { run: 42, seq: 0, frame: frame(0) }
const requests = () => bridge.mock.calls.map(([, args]) => args)
const advances = () => requests().filter(({ op }) => op === 'advance')
const run = (log: readonly LogRow[], from = 0) =>
  replayLog(log, from, true, new AbortController().signal, vi.fn())

beforeEach(() => {
  let t = 0
  bridge.mockReset().mockImplementation(async (_, { op, seq, steps }) => {
    if (op === 'start') return start
    if (op === 'close') return null
    if (op !== 'advance' || !steps) throw new Error('Unexpected request')
    const rows = steps.map(([dt]) => {
      t += dt
      return frame(t)
    })
    return { run: 42, seq, ended: false, rows }
  })
})

afterEach(() => {
  for (const [command] of bridge.mock.calls) expect(command).toBe('blackbox.reference')
})

describe('control interruptions before replay', () => {
  it('ignores missing ends, logs without complete commands and gaps in sensors alone', () => {
    expect(controlGaps([])).toEqual([])
    expect(
      controlGaps([
        { t: 1, gx: 2 },
        { t: 2, volts: 4, gap: true },
      ]),
    ).toEqual([])
    expect(controlGaps([{ t: 1 }, row(2, { gap: true }), { t: 3 }])).toEqual([])
    expect(controlGaps([row(10, { gx: 1 }), row(10.01), row(10.02, { gx: 2 })])).toEqual([])
    expect(bridge).not.toHaveBeenCalled()
  })

  it('keeps the original clock and separates cuts that share one complete observation', () => {
    const log = [
      { t: 20 },
      row(21, { gap: true }),
      row(21.01, { gap: true }),
      row(21.02, { gas: undefined }),
      row(21.03, { roll: undefined }),
      row(21.04, { gap: true }),
      row(21.05, { gap: true }),
      row(22),
      { t: 23, gap: true },
    ]
    expect(controlGaps(log)).toEqual([
      { from: 21, to: 21.01, brief: true },
      { from: 21.01, to: 21.04, brief: false },
      { from: 21.04, to: 21.05, brief: true },
      { from: 21.05, to: 22, brief: false },
    ])
    expect(bridge).not.toHaveBeenCalled()
  })

  it.each([
    [LOG_GAP, false, undefined],
    [LOG_GAP, true, true],
    [LOG_GAP + 5e-9, true, true],
    [LOG_GAP + 1e-7, true, false],
    [LOG_GAP + 1e-7, false, false],
  ] as const)('matches the replay tolerance at %s s with gap=%s', async (dt, gap, brief) => {
    const from = 7
    const to = from + dt
    const log = [row(from), row(to, { gap })]
    expect(controlGaps(log)).toEqual(brief == null ? [] : [{ from, to, brief }])
    expect(controlGaps(log).some((gap) => gap.brief)).toBe(brief === true)
    const ref = await replayLog(log, from, true, new AbortController().signal, vi.fn(), {
      holdBriefGaps: true,
    })
    expect(ref.end).toBe(brief === false ? 'gap' : 'complete')
  })

  it('cannot hold across even one retained row with a missing or invalid command', async () => {
    for (const patch of [{ roll: undefined }, { pitch: NaN }, { gas: -0.1 }, { yaw: 1.01 }]) {
      const log = [row(0), row(0.01, patch), row(0.02)]
      expect(controlGaps(log)).toEqual([{ from: 0, to: 0.02, brief: false }])
      const ref = await replayLog(log, 0, true, new AbortController().signal, vi.fn(), {
        holdBriefGaps: true,
      })
      expect(ref.end).toBe('missing')
    }
    expect(bridge).not.toHaveBeenCalled()
  })

  it('never offers an invalid, duplicate or backwards timestamp as a jump target', () => {
    const log = [row(1), row(NaN), row(1), row(0.5), row(1.05), row(Infinity)]
    expect(controlGaps(log)).toEqual([{ from: 1, to: 1.05, brief: false }])
  })
})

describe('log reference', () => {
  it('uses the first observation from the cursor, holds each command forward and returns only instruments', async () => {
    const csv = [
      'H Firmware revision:Betaflight 4.5.3',
      'H blackbox_high_resolution:0',
      'time (us),rcCommand[0],rcCommand[1],rcCommand[2],rcCommand[3],roll,pitch,heading,gyroADC[0],vbatLatest (V)',
      '0,0,0,0,1000,0,0,0,2,12',
      '125000,50,300,250,1293,10,5,20,0,12',
      '250000,-250,0,-500,1600,11,6,40,12.5,11',
      '312500,0,0,0,2000,12,7,80,18.75,10',
    ].join('\n')
    const log = decodeCsv(new TextEncoder().encode(csv))[0]?.rows ?? []
    const ref = await replayLog(log, 0.1, false, new AbortController().signal, vi.fn())
    expect(ref).toMatchObject({ start: 0.125, end: 'complete', level: false })
    expect(requests()).toEqual([
      { op: 'start', angle: false, roll: 10, pitch: -5, yaw: 20 },
      {
        op: 'advance',
        run: 42,
        seq: 1,
        steps: [
          [0.0625, -0.5, 0.293, 0.1, 0.6],
          [0.0625, -0.5, 0.293, 0.1, 0.6],
          [0.0625, 1, 0.6, -0.5, 0],
        ],
      },
      { op: 'close', run: 42 },
    ])
    expect(ref.rows.map((r) => r.t)).toEqual([0, 0.125, 0.1875])
    expect(ref.rows[1]).toEqual({
      t: 0.125,
      bank: 10,
      tilt: -5,
      heading: 20,
      volts: 4.12,
      gx: 12.5,
      gy: -5,
      gz: 17,
    })
    const plot = compareLog(log, ref.rows, 'gx', ref.start)
    expect(plot).toMatchObject({ duration: 0.1875, mean: 0 })
    expect(plot.at(0.25).delta).toBe(0)
    expect(plot.at(0.1).reference).toBeUndefined()
  })

  it('marks a level assumption when either attitude angle is unavailable, retaining heading', async () => {
    const ref = await run([row(0), row(0.1, { gap: true, bank: 25, heading: 200 }), row(0.15)], 0.1)
    expect(ref).toMatchObject({ level: true, start: 0.1, end: 'complete' })
    expect(requests()[0]).toEqual({ op: 'start', angle: true, roll: 0, pitch: 0, yaw: 200 })
  })

  it.each([
    [350, 300, 30, -10, -60, 30],
    [20, 120, 45, -160, 60, -135],
  ])(
    'retains the physical attitude of a log with wrapped angles',
    async (bank, tilt, heading, roll, pitch, yaw) => {
      const ref = await run([row(0, { bank, tilt, heading }), row(0.1)])
      expect(ref.level).toBe(false)
      expect(requests()[0]).toEqual({ op: 'start', angle: true, roll, pitch, yaw })
    },
  )

  it('never sends a start without a first interval and four valid channels', async () => {
    for (const rows of [[], [row(0)], record(10)]) {
      expect(await run(rows, 1)).toMatchObject({ rows: [], end: 'short' })
    }
    for (const patch of [{ roll: undefined }, { pitch: NaN }, { gas: -0.1 }, { yaw: 1.01 }]) {
      expect(await run([row(0, patch), row(0.1), row(0.2)])).toMatchObject({ rows: [], end: 'missing' })
    }
    expect(await run([row(0), row(0.21)])).toMatchObject({ rows: [], end: 'gap' })
    expect(bridge).not.toHaveBeenCalled()
  })

  it.each([
    [row(0.06, { gap: true }), 'gap'],
    [row(0.251), 'gap'],
    [row(0.05), 'gap'],
    [row(0.04), 'gap'],
    [row(0.06, { pitch: undefined }), 'missing'],
  ] as const)('ends before a discontinuity at %o', async (broken, end) => {
    const ref = await run([row(0), row(0.05), broken, row(0.26)])
    expect(ref.end).toBe(end)
    expect(ref.rows.map((r) => r.t)).toEqual([0, 0.05])
    expect(advances()[0]?.steps).toHaveLength(1)
    expect(requests().at(-1)).toEqual({ op: 'close', run: 42 })
  })

  it('only holds complete inputs on request and keeps the break out of the metrics', async () => {
    const log = [
      row(0, { gx: 0 }),
      row(0.05, { gx: 5, yaw: 0.1 }),
      row(0.25, { gx: 25, yaw: 0.8, gap: true }),
      row(0.3, { gx: 30 }),
    ]
    expect(controlGaps(log).some((gap) => gap.brief)).toBe(true)
    const ref = await replayLog(log, 0, true, new AbortController().signal, vi.fn(), { holdBriefGaps: true })
    expect(ref.end).toBe('complete')
    expect(advances()[0]?.steps?.map((s) => s[1])).toEqual([-0.5, 0.1, 0.1, 0.8])
    expect(ref.rows.map((r) => r.gap)).toEqual([undefined, undefined, true, undefined])
    const plot = compareLog(log, ref.rows, 'gx', ref.start)
    expect(plot.duration).toBeCloseTo(0.1)
    expect(plot.at(0.2).reference).toBeUndefined()
    expect(plot.mean).toBeCloseTo(0)
    expect(log[2]).toEqual(row(0.25, { gx: 25, yaw: 0.8, gap: true }))
  })

  it.each([
    [row(0.20001, { gap: true }), 'gap'],
    [row(0.1, { gap: true, gas: undefined }), 'missing'],
    [row(0, { gap: true }), 'gap'],
    [row(-0.02, { gap: true }), 'gap'],
    [row(Infinity, { gap: true }), 'gap'],
  ] as const)('never holds across a long, invalid or incomplete interval at %o', async (b, end) => {
    const log = [row(0), b]
    expect(controlGaps(log).some((gap) => gap.brief)).toBe(false)
    const ref = await replayLog(log, 0, true, new AbortController().signal, vi.fn(), { holdBriefGaps: true })
    expect(ref).toMatchObject({ rows: [], end })
    expect(bridge).not.toHaveBeenCalled()
  })

  it('can jump to a later usable pair without joining recordings across a break', () => {
    const log = [
      row(0),
      row(0.1),
      row(0.5),
      row(0.6, { pitch: undefined }),
      row(0.7),
      row(0.82, { gap: true }),
      row(0.91),
    ]
    expect(nextSegment(log, 0.1, false)).toBe(0.82)
    expect(nextSegment(log, 0.1, true)).toBe(0.7)
    expect(nextSegment(log, 0.82, false)).toBeUndefined()
  })

  it.each([
    [100, LOG_ROWS],
    [5, 901],
    [60, 1201],
  ])('bounds every packet at %i Hz, preserving every sample', async (hz, count) => {
    const log = record(count, hz)
    const progress: number[] = []
    const ref = await replayLog(log, 0, true, new AbortController().signal, (value) => progress.push(value))
    expect(ref.end).toBe('complete')
    expect(ref.rows.map((r) => r.t)).toEqual(log.map((r) => r.t))
    expect(progress.at(-1)).toBe(1)
    expect(progress.every((n, i) => n > (progress[i - 1] ?? 0) && n <= 1)).toBe(true)
    let total = 0
    for (const [i, request] of advances().entries()) {
      const { steps = [] } = request
      expect(request.seq).toBe(i + 1)
      expect(steps.length).toBeGreaterThan(0)
      expect(steps.length).toBeLessThanOrEqual(100)
      expect(steps.every(([dt]) => dt > 0 && dt <= 0.1)).toBe(true)
      const seconds = steps.reduce((sum, [dt]) => sum + dt, 0)
      expect(seconds).toBeLessThanOrEqual(1)
      total += seconds
    }
    expect(total).toBeCloseTo((count - 1) / hz, 8)
  })

  it.each([[0.043], [0.075], [0.075, 0.112], [0.075, 0.15]])(
    'retains the reserve time inside a split interval without adding intermediate samples (%s)',
    async (...times) => {
      bridge
        .mockResolvedValueOnce(start)
        .mockResolvedValueOnce({ run: 42, seq: 1, rows: times.map(frame), ended: true })
      const ref = await run([row(0), row(0.15), row(0.3), row(0.4)])
      expect(ref.end).toBe('reserve')
      expect(ref.rows.map((r) => r.t)).toEqual([0, times.at(-1)])
      expect(requests().at(-1)).toEqual({ op: 'close', run: 42 })
    },
  )

  it('does not bridge a marked gap when reserve is reached during a held command', async () => {
    bridge
      .mockResolvedValueOnce(start)
      .mockResolvedValueOnce({ run: 42, seq: 1, rows: [frame(0.04)], ended: true })
    const ref = await replayLog(
      [row(0), row(0.15, { gap: true })],
      0,
      true,
      new AbortController().signal,
      vi.fn(),
      {
        holdBriefGaps: true,
      },
    )
    expect(ref.end).toBe('reserve')
    expect(ref.rows.at(-1)).toMatchObject({ t: 0.04, gap: true })
  })

  it('rejects premature intermediate frames and terminal clocks outside the final step', async () => {
    for (const times of [[0], [0.076], [0.065, 0.115], [0.075, 0.074], [0.075, 0.075], [0.075, 0.151]]) {
      bridge
        .mockResolvedValueOnce(start)
        .mockResolvedValueOnce({ run: 42, seq: 1, rows: times.map(frame), ended: true })
      await expect(run([row(0), row(0.15)])).rejects.toThrow('Invalid reference instruments')
      expect(requests().at(-1)).toEqual({ op: 'close', run: 42 })
    }
  })

  it('stops on an unavailable, invalid or mismatched start', async () => {
    for (const invalid of [null, { ...start, run: 0 }, { ...start, seq: 1 }, { ...start, frame: frame(1) }]) {
      bridge.mockResolvedValueOnce(invalid)
      await expect(run(record(3))).rejects.toThrow()
    }
    expect(advances()).toEqual([])
    expect(requests().filter(({ op }) => op === 'close')).toHaveLength(2)
  })

  it('rejects short replies, stale packets, duplicate clocks and malformed sensors, then closes', async () => {
    const ok = { run: 42, seq: 1, rows: [frame(0.01), frame(0.02)], ended: false }
    for (const bad of [
      null,
      { ...ok, run: 43 },
      { ...ok, seq: 2 },
      { ...ok, ended: 0 },
      { ...ok, rows: [] },
      { ...ok, rows: [frame(0.01)] },
      { ...ok, rows: [frame(0.01), frame(0.01)] },
      { ...ok, rows: [frame(0.01), frame(NaN)] },
      { ...ok, rows: [frame(0.01), []] },
      { ...ok, rows: [frame(0.01), [0.02, 10, -5, 20, 4.12, 0, Infinity, 4]] },
    ]) {
      bridge.mockResolvedValueOnce(start).mockResolvedValueOnce(bad)
      await expect(run(record(3))).rejects.toThrow()
      expect(requests().at(-1)).toEqual({ op: 'close', run: 42 })
    }
  })

  it('never starts after cancellation and closes even if cancelled while starting', async () => {
    const cancelled = new AbortController()
    cancelled.abort()
    await expect(replayLog(record(2), 0, true, cancelled.signal, vi.fn())).rejects.toMatchObject({
      name: 'AbortError',
    })
    expect(bridge).not.toHaveBeenCalled()
    const controller = new AbortController()
    const task = replayLog(record(2), 0, true, controller.signal, vi.fn())
    controller.abort()
    await expect(task).rejects.toMatchObject({ name: 'AbortError' })
    expect(requests().map((r) => r.op)).toEqual(['start', 'close'])
  })

  it('stops between batches and releases the correct run on abort', async () => {
    const controller = new AbortController()
    const task = replayLog(record(501), 0, true, controller.signal, () => controller.abort())
    await expect(task).rejects.toMatchObject({ name: 'AbortError' })
    expect(requests().map((r) => r.op)).toEqual(['start', 'advance', 'close'])
    expect(requests().at(-1)?.run).toBe(42)
  })

  it('discards an in-flight packet on abort without reporting progress', async () => {
    const controller = new AbortController()
    const progress = vi.fn()
    bridge.mockResolvedValueOnce(start).mockImplementationOnce(async () => {
      controller.abort()
      return null
    })
    await expect(replayLog(record(501), 0, true, controller.signal, progress)).rejects.toMatchObject({
      name: 'AbortError',
    })
    expect(progress).not.toHaveBeenCalled()
    expect(requests().map((r) => r.op)).toEqual(['start', 'advance', 'close'])
  })

  it('does not retry a rejected batch or advance again', async () => {
    bridge.mockResolvedValueOnce(start).mockRejectedValueOnce(new Error('offline'))
    await expect(run(record(501))).rejects.toThrow('offline')
    expect(requests().map((r) => r.op)).toEqual(['start', 'advance', 'close'])
  })
})
