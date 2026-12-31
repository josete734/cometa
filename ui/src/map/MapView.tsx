import * as maplibre from 'maplibre-gl'
import workerUrl from 'maplibre-gl/dist/maplibre-gl-worker.mjs?url'
import { type ComponentChildren, createContext } from 'preact'
import { useContext, useEffect, useMemo, useRef, useState } from 'preact/hooks'
import { slice, useSlice } from '../bridge/client'
import { Button } from '../kit/controls'
import { Icon } from '../kit/Icon'
import { Empty } from '../kit/layout'
import { cx } from '../lib/format'
import { lang, t } from '../lib/t'
import { registerFacades } from './facades'
import { scaleBar } from './scale'
import { credits, freshData, type Look, mapStyle, type Over } from './style'

maplibre.setWorkerUrl(workerUrl)

/** Longitude and latitude, as MapLibre and GeoJSON write them. */
export type Place = [number, number]

/** The most the camera leans, in degrees. */
const LEAN = 75

const Here = createContext<maplibre.Map | null>(null)
/** The map something is drawn on. Only inside a `MapView`. */
export const useMap = () => useContext(Here) as maplibre.Map

/** What `read` finds on the map, looked up again after each of these events. */
export function useMapValue<T>(events: (keyof maplibre.MapEventType)[], read: (map: maplibre.Map) => T): T {
  const map = useMap()
  const [value, setValue] = useState(() => read(map))
  const look = useRef(read)
  look.current = read
  const names = events.join()
  useEffect(() => {
    const again = () => setValue(() => look.current(map))
    const all = names.split(',') as (keyof maplibre.MapEventType)[]
    for (const name of all) map.on(name, again)
    again()
    return () => {
      for (const name of all) map.off(name, again)
    }
  }, [map, names])
  return value
}

/**
 * A map of what is on this computer. It never asks the network for anything.
 * The page says how it wants the ground (`look`) and what goes on it (`over`,
 * which should keep its identity while it does not change). The children are
 * drawn over the map and can reach it with `useMap`.
 */
export function MapView({
  label,
  look,
  over,
  start,
  onUnavailable,
  smooth = false,
  children,
  class: cls,
}: {
  label: string
  look: Look
  over?: Over
  /** A moving viewer can stop its clock and offer a fresh WebGL context. */
  onUnavailable?: () => void
  /** Smooth edges on the 3D tour when the renderer has the budget for it. */
  smooth?: boolean
  /** Where the camera starts. Later moves go through `useMap`. */
  start:
    | { bounds: [Place, Place]; padding?: { top: number; bottom: number; left: number; right: number } }
    | { center: Place; zoom: number; bearing?: number; pitch?: number }
  children?: ComponentChildren
  class?: string
}) {
  const has = useSlice('basemap')
  const box = useRef<HTMLDivElement>(null)
  const [map, setMap] = useState<maplibre.Map | null>(null)
  const [broken, setBroken] = useState(false)
  const { base, relief, raised, flyby, overhead, lidar, chart } = look
  const names = lang.value
  // biome-ignore lint/correctness/useExhaustiveDependencies: a new language renames the places.
  const style = useMemo(
    () => has && mapStyle(has, { base, relief, raised, flyby, overhead, lidar, chart }, names, over),
    [has, base, relief, raised, flyby, overhead, lidar, chart, names, over],
  )
  const latest = useRef({ style, start, label, onUnavailable })
  latest.current = { style, start, label, onUnavailable }
  const drawn = useRef(style)
  const ready = !!style
  const touring = !!flyby
  useEffect(() => {
    const { style, start, label } = latest.current
    if (!ready || !style || !box.current) return
    let made: maplibre.Map
    try {
      made = new maplibre.Map({
        container: box.current,
        style,
        ...start,
        ...('bounds' in start && { fitBoundsOptions: { padding: start.padding ?? 56, maxZoom: 17 } }),
        minZoom: 1.5,
        maxZoom: touring ? 24 : 21,
        maxPitch: touring ? 85 : LEAN,
        interactive: !touring,
        canvasContextAttributes: { antialias: touring && smooth },
        renderWorldCopies: false,
        attributionControl: false,
        fadeDuration: 120,
        reduceMotion: slice('view').value.still || undefined,
        locale: { 'Map.Title': label },
      })
      if (touring) registerFacades(made)
    } catch (error) {
      console.error('map', error)
      if (latest.current.onUnavailable) latest.current.onUnavailable()
      else setBroken(true)
      return
    }
    // Restoring just the style can leave gaps in the imagery and omit
    // custom layers. The tour can rebuild the whole view at its last pose.
    const lost = () => latest.current.onUnavailable?.()
    if (touring) made.on('webglcontextlost', lost)
    drawn.current = style
    // A square without data is normal: most of the world is not on this computer.
    made.on(
      'error',
      ({ error }) => (error as { status?: number }).status !== 404 && console.warn(error.message),
    )
    const turn = () => box.current?.parentElement?.style.setProperty('--bearing', `${made.getBearing()}`)
    made.on('rotate', turn)
    turn()
    made.once('style.load', () => setMap(made))
    // For the pictures of `scripts/`: nothing is left to load or to draw.
    made.once('idle', () => box.current?.setAttribute('data-idle', ''))
    return () => {
      if (touring) made.off('webglcontextlost', lost)
      setMap(null)
      made.remove()
    }
  }, [ready, touring, smooth])
  useEffect(() => {
    if (!map || !style || drawn.current === style) return
    const fresh = drawn.current && freshData(drawn.current, style)
    drawn.current = style
    // On every `setStyle`, MapLibre reloads the sources that came from an address, like the world.
    if (fresh) for (const { id, data } of fresh) map.getSource<maplibre.GeoJSONSource>(id)?.setData(data)
    else map.setStyle(style, { diff: true })
  }, [map, style])
  // A flat map is seen from above; heights, from the side.
  useEffect(() => {
    if (!map || flyby) return
    if (raised) {
      map.setMaxPitch(LEAN)
      if (!map.getPitch()) map.easeTo({ pitch: 60 })
      return
    }
    const flat = () => void map.setMaxPitch(0)
    map.once('moveend', flat)
    map.easeTo({ pitch: 0 })
    return () => void map.off('moveend', flat)
  }, [map, raised, flyby])
  if (broken)
    return (
      <Empty icon="map" title={t('No se puede dibujar el mapa')}>
        {t('El sistema no deja usar la tarjeta gráfica. Reinicia Cometa o actualiza sus controladores.')}
      </Empty>
    )
  return (
    <div class={cx('relative isolate h-full w-full overflow-hidden bg-night', cls)}>
      {/* The markers stay under the controls. */}
      <div ref={box} class="absolute inset-0 isolate" />
      {map && has && (
        <Here.Provider value={map}>
          {!flyby && <Grab />}
          {children}
          {!flyby && <Legend credit={credits(has, look)} />}
        </Here.Provider>
      )}
    </div>
  )
}

/** With the gamepad: A takes hold of the map, the cross moves it and B lets go. */
function Grab() {
  const map = useMap()
  const [held, setHeld] = useState(false)
  const holding = useRef(held)
  holding.current = held
  useEffect(() => {
    const canvas = map.getCanvas()
    const onNav = (event: Event) => {
      const way = (event as CustomEvent<string>).detail
      if (way === 'ok') setHeld(!holding.current)
      else if (!holding.current) return
      else if (way === 'back') setHeld(false)
      else {
        const by = { left: [-120, 0], right: [120, 0], up: [0, -120], down: [0, 120] }[way]
        map.panBy(by as [number, number], { duration: 180 })
      }
      event.preventDefault()
    }
    const letGo = () => setHeld(false)
    canvas.addEventListener('nav', onNav)
    canvas.addEventListener('blur', letGo)
    return () => {
      canvas.removeEventListener('nav', onNav)
      canvas.removeEventListener('blur', letGo)
    }
  }, [map])
  return (
    <p
      role="status"
      class={cx(
        'cut cut-8 -translate-x-1/2 pointer-events-none absolute bottom-10 left-1/2 bg-night px-4 py-2 font-medium text-sm',
        !held && 'sr-only',
      )}
    >
      {held && t('Cruceta: mover el mapa · B: soltarlo')}
    </p>
  )
}

function Legend({ credit }: { credit: string }) {
  const { metres, width, leaning } = useMapValue(['move', 'resize'], (map) => {
    const across = (40_075_016.7 * Math.cos((map.getCenter().lat * Math.PI) / 180)) / 512
    return { ...scaleBar(across / 2 ** map.getZoom(), 110), leaning: map.getPitch() > 20 }
  })
  return (
    <div class="pointer-events-none absolute inset-x-0 bottom-[var(--legend,0px)] flex items-end justify-between gap-4 text-xs">
      {/* From the side, a metre is not the same length near and far. */}
      <span
        class={cx(
          'on-video mb-3 ml-3 [display:var(--scale,block)] border-paper border-b-2 pb-0.5 font-medium',
          leaning && 'invisible',
        )}
        style={{ width: `${width}px` }}
      >
        {metres < 1000 ? `${metres} m` : `${metres / 1000} km`}
      </span>
      {credit && (
        <span class="ml-auto max-w-3/4 text-balance bg-night/70 px-2 py-1 text-right text-paper-2 [display:var(--credit,block)]">
          {credit}
        </span>
      )}
    </div>
  )
}

/** Closer, further and north up. */
export function MapTools({ children, class: cls }: { children?: ComponentChildren; class?: string }) {
  const map = useMap()
  const bearing = useMapValue(['rotate'], (map) => map.getBearing())
  return (
    <div
      class={cx(
        'pointer-events-none absolute flex flex-col gap-2 *:pointer-events-auto',
        // On a short map, a second column to the left, clear of the credit.
        cls ?? 'top-4 right-4 bottom-14 flex-wrap-reverse content-start',
      )}
    >
      {children}
      <div class="flex gap-2 [flex-direction:inherit]">
        <Button icon="plus" label={t('Acercar')} onClick={() => map.zoomIn()} />
        <Button icon="minus" label={t('Alejar')} onClick={() => map.zoomOut()} />
      </div>
      {Math.abs(bearing) > 0.5 && (
        <Button label={t('Norte arriba')} onClick={() => map.easeTo({ bearing: 0 })}>
          <span class="flex" style={{ transform: `rotate(${-bearing}deg)` }}>
            <Icon name="navigation-2" />
          </span>
        </Button>
      )}
    </div>
  )
}
