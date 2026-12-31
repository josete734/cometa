import type { ExpressionSpecification, LayerSpecification, Map as MapLibreMap } from 'maplibre-gl'

/** Projected widths at zoom 18, about four pixels per metre in Spain.
 * These decorate vector centrelines in the local viewer. They say nothing
 * about lanes, the true width of a road or where a vehicle can pass. */
const streets = [
  { kind: 'path', width: 7, edge: 1.5, colour: '#c4b397' },
  { kind: 'other', width: 13, edge: 3, colour: '#838386' },
  { kind: 'minor_road', width: 21, edge: 10, colour: '#6f7276' },
  { kind: 'major_road', width: 35, edge: 12, colour: '#5e6267' },
  { kind: 'highway', width: 48, edge: 6, colour: '#505459' },
]

/** Double the width on each zoom, just as the buildings grow. Draw all
 * verges first so that they don't cut across intersecting roads. */
export function pavements(): LayerSpecification[] {
  const stripe = (
    { kind, width, edge, colour }: (typeof streets)[number],
    verge: boolean,
  ): LayerSpecification => {
    const span = verge ? width + edge : width
    return {
      id: `flyby-${verge ? 'edge' : 'street'}-${kind}`,
      type: 'line',
      source: 'streets',
      'source-layer': 'roads',
      filter: ['all', ['==', ['get', 'kind'], kind], ['!=', ['get', 'is_tunnel'], true]],
      layout: { 'line-cap': 'round', 'line-join': 'round' },
      paint: {
        'line-color': verge ? '#baafa1' : colour,
        'line-width': ['interpolate', ['exponential', 2], ['zoom'], 12, span / 64, 24, span * 64],
      },
    }
  }
  return [...streets.map((road) => stripe(road, true)), ...streets.map((road) => stripe(road, false))]
}

// A small repeating grain under the lens. One image for all zoom levels,
// anchored to the map so the surface does not slide as the eye moves.
const SIZE = 128
const FIRST = 17
const names = Array.from({ length: 26 - FIRST }, (_, i) => `flyby-grain-${FIRST + i}`)

export function grainLayer(): LayerSpecification {
  const pattern: ExpressionSpecification = [
    'step',
    ['zoom'],
    names[0] as string,
    ...names.slice(1).flatMap((name, i) => [FIRST + i + 1, name]),
  ]
  return {
    id: 'flyby-grain',
    type: 'fill',
    source: 'streets',
    'source-layer': 'earth',
    minzoom: 18,
    paint: {
      'fill-antialias': false,
      'fill-pattern': pattern,
      'fill-opacity': ['interpolate', ['linear'], ['zoom'], 18, 0, 20.5, 1],
    },
  }
}

function grain() {
  const data = new Uint8Array(SIZE * SIZE * 4)
  let state = 3919
  const random = () => {
    state = Math.imul(1664525, state) + 1013904223
    return (state >>> 0) / 4294967296
  }
  for (let i = 0; i < data.length; i += 4) {
    const value = random() + random() - 1
    const light = value > 0
    data[i] = light ? 187 : 18
    data[i + 1] = light ? 183 : 22
    data[i + 2] = light ? 170 : 26
    data[i + 3] = Math.round(Math.abs(value) * 55)
  }
  return { width: SIZE, height: SIZE, data }
}

export function groundImage(map: MapLibreMap) {
  let image: ReturnType<typeof grain> | undefined
  return (id: string) => {
    const index = names.indexOf(id)
    if (index < 0 || map.hasImage(id)) return
    image ??= grain()
    map.addImage(id, image, { pixelRatio: SIZE / 2 ** (FIRST + index - 14) })
  }
}
