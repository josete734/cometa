import { signal } from '@preact/signals'
import { useEffect, useRef, useState } from 'preact/hooks'
import { ask, call, useSlice } from '../bridge/client'
import { Button, Field } from '../kit/controls'
import { Icon } from '../kit/Icon'
import { Section, TEXT } from '../kit/layout'
import { item } from '../kit/lists'
import { Num } from '../kit/Num'
import { Sure, useLayer } from '../kit/overlay'
import { bytes, cx, daySaved, figure, meters, moment, NONE } from '../lib/format'
import { lang, t } from '../lib/t'
import { type Place, useMap } from '../map/MapView'
import { Pin } from '../map/Pin'
import { Flyby } from './Flyby'
import { goTo, type Mode, mode } from './mode'
import type { Found, Here, Named, Saved } from './types'

const mark = (at: [number, number] | null) => ask('maps.here', { at })
const flyOver = signal<((at: Place) => void) | null>(null)

function show(found: Found) {
  if ('bounds' in found) {
    mark(null)
    return goTo({ bounds: found.bounds })
  }
  goTo({ center: found.at, zoom: 16 })
  mark(found.at)
}

/** «Cambrils · Tarragona, ES», with the country as the user calls it. */
const withCountry = (found: Found): Found => {
  const country = new Intl.DisplayNames(lang.value, { type: 'region' })
  return { ...found, name: found.name.replace(/\b[A-Z]{2}$/, (code) => country.of(code) ?? code) }
}

/** A town, a city or coordinates. */
function Search({ marked, onFound }: { marked?: string; onFound: (found: Found[] | null) => void }) {
  const [query, setQuery] = useState('')
  const [found, setFound] = useState<Found[] | null>(null)
  const latest = useRef(0)
  const set = (next: Found[] | null) => {
    setFound(next)
    onFound(next)
  }
  const look = (typed: string) => {
    setQuery(typed)
    const request = ++latest.current
    // Enter may be pressed before the new reply, even for an invalid point.
    set(null)
    if (typed.trim().length < 2) return
    call<Found[]>('maps.find', { q: typed.slice(0, 100) })
      .then((next) => latest.current === request && set(next.map(withCountry)))
      .catch(() => {})
  }
  // Once a place is chosen, or the map is tapped, the results make way for its sheet.
  const pick = (one: Found) => {
    look('')
    show(one)
  }
  // biome-ignore lint/correctness/useExhaustiveDependencies: only a new mark clears the search.
  useEffect(() => {
    if (marked) look('')
  }, [marked])
  return (
    <>
      {/* Heard before the field, which lets go of the focus on Enter. */}
      <form
        class="pt-4"
        onSubmit={(event) => event.preventDefault()}
        onKeyDownCapture={(event) => {
          if (event.key === 'Enter' && found?.[0]) pick(found[0])
        }}
      >
        <Field
          label={t('Buscar un lugar')}
          placeholder={t('Pueblo o coordenadas')}
          value={query}
          maxLength={100}
          onInput={look}
          end={
            query ? (
              <Button kind="quiet" icon="x" label={t('Borrar la búsqueda')} onClick={() => look('')} />
            ) : undefined
          }
        />
      </form>
      {found && (
        <ul aria-label={t('Resultados')} class="pt-1">
          {found.map((one) => (
            <li key={JSON.stringify(one)} class="flex">
              <button type="button" class={cx(item(false), 'min-h-12 px-1!')} onClick={() => pick(one)}>
                <Icon name="map-pin" size={18} class="text-paper-3" />
                <span class="min-w-0 truncate">{one.name}</span>
              </button>
            </li>
          ))}
          {!found.length && (
            <li class="py-3 text-paper-2">
              {/\d/.test(query) && /^[\s\d.,;°º'’′"”″+NSEWO-]+$/i.test(query)
                ? t('Revisa las coordenadas. Separa la latitud y la longitud con una coma y un espacio.')
                : t('Nada con ese nombre. Prueba con un pueblo, una ciudad o unas coordenadas.')}
            </li>
          )}
        </ul>
      )}
    </>
  )
}

/** When and how high a drone that is gone was last seen. */
const seen = ({ when, height }: Named) =>
  [when != null && moment(when), height != null && t('a ~ de altura', meters(height))]
    .filter(Boolean)
    .join(' · ')

/** The places that are somewhere, and why the others are not. */
function Places() {
  const places = useSlice('maps')?.places
  return (
    <Section title={t('Ir a')}>
      <ul>
        {places?.map((place) => {
          const inside = (
            <>
              <Icon
                name={
                  place.id === 'drone'
                    ? 'drone'
                    : place.id === 'pilot'
                      ? 'user'
                      : place.id === 'home'
                        ? 'house'
                        : 'tree-pine'
                }
                size={18}
                class="shrink-0 text-paper-3"
              />
              <span class="min-w-0 flex-1">
                <span class="block font-medium">{place.name}</span>
                <span class="block text-paper-2 text-sm empty:hidden">
                  {place.at ? seen(place) : place.detail}
                </span>
              </span>
              {place.at && <span class="shrink-0 text-paper-2 text-sm tabular-nums">{place.detail}</span>}
            </>
          )
          return (
            <li key={place.id} class="flex">
              {place.at ? (
                <button
                  type="button"
                  class={cx(item(false), 'min-h-13 px-1! py-1.5')}
                  onClick={() => {
                    const at = place.at as [number, number]
                    // A moving or approximate position must not leave a fixed pin.
                    if (
                      (place.id === 'pilot' && place.detail) ||
                      (place.id === 'drone' && place.height == null)
                    ) {
                      mark(null)
                      goTo({ center: at, zoom: place.id === 'pilot' ? 11 : 16 })
                    } else show({ name: place.name, at })
                  }}
                >
                  {inside}
                </button>
              ) : (
                <div class="flex min-h-13 w-full items-center gap-4 border-line border-b px-1 py-1.5 text-paper-3">
                  {inside}
                </div>
              )}
            </li>
          )
        })}
      </ul>
    </Section>
  )
}

function Zones({ zones }: { zones: Here['zones'] }) {
  if (!zones) return <p class="pt-3 text-paper-2">{t('Mirando las zonas…')}</p>
  if (!zones.data)
    return (
      <div class="grid justify-items-start gap-2 pt-3">
        <p class="text-paper-2">{t('No hay datos de zonas de vuelo. No se sabe qué hay aquí.')}</p>
        <Button onClick={() => ask('page', { to: 'settings', at: 'zones' })}>
          {t('Descargar las zonas')}
        </Button>
      </div>
    )
  return (
    <div class="pt-3">
      <p class={cx('flex items-center gap-2 font-semibold', TEXT[zones.tone])}>
        <Icon name={zones.hits.length ? 'triangle-alert' : 'info'} size={18} class="shrink-0" />
        {zones.title}
      </p>
      <ul class="selectable">
        {zones.hits.map((hit, i) => (
          // biome-ignore lint/suspicious/noArrayIndexKey: two zones may carry the same name
          <li key={i} class="border-line border-b py-2.5">
            <p class="break-words font-medium">{hit.title}</p>
            <p class="text-paper-2 text-sm">
              {hit.group} · {hit.kind}
              {!hit.active && ` · ${t('Fuera de horario')}`}
            </p>
            <p class="text-paper-2 text-sm">
              {hit.limits} · {hit.reason}
            </p>
            {(hit.message || hit.contact) && (
              <details class="text-sm">
                <summary class="flex min-h-11 items-center gap-1 text-paper-2 hover:text-paper">
                  <Icon name="chevron-right" size={16} />
                  {t('Qué pide y a quién')}
                </summary>
                <p class="break-words pb-1 text-paper-2">{hit.message}</p>
                <p class="break-words text-paper-2">{hit.contact}</p>
              </details>
            )}
          </li>
        ))}
      </ul>
      {!!zones.more && (
        <p class="pt-2 text-paper-2 text-sm">{t('y ~ zonas más en este punto', zones.more)}</p>
      )}
      <p class="pt-2 text-paper-3 text-sm">
        {t('Datos de ENAIRE del ~. No es una autorización de vuelo.', daySaved(zones.date, 'short'))}
      </p>
    </div>
  )
}

/** What is known about the marked point. */
function Sheet({ here }: { here: Here }) {
  const { wind } = here
  useLayer(() => mark(null))
  return (
    <section aria-label={t('Aquí')} class="pt-6">
      <header class="flex items-center gap-2 border-line border-b pb-2">
        <span class="size-3 rotate-45 bg-flare" />
        <h2 class="display mr-auto pl-1 text-d2">{t('Aquí')}</h2>
        <Button kind="quiet" icon="x" label={t('Quitar la marca')} autofocus onClick={() => mark(null)} />
      </header>
      <div class="flex items-center gap-2 pt-1">
        <p class="selectable mr-auto font-mono text-sm">{here.coords}</p>
        <Button
          kind="quiet"
          icon="copy"
          label={t('Copiar las coordenadas')}
          onClick={() => ask('maps.copy')}
        />
      </div>
      {here.from && <p class="text-paper-2 text-sm">{here.from}</p>}
      <dl class="grid grid-cols-2 gap-4 border-line border-b py-3">
        <div>
          <dt class="text-paper-2 text-sm">{t('Altitud del terreno')}</dt>
          <dd class="flex items-baseline gap-1.5">
            <Num
              value={here.looking ? NONE : figure(here.height)}
              class={here.height == null ? 'text-d2 text-paper-3' : 'text-d4'}
            />
            {here.height != null && <span class="text-paper-2">m</span>}
          </dd>
          {!here.looking && here.height == null && (
            <dd class="text-paper-3 text-sm">{t('Sin relieve descargado')}</dd>
          )}
        </div>
        <div>
          <dt class="text-paper-2 text-sm">{t('Viento a 10 m')}</dt>
          {wind.wind ? (
            <dd
              class={cx(
                'flex items-center gap-2 text-balance pt-2 font-semibold text-md',
                wind.wind.tone !== 'ok' && TEXT[wind.wind.tone],
              )}
            >
              {wind.wind.from != null && (
                <span class="flex shrink-0" style={{ transform: `rotate(${wind.wind.from + 180}deg)` }}>
                  <Icon name="navigation-2" size={18} />
                </span>
              )}
              {wind.wind.text}
            </dd>
          ) : (
            <dd class="pt-1 text-paper-3 text-sm">{wind.why}</dd>
          )}
          {wind.wind?.aloft && <dd class="pt-1 text-paper-3 text-sm">{wind.wind.aloft}</dd>}
        </div>
      </dl>
      <Zones zones={here.zones} />
    </section>
  )
}

function name(saved: Saved): string {
  if (saved.kind === 'spain') return t('España, calles y caminos')
  if (saved.kind === 'streets') return t('Calles y caminos')
  if (saved.kind === 'relief') return t('Relieve')
  if (saved.kind === 'surface') return t('Alturas LiDAR')
  if (saved.layer === 'topo') return t('Topográfico')
  return saved.layer === 'forest' ? t('Vegetación') : t('Foto aérea')
}

// Keep both coordinates together even when three actions share a narrow row.
const position = ([east, north]: Saved['anchor']) => `${north.toFixed(2)},\u00a0${east.toFixed(2)}`

function areaName(saved: Saved): string {
  return saved.near ? `${name(saved)} · ${t('Cerca de ~', saved.near)}` : name(saved)
}

/** What is on this computer: go there, take it out or delete it. */
function Kept() {
  const library = useSlice('maps')
  const preview = flyOver.value
  const [dropping, setDropping] = useState<Saved>()
  const saved = library?.saved
  return (
    <Section title={t('Mapas guardados')}>
      {saved === null && <p class="py-3 text-paper-2">{t('Leyendo los mapas…')}</p>}
      {saved?.length === 0 && (
        <div class="grid justify-items-start gap-3 py-3">
          <p class="text-paper-2">{t('Aún no hay ninguno. Guarda una zona y la verás sin conexión.')}</p>
          <Button onClick={() => (mode.value = 'download')}>{t('Descargar un mapa')}</Button>
        </div>
      )}
      <ul>
        {saved?.map((one) => (
          <li key={one.id} class="flex items-center border-line border-b">
            <button
              type="button"
              class="min-h-14 min-w-0 flex-1 py-1.5 text-left hover:bg-plate-2"
              onClick={() => {
                mark(one.kind === 'spain' ? null : one.anchor)
                goTo({ bounds: one.bounds })
              }}
            >
              <span class="block font-medium">{name(one)}</span>
              {one.near && (
                <span data-saved-near class="block text-ice text-sm [overflow-wrap:anywhere]">
                  {t('Cerca de ~', one.near)}
                </span>
              )}
              <span class="block text-paper-2 text-sm tabular-nums">
                {[
                  one.date && daySaved(one.date, 'short'),
                  bytes(one.bytes),
                  one.metres != null && t('~ m por punto', figure(one.metres, one.metres < 1 ? 2 : 1)),
                  one.kind === 'spain' ? null : one.away ? t('a ~ de ti', one.away) : position(one.anchor),
                ]
                  .filter(Boolean)
                  .join(' · ')}
              </span>
            </button>
            {preview && (one.layer === 'aerial' || one.kind === 'streets') && (
              <Button
                data-saved-flyby={one.layer ?? one.kind}
                kind="quiet"
                icon="drone"
                label={`${t('Sobrevolar')} · ${areaName(one)} · ${position(one.anchor)}`}
                disabled={library?.busy}
                onClick={() => preview(one.anchor)}
              />
            )}
            {one.kind === 'photo' && (
              <Button
                kind="quiet"
                icon="share-2"
                label={t('Exportar como imagen')}
                busy={library?.exporting === one.id}
                disabled={!!library?.exporting}
                onClick={() => ask('maps.export', { id: one.id })}
              />
            )}
            <Button
              kind="quiet"
              icon="trash-2"
              label={t('Borrar el mapa')}
              disabled={library?.busy}
              onClick={() => setDropping(one)}
            />
          </li>
        ))}
      </ul>
      {dropping && (
        <Sure
          title={t('¿Borrar este mapa?')}
          yes={t('Borrar el mapa')}
          onClose={() => setDropping(undefined)}
          onYes={() => ask('maps.delete', { id: dropping.id })}
        >
          <p>
            {t(
              '~ del ~. Se liberan ~.',
              areaName(dropping),
              daySaved(dropping.date, 'short'),
              bytes(dropping.bytes),
            )}
          </p>
          <p>{t('Para verlo sin conexión habrá que descargarlo otra vez.')}</p>
        </Sure>
      )}
    </Section>
  )
}

function Panel() {
  const [found, setFound] = useState<Found[] | null>(null)
  const here = useSlice('here')
  return (
    <>
      <Search marked={here?.coords} onFound={setFound} />
      {!found && (here ? <Sheet here={here} /> : <Places />)}
      {!here && <p class="pt-3 text-paper-3 text-sm">{t('Toca el mapa para saber qué hay en un punto.')}</p>}
      <Kept />
    </>
  )
}

/** A tap leaves a mark; without a pointer, the button marks the middle. */
function OnMap() {
  const map = useMap()
  const here = useSlice('here')
  useEffect(() => {
    const tap = (event: { lngLat: { lng: number; lat: number } }) =>
      mark([event.lngLat.lng, event.lngLat.lat])
    map.on('click', tap)
    return () => void map.off('click', tap)
  }, [map])
  return (
    <>
      {here && (
        <Pin at={here.at} front>
          <span class="pointer-events-none block size-4 rotate-45 border-2 border-night bg-flare outline-2 outline-flare" />
        </Pin>
      )}
      <div class="absolute top-4 left-4 flex flex-col items-start gap-2">
        <Button
          icon="crosshair"
          label={t('Marcar el centro del mapa')}
          onClick={() => {
            const { lng, lat } = map.getCenter()
            mark([lng, lat])
          }}
        />
        <Flyby mark={here?.at} shortcut={flyOver} />
      </div>
    </>
  )
}

export default { Panel, OnMap } satisfies Mode
