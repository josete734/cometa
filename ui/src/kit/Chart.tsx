import { useEffect, useMemo, useRef, useState } from 'preact/hooks'
import { clamp, clock, cx, figure, NONE } from '../lib/format'
import { Num } from './Num'

export type Point = [x: number, y: number | null]
export interface Line {
  name: string
  /** In order. A `null` is a gap: the line stops and starts again. */
  points: Point[]
  /** `flare` is the flight itself, the thread of the whole app. */
  ink?: 'flare' | 'paper' | 'muted'
  /** Fills what is under it. */
  area?: boolean
  /** Do not carry a cursor reading into an unobserved span. */
  measuredOnly?: boolean
}
export interface Limit {
  at: number
  name: string
}

const INK = { flare: 'var(--color-flare)', paper: 'var(--color-paper)', muted: 'var(--color-paper-3)' }

/** Round values from one to the other, at most `most` of them. */
export function ticks(from: number, to: number, most: number, steps = [1, 2, 5, 10]): number[] {
  if (!(to > from) || most < 1) return [from]
  const rough = (to - from) / most
  const ten = steps.at(-1) === 10 ? 10 ** Math.floor(Math.log10(rough)) : 1
  const step = (steps.find((s) => s * ten >= rough) ?? (steps.at(-1) as number)) * ten
  const first = Math.ceil(from / step - 1e-9)
  const last = Math.floor(to / step + 1e-9)
  // Multiplying keeps 0.3 from being 0.30000000000000004.
  return Array.from({ length: last - first + 1 }, (_, i) => Number(((first + i) * step).toPrecision(12)))
}
const NO_LIMITS: Limit[] = []
/** Seconds go by minutes, not by tens. */
const TIMES = [1, 2, 5, 10, 15, 30, 60, 120, 300, 600, 900, 1800, 3600, 7200, 14_400]

/** At most four points in each column of pixels: enough to keep every peak and every gap. */
export function thin(points: Point[], column: (x: number) => number): Point[] {
  const out: Point[] = []
  let from = 0
  while (from < points.length) {
    const first = points[from] as Point
    const same = (point: Point) =>
      column(point[0]) === column(first[0]) && (point[1] === null) === (first[1] === null)
    let to = from + 1
    while (to < points.length && same(points[to] as Point)) to++
    const here = points.slice(from, to)
    if (here.length < 5 || first[1] === null) out.push(...(first[1] === null ? [first] : here))
    else {
      const height = (point: Point) => point[1] as number
      const low = here.reduce((a, b) => (height(b) < height(a) ? b : a))
      const high = here.reduce((a, b) => (height(b) > height(a) ? b : a))
      out.push(first, ...(low[0] < high[0] ? [low, high] : [high, low]), here.at(-1) as Point)
    }
    from = to
  }
  return out
}

/** The stretches without gaps. */
export function stretches(points: Point[]): [number, number][][] {
  const out: [number, number][][] = [[]]
  for (const [x, y] of points)
    if (y === null) out.push([])
    else out.at(-1)?.push([x, y])
  return out.filter((stretch) => stretch.length)
}

/** The last reading at or before `x`: what the instrument was showing then. */
export function reading(points: Point[], x: number, measuredOnly = false): Point | undefined {
  let low = 0
  let high = points.length
  while (low < high) {
    const middle = (low + high) >> 1
    if ((points[middle] as Point)[0] <= x) low = middle + 1
    else high = middle
  }
  const previous = points[low - 1]
  if (measuredOnly && previous && previous[0] < x && points[low]?.[1] == null) return undefined
  return previous
}

/**
 * One measure along a flight or along the ground. The reading is in the header,
 * so that nothing covers the line; the ruler under the pointer also answers to
 * the arrows and to the gamepad. Two measures are two charts, never two scales.
 * Every page that shows one offers the same figures as a table.
 */
export function Chart({
  label,
  unit,
  digits = 0,
  lines,
  limits = NO_LIMITS,
  spans = [],
  from,
  to,
  along,
  floor,
  ceiling,
  cursor,
  onCursor,
  class: cls,
}: {
  label: string
  unit: string
  digits?: number
  /** The same array while nothing changes: the lines are drawn again with a new one. */
  lines: Line[]
  /** Heights drawn across with their name. */
  limits?: Limit[]
  /** Stretches of the axis that need attention. The page says why, in words. */
  spans?: [number, number][]
  from: number
  to: number
  /** How the horizontal axis is written. By default it is time. */
  along?: (x: number) => string
  /** The scale reaches at least these values. */
  floor?: number
  ceiling?: number
  /** Where the player is, shared by all the charts of a page. */
  cursor?: number | null
  onCursor?: (x: number) => void
  class?: string
}) {
  const box = useRef<HTMLDivElement>(null)
  const [[width, height], setSize] = useState([0, 0])
  const [over, setOver] = useState<number | null>(null)
  const [mine, setMine] = useState<number | null>(null)
  useEffect(() => {
    if (!box.current) return
    const watch = new ResizeObserver(([entry]) => {
      if (entry) setSize([Math.round(entry.contentRect.width), Math.round(entry.contentRect.height)])
    })
    watch.observe(box.current)
    return () => watch.disconnect()
  }, [])

  const write = along ?? clock
  const base = height - 22
  // The player moves the ruler thirty times a second: only the ruler is drawn again.
  const { across, precision, left, px, py, drawn } = useMemo(() => {
    const values = lines.flatMap(({ points }) => points.flatMap(([, y]) => (y === null ? [] : [y])))
    const all = [...values, ...limits.map(({ at }) => at)]
    if (floor !== undefined) all.push(floor)
    if (ceiling !== undefined) all.push(ceiling)
    let low = all.reduce((a, b) => Math.min(a, b), all.length ? Number.POSITIVE_INFINITY : 0)
    let high = all.reduce((a, b) => Math.max(a, b), all.length ? Number.NEGATIVE_INFINITY : 1)
    if (low === high) {
      low -= floor === low ? 0 : 1
      high += 1
    }
    // The scale starts and ends on a round value.
    const rows = Math.max(2, Math.floor(height / 44))
    const step = ticks(low, high, rows)
    const gap = (step[1] ?? high) - (step[0] ?? low) || high - low
    low = Math.floor(low / gap + 1e-9) * gap
    high = Math.ceil(high / gap - 1e-9) * gap
    const across = ticks(low, high, rows)
    const precision = clamp(-Math.floor(Math.log10(gap) + 1e-8), 0, 4)

    // Charts on top of each other share their edges, so that one instant is one vertical line.
    const left = Math.max(38, Math.max(...across.map((y) => figure(y, precision).length)) * 7 + 10)
    const px = (x: number) => left + ((x - from) / (to - from || 1)) * (width - left - 6)
    const py = (y: number) => 6 + ((high - y) / (high - low)) * (base - 6)
    const run = (points: [number, number][]) =>
      points.length > 1
        ? points.map(([x, y], i) => `${i ? 'L' : 'M'}${px(x).toFixed(1)} ${py(y).toFixed(1)}`).join('')
        : // One lonely reading is a dot: the round end of a line without length.
          points.map(([x, y]) => `M${px(x).toFixed(1)} ${py(y).toFixed(1)}h0.01`).join('')
    const drawn = lines.map((line) =>
      stretches(thin(line.points, (x) => Math.round(px(x)))).map((points) => ({
        path: run(points),
        from: px(points[0]?.[0] ?? from).toFixed(1),
      })),
    )
    return { across, precision, left, px, py, drawn }
  }, [lines, limits, from, to, floor, ceiling, width, height, base])
  const down = ticks(from, to, Math.max(1, Math.floor(width / 90)), along ? undefined : TIMES)

  const at = over ?? cursor ?? mine
  const shown = lines.map((line) => reading(line.points, at ?? to, line.measuredOnly))
  const move = (x: number) => {
    setMine(x)
    onCursor?.(x)
  }
  return (
    <section aria-label={label} class={cx('flex min-w-0 flex-col', cls)}>
      <header class="flex items-end gap-5 pb-2">
        <h2 class="mr-auto truncate font-medium">{label}</h2>
        {lines.map((line, i) => (
          <span key={line.name} class="flex items-baseline gap-2">
            {lines.length > 1 && (
              <span class="flex items-center gap-2 text-paper-2 text-sm">
                <i class="h-0.5 w-4" style={{ background: INK[line.ink ?? 'paper'] }} />
                {line.name}
              </span>
            )}
            <Num value={figure(shown[i]?.[1], digits)} class="text-d1" />
            <span class="text-paper-2 text-sm">{unit}</span>
          </span>
        ))}
        <span class="w-16 text-right text-paper-3 text-sm tabular-nums">{write(at ?? to)}</span>
      </header>
      <div ref={box} class="relative min-h-0 flex-1">
        {width > 0 && (
          <svg
            width={width}
            height={height}
            class="absolute inset-0 fill-paper-3 text-xs tabular-nums"
            aria-hidden="true"
          >
            {across.map((y) => (
              <g key={y}>
                <path d={`M${left} ${Math.round(py(y)) + 0.5}H${width}`} stroke="var(--color-line)" />
                <text x={left - 8} y={py(y) + 4} text-anchor="end">
                  {figure(y, precision)}
                </text>
              </g>
            ))}
            {down.map((x) => (
              <text
                key={x}
                x={clamp(px(x), left, width - 2)}
                y={height - 4}
                text-anchor={px(x) < left + 16 ? 'start' : px(x) > width - 20 ? 'end' : 'middle'}
              >
                {write(x)}
              </text>
            ))}
            {spans.map(([a, b]) => {
              // Never thinner than a finger can see.
              const wide = Math.max(4, px(b) - px(a))
              const x = (px(a) + px(b) - wide) / 2
              return (
                <g key={a} fill="var(--color-amber)">
                  <rect x={x} y="6" width={wide} height={base - 6} opacity="0.16" />
                  <rect x={x} y={base - 3} width={wide} height="3" />
                </g>
              )
            })}
            {lines.map((line, i) => {
              const color = INK[line.ink ?? 'paper']
              const runs = drawn[i] ?? []
              return (
                <g key={line.name}>
                  {line.area &&
                    runs.map((run) => (
                      <path
                        key={run.path}
                        d={`${run.path}V${base}H${run.from}Z`}
                        fill={color}
                        opacity="0.1"
                      />
                    ))}
                  <path
                    d={runs.map(({ path }) => path).join('')}
                    fill="none"
                    stroke={color}
                    stroke-width="2"
                    stroke-linejoin="round"
                    stroke-linecap="round"
                  />
                </g>
              )
            })}
            {limits.map((limit) => (
              <g key={limit.name}>
                <path
                  d={`M${left} ${py(limit.at)}H${width}`}
                  stroke="var(--color-paper-2)"
                  stroke-width="1.5"
                  stroke-dasharray="6 4"
                />
                <text
                  x={width - 4}
                  y={py(limit.at) + (py(limit.at) < 24 ? 16 : -6)}
                  text-anchor="end"
                  class="fill-paper-2"
                  stroke="var(--color-night)"
                  stroke-width="4"
                  paint-order="stroke"
                >
                  {`${limit.name} ${figure(limit.at, digits)} ${unit}`}
                </text>
              </g>
            ))}
            {at !== null && at !== undefined && (
              <path d={`M${px(at)} 0V${base}`} stroke="var(--color-paper)" stroke-width="1" />
            )}
            {lines.map((line, i) => {
              const point = shown[i]
              return (
                point?.[1] != null && (
                  <circle
                    key={line.name}
                    cx={px(at ?? point[0])}
                    cy={py(point[1])}
                    r="4"
                    fill={INK[line.ink ?? 'paper']}
                    stroke="var(--color-night)"
                    stroke-width="2"
                  />
                )
              )
            })}
          </svg>
        )}
        <input
          type="range"
          class="absolute inset-y-0 right-1.5 h-full cursor-crosshair appearance-none bg-transparent [&::-webkit-slider-thumb]:h-0 [&::-webkit-slider-thumb]:w-0 [&::-webkit-slider-thumb]:appearance-none"
          style={{ left: `${left}px`, width: `${Math.max(0, width - left - 6)}px` }}
          aria-label={label}
          aria-valuetext={`${write(at ?? to)}: ${lines
            .map(
              (line, i) =>
                `${line.name} ${shown[i]?.[1] == null ? NONE : figure(shown[i]?.[1], digits)} ${unit}`,
            )
            .join(', ')}`}
          min={from}
          max={to}
          step={(to - from) / 200 || 1}
          value={at ?? to}
          onInput={(event) => move(event.currentTarget.valueAsNumber)}
          onPointerMove={(event) => {
            const { left, width } = event.currentTarget.getBoundingClientRect()
            setOver(from + clamp((event.clientX - left) / width, 0, 1) * (to - from))
          }}
          onPointerLeave={() => setOver(null)}
        />
      </div>
    </section>
  )
}
