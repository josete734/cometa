import { useEffect, useState } from 'preact/hooks'
import relief from '../assets/relief.svg'
import Bench from '../bench/Bench'
import { BenchLesson } from '../bench/BenchLesson'
import { Blackbox } from '../bench/Blackbox'
import { StickTest } from '../bench/StickTest'
import { ask, slice, useSlice } from '../bridge/client'
import { Challenges } from '../cockpit/Challenges'
import { Playground } from '../cockpit/FlightOptions'
import { Button, Choices, Field, Segmented, Select, Switch } from '../kit/controls'
import { Icon } from '../kit/Icon'
import { Leave } from '../kit/Leave'
import { Note, TEXT } from '../kit/layout'
import { cx, figure } from '../lib/format'
import { msg, t } from '../lib/t'
import { mode } from '../maps/mode'
import { PadWarning } from '../settings/PadWarning'
import DRONES from './drones.json'
import { Steps } from './Steps'
import type { Connect, Family, Grabber } from './types'

interface Kind {
  id: Family
  name: string
  how: string
  drawing: keyof typeof DRONES
}
const NEO: Kind = { id: 'neo', name: 'DJI Neo', how: msg('Bluetooth y Wi-Fi'), drawing: 'neo' }
const FAMILIES: Kind[] = [
  NEO,
  { id: 'fpv', name: 'BETAFPV', how: msg('ELRS y HDMI'), drawing: 'whoop' },
  { id: 'mav', name: 'MAVLink', how: msg('ArduPilot y PX4'), drawing: 'quad' },
  { id: 'usb', name: 'Betaflight', how: msg('Banco USB'), drawing: 'board' },
  { id: 'sim', name: msg('Simulador'), how: msg('Vuela sin dron'), drawing: 'neo' },
]

function Drawing({ of, class: cls }: { of: keyof typeof DRONES; class?: string }) {
  const { vb, g } = DRONES[of]
  return (
    <svg
      class={cls}
      viewBox={vb}
      fill="none"
      stroke="currentColor"
      stroke-width="1.6"
      aria-hidden="true"
      // biome-ignore lint/security/noDangerouslySetInnerHtml: our own drawings
      dangerouslySetInnerHTML={{ __html: g }}
    />
  )
}

function Neo({ neo }: Connect) {
  const [ssid, setSsid] = useState(neo.ssid)
  const [key, setKey] = useState('')
  const [shown, setShown] = useState(false)
  return (
    <More title={t('Conectar a mano')}>
      <p class="text-paper-2 text-sm">
        {t('Si el Bluetooth falla, escribe la red y la clave que muestra la app de DJI.')}
      </p>
      <Field label={t('Red Wi-Fi del dron')} value={ssid} onInput={setSsid} />
      <Field
        label={t('Clave')}
        secret={!shown}
        value={key}
        placeholder={neo.hasKey ? t('Guardada') : undefined}
        onInput={setKey}
        end={
          <Button
            kind="quiet"
            icon={shown ? 'eye-off' : 'eye'}
            label={shown ? t('Ocultar la clave') : t('Ver la clave')}
            onClick={() => setShown(!shown)}
          />
        }
      />
      <div class="flex flex-wrap gap-2">
        <Button onClick={() => ask('connect.wifi', { ssid, key })}>{t('Conectar por Wi-Fi')}</Button>
        <Button kind="quiet" onClick={() => ask('connect.udp')}>
          {t('Ya estoy en su red')}
        </Button>
        <Button kind="quiet" onClick={() => ask('connect.repair')}>
          {t('Emparejar de nuevo')}
        </Button>
      </div>
    </More>
  )
}

function Fpv({ fpv, video }: Connect) {
  return (
    <>
      <Pick
        label={t('Radio')}
        detail={
          fpv.ports.length
            ? undefined
            : fpv.searching
              ? t('Buscando la radio')
              : t('No hay ninguna radio conectada.')
        }
      >
        {fpv.ports.length > 0 && (
          <Select
            label={t('Radio')}
            value={fpv.port}
            options={
              fpv.port ? fpv.ports : [{ value: '', label: t('Elige el puerto de la radio.') }, ...fpv.ports]
            }
            onChange={(port) => ask('connect.fpv', { port })}
          />
        )}
      </Pick>
      <div>
        <More title={t('Radio y armado')}>
          <Pick label={t('Canal de armado')}>
            <Segmented
              label={t('Canal de armado')}
              value={fpv.channel}
              options={fpv.channels}
              onChange={(channel) => ask('connect.fpv', { channel })}
            />
          </Pick>
          <Pick label={t('Velocidad del puerto')}>
            <Segmented
              label={t('Velocidad del puerto')}
              value={fpv.baud}
              options={fpv.bauds}
              onChange={(baud) => ask('connect.fpv', { baud })}
            />
          </Pick>
        </More>
        <DryRun />
        <Video video={video} wanted />
      </div>
    </>
  )
}

/** Only on the ground, with the telemetry alive: the curve belongs to this connection. */
function PilotResponse({ angle, soft, level, reach }: Connect['fpv']) {
  return (
    <div class="grid gap-1 border-line border-t pt-3">
      {soft != null && (
        <Pick
          label={t('Gas suave')}
          detail={t(
            'Sube y baja el gas por igual. A fondo cambia 20 puntos por segundo. Al soltar, el gas queda fijo. La altura es manual.',
          )}
          row
        >
          <Switch label={t('Gas suave')} on={soft} onChange={(soft) => ask('connect.fpv', { soft })} />
        </Pick>
      )}
      <Pick
        label={t('Respuesta progresiva en ANGLE')}
        detail={t('Esta curva puede aumentar la respuesta al final del recorrido. No activa el autonivel.')}
        row
      >
        <Switch
          label={t('Respuesta progresiva en ANGLE')}
          on={angle === true}
          onChange={(angle) => ask('connect.fpv', { angle })}
        />
      </Pick>
      {reach && reach[1] > reach[0] + 0.05 && (
        <p class="text-paper-2 text-sm tabular-nums">
          {t(
            'Mando máximo de alabeo y cabeceo. Normal ~ %, progresivo ~ %.',
            figure(reach[0], 1),
            figure(reach[1], 1),
          )}
        </p>
      )}
      <p class="text-paper-2 text-sm">
        {t('ANGLE nivela el dron al soltar las palancas. Puede seguir desplazándose.')}
      </p>
      {level && (
        <p class="text-paper-2 text-sm tabular-nums">
          {t(
            'En una mesa nivelada, los dos se acercan a 0°: alabeo ~, cabeceo ~.',
            ...level.map((angle) => `${figure(angle, 1)}°`),
          )}
        </p>
      )}
      {level?.some((value) => Math.abs(value) >= 1) && (
        <p class="text-amber text-sm">
          {t('Antes de volar, comprueba el nivel en el banco USB sin hélices.')}
        </p>
      )}
    </div>
  )
}

/** `wanted`: this aircraft has no other picture. */
function Video({ video, wanted }: { video: Grabber; wanted?: boolean }) {
  // Looking for grabbers on a Mac wakes its cameras up: only when asked.
  const [shown, setShown] = useState(video.open || (!!wanted && slice('view').value.os !== 'mac'))
  useEffect(() => {
    if (shown) ask('capture.find')
  }, [shown])
  return (
    <More title={t('Vídeo por HDMI')} open={shown} onToggle={setShown}>
      <Pick label={t('Capturadora')} detail={video.note} tone={video.tone}>
        <span class="flex gap-2">
          <Select
            label={t('Capturadora')}
            class="flex-1"
            value={video.device}
            disabled={!video.devices.length || video.open}
            options={video.device ? video.devices : [{ value: '', label: t('Elige una') }, ...video.devices]}
            onChange={(device) => ask('capture.pick', { device })}
          />
          <Button
            icon="refresh-cw"
            label={t('Buscar otra vez')}
            disabled={video.open}
            onClick={() => ask('capture.find')}
          />
        </span>
      </Pick>
      {video.manual != null && (
        <Field
          label={t('Nombre de la capturadora')}
          value={video.manual}
          maxLength={256}
          onInput={(name) => ask('capture.pick', { name })}
        />
      )}
      <Button
        icon={video.open ? 'x' : 'video'}
        class="justify-self-start"
        disabled={!video.can}
        onClick={() => ask('capture', { on: !video.open })}
      >
        {video.open ? t('Cerrar el vídeo') : t('Abrir el vídeo')}
      </Button>
    </More>
  )
}

function Mav({ mav }: Connect) {
  return (
    <div class="grid gap-3">
      <Field
        label={t('Dirección')}
        value={mav.endpoint}
        hint={mav.note}
        onCommit={(endpoint) => ask('connect.mav', { endpoint })}
      />
      <div class="flex flex-wrap gap-2">
        {mav.presets.map((preset) => (
          <Button
            key={preset.value}
            pressed={preset.value === mav.endpoint}
            onClick={() => ask('connect.mav', { endpoint: preset.value })}
          >
            {preset.label}
          </Button>
        ))}
      </div>
    </div>
  )
}

/** The pad is only read while it is open. */
function DryRun() {
  // The mock pages are photographed with it open through `?dry`; the app always starts closed.
  const [open, setOpen] = useState(import.meta.env.DEV && new URLSearchParams(location.search).has('dry'))
  return (
    <More title={t('Probar el mando sin transmitir')} open={open} onToggle={setOpen}>
      {open && <StickTest />}
    </More>
  )
}

function Usb({ usb }: Connect) {
  if (!usb.ports.length)
    return (
      <p class="text-paper-2 text-sm">
        {t('No se ve ninguna placa. Usa un cable de datos y cierra Betaflight Configurator.')}
      </p>
    )
  return (
    <Pick label={t('Placa')}>
      <Select
        label={t('Placa')}
        value={usb.port}
        options={usb.ports}
        onChange={(port) => ask('connect.usb', { port })}
      />
    </Pick>
  )
}

function Sim({ sim }: Connect) {
  return (
    <Choices
      label={t('Dron simulado')}
      value={sim.craft}
      options={sim.crafts.map((craft) => craft.value)}
      onChange={(craft) => ask('sim.set', { craft })}
      class="grid gap-2"
      each={(_, here) =>
        cx(
          'cut cut-8 edge flex min-h-16 items-center gap-4 px-4 py-2.5 transition-colors',
          here ? 'bg-plate-3 [--edge:var(--color-paper)]' : 'bg-plate hover:bg-plate-2',
        )
      }
    >
      {(id) => {
        const craft = sim.crafts.find((one) => one.value === id)
        return (
          <>
            <Drawing of={craftDrawing(id)} class="size-10 shrink-0 stroke-4 [&_[opacity]]:hidden" />
            <span class="min-w-0">
              <span class="block font-medium">{craft?.label}</span>
              <span class="block text-paper-2 text-sm">{craft?.detail}</span>
            </span>
          </>
        )
      }}
    </Choices>
  )
}

/** Three of the simulated ones are the small ducted Meteor. */
const craftDrawing = (craft: string): keyof typeof DRONES => (craft === 'neo' ? 'neo' : 'whoop')

function Pick({
  label,
  detail,
  tone,
  row,
  children,
}: {
  label: string
  detail?: string
  tone?: Connect['tone']
  row?: boolean
  children: preact.ComponentChildren
}) {
  const text = (
    <span class="min-w-0">
      <span class={cx('block', row ? 'font-medium' : 'text-paper-2 text-sm')}>{label}</span>
      {detail && row && <span class="block text-paper-2 text-sm">{detail}</span>}
    </span>
  )
  return (
    <div class={row ? 'flex items-center justify-between gap-4' : 'grid gap-1.5'}>
      {text}
      {children}
      {detail && !row && <span class={cx('text-sm', tone ? TEXT[tone] : 'text-paper-3')}>{detail}</span>}
    </div>
  )
}

function More({
  title,
  open,
  onToggle,
  children,
}: {
  title: string
  open?: boolean
  onToggle?: (open: boolean) => void
  children: preact.ComponentChildren
}) {
  return (
    <details
      class="group border-line border-t"
      open={open}
      onToggle={(event) => onToggle?.(event.currentTarget.open)}
    >
      <summary class="flex h-12 list-none items-center gap-2 font-medium text-paper-2 hover:text-paper">
        <Icon name="chevron-right" size={18} class="transition-transform group-open:rotate-90" />
        {title}
      </summary>
      <div class="grid gap-3 pb-4">{children}</div>
    </details>
  )
}

const OPTIONS: Partial<Record<Family, (connect: Connect) => preact.ComponentChild>> = {
  neo: Neo,
  fpv: Fpv,
  mav: Mav,
  usb: Usb,
}

export default function ConnectPage() {
  const connect = useSlice('connect')
  if (!connect) return <main class="flex-1" />
  // With a flight controller on the cable, this page is its bench.
  if (connect.family === 'usb' && connect.usb.open) return <Bench connect={connect} />
  const chosen = FAMILIES.find((family) => family.id === connect.family) ?? NEO
  const Options = OPTIONS[connect.family]
  const live = connect.stage === 'live'
  const busy = connect.stage === 'connecting' || connect.stage === 'closing'
  const { family, go, fpv } = connect
  const playground = family === 'sim' && !busy
  return (
    <main class="flex min-w-0 flex-1 flex-col">
      <div class="flex min-h-0 flex-1">
        <div class="relative min-w-0 flex-1 overflow-hidden">
          {playground ? (
            <Playground />
          ) : (
            <>
              <img src={relief} alt="" class="absolute inset-0 h-full w-full object-cover" />
              <Drawing
                key={chosen.drawing}
                of={chosen.drawing}
                class="absolute inset-0 m-auto h-[62%] w-[72%]"
              />
            </>
          )}
        </div>
        <section
          aria-label={chosen.name}
          class={cx(
            'flex w-110 shrink-0 flex-col gap-6 overflow-y-auto border-line border-l bg-night px-8 py-8 compact:w-100 compact:gap-4 compact:px-6 compact:py-5',
            playground && 'tight:w-[min(400px,52vw)]! tight:px-4! tight:py-3!',
          )}
        >
          <header class="flex items-start gap-3">
            <div class="mr-auto min-w-0">
              <h1 class="display text-d4 compact:text-d3">{t(chosen.name)}</h1>
              <p class={cx('pt-2', connect.tone === 'idle' ? 'text-paper-2' : TEXT[connect.tone])}>
                {connect.note}
              </p>
            </div>
            <Leave />
          </header>
          {!live && !busy && <PadWarning />}
          {connect.problem && (
            <Note tone={connect.problem.tone} title={connect.problem.title}>
              {connect.problem.detail}
            </Note>
          )}
          <div class="grid gap-2">
            <div class="flex gap-2">
              {go && (
                <Button
                  kind="primary"
                  class="h-14 min-w-0 flex-1 text-md"
                  busy={busy}
                  aria-disabled={!go.can}
                  onClick={() => ask('connect.go')}
                >
                  {go.label}
                </Button>
              )}
              {connect.stop && (
                <Button class="h-14" onClick={() => ask('connect.stop')}>
                  {connect.stop.label}
                </Button>
              )}
            </div>
            {go?.why && !busy && <p class="text-paper-2 text-sm">{go.why}</p>}
            {connect.offers.length > 0 && (
              <div class="flex flex-wrap gap-2">
                {connect.offers.map((offer) => (
                  <Button
                    key={offer.does}
                    data-connect-offer={offer.does}
                    class="h-auto! min-h-11 max-w-full whitespace-normal! py-2"
                    onClick={() => ask(offer.does)}
                  >
                    {offer.label}
                  </Button>
                ))}
              </div>
            )}
          </div>
          {connect.steps.length > 0 && <Steps steps={connect.steps} />}
          {playground && (
            <div class="grid gap-3">
              <Challenges disabled={!live && !go?.can} />
              {!live && (
                <div class="grid grid-cols-2 gap-2 [&>button]:h-auto! [&>button]:min-h-12 [&>button]:gap-2 [&>button]:whitespace-normal! [&>button]:px-2! [&>button]:py-1.5 [&>button]:text-sm">
                  {go?.can && !connect.offers.some((offer) => offer.does === 'connect.dismiss') && (
                    <>
                      <Button
                        icon="map"
                        onClick={() => {
                          mode.value = 'explore'
                          ask('page', { to: 'maps' })
                        }}
                      >
                        {t('Sobrevolar un mapa')}
                      </Button>
                      <BenchLesson />
                    </>
                  )}
                  <Blackbox />
                </div>
              )}
              <Sim {...connect} />
            </div>
          )}
          {!live && !busy && Options && <Options {...connect} />}
          {fpv.angle != null && (
            <div>
              <PilotResponse {...fpv} />
              <DryRun />
            </div>
          )}
          {live && family !== 'usb' && family !== 'sim' && <Video video={connect.video} />}
        </section>
      </div>
      <Choices
        label={t('Tipo de dron')}
        value={connect.family}
        options={FAMILIES.map((family) => family.id)}
        disabled={busy || live}
        onChange={(to) => ask('connect.family', { to })}
        class="grid h-24 shrink-0 grid-cols-5 border-line border-t bg-plate disabled:opacity-60 compact:h-18"
        each={(_, here) =>
          cx(
            'flex min-w-0 items-center gap-3 border-line border-r px-4 transition-colors last:border-0 compact:px-3',
            here
              ? 'bg-plate-3 before:absolute before:inset-x-0 before:top-[-1px] before:h-0.75 before:bg-flare'
              : 'text-paper-2 hover:bg-plate-2 hover:text-paper',
          )
        }
      >
        {(id) => {
          const family = FAMILIES.find((one) => one.id === id) ?? chosen
          return (
            <>
              {id === 'sim' ? (
                <Icon name="gamepad-2" size={34} class="compact:hidden" />
              ) : (
                <Drawing
                  of={family.drawing}
                  class="size-11 shrink-0 stroke-4 compact:hidden [&_[opacity]]:hidden"
                />
              )}
              <span class="min-w-0">
                <span class="block truncate font-semibold">{t(family.name)}</span>
                <span class="block break-words text-paper-2 text-sm compact:text-xs tight:text-balance">
                  {t(family.how)}
                </span>
              </span>
            </>
          )
        }}
      </Choices>
    </main>
  )
}
