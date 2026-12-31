import { ask, slice } from './bridge/client'
import type { Page } from './bridge/types'
import { MAIN } from './bridge/video'
import { Ground } from './cockpit/MiniMap'
import { Video } from './cockpit/Stage'
import { Icon, type IconName, Mark } from './kit/Icon'
import { FILL, TEXT } from './kit/layout'
import { clock, cx, figure } from './lib/format'
import { msg, t } from './lib/t'

const PAGES: { to: Page; label: string; icon: IconName; key: string }[] = [
  { to: 'connect', label: msg('Conexión'), icon: 'link', key: 'F1' },
  { to: 'maps', label: msg('Mapas'), icon: 'map', key: '⇧M' },
  { to: 'flights', label: msg('Vuelos'), icon: 'history', key: 'F4' },
  { to: 'vision', label: msg('Visión'), icon: 'scan-eye', key: 'F2' },
  { to: 'autopilot', label: msg('Autopilot'), icon: 'route', key: 'F10' },
  { to: 'assistant', label: msg('Asistente'), icon: 'message-square', key: 'F6' },
  { to: 'settings', label: msg('Ajustes'), icon: 'settings-2', key: 'F7' },
]

/**
 * The flight goes on while the menu is open: the picture, the time, the
 * battery and the way down never leave the screen.
 */
export function SmallCockpit() {
  const flight = slice('flight').value
  const { main, arm } = slice('deck').value
  const alert = slice('alerts').value.main
  const picture = slice('picture').value
  const mini = slice('mini').value
  if (flight.source === 'none') return null
  const { battery, link } = flight
  const lands = main?.does === 'land'
  return (
    <section aria-label={t('Vuelo en curso')} class="grid gap-2 p-3 compact:p-2 short:gap-1 short:py-1">
      <button
        type="button"
        onClick={() => ask('menu')}
        title={t('Volver a la cabina')}
        class="group grid w-full gap-2 text-left short:gap-0.5 short:py-0.5 short:hover:bg-plate-3"
      >
        <span class="sr-only">{t('Volver a la cabina')}</span>
        <span
          class={cx(
            'cut cut-8 edge relative block w-full bg-plate short:hidden',
            picture.map ? 'aspect-4/3' : 'aspect-16/9',
          )}
        >
          {picture.map ? (
            mini && <Ground map={mini} />
          ) : (
            <Video channel={MAIN} fill class={picture.live ? undefined : 'hidden'} />
          )}
          {!picture.map && !picture.live && (
            <span
              class="absolute inset-0 flex items-center justify-center text-paper-3"
              title={picture.title}
            >
              <Icon name="video-off" />
            </span>
          )}
          <span class="pointer-events-none absolute inset-0 flex items-center justify-center bg-night/60 opacity-0 transition-opacity group-hover:opacity-100 group-focus-visible:opacity-100">
            <Icon name="maximize" size={22} />
          </span>
          {alert && <span class={cx('absolute inset-x-0 bottom-0 h-1', FILL[alert.tone])} />}
        </span>
        <Icon name="maximize" size={16} class="hidden short:mx-auto short:block" />
        <span class="flex items-baseline justify-between px-0.5 font-medium text-sm tabular-nums compact:grid compact:justify-center compact:text-center compact:text-xs short:flex short:flex-wrap short:gap-x-1.5">
          <span class={link.tone === 'ok' ? undefined : TEXT[link.tone]}>
            {link.text || (flight.airborne != null ? clock(flight.airborne) : flight.name)}
          </span>
          {battery?.percent != null && (
            <span class={battery.tone === 'ok' ? 'text-paper-2' : TEXT[battery.tone]}>
              {battery.estimated && '≈ '}
              {figure(battery.percent)} %
            </span>
          )}
        </span>
      </button>
      {main && lands && (
        <button
          type="button"
          onClick={() => ask('main', { does: 'land' })}
          aria-disabled={!main.can}
          title={main.why ?? undefined}
          class="cut cut-8 flex h-11 w-full items-center justify-center gap-2.5 bg-paper font-semibold text-ink hover:bg-paper-2"
        >
          <Icon name="plane-landing" />
          <span class="compact:sr-only">{main.label}</span>
        </button>
      )}
      {arm?.on && (
        <button
          type="button"
          disabled={!arm.can}
          onClick={() => ask('arm', { on: false })}
          aria-label={arm.label}
          title={arm.why ?? arm.label}
          class="cut cut-8 flex h-11 w-full items-center justify-center gap-2.5 bg-red-solid font-semibold text-paper hover:brightness-110 disabled:opacity-60"
        >
          <Icon name="power" />
          <span class="compact:sr-only">{arm.label}</span>
        </button>
      )}
    </section>
  )
}

export function Sidebar({ page }: { page: Page }) {
  const { unseen, update } = slice('view').value
  const busy = slice('flight').value.source !== 'none'
  const { main, arm } = slice('deck').value
  // Leave both flight actions full size and reachable below the navigation.
  const twoActions = busy && arm?.on && main?.does === 'land'
  return (
    <aside aria-label="Cometa" class="flex w-53 shrink-0 flex-col border-line border-r bg-plate compact:w-22">
      <div
        class={cx(
          'flex h-22 shrink-0 items-center gap-3 px-5 compact:h-16 compact:justify-center compact:px-0',
          busy && 'tight:hidden',
        )}
      >
        <Mark size={26} />
        <span class="display text-d1 compact:sr-only">Cometa</span>
      </div>
      {/* The rows give way before the last ones fall out of sight. */}
      <nav
        aria-label={t('Menú')}
        class={cx(
          'no-scrollbar flex min-h-0 flex-1 flex-col overflow-y-auto',
          twoActions && 'short:grid short:grid-cols-2 short:auto-rows-fr',
        )}
      >
        {PAGES.map(({ to, label, icon, key }) => {
          const here = to === page
          return (
            <button
              key={to}
              type="button"
              aria-current={here ? 'page' : undefined}
              title={`${t(label)} (${key})`}
              onClick={() => ask('page', { to })}
              class={cx(
                'relative flex h-12 min-h-11 w-full items-center gap-3.5 px-5 font-medium transition-colors',
                'compact:h-14 compact:flex-col compact:justify-center compact:gap-1 compact:px-1 compact:text-xs',
                'tight:min-h-10',
                twoActions && 'short:h-auto short:last:col-span-2',
                here
                  ? 'bg-plate-3 text-paper before:absolute before:inset-y-0 before:left-0 before:w-0.75 before:bg-flare'
                  : 'text-paper-2 hover:bg-plate-2 hover:text-paper',
              )}
            >
              <Icon name={icon} />
              <span class={cx('truncate', twoActions && 'short:sr-only')}>{t(label)}</span>
              {to === 'settings' && !!unseen && (
                <span
                  role="img"
                  aria-label={t('~ avisos sin ver', unseen)}
                  class="ml-auto size-1.75 rotate-45 bg-amber compact:absolute compact:top-2.5 compact:right-6 compact:ml-0"
                />
              )}
            </button>
          )
        })}
      </nav>
      {/* Nobody updates with an aircraft on the other end. */}
      {update && !busy && (
        <button
          type="button"
          title={t('Actualizar a la versión ~', update)}
          onClick={() => ask('page', { to: 'settings', at: 'system' })}
          class="flex h-11 shrink-0 items-center gap-3 px-5 text-left text-paper-2 text-sm hover:bg-plate-2 hover:text-paper compact:justify-center compact:px-1"
        >
          <Icon name="download" size={18} class="text-ice" />
          <span class="truncate compact:sr-only">{t('Actualizar a ~', update)}</span>
        </button>
      )}
      <SmallCockpit />
    </aside>
  )
}
