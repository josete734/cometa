import type { Footage } from '../autopilot/footage'
import type { Desk, Incidents, IncidentTrial, Run } from '../autopilot/incidents'
import type { Draft, Moment, Pass, Pilot, Plan, Playhead, Review, Task } from '../autopilot/types'
import type { Sample, Spot } from '../autopilot/WindTrial'
import { setSlice, slice } from '../bridge/client'
import type { Slices } from '../bridge/types'
import type { Place } from '../map/MapView'
import { cross, unit } from '../world/math'
import { has } from './words'

/**
 * Words: search, watch, circle, drill, shape, draw, bad, blocked, offline, warning,
 * connected, nomodel, novideo, kept, review, refloss, trial, halfway, playing.
 */

const HOME: Place = [-3.63916, 40.62365]
/** East and north of the clearing, in metres. */
const at = (e: number, n: number): Place => [HOME[0] + e / 84_500, HOME[1] + n / 111_320]
const grid = (x: number, y: number) => at(x - 4.5, y + 0.5)
const span = (length: number) => Array.from({ length }, (_, i) => i)
const circle = (e: number, n: number, r = 2.4) =>
  span(49).map((i) => at(e + r * Math.cos((i / 24) * Math.PI), n + r * Math.sin((i / 24) * Math.PI)))

const walk = (n: number) => at(-5 * (1 - Math.exp(-n / 12)) + 0.7 * Math.sin(n * 0.27), n)
const followed = span(55).map((i) => walk(8 + i))
const flown = span(55).map((i) => walk(i * 1.1))
const corners = [grid(0, 0), grid(9, 0), grid(9, 20), grid(0, 20)]
const passes = span(5).map((i): [Place, Place] => {
  const ends: [Place, Place] = [grid(0, 2 + i * 4), grid(9, 2 + i * 4)]
  return i % 2 ? [ends[1], ends[0]] : ends
})
const sweep = [at(0, 0), ...passes.flat()]

const fact = (label: string, value: string) => ({ label, value })
const scene = { bearing: 0, reference: [] as Place[], ring: null, outline: null }
const none = {
  mark: null,
  arrows: [],
  centre: null,
  area: null,
  orbit: null,
  draw: null,
  warning: null,
  fix: null,
  start: HOME,
  heading: 345,
}

function orbit(radius: number, clockwise: boolean): Plan {
  /** Quarters of a turn from the drone, and metres from the centre. */
  const on = (quarters: number, away = radius) => {
    const turned = (quarters * Math.PI) / 2
    return at((clockwise ? -away : away) * Math.sin(turned), radius - away * Math.cos(turned))
  }
  return {
    ...scene,
    ...none,
    path: span(49).map((i) => on(i / 12)),
    ring: circle(0, radius, radius),
    extent: circle(0, 5, 5),
    centre: at(0, radius),
    arrows: span(4).map((i) => [on(i + 0.4, radius - 0.5), on(i + 0.5), on(i + 0.4, radius + 0.5)]),
    orbit: { radius, radii: [3, 4, 5], clockwise },
    facts: [
      fact('Recorrido', `${Math.round(2 * Math.PI * radius)} m`),
      fact('Altura', '4,1 m'),
      fact('Tarda unos', '22 s'),
    ],
  }
}

const PLANS: Record<Task, Plan> = {
  follow: {
    ...scene,
    ...none,
    path: flown,
    reference: followed,
    extent: [...flown, ...followed],
    facts: [fact('Recorrido', '58 m'), fact('Altura', '3,2 m'), fact('Duración', '45 s')],
  },
  watch: {
    ...scene,
    ...none,
    path: [HOME],
    reference: [at(-9.8, 8), at(-0.2, 8)],
    ring: circle(-5, 8),
    extent: circle(-5, 8, 7),
    facts: [fact('Altura', '4,0 m'), fact('El cruce empieza', 'a los 5 s'), fact('Duración', '45 s')],
  },
  search: {
    ...scene,
    ...none,
    path: sweep,
    outline: [...corners, corners[0] as Place],
    extent: corners,
    facts: [
      fact('Superficie', '180 m²'),
      fact('Pasadas', '5'),
      fact('Tarda unos', '31 s'),
      fact('Altura', '9,5 m'),
    ],
    area: {
      label: '9 × 20 m',
      sizes: [
        { value: '6x12', label: '6 × 12' },
        { value: '8x16', label: '8 × 16' },
        { value: '9x20', label: '9 × 20' },
      ],
      size: '9x20',
      rect: { width: 9, depth: 20 },
      handles: [
        { edge: 'width', at: grid(9, 10) },
        { edge: 'depth', at: grid(4.5, 20) },
        { edge: 'corner', at: grid(9, 20) },
      ],
    },
  },
  orbit: orbit(4, true),
  drill: {
    ...scene,
    ...none,
    path: [HOME, at(0, 4)],
    ring: circle(0, 0, 1),
    mark: at(0, 4),
    extent: circle(0, 2, 7),
    facts: [fact('Tiempo', '60 s'), fact('Última vez', has('kept') ? '95/100' : '—')],
  },
}

function draft(vertices: [number, number][], more: Partial<Draft>): Draft {
  return {
    grid: [
      ...span(21).map((y): [Place, Place] => [grid(0, y), grid(9, y)]),
      ...span(10).map((x): [Place, Place] => [grid(x, 0), grid(x, 20)]),
    ],
    vertices: vertices.map(([x, y]) => grid(x, y)),
    cursor: grid(4, 10),
    at: [4, 10],
    status: 'Marca al menos tres vértices',
    tone: 'info',
    badEdges: [],
    badPoints: [],
    strips: [],
    valid: false,
    ...more,
  }
}

const drawn = has('bad')
  ? draft(
      [
        [0, 0],
        [0, 12],
        [9, 0],
        [9, 12],
      ],
      {
        status: 'Los lados en rojo se cruzan. Mueve un vértice',
        tone: 'danger',
        badEdges: [
          [grid(0, 12), grid(9, 0)],
          [grid(9, 12), grid(0, 0)],
        ],
      },
    )
  : draft(
      [
        [0, 0],
        [9, 0],
        [9, 16],
        [5, 8],
        [0, 16],
      ],
      {
        status: '108 m², pasadas: 6',
        tone: 'ok',
        valid: true,
        strips: [
          [grid(0, 2), grid(9, 2)],
          [grid(9, 6), grid(0, 6)],
          [grid(0, 10), grid(3.8, 10)],
          [grid(6.2, 10), grid(9, 10)],
          [grid(9, 14), grid(8, 14)],
        ],
      },
    )

const task: Task = ['search', 'shape', 'draw', 'bad', 'warning'].some(has)
  ? 'search'
  : has('watch')
    ? 'watch'
    : has('circle')
      ? 'orbit'
      : has('drill')
        ? 'drill'
        : 'follow'

function plan(which: Task): Plan {
  const base = PLANS[which]
  if (has('astray')) return { ...base, warning: 'Desde aquí la maniobra no llega al final', fix: 'clearing' }
  if (which !== 'search' || !base.area) return base
  if (has('draw') || has('bad')) return { ...base, draw: drawn }
  if (has('shape'))
    return { ...base, area: { ...base.area, label: '108 m²', size: '', rect: null, handles: [] } }
  if (has('warning')) return { ...base, warning: 'No da tiempo en 45 s: llega a 6 de 8 pasadas' }
  return base
}

const connected = has('connected') || has('nomodel')
const video = !has('novideo')

const pilot: Pilot = connected
  ? {
      source: 'connected',
      observed: {
        picture: video,
        rows: [
          video
            ? { label: 'Vídeo', text: 'Con imagen', tone: 'ok' }
            : { label: 'Vídeo', text: 'Sin vídeo', tone: 'warn' },
          { label: 'GPS', text: 'Con posición', tone: 'ok' },
          has('nomodel')
            ? { label: 'Visión', text: 'Falta un modelo', tone: 'warn' }
            : { label: 'Visión', text: 'Activa', tone: 'ok' },
        ],
        seen: has('nomodel') ? null : 2,
        needsModel: has('nomodel'),
      },
      task,
      blocked: null,
      plan: null,
      review: false,
    }
  : {
      ...(!has('blocked') && { site: 'woods' as const }),
      source: has('blocked') ? 'blocked' : has('offline') ? 'offline' : 'simulator',
      observed: null,
      task,
      blocked: has('blocked')
        ? { why: 'Estas maniobras se hacen con el perfil asistido.', fix: 'profile' }
        : null,
      plan: plan(task),
      review: has('kept') || has('review'),
    }

/** The pilot took over in the middle of the third pass. */
const halfway = has('halfway')
const scheduled = has('trial') && task === 'follow' && !connected && !has('refloss')
const trial = scheduled && !halfway
const lost = has('refloss') || trial
const reviewed: Task = ['search', 'watch', 'orbit'].includes(task) ? task : 'follow'
const whole = { follow: 45, watch: 45, search: 31.2, orbit: 21.9, drill: 60 }[reviewed]
const length = scheduled ? (halfway ? 6 : 12) : lost ? 18.4 : whole * (halfway ? 0.6 : 1)
const lossPoints = scheduled ? Math.ceil(((flown.length - 1) * length) / whole) + 1 : lost ? 24 : undefined

const seconds = (value: number) => `${value.toFixed(1).replace('.', ',')} s`
const moment = (at: number, text: string, tone: Moment['tone'], to: number | null = null): Moment => ({
  at,
  to,
  tone,
  text,
  time: seconds(at),
})

/** Rows flown one after the other, `gap` seconds apart. */
const rows = (lines: Place[][], name: string, first: number, each: number, gap: number): Pass[] =>
  lines.map((line, i) => {
    const from = first + i * (each + gap)
    const entered = from < length
    return {
      label: `${name} ${i + 1} de ${lines.length}`,
      time: entered ? seconds(from) : '—',
      line,
      from: entered ? from : null,
      to: from + each <= length ? from + each : null,
    }
  })
const turn = PLANS.orbit.path
const flownPasses: Partial<Record<Task, Pass[]>> = {
  search: rows(passes, 'Pasada', 3.7, 4.1, 1.7),
  orbit: rows(
    span(4).map((i) => turn.slice(i * 12, i * 12 + 13)),
    'Cuarto de vuelta',
    0,
    5.4,
    0,
  ),
}
const complete = (flownPasses[reviewed] ?? []).filter((pass) => pass.to != null).length

const over = halfway
  ? moment(length, 'Tomaste el mando', 'info')
  : lost
    ? moment(length, 'Se perdió la referencia', 'warn')
    : moment(length, 'Maniobra completada', 'ok')

const review: Review = {
  ...PLANS[reviewed],
  task: reviewed,
  title: { follow: 'Sígueme', watch: 'Vigilar', search: 'Buscar', orbit: 'Órbita', drill: '' }[reviewed],
  end: over,
  length,
  ...(trial && { lossAt: length }),
  heights: span(181).map((i) => (reviewed === 'search' ? Math.min(9.5, 3 + i / 4) : 3 + Math.sin(i / 9) / 5)),
  top: reviewed === 'search' ? 11 : 4,
  moments: [...(reviewed === 'watch' ? [moment(5, 'Cruce simulado', 'info', 9)] : []), over],
  facts: [
    fact('Duración', seconds(length)),
    ...{
      search: [fact('Pasadas completas', `${complete}/5`), fact('Superficie', '180 m²')],
      watch: [fact('Se movió del sitio', '0,0 m')],
      orbit: [fact('Cuartos de vuelta', `${complete}/4`), fact('Se desvió del círculo', '0,2 m')],
      follow: [
        fact('Distancia media al piloto', '7,9 m'),
        fact('Lo más lejos', has('refloss') ? '12,1 m' : '8,6 m'),
      ],
      drill: [],
    }[reviewed],
  ],
  followed: {
    follow: 'Piloto virtual',
    watch: 'Punto de observación',
    search: 'Pasadas previstas',
    orbit: 'Círculo previsto',
    drill: '',
  }[reviewed],
  path: PLANS[reviewed].path.slice(
    0,
    lossPoints ?? (halfway ? Math.ceil(PLANS[reviewed].path.length * 0.6) : undefined),
  ),
  reference: reviewed === 'follow' ? followed.slice(0, lossPoints) : [],
  passes: flownPasses[reviewed] ?? [],
  // The circle is already there as its four quarters.
  ring: reviewed === 'watch' ? PLANS.watch.ring : null,
  note: reviewed === 'search' ? 'Se mide el recorrido. La simulación no detecta objetos' : null,
}

function headAt(seconds: number): Playhead {
  const along = <T>(list: T[]) => list[Math.round((list.length - 1) * Math.min(1, seconds / length))]
  const done = review.passes.filter((pass) => pass.to != null && pass.to <= seconds).length
  return {
    at: seconds,
    playing: has('playing'),
    speed: 1,
    drone: along(review.path) ?? HOME,
    heading: reviewed === 'orbit' ? 360 * (seconds / whole) : 0,
    reference:
      reviewed === 'search'
        ? null
        : reviewed === 'orbit'
          ? PLANS.orbit.centre
          : (along(review.reference) ?? at(-5, 8)),
    visitor: null,
    now: {
      search: `${done} de 5 pasadas`,
      watch: 'A 9,4 m del punto',
      orbit: 'A 4,1 m del punto',
      follow: 'A 8,1 m del piloto virtual',
      drill: '',
    }[reviewed],
  }
}
let head = headAt(length * (halfway ? 1 : 0.6))

/** The same manoeuvre from its camera, over flat ground. */
function footage(): Footage {
  const along = (list: Place[], t: number): [number, number] => {
    const i = (list.length - 1) * Math.min(1, t / length)
    const [a, b] = [list[Math.floor(i)] ?? HOME, list[Math.ceil(i)] ?? HOME]
    const part = (k: 0 | 1) => a[k] + (b[k] - a[k]) * (i % 1) - HOME[k]
    return [part(0) * 84_500, part(1) * 111_320]
  }
  const up = reviewed === 'search' ? 9.5 : 4
  return {
    label: {
      follow: 'Piloto virtual',
      watch: 'Punto de observación',
      search: 'Centro del barrido',
      orbit: 'Centro de la órbita',
      drill: '',
    }[reviewed],
    credit: 'Obra derivada de PNOA (consulta 2026) y MDT05-cob1 2008-2015 CC-BY 4.0 scne.es',
    tan: 1.19,
    wind: true,
    samples: span(Math.round(length * 10) + 1).map((i) => {
      const t = i / 10
      const [e, n] = along(review.path, t)
      const [x, y] = {
        follow: along(review.reference, t),
        watch: [-5, 8] as const,
        search: [e, n + 2.5] as const,
        orbit: [0, 4] as const,
        drill: [0, 4] as const,
      }[reviewed]
      const chest = reviewed === 'follow' ? 1.2 : 0
      const f = unit([x - e, y - n, chest - up])
      return {
        t,
        at: [e, n, up],
        f,
        u: cross(unit(cross(f, [0, 0, 1])), f),
        drone: [e, n, up],
        mark: [x, y, chest],
        walker: reviewed === 'follow' ? [x, y, 0, t / 1.12] : null,
      }
    }),
  }
}

export const slices = {
  pilot,
  flown: has('review') ? review : null,
  playhead: has('review') ? head : null,
} satisfies Partial<Slices>

const NOTHING: Incidents = { gust: null, delay: null, loss: null }
const USUAL: Desk['usual'] = {
  gust: { from: 8000, lasts: 4000, speed: 6 },
  delay: { from: 8000, lasts: 4000, late: 400 },
  loss: { from: 12_000 },
}
const desk: Desk = {
  limits: {
    from: [0, 44_000, 500],
    lasts: [500, 45_000, 500],
    speed: [1, 10, 1],
    late: [50, 1000, 50],
    loss: [1000, 44_000, 500],
    saved: 6,
  },
  usual: USUAL,
  test: { ...NOTHING, gust: USUAL.gust },
  reference: NOTHING,
  saved: [],
}

/** Not the simulator: a drone that each incident pushes off its line, enough to draw. */
function rehearsal(which: Task, what: Incidents) {
  const { gust, delay, loss } = what
  const line = PLANS[which].path.map(([x, y]): Spot => [(x - HOME[0]) * 84_500, (y - HOME[1]) * 111_320])
  const goal = { follow: 45, watch: 45, search: 31.2, orbit: 21.9, drill: 60 }[which]
  const during = (one: { from: number; lasts: number } | null, at: number) =>
    !!one && at * 1000 >= one.from && at * 1000 < one.from + one.lasts
  const hit = gust && gust.speed > 8 ? gust.from / 1000 + 3.9 : goal
  const end = Math.min(goal, hit, loss ? loss.from / 1000 : goal)
  let [late, push, felt] = [0, 0, 0]
  const track = span(Math.round(end * 10) + 1).map((i): [number, Spot, number] => {
    const at = i / 10
    late += ((during(delay, at) && delay ? delay.late / 1000 : 0) - late) / 5
    const wind = during(gust, at) && gust ? gust.speed : 0
    felt += (wind - felt) / 12
    push += (wind - felt) * 0.05 - push / 9
    const part = (line.length - 1) * Math.min(1, Math.max(0, at - late) / goal)
    const [a = [0, 0], b = a] = [line[Math.floor(part)], line[Math.ceil(part)]]
    const on = (k: 0 | 1) => a[k] + (b[k] - a[k]) * (part % 1)
    return [at, [on(0) + push * 0.94, on(1) + push * 0.34], 4 - push / 8]
  })
  const lost = !!loss && end === loss.from / 1000
  const complete = end === goal
  const [, [e, n]] = track.at(-1) ?? [0, [0, 0]]
  const when = (one: { from: number; lasts: number } | null): [number, number] | null =>
    one && one.from / 1000 < end ? [one.from / 1000, Math.min(end, (one.from + one.lasts) / 1000)] : null
  const total = { search: 5, orbit: 4 }[which as 'search' | 'orbit']
  const run: Run = {
    what,
    seconds: end,
    length: track.reduce((sum, [, [x, y]], i) => {
      const [, [u, v]] = track[i - 1] ?? [0, [x, y]]
      return sum + Math.hypot(x - u, y - v)
    }, 0),
    low: Math.min(...track.map(([, , up]) => up)),
    passes: total ? [Math.floor((total * end) / goal), total] : null,
    complete,
    result: complete ? 'Maniobra completada' : lost ? 'Se perdió la referencia' : 'Contacto con un obstáculo',
    facts: [
      fact('Duración', seconds(end)),
      ...(total
        ? [
            fact(
              which === 'orbit' ? 'Cuartos de vuelta' : 'Pasadas completas',
              `${Math.floor((total * end) / goal)}/${total}`,
            ),
          ]
        : [fact('Lo más lejos', '8,6 m')]),
    ],
    happened: { gust: when(gust), delay: when(delay), loss: lost ? end : null },
    coast: lost
      ? {
          path: span(5).map((i) => [end + i * 0.2, e, n + 0.5 * (1 - (1 - i / 4) ** 2)]),
          stopped: true,
          hit: false,
        }
      : null,
  }
  return { run, track }
}

let tried = ''
function pair(which: Task, reference: Incidents, test: Incidents): IncidentTrial {
  const [a, b] = [rehearsal(which, reference), rehearsal(which, test)]
  const both = Math.min(a.track.length, b.track.length)
  const rows = a.track.slice(0, both).map(([at, [e, n], up], i): Sample => {
    const [, [x, y], other] = b.track[i] ?? [0, [e, n], up]
    return [at, Math.hypot(x - e, y - n), up, other, e, n, x, y]
  })
  const before = tried
  tried = JSON.stringify([which, reference, test])
  return {
    moved: !!before && JSON.parse(before)[0] !== which,
    same: before === tried || null,
    reference: a.run,
    test: b.run,
    profile: rows as IncidentTrial['profile'],
    rest: [a, b].map(({ track }) => track.slice(both).map(([, spot]) => spot)) as [Spot[], Spot[]],
  }
}

/** What a click would change in it. */
export function answer(name: string, args: Record<string, unknown>): unknown {
  if (name === 'pilot.task') {
    const to = args.to as Task
    setSlice('pilot', { ...pilot, task: to, plan: plan(to) })
    return null
  }
  if (name === 'pilot.orbit') {
    setSlice('pilot', { ...pilot, plan: orbit(args.radius as number, args.clockwise as boolean) })
    return null
  }
  if (name === 'pilot.draw') {
    setSlice('pilot', { ...pilot, plan: { ...PLANS.search, draw: args.on ? drawn : null } })
    return null
  }
  if (name === 'pilot.seek' || name === 'pilot.play' || name === 'pilot.speed') {
    if (name === 'pilot.seek') head = { ...headAt(args.to as number), playing: false, speed: head.speed }
    else if (name === 'pilot.play') head = { ...head, playing: args.on as boolean }
    else head = { ...head, speed: args.x as number }
    setSlice('playhead', head)
    return null
  }
  if (name === 'pilot.incidents') return desk
  if (name === 'pilot.trial') {
    desk.test = args.test as Incidents
    desk.reference = args.reference as Incidents
    return pair(slice('pilot').value.task, desk.reference, desk.test)
  }
  if (name === 'pilot.keep' || name === 'pilot.forget') {
    const key = JSON.stringify(args.what)
    const others = desk.saved.filter((one) => JSON.stringify(one) !== key)
    desk.saved = name === 'pilot.keep' ? [...others, args.what as Incidents].slice(0, 6) : others
    return desk.saved
  }
  if (name === 'pilot.camera') return footage()
  if (name === 'pilot.close') {
    setSlice('flown', null)
    return null
  }
  if (name === 'lesson.review' && pilot.review) {
    setSlice('flown', review)
    setSlice('playhead', head)
    return null
  }
  return undefined
}
