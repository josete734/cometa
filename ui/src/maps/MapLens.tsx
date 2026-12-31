import type { MapSourceDataEvent } from 'maplibre-gl'
import { useLayoutEffect, useMemo, useRef } from 'preact/hooks'
import { Icon } from '../kit/Icon'
import { figure, meters } from '../lib/format'
import { t } from '../lib/t'
import { useMap } from '../map/MapView'
import type { Look } from '../map/style'
import type { Volumes } from './Footprints'
import type { BlockHit } from './flyby-blocks'
import {
  CAMERA_FOV,
  type CameraPose,
  type Coverage,
  referenceDrop,
  tourCredits,
  zoomDrop,
} from './flyby-camera'

/** Keep the camera above the surface under its lens. MapLibre solves the
 * projection using the previous target elevation, so offset the solved plane
 * to the ground directly under this pose. Re-evaluate when DEM tiles arrive. */
interface LensProps {
  eye: CameraPose
  pitch: number
  roll: number
  local: Volumes | null
}

export function Lens({ eye, pitch, roll, local }: LensProps) {
  const map = useMap()
  const pose = useRef({ eye, pitch, roll, local })
  pose.current = { eye, pitch, roll, local }
  const place = useMemo(() => {
    let last = ''
    return () => {
      const { eye, pitch, roll, local } = pose.current
      const { at, bearing, height } = eye
      const surface = map.getTerrain() ? (map.queryTerrainElevation(at) ?? 0) : 0
      const canvas = map.getCanvas()
      const drop = referenceDrop(
        height,
        pitch,
        canvas.clientWidth / Math.max(1, canvas.clientHeight),
        local ? (radius) => local.index.nearest(eye, radius, local.ground)?.distance : undefined,
      )
      const key = [
        at[0],
        at[1],
        bearing,
        height,
        pitch,
        roll,
        surface,
        drop,
        canvas.width,
        canvas.height,
      ].join('/')
      if (key === last) return
      last = key
      const plane = map.getCenterElevation()
      const aim = (by: number) =>
        map.calculateCameraOptionsFromCameraLngLatAltRotation(at, plane + by, bearing, pitch, roll)
      const initial = aim(drop)
      const target = zoomDrop(drop, initial.zoom, map.getMaxZoom())
      const view = target === drop ? initial : aim(target)
      map.jumpTo({ ...view, elevation: surface + height - target })
    }
  }, [map])
  useLayoutEffect(() => {
    map.setCenterClampedToGround(false)
    map.setVerticalFieldOfView(CAMERA_FOV)
    let pending = false
    let disposed = false
    const terrain = (event: MapSourceDataEvent) => {
      // MapLibre queues its render before emitting sourcedata. Apply the new
      // elevation before that frame can cull imagery from below the terrain.
      if (event.sourceId !== 'ground' || pending) return
      pending = true
      queueMicrotask(() => {
        pending = false
        if (!disposed) place()
      })
    }
    map.on('sourcedata', terrain)
    map.on('idle', place)
    map.on('resize', place)
    return () => {
      disposed = true
      map.off('sourcedata', terrain)
      map.off('idle', place)
      map.off('resize', place)
    }
  }, [map, place])
  useLayoutEffect(place)
  return null
}

export function Attribution({
  coverage,
  look,
  street,
  publish,
}: {
  coverage: Coverage
  look: Look
  street?: string
  publish: (line?: string) => void
}) {
  const map = useMap()
  const { base, raised, lidar } = look
  useLayoutEffect(() => {
    const moved = () => {
      const bounds = map.getBounds()
      const view: [number, number, number, number] = [
        bounds.getWest(),
        bounds.getSouth(),
        bounds.getEast(),
        bounds.getNorth(),
      ]
      publish(tourCredits(coverage, view, { base, raised, lidar }, street))
    }
    moved()
    map.on('moveend', moved)
    return () => void map.off('moveend', moved)
  }, [map, coverage, base, raised, lidar, street, publish])
  return null
}

export function Readout({
  look,
  eye,
  hasRelief,
  noProfile,
  onPath,
  speed,
  hit,
  reading,
  limited,
}: {
  look: Look
  eye: CameraPose
  hasRelief: boolean
  noProfile: boolean
  onPath: boolean
  speed?: number
  hit: BlockHit | null
  reading: boolean
  limited: boolean
}) {
  return (
    <div class="pointer-events-none absolute inset-x-3 top-3 flex items-start justify-between gap-3">
      <div class="cut cut-8 flex shrink-0 items-center gap-3 bg-night/85 px-3 py-2 font-medium tabular-nums">
        <span class="text-ice" style={{ transform: `rotate(${eye.bearing}deg)` }}>
          <Icon name="arrow-up" size={18} />
        </span>
        {String((Math.round(eye.bearing) + 360) % 360).padStart(3, '0')}°
        <span class="border-line-2 border-l pl-3">
          {t('Cámara')} {meters(eye.height)}
        </span>
        {speed != null && <span class="border-line-2 border-l pl-3">{figure(speed, 1)} m/s</span>}
      </div>
      <p class="cut cut-8 max-w-80 bg-night/85 px-3 py-2 text-right text-sm text-paper-2">
        {hit && (
          <strong role="status" class="block text-amber">
            {onPath || hit.fraction !== 1
              ? t('Contacto con un edificio del mapa')
              : t('Frenada ante un edificio del mapa')}{' '}
            · {hit.estimated ? t('Altura estimada') : t('Altura')} {meters(hit.height)}
          </strong>
        )}
        {[
          hit && onPath && t('Salta el tramo u oculta los edificios para continuar.'),
          noProfile && look.raised && t('Sin perfil. La cámara sigue el relieve.'),
          look.flyby === 'buildings' && !hit && t('Edificios aproximados'),
          reading ? t('Leyendo los mapas…') : limited && t('Vista parcial'),
          !hasRelief && t('Sin relieve descargado'),
          hasRelief && !look.raised && t('Terreno plano'),
          t('Vista orientativa sin detección de obstáculos'),
        ]
          .filter(Boolean)
          .join(' · ')}
      </p>
    </div>
  )
}
