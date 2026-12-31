import { useLayoutEffect, useMemo, useState } from 'preact/hooks'
import { ticks } from '../kit/Chart'
import { Button, Segmented, Select } from '../kit/controls'
import { clamp, figure, NONE } from '../lib/format'
import { msg, t } from '../lib/t'
import { channels, type LogChannel, type LogRow } from './flightlog'
import { compareLog, logWindow } from './log-compare'

const groups: { id: string; label: string; keys: LogChannel[]; unit: string }[] = [
  { id: 'sticks', label: msg('Mandos'), keys: ['roll', 'pitch', 'yaw', 'gas'], unit: ' %' },
  { id: 'attitude', label: msg('Actitud'), keys: ['bank', 'tilt', 'heading'], unit: '°' },
  { id: 'gyro', label: msg('Giroscopio'), keys: ['gx', 'gy', 'gz'], unit: ' °/s' },
  { id: 'battery', label: msg('Batería'), keys: ['volts', 'amps'], unit: ' V' },
  { id: 'motors', label: msg('Órdenes de motor'), keys: ['most', 'least'], unit: ' %' },
]
const names: Record<LogChannel, string> = {
  roll: msg('Alabeo'),
  pitch: msg('Cabeceo'),
  yaw: msg('Guiñada'),
  gas: msg('Gas'),
  bank: msg('Alabeo'),
  tilt: msg('Cabeceo'),
  heading: msg('Rumbo'),
  gx: msg('Alabeo'),
  gy: msg('Cabeceo'),
  gz: msg('Guiñada'),
  volts: msg('Tensión'),
  amps: msg('Corriente'),
  most: msg('Máximo'),
  least: msg('Mínimo'),
}
// Show the response before the inputs when both are available.
const preferred: LogChannel[] = [
  'bank',
  'tilt',
  'heading',
  'gx',
  'gy',
  'gz',
  'volts',
  'amps',
  'most',
  'least',
  'roll',
  'pitch',
  'yaw',
  'gas',
]
const oneSided = new Set<LogChannel>(['gas', 'most', 'least'])
const present = (rows: readonly LogRow[]) =>
  new Set(channels.filter((key) => rows.some((row) => Number.isFinite(row[key]))))
const time = (seconds: number) => `${figure(seconds, 3)} s`

/** One scale for both runs. The ruler moves without rebuilding either path. */
function layout(plot: ReturnType<typeof compareLog>, key: LogChannel, factor: number, zoomed: boolean) {
  const values = [...plot.record, ...plot.reference].map((p) => p.value * factor)
  let low = values.length ? Math.min(...values) : 0
  let high = values.length ? Math.max(...values) : 1
  if (factor === 100 && !zoomed) {
    low = oneSided.has(key) ? 0 : -100
    high = 100
  }
  const mid = (high + low) / 2
  const range = Math.max(high - low, key === 'volts' ? 0.04 : 0.4)
  const x = (t: number) => ((t - plot.from) * 100) / (plot.to - plot.from || 1)
  const y = (v: number) => 50 - ((v * factor - mid) * 92) / range
  const levels =
    low === -180 && high === 180 ? [-180, -90, 0, 90, 180] : ticks(mid - range / 2, mid + range / 2, 4)
  const path = (points: typeof plot.record) =>
    points
      .map((p, i) => {
        const dot = p.gap && (points[i + 1]?.gap ?? true)
        return `${p.gap ? 'M' : 'L'}${(x(p.t) * 10).toFixed(2)} ${y(p.value).toFixed(2)}${dot ? 'h0.01' : ''}`
      })
      .join('')
  return { x, y, levels, log: path(plot.record), ref: path(plot.reference) }
}

export function LogChart({
  record,
  reference,
  gaps,
  cursor,
  onCursor,
  offset,
  referenceName,
}: {
  record: readonly LogRow[]
  reference: readonly LogRow[]
  gaps: readonly { from: number; to: number }[]
  cursor: number
  onCursor: (seconds: number) => void
  offset: number
  referenceName: string
}) {
  const [picked, choose] = useState<LogChannel>()
  const logged = useMemo(() => present(record), [record])
  const simulated = useMemo(() => present(reference), [reference])
  const first = (keys: LogChannel[]) =>
    keys.find((k) => logged.has(k) && simulated.has(k)) ?? keys.find((k) => logged.has(k))
  const key = picked && logged.has(picked) ? picked : (first(preferred) ?? 'roll')
  const group = groups.find((g) => g.keys.includes(key))
  const factor = group?.unit === ' %' ? 100 : 1
  const start = record[0]?.t ?? 0
  const end = record.at(-1)?.t ?? start
  const [zoom, focus] = useState({ seconds: 0, center: 0 })
  const seconds = zoom.seconds < end - start ? zoom.seconds : 0
  const { from, to } = logWindow(start, end, zoom.center, seconds)
  // Keep the ruler fixed while scrubbing, even at either endpoint. Follow
  // playback or an external seek once the cursor leaves the visible interval.
  useLayoutEffect(() => {
    if (seconds && (cursor < from || cursor > to)) focus({ seconds, center: cursor })
  }, [cursor, seconds, from, to])
  const plot = useMemo(
    () => compareLog(record, reference, key, offset, 1000, { from, to }),
    [record, reference, key, offset, from, to],
  )
  const chart = useMemo(() => layout(plot, key, factor, !!seconds), [plot, key, factor, seconds])
  // Draw only the missing input intervals. A gyro can still have readings
  // there. Keep the measurements and any comparison visible above them.
  const bands = useMemo(() => {
    const x = (time: number) => (((clamp(time, from, to) - from) * 1000) / (to - from || 1)).toFixed(2)
    return gaps
      .filter((gap) => gap.to > from && gap.from < to)
      .map((gap) => `M${x(gap.from)} 0V100H${x(gap.to)}V0Z`)
      .join('')
  }, [gaps, from, to])
  if (!group || !logged.size)
    return <p role="status">{t('El registro no contiene lecturas para dibujar.')}</p>

  const { peak, duration, mean } = plot
  const at = clamp(cursor, from, to)
  const pan = (by: number) => {
    // Keep half the previous interval in view for context.
    const center = by < 0 ? from : to
    const next = logWindow(start, end, center, seconds)
    if (next.from === from) return
    focus({ seconds, center })
    onCursor(clamp(at + (next.from - from), next.from, next.to))
  }
  const reading = plot.at(at)
  const left = `${chart.x(at)}%`
  const digits = key === 'volts' ? 2 : 1
  const value = (amount: number | undefined, delta = false, signed = false) => {
    if (amount == null) return NONE
    const unit = delta && factor === 100 ? ` ${t('p. p.')}` : key === 'amps' ? ' A' : group.unit
    return figure(amount * factor, digits, signed) + unit
  }
  const primary = value(reading.record)
  const secondary = value(reading.reference)
  const delta = value(reading.delta, true, true)
  const baseline = referenceName || t('Simulación')
  const label = `${t(group.label)} · ${t(names[key])}`
  const missing = !reference.length
    ? t('Sin referencia para comparar.')
    : !simulated.has(key)
      ? t('La referencia no incluye este canal.')
      : !peak
        ? seconds
          ? t('No hay muestras comunes en este tramo.')
          : t('Las dos series no coinciden en el tiempo.')
        : mean == null
          ? t('Solo coinciden muestras aisladas.')
          : null
  return (
    <section class="grid min-w-0 gap-3 tabular-nums" aria-label={label} data-log-chart={key}>
      <header class="flex flex-wrap items-center gap-2">
        <Segmented
          label={t('Qué se dibuja')}
          class="min-w-0 max-w-full auto-cols-auto! text-sm *:px-3 tight:*:px-2"
          value={group.id}
          options={groups.map((g) => ({
            value: g.id,
            label: t(g.label),
            disabled: !first(g.keys),
            hint: t(g.label),
          }))}
          onChange={(id) => choose(first(groups.find((g) => g.id === id)?.keys ?? []))}
        />
        <Select
          label={t('Canal del registro')}
          class="w-38"
          value={key}
          options={group.keys.map((k) => ({ value: k, label: t(names[k]), disabled: !logged.has(k) }))}
          disabled={group.keys.length === 1}
          onChange={choose}
        />
        <span class="ml-auto text-paper text-sm">{time(at)}</span>
      </header>
      <dl class="grid grid-cols-3 gap-3 text-sm">
        <div class="min-w-0">
          <dt class="flex items-center gap-2 text-paper-2">
            <span class="h-0.5 w-5 shrink-0 bg-flare" />
            {t('Registro')}
          </dt>
          <dd class="text-md font-medium">{reading.record == null ? t('Sin datos') : primary}</dd>
        </div>
        <div class="min-w-0 text-ice">
          <dt class="flex items-center gap-2">
            <span class="w-5 shrink-0 border-ice border-t-2 border-dashed" />
            <span title={baseline} class="truncate">
              {baseline}
            </span>
          </dt>
          <dd class="text-md font-medium">{reading.reference == null ? t('Sin datos') : secondary}</dd>
        </div>
        <div class="min-w-0 text-right">
          <dt class="truncate text-paper-2" title={t('Registro menos referencia')}>
            {t('Registro − referencia')}
          </dt>
          <dd class="text-md font-medium">{delta}</dd>
        </div>
      </dl>
      <div class="min-w-0 pl-14 pr-2">
        <div class="relative h-[clamp(200px,32vh,360px)] bg-plate">
          {chart.levels.map((v) => (
            <div
              key={v}
              aria-hidden="true"
              class="absolute inset-x-0 h-px bg-line"
              style={{ top: `${chart.y(v / factor)}%` }}
            >
              <span class="absolute right-full -translate-y-1/2 pr-2 text-paper-3 text-xs">
                {figure(v, Number.isInteger(v) ? 0 : digits)}
              </span>
            </div>
          ))}
          <svg
            aria-hidden="true"
            class="absolute inset-0 h-full w-full"
            fill="none"
            viewBox="0 0 1000 100"
            preserveAspectRatio="none"
            stroke-linejoin="round"
            stroke-linecap="round"
          >
            {bands && (
              <path
                data-log-bands
                d={bands}
                fill="var(--color-amber)"
                fill-opacity="0.13"
                stroke="var(--color-amber)"
                stroke-opacity="0.5"
                stroke-dasharray="3 4"
                vector-effect="non-scaling-stroke"
              />
            )}
            <path
              d="M250 0V100M500 0V100M750 0V100"
              vector-effect="non-scaling-stroke"
              stroke="var(--color-line)"
            />
            <path
              d={chart.log}
              vector-effect="non-scaling-stroke"
              stroke="var(--color-flare)"
              stroke-width="2"
            />
            <path
              d={chart.ref}
              vector-effect="non-scaling-stroke"
              stroke="var(--color-ice)"
              stroke-width="2"
              stroke-dasharray="6 5"
            />
          </svg>
          <span aria-hidden="true" class="absolute inset-y-0 w-px bg-paper" style={{ left }} />
          {reading.record != null && (
            <span
              aria-hidden="true"
              class="absolute size-3 -translate-x-1/2 -translate-y-1/2 rounded-full border-2 border-flare bg-night"
              style={{ left, top: `${chart.y(reading.record)}%` }}
            />
          )}
          {reading.reference != null && (
            <span
              aria-hidden="true"
              class="absolute size-2 -translate-x-1/2 -translate-y-1/2 rotate-45 bg-ice"
              style={{ left, top: `${chart.y(reading.reference)}%` }}
            />
          )}
          <input
            type="range"
            data-log-time
            class="absolute inset-0 h-full w-full cursor-crosshair appearance-none bg-transparent [&::-webkit-slider-thumb]:h-0 [&::-webkit-slider-thumb]:w-0 [&::-webkit-slider-thumb]:appearance-none"
            aria-label={`${t('Tiempo del registro')} · ${label}`}
            aria-valuetext={`${time(at)} · ${t('Registro')} ${primary} · ${baseline} ${secondary} · ${t('Registro menos referencia')} ${delta}`}
            min={from}
            max={to}
            step={0.000001}
            data-steps={seconds === 1 ? 10000 : seconds ? 100000 : 1000000}
            value={at}
            disabled={from >= to}
            onInput={(event) => onCursor(clamp(event.currentTarget.valueAsNumber, from, to))}
            onKeyDown={(event) => {
              if (seconds && (event.key === 'PageUp' || event.key === 'PageDown')) {
                event.preventDefault()
                pan(event.key === 'PageUp' ? -1 : 1)
                return
              }
              if (event.key === 'Home' || event.key === 'End') {
                event.preventDefault()
                onCursor(event.key === 'Home' ? from : to)
                return
              }
              const by = { ArrowRight: 1, ArrowUp: 1, ArrowLeft: -1, ArrowDown: -1 }[event.key]
              if (!by) return
              event.preventDefault()
              onCursor(event.shiftKey ? clamp(at + by, from, to) : plot.adjacent(at, by))
            }}
          />
        </div>
        <div class="mt-1 grid grid-cols-3 text-paper-3 text-xs" aria-hidden="true">
          <span>{time(from)}</span>
          <span class="text-center">{time((from + to) / 2)}</span>
          <span class="text-right">{time(to)}</span>
        </div>
      </div>
      {end - start > 1 && (
        <fieldset class="flex min-w-0 flex-wrap items-center gap-1 text-sm">
          <legend class="sr-only">{t('Duración en pantalla')}</legend>
          <span class="mr-1 text-paper-2">{t('Vista')}</span>
          {[0, 15, 5, 1]
            .filter((width) => width < end - start)
            .map((width) => (
              <Button
                key={width}
                data-log-zoom={width || 'all'}
                kind={seconds === width ? 'plain' : 'quiet'}
                class="min-w-11 px-3!"
                pressed={seconds === width}
                onClick={() => focus({ seconds: width, center: at })}
              >
                {width ? `${width} s` : t('Todo')}
              </Button>
            ))}
          {seconds > 0 && (
            <div class="ml-auto flex gap-1">
              <Button
                data-log-pan="back"
                icon="chevron-left"
                label={t('Tramo anterior')}
                disabled={from <= start}
                onClick={() => pan(-1)}
              />
              <Button
                data-log-pan="forward"
                icon="chevron-right"
                label={t('Tramo siguiente')}
                disabled={to >= end}
                onClick={() => pan(1)}
              />
            </div>
          )}
        </fieldset>
      )}
      <footer class="flex flex-wrap items-center justify-between gap-2 border-line border-t pt-2 text-sm">
        {missing ? (
          <p role="status" class="text-paper-2">
            {missing}
          </p>
        ) : (
          <p class="text-paper-2" data-log-duration={duration}>
            {seconds > 0 && <span>{t('Tramo ampliado')} · </span>}
            {t('Diferencia media absoluta')}{' '}
            <strong data-log-mean={mean} class="text-paper">
              {value(mean, true)}
            </strong>
            {' · '}
            {t('Tiempo comparado')} {time(duration)}
          </p>
        )}
        {peak && (
          <Button
            data-log-peak
            class="h-auto min-h-11 whitespace-normal! py-2"
            label={`${t('Ir a la mayor diferencia')} · ${value(peak.value, true)} · ${time(peak.t)}`}
            onClick={() => onCursor(peak.t)}
          >
            {t('Ir a la mayor diferencia')} · {value(peak.value, true)}
          </Button>
        )}
      </footer>
    </section>
  )
}
