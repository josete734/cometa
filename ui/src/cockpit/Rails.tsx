import { useSignal } from '@preact/signals'
import type { ComponentChildren } from 'preact'
import { useEffect, useRef } from 'preact/hooks'
import { ask, slice } from '../bridge/client'
import { holding } from '../bridge/keys'
import type { Act } from '../bridge/types'
import { Icon, type IconName } from '../kit/Icon'
import { Num } from '../kit/Num'
import { clamp, clock, cx, figure } from '../lib/format'
import { t } from '../lib/t'

const PLATE = 'cut edge absolute w-26 bg-plate compact:w-23'
const RAIL = `${PLATE} top-24 compact:top-19 tight:top-17`
const CELL =
  'group relative flex h-17 w-full flex-col items-center justify-center gap-1.5 px-2 text-center font-medium text-sm leading-[1.15] transition-colors compact:h-14 compact:gap-1 compact:text-xs'
/** Thin line between two cells that share the plate. */
const RULE = 'before:absolute before:inset-x-3.5 before:top-0 before:h-px before:bg-line'

/**
 * A control of the aircraft. A blocked one stays pressable: the core answers
 * with the reason, which is what the pilot needs to know.
 */
function Cell({
  act,
  icon,
  glyph,
  order,
  args,
  look = 'plain',
  rule = true,
  pressed,
}: {
  act: Act
  icon?: IconName
  glyph?: ComponentChildren
  order: string
  /** What the pilot wants, never «the other way round» (see `Deck`). */
  args?: Record<string, unknown>
  look?: 'plain' | 'primary' | 'warn' | 'danger'
  rule?: boolean
  pressed?: boolean
}) {
  const looks = {
    plain: cx('text-paper hover:bg-plate-2 active:bg-plate-3', rule && RULE),
    primary: 'bg-paper font-semibold text-ink hover:bg-paper-2',
    warn: 'bg-amber font-semibold text-ink hover:brightness-110',
    danger: 'bg-red-solid font-semibold text-paper hover:brightness-110',
  }
  return (
    <button
      type="button"
      aria-disabled={!act.can}
      aria-pressed={pressed}
      title={act.why ?? undefined}
      onClick={() => ask(order, args)}
      class={cx(
        CELL,
        act.can ? looks[look] : cx('text-paper-3 hover:bg-plate-2', look === 'plain' && rule && RULE),
        !act.can && look !== 'plain' && 'bg-plate-2',
      )}
    >
      {glyph ?? (icon && <Icon name={icon} size={22} class="compact:size-4.5" />)}
      <span class="max-w-full text-balance">{act.label}</span>
    </button>
  )
}

const letGo = () => {
  holding.value = false
}

/** «Aterrizar ya»: only a held press counts, and letting go cancels. */
function ForceCell({ act }: { act: Act }) {
  const progress = slice('hold').value
  const grab = (event: PointerEvent) => {
    ;(event.currentTarget as HTMLElement).setPointerCapture(event.pointerId)
    holding.value = true
  }
  // A button that goes away under the finger never hears it leave.
  useEffect(() => letGo, [])
  return (
    <button
      type="button"
      aria-disabled={!act.can}
      title={act.why ?? undefined}
      onPointerDown={grab}
      onPointerUp={letGo}
      onPointerCancel={letGo}
      onLostPointerCapture={letGo}
      onContextMenu={(event) => event.preventDefault()}
      class={cx(
        CELL,
        RULE,
        'touch-none overflow-hidden',
        act.can ? 'text-red hover:bg-plate-2' : 'text-paper-3',
      )}
    >
      <span
        class="absolute inset-x-0 bottom-0 bg-red-solid"
        style={{ height: `${progress * 100}%` }}
        aria-hidden="true"
      />
      <Icon
        name="octagon-alert"
        size={22}
        class={cx('relative compact:size-4.5', progress > 0 && 'text-paper')}
      />
      <span class={cx('relative text-balance', progress > 0 && 'text-paper')}>
        {progress > 0 ? t('Sigue pulsando') : act.label}
      </span>
    </button>
  )
}

export function LeftRail() {
  const { safe, main, arm, home, force, input, brake } = slice('deck').value
  if (!safe && !main && !arm && !home && !force && !input) return null
  // The button that would get it flying, and what is in its way.
  const first = main ?? arm
  const liveElrs = arm?.on && slice('flight').value.source === 'elrs'
  return (
    <div class="absolute top-0 left-3">
      <div class={cx(RAIL, 'left-0')} role="toolbar" aria-label={t('Vuelo')}>
        {safe && (
          <Cell
            act={safe}
            order="safe"
            args={{ on: !safe.on }}
            icon={safe.on ? 'lock' : 'lock-open'}
            pressed={safe.on}
            rule={false}
          />
        )}
        {main && (
          <Cell
            act={main}
            order="main"
            args={{ does: main.does }}
            icon={main.does === 'land' ? 'plane-landing' : 'plane-takeoff'}
            look={main.kind}
          />
        )}
        {arm && (
          <Cell
            act={arm}
            order={arm.review ? 'inspect' : 'arm'}
            args={{ on: !arm.on }}
            icon="power"
            look={liveElrs ? 'danger' : main ? 'plain' : 'primary'}
            glyph={
              liveElrs ? (
                <span class="whitespace-nowrap font-semibold text-[11px] tabular-nums">{arm.why}</span>
              ) : undefined
            }
            rule={false}
          />
        )}
        {home && <Cell act={home} order="home" icon="house" rule={!main} />}
        {brake && slice('flight').value.source === 'sim' && (
          <Cell
            act={brake}
            order="sim.brake"
            args={{ on: !brake.on }}
            pressed={brake.on}
            look={brake.on ? 'primary' : 'plain'}
            glyph={
              <span
                role="img"
                class="font-semibold tabular-nums"
                aria-label={t('Velocidad horizontal · ~ m/s', figure(brake.speed, 1))}
              >
                {figure(brake.speed, 1)} m/s
              </span>
            }
          />
        )}
        {input && (
          <Cell
            act={input}
            order="input"
            args={{ to: input.now === 'pad' ? 'keys' : 'pad' }}
            icon={input.now === 'pad' ? 'gamepad-2' : 'keyboard'}
          />
        )}
        {force && <ForceCell act={force} />}
      </div>
      {first && !first.can && first.why && (
        // As tall as its button, so that one line or three stay level with it.
        <div
          class={cx(
            'absolute left-28 flex h-17 items-center compact:left-25 compact:h-14',
            safe ? 'top-41 compact:top-33 tight:top-31' : 'top-24 compact:top-19 tight:top-17',
          )}
        >
          <p class="cut cut-8 w-60 text-balance bg-plate px-4 py-2.5 text-paper-2 text-sm compact:w-52">
            {first.why}
          </p>
        </div>
      )}
    </div>
  )
}

/** The viewer hides the cockpit, not the way down: the same buttons, in the same place. */
export function Landing() {
  const { main, arm, force } = slice('deck').value
  if (main?.does !== 'land' && !arm?.on) return null
  return (
    <div
      class={cx(
        PLATE,
        'left-3',
        main?.does === 'land' ? 'top-41 compact:top-33 tight:top-31' : 'top-58 compact:top-47 tight:top-45',
      )}
      role="toolbar"
      aria-label={t('Vuelo')}
    >
      {main?.does === 'land' && (
        <Cell act={main} order="main" args={{ does: 'land' }} icon="plane-landing" look={main.kind} />
      )}
      {arm?.on && <Cell act={arm} order="arm" args={{ on: false }} icon="power" rule={false} />}
      {main?.does === 'land' && force && <ForceCell act={force} />}
    </div>
  )
}

function Record({ on }: { on: boolean }) {
  return (
    <span
      class={cx(
        'my-0.5 flex h-5.5 w-5.5 items-center justify-center rounded-full border-2 border-paper',
        on && 'bg-red-solid',
      )}
      aria-hidden="true"
    >
      <span class={on ? 'h-2 w-2 bg-paper' : 'h-3.5 w-3.5 rounded-full bg-red-solid'} />
    </span>
  )
}

/** Degrees at both ends of the ruler, and its length. */
const UP = 10
const DOWN = -90
const LONG = 118
/**
 * Camera angle. Press or drag on the ruler: the order leaves on release. On the
 * ground it leaves too, and the core answers why the camera does not move.
 */
function Gimbal({ can, target }: { can: boolean; target: number }) {
  const angle = slice('motion').value.gimbal
  const draft = useSignal<number | null>(null)
  const ruler = useRef<HTMLDivElement>(null)
  const wanted = draft.value ?? target
  const shown = draft.value ?? angle ?? target
  const y = (degrees: number) => (clamp(UP - degrees, 0, UP - DOWN) / (UP - DOWN)) * LONG
  const move = (event: PointerEvent) => {
    const box = ruler.current?.getBoundingClientRect()
    if (!box) return
    const part = clamp((event.clientY - box.top - 8) / (box.height - 16), 0, 1)
    const angle = Math.round(UP - part * (UP - DOWN))
    // A degree is a pixel here: level and straight down pull the finger in.
    draft.value = [0, DOWN].find((mark) => Math.abs(mark - angle) < 5) ?? angle
  }
  return (
    <div class="flex flex-col items-center gap-1 border-line border-t pt-3 pb-2 short:hidden">
      <Num value={`${figure(shown)}°`} class="text-d1" />
      <div
        ref={ruler}
        class={cx('h-33 w-full touch-none compact:h-24 tight:h-20', !can && 'opacity-40')}
        role="slider"
        aria-label={t('Cámara')}
        aria-valuemin={DOWN}
        aria-valuemax={UP}
        aria-valuenow={Math.round(shown)}
        aria-disabled={!can}
        tabIndex={-1}
        onPointerDown={(event) => {
          event.currentTarget.setPointerCapture(event.pointerId)
          move(event)
        }}
        onPointerMove={(event) => draft.value != null && move(event)}
        onLostPointerCapture={() => {
          if (draft.value != null) ask('gimbal', { target: draft.value })
          draft.value = null
        }}
      >
        <svg class="h-full w-full" viewBox={`0 -8 104 ${LONG + 16}`} aria-hidden="true">
          <path d={`M44 0V${LONG}`} stroke="var(--color-line-2)" stroke-width="2" />
          <path d={`M44 ${y(0)}V${y(shown)}`} stroke="var(--color-paper)" stroke-width="2" />
          {[0, 30, 60, 90].map((mark) => (
            <g key={mark}>
              <path d={`M54 ${y(-mark)}h8`} stroke="var(--color-paper-3)" />
              <text x="67" y={y(-mark) + 4} class="fill-paper-3 text-xs">
                {mark}
              </text>
            </g>
          ))}
          {Math.abs(wanted - shown) > 2 && <path d={`M34 ${y(wanted)}h20`} stroke="var(--color-paper-2)" />}
          <rect x="32" y={y(shown) - 7} width="24" height="14" fill="var(--color-paper)" />
        </svg>
      </div>
    </div>
  )
}

export function RightRail() {
  const { photo, record, capture, stream, vision, gimbal } = slice('deck').value
  if (!photo && !record && !capture && !stream && !vision && !gimbal) return null
  return (
    <div class={cx(RAIL, 'right-3 tight:[&>button]:h-12')} role="toolbar" aria-label={t('Cámara')}>
      {record && (
        <Cell
          act={record.on ? { ...record, label: clock(record.since) } : record}
          order="record"
          args={{ on: !record.on }}
          glyph={<Record on={record.on} />}
          pressed={record.on}
          rule={false}
        />
      )}
      {photo && <Cell act={photo} order="photo" icon="camera" rule={!!record} />}
      {vision && (
        <Cell
          act={vision}
          order="vision"
          args={{ on: !vision.on }}
          icon={vision.on ? 'scan-eye' : 'scan'}
          pressed={vision.on}
        />
      )}
      {capture && <Cell act={capture} order="capture" icon="video" pressed={capture.on} />}
      {stream && <Cell act={stream} order="stream" icon="radio" pressed={stream.on} />}
      {gimbal && <Gimbal {...gimbal} />}
    </div>
  )
}
