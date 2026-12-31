import { expect, it } from 'vitest'
import { decodeBinary } from '../src/bench/blackbox-binary'
import { attitude, BitReader, blocks } from '../src/bench/blackbox-bits'
import { LOG_BYTES, LOG_SECONDS, LOG_SESSIONS, LogCollector, type LogRow } from '../src/bench/flightlog'

// A small recorder that writes what Betaflight 4.5.3 writes, so no real flight is needed here.
// It shares nothing with the reader: the byte strings of the first test tie both to the firmware.

/** Name, then predictor and packing in I frames, then the same in P frames. */
type Field = readonly [string, number, number, number, number]
/** One moment, in the recorder's units. */
type Sample = Record<string, number>
type Settings = Record<string, string | number>

const INTERVAL = 256
const VBATREF = 420
const IDLE = 158
const FULL = 2047

const axes = (name: string, count: number, ...codes: [number, number, number, number]): Field[] =>
  Array.from({ length: count }, (_, k) => [`${name}[${k}]`, ...codes])
const CLOCK: Field[] = [
  ['loopIteration', 0, 1, 6, 9],
  ['time', 0, 1, 2, 0],
]
const STICKS: Field[] = [...axes('rcCommand', 3, 0, 0, 1, 8), ['rcCommand[3]', 0, 1, 1, 8]]
const VOLTS: Field[] = [['vbatLatest', 9, 3, 1, 6]]
const GYRO = axes('gyroADC', 3, 0, 0, 3, 0)
const QUATERNION = axes('imuQuaternion', 3, 0, 0, 3, 0)
const WHOOP: Field[] = [
  ...CLOCK,
  ...axes('axisP', 3, 0, 0, 1, 0),
  ...axes('axisI', 3, 0, 0, 1, 7),
  ...STICKS,
  ...axes('setpoint', 4, 0, 0, 1, 8),
  ...VOLTS,
  ['amperageLatest', 0, 0, 1, 6],
  ['rssi', 0, 1, 1, 6],
  ...GYRO,
  ...axes('debug', 8, 0, 0, 3, 0),
  ['motor[0]', 11, 1, 3, 0],
  ['motor[1]', 5, 0, 3, 0],
  ['motor[2]', 5, 0, 3, 0],
  ['motor[3]', 5, 0, 3, 0],
]

const text = (line: string) => Array.from(line, (letter) => letter.charCodeAt(0))
const fits = (value: number, bits: number) => value >= -(2 ** (bits - 1)) && value < 2 ** (bits - 1)
const hex = (value: number, digits: number) =>
  digits ? (value >>> 0).toString(16).padStart(8, '0').slice(-digits) : ''
const unhex = (digits: string) => (digits.match(/../g) ?? []).map((pair) => Number.parseInt(pair, 16))

function unsigned(value: number) {
  const out: number[] = []
  let left = value >>> 0
  for (; left > 127; left >>>= 7) out.push((left & 127) | 128)
  return [...out, left]
}
const signed = (value: number) => unsigned((value << 1) ^ (value >> 31))

function three(values: number[]) {
  const [a = 0, b = 0, c = 0] = values
  const all = (bits: number) => values.every((value) => fits(value, bits))
  if (all(2)) return [((a & 3) << 4) | ((b & 3) << 2) | (c & 3)]
  if (all(4)) return [0x40 | (a & 15), ((b & 15) << 4) | (c & 15)]
  if (all(6)) return [0x80 | (a & 63), b & 255, c & 255]
  const sizes = values.map((value) => [8, 16, 24, 32].findIndex((bits) => fits(value, bits)))
  const tag = sizes.reduce((sum, size, k) => sum | (size << (2 * k)), 0xc0)
  return [tag, ...values.flatMap((value, k) => unhex(hex(value, 2 * (sizes[k] ?? 0) + 2)).reverse())]
}

function four(values: number[]) {
  const sizes = values.map((value) => value && [4, 8, 16].findIndex((bits) => fits(value, bits)) + 1)
  const tag = sizes.reduce((sum, size, k) => sum | (size << (2 * k)), 0)
  const digits = values.map((value, k) => hex(value, [0, 1, 2, 4][sizes[k] ?? 0] ?? 0)).join('')
  return [tag, ...unhex(digits.length % 2 ? `${digits}0` : digits)]
}

function eight(values: number[]) {
  if (values.length === 1) return values.flatMap(signed)
  const tag = values.reduce((sum, value, k) => sum | (value ? 1 << k : 0), 0)
  return [tag, ...values.filter(Boolean).flatMap(signed)]
}

const PACK: Record<number, (values: number[]) => number[]> = {
  0: (values) => values.flatMap(signed),
  1: (values) => values.flatMap(unsigned),
  3: (values) => values.flatMap((value) => unsigned(-value & 0x3fff)),
  6: eight,
  7: three,
  8: four,
}
const TOGETHER: Record<number, number> = { 6: 8, 7: 3, 8: 4 }

function pack(codes: readonly number[], values: readonly number[]) {
  const out: number[] = []
  for (let from = 0, to = 0; from < codes.length; from = to) {
    const code = codes[from] ?? 9
    do to++
    while (codes[to] === code && to - from < (TOGETHER[code] ?? 1))
    out.push(...(PACK[code]?.(values.slice(from, to)) ?? []))
  }
  return out
}

/** Bytes of each moment on their own, so that a test can lose or bend any of them. */
function frames(samples: Sample[], fields = WHOOP, interval = INTERVAL, idle = IDLE) {
  let last: number[] = []
  let older: number[] = []
  return samples.map((sample, n) => {
    const intra = (sample.loopIteration ?? 0) % interval === 0
    // A field that the sample does not have gets values of every size.
    const now = fields.map(
      ([name], k) => sample[name] ?? Math.round((((n * 31 + k * 17) % 97) - 48) ** 3 / 7),
    )
    const base: Record<number, number | undefined> = {
      5: now[fields.findIndex(([name]) => name === 'motor[0]')],
      9: VBATREF,
      11: idle,
    }
    const rest = fields.map(([, first, , next], k) => {
      const [value = 0, a = 0, b = 0] = [now[k], last[k], older[k]]
      if (intra) return value - (base[first] ?? 0)
      return value - (next === 2 ? 2 * a - b : next === 3 ? Math.trunc((a + b) / 2) : a)
    })
    older = intra ? now : last
    last = now
    const codes = fields.map((field) => field[intra ? 2 : 4])
    return [...text(intra ? 'I' : 'P'), ...pack(codes, rest)]
  })
}

function header(settings: Settings = {}, fields = WHOOP) {
  const list = (column: 0 | 1 | 2 | 3 | 4) => fields.map((field) => field[column]).join()
  const lines: Settings = {
    Product: 'Blackbox flight data recorder by Nicholas Sherlock',
    'Data version': 2,
    'Field I name': list(0),
    'Field I predictor': list(1),
    'Field I encoding': list(2),
    'Field P predictor': list(3),
    'Field P encoding': list(4),
    'Field H encoding': '0,0',
    'Field G encoding': '1,1,0,0,0,1,1',
    'Field S encoding': '1,1,7,7,7',
    'Firmware type': 'Cleanflight',
    'Firmware revision': 'Betaflight 4.5.3 (000000000) STM32F411',
    'I interval': INTERVAL,
    'P interval': 16,
    'P ratio': 16,
    gyro_scale: '0x3f800000',
    vbatref: VBATREF,
    motorOutput: `${IDLE},${FULL}`,
    blackbox_high_resolution: 0,
    ...settings,
  }
  return Object.entries(lines).flatMap(([name, value]) => text(`H ${name}:${value}\n`))
}

const event = (type: number, ...numbers: number[]) => [...text('E'), type, ...numbers.flatMap(unsigned)]
const END = [...event(255), ...text('End of log\0')]
/** The header, then one part per sample, then the end. */
const flight = (samples: Sample[], settings?: Settings, fields?: Field[]) => [
  header(settings, fields),
  ...frames(
    samples,
    fields,
    Number(settings?.['I interval']) || INTERVAL,
    Number(String(settings?.motorOutput).split(',')[0]) || IDLE,
  ),
  END,
]
const file = (parts: number[][]) => Uint8Array.from(parts.flat())
const decode = (parts: number[][]) => decodeBinary(file(parts))

/** Everything that is measured keeps moving. Without a step there are only I frames. */
function fly(count: number, { first = 0, start = 5_000_000, step = 16 } = {}): Sample[] {
  const due = step ? Math.ceil(INTERVAL / step) : 1
  return Array.from({ length: count }, (_, n) => {
    const iteration = Math.floor(n / due) * INTERVAL + (n % due) * step
    const wave = (size: number, period: number) => 0 + Math.round(size * Math.sin(n / period))
    return {
      loopIteration: first + iteration,
      time: start + iteration * 125 + ((n * 7) % 5),
      'rcCommand[0]': wave(500, 31),
      'rcCommand[1]': wave(430, 47),
      'rcCommand[2]': wave(350, 23),
      'rcCommand[3]': 1500 + wave(500, 71),
      vbatLatest: 415 - Math.floor(n / 40),
      amperageLatest: 1200 + wave(1300, 37),
      // Stopped at first, below the idle.
      ...Object.fromEntries([0, 1, 2, 3].map((k) => [`motor[${k}]`, n < 20 ? 0 : 1100 + wave(940, 11 + k)])),
      'gyroADC[0]': wave(1900, 9),
      'gyroADC[1]': wave(700, 5),
      'gyroADC[2]': wave(90, 3),
    }
  })
}

/** The same moment in the units of the app. */
function row(sample: Sample): LogRow {
  const at = (name: string) => sample[name] ?? NaN
  const motors = [0, 1, 2, 3].map((k) => Math.max(0, (at(`motor[${k}]`) - IDLE) / (FULL - IDLE)))
  return {
    t: at('time') / 1e6,
    gap: !!sample.gap,
    roll: at('rcCommand[0]') / 500,
    pitch: at('rcCommand[1]') / 500,
    yaw: 0 - at('rcCommand[2]') / 500,
    gas: (at('rcCommand[3]') - 1000) / 1000,
    volts: at('vbatLatest') / 100,
    amps: at('amperageLatest') / 100,
    most: Math.max(...motors),
    least: Math.min(...motors),
    gx: at('gyroADC[0]'),
    gy: at('gyroADC[1]'),
    gz: at('gyroADC[2]'),
  }
}

/** What has to come out when these moments, and no others, are believed. */
function expected(samples: Sample[]) {
  const collector = new LogCollector()
  for (const sample of samples) collector.push(row(sample))
  return collector.finish()
}

/** Picks the rows that say something the flight never did at that moment. */
function inventions(samples: Sample[]) {
  const start = (samples[0]?.time ?? 0) / 1e6
  // All of these synthetic timestamps are unique. Index once, then compare
  // every field directly for the hundreds of different cuts of this log.
  const real = new Map<number, LogRow>()
  for (const sample of samples) {
    const original = row(sample)
    real.set(Math.round((original.t - start) * 1e6), original)
  }
  expect(real.size).toBe(samples.length)
  return (rows: LogRow[] = []) =>
    rows.filter((each) => {
      const original = real.get(Math.round(each.t * 1e6))
      if (!original) return true
      for (const channel in original) {
        if (channel === 't' || channel === 'gap') continue
        const key = channel as keyof LogRow
        if (each[key] !== original[key]) return true
      }
      return Object.keys(each).some((channel) => !Object.hasOwn(original, channel))
    })
}

const unpack = (codes: number[], bytes: number[]) => {
  const reader = new BitReader(Uint8Array.from(bytes), 0, bytes.length)
  const values: number[] = []
  reader.fields(blocks(codes) ?? [], values)
  return { values, bad: reader.bad, left: bytes.length - reader.at }
}

it.each<[number[], number[], string]>([
  [[0], [-64], '7f'],
  [[0], [64], '8001'],
  [[0], [-2147483648], 'ffffffff0f'],
  [[1], [128], '8001'],
  [[1], [4294967295], 'ffffffff0f'],
  [[3], [-5], '05'],
  [[3], [5], 'fb7f'],
  [[3], [8192], '8040'],
  [[6], [-1], '01'],
  [[6, 6, 6, 6], [0, 5, 0, -1], '0a0a01'],
  [[7, 7, 7], [1, -2, 0], '18'],
  [[7, 7, 7], [-8, 7, 0], '4870'],
  [[7, 7, 7], [31, -32, 3], '9fe003'],
  [[7, 7, 7], [1, -300, 70000], 'e401d4fe701101'],
  [[7, 7, 7], [-2147483648, 0, 127], 'c300000080007f'],
  [[8, 8, 8, 8], [0, -8, 100, -1000], 'e4864fc180'],
  [[8, 8, 8, 8], [-1, 32767, 0, 5], '4df7fff5'],
  [[9, 1], [0, 3], '03'],
])('packing %j of %j is %s', (codes, values, bytes) => {
  expect(pack(codes, values)).toEqual(unhex(bytes))
  expect(unpack(codes, unhex(bytes))).toEqual({ values, bad: false, left: 0 })
})

it('knows which bytes and which layouts the firmware cannot have written', () => {
  for (const [codes, bytes] of [
    [[1], 'ffffffff1f'],
    [[0], '80'],
    [[3], '808001'],
    [[6, 6], '0402'],
    [[7, 7, 7], 'ff00'],
    [[8, 8, 8, 8], 'ff0000'],
  ] as [number[], string][])
    expect(unpack(codes, unhex(bytes)).bad).toBe(true)

  expect(blocks([6, 6, 6, 0, 6])).toEqual([
    [6, 3],
    [0, 1],
    [6, 1],
  ])
  for (const codes of [[7, 7], [8, 8, 8], Array(9).fill(6), [10], [-1]]) expect(blocks(codes)).toBeUndefined()
})

it('rebuilds a Betaflight 4.5 flight exactly and lets nothing else out', () => {
  const samples = fly(800)
  const parts = flight(samples, {
    'Craft name': 'Somebody',
    'Log start datetime': '2026-01-01T10:00:00',
    'Board information': 'ABCD SOMEBOARD',
  })
  // Slow frame, home and position, beep, mode change, two adjustments and disarm.
  parts.splice(700, 0, event(15, 4))
  parts.splice(300, 0, event(0, 5_600_000), event(30, 1, 0))
  parts.splice(250, 0, [...event(13), 3, ...signed(-12)], [...event(13), 131, 0, 0, 128, 63])
  parts.splice(200, 0, [...text('G'), ...pack([1, 1, 0, 0, 0, 1, 1], [20, 12, 151, -73, 66, 5, 900])])
  parts.splice(200, 0, [...text('H'), ...pack([0, 0], [123456789, -98765432])])
  parts.splice(100, 0, [...text('S'), ...pack([1, 1, 7, 7, 7], [3, 8, 0, 1, 1])])
  const logs = decode(parts)
  expect(logs).toStrictEqual([{ ...expected(samples), disarm: 4 }])
  expect(logs[0]).toMatchObject({ skipped: 0, truncated: false })
  expect(logs[0]?.rows).toHaveLength(161)
})

it('gives no reason to disarm while another flight may have followed in the same recording', () => {
  const parts = flight(fly(200))
  parts.splice(100, 0, event(15, 4))
  expect(decode(parts)[0]?.disarm).toBe(4)
  const [open] = decode(parts.slice(0, -1))
  expect(open).toMatchObject({ truncated: true })
  expect(open?.disarm).toBeUndefined()
})

it('says nothing about the effort of motors that also turn backwards', () => {
  const effort = (features: number) =>
    decode(flight(fly(200), { features }))[0]?.rows.map((each) => each.most)
  expect(effort(272892936)?.every((most) => most != null)).toBe(true)
  expect(effort(272892936 + 4096)?.every((most) => most == null)).toBe(true)
})

it('follows a P interval that does not divide the I interval, with every frame kept', () => {
  const samples = fly(90, { step: 86 })
  const logs = decode(flight(samples, { 'P interval': 86 }))
  expect(logs).toStrictEqual([expected(samples)])
  expect(logs[0]?.rows).toHaveLength(90)
})

it('finds the P frames of a slow loop, whose interval older versions round down to zero', () => {
  const samples = fly(200).map((sample) => ({ ...sample, loopIteration: (sample.loopIteration ?? 0) / 16 }))
  const slow = { 'Firmware revision': 'Betaflight 4.2.0 (000000000) STM32F411', 'I interval': 16 }
  const logs = decode(flight(samples, { ...slow, 'P interval': 0, 'P ratio': 32 }))
  expect(logs).toStrictEqual([expected(samples)])
})

it('reads a recorder with I frames only, and stops after three minutes', () => {
  const samples = fly(5700, { step: 0 })
  const next = fly(40)
  const logs = decode([...flight(samples, { 'P interval': 0, 'P ratio': 0 }), ...flight(next)])
  expect(logs).toStrictEqual([expected(samples), expected(next)])
  expect(logs[0]).toMatchObject({ skipped: 0, truncated: true })
  expect(logs[0]?.rows.at(-1)?.t).toBeCloseTo(LOG_SECONDS, 1)
})

it('keeps time when the clock of the recorder turns over', () => {
  const samples = fly(200, { start: 2 ** 32 - 200_001 })
  expect(decode(flight(samples))).toStrictEqual([expected(samples)])
})

it.each([
  ['short', 7],
  ['long', 2000],
])('marks a %s pause and goes on after it', (_, group) => {
  const before = fly(70)
  const [resumed = {}, ...after] = fly(100, {
    first: group * INTERVAL,
    start: 5_000_000 + group * INTERVAL * 125,
  })
  const parts = flight([...before, resumed, ...after])
  parts.splice(71, 0, event(14, resumed.loopIteration ?? 0, resumed.time ?? 0))
  expect(decode(parts)).toStrictEqual([expected([...before, { ...resumed, gap: 1 }, ...after])])
})

it('counts what was damaged just before a pause', () => {
  const before = fly(70)
  const [resumed = {}, ...after] = fly(100, { first: 7 * INTERVAL, start: 5_224_000 })
  const parts = flight([...before, resumed, ...after]).with(67, [0, 0, 0])
  parts.splice(71, 0, event(14, resumed.loopIteration ?? 0, resumed.time ?? 0))
  const believed = [...before.slice(0, 65), { ...resumed, gap: 1 }, ...after]
  expect(decode(parts)).toStrictEqual([{ ...expected(believed), skipped: 2 }])
})

const bend = (parts: number[][], part: number, change: (bytes: number[]) => number[]) =>
  parts.map((bytes, n) => (n === part ? change(bytes) : bytes))
const late = (sample: Sample) => ({ ...sample, time: (sample.time ?? 0) + 50_000 })

// Groups have 16 frames. The damage is in the third, whose I frame is sample 32 and part 33.
it.each<[string, number, number, (samples: Sample[]) => number[][]]>([
  ['a P frame is missing', 33, 48, (s) => flight(s).toSpliced(39, 1)],
  ['a P frame is bent', 33, 48, (s) => bend(flight(s), 39, () => [0, 0, 0])],
  ['the last P frame is a byte short', 33, 48, (s) => bend(flight(s), 48, (p) => p.slice(0, -1))],
  ['the P frame after the I frame is cut', 32, 48, (s) => bend(flight(s), 34, (p) => p.slice(0, 5))],
  // An I frame with nothing readable behind it proves nothing about the group before it either.
  ['there is no frame after the I frame', 17, 48, (s) => bend(flight(s), 34, () => [0, 0, 0])],
  [
    'a stick is where no radio can put it',
    33,
    48,
    (s) => flight(s.with(38, { ...s[38], 'rcCommand[0]': 700 })),
  ],
  ['the gyro is faster than any sensor', 33, 48, (s) => flight(s.with(38, { ...s[38], 'gyroADC[0]': 5000 }))],
  [
    'a value does not fit in the firmware',
    33,
    48,
    (s) => flight(s.with(38, { ...s[38], vbatLatest: 70000 })),
  ],
  ['time does not advance', 33, 48, (s) => flight(s.with(38, { ...s[38], time: s[37]?.time ?? 0 }))],
  [
    'time runs past the I frame',
    33,
    48,
    (s) => flight(s.map((each, n) => (n > 37 && n < 48 ? late(each) : each))),
  ],
  ['an I frame is missing', 33, 64, (s) => flight(s).toSpliced(49, 1)],
  ['an I frame is at another time', 33, 64, (s) => flight(s.with(48, { ...s[48], time: 9_000_000 }))],
  ['an I frame is out of step', 33, 64, (s) => flight(s.with(48, { ...s[48], loopIteration: 5 * INTERVAL }))],
  ['an I frame is between steps', 33, 64, (s) => bend(flight(s), 49, (p) => p.with(1, 0x83))],
  ['four I frames are missing', 33, 112, (s) => flight(s).toSpliced(41, 60)],
])('gives up the P frames of the group when %s', (_, first, next, harm) => {
  const samples = fly(200)
  const believed = [...samples.slice(0, first), { ...samples[next], gap: 1 }, ...samples.slice(next + 1)]
  expect(decode(harm(samples))).toStrictEqual([{ ...expected(believed), skipped: next - first }])
})

// Nothing comes after the last group to prove it whole.
it('does not trust what follows damage in the last group', () => {
  const samples = fly(200)
  const whole = flight(samples)
  const [, , ...late] = flight(fly(8, { first: 20 * INTERVAL, start: 5_640_000 }))
  for (const [parts, believed, skipped] of [
    [whole.toSpliced(193, 1), 177, 16],
    [whole.with(196, [0, 0, 0]).toSpliced(198, 0, event(0, 5_400_000)), 193, 2],
    [[...whole.slice(0, -1), event(14, 20 * INTERVAL, 5_640_000), ...late], 193, 8],
  ] as const)
    expect(decode([...parts])).toStrictEqual([{ ...expected(samples.slice(0, believed)), skipped }])
})

it('crosses a hole at the pace of a loop that runs late', () => {
  const samples = fly(400).map((sample, n) => ({ ...sample, time: 5_000_000 + n * 2800 }))
  const believed = [...samples.slice(0, 33), { ...samples[208], gap: 1 }, ...samples.slice(209)]
  expect(decode(flight(samples).toSpliced(41, 160))).toStrictEqual([{ ...expected(believed), skipped: 175 }])
})

it('stops at a hole so long that what follows may be another flight', () => {
  const samples = fly(1500)
  const [short] = decode(flight(samples).toSpliced(41, 900))
  expect(short).toMatchObject({ truncated: false })
  expect(short?.rows.at(-1)?.t).toBeCloseTo(((samples[1499]?.time ?? 0) - 5_000_000) / 1e6, 6)
  const [long] = decode(flight(samples).toSpliced(41, 1100))
  expect(long).toMatchObject({ rows: expected(samples.slice(0, 33))?.rows, truncated: true })
})

it('believes nothing until two I frames agree', () => {
  const samples = fly(100)
  const odd = frames(fly(16, { start: 90_000_000 }))
  expect(decode([header(), ...odd])).toEqual([])
  expect(decode(flight(samples).toSpliced(1, 0, ...odd))).toStrictEqual([
    { ...expected(samples), skipped: 16 },
  ])
})

it('makes nothing up when a block of the file is lost or overwritten, and recovers', () => {
  const samples = fly(400)
  const parts = flight(samples)
  const bytes = file(parts)
  const [from, to] = [file(parts.slice(0, 33)).length, file(parts.slice(0, 340)).length]
  const end = ((samples.at(-1)?.time ?? 0) - 5_000_000) / 1e6
  const invented = inventions(samples)
  for (const size of [64, 256, 512, 2048])
    for (let at = from; at + size < to; at += 211) {
      const lost = bytes
        .slice()
        .copyWithin(at, at + size)
        .subarray(0, -size)
      const bent = bytes.map((byte, k) => (k < at || k >= at + size ? byte : byte ^ ((k * 151 + at) & 255)))
      for (const harmed of [lost, bent]) {
        const [log] = decodeBinary(harmed)
        expect(invented(log?.rows)).toEqual([])
        expect(log?.rows.at(-1)?.t).toBeCloseTo(end, 6)
        expect(log?.skipped).toBeGreaterThan(0)
      }
    }
})

it('keeps what was written before the power went, at any byte', () => {
  const samples = fly(100)
  const parts = flight(samples)
  const bytes = file(parts)
  const flash = new Uint8Array(bytes.length + 512)
  let cut = file(parts.slice(0, 65)).length
  for (let n = 64; n < 82; n++) {
    const log = [{ ...expected(samples.slice(0, n)), truncated: true }]
    for (const end = cut + (parts[n + 1]?.length ?? 0); cut < end; cut++) {
      expect(decodeBinary(bytes.subarray(0, cut))).toStrictEqual(log)
      flash.fill(255).set(bytes.subarray(0, cut))
      expect(decodeBinary(flash)).toStrictEqual(log)
    }
  }
})

it('does not mix in what an older flight left behind', () => {
  const samples = fly(200)
  const bytes = file(flight(samples))
  const old = file([...frames(fly(400, { start: 90_000_000 })), END])
  const invented = inventions(samples)
  for (let at = 0; at < 2000; at += 37) {
    const cut = bytes.length - 2100 + at
    const logs = decodeBinary(Uint8Array.from([...bytes.subarray(0, cut), ...old.subarray(at * 3)]))
    expect(logs).toHaveLength(1)
    expect(logs[0]?.truncated).toBe(true)
    expect(invented(logs[0]?.rows)).toEqual([])
  }
})

it('distinguishes normal flash padding from an unreadable session after a valid end', () => {
  const first = flight(fly(80))
  const second = flight(fly(50, { start: 5e6 }))
  const third = flight(fly(45, { start: 8e6 }))
  const clean = decode([...first, [0, 0xff, 0xff, 0], ...third, [0xff]])
  expect(clean).toHaveLength(2)
  expect(clean.every((log) => !log.truncated)).toBe(true)
  const broken = file(second)
  broken[0] = 0x7f
  const read = decode([...first, [0, 0xff], Array.from(broken), ...third])
  expect(read).toHaveLength(2)
  expect(read[0]).toEqual({ ...clean[0], truncated: true, trailing: true })
  expect(read[1]).toEqual(clean[1])
})

it('reads each flight on its own and stops at the eighth with data', () => {
  const flights = Array.from({ length: LOG_SESSIONS + 2 }, (_, n) => fly(40 + 10 * n, { start: 1e6 * n }))
  const empty = [header(), END]
  const logs = decode(flights.flatMap((samples, n) => [...(n % 3 ? [] : empty), ...flight(samples)]))
  expect(logs).toStrictEqual(flights.slice(0, LOG_SESSIONS).map(expected))
})

it.each<[string, Settings, number[], number]>([
  ['whole units', {}, [250, -125, 500, 1750], 123],
  ['tenths', { blackbox_high_resolution: 1 }, [2500, -1250, 5000, 17500], 1230],
  ['fractions', { rc_command_scale: 2000 }, [1000, -500, 2000, 1500], 123],
  [
    'tenths of a fraction',
    { rc_command_scale: 1000, blackbox_high_resolution: 1 },
    [5000, -2500, 10000, 7500],
    1230,
  ],
])('reads sticks and gyro stored in %s', (_, settings, sticks, rate) => {
  const raw = Object.fromEntries(sticks.map((value, k) => [`rcCommand[${k}]`, value]))
  const samples = fly(40).map((sample) => ({ ...sample, ...raw, 'gyroADC[0]': rate }))
  const [log] = decode(flight(samples, settings))
  expect(log?.rows).toHaveLength(9)
  for (const each of log?.rows ?? [])
    expect(each).toMatchObject({ roll: 0.5, pitch: -0.25, yaw: -1, gas: 0.75, gx: 123 })
})

/** As the firmware composes it: turn, then nose, then wings, with its own signs for the first two. */
function quaternion(bank: number, tilt: number, heading: number) {
  const half = (angle: number) => [Math.cos((angle * Math.PI) / 360), Math.sin((angle * Math.PI) / 360)]
  const [cr = 0, sr = 0] = half(bank)
  const [cp = 0, sp = 0] = half(-tilt)
  const [cy = 0, sy = 0] = half(-heading)
  const w = cr * cp * cy + sr * sp * sy
  const [x, y, z] = [sr * cp * cy - cr * sp * sy, cr * sp * cy + sr * cp * sy, cr * cp * sy - sr * sp * cy]
  return [x, y, z].map((part) => 0 + Math.round(part * 0x7fff * (w < 0 ? -1 : 1)))
}

it('turns the recorded quaternion into right bank, nose-up and compass heading', () => {
  for (const bank of [-150, -40, 0, 75])
    for (const tilt of [-80, -20, 0, 35])
      for (const heading of [0, 10, 90, 200, 359]) {
        const [x = 0, y = 0, z = 0] = quaternion(bank, tilt, heading)
        const found = attitude(x, y, z)
        expect(found?.bank).toBeCloseTo(bank, 0)
        expect(found?.tilt).toBeCloseTo(tilt, 0)
        const off = ((found?.heading ?? NaN) - heading + 540) % 360
        expect(off).toBeCloseTo(180, 0)
      }
  expect(attitude(30000, 30000, 0)).toBeUndefined()
  expect(attitude(0, NaN, 0)).toBeUndefined()

  const samples = fly(100).map((sample, n) => {
    const angles = quaternion(n / 2, -n / 4, 90 + n)
    return { ...sample, ...Object.fromEntries(angles.map((part, k) => [`imuQuaternion[${k}]`, part])) }
  })
  const [log] = decode(flight(samples, {}, [...CLOCK, ...QUATERNION]))
  expect(Object.keys(log?.rows[0] ?? {})).toEqual(['t', 'bank', 'tilt', 'heading'])
  expect(log?.rows[10]?.bank).toBeCloseTo(25, 1)
  expect(log?.rows[10]?.tilt).toBeCloseTo(-12.5, 1)
  expect(log?.rows[10]?.heading).toBeCloseTo(140, 1)
})

it('leaves out what was not recorded', () => {
  const samples = fly(40)
  const found = (fields: Field[], settings?: Settings, from = samples) => {
    const [log] = decode(flight(from, settings, [...CLOCK, ...fields]))
    expect(log?.partial).toBeUndefined()
    return Object.keys(log?.rows[0] ?? {})
  }
  expect(found(STICKS)).toEqual(['t', 'roll', 'pitch', 'yaw', 'gas'])
  expect(found([...GYRO, ...VOLTS])).toEqual(['t', 'volts', 'gx', 'gy', 'gz'])
  expect(found([...GYRO, ...VOLTS], { gyro_scale: '0x3f000000' })).toEqual(['t', 'volts'])
  expect(found([...GYRO, ...VOLTS], { vbatref: '' })).toEqual(['t', 'gx', 'gy', 'gz'])
  expect(found(STICKS.with(3, ['rcCommand[3]', 4, 1, 1, 8]))).toEqual(['t', 'roll', 'pitch', 'yaw'])
  expect(found(STICKS.with(3, ['rcCommand[3]', 0, 1, 7, 8]))).toEqual(['t', 'roll', 'pitch', 'yaw'])
  const unplugged = samples.map((sample) => ({ ...sample, vbatLatest: 0 }))
  expect(found([...GYRO, ...VOLTS], {}, unplugged)).toEqual(['t', 'gx', 'gy', 'gz'])
  expect(decode(flight(samples, {}, CLOCK))).toEqual([])
})

it('does not let missing axes mask impossible values in a recorded channel', () => {
  const frames = fly(40)
  const sticks = STICKS.with(3, ['rcCommand[3]', 4, 1, 1, 8])
  const gyro = GYRO.with(2, ['unknown[2]', 0, 0, 3, 0])
  for (const [fields, channel, impossible] of [
    [sticks, 'rcCommand[0]', 600],
    [gyro, 'gyroADC[0]', -5000],
  ] as const) {
    const layout = [...CLOCK, ...fields]
    expect(decode(flight(frames, {}, layout))).toHaveLength(1)
    const corrupt = frames.map((sample) => ({ ...sample, [channel]: impossible }))
    expect(decode(flight(corrupt, {}, layout))).toEqual([])
  }
})

it.each<[string, Settings]>([
  ['INAV', { 'Firmware revision': 'INAV 7.1.2 (00000000) MATEKF405' }],
  ['Betaflight 3', { 'Firmware revision': 'Betaflight 3.5.7 (000000000) OMNIBUS' }],
  ['another version of the format', { 'Data version': 1 }],
  ['a missing interval', { 'I interval': '' }],
  ['an old style P interval', { 'P interval': '1/2' }],
  [
    'a field without a name',
    {
      'Field I name': WHOOP.slice(1)
        .map(([name]) => name)
        .join(),
    },
  ],
  ['more names than fields', { 'Field I name': [...WHOOP.map(([name]) => name), 'extra'].join() }],
  ['more fields than any firmware has', { 'Field S encoding': Array(200).fill(1).join() }],
  ['a line without end', { note: 'x'.repeat(5000) }],
  ['a header without end', Object.fromEntries(Array.from({ length: 9000 }, (_, k) => [`n${k}`, k]))],
  ['a packing that is not known', { 'Field S encoding': '1,10' }],
  [
    'another way to count time',
    {
      'Field P predictor': WHOOP.map((field) => field[3])
        .with(1, 1)
        .join(),
    },
  ],
])('turns down %s', (_, settings) => {
  expect(decode(flight(fly(100)))).toHaveLength(1)
  expect(decode(flight(fly(100), settings))).toEqual([])
})

// The time limit of the test is what counts here.
it('gets through junk of any kind without hanging', () => {
  const size = 2 ** 19
  let seed = 1
  const noise = Uint8Array.from({ length: size }, () => {
    seed = (seed * 48271) % 2147483647
    return seed & 255
  })
  const again = (part: number[]) => Uint8Array.from({ length: size }, (_, k) => part[k % part.length] ?? 0)
  const [sample = {}] = fly(1)
  for (const junk of [
    noise,
    again([0]),
    again(text('I')),
    again(text('P')),
    again(event(14, 0, 0)),
    again(END.slice(0, -1)),
    again(frames([sample]).flat()),
    again(header()),
    again(text('H Product:Blackbox flight data recorder by Nicholas Sherlock\n')),
    again(text('H a:1\n')),
    again(text('H ')),
  ]) {
    expect(decodeBinary(junk)).toEqual([])
    expect(decodeBinary(Uint8Array.from([...header(), ...junk]))).toEqual([])
  }
  expect(decodeBinary(new Uint8Array())).toEqual([])
  const huge = new Uint8Array(LOG_BYTES + 1)
  huge.set(file(flight(fly(40))))
  expect(decodeBinary(huge)).toEqual([])
})

const bidirectional = [...WHOOP, ...axes('eRPM', 4, 0, 1, 1, 0), ...axes('accSmooth', 3, 0, 0, 3, 0)]
const metadata = { motorOutput: '48,2047', motor_poles: 12, dshot_bidir: 1, acc_1G: 2048 }

function rotations(count = 500) {
  return fly(count).map(
    (sample): Sample => ({
      ...sample,
      'rcCommand[3]': 1300,
      'gyroADC[0]': 0,
      'gyroADC[1]': 0,
      'gyroADC[2]': 0,
      'motor[0]': 600,
      'motor[1]': 650,
      'motor[2]': 630,
      'motor[3]': 700,
      'eRPM[0]': 1100,
      'eRPM[1]': 1320,
      'eRPM[2]': 1150,
      'eRPM[3]': 1260,
      'accSmooth[0]': 0,
      'accSmooth[1]': 0,
      'accSmooth[2]': 2048,
    }),
  )
}

it('compares sustained motor pairs at recorder cadence, before the first acceleration peak', () => {
  const samples = rotations()
  const run = () => decode(flight(samples, metadata, bidirectional))[0]
  const log = run()
  expect(log?.motorFindings).toEqual([{ motor: 4, peer: 2, from: 0, to: 0.8, rpm: 1000 }])
  expect(log?.rows[1]?.most).toBeCloseTo((700 - 48) / 1999)
  expect(log?.rows[0]).not.toHaveProperty('motors')
  const hit = samples[147]
  if (hit) hit['accSmooth[2]'] = 5000
  expect(run()?.motorFindings).toBeUndefined()
})

it('only reports sustained maximum with low RPM after a faster reading on that motor', () => {
  const samples = rotations(320)
  for (const sample of samples.slice(40)) {
    sample['motor[0]'] = 2047
    sample['eRPM[0]'] = 240
  }
  const run = () => decode(flight(samples, metadata, bidirectional))[0]
  expect(run()?.motorFindings).toBeUndefined()
  for (const s of samples.slice(0, 40)) s['eRPM[0]'] = 1800
  expect(run()?.motorFindings).toMatchObject([{ motor: 1, rpm: 4000 }])
  const hole = samples[180]
  if (hole) hole['eRPM[0]'] = 0
  expect(run()?.motorFindings).toBeUndefined()
})

it('requires known poles, bidirectional DShot and continuous valid measurements', () => {
  const samples = rotations()
  const overrides: Settings[] = [
    { motor_poles: 11 },
    { motor_poles: 0 },
    { dshot_bidir: 0 },
    { features: 4096 },
    { acc_1G: 0 },
  ]
  for (const override of overrides) {
    const log = decode(flight(samples, { ...metadata, ...override }, bidirectional))[0]
    expect(log).toBeDefined()
    expect(log?.motorFindings).toBeUndefined()
  }
  for (const s of samples) s['gyroADC[1]'] = 60
  expect(decode(flight(samples, metadata, bidirectional))[0]?.motorFindings).toBeUndefined()
})

function lowPower() {
  return rotations(450).map(
    (row): Sample => ({
      ...row,
      'rcCommand[0]': 1,
      'rcCommand[1]': -1,
      'rcCommand[2]': 1,
      'rcCommand[3]': 1060,
      'motor[0]': 780,
      'motor[1]': 400,
      'motor[2]': 350,
      'motor[3]': 130,
    }),
  )
}

it('keeps intact 5 ms motor data and rejects a gap one microsecond longer', () => {
  for (const step of [4999, 5000, 5001]) {
    const samples = lowPower()
      .slice(0, 200)
      .map((s, i) => ({ ...s, time: 5000000 + i * step }))
    const log = decode(flight(samples, metadata, bidirectional))[0]
    expect(log).toBeDefined()
    expect(log?.lowGas?.to).toBe(step <= 5000 ? 0.9 : undefined)
  }
})

it('retains the longest complete low-power split, separate from a motor speed alert', () => {
  const log = decode(flight(lowPower(), metadata, bidirectional))[0]
  expect(log?.lowGas).toMatchObject({ from: 0, to: 0.8, high: 1, low: 4 })
  expect(log?.lowGas?.gas).toBeCloseTo(0.06)
  expect(log?.lowGas?.highOutput).toBeCloseTo((780 - 48) / 1999)
  expect(log?.lowGas?.lowOutput).toBeCloseTo((130 - 48) / 1999)
  expect(log?.motorFindings).toBeUndefined()
})

it('does not join low-power episodes across input, a changed pair or missing motor data', () => {
  for (const [field, value] of [
    ['rcCommand[0]', 11],
    ['rcCommand[1]', -20],
    ['rcCommand[2]', 15],
    ['rcCommand[3]', 1200],
    ['rcCommand[3]', 1000],
    ['gyroADC[2]', 21],
    ['accSmooth[2]', 4500],
    ['eRPM[2]', 0],
  ] as const) {
    const samples = lowPower().slice(0, 350)
    const row = samples[160]
    if (row) row[field] = value
    expect(decode(flight(samples, metadata, bidirectional))[0]?.lowGas, field).toBeUndefined()
  }
  const swapped = lowPower().slice(0, 350)
  for (const sample of swapped.slice(150, 200)) sample['motor[3]'] = 900
  expect(decode(flight(swapped, metadata, bidirectional))[0]?.lowGas).toBeUndefined()
  const samples = lowPower().map((row) => ({ ...row, 'motor[0]': 448, 'motor[3]': 300 }))
  expect(decode(flight(samples, metadata, bidirectional))[0]?.lowGas).toBeUndefined()
  expect(
    decode(flight(lowPower(), { ...metadata, dshot_bidir: 0 }, bidirectional))[0]?.lowGas,
  ).toBeUndefined()
})

it('stops at the first acceleration peak', () => {
  const samples = lowPower()
  const hit = samples[305]
  if (hit) hit['accSmooth[2]'] = 5000
  const log = decode(flight(samples, metadata, bidirectional))[0]
  expect(log?.lowGas).toMatchObject({ from: 0, to: 0.6, high: 1, low: 4 })
})

it('preserves the last fully observed low-throttle bin before a lost rpm or an impact', () => {
  for (const [field, value] of [
    ['eRPM[2]', 0],
    ['accSmooth[2]', 5000],
  ] as const) {
    for (const index of [199, 200]) {
      const samples = lowPower().slice(0, 250)
      const row = samples[index]
      if (row) row[field] = value
      const log = decode(flight(samples, metadata, bidirectional))[0]
      if (index === 200) expect(log?.lowGas).toMatchObject({ from: 0, to: 0.4 })
      else expect(log?.lowGas).toBeUndefined()
    }
  }
})

const launchHeader = {
  ...metadata,
  'Field S name': 'flightModeFlags,stateFlags,failsafePhase,rxSignalReceived,rxFlightChannelsValid',
  'Field S predictor': '0,0,0,0,0',
  levelPID: '50,75,75',
}
function launchLog(alter?: (rows: Sample[]) => void, options: Settings = {}, flags = 3, status = [0, 1, 1]) {
  const rows = lowPower().map((row) => ({ ...row, 'setpoint[0]': 4, 'setpoint[1]': 2 }))
  const samples = [...Array.from({ length: 600 }, () => ({ ...rows[0], 'rcCommand[3]': 1000 })), ...rows]
  const data = rotations(samples.length).map((clock, i) => ({
    ...clock,
    ...samples[i],
    time: clock.time ?? 0,
    loopIteration: clock.loopIteration ?? 0,
  }))
  alter?.(data)
  const parts = flight(data, { ...launchHeader, ...options }, bidirectional)
  parts.splice(2, 0, [...text('S'), ...unsigned(flags), 0, ...three(status)])
  return parts
}

it('keeps only the simulated lean and the first gas time from a stable ANGLE launch', () => {
  const result = decode(launchLog())[0]
  expect(result?.hoverSeed).toMatchObject({ roll: 8, pitch: -4 })
  expect(result?.hoverSeed?.start).toBeCloseTo(1.2)
  expect(result?.rows.every((r) => !('motors' in r) && !('setpoint' in r))).toBe(true)
  expect(decode(launchLog(undefined, { levelPID: '40,60,60' }))[0]?.hoverSeed).toMatchObject({
    roll: 10,
    pitch: -5,
  })
})

it('does not infer an initial lean if the log starts after the first frame', () => {
  const clipped = launchLog((rows) => {
    for (const row of rows) row.loopIteration = (row.loopIteration ?? 0) + INTERVAL
  })
  const log = decode(clipped)[0]
  expect(log?.lowGas).toBeDefined()
  expect(log?.hoverSeed).toBeUndefined()
})

it('requires a clean, stationary start in the known unscaled format', () => {
  for (const [field, value] of [
    ['rcCommand[0]', 20],
    ['rcCommand[3]', 1002],
    ['gyroADC[2]', 6],
    ['accSmooth[2]', 1650],
    ['setpoint[0]', 3],
    ['eRPM[1]', 0],
  ] as const) {
    const damaged = decode(
      launchLog((rows) => {
        const r = rows[400]
        if (r) r[field] = value
      }),
    )[0]
    expect(damaged?.lowGas).toBeDefined()
    expect(damaged?.hoverSeed, field).toBeUndefined()
  }
  for (const parts of [
    launchLog(undefined, { levelPID: '0,1,1' }),
    launchLog(undefined, { 'Firmware revision': 'Betaflight 4.4.2' }),
    launchLog(undefined, { 'Field S predictor': '1,0,0,0,0' }),
    launchLog(undefined, {}, 1),
    launchLog(undefined, {}, 3, [1, 1, 1]),
    launchLog(undefined, {}, 3, [0, 0, 1]),
    launchLog((rows) => {
      for (const r of rows) r['setpoint[0]'] = 11
    }),
    launchLog((rows) => {
      const r = rows[610]
      if (r) r['rcCommand[3]'] = 1000
    }),
  ]) {
    const log = decode(parts)[0]
    expect(log?.lowGas).toBeDefined()
    expect(log?.hoverSeed).toBeUndefined()
  }
  const change = launchLog()
  change.splice(405, 0, [...text('S'), 1, 0, ...three([0, 1, 1])])
  expect(decode(change)[0]?.hoverSeed).toBeUndefined()
})
