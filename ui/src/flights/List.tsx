import { useState } from 'preact/hooks'
import { ask } from '../bridge/client'
import { Button, Segmented, Switch, takeFocus } from '../kit/controls'
import { Icon, type IconName } from '../kit/Icon'
import { Empty, Page } from '../kit/layout'
import { item, Rows } from '../kit/lists'
import { Num } from '../kit/Num'
import { Popover } from '../kit/overlay'
import { Thread } from '../kit/Thread'
import { clock, cx, day, meters, moment, NONE } from '../lib/format'
import { t } from '../lib/t'
import { useJson } from './json'
import type { Flights, Row } from './types'

type Filter = 'all' | 'video' | 'sightings' | 'gps'

const PASSES: Record<Filter, (row: Row) => boolean> = {
  all: () => true,
  video: (row) => row.video,
  sightings: (row) => row.sightings > 0,
  gps: (row) => row.gps,
}

/** Without accents or capitals. */
const fold = (text: string) =>
  text
    .normalize('NFD')
    .replace(/\p{Diacritic}/gu, '')
    .toLocaleLowerCase()

/** Everything a flight can be looked for by. */
function words(row: Row): string {
  const dates =
    row.when == null
      ? []
      : [day(row.when), day(row.when, 'short'), new Date(row.when * 1000).toLocaleDateString('sv')]
  return fold([row.name, row.source, ...dates].join(' '))
}

export function matching(rows: Row[], filter: Filter, query: string): Row[] {
  const parts = fold(query).split(/\s+/).filter(Boolean)
  return rows.filter((row) => {
    if (!PASSES[filter](row)) return false
    if (!parts.length) return true
    const all = words(row)
    return parts.every((part) => all.includes(part))
  })
}

/** What the pilot left typed and chosen when a flight was opened. */
const kept = { filter: 'all' as Filter, query: '', at: '' }

const COLUMNS =
  'grid grid-cols-[minmax(0,15rem)_minmax(8rem,1fr)_5.5rem_5rem_5.5rem_9rem] items-center gap-5 compact:grid-cols-[minmax(0,12rem)_minmax(5rem,1fr)_4.5rem_4.5rem_10rem] compact:gap-3 tight:grid-cols-[minmax(0,1fr)_4.5rem_4.5rem]'

export function List({ flights }: { flights: Flights }) {
  const { value: rows, failed, retry } = useJson<Row[]>(flights.rows)
  const [filter, setFilter] = useState(kept.filter)
  const [query, setQuery] = useState(kept.query)
  const [more, setMore] = useState(false)
  kept.filter = filter
  kept.query = query
  const shown = rows ? matching(rows, filter, query) : []
  const back = shown.findIndex((row) => row.id === kept.at)
  const open = () => ask('flights.open_csv')
  return (
    <Page
      title={t('Vuelos')}
      bleed
      tools={
        <>
          {!!rows?.length && (
            <label class="cut cut-8 edge flex h-11 w-72 min-w-0 shrink items-center gap-2.5 bg-plate-2 px-3.5 focus-within:bg-plate-3 compact:w-52">
              <Icon name="search" size={18} class="shrink-0 text-paper-3" />
              <input
                type="text"
                aria-label={t('Buscar vuelos')}
                placeholder={t('Fecha o nombre')}
                value={query}
                onInput={(event) => setQuery(event.currentTarget.value)}
                class="w-full min-w-0 bg-transparent"
              />
            </label>
          )}
          {!!rows?.length && (
            <Button icon="folder-open" onClick={open}>
              <span class="tight:sr-only">{t('Abrir CSV…')}</span>
            </Button>
          )}
          <span class="relative">
            <Button
              icon="ellipsis-vertical"
              label={t('Registro y recuperación')}
              pressed={more}
              aria-expanded={more}
              onClick={() => setMore(!more)}
            />
            {more && <More flights={flights} onClose={() => setMore(false)} />}
          </span>
        </>
      }
    >
      <div class="flex h-full flex-col">
        {flights.journal.recording != null && (
          <p role="status" class="flex min-h-11 items-center gap-3 px-8 compact:px-5">
            <span class="size-2.5 shrink-0 rounded-full bg-red-solid" />
            {t('Grabando este vuelo: ~ lecturas', flights.journal.recording)}
            <Button kind="quiet" onClick={() => ask('flights.open', { id: 'live' })}>
              {t('Ver el vuelo hasta ahora')}
            </Button>
          </p>
        )}
        {!flights.journal.on && (
          <p role="status" class="flex min-h-14 flex-wrap items-center gap-3 px-8 compact:px-5">
            <Icon name="triangle-alert" class="shrink-0 text-amber" />
            <span class="mr-auto">{t('El registro está apagado: los próximos vuelos no se guardarán')}</span>
            <Button onClick={() => ask('flights.journal', { on: true })}>{t('Encender el registro')}</Button>
          </p>
        )}
        {flights.recovering && (
          <p role="status" class="flex min-h-14 items-center gap-3 px-8 text-paper-2 compact:px-5">
            <Icon name="loader-circle" class="animate-spin" />
            {t('Recuperando el vídeo…')}
          </p>
        )}
        {failed ? (
          <div role="alert" class="flex flex-wrap items-center gap-3 px-8 py-4 compact:px-5">
            <Icon name="triangle-alert" class="text-amber" />
            {t('No se pudo cargar la lista de vuelos.')}
            <Button icon="rotate-ccw" data-flight-retry="" onClick={retry}>
              {t('Reintentar')}
            </Button>
          </div>
        ) : !rows ? (
          <p role="status" class="flex items-center gap-3 px-8 pt-6 text-paper-2 compact:px-5">
            <Icon name="loader-circle" class="animate-spin" />
            {t('Leyendo los vuelos guardados…')}
          </p>
        ) : !rows.length ? (
          <div class="overflow-y-auto px-8 compact:px-5">
            <Empty
              icon="history"
              title={t('Aquí aparecerá cada vuelo')}
              action={
                <>
                  <Button kind="primary" icon="folder-open" onClick={open}>
                    {t('Abrir CSV…')}
                  </Button>
                  <Button icon="link" onClick={() => ask('page', { to: 'connect' })}>
                    {t('Conectar un dron')}
                  </Button>
                </>
              }
            >
              {t(
                'Con el registro encendido, Cometa guarda la altura, la batería, la posición y el enlace de cada vuelo, salvo los del simulador. También puedes abrir un CSV de telemetría.',
              )}
            </Empty>
          </div>
        ) : (
          <>
            <div class="flex min-h-14 flex-wrap items-center gap-4 px-8 pb-2 compact:px-5">
              <Segmented
                label={t('Qué vuelos se ven')}
                value={filter}
                onChange={setFilter}
                options={[
                  { value: 'all', label: t('Todos') },
                  { value: 'video', label: t('Vídeo') },
                  { value: 'sightings', label: t('Avistamientos') },
                  { value: 'gps', label: t('GPS') },
                ]}
              />
              <span role="status" class="text-paper-3 text-sm tabular-nums">
                {shown.length === rows.length
                  ? t('~ vuelos', rows.length)
                  : t('~ de ~ vuelos', shown.length, rows.length)}
              </span>
            </div>
            {shown.length ? (
              <>
                <div
                  aria-hidden="true"
                  class={cx(COLUMNS, 'border-line border-b px-8 pb-1.5 text-paper-3 text-sm compact:px-5')}
                >
                  <span>{t('Fecha')}</span>
                  <span class="tight:hidden">{t('Altura del vuelo')}</span>
                  <span class="text-right">{t('Duración')}</span>
                  <span class="text-right">{t('Altura máx.')}</span>
                  <span class="text-right compact:hidden">{t('Distancia')}</span>
                  <span class="tight:hidden" />
                </div>
                <Rows
                  items={shown}
                  height={72}
                  label={t('Vuelos guardados')}
                  at={back >= 0 ? back : undefined}
                  class="min-h-0 flex-1"
                >
                  {(row) => <Flight row={row} />}
                </Rows>
              </>
            ) : (
              <div class="px-8 compact:px-5">
                <Empty
                  icon="search"
                  title={t('Ningún vuelo coincide')}
                  action={
                    <Button
                      onClick={() => {
                        setQuery('')
                        setFilter('all')
                      }}
                    >
                      {t('Ver todos los vuelos')}
                    </Button>
                  }
                />
              </div>
            )}
          </>
        )}
      </div>
    </Page>
  )
}

function More({ flights, onClose }: { flights: Flights; onClose: () => void }) {
  return (
    <Popover
      label={t('Registro y recuperación')}
      onClose={onClose}
      class="cut-16 top-13 right-0 grid w-96 gap-4 p-5"
    >
      <div class="flex items-center gap-4">
        <div class="min-w-0 flex-1">
          <div class="font-medium">{t('Registro de vuelos')}</div>
          <p class="text-paper-2 text-sm">
            {t(
              'Altura, batería, posición y enlace de cada vuelo, en este equipo. Con ELRS no se guarda la altura.',
            )}
          </p>
        </div>
        <Switch
          on={flights.journal.on}
          label={t('Registro de vuelos')}
          onChange={(on) => ask('flights.journal', { on })}
        />
      </div>
      <div class="grid gap-2 border-line border-t pt-4">
        <Button
          icon="rotate-ccw"
          busy={flights.recovering}
          onClick={() => {
            onClose()
            ask('flights.recover')
          }}
        >
          {t('Recuperar un vídeo…')}
        </Button>
        <p class="text-paper-2 text-sm">
          {t('Para una grabación HEVC que se cortó. Crea un MP4 al lado y no toca el original')}
        </p>
      </div>
    </Popover>
  )
}

function Mark({ icon, name, count }: { icon: IconName; name: string; count?: number }) {
  return (
    <span class="flex items-center gap-1 tabular-nums" title={name}>
      <Icon name={icon} size={18} />
      <span class="sr-only">{name}</span>
      {count}
    </span>
  )
}

function Figure({ value, class: cls }: { value: string; class?: string }) {
  return (
    <span class={cx('text-right', cls)}>
      <Num value={value} class="text-d1" />
    </span>
  )
}

function Flight({ row }: { row: Row }) {
  const when = row.when == null ? t('Sin fecha') : moment(row.when)
  const title = row.name ?? when
  return (
    <button
      type="button"
      ref={row.id === kept.at ? takeFocus : undefined}
      onClick={() => {
        kept.at = row.id
        ask('flights.open', { id: row.id })
      }}
      class={cx(item(false), COLUMNS, 'h-full px-8! compact:px-5!')}
    >
      <span class="min-w-0">
        <span class="block truncate font-medium">{title}</span>
        <span class="block truncate text-paper-2 text-sm">
          {row.name ? `${when} · ${row.source}` : row.source}
        </span>
      </span>
      {row.heights.some((h) => h != null) ? (
        <Thread
          // Its own scale: the shape is what tells a flight apart, the figure says how high.
          trace={{ heights: row.heights, top: Math.max(row.alt ?? 0, 15), photos: [], takes: [] }}
          class="h-11 w-full tight:hidden"
        />
      ) : (
        <span class="truncate text-paper-3 text-sm tight:hidden">{t('Sin altura')}</span>
      )}
      <Figure value={clock(row.duration)} />
      <Figure value={meters(row.alt)} />
      <Figure value={row.gps ? meters(row.distance) : NONE} class="compact:hidden" />
      <span class="flex justify-end gap-3 text-paper-2 tight:hidden">
        {row.video && <Mark icon="video" name={t('Con vídeo')} />}
        {row.photos > 0 && <Mark icon="camera" name={t('Fotos')} count={row.photos} />}
        {row.sightings > 0 && <Mark icon="binoculars" name={t('Avistamientos')} count={row.sightings} />}
        {row.gps && <Mark icon="map-pin" name={t('GPS')} />}
      </span>
    </button>
  )
}
