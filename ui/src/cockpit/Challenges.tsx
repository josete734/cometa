import { useState } from 'preact/hooks'
import { ask, call, slice } from '../bridge/client'
import type { Challenge, Practice, WorkshopCrossing } from '../bridge/types'
import { Button } from '../kit/controls'
import { Icon, type IconName } from '../kit/Icon'
import { Dialog } from '../kit/overlay'
import { cx, figure } from '../lib/format'
import { t } from '../lib/t'
import type { SimSetup } from '../settings/types'
import { camera, project } from '../world/math'

type Course = Challenge['kind'] | 'quarter' | 'calm'

export function challengeTitle(c: Challenge) {
  if (c.kind === 'walk') return t('Sigue al caminante')
  if (c.kind === 'pad') return t('Aterrizaje de precisión')
  return c.quarter ? t('Un cuarto de vuelta') : t('La vuelta a la encina')
}

/** Refusing a course (e.g. a short geofence) keeps the choice on screen. */
export function useAttempt() {
  const [reason, setReason] = useState('')
  const [busy, setBusy] = useState(false)
  const run = async (
    command: 'challenge.start' | 'challenge.retry' | 'challenge.section' | 'challenge.crossing',
    choice?: Course | number,
  ) => {
    if (busy) return
    setBusy(true)
    try {
      const args = typeof choice === 'number' ? { at: choice } : choice ? { kind: choice } : {}
      const answer = await call<{ reason: string } | null>(command, args)
      setReason(answer?.reason ?? '')
    } catch {
      setReason(t('No se pudo iniciar el reto.'))
    } finally {
      setBusy(false)
    }
  }
  return {
    busy,
    run,
    note: reason && (
      <p role="alert" class="text-amber">
        {reason}
      </p>
    ),
  }
}

/** The same chooser works from the connection page, settings, pause and results. */
export function Challenges({ disabled }: { disabled?: boolean }) {
  const [open, setOpen] = useState(false)
  return (
    <>
      <Button icon="flag" disabled={disabled} onClick={() => setOpen(true)}>
        {t('Retos')}
      </Button>
      {open && <Chooser close={() => setOpen(false)} />}
    </>
  )
}

function Chooser({ close }: { close: () => void }) {
  const { busy, run, note } = useAttempt()
  const courses: {
    kind: Course
    icon: IconName
    title: string
    detail: string
    practice?: [Course, string]
  }[] = [
    {
      kind: 'oak',
      icon: 'tree-pine',
      title: t('La vuelta a la encina'),
      detail: t('Rodea el tronco a 6–10 m sin perderlo de vista.'),
      practice: ['quarter', t('Un cuarto de vuelta')],
    },
    {
      kind: 'walk',
      icon: 'footprints',
      title: t('Sigue al caminante'),
      detail: t('Síguelo a 4–12 m durante 24 s. Mantenlo en plano al menos un 65 % del tiempo.'),
    },
    {
      kind: 'pad',
      icon: 'plane-landing',
      title: t('Aterrizaje de precisión'),
      detail: t('Vuela a la marca y vuelve a la H. El dron compensa el viento.'),
      practice: ['calm', t('Sin viento')],
    },
  ]
  return (
    <Dialog wide title={t('Retos')} onClose={close}>
      {note}
      <div class="grid grid-cols-[minmax(0,1fr)_auto] items-center gap-x-4 gap-y-2 text-paper tight:gap-y-1.5">
        <p class="text-balance text-paper-2 tight:text-sm">
          {t('Neo · El Encinar. Tú pilotas. Termina cada reto aterrizando dentro del aro de la H.')}
        </p>
        {courses.map(({ kind, icon, title, detail, practice }) => (
          <div class="col-span-full flex items-stretch gap-2" key={kind}>
            <button
              type="button"
              class="cut cut-8 edge flex min-h-16 min-w-0 flex-1 items-center gap-3 bg-plate-2 px-4 py-3 text-left hover:bg-plate-3 tight:min-h-14 tight:gap-2 tight:px-3 tight:py-1 tight:text-sm"
              disabled={busy}
              onClick={() => run('challenge.start', kind)}
            >
              <Icon name={icon} size={24} />
              <span class="min-w-0 flex-1">
                <strong class="block font-semibold">{title}</strong>
                <span class="block text-paper-2 text-sm tight:text-xs">{detail}</span>
              </span>
              <Icon name="chevron-right" class="text-paper-3" />
            </button>
            {practice && (
              <button
                type="button"
                class="cut cut-8 edge w-38 bg-plate px-3 py-2 text-center font-medium text-sm hover:bg-plate-3 tight:w-32 tight:px-1.5 tight:py-1"
                disabled={busy}
                onClick={() => run('challenge.start', practice[0])}
              >
                <span class="block text-paper-3 text-xs">{t('Ensayo')}</span>
                {practice[1]}
              </button>
            )}
          </div>
        ))}
        <Button icon="arrow-left" class="col-start-2 row-start-1" onClick={close}>
          {t('Volver')}
        </Button>
      </div>
    </Dialog>
  )
}

/** Stage applies the same aspect ratio and crop to this layer and the camera.
 * The CPU camera has no dynamic meshes. Draw the walker's projected silhouette
 * there only, using the simulator's stride and line of sight. */
export function ChallengeTarget() {
  const c = slice('practice').value?.challenge
  if (!c || c.review || (!c.point && !c.figure)) return null
  // Placed on the picture just drawn it does not tremble. For its own, the core has done it.
  const point = c.point && c.spot && camera.value ? project(camera.value, c.spot, 16 / 9) : c.point
  const place = ([x, y]: [number, number]) => ({ left: `${x * 100}%`, top: `${y * 100}%` })
  const gait = Math.sin((c.figure?.steps ?? 0) * 2 * Math.PI)
  const mark = c.phase === 'outbound' || c.phase === 'home'
  return (
    <div class="pointer-events-none absolute inset-0 overflow-hidden" aria-hidden="true">
      {c.figure && (
        <svg
          aria-hidden="true"
          viewBox="0 0 42 100"
          class="absolute w-auto -translate-x-1/2 -translate-y-[37%]"
          style={{ ...place(c.figure.point), height: `${c.figure.height * 100}%` }}
          stroke-linecap="round"
          fill="none"
        >
          <path d="M13 21Q21 14 29 21L31 48Q21 54 11 48Z" fill="#be5421" />
          <path d="M14 22H28V43Q21 47 14 43Z" fill="#6c3421" />
          <circle cx="21" cy="10" r="8" fill="#422e27" />
          <path d="M13 8Q16 -1 24 2L29 8Z" fill="#e1a953" />
          {[-1, 1].map((side) => {
            const swing = gait * side
            const hip = 21 + side * 5
            const ankle = hip + 3 * side * Math.abs(gait)
            const boot = 95 - Math.max(0, swing) * 9
            const elbow = 21 + side * 15
            return (
              <g key={side}>
                <path
                  d={`M${hip} 50 L${hip + side * 2} ${72 - swing * 2} L${ankle} ${boot}`}
                  stroke={swing > 0 ? '#34373e' : '#20242d'}
                  stroke-width="9"
                />
                <path d={`M${ankle - 2} ${boot}h4`} stroke="#171515" stroke-width="6" />
                <path
                  d={`M${21 + side * 9} 24 L${elbow} 40 L${elbow - side * 2} ${53 + swing * 4}`}
                  stroke="#ce692a"
                  stroke-width="7"
                />
              </g>
            )
          })}
        </svg>
      )}
      {point && (mark || !c.centered) && (
        <svg
          aria-hidden="true"
          viewBox="0 0 28 28"
          class="absolute size-7 -translate-x-1/2 -translate-y-1/2 text-paper"
          style={place(point)}
        >
          <path
            d="M10 3H3V10M18 3H25V10M3 18V25H10M18 25H25V18"
            fill="none"
            stroke="#151514"
            stroke-width="4"
          />
          <path
            d="M10 3H3V10M18 3H25V10M3 18V25H10M18 25H25V18"
            fill="none"
            stroke="currentColor"
            stroke-width="2"
          />
          {mark && <path d="M14 10L18 14L14 18L10 14Z" fill="var(--color-flare)" stroke="#151514" />}
        </svg>
      )}
    </div>
  )
}

function objective(c: Challenge) {
  switch (c.phase) {
    case 'approach':
      return t('Busca la encina')
    case 'orbit':
      return c.quarter ? t('Un cuarto de vuelta') : t('Rodea la encina')
    case 'follow':
      return t('Sigue al caminante')
    case 'outbound':
      return t('Vuela hasta la marca')
    case 'home':
      return t('Vuelve a la H')
  }
}

/** The share of time in frame. A walk keeps it on the way home: it is already decided. */
export function framing(c: Challenge) {
  const walk = c.kind === 'walk'
  const shown = c.phase === 'orbit' || c.phase === 'follow' || (walk && c.phase === 'home')
  if (!shown || c.framed == null) return null
  return { percent: c.framed, low: walk && c.framed < 65 }
}

export function offersCrossing(practice: Practice, sim?: SimSetup) {
  return Boolean(
    practice.paused &&
      practice.workshop &&
      !practice.clip &&
      !practice.challenge &&
      !practice.crossing &&
      !practice.lesson &&
      !practice.drill &&
      sim?.running &&
      sim.workshop &&
      (!sim.interior || sim.interior === 'room') &&
      sim.craft === 'gas' &&
      !sim.attempt &&
      !sim.external &&
      !sim.video,
  )
}

export function crossingSteps(run: WorkshopCrossing) {
  const step = (index: number, label: string) => {
    const done = index < run.step || run.complete === true
    const current = index === run.step && !done
    return { label, done, current, fill: done ? 1 : current ? run.progress : 0 }
  }
  return [
    step(0, t('Mantén posición')),
    step(1, t('Cruza la puerta naranja')),
    step(2, t('Frena antes de la mesa')),
  ] as const
}

export function challengeBarClass(viewer: boolean) {
  return cx(
    'cut cut-8 edge absolute z-10 flex min-h-13 items-center gap-3 bg-plate/95 py-1 pr-1 pl-4 text-sm',
    viewer
      ? 'bottom-5 left-[54%] w-[min(400px,calc(100vw-530px))] -translate-x-1/2 tight:right-4 tight:left-auto tight:w-[min(400px,calc(100vw-270px))] tight:translate-x-0'
      : 'bottom-14 left-1/2 w-[min(490px,calc(100vw-390px))] -translate-x-1/2 compact:bottom-13 tight:w-[calc(100vw-232px)]',
  )
}

export function ChallengeBar({ c, viewer }: { c: Challenge; viewer: boolean }) {
  const round = c.quarter ? 90 : 360
  // The next objective is shown immediately on completion. Never ask for
  // another half-second of flying while already displaying 24 / 24.
  const completed = (total: number) => Math.min(total - 1, Math.floor(c.progress * total))
  const measure =
    c.phase === 'orbit'
      ? `${completed(round)}° / ${round}°`
      : c.phase === 'follow'
        ? `${completed(24)} / 24 s`
        : null
  const framed = framing(c)
  return (
    <section aria-label={challengeTitle(c)} class={challengeBarClass(viewer)}>
      <div class="min-w-0 flex-1">
        <p class="flex items-center gap-2 text-paper-2">
          {c.practice && <span class="text-ice">{t('Ensayo')}</span>}
          <span class="truncate">{objective(c)}</span>
          {framed && (
            <span
              class={cx('flex shrink-0 items-center gap-1 text-xs tabular-nums', framed.low && 'text-amber')}
              title={t('En plano')}
            >
              <Icon name="eye" size={14} />
              {framed.percent} %
            </span>
          )}
        </p>
        <p class="text-balance font-semibold" aria-live="polite">
          {c.cue}
        </p>
      </div>
      <div class="shrink-0 text-right font-medium tabular-nums">
        <p>{figure(c.distance, 1)} m</p>
        {measure && <p class="text-paper-2 text-xs">{measure}</p>}
      </div>
      <Button icon="pause" kind="quiet" label={t('Pausar')} onClick={() => ask('challenge.pause')} />
      <div class="absolute inset-x-0 bottom-0 h-0.75 bg-plate-3" aria-hidden="true">
        <div class="h-full bg-flare" style={{ width: `${100 * c.progress}%` }} />
        {c.phase === 'orbit' &&
          !c.quarter &&
          [25, 50, 75].map((x) => (
            <span key={x} class="absolute inset-y-0 w-0.5 bg-plate" style={{ left: `${x}%` }} />
          ))}
      </div>
    </section>
  )
}
