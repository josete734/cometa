import { useSlice } from '../bridge/client'
import { Icon } from '../kit/Icon'
import { cx, figure } from '../lib/format'
import { t } from '../lib/t'
import { Sticks } from './Sticks'
import './types'

/** What the radio would get from the pad, without sending it. */
export function StickTest() {
  const test = useSlice('sticks')
  if (test === undefined) return null
  if (test === null)
    return <p class="text-paper-2 text-sm">{t('Con los mandos enviándose no hay prueba.')}</p>
  const { pad } = test
  if (!pad) return <p class="text-paper-2 text-sm">{t('Conecta un mando para probarlo.')}</p>
  return (
    <div class="grid gap-3">
      <p class="text-paper-2 text-sm">{t('Mueve las palancas. No se envía nada al dron.')}</p>
      <Sticks left={pad.left} right={pad.right} names={[t('Izquierda'), t('Derecha')]} />
      <table class="w-full tabular-nums">
        <thead>
          <tr class="border-line border-b text-paper-2 text-sm">
            <th class="py-1.5 text-left font-normal">{t('Se enviaría')}</th>
            <th class="py-1.5 text-right font-normal">{t('Normal')}</th>
            <th class="py-1.5 text-right font-normal">{t('En ANGLE progresivo')}</th>
          </tr>
        </thead>
        <tbody>
          {pad.axes.map((axis) => (
            <tr key={axis.name} class="border-line border-b">
              <th class="py-1.5 text-left font-medium">{axis.name}</th>
              <td class="py-1.5 text-right">{figure(axis.plain, 0, true)} %</td>
              <td class="py-1.5 text-right">{figure(axis.angle, 0, true)} %</td>
            </tr>
          ))}
        </tbody>
      </table>
      <p class="flex flex-wrap items-center gap-x-4 gap-y-1 text-sm">
        {(
          [
            ['LB', pad.lb],
            ['RB', pad.rb],
          ] as const
        ).map(([name, down]) => (
          <span key={name} class={cx('flex items-center gap-1.5', down ? 'text-mint' : 'text-paper-2')}>
            <Icon name={down ? 'circle-check' : 'circle'} size={16} />
            {down ? t('~ pulsado', name) : t('~ suelto', name)}
          </span>
        ))}
        <span class="text-paper-2">{t('En vuelo, mantener LB + RB 0,3 s desarma y el dron cae.')}</span>
      </p>
    </div>
  )
}
