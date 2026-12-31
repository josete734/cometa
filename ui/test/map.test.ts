import { describe, expect, it, vi } from 'vitest'
import type { Basemap } from '../src/bridge/types'
import { route } from '../src/map/route'
import { freshData, mapStyle } from '../src/map/style'

vi.stubGlobal('document', { baseURI: 'http://localhost/' })
const has = { revision: 1, heights: { deepest: 12, bounds: [0, 40, 2, 42] } } as unknown as Basemap
const drawn = (places: [number, number][], color?: string) =>
  mapStyle(has, { base: 'streets' }, 'es', route('trail', places, color))

describe('what is new on the map', () => {
  it('is only the trail while the drone moves', () => {
    const next = drawn([
      [1, 41],
      [1, 41.1],
      [1, 41.2],
    ])
    const fresh = freshData(
      drawn([
        [1, 41],
        [1, 41.1],
      ]),
      next,
    )
    expect(fresh?.map(({ id }) => id)).toEqual(['trail'])
    expect(fresh?.[0]?.data).toBe((next.sources.trail as { data: unknown }).data)
  })

  it('is the whole style when a colour, a layer or a source changes', () => {
    const before = drawn([
      [1, 41],
      [1, 41.1],
    ])
    expect(
      freshData(
        before,
        drawn(
          [
            [1, 41],
            [1, 41.1],
          ],
          '#fff',
        ),
      ),
    ).toBeUndefined()
    expect(freshData(before, mapStyle(has, { base: 'streets' }, 'es'))).toBeUndefined()
    expect(
      freshData(
        before,
        mapStyle(
          { ...has, revision: 2 },
          { base: 'streets' },
          'es',
          route('trail', [
            [1, 41],
            [1, 41.1],
          ]),
        ),
      ),
    ).toBeUndefined()
  })
})

describe('optional buildings on the offline rehearsal camera', () => {
  const zone: Basemap = {
    ...has,
    streets: { deepest: 15, bounds: [0, 40, 2, 42], credit: 'OSM' },
    aerial: { deepest: 19, bounds: [0, 40, 2, 42], credit: 'PNOA' },
  }
  it('scales the pavement with buildings only on the detailed local vector view', () => {
    const tour = { base: 'streets' as const, flyby: 'ground' as const }
    const vector = mapStyle(zone, tour, 'es')
    const rail = vector.layers.find((l) => l.id === 'rail')
    if (rail?.type !== 'line') throw new Error('Missing railway')
    expect(rail.filter).toContainEqual(['!=', ['get', 'is_tunnel'], true])
    const layers = vector.layers.filter((layer) => layer.id.startsWith('flyby-street-'))
    expect(layers).toHaveLength(5)
    for (const layer of layers) {
      if (layer.type !== 'line') throw new Error('Expected a line')
      expect(layer.source).toBe('streets')
      expect(layer['source-layer']).toBe('roads')
      expect(layer.filter).toContainEqual(['!=', ['get', 'is_tunnel'], true])
      const width = layer.paint?.['line-width']
      if (!Array.isArray(width)) throw new Error('Expected a zoom expression')
      expect(width.slice(0, 4)).toEqual(['interpolate', ['exponential', 2], ['zoom'], 12])
      expect(width[5]).toBe(24)
      expect(width[6]).toBe(Number(width[4]) * 2 ** 12)
    }
    const ids = (style: typeof vector) => style.layers.map((l) => l.id)
    expect(ids(vector)).toContain('flyby-grain')
    const photo = { ...tour, base: 'aerial' as const }
    expect(ids(mapStyle(zone, photo, 'es'))).not.toContain('flyby-street-minor_road')
    expect(ids(mapStyle(zone, { ...photo, overhead: true }, 'es'))).not.toContain('flyby-grain')
    if (!zone.streets) throw new Error('Missing fixture')
    const coarse = { ...zone, streets: { ...zone.streets, deepest: 14 } }
    for (const style of [mapStyle(zone, { base: 'streets' }, 'es'), mapStyle(coarse, tour, 'es')]) {
      expect(ids(style)).toContain('minor')
      expect(ids(style).some((id) => id.startsWith('flyby-'))).toBe(false)
    }
  })

  it('only extrudes buildings at individual-footprint detail, away from normal flight maps', () => {
    const tour = { base: 'aerial' as const, raised: true, flyby: 'buildings' as const }
    const show = (data: Basemap) => mapStyle(data, tour, 'es').layers.find((l) => l.id === 'flyby-buildings')
    expect(show(zone)?.type).toBe('fill-extrusion')
    const sources = mapStyle(zone, tour, 'es').sources
    expect(sources.footprints).toMatchObject({ minzoom: 15, maxzoom: 15, sparse: false })
    const enhanced = mapStyle(zone, { ...tour, lidar: true }, 'es').sources
    expect(enhanced.footprints).toMatchObject({ tiles: [expect.stringContaining('/tiles/roofs/')] })
    expect(enhanced.streets).toEqual(sources.streets)
    expect(enhanced.ground).toEqual(sources.ground)
    expect(enhanced.heights).toEqual(sources.heights)
    expect(sources.footprints).toMatchObject({ tiles: [expect.stringContaining('/tiles/streets/')] })
    expect(mapStyle(zone, { base: 'aerial', lidar: true }, 'es').sources.footprints).toBeUndefined()
    expect(sources.streets).toMatchObject({ sparse: true })
    expect(mapStyle(zone, { ...tour, flyby: undefined }, 'es').sources.footprints).toBeUndefined()
    expect(mapStyle(zone, { ...tour, flyby: 'ground' }, 'es').sources.footprints).toBeUndefined()
    const overhead = mapStyle(zone, { ...tour, overhead: true }, 'es')
    expect(overhead.layers.some((l) => l.type === 'fill-extrusion')).toBe(false)
    expect(overhead.layers.find((l) => l.id === 'flyby-roofs')).toMatchObject({
      type: 'line',
      source: 'footprints',
    })
    expect(
      mapStyle(zone, { ...tour, overhead: true, base: 'streets' }, 'es').layers.some(
        (l) => l.type === 'fill-extrusion',
      ),
    ).toBe(true)
    expect(show({ ...zone, streets: null })).toBeUndefined()
    expect(show({ ...zone, streets: { bounds: [0, 40, 2, 42], credit: 'OSM', deepest: 14 } })).toBeUndefined()
    expect(
      mapStyle(zone, { ...tour, flyby: undefined }, 'es').layers.some((l) => l.type === 'fill-extrusion'),
    ).toBe(false)
    expect(mapStyle(zone, tour, 'es').terrain?.exaggeration).toBe(1)
    const fast = mapStyle(zone, { ...tour, raised: false }, 'es')
    expect(fast.terrain).toBeUndefined()
    expect(fast.sky).toBeDefined()
    expect(fast.layers.some((l) => l.type === 'fill-extrusion')).toBe(true)
    expect(mapStyle(zone, { ...tour, flyby: undefined }, 'es').terrain?.exaggeration).toBe(1.15)
    expect(mapStyle(zone, tour, 'es').layers.findIndex((l) => l.id === 'flyby-buildings')).toBeGreaterThan(
      mapStyle(zone, tour, 'es').layers.findIndex((l) => l.id === 'photo'),
    )
  })
})
