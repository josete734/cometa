import { useLayoutEffect, useMemo, useRef, useState } from 'preact/hooks'
import { recordedLean } from '../cockpit/hover'
import { Button, Segmented, Switch } from '../kit/controls'
import { clamp, cx, figure } from '../lib/format'
import { t } from '../lib/t'
import type { DecodedLog, LogRow } from './flightlog'
import { LogChart } from './LogChart'
import { controlGaps, nextSegment, type Reference, type ReferenceEnd, replayLog } from './log-reference'
import { estimateOffset } from './log-sync'
import type { PracticeLog } from './practice-log'

type Trial = Reference & { city?: boolean; angle: boolean }
type Matched = ReturnType<typeof estimateOffset>
type Props = {
  canSimulate: boolean
  log: DecodedLog
  practice?: PracticeLog
  example?: Reference
  playing: boolean
  setPlaying: (value: boolean) => void
}

const EMPTY: LogRow[] = []
const seconds = (value: number) => `${figure(value, 2)} s`
const mode = (angle: boolean) => (angle ? 'Angle' : 'Acro')

/** Keep the last break visible until the next one starts. Even a damaged
 * log with thousands of breaks only needs one set of focusable controls. */
function GapSteps({
  gaps,
  cursor,
  moveTo,
}: {
  gaps: ReturnType<typeof controlGaps>
  cursor: number
  moveTo: (time: number) => void
}) {
  let index = 0
  let end = gaps.length
  while (end - index > 1) {
    const mid = (index + end) >> 1
    if ((gaps[mid]?.from ?? Infinity) > cursor) end = mid
    else index = mid
  }
  const gap = gaps[index]
  if (!gap) return null
  const previous = gaps[index - 1]
  const next = gaps[index + 1]
  return (
    <div
      data-log-gaps={gaps.length}
      class="flex flex-wrap items-center gap-2 border-line border-t pt-2 text-sm tabular-nums"
    >
      <div class="mr-auto">
        <p class="text-amber" data-log-gap-index={index + 1}>
          {t('Corte de mandos ~ de ~', index + 1, gaps.length)}
        </p>
        <p class="text-paper-2">
          {seconds(gap.from)} – {seconds(gap.to)} · {figure((gap.to - gap.from) * 1000)} ms
        </p>
      </div>
      {gaps.length > 1 && (
        <Button
          data-log-gap="previous"
          icon="chevron-left"
          label={t('Corte anterior')}
          disabled={!previous}
          onClick={() => previous && moveTo(previous.from)}
        />
      )}
      <Button data-log-gap="from" onClick={() => moveTo(gap.from)}>
        {t('Inicio del corte')}
      </Button>
      <Button data-log-gap="to" onClick={() => moveTo(gap.to)}>
        {t('Fin del corte')}
      </Button>
      {gaps.length > 1 && (
        <Button
          data-log-gap="next"
          icon="chevron-right"
          label={t('Corte siguiente')}
          disabled={!next}
          onClick={() => next && moveTo(next.from)}
        />
      )}
    </div>
  )
}

function why(end?: ReferenceEnd) {
  switch (end) {
    case 'gap':
      return t('El ensayo se detuvo al faltar muestras.')
    case 'missing':
      return t('Faltan mandos. Elige un tramo con los cuatro canales.')
    case 'short':
      return t('Lleva el cursor a un punto anterior.')
    case 'reserve':
      return t('El modelo llegó al 3 % de batería. Fin del ensayo.')
  }
}

export function LogReview({ log, practice, example, playing, setPlaying, canSimulate }: Props) {
  const { rows, hoverSeed: seed } = log
  const prepared =
    !!seed &&
    recordedLean.value?.roll === seed.roll &&
    recordedLean.value.pitch === seed.pitch &&
    recordedLean.value.ordinal === log.ordinal
  const stop = rows.at(-1)?.t ?? 0
  // The example deliberately has no attitude during the initial delay.
  const [cursor, seek] = useState(example ? 1.35 : 0)
  const [rate, setRate] = useState('1')
  const [angle, setAngle] = useState(log === practice ? practice.angle : true)
  const [holdBriefGaps, hold] = useState(false)
  const [trial, setTrial] = useState<Trial | undefined>(example && { ...example, angle: true })
  const [shift, move] = useState(0)
  const [match, matched] = useState<Matched>()
  const [error, fail] = useState(false)
  const [progress, update] = useState<number>()
  const controller = useRef<AbortController | undefined>(undefined)
  const at = useRef(cursor)
  at.current = cursor
  const working = progress != null
  // Leave some measurement headroom above the model's 4.35 V cap. This
  // affects the overlay only, never the log, the model or a cell count.
  const outsidePack = useMemo(() => rows.some((r) => (r.volts ?? 0) > 4.5), [rows])
  const ref = useMemo(() => {
    if (!trial?.rows.length) return EMPTY
    if (!outsidePack && rows.some((r) => (r.volts ?? 0) > 0)) return trial.rows
    return trial.rows.map(({ volts: _, ...rest }) => rest)
  }, [rows, trial, outsidePack])
  const gaps = useMemo(() => controlGaps(rows), [rows])
  const brief = useMemo(() => gaps.some((gap) => gap.brief), [gaps])
  const held = useMemo(() => {
    let count = 0
    let duration = 0
    if (!trial?.city) {
      for (let i = 1; i < ref.length; i++) {
        const row = ref[i]
        const prev = ref[i - 1]
        if (row?.gap && prev) {
          count++
          duration += row.t - prev.t
        }
      }
    }
    return count ? t('Cortes cubiertos · ~ (~ ms)', count, figure(duration * 1000)) : ''
  }, [ref, trial])
  const resumeAt = useMemo(
    () =>
      trial && (trial.end === 'gap' || trial.end === 'missing')
        ? nextSegment(rows, trial.start + (ref.at(-1)?.t ?? 0), holdBriefGaps)
        : undefined,
    [rows, ref, trial, holdBriefGaps],
  )
  const commands = useMemo(
    () => rows.some((r) => r.roll != null && r.pitch != null && r.yaw != null && r.gas != null),
    [rows],
  )
  const moveTo = (time: number) => {
    setPlaying(false)
    seek(time)
  }
  useLayoutEffect(() => () => controller.current?.abort(), [])
  useLayoutEffect(() => {
    if (!playing) return
    const base = performance.now()
    const begin = at.current >= stop ? 0 : at.current
    let frame = 0
    const cancel = () => setPlaying(false)
    const advance = () => {
      const t = begin + ((performance.now() - base) / 1000) * Number(rate)
      seek(Math.min(stop, t))
      if (t >= stop) return cancel()
      frame = requestAnimationFrame(advance)
    }
    window.addEventListener('blur', cancel)
    document.addEventListener('visibilitychange', cancel)
    frame = requestAnimationFrame(advance)
    return () => {
      window.removeEventListener('blur', cancel)
      document.removeEventListener('visibilitychange', cancel)
      cancelAnimationFrame(frame)
    }
  }, [playing, stop, rate, setPlaying])

  const reset = (next?: Trial) => {
    setPlaying(false)
    setTrial(next)
    fail(false)
    move(0)
    matched(undefined)
  }
  const simulate = async () => {
    if (!canSimulate || controller.current) return
    const task = new AbortController()
    controller.current = task
    setPlaying(false)
    fail(false)
    update(0)
    try {
      const next = await replayLog(
        rows,
        cursor,
        angle,
        task.signal,
        (fraction) => {
          if (!task.signal.aborted) update(fraction)
        },
        { holdBriefGaps },
      )
      if (!task.signal.aborted) reset({ ...next, angle })
    } catch {
      if (!task.signal.aborted) {
        reset()
        fail(true)
      }
    } finally {
      if (!task.signal.aborted) {
        update(undefined)
        controller.current = undefined
      }
    }
  }
  const align = () => {
    if (!trial) return
    const result = estimateOffset(rows, ref, trial.start)
    matched(result)
    if (result) move(Math.round((result.offset - trial.start) * 1000))
  }
  const adjust = (ms: number) => {
    matched(undefined)
    move(clamp(ms, -2000, 2000))
  }
  const name = trial ? `${trial.city ? t('Mapa') : 'F9'} · ${mode(trial.angle)}` : ''
  const message = error ? t('Se ha interrumpido la simulación') : why(trial?.end)
  return (
    <div
      class={cx(
        'grid min-w-0 items-start gap-6 compact:gap-4',
        canSimulate && 'min-[1120px]:grid-cols-[minmax(0,1fr)_20rem]',
      )}
    >
      <section class="grid min-w-0 gap-4">
        <LogChart
          record={rows}
          reference={ref}
          gaps={gaps}
          cursor={cursor}
          onCursor={moveTo}
          offset={(trial?.start ?? 0) + shift / 1000}
          referenceName={name}
        />
        <div class="flex flex-wrap items-center gap-2">
          <Button
            data-log-play
            icon={playing ? 'pause' : 'play'}
            label={playing ? t('Pausar') : t('Reproducir')}
            disabled={working}
            onClick={() => setPlaying(!playing)}
          />
          <Button data-log-rewind icon="rotate-ccw" label={t('Volver al inicio')} onClick={() => moveTo(0)} />
          <Segmented
            label={t('Velocidad')}
            value={rate}
            options={['0.25', '1', '2'].map((value) => ({
              value,
              label: `${figure(Number(value), value === '0.25' ? 2 : 0)}×`,
            }))}
            onChange={setRate}
            class="text-sm"
          />
          <span class="ml-auto text-sm text-paper-2 tabular-nums" data-log-samples={rows.length}>
            {t('~ muestras', rows.length)} · {seconds(stop)}
          </span>
        </div>
        {log.lowGas && (
          <section class="grid gap-2 border-line border-t pt-3 text-sm" data-low-gas>
            <div class="flex flex-wrap items-center justify-between gap-2">
              <h3 class="display text-d1">{t('Gas bajo con ejes cerca del centro')}</h3>
              <Button onClick={() => moveTo(log.lowGas?.from ?? 0)}>{t('Ir al tramo')}</Button>
            </div>
            <p class="text-paper-2 tabular-nums">
              {seconds(log.lowGas.from)} – {seconds(log.lowGas.to)} · {t('Gas tras la curva')}{' '}
              {figure(log.lowGas.gas * 100, 1)} %
            </p>
            {[
              [log.lowGas.high, log.lowGas.highOutput],
              [log.lowGas.low, log.lowGas.lowOutput],
            ].map(([motor, value]) => (
              <div key={motor} class="flex items-center gap-2 tabular-nums">
                <strong>M{motor}</strong>
                <span class="h-1.5 flex-1 bg-plate-3">
                  <span class="block h-full bg-ice" style={{ width: `${(value ?? 0) * 100}%` }} />
                </span>
                <span class="min-w-16 text-right">{figure((value ?? 0) * 100, 1)} %</span>
              </div>
            ))}
            <p class="text-paper-2">
              {t(
                'Órdenes medias de motor. El dron podía seguir apoyado. Estas diferencias no demuestran deriva ni avería.',
              )}
            </p>
          </section>
        )}
        {seed && (
          <section class="grid gap-2 border-line border-t pt-3 text-sm" data-hover-seed>
            <div class="flex flex-wrap items-center justify-between gap-2">
              <h3 class="display text-d1">{t('Control de deriva')}</h3>
              <Button onClick={() => moveTo(seed.start)}>
                {t('Primer gas')} · {seconds(seed.start)}
              </Button>
            </div>
            <strong class="tabular-nums">
              {t('Sesgo simulado')} · {t('Alabeo')} {figure(seed.roll / 10, 1, true)}° · {t('Cabeceo')}{' '}
              {figure(seed.pitch / 10, 1, true)}°
            </strong>
            <p class="text-paper-2">
              {t(
                'Estimación a partir de las consignas en ANGLE antes de subir el gas. Solo sirve para practicar en el simulador.',
              )}
            </p>
            <Button
              disabled={prepared}
              onClick={() => {
                setPlaying(false)
                recordedLean.value = { roll: seed.roll, pitch: seed.pitch, ordinal: log.ordinal }
              }}
            >
              {prepared ? t('Disponible en F7 · Control de deriva') : t('Preparar para el simulador')}
            </Button>
            {prepared && (
              <p class="text-mint">
                {t('F9 · El Encinar · Meteor75, gas manual')} → {t('Batería del simulador')}
              </p>
            )}
          </section>
        )}
        {log.motorFindings?.length ? (
          <section class="grid gap-3 border-line border-t pt-3 text-sm" data-motor-review>
            <h3 class="display text-d1">{t('Motores')}</h3>
            {log.motorFindings.map(({ motor, peer, from, to, rpm }) => (
              <div key={`${motor}-${peer}`} class="flex flex-wrap items-center gap-2">
                <div class="mr-auto">
                  <p class="text-amber">
                    {peer
                      ? t('M~ recibió más mando que M~ y giró más despacio.', motor, peer)
                      : t('M~ · Orden máxima y pocas revoluciones', motor)}
                  </p>
                  <p class="text-paper-2 tabular-nums">
                    {seconds(from)} – {seconds(to)} ·{' '}
                    {peer ? t('~ rpm menos de media', figure(rpm)) : t('~ rpm de media', figure(rpm))}
                  </p>
                </div>
                <Button onClick={() => moveTo(from)}>{t('Ir al tramo')}</Button>
              </div>
            ))}
            <p class="text-paper-2">
              {t(
                'Revisa motores y hélices sin alimentación. La telemetría por sí sola no confirma una avería.',
              )}
            </p>
          </section>
        ) : null}
        <GapSteps gaps={gaps} cursor={cursor} moveTo={moveTo} />
      </section>
      {canSimulate && (
        <aside class="grid min-w-0 gap-3 border-line border-l pl-5 text-sm compact:border-l-0 compact:border-t compact:pl-0 compact:pt-4">
          <h3 class="display text-d1">{t('Comparar desde el cursor')}</h3>
          {!example && log !== practice && (
            <p class="text-paper-2">
              {t('Elige el modo del ensayo. El archivo no cambia los ajustes del modelo.')}
            </p>
          )}
          <div class="flex flex-wrap items-center justify-between gap-2">
            <Segmented
              label={t('Modo de vuelo')}
              value={mode(angle)}
              options={[
                { value: 'Angle', label: 'Angle' },
                { value: 'Acro', label: 'Acro' },
              ]}
              onChange={(v) => setAngle(v === 'Angle')}
            />
            <span class="text-paper-2 tabular-nums">{seconds(cursor)}</span>
          </div>
          {brief && (
            <div class="flex items-center justify-between gap-2" data-log-hold>
              <span>{t('Mantener el último mando en cortes de hasta 200 ms')}</span>
              <Switch
                label={t('Mantener el último mando en cortes de hasta 200 ms')}
                on={holdBriefGaps}
                disabled={working}
                onChange={hold}
              />
            </div>
          )}
          {working ? (
            <Button
              data-log-cancel
              onClick={() => {
                controller.current?.abort()
                controller.current = undefined
                update(undefined)
              }}
            >
              {t('Cancelar')} · {figure(progress * 100)} %
            </Button>
          ) : (
            <Button
              data-log-sim
              icon="drone"
              kind="primary"
              class="h-auto! min-h-11 whitespace-normal! py-1"
              disabled={!commands || cursor >= stop}
              onClick={simulate}
            >
              {t('Simular los mandos')}
            </Button>
          )}
          {!commands && (
            <p class="text-amber">{t('Sin los cuatro canales solo se pueden revisar las lecturas.')}</p>
          )}
          {practice && practice !== log && (
            <Button
              data-log-city
              disabled={working}
              icon="map"
              class="h-auto! min-h-11 whitespace-normal! py-1"
              onClick={() =>
                reset({
                  city: true,
                  rows: practice.rows,
                  start: cursor,
                  end: 'complete',
                  level: false,
                  angle: practice.angle,
                })
              }
            >
              {t('Comparar con el último ensayo')}
            </Button>
          )}
          {message && (
            <p role="status" class="text-amber" data-log-end={trial?.end}>
              {message}
            </p>
          )}
          {resumeAt != null && (
            <Button
              data-log-next
              disabled={working}
              class="h-auto! min-h-11 whitespace-normal! py-1"
              onClick={() => {
                reset()
                moveTo(resumeAt)
              }}
            >
              {t('Siguiente tramo con mandos')} · {seconds(resumeAt)}
            </Button>
          )}
          {!!ref.length && trial && (
            <section class="grid gap-3 border-line border-t pt-3" data-log-reference={ref.length}>
              <p class="text-ice tabular-nums">
                {name} · {seconds(trial.start)} – {seconds(trial.start + (ref.at(-1)?.t ?? 0))}
              </p>
              {held && (
                <p class="text-amber" data-log-held>
                  {held}
                </p>
              )}
              {outsidePack && (
                <p class="text-paper-2">{t('Tensión fuera del rango 1S. Se oculta la del modelo.')}</p>
              )}
              <div class="flex flex-wrap items-center justify-between gap-2">
                <span>{t('Desfase')}</span>
                <output data-log-offset={shift} class="tabular-nums text-md font-medium">
                  {figure(shift, 0, true)} ms
                </output>
              </div>
              <div class="flex items-center gap-2">
                <Button
                  icon="minus"
                  label={t('Restar 10 ms')}
                  disabled={shift <= -2000}
                  onClick={() => adjust(shift - 10)}
                />
                <input
                  aria-label={t('Desfase')}
                  class="h-11 min-w-0 flex-1 accent-flare"
                  type="range"
                  min={-2000}
                  max={2000}
                  step={10}
                  value={shift}
                  onInput={(e) => adjust(Number(e.currentTarget.value))}
                />
                <Button
                  icon="plus"
                  label={t('Sumar 10 ms')}
                  disabled={shift >= 2000}
                  onClick={() => adjust(shift + 10)}
                />
              </div>
              <div class="flex flex-wrap gap-2">
                <Button data-log-align onClick={align} class="flex-1">
                  {t('Alinear')}
                </Button>
                <Button
                  data-log-reset
                  icon="rotate-ccw"
                  label={t('Quitar desfase')}
                  disabled={!shift && match === undefined}
                  onClick={() => adjust(0)}
                />
                <Button data-log-clear icon="x" label={t('Quitar referencia')} onClick={() => reset()} />
              </div>
              <p role="status" class={cx('text-paper-2', match === null && 'text-amber')}>
                {match === null ? (
                  t('No se distingue un desfase fiable.')
                ) : match ? (
                  <>{t('Correlación del movimiento ~', figure(match.confidence, 2))} ·</>
                ) : (
                  t('Alinear busca movimiento común en ±2 s.')
                )}{' '}
                {t('El ajuste mueve toda la referencia.')}
              </p>
            </section>
          )}
          <p class="text-paper-2">
            {t('Modelo Meteor75 Pro con batería 1S llena y sin viento.')}{' '}
            {t('Se compara la respuesta, sin reproducir la trayectoria.')}
            {trial?.level && <> {t('Sin actitud inicial. El modelo arranca nivelado.')}</>}
            <span class="mt-1 block tabular-nums">
              ACTUAL · {t('Centro')} 50 °/s · Expo 45 %<br />
              {t('Alabeo')} / {t('Cabeceo')} 720 °/s · {t('Guiñada')} 540 °/s · Angle 60°
            </span>
          </p>
        </aside>
      )}
    </div>
  )
}
