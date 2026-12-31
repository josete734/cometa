import type { UrbanAxes } from '../maps/urban-input'
import type { UrbanFrame } from '../maps/urban-scene'
import { type DecodedLog, LogCollector, type LogRow } from './flightlog'

export type InstrumentFrame = UrbanFrame & { gx: number; gy: number; gz: number; gas: number; rc: UrbanAxes }
export type PracticeLog = DecodedLog & { angle: boolean }

/** Only the last simulated rehearsal survives the dialog, in this tab's memory.
 * A map position, file and real session are never part of a practice log. */
let practice: PracticeLog | undefined
let review: { until: number } | undefined

export function lastPractice() {
  return practice
}

export function forgetPractice() {
  practice = undefined
  review = undefined
}

/** One local hand-off to the simulator tab. Nothing about the recording
 * travels with the page command. A failed navigation must not reopen it later. */
export function requestPracticeReview(now = performance.now()) {
  const pending = { until: now + 5000 }
  if (practice) review = pending
  return () => {
    if (pending === review) review = undefined
  }
}

export function takePracticeReview(now = performance.now()) {
  const open = review != null && now < review.until
  review = undefined
  return open
}

function sensors({ t, roll, pitch, yaw, voltage, gx, gy, gz }: InstrumentFrame): LogRow {
  return { t, bank: roll, tilt: pitch, heading: yaw, volts: voltage, gx, gy, gz }
}

export class PracticeRecorder {
  private log = new LogCollector()
  private sample: LogRow

  constructor(first: InstrumentFrame) {
    this.sample = sensors(first)
  }

  /** A command belongs to the interval beginning at the previous observation.
   * Capture the simulator's applied channels, including transmitter scaling
   * and the throttle curve. The new attitude is the result of that command. */
  add(next: InstrumentFrame) {
    const [yaw, gas, roll, pitch] = next.rc
    const demand = { yaw, roll, pitch, gas }
    this.log.push({ ...this.sample, ...demand })
    // At the closing observation the last command is still held.
    this.sample = { ...sensors(next), ...demand }
  }

  finish(angle: boolean) {
    this.log.push(this.sample)
    const result = this.log.finish()
    // Opening a preview or bumping a key must not erase a useful comparison.
    if (result && (result.rows.at(-1)?.t ?? 0) >= 0.25) {
      review = undefined
      practice = { ...result, angle }
    }
  }
}
