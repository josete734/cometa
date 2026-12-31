import { attitude } from './blackbox-bits'
import type { SessionPage } from './decode-log'
import {
  type DecodedLog,
  LOG_BYTES,
  LOG_GAP,
  LOG_SESSIONS,
  type LogChannel,
  LogCollector,
  type LogRow,
} from './flightlog'

const MAX_LINE = 16 * 1024
const MAX_COLUMNS = 256
const CHUNK = 64 * 1024
const WRAP_US = 2 ** 32
const RAD_PER_DEG = Math.PI / 180

const scales = {
  legacy: { normalized: false, resolution: 1 },
  legacy10: { normalized: false, resolution: 10 },
  scaled: { normalized: true, resolution: 1 },
  scaled10: { normalized: true, resolution: 10 },
}
export type CsvScale = keyof typeof scales

// Keep even a file with millions of empty rows or no line breaks bounded.
function* lines(bytes: Uint8Array) {
  const bom = (bytes[0] ?? 0) * 256 + (bytes[1] ?? 0)
  const decoder = new TextDecoder(bom === 0xfffe ? 'utf-16le' : bom === 0xfeff ? 'utf-16be' : 'utf-8')
  let tail = ''
  for (let start = 0; start < bytes.length; start += CHUNK) {
    const end = start + CHUNK
    const text = decoder.decode(bytes.subarray(start, end), { stream: end < bytes.length })
    const parts = (tail + text).split(/\r\n?|\n/)
    tail = (parts.pop() ?? '').slice(0, MAX_LINE + 1)
    for (const part of parts) if (part.length) yield part
  }
  if (tail) yield tail
}

// Both exporters write a single physical line per frame. Never repair a bad quote
// by consuming the next frame, which could shift all its column positions.
function fields(line: string, separator: string): string[] | undefined {
  if (!line.includes('"')) return line.split(separator, MAX_COLUMNS + 1)
  const cells: string[] = []
  let start = 0
  let quoted = false
  for (let i = 0; i <= line.length; i++) {
    if (line[i] === '"') quoted = !quoted
    if (quoted || (i < line.length && line[i] !== separator)) continue
    const value = line.slice(start, i).trim()
    if (value.includes('"') && !/^"(?:[^"]|"")*"$/.test(value)) return
    cells.push(value.startsWith('"') ? value.slice(1, -1) : value)
    if (cells.length > MAX_COLUMNS) return
    start = i + 1
  }
  return quoted ? undefined : cells
}

function number(cell: string | undefined, separator: string) {
  if (!cell || cell.length > 40) return NaN
  const value = separator === ',' ? cell.trim() : cell.trim().replace(',', '.')
  return /^[+-]?(?:\d+(?:\.\d*)?|\.\d+)(?:e[+-]?\d+)?$/i.test(value) ? Number(value) : NaN
}

interface Config {
  resolution?: number
  commandScale?: 'raw' | 'csv' | 'unsupported'
  legacy?: boolean
  viewer?: boolean
  centivolts?: boolean
  oldVoltageExport?: boolean
  otherFirmware?: boolean
}

// Only keep unit information from Explorer's key/value preamble.
function metadata(line: string, config: Config) {
  if (/^"?(?:Product|frameIntervalI)"? *[,;\t]/i.test(line)) return true
  const entry =
    /^(?:H )?"?(blackbox_high_resolution|rc_command_scale|firmwareVersion|firmware revision|firmwareType)"? *([,;\t:]) *"?([^"]+)/i.exec(
      line,
    )
  if (!entry) return false
  const key = entry[1]?.toLowerCase()
  const value = entry[3]?.trim()
  if (key === 'blackbox_high_resolution') {
    const resolution = value === '1' ? 10 : value === '0' ? 1 : 0
    config.resolution = config.resolution == null || config.resolution === resolution ? resolution : 0
  } else if (key === 'rc_command_scale') {
    const mode = entry[2] === ':' ? 'raw' : 'csv'
    config.commandScale =
      value === '1000' && (!config.commandScale || config.commandScale === mode) ? mode : 'unsupported'
  } else if (key === 'firmwaretype') {
    config.viewer = true
    config.otherFirmware = value !== '3' && value?.toLowerCase() !== 'betaflight'
  } else {
    if (key === 'firmwareversion') config.viewer = true
    // Betaflight 4.0+ records centivolts. Older exports use other scales.
    const version = /^(?:Betaflight\s+)?(\d+)\.(\d+)\b/i.exec(value ?? '')
    const major = Number(version?.[1])
    const minor = Number(version?.[2])
    config.centivolts = major >= 4
    config.oldVoltageExport = version ? major < 4 || (major === 4 && minor < 3) : undefined
    config.legacy = (major >= 3 && major < 2026) || (major === 2026 && minor < 12)
  }
  return true
}

type Channel = LogChannel | 't'
type Conversion = [key: Channel, divisor?: number, zero?: number]

function units(config: Config, choice?: CsvScale) {
  const manual = choice && Object.hasOwn(scales, choice) ? scales[choice] : undefined
  // Betaflight App 2026.12 converts frames to legacy units BEFORE exporting
  // them, but copies rc_command_scale into the CSV (betaflight-app#5739).
  // A raw header or blackbox_decode's separate headers table has no such conversion.
  const normalized = config.commandScale
    ? config.commandScale === 'raw' || !config.viewer
    : config.legacy
      ? false
      : manual?.normalized
  return { ...config, normalized, resolution: config.resolution ?? manual?.resolution }
}

// Explorer adds heading[0..2] in radians. blackbox_decode --simulate-imu
// writes roll/pitch/heading in degrees, with optional unit suffixes.
function conversion(field: string, config: ReturnType<typeof units>): Conversion | undefined {
  const match = /^([a-z]+(?:\[\d\])?)\s*(?:\(([^)]+)\)|\[([^\]]+)\])?$/.exec(field)
  if (!match) return
  const unit = (match[2] ?? match[3] ?? '').trim().replace(/[µμ]/g, 'u').replace('°', 'deg')
  switch (match[1]) {
    case 'time':
      if (unit === 's') return ['t', 1]
      if (unit === 'ms') return ['t', 1e3]
      if (unit === '' || unit === 'us') return ['t', 1e6]
      return
    case 'rccommand[0]':
    case 'rccommand[1]':
    case 'rccommand[2]':
    case 'rccommand[3]': {
      if (unit && unit !== 'us') return
      if (config.commandScale === 'unsupported' || config.resolution === 0) return
      const axis = match[1].at(-2)
      const key = axis === '0' ? 'roll' : axis === '1' ? 'pitch' : axis === '2' ? 'yaw' : 'gas'
      const { resolution, normalized } = config
      if (!resolution || normalized == null) return [key]
      if (key === 'gas') return [key, 1000 * resolution, normalized ? 0 : 1000 * resolution]
      return [key, (key === 'yaw' ? -1 : 1) * (normalized ? 1000 : 500) * resolution]
    }
    case 'gyroadc[0]':
    case 'gyroadc[1]':
    case 'gyroadc[2]': {
      if (unit && unit !== 'deg/s' && unit !== 'rad/s') return
      const axis = match[1].at(-2)
      const key = axis === '0' ? 'gx' : axis === '1' ? 'gy' : 'gz'
      if (unit) return [key, unit === 'rad/s' ? RAD_PER_DEG : 1]
      if (config.resolution === 0) return
      return [key, config.resolution]
    }
    case 'heading[0]':
    case 'heading[1]':
    case 'heading[2]':
    case 'roll':
    case 'pitch':
    case 'heading': {
      const name = match[1]
      if (unit && unit !== 'deg' && unit !== 'rad') return
      const scale = unit === 'rad' || (!unit && name.includes('[')) ? RAD_PER_DEG : 1
      if (name === 'roll' || name === 'heading[0]') return ['bank', scale]
      if (name === 'pitch' || name === 'heading[1]') return ['tilt', -scale]
      return ['heading', scale]
    }
    case 'vbatlatest':
      if (unit === 'v') return ['volts', 1]
      if (unit === 'mv') return ['volts', 1000]
      if (unit === 'cv' || (!unit && config.centivolts)) return ['volts', 100]
  }
}

type Quaternion = [number, number, number]

function quaternionColumns(names: string[]): Quaternion | undefined {
  const indices: Quaternion = [
    names.indexOf('imuquaternion[0]'),
    names.indexOf('imuquaternion[1]'),
    names.indexOf('imuquaternion[2]'),
  ]
  if (!indices.includes(-1)) return indices
}

function readAttitude(cells: string[], [i, j, k]: Quaternion, separator: string) {
  // Both exporters preserve the three signed fixed-point components. They
  // are independent of the high-resolution flag used by rcCommand and gyroADC.
  const x = number(cells[i], separator)
  const y = number(cells[j], separator)
  const z = number(cells[k], separator)
  if (!Number.isInteger(x) || !Number.isInteger(y) || !Number.isInteger(z)) return
  if (Math.max(Math.abs(x), Math.abs(y), Math.abs(z)) > 32767) return
  return attitude(x, y, z)
}

function header(line: string, config: Config, choice?: CsvScale) {
  const calibration = units(config, choice)
  for (const separator of [',', ';', '\t']) {
    if (!line.includes(separator)) continue
    const names = fields(line, separator)?.map((cell) => cell.trim().toLowerCase())
    if (!names || names.length > MAX_COLUMNS) continue
    if (
      !names.some((name) => /^time(?:\s*(?:\([^)]+\)|\[[^\]]+\]))?$/.test(name)) ||
      !names.some((name) =>
        /^(?:loopiteration$|rccommand\[|gyroadc\[|imuquaternion\[|heading\[|vbatlatest\b)/.test(name),
      )
    )
      continue
    const columns = new Map<Channel, { index: number; divisor?: number; zero?: number }>()
    const duplicates = new Set<Channel>()
    names.forEach((name, index) => {
      const spec = conversion(name, calibration)
      if (!spec) return
      const [key, divisor, zero] = spec
      if (columns.has(key)) duplicates.add(key)
      columns.set(key, { index, divisor, zero })
    })
    for (const key of duplicates) columns.delete(key)
    const components = names.filter((name) => name.startsWith('imuquaternion[')).length
    const quaternion = components === 3 ? quaternionColumns(names) : undefined
    if (components) {
      // Never patch a missing or corrupt quaternion with an exporter's IMU estimate.
      columns.delete('bank')
      columns.delete('tilt')
      columns.delete('heading')
    }
    const time = columns.get('t')
    columns.delete('t')
    // Keep the table's position even when its clock or firmware is unsupported.
    return {
      separator,
      width: names.length,
      time:
        time?.divisor && !config.otherFirmware ? { index: time.index, scale: 1e6 / time.divisor } : undefined,
      columns,
      quaternion,
      loop: names.indexOf('loopiteration'),
      decoder: !config.viewer && (config.oldVoltageExport != null || names.includes('loopiteration')),
      oldVoltageExport: config.oldVoltageExport,
    }
  }
}

/** Betaflight Blackbox Explorer and blackbox_decode exports only. */
export function decodeCsv(bytes: Uint8Array, choice?: CsvScale): DecodedLog[] {
  return decodeCsvFile(bytes, choice).logs
}

// A command-only file can require a choice before even one session is usable.
export function decodeCsvFile(bytes: Uint8Array, choice?: CsvScale, page?: SessionPage) {
  const file: { logs: DecodedLog[]; needsScale?: boolean } = { logs: [] }
  if (bytes.length > LOG_BYTES) return file
  let config: Config = {}
  let format: ReturnType<typeof header>
  let collector: LogCollector | undefined
  let previous = -1
  let lastLoop = NaN
  let wrap = 0
  let skipped = 0
  let gap = false
  let needsScale = false
  let unreliableVoltage = false
  let samples = 0

  function begin() {
    if (!format || (page && !page.next())) return
    if (format.time && (format.columns.size || format.quaternion)) collector = new LogCollector()
  }

  function finish() {
    const result = collector?.finish(skipped)
    if (result && unreliableVoltage) result.unreliableVoltage = true
    if (
      result &&
      !format?.quaternion &&
      result.rows.some((row) => row.bank != null || row.tilt != null || row.heading != null)
    ) {
      result.estimatedAttitude = true
    }
    if (needsScale && samples >= 2) {
      file.needsScale = true
      if (result) result.needsScale = true
    }
    if (result) {
      page?.keep()
      file.logs.push(result)
    }
    collector = undefined
    previous = -1
    lastLoop = NaN
    wrap = 0
    skipped = 0
    gap = false
    needsScale = false
    unreliableVoltage = false
    samples = 0
  }

  for (const line of lines(bytes)) {
    if (line.length <= MAX_LINE && !/^[0-9+-]/.test(line)) {
      const trimmed = line.trimStart()
      if (!trimmed) continue
      if (metadata(trimmed, config)) {
        if (format) finish()
        format = undefined
        if (!page && file.logs.length >= LOG_SESSIONS) return file
        continue
      }
      if (
        /\btime\b/i.test(line) &&
        /loopIteration|rcCommand\[|gyroADC\[|imuQuaternion\[|heading\[|vbatLatest\b/i.test(line)
      ) {
        if (format) finish()
        if (!page && file.logs.length >= LOG_SESSIONS) return file
        format = header(line, config, choice)
        begin()
        config = {}
        continue
      }
    }
    if (!format?.time) continue
    const { separator, width, time, columns, loop, quaternion } = format
    const cells = line.length <= MAX_LINE ? fields(line, separator) : undefined
    const timestamp = number(cells?.[time.index], separator)
    const us = Math.round(timestamp * time.scale)
    if (!cells || cells.length !== width || !Number.isSafeInteger(us) || timestamp < 0 || us === previous) {
      skipped++
      gap = true
      continue
    }
    const iteration = number(cells[loop], separator)
    if (us < previous) {
      if (previous < WRAP_US && previous > WRAP_US - 10e6 && us < 10e6 && !(iteration < lastLoop)) {
        wrap += WRAP_US
      } else if (
        us === 0 ||
        (iteration === 0 && lastLoop > 0) ||
        (!(iteration >= lastLoop) && previous - us > LOG_GAP * 1e6)
      ) {
        finish()
        if (!page && file.logs.length >= LOG_SESSIONS) return file
        begin()
      } else {
        skipped++
        gap = true
        continue
      }
    }
    previous = us
    lastLoop = iteration
    // Even outside the requested page, check the clock for recorder restarts.
    if (!collector || collector.full) continue
    const row: LogRow = { t: (us + wrap) / 1e6 }
    if (gap) row.gap = true
    gap = false
    let omitted = false
    const orientation = quaternion && readAttitude(cells, quaternion, separator)
    if (orientation) Object.assign(row, orientation)
    let measured = !!orientation
    for (const [key, { index, divisor, zero = 0 }] of columns) {
      const amount = number(cells[index], separator)
      if (!Number.isFinite(amount)) continue
      // blackbox_decode prints mV as raw × 100 and pre-4.3 V as raw ÷ 10
      // even when a 4.x log stores centivolts. Unknown-version one-decimal
      // exports are ambiguous. Never infer a battery size to repair them.
      if (
        key === 'volts' &&
        format.decoder &&
        (divisor === 1000 ||
          (divisor === 1 && (format.oldVoltageExport ?? /[.,]\d\s*$/.test(cells[index] ?? ''))))
      ) {
        unreliableVoltage = true
        continue
      }
      if (divisor == null) {
        // 1500 can mean 50% legacy throttle or 15% with the new units at 10x.
        // Values are only a plausibility check, never a way to pick a scale.
        if (
          key === 'gas'
            ? amount >= 0 && amount <= 20000
            : Math.abs(amount) <= (key.startsWith('g') ? 100000 : 10000)
        )
          omitted = true
        continue
      }
      row[key] = (amount - zero) / divisor || 0
      measured = true
    }
    if (measured || omitted) samples++
    if (omitted) needsScale = true
    if (measured || !omitted) collector.push(row)
    else gap = true
  }
  finish()
  return file
}
