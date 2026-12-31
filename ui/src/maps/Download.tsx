import { signal } from '@preact/signals'
import { useEffect } from 'preact/hooks'
import { ask, useSlice } from '../bridge/client'
import { Button, Segmented, Select } from '../kit/controls'
import { Icon } from '../kit/Icon'
import { Progress } from '../kit/lists'
import { bytes, cx, figure, meters } from '../lib/format'
import { msg, t } from '../lib/t'
import { type Place, useMap, useMapValue } from '../map/MapView'
import { around, route } from '../map/route'
import type { Over } from '../map/style'
import { Flyby } from './Flyby'
import { scenery } from './flyby-camera'
import { goTo, type Mode, mode } from './mode'
import type { Choice, Download, Part } from './types'

const PARTS: Record<Part, string> = {
  streets: msg('Calles y caminos'),
  aerial: msg('Foto aérea'),
  topo: msg('Topográfico'),
  relief: msg('Relieve'),
  surface: msg('Alturas LiDAR'),
}
const SPAIN: [Place, Place] = [
  [-9.6, 35.9],
  [4.4, 43.9],
]
/** The frame, as a share of the map: left, top, right, bottom. */
const FRAME = [0.14, 0.12, 0.86, 0.84] as const

const over = signal<Over | undefined>(undefined)
const middle = signal<Place | undefined>(undefined)

const choose = (choice: Choice) => ask('maps.choose', { choice: { ...choice } })

/** One thing to save, with what it takes. */
function Wanted({ part, state, on }: { part: Part; state: Download; on: boolean }) {
  const size = state.parts.find((one) => one.part === part)
  const why = size?.why
  const nothing = size?.have && !size.bytes
  return (
    <label
      data-map-part={part}
      class={cx(
        'relative flex min-h-13 items-center gap-3 border-line border-b py-1.5',
        'has-focus-visible:outline-2 has-focus-visible:-outline-offset-2 has-focus-visible:outline-flare',
        why && 'text-paper-3',
      )}
    >
      <input
        type="checkbox"
        class="sr-only"
        checked={on && !why}
        disabled={!!why || (part === 'surface' && !!state.job && !on)}
        onChange={(event) => choose({ ...state.choice, [part]: event.currentTarget.checked })}
      />
      <span
        class={cx(
          'cut cut-6 flex size-6 shrink-0 items-center justify-center',
          on && !why ? 'bg-paper text-ink' : 'edge bg-plate-3',
        )}
      >
        {on && !why && <Icon name="check" size={16} />}
      </span>
      <span class="min-w-0 flex-1">
        <span class="block font-medium">{t(PARTS[part])}</span>
        {part === 'surface' && !why && (
          <span class="block text-paper-2 text-sm">
            {t(
              'Edificios y vegetación. Los datos pueden estar desactualizados. El IGN recibe el recuadro elegido.',
            )}
          </span>
        )}
        {why && <span class="block text-sm">{why}</span>}
      </span>
      {!why && (
        <span
          class={cx(
            'shrink-0 text-right text-sm tabular-nums',
            state.ready ? 'text-paper-2' : 'text-paper-3',
          )}
        >
          {size?.bytes == null ? '…' : nothing ? t('Ya lo tienes') : bytes(size.bytes)}
          {size?.have && !!size.bytes && (
            <span class="block text-paper-3">{t('Ya lo tienes: se renueva')}</span>
          )}
        </span>
      )}
    </label>
  )
}

function Heading({ children }: { children: string }) {
  return <h2 class="flex min-h-9 items-end border-line border-b pb-1.5 font-semibold text-md">{children}</h2>
}

const AUTO = 'auto'
function Pick({
  label,
  value,
  options,
  onChange,
}: {
  label: string
  value: number | null
  options: [number, string][]
  onChange: (value: number | null) => void
}) {
  return (
    <div class="grid gap-1.5">
      <span class="text-paper-2 text-sm">{label}</span>
      <Select
        label={label}
        value={value == null ? AUTO : String(value)}
        options={[
          { value: AUTO, label: t('Según el detalle') },
          ...options.map(([n, text]) => ({ value: String(n), label: text })),
        ]}
        onChange={(next) => onChange(next === AUTO ? null : Number(next))}
      />
    </div>
  )
}

function Rare({ choice }: { choice: Choice }) {
  const range = (from: number, to: number) =>
    Array.from(
      { length: to - from + 1 },
      (_, i) => [from + i, t('Nivel de zoom ~', from + i)] as [number, string],
    )
  return (
    <details class="pt-2 pb-4">
      <summary class="flex min-h-11 items-center gap-2 font-medium text-paper-2 hover:text-paper">
        <Icon name="chevron-right" size={18} />
        {t('Más opciones')}
      </summary>
      <div class="grid gap-3 pt-1">
        <Pick
          label={t('Tamaño de cada foto')}
          value={choice.px}
          options={[1280, 2048, 4096, 8192].map((n) => [n, t('~ puntos de lado', n)])}
          onChange={(px) => choose({ ...choice, px })}
        />
        <Pick
          label={t('Terreno que cubre cada foto')}
          value={choice.cell_m}
          options={[250, 500, 1000, 2000, 4000, 6000, 10000].map((n) => [n, `${figure(n)} m`])}
          onChange={(cell_m) => choose({ ...choice, cell_m })}
        />
        <Pick
          label={t('Detalle de las calles')}
          value={choice.street_zoom}
          options={range(6, 15)}
          onChange={(street_zoom) => choose({ ...choice, street_zoom })}
        />
        <Pick
          label={t('Detalle del relieve')}
          value={choice.relief_zoom}
          options={range(9, 12)}
          onChange={(relief_zoom) => choose({ ...choice, relief_zoom })}
        />
        <div class="grid gap-1.5">
          <span class="text-paper-2 text-sm">{t('Formato de las fotos')}</span>
          <Segmented
            label={t('Formato de las fotos')}
            value={choice.png ? 'png' : 'jpg'}
            options={[
              { value: 'jpg', label: 'JPEG' },
              { value: 'png', label: 'PNG' },
            ]}
            onChange={(next) => choose({ ...choice, png: next === 'png' })}
          />
        </div>
      </div>
    </details>
  )
}

function Outcome({ done }: { done: NonNullable<Download['done']> }) {
  return (
    <div class="cut cut-8 compact:max-h-32 overflow-y-auto bg-plate-2 py-2 pr-2 pl-4">
      <div class="flex items-center">
        <p class="mr-auto font-semibold">
          {done.every((one) => !one.why) ? t('Descarga completa') : t('No se ha descargado todo')}
        </p>
        <Button kind="quiet" icon="x" label={t('Quitar este aviso')} onClick={() => ask('maps.dismiss')} />
      </div>
      {/* When everything went well there is nothing to tell part by part. */}
      <ul class="pb-1 text-sm">
        {done
          .filter((one, _, all) => all.some((other) => other.why) && one)
          .map((one) => (
            <li key={one.part} class="flex gap-2 py-0.5">
              <Icon
                name={one.why ? 'x' : 'check'}
                size={16}
                class={cx('mt-0.5 shrink-0', one.why ? 'text-red' : 'text-mint')}
              />
              <span>
                {t(PARTS[one.part])}
                {one.why && <span class="block text-paper-2">{one.why}</span>}
              </span>
            </li>
          ))}
      </ul>
    </div>
  )
}

/** The total, the room there is and the one button. */
function Press({ state }: { state: Download }) {
  const { job, total, free, ready, fits, choice, done } = state
  if (job)
    return (
      <div class="grid gap-3">
        <Progress
          label={t(PARTS[job.part])}
          detail={`${bytes(job.bytes)} / ${bytes(job.of)}`}
          value={job.value}
        />
        <Button busy={job.stopping} onClick={() => ask('maps.cancel')}>
          {job.stopping ? t('Cancelando…') : t('Cancelar la descarga')}
        </Button>
      </div>
    )
  const ticked = state.parts.some((one) => !one.why && choice[one.part])
  const words = !ready
    ? t('Calculando…')
    : total
      ? `${t('Descargar')} ${bytes(total)}`
      : ticked
        ? t('Ya está todo guardado')
        : t('Marca qué guardar')
  return (
    <div class="grid gap-2">
      <p class={cx('text-sm tabular-nums', fits ? 'text-paper-2' : 'text-red')}>
        {free == null
          ? t('No se sabe cuánto espacio queda')
          : fits
            ? t('Quedan ~ libres en este equipo', bytes(free))
            : t('No cabe: quedan ~ libres', bytes(free))}
      </p>
      <Button
        kind="primary"
        icon="download"
        class="h-13! w-full"
        disabled={!ready || !total || !fits}
        onClick={() => ask('maps.download')}
      >
        {words}
      </Button>
      {!done && <p class="text-paper-3 text-sm">{t('Solo se usa internet mientras se descarga.')}</p>}
    </div>
  )
}

function Panel() {
  const state = useSlice('download')
  if (!state) return <p class="pt-6 text-paper-2">{t('Calculando…')}</p>
  const { choice, route: points } = state
  const spain = choice.reach === 'spain'
  const hasRoute = points >= 2
  return (
    <div class="flex min-h-full flex-col pt-4">
      {/* A fieldset does not keep its height as a flex child. */}
      <div>
        <Segmented
          label={t('Qué zona')}
          value={choice.reach}
          options={[
            { value: 'view', label: t('Lo que ves') },
            {
              value: 'route',
              label: t('La ruta'),
              disabled: !hasRoute,
              hint: hasRoute ? undefined : t('Antes traza una ruta en Planificar'),
            },
            { value: 'spain', label: t('España') },
          ]}
          onChange={(reach) => choose({ ...choice, reach, center: undefined })}
          class="w-full auto-cols-auto! *:px-2!"
        />
      </div>
      <p class="pt-2 text-paper-2 text-sm">
        {state.centered
          ? t('Zona de ~ de lado alrededor del punto elegido.', meters(state.centered.metres))
          : choice.reach === 'view'
            ? t('Mueve el mapa: se guarda lo que quede dentro del marco.')
            : choice.reach === 'route'
              ? t('Un pasillo de 300 m a cada lado de la ruta del plan.')
              : t('Todo el país, con calles y caminos. Las fotos y el relieve se guardan por zonas.')}
      </p>
      {!spain && !state.job && (
        <div class="grid gap-2 pt-3">
          <Button
            icon={state.centered ? 'scan' : 'drone'}
            class="px-2! text-sm"
            disabled={!state.centered && !middle.value && choice.reach === 'view'}
            onClick={() =>
              choose(
                state.centered
                  ? { ...choice, center: undefined }
                  : scenery(choice.reach === 'route' ? 'route' : 'view', middle.value),
              )
            }
          >
            {state.centered ? t('Usar el marco del mapa') : t('Preparar sobrevuelo 3D')}
          </Button>
          {!state.centered && (
            <p class="text-paper-3 text-sm">
              {t('Calles al nivel 15, foto aérea y relieve. Revisa el tamaño antes de descargar.')}
            </p>
          )}
        </div>
      )}
      <fieldset class="pt-4">
        <legend class="sr-only">{t('Qué guardar')}</legend>
        <Heading>{t('Qué guardar')}</Heading>
        {state.parts
          .filter(({ part }) => !spain || part === 'streets')
          .map(({ part }) => (
            <Wanted key={part} part={part} state={state} on={!!choice[part]} />
          ))}
      </fieldset>
      <div class="grid gap-2 pt-5">
        <span class="font-semibold text-md">{t('Nivel de detalle')}</span>
        <Segmented
          label={t('Nivel de detalle')}
          value={String(choice.detail)}
          options={[
            { value: '0', label: t('Básico') },
            { value: '1', label: t('Normal') },
            { value: '2', label: t('Máximo') },
          ]}
          onChange={(next) => choose({ ...choice, detail: Number(next) })}
          class="w-full auto-cols-auto! *:px-2! compact:*:text-sm!"
        />
        <p class="text-paper-2 text-sm">
          {spain
            ? t('Calles hasta el nivel ~', state.with.streetZoom)
            : t(
                'La foto aérea distingue cosas de ~ m',
                figure(state.with.metres, state.with.metres < 1 ? 1 : 0),
              )}
        </p>
      </div>
      <Rare choice={choice} />
      <div class="foot -bottom-6 -mx-6 compact:-mx-4 -mb-6 sticky z-10 mt-auto grid gap-3 border-line border-t bg-night px-6 compact:px-4 pt-3 pb-6">
        {state.done && !state.job && <Outcome done={state.done} />}
        <Press state={state} />
      </div>
    </div>
  )
}

/** What will be saved, drawn on the map, and told to the core. */
function OnMap() {
  const state = useSlice('download')
  const reach = state?.choice.reach
  const map = useMap()
  const fixed = state?.centered ? JSON.stringify(state.centered.bounds) : ''
  const corridor = state?.corridor
  const line = corridor?.length ? JSON.stringify(corridor) : ''
  const bounds = useMapValue(['moveend', 'resize'], (map) => {
    const { clientWidth: w, clientHeight: h } = map.getContainer()
    const [l, top, r, bottom] = FRAME
    const corners = [
      [l, top],
      [r, top],
      [r, bottom],
      [l, bottom],
    ].map(([x = 0, y = 0]) => map.unproject([x * w, y * h]))
    const lon = corners.map((at) => Math.max(-180, Math.min(180, at.lng)))
    const lat = corners.map((at) => Math.max(-85, Math.min(85, at.lat)))
    return JSON.stringify([
      [Math.min(...lon), Math.min(...lat)],
      [Math.max(...lon), Math.max(...lat)],
    ])
  })
  useEffect(() => {
    const { lng, lat } = map.getCenter()
    middle.value = [lng, lat]
    // Keep the movable frame ready when the pilot unpins the selection.
    ask('maps.frame', { bounds: JSON.parse(bounds) })
    return () => {
      middle.value = undefined
    }
  }, [bounds, map])
  useEffect(() => {
    if (fixed) {
      const bounds = JSON.parse(fixed) as [Place, Place]
      const [[w, s], [e, n]] = bounds
      over.value = route(
        'scene-frame',
        [
          [w, s],
          [w, n],
          [e, n],
          [e, s],
          [w, s],
        ],
        '#f7f6f2',
        true,
      )
      goTo({ bounds })
      return () => {
        over.value = undefined
      }
    }
    if (reach === 'spain') goTo({ bounds: SPAIN })
    if (reach !== 'route' || !line) return
    const places = JSON.parse(line) as Place[]
    over.value = route('corridor', places)
    goTo({ bounds: around(places) })
    return () => {
      over.value = undefined
    }
  }, [reach, line, fixed])
  const saved =
    state &&
    !state.job &&
    state.ready &&
    (state.parts.some((p) => (p.part === 'aerial' || p.part === 'streets') && p.have) ||
      state.done?.some((p) => (p.part === 'aerial' || p.part === 'streets') && !p.why))
  if (reach === 'route' && (state?.route ?? 0) >= 2 && saved)
    return (
      <div class="absolute top-4 left-4">
        <Button
          icon="map"
          onClick={() => {
            mode.value = 'plan'
          }}
        >
          {t('Planificar')}
        </Button>
      </div>
    )
  if (fixed && saved)
    return (
      <div class="absolute top-4 left-4 flex flex-col items-start gap-2">
        <Flyby mark={state?.choice.center} />
      </div>
    )
  if (reach !== 'view' || fixed) return null
  const [l, top, r, bottom] = FRAME.map((share) => `${share * 100}%`)
  return (
    <div
      aria-hidden="true"
      class="pointer-events-none absolute border-2 border-paper/80 border-dashed"
      style={{ left: l, top, width: `calc(${r} - ${l})`, height: `calc(${bottom} - ${top})` }}
    >
      <span class="-top-0.5 -left-0.5 absolute bg-paper px-2 py-0.5 font-semibold text-ink text-sm">
        {t('Se guarda esto')}
      </span>
    </div>
  )
}

export default { Panel, OnMap, over } satisfies Mode
