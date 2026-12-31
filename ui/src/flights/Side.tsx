import { useMemo, useState } from 'preact/hooks'
import { ask } from '../bridge/client'
import { Button, Segmented, Select } from '../kit/controls'
import { Icon } from '../kit/Icon'
import { Fact, FILL } from '../kit/layout'
import { item, Rows } from '../kit/lists'
import { Dialog } from '../kit/overlay'
import { clock, cx, figure, meters } from '../lib/format'
import { t } from '../lib/t'
import { instruments } from './Charts'
import { CAUSES, type Data, type Film, instant, KINDS, type Kind, type Photo, seek } from './types'

type Tab = 'events' | 'photos' | 'facts'

export function Side({ data, at, repeat }: { data: Data; at: number; repeat: Film['repeat'] }) {
  const [tab, setTab] = useState<Tab>(
    data.photos.length
      ? 'photos'
      : data.events.length || data.skipped || data.unreadable || data.truncated || data.dropped
        ? 'events'
        : 'facts',
  )
  return (
    <aside class="flex w-90 shrink-0 flex-col gap-2 compact:w-64 tight:h-80 tight:w-full">
      <Segmented
        class="shrink-0 compact:text-sm compact:*:px-1.5"
        label={t('Más del vuelo')}
        value={tab}
        onChange={setTab}
        options={[
          { value: 'events', label: t('Qué pasó') },
          { value: 'photos', label: t('Fotos') },
          { value: 'facts', label: t('Datos') },
        ]}
      />
      {tab === 'events' && <Events data={data} at={at} />}
      {tab === 'photos' && <Photos photos={data.photos} />}
      {tab === 'facts' && <Facts data={data} repeat={repeat} />}
    </aside>
  )
}

export function activeEvent(event: Data['events'][number], at: number) {
  return (
    (at > event.from || (at === event.from && event.includeStart !== false)) &&
    (at < event.to || (at === event.to && event.includeEnd !== false))
  )
}

export function aroundEvent(at: number, length: number) {
  return { from: Math.max(0, at - 2), to: Math.min(length, at + 2) }
}

function Events({ data, at }: { data: Data; at: number }) {
  const notes = [
    data.unreadable > 0 && t('~ vídeos no se pueden leer', data.unreadable),
    data.truncated && t('Hay más incidencias de las que se enseñan'),
    data.dropped > 0 && t('El grabador descartó ~ fotogramas', data.dropped),
    data.skipped > 0 && t('Filas omitidas: ~', data.skipped),
  ].filter(Boolean)
  return (
    <>
      {data.events.length ? (
        <Rows items={data.events} height={56} label={t('Qué pasó')} class="min-h-0 flex-1">
          {(event, i) => {
            const cause = CAUSES[event.kind]
            return (
              <div class="flex h-full items-center">
                <button
                  type="button"
                  aria-current={activeEvent(event, at)}
                  data-flight-event={i}
                  onClick={() => ask('film.event', { n: i })}
                  class={cx(item(activeEvent(event, at)), 'h-full min-w-0 flex-1 gap-2! px-2!')}
                >
                  <span class={cx('size-2 shrink-0 rotate-45', FILL[cause.tone])} />
                  <span class="line-clamp-2 min-w-0 flex-1 text-sm">{t(cause.text)}</span>
                  <span class="shrink-0 text-right text-sm tabular-nums">
                    {clock(event.from)}
                    {event.to - event.from >= 1 && <span class="block text-paper-3">{clock(event.to)}</span>}
                  </span>
                </button>
                {data.length >= 1 && (
                  <Button
                    kind="quiet"
                    icon="repeat"
                    data-flight-around={i}
                    label={t('Repetir alrededor de ~', instant(event.at))}
                    onClick={() => ask('film.loop', aroundEvent(event.at, data.length))}
                  />
                )}
              </div>
            )
          }}
        </Rows>
      ) : (
        <p class="flex flex-1 items-center gap-3 text-paper-2">
          <Icon name="circle-check" class="text-mint" />
          {t('No se ha anotado ninguna incidencia')}
        </p>
      )}
      {notes.map((note) => (
        <p key={String(note)} class="text-amber text-sm">
          {note}
        </p>
      ))}
    </>
  )
}

function Photos({ photos }: { photos: Photo[] }) {
  const [kind, setKind] = useState<Kind | 'all'>('all')
  const [open, setOpen] = useState<number | null>(null)
  const kinds = [...new Set(photos.map((photo) => photo.kind))]
  const shown = photos
    .map((photo, n) => ({ photo, n }))
    .filter(({ photo }) => kind === 'all' || photo.kind === kind)
  if (!photos.length)
    return <p class="flex flex-1 items-center text-paper-2">{t('En este vuelo no se guardó ninguna foto')}</p>
  return (
    <>
      {kinds.length > 1 && (
        <Select
          label={t('Qué fotos se ven')}
          value={kind}
          onChange={setKind}
          options={[
            { value: 'all', label: `${t('Todos')} (${photos.length})` },
            ...kinds.map((k) => ({
              value: k,
              label: `${t(KINDS[k])} (${photos.filter((photo) => photo.kind === k).length})`,
            })),
          ]}
        />
      )}
      <ul class="grid min-h-0 flex-1 grid-cols-2 content-start gap-2 overflow-y-auto">
        {shown.map(({ photo, n }, i) => (
          <li key={photo.src}>
            <button type="button" onClick={() => setOpen(i)} class="relative block w-full bg-plate-2">
              <img
                src={photo.src}
                alt={t('Foto del instante ~', clock(photo.at))}
                loading="lazy"
                class="aspect-[16/9] w-full object-cover"
              />
              <span class="on-video absolute bottom-1 left-1.5 text-sm tabular-nums">{clock(photo.at)}</span>
              <span class="sr-only">{`${t(KINDS[photo.kind])} ${n + 1}`}</span>
            </button>
          </li>
        ))}
      </ul>
      {open != null && shown[open] && (
        <Viewer
          photo={shown[open].photo}
          n={shown[open].n}
          place={[open + 1, shown.length]}
          onStep={(by) => setOpen((open + by + shown.length) % shown.length)}
          onClose={() => setOpen(null)}
        />
      )}
    </>
  )
}

function Viewer({
  photo,
  n,
  place,
  onStep,
  onClose,
}: {
  photo: Photo
  n: number
  place: [number, number]
  onStep: (by: number) => void
  onClose: () => void
}) {
  const sure = photo.confidence == null ? '' : ` · ${figure(photo.confidence * 100)} %`
  return (
    <Dialog
      title={t(KINDS[photo.kind])}
      onClose={onClose}
      wide
      actions={
        <>
          <Button
            icon="chevron-left"
            label={t('Foto anterior')}
            disabled={place[1] < 2}
            onClick={() => onStep(-1)}
          />
          <Button
            icon="chevron-right"
            label={t('Foto siguiente')}
            disabled={place[1] < 2}
            onClick={() => onStep(1)}
          />
          <Button
            icon="external-link"
            class="mr-auto"
            onClick={() => ask('review.open', { what: 'photo', n })}
          >
            {t('Abrir el archivo')}
          </Button>
          <Button
            kind="primary"
            onClick={() => {
              seek(photo.at)
              onClose()
            }}
          >
            {t('Ir a este momento')}
          </Button>
        </>
      }
    >
      <img
        src={photo.large}
        alt={t('Foto del instante ~', clock(photo.at))}
        class="max-h-[55vh] w-full object-contain"
      />
      <p class="text-sm tabular-nums">
        {`${place[0]} / ${place[1]} · ${clock(photo.at)}${photo.model ? ` · ${photo.model}` : ''}${sure}`}
      </p>
    </Dialog>
  )
}

function Facts({ data, repeat }: { data: Data; repeat: Film['repeat'] }) {
  const from = repeat?.[0] ?? 0
  const to = repeat?.[1] ?? Infinity
  const local = useMemo(() => (Number.isFinite(to) ? instruments(data, from, to) : []), [data, from, to])
  const peaks = useMemo(() => instruments(data), [data])
  return (
    <dl class="min-h-0 flex-1 overflow-y-auto" tabIndex={0}>
      {repeat && (
        <>
          <Fact label={t('Tramo A–B')}>{instant(to - from)}</Fact>
          {local.length ? (
            <Peaks peaks={local} local />
          ) : (
            <Fact label={t('Lecturas')}>{t('Sin lecturas')}</Fact>
          )}
          {data.every > 1 && (
            <div>
              <dt class="sr-only">{t('Lecturas')}</dt>
              <dd class="py-2 text-sm text-amber">{t('El tramo solo incluye las lecturas visibles.')}</dd>
            </div>
          )}
          <div>
            <dt class="pt-4 font-medium">{t('Vuelo completo')}</dt>
            <dd />
          </div>
        </>
      )}
      <Fact label={t('Duración')}>{clock(data.length)}</Fact>
      {data.distance != null && <Fact label={t('Distancia')}>{meters(data.distance)}</Fact>}
      <Peaks peaks={peaks} />
      <Fact label={t('Lecturas')}>{figure(data.samples)}</Fact>
      {data.clips.map((clip, i) => (
        <Fact key={clip.from} label={t('Vídeo ~', i + 1)}>
          {`${clock(clip.from)} – ${clock(clip.to)}`}
          {clip.estimated && <span class="block text-amber text-sm">{t('Hora estimada')}</span>}
          {clip.partial && <span class="block text-amber text-sm">{t('Incompleto')}</span>}
        </Fact>
      ))}
    </dl>
  )
}

function Peaks({ peaks, local = false }: { peaks: ReturnType<typeof instruments>; local?: boolean }) {
  return (
    <>
      {peaks.map((signal) => (
        <Fact label={t(signal.peak)} key={signal.id}>
          <button
            type="button"
            class="flex min-h-11 flex-col items-end justify-center whitespace-nowrap hover:text-flare"
            data-flight-peak={local ? `ab-${signal.id}` : signal.id}
            title={t('Ir a este momento')}
            onClick={() => seek(signal.at)}
          >
            <span class="sr-only">{t(signal.peak)} </span>
            <span>
              {figure(signal.value, signal.digits)} {signal.unit}
            </span>
            <span class="flex items-center gap-1 text-flare text-sm">
              <Icon name="play" size={12} />
              {instant(signal.at)}
            </span>
          </button>
        </Fact>
      ))}
    </>
  )
}
