import type { ComponentChildren } from 'preact'
import { useMemo, useState } from 'preact/hooks'
import { call, leaving, linked } from '../bridge/client'
import { Button } from '../kit/controls'
import { Dialog } from '../kit/overlay'
import { cx, figure } from '../lib/format'
import { t } from '../lib/t'

export interface Outcome {
  seconds: number
  length: number
  low: number
  passes: [number, number] | null
  complete: boolean
  result: string
}

/** Both tracks share one local origin. Horizontal offsets in metres, north up. */
export type Sample = [
  time: number,
  gap: number,
  referenceHeight: number,
  testHeight: number,
  referenceEast: number,
  referenceNorth: number,
  testEast: number,
  testNorth: number,
]
type Profile = [Sample, ...Sample[]]
export type Spot = [east: number, north: number]
type Delay = { ms: number; outcome: Outcome; profile: Profile }
export interface Trial {
  orbit: boolean
  calm: Outcome
  wind: Outcome
  profile: Profile
  delays: Delay[]
}

/** A delayed aircraft can be on the very same path. Compare each test
 * position with the nearest point of the reference line, including pauses.
 * The plot uses two short 45 s traces, sampled at 10 Hz. */
function trackPoint(line: Spot[], sample: Sample) {
  const [, , , , , , x, y] = sample
  let best = Number.POSITIVE_INFINITY
  let [east, north] = [x, y]
  line.forEach((b, i) => {
    const a = line[i - 1] ?? b
    const [dx, dy] = [b[0] - a[0], b[1] - a[1]]
    const along = ((x - a[0]) * dx + (y - a[1]) * dy) / (dx * dx + dy * dy || 1)
    const t = Math.max(0, Math.min(1, along))
    const [e, n] = [a[0] + t * dx, a[1] + t * dy]
    const near = (x - e) ** 2 + (y - n) ** 2
    if (near < best) [best, east, north] = [near, e, n]
  })
  return { gap: Math.sqrt(best), east, north }
}

/** Plot by time, even when either run ends between regular samples. `rest` is
 * the way on of a reference that outlives the test: its line does not end there. */
export function windPlot(profile: Trial['profile'], rest: Spot[] = []) {
  const first = profile[0][0]
  const last = profile.at(-1)?.[0] ?? first
  const peak = profile.reduce((a, b) => (b[1] > a[1] ? b : a))
  const line = [...profile.map((p): Spot => [p[4], p[5]]), ...rest]
  const spots = new Map(profile.map((s) => [s, trackPoint(line, s)]))
  const near = (sample: Sample) => spots.get(sample) ?? trackPoint(line, sample)
  const distance = (sample: Sample) => near(sample).gap
  const farthest = profile.reduce((a, b) => (distance(b) > distance(a) ? b : a))
  const x = (p: Sample) => (p[0] - first) / (last - first || 1)
  // The distance to the line is never the larger of the two: one scale serves both.
  const level = (metres: number) => 96 - 92 * (metres / (peak[1] || 1))
  const y = (p: Sample) => level(p[1])
  const curve = (of: (p: Sample) => number) =>
    profile.map((p) => `${(x(p) * 1000).toFixed(2)},${level(of(p)).toFixed(2)}`).join(' ')
  const [points, away] = [curve((p) => p[1]), curve(distance)]
  const at = (time: number) =>
    profile.reduce((a, b) => (Math.abs(b[0] - time) < Math.abs(a[0] - time) ? b : a))
  return { first, last, peak, farthest, near, distance, points, away, x, y, at }
}

export const seconds = (s: number) => `${figure(s, 2)} s`
export const height = (m: number) => `${figure(m, 2)} m`
export const apart = (m: number) => (m < 1 ? `${figure(m * 100, 1)} cm` : height(m))

/** Use one physical scale for both axes and both tracks. In detail the
 * midpoint follows the cursor, but scale stays fixed while scrubbing. */
export function windView(profile: Trial['profile'], sample: Sample, detail: boolean) {
  const east = profile.flatMap((p) => [p[4], p[6]])
  const north = profile.flatMap((p) => [p[5], p[7]])
  const west = Math.min(...east)
  const south = Math.min(...north)
  const width = Math.max(...east) - west
  const depth = Math.max(...north) - south
  const peak = Math.max(...profile.map((p) => p[1]))
  const overview = Math.min(168 / Math.max(0.25, width), 92 / Math.max(0.25, depth))
  const scale = detail ? Math.max(overview, 64 / Math.max(0.01, peak)) : overview
  const cx = detail ? (sample[4] + sample[6]) / 2 : west + width / 2
  const cy = detail ? (sample[5] + sample[7]) / 2 : south + depth / 2
  const project = (e: number, n: number) => ({ x: 100 + (e - cx) * scale, y: 62 - (n - cy) * scale })
  const tracks = [4, 6].map((i) =>
    profile
      .map((p) => {
        const { x, y } = project(p[i] as number, p[i + 1] as number)
        return `${x.toFixed(2)},${y.toFixed(2)}`
      })
      .join(' '),
  )
  return { tracks, scale, project, a: project(sample[4], sample[5]), b: project(sample[6], sample[7]) }
}

export type View = ReturnType<typeof windView>

export function Paths({
  profile,
  sample,
  more,
}: {
  profile: Trial['profile']
  sample: Sample
  /** What else to draw, under the two aircraft. */
  more?: (view: View) => ComponentChildren
}) {
  const [detail, zoom] = useState(false)
  const view = useMemo(() => windView(profile, sample, detail), [profile, sample, detail])
  const { tracks, scale, a, b } = view
  const label = detail ? t('Ver las dos trayectorias') : t('Ampliar la separación')
  return (
    <button
      type="button"
      class="cut cut-8 edge relative min-w-0 overflow-hidden bg-night hover:bg-plate-2"
      data-wind-paths
      title={label}
      aria-label={label}
      aria-pressed={detail}
      onClick={() => zoom(!detail)}
    >
      <svg class="absolute inset-0 h-full w-full overflow-visible" aria-hidden="true" viewBox="0 0 200 124">
        <path d="M-900 62H1100M100-900V1100" stroke="var(--color-line-2)" />
        <polyline points={tracks[1]} fill="none" stroke="var(--color-ice)" stroke-width="2" />
        <polyline
          points={tracks[0]}
          fill="none"
          stroke="var(--color-paper)"
          stroke-width="1.5"
          stroke-dasharray="4 4"
        />
        {more?.(view)}
        <line x1={a.x} y1={a.y} x2={b.x} y2={b.y} stroke="var(--color-amber)" stroke-width="2" />
        <circle
          cx={a.x}
          cy={a.y}
          r="7"
          stroke="var(--color-paper)"
          stroke-width="2"
          fill="var(--color-night)"
        />
        <rect
          x={b.x - 4}
          y={b.y - 4}
          width="8"
          height="8"
          fill="var(--color-ice)"
          transform={`rotate(45 ${b.x} ${b.y})`}
        />
        <path d="M5 109v4h48v-4" fill="none" stroke="var(--color-paper)" />
        <text x="5" y="106" fill="var(--color-paper)" font-size="12">
          {apart(48 / scale)}
        </text>
      </svg>
      <span class="absolute top-1 left-2 text-xs text-paper-2">↑ {t('N')}</span>
      <span class="absolute top-1 right-2 text-sm text-paper">{detail ? '−' : '+'}</span>
    </button>
  )
}

/** Runs along the common time of both, over whatever is drawn under it. */
export function Scrub({
  plot,
  profile,
  sample,
  select,
  width = '100%',
}: {
  plot: ReturnType<typeof windPlot>
  profile: Trial['profile']
  sample: Sample
  select: (sample: Sample) => void
  /** How much of the axis it takes. */
  width?: string
}) {
  return (
    <input
      type="range"
      class="absolute inset-0 h-full cursor-pointer appearance-none bg-transparent [&::-webkit-slider-thumb]:h-0 [&::-webkit-slider-thumb]:w-0 [&::-webkit-slider-thumb]:appearance-none"
      style={{ width }}
      aria-label={t('Separación horizontal')}
      aria-valuetext={`${seconds(sample[0])} · ${apart(sample[1])}`}
      min={plot.first}
      max={plot.last}
      disabled={plot.last === plot.first}
      step={0.01}
      data-steps={100}
      value={sample[0]}
      onInput={(event) => select(plot.at(event.currentTarget.valueAsNumber))}
      onKeyDown={(event) => {
        const by = { ArrowRight: 1, ArrowUp: 1, ArrowLeft: -1, ArrowDown: -1 }[event.key]
        if (!by) return
        event.preventDefault()
        // By its time: a trial that is repeated brings samples of its own.
        const next = profile.indexOf(plot.at(sample[0])) + by
        select(event.shiftKey ? plot.at(sample[0] + by) : (profile[next] ?? sample))
      }}
    />
  )
}

function Difference({ trial, close, follow }: { trial: Trial; close: () => void; follow: boolean }) {
  const [delay, choose] = useState<Delay>()
  return (
    <Dialog
      title={t('Viento y retraso')}
      wide
      onClose={close}
      actions={
        <Button autofocus onClick={close}>
          {t('Cerrar')}
        </Button>
      }
    >
      <div class="flex flex-wrap gap-2">
        <Button data-wind-delay={0} pressed={!delay} icon="wind" onClick={() => choose(undefined)}>
          {t('Viento')}
        </Button>
        {trial.delays.map((one) => (
          <Button key={one.ms} data-wind-delay={one.ms} pressed={delay === one} onClick={() => choose(one)}>
            {t('Retraso')} · {one.ms} ms
          </Button>
        ))}
      </div>
      <p>
        {delay
          ? t('El viento es idéntico. Los mandos del rombo azul responden ~ ms más tarde.', delay.ms)
          : t(
              'Dos copias del mismo ejercicio, una con viento simulado. La gráfica termina cuando se detiene la primera.',
            )}{' '}
        {follow && t('Esta comparación no simula la pérdida de referencia.')}
      </p>
      <Plot key={delay?.ms ?? 0} trial={trial} delay={delay} />
    </Dialog>
  )
}

function Plot({ trial, delay }: { trial: Trial; delay?: Delay }) {
  const profile = delay?.profile ?? trial.profile
  const plot = useMemo(() => windPlot(profile), [profile])
  const [sample, select] = useState(plot.peak)
  const runs = delay ? [trial.wind, delay.outcome] : [trial.calm, trial.wind]
  const baseline = delay ? t('Distancia al trazado sin retraso') : t('Distancia al trazado sin viento')
  const readings = [
    [t('Duración'), ...runs.map((r) => seconds(r.seconds))],
    [t('Distancia horizontal'), ...runs.map((r) => `${figure(r.length, 1)} m`)],
    [t('Altura mínima'), ...runs.map((r) => height(r.low))],
  ]
  if (runs.some((r) => r.passes)) {
    readings.push([
      trial.orbit ? t('Cuartos de vuelta') : t('Pasadas completas'),
      ...runs.map((r) => r.passes?.join(' / ') ?? '—'),
    ])
  }
  const left = `${100 * plot.x(sample)}%`
  const top = `${plot.y(sample)}%`
  return (
    <>
      <div class="grid gap-2" data-wind-plot>
        <div class="flex flex-wrap items-center justify-between gap-2">
          <div>
            <h3 class="font-medium">{t('Separación en el mismo instante')}</h3>
            <div class="display text-d2 text-paper tabular-nums">
              {apart(sample[1])} <span class="text-d1 text-paper-3">· {seconds(sample[0])}</span>
            </div>
          </div>
          <Button
            data-wind-peak
            kind="quiet"
            icon="wind"
            label={`${t('Separación en el mismo instante')} · ${t('Máximo')} · ${apart(plot.peak[1])}`}
            onClick={() => select(plot.peak)}
          >
            {t('Máximo')} · {apart(plot.peak[1])}
          </Button>
        </div>
        <div class="grid grid-cols-[minmax(0,1fr)_33%] gap-3">
          <div class="grid gap-1">
            <div class="relative h-28 compact:h-20">
              <svg
                class="absolute inset-0 h-full w-full text-ice"
                aria-hidden="true"
                viewBox="0 0 1000 100"
                preserveAspectRatio="none"
              >
                <path
                  d="M0 4H1000 M0 50H1000 M0 96H1000"
                  stroke="var(--color-line-2)"
                  stroke-width="1"
                  vector-effect="non-scaling-stroke"
                />
                <polygon points={`0,96 ${plot.points} 1000,96`} fill="currentColor" opacity="0.11" />
                <polyline
                  points={plot.points}
                  fill="none"
                  stroke="currentColor"
                  stroke-width="2"
                  vector-effect="non-scaling-stroke"
                />
              </svg>
              <span class="absolute inset-y-0 w-px bg-paper" style={{ left }} />
              <span
                class="absolute size-2.5 -translate-x-1/2 -translate-y-1/2 rotate-45 bg-paper"
                style={{ left, top }}
              />
              <Scrub plot={plot} profile={profile} sample={sample} select={select} />
            </div>
            <div aria-hidden="true" class="flex justify-between text-paper-3 text-sm tabular-nums">
              <span>{seconds(plot.first)}</span>
              <span>{seconds(plot.last)}</span>
            </div>
          </div>
          <Paths profile={profile} sample={sample} />
        </div>
        <div class="flex flex-wrap items-center justify-between gap-2 border-line border-t pt-2">
          <div class="tabular-nums">
            {baseline} <strong class="text-paper">{apart(plot.distance(sample))}</strong>
          </div>
          <Button
            data-path-peak
            kind="quiet"
            icon="route"
            label={`${baseline} · ${t('Máximo')} · ${apart(plot.distance(plot.farthest))}`}
            onClick={() => select(plot.farthest)}
          >
            {t('Máximo')} · {apart(plot.distance(plot.farthest))}
          </Button>
        </div>
      </div>
      <table class="w-full table-fixed wrap-anywhere text-end tabular-nums">
        <thead>
          <tr>
            <th class="w-[36%]" />
            <th scope="col" class="text-end font-medium text-paper">
              <span aria-hidden="true">○ </span>
              {delay ? t('Sin retraso') : t('Sin viento')}
            </th>
            <th scope="col" class="text-end font-medium text-ice">
              <span aria-hidden="true">◆ </span>
              {delay ? `+${delay.ms} ms` : t('Con viento')}
            </th>
          </tr>
        </thead>
        <tbody>
          <tr class="border-line border-b">
            <th scope="row" class="py-2 text-start font-normal">
              {t('Altura')} · {seconds(sample[0])}
            </th>
            <td class="text-paper">{height(sample[2])}</td>
            <td class="text-ice">{height(sample[3])}</td>
          </tr>
          {readings.map(([label, a, b]) => (
            <tr key={label} class="border-line border-b">
              <th scope="row" class="py-1.5 text-start font-normal">
                {label}
              </th>
              <td class="text-paper">{a}</td>
              <td class="text-ice">{b}</td>
            </tr>
          ))}
          <tr>
            <th scope="row" class="pt-2 text-start align-top font-normal">
              {t('Resultados')}
            </th>
            {runs.map((r) => (
              <td
                key={r === trial.calm ? 'calm' : 'wind'}
                class={cx('ps-3 pt-2 align-top', r.complete ? 'text-mint' : 'text-amber')}
              >
                {r.result}
              </td>
            ))}
          </tr>
        </tbody>
      </table>
    </>
  )
}

/** Only mounted in the guided task chooser. Losing it also discards a late reply. */
export function WindTrial({ follow }: { follow: boolean }) {
  const [trial, setTrial] = useState<Trial | null>(null)
  const [busy, setBusy] = useState(false)
  const [failed, setFailed] = useState(false)
  const run = async () => {
    if (busy) return
    setBusy(true)
    setFailed(false)
    try {
      const result = await call<Trial | null>('pilot.wind')
      if (result?.profile.length) setTrial(result)
      else setFailed(true)
    } catch {
      setFailed(true)
    } finally {
      setBusy(false)
    }
  }
  return (
    <>
      <Button
        data-wind-trial
        icon="wind"
        busy={busy}
        onClick={run}
        class="h-auto min-h-11 whitespace-normal! py-2"
      >
        {t('Viento y retraso')}
      </Button>
      {failed && (
        <p role="status" class="text-amber">
          {t('No se pudo calcular')}
        </p>
      )}
      {trial && <Difference trial={trial} follow={follow} close={() => setTrial(null)} />}
    </>
  )
}

export function WindOption({ follow }: { follow: boolean }) {
  return linked.value && !leaving.value ? <WindTrial follow={follow} /> : null
}
