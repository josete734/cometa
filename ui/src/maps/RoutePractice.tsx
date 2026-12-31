import { useLayoutEffect, useRef } from 'preact/hooks'
import { Button } from '../kit/controls'
import { Icon } from '../kit/Icon'
import { clock, cx, figure, meters } from '../lib/format'
import { t } from '../lib/t'
import type { CameraPose } from './flyby-camera'
import type { Motion } from './flyby-motion'
import { type Attempt, advance, approach, begin, type Course } from './flyby-practice'

/** Everything in a practice belongs to the viewer. Keeping the original
 * pitch and playhead makes it possible to go straight back to the preview. */
export interface Practice {
  course: Course
  run: Attempt
  phase: 'brief' | 'active' | 'paused' | 'done'
  pitch: number
  origin: CameraPose
  previous?: number
}

export function restart(practice: Practice): Practice {
  const { phase, previous, run } = practice
  return {
    ...practice,
    previous: phase === 'done' ? Math.max(previous ?? 0, run.score) : previous,
    run: begin(),
    phase: 'active',
  }
}

export function pause(practice: Practice): Practice {
  if (practice.phase !== 'active') return practice
  return {
    ...practice,
    phase: 'paused',
    run: { ...practice.run, held: 0, credit: 0 },
  }
}

/** A stop still has to count while no stick is being touched. Sample the
 * pose independently of the input loop, without counting suspended time. */
export function PracticeBar({
  practice,
  eye,
  blocked,
  change,
}: {
  practice: Practice
  eye: Motion
  blocked: boolean
  change: (next: Practice) => void
}) {
  const live = useRef({ practice, eye, blocked })
  live.current = { practice, eye, blocked }
  const stop = () => change(pause(live.current.practice))
  useLayoutEffect(() => {
    let last = performance.now()
    let tick = 0
    const stop = () => {
      cancelAnimationFrame(tick)
      change(pause(live.current.practice))
    }
    const update = (now: number) => {
      const { practice, eye, blocked } = live.current
      if (practice.phase !== 'active') return
      if (document.hidden || !document.hasFocus() || now - last > 250) return stop()
      if (now - last >= 30) {
        const run = advance(practice.course, practice.run, eye, blocked ? 0 : (now - last) / 1000)
        last = now
        const done = run.next === practice.course.gates.length
        if (run !== practice.run) change({ ...practice, run, phase: done ? 'done' : 'active' })
        if (done) return
      }
      tick = requestAnimationFrame(update)
    }
    tick = requestAnimationFrame(update)
    window.addEventListener('blur', stop)
    document.addEventListener('visibilitychange', stop)
    return () => {
      cancelAnimationFrame(tick)
      window.removeEventListener('blur', stop)
      document.removeEventListener('visibilitychange', stop)
    }
  }, [change])

  const { course, run } = practice
  const gate = course.gates[run.next]
  if (!gate) return null
  const { distance, rise, turn, fast, inside } = approach(eye, gate)
  const ready = inside && !fast && !blocked
  return (
    <div
      data-practice-run={run.next}
      class="flex w-full flex-wrap items-center justify-center gap-x-4 gap-y-1 tabular-nums tight:gap-x-2"
    >
      <span class="flex items-center gap-1">
        <Icon name="flag" size={16} />
        {run.next + 1} / {course.gates.length}
      </span>
      <span class={cx('flex items-center gap-1', distance <= 3 ? 'text-mint' : 'text-ice')}>
        <span style={{ transform: `rotate(${turn}deg)` }}>
          <Icon name="arrow-up" size={16} />
        </span>
        <span data-practice-distance={distance.toFixed(2)}>
          {distance < 10 ? `${figure(distance, 1)} m` : meters(distance)}
        </span>
      </span>
      <span class={Math.abs(rise) <= 2 ? 'text-mint' : 'text-amber'} data-practice-rise={rise.toFixed(2)}>
        {Math.abs(rise) < 0.05 ? '↕' : rise > 0 ? '↑' : '↓'} {figure(Math.abs(rise), 1)} m
      </span>
      <span class={cx('text-paper-2', ready && 'text-mint!', inside && fast && 'text-amber!')}>
        {ready ? `${Math.floor(run.held * 100)} %` : inside && fast ? t('Frena') : clock(run.elapsed)}
      </span>
      <Button data-practice-pause icon="pause" label={t('Pausa')} onClick={stop} />
    </div>
  )
}

export function PracticePanel({
  practice,
  back,
  resume,
  leave,
  repeat,
}: {
  practice: Practice
  back: string
  resume: () => void
  leave: () => void
  repeat: () => void
}) {
  const { phase, previous, run } = practice
  const done = phase === 'done'
  return (
    <footer
      data-practice-panel={phase}
      class="flex shrink-0 flex-wrap items-center justify-center gap-x-5 gap-y-2 border-line border-t bg-plate px-4 py-3"
    >
      {phase === 'brief' ? (
        <p class="max-w-152 text-sm text-paper-2">
          {t('Frena en cada diana durante 1 s. Radio de 3 m, altura ±2 m y velocidad máxima de 1,5 m/s.')}{' '}
          {t('La nota depende de la precisión.')}
        </p>
      ) : (
        <div class="flex flex-wrap items-baseline justify-center gap-x-4 tabular-nums" role="status">
          <strong class={cx('display text-d2', done && 'text-mint')}>
            {done ? t('Circuito completado') : t('Pausa')}
          </strong>
          <span>
            {run.next} / {practice.course.gates.length} · {clock(run.elapsed)}
          </span>
          {run.next > 0 && (
            <span>
              {t('Nota')} {run.score}/100
            </span>
          )}
          {previous != null && (
            <span class="text-sm text-paper-2">
              {t('Mejor intento anterior')} {previous}/100
            </span>
          )}
        </div>
      )}
      <div class="flex flex-wrap items-center justify-center gap-2">
        {!done && (
          <Button data-practice-resume autofocus kind="primary" icon="play" onClick={resume}>
            {phase === 'brief' ? t('Empezar a practicar') : t('Reanudar')}
          </Button>
        )}
        {phase !== 'brief' && (
          <Button
            data-practice-repeat
            autofocus={done}
            kind={done ? 'primary' : 'plain'}
            icon="repeat"
            onClick={repeat}
          >
            {t('Repetir')}
          </Button>
        )}
        <Button data-practice-leave icon="route" onClick={leave}>
          {back}
        </Button>
      </div>
    </footer>
  )
}
