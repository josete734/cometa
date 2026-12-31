import { setSlice } from '../bridge/client'
import type { Slices } from '../bridge/types'
import type { Data, Film, Flights, Review, Row, Sample } from '../flights/types'
import { has } from './words'

/**
 * What this page would receive from the core. Words for `?mock=`: `nodata`, `reading`, `thousands`,
 * `recording`, `journaloff`, `open`, `novideo`, `nogps`, `blank`, `voltage`, `failed`, `opening`, `report`.
 */
const json = (value: unknown) => `data:application/json,${encodeURIComponent(JSON.stringify(value))}`

const HOME = [-3.63916, 40.62365] as const
const EPOCH = 1_797_578_400

/** Kinds of flight: up and back, climbs to a look-out, steps, low passes. */
const SHAPES: ((x: number) => number)[] = [
  (x) => Math.sin(Math.PI * x) + 0.2 * Math.sin(x * 19) * x * (1 - x),
  (x) => Math.min(1, x * 7, (1 - x) * 3),
  (x) => Math.min(1, x * 9, (1 - x) * 9) * (x < 0.35 ? 0.35 : x < 0.7 ? 1 : 0.6),
  (x) => Math.min(1, x * 12, (1 - x) * 12) * (0.45 + 0.4 * Math.abs(Math.sin(x * 11))),
  (x) => x ** 2 * Math.min(1, (1 - x) * 8) * 1.3,
]

function profile(seed: number, n: number): (number | null)[] {
  const shape = SHAPES[seed % SHAPES.length] as (x: number) => number
  return Array.from({ length: n }, (_, i) => {
    const x = i / (n - 1)
    const h = shape(x) * (14 + (seed % 7) * 8)
    return seed % 7 === 3 && x > 0.45 && x < 0.56 ? null : Math.max(0, Math.round(h * 10) / 10)
  })
}

function row(n: number): Row {
  const video = n % 3 !== 1
  const gps = n % 4 !== 2
  const heights = n % 11 === 6 ? [] : profile(n, 64)
  return {
    id: `flight-${n}`,
    name:
      n === 4
        ? 'Tarjeta · recorrido-por-el-embalse-de-santillana-con-niebla-por-la-mañana.csv'
        : n === 9
          ? 'vuelo.csv'
          : null,
    when: n === 12 ? null : EPOCH - n * 93_000,
    source: n % 5 === 0 ? 'DJI Neo' : n % 5 === 1 ? 'ELRS' : 'Wi-Fi',
    duration: n === 12 ? null : 90 + ((n * 137) % 900),
    distance: gps ? 80 + ((n * 211) % 2400) : null,
    alt: heights.length ? Math.max(...heights.map((h) => h ?? 0)) : null,
    heights,
    video,
    photos: n % 4 === 0 ? 3 : 0,
    sightings: n % 8 === 0 ? 2 : 0,
    gps,
  }
}

const rows: Row[] = has('nodata')
  ? []
  : Array.from({ length: has('thousands') ? 2400 : 14 }, (_, n) => row(n))

const LENGTH = 272
const samples: Sample[] = Array.from({ length: LENGTH + 1 }, (_, s) => {
  const x = s / LENGTH
  const hole = s > 150 && s < 172
  const stale = s > 90 && s < 97
  const gps = !has('nogps') && !has('blank') && !stale
  const alt = Math.max(0, Math.sin(Math.PI * x) * 26 + 5 * Math.sin(x * 14) * x)
  return [
    s,
    has('voltage') || stale || hole ? null : Math.round(alt * 10) / 10,
    has('voltage') || stale || hole ? null : Math.round((3 + 2.4 * Math.sin(s / 11)) * 10) / 10,
    stale || hole ? null : Math.round(96 - x * 41),
    stale ? 1400 + s : Math.round(18 + 9 * Math.abs(Math.sin(s / 7))),
    gps ? Math.round(x * 640) : null,
    gps && !hole ? HOME[1] + 0.0016 * Math.sin(x * Math.PI * 2) : null,
    gps && !hole ? HOME[0] + 0.0022 * Math.sin(x * Math.PI) + 0.0009 * Math.sin(x * 9) * x : null,
    null,
    has('voltage') && !stale && !hole ? (s === 132 ? 3.14 : 4.2 - x * 0.7) : null,
  ]
}).filter((r) => !((r[0] as number) > 150 && (r[0] as number) < 172)) as Sample[]

const video = !has('novideo') && !has('blank')
const datum = (at: number) => (at < 65 ? 'sobre despegue' : 'MSL')

const data: Data = {
  name: has('failed') ? 'vuelo.csv' : null,
  when: EPOCH,
  source: 'DJI Neo',
  length: LENGTH,
  distance: has('nogps') || has('blank') ? null : 640,
  alt: has('voltage') || has('mixed') ? null : 27.4,
  altitudeRefs: has('mixed') ? samples.map((row) => (row[1] == null ? null : datum(row[0]))) : null,
  speed: has('voltage') ? null : 5.4,
  battery: 55,
  samples: samples.length,
  skipped: has('report') ? 3 : 0,
  every: 1,
  rows: samples,
  cuts: [samples.findIndex((r) => (r[0] as number) >= 172)],
  trace: has('mixed')
    ? []
    : Array.from({ length: 320 }, (_, i) => {
        const s = (i / 319) * LENGTH
        const found = samples.find((r) => (r[0] as number) >= s)
        return s > 150 && s < 172 ? null : (found?.[1] ?? null)
      }),
  events: has('blank')
    ? []
    : [
        { kind: 'no_video', from: 0, to: 6, at: 0 },
        { kind: 'stale_telemetry', from: 91, to: 97, at: 91 },
        { kind: 'recorder_drop', from: 118, to: 118, at: 118 },
        { kind: 'no_telemetry', from: 150, to: 172, at: 161, includeStart: false, includeEnd: false },
      ],
  truncated: false,
  unreadable: 0,
  dropped: has('report') ? 14 : 0,
  clips: video
    ? [{ from: 6, to: LENGTH, hud: true, clean: true, estimated: false, partial: has('report') }]
    : [],
  photos:
    has('blank') || has('nophotos')
      ? []
      : [0.18, 0.34, 0.5, 0.66, 0.8].map((x, n) => ({
          src: n % 2 ? 'demo/great-tit.jpg' : 'grafito/Embalse.jpg',
          large: n % 2 ? 'demo/great-tit.jpg' : 'grafito/Embalse.jpg',
          at: Math.round(x * LENGTH),
          kind: (['fauna', 'fauna', 'manual', 'trees', 'fire'] as const)[n] ?? 'manual',
          model: n === 2 ? '' : 'MegaDetector v6',
          confidence: n === 2 ? null : 0.91 - n / 20,
          lat: has('nogps') ? null : HOME[1] + 0.0016 * Math.sin(x * Math.PI * 2),
          lon: has('nogps') ? null : HOME[0] + 0.0022 * Math.sin(x * Math.PI),
        })),
}

const flights: Flights = {
  loading: has('reading'),
  rows: has('reading') ? null : json(rows),
  open: has('open') || has('failed') || has('opening') || has('novideo') || has('nogps') || has('blank'),
  journal: { on: !has('journaloff'), recording: has('recording') ? 418 : null },
  recovering: has('recovering'),
}

const review: Review = has('failed')
  ? { state: 'failed', message: 'El CSV ha cambiado. Ábrelo otra vez desde la lista.' }
  : has('opening')
    ? { state: 'loading' }
    : {
        state: 'ready',
        data: json(data),
        report: has('report'),
        exporting: false,
        saving: false,
        saved: has('report') ? 'cometa-review.json' : null,
      }

function instant(at: number): Film {
  const found = samples.findLast((r) => (r[0] as number) <= at)
  const hole = at > 150 && at < 172
  const warning = data.events.find((e) => at >= e.from && at <= Math.max(e.to, e.from + 1))?.kind ?? null
  const here = !hole && found && found[6] != null && found[7] != null
  return {
    at,
    length: LENGTH,
    playing: false,
    repeat: null,
    speed: 1,
    video: !video ? 'absent' : at < 6 ? 'gap' : has('flying') ? 'flying' : has('broken') ? 'error' : 'shown',
    why: has('broken') ? 'No se puede leer esta grabación' : null,
    clip: video ? 0 : null,
    hud: false,
    both: video,
    warning,
    reading:
      hole || !found
        ? null
        : {
            alt: found[1],
            datum: has('mixed') && found[1] != null ? datum(found[0]) : null,
            speed: found[2],
            battery: found[3],
            sats: found[1] == null ? null : 14,
            age: found[4],
          },
    position: here ? [found[7] as number, found[6] as number] : null,
    heading: here ? 70 : null,
  }
}

let film = instant(64)
let playing: ReturnType<typeof setInterval> | undefined
function show(change: Partial<Film>) {
  film = { ...film, ...change }
  setSlice('film', film)
}
function go(at: number, keep = false) {
  let repeat = film.repeat
  if (repeat) {
    const [a, b] = repeat
    if (keep && at >= b) at = a + ((at - a) % (b - a))
    if (at < a || at >= b) repeat = null
  }
  const to = Math.min(LENGTH, Math.max(0, at))
  show({
    ...instant(to),
    repeat,
    speed: film.speed,
    hud: film.hud,
    playing: keep && film.playing && to < LENGTH,
  })
  if (!film.playing) clearInterval(playing)
}

export const slices = { flights, review, film } satisfies Partial<Slices>

/** What a click would change in it. */
export function answer(name: string, args: Record<string, unknown>): unknown {
  if (name === 'flights.open') setSlice('flights', Object.assign(flights, { open: true }) && { ...flights })
  if (name === 'flights.close') setSlice('flights', Object.assign(flights, { open: false }) && { ...flights })
  if (name === 'flights.journal') {
    flights.journal = { ...flights.journal, on: args.on as boolean }
    setSlice('flights', { ...flights })
  }
  if (name === 'film.loop') {
    const from = args.from as number
    go(from)
    show({ repeat: [from, args.to as number] })
    answer('film.play', { on: true })
  }
  if (name === 'film.unloop') show({ repeat: null })
  if (name === 'film.seek') go(args.to as number)
  if (name === 'film.step') go(film.at + (args.by as number))
  if (name === 'film.event') go(data.events[args.n as number]?.at ?? film.at)
  if (name === 'film.speed') show({ speed: args.x as number })
  if (name === 'film.hud') show({ hud: args.on as boolean })
  if (name === 'film.play') {
    clearInterval(playing)
    if (args.on && film.at >= LENGTH) go(0)
    show({ playing: args.on as boolean })
    if (args.on) playing = setInterval(() => go(film.at + 0.2 * film.speed, true), 200)
  }
  if (name === 'film.goto') {
    const parts = String(args.text).replace(',', '.').split(':').map(Number)
    const to = parts.reduce((total, part) => total * 60 + part, 0)
    const fine = Number.isFinite(to) && to >= 0 && to <= LENGTH
    if (fine) go(to)
    return fine
  }
  return name.startsWith('film.') || name.startsWith('flights.') || name.startsWith('review.')
    ? null
    : undefined
}
