import { describe, expect, it } from 'vitest'
import { decodeBinary } from '../src/bench/blackbox-binary'
import { decodeCsv } from '../src/bench/blackbox-csv'
import { decodeLog } from '../src/bench/decode-log'

const encode = (text: string) => new TextEncoder().encode(text)
const header = encode(
  [
    'H Product:Blackbox flight data recorder by Nicholas Sherlock',
    'H Data version:2',
    'H Firmware revision:Betaflight 4.5.3',
    'H Field I name:loopIteration,time,vbatLatest',
    'H Field I predictor:0,0,0',
    'H Field I encoding:1,1,1',
    'H Field P predictor:6,2,1',
    'H Field P encoding:9,0,0',
    'H I interval:1',
    'H P interval:0',
    '',
  ].join('\n'),
)
const end = [69, 255, ...encode('End of log\0')]

function unsigned(n: number) {
  const bytes = []
  for (; n >= 128; n >>>= 7) bytes.push(128 | (n & 127))
  return [...bytes, n]
}

function flight(count: number, volts = 410, closed = true) {
  const bytes = [...header]
  for (let i = 0; i < count; i++) {
    bytes.push(73, ...unsigned(i), ...unsigned(i * 32000), ...unsigned(volts))
  }
  if (closed) bytes.push(...end)
  return bytes
}

function binary(counts: number[]) {
  return Uint8Array.from(counts.flatMap((count, i) => flight(count, 401 + i)))
}

function csv(counts: number[]) {
  return encode(
    counts
      .map((count, i) => {
        const rows = Array.from({ length: count }, (_, n) => [n * 32000, 401 + i].join(','))
        return ['time (us),vbatLatest (cV)', ...rows].join('\n')
      })
      .join('\n'),
  )
}

describe.each([
  { format: 'binary', file: binary, firstUsable: decodeBinary },
  { format: 'CSV', file: csv, firstUsable: decodeCsv },
])('$format pages', ({ file, firstUsable }) => {
  it('counts short recordings even when the first two usable logs are numbers 2 and 3', () => {
    const bytes = file([1, 2, 2])
    const { logs, total, page } = decodeLog(bytes)
    expect([page, total]).toEqual([0, 3])
    expect(logs.map((log) => [log.ordinal, log.rows[0]?.volts])).toEqual([
      [2, 4.02],
      [3, 4.03],
    ])
    expect(decodeLog(file([2]))).toStrictEqual({ logs: firstUsable(file([2])) })
  })

  it('counts exactly eight sessions without inventing a second page', () => {
    const bytes = file(Array(8).fill(2))
    expect(decodeLog(bytes)).toMatchObject({ page: 0, total: 8 })
    expect(decodeLog(bytes, undefined, 1)).toEqual({ logs: [], reason: 'format' })
  })

  it('does not pull a later flight onto a page to fill a vacancy', () => {
    const bytes = file([1, 2, 2, 2, 2, 2, 2, 2, 2, 2])
    const first = decodeLog(bytes)
    expect(first).toMatchObject({ page: 0, total: 10 })
    expect(first.logs.map((log) => log.ordinal)).toEqual([2, 3, 4, 5, 6, 7, 8])
    const second = decodeLog(bytes, undefined, 1)
    expect(second).toMatchObject({ page: 1, total: 10 })
    expect(second.logs.map((log) => [log.ordinal, log.rows[0]?.volts])).toEqual([
      [9, 4.09],
      [10, 4.1],
    ])
    expect(firstUsable(bytes)).toHaveLength(8)
  })

  it('allows navigation past a whole page of empty and short recordings', () => {
    const bytes = file([0, 1, 0, 1, 1, 1, 1, 0, 2])
    expect(decodeLog(bytes)).toStrictEqual({ logs: [], page: 0, total: 9 })
    expect(decodeLog(bytes, undefined, 1)).toMatchObject({ logs: [{ ordinal: 9 }], page: 1, total: 9 })
  })
})

it('distinguishes a missing recorder end from exhausting the three-minute analysis window', () => {
  const bytes = Uint8Array.from([...flight(2, 410, false), ...flight(5628), ...flight(2)])
  const { logs } = decodeLog(bytes)
  expect(logs.map((log) => [log.ordinal, log.truncated, log.incomplete, log.limited])).toEqual([
    [1, true, true, undefined],
    [2, true, undefined, true],
    [3, false, undefined, undefined],
  ])
})

it('marks a stray frame as incomplete even when the recorder end is present', () => {
  const bytes = Uint8Array.from([
    ...flight(3, 410, false),
    73,
    99,
    ...unsigned(96000),
    ...unsigned(410),
    ...end,
  ])
  const [log] = decodeLog(bytes).logs
  expect(log).toMatchObject({ truncated: true, incomplete: true })
  expect(log?.limited).toBeUndefined()
})

it('finds CSV clock restarts through skipped pages and after the analysis limit', () => {
  const rows = Array.from({ length: 10 }, (_, i) => [`0,${401 + i}`, '32000,410', '181000000,400'].join('\n'))
  const bytes = encode(['time,vbatLatest (cV)', ...rows].join('\n'))
  const result = decodeLog(bytes, undefined, 1)
  expect(result).toMatchObject({ page: 1, total: 10 })
  expect(result.logs.map((log) => [log.ordinal, log.rows[0]?.volts, log.limited])).toEqual([
    [9, 4.09, true],
    [10, 4.1, true],
  ])
})

it('counts unsupported CSV measurements and clocks without guessing values', () => {
  const bytes = encode(
    [
      'loopIteration,time,unknown\n0,0,2\n1,32000,3',
      'time (frames),vbatLatest (cV)\n0,411\n1,408',
      'time,time (ms),vbatLatest (cV)\n0,0,411\n32000,32,408',
      '"firmwareType",4\ntime,vbatLatest (cV)\n0,400\n32000,411',
      'time,vbatLatest (cV)\n0,415\n32000,410',
    ].join('\n'),
  )
  expect(decodeLog(bytes)).toMatchObject({ logs: [{ ordinal: 5 }], total: 5, page: 0 })
})

it('keeps voltage warnings local to the affected blackbox_decode export on a later page', () => {
  const table = 'loopIteration,time,gyroADC[0] (deg/s),vbatLatest (V)'
  const bytes = encode(
    [
      ...Array(8).fill(table),
      'H Firmware revision:Betaflight 4.2.0',
      table,
      '0,0,2,41.5\n1,32000,3,41.2',
      'H Firmware revision:Betaflight 4.5.3',
      table,
      '0,0,4,4.15\n1,32000,5,4.12',
    ].join('\n'),
  )
  const { logs } = decodeLog(bytes, undefined, 1)
  expect(logs.map((log) => [log.ordinal, log.unreliableVoltage, log.rows[0]])).toEqual([
    [9, true, { t: 0, gx: 2 }],
    [10, undefined, { t: 0, gx: 4, volts: 4.15 }],
  ])
})
