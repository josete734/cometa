import { useComputed } from '@preact/signals'
import { useState } from 'preact/hooks'
import { ask, slice } from '../bridge/client'
import type { Flight, Reading } from '../bridge/types'
import { Icon } from '../kit/Icon'
import { TEXT } from '../kit/layout'
import { Num } from '../kit/Num'
import { Thread } from '../kit/Thread'
import { clock, cx, figure } from '../lib/format'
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
  const flight = slice('flight')
  const sim = flight.value.source === 'sim'
  // Past a kilometre the metres stop mattering.
  const far = useComputed(() => kind === 'distance' && (motion.value.distance ?? 0) >= 1000)
  const text = useComputed(() => {
    const value = motion.value[kind]
    const manual =
      kind === 'throttle' && flight.value.source === 'sim' && flight.value.readings.includes('climb')
    return far.value ? figure((value ?? 0) / 1000, 2) : figure(value, manual ? 1 : digits, plus)
  })
  const name = kind === 'height' ? slice('flight').value.heightLabel : t(label)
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

/** What the percentage does not say. Every cell stays in place when its reading is missing. */
function Power() {
  const { battery, source, power } = slice('flight').value
  if (!power) return null
  const elrs = source === 'elrs'
  return (
    <>
      <div class="grid shrink-0 grid-flow-col grid-rows-2 gap-x-3 text-right font-medium text-sm tabular-nums compact:gap-x-2 compact:text-xs">
        {elrs && (
          <>
            <span class={battery ? TEXT[battery.tone] : undefined}>{figure(battery?.volts, 1)} V</span>
            <span class={power.high ? TEXT.danger : undefined}>{figure(power.amps, 1)} A</span>
            <span class="text-paper-2">{figure(power.mah)} mAh</span>
          </>
        )}
        {power.still || power.offline ? (
          <span
            title={power.offline ? t('P1 · Unidad aérea desconectada') : t('Imagen sin cambios')}
            class={cx('inline-flex items-center gap-1', power.hot || power.offline ? TEXT.danger : TEXT.warn)}
          >
            P1 <Icon name="video-off" size={16} />
            <span class="sr-only">
              {power.offline ? t('P1 · Unidad aérea desconectada') : t('Imagen sin cambios')}
            </span>
          </span>
        ) : (
          power.temp != null && (
            <span class={power.hot ? TEXT.danger : 'text-paper-2'}>P1 {power.temp} °C</span>
          )
        )}
      </div>
      {elrs && (
        <div class="flex items-center gap-2.5 compact:gap-2" title={t('Hasta la reserva del 20 %')}>
          <Num
            value={clock(power.seconds)}
            class={cx(
              'min-w-[2.2em] justify-end text-d3 compact:text-d2',
              power.seconds == null ? 'text-paper-3' : power.seconds < 60 && TEXT.warn,
            )}
          />
          <span class="grid text-paper-2 text-sm compact:text-xs">
            <span>{t('Autonomía')}</span>
            <span>min</span>
          </span>
        </div>
      )}
    </>
  )
}

function Battery() {
  const { battery, source, power } = slice('flight').value
  const sim = source === 'sim'
  const percent = battery?.percent ?? null
  const low = battery && !battery.stale && (battery.tone === 'warn' || battery.tone === 'danger')
  const color = !battery || battery.stale ? 'text-paper-3' : low ? TEXT[battery.tone] : 'text-paper'
  // The simulated 1S pack exposes sag under load. Keep the charge bar too.
  const byVolts = (percent == null || battery?.byVolts) && battery?.volts != null
  return (
    <div
      title={battery?.estimated ? t('Estimación por consumo') : undefined}
      class={cx(
        'flex items-center gap-2.5 compact:gap-2',
        sim && 'max-[920px]:grid max-[920px]:grid-cols-[auto_auto] max-[920px]:gap-x-1.5 max-[920px]:gap-y-0',
      )}
    >
      {percent != null && (
        <span
          class={cx(
            'cut h-4 w-27 bg-plate-3 [--cut:4px] compact:w-16 max-[700px]:hidden',
            (sim || power) && 'max-[920px]:hidden',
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
        value={byVolts ? figure(battery.volts, 2) : `${battery?.estimated ? '≈' : ''}${figure(percent)}`}
        class={cx('text-d3 compact:text-d2', color)}
      />
      <span class={cx('grid text-paper-2 text-sm compact:text-xs', sim && 'max-[920px]:contents')}>
        <span class={sim ? 'max-[920px]:col-span-2 max-[920px]:row-start-1' : undefined}>{t('Batería')}</span>
        <span class={sim ? 'max-[920px]:self-end max-[920px]:pb-1' : undefined}>{byVolts ? 'V' : '%'}</span>
      </span>
    </div>
  )
}

type VisualMotion = NonNullable<Flight['motion']>

/** Only the simulator can supply a lateral ground speed. The visual estimate has no scale. */
function referenceSpeed(speed: number | null) {
  if (speed == null || !Number.isFinite(speed)) return '—'
  const magnitude = figure(Math.abs(speed), 2)
  if (Math.abs(speed) < 0.005) return `${magnitude} m/s`
  return speed > 0 ? t('~ m/s hacia la derecha', magnitude) : t('~ m/s hacia la izquierda', magnitude)
}

function MotionProgress({ progress }: Pick<VisualMotion, 'progress'>) {
  return (
    <div
      data-motion-progress
      class="flex min-h-4 flex-wrap justify-between gap-x-2 text-paper-2 text-xs tabular-nums"
    >
      {progress && (
        <>
          <span>
            {t('Pares de imágenes')} {progress[0].join('/')}
          </span>
          <span>IMU {progress[1].join('/')}</span>
          <span>{progress[2].join('/')} ms</span>
        </>
      )}
    </div>
  )
}

function SimMotion({ motion }: { motion: VisualMotion }) {
  const label = t('Ver movimiento')
  return (
    <>
      <button
        type="button"
        aria-label={label}
        title={label}
        aria-pressed={motion.on}
        class={cx(
          'cut cut-8 flex min-h-11 min-w-11 shrink-0 items-center justify-center gap-2 px-3 font-medium text-sm',
          motion.on ? 'bg-paper text-ink hover:bg-paper-2' : 'bg-plate-2 hover:bg-plate-3',
        )}
        onClick={() => ask('sim.flow', { on: !motion.on })}
      >
        <Icon name="eye" />
        <span class="max-[1239px]:hidden">{label}</span>
      </button>
      {motion.on && (
        <section
          aria-label={label}
          class="pointer-events-none absolute bottom-full left-1/2 mb-16 w-90 -translate-x-1/2 tight:right-26 tight:mb-17 tight:left-auto tight:max-w-[calc(100vw-392px)] tight:translate-x-0"
        >
          <div class="cut edge grid gap-2 bg-plate px-4 py-3 text-sm tight:gap-1 tight:px-3 tight:py-2">
            <p class="text-paper-2 text-xs">
              {motion.autoBrake
                ? t('Freno visual · Solo simulador')
                : t('Movimiento visual · Sin corrección automática')}
            </p>
            <p role="status" class={cx('font-medium', motion.side && 'text-ice')}>
              {motion.state}
            </p>
            <MotionProgress progress={motion.progress} />
            <p class="flex flex-wrap items-baseline justify-between gap-x-2 border-line border-t pt-1.5">
              <span class="text-paper-2 text-xs">{t('Referencia SIM')}</span>
              <span class="font-semibold tabular-nums">{referenceSpeed(motion.truth)}</span>
            </p>
            <button
              type="button"
              aria-pressed={motion.autoBrake}
              aria-describedby="flow-brake-help"
              class={cx(
                'cut cut-6 pointer-events-auto flex min-h-11 items-center justify-center gap-2 px-2 font-semibold',
                motion.autoBrake ? 'bg-paper text-ink hover:bg-paper-2' : 'bg-plate-2 hover:bg-plate-3',
              )}
              onClick={() => ask('sim.flowBrake', { on: !motion.autoBrake })}
            >
              <Icon name={motion.autoBrake ? 'circle-check' : 'square'} size={18} />
              {t('Freno visual en SIM')}
            </button>
            <p id="flow-brake-help" class="text-paper-2 text-xs">
              {t('Frena una vez si la imagen y la velocidad simulada coinciden. Tú controlas el gas.')}
            </p>
          </div>
        </section>
      )}
    </>
  )
}

/** A local display switch only. No bridge command, flight focus change or trim. */
function Level({ data, motion }: { data: NonNullable<Flight['level']>; motion: Flight['motion'] }) {
  const [open, setOpen] = useState(false)
  const [roll, pitch] = data.angles ?? [0, 0]
  // The dot follows bank (right wing down = right) and nose-up (up).
  const scale = 27 / Math.max(6, Math.hypot(roll, pitch))
  const label = open ? t('Ocultar nivel') : t('Ver nivel')
  return (
    <>
      <button
        type="button"
        class={cx(
          'cut cut-8 flex min-h-11 shrink-0 items-center gap-2 bg-plate-2 px-4 font-medium hover:bg-plate-3 compact:px-3 compact:text-sm',
          data.warn && 'text-amber',
        )}
        aria-expanded={open}
        onClick={() => setOpen(!open)}
      >
        <svg viewBox="0 0 24 24" class="size-5" aria-hidden="true">
          <circle cx="12" cy="12" r="9" stroke="currentColor" fill="none" stroke-width="1.5" />
          <path d="M1 12h7l4 3 4-3h7M12 1v5" stroke="currentColor" fill="none" stroke-width="1.5" />
        </svg>
        {label}
      </button>
      {open && (
        <section
          aria-label={t('Inclinación según la placa')}
          class="pointer-events-none absolute bottom-full left-1/2 mb-3 w-90 max-w-[calc(100vw-250px)] -translate-x-1/2"
        >
          <div class="cut edge grid gap-2 bg-plate px-4 py-3 text-sm">
            <p class="font-medium text-paper-2">{t('Inclinación según la placa')}</p>
            <div class="flex items-center gap-4">
              <svg viewBox="0 0 72 72" class="size-18 shrink-0" aria-hidden="true">
                <circle cx="36" cy="36" r="32" fill="var(--color-night)" stroke="var(--color-line-2)" />
                <path d="M4 36h64M36 4v64" stroke="var(--color-line-2)" />
                <circle cx="36" cy="36" r="5" stroke="var(--color-paper-3)" fill="none" />
                {data.angles && (
                  <circle
                    cx={36 + roll * scale}
                    cy={36 - pitch * scale}
                    r="4"
                    fill="currentColor"
                    class={data.warn ? 'text-amber' : 'text-paper'}
                  />
                )}
              </svg>
              <dl class="grid flex-1 grid-cols-[1fr_auto] items-center gap-x-2 gap-y-1">
                {[t('Alabeo'), t('Cabeceo')].map((name, i) => (
                  <div class="contents" key={name}>
                    <dt>{name}</dt>
                    <dd class="text-right font-semibold text-lg tabular-nums">
                      {data.angles ? `${figure(data.angles[i], 1, true)}°` : '—'}
                    </dd>
                  </div>
                ))}
              </dl>
            </div>
            <p role="status" class={cx('font-semibold', data.warn && 'text-amber')}>
              {data.state}
            </p>
            <p class="text-paper-3 text-xs">
              {t('El nivel no indica si te desplazas. El gas sigue en tus manos.')}
            </p>
            {motion && !motion.simulated && (
              <div class="grid gap-1 border-line border-t pt-2">
                <p role="status">
                  <span class="text-paper-2">{t('Según el vídeo')} · </span>
                  <span class={cx('font-medium', motion.side && 'text-ice')}>{motion.state}</span>
                </p>
                <MotionProgress progress={motion.progress} />
              </div>
            )}
          </div>
        </section>
      )}
    </>
  )
}

/** The instruments. Their upper edge is the thread: the height of this flight so far. */
export function Strip() {
  const trace = slice('trace').value
  const { readings, level, motion, source } = slice('flight').value
  const simMotion = source === 'sim' && motion?.simulated ? motion : null
  return (
    <footer class="relative z-10 h-20 bg-night compact:h-15">
      <Thread
        trace={trace}
        solid="#000"
        class="pointer-events-none absolute inset-x-0 -top-8.5 h-11 w-full compact:-top-6.5 compact:h-8"
      />
      <div class="absolute inset-x-4 top-2 bottom-0 flex items-center gap-5 compact:inset-x-3 compact:top-1 compact:gap-3">
        <div
          class={cx(
            'flex w-26 shrink-0 gap-2.5 compact:w-21 compact:gap-2 max-[700px]:hidden',
            simMotion && 'max-[1239px]:hidden',
          )}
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
        {source === 'elrs' && level && <Level data={level} motion={motion} />}
        {simMotion && <SimMotion motion={simMotion} />}
        <Power />
        <Battery />
      </div>
    </footer>
  )
}
