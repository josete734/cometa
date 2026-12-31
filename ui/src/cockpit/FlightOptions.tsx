import { ask, useSlice } from '../bridge/client'
import { Choices, Switch } from '../kit/controls'
import { Icon } from '../kit/Icon'
import { cx } from '../lib/format'
import { t } from '../lib/t'

/** Unadorned frames from the two playable locations, packaged for offline use. */
const woods = new URL('../assets/encinar.jpg', import.meta.url).href
const room = new URL('../assets/taller.jpg', import.meta.url).href

function route(inside: boolean) {
  return inside
    ? t('Cruza la puerta, pasa bajo la mesa y vuelve por la estantería.')
    : t('Sal del claro y sigue el camino entre las encinas.')
}

/** Entry from Connection. These are the game's launch views, available
 * offline even on machines where the software camera has to take over. */
export function Playground() {
  const sim = useSlice('sim_setup')
  if (!sim) return null
  return (
    <div class="absolute inset-0 flex flex-col justify-end">
      <img
        src={sim.workshop ? room : woods}
        alt=""
        draggable={false}
        class={cx('absolute inset-0 size-full object-cover', !sim.workshop && 'object-[30%_center]')}
      />
      <div class="absolute inset-0 bg-linear-to-t from-night via-night/15 to-transparent" />
      <div class="relative grid max-h-full gap-6 overflow-y-auto bg-linear-to-t from-night via-night/70 to-transparent p-8 pt-16 compact:gap-4 compact:p-5 compact:pt-12 tight:gap-2 tight:p-3 tight:pt-8">
        <div>
          <h2 class="display text-d4 compact:text-d3 tight:text-d2">
            {sim.workshop ? t('Taller') : 'El Encinar'}
          </h2>
          <p class="mt-1 text-pretty tight:hidden">{route(sim.workshop)}</p>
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
  return (
    <div class={cx('grid min-w-0 gap-2 text-paper', compact || preview ? 'tight:text-sm' : 'pt-6')}>
      <Choices
        label={t('Escenario')}
        value={sim.workshop ? 'room' : 'woods'}
        options={['woods', 'room']}
        onChange={(where) => ask('sim.workshop', { on: where === 'room' })}
        class={cx('grid min-w-0 gap-2', compact ? 'tight:grid-cols-2' : 'grid-cols-2')}
        each={(_, here) =>
          cx(
            'cut cut-8 group flex min-w-0 items-end overflow-hidden bg-plate-2',
            compact
              ? observer != null
                ? 'h-16 tight:h-12'
                : 'h-18 tight:h-12'
              : preview
                ? 'h-24 compact:h-20 tight:h-15'
                : 'h-33 compact:h-25',
            here && 'edge [--edge:var(--color-paper)]',
          )
        }
      >
        {(where, here) => (
          <>
            <img
              src={where === 'woods' ? woods : room}
              alt=""
              draggable={false}
              class={cx(
                'pointer-events-none absolute inset-0 size-full object-cover transition-opacity',
                !here && 'opacity-65 group-hover:opacity-90',
              )}
            />
            <span class="relative flex w-full items-center gap-1 bg-linear-to-t from-night/95 via-night/60 to-transparent px-3 pt-5 pb-2 font-semibold tight:px-2">
              <span class="mr-auto min-w-0 truncate">{where === 'woods' ? 'El Encinar' : t('Taller')}</span>
              {here && (
                <Icon name="check" size={18} class={preview || compact ? 'tight:hidden' : undefined} />
              )}
            </span>
          </>
        )}
      </Choices>
      {/* The outdoor thumbnail is visible even when the workshop is selected. */}
      <p class="text-paper-2 text-xs">El Encinar · {sim.woodsCredit}</p>
      {sim.attempt ? (
        <p class="text-amber text-sm">{t('Cambiar de escenario termina el intento.')}</p>
      ) : !compact && !preview ? (
        <p class="text-paper-2 text-sm">{route(sim.workshop)}</p>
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
