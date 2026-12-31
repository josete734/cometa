import { useSignal } from '@preact/signals'
import { useCallback, useEffect, useLayoutEffect, useRef } from 'preact/hooks'
import { Button } from '../kit/controls'
import type { IconName } from '../kit/Icon'
import { cx } from '../lib/format'
import { msg, t } from '../lib/t'
import { axes, CameraController, CameraPad, type Contacts, cameraReady } from './CameraPad'
import type { Direction } from './flyby-camera'
import {
  type CameraControl,
  cameraSpeed,
  controllerAxes,
  freshControl,
  PAD_TTL,
  type Pads,
} from './flyby-motion'

const DIRECTIONS: [Direction, IconName, string, string?][] = [
  ['left', 'rotate-ccw', msg('Girar a la izquierda')],
  ['right', 'rotate-ccw', msg('Girar a la derecha'), '[&>svg]:-scale-x-100'],
  ['rise', 'plus', msg('Ascender')],
  ['sink', 'minus', msg('Descender')],
  ['west', 'arrow-left', msg('Desplazar a la izquierda')],
  ['forward', 'arrow-up', msg('Avanzar')],
  ['back', 'arrow-up', msg('Retroceder'), '[&>svg]:rotate-180'],
  ['east', 'arrow-right', msg('Desplazar a la derecha')],
]

const ARROWS: Record<string, Direction> = {
  ArrowUp: 'forward',
  ArrowDown: 'back',
  ArrowLeft: 'left',
  ArrowRight: 'right',
  PageUp: 'rise',
  PageDown: 'sink',
}

/** Pointer capture allows two thumbs. Optional local stick readings are
 * confined to this dialog and use the same camera motion as gestures. */
export function Manual({
  step,
  precise,
  setPrecise,
  reset,
  initial,
  layout,
  setLayout,
  interrupted,
}: {
  step: (held: Set<Direction>, seconds: number, pads?: Pads) => boolean
  precise: boolean
  setPrecise: (next: boolean) => void
  reset: () => void
  initial: 1 | 2
  layout?: 1 | 2
  setLayout: (value?: 1 | 2) => void
  interrupted?: () => void
}) {
  const current = useRef(step)
  const interrupt = useRef(interrupted)
  interrupt.current = interrupted
  const contacts = useSignal<Contacts>({})
  const control = useSignal<CameraControl | null>(null)
  const controls = useRef<HTMLFieldSetElement>(null)
  current.current = step
  const holds = useRef(new Map<string | number, { by: Direction; elapsed: number }>()).current
  const timer = useRef(0)
  // A tap can begin and end between two frames. Complete a small discrete
  // step on release, never on a cancelled pointer, lost focus or stall.
  const release = useCallback(
    (key: string | number) => {
      const held = holds.get(key)
      if (held && held.elapsed < 0.1) current.current(new Set([held.by]), 0.1 - held.elapsed)
      holds.delete(key)
    },
    [holds],
  )
  const clear = useCallback(() => {
    holds.clear()
    contacts.value = {}
    control.value = null
    // Drop momentum along with input when this view is no longer active.
    if (timer.current) current.current(new Set(), 1)
    cancelAnimationFrame(timer.current)
    timer.current = 0
  }, [contacts, control, holds])
  const lost = useCallback(() => {
    const pad = control.peek()
    clear()
    if (pad?.state === 'active') interrupt.current?.()
  }, [clear, control])
  const takeTouch = () => {
    const pad = control.peek()
    if (pad && pad.state !== 'off') clear()
  }
  useEffect(() => {
    const up = (event: KeyboardEvent) => release(event.code)
    window.addEventListener('keyup', up)
    window.addEventListener('blur', clear)
    window.addEventListener('pagehide', clear)
    document.addEventListener('visibilitychange', clear)
    return () => {
      window.removeEventListener('keyup', up)
      window.removeEventListener('blur', clear)
      window.removeEventListener('pagehide', clear)
      document.removeEventListener('visibilitychange', clear)
      clear()
    }
  }, [release, clear])
  const run = useCallback(() => {
    if (timer.current) return
    let last = performance.now()
    const fly = (now: number) => {
      if (document.hidden || now - last > 350) return clear()
      const pad = control.peek()
      const wall = pad ? Date.now() : 0
      if (
        pad &&
        pad.state !== 'off' &&
        (now - last >= PAD_TTL || !cameraReady() || !freshControl(pad, wall))
      ) {
        return lost()
      }
      const dt = Math.max(0, now - last) / 1000
      const active = new Set<Direction>()
      for (const held of holds.values()) {
        active.add(held.by)
        held.elapsed += dt
      }
      const pads = axes(layout, contacts.peek()) ?? controllerAxes(pad, wall)
      const rolling = current.current(active, dt, pads)
      last = now
      timer.current = rolling || holds.size || pads ? requestAnimationFrame(fly) : 0
    }
    timer.current = requestAnimationFrame(fly)
  }, [clear, contacts, control, holds, layout, lost])
  const press = useCallback(
    (key: string | number, by: Direction) => {
      holds.set(key, { by, elapsed: 0 })
      run()
    },
    [holds, run],
  )
  // Keep the keyboard in this dialog when a layer or inset has the focus.
  useLayoutEffect(() => {
    const dialog = controls.current?.closest('dialog')
    if (!dialog) return
    const down = (e: KeyboardEvent) => {
      const by = ARROWS[e.key]
      if (!by || e.metaKey || e.ctrlKey || e.altKey || e.shiftKey) return
      e.preventDefault()
      if (!e.repeat) press(e.code, by)
    }
    dialog.addEventListener('keydown', down)
    return () => dialog.removeEventListener('keydown', down)
  }, [press])
  return (
    <fieldset
      ref={controls}
      class="flex items-center justify-center gap-2 tight:gap-1"
      aria-label={t('Mover la cámara')}
    >
      {layout ? (
        <>
          <CameraPad side="left" mode={layout} contacts={contacts} takeTouch={takeTouch} run={run} />
          <Button
            data-camera-layout
            onClick={() => {
              clear()
              setLayout(layout === 1 ? 2 : 1)
            }}
          >
            {layout === 1 ? t('Modo 1') : t('Modo 2')}
          </Button>
          <CameraPad side="right" mode={layout} contacts={contacts} takeTouch={takeTouch} run={run} />
        </>
      ) : (
        DIRECTIONS.map(([by, icon, label, cls], i) => (
          <Button
            key={by}
            icon={icon}
            autofocus={by === 'forward'}
            label={t(label)}
            class={cx('touch-none', i === 4 && 'ml-6 tight:ml-2', cls)}
            onPointerDown={(e) => {
              if (e.button !== 0) return
              e.currentTarget.setPointerCapture(e.pointerId)
              press(e.pointerId, by)
            }}
            onLostPointerCapture={(e) => holds.delete(e.pointerId)}
            onPointerUp={(e) => release(e.pointerId)}
            onPointerCancel={(e) => holds.delete(e.pointerId)}
            onClick={(event) => {
              if (!event.detail) {
                current.current(new Set([by]), 0.2)
                run()
              }
            }}
          />
        ))
      )}
      <Button
        data-camera-speed
        pressed={precise}
        label={`${t('Modo de precisión')} · ${t('Velocidad máxima')} ${cameraSpeed(precise)} m/s`}
        class={cx('min-w-16 px-2! text-sm tabular-nums', precise && 'text-ice!')}
        onClick={() => {
          // A held stick must not jump to a different sensitivity.
          clear()
          setPrecise(!precise)
        }}
      >
        {cameraSpeed(precise)} m/s
      </Button>
      <Button
        icon="locate-fixed"
        class={cx(!layout && 'ml-6 tight:ml-2')}
        label={t('Volver al inicio')}
        onClick={() => {
          clear()
          reset()
        }}
      />
      <Button
        data-camera-touch
        icon="hand"
        pressed={!!layout}
        label={t('Palancas táctiles')}
        class={cx(layout && 'text-ice!')}
        onClick={() => {
          clear()
          setLayout(layout ? undefined : initial)
        }}
      />
      <CameraController control={control} run={run} clear={clear} lost={lost} />
    </fieldset>
  )
}
