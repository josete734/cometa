import { useLayoutEffect, useRef, useState } from 'preact/hooks'
import { Button } from '../kit/controls'
import { Icon } from '../kit/Icon'
import { useLayer, useModal } from '../kit/overlay'
import { cx } from '../lib/format'
import { msg, t } from '../lib/t'
import examples from './lesson.json'

// The core's FailsafeTest replays these exact samples in its tests. The
// exercise has no connection to a board, its history or the report writer.
const answers = new Map([
  ['passed', msg('Superada en la mesa')],
  ['failed', msg('Fallado')],
  ['inconclusive', msg('Sin concluir')],
])
const reasons = new Map([
  ['fall', msg('El gas bajó al menos 50 µs, quedó en 1050 µs o menos y volvió el enlace.')],
  [
    'small',
    msg(
      'El gas solo bajó 40 µs. Hace falta observar una caída de al menos 50 µs, aunque el valor final sea bajo.',
    ),
  ],
  ['high', msg('Tras perder el enlace, el gas se mantuvo por encima de 1050 µs. La prueba terminó ahí.')],
  ['absent', msg('El gas bajó, pero el enlace no volvió en 60 s. Falta comprobar la recuperación.')],
])

function Reading({ label, pulse }: { label: string; pulse: number | null }) {
  return (
    <div class="grid content-end gap-1 px-3 py-3 tight:px-2 tight:py-2">
      <dt class="text-sm text-paper-2">{label}</dt>
      <dd class="display text-d2 text-ice tabular-nums">
        {pulse == null ? (
          '—'
        ) : (
          <>
            {pulse} <span class="font-sans text-sm">µs</span>
          </>
        )}
      </dd>
    </div>
  )
}

function Lesson({ close }: { close: () => void }) {
  const dialog = useModal()
  useLayer(close)
  const [index, move] = useState(0)
  const [choices, record] = useState<string[]>([])
  const question = examples[index]
  const answer = choices[index]
  const right = answer === question?.verdict
  const score = choices.filter((choice, i) => choice === examples[i]?.verdict).length
  const last = index === examples.length - 1
  const body = useRef<HTMLDivElement>(null)
  // Keep the new choices or the explanation reachable by keyboard and pad.
  useLayoutEffect(() => {
    const pane = body.current
    if (!pane) return
    pane.scrollTop = 0
    pane.querySelector<HTMLButtonElement>(answer ? '[data-bench-next]' : '[data-bench-answer]')?.focus()
  }, [answer])
  if (!question) return null
  const after =
    question.back != null
      ? t('Enlace recuperado')
      : question.id === 'absent'
        ? t('Sin retorno en 60 s')
        : t('Sin datos')
  return (
    <dialog
      ref={dialog}
      data-bench-case={question.id}
      aria-label={t('Banco sin placa')}
      onCancel={(event) => event.preventDefault()}
    >
      <div class="cut cut-16 edge flex max-h-[calc(100dvh-32px)] w-[calc(100vw-32px)] max-w-180 flex-col bg-plate">
        <header class="flex shrink-0 items-center gap-3 border-line border-b px-6 py-3 compact:px-4 compact:py-2">
          <Icon name="radio" class="text-ice" size={24} />
          <h2 class="display mr-auto text-d2 compact:text-d1">{t('Interpretar el failsafe')}</h2>
          <span class="text-sm text-ice tabular-nums" data-bench-score>
            {t('Aciertos')} {score}/{examples.length}
          </span>
          <Button kind="quiet" icon="x" label={t('Cerrar')} onClick={close} />
        </header>
        <div ref={body} class="min-h-0 overflow-y-auto px-6 py-5 compact:px-4 compact:py-3">
          <div class="flex flex-wrap items-baseline gap-x-3">
            <h3 class="font-semibold text-paper">{t('Caso ~ de ~', index + 1, examples.length)}</h3>
            <span class="text-sm text-ice">Meteor75 Pro · {t('Gas')}</span>
          </div>
          <p class="mt-1 text-sm text-paper-2">
            {t(
              'Datos simulados con la placa desarmada y la palanca quieta. Este ejercicio no valida un dron.',
            )}
          </p>
          <dl class="my-4 grid grid-cols-3 divide-x divide-line bg-night compact:my-2">
            <Reading label={t('Enlace con la emisora')} pulse={question.before} />
            <Reading label={t('Tras la pérdida')} pulse={question.lost} />
            <Reading label={after} pulse={question.back} />
          </dl>
          {answer ? (
            <div class="flex items-center gap-4 tight:gap-2">
              <div role="status" class="min-w-0 flex-1 text-sm" data-bench-verdict={question.verdict}>
                <p class={cx('flex items-center gap-2 font-medium', right ? 'text-mint' : 'text-amber')}>
                  <Icon name={right ? 'circle-check' : 'triangle-alert'} size={18} />
                  {t('Resultado del banco')} · {t(answers.get(question.verdict) ?? '')}
                </p>
                {!right && (
                  <p class="text-paper-2">
                    {t('Respuesta')} · {t(answers.get(answer) ?? '')}
                  </p>
                )}
                <p class="mt-1 text-paper-2">{t(reasons.get(question.id) ?? '')}</p>
              </div>
              <Button
                data-bench-next
                kind="primary"
                icon={last ? 'repeat' : 'arrow-right'}
                onClick={() => {
                  if (last) record([])
                  move(last ? 0 : index + 1)
                }}
              >
                {last ? t('Repetir la prueba') : t('Siguiente')}
              </Button>
            </div>
          ) : (
            <fieldset>
              <legend class="mb-2 font-medium">{t('¿Qué resultado daría el banco?')}</legend>
              <div class="flex flex-wrap items-stretch gap-2">
                {[...answers].map(([key, label]) => (
                  <Button
                    key={key}
                    class="h-auto! min-h-11 flex-1 whitespace-normal! py-1"
                    data-bench-answer={key}
                    onClick={() => record([...choices, key])}
                  >
                    {t(label)}
                  </Button>
                ))}
              </div>
            </fieldset>
          )}
        </div>
      </div>
    </dialog>
  )
}

export function BenchLesson() {
  const [open, show] = useState(false)
  return (
    <>
      <Button data-bench-lesson icon="list-checks" onClick={() => show(true)}>
        {t('Banco sin placa')}
      </Button>
      {open && <Lesson close={() => show(false)} />}
    </>
  )
}
