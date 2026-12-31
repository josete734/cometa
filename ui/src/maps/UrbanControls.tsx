import { signal, useSignal } from '@preact/signals'
import type { ComponentChildren } from 'preact'
import { useCallback, useLayoutEffect, useRef, useState } from 'preact/hooks'
import { keyName } from '../bridge/keys'
import { Button } from '../kit/controls'
import { cx } from '../lib/format'
import { msg, t } from '../lib/t'
import { axes, CameraController, CameraPad, type Contacts, cameraReady } from './CameraPad'
import { type CameraControl, controllerAxes, freshControl, type Pads } from './flyby-motion'
import { GAS, keysOf, pushOf, type UrbanReader, urbanInput } from './urban-input'

export type { UrbanReader }

/** Only whether the pilot wants the touch sticks on the screen. Nothing that is held outlives a pause. */
export const urbanTouch = signal(false)

const HINTS = [
  [1, msg('Gas')],
  [0, msg('Giro')],
  [3, msg('Cabeceo')],
  [2, msg('Alabeo')],
] as const
const ARROWS: Record<string, string> = { ArrowLeft: '←', ArrowRight: '→', ArrowUp: '↑', ArrowDown: '↓' }

/** The controls of one run of the simulated Meteor75, under its camera. They
 * only answer the simulator that asks: no order ever leaves this page. When
 * the run is interrupted they stay dead, and going on takes a new one. */
export function UrbanControls({
  register,
  mode,
  angle,
  soft,
  pause,
  children,
}: {
  register: (reader: UrbanReader | null) => void
  mode: Pads['mode']
  angle: boolean
  soft: boolean
  pause: () => void
  children: ComponentChildren
}) {
  const root = useRef<HTMLFieldSetElement>(null)
  const touch = urbanTouch
  const [input] = useState(() => urbanInput(soft))
  const contacts = useSignal<Contacts>({})
  const control = useSignal<CameraControl | null>(null)
  const latest = useRef({ register, mode, pause })
  latest.current = { register, mode, pause }

  const clear = useCallback(() => {
    input.clear()
    contacts.value = {}
    control.value = null
  }, [contacts, control, input])
  const stop = useCallback(() => {
    clear()
    if (input.stop()) latest.current.pause()
  }, [clear, input])
  const takeTouch = () => {
    const pad = control.peek()
    if (pad && pad.state !== 'off') clear()
  }

  useLayoutEffect(() => {
    const home = root.current?.closest('dialog') ?? null
    // With nothing focused the keys go to the page itself, which has no dialog. One may open inside this one.
    const elsewhere = (at: Element) => (at.closest('dialog') ?? home) !== home
    const read: UrbanReader = (dt, gas) => {
      const now = Date.now()
      const pad = control.peek()
      if (!cameraReady() || (pad && pad.state !== 'off' && !freshControl(pad, now))) stop()
      const pads = axes(latest.current.mode, contacts.peek()) ?? controllerAxes(control.peek(), now)
      return input.read(dt, gas, pads)
    }
    const down = (event: KeyboardEvent) => {
      const at = event.target
      if (event.defaultPrevented || !(at instanceof Element)) return
      if (elsewhere(at) || at.closest('input, select, textarea')) return
      // Held since the button that started this run, it would press over and over the one that has the focus now.
      if (event.repeat && event.key === 'Enter') return event.preventDefault()
      // While Cmd is held macOS never says that the other keys went up.
      if (event.metaKey || event.ctrlKey || event.altKey || event.shiftKey) return input.clear()
      const push = pushOf(keyName(event), latest.current.mode)
      if (!push) return
      event.preventDefault()
      // A key that was already down before this run only repeats: it has to be pressed again.
      if (!event.repeat) input.press(event.code, push)
    }
    const up = (event: KeyboardEvent) => input.release(event.code)
    // Another dialog has taken the keyboard.
    const moved = ({ target }: FocusEvent) => {
      if (target instanceof Element && elsewhere(target)) stop()
    }
    const run = new AbortController()
    const on = { signal: run.signal }
    addEventListener('keydown', down, on)
    addEventListener('keyup', up, on)
    addEventListener('focusin', moved, on)
    addEventListener('blur', stop, on)
    addEventListener('pagehide', stop, on)
    document.addEventListener('visibilitychange', stop, on)
    latest.current.register(read)
    return () => {
      run.abort()
      input.stop()
      latest.current.register(null)
    }
  }, [contacts, control, input, stop])

  const keys = keysOf(mode)
  const gas = (way: 1 | -1) => (
    <Button
      icon={way > 0 ? 'plus' : 'minus'}
      label={way > 0 ? t('Subir el gas') : t('Bajar el gas')}
      aria-keyshortcuts={keys[GAS][way > 0 ? 1 : 0]}
      class="touch-none"
      onPointerDown={(event) => {
        if (event.button !== 0) return
        event.currentTarget.setPointerCapture(event.pointerId)
        input.press(event.pointerId, { axis: GAS, way })
      }}
      onLostPointerCapture={(event) => input.release(event.pointerId)}
      onClick={(event) => {
        // Enter, a screen reader or the A of the controller: one tap.
        if (event.detail) return
        input.press('click', { axis: GAS, way })
        input.release('click')
      }}
    />
  )
  return (
    <fieldset
      ref={root}
      data-urban-controls
      aria-label={t('Control manual')}
      class="relative flex min-h-14 min-w-0 shrink-0 items-center gap-4 border-line border-t bg-plate px-4 py-1.5 tight:gap-2 tight:px-2"
    >
      <div class="flex shrink-0 items-center gap-1">
        {gas(-1)}
        <span aria-hidden="true" class="min-w-11 text-center text-sm">
          {t('Gas')}
        </span>
        {gas(1)}
      </div>
      {/* What does not fit goes to a third line, which is not seen. */}
      <p class="flex max-h-10 min-w-0 flex-1 flex-wrap content-start justify-center gap-x-4 gap-y-1 overflow-hidden text-paper-2 text-sm tight:gap-x-3">
        {HINTS.map(([axis, name]) => (
          <span key={axis} class="whitespace-nowrap">
            <kbd class="font-medium font-sans text-paper">
              {[...keys[axis]].map((key) => ARROWS[key] ?? key).join(' ')}
            </kbd>{' '}
            {t(name)}
          </span>
        ))}
        <span class="max-w-full truncate">
          {angle ? t('El dron se nivela solo, la altura la llevas tú') : t('El dron no se nivela solo')}
        </span>
      </p>
      <div class="flex shrink-0 items-center gap-2 tight:gap-1">
        <Button
          data-urban-touch
          icon="hand"
          pressed={touch.value}
          label={t('Palancas táctiles')}
          class={cx(touch.value && 'text-ice!')}
          onClick={() => {
            contacts.value = {}
            touch.value = !touch.value
          }}
        />
        <CameraController control={control} run={() => {}} clear={clear} lost={stop} label={t('Mando')} />
        {children}
      </div>
      {touch.value && (
        // No height of its own, so that the map under it can still be pressed.
        <div class="absolute inset-x-0 bottom-full mb-20 compact:mb-17 tight:mb-15">
          {(['left', 'right'] as const).map((side) => (
            <CameraPad
              key={side}
              gas
              side={side}
              mode={mode}
              contacts={contacts}
              takeTouch={takeTouch}
              run={() => {}}
            />
          ))}
        </div>
      )}
    </fieldset>
  )
}
