import { setSlice } from '../bridge/client'
import type { Slices } from '../bridge/types'
import { mode } from '../maps/mode'
import { view } from '../maps/plan/state'
import type { Plan, Profile, Route, Sheet } from '../maps/plan/types'
import { has } from './words'

/**
 * `?page=maps&mock=plan` with `empty`, `long`, `point`, `plans`, `flight`,
 * `grid`, `shallow`, `none`, `example`, `computing`, `ready`, `blocked`, `review`,
 * `ask`; `mock=compare` with `alone`; `mock=forest` with `result`, `busy` or
 * `nosheets`. `maps` adds the ground of the other mocks.
 */
if (has('plan')) mode.value = 'plan'
if (has('compare')) mode.value = 'compare'
if (has('forest')) mode.value = 'forest'
for (const part of ['plans', 'flight', 'grid'] as const) if (has(part)) view.value = part

const HOME: [number, number] = [-3.64, 40.625]

const shape: [number, number, number, number, boolean][] = [
  [-3.6452, 40.6228, 35, 0, false],
  [-3.6431, 40.6259, 35, 0, true],
  [-3.6402, 40.6268, 40, 10, false],
  [-3.6376, 40.6251, 45, 0, true],
  [-3.6368, 40.6226, 45, 0, false],
  [-3.6394, 40.6212, 30, 5, true],
  [-3.6421, 40.6218, 30, 0, false],
]

const route: Route = has('empty')
  ? []
  : has('circuit')
    ? [
        [...HOME, 25, 0, false],
        [HOME[0], HOME[1] + 8 / 111320, 25, 2, true],
        [HOME[0], HOME[1] + 16 / 111320, 25, 0, false],
      ]
    : has('long')
      ? Array.from({ length: 5000 }, (_, i) => {
          const row = Math.floor(i / 100)
          const along = row % 2 ? 99 - (i % 100) : i % 100
          return [-3.66 + along * 0.0004, 40.61 + row * 0.0006, 40, 0, true]
        })
      : shape

const low = has('shallow') || has('review') ? [3, 4] : []

function profile(): Profile {
  if (!route.length || has('none'))
    return { rev: 1, dist: [], ground: [], route: [], low: [], at: [], lowPoints: [] }
  const n = 240
  const total = 1840
  const dist = Array.from({ length: n }, (_, i) => (total * i) / (n - 1))
  const ground = dist.map(
    (d, i) =>
      712 + 26 * Math.sin(d / 290) + 9 * Math.sin(d / 61) + (low.length && i > 120 && i < 165 ? 22 : 0),
  )
  const flown = dist.map((d) => (has('example') ? null : 750 + 9 * Math.sin(d / 500)))
  return {
    rev: 1,
    dist,
    ground,
    route: flown,
    low: dist.map((_, i) => !!low.length && i > 126 && i < 160),
    at: dist.map((_, i) => {
      const leg = Math.min(shape.length - 1, Math.floor((i / n) * shape.length))
      return [shape[leg]?.[0] ?? 0, shape[leg]?.[1] ?? 0]
    }),
    lowPoints: low,
  }
}

const pick = (index: number): Plan['selected'] => {
  const found = route[index]
  if (!found) return null
  const [lon, lat, alt, hold, photo] = found
  return { index, lat, lon, alt, hold, photo }
}

const terrain: Plan['terrain'] = !route.length
  ? 'empty'
  : has('computing')
    ? 'computing'
    : has('none')
      ? 'none'
      : has('example')
        ? 'example'
        : 'checked'

const plan: Plan = {
  rev: 1,
  id: 'a',
  name: has('long') ? 'Inventario completo de la dehesa del norte y la ribera del Guadalix' : 'Dehesa norte',
  count: route.length,
  distance: has('long') ? 196_400 : has('circuit') ? 16 : route.length ? 1840 : 0,
  seconds: has('long') ? 39_300 : has('circuit') ? 5.2 : route.length ? 383 : 0,
  highest: has('circuit') ? 25 : route.length ? 45 : 0,
  speed: 5,
  alt: 35,
  margin: 15,
  spacing: 40,
  heading: 0,
  selected: has('point') ? pick(2) : null,
  dirty: !has('clean') && route.length > 0,
  saved: has('clean'),
  ask: has('ask') ? 'discard' : null,
  plans:
    has('empty') && !has('plans')
      ? []
      : [
          { id: 'a', name: 'Dehesa norte', count: 7 },
          { id: 'b', name: 'Perímetro de la finca El Encinar, vuelta larga de primavera', count: 42 },
          { id: 'c', name: 'Misión 3', count: 1 },
        ],
  terrain,
  terrainRev: 1,
  surveyRev: terrain === 'computing' ? 0 : 1,
  low: low.length,
  worst: low.length ? { point: 3, clearance: 6.4 } : null,
  fromHome: !has('nohome'),
  upload:
    has('ready') || has('review')
      ? 'ready'
      : has('position')
        ? 'position'
        : has('blocked')
          ? 'blocked'
          : has('sending')
            ? 'sending'
            : 'other',
  review: has('review')
    ? {
        id: 1,
        zones: {
          state: 'Zona publicada',
          tone: 'warn',
          names: ['LER71 Madrid', 'CTR Torrejón'],
          more: 2,
          age: 12,
        },
        photos: 3,
        fence: { out: 2, far: 60, high: 60, lands: true },
      }
    : null,
}

/** A stand-in for a photo of fields, so that screenshots show where it goes. */
function picture(hue: number, green = false): string {
  const canvas = document.createElement('canvas')
  canvas.width = canvas.height = 256
  const g = canvas.getContext('2d')
  if (!g) return ''
  for (let x = 0; x < 8; x++)
    for (let y = 0; y < 8; y++) {
      const n = (x * 7 + y * 13 + x * y) % 11
      g.fillStyle = green && n < 5 ? '#3f9b62' : `hsl(${hue + n * 5} 24% ${26 + n * 2}%)`
      g.fillRect(x * 32, y * 32, 32, 32)
    }
  return canvas.toDataURL()
}

const sheet = (id: string, layer: Sheet['layer'], metres: number, date: number, hue: number): Sheet => {
  const [lon, lat] = HOME
  const [dx, dy] = [metres / 2 / 84_500, metres / 2 / 111_000]
  return {
    id,
    layer,
    metres,
    perPixel: metres / 4096,
    date,
    url: has('forest') && has('result') ? picture(hue, true) : picture(hue),
    corners: [
      [lon - dx, lat + dy],
      [lon + dx, lat + dy],
      [lon + dx, lat - dy],
      [lon - dx, lat - dy],
    ],
  }
}

const sheets =
  has('nosheets') || has('alone')
    ? []
    : [sheet('a1', 'aerial', 1200, 1_761_000_000, 80), sheet('a2', 'aerial', 2400, 1_794_000_000, 55)]

export const slices = {
  plan,
  compare: { a: null, b: null, split: 50, sheets },
  forest: {
    busy: has('busy'),
    sheets,
    read: true,
    result:
      has('result') && sheets[1]
        ? { sheet: sheets[1], fraction: 0.47, area: 2_707_000, green: 1925, total: 4096, cell: 37.5 }
        : null,
  },
} satisfies Partial<Slices>

export function answer(name: string, args: Record<string, unknown>): unknown {
  if (name === 'plan.points') return { rev: 1, points: route }
  if (name === 'plan.profile') return profile()
  const set = (change: Partial<Plan>) => {
    Object.assign(plan, change)
    setSlice('plan', { ...plan })
    return true
  }
  if (name === 'plan.select') return set({ selected: pick(args.index as number) })
  if (name === 'plan.cancel') return set({ review: null })
  if (name === 'plan.answer') return set({ ask: null })
  if (name === 'compare.split') {
    const now = slices.compare.split
    const step = args.step as number | undefined
    slices.compare.split = step ? now + step * (args.coarse ? 10 : 1) : (args.to as number)
    setSlice('compare', { ...slices.compare })
    return true
  }
  if (name === 'compare.set') {
    Object.assign(slices.compare, { [args.side as string]: args.source })
    setSlice('compare', { ...slices.compare })
    return true
  }
  return undefined
}
