import { useState } from 'preact/hooks'
import { ask, call } from '../bridge/client'
import type {
  Challenge,
  ChallengeMark,
  ChallengeReview,
  ChallengeRoute as Route,
  WorkshopCrossing,
} from '../bridge/types'
import { Button, Switch } from '../kit/controls'
import { Icon } from '../kit/Icon'
import { Dialog } from '../kit/overlay'
import { clamp, clock, figure } from '../lib/format'
import { t } from '../lib/t'
import { Challenges, challengeTitle, useAttempt } from './Challenges'

type Point = [number, number, ...unknown[]]
type Incident = Route['events'][number]
type Course = Challenge['kind'] | 'crossing'

/** North is up. Keep equal metres per pixel on both axes, including when a
 * section starts far from home or a lone contact was decimated out of the trail. */
export function reviewMap(review: Route, orbit: boolean) {
  // Keep the frame still when toggling the previous attempt.
  const all: Point[] = [
    [-2, -2],
    [2, 2],
    ...review.path,
    ...review.reference,
    ...review.events,
    ...(review.ghost ?? []),
  ]
  const tree = review.reference[0]
  if (orbit && tree) all.push([tree[0] - 10, tree[1] - 10], [tree[0] + 10, tree[1] + 10])
  const east = all.map(([e]) => e)
  const north = all.map(([, n]) => n)
  const left = Math.min(...east)
  const bottom = Math.min(...north)
  const width = Math.max(...east) - left
  const height = Math.max(...north) - bottom
  const scale = Math.min(272 / width, 156 / height)
  const xy = ([e, n]: Point) => ({
    cx: 150 + (e - left - width / 2) * scale,
    cy: 92 - (n - bottom - height / 2) * scale,
  })
  const line = (points: Point[]) =>
    points
      .map((p) => {
        const { cx, cy } = xy(p)
        return `${cx},${cy}`
      })
      .join(' ')
  return { scale, xy, line }
}

/** Interpolate between simulator samples. Events carry their own exact position. */
export function pointAt(path: Route['path'], at: number): Point {
  const upper = path.findIndex(([, , time]) => time >= at)
  if (upper < 0) return path.at(-1) ?? [0, 0]
  const b = path[upper]
  const a = path[upper - 1]
  if (!b || !a || b[2] <= a[2]) return b ?? [0, 0]
  const k = (at - a[2]) / (b[2] - a[2])
  return [a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k]
}

/** Event boundaries use the simulator clock, including when a rehearsal
 * starts part-way through the walk. The newer cause wins at a shared edge. */
export function routeAt({ path, reference, events, sections }: Route, at: number) {
  const from = path[0]?.[2] ?? 0
  const end = path.at(-1)?.[2] ?? from
  const event = events.findLast(
    ([, , start, , until]) => start === at || (start < at && at < (until ?? start)),
  )
  const cursor = event?.[2] === at ? event : pointAt(path, at)
  // The walker shares the actual trail samples, the oak and mark are static.
  const subject =
    reference.length > 1
      ? pointAt(
          reference.map(([e, n], i) => [e, n, path[i]?.[2] ?? from]),
          at,
        )
      : reference[0]
  const section = sections.findLast((time) => time <= at)
  const stops = [from, ...sections, ...events.map((p) => p[2]), end].sort((a, b) => a - b)
  const prior = stops.findLast((s) => s < at) ?? end
  const next = stops.find((s) => s > at) ?? from
  return { from, end, event, cursor, subject, section, prior, next }
}

function timestamp(time: number) {
  const tenths = Math.round(time * 10)
  return clock(tenths / 10) + figure((tenths % 10) / 10, 1).slice(1)
}

function issue(event: Incident, course: Course) {
  switch (event[3]) {
    case 0:
      return t('Fuera de plano')
    case 1:
      return t('Contacto')
    case 2:
      return course === 'walk' ? t('Fuera del margen de 4–12 m') : t('Fuera del margen de 6–10 m')
    case 3:
      return t('Altura fuera de ~–7 m', figure(0.5, 1))
    case 4:
      return t('Busca un hueco entre las ramas')
  }
}

function ReviewDialog({
  challenge,
  review,
  close,
}: {
  challenge: Challenge | WorkshopCrossing
  review: Route
  close: () => void
}) {
  const { path, events, reference, sections } = review
  const { run, busy, note } = useAttempt()
  const [at, seek] = useState(review.focus ?? events[0]?.[2] ?? path.at(-1)?.[2] ?? 0)
  const course = 'kind' in challenge ? challenge.kind : 'crossing'
  const finished = 'review' in challenge ? !!challenge.review : challenge.complete !== null
  const ghost = 'practice' in challenge && challenge.practice ? undefined : review.ghost
  const [compare, setCompare] = useState(true)
  const legend = course === 'crossing' ? t('Primer intento completado') : t('Mejor intento anterior')
  const { from, end, cursor, subject, event, prior, next, section } = routeAt(review, at)
  const { scale, xy, line } = reviewMap({ ...review, ghost }, course === 'oak')
  const home = xy([0, 0])
  const distance = Math.hypot(cursor[0], cursor[1])
  const percent = (s: number) => `${((s - from) / Math.max(0.01, end - from)) * 100}%`
  const caption = event ? issue(event, course) : t('Distancia a la H')
  const metric = event ? `${figure((event[4] ?? event[2]) - event[2], 2)} s` : `${figure(distance, 2)} m`
  const target =
    course === 'oak'
      ? t('Encina')
      : course === 'walk'
        ? t('Caminante')
        : course === 'crossing'
          ? t('Puerta')
          : t('Marca')
  return (
    <Dialog
      wide
      title={t('Trayectoria')}
      onClose={close}
      actions={
        <>
          <Button icon="arrow-left" kind="quiet" class="tight:text-sm" onClick={close}>
            {finished ? t('Resultados') : t('Volver')}
          </Button>
          {course !== 'crossing' && section != null && (
            <Button
              icon="flag"
              class="tight:text-sm"
              disabled={busy}
              onClick={() => run('challenge.section', section)}
            >
              {t('Ensayar desde ~', clock(section))}
            </Button>
          )}
          {finished ? (
            <Button
              kind="primary"
              icon="rotate-ccw"
              class="tight:text-sm"
              disabled={busy}
              onClick={() => run(course === 'crossing' ? 'challenge.crossing' : 'challenge.retry')}
            >
              {t('Reintentar')}
            </Button>
          ) : (
            <Button kind="primary" icon="play" class="tight:text-sm" onClick={() => ask('sim.resume')}>
              {t('Continuar')}
            </Button>
          )}
        </>
      }
    >
      {note}
      <div class="grid grid-cols-[1.15fr_1fr] items-center gap-5 tight:gap-3">
        <div class="grid gap-1">
          <svg
            class="cut cut-8 w-full bg-night tight:max-h-39"
            viewBox="0 0 300 184"
            role="img"
            aria-label={t('Trayectoria')}
          >
            <g fill="none" stroke="var(--color-line-2)" stroke-width="1">
              <path d={`M0 ${home.cy}H300M${home.cx} 0V184`} stroke-dasharray="2 5" />
              <circle
                {...home}
                r={scale * (course === 'crossing' ? 1 : 1.85)}
                stroke="var(--color-paper-3)"
              />
              {course === 'oak' && subject && (
                <>
                  <circle
                    {...xy(subject)}
                    r={scale * 8}
                    stroke-width={scale * 4}
                    stroke="var(--color-plate-2)"
                  />
                  <circle {...xy(subject)} r={scale * 8} stroke-dasharray="3 4" />
                </>
              )}
              {course === 'walk' && (
                <polyline points={line(reference)} stroke="var(--color-ice)" stroke-dasharray="4 4" />
              )}
              {compare && ghost && (
                <polyline
                  data-prior-path
                  points={line(ghost)}
                  stroke="var(--color-mint)"
                  stroke-width="4"
                  stroke-dasharray="5 4"
                  stroke-linejoin="round"
                />
              )}
              <polyline points={line(path)} stroke="var(--color-paper-3)" stroke-width="1.5" />
              <polyline
                points={line([...path.filter(([, , s]) => s < at), cursor])}
                stroke="var(--color-flare)"
                stroke-width="2.5"
                stroke-linejoin="round"
              />
              {subject && (
                <circle {...xy(subject)} r="4" fill="var(--color-ice)" stroke="var(--color-night)" />
              )}
              {events.map((p) => {
                const end = p[4] ?? p[2]
                const color = p[3] === 1 ? 'var(--color-red)' : 'var(--color-amber)'
                return (
                  <g key={`${p[2]}/${p[3]}`}>
                    {end > p[2] && (
                      <polyline
                        points={line([
                          p,
                          ...path.filter(([, , s]) => s > p[2] && s < end),
                          pointAt(path, end),
                        ])}
                        stroke={color}
                        stroke-width="3"
                        stroke-linejoin="round"
                      />
                    )}
                    <circle {...xy(p)} r={event === p ? 4.5 : 3.5} fill={color} stroke="var(--color-night)" />
                  </g>
                )
              })}
            </g>
            <text
              x={home.cx + 9}
              y={home.cy + 4}
              text-anchor="middle"
              class="fill-paper font-semibold text-xs"
            >
              H
            </text>
            <circle {...xy(cursor)} r="7" fill="none" stroke="var(--color-paper)" stroke-width="2" />
          </svg>
          <div class="flex items-center justify-center gap-2 text-xs">
            <span class="h-0.5 w-4 bg-flare" />
            {ghost ? t('Intento actual') : t('Dron')}
            <span class="ml-3 size-2 rounded-full bg-ice" />
            {target}
          </div>
        </div>
        <div class="grid min-w-0 gap-1 tight:text-sm">
          <p class="flex items-center justify-between gap-2 text-balance font-medium text-paper">
            <span class={event && (event[3] === 1 ? 'text-red' : 'text-amber')}>{caption}</span>
            <span class="shrink-0 tabular-nums">{metric}</span>
          </p>
          <p class="flex justify-between text-sm tabular-nums">
            <span>{timestamp(at)}</span>
            <span>{timestamp(end)}</span>
          </p>
          <div class="relative flex">
            <input
              type="range"
              class="range"
              min={from}
              max={Math.max(from + 0.01, end)}
              step="0.01"
              value={at}
              data-steps="50"
              disabled={end <= from}
              aria-label={t('Repasar')}
              aria-valuetext={`${timestamp(at)} · ${caption} · ${metric}`}
              style={{ '--fill': percent(at) }}
              onInput={(e) => seek(e.currentTarget.valueAsNumber)}
              onKeyDown={(e) => {
                if (e.key !== 'ArrowLeft' && e.key !== 'ArrowRight') return
                e.preventDefault()
                seek(clamp(Math.round((at + (e.key === 'ArrowLeft' ? -0.5 : 0.5)) * 100) / 100, from, end))
              }}
            />
            <div class="pointer-events-none absolute inset-x-[7px] top-1" aria-hidden="true">
              {sections.map((s) => (
                <span key={s} class="absolute h-1.5 w-0.5 bg-ice" style={{ left: percent(s) }} />
              ))}
              {events.map((p) => (
                <span
                  key={`${p[2]}/${p[3]}`}
                  class={`absolute min-w-1 h-1 ${p[3] === 1 ? 'bg-red' : 'bg-amber'}`}
                  style={{ left: percent(p[2]), width: percent(from + (p[4] ?? p[2]) - p[2]) }}
                />
              ))}
            </div>
          </div>
          <div class="flex items-center justify-between gap-2">
            <Button
              icon="chevron-left"
              label={t('Punto anterior')}
              disabled={end <= from}
              onClick={() => seek(prior)}
            />
            <span class="text-center text-sm tabular-nums">
              {t('Incidentes')} · {event ? `${events.indexOf(event) + 1} / ${events.length}` : events.length}
            </span>
            <Button
              icon="chevron-right"
              label={t('Punto siguiente')}
              disabled={end <= from}
              onClick={() => seek(next)}
            />
          </div>
          {ghost && (
            <div class="flex items-center gap-2 text-sm tight:text-xs">
              <span class="w-5 shrink-0 border-mint border-t-2 border-dashed" />
              <span class="flex-1 text-balance">{legend}</span>
              <Switch label={legend} on={compare} onChange={setCompare} />
            </div>
          )}
        </div>
      </div>
    </Dialog>
  )
}

/** Fetch the trail only on demand at pause or after the workshop stop. */
export function PauseReview({ challenge }: { challenge: Challenge | WorkshopCrossing }) {
  const [route, setRoute] = useState<Route | null>(null)
  const [failed, setFailed] = useState(false)
  const open = async () => {
    try {
      const result = await call<Route | null>('challenge.review')
      setFailed(!result)
      setRoute(result)
    } catch {
      setFailed(true)
    }
  }
  if (!challenge.canReview) return null
  return (
    <>
      <Button data-challenge-review icon="history" onClick={open}>
        {t('Repasar')}
      </Button>
      {failed && (
        <p role="alert" class="col-span-full text-amber">
          {t('No se pudo abrir el repaso.')}
        </p>
      )}
      {route && <ReviewDialog challenge={challenge} review={route} close={() => setRoute(null)} />}
    </>
  )
}

function comparison(mark: ChallengeMark) {
  if (!mark.complete) return mark.title
  const landing = `${figure(mark.error, 2)} m`
  return mark.framed == null ? landing : `${mark.framed} % · ${landing}`
}

function Metric({ name, value }: { name: string; value: string }) {
  return (
    <div class="flex-1">
      <dt class="text-sm">{name}</dt>
      <dd class="display text-d2 text-paper tabular-nums tight:text-d1">{value}</dd>
    </div>
  )
}

export function Results({ challenge, review }: { challenge: Challenge; review: ChallengeReview }) {
  const [detail, setDetail] = useState(false)
  const { run, busy, note } = useAttempt()
  const { result, best, previous } = review
  const duration = Math.max(0, challenge.elapsed - (review.path[0]?.[2] ?? 0))
  return (
    <Dialog
      wide
      title={challenge.practice && result.complete ? t('Ensayo terminado') : result.title}
      actions={
        <>
          <Button kind="quiet" class="tight:text-sm" onClick={() => ask('challenge.free')}>
            {t('Vuelo libre')}
          </Button>
          <Challenges disabled={busy} />
          <Button
            autofocus
            icon="rotate-ccw"
            kind="primary"
            class="tight:text-sm"
            disabled={busy}
            onClick={() => run('challenge.retry')}
          >
            {t('Reintentar')}
          </Button>
        </>
      }
    >
      {note}
      <div class="grid gap-3 tight:gap-1">
        <div class="flex items-center gap-2 tight:text-sm">
          <Icon
            name={result.complete ? 'circle-check' : 'flag'}
            class={result.complete ? 'text-mint' : 'text-amber'}
          />
          <span class="flex-1 font-medium text-paper">{challengeTitle(challenge)}</span>
          <span class="tabular-nums">{clock(duration)}</span>
        </div>
        {!result.complete && challenge.cue && (
          <p class="text-balance text-amber tight:text-sm">{challenge.cue}</p>
        )}
        <dl class="flex gap-4 border-line border-y py-3 tight:py-1">
          {result.framed != null && <Metric name={t('En plano')} value={`${result.framed} %`} />}
          {result.error != null && (
            <Metric name={t('Distancia a la H')} value={`${figure(result.error, 2)} m`} />
          )}
          <Metric name={t('Contactos')} value={String(result.contacts)} />
        </dl>
        {challenge.practice ? (
          <p class="text-ice text-sm">{t('Ensayo · No cambia tus marcas.')}</p>
        ) : (
          (previous || best) && (
            <dl class="flex flex-wrap gap-x-6 text-sm tabular-nums tight:text-xs">
              {previous && (
                <div class="flex gap-2">
                  <dt>{t('Intento anterior')}</dt>
                  <dd class="font-medium text-paper">{comparison(previous)}</dd>
                </div>
              )}
              {best && (
                <div class="flex gap-2">
                  <dt>{t('Mejor de la sesión')}</dt>
                  <dd class="font-medium text-paper">{comparison(best)}</dd>
                </div>
              )}
            </dl>
          )
        )}
        <div class="flex flex-wrap gap-2 text-paper tight:text-sm">
          <Button data-challenge-review icon="history" onClick={() => setDetail(true)}>
            {t('Repasar')}
          </Button>
          {challenge.section && (
            <Button icon="flag" disabled={busy} onClick={() => run('challenge.section')}>
              {t('Ensayar el tramo')}
            </Button>
          )}
        </div>
      </div>
      {detail && <ReviewDialog challenge={challenge} review={review} close={() => setDetail(false)} />}
    </Dialog>
  )
}
