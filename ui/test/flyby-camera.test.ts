import { describe, expect, it } from 'vitest'
import type { Flight } from '../src/bridge/types'
import { offset } from '../src/maps/FlybyInset'
import {
  CAMERA_FOV,
  type Coverage,
  cameraPose,
  clearance,
  covers,
  landscape,
  offline,
  referenceDrop,
  scenery,
  tourCredits,
  zoomDrop,
} from '../src/maps/flyby-camera'
import type { Profile } from '../src/maps/plan/types'

describe('visible map sources', () => {
  const scene = {
    revision: 3,
    aerial: [
      [0, 0, 1, 1],
      [1, 0, 2, 1],
      [179.5, 0, -179.5, 1],
    ],
    streets: [[1, 0, 2, 1]],
    buildings: [],
    relief: [[1, 0, 2, 1]],
    example: [0, 0, 1, 1],
    origins: {
      bundled: [0],
      photo: 'Photo',
      terrain: 'Terrain',
      examplePhoto: 'Bundled photo',
      exampleTerrain: 'Bundled terrain',
    },
  } satisfies Coverage
  const photo = { base: 'aerial', raised: true } as const
  it('attributes the optional heights only where the local layer is visible', () => {
    const data: Coverage = {
      ...scene,
      surfaces: [[1.1, 0, 1.5, 1]],
      origins: { ...scene.origins, surface: 'MDSn' },
    }
    const enhanced = { ...photo, lidar: true }
    expect(tourCredits(data, [1.2, 0, 1.8, 1], enhanced)).toBe('Photo · Terrain · MDSn')
    expect(tourCredits(data, [1.2, 0, 1.8, 1], photo)).toBe('Photo · Terrain')
    expect(tourCredits(data, [1.6, 0, 1.8, 1], enhanced)).toBe('Photo · Terrain')
  })
  it('keeps survey dates with the included scene and credits both sides of a boundary', () => {
    expect(tourCredits(scene, [0.2, 0, 0.8, 1], photo, 'Streets')).toBe('Bundled photo · Bundled terrain')
    expect(tourCredits(scene, [1.2, 0, 1.8, 1], photo, 'Streets')).toBe('Streets · Photo · Terrain')
    expect(tourCredits(scene, [0.9, 0, 1.1, 1], photo, 'Streets')).toBe(
      'Streets · Bundled photo · Photo · Bundled terrain · Terrain',
    )
    expect(tourCredits(scene, [0.9, 0, 1.1, 1], { base: 'streets' }, 'Streets')).toBe('Streets')
  })
  it('recognises wrapped sheets, and falls back to full credits with unknown coverage', () => {
    expect(tourCredits(scene, [-179.9, 0, -179.7, 1], photo)).toBe('Photo')
    expect(tourCredits(scene, [180, 0, 181, 1], photo)).toBe('Photo')
    expect(tourCredits(scene, [179, 0, -179, 1], photo)).toBe('Photo')
    expect(tourCredits(scene, [NaN, 0, 2, 1], photo)).toBeUndefined()
    expect(tourCredits(scene, [2, 2, 3, 3], photo)).toBeUndefined()
  })
})

describe('perspective near a mapped building', () => {
  it('leaves the view unchanged in open air, overhead or without a reliable measurement', () => {
    for (const pitch of [72, 83, 85]) {
      expect(referenceDrop(80, pitch, 2)).toBe(80)
      expect(referenceDrop(80, pitch, 2, () => undefined)).toBe(80)
      expect(referenceDrop(80, pitch, 2, () => 200)).toBe(80)
    }
    expect(referenceDrop(35, 0, 2, () => 0.3)).toBe(35)
  })

  it('honours the zoom ceiling without lifting a low eye on tall screens', () => {
    const height = 2
    for (const zoom of [20.4, 24, 24.7, 25.25, 26]) {
      const drop = zoomDrop(height, zoom, 24)
      expect(zoom - Math.log2(drop / height)).toBeCloseTo(Math.min(zoom, 24), 10)
      const surface = 615
      const centre = surface + height - drop
      expect(centre + drop).toBeCloseTo(surface + height, 10)
    }
    expect(zoomDrop(2, undefined, 24)).toBe(2)
    expect(zoomDrop(2, Infinity, 24)).toBe(2)
  })

  it('keeps every corner of the near plane inside the one metre stand-off', () => {
    const tan = Math.tan((CAMERA_FOV * Math.PI) / 360)
    for (const height of [2, 6, 14, 35, 180]) {
      for (const pitch of [68, 72, 83, 85]) {
        for (const aspect of [0.75, 1, 2.2, 3.9]) {
          const drop = referenceDrop(height, pitch, aspect, () => 1)
          const near = (2 * tan * drop) / (50 * Math.cos((pitch * Math.PI) / 180))
          expect(near * Math.hypot(1, tan, aspect * tan)).toBeLessThan(0.801)
          expect(drop).toBeGreaterThan(0)
          expect(drop).toBeLessThanOrEqual(height)
        }
      }
    }
  })
})

const data: Coverage = {
  revision: 1,
  aerial: [
    [0, 0, 1, 1],
    [2, 0, 3, 1],
  ],
  streets: [
    [0, 0, 1, 1],
    [3, 0, 4, 1],
  ],
  buildings: [[0, 0, 1, 1]],
  relief: [[0, 0, 4, 1]],
}
const scene = { at: [0, 0] as [number, number], height: 35, bearing: 0 }

describe('offline map camera', () => {
  it('keeps north up, wraps longitudes and scales the orientation inset in metres', () => {
    const [e, n] = offset([179.9995, 60], [-179.9995, 60.001])
    expect(e).toBeCloseTo(55.598, 2)
    expect(n).toBeCloseTo(111.195, 2)
    expect(offset([0, 0], [0, -0.001])[1]).toBeCloseTo(-111.195, 2)
  })
  it('fails closed until both sides say there is no session', () => {
    const off = { source: 'none', link: { stage: 'off' }, flying: false } as Flight
    expect(offline(true, off, true)).toBe(true)
    expect(offline(false, off, true)).toBe(false)
    expect(offline(true, off, false)).toBe(false)
    expect(offline(true, undefined, true)).toBe(false)
    expect(offline(true, { ...off, flying: true }, true)).toBe(false)
    for (const source of ['neo', 'capture', 'clip', 'elrs', 'mavlink', 'sim'] as const) {
      expect(offline(true, { ...off, source }, true)).toBe(false)
    }
    for (const stage of ['connecting', 'lost', 'error', 'live'] as const) {
      expect(offline(true, { ...off, link: { ...off.link, stage } }, true)).toBe(false)
    }
  })
  it('preserves gaps between sheets, topography alone never pretends to be a photo', () => {
    expect(covers([[175, 0, -175, 5]], [-179, 2])).toBe(true)
    expect(covers([[175, 0, -175, 5]], [10, 2])).toBe(false)
    expect(landscape(data, [1.5, 0.5], true, true)).toBeNull()
    expect(landscape(data, [2.5, 0.5], false, true)).toMatchObject({ base: 'aerial', flyby: 'ground' })
    expect(landscape(data, [0.5, 0.5], false, true)).toMatchObject({ base: 'streets', flyby: 'buildings' })
    expect(landscape(data, [0.5, 0.5], true, false)).toMatchObject({ base: 'aerial', flyby: 'ground' })
    expect(landscape(data, [3.5, 0.5], true, true)).toMatchObject({ base: 'streets', flyby: 'ground' })
  })
  it('selects all three sources at high detail and leaves confirmation to the normal download flow', () => {
    expect(scenery('route')).toMatchObject({
      reach: 'route',
      aerial: true,
      relief: true,
      streets: true,
      detail: 2,
      street_zoom: null,
    })
    expect(scenery('view').reach).toBe('view')
    expect(scenery('view', scene.at).center).toEqual(scene.at)
    expect(scenery('route', scene.at).center).toBeUndefined()
  })
  it('separates the camera from the planned margin, even below ground and across missing cells', () => {
    const chart = { dist: [0, 5, 10, 15], route: [25, 25, 25, 25], ground: [10, 30, null, 25] } as Profile
    expect(clearance(chart, 0)).toBe(15)
    expect(clearance(chart, 2.5)).toBe(5)
    expect(clearance(chart, 5)).toBe(-5)
    expect(clearance(chart, 6)).toBeNull()
    expect(clearance(chart, 10)).toBeNull()
    expect(clearance(chart, 15)).toBe(0)
    expect(clearance(chart, 16)).toBeNull()
    expect(clearance(null, 5)).toBeNull()
    const frame = { ...scene, waiting: false, index: 0, photo: true, metres: 5 }
    expect(cameraPose(frame, -5).height).toBe(6)
    const street = { ...frame, height: 2 }
    expect(cameraPose(street, null).height).toBe(6)
    expect(cameraPose(street, null, true).height).toBe(2)
    expect(cameraPose(street, 25, true).height).toBe(2)
    expect(cameraPose(frame, null).height).toBe(35)
    expect(frame.height).toBe(35)
  })
})
