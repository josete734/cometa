import { setSlice } from '../bridge/client'
import type { Slices } from '../bridge/types'
import { mode } from '../maps/mode'
import type { Airspace, Choice, Download, Here, Library, Saved, Traffic } from '../maps/types'
import { has } from './words'

/**
 * Words: here, nodata, nosaved, reading, downloading, done, failed, nofit,
 * route, spain, traffic, old, noplace, long, many, download, receiver, key.
 */
if (has('download')) mode.value = 'download'
const long =
  'Zona restringida al vuelo de aeronaves no tripuladas en el entorno del aeropuerto Adolfo Suárez Madrid-Barajas y sus servidumbres'
const HOME: [number, number] = [-3.63916, 40.62365]
const box = (d: number): [[number, number], [number, number]] => [
  [HOME[0] - d, HOME[1] - d],
  [HOME[0] + d, HOME[1] + d],
]

const saved: Saved[] = [
  {
    id: 'a',
    kind: 'photo',
    layer: 'aerial',
    zoom: null,
    sheets: 9,
    metres: 0.49,
    date: '2026-12-18',
    bytes: 38_400_000,
    bounds: box(0.02),
    anchor: [HOME[0] + 0.001, HOME[1]],
    near: has('long') ? 'Villanueva de la Sierra del Encinar' : 'El Encinar',
    away: '136 m',
  },
  {
    id: 'b',
    kind: 'relief',
    layer: null,
    zoom: 12,
    sheets: null,
    metres: null,
    date: '2026-12-18',
    bytes: 4_100_000,
    bounds: box(0.1),
    anchor: HOME,
    away: '1,2 km',
    near: 'El Encinar',
  },
  {
    id: 'c',
    kind: 'spain',
    layer: null,
    zoom: 8,
    sheets: null,
    metres: null,
    date: '2026-11-02',
    bytes: 213_000_000,
    bounds: box(4),
    anchor: HOME,
    away: '60,4 km',
    near: null,
  },
]

if (has('lidar')) {
  saved.unshift({
    id: 'surface',
    kind: 'surface',
    layer: null,
    zoom: null,
    sheets: null,
    metres: null,
    date: '2026-12-18',
    bytes: 190_000,
    bounds: box(0.004),
    anchor: HOME,
    away: null,
    near: 'El Encinar',
  })
}

const library: Library = {
  canRehearse: has('off'),
  places: [
    has('noplace')
      ? { id: 'drone', name: 'Dron', at: null, detail: 'Sin posición: conecta un dron con GPS' }
      : {
          id: 'drone',
          name: has('long') ? 'Última posición del dron' : 'Dron',
          at: [-3.6379, 40.6245],
          detail: '136 m',
          ...(has('long') && { when: 1797156000, height: 35 }),
        },
    has('noplace')
      ? { id: 'pilot', name: 'Tú', at: null, detail: 'Sin tu posición: mira Ajustes, Espacio aéreo' }
      : { id: 'pilot', name: 'Tú', at: [-3.6394, 40.6235], detail: null },
    has('noplace')
      ? { id: 'home', name: 'Despegue', at: null, detail: 'Aún no hay punto de casa' }
      : { id: 'home', name: 'Despegue', at: HOME, detail: '8 m' },
    { id: 'encinar', name: 'El Encinar, el campo del simulador', at: HOME, detail: '8 m' },
  ],
  saved: has('reading')
    ? null
    : has('nosaved')
      ? []
      : has('many')
        ? Array.from({ length: 60 }, (_, i) => ({ ...saved[i % 3], id: `m${i}` }) as Saved)
        : saved,
  exporting: null,
  busy: has('downloading'),
}

const hit = (title: string, layer: number, kind: string, group: string) => ({
  title,
  layer,
  kind,
  group,
  limits: '0–120 m AGL',
  reason: 'Tránsito aéreo',
  message: 'Coordine con la torre antes de volar.',
  contact: 'coordinacion.drones@enaire.es',
  active: true,
})

const here: Here | null = has('here')
  ? {
      at: [-3.6362, 40.6252],
      coords: '40.62520, -3.63620',
      from: has('noplace') ? null : 'A 340 m de ti, al NE',
      looking: false,
      height: has('nodata') ? null : 647,
      zones: has('nodata')
        ? { data: false }
        : {
            data: true,
            title: has('old') ? 'Sin zonas en estos datos' : 'Zona publicada',
            tone: has('old') ? 'idle' : 'danger',
            hits: has('old')
              ? []
              : [
                  hit(has('long') ? long : 'CTR Madrid-Barajas', 0, 'Requiere autorización', 'Aeronáuticas'),
                  hit('Entorno urbano de Colmenar Viejo', 1, 'Condicional', 'Urbanas'),
                ],
            more: has('long') ? 7 : 0,
            date: '2026-12-01',
          },
      wind: has('nodata')
        ? { wind: null, why: 'El tiempo está desactivado' }
        : {
            wind: {
              text: '3 m/s, racha 6',
              from: 315,
              aloft: 'A 80 m: 4,5 m/s · a 120 m: 5,2 m/s',
              tone: 'ok',
            },
            why: null,
          },
    }
  : null

let choice: Choice = {
  reach: has('route') ? 'route' : has('spain') ? 'spain' : 'view',
  center: has('centered') ? HOME : undefined,
  streets: true,
  aerial: true,
  topo: false,
  relief: true,
  detail: has('centered') ? 2 : 1,
  px: null,
  png: false,
  cell_m: null,
  relief_zoom: null,
  street_zoom: null,
}

function sheet(choice: Choice) {
  return choice.cell_m ?? [4000, 2000, 1000][choice.detail] ?? 2000
}

function download(): Download {
  const spain = choice.reach === 'spain'
  const cell = sheet(choice)
  const whole = 'Para todo el país solo hay calles y caminos'
  const parts: Download['parts'] = [
    { part: 'streets', bytes: spain ? 213_000_000 : 3_200_000, have: false, why: null },
    { part: 'aerial', bytes: spain ? null : 38_400_000, have: false, why: spain ? whole : null },
    {
      part: 'topo',
      bytes: spain ? null : has('long') ? null : 12_700_000,
      have: false,
      why: spain ? whole : has('long') ? 'Zona demasiado grande: acércate o baja el detalle' : null,
    },
    { part: 'relief', bytes: spain ? null : 0, have: !spain, why: spain ? whole : null },
  ]
  if (choice.center && choice.reach === 'view' && cell >= 250 && cell <= 1000) {
    const bytes = Math.round(1_200_000 * (cell / 1000) ** 2)
    parts.push({ part: 'surface', bytes: has('lidar') ? 0 : bytes, have: has('lidar'), why: null })
  }
  const total = parts.reduce((sum, p) => sum + (choice[p.part] ? (p.bytes ?? 0) : 0), 0)
  return {
    choice,
    centered: choice.center ? { bounds: box(0.004 * (cell / 1000)), metres: Math.round(cell * 0.76) } : null,
    route: has('route') ? 12 : 0,
    corridor:
      choice.reach === 'route'
        ? [
            [-3.645, 40.62],
            [-3.638, 40.627],
            [-3.63, 40.622],
          ]
        : [],
    parts,
    ready: !has('reading'),
    total,
    free: has('nofit') ? 9_000_000 : 121_000_000_000,
    fits: !has('nofit'),
    with: { streetZoom: spain ? 10 : 14, reliefZoom: 11, cell, px: 4096, metres: 0.37 },
    job: has('downloading')
      ? { part: 'aerial', value: 0.43, bytes: 17_900_000, of: 41_600_000, stopping: false }
      : null,
    done: has('done')
      ? [
          { part: 'streets', why: null },
          { part: 'aerial', why: null },
        ]
      : has('failed')
        ? [
            { part: 'streets', why: null },
            { part: 'aerial', why: 'El servidor de mapas no responde' },
            { part: 'relief', why: 'Descarga cancelada' },
          ]
        : null,
  }
}

const airspace: Airspace = {
  zones: {
    loading: false,
    updating: false,
    error: has('failed') ? 'No se pudieron descargar las zonas' : null,
    data: has('nodata')
      ? null
      : {
          updated: '2026-12-01',
          downloaded: has('old') ? '2026-09-04' : '2026-12-18',
          days: has('old') ? 109 : 4,
          old: has('old'),
          counts: [1204, 318, 2741],
          discarded: has('long') ? 3 : 0,
        },
    overlay: null,
  },
  pilot: {
    fix: has('noplace') ? null : 'Ubicación por internet (IP) · ±5 km',
    status: has('noplace') ? 'Sin receptor GNSS' : '',
    searching: has('reading'),
    port: has('receiver') ? '/dev/tty.usbmodem101' : '',
    windows: false,
    ip: !has('noplace'),
    canSearch: !has('downloading'),
  },
  weather: {
    demo: false,
    wind: has('noplace')
      ? null
      : {
          text: '9 m/s',
          from: 315,
          aloft: 'A 80 m: 10,4 m/s · a 120 m: 11 m/s',
          tone: has('old') ? 'warn' : 'ok',
        },
    loading: false,
    error: null,
    place: 'Tu ubicación',
    located: !has('noplace'),
    neo: true,
  },
  traffic: {
    demo: false,
    status: has('failed')
      ? { text: 'El receptor no responde', tone: 'warn' }
      : { text: 'Recibiendo: 7 aviones', tone: 'info' },
    url: has('receiver') || has('failed') ? 'http://192.168.1.4/data/aircraft.json' : '',
    cloud: has('key'),
    hasKey: has('key'),
  },
}

const traffic: Traffic = has('traffic')
  ? {
      total: has('many') ? 57 : 2,
      seen: [
        {
          id: 'a',
          at: [-3.6345, 40.627],
          turn: 210,
          name: 'IBE3456',
          height: '+320 m',
          distance: '540 m',
          near: true,
        },
        {
          id: 'b',
          at: [-3.646, 40.6205],
          turn: 80,
          name: '34A1F2',
          height: 'altura desconocida',
          distance: '1,2 km',
          near: false,
        },
      ],
    }
  : null

/** What this page would receive from the core. */
export const slices = {
  maps: library,
  cameraPad: null,
  here,
  download: download(),
  airspace,
  traffic,
} satisfies Partial<Slices>

/** What a click would change in it. */
export function answer(name: string, args: Record<string, unknown>): unknown {
  if (name === 'maps.flyby') {
    const zone = [...box(0.02).flat()]
    const tiles = has('nodata')
      ? []
      : has('gaps')
        ? [
            [zone[0], zone[1], HOME[0] - 0.003, zone[3]],
            [HOME[0] - 0.001, zone[1], zone[2], zone[3]],
          ]
        : [zone]
    return {
      revision: 1,
      mode: has('mode1') ? 1 : 2,
      streets: tiles,
      buildings: tiles,
      aerial: tiles,
      canopy: tiles,
      surfaces: has('lidar') ? tiles : [],
      saver: has('saver'),
      relief: tiles,
    }
  }
  if (name === 'maps.find')
    return String(args.q).toLowerCase().startsWith('mad')
      ? [
          { name: 'Madrid', bounds: box(0.1) },
          { name: has('long') ? long : 'Madrigal de la Vera', bounds: box(0.05) },
        ]
      : []
  if (name === 'maps.here')
    setSlice('here', args.at ? { ...(here as Here), at: args.at as [number, number] } : null)
  if (name === 'maps.choose') {
    const old = choice
    choice = args.choice as Choice
    const cell = sheet(choice)
    if (
      !choice.center ||
      choice.reach !== 'view' ||
      choice.center.some((n, i) => n !== old.center?.[i]) ||
      cell !== sheet(old) ||
      cell < 250 ||
      cell > 1000 ||
      (has('downloading') && !old.surface)
    )
      choice = { ...choice, surface: false }
    setSlice('download', download())
  }
  if (name === 'traffic.url' && !String(args.url).startsWith('http://') && args.url) return { refused: true }
  return name.startsWith('maps.') ? null : undefined
}
