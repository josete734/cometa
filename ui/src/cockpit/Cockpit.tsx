import type { ComponentType } from 'preact'
import { useEffect, useRef, useState } from 'preact/hooks'
import { ask, slice } from '../bridge/client'
import type { Part } from '../bridge/types'
import { INSET } from '../bridge/video'
import { Button } from '../kit/controls'
import { TEXT } from '../kit/layout'
import { Num } from '../kit/Num'
import { clock, cx, figure } from '../lib/format'
import { t } from '../lib/t'
import { AlertLane } from './Alerts'
import { ChallengeTarget } from './Challenges'
import { Heading } from './Heading'
import { Horizon } from './Horizon'
import { MiniMap } from './MiniMap'
import { Pause, PracticeBar } from './Practice'
import { Landing, LeftRail, RightRail } from './Rails'
import { Stage, Video } from './Stage'
import { Strip } from './Strip'
import { Topbar } from './Topbar'

/** The second camera of a dual setup. Pressing it swaps the two. */
function Inset({ label }: { label: string }) {
  return (
    <button
      type="button"
      title={t('Intercambiar (V)')}
      onClick={() => ask('swap')}
      class="cut edge h-50 w-88 bg-night compact:h-34 compact:w-60 tight:h-27 tight:w-48"
    >
      <Video channel={INSET} fill />
      <span class="absolute top-0 right-0 bg-night px-2 text-xs">{label}</span>
    </button>
  )
}

/** No picture: say what is missing, not only that it is missing. In a small window, over the corner map and the horizon. */
function NoPicture({ title, detail }: { title: string; detail: string }) {
  return (
    <div class="absolute inset-x-48 bottom-24 grid justify-items-center gap-2 text-center compact:inset-x-40 compact:bottom-16 tight:inset-x-28 tight:bottom-1/2 tight:mx-auto tight:w-fit tight:bg-night tight:px-4 tight:pb-3">
      <h2 class="display on-video text-d2">{title}</h2>
      {detail && <p class="on-video max-w-120 text-paper-2">{detail}</p>}
    </div>
  )
}

/** Loaded when it is needed: a map weighs more than all the rest of the cockpit. */
function Ground({ bare }: { bare: boolean }) {
  const [shown, setShown] = useState<{ FromAbove: ComponentType<{ bare: boolean }> }>()
  useEffect(() => {
    import('./FromAbove').then((found) => setShown({ FromAbove: found.default }))
  }, [])
  return shown ? <shown.FromAbove bare={bare} /> : null
}

/** What fills the window: the picture or, on a link without a camera, the map. */
function Scene({
  horizon,
  bare = false,
  mini = false,
}: {
  horizon: boolean
  bare?: boolean
  mini?: boolean
}) {
  const { map, live, title, detail } = slice('picture').value
  if (map) return <Ground bare={bare} />
  return (
    <>
      <Stage
        creditClass={cx(
          bare ? 'right-8 bottom-1' : 'right-3.5 bottom-10 compact:bottom-8',
          mini && 'tight:max-w-[52%]',
        )}
      >
        {horizon && !slice('practice').value?.observer && <Horizon />}
        <ChallengeTarget />
      </Stage>
      {!live && <NoPicture title={title} detail={detail} />}
    </>
  )
}

/** True for a moment after the pointer moves or a finger touches. */
function useAwake() {
  const [awake, setAwake] = useState(true)
  const sleep = useRef(0)
  useEffect(() => {
    const wake = () => {
      setAwake(true)
      clearTimeout(sleep.current)
      sleep.current = window.setTimeout(() => setAwake(false), 2500)
    }
    wake()
    for (const kind of ['pointermove', 'pointerdown']) addEventListener(kind, wake)
    return () => {
      clearTimeout(sleep.current)
      for (const kind of ['pointermove', 'pointerdown']) removeEventListener(kind, wake)
    }
  }, [])
  return awake
}

/**
 * F8: the picture, and only the instruments the pilot chose. Whose picture it
 * is, a recording, a low battery and what lands the aircraft are always there.
 */
function Viewer({ parts }: { parts: Part[] }) {
  const motion = slice('motion').value
  const flight = slice('flight').value
  const { record } = slice('deck').value
  const practice = slice('practice').value
  const challenge = practice?.challenge || practice?.crossing || practice?.hover
  const awake = useAwake()
  const has = (part: Part) => parts.includes(part)
  const { battery, link, power } = flight
  const low =
    battery && (battery.tone === 'warn' || battery.tone === 'danger' || (battery.percent ?? 100) <= 30)
  // The names on a map would cross the figures.
  const { map } = slice('picture').value
  const corner = cx('absolute grid gap-1', map ? 'cut edge bg-plate px-4 py-2' : 'on-video')
  return (
    <>
      {has('heading') && (
        <div class="absolute top-3 left-1/2 -translate-x-1/2">
          <Heading />
        </div>
      )}
      <div
        class={cx(
          corner,
          'bottom-6 left-8 grid-flow-col items-end gap-10',
          challenge &&
            'gap-3 compact:left-4 [&_.num]:text-d1 tight:bottom-4 tight:grid-flow-row tight:gap-0 tight:[&>span]:flex tight:[&>span]:items-center tight:[&>span]:justify-between tight:[&>span]:gap-3',
        )}
      >
        {has('height') && <Big value={figure(motion.height, 1)} unit="m" label={flight.heightLabel} />}
        {has('speed') && <Big value={figure(motion.speed, 1)} unit="km/h" label={t('Velocidad')} />}
        {has('summary') && <Big value={figure(motion.distance)} unit="m" label={t('Distancia')} />}
      </div>
      <div
        class={cx(
          corner,
          map ? 'top-3' : 'top-5',
          'right-8 grid-flow-col items-center gap-6 text-right tight:right-5 tight:gap-3',
        )}
      >
        {record?.on && (
          <span class="flex items-center gap-2 font-medium tabular-nums">
            <span class="size-2.5 rounded-full bg-red-solid" />
            <span class="sr-only">{t('Grabando')}</span>
            {clock(record.since)}
          </span>
        )}
        {has('link') && link.age && (
          <span class="font-medium tabular-nums">
            <span class="tight:sr-only">{flight.source === 'sim' ? t('Vídeo') : t('Enlace')}</span>{' '}
            <span class="inline-block min-w-14 text-right">{link.age}</span>
          </span>
        )}
        {has('summary') && flight.airborne != null && (
          <span class="font-medium tabular-nums">{clock(flight.airborne)}</span>
        )}
        {power?.seconds != null && (has('battery') || low) && (
          <span class="font-medium tabular-nums" title={t('Hasta la reserva del 20 %')}>
            ≈ {clock(power.seconds)}
          </span>
        )}
        {battery && (has('battery') || low) && (
          <Num
            value={
              battery.percent != null && !battery.byVolts
                ? `${battery.estimated ? '≈ ' : ''}${figure(battery.percent)} %`
                : `${figure(battery.volts, 2)} V`
            }
            class={cx('text-d2', low && TEXT[battery.tone === 'ok' ? 'warn' : battery.tone])}
          />
        )}
      </div>
      {has('map') && (
        <div class={cx('absolute right-8 bottom-6', challenge && 'tight:hidden')}>
          <MiniMap />
        </div>
      )}
      <div class="absolute top-5 left-8 grid justify-items-start gap-3">
        <span class={cx('on-video font-medium', link.tone !== 'ok' && TEXT[link.tone])}>
          {link.text || flight.name}
          {slice('practice').value?.observer && <> · {t('Desde tierra')}</>}
        </span>
        <div class={cx('flex gap-2 focus-within:opacity-100', !awake && 'pointer-events-none opacity-0')}>
          <Button icon="minimize" onClick={() => ask('viewer')}>
            {t('Salir del visor')}
          </Button>
          {flight.source === 'sim' && !challenge && (
            <Button icon="pause" label={t('Pausar')} onClick={() => ask('sim.pause')} />
          )}
        </div>
      </div>
    </>
  )
}

function Big({ value, unit, label }: { value: string; unit: string; label: string }) {
  return (
    <span class="grid">
      <span class="font-medium text-sm">{label}</span>
      <span class="flex items-baseline gap-1.5">
        <Num value={value} class="min-w-[1.75em] justify-end text-d3" />
        <span class="font-medium">{unit}</span>
      </span>
    </span>
  )
}

export function Cockpit() {
  const view = slice('view').value
  const picture = slice('picture').value
  const practice = slice('practice').value
  // The bar of the simulator and the corner of the map, which do not fit side by side.
  const crowded =
    practice &&
    (practice.clip ||
      practice.hover ||
      practice.lesson ||
      practice.drill ||
      practice.crashed ||
      practice.challenge ||
      practice.crossing)
  const lane = 'top-19 left-1/2 w-max max-w-[min(720px,calc(100vw-250px))] -translate-x-1/2'
  if (view.viewer)
    return (
      <main class="relative h-full overflow-hidden bg-night">
        <Scene bare horizon={view.hud && view.parts.includes('horizon')} />
        <Viewer parts={view.hud ? view.parts : []} />
        <Landing />
        {(practice?.challenge || practice?.crossing || practice?.crashed || practice?.hover) && (
          <PracticeBar viewer />
        )}
        <AlertLane class={lane} />
        <Pause />
      </main>
    )
  return (
    <main class="flex h-full flex-col bg-night">
      <div class="relative min-h-0 flex-1 overflow-hidden">
        <Scene horizon={view.hud} mini={view.hud && !crowded} />
        <Topbar />
        <LeftRail />
        <RightRail />
        {/* In a small window, beside the rail: what lands the aircraft is never covered. */}
        <div
          class={cx(
            'absolute left-3 z-10 flex items-end gap-3 tight:left-28',
            // Over the scale of the map.
            picture.map ? 'bottom-19 compact:bottom-17' : 'bottom-12 compact:bottom-9',
            crowded && 'tight:hidden',
          )}
        >
          {view.hud && <MiniMap />}
          {picture.inset && <Inset label={picture.inset.label} />}
        </div>
        <PracticeBar />
        <AlertLane class={lane} />
        <Pause />
      </div>
      <Strip />
    </main>
  )
}
