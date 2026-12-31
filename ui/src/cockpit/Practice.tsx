import { useState } from 'preact/hooks'
import { ask, call, slice, useSlice } from '../bridge/client'
import type { Practice, WorkshopCrossing } from '../bridge/types'
import { Button } from '../kit/controls'
import { Icon } from '../kit/Icon'
import { TEXT } from '../kit/layout'
import { Dialog } from '../kit/overlay'
import { clock, cx, figure } from '../lib/format'
import { t } from '../lib/t'
import { PauseReview, Results } from './ChallengeReview'
import {
  ChallengeBar,
  Challenges,
  challengeBarClass,
  challengeTitle,
  crossingSteps,
  offersCrossing,
  useAttempt,
} from './Challenges'
import { FlightOptions } from './FlightOptions'
import { HoverLab } from './HoverLab'
import { type Hover, type HoverTrial, hoverGauge } from './hover'

/** The simulator, paused. The core owns it: Esc and B also go on. */
export function Pause() {
  const practice = slice('practice').value
  if (!practice?.paused) return null
  if (practice.crossing) return <CrossingPause exercise={practice.crossing} />
  const c = practice.challenge
  if (c?.review) return <Results challenge={c} review={c.review} />
  return <PauseMenu practice={practice} />
}

function PauseMenu({ practice }: { practice: Practice }) {
  const { busy, run, note } = useAttempt()
  const [lab, show] = useState<{ trials: HoverTrial[]; lateral: boolean }>()
  const [pending, wait] = useState(false)
  const [failed, fail] = useState(false)
  const compare = async (lateral: boolean) => {
    if (pending) return
    wait(true)
    fail(false)
    try {
      const data = await call<HoverTrial[] | null>(lateral ? 'sim.driftCompare' : 'sim.hoverCompare')
      if (
        data?.length === 3 &&
        data.every(
          (trial, i) =>
            trial.ticks === 20 * (i + 1) &&
            trial.branches.length === 3 &&
            trial.branches.every((b) => b.path.length),
        )
      )
        show({ trials: data, lateral })
      else fail(true)
    } catch {
      fail(true)
    } finally {
      wait(false)
    }
  }
  const c = practice.challenge
  const crossing = offersCrossing(practice, useSlice('sim_setup'))
  if (lab && practice.hover)
    return (
      <Dialog wide title={t('En pausa')}>
        <HoverLab {...lab} close={() => show(undefined)} />
      </Dialog>
    )
  return (
    <Dialog wide={!practice.clip} title={t('En pausa')}>
      <p class={cx(!c && !practice.clip && 'tight:hidden')}>
        {practice.scene}
        {c && <> · {challengeTitle(c)}</>}
      </p>
      {note}
      {practice.hover && (
        <div class="grid gap-2 text-sm">
          <div class="flex flex-wrap justify-between gap-2 tabular-nums">
            <strong>
              {t('Alabeo')} {figure(practice.hover.bias[0], 1, true)}° · {t('Cabeceo')}{' '}
              {figure(practice.hover.bias[1], 1, true)}°
            </strong>
            <span>
              {t('Mejor tiempo')} · {figure(practice.hover.best, 1)} s
            </span>
            <span>
              {t('Gas tras la curva')} · {figure(practice.hover.gas, 1)} %
            </span>
          </div>
          <p class="text-paper-2">
            {t(
              'La línea del punto y el triángulo de altura indican dónde estarías en 0,6 s a velocidad constante.',
            )}
          </p>
          <div class="flex flex-wrap gap-2">
            {practice.hover.canCompare && (
              <>
                <Button data-hover-compare disabled={pending} onClick={() => void compare(false)}>
                  {t('Comparar el gas')}
                </Button>
                <Button data-drift-compare disabled={pending} onClick={() => void compare(true)}>
                  {t('Comparar la deriva')}
                </Button>
              </>
            )}
            {practice.hover.rewind > 0 && <Rewind seconds={practice.hover.rewind} disabled={pending} />}
            {failed && <span class="text-amber">{t('Se ha interrumpido la simulación')}</span>}
          </div>
          <div class="grid grid-cols-4 gap-1">
            {([0, 1, 2, 3] as const).map((motor) => {
              const rpm = practice.hover?.rpm[motor] ?? 0
              return (
                <div class="grid gap-1 bg-plate-2 px-2 py-1 text-paper-2 tabular-nums" key={motor}>
                  <span>
                    M{motor + 1} · {figure(rpm)} rpm
                  </span>
                  <span class="h-1 bg-ice" style={{ width: `${Math.min(100, rpm / 500)}%` }} />
                </div>
              )
            })}
          </div>
        </div>
      )}
      <div
        class={cx(
          'grid items-start gap-5 tight:gap-3',
          !practice.clip && 'grid-cols-[minmax(0,1.58fr)_minmax(0,1fr)]',
        )}
      >
        <div
          class={cx(
            'grid grid-cols-2 gap-2 text-paper tight:text-sm [&>button]:h-auto [&>button]:min-h-11 [&>button]:gap-1.5 [&>button]:whitespace-normal [&>button]:px-2 [&>button]:py-2 tight:[&>button]:py-1 tight:[&>button>svg]:size-4',
            crossing && 'short:gap-y-1',
          )}
        >
          <Button
            kind="primary"
            icon="play"
            class="col-span-full min-h-14! text-md tight:col-span-1 tight:min-h-11! tight:text-base"
            autofocus
            onClick={() => ask('sim.resume')}
          >
            {t('Continuar')}
          </Button>
          {practice.clip ? (
            <Button icon="gamepad-2" onClick={() => ask('sim.fpv')}>
              {t('Volver al simulador')}
            </Button>
          ) : c ? (
            <>
              <Button icon="rotate-ccw" disabled={busy} onClick={() => run('challenge.retry')}>
                {t('Reintentar')}
              </Button>
              <Challenges disabled={busy} />
              <PauseReview challenge={c} />
              {c.section && (
                <Button icon="history" disabled={busy} onClick={() => run('challenge.section')}>
                  {t('Ensayar el tramo')}
                </Button>
              )}
              <Button icon="gamepad-2" onClick={() => ask('challenge.free')}>
                {t('Vuelo libre')}
              </Button>
            </>
          ) : (
            <>
              {crossing && (
                <Button
                  class="col-span-full px-3! tight:order-first"
                  icon="flag"
                  disabled={busy}
                  onClick={() => run('challenge.crossing')}
                >
                  <span class="min-w-0 text-left">
                    <strong class="block font-semibold">{t('Cruza y frena')}</strong>
                    <span class="block text-paper-2 text-sm tight:text-xs">
                      {t('Desde la H, cruza la puerta naranja y frena antes de la mesa.')}
                    </span>
                  </span>
                </Button>
              )}
              <Challenges />
              <Button icon="rotate-ccw" onClick={() => ask('sim.restart')}>
                {t('Empezar de nuevo')}
              </Button>
              <Button icon="plane-takeoff" onClick={() => ask('sim.landed')}>
                {t('Empezar en tierra')}
              </Button>
              <Button icon="locate" onClick={() => ask('sim.clearing')}>
                {practice.workshop ? t('Volver a la H') : t('Volver al claro')}
              </Button>
              <Button icon="scan-eye" onClick={() => ask('sim.clips')}>
                {t('Ejemplos de visión')}
              </Button>
              <Button icon="settings-2" onClick={() => ask('page', { to: 'connect', at: 'sim' })}>
                {t('Dron y ajustes')}
              </Button>
            </>
          )}
          <Button
            kind="quiet"
            class="col-span-full tight:col-span-1"
            icon="log-out"
            onClick={() => ask('sim.exit')}
          >
            {t('Salir del simulador')}
          </Button>
        </div>
        {!practice.clip && <FlightOptions compact observer={practice.observer} />}
      </div>
    </Dialog>
  )
}

function CrossingPause({ exercise }: { exercise: WorkshopCrossing }) {
  const { busy, run, note } = useAttempt()
  const flying = exercise.complete === null
  return (
    <Dialog title={exercise.complete ? t('Reto completado') : t('Cruza y frena')}>
      <div class="grid grid-cols-[minmax(0,1fr)_auto] items-center gap-2">
        <ol class="grid gap-2 short:gap-1">
          {crossingSteps(exercise).map(({ label, current, done }, index) => (
            <li
              key={label}
              aria-current={current ? 'step' : undefined}
              class={cx(
                'flex items-center gap-3',
                current && 'font-semibold text-paper',
                done && 'text-mint',
              )}
            >
              <span class="grid size-6 place-items-center tabular-nums">
                {done ? <Icon name="check" size={18} /> : index + 1}
              </span>
              {label}
            </li>
          ))}
        </ol>
        <PauseReview challenge={exercise} />
      </div>
      <p class={cx('text-balance', exercise.complete === false && 'text-amber')}>{exercise.cue}</p>
      {note}
      <div class="grid gap-2 tight:grid-cols-2">
        {flying && (
          <Button kind="primary" icon="play" autofocus onClick={() => ask('sim.resume')}>
            {t('Continuar')}
          </Button>
        )}
        <Button
          kind={flying ? 'plain' : 'primary'}
          class={cx(!flying && 'tight:col-span-full')}
          icon="rotate-ccw"
          autofocus={!flying}
          disabled={busy}
          onClick={() => run('challenge.crossing')}
        >
          {t('Reintentar')}
        </Button>
        <Button
          icon="gamepad-2"
          class="h-auto min-h-11 whitespace-normal!"
          onClick={() => ask('challenge.free')}
        >
          {t('Vuelo libre')} · {t('Volver a la H')}
        </Button>
        <Button kind="quiet" icon="log-out" onClick={() => ask('sim.exit')}>
          {t('Salir del simulador')}
        </Button>
      </div>
    </Dialog>
  )
}

function CrossingBar({ exercise, viewer }: { exercise: WorkshopCrossing; viewer: boolean }) {
  const steps = crossingSteps(exercise)
  return (
    <section aria-label={t('Cruza y frena')} class={challengeBarClass(viewer)}>
      <div class="min-w-0 flex-1">
        <p class="truncate text-paper-2">
          {exercise.step + 1} / 3 · {steps[exercise.step].label}
        </p>
        <p class="text-balance font-semibold" aria-live="polite">
          {exercise.cue}
        </p>
      </div>
      <div class="shrink-0 text-right font-medium tabular-nums">
        <p>{figure(exercise.height, 1)} m</p>
        <p class="text-paper-2 text-xs">
          {figure(0.7, 1)}–{figure(1.7, 1)} m
        </p>
      </div>
      <Button icon="pause" kind="quiet" label={t('Pausar')} onClick={() => ask('challenge.pause')} />
      <div class="absolute inset-x-0 bottom-0 grid grid-cols-3 gap-1" aria-hidden="true">
        {steps.map(({ label, fill, done }) => (
          <span key={label} class="h-1 bg-plate-3">
            <span
              class={cx('block h-full', done ? 'bg-mint' : 'bg-flare')}
              style={{ width: `${100 * fill}%` }}
            />
          </span>
        ))}
      </div>
    </section>
  )
}

/** The bar of a recorded clip, a guided manoeuvre or a manual exercise. */
export function PracticeBar({ viewer = false }: { viewer?: boolean }) {
  const practice = slice('practice').value
  if (!practice) return null
  const { clip, lesson, drill, crashed, challenge, crossing } = practice
  if (crossing) return practice.paused ? null : <CrossingBar exercise={crossing} viewer={viewer} />
  if (challenge) return challenge.review ? null : <ChallengeBar c={challenge} viewer={viewer} />
  if (crashed)
    return (
      <Plate label={t('El dron ha chocado')}>
        <strong class="min-w-0 flex-1 truncate pl-3 font-semibold">{t('El dron ha chocado')}</strong>
        {practice.hover && practice.hover.rewind > 0 && <Rewind seconds={practice.hover.rewind} />}
        <Button kind="primary" icon="locate" onClick={() => ask('sim.clearing')}>
          {practice.workshop ? t('Volver a la H') : t('Volver al claro')}
        </Button>
      </Plate>
    )
  if (clip)
    return (
      <Plate label={t('Vídeo de ejemplo')}>
        <Button
          kind="quiet"
          icon={clip.paused ? 'play' : 'pause'}
          label={clip.paused ? t('Reproducir') : t('Pausar')}
          onClick={() => ask('clip.pause', { on: !clip.paused })}
        />
        {clip.chapters.map((chapter, i) => (
          <button
            key={chapter}
            type="button"
            aria-current={i === clip.chapter ? 'true' : undefined}
            onClick={() => ask('clip.chapter', { to: i })}
            class={cx(
              'h-11 min-w-0 truncate border-b-2 px-3 font-medium text-sm tight:px-2',
              i === clip.chapter
                ? 'border-flare text-paper'
                : 'border-transparent text-paper-2 hover:text-paper',
            )}
          >
            {chapter}
          </button>
        ))}
        <span class="mr-auto whitespace-nowrap pl-1 text-paper-2 text-sm tabular-nums">
          {clock(clip.at)}
          {clip.length != null && <span class="tight:hidden"> / {clock(clip.length)}</span>}
        </span>
        <Button title={t('Volver al simulador')} onClick={() => ask('sim.fpv')}>
          <Icon name="gamepad-2" class="hidden compact:block" />
          <span class="compact:sr-only">{t('Volver al simulador')}</span>
        </Button>
      </Plate>
    )
  if (lesson)
    return (
      <Plate label={lesson.title}>
        <p class="min-w-0 flex-1 pl-3">
          <strong class="block truncate font-semibold">{lesson.title}</strong>
          <span
            class={cx('block text-paper-2 text-sm', lesson.state === 'ready' ? 'text-balance' : 'truncate')}
          >
            <span class={TEXT[lesson.tone]}>{lesson.status}</span> {lesson.detail}
          </span>
        </p>
        {lesson.state === 'ready' && (
          <div class="contents max-[768px]:grid max-[768px]:shrink-0 max-[768px]:gap-1">
            <Button kind="quiet" onClick={() => ask('lesson.cancel')}>
              {t('Cancelar')}
            </Button>
            {lesson.start && (
              <Button
                kind="primary"
                icon="play"
                aria-disabled={!lesson.start.can}
                title={lesson.start.why ?? undefined}
                onClick={() => ask('lesson.start')}
              >
                {lesson.start.label}
              </Button>
            )}
          </div>
        )}
        {lesson.state === 'running' && (
          <>
            <Button kind="quiet" onClick={() => ask('lesson.lose')}>
              {t('Perder la referencia')}
            </Button>
            <Button icon="hand" onClick={() => ask('lesson.stop')}>
              {t('Tomar el mando')}
            </Button>
          </>
        )}
        {lesson.state === 'ended' && (
          <>
            <Button kind="quiet" onClick={() => ask('lesson.close')}>
              {t('Cerrar')}
            </Button>
            <Button icon="play" onClick={() => ask('lesson.review')}>
              {t('Repasar')}
            </Button>
          </>
        )}
      </Plate>
    )
  if (drill)
    return (
      <Plate label={drill.label}>
        <div class="grid min-w-0 flex-1 gap-2 px-3 py-1">
          <p class="flex items-baseline justify-between gap-4 compact:grid compact:gap-0">
            <strong class="truncate font-semibold">{drill.label}</strong>
            <span class="truncate text-paper-2 text-sm tabular-nums">{drill.detail}</span>
          </p>
          <div class="grid grid-cols-3 gap-1" aria-hidden="true">
            {[0, 1, 2].map((step) => (
              <span key={step} class="h-1 bg-plate-3">
                <span
                  class={cx('block h-full', step < drill.step ? 'bg-mint' : 'bg-paper')}
                  style={{ width: `${Math.min(1, Math.max(0, drill.progress * 3 - step)) * 100}%` }}
                />
              </span>
            ))}
          </div>
        </div>
        <span class="w-12 text-right font-medium tabular-nums">{drill.time}</span>
        <Button kind="quiet" onClick={() => ask('drill.close')}>
          {drill.done ? t('Cerrar') : t('Cancelar')}
        </Button>
      </Plate>
    )
  if (practice.hover && !practice.paused) return <HoverBar sample={practice.hover} viewer={viewer} />
  return null
}

function Rewind({ seconds, disabled }: { seconds: number; disabled?: boolean }) {
  return (
    <Button data-hover-back icon="history" disabled={disabled} onClick={() => ask('sim.hoverBack')}>
      {t('Retroceder')} {figure(seconds, 1)} s
    </Button>
  )
}

function HoverBar({ sample: h, viewer }: { sample: Hover; viewer: boolean }) {
  const g = hoverGauge(h, slice('motion').value.climb)
  const mark = h.streak > 0 ? 'var(--color-mint)' : 'var(--color-flare)'
  return (
    <Plate label={t('Control de deriva')} viewer={viewer}>
      <svg viewBox="0 0 102 80" class="h-20 shrink-0 tight:h-16" aria-hidden="true">
        <circle cx="40" cy="40" r="37" fill="var(--color-plate-2)" stroke="var(--color-line-2)" />
        <path d="M40 3V77M3 40H77" stroke="var(--color-line-2)" />
        <circle cx="40" cy="40" r="20" fill="none" stroke="var(--color-ice)" strokeWidth="1.5" />
        <path d="M40 3l-3 5h6z" fill="var(--color-paper)" />
        <path d="M93 4V76M85 40H101" stroke="var(--color-line-2)" />
        <rect x="89" y="28" width="8" height="24" fill="none" stroke="var(--color-ice)" />
        <path d={`M${g.x} ${g.y} L${g.endX} ${g.endY}`} stroke="var(--color-paper)" strokeWidth="2" />
        <circle cx={g.x} cy={g.y} r="4" fill={mark} stroke="var(--color-paper)" />
        <path d={`M87 ${g.height}h14`} stroke={mark} strokeWidth="4" />
        {g.heightLead != null && <path d={`M87 ${g.heightLead}l-6 -4v8z`} fill="var(--color-paper)" />}
      </svg>
      <div class="grid min-w-0 flex-1 gap-1 tabular-nums">
        <div class="flex items-center justify-between gap-2">
          <strong class={cx('truncate', g.complete && 'text-mint')}>
            {g.complete ? t('Reto completado') : t('Control de deriva')}
          </strong>
          <span class="shrink-0">{figure(h.streak, 1)} / 5 s</span>
        </div>
        <div class="h-1 bg-plate-3">
          <div class="h-full bg-mint" style={{ width: `${g.progress * 100}%` }} />
        </div>
        <span class="truncate text-paper-2 text-sm">
          {h.landed ? (
            t('T inicia los motores')
          ) : h.running ? (
            <>
              {t('Distancia a la H')} {figure(g.distance, 2)} m · Δ {figure(h.heightError, 2, true)} m
            </>
          ) : (
            t('Mueve una palanca para empezar')
          )}
        </span>
        <span class="truncate text-paper-2 text-xs tight:hidden">
          {h.gas < 20 ? (
            <>
              {t('Gas tras la curva')} {figure(h.gas, 1)} % · {figure(Math.min(...h.rpm))}–
              {figure(Math.max(...h.rpm))} rpm
            </>
          ) : (
            <>
              {t('Sesgo simulado')} {figure(h.bias[0], 1, true)}° / {figure(h.bias[1], 1, true)}° ·{' '}
              {t('Mejor tiempo')} {figure(h.best, 1)} s
            </>
          )}
        </span>
      </div>
      <Button kind="quiet" icon="x" label={t('Vuelo libre')} onClick={() => ask('sim.hoverEnd')} />
    </Plate>
  )
}

function Plate({
  label,
  children,
  viewer = false,
}: {
  label: string
  children: preact.ComponentChildren
  viewer?: boolean
}) {
  return (
    <section
      aria-label={label}
      class={
        viewer
          ? challengeBarClass(true)
          : 'cut edge absolute bottom-14 left-1/2 z-10 flex w-[min(620px,calc(100vw-440px))] min-w-100 -translate-x-1/2 items-center gap-2 bg-plate p-2 compact:bottom-13 compact:w-[min(620px,calc(100vw-340px))] tight:w-[calc(100vw-232px)]'
      }
    >
      {children}
    </section>
  )
}
