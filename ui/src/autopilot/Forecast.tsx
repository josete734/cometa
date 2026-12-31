import { useSignal } from '@preact/signals'
import type { ComponentChildren } from 'preact'
import { useEffect, useLayoutEffect, useMemo, useRef, useState } from 'preact/hooks'
import { call, leaving, linked } from '../bridge/client'
import { SkyChoices } from '../cockpit/FlightOptions'
import { Button, Slider } from '../kit/controls'
import { useLayer } from '../kit/overlay'
import { clock, figure } from '../lib/format'
import { t } from '../lib/t'
import { showReplay } from '../world/host'
import { practiceSky, skyView } from '../world/math'
import type { Site } from '../world/types'
import { type Footage, shot } from './footage'

export interface Trial extends Footage {
  closest?: number
  version: string
  site: Site
  complete: boolean
  lost: boolean
  quality: number
}

/** North-up course. Both the line and instruments come from the simulated flight. */
function Course({ film, at }: { film: Trial; at: number }) {
  const { samples } = film
  const map = useMemo(() => {
    const points = samples.flatMap((s) => [s.drone, s.mark])
    const east = points.map((p) => p[0]),
      north = points.map((p) => p[1])
    const left = Math.min(...east),
      right = Math.max(...east),
      bottom = Math.min(...north),
      top = Math.max(...north)
    const scale = 84 / Math.max(4, right - left, top - bottom)
    const x = (e: number) => 50 + (e - (left + right) / 2) * scale
    const y = (n: number) => 50 - (n - (top + bottom) / 2) * scale
    return {
      x,
      y,
      line: samples.map(({ drone: p }) => `${x(p[0]).toFixed(2)},${y(p[1]).toFixed(2)}`).join(' '),
    }
  }, [samples])
  const next = samples.findIndex((s) => s.t > at)
  const i = next < 0 ? samples.length - 1 : next
  const now = samples[i],
    last = samples[Math.max(0, i - 1)]
  if (!now || !last) return null
  const dt = now.t - last.t
  const speed = dt > 0 ? Math.hypot(now.drone[0] - last.drone[0], now.drone[1] - last.drone[1]) / dt : 0
  const { pose, mark } = shot(film, at)
  const air = pose.air
  const breeze = air && Math.hypot(air[0], air[1])
  const yaw = (Math.atan2(pose.f[0], pose.f[1]) * 180) / Math.PI
  const k = dt > 0 ? Math.max(0, Math.min(1, (at - last.t) / dt)) : 1
  const gap = last.gap == null || now.gap == null ? null : last.gap * (1 - k) + now.gap * k
  const agl = last.agl == null || now.agl == null ? null : last.agl * (1 - k) + now.agl * k
  return (
    <div class="pointer-events-none absolute bottom-2 left-2 flex flex-col items-start gap-1">
      <svg
        role="img"
        aria-label={`${t('Trayectoria')} · ${t('Norte arriba')}`}
        viewBox="0 0 100 100"
        class="hidden [@container(height>=17rem)]:block w-24 bg-night/70"
        fill="none"
      >
        <path d="M50 0V100M0 50H100" stroke="#fff" opacity=".23" stroke-dasharray="2 3" />
        <path d="M7 14L10 6L13 14L10 12Z" fill="#fff" />
        <polyline points={map.line} stroke="#fff" stroke-width="1.5" stroke-linejoin="round" />
        <circle cx={map.x(mark[0])} cy={map.y(mark[1])} r="3" stroke="#8fe3b0" stroke-width="1.8" />
        <path
          d="M0 -7L5 5L0 3L-5 5Z"
          fill="#ff5a2a"
          stroke="#fff"
          transform={`translate(${map.x(pose.drone[0])} ${map.y(pose.drone[1])}) rotate(${yaw})`}
        />
      </svg>
      {air && breeze != null && breeze > 0.04 && (
        <div
          class="hidden [@container(height>=17rem)]:flex items-center gap-1.5 bg-night/80 px-2 py-1 text-xs tabular-nums"
          data-breeze
        >
          <svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true">
            <path
              d="M8 15V2M3 7L8 2L13 7"
              fill="none"
              stroke="#a2e8ff"
              stroke-width="1.8"
              transform={`rotate(${(Math.atan2(air[0], air[1]) * 180) / Math.PI} 8 8)`}
            />
          </svg>
          {t('Viento')} {figure(breeze, 1)} m/s
          {Math.abs(air[2]) >= 0.05 && (
            <span class="border-l border-paper/40 pl-1.5" title={t('Viento vertical')}>
              {air[2] > 0 ? '↑' : '↓'} {figure(Math.abs(air[2]), 1)} m/s
            </span>
          )}
        </div>
      )}
      <div class="bg-night/80 px-2 py-1 text-xs tabular-nums">
        {t('Altura')} {figure(agl, 1)} m · {figure(speed, 1)} m/s
        {gap != null && (
          <span class={gap <= 0.15 ? 'text-amber' : ''}>
            {' '}
            · {t('Margen')} {figure(gap * 100, 0)} cm
          </span>
        )}
      </div>
    </div>
  )
}

// Local transport only. No play, seek or start messages go to the cockpit.
export function Forecast({
  site,
  timedLoss,
  indoor,
  pending = false,
  children,
}: {
  indoor?: Trial
  pending?: boolean
  site: Site
  timedLoss: boolean
  children: ComponentChildren
}) {
  const sky = useSignal(practiceSky.peek())
  const [open, setOpen] = useState(false)
  const [large, setLarge] = useState(false)
  const [ready, setReady] = useState(false)
  const viewer = useRef<HTMLDialogElement>(null)
  useLayer(open ? () => (large ? setLarge(false) : setOpen(false)) : undefined)
  useLayoutEffect(() => {
    const dialog = viewer.current
    if (!open || !dialog) return
    if (large) dialog.showModal()
    else dialog.show()
    return () => dialog.close()
  }, [open, large])
  const [failed, setFailed] = useState(false)
  const [film, setFilm] = useState<Trial | null>(null)
  const [at, setAt] = useState(0)
  const [playing, setPlaying] = useState(true)
  const [rate, setRate] = useState(1)
  const play = useRef({ t: 0, last: 0, running: true, speed: 1 })
  useEffect(() => {
    if (!open) return
    const pause = () => {
      play.current.running = false
      play.current.last = 0
      setPlaying(false)
    }
    window.addEventListener('blur', pause)
    document.addEventListener('visibilitychange', pause)
    return () => {
      window.removeEventListener('blur', pause)
      document.removeEventListener('visibilitychange', pause)
    }
  }, [open])
  const frame = useRef<HTMLDivElement>(null)
  const length = film?.samples.at(-1)?.t ?? 0
  const seek = (v: number) => {
    play.current.t = v
    play.current.last = 0
    setAt(v)
  }
  useEffect(() => {
    if (!open) return
    let active = true
    let leave = () => {}
    const stop = () => {
      if (active) {
        setOpen(false)
        setFailed(true)
      }
    }
    const run = (data: Trial | null) => {
      if (!active) return
      if (!frame.current || !data?.samples.length || data.site !== site) return stop()
      setFilm(data)
      const duration = data.samples.at(-1)?.t ?? 0
      const state = play.current
      if (indoor) {
        state.t = Math.min(state.t, duration)
        state.last = 0
        setAt(state.t)
      }
      let announced = -1
      leave = showReplay({
        box: frame.current,
        offline: {
          site,
          version: data.version,
          quality: data.quality,
          fast: false,
          readback: false,
          rest: 1000 / 30,
        },
        view(now) {
          if (announced < 0) setReady(true)
          if (state.running && state.last) {
            state.t = Math.min(duration, state.t + (Math.min(120, now - state.last) * state.speed) / 1000)
            if (state.t >= duration) {
              state.running = false
              setPlaying(false)
            }
          }
          state.last = now
          if (Math.abs(state.t - announced) > 0.08 || (!state.running && state.t !== announced)) {
            announced = state.t
            setAt(state.t)
          }
          return skyView(shot(data, state.t).pose, site, sky.peek())
        },
        onEnd: stop,
      })
    }
    if (indoor) run(indoor)
    else call<Trial | null>('pilot.preview', timedLoss ? { timedLoss: true } : {}).then(run, stop)
    return () => {
      active = false
      leave()
    }
  }, [open, site, timedLoss, sky, indoor])
  if (!open)
    return (
      <>
        {children}
        <div class="absolute top-3 left-3 right-3 flex flex-wrap items-center gap-2 pointer-events-none">
          <Button
            class="pointer-events-auto bg-night/90!"
            icon="play"
            disabled={pending || !linked.value || leaving.value}
            onClick={() => {
              sky.value = practiceSky.peek()
              setFailed(false)
              setReady(false)
              setLarge(false)
              setFilm(null)
              seek(0)
              setPlaying(true)
              play.current.running = true
              setOpen(true)
            }}
          >
            {t('Ensayo 3D')}
          </Button>
          {failed && (
            <span class="on-video text-sm" role="status">
              {t('No se puede mostrar la cámara. El repaso sigue en el mapa.')}
            </span>
          )}
        </div>
      </>
    )
  return (
    <dialog
      ref={viewer}
      aria-label={t('Ensayo 3D')}
      onCancel={(e) => e.preventDefault()}
      class="absolute inset-0 isolate h-full w-full open:flex flex-col bg-night! [&:modal]:fixed!"
      data-forecast
      aria-busy={pending}
    >
      {pending && (
        <div class="absolute inset-0 z-10 grid place-items-center bg-night/80">{t('Calculando…')}</div>
      )}
      <div class="@container-size relative flex-1 min-h-0">
        {!ready && (
          <p role="status" class="absolute inset-0 grid place-items-center">
            {t('Preparando la escena')}
          </p>
        )}
        <div
          ref={frame}
          class="absolute left-1/2 top-1/2 -translate-x-1/2 -translate-y-1/2 overflow-hidden"
          style={{ aspectRatio: 16 / 9, width: 'min(100cqw,177.7778cqh)' }}
        />
        <div class="absolute inset-x-2 top-2 flex items-start justify-between gap-2">
          <div class="bg-night/80 px-2 py-1 text-sm">
            {t('Ensayo 3D')} · {film?.label ?? t('Simulación local')}
            {film?.lost && (
              <div class="text-amber">
                {at >= length
                  ? t('Se perdió la referencia')
                  : t('Simular la pérdida de referencia a los 12 s')}
              </div>
            )}
            {film && !film.complete && !film.lost && (
              <div class="text-amber">{t('Desde aquí la maniobra no llega al final')}</div>
            )}
          </div>
          <Button
            class="ml-auto bg-night/80!"
            icon={large ? 'minimize' : 'maximize'}
            pressed={large}
            label={t('Pantalla completa')}
            onClick={() => setLarge(!large)}
          />
          <Button icon="map" onClick={() => setOpen(false)}>
            {t('Mapa')}
          </Button>
        </div>
        {large && !indoor && site !== 'woods' && (
          <div class="absolute bottom-7 right-2">
            <SkyChoices
              value={sky.value}
              onChange={(to) => {
                sky.value = to
              }}
            />
          </div>
        )}
        {film?.closest != null && (
          <div class="absolute bottom-7 right-2">
            <Button
              class="bg-night/80! text-sm"
              onClick={() => {
                play.current.running = false
                setPlaying(false)
                seek(film.closest ?? 0)
              }}
            >
              {t('Margen mínimo')}
            </Button>
          </div>
        )}
        {film && <Course film={film} at={at} />}
        <p class="absolute bottom-1 right-2 bg-night/75 px-1 text-xs">{film?.credit}</p>
      </div>
      {length > 0 && (
        <div class="flex items-center px-2 py-1 gap-2 bg-plate">
          <Button
            icon={playing ? 'pause' : 'play'}
            label={playing ? t('Pausar') : t('Reproducir')}
            onClick={() => {
              if (at >= length) seek(0)
              play.current.running = !playing
              setPlaying(!playing)
            }}
          />
          <div class="flex-1 min-w-0">
            <Slider
              label={t('Ensayo 3D')}
              min={0}
              max={length}
              step={0.1}
              value={at}
              format={clock}
              onChange={seek}
            />
          </div>
          <span class="font-medium tabular-nums text-sm">/ {clock(length)}</span>
          <Button
            onClick={() => {
              const next = rate === 1 ? 2 : rate === 2 ? 0.5 : 1
              play.current.speed = next
              setRate(next)
            }}
          >
            {rate}×
          </Button>
        </div>
      )}
    </dialog>
  )
}
