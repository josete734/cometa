import { signal } from '@preact/signals'
import type { Practice } from '../bridge/types'
import { clamp } from '../lib/format'

export type Hover = NonNullable<Practice['hover']>

// Deliberate, session-only handoff. No reference to the source file or rows.
export const recordedLean = signal<{ roll: number; pitch: number; ordinal?: number } | null>(null)

// Pad centre is (40,40). The 20 px ring is a radius of half a metre.
// Keep an off-scale dot on the rim. Draw the velocity in the same frame,
// shortening the line (not rotating it) near the edge of the instrument.
const leadSeconds = 0.6
const heightY = (error: number) => 40 - clamp(error * 48, -34, 34)

export function hoverGauge(h: Hover, climb: number | null = null) {
  const [right, forward] = h.offset
  const distance = Math.hypot(right, forward)
  const scale = 40 / Math.max(1, distance / 0.75)
  const x = right * scale
  const y = -forward * scale
  const [vx, vy] = h.velocity
  const speed = Math.hypot(vx, vy)
  const dx = speed ? vx / speed : 0
  const dy = speed ? -vy / speed : 0
  const dot = x * dx + y * dy
  const toRim = Math.sqrt(Math.max(0, dot * dot + 37 ** 2 - x * x - y * y)) - dot
  const length = Math.min(toRim, speed * 40 * leadSeconds)
  return {
    x: 40 + x,
    y: 40 + y,
    endX: 40 + x + dx * length,
    endY: 40 + y + dy * length,
    distance,
    height: heightY(h.heightError),
    heightLead: climb == null ? null : heightY(h.heightError + climb * leadSeconds),
    progress: clamp(h.streak / 5, 0, 1),
    complete: h.best >= 5,
  }
}

// Ticks of 10 ms, position, speed, secondary reading, distance to pad.
// Throttle uses height error, climb and gas %. Roll uses offset and speed
// to the right of the paused heading, and height change in metres.
type Point = [number, number, number, number, number]
export type HoverTrial = { ticks: number; branches: Branch[] }
export type Branch = {
  path: Point[]
  stopped: boolean
  touchdown?: boolean
  /** First reversal of a descent or lateral drift, in ticks and metres from the pause. */
  arrest?: [number, number] | null
}

/** Share one scale, retain the last simulated sample at an interruption,
 * and never prolong a line through impact or an automatic landing. */
export function hoverPlot(branches: Branch[], tick: number) {
  const origin = branches[0]?.path[0]?.[1] ?? 0
  let peak = 0
  for (const branch of branches)
    for (const sample of branch.path) peak = Math.max(peak, Math.abs(sample[1] - origin))
  const range = Math.max(0.1, Math.ceil(peak * 10) / 10)
  const y = (s: Point) => 72 - (66 * (s[1] - origin)) / range
  return {
    range,
    lines: branches.map((branch) => {
      const last = branch.path[branch.path.length - 1] as Point
      const sample = branch.path.find((s) => s[0] >= tick) ?? last
      return {
        points: branch.path.map((s) => `${6 * s[0]},${y(s)}`).join(' '),
        x: sample[0] * 6,
        y: y(sample),
        sample,
        delta: sample[1] - origin,
        ended: branch.stopped && tick >= last[0],
        touchdown: branch.touchdown && tick >= last[0],
        arrest: branch.arrest && tick >= branch.arrest[0] ? branch.arrest : null,
      }
    }),
  }
}
