import { useEffect, useMemo, useRef, useState } from 'preact/hooks'
import { call } from '../bridge/client'
import { Button, Slider, Switch } from '../kit/controls'
import { Icon } from '../kit/Icon'
import { Note } from '../kit/layout'
import { item } from '../kit/lists'
import { useLayer } from '../kit/overlay'
import { cx } from '../lib/format'
import { t } from '../lib/t'
import { Field as PlanMap } from './Field'
import { countOf, Result } from './IncidentResult'
import {
  ABOUT,
  alike,
  amount,
  brief,
  changes,
  type Desk,
  FIELDS,
  type Field,
  type Incidents,
  type IncidentTrial,
  isolate,
  KINDS,
  type Kind,
  NOTHING,
  read,
} from './incidents'
import { Side } from './Side'
import type { Plan } from './types'

/** Opens the laboratory with what the core remembers of it. */
export function IncidentOption({ back, onOpen }: { back: boolean; onOpen: (desk: Desk) => void }) {
  const [failed, setFailed] = useState(false)
  // Another manoeuvre may be chosen before the answer comes.
  const here = useRef(true)
  useEffect(
    () => () => {
      here.current = false
    },
    [],
  )
  const open = async () => {
    const desk = await call<Desk | null>('pilot.incidents').catch(() => null)
    if (!here.current) return
    setFailed(!desk)
    if (desk) onOpen(desk)
  }
  return (
    <>
      <Button
        data-incident-lab
        icon="settings-2"
        autofocus={back}
        onClick={open}
        class="h-auto min-h-11 shrink! whitespace-normal! py-2 compact:py-1 compact:leading-5"
      >
        {t('Laboratorio de incidentes')}
      </Button>
      {failed && (
        <p role="status" class="text-amber">
          {t('No se pudo calcular')}
        </p>
      )}
    </>
  )
}

/** What goes wrong, in one line. */
function Brief({ what }: { what: Incidents }) {
  const on = KINDS.flatMap((kind) => {
    const one = what[kind]
    return one ? [{ kind, text: brief(kind, one) }] : []
  })
  if (!on.length) return <span>{t('Sin incidentes')}</span>
  return (
    <span class="flex min-w-0 flex-wrap gap-x-3 gap-y-1 tabular-nums">
      {on.map(({ kind, text }) => (
        <span key={kind} class="relative flex items-center gap-1.5" title={t(ABOUT[kind].name)}>
          <Icon name={ABOUT[kind].icon} size={16} class="text-paper-3" />
          <span class="sr-only">{t(ABOUT[kind].name)}</span>
          {text}
        </span>
      ))}
    </span>
  )
}

function Block({
  kind,
  one,
  limits,
  onTurn,
  onChange,
}: {
  kind: Kind
  one: Incidents[Kind]
  limits: Desk['limits']
  onTurn: () => void
  onChange: (field: Field, value: number) => void
}) {
  const { icon, name, what, fields } = ABOUT[kind]
  return (
    <section class="border-line border-b py-1.5" data-incident={kind}>
      <div class="flex items-center gap-3">
        <Icon name={icon} class={one ? 'text-paper' : 'text-paper-3'} />
        <h3 class="mr-auto min-w-0 font-medium">{t(name)}</h3>
        <Switch label={t(name)} on={!!one} onChange={onTurn} />
      </div>
      {one && (
        <>
          <p class="pb-1 text-paper-2 text-sm">{t(what)}</p>
          {fields.map((field) => {
            const [min, max, step] = limits[kind === 'loss' ? 'loss' : field]
            // The moment of a loss is all there is to it.
            const label = kind === 'loss' ? t('Instante') : t(FIELDS[field])
            return (
              <div
                key={field}
                class="grid grid-cols-[auto_minmax(0,1fr)] items-center gap-3 tight:grid-cols-[7rem_minmax(0,1fr)]"
              >
                <span aria-hidden="true" class="w-17 tight:w-auto text-paper-2 text-sm">
                  {label}
                </span>
                <Slider
                  label={`${t(name)}: ${label}`}
                  value={read(one, field)}
                  min={min}
                  max={max}
                  step={step}
                  format={(value) => amount(field, value)}
                  onChange={(value) => onChange(field, value)}
                />
              </div>
            )
          })}
        </>
      )}
    </section>
  )
}

/**
 * Two disposable copies of the simulator fly the manoeuvre that is chosen. All
 * that differs is what goes wrong in each. It only draws and asks: the core
 * refuses any figure out of range and anything asked outside this page.
 */
export function IncidentLab({
  desk,
  follow,
  plan,
  close,
}: {
  desk: Desk
  follow: boolean
  plan: Plan
  close: () => void
}) {
  useLayer(close)
  const { limits } = desk
  const [test, setTest] = useState(desk.test)
  const [reference, setReference] = useState(desk.reference)
  const [saved, setSaved] = useState(desk.saved)
  const [done, setDone] = useState<{ trial: IncidentTrial; scene: string; original?: Incidents }>()
  const [failed, setFailed] = useState(false)
  // What is turned off keeps its figures for when it comes back.
  const kept = useRef(desk.usual)
  const flying = useRef(false)
  const top = useRef<HTMLDivElement>(null)
  // Where the focus goes from a button that disappears when it is pressed.
  const go = useRef<HTMLButtonElement>(null)
  const save = useRef<HTMLButtonElement>(null)
  const panel = useRef<HTMLDivElement>(null)
  const scene = useMemo(() => JSON.stringify(plan), [plan])
  const old =
    !!done &&
    !(
      done.scene === scene &&
      alike(done.trial.reference.what, reference) &&
      alike(done.trial.test.what, test)
    )
  const known = saved.some((one) => alike(one, test))
  const count = changes(reference, test).length

  const turn = (kind: Kind) => {
    const one = test[kind]
    if (one) kept.current = { ...kept.current, [kind]: one }
    setTest({ ...test, [kind]: one ? null : kept.current[kind] })
  }
  const run = async (base: Incidents, original?: Incidents) => {
    // Never through `disabled`: the focus would be lost for the few milliseconds it takes.
    if (flying.current) return
    flying.current = true
    const trial = await call<IncidentTrial | null>('pilot.trial', { reference: base, test }).catch(() => null)
    flying.current = false
    setFailed(!trial)
    if (trial) {
      // Respect any subsequent edit to the baseline while awaiting the core.
      if (base !== reference) setReference((current) => (current === reference ? base : current))
      setDone({ trial, scene, original })
    }
  }
  const store = (order: 'pilot.keep' | 'pilot.forget', what: Incidents) =>
    call<Incidents[] | null>(order, { what }).then(
      (list) => list && setSaved(list),
      () => setFailed(true),
    )
  // A wide window scrolls the result independently. Only the stacked layout
  // needs to bring it into view below the controls.
  useEffect(() => {
    const result = panel.current
    if (!done || !result) return
    if (getComputedStyle(result).overflowY === 'visible') result.scrollIntoView({ block: 'start' })
    else result.scrollTop = 0
  }, [done])

  return (
    <>
      <Side
        foot={
          <>
            {failed && (
              <p role="status" class="text-amber">
                {t('No se pudo calcular')}
              </p>
            )}
            <Button
              data-incident-run
              ref={go}
              kind="primary"
              class="h-12"
              icon={done && !old ? 'repeat' : 'play'}
              onClick={() => run(reference, old ? undefined : done?.original)}
            >
              {done && !old ? t('Repetir el ensayo') : t('Ensayar')}
            </Button>
          </>
        }
      >
        <div ref={top} class="px-5 compact:px-4 pt-3">
          <div class="-ml-3 flex items-center gap-1">
            <Button kind="quiet" icon="arrow-left" label={t('Volver')} autofocus onClick={close} />
            <h2 class="display min-w-0 text-balance text-d1">{t('Laboratorio de incidentes')}</h2>
          </div>
          <p class="border-line border-b pt-1 pb-3 text-paper-2 text-sm">
            {t(
              'Dos copias del simulador salen del mismo punto y con el mismo reloj. Solo cambia lo que falla en cada una.',
            )}
          </p>
          {KINDS.filter((kind) => follow || kind !== 'loss').map((kind) => (
            <Block
              key={kind}
              kind={kind}
              one={test[kind]}
              limits={limits}
              onTurn={() => turn(kind)}
              onChange={(field, value) => setTest({ ...test, [kind]: { ...test[kind], [field]: value } })}
            />
          ))}
          <section class="border-line border-b py-3">
            <h3 class="text-paper-2 text-sm">{t('Se compara con')}</h3>
            <div class="flex min-h-11 items-center gap-2">
              <span aria-hidden="true">○</span>
              <div class="mr-auto min-w-0 font-medium">
                <Brief what={reference} />
              </div>
              {!alike(reference, NOTHING) && (
                <Button
                  data-incident-clean
                  kind="quiet"
                  icon="x"
                  label={t('Quitar')}
                  onClick={() => {
                    setReference(NOTHING)
                    go.current?.focus({ preventScroll: true })
                  }}
                />
              )}
            </div>
            <p class="text-paper-2 text-sm">{countOf(count)}</p>
          </section>
          <section class="py-3">
            <div class="flex items-center gap-2">
              <h3 class="mr-auto text-paper-2 text-sm">{t('Configuraciones guardadas')}</h3>
              <Button
                data-incident-save
                ref={save}
                kind="quiet"
                class="-mr-3"
                icon={known ? 'check' : 'save'}
                onClick={() => store('pilot.keep', test)}
              >
                {known ? t('Guardada') : t('Guardar')}
              </Button>
            </div>
            <ul>
              {saved.map((one) => (
                <li key={JSON.stringify(one)} class="flex items-center">
                  <button
                    type="button"
                    data-incident-saved
                    aria-pressed={alike(one, test)}
                    disabled={!follow && !!one.loss}
                    class={cx(item(alike(one, test)), 'min-h-11 px-3! py-1.5 disabled:text-paper-3')}
                    onClick={() => setTest(one)}
                  >
                    <Brief what={one} />
                  </button>
                  <Button
                    kind="quiet"
                    icon="trash-2"
                    label={t('Borrar')}
                    onClick={() => {
                      store('pilot.forget', one)
                      save.current?.focus({ preventScroll: true })
                    }}
                  />
                </li>
              ))}
            </ul>
            <p class="pt-1 text-paper-3 text-sm">
              {saved.length >= limits.saved && !known
                ? t('Caben ~. Borra una para guardar otra.', limits.saved)
                : t('Se guardan hasta cerrar la aplicación.')}{' '}
              {!follow &&
                saved.some((one) => one.loss) &&
                t('Las que pierden la referencia solo sirven en Sígueme.')}
            </p>
          </section>
        </div>
      </Side>
      <div
        ref={panel}
        class="flex tight:min-h-80 min-w-0 flex-1 flex-col tight:overflow-visible overflow-y-auto"
      >
        {done ? (
          <Result
            // Another trial starts at its own peak.
            key={JSON.stringify([done.trial.test, done.trial.reference])}
            trial={done.trial}
            onIsolate={
              old
                ? undefined
                : (change) => {
                    go.current?.focus({ preventScroll: true })
                    void run(isolate(reference, test, change), reference)
                  }
            }
            onRestore={
              !old && done.original
                ? () => {
                    go.current?.focus({ preventScroll: true })
                    void run(done.original ?? reference)
                  }
                : undefined
            }
            note={
              old &&
              (count ? (
                <Note tone="warn" title={t('Este resultado es de otra configuración. Vuelve a ensayar.')} />
              ) : (
                <Note title={t('Ahora las dos son iguales. Cambia una cosa y vuelve a ensayar.')} />
              ))
            }
            pinned={alike(reference, done.trial.test.what)}
            onPin={() => {
              setReference(done.trial.test.what)
              // Next comes changing one figure, and in a small window they are above.
              top.current?.scrollIntoView({ block: 'nearest' })
            }}
          />
        ) : (
          <div class="relative min-h-0 flex-1">
            <PlanMap plan={plan} review={null} playhead={null} />
          </div>
        )}
      </div>
    </>
  )
}
