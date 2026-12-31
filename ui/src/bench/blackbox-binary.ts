import { attitude, BitReader, type Block, blocks } from './blackbox-bits'
import type { SessionPage } from './decode-log'
import { type DecodedLog, LOG_BYTES, LOG_SESSIONS, LogCollector, type LogRow } from './flightlog'
import { levelGain } from './hover-seed'
import { MotorReview } from './motor-review'

// Flights recorded by Betaflight 4.0 or later, read from what the firmware writes (src/main/blackbox).
//
// A text header describes the fields. Then come frames with no length and no checksum: an I frame
// with whole values every 32 ms, and P frames that only hold changes. One lost byte bends every value
// up to the next I frame, and the result can still look like a stick movement. So the P frames of a
// group are used only when the next I frame shows that none of them is missing.

const encode = (text: string) => new TextEncoder().encode(text)
const TITLE = encode('H Product:Blackbox flight data recorder by Nicholas Sherlock\n')
const END_OF_LOG = encode('End of log\0')
const latin1 = new TextDecoder('latin1')

const HEADER = 0x48 // H
const INTRA = 0x49 // I
const INTER = 0x50 // P
const EVENT = 0x45 // E

const MAX_LINE = 4096
const MAX_HEADER = 64 * 1024
const MAX_FIELDS = 128
const MAX_INTERVAL = 1024
/** Time between I frames, whatever the speed of the loop. */
const INTRA_US = 32_000
/** Longest stretch of damage that is crossed. Beyond it, what follows may belong to another flight. */
const MAX_HOLE_US = 2_000_000
/** Filters push real sticks up to 1.5 % past their end. This far out, it is damage. */
const MAX_TRAVEL = 1.1
/** Degrees per second. No gyro that Betaflight supports measures more than 4000. */
const MAX_RATE = 4500

// Field predictors, by their number in the header.
const PREVIOUS = 1
const AVERAGE_2 = 3
const MOTOR_0 = 5
const VBATREF = 9
const MINMOTOR = 11
const FEATURE_3D = 1 << 12

/** The fields that are rebuilt, in the order `toRow` takes them, and then every motor. The rest only
 * mark where a frame ends. */
const FIELDS = [
  ...['rcCommand[0]', 'rcCommand[1]', 'rcCommand[2]', 'rcCommand[3]'],
  ...['gyroADC[0]', 'gyroADC[1]', 'gyroADC[2]', 'vbatLatest'],
  ...['imuQuaternion[0]', 'imuQuaternion[1]', 'imuQuaternion[2]', 'amperageLatest'],
]

/** The only header lines that are kept. Others can name the pilot, the aircraft or the place. */
const USED =
  /^(?:Field (?:[IS] (?:name|predictor)|P predictor|[IPSGH] encoding)|levelPID|Data version|Firmware revision|[IP] interval|P ratio|vbatref|features|motorOutput|gyro_scale|blackbox_high_resolution|rc_command_scale|dshot_bidir|motor_poles|acc_1G)$/

type SourceRow = LogRow & { motors?: number[] }

interface Format {
  review?: MotorReview
  slow?: (fields: number[]) => void
  /** Where the frames start. */
  at: number
  frames: Map<number, Block[]>
  columns: { at: number; reference: number; average: boolean; onFirst: boolean }[]
  /** Column of the first motor, or -1. */
  motor: number
  interval: number
  /** Frames in a whole group: the I frame and the P frames behind it. */
  due: number
  /** Undefined when no radio or no gyro can have given those values. */
  toRow: (values: number[], us: number) => SourceRow | undefined
}

/** An I or P frame. `values` follows FIELDS, in the recorder's units. */
interface Frame {
  time: number
  values: number[]
}

function readFormat(bytes: Uint8Array, start: number, end: number): Format | undefined {
  const lines = new Map<string, string>()
  let at = start
  while (at < end && bytes[at] === HEADER && bytes[at + 1] === 0x20) {
    if (at - start > MAX_HEADER) return
    const length = bytes.subarray(at, Math.min(end, at + MAX_LINE)).indexOf(0x0a)
    if (length < 0) return
    const line = latin1.decode(bytes.subarray(at + 2, at + length))
    const colon = line.indexOf(':')
    const name = line.slice(0, colon)
    if (USED.test(name)) lines.set(name, line.slice(colon + 1))
    at += length + 1
  }
  const number = (name: string) => Number(/^\d{1,9}$/.exec(lines.get(name) ?? '')?.[0] ?? NaN)
  const numbers = (name: string) => {
    const list = lines.get(`Field ${name}`) ?? ''
    return /^\d+(?:,\d+)*$/.test(list) ? list.split(',').map(Number) : []
  }

  // Other firmware shares the format but not the units.
  const version = /^Betaflight (\d+)\./.exec(lines.get('Firmware revision') ?? '')
  if (number('Data version') !== 2 || !(Number(version?.[1]) >= 4)) return

  const frames = new Map<number, Block[]>()
  for (const type of 'IPSGH') {
    const encodings = numbers(`${type} encoding`)
    const layout = blocks(encodings)
    if (!layout || encodings.length > MAX_FIELDS) return
    if (layout.length) frames.set(type.charCodeAt(0), layout)
  }
  const names = lines.get('Field I name')?.split(',') ?? []
  const lists = ['I encoding', 'I predictor', 'P encoding', 'P predictor'].map(numbers)
  if (lists.some((list) => list.length !== names.length)) return
  // Every version starts with the loop count and the clock, stored this way.
  if (names[0] !== 'loopIteration' || names[1] !== 'time') return
  if (lists.map((list) => list.slice(0, 2).join()).join(' ') !== '1,1 0,0 9,0 6,2') return

  const interval = number('I interval')
  const step = number('P interval')
  if (!(interval > 0 && interval <= MAX_INTERVAL && step >= 0)) return
  // Zero means no P frames. But up to 4.2 it is also what the division gives in a loop slower than 1 kHz,
  // and then there is one in every loop.
  const every = step || (number('P ratio') > 0 ? 1 : interval)

  const output = /^(\d{1,5}),(\d{1,5})$/.exec(lines.get('motorOutput') ?? '')
  const low = Number(output?.[1])
  const high = Number(output?.[2])
  // In 3D the idle sits half way, so the output says nothing about the effort.
  const motors = number('features') & FEATURE_3D ? [] : names.filter((name) => /^motor\[\d\]$/.test(name))
  const [, whole = [], , change = []] = lists
  const references: Record<number, number> = {
    0: 0,
    [VBATREF]: number('vbatref'),
    [MINMOTOR]: low,
    [MOTOR_0]: low,
  }
  const poles = number('motor_poles')
  const oneG = number('acc_1G')
  const extra = ['eRPM[0]', 'eRPM[1]', 'eRPM[2]', 'eRPM[3]', 'accSmooth[0]', 'accSmooth[1]', 'accSmooth[2]']
  const gain = levelGain(lines)
  let angle = false
  const review =
    number('dshot_bidir') === 1 &&
    poles >= 2 &&
    poles <= 48 &&
    poles % 2 === 0 &&
    oneG > 0 &&
    oneG <= 32768 &&
    low === 48 &&
    high === 2047 &&
    motors.join() === 'motor[0],motor[1],motor[2],motor[3]' &&
    extra.every((name) => names.includes(name))
      ? new MotorReview(poles, oneG, gain)
      : undefined
  if (review && gain) extra.push('setpoint[0]', 'setpoint[1]')
  const columns = [...FIELDS, ...motors, ...(review ? extra : [])].map((field) => {
    const at = names.indexOf(field)
    const known = change[at] === PREVIOUS || change[at] === AVERAGE_2
    return {
      at: known ? at : -1,
      reference: references[whole[at] ?? 0] ?? NaN,
      average: change[at] === AVERAGE_2,
      onFirst: whole[at] === MOTOR_0,
    }
  })

  const fine = lines.get('blackbox_high_resolution') === '1' ? 10 : 1
  // From 2026.12 sticks are stored as fractions. Before, as microseconds: 500 each way, and 1000 to 2000.
  const fraction = lines.has('rc_command_scale') ? number('rc_command_scale') : undefined
  const stick = fine * (fraction ?? 500)
  const throttle = fine * (fraction ?? 1000)
  const idle = fraction == null ? fine * 1000 : 0
  const gyro = lines.get('gyro_scale') === '0x3f800000' ? fine : NaN

  // The predictor uses NaN for an absent column or an unknown scale. Keep
  // those out of the out-of-range count without hiding a bad reading.
  const recorded = (value: number) => (Number.isNaN(value) ? undefined : value)

  function toRow(values: number[], us: number): SourceRow | undefined {
    const [
      a = NaN,
      b = NaN,
      c = NaN,
      d = NaN,
      gx = NaN,
      gy = NaN,
      gz = NaN,
      v = NaN,
      x = NaN,
      y = NaN,
      z = NaN,
      amps = NaN,
    ] = values
    const roll = a / stick
    const pitch = b / stick
    // Recorded with left positive. shortcut: a pilot who sets yaw_control_reversed gets it mirrored,
    // and the header does not say so. Read it from there if a version starts writing it.
    const yaw = 0 - c / stick
    const gas = (d - idle) / throttle
    // Test axes separately so one missing field cannot mask a corrupt sibling.
    if (
      Math.abs(roll) > MAX_TRAVEL ||
      Math.abs(pitch) > MAX_TRAVEL ||
      Math.abs(yaw) > MAX_TRAVEL ||
      Math.abs(2 * gas - 1) > MAX_TRAVEL ||
      Math.abs(gx) > MAX_RATE * gyro ||
      Math.abs(gy) > MAX_RATE * gyro ||
      Math.abs(gz) > MAX_RATE * gyro
    )
      return
    let most = motors.length ? 0 : NaN
    let least = motors.length ? 1 : NaN
    for (let k = FIELDS.length; k < FIELDS.length + motors.length; k++) {
      // Stopped, a motor is below its idle.
      const effort = Math.max(0, ((values[k] ?? NaN) - low) / (high - low))
      most = Math.max(most, effort)
      least = Math.min(least, effort)
    }
    // Zero volts is what the firmware stores when it has no reading.
    const row: SourceRow = {
      t: us / 1e6,
      roll: recorded(roll),
      pitch: recorded(pitch),
      yaw: recorded(yaw),
      gas: recorded(gas),
      gx: recorded(gx / gyro),
      gy: recorded(gy / gyro),
      gz: recorded(gz / gyro),
      volts: v === 0 ? undefined : recorded(v / 100),
      amps: recorded(amps / 100),
      most: recorded(most),
      least: recorded(least),
    }
    if (review) {
      row.motors = values.slice(FIELDS.length)
      // Capture the slow state of this frame, before the next I frame
      // validates the batch. The next group can have different switches.
      if (gain) row.motors.push(Number(angle))
    }
    return Number.isNaN(x) ? row : { ...row, ...attitude(x, y, z) }
  }
  const motor = names.indexOf('motor[0]')
  function slow(fields: number[]) {
    // Accept ARM + ANGLE alone, idle failsafe, valid signal and channels.
    angle = fields[0] === 3 && fields[2] === 0 && fields[3] === 1 && fields[4] === 1
  }
  return {
    review,
    slow: gain ? slow : undefined,
    at,
    frames,
    columns,
    motor,
    interval,
    due: Math.ceil(interval / every),
    toRow,
  }
}

function decodeSession(
  bytes: Uint8Array,
  start: number,
  stop: number,
  details: boolean,
): DecodedLog | undefined {
  const format = readFormat(bytes, start, stop)
  if (!format) return
  const { frames, columns, motor, interval, due, toRow, review, slow } = format
  let end = stop
  // Erased flash is not damage.
  while (end > format.at && bytes[end - 1] === 0xff) end--

  const collector = new LogCollector()
  const reader = new BitReader(bytes, format.at, end)
  const raw: number[] = []
  /** The last I frame that made sense. The next one has to agree with it. */
  let anchor: { iteration: number; time: number } | undefined
  /** Two I frames have agreed. Until then nothing is used. */
  let trusted = false
  // A resynchronised start can still yield a useful trace, but it no
  // longer establishes which positive throttle input was the first one.
  let intactStart = true
  /** The group of the anchor, waiting for the next I frame. */
  let rows: SourceRow[] = []
  /** The two frames that a P frame builds on. */
  let last: Frame | undefined
  let older: Frame | undefined
  let resume: { iteration: number; time: number } | undefined
  /** Microseconds, without the turnover of the recorder's clock every 71.6 minutes. */
  let clock = 0
  let pace = INTRA_US
  let synced = true
  let closed = false
  let strayed = false
  let skipped = 0
  let disarm: number | undefined
  /** Frames of this group that were damaged or given up because of it. */
  let lost = 0
  /** Bytes that may be read again after damage. Pure noise takes a quarter of this. */
  let budget = end - format.at

  const send = () => {
    for (const row of rows) {
      collector.push(row)
      if (!collector.full && row.motors) review?.push(row, row.motors)
    }
  }

  function rebuild(time: number, guess: (column: Format['columns'][number], k: number) => number): Frame {
    const values = columns.map((column, k) => {
      const value = (raw[column.at] ?? NaN) + guess(column, k)
      // They are all 16 bits in the firmware.
      if (value < -0x8000 || value > 0xffff) {
        // Bad optional RPM/accelerometer data must not discard a valid control trace.
        if (review && k >= FIELDS.length + 4) return NaN
        reader.bad = true
      }
      return value
    })
    return { time, values }
  }

  function intra(): boolean {
    const iteration = raw[0] ?? 0
    const time = raw[1] ?? 0
    if (iteration % interval) return false
    const steps = anchor ? (iteration - anchor.iteration) / interval : 0
    const elapsed = anchor ? (time - anchor.time) >>> 0 : 0
    const resumed = resume?.iteration === iteration && resume.time === time
    const agrees =
      resumed ||
      (steps === 1
        ? elapsed > INTRA_US / 2 && elapsed < INTRA_US * 4
        : steps > 1 && elapsed < MAX_HOLE_US && Math.abs(elapsed - steps * pace) < pace / 2 + elapsed / 8)
    if (trusted && !agrees) {
      strayed = true
      return false
    }
    // Below its idle, the first motor is stored without its sign.
    const first = (raw[motor] ?? 0) | 0
    if (motor >= 0) raw[motor] = first
    const frame = rebuild(time, (column) => column.reference + (column.onFirst ? first : 0))
    const now = agrees && anchor ? clock + elapsed : time
    const row = toRow(frame.values, now)
    if (reader.bad || !row) return false

    let whole = false
    if (!agrees) {
      if (iteration !== 0 || rows.length || lost || anchor) intactStart = false
      skipped += rows.length + lost
      rows = []
    } else if (resumed) {
      skipped += lost
    } else {
      whole = steps === 1 && rows.length === due && (time - (last?.time ?? time)) >>> 0 <= elapsed
      // Frames went missing without a trace, and any P frame may come after the hole.
      if (!whole) rows.length = Math.min(rows.length, 1)
      skipped += steps * due - rows.length
      pace = elapsed / steps
    }
    send()
    row.gap = !whole
    rows = [row]
    anchor = { iteration, time }
    clock = now
    trusted = agrees
    strayed = false
    lost = 0
    last = frame
    older = frame
    return true
  }

  function inter(): boolean {
    // Without its I frame, or past the time of the next one, a P frame has nothing to build on.
    if (!last || !older || !anchor || rows.length >= due) return false
    const [one, two] = [last, older]
    const time = ((raw[1] ?? 0) + 2 * one.time - two.time) >>> 0
    const elapsed = (time - one.time) >>> 0
    if (elapsed === 0 || elapsed > INTRA_US * 4) return false
    const frame = rebuild(time, (column, k) => {
      const previous = one.values[k] ?? NaN
      return column.average ? Math.trunc((previous + (two.values[k] ?? NaN)) / 2) : previous
    })
    const row = toRow(frame.values, clock + ((time - anchor.time) >>> 0))
    if (reader.bad || !row) return false
    rows.push(row)
    older = last
    last = frame
    return true
  }

  /** Only the end and a resume are worth looking for among damaged bytes. */
  function event(): boolean {
    const type = reader.byte()
    if (type === 255) {
      closed = END_OF_LOG.every((byte) => reader.byte() === byte)
      return closed
    }
    const numbers = []
    if (type === 0 || type === 15) numbers.push(reader.unsigned())
    else if (type === 14 || type === 30) numbers.push(reader.unsigned(), reader.unsigned())
    else if (type !== 13) return false
    else if (reader.byte() < 128) reader.signed()
    else for (let k = 0; k < 4; k++) reader.byte()
    if (!intact()) return false
    if (type === 15 && synced) disarm = numbers[0]
    if (type !== 14) return synced
    const [iteration = 0, time = 0] = numbers
    resume = { iteration, time }
    last = undefined
    return true
  }

  /** The frame read well and another one, or the end, comes right after it. */
  function intact() {
    const next = bytes[reader.at] ?? 0
    return !reader.bad && (reader.at >= end || next === EVENT || frames.has(next))
  }

  function frame(type: number): boolean {
    if (type === EVENT) return event()
    const layout = frames.get(type)
    if (!layout) return false
    reader.fields(layout, raw)
    if (!intact()) return false
    if (type === 0x53) slow?.(raw) // S
    if (type === INTRA) return intra()
    return type !== INTER || inter()
  }

  while (reader.at < end && !closed && !collector.full && budget > 0) {
    const from = reader.at
    const type = reader.byte()
    if (synced || type === INTRA || type === EVENT) {
      reader.bad = false
      if (frame(type)) {
        synced = true
        continue
      }
      budget -= reader.at - from
      if (synced) {
        // Cut short, not damaged.
        if (reader.at >= end) break
        // Any P frame may already be bent, and so may an I frame with nothing good after it.
        const kept = rows.length > 1 ? 1 : 0
        lost += rows.length - kept + 1
        rows.length = kept
        synced = false
      }
    }
    reader.at = from + 1
  }

  if (trusted || closed) send()
  const incomplete = !closed || strayed
  const result = collector.finish(skipped + lost, incomplete)
  const observations = review?.findings()
  if (result && observations?.length) result.motorFindings = observations
  if (result && review?.lowGas.best) {
    result.lowGas = review.lowGas.best
    const seed = review.launch?.forSplit(result.lowGas)
    if (seed && intactStart) result.hoverSeed = seed
  }
  if (details && result && !result.limited && incomplete) result.incomplete = true
  // Recording ends with the flight. Without that end, another one may have followed.
  if (result && closed && disarm != null) result.disarm = disarm
  // Flash padding is normal. Anything else before the next recognised
  // header could be an unreadable session, never append it to this flight.
  if (result && closed) {
    for (let i = reader.at; i < end; i++) {
      if (bytes[i] !== 0 && bytes[i] !== 0xff) {
        result.trailing = true
        result.truncated = true
        break
      }
    }
  }
  return result
}

function findSession(bytes: Uint8Array, from: number) {
  for (let at = from; at < bytes.length; at++) {
    let k = 0
    while (k < TITLE.length && bytes[at + k] === TITLE[k]) k++
    if (k === TITLE.length) return at
  }
  return bytes.length
}

/** Without a page, return the first flights with data. With one, count every
 * recorder header, including empty or unsupported sessions, in file order. */
export function decodeBinary(bytes: Uint8Array, page?: SessionPage): DecodedLog[] {
  const logs: DecodedLog[] = []
  if (bytes.length > LOG_BYTES) return logs
  let start = findSession(bytes, 0)
  while (start < bytes.length) {
    const end = findSession(bytes, start + TITLE.length)
    if (!page || page.next()) {
      const log = decodeSession(bytes, start, end, !!page)
      if (log) {
        page?.keep()
        logs.push(log)
        if (!page && logs.length >= LOG_SESSIONS) break
      }
    }
    start = end
  }
  return logs
}
