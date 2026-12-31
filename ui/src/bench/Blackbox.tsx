import { useLayoutEffect, useRef, useState } from 'preact/hooks'
import { leaving, linked, slice, useSlice } from '../bridge/client'
import { Button, Select } from '../kit/controls'
import { Icon } from '../kit/Icon'
import { useLayer, useModal } from '../kit/overlay'
import { cx } from '../lib/format'
import { msg, t } from '../lib/t'
import type { CsvScale, LogResult } from './decode-log'
import { LOG_SESSIONS } from './flightlog'
import { LogReview } from './LogReview'
import { type Reference, replayLog } from './log-reference'
import { exampleLog, exampleSticks } from './log-sync'
import { forgetPractice, lastPractice, takePracticeReview } from './practice-log'
import { readLog } from './read-log'

interface Source extends LogResult {
  example?: Reference
  city?: boolean
  scale?: CsvScale
}

/** flightLogDisarmReason_e of Betaflight. The numbers are the same since 4.0. */
const DISARMS: Record<number, string> = {
  0: msg('Orden por USB'),
  1: msg('Failsafe'),
  2: msg('Gas abajo demasiado tiempo'),
  3: msg('Palancas'),
  4: msg('Interruptor'),
  5: msg('Protección contra choques'),
  6: msg('Despegue descontrolado'),
  7: msg('Rescate por GPS'),
  9: msg('Aterrizaje detectado'),
  10: msg('Volteo tras choque'),
}
const BY_PILOT = [3, 4, 10]

function reason(error?: LogResult['reason']) {
  switch (error) {
    case 'size':
      return t('El archivo supera los 256 MiB.')
    case 'format':
      return t('No se encontraron lecturas compatibles. Prueba otro registro de Betaflight.')
    case 'read':
      return t('No se pudo leer el archivo. Vuelve a abrirlo.')
  }
}

function Scale({ value, choose }: { value?: CsvScale; choose: (value?: CsvScale) => void }) {
  return (
    <div data-log-units class="flex flex-wrap items-center gap-3 border-line border-b pb-3 text-sm">
      <p class="min-w-52 flex-1 text-paper-2">
        {value
          ? t('Escala manual del CSV')
          : t('Faltan unidades en el CSV. Comprueba el formato antes de elegir una escala.')}
      </p>
      <Select
        value={value ?? 'auto'}
        label={t('Escala de los mandos')}
        options={[
          { value: 'auto', label: t('Solo datos con unidades') },
          { value: 'legacy', label: '±500 · 1000–2000' },
          { value: 'legacy10', label: '±5000 · 10000–20000' },
          { value: 'scaled', label: '±1000 · 0–1000' },
          { value: 'scaled10', label: '±10000 · 0–10000' },
        ]}
        onChange={(v: CsvScale | 'auto') => choose(v === 'auto' ? undefined : v)}
        class="w-72 max-w-full"
      />
    </div>
  )
}

/** Keep raw bytes inside a short-lived worker. Retain the file handle only
 * while the user can change pages or re-read a CSV with different units. */
function Reader({ close, fromMap, blocked }: { close: () => void; fromMap: boolean; blocked?: string }) {
  const dialog = useModal()
  useLayer(close)
  const input = useRef<HTMLInputElement>(null)
  const pane = useRef<HTMLDivElement>(null)
  const selectedFile = useRef<File | undefined>(undefined)
  const task = useRef<AbortController | undefined>(undefined)
  const [practice, keep] = useState(lastPractice)
  const [source, select] = useState<Source | undefined>(() =>
    fromMap && practice ? { logs: [practice], city: true } : undefined,
  )
  const [index, pick] = useState(0)
  const [playing, play] = useState(false)
  const [prompt, notify] = useState(false)
  const [loading, wait] = useState<'example' | 'file'>()
  const [exampleError, failed] = useState(false)
  const log = source?.logs[index]
  const activePanel = log ?? source
  const page = source?.page ?? 0
  const total = source?.total ?? source?.logs.length ?? 0
  const start = page * LOG_SESSIONS
  const end = Math.min(start + LOG_SESSIONS, total)
  const omitted = end - start - (source?.logs.length ?? 0)
  const error = exampleError ? t('Se ha interrumpido la simulación') : reason(source?.reason)
  useLayoutEffect(
    () => () => {
      task.current?.abort()
      selectedFile.current = undefined
    },
    [],
  )
  useLayoutEffect(() => {
    if (activePanel && pane.current) pane.current.scrollTop = 0
  }, [activePanel])

  const reset = (next?: Source) => {
    task.current?.abort()
    task.current = undefined
    selectedFile.current = undefined
    notify(false)
    failed(false)
    play(false)
    wait(undefined)
    pick(0)
    select(next)
  }
  const load = async (file?: File, scale?: CsvScale, requestedPage = 0) => {
    if (!file && blocked) return
    reset()
    const worker = new AbortController()
    task.current = worker
    wait(file ? 'file' : 'example')
    try {
      if (file) {
        const result = await readLog(file, scale, worker.signal, requestedPage)
        if (worker.signal.aborted) return
        if (result.needsScale || scale || (result.total ?? 0) > LOG_SESSIONS) selectedFile.current = file
        select({ ...result, scale })
      } else {
        const commands = exampleSticks()
        const example = await replayLog(commands, 0, true, worker.signal, () => {})
        if (worker.signal.aborted) return
        if (example.end !== 'complete') return failed(true)
        select({
          example,
          logs: [{ rows: exampleLog(commands, example.rows), skipped: 0, truncated: false }],
        })
      }
    } catch {
      if (!worker.signal.aborted) {
        if (file) select({ logs: [], reason: 'read' })
        else failed(true)
      }
    } finally {
      if (!worker.signal.aborted) {
        wait(undefined)
        task.current = undefined
      }
    }
  }

  const open = () => {
    play(false)
    // Native controller navigation does not grant transient file access.
    if (navigator.userActivation && !navigator.userActivation.isActive) return notify(true)
    notify(false)
    try {
      input.current?.click()
    } catch {
      notify(true)
    }
  }
  const choose = (
    <Button
      data-log-open
      kind={log ? 'plain' : 'primary'}
      icon="file-text"
      disabled={!!loading}
      onClick={open}
    >
      {t('Abrir registro')}
    </Button>
  )
  const title = source?.example ? t('Ejemplo simulado') : source?.city ? t('Último ensayo') : t('Registro')
  return (
    <dialog
      ref={dialog}
      data-blackbox=""
      data-log-restricted={blocked ? '' : undefined}
      aria-label="Blackbox"
      onCancel={(event) => event.preventDefault()}
    >
      <div class="flex h-dvh w-screen flex-col bg-night">
        <header class="flex min-h-15 shrink-0 items-center gap-3 border-line border-b px-5 py-2 compact:gap-2 compact:px-3">
          <Button data-log-close icon="arrow-left" kind="quiet" label={t('Volver')} onClick={close} />
          <h2 class="display text-d2 tight:text-d1">Blackbox</h2>
          <span class="mr-auto min-w-0 truncate text-ice text-sm">{t('Solo lectura')}</span>
          {source && (
            <>
              {choose}
              <Button data-log-discard icon="x" label={t('Cerrar registro')} onClick={() => reset()} />
            </>
          )}
        </header>
        <input
          ref={input}
          hidden
          type="file"
          data-log-file
          accept=".bbl,.bfl,.csv,.BBL,.BFL,.CSV"
          onChange={(event) => {
            const file = event.currentTarget.files?.[0]
            event.currentTarget.value = ''
            if (file) void load(file)
          }}
        />
        <div ref={pane} class="min-h-0 flex-1 overflow-y-auto">
          <div class="mx-auto flex min-h-full w-full max-w-[1480px] flex-col gap-5 p-7 compact:gap-3 compact:p-4 tight:p-3">
            {prompt && (
              <p role="status" class="text-amber">
                {t('Toca Abrir registro o pulsa Intro para elegir el archivo.')}
              </p>
            )}
            {error && (
              <p data-log-error role="alert" class="text-amber">
                {error}
              </p>
            )}
            {loading ? (
              <div class="m-auto grid justify-items-center gap-4">
                <Icon name="loader-circle" class="animate-spin text-ice" size={28} />
                <p role="status">
                  {loading === 'file' ? t('Leyendo el registro…') : t('Simulando los mandos…')}
                </p>
                <Button data-log-abort onClick={() => reset()}>
                  {t('Cancelar')}
                </Button>
              </div>
            ) : !source ? (
              <div class="mx-auto my-auto grid w-full max-w-188 gap-5 compact:gap-3">
                <h3 class="display text-d3 tight:text-d2">
                  {blocked ? t('Revisar un registro') : t('Compara tu registro con el simulador')}
                </h3>
                <p class="max-w-prose text-paper-2">
                  {blocked ??
                    t(
                      'Abre una copia local de Betaflight o prueba el ejemplo. No necesitas conectar la placa.',
                    )}
                </p>
                <div class="flex flex-wrap items-center gap-2">
                  {choose}
                  {!blocked && (
                    <Button data-log-example icon="play" onClick={() => load()}>
                      {t('Ejemplo de 12 s')}
                    </Button>
                  )}
                  {practice && (
                    <>
                      <Button
                        data-log-last
                        icon="map"
                        onClick={() => reset({ logs: [practice], city: true })}
                      >
                        {t('Último ensayo')}
                      </Button>
                      <Button
                        data-log-forget
                        icon="x"
                        label={t('Olvidar el último ensayo')}
                        onClick={() => {
                          forgetPractice()
                          keep(undefined)
                        }}
                      />
                    </>
                  )}
                </div>
                <div class="grid gap-1 border-line border-t pt-3 text-sm text-paper-2">
                  <p>Betaflight 4+ · BBL / BFL / CSV · 256 MiB</p>
                  <p>{t('Hasta 3 minutos por sesión a 100 Hz. Al cerrar se descarta la copia importada.')}</p>
                  <p>{t('Un registro dañado puede mostrar valores incorrectos sin avisar.')}</p>
                </div>
              </div>
            ) : (
              <>
                {total > LOG_SESSIONS && (
                  <div class="flex flex-wrap items-center gap-3 text-sm" data-log-page={page}>
                    <span class="mr-auto tabular-nums">{t('Sesiones ~–~ de ~', start + 1, end, total)}</span>
                    <Button
                      data-log-back
                      icon="arrow-left"
                      label={t('Sesiones anteriores')}
                      disabled={page === 0}
                      onClick={() => load(selectedFile.current, source.scale, page - 1)}
                    />
                    <Button
                      data-log-forward
                      icon="arrow-right"
                      label={t('Sesiones siguientes')}
                      disabled={end >= total}
                      onClick={() => load(selectedFile.current, source.scale, page + 1)}
                    />
                  </div>
                )}
                {selectedFile.current && (source.needsScale || source.scale) && (
                  <Scale value={source.scale} choose={(v) => load(selectedFile.current, v, page)} />
                )}
                {omitted > 0 && (
                  <p role="status" data-log-unread={omitted} class="text-amber text-sm">
                    {t('Sesiones sin lecturas compatibles en este grupo · ~', omitted)}
                  </p>
                )}
                {log && (
                  <>
                    <div class="flex flex-wrap items-center gap-x-4 gap-y-2">
                      <h3 class="display text-d1">{title}</h3>
                      {source.logs.length > 1 ? (
                        <Select
                          label={t('Sesión')}
                          value={String(index)}
                          options={source.logs.map((session, i) => ({
                            value: String(i),
                            label: t('Sesión ~ de ~', session.ordinal ?? start + i + 1, total),
                          }))}
                          class="w-56"
                          onChange={(v) => {
                            play(false)
                            pick(Number(v))
                          }}
                        />
                      ) : (
                        total > 1 && (
                          <span class="tabular-nums">
                            {t('Sesión ~ de ~', log.ordinal ?? start + 1, total)}
                          </span>
                        )
                      )}
                      {source.example && (
                        <p class="text-sm text-paper-2">
                          {t(
                            'El movimiento lleva 150 ms de retraso y falta medio segundo de lecturas. Prueba Alinear.',
                          )}
                        </p>
                      )}
                      {source.city && practice && (
                        <span class="text-ice">Meteor75 Pro · {practice.angle ? 'Angle' : 'Acro'}</span>
                      )}
                      {log.disarm != null && (
                        <p
                          class={cx('text-sm', BY_PILOT.includes(log.disarm) ? 'text-paper-2' : 'text-amber')}
                          data-log-disarm={log.disarm}
                        >
                          {t('Motivo de desarme')} · {t(DISARMS[log.disarm] ?? `#${log.disarm}`)}
                        </p>
                      )}
                      <p class="text-sm text-amber" data-log-warnings>
                        {[
                          log.limited && t('Se muestran los primeros 180 s'),
                          log.incomplete && t('Falta el final del registro'),
                          log.trailing && t('Hay datos sin reconocer después del registro'),
                          log.truncated &&
                            !log.limited &&
                            !log.incomplete &&
                            !log.trailing &&
                            t('Registro recortado'),
                          log.estimatedAttitude && t('Actitud estimada en el CSV'),
                          log.unreliableVoltage && t('Tensión omitida por escala dudosa en el CSV'),
                          log.skipped > 0 && t('Muestras omitidas · ~', log.skipped),
                          !!log.partial && t('Muestras con lecturas fuera de rango · ~', log.partial),
                          !!log.clipped && t('Mandos limitados · ~', log.clipped),
                        ]
                          .filter(Boolean)
                          .join(' · ')}
                      </p>
                    </div>
                    <LogReview
                      key={index}
                      canSimulate={!blocked}
                      log={log}
                      practice={practice}
                      example={source.example}
                      playing={playing}
                      setPlaying={play}
                    />
                  </>
                )}
              </>
            )}
          </div>
        </div>
      </div>
    </dialog>
  )
}

export function Blackbox() {
  const [open, show] = useState<'home' | 'practice' | null>(null)
  const flight = useSlice('flight')
  const connect = slice('connect').value
  const allowed =
    linked.value &&
    !leaving.value &&
    slice('view').value.page === 'connect' &&
    connect?.family === 'sim' &&
    connect.stage === 'idle' &&
    !connect.usb.open &&
    flight?.source === 'none' &&
    (flight.link.stage === 'off' || flight.link.stage === 'error') &&
    !flight.flying
  const blocked =
    connect?.go?.can && flight?.link.stage === 'off'
      ? undefined
      : connect?.go?.why || t('Simulación no disponible. Puedes abrir y revisar archivos locales.')
  useLayoutEffect(() => {
    const requested = takePracticeReview()
    if (!allowed) show(null)
    else if (requested) show('practice')
  }, [allowed])
  if (!allowed) return null
  return (
    <>
      <Button data-blackbox-open icon="gauge" class="col-span-2" onClick={() => show('home')}>
        Blackbox
      </Button>
      {open && (
        <Reader
          key={blocked ? 'file' : 'lab'}
          close={() => show(null)}
          fromMap={open === 'practice'}
          blocked={blocked}
        />
      )}
    </>
  )
}
