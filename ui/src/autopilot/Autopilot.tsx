import { useLayoutEffect, useState } from 'preact/hooks'
import { ask, leaving, linked, slice, useSlice } from '../bridge/client'
import type { Tone } from '../bridge/types'
import { MAIN } from '../bridge/video'
import { Sites } from '../cockpit/FlightOptions'
import { Boxes, Video } from '../cockpit/Stage'
import { Button, Choices, Segmented } from '../kit/controls'
import { Icon, type IconName } from '../kit/Icon'
import { Empty, Fact as FactRow, Note, Page, TEXT } from '../kit/layout'
import { item } from '../kit/lists'
import { Sure, useLayer } from '../kit/overlay'
import { Timeline } from '../kit/Timeline'
import { cx, figure } from '../lib/format'
import { msg, t } from '../lib/t'
import { Camera, canFilm, trouble } from './Camera'
import { Field } from './Field'
import { Forecast } from './Forecast'
import { IncidentLab, IncidentOption } from './IncidentLab'
import { Indoor } from './Indoor'
import type { Desk } from './incidents'
import { LossOption, LossQuestion } from './LossTrial'
import { jump, NEAR, type Stage, stage, stops } from './replay'
import { Side } from './Side'
import type { Area, Draft, Fact, Observed, Orbit, Pass, Pilot, Playhead, Review, Task } from './types'
import { WindOption } from './WindTrial'

const TASKS: Record<Task, { name: string; icon: IconName; what: string }> = {
  follow: {
    name: msg('Sígueme'),
    icon: 'footprints',
    what: msg('El dron sigue a un piloto virtual que camina por el claro, entre dos encinas.'),
  },
  watch: {
    name: msg('Vigilar'),
    icon: 'eye',
    what: msg('El dron se queda quieto mirando un punto, y un excursionista lo cruza.'),
  },
  search: {
    name: msg('Buscar'),
    icon: 'scan-line',
    what: msg('El dron recorre la zona de lado a lado, en pasadas separadas 4 m.'),
  },
  orbit: {
    name: msg('Órbita'),
    icon: 'refresh-cw',
    what: msg('El dron da una vuelta alrededor de un punto virtual sin dejar de mirarlo.'),
  },
  drill: {
    name: msg('Practicar a mano'),
    icon: 'gamepad-2',
    what: msg(
      'Vuelas tú: quédate en el sitio, avanza 4 m al norte y vuelve. Cada paso se mantiene 3 segundos. Cada choque o salida de la posición resta 5 puntos.',
    ),
  },
}

const FIXES = {
  camera: msg('Volver a la cámara del simulador'),
  profile: msg('Usar el perfil asistido'),
  air: msg('Empezar de nuevo en el aire'),
  clearing: msg('Volver al claro'),
}

/** The figures of a manoeuvre, two abreast. */
function Figures({ facts }: { facts: Fact[] }) {
  return (
    <dl class="grid grid-cols-2 gap-x-4 gap-y-3 compact:gap-y-2">
      {facts.map((fact) => (
        <div key={fact.label} class="flex min-w-0 flex-col-reverse justify-end">
          <dt class="text-paper-2 text-sm">{fact.label}</dt>
          <dd class="display truncate text-d2 tabular-nums">{fact.value}</dd>
        </div>
      ))}
    </dl>
  )
}

function Tasks({ task }: { task: Task }) {
  return (
    <Choices
      label={t('Ejercicio')}
      value={task}
      options={Object.keys(TASKS) as Task[]}
      onChange={(to) => ask('pilot.task', { to })}
      // Two abreast where the window is short: the room goes to the figures.
      class="compact:grid compact:grid-cols-2"
      each={(_, here) => cx(item(here), 'h-14 compact:h-12 compact:gap-2! compact:px-3! cursor-pointer')}
    >
      {(option, here) => (
        <>
          <Icon name={TASKS[option].icon} class={here ? 'text-paper' : 'text-paper-3'} />
          <span
            class={cx(
              'display min-w-0 text-balance text-d1 compact:wrap-anywhere compact:text-base compact:leading-5',
              here ? 'text-paper' : 'text-paper-2',
            )}
          >
            {t(TASKS[option].name)}
          </span>
        </>
      )}
    </Choices>
  )
}

function Stepper({ label, value, by }: { label: string; value: number; by: 'width' | 'depth' }) {
  const step = by === 'width' ? 1 : 4
  const nudge = (way: 1 | -1) => ask('pilot.nudge', { width: 0, depth: 0, [by]: way * step })
  const [least, most] = by === 'width' ? [4, 9] : [8, 20]
  return (
    <div class="grid justify-items-center">
      <span class="text-paper-2 text-sm">{label}</span>
      <div class="flex items-center">
        <Button
          kind="quiet"
          icon="minus"
          label={by === 'width' ? t('Menos ancho') : t('Menos largo')}
          disabled={value <= least}
          onClick={() => nudge(-1)}
        />
        <output class="w-13 compact:w-11 text-center font-medium tabular-nums">{value} m</output>
        <Button
          kind="quiet"
          icon="plus"
          label={by === 'width' ? t('Más ancho') : t('Más largo')}
          disabled={value >= most}
          onClick={() => nudge(1)}
        />
      </div>
    </div>
  )
}

function Shape({ area }: { area: Area }) {
  return (
    <div class="grid gap-2 px-5 compact:px-4 pt-4 compact:pt-3">
      <Segmented
        label={t('Tamaño de la zona')}
        value={area.size}
        options={area.sizes}
        onChange={(to) => ask('pilot.size', { to })}
      />
      {area.rect ? (
        <div class="grid grid-cols-2">
          <Stepper label={t('Ancho')} value={area.rect.width} by="width" />
          <Stepper label={t('Largo')} value={area.rect.depth} by="depth" />
        </div>
      ) : (
        <p class="text-paper-2">{t('Forma dibujada, ~', area.label)}</p>
      )}
      <Button icon="pentagon" onClick={() => ask('pilot.draw', { on: true })}>
        {t('Dibujar otra forma')}
      </Button>
    </div>
  )
}

function Turn({ orbit }: { orbit: Orbit }) {
  const { radius, radii, clockwise } = orbit
  return (
    <div class="grid gap-2 px-5 compact:px-4 pt-4 compact:pt-3">
      <span aria-hidden="true" class="text-paper-2 text-sm">
        {t('Distancia al centro')}
      </span>
      <Segmented
        label={t('Distancia al centro')}
        value={String(radius)}
        options={radii.map((r) => ({ value: String(r), label: `${r} m` }))}
        onChange={(to) => ask('pilot.orbit', { radius: Number(to), clockwise })}
      />
      <Segmented
        class="compact:auto-cols-auto"
        label={t('Sentido de giro')}
        value={clockwise ? 'right' : 'left'}
        options={[
          { value: 'right', label: t('Horario') },
          { value: 'left', label: t('Antihorario') },
        ]}
        onChange={(to) => ask('pilot.orbit', { radius, clockwise: to === 'right' })}
      />
    </div>
  )
}

/** Choosing what to practise, and seeing what it will do. */
function Choose({
  pilot,
  timedLoss,
  setTimedLoss,
  enter,
}: {
  enter?: () => void
  pilot: Pilot
  timedLoss: boolean
  setTimedLoss: (on: boolean) => void
}) {
  const { task, plan, blocked } = pilot
  const guided = task !== 'drill'
  const fix = blocked ? blocked.fix : plan?.fix
  const offerLoss = task === 'follow' && !!plan && !blocked && !fix && linked.value && !leaving.value
  useLayoutEffect(() => {
    if (!offerLoss) setTimedLoss(false)
  }, [offerLoss, setTimedLoss])
  return (
    <Side
      foot={
        <>
          {plan?.warning && <Note tone="warn" title={plan.warning} />}
          {fix ? (
            <Button
              kind="primary"
              class="h-12"
              onClick={() => ask(fix === 'clearing' ? 'sim.clearing' : 'pilot.fix')}
            >
              {t(FIXES[fix])}
            </Button>
          ) : (
            !blocked && (
              <Button
                kind="primary"
                class="h-12"
                icon={guided ? 'arrow-right' : 'play'}
                onClick={() => ask('pilot.prepare', offerLoss && timedLoss ? { timedLoss: true } : {})}
              >
                {guided ? t('Preparar simulación') : t('Empezar a practicar')}
              </Button>
            )
          )}
          {!blocked && guided && !plan?.warning && (
            <p class="text-center text-paper-3 text-sm">{t('En la cabina pulsas Iniciar simulación')}</p>
          )}
          {pilot.review && (
            <Button kind="quiet" icon="history" onClick={() => ask('lesson.review')}>
              {t('Repasar la última maniobra')}
            </Button>
          )}
        </>
      }
    >
      {enter && (
        <div class="grid px-5 pt-4 compact:px-4">
          <Button icon="map" onClick={enter}>
            {t('Vuelo en interiores')}
          </Button>
        </div>
      )}
      <Tasks task={task} />
      {pilot.site && !blocked && (
        <div class="grid gap-2 px-5 pt-4 compact:px-4">
          <Sites value={pilot.site} planner />
          {pilot.review && (
            <p class="text-sm text-amber">{t('Cambiar de escenario descarta la maniobra anterior.')}</p>
          )}
        </div>
      )}
      {blocked && (
        <div class="px-5 compact:px-4 pt-4">
          <Note tone="warn" title={blocked.why} />
        </div>
      )}
      {plan?.area && <Shape area={plan.area} />}
      {plan?.orbit && <Turn orbit={plan.orbit} />}
      <div class="grid gap-3 px-5 compact:px-4 pt-4 pb-2">
        {offerLoss && <LossOption on={timedLoss} onChange={setTimedLoss} />}
        {plan && <Figures facts={plan.facts} />}
        <p class="text-paper-2">{t(TASKS[task].what)}</p>
      </div>
    </Side>
  )
}

function Drawing({ draw }: { draw: Draft }) {
  const cancel = () => ask('pilot.draw', { on: false })
  useLayer(cancel)
  return (
    <Side
      foot={
        <>
          <Button
            kind="primary"
            class="h-12"
            icon="check"
            disabled={!draw.valid}
            onClick={() => ask('pilot.use')}
          >
            {t('Usar esta forma')}
          </Button>
          <Button kind="quiet" onClick={cancel}>
            {t('Cancelar')}
          </Button>
        </>
      }
    >
      <div class="grid gap-4 px-5 compact:px-4 pt-4">
        <h2 class="display text-d2">{t('Dibuja la zona')}</h2>
        <p class="text-paper-2">
          {t(
            'Toca el mapa para poner vértices y arrástralos para moverlos. Con teclado: flechas, Intro y Retroceso.',
          )}
        </p>
        <p role="status" class={cx('min-h-11 font-medium', TEXT[draw.tone])}>
          {draw.status}
        </p>
        <p class="text-paper-2 tabular-nums">{t('Vértices: ~ de ~', draw.vertices.length, 8)}</p>
        <div class="grid gap-2">
          <Button icon="undo-2" disabled={!draw.vertices.length} onClick={() => ask('pilot.undo')}>
            {t('Quitar el último')}
          </Button>
          <Button icon="trash-2" disabled={!draw.vertices.length} onClick={() => ask('pilot.clear')}>
            {t('Borrar todos')}
          </Button>
        </div>
      </div>
    </Side>
  )
}

/** A pass as the replay goes by it: still to come, under way or flown. It takes the replay to its start. */
function PassRow({ pass, at }: { pass: Pass; at: number }) {
  const { label, time, from, to } = pass
  const is = stage(pass, at)
  const cut = is === 'now' && to == null
  return (
    <button
      type="button"
      disabled={from == null}
      aria-current={is === 'now' ? 'step' : undefined}
      class={cx(item(is === 'now'), 'compact:gap-2! min-h-11 py-1.5 disabled:pointer-events-none')}
      onClick={() => ask('pilot.seek', { to: from })}
    >
      <span class="w-14 shrink-0 text-paper-3 tabular-nums">{time}</span>
      <span class={cx('min-w-0 flex-1', is === 'next' && 'text-paper-3')}>{label}</span>
      {(is === 'done' || cut) && (
        <span title={cut ? t('Incompleto') : t('Completado')} class={cut ? 'text-amber' : 'text-mint'}>
          <Icon name={cut ? 'circle-stop' : 'circle-check'} size={18} />
          <span class="sr-only">{cut ? t('Incompleto') : t('Completado')}</span>
        </span>
      )}
    </button>
  )
}

/** «What happened»: the words beside the map. */
function Story({ review, at }: { review: Review; at: number }) {
  const [sure, setSure] = useState(false)
  useLayer(() => ask('pilot.close'))
  return (
    <Side
      foot={
        <>
          <Button kind="primary" class="h-12" icon="repeat" onClick={() => ask('pilot.repeat')}>
            {t('Repetir la maniobra')}
          </Button>
          {review.task === 'search' && (
            <Button icon="pentagon" onClick={() => ask('pilot.adjust')}>
              {t('Ajustar la zona')}
            </Button>
          )}
        </>
      }
    >
      <div class="px-5 compact:px-4 pt-3">
        <div class="-ml-3 -mr-3 flex items-center gap-1">
          <Button
            kind="quiet"
            icon="arrow-left"
            label={t('Volver')}
            autofocus
            onClick={() => ask('pilot.close')}
          />
          <h2 class="display mr-auto min-w-0 truncate text-d2">{review.title}</h2>
          <Button
            kind="quiet"
            icon="trash-2"
            label={t('Borrar el recorrido')}
            onClick={() => setSure(true)}
          />
        </div>
        <p class={cx('font-medium', TEXT[review.end.tone])}>{review.end.text}</p>
        <div class="pt-3">
          <Figures facts={review.facts} />
        </div>
        <LossQuestion review={review} />
      </div>
      <ol class="pt-3">
        {review.passes.map((pass) => (
          <li key={pass.label}>
            <PassRow pass={pass} at={at} />
          </li>
        ))}
        {review.moments.map((moment) => (
          <li key={`${moment.at}${moment.text}`}>
            <button
              type="button"
              class={cx(item(Math.abs(at - moment.at) < NEAR), 'compact:gap-2! min-h-11 py-1.5')}
              onClick={() => ask('pilot.seek', { to: moment.at })}
            >
              <span class="w-14 shrink-0 text-paper-3 tabular-nums">{moment.time}</span>
              <span class={cx('min-w-0 flex-1', moment.tone !== 'idle' && TEXT[moment.tone])}>
                {moment.text}
              </span>
            </button>
          </li>
        ))}
      </ol>
      {review.note && <p class="px-5 compact:px-4 py-3 text-paper-3 text-sm">{review.note}</p>}
      {sure && (
        <Sure
          title={t('¿Borrar el recorrido?')}
          yes={t('Borrar el recorrido')}
          onYes={() => ask('pilot.delete')}
          onClose={() => setSure(false)}
        >
          <p>{t('Se borra esta maniobra del simulador. Tus vuelos no se tocan.')}</p>
        </Sure>
      )}
    </Side>
  )
}

/** The passes on the time bar, in the colours the map gives them. */
const TONES: Record<Stage, Tone> = { next: 'idle', now: 'info', done: 'ok' }

/** The time bar of the review and, over the map, what each of its lines is. */
function Transport({ review, playhead, map }: { review: Review; playhead: Playhead; map: boolean }) {
  const { at, playing, speed } = playhead
  const { length, passes, moments } = review
  const time = (seconds: number) => `${figure(seconds, 1)} s`
  const seek = (to: number | undefined) => to != null && ask('pilot.seek', { to })
  const all = stops(review)
  const [before, after] = [jump(all, at, -1), jump(all, at, 1)]
  return (
    <div class="grid gap-1 border-line border-t px-5 compact:px-4 py-3 compact:py-2">
      <div data-replay-controls class="flex tight:flex-wrap items-center gap-4 compact:gap-2">
        <div class="flex shrink-0">
          <Button
            kind="quiet"
            icon="skip-back"
            label={t('Momento anterior')}
            disabled={before == null}
            onClick={() => seek(before)}
          />
          <Button
            icon={playing ? 'pause' : 'play'}
            label={playing ? t('Pausar') : t('Reproducir')}
            onClick={() => ask('pilot.play', { on: !playing })}
          />
          <Button
            kind="quiet"
            icon="skip-forward"
            label={t('Momento siguiente')}
            disabled={after == null}
            onClick={() => seek(after)}
          />
        </div>
        <Timeline
          class="min-w-24 flex-1"
          label={t('Tiempo de reproducción')}
          trace={{ heights: review.heights, top: review.top, photos: [], takes: [] }}
          length={length}
          at={at}
          moments={[
            ...passes.flatMap((pass) => {
              const { from, to } = pass
              if (from == null || from === (to ?? length)) return []
              // A hair short, so that two that touch are seen as two.
              return [{ at: from, to: (to ?? length) - length / 250, tone: TONES[stage(pass, at)] }]
            }),
            ...moments.map((m) => ({ at: m.at, to: m.to ?? undefined, tone: m.tone })),
          ]}
          onSeek={seek}
        />
        <Segmented
          label={t('Velocidad de reproducción')}
          class="w-46 shrink-0 text-sm *:px-1 tight:auto-cols-fr"
          value={String(speed)}
          onChange={(x) => ask('pilot.speed', { x: Number(x) })}
          options={[0.5, 1, 2, 4].map((x) => ({ value: String(x), label: `${figure(x, x < 1 ? 1 : 0)}×` }))}
        />
      </div>
      <p class="flex flex-wrap items-center gap-x-4 compact:gap-x-3 gap-y-1 text-paper-2 text-sm">
        <output class="shrink-0 font-medium text-paper tabular-nums">
          {time(at)} <span class="text-paper-3">/ {time(length)}</span>
        </output>
        <span class="mr-auto font-medium text-paper">{playhead.now}</span>
        {map && (
          <>
            <span class="flex items-center gap-2">
              <span class="h-0.75 w-5 bg-flare" />
              {t('Dron')}
            </span>
            <span class="flex items-center gap-2">
              <span class="w-5 border-paper border-t-2 border-dashed" />
              {review.followed}
            </span>
          </>
        )}
        {passes.length > 0 && (
          <>
            <span class="flex items-center gap-2">
              <span class="h-1.5 w-5 bg-ice" />
              {t('En curso')}
            </span>
            <span class="flex items-center gap-2">
              <span class="h-1.5 w-5 bg-mint" />
              {t('Completado')}
            </span>
          </>
        )}
      </p>
    </div>
  )
}

/** A real aircraft: the page only says what the vision sees of it. */
function Watching({ observed }: { observed: Observed }) {
  const boxes = slice('boxes').value
  return (
    <>
      <Side
        foot={
          observed.needsModel ? (
            <Button kind="primary" class="h-12" icon="download" onClick={() => ask('pilot.models')}>
              {t('Elegir un modelo')}
            </Button>
          ) : (
            <Button kind="primary" class="h-12" icon="scan-eye" onClick={() => ask('pilot.vision')}>
              {t('Abrir Visión')}
            </Button>
          )
        }
      >
        <div class="grid gap-3 px-5 compact:px-4 pt-4">
          <h2 class="display text-d2">{t('Solo observación')}</h2>
          <p class="font-medium">{t('Autopilot no envía órdenes al equipo conectado.')}</p>
          <p class="text-paper-2">
            {t('Para ensayar una maniobra en el simulador, desconecta antes el equipo.')}
          </p>
          <dl>
            {observed.rows.map((row) => (
              <FactRow key={row.label} label={row.label} tone={row.tone}>
                {row.text}
              </FactRow>
            ))}
            {observed.seen != null && (
              <FactRow label={t('Detecciones confirmadas en la imagen')}>{observed.seen}</FactRow>
            )}
          </dl>
        </div>
      </Side>
      <div class="relative min-h-60 min-w-0 flex-1 bg-night">
        {observed.picture ? (
          <Video channel={MAIN}>
            <Boxes boxes={boxes} />
          </Video>
        ) : (
          <div class="px-8">
            <Empty icon="video" title={t('Sin vídeo')}>
              {['elrs', 'mavlink'].includes(slice('flight').value.source)
                ? slice('deck').value.capture?.on
                  ? t('La capturadora está abierta, pero no llega imagen.')
                  : t('Este enlace no trae imagen. Abre una capturadora HDMI en Conexión.')
                : t('Cuando llegue la imagen del dron, aquí verás lo que reconoce la visión.')}
            </Empty>
          </div>
        )}
      </div>
    </>
  )
}

export default function AutopilotPage() {
  const [timedLoss, setTimedLoss] = useState(false)
  const pilot = useSlice('pilot')
  const review = useSlice('flown') ?? null
  const playhead = useSlice('playhead') ?? null
  const draw = pilot?.plan?.draw ?? null
  // The review whose camera was asked for, and why it is not shown. Another review starts on the map.
  const [asked, setAsked] = useState<{ review: Review; why?: string } | null>(null)
  const camera = review && asked?.review === review ? asked : null
  const filming = !!camera && !camera.why && !pilot?.observed && linked.value && !leaving.value
  const canCompare =
    pilot?.plan &&
    pilot.task !== 'drill' &&
    !pilot.blocked &&
    !pilot.plan.fix &&
    !pilot.observed &&
    !draw &&
    !review
  // The laboratory takes the place of the chooser. Whatever ends the choosing closes it.
  const canLab = !!canCompare && linked.value && !leaving.value
  const [desk, setDesk] = useState<Desk | null>()
  useLayoutEffect(() => {
    if (!canLab) setDesk(undefined)
  }, [canLab])
  const lab = canLab && desk ? pilot.plan : null
  const [inside, setInside] = useState<boolean | null>(null)
  const rooms =
    !lab && !review && !pilot?.observed && !draw && linked.value && !leaving.value && pilot?.site
      ? pilot.rooms
      : null
  const indoors = rooms && (inside ?? Boolean(rooms.selected))
  useLayoutEffect(() => {
    if (!rooms) setInside(null)
  }, [rooms])
  return (
    <Page
      title={t('Autopilot')}
      bleed
      tools={
        pilot && (
          <>
            {canCompare && !indoors && !lab && (
              <WindOption key={pilot.task} follow={pilot.task === 'follow'} />
            )}
            {canLab && !indoors && !lab && (
              <IncidentOption key={`lab-${pilot.task}`} back={desk === null} onOpen={setDesk} />
            )}
            <p class="flex items-center gap-2 font-medium text-ice text-sm">
              <Icon name={pilot.source === 'connected' ? 'eye' : 'gamepad-2'} size={18} />
              {pilot.source === 'connected' ? t('Solo observación') : t('Simulación local')}
            </p>
          </>
        )
      }
    >
      <div class="flex h-full tight:flex-col tight:overflow-y-auto border-line border-t">
        {!pilot ? null : indoors && rooms && pilot.site ? (
          <Indoor rooms={rooms} site={pilot.site} back={() => setInside(false)} />
        ) : lab && desk ? (
          <IncidentLab
            key={pilot.task}
            desk={desk}
            follow={pilot.task === 'follow'}
            plan={lab}
            close={() => setDesk(null)}
          />
        ) : review ? (
          <Story review={review} at={playhead?.at ?? review.length} />
        ) : pilot.observed ? (
          <Watching observed={pilot.observed} />
        ) : draw ? (
          <Drawing draw={draw} />
        ) : (
          <Choose
            enter={rooms ? () => setInside(true) : undefined}
            pilot={pilot}
            timedLoss={timedLoss}
            setTimedLoss={setTimedLoss}
          />
        )}
        {pilot && !indoors && !lab && (review || !pilot.observed) && (
          <div class="flex tight:min-h-80 min-w-0 flex-1 flex-col">
            <div class="relative min-h-0 flex-1">
              {review && filming ? (
                <Camera onFail={() => setAsked({ review, why: trouble() })} />
              ) : canCompare && pilot.site ? (
                <Forecast
                  key={JSON.stringify([
                    pilot.site,
                    pilot.task,
                    pilot.plan?.outline,
                    pilot.plan?.ring,
                    pilot.plan?.orbit?.clockwise,
                    timedLoss,
                  ])}
                  site={pilot.site}
                  timedLoss={timedLoss && pilot.task === 'follow'}
                >
                  <Field chart={pilot.chart} plan={pilot.plan} review={review} playhead={playhead} />
                </Forecast>
              ) : (
                <Field chart={pilot.chart} plan={pilot.plan} review={review} playhead={playhead} />
              )}
              {review && !pilot.observed && (
                <div
                  data-replay-view={filming ? 'camera' : 'map'}
                  class="pointer-events-none absolute top-3 right-3 left-3 grid justify-items-start gap-2 *:pointer-events-auto compact:top-1 compact:left-1"
                >
                  <Segmented
                    label={t('Vista del repaso')}
                    class="bg-night! compact:text-sm compact:*:px-2"
                    value={filming ? 'camera' : 'map'}
                    options={[
                      { value: 'map', label: t('Mapa'), icon: 'map' },
                      { value: 'camera', label: t('Cámara'), icon: 'video' },
                    ]}
                    onChange={(to) =>
                      setAsked(to === 'camera' ? { review, why: canFilm() ? undefined : trouble() } : null)
                    }
                  />
                  {camera?.why && (
                    <div class="max-w-80">
                      <Note tone="warn" title={t(camera.why)} />
                    </div>
                  )}
                </div>
              )}
            </div>
            {review && playhead && <Transport review={review} playhead={playhead} map={!filming} />}
          </div>
        )}
      </div>
    </Page>
  )
}
