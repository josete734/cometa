import type { LogRow } from './flightlog'
import type { LowGasSplit } from './motor-review'

/** Tenths of a degree for a virtual exercise only. No raw fields escape the worker. */
export type HoverSeed = { roll: number; pitch: number; start: number }

// Betaflight 4.5.3, blackbox.c and pid.c. Only accept the known unscaled
// layout and a positive level gain. A mode switch is not proof of attitude.
export function levelGain(header: Map<string, string>) {
  if (
    !/^Betaflight 4\.5\.3(?: |$)/.test(header.get('Firmware revision') ?? '') ||
    header.get('Field S name') !==
      'flightModeFlags,stateFlags,failsafePhase,rxSignalReceived,rxFlightChannelsValid' ||
    header.get('Field S encoding') !== '1,1,7,7,7' ||
    header.get('Field S predictor') !== '0,0,0,0,0' ||
    header.get('blackbox_high_resolution') !== '0' ||
    header.has('rc_command_scale')
  )
    return
  const p = Number(/^(\d{1,3}),\d{1,3},\d{1,3}$/.exec(header.get('levelPID') ?? '')?.[1])
  if (p > 0 && p <= 200) return p / 10
}

/** One continuous second before the very first positive throttle. At rest
 * with centred controls the quantised rate demand divided by level gain
 * approximates an equivalent lean. Never use a later pause as a new launch. */
export class LaunchWindow {
  private stable?: { from: number; n: number; bank: number; nose: number }
  private seed?: HoverSeed
  private end?: number
  private started = false

  constructor(private gain: number) {}

  push(t: number, row: LogRow, values: number[], g: number, validMotors: boolean) {
    if (this.end != null) return
    const [bank = NaN, pitch = NaN, angle] = values.slice(11)
    const gas = row.gas ?? NaN
    if (this.started) {
      if (!(gas > 0 && gas < 0.2 && angle && validMotors)) this.end = t
      return
    }
    const quiet =
      angle &&
      validMotors &&
      g >= 0.9 &&
      g <= 1.1 &&
      Math.max(Math.abs(row.roll ?? NaN), Math.abs(row.pitch ?? NaN), Math.abs(row.yaw ?? NaN)) <= 0.02 &&
      Math.max(Math.abs(row.gx ?? NaN), Math.abs(row.gy ?? NaN), Math.abs(row.gz ?? NaN)) <= 5 &&
      Math.max(Math.abs(bank), Math.abs(pitch)) <= 2 * this.gain
    if (gas !== 0) {
      this.started = true
      const prior = this.stable
      if (gas > 0 && gas < 0.2 && quiet && prior && prior.n >= 200 && t - prior.from >= 1 - 1e-8) {
        this.seed = {
          roll: Math.round((10 * prior.bank) / this.gain),
          pitch: Math.round((10 * prior.nose) / this.gain),
          start: t,
        }
      }
      return
    }
    if (!quiet) this.stable = undefined
    else if (this.stable && this.stable.bank === bank && this.stable.nose === -pitch) this.stable.n++
    else this.stable = { from: t, n: 1, bank, nose: -pitch }
  }

  forSplit(split: LowGasSplit) {
    if (this.seed && split.from >= this.seed.start - 1e-8 && split.to <= (this.end ?? Infinity) + 1e-8)
      return this.seed
  }
}
