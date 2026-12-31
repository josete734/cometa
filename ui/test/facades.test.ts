import type {
  FillExtrusionLayerSpecification,
  Map as MapLibreMap,
  MissingStyleImageResolver,
} from 'maplibre-gl'
import { describe, expect, it } from 'vitest'
import { facades, registerFacades } from '../src/map/facades'

function layer(id: string, detail = true): FillExtrusionLayerSpecification {
  const found = facades(detail).find((candidate) => candidate.id === id)
  if (found?.type !== 'fill-extrusion') throw new Error(id)
  return found
}

interface Texture {
  width: number
  height: number
  data: Uint8Array
}

function atlas() {
  const images = new Map<string, Texture & { pixelRatio: number }>()
  let resolve: MissingStyleImageResolver = () => {
    throw new Error('Missing resolver')
  }
  registerFacades({
    setMissingStyleImageResolver: (fn: MissingStyleImageResolver) => {
      resolve = fn
    },
    hasImage: (id: string) => images.has(id),
    addImage: (id: string, image: Texture, options: { pixelRatio: number }) => {
      expect(images.has(id)).toBe(false)
      images.set(id, { ...image, ...options })
    },
  } as unknown as MapLibreMap)
  return { images, resolve }
}

describe('offline map facades', () => {
  it('keeps ground grain translucent and fixed to the same patch across zooms', () => {
    const { images, resolve } = atlas()
    for (let z = 17; z <= 25; z++) {
      const id = `flyby-grain-${z}`
      resolve(id)
      resolve(id)
      const image = images.get(id)
      if (!image) throw new Error(id)
      expect(image.width / image.pixelRatio).toBe(2 ** (z - 14))
      expect(image.data).toBe(images.get('flyby-grain-17')?.data)
      expect(image.data.every((byte, i) => i % 4 !== 3 || byte <= 55)).toBe(true)
    }
    expect(images.size).toBe(9)
  })

  it('uses one opaque solid layer when detail is off and the same treatment in the distance', () => {
    const simple = layer('flyby-buildings', false)
    expect(facades(false)).toHaveLength(1)
    expect(simple).toMatchObject({ source: 'footprints', 'source-layer': 'buildings' })
    expect(simple.paint).not.toHaveProperty('fill-extrusion-pattern')
    expect(simple.maxzoom).toBeUndefined()
    expect(layer('flyby-buildings')).toEqual({
      ...simple,
      filter: ['all', simple.filter, ['<', ['zoom'], 17]],
    })
  })

  it('keeps estimates separate from shallow volumes without moving any roof or base', () => {
    const plain = layer('flyby-plain')
    const estimated = layer('flyby-estimated')
    const walls = layer('flyby-walls')
    const cap = layer('flyby-roofs')
    for (const close of [plain, estimated, walls, cap]) {
      expect(close.minzoom).toBeUndefined()
      expect(close.maxzoom).toBeUndefined()
    }
    const height = plain.paint?.['fill-extrusion-height']
    const base = plain.paint?.['fill-extrusion-base']
    const recorded = ['to-number', ['get', 'height'], 0]
    const known = ['>', recorded, base]
    expect(base).toEqual(['min', 1000, ['max', 0, ['to-number', ['get', 'min_height'], 0]]])
    expect(height).toEqual(['min', 1000, ['case', known, recorded, ['max', 7, ['+', base, 3]]]])
    const windows = ['all', known, ['>=', ['-', height, base], 3.5]]
    const near = ['all', layer('flyby-buildings', false).filter, ['>=', ['zoom'], 17]]
    expect(plain.filter).toEqual(['all', near, known, ['!', windows]])
    expect(plain.paint).not.toHaveProperty('fill-extrusion-pattern')
    expect(estimated.filter).toEqual(['all', near, ['!', known]])
    expect(estimated.paint?.['fill-extrusion-height']).toEqual(height)
    expect(estimated.paint?.['fill-extrusion-base']).toEqual(base)
    expect(estimated.paint).not.toHaveProperty('fill-extrusion-color')
    expect(walls.filter).toEqual(['all', near, windows])
    expect(cap.filter).toEqual(walls.filter)
    expect(walls.paint?.['fill-extrusion-base']).toEqual(base)
    expect(walls.paint?.['fill-extrusion-height']).toEqual(['-', height, 0.2])
    expect(cap.paint?.['fill-extrusion-base']).toEqual(walls.paint?.['fill-extrusion-height'])
    expect(cap.paint?.['fill-extrusion-height']).toEqual(height)
    expect(cap.paint).not.toHaveProperty('fill-extrusion-pattern')
    expect(walls.paint).not.toHaveProperty('fill-extrusion-color')
  })

  it('carries all crossfade images on tilted tiles without drawing extra geometry', () => {
    const layers = facades()
    const keys = layers.filter((l) => l.id.startsWith('flyby-material-'))
    expect(keys).toHaveLength(24)
    for (const [i, key] of keys.entries()) {
      expect(key).toMatchObject({
        source: 'footprints',
        'source-layer': 'buildings',
        filter: ['==', ['zoom'], -1],
        paint: { 'fill-extrusion-pattern': `flyby-${i < 12 ? 'plaster' : 'stone'}-${14 + (i % 12)}` },
      })
    }
    for (const l of [...layers, ...facades(true, true)]) {
      expect(l.minzoom).toBeUndefined()
      expect(l.maxzoom).toBeUndefined()
    }
  })

  it('resolves only the requested local images and keeps a constant vertical period across zooms', () => {
    const { images, resolve } = atlas()
    const pattern = layer('flyby-walls').paint?.['fill-extrusion-pattern']
    if (!Array.isArray(pattern)) throw new Error('Missing pattern')
    expect(pattern.slice(0, 2)).toEqual(['step', ['zoom']])
    resolve('other-icon')
    expect(images.size).toBe(0)
    for (let z = 14; z <= 25; z++) {
      const index = 2 + 2 * (z - 14)
      if (z > 14) expect(pattern[index - 1]).toBe(z)
      const id = String(pattern[index])
      resolve(id)
      resolve(id)
      const image = images.get(id)
      if (!image) throw new Error(id)
      expect(image.height / image.pixelRatio / 2 ** (z - 16)).toBe(8)
      expect(image.width).toBe(image.height)
    }
    expect(images.size).toBe(12)
  })

  it('anchors one opaque grey masonry texture to estimated volumes at every zoom', () => {
    const { images, resolve } = atlas()
    const pattern = layer('flyby-estimated').paint?.['fill-extrusion-pattern']
    if (!Array.isArray(pattern)) throw new Error('Missing masonry')
    for (let z = 14; z <= 25; z++) {
      const id = `flyby-stone-${z}`
      expect(pattern[2 + 2 * (z - 14)]).toBe(id)
      resolve(id)
      resolve(id)
      const image = images.get(id)
      if (!image) throw new Error(id)
      expect(image.height / image.pixelRatio / 2 ** (z - 16)).toBe(4)
      expect(image.data).toBe(images.get('flyby-stone-14')?.data)
    }
    const tile = images.get('flyby-stone-14')
    if (!tile) throw new Error('Missing stone')
    expect(tile.data).toHaveLength(64 * 64 * 4)
    expect(
      tile.data.every((byte, i, data) => {
        if (i % 4 === 3) return byte === 255
        if (i % 4 === 0) return byte >= 120 && byte <= 190 && data[i + 2] === byte + 11
        return true
      }),
    ).toBe(true)
    expect(new Set(tile.data.filter((_, i) => i % 4 === 0)).size).toBeGreaterThan(16)
    expect(images.size).toBe(12)
  })

  it('draws daylight windows into a small opaque tile and can recreate it after a style reset', () => {
    const { images, resolve } = atlas()
    const id = 'flyby-plaster-19'
    resolve(id)
    const tile = images.get(id)
    if (!tile) throw new Error(id)
    expect(tile.data).toHaveLength(64 * 64 * 4)
    expect(tile.data.every((byte, i) => i % 4 !== 3 || byte === 255)).toBe(true)
    const red = (x: number, y: number) => tile.data[4 * (y * tile.width + x)] as number
    expect(red(12, 12)).toBeLessThan(red(3, 12))
    expect(red(12, 12)).toBeGreaterThan(80)
    images.clear()
    resolve(id)
    expect(images.get(id)?.data).toEqual(tile.data)
  })
})
