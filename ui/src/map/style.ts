import type {
  ExpressionSpecification,
  FilterSpecification,
  LayerSpecification,
  SourceSpecification,
  StyleSpecification,
} from 'maplibre-gl'
import type { Basemap, Ground } from '../bridge/types'
import { facades } from './facades'
import { grainLayer, pavements } from './pavement'

/** What lies under everything else. */
export type Base = 'streets' | 'aerial' | 'topo' | 'forest'

export interface Look {
  /** A fictional training site, drawn without any geographic sources. */
  chart?: {
    src: string
    name: string
    corners: [[number, number], [number, number], [number, number], [number, number]]
    inset: [[number, number], [number, number], [number, number], [number, number]]
  } | null
  base: Base
  /** Light from the north-west over the heights. */
  relief?: boolean
  /** The ground in three dimensions. */
  raised?: boolean
  /** A separate map camera. Never overlay estimated obstacles on a flight map. */
  flyby?: 'ground' | 'buildings'
  /** Use the local MDSn only on the separate building source of a tour. */
  lidar?: boolean
  /** Show the actual roofs in the aerial photo when looking straight down. */
  overhead?: boolean
}

/** What a page adds to the map. A change of data keeps the camera and the tiles. */
export interface Over {
  sources?: Record<string, SourceSpecification>
  /** Under the names of the places: zones, coverages. */
  ground?: LayerSpecification[]
  /** Over everything: routes. */
  layers?: LayerSpecification[]
}

/** MapLibre cannot read the variables of app.css: the ones that are tokens keep their value. */
const INK = {
  sea: '#0a1317',
  river: '#21404d',
  shore: '#2f5160',
  land: '#181816',
  coast: '#3a3835',
  green: '#1a231b',
  field: '#1f1e17',
  town: '#22211f',
  works: '#262523',
  building: '#33312d',
  wall: '#45423c',
  path: '#6b675e',
  minor: '#4a4741',
  major: '#6f6a5e',
  motorway: '#968b74',
  rail: '#57534a',
  border: '#7d786d',
  paper: '#f7f6f2',
  soft: '#c5c3bd',
  dim: '#a5a39b',
  water: '#7fa9bb',
  halo: '#0b0b0b',
}
// Aerial photos have daylight exposure. Keep neighbouring street-only tiles
// readable at the same brightness without changing any in-flight basemap.
const SUN = {
  ...INK,
  sea: '#668897',
  river: '#64929f',
  shore: '#93a699',
  land: '#aba794',
  coast: '#b3b5a1',
  green: '#687e58',
  field: '#a29d65',
  town: '#a59782',
  works: '#918c83',
  building: '#968577',
  wall: '#605348',
  path: '#c4aa7f',
  minor: '#737475',
  major: '#595a5b',
  motorway: '#505257',
  rail: '#464549',
  border: '#afa79b',
}
const FONT = ['Geist Medium', 'Geist']

type Stops = [number, number][]
/** A width that grows with the zoom. */
const grow = (...stops: Stops): ExpressionSpecification => [
  'interpolate',
  ['exponential', 1.5],
  ['zoom'],
  ...(stops.flat() as [number, number]),
]
const kind = (...kinds: string[]): FilterSpecification => ['in', ['get', 'kind'], ['literal', kinds]]
const all = (...filters: FilterSpecification[]) => ['all', ...filters] as FilterSpecification

const root = () => new URL('.', document.baseURI).href
const tiles = (layer: string, revision: number) => [`${root()}tiles/${layer}/${revision}/{z}/{x}/{y}`]

function sources(has: Basemap, base: Base): Record<string, SourceSpecification> {
  const heights = {
    type: 'raster-dem' as const,
    tiles: tiles('heights', has.revision),
    encoding: 'terrarium' as const,
    tileSize: 256,
    minzoom: 8,
    maxzoom: has.heights.deepest,
  }
  const out: Record<string, SourceSpecification> = {
    world: { type: 'geojson', data: `${root()}tiles/world`, tolerance: 0.6 },
    // Shadows only where there is data. The ground goes on, flat, beyond it.
    heights: { ...heights, bounds: has.heights.bounds },
    ground: heights,
  }
  if (has.streets)
    out.streets = {
      type: 'vector',
      tiles: tiles('streets', has.revision),
      maxzoom: has.streets.deepest,
      bounds: has.streets.bounds,
      // A map of the country and a detailed one of the field: between them, the coarser one is drawn.
      sparse: true,
    }
  const photo = base === 'streets' ? null : has[base]
  if (photo)
    out[base] = {
      type: 'raster',
      tiles: tiles(base, has.revision),
      tileSize: 256,
      minzoom: 4,
      maxzoom: photo.deepest,
      bounds: photo.bounds,
    }
  return out
}

const GREEN = kind(
  'forest',
  'wood',
  'park',
  'nature_reserve',
  'national_park',
  'protected_area',
  'garden',
  'grass',
  'grassland',
  'meadow',
  'scrub',
  'golf_course',
  'wetland',
)
const LINES = kind('river', 'stream', 'canal', 'ditch', 'drain')

function fields(ink: typeof INK): LayerSpecification[] {
  const fill = (id: string, layer: string, color: string, filter?: FilterSpecification) =>
    ({
      id,
      type: 'fill',
      source: 'streets',
      'source-layer': layer,
      ...(filter && { filter }),
      paint: { 'fill-color': color, 'fill-antialias': false },
    }) as LayerSpecification
  return [
    fill('earth', 'earth', ink.land),
    fill('cover', 'landcover', ink.green, kind('forest', 'scrub', 'grassland', 'wetland')),
    fill('town', 'landuse', ink.town, kind('residential', 'commercial', 'urban_area', 'school', 'hospital')),
    fill('field', 'landuse', ink.field, kind('farmland', 'farm', 'orchard', 'vineyard', 'farmyard')),
    fill('green', 'landuse', ink.green, GREEN),
    fill('works', 'landuse', ink.works, kind('industrial', 'aerodrome', 'railway', 'quarry', 'military')),
    fill('water', 'water', ink.sea, ['==', ['geometry-type'], 'Polygon']),
  ]
}

function roads(ink: typeof INK, detailed: boolean): LayerSpecification[] {
  const line = (
    id: string,
    layer: string,
    color: string,
    width: ExpressionSpecification,
    filter?: FilterSpecification,
    more: { minzoom?: number; dash?: number[] } = {},
  ) =>
    ({
      id,
      type: 'line',
      source: 'streets',
      'source-layer': layer,
      ...(more.minzoom && { minzoom: more.minzoom }),
      ...(filter && { filter }),
      layout: { 'line-cap': more.dash ? 'butt' : 'round', 'line-join': 'round' },
      paint: {
        'line-color': color,
        'line-width': width,
        ...(more.dash && { 'line-dasharray': more.dash }),
      },
    }) as LayerSpecification
  return [
    line('shore', 'water', ink.shore, grow([8, 0.4], [16, 1.2]), ['==', ['geometry-type'], 'Polygon']),
    line('river', 'water', ink.river, grow([8, 0.6], [14, 1.6], [18, 5]), LINES),
    {
      id: 'building',
      type: 'fill',
      source: 'streets',
      'source-layer': 'buildings',
      minzoom: 13,
      paint: { 'fill-color': ink.building, 'fill-outline-color': ink.wall },
    },
    line('border', 'boundaries', ink.border, grow([4, 0.6], [12, 1.4]), undefined, { dash: [4, 3] }),
    line(
      'rail',
      'roads',
      ink.rail,
      grow([9, 0.6], [16, 2]),
      detailed ? all(kind('rail'), ['!=', ['get', 'is_tunnel'], true]) : kind('rail'),
      { dash: [3, 2] },
    ),
    ...(detailed
      ? pavements()
      : [
          line('path', 'roads', ink.path, grow([12, 0.6], [16, 1.4], [19, 3]), kind('path'), {
            minzoom: 12,
            dash: [3, 2],
          }),
          line('minor', 'roads', ink.minor, grow([10, 0.5], [14, 1.6], [18, 9]), kind('minor_road', 'other')),
          line('major', 'roads', ink.major, grow([7, 0.6], [14, 2.6], [18, 13]), kind('major_road')),
          line('motorway', 'roads', ink.motorway, grow([5, 0.7], [14, 3.4], [18, 16]), kind('highway')),
        ]),
  ]
}

/** The names of the places. `sheet` is a paper map with its own ones. */
function names(lang: string, over: boolean, sheet?: Ground | null): LayerSpecification[] {
  const local: ExpressionSpecification = [
    'coalesce',
    ['get', `name:${lang}`],
    ['get', 'name:latin'],
    ['get', 'name'],
  ]
  const text = (
    id: string,
    layer: string,
    color: string,
    size: number | ExpressionSpecification,
    filter: FilterSpecification,
    layout: object = {},
    minzoom = 0,
  ) =>
    ({
      id,
      type: 'symbol',
      source: 'streets',
      'source-layer': layer,
      minzoom,
      filter,
      layout: {
        'text-field': local,
        'text-font': FONT,
        'text-size': size,
        'text-max-width': 8,
        'text-padding': 6,
        ...layout,
      },
      paint: {
        'text-color': over ? INK.paper : color,
        'text-halo-color': INK.halo,
        'text-halo-width': over ? 1.8 : 1.2,
      },
    }) as LayerSpecification
  const outside = (layer: LayerSpecification): LayerSpecification => {
    if (!sheet || layer.type !== 'symbol') return layer
    const [w, s, e, n] = sheet.bounds
    const ring = [[w, s], [e, s], [e, n], [w, n], [w, s]] // biome-ignore format: a square
    return {
      ...layer,
      filter: all(layer.filter ?? true, ['!', ['within', { type: 'Polygon', coordinates: [ring] }]]),
    }
  }
  const along = { 'symbol-placement': 'line', 'text-max-angle': 35, 'symbol-spacing': 320 }
  const city: ExpressionSpecification = ['==', ['get', 'kind_detail'], 'city']
  return [
    text('street-name', 'roads', INK.dim, 12, ['has', 'name'], along, 14),
    text('river-name', 'water', INK.water, 12, all(LINES, ['has', 'name']), along, 11),
    text('water-name', 'water', INK.water, 12, ['==', ['geometry-type'], 'Point'], {}, 6),
    text('peak', 'pois', INK.dim, 12, kind('peak'), { 'text-anchor': 'bottom' }, 11),
    text('quarter', 'places', INK.dim, 12, kind('macrohood', 'neighbourhood'), {}, 13),
    text('village', 'places', INK.soft, grow([8, 12], [16, 16]), all(kind('locality'), ['!', city])),
    text('region', 'places', INK.dim, 13, kind('region'), {}, 5),
    text('city', 'places', INK.paper, grow([6, 13], [14, 20]), all(kind('locality'), city)),
  ].map(outside)
}

/** Natural Earth: what there is to see before any map has been downloaded. */
function world(lang: string, over: boolean, ink: typeof INK): [LayerSpecification[], LayerSpecification[]] {
  const name: ExpressionSpecification = ['get', lang === 'es' ? 'name' : 'name:en']
  const text = (id: string, color: string, size: ExpressionSpecification, filter: FilterSpecification) =>
    ({
      id,
      type: 'symbol',
      source: 'world',
      filter,
      layout: {
        'text-field': name,
        'text-font': FONT,
        'text-size': size,
        'text-max-width': 8,
        'text-padding': 8,
        // The largest towns take their place first; countries before any town.
        'symbol-sort-key': ['case', ['<', ['get', 'people'], 0], -1e9, ['-', 0, ['get', 'people']]],
      },
      paint: {
        'text-color': over ? INK.paper : color,
        'text-halo-color': INK.halo,
        'text-halo-width': over ? 1.8 : 1.2,
      },
    }) as LayerSpecification
  const people: ExpressionSpecification = ['get', 'people']
  return [
    [
      {
        id: 'world',
        type: 'fill',
        source: 'world',
        filter: ['==', ['geometry-type'], 'Polygon'],
        paint: { 'fill-color': ink.land, 'fill-antialias': false },
      },
      {
        id: 'coast',
        type: 'line',
        source: 'world',
        filter: ['==', ['geometry-type'], 'Polygon'],
        paint: { 'line-color': ink.coast, 'line-width': 1 },
      },
    ],
    [
      { ...text('country', INK.dim, grow([3, 12], [6, 16]), ['<', people, 0]), maxzoom: 7 },
      text('town', INK.soft, grow([4, 12], [12, 16]), [
        '>',
        people,
        ['step', ['zoom'], 3e6, 5, 4e5, 6, 1e5, 7, 0],
      ]),
    ].map((layer) => ({ ...layer, id: `world-${layer.id}` })) as LayerSpecification[],
  ]
}

/** The whole map as one value: what is on the disk, how the pilot wants it and what the page adds. */
export function mapStyle(has: Basemap, look: Look, lang: string, over: Over = {}): StyleSpecification {
  if (look.chart)
    return {
      version: 8,
      sources: {
        training: { type: 'image', url: root() + look.chart.src, coordinates: look.chart.corners },
        pad: {
          type: 'image',
          url: root() + look.chart.src.replace('map.jpg', 'pad.jpg'),
          coordinates: look.chart.inset,
        },
        ...over.sources,
      },
      layers: [
        { id: 'empty', type: 'background', paint: { 'background-color': '#171a1c' } },
        { id: 'training', type: 'raster', source: 'training', paint: { 'raster-fade-duration': 0 } },
        { id: 'pad', type: 'raster', source: 'pad', minzoom: 17, paint: { 'raster-fade-duration': 0 } },
        ...(over.ground ?? []),
        ...(over.layers ?? []),
      ],
    }
  const photo = look.base !== 'streets' && !!has[look.base]
  const ink = look.flyby ? SUN : INK
  const [land, towns] = world(lang, photo, ink)
  const streets = !!has.streets
  const detailed = !!look.flyby && !!has.streets && has.streets.deepest >= 15
  const buildings = look.flyby === 'buildings' && has.streets && has.streets.deepest >= 15
  const tilesets = sources(has, look.base)
  // Lower zooms can merge a whole block. A missing z15 tile must never
  // produce a single giant building from the map's usual sparse fallback.
  if (buildings && tilesets.streets?.type === 'vector') {
    tilesets.footprints = {
      ...tilesets.streets,
      ...(look.lidar && { tiles: tiles('roofs', has.revision) }),
      minzoom: 15,
      maxzoom: 15,
      sparse: false,
    }
  }
  return {
    version: 8,
    // Changing what is under it must not blink.
    transition: { duration: 0, delay: 0 },
    sources: { ...tilesets, ...over.sources },
    ...(look.raised && { terrain: { source: 'ground', exaggeration: look.flyby ? 1 : 1.15 } }),
    ...((look.raised || look.flyby) && {
      sky: {
        'sky-color': look.flyby ? '#6d99b5' : '#0b1216',
        'horizon-color': look.flyby ? '#e5e0d1' : '#1c2529',
        'fog-color': look.flyby ? '#c1caca' : '#0b0b0b',
        'fog-ground-blend': look.flyby ? 0.76 : 0.6,
      },
    }),
    ...(look.flyby && {
      light: {
        anchor: 'map' as const,
        position: [1.5, 205, 43] as [number, number, number],
        color: '#fff3d9',
        'ambient-color': '#d3e2f5',
        'ambient-intensity': 0.62,
        intensity: 0.58,
      },
    }),
    layers: [
      { id: 'sea', type: 'background', paint: { 'background-color': ink.sea } },
      ...land,
      ...(streets ? fields(ink) : []),
      ...(look.relief && !photo ? [shade(0.5)] : []),
      ...(streets ? roads(ink, detailed && !photo) : []),
      ...(photo
        ? [
            {
              id: 'photo',
              type: 'raster',
              source: look.base,
              paint: {
                'raster-fade-duration': 120,
                // White paper would hide what is drawn over it, and the eyes are used to the dark.
                'raster-brightness-max': look.flyby ? 1 : look.base === 'topo' ? 0.8 : 0.92,
                'raster-saturation': look.flyby ? 0 : -0.12,
              },
            } as LayerSpecification,
          ]
        : []),
      ...(look.relief && photo && look.base !== 'topo' ? [shade(0.35)] : []),
      ...(detailed && !look.overhead ? [grainLayer()] : []),
      ...(over.ground ?? []),
      ...(buildings ? facades(true, photo && look.overhead) : []),
      ...(look.flyby ? [] : towns),
      ...(streets && !look.flyby ? names(lang, photo, look.base === 'topo' ? has.topo : null) : []),
      ...(over.layers ?? []),
    ],
  }
}

function shade(strength: number): LayerSpecification {
  return {
    id: 'relief',
    type: 'hillshade',
    source: 'heights',
    paint: {
      'hillshade-exaggeration': strength,
      'hillshade-shadow-color': '#000',
      'hillshade-highlight-color': 'rgb(247 246 242 / 0.4)',
      'hillshade-accent-color': 'rgb(0 0 0 / 0.4)',
    },
  }
}

const withoutData = (key: string, value: unknown) => (key === 'data' ? undefined : value)

/** The sources with new data, when that is all that changed. Without it, the style has to be compared. */
export function freshData(before: StyleSpecification, after: StyleSpecification) {
  if (JSON.stringify(before, withoutData) !== JSON.stringify(after, withoutData)) return
  return Object.entries(after.sources).flatMap(([id, source]) => {
    const old = before.sources[id]
    return source.type === 'geojson' && old?.type === 'geojson' && source.data !== old.data
      ? [{ id, data: source.data }]
      : []
  })
}

/** Who made what is on the screen, in the order it is drawn. */
export function credits(has: Basemap, look: Look): string {
  if (look.chart) return look.chart.name
  const shown: (Ground | null | false | undefined)[] = [
    has.streets,
    look.base !== 'streets' && has[look.base],
    (look.relief || look.raised) && has.heights,
  ]
  return shown
    .filter((ground) => !!ground)
    .map((ground) => ground.credit)
    .join(' · ')
}
