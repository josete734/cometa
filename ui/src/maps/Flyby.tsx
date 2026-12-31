import type { Signal } from '@preact/signals'
import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'preact/hooks'
import { ask, call, leaving, linked, slice, useSlice } from '../bridge/client'
import { Button } from '../kit/controls'
import { Icon } from '../kit/Icon'
import { useLayer, useModal } from '../kit/overlay'
import { clamp, cx, meters } from '../lib/format'
import { t } from '../lib/t'
import { MapView, type Place, useMap } from '../map/MapView'
import { route as draw } from '../map/route'
import { credits } from '../map/style'
import { Manual } from './CameraManual'
import { CameraMoves, type Take } from './CameraMoves'
import { Playback } from './CameraPlayback'
import { Canopy } from './Canopy'
import { FlybyInset } from './FlybyInset'
import { Footprints, type Volumes } from './Footprints'
import type { BlockHit } from './flyby-blocks'
import {
  type CameraPose,
  type Coverage,
  cameraPose,
  clearance,
  covers,
  type Direction,
  landscape,
  offline,
  scenery,
} from './flyby-camera'
import { drift, type Motion, moving, type Pads, resting } from './flyby-motion'
import { type FlybyPath, gaps, makePath, tracePath } from './flyby-path'
import { type Pattern, pattern } from './flyby-pattern'
import { approach, begin, course } from './flyby-practice'
import { Attribution, Lens, Readout } from './MapLens'
import { mode } from './mode'
import { PracticeGate } from './PracticeGate'
import { profile, route } from './plan/state'
import type { Plan, Profile, Route } from './plan/types'
import { type Practice, PracticeBar, PracticePanel, pause, restart } from './RoutePractice'
import { urbanTouch } from './UrbanControls'
import { UrbanFooter, UrbanHeader, UrbanHud, UrbanNotice, UrbanReady, useUrban } from './UrbanFlight'
import { urbanPitch } from './urban-scene'

type Trip = {
  start: CameraPose
  coverage: Coverage
  path?: FlybyPath
  line?: Place[]
  points?: Route
  rev?: number
}

type Stop = () => void

/** Offer an independent local viewer, not a second way to send a mission.
 * It reads one snapshot of the route. Closing it leaves the planner intact. */
export function Flyby({
  plan,
  mark,
  shortcut,
}: {
  plan?: Plan
  mark?: Place
  shortcut?: Signal<((at: Place) => void) | null>
}) {
  const map = useMap()
  const library = useSlice('maps')
  const flight = useSlice('flight')
  const base = useSlice('basemap')
  const [trip, setTrip] = useState<Trip>()
  const [opening, wait] = useState(false)
  const [failed, fail] = useState(false)
  const allowed = offline(linked.value && !leaving.value, flight, library?.canRehearse)
  const ok =
    allowed &&
    !!base &&
    (!plan ||
      (!plan.ask && !plan.review && plan.count >= 2 && plan.distance > 0 && route.value.rev === plan.rev))
  const current = ok && trip?.rev === plan?.rev && trip?.coverage.revision === base?.revision
  const field = library?.places.find((p) => p.id === 'encinar')?.at
  useEffect(() => {
    if (trip && !current) setTrip(undefined)
  }, [trip, current])
  const open = async (at?: Place) => {
    if (!ok || opening || trip) return
    const { lng, lat } = map.getCenter()
    const bearing = map.getBearing()
    const points = plan ? route.value.points : undefined
    fail(false)
    wait(true)
    try {
      const coverage = await call<Coverage | null>('maps.flyby')
      if (!coverage || coverage.revision !== base?.revision) return fail(true)
      if (points && plan) {
        const path = makePath(points, plan.speed)
        if (!path) return fail(true)
        setTrip({
          start: path.sample(0),
          coverage,
          path,
          rev: plan.rev,
          points: points.map((point) => [...point]),
          line: points.map(([x, y]) => [x, y]),
        })
      } else {
        setTrip({ start: { at: at ?? [lng, lat], height: 35, bearing }, coverage })
      }
    } catch {
      fail(true)
    } finally {
      wait(false)
    }
  }
  // The saved-area list and the map are siblings. Share only this action
  // while the viewer is available, never a request to execute on a later visit.
  const launch = useRef(open)
  launch.current = open
  useLayoutEffect(() => {
    if (!shortcut || !ok) return
    shortcut.value = (at) => void launch.current(at)
    return () => {
      shortcut.value = null
    }
  }, [shortcut, ok])
  if (!ok) return null
  const chart =
    plan &&
    (plan.terrain === 'checked' || plan.terrain === 'partial') &&
    profile.value?.rev === plan.surveyRev
      ? profile.value
      : null
  return (
    <>
      <Button
        data-flyby={plan ? 'plan' : 'free'}
        icon="drone"
        busy={opening}
        class="self-start"
        onClick={() => open(mark)}
      >
        {plan ? t('Ensayar ruta') : t('Sobrevolar')}
      </Button>
      {failed && (
        <span role="alert" class="max-w-42 bg-night p-2 text-sm text-amber">
          {t('No se pudo abrir la vista 3D')}
        </span>
      )}
      {trip && current && (
        <Tour
          key={trip.start.at.join('/')}
          trip={trip}
          example={
            !plan && field && covers(trip.coverage.aerial, field)
              ? () => setTrip({ ...trip, start: { ...trip.start, at: field } })
              : undefined
          }
          chart={chart}
          margin={plan?.margin ?? 0}
          busy={!!library?.busy}
          close={() => setTrip(undefined)}
        />
      )}
    </>
  )
}

function Tour({
  trip,
  example,
  chart,
  margin,
  busy,
  close,
}: {
  trip: Trip
  example?: Stop
  chart: Profile | null
  margin: number
  busy: boolean
  close: Stop
}) {
  const ref = useModal()
  const { start, coverage } = trip
  const [shot, setShot] = useState<Take>()
  const [practice, setPractice] = useState<Practice>()
  const panel = practice && practice.phase !== 'active'
  const [layout, setLayout] = useState<1 | 2>()
  const [precise, setPrecise] = useState(false)
  const [outside, setOutside] = useState(false)
  const preview = trip.path ?? shot?.path
  const path = practice ? undefined : preview
  const line = trip.line ?? shot?.line
  const base = useSlice('basemap')
  const [pose, setPose] = useState(() => resting(start))
  const current = useRef<Motion>(pose)
  const still = slice('view').value.still
  const [seconds, seek] = useState(0)
  const [playing, play] = useState(false)
  const [unavailable, setUnavailable] = useState(false)
  const [smooth, setSmooth] = useState(!coverage.saver)
  const [pitch, tilt] = useState(72)
  const [photo, showPhoto] = useState(true)
  const [blocks, showBlocks] = useState(true)
  const [lidar, setLidar] = useState(!!coverage.surfaces?.length)
  const [leaves, showLeaves] = useState(!coverage.saver && !trip.path)
  const [notice, setNotice] = useState<string>()
  const [relief, showRelief] = useState(!coverage.saver)
  const [edge, setEdge] = useState(false)
  const [shapes, publish] = useState<Volumes | null>(null)
  const { city, open: openCity } = useUrban(coverage, shapes)
  const padsVisible = city?.view.stage === 'active' && urbanTouch.value
  const [wall, setWall] = useState<BlockHit | null>(null)
  const clearWall = useCallback(() => setWall(null), [])
  const frame = path?.sample(seconds)
  const above = frame ? clearance(chart, frame.metres) : null
  const eye = city?.view.eye ?? (frame ? cameraPose(frame, above, !!shot) : pose)
  const hasRelief = covers(coverage.relief, eye.at)
  const inExample = !hasRelief && coverage.example && covers([coverage.example], eye.at)
  const ground = hasRelief || !!inExample
  const layers = landscape(coverage, eye.at, photo, !!city || blocks)
  const look = layers && {
    ...layers,
    raised: city?.run.raised ?? (relief && ground),
    overhead: !city && pitch === 0,
    lidar,
  }
  const wooded =
    look?.base === 'aerial' &&
    !look.overhead &&
    typeof globalThis.createImageBitmap === 'function' &&
    covers(coverage.canopy ?? [], eye.at)
  const volumes = look?.flyby === 'buildings' ? shapes : null
  const reading = look?.flyby === 'buildings' && (!volumes || volumes.pending)
  const inside = volumes?.index.at(eye, volumes.ground)
  const enclosed = !!inside
  const contact = volumes && (inside ?? wall)
  const present = !!look
  const low = above != null && above < margin
  const track = useMemo(() => line && draw('flyby-line', line), [line])
  const missing = useMemo(
    () => (preview ? gaps(preview, [...coverage.aerial, ...coverage.streets]) : []),
    [preview, coverage],
  )
  const exercise = useMemo(() => {
    if (missing.length) return null
    if (shot) return shot.practice
    return trip.points && trip.path ? course(trip.points, trip.path, chart) : null
  }, [trip, shot, chart, missing])
  const gate = practice?.course.gates[practice.run.next]
  const status = gate && approach(pose, gate)
  const blocked = !!(reading || !present || contact || edge)
  const reset = (here: CameraPose) => {
    clearWall()
    setEdge(false)
    current.current = resting(here)
    setPose(current.current)
    tilt(preview ? 83 : 72)
  }
  const prepare = () => {
    // Completing a download replaces the map revision and closes the viewer.
    if (!exercise || busy) return
    play(false)
    reset(exercise.start)
    setPractice({ course: exercise, run: begin(), pitch, origin: pose, phase: 'brief' })
  }
  const leave = () => {
    if (!practice) return
    // The free camera is the centre of subsequent orbits and sweeps.
    // Returning from practice must preserve it as well as the playhead.
    reset(practice.origin)
    tilt(practice.pitch)
    setPractice(undefined)
  }
  const interrupt = () => {
    play(false)
    city?.leave()
    if (practice) setPractice(pause(practice))
    current.current = resting(current.current)
    setPose(current.current)
    publish(null)
    setSmooth(false)
    setUnavailable(true)
  }
  useLayer(
    city?.back ?? (unavailable || !practice ? close : panel ? leave : () => setPractice(pause(practice))),
  )
  const first = useMemo(() => ({ center: start.at, zoom: 16, bearing: start.bearing }), [start])
  const change = (kind?: Pattern, radius = shot?.radius ?? 40, reverse = shot?.reverse ?? false) => {
    play(false)
    if (kind) {
      const { at, bearing, height } = pose
      const move = pattern(kind, at, bearing, height, radius, reverse)
      if (!move) return setOutside(true)
      setShot({ kind, radius, reverse, ...move })
      tilt(move.pitch)
    } else {
      setShot(undefined)
      tilt(72)
    }
    seek(0)
    clearWall()
    setOutside(false)
    setEdge(false)
  }
  const request = () => {
    close()
    ask('maps.choose', { choice: scenery(trip.path ? 'route' : 'view', shot ? pose.at : eye.at) })
    mode.value = 'download'
  }
  useLayoutEffect(() => {
    if (!present || enclosed) play(false)
  }, [present, enclosed])
  const crossing = (from: number, to: number) => {
    if (reading) return { at: from, hit: null }
    if (!volumes || !path || from >= to) return { at: to, hit: null }
    const lens = (time: number) => {
      const frame = path.sample(time)
      return cameraPose(frame, clearance(chart, frame.metres), !!shot)
    }
    // Only the moving camera pauses. Seeking never edits or rechecks the plan.
    const result = tracePath(path, from, to, (a, b) =>
      volumes.index.crossing(lens(a), lens(b), volumes.ground),
    )
    setWall(result.hit)
    return result
  }
  const step = (held: Set<Direction>, dt: number, pads?: Pads) => {
    const previous = current.current
    if (reading) {
      current.current = resting(previous)
      if (moving(previous)) setPose(current.current)
      return false
    }
    const next = drift(previous, held, dt, pads, precise)
    const mapped = !!landscape(coverage, next.at, photo, blocks)
    if (!mapped || next.speed > 0) setEdge(!mapped)
    const hit =
      volumes &&
      (volumes.index.crossing(previous, next, volumes.ground) ??
        volumes.index.clearance(previous, next, volumes.ground))
    if (hit || next.speed || next.climb || !mapped) setWall(hit ?? null)
    // Keep yaw available at a wall. Even if a tile arrived around us,
    // crossing() always allows leaving the block we started inside.
    const limited = hit
      ? resting({ ...previous, bearing: next.bearing })
      : mapped
        ? next
        : { ...next, at: previous.at, east: 0, north: 0, speed: 0 }
    current.current = limited
    setPose(limited)
    return moving(limited)
  }
  const lean = !path && !still && pitch > 0
  const angle = city
    ? urbanPitch(city.view.frame?.pitch ?? 0, city.fpv, still)
    : lean
      ? clamp(pitch + pose.tilt, 0, 85)
      : pitch
  const roll = city ? (still ? 0 : clamp(city.view.frame?.roll ?? 0, -85, 85)) : lean ? pose.roll : 0
  const name = practice
    ? t('Circuito de precisión')
    : trip.path
      ? t('Ensayar ruta')
      : shot
        ? shot.kind === 'orbit'
          ? t('Órbita')
          : t('Barrido')
        : t('Sobrevuelo libre')
  const title = !look ? t('Sin mapa en este punto') : edge ? t('Borde del mapa guardado') : null
  return (
    <dialog
      ref={ref}
      data-map-camera=""
      data-urban={city?.view.stage}
      aria-label={city ? 'Meteor75 Pro' : name}
      onCancel={(event) => event.preventDefault()}
    >
      <div class="flex h-screen w-screen flex-col bg-night">
        <header class="flex min-h-14 shrink-0 items-center gap-2 border-line border-b px-4 tight:px-2">
          {city ? (
            <UrbanHeader city={city} />
          ) : (
            <>
              <Button icon="arrow-left" kind="quiet" label={t('Volver al mapa')} onClick={close} />
              <h2 class="display mr-auto min-w-0 truncate text-d2 tight:text-d1">{name}</h2>
              <span class="text-ice text-sm font-medium">
                {inExample ? t('Terreno de ejemplo') : t('Simulación')}
              </span>
              {look && !unavailable && (
                <>
                  {covers(coverage.aerial, eye.at) && covers(coverage.streets, eye.at) && (
                    <Button
                      icon="image"
                      label={t('Foto aérea')}
                      pressed={photo}
                      onClick={() => showPhoto(!photo)}
                    />
                  )}
                  {ground && (
                    <Button
                      icon="layers"
                      label={t('Relieve en 3D')}
                      pressed={relief}
                      onClick={() => {
                        clearWall()
                        showRelief(!relief)
                      }}
                    />
                  )}
                  {wooded && (
                    <Button
                      data-canopy
                      icon="tree-pine"
                      label={t('Árboles simulados')}
                      pressed={leaves}
                      onClick={() => showLeaves(!leaves)}
                    />
                  )}
                  {covers(coverage.buildings, eye.at) && (
                    <Button
                      icon="box"
                      label={t('Edificios en 3D')}
                      pressed={blocks}
                      onClick={() => {
                        clearWall()
                        showBlocks(!blocks)
                      }}
                    />
                  )}
                  {coverage.surfaces && covers(coverage.surfaces, eye.at) && (
                    <Button
                      data-lidar
                      label={t('Alturas LiDAR')}
                      pressed={lidar}
                      class="px-2! text-sm"
                      onClick={() => {
                        // The lens and its index must change together. Never
                        // continue a running exercise across a new set of roofs.
                        play(false)
                        if (practice) setPractice(pause(practice))
                        clearWall()
                        publish(null)
                        setLidar(!lidar)
                      }}
                    >
                      LiDAR
                    </Button>
                  )}
                  <Button
                    icon="eye"
                    label={t('Inclinación de la cámara')}
                    class="min-w-21 px-3!"
                    onClick={() =>
                      tilt(
                        pitch === 72 ? 83 : pitch === 83 ? 0 : pitch === 0 && shot?.pitch ? shot.pitch : 72,
                      )
                    }
                  >
                    {Math.round(90 - pitch)}°
                  </Button>
                </>
              )}
              <Button
                icon="download"
                label={t('Preparar descarga para el simulador')}
                disabled={busy}
                onClick={request}
              />
            </>
          )}
        </header>
        <div class="relative min-h-0 flex-1">
          {unavailable && (
            <div class="absolute inset-0 grid place-content-center justify-items-center gap-3 p-4 text-center">
              <div role="alert" class="display text-d2">
                {t('No se puede dibujar el mapa')}
              </div>
              <Button
                data-map-retry
                autofocus
                kind="primary"
                icon="rotate-ccw"
                onClick={() => setUnavailable(false)}
              >
                {t('Reintentar')}
              </Button>
            </div>
          )}
          {!unavailable && look && base && (
            <>
              <MapView
                label={name}
                look={look}
                start={first}
                over={track}
                smooth={smooth}
                onUnavailable={interrupt}
              >
                {look.flyby === 'buildings' && (
                  <Footprints
                    revision={base.revision}
                    lidar={lidar}
                    at={eye.at}
                    bearing={eye.bearing}
                    pitch={city ? angle : pitch}
                    height={eye.height}
                    publish={publish}
                  />
                )}
                {leaves && wooded && coverage.canopy && (
                  <Canopy
                    at={eye.at}
                    revision={base.revision}
                    bounds={coverage.canopy}
                    surfaces={lidar ? coverage.surfaces : undefined}
                    blocks={volumes?.index}
                    raised={look.raised}
                  />
                )}
                <Lens eye={eye} local={path ? null : volumes} pitch={angle} roll={roll} />
                {city && <UrbanReady city={city} />}
                {practice && gate && status && (
                  <PracticeGate
                    eye={eye}
                    gate={gate}
                    pitch={angle}
                    roll={roll}
                    progress={practice.run.held}
                    ready={status.inside && !status.fast && !blocked}
                  />
                )}
                <Attribution
                  coverage={coverage}
                  look={look}
                  street={base.streets?.credit}
                  publish={setNotice}
                />
              </MapView>
              {city ? (
                <UrbanHud city={city} />
              ) : (
                <Readout
                  look={look}
                  eye={eye}
                  hasRelief={ground}
                  noProfile={!!trip.path && (practice ? !chart : above == null)}
                  onPath={!!path}
                  speed={path ? undefined : pose.speed}
                  hit={contact}
                  reading={reading}
                  limited={!!volumes?.partial || !!volumes?.index.limited}
                />
              )}
              <div class="pointer-events-none absolute bottom-0 inset-x-0 flex items-end justify-between">
                <FlybyInset
                  pads={padsVisible}
                  eye={eye}
                  origin={city?.run.start.at ?? (shot ? (practice?.origin.at ?? pose.at) : start.at)}
                  pattern={city ? 'preview' : shot && (practice ? 'practice' : 'preview')}
                  index={volumes?.index}
                  line={city?.view.trail ?? line}
                  target={city ? city.view.trail.length - 1 : (gate?.index ?? frame?.index)}
                />
                <p
                  class={cx(
                    'min-w-0 max-w-192 bg-night/80 px-2 py-1 text-right text-xs text-paper-2',
                    padsVisible &&
                      'mx-auto max-w-[calc(100%-22rem)]! text-center! compact:max-w-[calc(100%-18rem)]! tight:max-w-[calc(100%-15rem)]!',
                  )}
                >
                  {city && <UrbanNotice city={city} />}
                  {notice ?? credits(base, look)}
                </p>
              </div>
            </>
          )}
          {!unavailable && title && (
            <div class="absolute inset-0 grid place-content-center justify-items-center gap-3 p-4 text-center">
              <h3 class="display text-d2">{title}</h3>
              {!look && (
                <Button icon="download" autofocus={!path} kind="primary" disabled={busy} onClick={request}>
                  {t('Preparar descarga')}
                </Button>
              )}
              {!look && example && !shot && (
                <Button icon="tree-pine" onClick={example}>
                  {t('Probar en El Encinar')}
                </Button>
              )}
            </div>
          )}
        </div>
        {unavailable ? null : city ? (
          <UrbanFooter city={city} mode={layout ?? coverage.mode ?? 2} />
        ) : practice && panel ? (
          <PracticePanel
            practice={practice}
            back={shot ? (shot.kind === 'orbit' ? t('Órbita') : t('Barrido')) : t('Ensayar ruta')}
            resume={() => setPractice({ ...practice, phase: 'active' })}
            leave={leave}
            repeat={() => {
              reset(practice.course.start)
              setPractice(restart(practice))
            }}
          />
        ) : (
          (look || path) && (
            <footer
              class={cx(
                'relative shrink-0 border-line border-t bg-plate pt-2 pb-3',
                layout && !path
                  ? 'flex min-h-40 compact:min-h-34 tight:min-h-30 flex-col justify-center px-44 compact:px-36 tight:px-30'
                  : 'px-5 compact:px-3',
              )}
            >
              <div
                class={cx(
                  'mb-2 flex min-h-6 flex-wrap items-center gap-x-3 gap-y-1 text-sm tabular-nums',
                  layout && !path ? 'justify-center' : 'justify-between',
                )}
              >
                {practice ? (
                  <PracticeBar practice={practice} eye={pose} blocked={blocked} change={setPractice} />
                ) : trip.path && frame ? (
                  <>
                    <span class="flex items-center gap-2">
                      {t('Punto ~ de ~', frame.index + 1, trip.path.arrivals.length)}
                      {frame.photo && (
                        <span title={t('Marcar para foto')}>
                          <Icon name="camera" size={16} />
                          <span class="sr-only">{t('Marcar para foto')}</span>
                        </span>
                      )}
                      {frame.waiting && <span class="text-ice">{t('Espera')}</span>}
                    </span>
                    <span>
                      {meters(frame.metres)} / {meters(trip.path.distance)}
                    </span>
                    <span>
                      {t('Altura del plan')} {meters(frame.height)}
                    </span>
                    <span class={cx('flex items-center gap-1', low && 'text-amber')}>
                      {low && <Icon name="triangle-alert" size={16} />}
                      {t('Margen sobre el terreno')} {meters(above)}
                    </span>
                  </>
                ) : (
                  <CameraMoves
                    shot={shot}
                    change={change}
                    error={outside}
                    blocks={look?.flyby === 'buildings'}
                    touch={!!layout && !path}
                    meteor={
                      !shot && !busy && covers(coverage.streets, eye.at) && covers(coverage.buildings, eye.at)
                        ? () => {
                            clearWall()
                            setEdge(false)
                            openCity(eye, !!look?.raised)
                          }
                        : undefined
                    }
                  />
                )}
              </div>
              {path ? (
                <Playback
                  path={path}
                  continuous={!!shot}
                  missing={missing}
                  present={present && !(volumes && wall)}
                  seconds={seconds}
                  seek={seek}
                  playing={playing}
                  play={play}
                  crossing={crossing}
                  clear={clearWall}
                  practise={exercise && !busy ? prepare : undefined}
                />
              ) : (
                <Manual
                  step={step}
                  precise={precise}
                  setPrecise={setPrecise}
                  initial={coverage.mode ?? 2}
                  interrupted={practice ? () => setPractice(pause(practice)) : undefined}
                  layout={layout}
                  setLayout={setLayout}
                  reset={() => {
                    reset(practice?.course.start ?? start)
                    if (practice) setPractice(restart(practice))
                  }}
                />
              )}
            </footer>
          )
        )}
      </div>
    </dialog>
  )
}
