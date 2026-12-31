import type { LogChannel, LogRow } from './flightlog'

interface Point {
  t: number
  value: number
  gap: boolean
}

// Offsetting samples can put the same microsecond a few floating-point steps apart.
const EPS = 1e-9

/** Keep the selected duration at both ends of the recording. Zero means all. */
export function logWindow(start: number, end: number, center: number, seconds: number) {
  if (seconds <= 0 || seconds >= end - start) return { from: start, to: end }
  const from = Math.max(start, center - seconds / 2)
  return from + seconds >= end ? { from: end - seconds, to: end } : { from, to: from + seconds }
}

function wrap(degrees: number) {
  const d = degrees % 360
  return d >= 180 ? d - 360 : d < -180 ? d + 360 : d
}

/** Include one neighbour on each side so a boundary inside a segment can
 * be interpolated. Missing neighbours still break that segment. */
function series(
  rows: readonly LogRow[],
  key: LogChannel,
  angle: boolean,
  offset: number,
  from: number,
  to: number,
) {
  const points: Point[] = []
  let gap = true
  for (let i = Math.max(0, lowerBound(rows, from - offset) - 1); i < rows.length; i++) {
    const row = rows[i] as LogRow
    const value = row[key]
    const t = row.t + offset
    if (value == null || !Number.isFinite(value)) {
      gap = true
    } else {
      points.push({ t, value: angle ? wrap(value) : value, gap: gap || !!row.gap })
      gap = false
    }
    if (t >= to - EPS) break
  }
  const visible: Point[] = []
  const first = read(points, from, angle)
  if (first != null) visible.push({ t: from, value: first, gap: true })
  for (const p of points) {
    if (p.t > to + EPS) break
    if (p.t > from + EPS) visible.push(p.t > to ? { ...p, t: to } : p)
  }
  const last = read(points, to, angle)
  if (last != null && (visible.at(-1)?.t ?? -Infinity) < to - EPS)
    visible.push({ t: to, value: last, gap: false })
  return visible
}

function lowerBound(points: readonly { t: number }[], time: number) {
  let lo = 0
  let hi = points.length
  while (lo < hi) {
    const mid = (lo + hi) >> 1
    if ((points[mid] as { t: number }).t < time - EPS) lo = mid + 1
    else hi = mid
  }
  return lo
}

/** A gap ends at a real observation. Neither side extends into the gap. */
function read(points: Point[], time: number, angle: boolean, next = lowerBound(points, time)) {
  const right = points[next]
  if (!right) return
  if (Math.abs(right.t - time) <= EPS) return right.value
  const left = points[next - 1]
  if (!left || right.gap) return
  const delta = right.value - left.value
  const value = left.value + (angle ? wrap(delta) : delta) * ((time - left.t) / (right.t - left.t))
  return angle ? wrap(value) : value
}

/** Mean absolute value of a straight segment, including a possible zero crossing. */
function absolute(a: number, b: number) {
  const sum = Math.abs(a) + Math.abs(b)
  return a * b < 0 ? (a * a + b * b) / (2 * sum) : sum / 2
}

/** Walk the union of both clocks once. Integrate only intervals covered by BOTH
 * lines. A shared, isolated reading can be a peak but has no weight in the mean. */
function difference(record: Point[], reference: Point[], angle: boolean) {
  let duration = 0
  let area = 0
  let peak: { t: number; value: number } | undefined
  let prev: { t: number; a: number; b: number; delta: number } | undefined
  let i = 0
  let j = 0
  while (i < record.length && j < reference.length) {
    const p = record[i] as Point
    const q = reference[j] as Point
    const t = Math.min(p.t, q.t)
    const a = read(record, t, angle, i)
    const b = read(reference, t, angle, j)
    if (p.t <= t + EPS) i++
    if (q.t <= t + EPS) j++
    if (a == null || b == null) {
      prev = undefined
      continue
    }
    const delta = angle ? wrap(a - b) : a - b
    if (prev && !p.gap && !q.gap) {
      const dt = t - prev.t
      duration += dt
      // The shortest angular distance can reach 180° BETWEEN samples, as
      // each line travels along its own short arc. Split at that instant.
      const start = prev.delta
      const end = angle ? start + wrap(a - prev.a) - wrap(b - prev.b) : delta
      if (angle && Math.abs(end) > 180) {
        const edge = Math.sign(end) * 180
        const part = (edge - start) / (end - start)
        area += dt * (part * absolute(start, edge) + (1 - part) * absolute(-edge, end - 2 * edge))
        if (!peak || peak.value < 180) peak = { t: prev.t + part * dt, value: 180 }
      } else {
        area += dt * absolute(start, end)
      }
    }
    if (!peak || peak.value < Math.abs(delta)) peak = { t, value: Math.abs(delta) }
    prev = { t, a, b, delta }
  }
  return { duration, mean: duration > 0 ? area / duration : undefined, peak }
}

/** Split the stroke at ±180°, even when both ends of the crossing
 * fall in the same display column. */
function plot(points: Point[], angle: boolean, from: number, to: number, columns: number) {
  type Vertex = { t: number; value: number; run: number }
  const visible: Vertex[] = []
  let run = 0
  const add = (t: number, value: number, gap: boolean) => {
    const prev = visible.at(-1)
    if (prev && !gap && angle) {
      // Check the jump itself. Reconstructing the endpoint by addition can
      // round an exact crossing down to 179.999… degrees.
      const jump = value - prev.value
      if (jump >= 180 || jump < -180) {
        const edge = jump < 0 ? 180 : -180
        const before = Math.abs(edge - prev.value)
        const after = Math.abs(-edge - value)
        const cut = prev.t + (before / (before + after)) * (t - prev.t)
        if (before) visible.push({ t: cut, value: edge, run })
        visible.push({ t: cut, value: -edge, run: ++run })
        if (!after) return
      }
    }
    if (gap) run++
    visible.push({ t, value, run })
  }
  for (const p of points) add(p.t, p.value, p.gap)

  // Keep the first, last and both extremes in time order. Run IDs carry
  // breaks through discarded points, even for thousands of isolated samples.
  const out: Point[] = []
  const column = (t: number) => Math.min(columns - 1, Math.floor(((t - from) * columns) / (to - from || 1)))
  let previous = -1
  for (let i = 0; i < visible.length; ) {
    let low = i
    let high = i
    const bin = column((visible[i] as Vertex).t)
    let j = i + 1
    while (j < visible.length && column((visible[j] as Vertex).t) === bin) {
      const value = (visible[j] as Vertex).value
      if (value < (visible[low] as Vertex).value) low = j
      if (value > (visible[high] as Vertex).value) high = j
      j++
    }
    for (const index of new Set([i, Math.min(low, high), Math.max(low, high), j - 1])) {
      const p = visible[index]
      if (!p) continue
      out.push({ t: p.t, value: p.value, gap: p.run !== previous })
      previous = p.run
    }
    i = j
  }
  return out
}

/** One physical quantity on the record's time axis. Only the two drawing
 * arrays are reduced. Scrubbing uses binary search in the original series. */
export function compareLog(
  record: readonly LogRow[],
  reference: readonly LogRow[],
  key: LogChannel,
  offset: number,
  columns = 1000,
  view?: { from: number; to: number },
) {
  const start = record[0]?.t ?? 0
  const end = record.at(-1)?.t ?? start
  const from = Math.min(end, Math.max(start, view?.from ?? start))
  const to = Math.max(from, Math.min(end, view?.to ?? end))
  const angle = key === 'bank' || key === 'tilt' || key === 'heading'
  const log = series(record, key, angle, 0, from, to)
  const ref = series(reference, key, angle, offset, from, to)
  return {
    from,
    to,
    record: plot(log, angle, from, to, columns),
    reference: plot(ref, angle, from, to, columns),
    ...difference(log, ref, angle),
    at(time: number) {
      const a = read(log, time, angle)
      const b = read(ref, time, angle)
      const delta = a == null || b == null ? undefined : angle ? wrap(a - b) : a - b
      return { record: a, reference: b, delta }
    },
    adjacent(time: number, by: number) {
      const index = lowerBound(log, time)
      if (by < 0) return log[index - 1]?.t ?? from
      const here = log[index]
      return (here && here.t > time + EPS ? here.t : log[index + 1]?.t) ?? to
    },
  }
}
