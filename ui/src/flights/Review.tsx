import { useEffect, useMemo, useState } from 'preact/hooks'
import { ask, call, slice, useSlice } from '../bridge/client'
import { REPLAY } from '../bridge/video'
import { Video } from '../cockpit/Stage'
import { Button, Segmented, Select, takeFocus } from '../kit/controls'
import { Icon } from '../kit/Icon'
import { Num } from '../kit/Num'
import { type Moment, Timeline } from '../kit/Timeline'
import { clock, cx, figure, meters, moment } from '../lib/format'
import { t } from '../lib/t'
import { Charts } from './Charts'
import { Export } from './Export'
import { useJson } from './json'
import { Side } from './Side'
import { Track } from './Track'
import { CAUSES, type Data, type Film, instant, type Review, seek } from './types'

const step = (by: number) => ask('film.step', { by })

/** Space plays and the arrows step, unless what has the focus uses the key itself. */
function useKeys() {
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (
        event.defaultPrevented ||
        event.metaKey ||
        event.ctrlKey ||
        event.altKey ||
        document.querySelector('dialog[open]')
      )
        return
      const at = event.target as HTMLElement
      if (event.code === 'Space') {
        if (at.closest('button, input:not([type=range]), select, summary, textarea, a')) return
        event.preventDefault()
        const film = slice('film').value
        if (film && !event.repeat) ask('film.play', { on: !film.playing })
      } else if (event.key === ',' || event.key === '.') {
        if (at.closest('input:not([type=range]), select, textarea')) return
        event.preventDefault()
        step(event.key === ',' ? -0.1 : 0.1)
      } else if (event.key === 'ArrowLeft' || event.key === 'ArrowRight') {
        if (at.closest('input, select, textarea')) return
        event.preventDefault()
        step((event.key === 'ArrowLeft' ? -1 : 1) * (event.shiftKey ? 10 : 1))
      }
    }
    addEventListener('keydown', onKey)
    return () => removeEventListener('keydown', onKey)
  }, [])
}

/** What happened, at most one mark per kind in each two-hundredth of the bar. */
function marks(data: Data): Moment[] {
  const seen = new Map<string, Moment>()
  for (const event of data.events) {
    const key = `${event.kind}${Math.floor((event.from / (data.length || 1)) * 200)}`
    if (!seen.has(key))
      seen.set(key, {
        id: key,
        at: event.from,
        to: event.to > event.from ? event.to : undefined,
        tone: CAUSES[event.kind].tone,
      })
  }
  return [...seen.values()]
}

export function ReviewPage({ review }: { review: Extract<Review, { state: 'ready' }> }) {
  const { value: data, failed, retry } = useJson<Data>(review.data)
  const film = useSlice('film')
  const [export_, setExport] = useState(false)
  return (
    <main class="flex min-w-0 flex-1 flex-col">
      <header class="flex min-h-22 shrink-0 items-center gap-4 px-8 compact:min-h-16 compact:gap-3 compact:px-5">
        <Button icon="arrow-left" label={t('Todos los vuelos')} onClick={() => ask('flights.close')} />
        {data && <Title data={data} />}
        <Button
          icon="share-2"
          class="ml-auto"
          aria-haspopup="dialog"
          disabled={!data}
          onClick={() => setExport(true)}
        >
          {t('Llevarse el vuelo')}
        </Button>
      </header>
      {failed ? (
        <div role="alert" class="flex flex-wrap items-center gap-3 px-8 py-4 compact:px-5">
          <Icon name="triangle-alert" class="text-amber" />
          {t('No se pudieron cargar los datos del vuelo.')}
          <Button icon="rotate-ccw" data-flight-retry="" onClick={retry}>
            {t('Reintentar')}
          </Button>
        </div>
      ) : data && film ? (
        <Body data={data} film={film} />
      ) : (
        <p role="status" class="flex items-center gap-3 px-8 text-paper-2 compact:px-5">
          <Icon name="loader-circle" class="animate-spin" />
          {t('Abriendo el vuelo…')}
        </p>
      )}
      {export_ && data && <Export data={data} review={review} onClose={() => setExport(false)} />}
    </main>
  )
}

function Title({ data }: { data: Data }) {
  const when = data.when == null ? null : moment(data.when, 'long')
  return (
    <div class="min-w-0">
      <h1 class="display truncate text-d2 compact:text-d1">{data.name ?? when ?? t('Vuelo sin fecha')}</h1>
      <p class="truncate text-paper-2 text-sm">
        {[
          data.name && when,
          data.source,
          clock(data.length),
          data.alt != null && t('hasta ~ de altura', meters(data.alt)),
        ]
          .filter(Boolean)
          .join(' · ')}
      </p>
    </div>
  )
}

function Body({ data, film }: { data: Data; film: Film }) {
  useKeys()
  const path = useMemo(() => data.rows.some((row) => row[6] != null), [data])
  const moments = useMemo(() => marks(data), [data])
  const trace = useMemo(
    () => ({
      heights: data.trace,
      top: Math.max(data.alt ?? 0, 10),
      photos: data.photos.map((photo) => photo.at / (data.length || 1)),
      // Where there is no video is already marked under the bar.
      takes: [],
    }),
    [data],
  )
  const video = film.video !== 'absent'
  const stage = video || path
  return (
    <div class="min-h-0 flex-1 overflow-y-auto">
      <div
        class={cx(
          'flex h-full flex-col tight:h-auto',
          stage ? 'min-h-156 compact:min-h-0' : 'min-h-120 compact:min-h-0',
        )}
      >
        {stage && (
          <div class="flex min-h-56 flex-[11] gap-px border-line border-y bg-line compact:min-h-44 [container-type:size] tight:h-auto tight:flex-none tight:flex-col tight:[container-type:normal]">
            {video && <Screen film={film} alone={!path} />}
            {path && (
              <div class="relative min-w-0 flex-1 bg-night tight:h-72 tight:flex-none">
                <Track data={data} film={film} />
              </div>
            )}
          </div>
        )}
        <Readings data={data} film={film} video={video} path={path} />
        <div class="flex shrink-0 flex-wrap items-center gap-4 px-8 compact:gap-2 compact:px-5">
          <Transport film={film} />
          <Loop film={film} />
          <Timeline
            label={t('Momento del vuelo')}
            class="min-w-40 flex-1"
            trace={trace}
            length={film.length}
            at={film.at}
            moments={moments}
            repeat={film.repeat}
            onSeek={seek}
          />
          <Select
            label={t('Velocidad de reproducción')}
            class="w-28 shrink-0"
            value={String(film.speed)}
            onChange={(x) => ask('film.speed', { x: Number(x) })}
            options={[0.25, 0.5, 1, 2, 4].map((x) => ({
              value: String(x),
              label: `${figure(x, x === 0.25 ? 2 : x < 1 ? 1 : 0)}×`,
            }))}
          />
        </div>
        <div class="flex min-h-68 flex-[9] gap-6 px-8 pt-3 pb-5 compact:min-h-60 compact:gap-4 compact:px-5 compact:pt-2 compact:pb-3 tight:flex-none tight:flex-col">
          <Charts data={data} film={film} />
          <Side data={data} at={film.at} repeat={film.repeat} />
        </div>
      </div>
    </div>
  )
}

function Screen({ film, alone }: { film: Film; alone: boolean }) {
  useEffect(() => ask('film.look'), [])
  const why = {
    shown: '',
    absent: '',
    loading: t('Cargando el vídeo…'),
    gap: t('En este momento no hay vídeo'),
    flying: t('Con el dron en el aire no se reproduce vídeo'),
    error: film.why ?? '',
  }[film.video]
  return (
    <div
      class={cx(
        'relative min-w-0 bg-night',
        // Beside the map the film is as wide as its height asks, with no bars around it.
        alone ? 'flex-1' : 'w-[min(177.78cqh,66cqw)] shrink-0 tight:h-60 tight:w-full',
      )}
    >
      <Video channel={REPLAY} />
      {why && (
        <div
          role="status"
          class="absolute inset-0 flex flex-col items-center justify-center gap-3 bg-night px-6 text-center text-paper-2"
        >
          <Icon
            name={
              film.video === 'loading' ? 'loader-circle' : film.video === 'error' ? 'triangle-alert' : 'video'
            }
            size={32}
            class={cx(film.video === 'loading' && 'animate-spin', film.video === 'error' && 'text-amber')}
          />
          <p class="max-w-prose">{why}</p>
        </div>
      )}
      {film.both && (
        <Segmented
          label={t('Qué imagen se ve')}
          class="absolute! top-3 right-3 bg-night! compact:top-1 compact:right-1 compact:text-sm compact:*:px-2"
          value={film.hud ? 'hud' : 'clean'}
          onChange={(value) => ask('film.hud', { on: value === 'hud' })}
          options={[
            { value: 'clean', label: t('Limpia') },
            { value: 'hud', label: t('Con datos') },
          ]}
        />
      )}
    </div>
  )
}

/** What was measured at this instant, and what is wrong with it. */
function Readings({ data, film, video, path }: { data: Data; film: Film; video: boolean; path: boolean }) {
  const r = film.reading
  // A decoded frame can carry values absent from the journal.
  const values: [string, string, string][] = []
  if (video || data.alt != null || data.altitudeRefs)
    values.push([t('Altura'), figure(r?.alt, 1), data.altitudeRefs && r?.datum ? `m · ${r.datum}` : 'm'])
  if (video || data.speed != null) values.push([t('Velocidad'), figure(r?.speed, 1), 'm/s'])
  if (video || data.battery != null) values.push([t('Batería'), figure(r?.battery), '%'])
  if (video || path || r?.sats != null) values.push([t('Satélites'), figure(r?.sats), ''])
  values.push([t('Retraso'), figure(r?.age), 'ms'])
  const warning = film.warning && CAUSES[film.warning]
  const missing = !path
    ? t('Este vuelo no tiene posición GPS')
    : !video
      ? t('Este vuelo no tiene vídeo')
      : null
  return (
    <div class="flex min-h-12 shrink-0 flex-wrap items-center gap-x-6 px-8 pt-1 compact:gap-x-4 compact:px-5">
      {values.map(([name, value, unit]) => (
        <span key={name} class="flex items-baseline gap-1.5">
          <span class="text-paper-2 text-sm">{name}</span>
          <Num value={value} class="text-d1" />
          <span class="text-paper-3 text-sm">{unit}</span>
        </span>
      ))}
      <p role="status" class="ml-auto flex min-w-0 items-center gap-2 text-sm">
        {warning ? (
          <>
            <Icon
              name="triangle-alert"
              size={18}
              class={
                warning.tone === 'danger' ? 'text-red' : warning.tone === 'warn' ? 'text-amber' : 'text-ice'
              }
            />
            {t(warning.text)}
          </>
        ) : (
          <span class="text-paper-3">{missing}</span>
        )}
      </p>
    </div>
  )
}

function Loop({ film }: { film: Film }) {
  const [a, setA] = useState<number | null>(null)
  const repeat = film.repeat
  useEffect(() => {
    if (repeat) setA(null)
  }, [repeat])
  if (film.length < 1) return null
  if (repeat)
    return (
      <div class="flex items-center gap-1 text-sm tabular-nums">
        <Button kind="quiet" data-flight-start="" onClick={() => seek(repeat[0])}>
          <span class="text-flare">
            A {instant(repeat[0])} → B {instant(repeat[1])}
          </span>
        </Button>
        <Button
          icon="x"
          label={t('Quitar la repetición')}
          data-flight-unloop=""
          onClick={() => ask('film.unloop')}
        />
      </div>
    )
  if (a == null)
    return (
      <Button
        kind="quiet"
        icon="repeat"
        data-flight-a=""
        disabled={film.length - film.at < 1 - 1e-9}
        label={t('Marcar el inicio de la repetición')}
        onClick={() => {
          if (film.playing) ask('film.play', { on: false })
          setA(film.at)
        }}
      >
        A–B
      </Button>
    )
  const ready = film.at - a >= 1 - 1e-9
  return (
    <div class="flex flex-wrap items-center gap-1 text-sm tabular-nums">
      <span class="mr-1 text-flare">A {instant(a)}</span>
      <Button
        kind="quiet"
        data-flight-back=""
        label={t('Retroceder una décima')}
        icon="chevron-left"
        onClick={() => step(-0.1)}
      />
      <Button
        kind="quiet"
        data-flight-next=""
        label={t('Avanzar una décima')}
        icon="chevron-right"
        onClick={() => step(0.1)}
      />
      <Button
        kind="primary"
        data-flight-b=""
        disabled={!ready}
        label={t('Marcar el final y repetir')}
        onClick={() => ask('film.loop', { from: a, to: film.at })}
      >
        B · {ready ? t('Repetir') : t('Mínimo 1 s')}
      </Button>
      <Button kind="quiet" icon="x" label={t('Cancelar')} onClick={() => setA(null)} />
    </div>
  )
}

function Transport({ film }: { film: Film }) {
  const [typed, setTyped] = useState<string | null>(null)
  const [bad, setBad] = useState(false)
  const go = async () => {
    if (typed === null) return
    const fine = await call<boolean>('film.goto', { text: typed })
    setBad(!fine)
    if (fine) setTyped(null)
  }
  const stop = () => {
    setTyped(null)
    setBad(false)
  }
  return (
    <div class="flex shrink-0 items-center gap-1">
      <Button
        kind="primary"
        icon={film.playing ? 'pause' : 'play'}
        label={film.playing ? t('Pausar') : t('Reproducir')}
        onClick={() => ask('film.play', { on: !film.playing })}
      />
      <Button
        kind="quiet"
        icon="skip-back"
        label={t('~ segundos atrás', 10)}
        class="compact:hidden"
        onClick={() => step(-10)}
      />
      <Button kind="quiet" icon="chevron-left" label={t('Un segundo atrás')} onClick={() => step(-1)} />
      <Button kind="quiet" icon="chevron-right" label={t('Un segundo adelante')} onClick={() => step(1)} />
      <Button
        kind="quiet"
        icon="skip-forward"
        label={t('~ segundos adelante', 10)}
        class="compact:hidden"
        onClick={() => step(10)}
      />
      {typed === null ? (
        <button
          type="button"
          title={t('Ir a un instante')}
          onClick={() => {
            // The clock waits for what is typed.
            if (film.playing) ask('film.play', { on: false })
            setTyped(instant(film.at))
          }}
          class="cut cut-8 flex h-11 w-38 items-baseline justify-center gap-1.5 pt-2 tabular-nums hover:bg-plate-2 compact:w-36"
        >
          <span class="sr-only">{t('Ir a un instante')}</span>
          <Num value={instant(film.at)} class="text-d1" />
          <span class="text-paper-3 text-sm">/ {clock(film.length)}</span>
        </button>
      ) : (
        <span class="relative flex w-38 compact:w-36">
          <input
            type="text"
            aria-label={t('Ir a un instante')}
            aria-invalid={bad}
            ref={takeFocus}
            value={typed}
            onFocus={(event) => event.currentTarget.select()}
            onInput={(event) => {
              setTyped(event.currentTarget.value)
              setBad(false)
            }}
            onKeyDown={(event) => {
              if (event.key === 'Enter') void go()
              if (event.key === 'Escape') stop()
            }}
            onBlur={stop}
            class={cx(
              'cut cut-8 edge h-11 w-full bg-plate-3 text-center tabular-nums',
              bad && '[--edge:var(--color-red)]',
            )}
          />
          {bad && (
            <span
              role="alert"
              class="cut cut-8 absolute bottom-12 left-0 whitespace-nowrap bg-plate-3 px-3 py-1.5 text-red text-sm"
            >
              {t('Tiempo no válido')}
            </span>
          )}
        </span>
      )}
    </div>
  )
}
