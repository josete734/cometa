import { ask, useSlice } from '../bridge/client'
import { Choices, Segmented, Switch } from '../kit/controls'
import { Icon } from '../kit/Icon'
import { cx } from '../lib/format'
import { t } from '../lib/t'

import type { Interior, Site, Sky } from '../world/types'

export function SkyChoices({ value, onChange }: { value: Sky; onChange: (sky: Sky) => void }) {
  return (
    <Segmented<Sky>
      class="text-sm *:px-2 tight:text-xs tight:*:px-1.5"
      label={t('Visibilidad')}
      value={value}
      options={[
        { value: 'day', label: t('Sol') },
        { value: 'front', label: t('Nubes') },
        { value: 'mist', label: t('Niebla') },
        { value: 'rain', label: t('Lluvia') },
      ]}
      onChange={onChange}
    />
  )
}

/** Actual frames from the local camera, packaged for offline use. */
const woods = new URL('../assets/encinar.jpg', import.meta.url).href
const room = new URL('../assets/taller.jpg', import.meta.url).href

const pictures = {
  woods,
  room,
  loft: new URL('../assets/loft.jpg', import.meta.url).href,
  museum: new URL('../assets/museum.jpg', import.meta.url).href,
  garage: new URL('../assets/garage.jpg', import.meta.url).href,
  cobre: new URL('../assets/cobre.jpg', import.meta.url).href,
  alba: new URL('../assets/alba.jpg', import.meta.url).href,
  salina: new URL('../assets/salina.jpg', import.meta.url).href,
}
type Location = Site | Interior
const outdoors: Site[] = ['woods', 'cobre', 'alba', 'salina']
const interiors: Interior[] = ['room', 'loft', 'museum', 'garage']
const locations: Location[] = [...outdoors, ...interiors]
export function siteName(site: Location) {
  return {
    woods: 'El Encinar',
    cobre: 'Cobre',
    alba: 'Alba',
    salina: 'Salina',
    room: t('Taller'),
    loft: t('Loft'),
    museum: t('Museo'),
    garage: t('Garaje'),
  }[site]
}

export function Sites({
  value,
  planner = false,
  compact = false,
  preview = false,
  indoor,
}: {
  indoor?: (to: Interior) => void
  value: Location
  planner?: boolean
  compact?: boolean
  preview?: boolean
}) {
  return (
    <Choices<Location>
      label={t('Escenario')}
      value={value}
      options={indoor ? interiors : planner ? outdoors : locations}
      onChange={(id) => (indoor ? indoor(id as Interior) : ask('sim.site', { id }))}
      class={cx(
        'grid min-w-0 gap-1.5',
        planner ? 'grid-cols-2' : 'grid-cols-4 @max-[19rem]/sites:grid-cols-2',
      )}
      each={(_, here) =>
        cx(
          'cut cut-8 group flex min-w-0 items-end overflow-hidden bg-plate-2',
          planner
            ? 'h-16 tight:h-13'
            : compact
              ? 'h-14 @max-[21rem]/sites:h-9'
              : preview
                ? 'h-24 @max-[31rem]/sites:h-15 @max-[21rem]/sites:h-10'
                : 'h-25 compact:h-20',
          here && 'edge [--edge:var(--color-flare)]',
        )
      }
    >
      {(id, here) => (
        <>
          <img
            src={pictures[id]}
            alt=""
            draggable={false}
            class={cx(
              'pointer-events-none absolute inset-0 size-full object-cover transition-opacity',
              !here && 'opacity-65 group-hover:opacity-90',
            )}
          />
          <span
            class={cx(
              'relative flex w-full items-center gap-1 bg-linear-to-t from-night/95 via-night/60 to-transparent px-2 pt-5 pb-2 font-semibold text-sm',
              !planner && '@max-[21rem]/sites:px-1 @max-[21rem]/sites:pb-1 @max-[21rem]/sites:text-xs',
            )}
          >
            <span title={siteName(id)} class="mr-auto min-w-0 truncate">
              {siteName(id)}
            </span>
            {here && (
              <Icon
                name="check"
                size={14}
                class="absolute top-1 right-1 rounded-full bg-night/80 p-0.5 text-flare compact:hidden @max-[21rem]/sites:hidden"
              />
            )}
          </span>
        </>
      )}
    </Choices>
  )
}

function route(site: Location) {
  if (site === 'loft') return t('Cruza el salón, rodea la mesa del comedor y vuelve por la puerta lateral.')
  if (site === 'museum') return t('Atraviesa los tres marcos de bronce y vuelve por la galería lateral.')
  if (site === 'garage') return t('Sigue las flechas y cruza la barrera por arriba o por debajo.')
  if (site === 'cobre') return t('Sigue el cauce seco entre las torres de arenisca.')
  if (site === 'alba') return t('Remonta el valle entre abetos y cumbres nevadas.')
  if (site === 'salina') return t('Rodea los islotes. Tocar el agua termina el vuelo.')
  return site === 'room'
    ? t('Cruza la puerta, pasa bajo la mesa y vuelve por la estantería.')
    : t('Sal del claro y sigue el camino entre las encinas.')
}

/** Entry from Connection. These are the game's launch views, available
 * offline even on machines where the software camera has to take over. */
export function Playground() {
  const sim = useSlice('sim_setup')
  if (!sim) return null
  const site = sim.workshop ? (sim.interior ?? 'room') : (sim.site ?? 'woods')
  return (
    <div class="absolute inset-0 flex flex-col justify-end">
      <img
        src={pictures[site]}
        alt=""
        draggable={false}
        class={cx('absolute inset-0 size-full object-cover', !sim.workshop && 'object-[30%_center]')}
      />
      <div class="absolute inset-0 bg-linear-to-t from-night via-night/15 to-transparent" />
      <div class="relative grid max-h-full gap-6 overflow-y-auto bg-linear-to-t from-night via-night/70 to-transparent p-8 pt-16 compact:gap-4 compact:p-5 compact:pt-12 tight:gap-2 tight:p-3 tight:pt-8">
        <div>
          <h2 class="display text-d4 compact:text-d3 tight:text-d2">{siteName(site)}</h2>
          <p class="mt-1 text-pretty tight:hidden">{route(site)}</p>
        </div>
        <FlightOptions preview />
      </div>
    </div>
  )
}

export function FlightOptions({
  compact = false,
  preview = false,
  observer,
}: {
  compact?: boolean
  preview?: boolean
  observer?: boolean | null
}) {
  const sim = useSlice('sim_setup')
  if (!sim) return null
  const site = sim.workshop ? (sim.interior ?? 'room') : (sim.site ?? 'woods')
  return (
    <div
      class={cx(
        '@container/sites grid min-w-0 gap-2 text-paper',
        compact || preview ? 'tight:text-sm' : 'pt-6',
      )}
    >
      <Sites value={site} compact={compact} preview={preview} />
      {/* The outdoor thumbnail is visible even when the workshop is selected. */}
      <p class="text-paper-2 text-xs">El Encinar · {sim.woodsCredit}</p>
      {sim.attempt ? (
        <p class="text-amber text-sm">{t('Cambiar de escenario termina el intento.')}</p>
      ) : !compact && !preview ? (
        <p class="text-paper-2 text-sm">{route(site)}</p>
      ) : null}
      <div
        class={
          compact
            ? 'grid'
            : 'flex flex-wrap items-center justify-between gap-x-3 tight:[&>div]:w-full tight:[&_button]:ml-auto'
        }
      >
        {observer != null && (
          <div class="flex items-center gap-2 [&>button]:ml-auto">
            <Icon name="eye" size={18} />
            <span>
              {t('Desde tierra')} <kbd class="font-sans text-paper-3 text-xs">C</kbd>
            </span>
            <Switch label={t('Desde tierra')} on={observer} onChange={(on) => ask('sim.observer', { on })} />
          </div>
        )}
        <div
          title={sim.wind && !sim.attempt ? t('Quítalo para practicar en aire quieto.') : undefined}
          class={cx(
            'flex items-center gap-2',
            compact && '[&>button]:ml-auto',
            // A pause on a page of 640×400 has no room for a switch the challenge decides.
            compact && sim.attempt && 'tight:hidden',
            (sim.workshop || sim.attempt) && 'text-paper-3',
          )}
        >
          <Icon name="wind" size={18} />
          {t('Viento')}
          <Switch
            label={t('Viento')}
            on={sim.wind}
            disabled={sim.workshop || sim.attempt}
            onChange={(on) => ask('sim.wind', { on })}
          />
        </div>
        <div class={cx('flex items-center gap-2', compact && '[&>button]:ml-auto')}>
          <Icon name="volume-2" size={18} />
          {t('Hélices y aire')}
          <Switch label={t('Hélices y aire')} on={sim.sound} onChange={(on) => ask('sim.sound', { on })} />
        </div>
      </div>
    </div>
  )
}
