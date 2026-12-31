import { describe, expect, it } from 'vitest'
import { instruments, series } from '../src/flights/Charts'
import { matching } from '../src/flights/List'
import { activeEvent, aroundEvent } from '../src/flights/Side'
import { pieces } from '../src/flights/Track'
import type { Data, Row, Sample } from '../src/flights/types'
import { reading } from '../src/kit/Chart'
import { threadPath } from '../src/kit/Thread'

const sample = (at: number, gps = true): Sample => [
  at,
  at,
  null,
  null,
  null,
  null,
  gps ? 40 + at / 1000 : null,
  gps ? -3 : null,
  null,
  null,
]
/** Readings at 0, 1, 2 and, after a gap, at 9 and 10. */
const data = { rows: [sample(0), sample(1, false), sample(2), sample(9), sample(10)], cuts: [3] } as Data

describe('a flight with holes', () => {
  it('breaks the chart line at each gap', () => {
    expect(series(data, 1).map((point) => point[1])).toEqual([0, 1, 2, null, 9, 10])
  })
  it('breaks the path at a gap and where there is no position', () => {
    expect(pieces(data).map((piece) => piece.map((point) => point[2]))).toEqual([[0], [2], [9, 10]])
  })
  it('never draws the thread across a gap', () => {
    expect(threadPath([1, 2, null, 3, 4], 4).line.match(/M/g)).toHaveLength(2)
  })
})

it('finds a flight by its date or name, without accents, within the filter', () => {
  const row = (name: string | null, video: boolean) =>
    ({ name, video, source: 'DJI Neo', when: 1_797_578_400 }) as Row
  const rows = [row('Estación.csv', true), row(null, false)]
  expect(matching(rows, 'all', 'estacion')).toHaveLength(1)
  expect(matching(rows, 'all', '2026 neo')).toHaveLength(2)
  expect(matching(rows, 'video', '2026')).toHaveLength(1)
  expect(matching(rows, 'gps', '')).toHaveLength(0)
})

describe('reviewing the journal', () => {
  it('only offers measured channels and seeks the first matching peak, including zero percent', () => {
    const rows = [sample(0), sample(1), sample(2), sample(3)]
    rows.forEach((row, i) => {
      row[1] = null
      row[9] = i === 0 ? 4 : i === 1 ? null : 3.25
      row[4] = i === 1 ? 1210 : 55
      row[3] = i === 3 ? 0 : 80
    })
    expect(instruments({ ...data, rows }).map((x) => [x.id, x.value, x.at])).toEqual([
      ['volts', 3.25, 2],
      ['battery', 0, 3],
      ['link', 1210, 1],
    ])
    expect(instruments({ ...data, rows: [] })).toEqual([])
    expect(instruments({ ...data, rows }, 1, 2).map((x) => x.id)).toEqual(['battery', 'link'])
    expect(series({ ...data, rows }, 9, 1, 3)).toEqual([
      [1, null],
      [2, 3.25],
    ])
  })
  it('does not hold the last reading over a gap or beyond the journal', () => {
    const line = series(data, 1)
    expect(reading(line, 2, true)).toEqual([2, 2])
    expect(reading(line, 2.1, true)).toBeUndefined()
    expect(reading(line, 9, true)).toEqual([9, 9])
    expect(reading(line, 10.1, true)).toBeUndefined()
    expect(reading(line, 2.1)).toEqual([2, 2])
  })
  it('breaks only the affected series when downsampling and preserves both ends of a track', () => {
    const holes: number[][] = []
    holes[1] = [1]
    holes[6] = [4]
    const reduced = { ...data, holes }
    expect(series(reduced, 1).map((p) => p[1])).toEqual([0, null, 1, 2, null, 9, 10])
    expect(pieces(reduced).map((p) => p.length)).toEqual([1, 1, 1, 1])
    const path = pieces({
      ...data,
      rows: Array.from({ length: 3002 }, (_, i) => sample(i, i !== 4)),
      cuts: [],
    })
    expect(path.map((p) => [p[0]?.[2], p.at(-1)?.[2]])).toEqual([
      [0, 3],
      [5, 3001],
    ])
  })
  it('distinguishes open gaps from point events and clamps loops to the flight', () => {
    const gap = {
      kind: 'no_telemetry' as const,
      from: 1,
      to: 9,
      at: 5,
      includeStart: false,
      includeEnd: false,
    }
    expect([1, 1.1, 9].map((t) => activeEvent(gap, t))).toEqual([false, true, false])
    expect(activeEvent({ kind: 'recorder_drop', from: 3, to: 3, at: 3 }, 3)).toBe(true)
    expect(aroundEvent(0, 20)).toEqual({ from: 0, to: 2 })
    expect(aroundEvent(18.5, 20)).toEqual({ from: 16.5, to: 20 })
    expect(aroundEvent(0.5, 1)).toEqual({ from: 0, to: 1 })
  })
})

it('keeps mixed datums out of flight peaks and the 3D track', () => {
  const mixed = { ...data, altitudeRefs: ['home', null, 'MSL', 'MSL', 'MSL'] }
  expect(instruments(mixed).some((signal) => signal.id === 'height')).toBe(false)
  expect(
    pieces(mixed)
      .flat()
      .every((point) => point[2] == null),
  ).toBe(true)
})
