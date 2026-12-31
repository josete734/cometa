import { describe, expect, it, vi } from 'vitest'
import { replayLog } from '../src/bench/log-reference'
import { estimateOffset, exampleLog, exampleSticks } from '../src/bench/log-sync'
import { blockIndex } from '../src/maps/flyby-blocks'
import type { Coverage } from '../src/maps/flyby-camera'
import { type UrbanFrame, type UrbanOrigin, urbanStep } from '../src/maps/urban-scene'
import { lab } from '../src/mock/lab'

vi.mock('../src/bridge/client', () => ({
  call: async (name: string, a: Record<string, unknown>) => lab(name, a),
}))

const MAP = 'maps.meteor'
const LOG = 'blackbox.reference'
const map = { op: 'start', angle: true, height: 15, yaw: 0, revision: 1 }
const log = { op: 'start', angle: false, roll: 4, pitch: -6, yaw: -90 }

function flight(height: number) {
  const { run, frame } = lab(MAP, { ...map, height }) as { run: number; frame: UrbanFrame }
  let seq = 0
  const step = (throttle: number, pitch = 0) => {
    const sticks = [0, throttle, 0, pitch]
    return lab(MAP, { op: 'advance', run, seq: ++seq, dt: 0.1, sticks }) as { frame: UrbanFrame } | null
  }
  return { frame, step }
}

describe('lab screen stand-in', () => {
  it('moves the map camera and reports both stick position and post-curve demand', () => {
    const initial = lab(MAP, map) as { run: number; frame: { throttle: number; gas: number } }
    const { run } = initial
    const packet = { op: 'advance', run, seq: 1, dt: 0.1, sticks: [0, initial.frame.throttle, 0, 0] }
    expect(initial.frame.gas).toBe(0.296)
    expect(lab(MAP, packet)).toMatchObject({ seq: 1, frame: { t: 0.1, up: 15, climb: 0 } })
    expect(lab(MAP, packet)).toBeNull()
    const move = { ...packet, seq: 2, sticks: [0.2, 0.5, 0.25, 0.7] }
    expect(lab(MAP, { ...move, dt: 0.2 })).toBeNull()
    const { frame } = lab(MAP, move) as {
      frame: {
        gas: number
        east: number
        north: number
        up: number
        yaw: number
        pitch: number
        roll: number
      }
    }
    expect(frame).toMatchObject({ t: 0.2, throttle: 0.5, ended: false })
    expect(frame.gas).toBe(0.461)
    expect(lab(MAP, { ...packet, seq: 3, sticks: [0, (1639 - 172) / 1640, 0, 0] })).toMatchObject({
      frame: { gas: 0.823 },
    })
    expect(frame.east).toBeGreaterThan(0)
    expect(frame.north).toBeGreaterThan(0)
    expect(frame.up).toBeGreaterThan(15)
    expect(frame.yaw).toBeGreaterThan(0)
    expect(frame.roll).toBeGreaterThan(0)
    expect(frame.pitch).toBeLessThan(0)
    expect(initial.frame).toMatchObject({ t: 0, east: 0, north: 0, up: 15 })
    lab(MAP, { op: 'close', run })
    expect(lab(MAP, { ...packet, seq: 4 })).toBeNull()
  })

  it.each([
    { height: 10, throttle: 0.18, slope: -0.15, limit: 'floor' },
    { height: 68, throttle: 0.8, slope: 0.67, limit: 'ceiling' },
  ])('leaves the $limit to the map when crossing a slope', ({ height, throttle, slope, limit }) => {
    const { frame, step } = flight(height)
    let last = frame
    for (let i = 0; i < 140; i++) {
      const next = step(throttle, 1)
      if (!next) throw new Error('Stopped before the map checked the terrain')
      last = next.frame
    }
    expect(last.ended).toBe(false)
    expect(last.north).toBeCloseTo(84)
    if (slope < 0) expect(last.up).toBeLessThan(0)
    else expect(last.up).toBeGreaterThan(120)

    const origin: UrbanOrigin = { at: [0, 0], ground: 300, raised: true }
    const from = { at: origin.at, height, bearing: 0 }
    const boxes: Coverage['buildings'] = [[-1, -1, 1, 1]]
    const saved = { revision: 1, buildings: boxes, relief: boxes, streets: [], aerial: [] }
    const check = (grade: number) =>
      urbanStep(origin, from, last, saved, {
        index: blockIndex([], origin.at),
        pending: false,
        partial: false,
        ground: ([, lat]) => origin.ground + grade * lat * 111320,
      })
    const result = check(slope)
    expect(result.stop).toBeUndefined()
    expect(result.eye.height).toBeCloseTo(last.up - slope * last.north)
    expect(check(0).stop).toBe(limit)
  })

  it('ends a stationary map run only at 3% charge and refuses further steps', () => {
    const { frame, step } = flight(map.height)
    let last = frame
    for (let i = 0; i < 3500 && !last.ended; i++) {
      const next = step(frame.throttle)
      if (!next) throw new Error('Stopped before the reserve frame')
      if (next.frame.ended) expect(last.soc).toBeGreaterThan(3)
      last = next.frame
    }
    expect(last).toMatchObject({ ended: true, up: map.height })
    expect(last.soc).toBeLessThanOrEqual(3)
    expect(step(frame.throttle)).toBeNull()
  })

  it('isolates names, revision, generation and sequence without mutating on bad packets', () => {
    expect(lab('unrelated', map)).toBeUndefined()
    expect(lab(MAP, { ...map, revision: 2 })).toBeNull()
    expect(lab(MAP, { ...map, height: 81 })).toBeNull()
    expect(lab(LOG, { ...log, roll: NaN })).toBeNull()
    const old = lab(MAP, map) as { run: number }
    const { run, frame } = lab(LOG, log) as { run: number; frame: number[] }
    expect(run).not.toBe(old.run)
    expect(frame).toEqual([0, 4, -6, 270, 4.15, 0, 0, 0])
    lab(MAP, { op: 'close', run: old.run })
    lab(MAP, { op: 'close', run })
    const step = [0.01, 0, 0.293, 0.1, 0.2]
    const packet = { op: 'advance', run, seq: 1, steps: [step] }
    expect(lab(LOG, { ...packet, run: old.run })).toBeNull()
    expect(lab(LOG, { ...packet, seq: 2 })).toBeNull()
    for (const steps of [[], [step, [0.01, 2, 0, 0, 0]], Array(129).fill(step), Array(126).fill(step)])
      expect(lab(LOG, { ...packet, steps })).toBeNull()
    const reply = lab(LOG, packet) as { rows: number[][] }
    expect(reply).toMatchObject({ run, seq: 1, ended: false })
    expect(reply.rows[0]).toHaveLength(8)
    expect(reply.rows[0]?.[0]).toBe(0.01)
    expect(lab(LOG, packet)).toBeNull()
    lab(LOG, { op: 'close', run })
  })

  it('keeps logging on idle without inventing vertical motion or ground contact', async () => {
    const sticks = exampleSticks().map((row) => ({ ...row, gas: 0 }))
    const ref = await replayLog(sticks, 0, true, new AbortController().signal, vi.fn())
    expect(ref.end).toBe('complete')
    expect(ref.rows.at(-1)?.t).toBeCloseTo(12)
  })

  it('ends a long full-throttle instrument run at the battery reserve', async () => {
    const sticks = Array.from({ length: 1751 }, (_, i) => ({ t: i / 10, yaw: 0, roll: 0, pitch: 0, gas: 1 }))
    const ref = await replayLog(sticks, 0, true, new AbortController().signal, vi.fn())
    expect(ref.end).toBe('reserve')
    expect(ref.rows.at(-1)?.t).toBeGreaterThan(120)
    expect(ref.rows.at(-1)?.t).toBeLessThan(123)
  })

  it('recovers the 150 ms offset with twelve seconds of motion and the example dropout', async () => {
    const sticks = exampleSticks()
    const ref = await replayLog(sticks, 0, true, new AbortController().signal, vi.fn())
    expect(ref.end).toBe('complete')
    expect(ref.rows).toHaveLength(1201)
    expect(ref.rows.at(-1)?.t).toBe(12)
    expect(ref.rows.some(({ gx }) => gx != null && Math.abs(gx) > 5)).toBe(true)
    const shifted = exampleLog(sticks, ref.rows)
    expect(shifted[600]?.gx).toBeUndefined()
    const match = estimateOffset(shifted, ref.rows, ref.start)
    expect(match?.offset).toBeCloseTo(0.15, 2)
    expect(match?.confidence).toBeGreaterThan(0.95)
  })
})
