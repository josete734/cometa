import { useState } from 'preact/hooks'
import { ask, slice, useSlice } from '../bridge/client'
import { Icon } from '../kit/Icon'
import { FILL, TEXT } from '../kit/layout'
import { Popover } from '../kit/overlay'
import { clock, cx, NONE } from '../lib/format'
import { t } from '../lib/t'
import { Heading } from './Heading'

const PLATE = 'cut cut-8 edge flex h-11 items-center bg-plate font-medium transition-colors'

function Pair({
  label,
  children,
  tone,
  room,
  plain,
}: {
  label: string
  children: string
  tone?: string
  /** The width of its longest value: the bar never grows nor shrinks while the pilot looks at it. */
  room?: string
  /** The figure says by itself what it is, when the name does not fit. */
  plain?: boolean
}) {
  return (
    <span class="flex items-baseline gap-1.5 whitespace-nowrap">
      <span class={cx('font-normal text-paper-2 text-sm', plain && 'tight:sr-only')}>{label}</span>
      <span class={cx('text-right font-semibold tabular-nums', room, tone)}>{children}</span>
    </span>
  )
}

function Diagnosis({ onClose }: { onClose: () => void }) {
  const found = useSlice('diagnosis')
  const sim = slice('flight').value.source === 'sim'
  return (
    <Popover
      onClose={onClose}
      label={sim ? t('Rendimiento') : t('Estado del enlace')}
      class="top-13 right-0 w-84 px-5 py-3"
    >
      <dl>
        {found?.rows.map((row) => (
          <div
            key={row.label}
            class="flex items-baseline justify-between gap-4 border-line border-b py-2 last:border-0"
          >
            <dt class="text-paper-2 text-sm">{row.label}</dt>
            <dd class={cx('text-right font-medium text-sm tabular-nums', TEXT[row.tone])}>{row.value}</dd>
          </div>
        ))}
      </dl>
      {found?.notes.map((note) => (
        <p key={note} class="pt-3 text-paper-2 text-sm">
          {note}
        </p>
      ))}
      <button
        type="button"
        onClick={() => ask('page', { to: 'settings', at: 'log' })}
        class="mt-1 h-11 w-full text-left font-medium text-paper-2 text-sm hover:text-paper"
      >
        {t('Abrir el registro')}
      </button>
    </Popover>
  )
}

function Status() {
  const flight = slice('flight').value
  const [open, setOpen] = useState(false)
  if (flight.source === 'none') return <span />
  const { gps, link } = flight
  const sim = flight.source === 'sim'
  const practice = slice('practice').value
  const challenge = practice?.challenge || practice?.crossing
  return (
    <div class="relative flex justify-end gap-2">
      {sim && !challenge && (
        <button
          type="button"
          aria-label={t('Pausar')}
          title={t('Pausar')}
          onClick={() => ask('sim.pause')}
          class={cx(PLATE, 'w-11 shrink-0 justify-center hover:bg-plate-2')}
        >
          <Icon name="pause" size={18} />
        </button>
      )}
      <button
        type="button"
        aria-label={t('Solo la imagen (F8)')}
        title={t('Solo la imagen (F8)')}
        onClick={() => ask('viewer')}
        class={cx(PLATE, 'w-11 shrink-0 justify-center hover:bg-plate-2', !sim && 'max-[700px]:hidden')}
      >
        <Icon name="maximize" size={18} />
      </button>
      <button
        type="button"
        aria-expanded={open}
        title={sim ? t('Rendimiento') : t('Estado del enlace')}
        onClick={() => setOpen(!open)}
        class={cx(PLATE, 'gap-4 px-3.5 hover:bg-plate-2 compact:gap-3 compact:px-3')}
      >
        {gps && (
          <span class={sim ? 'max-[1220px]:hidden' : undefined}>
            <Pair label={t('GPS')} room="min-w-5" tone={gps.tone === 'ok' ? undefined : TEXT[gps.tone]}>
              {gps.satellites == null ? NONE : String(gps.satellites)}
            </Pair>
          </span>
        )}
        <Pair
          plain
          label={sim ? t('Vídeo') : t('Enlace')}
          room="min-w-14"
          tone={link.tone === 'ok' ? undefined : TEXT[link.tone]}
        >
          {link.age || NONE}
        </Pair>
        {flight.airborne != null && (
          <Pair plain label={flight.source === 'elrs' ? t('Armado') : t('En vuelo')}>
            {clock(flight.airborne)}
          </Pair>
        )}
      </button>
      {open && <Diagnosis onClose={() => setOpen(false)} />}
    </div>
  )
}

/** Always identify the simulation, including on the smallest handheld.
 * The second line keeps the aircraft visible when switching cameras. */
function SimulatorName({ name, observer }: { name: string; observer: boolean }) {
  const setup = useSlice('sim_setup')
  const craft = setup?.craft
  const profile =
    craft === 'angle' ? t('Angle') : craft === 'acro' ? t('Acro') : craft === 'gas' ? 'Meteor75' : 'Neo'
  const full = setup?.crafts.find((c) => c.id === craft)?.name ?? name
  return (
    <span
      class="grid min-w-0 gap-0.5 leading-none"
      title={observer ? `${full} · ${t('Desde tierra')} (C)` : full}
    >
      <span class="max-[1150px]:hidden">{name}</span>
      <span class="min-[1150px]:hidden">{t('Demo')}</span>
      <span class="flex items-center gap-1 text-paper-2 text-xs leading-none">
        {observer && (
          <>
            <Icon name="eye" size={14} class="shrink-0 text-mint" />
            <span class="sr-only">{t('Desde tierra')}</span>
          </>
        )}
        {craft === 'gas' ? (
          <>
            <span class="max-[850px]:hidden">{profile}</span>
            <span class="min-[850px]:hidden">{t('Gas')}</span>
          </>
        ) : (
          profile
        )}
      </span>
    </span>
  )
}

export function Topbar() {
  const { name, link, source, gps } = slice('flight').value
  const observer = source === 'sim' && slice('practice').value?.observer
  const { mode } = slice('deck').value
  const unseen = slice('view').value.unseen
  const told = mode?.sport === null && !link.text ? mode.label : ''
  const dot = source === 'sim' || source === 'clip' ? 'info' : link.tone
  return (
    <header class="absolute inset-x-3 top-3 z-20 grid grid-cols-[1fr_auto_1fr] items-start gap-3">
      <div class="flex min-w-0 gap-2 tight:gap-1.5">
        <button
          type="button"
          aria-label={unseen ? t('Menú: ~ avisos sin ver', unseen) : t('Menú')}
          title={t('Menú')}
          onClick={() => ask('menu')}
          class={cx(PLATE, 'w-12 shrink-0 justify-center hover:bg-plate-2 tight:w-11')}
        >
          <Icon name="menu" size={22} />
          {!!unseen && <span class="absolute top-2 right-2 size-1.75 rotate-45 bg-amber" />}
        </button>
        <div class={cx(PLATE, 'min-w-0 gap-2.5 pr-1.5 pl-3.5 tight:gap-1.5 tight:pl-2.5', !mode && 'pr-3.5')}>
          <span class={cx('size-1.75 shrink-0 rotate-45', FILL[dot])} aria-hidden="true" />
          {/* The mode of the autopilot says more than the name of its link. */}
          {source === 'sim' ? (
            <SimulatorName name={name} observer={!!observer} />
          ) : (
            <span class={cx('truncate', told && 'max-[700px]:sr-only')}>{link.text || name}</span>
          )}
          {told && <span class="truncate px-2.5 text-paper-2 text-sm tight:px-1.5">{told}</span>}
          {mode && mode.sport !== null && (
            <button
              type="button"
              aria-pressed={mode.sport}
              aria-disabled={!mode.can}
              title={mode.why ?? undefined}
              onClick={() => ask('mode', { sport: !mode.sport })}
              class={cx(
                'h-8 whitespace-nowrap px-2.5 text-sm hover:bg-plate-3 tight:px-1.5',
                // What is wrong with the link needs the room.
                link.text && 'max-[700px]:hidden',
                mode.sport ? 'font-semibold text-amber' : 'font-normal text-paper-2',
              )}
            >
              {mode.label}
            </button>
          )}
        </div>
      </div>
      {/* Without a position nobody says where it points. */}
      {gps || source === 'sim' ? <Heading /> : <span />}
      <Status />
    </header>
  )
}
