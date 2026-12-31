import { useEffect, useMemo, useState } from 'preact/hooks'
import { Chart, type Line, type Point } from '../kit/Chart'
import { Button, Segmented, Select } from '../kit/controls'
import { item, Rows } from '../kit/lists'
import { Dialog } from '../kit/overlay'
import { cx, figure } from '../lib/format'
import { msg, t } from '../lib/t'
import { type Data, type Film, instant, seek } from './types'

/** One column of the readings along the flight, with its gaps. */
export function series(data: Data, column: number, from = 0, to = Infinity): Point[] {
  const cuts = new Set([...data.cuts, ...(data.holes?.[column] ?? [])])
  const out: Point[] = []
  data.rows.forEach((row, i) => {
    const at = row[0]
    if (at < from || at >= to) return
    if (cuts.has(i)) out.push([at, null])
    out.push([at, row[column] as number | null])
  })
  return out
}

const signals = [
  {
    id: 'height',
    column: 1,
    name: msg('Altura'),
    peak: msg('Altura máx.'),
    unit: 'm',
    digits: 1,
    min: false,
  },
  {
    id: 'volts',
    column: 9,
    name: msg('Tensión'),
    peak: msg('Tensión mínima'),
    unit: 'V',
    digits: 2,
    min: true,
  },
  {
    id: 'battery',
    column: 3,
    name: msg('Batería'),
    peak: msg('Batería mínima'),
    unit: '%',
    digits: 0,
    min: true,
  },
  {
    id: 'link',
    column: 4,
    name: msg('Enlace'),
    peak: msg('Retraso máximo'),
    unit: 'ms',
    digits: 1,
    min: false,
  },
  {
    id: 'speed',
    column: 2,
    name: msg('Velocidad'),
    peak: msg('Velocidad máx.'),
    unit: 'm/s',
    digits: 1,
    min: false,
  },
] as const

type Signal = (typeof signals)[number]

/** First occurrence, matching the native anchors in long recordings. */
export function instruments(data: Data, from = 0, to = Infinity) {
  return signals.flatMap((signal) => {
    if (signal.id === 'height' && data.altitudeRefs) return []
    let best: { value: number; at: number } | undefined
    for (const row of data.rows) {
      if (row[0] < from || row[0] >= to) continue
      const value = row[signal.column]
      if (value != null && (!best || (signal.min ? value < best.value : value > best.value)))
        best = { value, at: row[0] }
    }
    return best ? [{ ...signal, ...best }] : []
  })
}

// The `compact:` variant of app.css: there two charts are too narrow to read, so one is shown.
const COMPACT = '(max-width: 1119px), (max-height: 699px)'

export function useCompact() {
  const [compact, setCompact] = useState(() => matchMedia(COMPACT).matches)
  useEffect(() => {
    const query = matchMedia(COMPACT)
    const look = () => setCompact(query.matches)
    query.addEventListener('change', look)
    return () => query.removeEventListener('change', look)
  }, [])
  return compact
}

export function Charts({ data, film }: { data: Data; film: Film }) {
  const compact = useCompact()
  const [chosen, setChosen] = useState<Signal['id']>()
  const [table, setTable] = useState(false)
  const from = film.repeat?.[0] ?? 0
  const to = film.repeat?.[1] ?? Infinity
  const available = useMemo(() => instruments(data, from, to), [data, from, to])
  const fixed = !compact && available.length > 1 ? available[0] : undefined
  const options = available.filter((x) => x !== fixed).map((x) => ({ value: x.id, label: t(x.name) }))
  const selected = available.find((x) => x !== fixed && x.id === chosen) ?? available[fixed ? 1 : 0]
  const picker = { label: t('Qué se dibuja'), options, onChange: (id: Signal['id']) => setChosen(id) }
  return (
    <div class="flex min-w-0 flex-1 flex-col gap-2 tight:h-72 tight:flex-none">
      <div class="flex min-h-0 flex-1 gap-6 compact:gap-4">
        {fixed && <Plot from={from} to={to} data={data} signal={fixed} at={film.at} primary />}
        {selected ? (
          <Plot from={from} to={to} data={data} signal={selected} at={film.at} primary={!fixed} />
        ) : (
          <p class="self-center text-paper-2">{t('Sin lecturas')}</p>
        )}
      </div>
      <div class="flex flex-wrap items-center justify-between gap-2">
        <Button
          kind="quiet"
          icon="table"
          aria-haspopup="dialog"
          disabled={!data.rows.length}
          data-flight-values=""
          onClick={() => setTable(true)}
        >
          <span class="compact:sr-only">{t('Ver los valores')}</span>
        </Button>
        {selected &&
          options.length > 1 &&
          (compact || options.length > 3 ? (
            <Select {...picker} value={selected.id} class="min-w-0 max-w-48" />
          ) : (
            <Segmented {...picker} value={selected.id} class="text-sm *:px-3" />
          ))}
      </div>
      {table && <Values data={data} at={film.at} onClose={() => setTable(false)} />}
    </div>
  )
}

function Plot({
  data,
  signal,
  at,
  primary,
  from,
  to,
}: {
  data: Data
  signal: Signal
  at: number
  primary: boolean
  from: number
  to: number
}) {
  const name = signal.id === 'link' ? t('Retraso del enlace') : t(signal.name)
  const lines = useMemo<Line[]>(
    () => [
      {
        name,
        points: series(data, signal.column, from, to),
        measuredOnly: true,
        ink: primary ? 'flare' : 'paper',
        area: primary,
      },
    ],
    [data, signal, name, primary, from, to],
  )
  return (
    <Chart
      key={`${from}/${to}`}
      from={from}
      to={Math.min(to, data.length)}
      cursor={at}
      onCursor={seek}
      class="min-w-0 flex-1"
      label={name}
      unit={signal.unit}
      digits={signal.digits}
      lines={lines}
      floor={signal.id === 'volts' ? undefined : 0}
      ceiling={signal.id === 'battery' ? 100 : undefined}
    />
  )
}

const CELLS = 'grid gap-3 text-right tabular-nums'
const fields = [
  ...signals,
  { column: 5, name: msg('Recorrido'), digits: 1, unit: 'm' },
  { column: 8, name: msg('Cota'), digits: 1, unit: 'm' },
] as const

/** The same readings as numbers. A row takes the flight to its instant. */
function Values({ data, at, onClose }: { data: Data; at: number; onClose: () => void }) {
  const columns = useMemo(() => fields.filter((f) => data.rows.some((row) => row[f.column] != null)), [data])
  const now = useMemo(() => data.rows.findLastIndex((row) => row[0] <= at), [data, at])
  const grid = {
    gridTemplateColumns: columns.length ? `6rem repeat(${columns.length},minmax(0,1fr))` : '6rem',
  }
  return (
    <Dialog
      title={t('Valores del vuelo')}
      onClose={onClose}
      wide
      actions={<Button onClick={onClose}>{t('Cerrar')}</Button>}
    >
      <div class="flex min-h-0 flex-col overflow-x-auto">
        <div class="flex min-h-0 flex-col" style={{ minWidth: `${9 + columns.length * 6.8}rem` }}>
          <div aria-hidden="true" class={cx(CELLS, 'shrink-0 px-5 text-sm')} style={grid}>
            <span class="text-left">{t('Tiempo')}</span>
            {columns.map((f) => (
              <span key={f.column}>{f.column === 4 ? t('Retraso') : t(f.name)}</span>
            ))}
          </div>
          <Rows
            items={data.rows}
            height={44}
            label={t('Valores del vuelo')}
            at={Math.max(0, now)}
            class="h-[50vh] text-paper"
          >
            {(row, i) => (
              <button
                type="button"
                class={cx(item(i === now), CELLS, 'h-full')}
                style={grid}
                aria-current={i === now}
                onClick={() => {
                  seek(Math.min(row[0], data.length))
                  onClose()
                }}
              >
                <span class="text-left">{instant(row[0])}</span>
                {columns.map((f) => (
                  <span key={f.column}>
                    <span class="sr-only">{t(f.name)} </span>
                    {f.column === 1 && data.altitudeRefs?.[i] && (
                      <span
                        class="block truncate text-paper-3 text-xs"
                        title={data.altitudeRefs[i] ?? undefined}
                      >
                        {data.altitudeRefs[i]}
                      </span>
                    )}
                    {row[f.column] == null ? figure(null) : `${figure(row[f.column], f.digits)} ${f.unit}`}
                  </span>
                ))}
              </button>
            )}
          </Rows>
        </div>
      </div>
      {data.every > 1 && (
        <p class="text-sm">
          {t(
            'Se muestran ~ de ~ lecturas, incluidos los extremos y la última.',
            data.rows.length,
            data.samples,
          )}
        </p>
      )}
    </Dialog>
  )
}
