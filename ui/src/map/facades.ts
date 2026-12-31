import type {
  ExpressionSpecification,
  FillExtrusionLayerSpecification,
  LayerSpecification,
  Map as MapLibreMap,
} from 'maplibre-gl'
import { groundImage } from './pavement'

const DETAIL = 17
const CELL = 32
const SIZE = 2 * CELL
// Near the horizon the camera centre can be two zooms below visible
// foreground tiles. Include one more zoom for the material crossfade.
const FIRST_PATTERN = DETAIL - 3
const names = (kind: string) =>
  Array.from({ length: 26 - FIRST_PATTERN }, (_, i) => `flyby-${kind}-${FIRST_PATTERN + i}`)
const bays = names('plaster')
const blocks = names('stone')

function pattern(images: string[]): ExpressionSpecification {
  return [
    'step',
    ['zoom'],
    images[0] as string,
    ...images.slice(1).flatMap((name, i) => [FIRST_PATTERN + 1 + i, name]),
  ]
}

/** Four repeating bays of sunlit plaster. Opaque, including the glass:
 * the pattern pass writes depth even where a transparent texel would be. */
function plaster() {
  const data = new Uint8Array(SIZE * SIZE * 4)
  for (let y = 0; y < SIZE; y++) {
    for (let x = 0; x < SIZE; x++) {
      const u = x % CELL
      const v = y % CELL
      const bay = Number(x >= CELL) + 2 * Number(y >= CELL)
      let color = [220, 199, 175]
      let shade = ((x * 7 + y * 13) % 5) - 2
      if (u >= 8 && u <= 23 && v >= 7 && v <= 24) {
        // The reveal, slender frame and reflected sky stay legible in shade.
        if (u === 8 || v === 7) color = [157, 138, 119]
        else if (u === 9 || u === 16 || u >= 22 || v === 8 || v === 24) color = [229, 222, 209]
        else if (bay === 2 && v < 14) color = [183, 179, 169]
        else {
          color = [125, 148, 157]
          shade = 14 - v + bay * 3 - (u < 16 ? 4 : 0)
        }
      } else if (u >= 7 && u <= 24 && v === 25) color = [238, 219, 194]
      else if (u >= 7 && u <= 24 && v === 26) color = [186, 163, 143]
      const offset = (y * SIZE + x) * 4
      for (let i = 0; i < 3; i++) data[offset + i] = (color[i] as number) + shade
      data[offset + 3] = 255
    }
  }
  return { width: SIZE, height: SIZE, data }
}

/** A cool, windowless surface for estimated volumes. Staggered joints provide
 * motion cues close to a wall without suggesting floors, openings or clearance. */
function stone() {
  const data = new Uint8Array(SIZE * SIZE * 4)
  let seed = 719
  const noise = () => {
    seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0
    return seed / 4294967296 - 0.5
  }
  for (let row = 0; row < 8; row++) {
    // Four unequal stones per course. Wrap both ends of a course into the tile.
    const start = row * 9
    let left = start
    for (let n = 1; n <= 4; n++) {
      const right = start + n * 16 + (n === 4 ? 0 : Math.round(noise() * 7))
      const tone = 166 + noise() * 17
      for (let y = 0; y < 8; y++) {
        for (let x = left; x < right; x++) {
          const inset = x === left || y === 0
          const bevel = x === left + 1 || y === 1
          const light = tone + noise() * 14 + (inset ? -22 : bevel ? 7 : 0)
          const i = ((row * 8 + y) * SIZE + (x % SIZE)) * 4
          data[i] = light
          data[i + 1] = light + 10
          data[i + 2] = light + 11
          data[i + 3] = 255
        }
      }
      left = right
    }
  }
  return { width: SIZE, height: SIZE, data }
}

/** Install once on the rehearsal map only. MapLibre resolves these before building
 * the tile atlas, including after a style change. No images are needed in solid mode. */
export function registerFacades(map: MapLibreMap): void {
  const textures: Partial<Record<'stone' | 'plaster', ReturnType<typeof plaster>>> = {}
  const ground = groundImage(map)
  map.setMissingStyleImageResolver((id) => {
    const block = blocks.indexOf(id)
    const index = block >= 0 ? block : bays.indexOf(id)
    if (index < 0) return ground(id)
    if (map.hasImage(id)) return
    const zoom = FIRST_PATTERN + index
    // GL JS 6.23 uses 2^(zoom - 16) pattern pixels per vertical metre.
    // Two four-metre bays or eight half-metre courses. Keep the ratio a uniform:
    // feature-dependent patterns store ratios in integer vertex attributes.
    const kind = block >= 0 ? 'stone' : 'plaster'
    const pixels = (kind === 'stone' ? 4 : 8) * 2 ** (zoom - 16)
    textures[kind] ??= kind === 'stone' ? stone() : plaster()
    map.addImage(id, textures[kind], { pixelRatio: SIZE / pixels })
  })
}

/** Individual Protomaps footprints only. The optional treatment is decorative:
 * it preserves the height and base and leaves every estimated block cool and windowless. */
export function facades(detail = true, overhead = false): LayerSpecification[] {
  const footprint: ExpressionSpecification = [
    'all',
    ['==', ['geometry-type'], 'Polygon'],
    ['in', ['get', 'kind'], ['literal', ['building', 'building_part']]],
  ]
  const height: ExpressionSpecification = ['to-number', ['get', 'height'], 0]
  const base: ExpressionSpecification = ['min', 1000, ['max', 0, ['to-number', ['get', 'min_height'], 0]]]
  const known: ExpressionSpecification = ['>', height, base]
  const roof: ExpressionSpecification = ['min', 1000, ['case', known, height, ['max', 7, ['+', base, 3]]]]
  const source = { type: 'fill-extrusion' as const, source: 'footprints', 'source-layer': 'buildings' }
  // The orthophoto already contains the real roofs. Keep the outlines and the
  // same vector source for proximity tests, without obscuring the route.
  if (overhead) {
    return [
      {
        ...source,
        type: 'line',
        id: 'flyby-roofs',
        filter: footprint,
        paint: {
          'line-color': ['case', known, '#ffe4ba', '#b6d6e5'],
          'line-width': 1.5,
          'line-opacity': 0.72,
        },
      },
    ]
  }
  const solid: FillExtrusionLayerSpecification = {
    ...source,
    id: 'flyby-buildings',
    filter: footprint,
    paint: {
      'fill-extrusion-height': roof,
      'fill-extrusion-base': base,
      'fill-extrusion-color': [
        'case',
        known,
        [
          'interpolate',
          ['linear'],
          roof,
          0,
          '#b88f76',
          12,
          '#d0ae91',
          22,
          '#dfc6ad',
          35,
          '#e3d6c0',
          65,
          '#b5c1c6',
          140,
          '#91a4ac',
        ],
        '#a6b0b1',
      ],
      'fill-extrusion-ambient-occlusion-wall-radius': 5,
      'fill-extrusion-ambient-occlusion-wall-intensity': 0.63,
      'fill-extrusion-vertical-gradient': true,
    },
  }
  if (!detail) return [solid]

  const windows: ExpressionSpecification = ['all', known, ['>=', ['-', roof, base], 3.5]]
  // On a pitched map the visible tile can be much closer than the map
  // centre. minzoom/maxzoom are checked twice (tile selection and draw),
  // which can leave the entire shell invisible at a detail boundary.
  // Make that choice only when the tile is built, using its own zoom.
  const near: ExpressionSpecification = ['all', footprint, ['>=', ['zoom'], DETAIL]]
  const detailed: ExpressionSpecification = ['all', near, windows]
  // A pattern also covers the top. Split the shell into two adjacent intervals
  // with the same DEM centroid. No coplanar faces or extra height above the roof.
  const eaves: ExpressionSpecification = ['-', roof, 0.2]
  return [
    // GL JS collects constant patterns at tile zoom and paints at camera
    // zoom. These identical, always-empty filters share a single bucket.
    // They add only the material keys to each tile atlas, never geometry.
    ...[...bays, ...blocks].map(
      (name): FillExtrusionLayerSpecification => ({
        ...source,
        id: `flyby-material-${name}`,
        filter: ['==', ['zoom'], -1],
        paint: { 'fill-extrusion-pattern': name },
      }),
    ),
    { ...solid, filter: ['all', footprint, ['<', ['zoom'], DETAIL]] },
    { ...solid, id: 'flyby-plain', filter: ['all', near, known, ['!', windows]] },
    {
      ...source,
      id: 'flyby-estimated',
      filter: ['all', near, ['!', known]],
      paint: {
        'fill-extrusion-height': roof,
        'fill-extrusion-base': base,
        'fill-extrusion-pattern': pattern(blocks),
        'fill-extrusion-vertical-gradient': true,
        'fill-extrusion-ambient-occlusion-wall-radius': 5,
        'fill-extrusion-ambient-occlusion-wall-intensity': 0.63,
      },
    },
    {
      ...source,
      id: 'flyby-walls',
      filter: detailed,
      paint: {
        'fill-extrusion-height': eaves,
        'fill-extrusion-base': base,
        'fill-extrusion-pattern': pattern(bays),
        'fill-extrusion-vertical-gradient': true,
        'fill-extrusion-ambient-occlusion-wall-radius': 3,
        'fill-extrusion-ambient-occlusion-wall-intensity': 0.35,
      },
    },
    {
      ...source,
      id: 'flyby-roofs',
      filter: detailed,
      paint: {
        'fill-extrusion-height': roof,
        'fill-extrusion-base': eaves,
        'fill-extrusion-color': [
          'interpolate',
          ['linear'],
          roof,
          4,
          '#a86955',
          14,
          '#bd876b',
          25,
          '#c6b09b',
          50,
          '#a7b3b6',
        ],
        'fill-extrusion-vertical-gradient': false,
      },
    },
  ]
}
