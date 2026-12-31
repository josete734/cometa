import { useCallback, useLayoutEffect, useRef, useState } from 'preact/hooks'
import { requestPracticeReview } from '../bench/practice-log'
import { call } from '../bridge/client'
import { Button, Segmented, Switch } from '../kit/controls'
import { Icon } from '../kit/Icon'
import { clamp, clock, cx, figure, meters } from '../lib/format'
import { t } from '../lib/t'
import { useMap } from '../map/MapView'
import { cameraReady } from './CameraPad'
import type { Volumes } from './Footprints'
import type { CameraPose, Coverage } from './flyby-camera'
import { UrbanControls, type UrbanReader } from './UrbanControls'
import { hoverCorrection, UrbanRun, type UrbanView } from './urban-run'
import { RADIUS } from './urban-scene'

// Never display the next tenth (or award ten seconds) before it has elapsed.
const hoverTime = (seconds: number) => figure(Math.floor(seconds * 10 + 1e-8) / 10, 1)

/** The free camera stays put while the exercise borrows its map, buildings and
 * origin. Closing, retrying or changing mode retires all pending replies. */
export function useUrban(coverage: Coverage, shapes: Volumes | null) {
  const current = useRef<UrbanRun | undefined>(undefined)
  const drawn = useRef(false)
  const visible = useCallback(() => {
    drawn.current = true
  }, [])
  const control = useRef<UrbanReader | null>(null)
  const register = useCallback((reader: UrbanReader | null) => {
    control.current = reader
  }, [])
  const volumes = useRef(shapes)
  volumes.current = shapes
  const [view, paint] = useState<UrbanView>()
  const [fpv, setFpv] = useState(true)
  const [soft, setSoft] = useState(true)
  const leave = () => {
    current.current?.dispose()
    current.current = undefined
    paint(undefined)
  }
  useLayoutEffect(() => () => current.current?.dispose(), [])
  const open = (at: CameraPose, raised: boolean, angle = true) => {
    current.current?.dispose()
    const start = { at: at.at, height: clamp(at.height, 3, 78), bearing: at.bearing }
    drawn.current = false
    const next = new UrbanRun(start, raised, angle, coverage, {
      volumes: () => volumes.current,
      drawn: () => drawn.current,
      ready: cameraReady,
      controls: (dt, gas) => control.current?.(dt, gas) ?? null,
      send: (args) => call('maps.meteor', args),
      render: paint,
    })
    current.current = next
    volumes.current?.retry?.()
    void next.prepare()
  }
  const run = current.current
  const city = run &&
    view && {
      run,
      view,
      visible,
      leave,
      register,
      fpv,
      setFpv,
      soft,
      setSoft,
      retry: (angle = run.angle, raised = run.raised) => open(run.start, raised, angle),
      back: view.stage === 'active' ? run.pause : leave,
    }
  return { city, open }
}

type City = NonNullable<ReturnType<typeof useUrban>['city']>
const model = (angle: boolean) => (angle ? 'Angle' : 'Acro')

/** Capture one settled render after the lens moves to its start. Loading a
 * neighbour later must not pause a run over already-validated geometry. */
export function UrbanReady({ city: { run, visible } }: { city: City }) {
  const map = useMap()
  useLayoutEffect(() => {
    if (run.view.frame) return
    const check = () => {
      if (!map.loaded() || !map.areTilesLoaded()) return
      map.off('render', check)
      visible()
    }
    map.on('render', check)
    map.triggerRepaint()
    return () => {
      map.off('render', check)
    }
  }, [map, run, visible])
  return null
}

function status({ reason, stage }: UrbanView) {
  switch (reason) {
    case 'map':
      return t('Falta detalle en esta parte del mapa')
    case 'radius':
      return t('Límite del ensayo a 100 m del inicio')
    case 'floor':
      return t('Altura mínima de 2 m')
    case 'ceiling':
      return t('Altura máxima de 80 m')
    case 'terrain':
      return t('El terreno ha alcanzado el dron simulado')
    case 'building':
      return t('Frenada ante un edificio del mapa')
    case 'ended':
      return t('El modelo llegó al 3 % de batería. Fin del ensayo.')
    case 'timeout':
      return t('No se pudo leer el entorno a tiempo')
    case 'lost':
    case 'invalid':
      return t('Se ha interrumpido la simulación')
    default:
      return stage === 'loading'
        ? t('Leyendo los mapas…')
        : stage === 'paused'
          ? t('En pausa')
          : t('Ensayo en el mapa')
  }
}

export function UrbanHeader({ city }: { city: City }) {
  const { view, run } = city
  const f = view.frame
  return (
    <>
      <Button icon="arrow-left" kind="quiet" label={t('Sobrevuelo libre')} onClick={city.leave} />
      <h2 class="display min-w-0 truncate text-d2 tight:text-d1">Meteor75 Pro</h2>
      <span class="text-ice text-sm font-medium">
        {t('Simulación')} · {model(run.angle)}
      </span>
      <span class="flex-1" />
      {f && (
        <div class="flex items-center gap-4 tight:gap-2 tabular-nums tight:text-sm">
          <span data-urban-time={f.t}>{clock(f.t)}</span>
          <span class="tight:hidden">{meters(view.distance)}</span>
          <span
            data-urban-low={f.steady <= 3.45 || undefined}
            class={cx('flex items-center gap-1', f.steady <= 3.45 && 'text-amber')}
          >
            <Icon name="battery" size={18} /> {figure(f.voltage, 2)} V
            {f.steady <= 3.45 && <span class="sr-only">{t('Batería baja')}</span>}
          </span>
          <span class="compact:hidden text-paper-2">{figure(f.soc)} %</span>
        </div>
      )}
    </>
  )
}

function hoverHint(reason: NonNullable<ReturnType<typeof hoverCorrection>>) {
  switch (reason) {
    case 'ascending':
      return t('Frena el ascenso')
    case 'descending':
      return t('Frena el descenso')
    case 'speed':
      return t('Frena en horizontal')
    case 'high':
      return t('Baja un poco')
    case 'low':
      return t('Sube un poco')
    case 'radius':
      return t('Vuelve al centro')
  }
}

/** MapLibre can look down but cannot follow the nose through a loop.
 * The instrument always shows the actual angles, even with reduced motion. */
export function UrbanHud({ city }: { city: City }) {
  const { view } = city
  const { eye, frame: f } = view
  const radius = f && Math.hypot(f.east, f.north)
  const correction = f && hoverCorrection(f, city.run.start.height)
  const held = view.hover.current
  const reached = held >= 10 - 1e-9
  return (
    <div class="pointer-events-none absolute inset-0">
      {f && (
        <>
          <div class="absolute inset-x-0 top-0 flex items-start justify-between gap-2 p-3 tight:p-2 tabular-nums tight:text-sm">
            <div class="cut cut-8 flex items-center gap-3 tight:gap-2 bg-night/85 px-3 py-2">
              <span class="text-ice" style={{ transform: `rotate(${eye.bearing}deg)` }}>
                <Icon name="arrow-up" size={17} />
              </span>
              <span>{String(Math.round(f.yaw) % 360).padStart(3, '0')}°</span>
              <span data-urban-height={eye.height}>{figure(eye.height, 1)} m</span>
              <span data-urban-speed={f.speed}>{figure(f.speed, 1)} m/s</span>
              {radius != null && radius >= RADIUS * 0.8 ? (
                <span data-urban-radius={radius} class="text-amber">
                  {t('Inicio')} · {figure(radius)} / {RADIUS} m
                </span>
              ) : (
                <span class="tight:hidden text-ice">{figure(f.climb, 1, true)} m/s</span>
              )}
            </div>
            {view.stage === 'active' &&
              radius != null &&
              radius <= 2 &&
              Math.abs(f.up - city.run.start.height) <= 2 && (
                <div data-urban-hover={held} class="cut cut-8 bg-night/85 px-3 py-2">
                  <div class={cx('flex items-center gap-2', reached && 'text-mint')}>
                    <Icon name={reached ? 'circle-check' : 'crosshair'} size={17} />
                    <span class="tight:sr-only">{t('Estacionario')}</span>
                    <span>
                      {hoverTime(held)}
                      {!reached && ' / 10'} s
                    </span>
                  </div>
                  <div class="mt-1 h-1 bg-plate-3">
                    <div
                      class={cx('h-full', reached ? 'bg-mint' : 'bg-ice')}
                      style={{ width: `${Math.min(100, held * 10)}%` }}
                    />
                  </div>
                  <div class="mt-1 flex justify-between gap-2 text-xs">
                    {correction ? (
                      <span class="text-amber" data-urban-correction={correction}>
                        {hoverHint(correction)}
                      </span>
                    ) : (
                      <>
                        <span title={t('Distancia horizontal')}>↔ {figure(radius, 2)} m</span>
                        <span title={t('Altura sobre el despegue')}>
                          ↕ {figure(f.up - city.run.start.height, 2, true)} m
                        </span>
                      </>
                    )}
                  </div>
                </div>
              )}
            <div class="cut cut-8 bg-night/85 px-3 py-2">
              <div class="flex justify-between gap-4">
                <span>{t('Gas')}</span>
                <span class="text-ice" data-urban-gas={f.throttle}>
                  {figure(f.throttle * 100, 1)} %
                </span>
              </div>
              <div class="mt-1 h-1 bg-plate-3">
                <div class="h-full bg-ice" style={{ width: `${100 * f.throttle}%` }} />
              </div>
            </div>
          </div>
          {view.stage === 'active' && (
            <div class="absolute top-1/2 left-1/2 -translate-x-1/2 -translate-y-1/2">
              <svg
                aria-hidden="true"
                viewBox="0 0 142 86"
                class="w-36 drop-shadow-[0_1px_1px_#000] tight:w-28"
                fill="none"
                strokeWidth="2"
              >
                <g
                  transform={`rotate(${-f.roll} 71 43) translate(0 ${clamp(f.pitch, -40, 40) * 0.6})`}
                  stroke="var(--color-ice)"
                >
                  <path d="M22 43H47M95 43H120M34 38V43M108 38V43" />
                </g>
                <path d="M49 43H62L67 48M75 48L80 43H93" stroke="white" />
                <circle cx="71" cy="43" r="2" fill="white" />
              </svg>
              <div class="mx-auto w-fit bg-night/75 px-2 py-0.5 text-xs tabular-nums">
                <span title={t('Alabeo')}>{figure(f.roll, 0, true)}°</span>
                {' · '}
                <span title={t('Cabeceo')}>{figure(f.pitch, 0, true)}°</span>
              </div>
            </div>
          )}
        </>
      )}
      {view.stage === 'loading' && (
        <p class="absolute top-1/2 left-1/2 -translate-x-1/2 -translate-y-1/2 bg-night/85 px-4 py-2">
          {t('Leyendo los mapas…')}
        </p>
      )}
    </div>
  )
}

export function UrbanNotice({ city }: { city: City }) {
  return (
    <strong class="block text-paper font-medium">
      {[
        !city.run.raised && t('Terreno plano'),
        city.view.partial && t('Vista parcial'),
        t('Vista orientativa sin detección de obstáculos'),
      ]
        .filter(Boolean)
        .join(' · ')}
    </strong>
  )
}

export function UrbanFooter({ city, mode }: { city: City; mode: 1 | 2 }) {
  const { view, run, register, retry, leave } = city
  const active = view.stage === 'active'
  const brief = view.stage === 'ready'
  const canStart = brief || view.stage === 'paused'
  const canReview = view.frame && view.frame.t >= 0.25 && !brief
  return active ? (
    <UrbanControls register={register} mode={mode} angle={run.angle} soft={city.soft} pause={run.pause}>
      <Button data-urban-pause icon="pause" label={t('Pausar')} onClick={run.pause} autofocus />
      <Button data-urban-reset icon="rotate-ccw" label={t('Repetir')} onClick={() => retry()} />
    </UrbanControls>
  ) : (
    <footer
      data-urban-panel
      class="flex max-h-[48vh] shrink-0 flex-wrap items-center justify-between gap-3 overflow-y-auto border-line border-t bg-plate p-4 compact:p-3 tight:gap-2 tight:py-2"
    >
      <div
        class={cx(
          'min-w-52 flex-1 text-sm text-paper-2 tight:basis-full',
          canReview && 'tight:grid tight:grid-cols-[minmax(0,1fr)_auto] tight:items-center tight:gap-x-2',
        )}
      >
        <p
          data-urban-reason={view.reason}
          role="status"
          class={cx(
            'font-medium text-base',
            brief && 'tight:sr-only',
            view.reason ? 'text-amber' : 'text-paper',
          )}
        >
          {status(view)}
          {view.hit && (
            <span class="block text-sm">
              {view.hit.estimated ? t('Altura estimada') : t('Altura')} {meters(view.hit.height)}
            </span>
          )}
        </p>
        {brief ? (
          <p>
            {run.angle ? t('El dron se nivela solo, la altura la llevas tú') : t('El dron no se nivela solo')}
            {' · '}
            {t('El gas se mantiene al soltar')}
          </p>
        ) : view.frame ? (
          <p class="tabular-nums">
            {meters(view.distance)} · {t('Velocidad máxima')} {figure(view.peak, 1)} m/s
          </p>
        ) : null}
        {brief && <p>{t('Radio de 100 m · Entre 2 y 80 m de altura')}</p>}
        {brief && (
          <p>
            {t('Reto · Mantén la posición 10 s. Margen de 1 m en horizontal y 0,5 m en altura.')}{' '}
            {t('Velocidad máxima de 1 m/s en horizontal y 0,5 m/s en vertical.')}
          </p>
        )}
        {canReview && (
          <>
            <p
              data-urban-best={view.hover.best}
              class={cx('tabular-nums', view.hover.best >= 10 - 1e-9 && 'text-mint')}
            >
              {t('Mejor estacionario · ~', `${hoverTime(view.hover.best)} s`)}
            </p>
            <Button
              data-urban-review
              class="mt-1 h-auto! min-h-11 whitespace-normal! py-1 tight:col-start-2 tight:row-span-3 tight:row-start-1 tight:mt-0 tight:max-w-[48vw]"
              icon="gauge"
              onClick={() => {
                leave()
                const cancel = requestPracticeReview()
                void call('page', { to: 'connect', at: 'sim' }).catch(cancel)
              }}
            >
              {t('Terminar y revisar en Blackbox')}
            </Button>
          </>
        )}
      </div>
      <div class="flex flex-wrap items-center gap-2 tight:w-full tight:justify-between">
        {canStart && (
          <div
            class="flex items-center gap-2 text-sm"
            title={t('Gas suave · Sube y baja a la misma velocidad. No mantiene la altura.')}
          >
            <span>{t('Gas suave')}</span>
            <Switch label={t('Gas suave')} on={city.soft} onChange={city.setSoft} />
          </div>
        )}
        {canStart && (
          <div class="flex items-center gap-2" data-urban-lens>
            <Icon name="camera" size={18} />
            <Segmented
              label={t('Inclinación de la cámara')}
              value={city.fpv ? 'fpv' : 'ground'}
              options={[
                { value: 'fpv', label: 'FPV' },
                { value: 'ground', label: t('Terreno') },
              ]}
              onChange={(v) => city.setFpv(v === 'fpv')}
            />
          </div>
        )}
        {brief ? (
          <Segmented
            label={t('Modo de vuelo')}
            value={model(run.angle)}
            options={[
              { value: 'Angle', label: 'Angle' },
              { value: 'Acro', label: 'Acro' },
            ]}
            onChange={(v) => retry(v === 'Angle')}
          />
        ) : (
          <Button data-urban-back icon="arrow-left" onClick={leave}>
            {t('Sobrevuelo libre')}
          </Button>
        )}
        {view.stage === 'stopped' && view.reason === 'timeout' && run.raised && (
          <Button onClick={() => retry(run.angle, false)}>{t('Probar sin relieve')}</Button>
        )}
        {view.stage !== 'loading' && !brief && (
          <Button data-urban-reset icon="rotate-ccw" label={t('Repetir')} onClick={() => retry()}>
            {view.stage === 'stopped' ? t('Repetir') : undefined}
          </Button>
        )}
        {canStart && (
          <Button data-urban-start autofocus kind="primary" icon="play" onClick={run.resume}>
            {brief ? t('Empezar') : t('Reanudar')}
          </Button>
        )}
      </div>
    </footer>
  )
}
