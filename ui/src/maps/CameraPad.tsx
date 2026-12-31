import { type Signal, useComputed } from '@preact/signals'
import { useLayoutEffect, useRef } from 'preact/hooks'
import { leaving, linked, slice, useSlice } from '../bridge/client'
import { Button } from '../kit/controls'
import { Icon } from '../kit/Icon'
import { cx } from '../lib/format'
import { t } from '../lib/t'
import { offline } from './flyby-camera'
import {
  type CameraControl,
  controllerAxes,
  type Pads,
  readController,
  type Stick,
  toggleController,
} from './flyby-motion'

type Side = 'left' | 'right'
type Contact = Stick & { pointer: number }
export type Contacts = Partial<Record<Side, Contact>>
const centre = { x: 0, y: 0 }

export function axes(mode: Pads['mode'] | undefined, { left, right }: Contacts): Pads | undefined {
  if (!mode || (!left && !right)) return
  return { mode, left: left ?? centre, right: right ?? centre }
}

export function cameraReady() {
  return (
    !document.hidden &&
    document.hasFocus() &&
    slice('view').peek()?.page === 'maps' &&
    offline(linked.peek() && !leaving.peek(), slice('flight').peek(), slice('maps').peek()?.canRehearse)
  )
}

/** Subscribe only in the free camera. A cached slice from a previous visit
 * cannot enable the button. Even a completely idle controller must expire. */
export function CameraController({
  control,
  run,
  clear,
  lost,
  label,
}: {
  control: Signal<CameraControl | null>
  run: () => void
  clear: () => void
  lost: () => void
  /** What the controller moves, when it is not the camera. */
  label?: string
}) {
  const sample = useSlice('cameraPad')
  const seen = useRef(sample)
  useLayoutEffect(() => {
    if (sample === seen.current) return
    seen.current = sample
    const now = Date.now()
    const prev = control.peek()
    const next = readController(prev, cameraReady() ? sample : null, now)
    if (prev && prev.state !== 'off' && (!next || next.state === 'off')) lost()
    control.value = next
    if (!next) return
    if (controllerAxes(next, now)) run()
    const timer = window.setTimeout(() => {
      const current = control.peek()
      if (current?.sample.at !== next.sample.at) return
      if (current.state !== 'off') lost()
      control.value = null
    }, next.expires - now)
    return () => clearTimeout(timer)
  }, [sample, lost, control, run])
  const state = useComputed(() => control.value?.state).value
  if (!state) return null
  return (
    <>
      <Button
        data-camera-controller
        data-state={state}
        icon="gamepad-2"
        label={label ?? t('Mando de la cámara')}
        pressed={state !== 'off'}
        class={cx(state === 'active' && 'text-ice!', state === 'neutral' && 'text-amber!')}
        onClick={() => {
          const next = cameraReady() ? toggleController(control.peek(), Date.now()) : null
          clear()
          control.value = next
        }}
      />
      {state === 'neutral' && (
        <span
          role="status"
          class="pointer-events-none absolute bottom-full left-1/2 mb-16 -translate-x-1/2 whitespace-nowrap bg-night px-3 py-1 text-sm text-amber"
        >
          {t('Centra las palancas')}
        </span>
      )}
    </>
  )
}

/** Thumb input belongs to one camera dialog. Capture is independent on each
 * side. A second touch cannot take over a thumb that's still on the pad. */
export function CameraPad({
  side,
  mode,
  contacts,
  takeTouch,
  run,
  gas,
}: {
  side: Side
  mode: Pads['mode']
  contacts: Signal<Contacts>
  takeTouch: () => void
  run: () => void
  /** The vertical axis has the throttle of a simulated aircraft, not the height of the camera. */
  gas?: boolean
}) {
  const left = side === 'left'
  const vertical = left === (mode === 2)
  const point = contacts.value[side]
  const turn = left ? t('Girar') : t('Desplazamiento lateral')
  const tilt = vertical ? (gas ? t('Gas') : t('Altura')) : t('Avance y retroceso')
  const name = `${turn} · ${tilt}`
  const move = (e: PointerEvent & { currentTarget: HTMLFieldSetElement }) => {
    const box = e.currentTarget.getBoundingClientRect()
    // The thumb centre reaches its stop at 1/3 of the diameter.
    const dx = (e.clientX - box.left - box.width / 2) / Math.max(1, box.width / 3)
    const dy = (box.top + box.height / 2 - e.clientY) / Math.max(1, box.height / 3)
    const radius = Math.max(1, Math.hypot(dx, dy))
    contacts.value = {
      ...contacts.peek(),
      [side]: { pointer: e.pointerId, x: dx / radius, y: dy / radius },
    }
    run()
  }
  const stop = (e: PointerEvent) => {
    if (contacts.peek()[side]?.pointer === e.pointerId) {
      contacts.value = { ...contacts.peek(), [side]: undefined }
    }
  }
  return (
    <fieldset
      aria-label={name}
      title={name}
      data-camera-pad={side}
      data-held={point ? 'true' : 'false'}
      class={cx(
        'absolute top-1/2 grid size-36 compact:size-30 tight:size-26 -translate-y-1/2 touch-none select-none place-items-center rounded-full border bg-night',
        left ? 'left-6 compact:left-3' : 'right-6 compact:right-3',
        point ? 'border-ice text-ice' : 'border-line-2 text-paper-2',
      )}
      onPointerDown={(e) => {
        if (e.button !== 0 || contacts.peek()[side]) return
        e.preventDefault()
        takeTouch()
        e.currentTarget.setPointerCapture(e.pointerId)
        move(e)
      }}
      onPointerMove={(e) => {
        if (contacts.peek()[side]?.pointer === e.pointerId) move(e)
      }}
      onPointerUp={stop}
      onPointerCancel={stop}
      onLostPointerCapture={stop}
      onContextMenu={(e) => e.preventDefault()}
    >
      <div aria-hidden="true" class="pointer-events-none absolute inset-0 grid place-items-center">
        <div class="absolute inset-[17%] rounded-full border border-line" />
        <div class="absolute h-px w-3/5 bg-line-2" />
        <div class="absolute h-3/5 w-px bg-line-2" />
        <Icon class="absolute top-1" name={vertical ? 'plus' : 'arrow-up'} size={15} />
        <Icon class="absolute bottom-1 rotate-180" name={vertical ? 'minus' : 'arrow-up'} size={15} />
        <Icon class="absolute left-1" name={left ? 'rotate-ccw' : 'arrow-left'} size={15} />
        <Icon class="absolute right-1 -scale-x-100" name={left ? 'rotate-ccw' : 'arrow-left'} size={15} />
        <div
          class={cx(
            'grid size-1/3 place-items-center rounded-full border',
            point ? 'border-ice bg-ice/35' : 'border-paper-3 bg-plate-3',
          )}
          style={{ transform: `translate(${(point?.x ?? 0) * 100}%, ${-(point?.y ?? 0) * 100}%)` }}
        >
          <div class="size-2 rounded-full bg-current" />
        </div>
      </div>
    </fieldset>
  )
}
