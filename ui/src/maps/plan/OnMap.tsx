import { useEffect, useRef } from 'preact/hooks'
import { ask } from '../../bridge/client'
import { Button } from '../../kit/controls'
import { cx, figure } from '../../lib/format'
import { t } from '../../lib/t'
import { useMap, useMapValue } from '../../map/MapView'
import { Pin } from '../../map/Pin'
import { around } from '../../map/route'
import { Flyby } from '../Flyby'
import { goTo } from '../mode'
import { Dialogs } from './Dialogs'
import { area, center, hover, profile, route, usePlanData, view } from './state'
import { taps } from './tap'
import type { Plan, Route } from './types'

/** More numbered pins than this on screen cover the route: only dots remain. */
const PINS = 80
/** The plan whose route the camera has already looked at. */
let framed = ''

export default function OnMap() {
  const plan = usePlanData()
  const map = useMap()
  const grid = view.value === 'grid'
  useTaps(grid)
  useEffect(() => {
    const look = () => {
      const { lng, lat } = map.getCenter()
      center.value = [lng, lat]
      const { clientWidth: w, clientHeight: h } = map.getContainer()
      // The middle half of what is seen, also when the map is turned or tilted.
      area.value = [
        [0.25, 0.25],
        [0.75, 0.25],
        [0.75, 0.75],
        [0.25, 0.75],
      ].map(([x = 0, y = 0]) => {
        const at = map.unproject([w * x, h * y])
        return [at.lng, at.lat]
      })
    }
    look()
    map.on('move', look)
    map.on('resize', look)
    return () => {
      map.off('move', look)
      map.off('resize', look)
      center.value = null
      area.value = null
      hover.value = null
    }
  }, [map])
  const { rev, points } = route.value
  // A plan that is opened or imported somewhere else is brought into view.
  // biome-ignore lint/correctness/useExhaustiveDependencies: once per plan, when its points arrive.
  useEffect(() => {
    if (!plan || rev !== plan.rev || plan.id === framed) return
    framed = plan.id
    const seen = map.getBounds()
    if (points.some(([lon, lat]) => !seen.contains([lon, lat]))) goTo({ bounds: around(places()) })
  }, [map, plan?.id, plan?.rev, rev])
  const places = () => points.map(([lon, lat]): [number, number] => [lon, lat])
  return (
    <>
      {plan && <Pins plan={plan} />}
      {hover.value && (
        <Pin at={hover.value} front>
          <span class="pointer-events-none block size-3.5 rotate-45 border-2 border-night bg-paper" />
        </Pin>
      )}
      {grid ? (
        <div class="pointer-events-none absolute inset-1/4 border-2 border-paper border-dashed">
          <span class="cut cut-8 absolute top-2 left-2 bg-night px-3 py-1 font-medium text-sm">
            {t('Zona que se va a cubrir')}
          </span>
        </div>
      ) : (
        <div class="absolute top-4 left-4 flex flex-col items-start gap-2">
          <Button
            icon="map-pin"
            label={t('Poner un punto en el centro del mapa')}
            onClick={() => {
              const at = center.value
              if (at) ask('plan.add', { lon: at[0], lat: at[1] })
            }}
          />
          <Button
            icon="scan"
            label={t('Ver toda la ruta')}
            disabled={!points.length}
            onClick={() => goTo({ bounds: around(places()) })}
          />
          {plan && <Flyby plan={plan} />}
        </div>
      )}
      {plan && <Dialogs plan={plan} />}
    </>
  )
}

/** A tap lays a point; a tap on a dot opens it. */
function useTaps(off: boolean) {
  const map = useMap()
  const blocked = useRef(off)
  blocked.current = off
  useEffect(() => {
    const canvas = map.getCanvas()
    const box = map.getCanvasContainer()
    const contact = taps()
    canvas.style.cursor = 'crosshair'
    // A second tap would zoom and would already have left a point behind.
    map.doubleClickZoom.disable()
    const down = (e: PointerEvent) => contact.down(e, e.target === canvas)
    const move = (e: PointerEvent) => contact.move(e)
    const cancel = (e: PointerEvent) => contact.cancel(e)
    const wheel = () => contact.wheel()
    const up = (e: PointerEvent) => {
      if (!contact.up(e) || blocked.current) return
      const rect = canvas.getBoundingClientRect()
      const [x, y] = [e.clientX - rect.left, e.clientY - rect.top]
      const [dot] = map.getLayer('plan-dots')
        ? map.queryRenderedFeatures(
            [
              [x - 14, y - 14],
              [x + 14, y + 14],
            ],
            { layers: ['plan-dots'] },
          )
        : []
      if (dot) ask('plan.select', { index: dot.properties.i })
      else {
        const { lng, lat } = map.unproject([x, y])
        ask('plan.add', { lon: lng, lat })
      }
    }
    // Enter with the map focused, for the keyboard.
    const key = (e: KeyboardEvent) => {
      if (e.key !== 'Enter' || e.repeat || blocked.current) return
      const { lng, lat } = map.getCenter()
      ask('plan.add', { lon: lng, lat })
    }
    box.addEventListener('pointerdown', down)
    box.addEventListener('wheel', wheel, { passive: true })
    addEventListener('pointermove', move)
    addEventListener('pointerup', up)
    addEventListener('pointercancel', cancel)
    canvas.addEventListener('keydown', key)
    return () => {
      canvas.style.cursor = ''
      map.doubleClickZoom.enable()
      box.removeEventListener('pointerdown', down)
      box.removeEventListener('wheel', wheel)
      removeEventListener('pointermove', move)
      removeEventListener('pointerup', up)
      removeEventListener('pointercancel', cancel)
      canvas.removeEventListener('keydown', key)
    }
  }, [map])
}

function Pins({ plan }: { plan: Plan }) {
  const seen = useMapValue(['moveend', 'resize'], (map) => map.getBounds())
  const { points } = route.value
  const low = new Set(plan.count ? profile.value?.lowPoints : [])
  const open = plan.selected?.index
  const inside = points.flatMap(([lon, lat], i) => (seen.contains([lon, lat]) ? [i] : []))
  const shown = inside.length > PINS ? [] : inside
  if (open != null && open < points.length && !shown.includes(open)) shown.push(open)
  return (
    <>
      {shown.map((i) => {
        const [lon, lat] = points[i] as Route[number]
        const here = i === open
        return (
          <Pin
            key={i}
            at={[lon, lat]}
            front={here}
            onMove={([lon, lat]) => ask('plan.move', { index: i, lon, lat })}
          >
            <button
              type="button"
              aria-label={t('Punto ~', figure(i + 1))}
              aria-current={here}
              class="flex size-11 cursor-grab items-center justify-center"
              onClick={() => ask('plan.select', { index: i })}
            >
              <span
                class={cx(
                  'cut cut-6 flex h-7 min-w-7 items-center justify-center px-1.5 font-semibold text-sm tabular-nums',
                  here ? 'bg-paper text-ink' : 'edge bg-night',
                )}
                style={{ '--edge': low.has(i) ? 'var(--color-amber)' : 'var(--color-flare)' }}
              >
                {i + 1}
              </span>
            </button>
          </Pin>
        )
      })}
    </>
  )
}
