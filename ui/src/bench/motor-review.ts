import type { LogRow } from './flightlog'
import { LaunchWindow } from './hover-seed'

export type MotorFinding = {
  motor: number
  /** One-based peer for a mismatch, absent for sustained full output. */
  peer?: number
  from: number
  to: number
  /** Mean speed deficit against peer, or mean speed at full output. */
  rpm: number
}

/** Longest stable split at low positive gas with centred cyclic and yaw.
 * Neither contact with the ground nor lateral velocity is observable here. */
export type LowGasSplit = {
  from: number
  to: number
  gas: number
  high: number
  low: number
  highOutput: number
  lowOutput: number
}

type Run = { start: number; total: number; count: number }
const indices = [0, 1, 2, 3] as const
const zeros = (): [number, number, number, number] => [0, 0, 0, 0]

// Compare mean commands in complete 100 ms bins. A single spike, a changing
// pair or a turn is not the sustained pattern this observation describes.
class LowGas {
  best?: LowGasSplit
  private bin = -1
  private valid = false
  private motors = zeros()
  private n = 0
  private gas = 0
  private run?: LowGasSplit

  private finish() {
    if (!this.valid || this.n < 20) {
      this.run = undefined
      return
    }
    const max = Math.max(...this.motors)
    const min = Math.min(...this.motors)
    if ((max - min) / this.n < 0.1 * 1999) {
      this.run = undefined
      return
    }
    const high = this.motors.indexOf(max) + 1
    const low = this.motors.indexOf(min) + 1
    if (!this.run || this.run.high !== high || this.run.low !== low) {
      this.run = { from: this.bin / 10, to: this.bin / 10, high, low, gas: 0, highOutput: 0, lowOutput: 0 }
    }
    const run = this.run
    const count = this.bin + 1 - Math.round(run.from * 10)
    run.to = (this.bin + 1) / 10
    run.gas += (this.gas / this.n - run.gas) / count
    run.highOutput += ((max / this.n - 48) / 1999 - run.highOutput) / count
    run.lowOutput += ((min / this.n - 48) / 1999 - run.lowOutput) / count
    if (count >= 4 && (!this.best || count > Math.round((this.best.to - this.best.from) * 10)))
      this.best = { ...run }
  }

  push(t: number, row: LogRow, values: number[], gravity: number) {
    const bin = Math.floor(t * 10 + 1e-8)
    if (bin !== this.bin) {
      this.finish()
      this.bin = bin
      this.n = 0
      this.gas = 0
      this.motors.fill(0)
      this.valid = true
    }
    const gas = row.gas ?? 0
    if (
      !(
        gas > 0 &&
        gas < 0.2 &&
        gravity >= 0.8 &&
        gravity <= 1.2 &&
        Math.max(
          Math.abs(row.roll ?? Infinity),
          Math.abs(row.pitch ?? Infinity),
          Math.abs(row.yaw ?? Infinity),
        ) <= 0.02 &&
        Math.max(Math.abs(row.gx ?? Infinity), Math.abs(row.gy ?? Infinity), Math.abs(row.gz ?? Infinity)) <=
          20
      )
    )
      this.valid = false
    if (!this.valid) return
    this.n++
    this.gas += gas
    for (const i of indices) this.motors[i] += values[i] ?? NaN
  }

  interrupt(t: number) {
    const bin = Math.floor(t * 10 + 1e-8)
    // An invalid first sample in a new bin still closes the preceding one.
    if (bin === this.bin + 1) this.finish()
    this.bin = bin
    this.valid = false
    this.run = undefined
  }
}

// Offline only. Work on validated original samples, before the graph is
// reduced to 100 Hz. Never bridge damage or interpret missing RPM as zero.
export class MotorReview {
  private start?: number
  private last?: number
  private peaks = zeros()
  private full = new Map<number, Run>()
  private pairs = new Map<number, Run>()
  private best = new Map<number, MotorFinding>()
  private window = -1
  private steady = true
  private early = zeros()
  private late = zeros()
  private speed = zeros()
  private n = 0
  private m = 0
  private beforePeak = true
  readonly lowGas = new LowGas()
  readonly launch?: LaunchWindow

  constructor(
    private poles: number,
    private oneG: number,
    gain?: number,
  ) {
    if (gain) this.launch = new LaunchWindow(gain)
  }

  private keep(motor: number, peer: number | undefined, run: Run, to: number) {
    const key = motor + (peer == null ? 0 : 4)
    const previous = this.best.get(key)
    if (!previous || to - run.start > previous.to - previous.from) {
      this.best.set(key, {
        motor: motor + 1,
        peer: peer == null ? undefined : peer + 1,
        from: run.start,
        to,
        rpm: Math.round(run.total / run.count),
      })
    }
  }

  private finishWindow() {
    // Match the same pair on both halves of each 200 ms interval. Compare
    // speed on the second half only, after the motor has had time to respond.
    if (!this.steady || this.n < 10 || this.m < 10) {
      this.pairs.clear()
      return
    }
    for (const i of indices)
      for (const j of indices) {
        if (i === j) continue
        const key = 4 * i + j
        const deficit = (this.speed[j] - this.speed[i]) / this.m
        if (
          this.early[i] - this.early[j] < 10 * this.n ||
          this.late[i] - this.late[j] < 10 * this.m ||
          deficit <= 500
        ) {
          this.pairs.delete(key)
          continue
        }
        const run = this.pairs.get(key) ?? { start: this.window / 5, total: 0, count: 0 }
        run.total += deficit
        run.count++
        this.pairs.set(key, run)
        if (run.count >= 3) this.keep(i, j, run, (this.window + 1) / 5)
      }
  }

  push(row: LogRow, values: number[]) {
    this.start ??= row.t
    const t = row.t - this.start
    // The recorder clock is integral microseconds. Subtraction in seconds
    // can otherwise split a continuous 200 Hz trace at exactly 5 ms.
    const gap = this.last != null && (row.gap || t <= this.last || Math.round((t - this.last) * 1e6) > 5000)
    this.last = t
    const bucket = Math.floor(t * 5 + 1e-8)
    if (gap) {
      this.full.clear()
      this.pairs.clear()
      this.peaks = zeros()
      this.steady = false
      // After a hole we cannot establish whether a peak occurred.
      this.beforePeak = false
    }
    if (this.beforePeak && bucket !== this.window) {
      if (this.window >= 0) this.finishWindow()
      this.window = bucket
      this.early.fill(0)
      this.late.fill(0)
      this.speed.fill(0)
      this.n = this.m = 0
      this.steady = true
    }
    // Output, eRPM/100 and accelerometer are consumed here and never stored
    // in the public graph samples. Only complete 4-motor frames qualify.
    const [a, b, c] = values.slice(8)
    const gravity = Math.hypot(a ?? NaN, b ?? NaN, c ?? NaN) / this.oneG
    if (this.beforePeak && !(gravity <= 2)) {
      this.lowGas.interrupt(t)
      this.beforePeak = false
    }
    const validMotors = indices.every(
      (i) =>
        (values[i] ?? NaN) >= 48 &&
        (values[i] ?? NaN) <= 2047 &&
        (values[i + 4] ?? NaN) > 0 &&
        (values[i + 4] ?? NaN) <= 0xfff,
    )
    if (this.beforePeak) this.launch?.push(t, row, values, gravity, validMotors)
    if (!validMotors) {
      this.full.clear()
      this.steady = false
      if (this.beforePeak) this.lowGas.interrupt(t)
      return
    }
    if (this.beforePeak) this.lowGas.push(t, row, values, gravity)
    const early = t - this.window / 5 < 0.1 - 1e-8
    for (const i of indices) {
      const motor = values[i] ?? NaN
      const rpm = ((values[i + 4] ?? NaN) * 200) / this.poles
      this.peaks[i] = Math.max(this.peaks[i], rpm)
      // Demand evidence that this same motor previously reported much
      // higher speeds. An isolated low value is not a diagnosis.
      if (motor === 2047 && rpm < 10000 && this.peaks[i] >= 20000 && rpm < this.peaks[i] * 0.35) {
        const run = this.full.get(i) ?? { start: t, total: 0, count: 0 }
        run.count++
        run.total += rpm
        this.full.set(i, run)
        if (t - run.start >= 0.3) this.keep(i, undefined, run, t)
      } else this.full.delete(i)
      if (!this.beforePeak) continue
      if (motor < 150 || motor > 1600) this.steady = false
      if (early) this.early[i] += motor
      else {
        this.late[i] += motor
        this.speed[i] += rpm
      }
    }
    if (!this.beforePeak) return
    if (early) this.n++
    else this.m++
    if (
      !(
        (row.gas ?? 0) >= 0.2 &&
        Math.max(Math.abs(row.gx ?? Infinity), Math.abs(row.gy ?? Infinity), Math.abs(row.gz ?? Infinity)) <=
          40
      )
    )
      this.steady = false
  }

  findings() {
    return [...this.best.values()].sort((a, b) => a.from - b.from)
  }
}
