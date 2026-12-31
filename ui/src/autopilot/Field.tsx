import type { LayerSpecification } from 'maplibre-gl'
import { useEffect, useMemo, useRef, useState } from 'preact/hooks'
import { ask } from '../bridge/client'
import { takeFocus } from '../kit/controls'
import { cx } from '../lib/format'
import { t } from '../lib/t'
import { MapTools, MapView, type Place, useMap } from '../map/MapView'
import { Mark, Pin } from '../map/Pin'
import { around, together } from '../map/route'
import type { Over } from '../map/style'
import { type Stage, stage } from './replay'
import type { Draft, Pass, Plan, Playhead, Review, Scene } from './types'

const PAPER = '#f7f6f2'
const FLARE = '#ff5a2a'
const RED = '#ff6b5e'
const MINT = '#8fe3b0'
const ICE = '#9ccbff'

/** Some lines over the photo, with a dark edge so that they read on any ground. */
function lines(
  name: string,
  list: Place[][],
  color: string,
  { width = 3, dashed = false, opacity = 1, edge = true } = {},
): Over {
  if (!list.length) return {}
  // The base map has layers of its own, «path» among them.
  const id = `pilot-${name}`
  const data = {
    type: 'Feature' as const,
    properties: {},
    geometry: { type: 'MultiLineString' as const, coordinates: list },
  }
  const layout = { 'line-join': 'round', 'line-cap': dashed ? 'butt' : 'round' } as const
  const layer = (suffix: string, paint: object) =>
    ({ id: id + suffix, type: 'line', source: id, layout, paint }) as LayerSpecification
  return {
    sources: { [id]: { type: 'geojson', data } },
    layers: [
      ...(edge
        ? [layer('-edge', { 'line-color': '#000', 'line-width': width + 3, 'line-opacity': 0.5 })]
        : []),
      layer('', {
        'line-color': color,
        'line-width': width,
        'line-opacity': opacity,
        ...(dashed && { 'line-dasharray': [2, 1.6] }),
      }),
    ],
  }
}

/**
 * The passes, as the replay goes by them: a band under those flown and the one
 * under way, dashes for the rest. The state is data, never a layer that comes
 * and goes: the map is not styled again half way through a replay.
 */
function strips(passes: Pass[], stages: Stage[]): Over {
  if (!passes.length) return {}
  const id = 'pilot-passes'
  const features = passes.map((pass, i) => ({
    type: 'Feature' as const,
    properties: { stage: stages[i] },
    geometry: { type: 'LineString' as const, coordinates: pass.line },
  }))
  const layer = (suffix: string, compare: '==' | '!=', paint: object) =>
    ({
      id: id + suffix,
      type: 'line',
      source: id,
      filter: [compare, ['get', 'stage'], 'next'],
      layout: { 'line-join': 'round' },
      paint,
    }) as LayerSpecification
  return {
    sources: { [id]: { type: 'geojson', data: { type: 'FeatureCollection', features } } },
    layers: [
      layer('-edge', '==', { 'line-color': '#000', 'line-width': 5, 'line-opacity': 0.5 }),
      layer('-next', '==', { 'line-color': PAPER, 'line-width': 2, 'line-dasharray': [2, 1.6] }),
      layer('-flown', '!=', {
        'line-color': ['match', ['get', 'stage'], 'done', MINT, ICE],
        'line-width': 11,
        'line-opacity': 0.75,
      }),
    ],
  }
}

const one = (list: Place[] | null | undefined) => (list?.length ? [list] : [])

/** Turns the map so that ahead is up, and keeps what matters in sight. */
function Keep({ scene }: { scene: Scene }) {
  const map = useMap()
  const key = JSON.stringify([scene.extent, Math.round(scene.bearing)])
  const latest = useRef(scene)
  latest.current = scene
  // biome-ignore lint/correctness/useExhaustiveDependencies: a new extent or heading moves the camera.
  useEffect(() => {
    const refit = () => {
      const { extent, bearing } = latest.current
      if (!extent.length) return
      const { clientWidth: w, clientHeight: h } = map.getContainer()
      const edge = Math.round(Math.min(w, h) * 0.12)
      map.fitBounds(around(extent), {
        padding: { top: edge, bottom: edge + 16, left: edge, right: edge + 40 },
        bearing,
        maxZoom: 20.3,
        duration: 0,
      })
    }
    refit()
    map.on('resize', refit)
    return () => void map.off('resize', refit)
  }, [map, key])
  return null
}

/** A handle of the area: a square the pilot drags. */
function Handle({
  at,
  onDrop,
  label,
  round,
}: {
  at: Place
  onDrop: (at: Place) => void
  label?: string
  round?: boolean
}) {
  // A drop that changes nothing must still put the handle back in its place.
  const [drops, setDrops] = useState(0)
  return (
    <Pin
      key={drops}
      at={at}
      front
      onMove={(to) => {
        onDrop(to)
        setDrops((n) => n + 1)
      }}
    >
      <span class="flex size-11 cursor-grab items-center justify-center active:cursor-grabbing">
        <span
          class={cx(
            'flex items-center justify-center bg-paper font-semibold text-ink text-sm tabular-nums',
            label ? 'cut cut-6 size-7' : 'size-4 border-2 border-ink',
            round && 'bg-red!',
          )}
        >
          {label}
        </span>
      </span>
    </Pin>
  )
}

/**
 * The polygon being drawn: taps add vertices, pins move them, and the keyboard
 * or the pad move a cursor over the same grid.
 */
function Drawing({ draw }: { draw: Draft }) {
  const map = useMap()
  const surface = useRef<HTMLDivElement>(null)
  const [focus, setFocus] = useState(false)
  const [held, setHeld] = useState(false)
  const holding = useRef(held)
  holding.current = held
  useEffect(() => {
    map.doubleClickZoom.disable()
    const tap = (event: { lngLat: { lng: number; lat: number }; originalEvent: MouseEvent }) => {
      if (event.originalEvent.target === map.getCanvas())
        ask('pilot.tap', { lon: event.lngLat.lng, lat: event.lngLat.lat })
    }
    map.on('click', tap)
    return () => {
      map.off('click', tap)
      map.doubleClickZoom.enable()
    }
  }, [map])
  useEffect(() => {
    const el = surface.current
    if (!el) return
    // The button that started the drawing is gone: the arrows work at once.
    takeFocus(el)
    const step = (way: string) => {
      const by = { left: [-1, 0], right: [1, 0], up: [0, 1], down: [0, -1] }[way]
      if (by) ask('pilot.cursor', { x: by[0], y: by[1] })
    }
    // With the pad: A takes hold of the grid, A again marks, B lets go.
    const nav = (event: Event) => {
      const way = (event as CustomEvent<string>).detail
      if (way === 'ok') {
        if (holding.current) ask('pilot.add')
        else setHeld(true)
      } else if (!holding.current) return
      else if (way === 'back') setHeld(false)
      else step(way)
      event.preventDefault()
    }
    const key = (event: KeyboardEvent) => {
      const way = { ArrowLeft: 'left', ArrowRight: 'right', ArrowUp: 'up', ArrowDown: 'down' }[event.key]
      if (way) step(way)
      else if (event.key === 'Enter' && !event.repeat) ask('pilot.add')
      else if (event.key === 'Backspace') ask('pilot.undo')
      else return
      event.preventDefault()
    }
    el.addEventListener('nav', nav)
    el.addEventListener('keydown', key)
    return () => {
      el.removeEventListener('nav', nav)
      el.removeEventListener('keydown', key)
    }
  }, [])
  return (
    <>
      <div
        ref={surface}
        // biome-ignore lint/a11y/noNoninteractiveTabindex: it takes arrows, Enter and Backspace.
        tabIndex={0}
        role="application"
        aria-label={t(
          'Cuadrícula de la zona. Flechas para moverte, Intro pone un vértice y Retroceso quita el último',
        )}
        class="pointer-events-none absolute inset-0 focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-flare"
        onFocus={() => setFocus(true)}
        onBlur={() => {
          setFocus(false)
          setHeld(false)
        }}
      >
        <span class="sr-only" aria-live="polite">
          {t('Columna ~, fila ~', draw.at[0], draw.at[1])}
        </span>
        {held && (
          <span class="cut cut-8 -translate-x-1/2 absolute bottom-10 left-1/2 whitespace-nowrap bg-night px-4 py-2 font-medium text-sm">
            {t('Cruceta: mover · A: poner un vértice · B: salir')}
          </span>
        )}
      </div>
      {focus && (
        <Pin at={draw.cursor} front>
          <span class="pointer-events-none block size-6 rotate-45 border-2 border-flare shadow-[0_0_0_1px_#000]" />
        </Pin>
      )}
      {draw.vertices.map((at, i) => (
        <Handle
          // biome-ignore lint/suspicious/noArrayIndexKey: a vertex is its place in the ring
          key={i}
          at={at}
          label={String(i + 1)}
          round={draw.badPoints.includes(i)}
          onDrop={([lon, lat]) => ask('pilot.vertex', { i, lon, lat })}
        />
      ))}
    </>
  )
}

/** The clearing: what is going to be flown, the shape being drawn or what was flown. */
export function Field({
  plan,
  review,
  playhead,
  chart,
}: {
  chart?: import('./types').Pilot['chart']
  plan: Plan | null
  review: Review | null
  playhead: Playhead | null
}) {
  const scene: Scene | null = review ?? plan
  const draw = review ? null : (plan?.draw ?? null)
  const stages = review?.passes.map((pass) => stage(pass, playhead?.at ?? review.length)) ?? []
  // The identity of `over` is what decides whether the map is drawn again.
  const what = JSON.stringify(
    review
      ? [review.path, review.reference, review.passes, stages, review.outline, review.ring]
      : draw
        ? [draw.grid, draw.vertices, draw.strips, draw.badEdges]
        : plan && [plan.path, plan.reference, plan.outline, plan.ring, plan.arrows],
  )
  // biome-ignore lint/correctness/useExhaustiveDependencies: `what` stands for all of them.
  const over = useMemo(() => {
    if (review)
      return together(
        lines('outline', one(review.outline), PAPER, { width: 1.5, opacity: 0.8 }),
        lines('ring', one(review.ring), PAPER, { width: 2, dashed: true }),
        strips(review.passes, stages),
        lines('flown', one(review.path), FLARE),
        lines('reference', one(review.reference), PAPER, { width: 2.5, dashed: true, edge: false }),
      )
    if (draw) {
      const ring = draw.vertices.length > 2 ? [...draw.vertices, draw.vertices[0] as Place] : draw.vertices
      return together(
        lines('grid', draw.grid, PAPER, { width: 1, opacity: 0.22, edge: false }),
        lines('strips', draw.strips, FLARE, { width: 2.5 }),
        lines('outline', ring.length > 1 ? [ring] : [], PAPER, { width: 2 }),
        lines('bad', draw.badEdges, RED, { width: 4 }),
      )
    }
    if (!plan) return undefined
    return together(
      lines('outline', one(plan.outline), PAPER, { width: 1.5, opacity: 0.8 }),
      lines('ring', one(plan.ring), PAPER, { width: 2, dashed: true }),
      lines('path', one(plan.path), FLARE),
      lines('arrows', plan.arrows, PAPER),
      lines('reference', one(plan.reference), PAPER, { width: 2.5, dashed: true, edge: false }),
    )
  }, [what])
  if (!scene) return null
  const start = review ? review.path[0] : plan?.start
  const heading = (review ? playhead?.heading : plan?.heading) ?? scene.bearing
  const point = review ? playhead?.reference : plan?.centre
  return (
    <MapView
      key={chart?.src ?? 'woods'}
      label={chart?.name ?? t('El Encinar, el campo del simulador')}
      look={{ base: 'aerial', chart }}
      over={over}
      start={{ center: scene.extent[0] ?? [0, 0], zoom: 19, bearing: scene.bearing }}
    >
      <Keep scene={scene} />
      {!draw && start && <Mark kind="drone" at={playhead?.drone ?? start} turn={heading} />}
      {point && (
        <Pin at={point}>
          <span class="pointer-events-none block size-3.5 rounded-full border-2 border-ink bg-paper" />
        </Pin>
      )}
      {review && playhead?.visitor && <Mark kind="pilot" at={playhead.visitor} />}
      {!review && plan?.mark && (
        <Pin at={plan.mark}>
          <span class="pointer-events-none relative flex">
            <span class="block size-3.5 rotate-45 border-2 border-paper shadow-[0_0_0_1px_#000]" />
            <span class="on-video -translate-y-1/2 absolute top-1/2 left-full whitespace-nowrap pl-3 font-semibold text-sm">
              {t('~ m al norte', 4)}
            </span>
          </span>
        </Pin>
      )}
      {!review &&
        !draw &&
        plan?.area?.handles.map((handle) => (
          <Handle
            key={handle.edge}
            at={handle.at}
            onDrop={([lon, lat]) => ask('pilot.handle', { edge: handle.edge, lon, lat })}
          />
        ))}
      {draw && <Drawing draw={draw} />}
      <MapTools />
    </MapView>
  )
}
