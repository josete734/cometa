import { ask } from '../../bridge/client'
import { Button } from '../../kit/controls'
import { Fact, TEXT } from '../../kit/layout'
import { Dialog } from '../../kit/overlay'
import { figure } from '../../lib/format'
import { t } from '../../lib/t'
import { NO_HOME } from './Below'
import { far } from './read'
import type { Plan } from './types'

/** The questions Rust is waiting on, and what is read before sending the plan. */
export function Dialogs({ plan }: { plan: Plan }) {
  if (plan.ask) return <Question ask={plan.ask} />
  if (plan.review) return <Review plan={plan} review={plan.review} />
  return null
}

function Question({ ask: what }: { ask: NonNullable<Plan['ask']> }) {
  const [title, yes, detail] = {
    discard: [
      t('¿Descartar los cambios sin guardar?'),
      t('Descartar los cambios'),
      t('Lo que has cambiado en este plan se pierde.'),
    ],
    clear: [
      t('¿Quitar todos los puntos del plan?'),
      t('Quitar todos los puntos'),
      t('El plan guardado no cambia hasta que vuelvas a guardar.'),
    ],
    grid: [
      t('¿Sustituir los puntos por la rejilla?'),
      t('Sustituir los puntos'),
      t('Los puntos que hay ahora se quitan.'),
    ],
  }[what]
  const answer = (yes: boolean) => ask('plan.answer', { yes })
  return (
    <Dialog
      title={title as string}
      onClose={() => answer(false)}
      actions={
        <>
          <Button autofocus onClick={() => answer(false)}>
            {t('Cancelar')}
          </Button>
          <Button kind="danger" onClick={() => answer(true)}>
            {yes}
          </Button>
        </>
      }
    >
      <p>{detail}</p>
    </Dialog>
  )
}

function Review({ plan, review }: { plan: Plan; review: NonNullable<Plan['review']> }) {
  const { zones, fence } = review
  const [distance, unit] = far(plan.distance)
  const leave = () => ask('plan.cancel')
  return (
    <Dialog
      title={t('¿Subir el plan al dron?')}
      onClose={leave}
      actions={
        <>
          <Button autofocus onClick={leave}>
            {t('Cancelar')}
          </Button>
          <Button kind="danger" icon="upload" onClick={() => ask('plan.upload', { id: review.id })}>
            {t('Subir al dron')}
          </Button>
        </>
      }
    >
      <p>{t('Sustituye la misión que tenga el dron. Subirla no la inicia.')}</p>
      {!plan.fromHome && <p class="text-amber">{t(NO_HOME)}</p>}
      <dl class="text-paper">
        <Fact label={t('Puntos')}>{figure(plan.count)}</Fact>
        <Fact label={t('Recorrido')}>{`${distance} ${unit}`}</Fact>
        <Fact label={t('Altura máxima')}>{`${figure(plan.highest)} m`}</Fact>
        <Fact label={t('Velocidad')}>{`${figure(plan.speed, plan.speed % 1 ? 1 : 0)} m/s`}</Fact>
        <Fact label={t('Tramos cerca del suelo')} tone={plan.low ? 'warn' : undefined}>
          {plan.terrain === 'checked' || plan.low ? figure(plan.low) : t('Sin comprobar')}
        </Fact>
        <Fact label={t('Puntos fuera de la geocerca')} tone={fence.out ? 'warn' : undefined}>
          {plan.fromHome || fence.out ? figure(fence.out) : t('Sin comprobar')}
        </Fact>
        <Fact label={t('Espacio aéreo oficial')}>
          <span class={TEXT[zones.tone]}>{zones.state}</span>
        </Fact>
      </dl>
      {fence.out > 0 && (
        <p class="text-amber">
          {t(
            'Cometa avisa a más de ~ m de casa o ~ m de altura, incluso con el seguro puesto.',
            figure(fence.far),
            figure(fence.high),
          )}
          {fence.lands && (
            <>
              {' '}
              {t(
                'Sin seguro, si supera el límite en más del 20 %, pide aterrizar salvo que ArduCopter ya esté volviendo.',
              )}
            </>
          )}
        </p>
      )}
      {zones.names.length > 0 && (
        <ul class="text-paper">
          {zones.names.map((name) => (
            <li key={name}>{name}</li>
          ))}
          {zones.more > 0 && <li class="text-paper-2">{t('Y ~ más', figure(zones.more))}</li>}
        </ul>
      )}
      <p class="text-sm">
        {zones.age != null && `${t('Capa de ENAIRE descargada hace ~ días', figure(zones.age))}. `}
        {t('Es una ayuda: comprueba las zonas en ENAIRE Drones antes de volar.')}
      </p>
      {review.photos > 0 && <p class="text-sm">{t('Las marcas de foto no hacen que el dron dispare.')}</p>}
    </Dialog>
  )
}
