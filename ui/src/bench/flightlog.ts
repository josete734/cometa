/** Only flight measurements leave the decoder. Never pass through headers, IDs, positions or paths. */
export interface LogRow {
  t: number
  /** There is no sample continuity from the previous row. */
  gap?: boolean
  /** Stick demand. Right, forward, right, and absolute throttle, before any comparison. */
  roll?: number
  pitch?: number
  yaw?: number
  gas?: number
  /** Measured attitude in degrees, nose-up and right bank positive. */
  bank?: number
  tilt?: number
  heading?: number
  /** Whole pack voltage, never an estimated cell count. */
  volts?: number
  amps?: number
  /** Output of the motor that works most and of the one that works least, from idle to full. */
  most?: number
  least?: number
  /** Gyroscope, degrees per second, in the logger's axis convention. */
  gx?: number
  gy?: number
  gz?: number
}

export type LogChannel = Exclude<keyof LogRow, 'gap' | 't'>

export interface DecodedLog {
  /** Optional, bounded observations from the original bidirectional DShot samples. */
  hoverSeed?: import('./hover-seed').HoverSeed
  lowGas?: import('./motor-review').LowGasSplit
  motorFindings?: import('./motor-review').MotorFinding[]
  rows: LogRow[]
  /** One-based place in the source file, including skipped sessions. */
  ordinal?: number
  /** Why the aircraft disarmed, by the number of the firmware (flightLogDisarmReason_e). */
  disarm?: number
  truncated: boolean
  /** Ran out of the three-minute analysis window. */
  limited?: boolean
  /** No trustworthy end marker in this part of the recording. */
  incomplete?: boolean
  /** Unrecognised bytes after a valid end, possibly a damaged session. */
  trailing?: boolean
  skipped: number
  /** Rows that kept usable channels but lost at least one invalid measurement. */
  partial?: number
  /** Count stick values that needed endpoint limiting, even between retained rows. */
  clipped?: number
  /** Euler angles from an export may be reconstructed by the viewer. */
  estimatedAttitude?: boolean
  /** Units in some versions of blackbox_decode differ by a factor of ten. */
  unreliableVoltage?: boolean
  /** This CSV lacks enough metadata to recover command and/or gyro units. */
  needsScale?: boolean
}

export const LOG_BYTES = 256 * 1024 * 1024
export const LOG_SESSIONS = 8
export const LOG_SECONDS = 180
export const LOG_HZ = 100
export const LOG_ROWS = LOG_SECONDS * LOG_HZ + 1
export const LOG_GAP = 0.2
const STEP = 1 / LOG_HZ
const EPS = 1e-8

const limits: Record<LogChannel, readonly [number, number]> = {
  roll: [-1, 1],
  pitch: [-1, 1],
  yaw: [-1, 1],
  gas: [0, 1],
  bank: [-360, 360],
  tilt: [-360, 360],
  heading: [-360, 360],
  volts: [0, 120],
  amps: [-400, 700],
  most: [0, 1.01],
  least: [0, 1.01],
  gx: [-10000, 10000],
  gy: [-10000, 10000],
  gz: [-10000, 10000],
}
export const channels = Object.keys(limits) as LogChannel[]

function measurements(input: LogRow, t: number, stats: { clipped: number; partial: number }) {
  const clean: LogRow = { t }
  let any = false
  let partial = false
  for (const key of channels) {
    const v = input[key]
    if (v == null) continue
    if (!Number.isFinite(v)) {
      partial = true
      continue
    }
    const [min, max] = limits[key]
    if (v < min || v > max) {
      // Some receivers travel slightly past nominal endpoints. Limit only
      // control inputs, and report this. Never repair a sensor or infer units.
      const control = key === 'roll' || key === 'pitch' || key === 'yaw' || key === 'gas'
      if (!control || v < min - 0.05 || v > max + 0.05) {
        partial = true
        continue
      }
      clean[key] = Math.min(max, Math.max(min, v))
      stats.clipped++
    } else clean[key] = v
    any = true
  }
  if (any && partial) stats.partial++
  return any ? clean : undefined
}

/** One bounded log at a time. Downsample real observations only, never fill missing channels.
 * A lost I/P frame can occur between two retained samples, so carry the break forward. */
export class LogCollector {
  private start?: number
  private previous?: number
  private rows: LogRow[] = []
  private last?: LogRow
  private broken = false
  private hiddenLoss = false
  private rejected = 0
  private stats = { clipped: 0, partial: 0 }
  private exhausted = false

  get full() {
    return this.exhausted
  }

  push(sample: LogRow) {
    if (this.exhausted) return
    const clock = sample.t
    if (!Number.isFinite(clock) || (this.previous != null && clock <= this.previous)) {
      this.rejected++
      this.broken = true
      return
    }
    const t = clock - (this.start ?? clock)
    if (!Number.isFinite(t) || t > LOG_SECONDS + EPS || this.rows.length >= LOG_ROWS) {
      this.exhausted = true
      return
    }
    const row = measurements(sample, t, this.stats)
    if (!row) {
      this.rejected++
      this.broken = true
      return
    }
    // Missing commands on retained rows are already visible to the reader.
    // Also carry forward a loss hidden between two complete observations.
    const tail = this.rows.at(-1)
    if (this.hiddenLoss && complete(row)) row.gap = true
    if (this.previous != null && (sample.gap || this.broken || clock - this.previous > LOG_GAP + EPS)) {
      this.broken = true
      row.gap = true
    }
    this.start ??= clock
    this.previous = clock
    this.last = row
    if (tail && t - tail.t < STEP - EPS) {
      if (!complete(row) && complete(tail)) this.hiddenLoss = true
      return
    }
    this.rows.push(row)
    this.broken = false
    this.hiddenLoss = false
  }

  finish(skipped = 0, truncated = false): DecodedLog | undefined {
    const { rows, last } = this
    if (last && last !== rows.at(-1) && rows.length < LOG_ROWS) rows.push(last)
    if (rows.length < 2) return
    return {
      rows,
      truncated: truncated || this.exhausted,
      ...(this.exhausted && { limited: true }),
      skipped: skipped + this.rejected,
      ...(this.stats.partial && { partial: this.stats.partial }),
      ...(this.stats.clipped && { clipped: this.stats.clipped }),
    }
  }
}

function complete(row: LogRow) {
  return row.gas != null && row.roll != null && row.yaw != null && row.pitch != null
}
