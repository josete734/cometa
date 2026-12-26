import { useComputed } from '@preact/signals'
import { slice } from '../bridge/client'
import type { Reading } from '../bridge/types'
import { TEXT } from '../kit/layout'
import { Num } from '../kit/Num'
import { Thread } from '../kit/Thread'
import { cx, figure } from '../lib/format'
import { msg, t } from '../lib/t'

/** One stick: what is being sent to the aircraft right now. */
function Stick({ side }: { side: 0 | 2 }) {
  const motion = slice('motion')
  const at = useComputed(() => {
    const [x = 0, y = 0] = motion.value.sticks.slice(side, side + 2)
    return `translate(${x * 11} ${-y * 11})`
  })
  return (
    <svg class="size-9.5 compact:size-8" viewBox="0 0 34 34" aria-hidden="true">
      <path d="M8 1h25v25l-7 7H1V8z" fill="none" stroke="var(--color-line-2)" />
      <path d="M17 6v22M6 17h22" stroke="var(--color-line)" />
      <rect x="14" y="14" width="6" height="6" fill="var(--color-paper)" transform={at} />
    </svg>
  )
}

const READINGS: Record<Reading, { label: string; unit: string; digits: number; plus?: boolean }> = {
  height: { label: msg('Altura'), unit: 'm', digits: 1 },
  speed: { label: msg('Velocidad'), unit: 'km/h', digits: 1 },
  climb: { label: msg('Vertical'), unit: 'm/s', digits: 1, plus: true },
  distance: { label: msg('Distancia'), unit: 'm', digits: 0 },
  throttle: { label: msg('Gas'), unit: '%', digits: 0 },
}

function Figure({ kind }: { kind: Reading }) {
  const motion = slice('motion')
  const { label, unit, digits, plus } = READINGS[kind]
  // Past a kilometre the metres stop mattering.
  const far = useComputed(() => kind === 'distance' && (motion.value.distance ?? 0) >= 1000)
  const text = useComputed(() => {
    const value = motion.value[kind]
    return far.value ? figure((value ?? 0) / 1000, 2) : figure(value, digits, plus)
  })
  const name = kind === 'height' ? slice('flight').value.heightLabel : t(label)
  const sim = slice('flight').value.source === 'sim'
  return (
    <div
      class={cx(
        'flex min-w-0 items-center gap-2.5 compact:gap-2',
        sim && 'max-[920px]:grid max-[920px]:grid-cols-[auto_1fr] max-[920px]:gap-x-1.5 max-[920px]:gap-y-0',
      )}
    >
      {/* Room for 00,0: neither the comma nor the name moves when a digit or the sign comes and goes. */}
      <Num
        value={text.value}
        class={cx('min-w-[1.75em] justify-end text-d3 compact:text-d2', sim && 'max-[920px]:justify-start')}
      />
      <span class={cx('grid text-paper-2 text-sm compact:text-xs', sim && 'max-[920px]:contents')}>
        <span class={cx('truncate', sim && 'max-[920px]:col-span-2 max-[920px]:row-start-1')}>{name}</span>
        <span class={sim ? 'max-[920px]:self-end max-[920px]:pb-1' : undefined}>
          {far.value ? 'km' : unit}
        </span>
      </span>
    </div>
  )
}

function Battery() {
  const { battery, source } = slice('flight').value
  const sim = source === 'sim'
  const percent = battery?.percent ?? null
  const low = battery && !battery.stale && (battery.tone === 'warn' || battery.tone === 'danger')
  const color = !battery || battery.stale ? 'text-paper-3' : low ? TEXT[battery.tone] : 'text-paper'
  // The simulated 1S pack exposes sag under load. Keep the charge bar too.
  const byVolts = (percent == null || battery?.byVolts) && battery?.volts != null
  return (
    <div
      class={cx(
        'flex items-center gap-2.5 compact:gap-2',
        sim && 'max-[920px]:grid max-[920px]:grid-cols-[auto_auto] max-[920px]:gap-x-1.5 max-[920px]:gap-y-0',
      )}
    >
      {percent != null && (
        <span
          class={cx(
            'cut h-4 w-27 bg-plate-3 [--cut:4px] compact:w-16 max-[700px]:hidden',
            sim && 'max-[920px]:hidden',
          )}
          role="img"
          aria-label={`${t('Batería')} ${percent} %`}
        >
          <span
            class={cx('absolute inset-y-0 left-0 bg-current', color)}
            style={{ width: `${Math.max(percent, 0)}%` }}
          />
        </span>
      )}
      <Num
        value={byVolts ? figure(battery.volts, 2) : figure(percent)}
        class={cx('text-d3 compact:text-d2', color)}
      />
      <span class={cx('grid text-paper-2 text-sm compact:text-xs', sim && 'max-[920px]:contents')}>
        <span class={sim ? 'max-[920px]:col-span-2 max-[920px]:row-start-1' : undefined}>{t('Batería')}</span>
        <span class={sim ? 'max-[920px]:self-end max-[920px]:pb-1' : undefined}>{byVolts ? 'V' : '%'}</span>
      </span>
    </div>
  )
}

/** The instruments. Their upper edge is the thread: the height of this flight so far. */
export function Strip() {
  const trace = slice('trace').value
  const { readings } = slice('flight').value
  return (
    <footer class="relative z-10 h-20 bg-night compact:h-15">
      <Thread
        trace={trace}
        solid="#000"
        class="pointer-events-none absolute inset-x-0 -top-8.5 h-11 w-full compact:-top-6.5 compact:h-8"
      />
      <div class="absolute inset-x-4 top-2 bottom-0 flex items-center gap-5 compact:inset-x-3 compact:top-1 compact:gap-3">
        <div
          class="flex w-26 shrink-0 gap-2.5 compact:w-21 compact:gap-2 max-[700px]:hidden"
          role="img"
          aria-label={t('Mandos')}
        >
          <Stick side={0} />
          <Stick side={2} />
        </div>
        <div
          class="grid min-w-0 flex-1 items-center gap-5 compact:gap-3"
          style={{ gridTemplateColumns: `repeat(${readings.length}, minmax(0, 1fr))` }}
        >
          {readings.map((kind) => (
            <Figure key={kind} kind={kind} />
          ))}
        </div>
        <Battery />
      </div>
    </footer>
  )
}
