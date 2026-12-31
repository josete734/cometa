import { useState } from 'preact/hooks'
import { Button, Slider } from '../kit/controls'
import { figure } from '../lib/format'
import { t } from '../lib/t'
import { type HoverTrial, hoverPlot } from './hover'

const colors = ['var(--color-flare)', 'var(--color-paper)', 'var(--color-mint)']

export function HoverLab({
  trials,
  lateral,
  close,
}: {
  trials: HoverTrial[]
  lateral: boolean
  close: () => void
}) {
  const [selected, select] = useState(0)
  const [tick, setTick] = useState(100)
  const trial = trials[selected]
  if (!trial) return null
  const chart = hoverPlot(trial.branches, tick)
  const quantity = lateral ? t('Desplazamiento lateral') : t('Cambio de altura')
  const labels = lateral
    ? [t('Izquierda'), t('Soltar la palanca'), t('Derecha')]
    : [t('Bajar el gas'), t('Soltar la palanca'), t('Subir el gas')]
  return (
    <div data-hover-lab class="grid min-w-0 gap-3 text-sm tight:gap-2">
      <div class="flex items-center justify-between gap-2">
        <strong class="display text-d2">{lateral ? t('Comparar la deriva') : t('Comparar el gas')}</strong>
        <Button data-hover-return icon="arrow-left" autofocus onClick={close}>
          {t('Volver')}
        </Button>
      </div>
      <p class="max-w-prose text-paper-2">
        {lateral
          ? t(
              'Compara soltar la palanca con dar un 20 % de alabeo a cada lado y soltar. El signo positivo indica la derecha al pausar. Solo simulación.',
            )
          : t(
              'Compara soltar los mandos con subir o bajar la palanca de gas a medio recorrido y soltarla. La franja sombreada indica cuánto dura el movimiento.',
            )}
      </p>
      <div class="flex flex-wrap items-center gap-2">
        <span class="mr-auto">{t('Duración')}</span>
        {trials.map(({ ticks }, i) => (
          <Button key={ticks} data-hover-duration={ticks} pressed={selected === i} onClick={() => select(i)}>
            {figure(ticks / 100, 1)} s
          </Button>
        ))}
      </div>
      <figure class="grid gap-2 bg-plate-2 p-3">
        <figcaption class="flex justify-between gap-2 tabular-nums">
          <span>{quantity}</span>
          <span>±{figure(chart.range, 2)} m</span>
        </figcaption>
        <svg
          class="h-36 w-full tight:h-24"
          viewBox="0 0 600 144"
          preserveAspectRatio="none"
          role="img"
          aria-label={quantity}
        >
          <rect x="0" y="0" width={trial.ticks * 6} height="144" fill="var(--color-paper)" opacity=".05" />
          <path
            d={`M0 72 H600 M${trial.ticks * 6} 0 V144 M300 0 V144`}
            stroke="var(--color-line-2)"
            strokeDasharray="4 4"
          />
          {chart.lines.map(({ points, x, y }, i) => (
            <g key={labels[i]}>
              <polyline
                points={points}
                fill="none"
                stroke={colors[i]}
                strokeWidth="2.5"
                strokeDasharray={i === 1 ? '6 4' : undefined}
                strokeLinejoin="round"
                vectorEffect="non-scaling-stroke"
              />
              <circle cx={x} cy={y} r="4" fill={colors[i]} />
            </g>
          ))}
          <path d={`M${tick * 6} 0v144`} stroke="var(--color-ice)" />
        </svg>
        <div class="flex justify-between text-paper-2 tabular-nums">
          <span>0 s</span>
          <span>{figure(0.5, 1)} s</span>
          <span>1 s</span>
        </div>
        <Slider
          label={t('Tiempo')}
          value={tick}
          min={0}
          max={100}
          step={10}
          format={(v) => `${figure(v / 100, 1)} s`}
          onChange={setTick}
        />
      </figure>
      <div class="overflow-x-auto">
        <table class="w-full text-right tabular-nums [&_td]:px-2 [&_td]:py-1 [&_th]:px-2">
          <thead class="text-paper-2">
            <tr>
              <th class="text-left">{t('Tiempo')}</th>
              <th>{lateral ? <>Δ {t('Altura')}</> : t('Gas tras la curva')}</th>
              <th>{lateral ? t('Desplazamiento lateral') : <>Δ {t('Altura')}</>}</th>
              <th>{lateral ? t('Velocidad lateral') : t('Vertical')}</th>
              <th>{t('Distancia a la H')}</th>
            </tr>
          </thead>
          <tbody>
            {chart.lines.map(({ sample, delta, ended, touchdown, arrest }, i) => (
              <tr key={labels[i]} class="border-line border-t">
                <td class="text-left">
                  <strong style={{ color: colors[i] }}>{labels[i]}</strong> · {figure(sample[0] / 100, 2)} s
                  {arrest && (
                    <span data-hover-arrest class="block text-mint">
                      {lateral ? t('Primer cruce por cero') : t('Fin del descenso')} ·{' '}
                      {figure(arrest[0] / 100, 2)} s · {figure(arrest[1], 2, true)} m
                    </span>
                  )}
                  {ended && (
                    <span data-hover-stopped class="block text-amber">
                      {touchdown ? t('Contacto con el suelo') : t('Ensayo interrumpido')}
                    </span>
                  )}
                </td>
                <td>{lateral ? `${figure(sample[3], 2, true)} m` : `${figure(sample[3], 1)} %`}</td>
                <td>{figure(delta, 2, true)} m</td>
                <td>{figure(sample[2], 2, true)} m/s</td>
                <td>{figure(sample[4], 2)} m</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </div>
  )
}
