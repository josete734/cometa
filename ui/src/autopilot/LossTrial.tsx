import { useState } from 'preact/hooks'
import { Button, Switch } from '../kit/controls'
import { t } from '../lib/t'
import type { Moment, Review } from './types'

/** The choice belongs to the preparation form, never to the saved settings. */
export function LossOption({ on, onChange }: { on: boolean; onChange: (on: boolean) => void }) {
  const label = t('Simular la pérdida de referencia a los 12 s')
  return (
    <div class="grid gap-1">
      <div class="flex items-center justify-between gap-3">
        <span class="font-medium">{label}</span>
        <Switch label={label} on={on} onChange={onChange} />
      </div>
      {on && (
        <p class="text-paper-2 text-sm">
          {t(
            'El simulador perderá la posición del piloto virtual. La vista previa muestra el recorrido completo.',
          )}
        </p>
      )}
    </div>
  )
}

type Recording = Pick<Review, 'task' | 'length' | 'moments' | 'lossAt'>

/** Only the simulator knows whether a scheduled loss actually fired.
 * A matching time or a translated end label cannot establish the cause. */
export function lossMoment(review: Recording): Moment | null {
  const at = review.lossAt
  if (review.task !== 'follow' || at == null || !Number.isFinite(at) || at <= 0 || at !== review.length)
    return null
  const last = review.moments.at(-1)
  return last?.at === at ? last : null
}

export function LossQuestion({ review }: { review: Recording }) {
  const loss = lossMoment(review)
  return loss && <Question loss={loss} />
}

/** Answers stay here and are forgotten when the review closes. */
function Question({ loss }: { loss: Moment }) {
  const [answer, choose] = useState<'resumes' | 'stopped'>()
  return (
    <fieldset class="mt-4 min-w-0">
      <legend class="font-medium">
        {t('Si reaparece el piloto virtual, ¿qué pasa con el seguimiento?')}
      </legend>
      <div class="mt-2 grid gap-2">
        <Button
          class="h-auto! min-h-11 whitespace-normal! px-3! py-2"
          pressed={answer === 'resumes'}
          onClick={() => choose('resumes')}
        >
          {t('Se reanuda solo')}
        </Button>
        <Button
          class="h-auto! min-h-11 whitespace-normal! px-3! py-2"
          pressed={answer === 'stopped'}
          onClick={() => choose('stopped')}
        >
          {t('Sigue detenido')}
        </Button>
      </div>
      <p role="status" class="text-sm text-paper-2">
        {answer && (
          <>
            <span class="mt-2 block font-medium text-ice tabular-nums">
              {loss.time} · {loss.text}
            </span>
            {answer === 'resumes'
              ? t('El seguimiento terminó en ese instante. Recuperar la referencia no lo reanuda.')
              : t(
                  'Ese fue el final del ejercicio. Para repetirlo hay que preparar e iniciar otra simulación.',
                )}
          </>
        )}
      </p>
    </fieldset>
  )
}
