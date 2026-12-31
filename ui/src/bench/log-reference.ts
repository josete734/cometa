import { call } from '../bridge/client'
import { LOG_GAP, LOG_ROWS, LOG_SECONDS, type LogRow } from './flightlog'

export type ReferenceEnd = 'complete' | 'gap' | 'missing' | 'reserve' | 'short'
export type Reference = { rows: LogRow[]; start: number; end: ReferenceEnd; level: boolean }

const COMMAND = 'blackbox.reference'
const EPS = 1e-8
type Step = [dt: number, yaw: number, gas: number, roll: number, pitch: number]
type Part = { step: Step; t: number; sample: boolean; gap?: boolean }

function inRange(value: number | undefined, min: number, max: number): value is number {
  return value != null && Number.isFinite(value) && value >= min && value <= max
}

function controls({ yaw, gas, roll, pitch }: LogRow) {
  if (inRange(yaw, -1, 1) && inRange(gas, 0, 1) && inRange(roll, -1, 1) && inRange(pitch, -1, 1))
    return [yaw, gas, roll, pitch] as const
}

function interval(a: LogRow, b: LogRow, hold: boolean) {
  const dt = b.t - a.t
  if ((b.gap && !hold) || !Number.isFinite(dt) || dt <= 0 || dt > LOG_GAP + EPS) return 'gap'
  if (!controls(a) || !controls(b)) return 'missing'
}

/** Internal breaks on the original log clock, bounded by complete commands.
 * A retained row with a missing channel always stops replay, even when the
 * surrounding commands are close enough to hold across a dropped frame. */
export function controlGaps(rows: readonly LogRow[]) {
  const gaps: { from: number; to: number; brief: boolean }[] = []
  let previous = -1
  for (const [i, b] of rows.entries()) {
    const a = rows[previous]
    if (!Number.isFinite(b.t) || (a && b.t <= a.t) || !controls(b)) continue
    if (a) {
      const adjacent = previous + 1 === i
      if (!adjacent || interval(a, b, false))
        gaps.push({ from: a.t, to: b.t, brief: adjacent && !interval(a, b, true) })
    }
    previous = i
  }
  return gaps
}

/** Skip the broken stretch without splicing independent pieces of a recording. */
export function nextSegment(rows: readonly LogRow[], after: number, hold: boolean) {
  return rows.find((a, i) => {
    const b = rows[i + 1]
    return a.t > after + EPS && b && !interval(a, b, hold)
  })?.t
}

function attitude({ bank, tilt, heading }: LogRow) {
  const yaw = inRange(heading, -360, 360) ? heading : 0
  if (!inRange(bank, -360, 360) || !inRange(tilt, -360, 360)) return { level: true, roll: 0, pitch: 0, yaw }
  // Some exporters wrap negative angles into 0..360. Keep the equivalent
  // physical orientation in the simulator's canonical Euler ranges.
  const signed = (a: number) => (a > 180 ? a - 360 : a < -180 ? a + 360 : a)
  let roll = signed(bank)
  let pitch = signed(tilt)
  if (Math.abs(pitch) <= 90) return { level: false, roll, pitch, yaw }
  pitch = Math.sign(pitch) * 180 - pitch
  roll = signed(roll + 180)
  return { level: false, roll, pitch, yaw: signed(yaw + 180) }
}

/** Hold the command at the left endpoint. LogRow already carries the decoded
 * directions and post-curve gas. Only the simulator undoes the throttle curve. */
function* packets(rows: readonly LogRow[], first: number, hold: boolean): Generator<Part[], ReferenceEnd> {
  const start = (rows[first] as LogRow).t
  let packet: Part[] = []
  let duration = 0
  let end: ReferenceEnd = 'complete'
  for (let i = first; i + 1 < rows.length; i++) {
    const a = rows[i] as LogRow
    const b = rows[i + 1] as LogRow
    const dt = b.t - a.t
    const issue = interval(a, b, hold)
    if (issue) {
      end = issue
      break
    }
    const sticks = controls(a)
    if (!sticks) throw new Error('Invalid command interval')
    if (b.t - start > LOG_SECONDS + EPS) throw new Error('Invalid log duration')
    // A 150 ms interval uses two 75 ms steps, but contributes just one
    // observation to the comparison clock, even across a packet boundary.
    const parts = Math.ceil(dt / 0.1)
    const h = dt / parts
    for (let part = 1; part <= parts; part++) {
      if (packet.length === 100 || duration + h > 1) {
        yield packet
        packet = []
        duration = 0
      }
      const sample = part === parts
      packet.push({
        step: [h, ...sticks],
        t: sample ? b.t - start : a.t - start + part * h,
        sample,
        gap: b.gap,
      })
      duration += h
    }
  }
  if (packet.length) yield packet
  return end
}

/** Only the final reading at battery reserve may fall inside a requested step. */
function sensors(frame: unknown, t: number, terminalStepStart?: number): LogRow {
  if (!Array.isArray(frame) || frame.length !== 8) throw new Error('Invalid reference frame')
  const [clock, bank, tilt, heading, volts, gx, gy, gz] = frame
  if (
    !inRange(clock, 0, t + EPS) ||
    (terminalStepStart === undefined ? clock < t - EPS : clock <= terminalStepStart) ||
    !inRange(bank, -180, 180) ||
    !inRange(tilt, -90, 90) ||
    !inRange(heading, 0, 360) ||
    !inRange(volts, 0, 4.35) ||
    ![gx, gy, gz].every((v) => inRange(v, -10000, 10000))
  )
    throw new Error('Invalid reference instruments')
  return { t: clock < t - EPS ? clock : t, bank, tilt, heading, volts, gx, gy, gz }
}

type Reply = { run: number; seq: number; frame?: unknown; rows?: unknown; ended?: unknown }

/** Rehearse one contiguous portion of a decoded log. Only the initial attitude
 * and bounded stick samples cross the bridge. No file or device is involved. */
export async function replayLog(
  rows: readonly LogRow[],
  from: number,
  angle: boolean,
  signal: AbortSignal,
  progress: (fraction: number) => void,
  { holdBriefGaps = false } = {},
): Promise<Reference> {
  signal.throwIfAborted()
  if (!Number.isFinite(from) || rows.length > LOG_ROWS) throw new Error('Invalid log range')
  const index = rows.findIndex((r) => Number.isFinite(r.t) && r.t >= from - EPS)
  const first = rows[index]
  const start = first?.t ?? from
  const empty = (end: ReferenceEnd): Reference => ({ rows: [], start, end, level: false })
  if (!first || index + 1 >= rows.length) return empty('short')
  if (!controls(first)) return empty('missing')
  const source = packets(rows, index, holdBriefGaps)
  let batch = source.next()
  if (batch.done) return empty(batch.value)

  const { level, roll, pitch, yaw } = attitude(first)
  const initial = await call<Reply>(COMMAND, { op: 'start', angle, roll, pitch, yaw })
  const run = initial?.run
  if (!Number.isInteger(run) || run <= 0 || run > 0xffffffff) throw new Error('Reference unavailable')
  try {
    signal.throwIfAborted()
    if (initial.seq !== 0) throw new Error('Invalid reference start')
    const output = [sensors(initial.frame, 0)]
    const span = (rows.at(-1) as LogRow).t - start
    let seq = 0
    let stepStart = 0
    while (!batch.done) {
      signal.throwIfAborted()
      const packet = batch.value
      const steps = packet.map((p) => p.step)
      const reply = await call<Reply>(COMMAND, { op: 'advance', run, seq: ++seq, steps })
      signal.throwIfAborted()
      if (
        reply?.run !== run ||
        reply.seq !== seq ||
        typeof reply.ended !== 'boolean' ||
        !Array.isArray(reply.rows) ||
        !reply.rows.length ||
        reply.rows.length > steps.length ||
        (!reply.ended && reply.rows.length !== steps.length)
      )
        throw new Error('Invalid reference packet')
      for (let i = 0; i < reply.rows.length; i++) {
        const part = packet[i] as Part
        const terminal = reply.ended && i + 1 === reply.rows.length
        const reading = sensors(reply.rows[i], part.t, terminal ? stepStart : undefined)
        stepStart = part.t
        // Even when the user chose to keep simulating with the last input,
        // leave a break in both graphs and exclude it from the error metrics.
        if (part.gap) reading.gap = true
        if (part.sample || terminal) output.push(reading)
      }
      if (reply.ended) {
        progress(1)
        return { rows: output, start, end: 'reserve', level }
      }
      batch = source.next()
      const elapsed = (output.at(-1) as LogRow).t
      progress(batch.done ? 1 : Number.isFinite(span) && span > elapsed ? elapsed / span : 0)
    }
    return { rows: output, start, end: batch.value, level }
  } finally {
    await call(COMMAND, { op: 'close', run })
    signal.throwIfAborted()
  }
}
