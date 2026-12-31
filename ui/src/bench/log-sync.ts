import { LOG_GAP, LOG_HZ, LOG_ROWS, type LogChannel, type LogRow } from './flightlog'

const sensors = ['gx', 'gy', 'gz', 'bank', 'tilt', 'heading'] as const
type Sensor = (typeof sensors)[number]
type Alignment = { offset: number; channel: LogChannel; confidence: number }
const RADIUS = 2 * LOG_HZ
const MIN_SAMPLES = 2.5 * LOG_HZ
const WINDOW = 8
const EPS = 1e-7

function arc(degrees: number) {
  if (degrees >= -180 && degrees < 180) return degrees
  const d = degrees % 360
  return d >= 180 ? d - 360 : d < -180 ? d + 360 : d
}

/** Place continuous observations on the same 10 ms clock. Average rates over
 * 80 ms. For angles, accumulate short steps so crossing north adds no spike.
 * A missing value resets the entire window, even for a sub-tick break. */
function motion(rows: readonly LogRow[], key: Sensor, start: number, size: number) {
  const angle = key === 'bank' || key === 'tilt' || key === 'heading'
  const data = new Float64Array(size).fill(NaN)
  const ring = new Float64Array(WINDOW)
  let count = 0
  let run = 0
  let sum = 0
  let previous = 0
  let recent = 0
  let older = 0
  for (let i = 1; i < rows.length; i++) {
    const a = rows[i - 1] as LogRow
    const b = rows[i] as LogRow
    const left = a[key]
    const right = b[key]
    const dt = b.t - a.t
    if (
      b.gap ||
      !Number.isFinite(dt) ||
      dt <= 0 ||
      dt > LOG_GAP + EPS ||
      left == null ||
      right == null ||
      !Number.isFinite(left) ||
      !Number.isFinite(right)
    ) {
      run = 0
      sum = 0
      continue
    }
    const first = Math.max(0, Math.floor((a.t - start) * LOG_HZ + EPS) + 1)
    const end = Math.min(size - 1, Math.floor((b.t - start) * LOG_HZ + EPS))
    const step = angle ? arc(right - left) : right - left
    for (let j = first; j <= end; j++) {
      const sample = left + step * ((start + j / LOG_HZ - a.t) / dt)
      const rate = angle ? arc(sample - previous) * LOG_HZ : sample
      previous = sample
      // Take the median of three rates before averaging. A single spike
      // would otherwise contaminate every sample in the moving window.
      run++
      if (run === 1) continue
      const filtered = Math.max(Math.min(rate, recent), Math.min(older, Math.max(rate, recent)))
      older = recent
      recent = rate
      const span = run - 3
      if (span < 1) continue
      const slot = span % WINDOW
      if (span > WINDOW) sum -= ring[slot] as number
      ring[slot] = filtered
      sum += filtered
      if (span >= WINDOW) {
        data[j] = sum / WINDOW
        count++
      }
    }
  }
  if (count < MIN_SAMPLES) return

  // Limit the influence of extreme values. Estimate the scale on a bounded
  // sample, ignoring absent spans.
  const sample: number[] = []
  for (let i = 0; i < size; i += Math.ceil(size / 512)) {
    const x = data[i] as number
    if (Number.isFinite(x)) sample.push(x)
  }
  if (sample.length < 20) return
  const middle = sample.sort((a, b) => a - b)[sample.length >> 1] as number
  const deviations = sample.map((x) => Math.abs(x - middle)).sort((a, b) => a - b)
  const limit = Math.max(2.5, 3 * (deviations[Math.floor(sample.length * 0.85)] as number))
  let moving = 0
  for (let i = 0; i < size; i++) {
    const x = (data[i] as number) - middle
    if (Math.abs(x) > 0.5) moving++
    data[i] = Math.max(-limit, Math.min(limit, x))
  }
  if (moving >= 0.4 * LOG_HZ) return { data, count }
}

function match(
  a: Float64Array,
  b: Float64Array,
  available: number,
  channel: Sensor,
  base: number,
): Alignment | null {
  // Use the same probe times for every lag. A golden-ratio step within
  // successive bins avoids sampling a periodic signal at a fixed phase.
  // At most 401 × 768 pairs per channel, including on a full 180 s log.
  const probes = Math.min(768, a.length)
  const indices: number[] = []
  for (let i = 0; i < probes; i++) {
    const start = Math.floor((i * a.length) / probes)
    const width = Math.floor(((i + 1) * a.length) / probes) - start
    const k = start + Math.floor(((i * 0.618033989) % 1) * width)
    if (Number.isFinite(a[k])) indices.push(k)
  }
  const required = Math.max(48, (Math.max(MIN_SAMPLES, available * 0.6) * probes) / a.length)
  const scores = new Float64Array(2 * RADIUS + 1).fill(-Infinity)
  let confidence = -1
  let best = 0
  for (let lag = -RADIUS; lag <= RADIUS; lag++) {
    let n = 0
    let sx = 0
    let sy = 0
    let xx = 0
    let yy = 0
    let xy = 0
    for (let s = 0; s < indices.length; s++) {
      const i = indices[s] as number
      const y = b[i + RADIUS - lag] as number
      if (!Number.isFinite(y)) continue
      const x = a[i] as number
      sx += x
      sy += y
      xx += x * x
      yy += y * y
      xy += x * y
      n++
    }
    if (n < required) continue
    const vx = xx - (sx * sx) / n
    const vy = yy - (sy * sy) / n
    if (Math.min(vx, vy) < n * 0.35 ** 2) continue
    const score = Math.min(1, (xy - (sx * sy) / n) / Math.sqrt(vx * vy))
    scores[lag + RADIUS] = score
    if (score > confidence) {
      confidence = score
      best = lag
    }
  }
  if (confidence < 0.8 || (Math.abs(best) === RADIUS && confidence < 0.999)) return null
  // Insufficient support on either side cannot establish a local maximum.
  if (best > -RADIUS && !Number.isFinite(scores[best + RADIUS - 1])) return null
  if (best < RADIUS && !Number.isFinite(scores[best + RADIUS + 1])) return null
  // A plateau or an almost equally good second peak does not locate a delay.
  for (let i = 0; i < scores.length; i++) {
    const away = Math.abs(i - RADIUS - best)
    const score = scores[i] as number
    if (away < 8 || score < confidence - 0.04) continue
    if (away >= 25 && score >= confidence - 0.01) return null
    if (score >= (scores[i - 1] ?? -1) && score >= (scores[i + 1] ?? -1)) return null
  }
  return { offset: base + best / LOG_HZ, channel, confidence }
}

/** Positive offsets move the reference later. Confidence is the signed
 * correlation of the winning pair of like sensors, not a probability. */
export function estimateOffset(
  record: readonly LogRow[],
  reference: readonly LogRow[],
  base: number,
): Alignment | null {
  if (record.length > LOG_ROWS || reference.length > LOG_ROWS) return null
  const start = Math.max(record[0]?.t ?? Infinity, (reference[0]?.t ?? Infinity) + base - 2)
  const end = Math.min(record.at(-1)?.t ?? -Infinity, (reference.at(-1)?.t ?? -Infinity) + base + 2)
  const size = Math.floor((end - start) * LOG_HZ + EPS) + 1
  if (!Number.isFinite(size) || size < MIN_SAMPLES || size > LOG_ROWS) return null
  const candidates: Alignment[] = []
  for (const key of sensors) {
    const a = motion(record, key, start, size)
    if (!a) continue
    const b = motion(reference, key, start - base - 2, size + 2 * RADIUS)
    if (!b) continue
    const found = match(a.data, b.data, Math.min(a.count, b.count), key, base)
    if (found) candidates.push(found)
  }
  const best = candidates.sort((a, b) => b.confidence - a.confidence)[0]
  if (!best) return null
  for (const other of candidates) {
    if (other.confidence >= best.confidence - 0.06 && Math.abs(other.offset - best.offset) > 0.06) return null
  }
  return best
}

/** Synthetic, post-curve Betaflight commands. Each raised cosine starts and
 * ends with zero slope. No part of the exercise comes from a flight. */
export function exampleSticks(): LogRow[] {
  return Array.from({ length: 12 * LOG_HZ + 1 }, (_, i) => {
    const t = i / LOG_HZ
    const pulse = (center: number, width: number) => {
      const x = (t - center) / width
      return Math.abs(x) < 1 ? (1 + Math.cos(Math.PI * x)) / 2 : 0
    }
    return {
      t,
      roll:
        0.28 * pulse(1.35, 0.65) -
        0.32 * pulse(2.7, 0.8) +
        0.2 * pulse(4.05, 0.45) -
        0.18 * pulse(5.96, 0.6) +
        0.34 * pulse(7.5, 0.85) -
        0.21 * pulse(9.4, 0.6),
      pitch:
        0.18 * pulse(2, 0.95) -
        0.26 * pulse(3.9, 0.78) +
        0.27 * pulse(6.6, 1) -
        0.17 * pulse(8.7, 0.55) +
        0.12 * pulse(10.6, 0.7),
      yaw:
        0.19 * pulse(2.8, 0.85) -
        0.24 * pulse(5.4, 0.65) +
        0.26 * pulse(8.65, 1.05) -
        0.14 * pulse(10.8, 0.65),
      gas:
        0.2931 +
        0.006 * pulse(2.6, 1.9) -
        0.002 * pulse(4.8, 0.65) +
        0.008 * pulse(7.3, 1.7) +
        0.005 * pulse(10.3, 1.4),
    }
  })
}

/** Copy only actual instrument samples. Sticks and voltage retain their
 * original times. Only motion is delayed 150 ms and missing for half a second. */
export function exampleLog(sticks: readonly LogRow[], reference: readonly LogRow[]): LogRow[] {
  const clock = new Map(reference.map((row) => [Math.round(row.t * 1e6), row]))
  return sticks.map((stick) => {
    const { t } = stick
    const row: LogRow = { t }
    if (stick.gap) row.gap = true
    for (const k of ['roll', 'pitch', 'yaw', 'gas'] as const) if (stick[k] != null) row[k] = stick[k]
    const now = Math.round(t * 1e6)
    const volts = clock.get(now)?.volts ?? stick.volts
    if (volts != null) row.volts = volts
    const delayed = clock.get(now - 150_000)
    if (delayed && (t < 5.75 || t >= 6.25)) {
      for (const key of sensors) if (delayed[key] != null) row[key] = delayed[key]
    }
    return row
  })
}
