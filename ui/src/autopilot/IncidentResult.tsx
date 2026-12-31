import type { ComponentChildren } from 'preact'
import { useMemo, useState } from 'preact/hooks'
import { Button } from '../kit/controls'
import { Icon } from '../kit/Icon'
import { Note, TEXT } from '../kit/layout'
import { item } from '../kit/lists'
import { cx, figure, NONE } from '../lib/format'
import { msg, t } from '../lib/t'
import {
  ABOUT,
  type Change,
  changes,
  type IncidentTrial,
  KINDS,
  type Moment,
  type Run,
  story,
  ticks,
} from './incidents'
import {
  apart,
  height,
  Paths,
  type Sample,
  Scrub,
  type Spot,
  seconds,
  type View,
  windPlot,
} from './WindTrial'

/** As the plan draws them. «Base» in the texts: «referencia» there is what the drone follows. */
const SIDES = [
  { mark: '○', name: msg('Base'), ink: 'text-paper', bar: 'bottom-2.5 border border-paper-2' },
  { mark: '◆', name: msg('Ensayo'), ink: 'text-ice', bar: 'bottom-0 bg-ice' },
] as const
const BOTH = { mark: '○◆', name: msg('Base y ensayo') }
type Side = (typeof SIDES)[number] & { run: Run }

/** What changed between the two copies, how each one went, when and by how much. */
export function Result({
  trial,
  note,
  pinned,
  onPin,
  onIsolate,
  onRestore,
}: {
  trial: IncidentTrial
  /** Why it is not the answer to what is being asked now. */
  note: ComponentChildren
  pinned: boolean
  onPin: () => void
  onIsolate?: (change: Change) => void
  onRestore?: () => void
}) {
  const { profile, rest, reference, test } = trial
  const sides = [
    { ...SIDES[0], run: reference },
    { ...SIDES[1], run: test },
  ]
  const plot = useMemo(() => windPlot(profile, rest[0]), [profile, rest])
  const [sample, select] = useState(plot.peak)
  const differ = changes(reference.what, test.what)
  const readings = [
    ...reference.facts.map(({ label, value }) => [
      label,
      value,
      test.facts.find((fact) => fact.label === label)?.value ?? NONE,
    ]),
    [t('Distancia horizontal'), ...sides.map(({ run }) => `${figure(run.length, 1)} m`)],
    [t('Altura mínima'), ...sides.map(({ run }) => height(run.low))],
    [`${t('Altura')} · ${seconds(sample[0])}`, height(sample[2]), height(sample[3])],
  ]
  return (
    <div class="grid gap-5 p-5 compact:gap-4 compact:p-4" data-incident-result>
      {note}
      {trial.moved && (
        <Note title={t('Han cambiado las condiciones de partida. Ambas copias se han vuelto a simular.')} />
      )}
      <header class="flex flex-wrap items-start gap-4">
        <div class="grid min-w-0 flex-1 basis-64 gap-1">
          <h3 class="display text-d1">{countOf(differ.length)}</h3>
          <ul>
            {differ.map((change) => (
              <li key={change.kind + change.text} class="flex items-center gap-2">
                <Icon name={ABOUT[change.kind].icon} size={18} class="shrink-0 text-paper-3" />
                <span class="min-w-0 flex-1">
                  {t(ABOUT[change.kind].name)} <span class="text-paper-2 tabular-nums">{change.text}</span>
                </span>
                {differ.length > 1 && onIsolate && (
                  <Button
                    kind="quiet"
                    class="text-ice text-sm"
                    data-incident-only={change.field ?? change.kind}
                    label={`${t('Aislar')} · ${t(ABOUT[change.kind].name)} · ${change.text}`}
                    onClick={() => onIsolate(change)}
                  >
                    {t('Aislar')}
                  </Button>
                )}
              </li>
            ))}
          </ul>
          {differ.length > 1 && onIsolate && (
            <p class="text-paper-2 text-sm">
              {t('Aislar repite el ensayo con una base que solo difiere en ese cambio.')}
            </p>
          )}
          {onRestore && (
            <Button
              class="w-fit max-w-full h-auto! min-h-11 whitespace-normal! text-sm"
              data-incident-all
              icon="rotate-ccw"
              onClick={onRestore}
            >
              {t('Comparar todos los cambios')}
            </Button>
          )}
          {trial.same && (
            <p class="flex gap-2 text-mint">
              <Icon name="circle-check" size={18} class="mt-0.5" />
              {t('Repetido: el resultado es idéntico.')}
            </p>
          )}
        </div>
        <Button data-incident-pin icon="flag" pressed={pinned} onClick={onPin}>
          {t('Usar como base')}
        </Button>
      </header>
      <dl class="grid gap-1">
        {sides.map(({ mark, name, ink, run }) => (
          <div key={mark} class="flex items-baseline gap-3">
            <dt class="w-28 shrink-0 text-paper-2">
              <span aria-hidden="true" class={ink}>
                {mark}
              </span>{' '}
              {t(name)}
            </dt>
            <dd class={cx('font-medium', run.complete ? 'text-mint' : 'text-amber')}>
              {run.result} <span class="text-paper-2 tabular-nums">· {seconds(run.seconds)}</span>
            </dd>
          </div>
        ))}
      </dl>
      <Timeline sides={sides} profile={profile} plot={plot} sample={sample} select={select} />
      <div class="grid grid-cols-[3fr_2fr] gap-5 tight:grid-cols-1 compact:gap-4">
        <section class="min-w-0">
          <h3 class="pb-1 font-medium">{t('Qué pasó')}</h3>
          <ol class="border-line border-t">
            {story(trial).map((one) => (
              <li key={`${one.at}${one.who}${one.title}`}>
                <Event one={one} sample={sample} last={plot.last} onSeek={(at) => select(plot.at(at))} />
              </li>
            ))}
          </ol>
        </section>
        <div class="grid min-h-56">
          <Paths
            profile={profile}
            sample={sample}
            more={(view) => <Beyond view={view} trial={trial} to={plot.near(sample)} />}
          />
        </div>
      </div>
      <table class="w-full table-fixed wrap-anywhere text-end tabular-nums">
        <thead>
          <tr>
            <th class="w-[40%]" />
            {SIDES.map(({ mark, name, ink }) => (
              <th key={mark} scope="col" class={cx('text-end font-medium', ink)}>
                <span aria-hidden="true">{mark} </span>
                {t(name)}
              </th>
            ))}
          </tr>
        </thead>
        <tbody>
          {readings.map(([label, a, b]) => (
            <tr key={label} class={cx('border-line border-b', a === b && 'text-paper-3')}>
              <th scope="row" class="py-1.5 text-start font-normal text-paper-2">
                {label}
              </th>
              <td>{a}</td>
              <td>{b}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  )
}

export const countOf = (count: number) =>
  count > 1 ? t('Cambian ~ cosas a la vez', count) : count ? t('Solo cambia una cosa') : t('No cambia nada')

/** The two distances and, on the same axis, when each thing went wrong and when each copy ended. */
function Timeline({
  sides,
  profile,
  plot,
  sample,
  select,
}: {
  sides: Side[]
  profile: IncidentTrial['profile']
  plot: ReturnType<typeof windPlot>
  sample: Sample
  select: (sample: Sample) => void
}) {
  const span = Math.max(...sides.map(({ run }) => run.seconds))
  const left = (time: number) => `${(100 * time) / span}%`
  const stretch = (from: number, to: number) => ({ left: left(from), width: left(to - from) })
  const lanes = KINDS.map((kind) => ({
    kind,
    bars: sides.flatMap(({ mark, bar, run }) => {
      const when = run.happened[kind]
      if (when == null) return []
      const [from, to] = typeof when === 'number' ? [when, when] : when
      return [{ mark, bar, from, to }]
    }),
  }))
  // What several of them cover is shaded once.
  const shades = new Map(lanes.flatMap(({ bars }) => bars.map((bar) => [`${bar.from}-${bar.to}`, bar])))
  const curves = [
    {
      name: t('Separación en el mismo instante'),
      ink: 'text-amber',
      points: plot.points,
      of: (at: Sample) => at[1],
      most: plot.peak,
    },
    {
      name: t('Distancia al trazado de la base'),
      ink: 'text-ice',
      dash: '5 4',
      points: plot.away,
      of: plot.distance,
      most: plot.farthest,
    },
  ]
  return (
    <section class="grid gap-3">
      <div class="flex flex-wrap gap-x-8 gap-y-2">
        {curves.map(({ name, ink, dash, of, most }) => (
          <div key={name} class="min-w-0">
            <h4 class="flex items-center gap-2 text-paper-2 text-sm">
              <svg class={cx('shrink-0', ink)} width="23" height="4" aria-hidden="true">
                <path d="M0 2H23" stroke="currentColor" stroke-width="3" stroke-dasharray={dash} />
              </svg>
              {name}
            </h4>
            <div class="flex items-center gap-1">
              <span class="display text-d2 tabular-nums">{apart(of(sample))}</span>
              <Button
                data-incident-peak
                kind="quiet"
                label={`${name} · ${t('Máximo')} · ${apart(of(most))}`}
                onClick={() => select(most)}
              >
                {t('Máximo')} · {apart(of(most))}
              </Button>
            </div>
          </div>
        ))}
      </div>
      <div class="relative">
        {/* The range says where the cursor is and the list below, all that is drawn here. */}
        <div aria-hidden="true" class="text-xs tabular-nums">
          <div class="relative h-36 compact:h-28">
            {[...shades].map(([key, { from, to }]) => (
              <span key={key} class="absolute inset-y-0 bg-paper/8" style={stretch(from, to)} />
            ))}
            <svg
              class="absolute inset-0 h-full w-full"
              aria-hidden="true"
              viewBox="0 0 1000 100"
              preserveAspectRatio="none"
            >
              <path
                d="M0 4H1000M0 50H1000M0 96H1000"
                stroke="var(--color-line-2)"
                vector-effect="non-scaling-stroke"
              />
            </svg>
            <svg
              class="absolute inset-y-0 left-0 h-full"
              style={{ width: left(plot.last) }}
              aria-hidden="true"
              viewBox="0 0 1000 100"
              preserveAspectRatio="none"
            >
              <polygon points={`0,96 ${plot.points} 1000,96`} fill="var(--color-amber)" opacity="0.12" />
              {curves.map(({ ink, points, dash }) => (
                <polyline
                  key={ink}
                  class={ink}
                  points={points}
                  fill="none"
                  stroke="currentColor"
                  stroke-width="2"
                  stroke-dasharray={dash}
                  vector-effect="non-scaling-stroke"
                />
              ))}
            </svg>
          </div>
          {lanes.map(
            ({ kind, bars }) =>
              !!bars.length && (
                <div key={kind} class="relative mt-1.5 h-9">
                  <span
                    class="absolute top-0 flex items-center gap-1.5 whitespace-nowrap text-paper-2"
                    // Near the end the words go before it, and not out of the plot.
                    style={{
                      left: `min(${left(Math.min(...bars.map(({ from }) => from)))}, calc(100% - 200px))`,
                    }}
                  >
                    <Icon name={ABOUT[kind].icon} size={14} />
                    {t(ABOUT[kind].name)}
                  </span>
                  {bars.map(({ mark, bar, from, to }) => (
                    <span key={mark} class={cx('absolute h-1.5 min-w-1.5', bar)} style={stretch(from, to)} />
                  ))}
                </div>
              ),
          )}
          <div class="mt-2 border-line-2 border-t pt-1">
            {sides.map(({ mark, ink, run }) => (
              <div key={mark} class={cx('relative h-3.5', ink)}>
                <span class="absolute top-1/2 h-px bg-current" style={stretch(0, run.seconds)} />
                <span
                  class="absolute -translate-x-1/2 bg-night leading-3.5"
                  style={{ left: left(run.seconds) }}
                >
                  {mark}
                </span>
              </div>
            ))}
          </div>
          <div class="relative h-5 text-paper-3">
            {ticks(span)
              // The label of the cursor takes the place of the nearest.
              .filter((time) => Math.abs(time - sample[0]) > span / 12)
              .map((time) => (
                <span
                  key={time}
                  class={cx('absolute bottom-0', !!time && '-translate-x-1/2')}
                  style={{ left: left(time) }}
                >
                  {time} s
                </span>
              ))}
          </div>
          <span class="absolute inset-y-0 w-px bg-paper" style={{ left: left(sample[0]) }} />
          <span
            class="absolute bottom-0 -translate-x-1/2 bg-paper px-1.5 text-ink"
            style={{ left: `clamp(24px, ${left(sample[0])}, calc(100% - 24px))` }}
          >
            {seconds(sample[0])}
          </span>
        </div>
        <Scrub plot={plot} profile={profile} sample={sample} select={select} width={left(plot.last)} />
      </div>
      <p class="max-w-prose text-paper-3 text-sm">
        {t('Llegar antes o después separa los drones, pero no los saca del trazado.')}
      </p>
    </section>
  )
}

/** One line of what happened. It takes the cursor there. */
function Event({
  one: { at, who, icon, title, detail, tone },
  sample,
  last,
  onSeek,
}: {
  one: Moment
  sample: Sample
  last: number
  onSeek: (at: number) => void
}) {
  const here = at != null && Math.abs(sample[0] - at) < 0.05
  const { mark, name } = { both: BOTH, reference: SIDES[0], test: SIDES[1] }[who]
  return (
    <button
      type="button"
      data-incident-event
      // Once one of them has ended there is nothing to compare.
      disabled={at == null || at > last + 0.05}
      aria-current={here ? 'step' : undefined}
      class={cx(item(here), 'min-h-11 gap-3! px-3! py-1.5 compact:gap-2!')}
      onClick={() => at != null && onSeek(at)}
    >
      <span class="w-12 shrink-0 text-paper-3 tabular-nums">{at == null ? NONE : `${figure(at, 1)} s`}</span>
      <span class="relative w-7 shrink-0 text-paper-3" title={t(name)}>
        <span aria-hidden="true">{mark}</span>
        <span class="sr-only">{t(name)}</span>
      </span>
      <Icon name={icon} size={18} class={tone ? TEXT[tone] : 'text-paper-3'} />
      <span class="min-w-0 flex-1">
        {title} <span class="inline-block text-paper-2 text-sm">{detail}</span>
      </span>
    </button>
  )
}

/** On the plan: how far the test is from the line, and where each one went on to. */
function Beyond({
  view: { project, b },
  trial: { profile, rest, reference, test },
  to,
}: {
  view: View
  trial: IncidentTrial
  to: { east: number; north: number }
}) {
  const line = (spots: Spot[]) =>
    spots
      .map(([east, north]) => project(east, north))
      .map(({ x, y }) => `${x.toFixed(1)},${y.toFixed(1)}`)
      .join(' ')
  const last = profile.at(-1) ?? profile[0]
  const near = project(to.east, to.north)
  const ways = [
    { run: reference, color: 'var(--color-paper)', from: [last[4], last[5]], on: rest[0], dash: '4 4' },
    { run: test, color: 'var(--color-ice)', from: [last[6], last[7]], on: rest[1], dash: undefined },
  ] satisfies { run: Run; color: string; from: Spot; on: Spot[]; dash?: string }[]
  return (
    <>
      {ways.map(({ run, color, from, on, dash }) => (
        <g key={color} fill="none" stroke={color}>
          <polyline points={line([from, ...on])} opacity="0.5" stroke-dasharray={dash} />
          {run.coast && (
            <polyline
              points={line(run.coast.path.map(([, east, north]) => [east, north]))}
              stroke-width="2"
              stroke-dasharray="1 3"
            />
          )}
        </g>
      ))}
      <line
        x1={b.x}
        y1={b.y}
        x2={near.x}
        y2={near.y}
        stroke="var(--color-ice)"
        stroke-width="2"
        stroke-dasharray="3 2"
      />
    </>
  )
}
