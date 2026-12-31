import { type Signal, useSignal } from '@preact/signals'
import { useState } from 'preact/hooks'
import relief from '../assets/relief.svg'
import { ask, leaving, linked, slice, useSlice } from '../bridge/client'
import type { Act } from '../bridge/types'
import { Steps } from '../connect/Steps'
import type { Connect } from '../connect/types'
import { Button, Choices } from '../kit/controls'
import { Icon, type IconName } from '../kit/Icon'
import { Fact, Note, TEXT } from '../kit/layout'
import { Progress } from '../kit/lists'
import { Num } from '../kit/Num'
import { bytes, cx, figure, NONE } from '../lib/format'
import { msg, t } from '../lib/t'
import { Board } from './Board'
import { Sticks } from './Sticks'
import type { Bench, Check, Evidence } from './types'

type Tab = 'summary' | 'axes' | 'rc' | 'failsafe' | 'blackbox'

const SUMMARY = { id: 'summary', name: msg('Resumen'), icon: 'list' } as const
const TABS: readonly { id: Tab; name: string; icon: IconName }[] = [
  SUMMARY,
  { id: 'axes', name: msg('Ejes'), icon: 'move' },
  { id: 'rc', name: msg('Receptor'), icon: 'radio' },
  { id: 'failsafe', name: msg('Failsafe'), icon: 'shield' },
  { id: 'blackbox', name: msg('Caja negra'), icon: 'box' },
]

const FAILSAFE = {
  idle: msg('Sin probar'),
  running: msg('En curso'),
  passed: msg('Superada en la mesa'),
  failed: msg('Fallado'),
  unsure: msg('Sin concluir'),
} as const

/** How each part is going, in two words, under its name. */
function status(tab: Tab, bench: Bench): string {
  if (bench.waiting) return NONE
  switch (tab) {
    case 'summary':
      return bench.verdict
    case 'axes':
      if (bench.axes.state === 'done') return t('~ de 6 bien', bench.axes.passed)
      return bench.axes.state === 'running' ? t('En curso') : t('Sin probar')
    case 'rc':
      if (!bench.rc.channels.length) return NONE
      if (bench.rc.lost === null) return t('Sin confirmar')
      if (bench.rc.lost) return t('Sin emisora')
      if (bench.rc.alerts.length > 1) return t('~ cosas por revisar', bench.rc.alerts.length)
      return bench.rc.alerts.length ? t('1 cosa por revisar') : t('En vivo')
    case 'failsafe':
      return t(FAILSAFE[bench.failsafe.state])
    case 'blackbox':
      if (bench.blackbox.supported === false) return t('No tiene')
      return bytes(bench.blackbox.used)
  }
}

/** Pretend screens can open on any part: `&tab=rc`. */
const opening = (): Tab =>
  (import.meta.env.DEV && (new URLSearchParams(location.search).get('tab') as Tab | null)) || 'summary'

/** The page of the flight controller on the cable: its drawing, held like the real one, and what it says. */
export default function BenchPage({ connect }: { connect: Connect }) {
  const bench = useSlice('bench')
  const [selected, setTab] = useState<Tab>(opening)
  if (!bench) return <main class="flex-1" />
  // The other tabs can ask the pilot to move the board or switch on the radio.
  const pending = bench.level.state === 'pending'
  const tab = pending ? 'summary' : selected
  const Panel = PANELS[tab]
  return (
    <main class="flex min-w-0 flex-1 flex-col">
      <div class="flex min-h-0 flex-1">
        <Stage bench={bench} tab={tab} />
        <section
          aria-label={t('Banco USB')}
          class="flex w-116 shrink-0 flex-col border-line border-l bg-night compact:w-100 tight:w-80"
        >
          <header class="flex items-start gap-4 px-8 pt-8 pb-4 compact:px-6 compact:pt-4 compact:pb-3 tight:px-5">
            <div class="min-w-0 flex-1">
              <h1
                class="display line-clamp-2 break-all text-d3 compact:text-d2 tight:text-d1"
                title={bench.board ?? undefined}
              >
                {bench.board ?? 'Betaflight'}
              </h1>
              {bench.firmware && <p class="pt-1 text-paper-2">{bench.firmware}</p>}
            </div>
            {connect.stop && <Button onClick={() => ask('connect.stop')}>{connect.stop.label}</Button>}
          </header>
          <p class="px-8 pb-5 text-amber text-sm compact:px-6 tight:px-5">
            {t('Cometa no bloquea el armado. Quita las hélices antes de conectar la batería.')}
          </p>
          {/* A new tab starts at its top. The channels have nothing to focus: the page itself takes the keys. */}
          <div
            key={pending ? 'pending' : tab}
            {...(tab === 'rc' && { tabIndex: 0, role: 'region', 'aria-label': t('Receptor') })}
            class="min-h-0 flex-1 overflow-y-auto px-8 pb-8 compact:px-6 compact:pb-5 tight:px-5"
          >
            {bench.statusStalled && (
              <div class="pb-4" role="status">
                <Note tone="warn" title={t('La placa no confirma si está armada.')}>
                  {t('Si el aviso persiste, vuelve a conectar el USB.')}
                </Note>
              </div>
            )}
            {bench.waiting ? (
              <div class="text-pretty">
                <Note tone="warn" title={bench.waiting}>
                  {t('Vuelve a enchufar el cable. Cometa sigue sola en cuanto la placa conteste.')}
                </Note>
              </div>
            ) : (
              <Panel {...bench} />
            )}
          </div>
        </section>
      </div>
      <Choices
        label={t('Partes del banco')}
        value={tab}
        disabled={pending}
        options={TABS.map((one) => one.id)}
        onChange={setTab}
        class="grid h-24 shrink-0 grid-cols-5 border-line border-t bg-plate compact:h-18"
        each={(_, here) =>
          cx(
            'flex min-w-0 items-center gap-3 border-line border-r px-4 transition-colors last:border-0 compact:px-3 tight:px-2',
            here
              ? 'bg-plate-3 before:absolute before:inset-x-0 before:top-[-1px] before:h-0.75 before:bg-flare'
              : 'text-paper-2 hover:bg-plate-2 hover:text-paper',
          )
        }
      >
        {(id) => {
          const one = TABS.find((tab) => tab.id === id) ?? SUMMARY
          return (
            <>
              <Icon name={one.icon} size={28} class="compact:hidden" />
              <span class="min-w-0">
                <span class="block truncate font-semibold tight:text-sm">{t(one.name)}</span>
                <span class="block text-balance text-paper-2 text-sm tight:text-xs">
                  {status(one.id, bench)}
                </span>
              </span>
            </>
          )
        }}
      </Choices>
    </main>
  )
}

function Stage({ bench, tab }: { bench: Bench; tab: Tab }) {
  const { attitude: at, rc, axes } = bench
  const sticks = tab === 'rc' && rc.channels.length >= 4 && !bench.waiting
  const stick = (i: number) => ((rc.channels[i]?.us ?? 1500) - 1500) / 500
  // MSP_RC comes as roll, pitch, yaw, throttle. Where each sits depends on the radio's mode.
  const [roll, pitch, yaw, gas] = [stick(0), stick(1), stick(2), stick(3)]
  const first = rc.mode === 1
  return (
    <div class="relative flex min-w-0 flex-1 flex-col overflow-hidden">
      <img src={relief} alt="" class="absolute inset-0 h-full w-full object-cover" />
      <div class="relative flex min-h-0 flex-1 items-center justify-center p-6 compact:p-3">
        {sticks ? (
          <div class={cx('w-full', rc.lost !== false && 'opacity-40')}>
            <Sticks
              left={[yaw, first ? pitch : gas]}
              right={[roll, first ? gas : pitch]}
              names={
                first
                  ? [t('Cabeceo y guiñada'), t('Gas y alabeo')]
                  : [t('Gas y guiñada'), t('Cabeceo y alabeo')]
              }
            />
          </div>
        ) : (
          <Board at={at} axes={tab === 'axes' && !bench.waiting ? axes : undefined} dim={!!bench.waiting} />
        )}
      </div>
      <dl class="relative grid grid-cols-3 gap-3 px-8 pb-6 compact:px-5 compact:pb-4 tight:gap-1 tight:px-3">
        <Angle label={t('Cabeceo')} value={at?.pitch} />
        <Angle label={t('Alabeo')} value={at?.roll} />
        <Angle label={t('Rumbo')} value={at?.yaw} digits={0} />
      </dl>
    </div>
  )
}

function Angle({ label, value, digits = 1 }: { label: string; value?: number; digits?: number }) {
  return (
    <div class="flex min-w-0 flex-col-reverse items-center">
      <dt class="max-w-full truncate text-paper-2 text-sm tight:text-xs">{label}</dt>
      <dd>
        <Num value={value == null ? NONE : `${figure(value, digits)}°`} class="text-d3 compact:text-d2" />
      </dd>
    </div>
  )
}

const MARKS = {
  warn: { icon: 'triangle-alert', label: msg('Atención') },
  danger: { icon: 'octagon-alert', label: msg('Problema') },
} as const

function Look({ check }: { check: Check }) {
  const mark = MARKS[check.tone === 'danger' ? 'danger' : 'warn']
  return (
    <li class="flex gap-3 border-line border-b py-3.5">
      <span class={cx('pt-0.5', TEXT[check.tone])}>
        <Icon name={mark.icon} />
        <span class="sr-only">{t(mark.label)}</span>
      </span>
      <div class="grid min-w-0 gap-1">
        <h2 class="font-semibold">{check.title}</h2>
        <p class="text-paper-2">{check.why}</p>
        {check.action && <p>{check.action}</p>}
        <Flags check={check} />
        {check.value && <p class="break-words text-paper-3 text-sm tabular-nums">{check.value}</p>}
      </div>
    </li>
  )
}

function Flags({ check }: { check: Check }) {
  if (!check.flags.length) return null
  return (
    <ul class="grid gap-1.5 py-1">
      {check.flags.map((flag) => (
        <li key={flag.name} class="text-sm">
          <span class={cx('font-mono', TEXT[flag.tone])}>{flag.name}</span>
          <span class="text-paper-2"> {flag.why}</span>
        </li>
      ))}
    </ul>
  )
}

/** A part that is fine or not looked at: counted, and opened only if wanted. */
function Folded({ title, checks, why }: { title: string; checks: Check[]; why?: boolean }) {
  if (!checks.length) return null
  return (
    <details class="group border-line border-b">
      <summary class="flex h-12 list-none items-center gap-2 font-medium text-paper-2 hover:text-paper">
        <Icon name="chevron-right" size={18} class="transition-transform group-open:rotate-90" />
        {title}
      </summary>
      <ul class="grid gap-2.5 pb-4 pl-6">
        {checks.map((check) => (
          <li key={check.id} class="min-w-0">
            <span class="block font-medium">{check.title}</span>
            <span class="block break-words text-paper-2 text-sm">
              {why ? check.why : check.value || check.why}
            </span>
            <Flags check={check} />
          </li>
        ))}
      </ul>
    </details>
  )
}

const LEVEL_TONE = {
  checking: 'idle',
  blocked: 'warn',
  ready: 'warn',
  level: 'ok',
  pending: 'info',
  verified: 'ok',
  review: 'warn',
  unknown: 'warn',
} as const

function calibrationTicket(bench: Bench) {
  return linked.value &&
    !leaving.value &&
    !bench.waiting &&
    bench.power.age == null &&
    bench.level.state === 'ready'
    ? bench.level.ticket
    : null
}

type Consent = 'off' | 'confirmed' | 'sent'

/** Recheck the latest slice even if the click beat the next render. */
export function requestCalibration(ticket: string, consent: Signal<Consent>) {
  if (!ticket || consent.peek() !== 'confirmed') return
  const current = ticket === calibrationTicket(slice('bench').peek())
  consent.value = current ? 'sent' : 'off'
  if (current) ask('bench.calibrate', { ticket })
}

/** Mounted only for the lifetime of one offer. The core asks separately before writing. */
function Calibration({ ticket }: { ticket: string }) {
  const consent = useSignal<Consent>('off')
  const checked = consent.value === 'confirmed'
  const sent = consent.value === 'sent'
  return (
    <>
      <label class="relative flex min-h-11 items-start gap-3 py-2 text-sm has-focus-visible:outline-2 has-focus-visible:-outline-offset-2 has-focus-visible:outline-flare">
        <input
          type="checkbox"
          class="sr-only"
          checked={checked}
          disabled={sent}
          onChange={(event) => {
            consent.value = event.currentTarget.checked ? 'confirmed' : 'off'
          }}
        />
        <span
          class={cx(
            'cut cut-6 flex size-6 shrink-0 items-center justify-center',
            checked ? 'bg-paper text-ink' : 'edge bg-plate-3',
          )}
        >
          {checked && <Icon name="check" size={16} />}
        </span>
        {t(
          'He quitado las hélices, desconectado la batería y apagado la emisora. El plano de los motores está horizontal y el cable USB queda holgado.',
        )}
      </label>
      <Button disabled={!checked} busy={sent} onClick={() => requestCalibration(ticket, consent)}>
        {t('Calibrar…')}
      </Button>
    </>
  )
}

function Level({ bench }: { bench: Bench }) {
  const { state, detail, pitch, roll } = bench.level
  const ticket = calibrationTicket(bench)
  return (
    <section class="grid gap-1 border-line border-b py-4">
      <h2 class="font-semibold text-md">{t('Acelerómetro')}</h2>
      <p class={cx('text-sm', TEXT[LEVEL_TONE[state]])} role="status">
        {detail}
      </p>
      {(pitch != null || roll != null) && (
        <p class="flex flex-wrap gap-x-4 text-sm tabular-nums">
          <span>
            {t('Cabeceo')} {pitch == null ? NONE : `${figure(pitch, 1)}°`}
          </span>
          <span>
            {t('Alabeo')} {roll == null ? NONE : `${figure(roll, 1)}°`}
          </span>
        </p>
      )}
      {ticket && <Calibration key={ticket} ticket={ticket} />}
    </section>
  )
}

function Summary(bench: Bench) {
  const { review, good, skipped, power, update, report, tone } = bench
  const old = power.age != null && t('Dato de hace ~ s', figure(power.age))
  return (
    <>
      <p class={cx('display flex items-center gap-3 pb-3 text-d2', tone !== 'idle' && TEXT[tone])}>
        {bench.verdict}
      </p>
      <Button
        kind="primary"
        icon="save"
        class="w-full"
        disabled={!report.can}
        onClick={() => ask('bench.report')}
      >
        {report.label}
      </Button>
      <Level bench={bench} />
      {review.length > 0 && (
        <ul class="pt-2">
          {review.map((check) => (
            <Look key={check.id} check={check} />
          ))}
        </ul>
      )}
      <div class={cx(!review.length && 'pt-3')}>
        <Folded title={t('Comprobaciones bien: ~', good.length)} checks={good} />
        <Folded title={t('Sin comprobar: ~', skipped.length)} checks={skipped} why />
      </div>

      <h2 class="pt-6 font-semibold text-md">{t('Lecturas')}</h2>
      <dl>
        <Fact label={t('Batería')}>
          {power.volts == null
            ? NONE
            : power.cells === 0
              ? t('Sin batería, solo USB')
              : `${figure(power.volts, 2)} V · ${power.cells}S`}
        </Fact>
        <Fact label={t('Consumo')}>
          {power.cells && power.amps != null ? `${figure(power.amps, 2)} A` : NONE}
        </Fact>
        <Fact label={t('Carga del procesador')}>{power.load == null ? NONE : `${figure(power.load)} %`}</Fact>
        <Fact label={t('Temperatura')}>{power.celsius == null ? NONE : `${figure(power.celsius)} °C`}</Fact>
      </dl>
      {old && <p class="pt-2 text-amber text-sm">{old}</p>}

      <h2 class="pt-6 pb-1 font-semibold text-md">{t('Firmware')}</h2>
      <p class={cx('pb-3 text-sm', update.tone === 'idle' ? 'text-paper-2' : TEXT[update.tone])}>
        {update.note}
      </p>
      <Button icon="globe" busy={update.busy} onClick={() => ask('bench.update')}>
        {t('Buscar versiones nuevas')}
      </Button>
      <p class="pt-2 text-paper-3 text-sm">
        {t('Cometa no actualiza la placa: eso se hace en el Configurator.')}
      </p>
      <p class="pt-6 text-paper-3 text-sm tabular-nums">{bench.reads}</p>
    </>
  )
}

function Lead({ title, children }: { title: string; children: preact.ComponentChildren }) {
  return (
    <div class="pb-4">
      <h2 class="display pb-2 text-d2">{title}</h2>
      <p class="text-paper-2">{children}</p>
    </div>
  )
}

/** Starts a guided check, or says why it cannot start now. */
function Start({ start, onClick }: { start: Act; onClick: () => void }) {
  return (
    <div class="grid gap-2 pb-6">
      <Button kind="primary" icon="play" class="w-full" disabled={!start.can} onClick={onClick}>
        {start.label}
      </Button>
      {start.why && <p class="text-paper-2 text-sm">{start.why}</p>}
    </div>
  )
}

type AxesState = Bench['axes']

// The two tilts, nose up/down, and the two turns as seen from behind the aircraft.
function Direction({ index }: { index: number }) {
  const icon = index < 2 ? 'arrow-right' : index < 4 ? 'arrow-up' : 'rotate-ccw'
  const transform = [
    'rotate(25deg)',
    'scaleX(-1) rotate(25deg)',
    'none',
    'rotate(180deg)',
    'scaleX(-1)',
    'none',
  ][index]
  return (
    <span aria-hidden="true" style={{ transform }}>
      <Icon name={icon} size={19} />
    </span>
  )
}

function AxisSteps({ axes }: { axes: AxesState }) {
  return (
    <ol class="divide-y divide-line border-line border-y">
      {axes.steps.map(({ label, state, detail }, i) => {
        const now = state === 'now'
        const passed = state === 'done'
        const unresolved = !!detail && !passed
        const tone = passed
          ? 'text-mint'
          : state === 'failed'
            ? 'text-red'
            : unresolved
              ? 'text-amber'
              : now
                ? 'text-flare'
                : 'text-paper-3'
        const peak = axes.peaks[i] ?? 0
        return (
          <li
            key={label}
            aria-current={now ? 'step' : undefined}
            class={cx(
              'flex min-h-11 items-center gap-3 px-2 py-2 compact:min-h-9 compact:py-1.5',
              now && 'bg-flare/10',
            )}
          >
            <span class={cx('flex shrink-0', tone)}>
              <Direction index={i} />
            </span>
            <div class="min-w-0 flex-1">
              <span class={cx('block font-medium', now ? 'text-paper' : 'text-paper-2')}>{label}</span>
              {unresolved && <span class={cx('block text-sm', tone)}>{detail}</span>}
              {passed && <span class="sr-only">{detail}</span>}
            </div>
            {(passed || (peak > 0 && !!detail)) && (
              <span
                title={t('Máximo en el sentido pedido ~°', peak)}
                class="font-mono text-paper-2 text-sm tabular-nums"
              >
                {peak}°
              </span>
            )}
            <span class={cx('flex w-5 shrink-0 justify-center', tone)}>
              {passed ? (
                <Icon name="check" size={18} />
              ) : unresolved ? (
                <Icon name="triangle-alert" size={17} />
              ) : now ? (
                <span class="size-2 rotate-45 bg-current" />
              ) : (
                <span class="size-2 rotate-45 border border-line-2" />
              )}
            </span>
          </li>
        )
      })}
    </ol>
  )
}

function Guide({ axes }: { axes: AxesState }) {
  const { stage, progress, homeTurn, target, seconds, index } = axes
  const center = stage === 'center'
  const holding = stage === 'hold'
  const wrong = stage === 'reverse' || stage === 'cross'
  const steady = center && !!progress
  const title = center
    ? steady || !index
      ? t('Mantén el dron quieto')
      : t('Vuelve al centro')
    : holding
      ? t('Mantén posición')
      : stage === 'reverse'
        ? t('Responde al revés')
        : stage === 'cross'
          ? t('Se mueve otro eje')
          : (axes.prompt ?? '').replace(/[.。]$/, '')
  const hint = center
    ? homeTurn
      ? homeTurn > 0
        ? t('Gira ~° a la derecha hasta el rumbo inicial.', homeTurn)
        : t('Gira ~° a la izquierda hasta el rumbo inicial.', -homeTurn)
      : t('Déjalo plano y quieto medio segundo.')
    : holding
      ? t('Espera a que se marque el movimiento.')
      : wrong
        ? t('Vuelve al centro y sigue el dibujo.')
        : t('Sigue la silueta y mantén la posición.')
  const tone = center ? 'text-ice' : holding ? 'text-mint' : wrong ? 'text-red' : 'text-flare'
  const percent = Math.round((progress ?? 0) * 100)
  const detail = center || holding || wrong ? `${percent}%` : t('Mínimo ~°', target)
  return (
    <div class="pb-4">
      <div class="flex items-center justify-between gap-2 pb-2 font-medium text-sm">
        <span class={cx('flex items-center gap-2', tone)}>
          {center ? <Icon name="crosshair" size={18} /> : <Direction index={index} />}
          {center ? t('Centro') : t('Paso ~ de ~', index + 1, 6)}
        </span>
        <span class="flex items-center gap-1.5 text-paper-2 tabular-nums">
          {center ? (
            t('Pausa')
          ) : (
            <>
              <Icon name="clock" size={15} />
              {seconds} s
            </>
          )}
        </span>
      </div>
      <div role="status" aria-atomic="true">
        <h2 class="display text-pretty text-d2">{title}</h2>
        <p class="pt-1 text-paper-2 text-sm">{hint}</p>
      </div>
      <div class="flex items-center gap-4 py-3">
        <div
          role="progressbar"
          aria-label={center ? t('Centro') : t('Movimiento')}
          aria-valuemin={0}
          aria-valuemax={100}
          aria-valuenow={percent}
          aria-valuetext={center || holding || wrong ? detail : `${axes.degrees}° · ${detail}`}
          class={cx('relative h-1.5 flex-1 bg-plate-3', tone)}
        >
          <div class="absolute inset-y-0 left-0 bg-current" style={{ width: `${percent}%` }} />
        </div>
        <span class="font-mono text-sm tabular-nums">{detail}</span>
      </div>
      <div class="flex flex-wrap gap-1 text-sm">
        <Button disabled={center} onClick={() => ask('bench.axes', { do: 'skip' })}>
          {t('No responde, saltar')}
        </Button>
        <Button kind="quiet" onClick={() => ask('bench.axes', { do: 'reset' })}>
          {t('Dejar la prueba')}
        </Button>
      </div>
    </div>
  )
}

function Axes({ axes, report }: Bench) {
  const usb = t('La prueba de ejes requiere solo USB, sin batería.')
  const start =
    !axes.interrupted && !axes.start.can && axes.start.why === usb ? { ...axes.start, why: null } : axes.start
  const done = axes.state === 'done'
  const passed = axes.passed === 6
  return (
    <>
      {axes.state === 'running' ? (
        <Guide axes={axes} />
      ) : (
        <>
          {done ? (
            <h2 aria-live="polite" class={cx('display pb-4 text-d2', passed ? 'text-mint' : 'text-paper')}>
              {t('~ de 6 movimientos bien', axes.passed)}
            </h2>
          ) : (
            <Lead title={t('¿Responde hacia donde toca?')}>
              {axes.interrupted
                ? t('Prueba interrumpida. Comprueba el estado de la placa antes de repetirla.')
                : axes.start.can
                  ? t('Solo USB, sin batería. Sigue la silueta y vuelve al centro entre movimientos.')
                  : usb}
            </Lead>
          )}
          <Start start={start} onClick={() => ask('bench.axes', { do: 'start' })} />
        </>
      )}
      <AxisSteps axes={axes} />
      {done && (
        <Button icon="save" class="mt-4 w-full" disabled={!report.can} onClick={() => ask('bench.report')}>
          {report.label}
        </Button>
      )}
    </>
  )
}

/** Where a channel is along its bar, from 900 to 2100 µs. */
const along = (us: number) => Math.min(100, Math.max(0, (us - 900) / 12))

function Receiver({ rc }: Bench) {
  if (!rc.channels.length)
    return <Lead title={t('Sin canales')}>{t('La placa todavía no ha dado los canales del receptor.')}</Lead>
  return (
    <>
      {rc.lost === null ? (
        <Lead title={t('Sin confirmar')}>
          {t('Se leen los canales, pero la placa no confirma el estado del enlace.')}
        </Lead>
      ) : rc.lost ? (
        <Lead title={t('No llega la emisora')}>
          {t('Es normal si está apagada o sin enlazar. Enciéndela para ver los canales moverse.')}
        </Lead>
      ) : (
        <Lead title={t('Mueve la emisora')}>
          {t('Cada barra tiene que seguir a su palanca o a su interruptor.')}{' '}
          {t('Lleva alabeo, cabeceo y guiñada hasta los topes y suéltalos; el gas, abajo.')}
        </Lead>
      )}
      {rc.alerts.length > 0 && (
        <ul class="grid gap-2 pb-4">
          {rc.alerts.map((alert) => (
            <li key={alert}>
              <Note tone="warn" title={alert} />
            </li>
          ))}
        </ul>
      )}
      <ul class={cx('grid', rc.lost !== false && 'text-paper-3')}>
        {rc.channels.map((channel) => (
          <li
            key={channel.name}
            class="grid grid-cols-[96px_1fr_48px] items-center gap-3 border-line border-b py-1.5"
          >
            <span class="min-w-0">
              <span class="block truncate font-medium">{channel.name}</span>
              {channel.does && (
                <span class="block break-words text-paper-2 text-xs">{channel.does.toLowerCase()}</span>
              )}
            </span>
            <span class="relative h-3 bg-plate-2" aria-hidden="true">
              <span
                class={cx('absolute inset-y-0 left-0', rc.lost !== false ? 'bg-line-2' : 'bg-paper')}
                style={{ width: `${along(channel.us)}%` }}
              />
              <span class="absolute -inset-y-1 left-1/2 w-px bg-paper-3" />
              {channel.min != null && channel.max != null && (
                <span
                  class="absolute -bottom-1 h-0.5 bg-flare"
                  style={{ left: `${along(channel.min)}%`, right: `${100 - along(channel.max)}%` }}
                />
              )}
            </span>
            <span class="text-right text-sm tabular-nums">{channel.us}</span>
          </li>
        ))}
      </ul>
      {rc.sticks.length > 0 && (
        <>
          <h2 class="pt-6 font-semibold text-md">{t('Palancas')}</h2>
          <dl>
            {rc.sticks.map((stick) => (
              <Fact key={stick.label} label={stick.label}>
                <span class="block text-balance">{stick.detail.replace(' · ', '\u00a0· ')}</span>
              </Fact>
            ))}
          </dl>
          <p class="pt-2 pb-4 text-paper-3 text-sm tabular-nums">{rc.quality}</p>
          <Button icon="rotate-ccw" onClick={() => ask('bench.radio', { do: 'reset' })}>
            {t('Medir de nuevo')}
          </Button>
        </>
      )}
    </>
  )
}

const SEEN = {
  seen: { icon: 'check', label: msg('Visto'), tone: 'ok' },
  missing: { icon: 'minus', label: msg('Sin ver'), tone: 'idle' },
  wrong: { icon: 'octagon-alert', label: msg('Mal'), tone: 'danger' },
} as const

function Seen({ evidence }: { evidence: Evidence[] }) {
  return (
    <ul>
      {evidence.map((one) => {
        const mark = SEEN[one.state]
        return (
          <li key={one.label} class="flex gap-3 border-line border-b py-2.5">
            <span class={cx('pt-0.5', TEXT[mark.tone])}>
              <Icon name={mark.icon} />
            </span>
            <span class="min-w-0 flex-1">
              <span class="block font-medium">{one.label}</span>
              {one.detail && <span class="block text-paper-2 text-sm tabular-nums">{one.detail}</span>}
            </span>
            <span class={cx('pt-0.5 text-sm', TEXT[mark.tone])}>{t(mark.label)}</span>
          </li>
        )
      })}
    </ul>
  )
}

function Failsafe({ failsafe }: Bench) {
  return (
    <>
      <div class="pb-4">
        <h2 class={cx('display pb-2 text-d2', failsafe.tone !== 'idle' && TEXT[failsafe.tone])}>
          {failsafe.title}
        </h2>
        <p class="text-paper-2" role="status">
          {failsafe.detail}
        </p>
      </div>
      {failsafe.state === 'running' ? (
        <Button class="mb-6" onClick={() => ask('bench.failsafe', { do: 'reset' })}>
          {t('Dejar la prueba')}
        </Button>
      ) : (
        <Start start={failsafe.start} onClick={() => ask('bench.failsafe', { do: 'start' })} />
      )}
      {failsafe.evidence.length > 0 ? (
        <Seen evidence={failsafe.evidence} />
      ) : (
        <Steps steps={failsafe.steps} />
      )}
    </>
  )
}

function Blackbox({ blackbox }: Bench) {
  if (blackbox.supported == null) return <Lead title={t('Leyendo la placa')}>{t('Un momento.')}</Lead>
  if (!blackbox.supported)
    return <Lead title={t('Sin caja negra')}>{t('Esta placa no tiene memoria para grabar los vuelos.')}</Lead>
  const { used, total, start } = blackbox
  const full = used != null && total ? used / total : 0
  return (
    <>
      <p class="display text-d3 tabular-nums">{bytes(used)}</p>
      <p class="pb-3 text-paper-2">{t('grabados de ~', bytes(total))}</p>
      <div class="mb-5 h-2 bg-plate-2" aria-hidden="true">
        <div
          class={cx('h-full', full >= 1 ? 'bg-red' : full >= 0.75 ? 'bg-amber' : 'bg-paper')}
          style={{ width: `${Math.min(1, full) * 100}%` }}
        />
      </div>
      {full >= 0.75 && (
        <div class="pb-4">
          <Note
            tone={full >= 1 ? 'danger' : 'warn'}
            title={full >= 1 ? t('Caja negra llena. No caben más datos.') : t('Flash casi llena.')}
          >
            {t('Quedan ~ libres.', bytes(Math.max(0, (total ?? 0) - (used ?? 0))))}{' '}
            {t('Descarga y verifica la copia antes de borrar la memoria en Betaflight.')}
          </Note>
        </div>
      )}
      {blackbox.state === 'downloading' ? (
        <div class="grid gap-3">
          <Progress
            label={t('Descargando')}
            detail={`${bytes(blackbox.done)} / ${bytes(blackbox.size)}`}
            value={blackbox.size ? blackbox.done / blackbox.size : null}
          />
          <p class="text-paper-2 text-sm">{t('La placa no se lee mientras tanto. No la desenchufes.')}</p>
          <Button class="justify-self-start" onClick={() => ask('bench.blackbox', { do: 'cancel' })}>
            {t('Cancelar la descarga')}
          </Button>
        </div>
      ) : (
        <>
          <Button
            kind="primary"
            icon="download"
            class="w-full"
            disabled={!start.can}
            onClick={() => ask('bench.blackbox', { do: 'download' })}
          >
            {start.label}
          </Button>
          <p class="pt-2 text-paper-2 text-sm">
            {start.why ?? t('Se copia a tu ordenador. La placa no se borra.')}
          </p>
        </>
      )}
      <div class="grid gap-3 pt-5">
        {blackbox.state === 'failed' && <Note tone="danger" title={blackbox.message} />}
        {blackbox.state === 'cancelled' && <Note tone="warn" title={t('Descarga cancelada')} />}
        {blackbox.state === 'done' && (
          <Note tone="ok" title={t('Guardada y comprobada')}>
            <span class="break-all">
              {blackbox.file} · SHA-256 {blackbox.sha}…
            </span>
          </Note>
        )}
      </div>
      {blackbox.logs.length > 0 && (
        <ul class="pt-4">
          {blackbox.logs.map((log) => (
            <li key={log.index} class="flex items-baseline gap-4 border-line border-b py-2.5">
              <span class="min-w-0 flex-1">
                <span class="block font-medium">{t('Vuelo ~', log.index)}</span>
                <span class="block text-paper-2 text-sm">
                  {log.date?.slice(0, 16).replace('T', ' ') ?? t('Sin fecha')}
                </span>
              </span>
              <span class="text-paper-2 text-sm tabular-nums">
                {log.volts == null ? NONE : `${figure(log.volts, 2)} V`}
              </span>
              <span class="tabular-nums">{bytes(log.bytes)}</span>
            </li>
          ))}
        </ul>
      )}
    </>
  )
}

const PANELS: Record<Tab, (bench: Bench) => preact.ComponentChild> = {
  summary: Summary,
  axes: Axes,
  rc: Receiver,
  failsafe: Failsafe,
  blackbox: Blackbox,
}
