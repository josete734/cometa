import { Button } from '../kit/controls'
import { cx, meters } from '../lib/format'
import { t } from '../lib/t'
import type { Pattern, pattern } from './flyby-pattern'

export type Take = NonNullable<ReturnType<typeof pattern>> & {
  kind: Pattern
  radius: number
  reverse: boolean
}

/** Both movements are local camera paths. No waypoints enter the planner. */
export function CameraMoves({
  shot,
  change,
  error,
  blocks,
  touch,
  meteor,
}: {
  shot?: Take
  change: (kind?: Pattern, radius?: number, reverse?: boolean) => void
  error: boolean
  blocks: boolean
  touch: boolean
  meteor?: () => void
}) {
  const { kind, radius = 40, reverse = false } = shot ?? {}
  return (
    <>
      <div class="flex items-center gap-1">
        <Button
          data-move="free"
          icon="move"
          label={t('Sobrevuelo libre')}
          pressed={!shot}
          class={cx(!shot && 'text-ice!')}
          onClick={() => change()}
        />
        {(['orbit', 'sweep'] as const).map((id) => (
          <Button
            key={id}
            data-move={id}
            icon={id === 'orbit' ? 'rotate-ccw' : 'route'}
            pressed={kind === id}
            class={cx('px-3! tight:px-2.5!', kind === id && 'text-ice!')}
            onClick={() => change(id)}
          >
            {id === 'orbit' ? t('Órbita') : t('Barrido')}
          </Button>
        ))}
        {meteor && (
          <Button
            data-urban-enter
            icon="drone"
            label="Meteor75 Pro"
            class="px-3! tight:px-2.5! text-ice!"
            onClick={meteor}
          >
            Meteor75
          </Button>
        )}
      </div>
      {shot ? (
        <div class="flex items-center gap-1">
          <Button
            data-move-size
            label={kind === 'orbit' ? t('Radio de la órbita') : t('Ancho del barrido')}
            class="px-3! tight:px-2.5!"
            onClick={() => change(kind, radius === 80 ? 20 : radius * 2)}
          >
            {kind === 'orbit' ? t('Radio ~', meters(radius)) : t('Ancho ~', meters(radius * 2))}
          </Button>
          <Button
            data-move-reverse
            icon="repeat"
            label={t('Invertir el recorrido')}
            pressed={reverse}
            class={cx(reverse && 'text-ice!')}
            onClick={() => change(kind, radius, !reverse)}
          />
        </div>
      ) : (
        !touch && (
          <span class="min-w-0 flex-1 text-right text-paper-2">
            {t('Flechas para avanzar y girar. Re Pág y Av Pág para subir y bajar.')}
          </span>
        )
      )}
      {error ? (
        <span role="alert" class="text-amber">
          {t('Fuera de los límites del mapa')}
        </span>
      ) : (
        !touch && (
          <span class="text-paper-2 compact:hidden">
            {blocks ? t('Solo edificios cargados') : t('Colisiones desactivadas')}
          </span>
        )
      )}
    </>
  )
}
