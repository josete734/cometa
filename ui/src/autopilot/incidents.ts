import type { Tone } from '../bridge/types'
import type { IconName } from '../kit/Icon'
import { figure, NONE } from '../lib/format'
import { msg, t } from '../lib/t'
import type { Fact } from './types'
import { apart, type Outcome, type Spot, type Trial } from './WindTrial'

/** What goes wrong in a flight of the laboratory, in milliseconds and in metres per second. */
export interface Incidents {
  gust: Record<'from' | 'lasts' | 'speed', number> | null
  delay: Record<'from' | 'lasts' | 'late', number> | null
  /** It ends the exercise there. Only in «Sígueme», where there is somebody to lose. */
  loss: Record<'from', number> | null
}
export type Kind = keyof Incidents
export type Field = 'from' | 'lasts' | 'speed' | 'late'
/** Least, most and step. */
type Limit = [number, number, number]

/** What the core offers when the laboratory opens. */
export interface Desk {
  limits: Record<Field | 'loss', Limit> & { saved: number }
  /** The figures of an incident that has not been turned on yet. */
  usual: { [K in Kind]: NonNullable<Incidents[K]> }
  test: Incidents
  reference: Incidents
  saved: Incidents[]
}

/** One of the two flights. Times in seconds, places in metres from the start. */
export interface Run extends Outcome {
  what: Incidents
  facts: Fact[]
  /** First crossing inside half the orbit radius, after entering the circle. */
  cut?: number | null
  /** When each one began and ended. Null if the exercise was over before. */
  happened: { gust: [number, number] | null; delay: [number, number] | null; loss: number | null }
  /** Time, east and north while it brakes, once nobody guides it, until it stops or hits something. */
  coast: { path: [number, number, number][]; stopped: boolean; hit: boolean } | null
}

export interface IncidentTrial {
  /** The start or the manoeuvre are not those of the trial before. */
  moved: boolean
  /** For a repeated trial: whether every sample is the one it was. */
  same: boolean | null
  reference: Run
  test: Run
  /** Up to the end of the one that ends first. */
  profile: Trial['profile']
  /** The way on of the other one: of the reference, and of the test. */
  rest: [Spot[], Spot[]]
}

export const NOTHING: Incidents = { gust: null, delay: null, loss: null }

interface About {
  name: string
  icon: IconName
  /** What it does to the drone. */
  what: string
  fields: Field[]
}
const WINDOWS = {
  gust: {
    name: msg('Racha de viento'),
    icon: 'wind',
    what: msg('Empuja de golpe hacia donde sopla el viento. El control la nota un poco después.'),
    fields: ['from', 'lasts', 'speed'],
    starts: msg('Empieza la racha'),
    ends: msg('Termina la racha'),
  },
  delay: {
    name: msg('Retraso de los mandos'),
    icon: 'clock',
    what: msg('Cada orden llega tarde. Al acabar vale la más reciente.'),
    fields: ['from', 'lasts', 'late'],
    starts: msg('Empieza el retraso'),
    ends: msg('Termina el retraso'),
  },
} satisfies Partial<Record<Kind, About & { starts: string; ends: string }>>
export const ABOUT: Record<Kind, About> = {
  ...WINDOWS,
  loss: {
    name: msg('Pérdida de la referencia'),
    icon: 'eye-off',
    what: msg('El ejercicio termina en ese instante y el dron frena.'),
    fields: ['from'],
  },
}
export const KINDS = Object.keys(ABOUT) as Kind[]

export const FIELDS: Record<Field, string> = {
  from: msg('Empieza'),
  lasts: msg('Dura'),
  speed: msg('Fuerza'),
  late: msg('Retraso'),
}

export const read = (one: object, field: Field) => (one as Record<Field, number>)[field]

/** 8 s, 12,5 s, 6 m/s or 400 ms. */
export function amount(field: Field, value: number): string {
  if (field === 'speed') return `${value} m/s`
  if (field === 'late') return `${value} ms`
  return `${figure(value / 1000, value % 1000 ? 1 : 0)} s`
}

/** How strong it is. A loss has no degrees. */
const strength = (kind: Kind, one: object) =>
  ABOUT[kind].fields.slice(2).map((field) => amount(field, read(one, field)))

/** «8–12 s · 6 m/s». */
export function brief(kind: Kind, one: object): string {
  const from = read(one, 'from')
  if (kind === 'loss') return amount('from', from)
  const start = amount('from', from)
  const duration = read(one, 'lasts')
  // The guidance clock stops at 45 s, but the same gust or delay can
  // still affect braking. Show the planned duration for an overrun.
  const span =
    from + duration > 45_000
      ? `${start} + ${amount('lasts', duration)}`
      : `${start.slice(0, -2)}–${amount('from', from + duration)}`
  return [span, ...strength(kind, one)].join(' · ')
}

export type Change = { kind: Kind; field?: Field; text: string }

/** Each thing that is not the same after: a figure, or an incident that is new or gone. */
export function changes(before: Incidents, after: Incidents): Change[] {
  return KINDS.flatMap<Change>((kind) => {
    const [a, b] = [before[kind], after[kind]]
    if (a && b)
      return ABOUT[kind].fields
        .filter((field) => read(a, field) !== read(b, field))
        .map((field) => {
          const [was, is] = [a, b].map((one) => amount(field, read(one, field)))
          return { kind, field, text: `${t(FIELDS[field])}: ${was} → ${is}` }
        })
    if (b) return [{ kind, text: brief(kind, b) }]
    return a ? [{ kind, text: `${brief(kind, a)} → ${NONE}` }] : []
  })
}

/** Keep the complete test intact. Its new baseline differs in exactly
 * the requested setting, even when two sliders of the same event changed. */
export function isolate(before: Incidents, after: Incidents, { kind, field }: Change): Incidents {
  const a = before[kind]
  const b = after[kind]
  const original = a && b && field ? { ...b, [field]: read(a, field) } : a
  return { ...after, [kind]: original }
}

export const alike = (a: Incidents, b: Incidents) => !changes(a, b).length

/** Time and way it took to stop after the reference was lost. */
export function braking({ path }: NonNullable<Run['coast']>) {
  const [first, last] = [path[0], path.at(-1)]
  const way = path.reduce((sum, [, e, n], i) => {
    const [, x, y] = path[i - 1] ?? [0, e, n]
    return sum + Math.hypot(e - x, n - y)
  }, 0)
  return { time: first && last ? last[0] - first[0] : 0, way }
}

export interface Moment {
  /** Seconds. Null for what never came to happen. */
  at: number | null
  who: 'both' | 'reference' | 'test'
  icon: IconName
  title: string
  detail: string
  tone?: Tone
}

/** Two times closer than this are the same step of the simulator. */
const STEP = 0.02

/** Compare horizontal positions at equal times, never the distance to the
 * other path. The last second must be observable in both flights. */
export function reunion({ reference, test, profile }: IncidentTrial) {
  const end = profile[profile.length - 1]?.[0] ?? 0
  const eps = 1e-8
  let after = -1
  for (const { happened } of [reference, test]) {
    for (const span of [happened.gust, happened.delay]) {
      if (span && span[0] < end - eps) after = Math.max(after, span[1])
    }
  }
  if (after < 0 || end - after < 1 - eps) return null
  let diverged = false
  let since: number | undefined
  for (const [at, gap] of profile) {
    if (gap > 0.1) {
      diverged = true
      since = undefined
    } else if (at >= after - eps) since ??= at
  }
  if (!diverged) return null
  return since != null && end - since >= 1 - eps
    ? { at: since, elapsed: Math.max(0, since - after) }
    : { at: end, elapsed: null }
}

/** The comparison ends when guidance stops. Disturbances still run on
 * the same clock during the recorded braking path, including new ones. */
function duringBraking(run: Run, kind: Kind) {
  const window = kind === 'loss' ? null : run.what[kind]
  const path = run.coast?.path
  if (!window || !path?.length) return null
  const from = Math.max(run.seconds, window.from / 1000)
  const to = Math.min(path.at(-1)?.[0] ?? 0, (window.from + window.lasts) / 1000)
  return to - from > 1e-8 ? { at: from, duration: to - from } : null
}

/** What happened, in the order it happened, said once if it was the same in both. */
export function story(trial: IncidentTrial): Moment[] {
  const { reference, test, profile } = trial
  const list: Moment[] = []
  const tell = (look: (run: Run) => Omit<Moment, 'who'> | false | null) => {
    const [a, b] = [look(reference), look(test)]
    if (a && JSON.stringify(a) === JSON.stringify(b)) list.push({ ...a, who: 'both' })
    else {
      if (a) list.push({ ...a, who: 'reference' })
      if (b) list.push({ ...b, who: 'test' })
    }
  }
  const windows = Object.keys(WINDOWS) as (keyof typeof WINDOWS)[]
  for (const kind of windows) {
    const { icon, starts, ends } = WINDOWS[kind]
    tell(({ what, happened }) => {
      const [one, span] = [what[kind], happened[kind]]
      return one && span && { at: span[0], icon, title: t(starts), detail: strength(kind, one).join() }
    })
    tell(({ happened, seconds }) => {
      const until = happened[kind]?.[1] ?? seconds
      return until < seconds - STEP && { at: until, icon, title: t(ends), detail: '' }
    })
  }

  tell(({ cut }) =>
    cut == null
      ? null
      : {
          at: cut,
          icon: 'route',
          title: t('Se acercó demasiado al centro'),
          detail: t('A menos de medio radio, el giro no suma. Hay que volver al arco pendiente.'),
          tone: 'warn',
        },
  )

  // How far apart they get from the start of each thing that differs to the start of the next one.
  const differ = new Set(changes(reference.what, test.what).map(({ kind }) => kind))
  const starts = windows
    .filter((kind) => differ.has(kind))
    .flatMap((kind) => [reference, test].flatMap(({ happened }) => happened[kind]?.[0] ?? []))
    .sort((a, b) => a - b)
  starts.forEach((from, i) => {
    const rows = profile.filter(([at]) => at >= from && at < (starts[i + 1] ?? Number.POSITIVE_INFINITY))
    const most = Math.max(0, ...rows.map(([, gap]) => gap))
    const row = rows.find(([, gap]) => gap === most)
    if (!row || most < 0.001) return
    const [at] = row
    list.push({
      at,
      who: 'both',
      icon: 'route',
      title: t('Mayor separación tras empezar'),
      detail: apart(most),
    })
  })

  const back = reunion(trial)
  if (back) {
    const { at, elapsed } = back
    list.push({
      at,
      who: 'both',
      icon: 'route',
      title:
        elapsed == null
          ? t('No pasan el último segundo a 10 cm o menos')
          : t('A 10 cm o menos hasta el final común'),
      detail:
        elapsed == null
          ? ''
          : t(
              '~ tras acabar la última racha o demora. Al menos un segundo seguido.',
              `${figure(elapsed, 1)} s`,
            ),
      tone: elapsed == null ? 'warn' : 'ok',
    })
  }

  tell(({ seconds, result, complete, happened, coast }) => {
    const { time, way } = coast ? braking(coast) : { time: 0, way: 0 }
    const took = `${figure(time, 1)} s`
    return {
      at: seconds,
      icon: happened.loss != null ? 'eye-off' : complete ? 'circle-check' : 'triangle-alert',
      title: result,
      detail:
        !coast || coast.hit
          ? ''
          : coast.stopped
            ? t('Tardó ~ en quedarse quieto y recorrió ~', took, apart(way))
            : t('Al cabo de ~ aún se movía', took),
      tone: complete ? 'ok' : 'warn',
    }
  })
  tell(({ seconds, coast }) => {
    if (!coast?.hit) return null
    const { time, way } = braking(coast)
    return {
      at: seconds + time,
      icon: 'triangle-alert',
      title: t('Contacto con un obstáculo'),
      detail: t('Al frenar, tras recorrer ~', apart(way)),
      tone: 'warn',
    }
  })
  for (const kind of windows) {
    tell((run) => {
      const applied = duringBraking(run, kind)
      const one = run.what[kind]
      if (!applied || !one) return null
      return {
        at: applied.at,
        icon: WINDOWS[kind].icon,
        title: kind === 'gust' ? t('Racha de viento al frenar') : t('Retraso de los mandos al frenar'),
        detail: [`${figure(applied.duration, 2)} s`, ...strength(kind, one)].join(' · '),
      }
    })
  }
  for (const kind of KINDS) {
    const { icon, name } = ABOUT[kind]
    tell(
      (run) =>
        run.what[kind] != null &&
        run.happened[kind] == null &&
        !duringBraking(run, kind) && {
          at: null,
          icon,
          title: t(name),
          detail: t('No llegó a ocurrir: el ejercicio terminó antes'),
        },
    )
  }
  return list.sort((a, b) => (a.at ?? 1e9) - (b.at ?? 1e9))
}

/** Round seconds for the axis, six at most. */
export function ticks(span: number): number[] {
  const step = [1, 2, 5].find((s) => span / s <= 5) ?? 10
  return Array.from({ length: Math.floor(span / step) + 1 }, (_, i) => i * step)
}
