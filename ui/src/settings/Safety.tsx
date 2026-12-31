import { useEffect, useState } from 'preact/hooks'
import { ask, slice, useSlice } from '../bridge/client'
import { Button, Field, Select } from '../kit/controls'
import { Icon } from '../kit/Icon'
import { Note, Row, Section, TEXT } from '../kit/layout'
import { Sure } from '../kit/overlay'
import { clock, cx, day, figure, moment } from '../lib/format'
import { t } from '../lib/t'
import { Split } from './parts'
import { Amount, Toggle } from './Setting'
import type { Battery, Safety as SafetyState, Values } from './types'

/** The drawing is 200 m across and 120 m high, whatever the limits are. */
const place = {
  left: (m: number) => `${((m + 8) / 216) * 100}%`,
  top: (m: number) => `${((126 - m) / 140) * 100}%`,
}

function Elevation({ values }: { values: Values }) {
  const { distance, height } = slice('motion').value
  const autopilot = slice('flight').value.source === 'mavlink'
  const tall = values.geofence_alt_m
  const far = values.geofence_dist_m
  const seen = distance != null && height != null
  return (
    <figure class="grid gap-2">
      <figcaption class="flex items-baseline justify-between gap-4">
        <span class="font-semibold text-md">{t('Hasta dónde llega')}</span>
        <span class="text-paper-3 text-sm">
          {t('~ de alto y ~ de lejos', `${figure(tall)} m`, `${figure(far)} m`)}
        </span>
      </figcaption>
      <div class="relative my-2 h-72 compact:h-44 min-[1500px]:h-100">
        <svg class="size-full" viewBox="-8 -6 216 140" preserveAspectRatio="none" aria-hidden="true">
          <rect x="0" y={120 - tall} width={far} height={tall} class="fill-plate-2" />
          <path
            d="M0 80H200M0 40H200M0 0H200M50 0V120M100 0V120M150 0V120M200 0V120"
            class="stroke-line"
            fill="none"
            vector-effect="non-scaling-stroke"
          />
          {values.geofence_land && (
            <path
              d={`M0 ${120 - tall * 1.2}H${far * 1.2}V120`}
              class="stroke-amber"
              fill="none"
              stroke-dasharray="3 5"
              vector-effect="non-scaling-stroke"
            />
          )}
          <path
            d={`M0 ${120 - tall}H${far}V120`}
            class="stroke-paper"
            fill="none"
            stroke-width="2"
            vector-effect="non-scaling-stroke"
          />
          <path d="M-8 120H208" class="stroke-paper-3" fill="none" vector-effect="non-scaling-stroke" />
        </svg>
        {[40, 80, 120].map((m) => (
          <span
            key={m}
            class="absolute -translate-x-full -translate-y-full whitespace-nowrap pr-1.5 text-paper-3 text-sm"
            style={{ left: place.left(200), top: place.top(m) }}
          >
            {m} m
          </span>
        ))}
        {[50, 100, 150].map((m) => (
          <span
            key={m}
            class="absolute -translate-x-1/2 text-paper-3 text-sm"
            style={{ left: place.left(m), top: place.top(0) }}
          >
            {m} m
          </span>
        ))}
        <span
          class="absolute flex -translate-x-1/2 -translate-y-1/2 flex-col items-center"
          style={{ left: place.left(0), top: place.top(0) }}
        >
          <Icon name="house" size={18} />
        </span>
        <span class="absolute left-0 text-sm" style={{ top: `calc(${place.top(0)} + 10px)` }}>
          {t('Punto de casa')}
        </span>
        {seen && (
          <span
            class="absolute size-3.5 -translate-x-1/2 -translate-y-1/2 rotate-45 bg-flare"
            style={{ left: place.left(Math.min(200, distance)), top: place.top(Math.min(122, height)) }}
          />
        )}
      </div>
      <p class="text-paper-2 text-sm tabular-nums">
        {seen
          ? t('El dron: ~ de alto y ~ de lejos.', `${figure(height, 1)} m`, `${figure(distance)} m`)
          : t('Sin posición del dron.')}
        {values.geofence_land && (
          <span class="text-amber">
            {' '}
            {autopilot
              ? t('La línea ámbar marca el umbral de aterrizaje.')
              : t('Desciende si cruza la línea ámbar.')}
          </span>
        )}
      </p>
      <Reserve at={values.batt_land_soc} />
    </figure>
  )
}

/** The battery, and the share of it at which the aircraft lands by itself. */
function Reserve({ at }: { at: number }) {
  const { battery, source } = slice('flight').value
  const now = battery?.percent ?? null
  return (
    <div class="grid gap-1 pt-2">
      <div class="relative h-4 bg-plate-2">
        <span class="absolute inset-y-0 left-0 bg-red-deep" style={{ width: `${at}%` }} />
        <span class="absolute inset-y-0 w-0.5 bg-red" style={{ left: `${at}%` }} />
        {now != null && (
          <span class="absolute inset-y-0 w-0.75 bg-flare" style={{ left: `calc(${now}% - 3px)` }} />
        )}
      </div>
      <p class="flex justify-between gap-4 text-sm tabular-nums">
        <span class="text-red">
          {source === 'mavlink'
            ? t('Umbral de aterrizaje · ~', `${at} %`)
            : t('Aterriza solo al ~', `${at} %`)}
        </span>
        <span class="text-paper-3">
          {now == null ? t('Batería sin dato') : t('Batería ahora: ~', `${figure(now)} %`)}
        </span>
      </p>
    </div>
  )
}

function chemistries(): { value: Battery['chemistry']; label: string }[] {
  return [
    { value: 'unknown', label: t('Sin especificar') },
    { value: 'lipo', label: 'LiPo' },
    { value: 'lihv', label: 'LiHV' },
  ]
}

function charges(): { value: Battery['charge']; label: string }[] {
  return [
    { value: 'unknown', label: t('Sin anotar') },
    { value: 'full', label: t('Llena') },
    { value: 'storage', label: t('Almacenamiento') },
    { value: 'empty', label: t('Baja') },
  ]
}

function charge(pack: Battery) {
  return pack.charge === 'unknown'
    ? t('Anotar carga')
    : charges().find((item) => item.value === pack.charge)?.label
}

function PackHistory({ pack, disabled }: { pack: Battery; disabled: boolean }) {
  const [measured, setMeasured] = useState('')
  const capacity = Number(measured)
  const valid = Number.isInteger(capacity) && capacity > 0 && capacity <= pack.mah * 1.2
  return (
    <div class="mt-3 grid gap-2 border-line border-t pt-3 text-sm">
      {!!pack.runs?.length && (
        <>
          <strong>{t('Sesiones ELRS · tiempo armado')}</strong>
          <ol class="max-h-44 overflow-y-auto tabular-nums">
            {pack.runs.map((row) => (
              <li key={row.when} class="flex flex-wrap gap-x-4 border-line border-b py-2">
                <span class="text-paper-2">{moment(row.when)}</span>
                <span>{clock(row.seconds)}</span>
                <span>{figure(row.used_mah)} mAh</span>
                <span>↓ {figure(row.min_mv / 1000, 1)} V</span>
                <span>↑ {figure(row.peak_ma / 1000, 1)} A</span>
                {row.mohm != null && <span>{row.mohm} mΩ</span>}
                {row.incident && <span class="text-amber">{t('Consumo alto con gas mínimo')}</span>}
              </li>
            ))}
          </ol>
          <p class="text-paper-2">
            {t('La resistencia (mΩ) sube con el desgaste, y también con el frío. Compara vuelos parecidos.')}
          </p>
        </>
      )}
      <form
        class="flex flex-wrap items-end gap-2"
        onSubmit={(ev) => {
          ev.preventDefault()
          if (!disabled && valid) {
            ask('battery.measure', { id: pack.id, mah: capacity })
            setMeasured('')
          }
        }}
      >
        <Field
          label={t('Capacidad medida (mAh)')}
          value={measured}
          inputMode="numeric"
          onInput={(value) => setMeasured(value.replace(/\D/g, ''))}
          disabled={disabled}
          maxLength={5}
        />
        <Button type="submit" disabled={disabled || !valid}>
          {t('Guardar')}
        </Button>
      </form>
      <p class="text-paper-2">
        {t('Solo mediciones externas comparables. Los mAh de un vuelo no miden el desgaste.')}
      </p>
      <ul class="max-h-32 overflow-y-auto">
        {pack.measurements?.map((m) => (
          <li class="flex flex-wrap gap-x-3 py-1 tabular-nums" key={`${m.when}-${m.mah}`}>
            <span>{day(m.when, 'short')}</span>
            <span>{m.mah} mAh</span>
            <span>{t('~ % de la capacidad nominal', figure((100 * m.mah) / pack.mah))}</span>
          </li>
        ))}
      </ul>
    </div>
  )
}

function Batteries({ safety }: { safety: SafetyState }) {
  const [name, setName] = useState('')
  const [cells, setCells] = useState(slice('flight').value.source === 'elrs' ? '1' : '2')
  const [mah, setMah] = useState('')
  const [chemistry, setChemistry] = useState<Battery['chemistry']>('unknown')
  const [editing, setEditing] = useState<string>()
  const [doomed, setDoomed] = useState<Battery | null>(null)
  const disabled = safety.demo || safety.battery_locked
  useEffect(() => {
    if (disabled) setDoomed(null)
  }, [disabled])
  const capacity = Number(mah)
  const ready = !!name.trim() && capacity >= 100 && capacity <= 20000 && !disabled
  const add = () => {
    if (!ready) return
    ask('battery.add', { name: name.trim(), cells: Number(cells), mah: capacity, chemistry })
    setName('')
    setMah('')
  }
  return (
    <Section
      title={t('Baterías')}
      note={
        safety.batteries.length
          ? slice('flight').value.source === 'elrs'
            ? t(
                'Con ELRS y baterías 1S se suma un ciclo cada vez que gastas su capacidad, en uno o varios vuelos.',
              )
            : undefined
          : t('Apunta tus baterías para llevar la cuenta de sus ciclos y saber cuándo retirarlas.')
      }
    >
      <ul id="batteries">
        {safety.batteries.map((pack) => (
          <li
            key={pack.id}
            class="flex min-h-16 flex-wrap items-center gap-x-3 gap-y-1 border-line border-b py-2"
          >
            <div class="min-w-40 flex-1">
              <div class="truncate font-medium" title={pack.name}>
                {pack.name}
              </div>
              <div class="text-paper-2 text-sm tabular-nums">
                {pack.chemistry !== 'unknown' && (pack.chemistry === 'lihv' ? 'LiHV · ' : 'LiPo · ')}
                {`${pack.cells}S · ${pack.mah} mAh · `}
                {t('Ciclos: ~', pack.cycles)}
                {!!pack.measurements?.[0] &&
                  ' · ' +
                    t('~ % de la capacidad nominal', figure((100 * pack.measurements[0].mah) / pack.mah))}
                {pack.resistance &&
                  ` · ${t('Resistencia ≈ ~ mΩ', pack.resistance.mohm)}${
                    pack.resistance.change == null
                      ? ''
                      : ` · ${t('~ % desde los primeros vuelos', figure(pack.resistance.change, 0, true))}`
                  }`}
                {pack.min_cell != null &&
                  ` · ${t('mínimo en vuelo ~ por celda', `${figure(pack.min_cell, 2)} V`)}`}
                {' · '}
                <span class={cx(TEXT[pack.tone])}>{pack.health}</span>
              </div>
              {(pack.reminder || pack.charge === 'empty') && (
                <p class="text-amber text-sm">
                  {pack.reminder
                    ? t('Lleva al menos 48 h marcada como llena.')
                    : t('Anotaste una carga baja en reposo. Revisa la batería.')}
                </p>
              )}
            </div>
            <Button
              kind="quiet"
              aria-expanded={editing === pack.id}
              // The name replaces the visible text, so it has to start with it.
              label={`${charge(pack)} · ${t('Carga en reposo de ~', pack.name)}`}
              onClick={() => setEditing(editing === pack.id ? undefined : pack.id)}
            >
              {charge(pack)}
            </Button>
            {pack.active ? (
              <span class="flex items-center gap-2 px-2 text-mint text-sm">
                <Icon name="check" size={18} />
                {t('En uso')}
              </span>
            ) : (
              <Button disabled={disabled} onClick={() => ask('battery.use', { id: pack.id })}>
                {t('Usar')}
              </Button>
            )}
            <Button kind="quiet" disabled={disabled} onClick={() => ask('battery.cycle', { id: pack.id })}>
              {t('Sumar un ciclo')}
            </Button>
            <Button
              kind="quiet"
              icon="trash-2"
              label={t('Quitar la batería ~', pack.name)}
              disabled={disabled}
              onClick={() => setDoomed(pack)}
            />
            {editing === pack.id && (
              <div class="w-full pb-2">
                <div class="flex flex-wrap gap-2 py-2">
                  <Select
                    label={t('Tipo de batería')}
                    value={pack.chemistry}
                    disabled={disabled}
                    options={chemistries()}
                    onChange={(chemistry) => ask('battery.chemistry', { id: pack.id, chemistry })}
                  />
                  <Select
                    label={t('Carga en reposo')}
                    value={pack.charge}
                    disabled={disabled}
                    options={charges()}
                    onChange={(charge) => ask('battery.charge', { id: pack.id, charge })}
                  />
                </div>
                <p class="text-paper-2 text-sm">
                  {t('Anotación manual. Se borra al volar con ELRS o al sumar un ciclo.')}
                </p>
                {pack.cells === 1 && (
                  <p class="pt-1 text-paper-2 text-sm">
                    {t(
                      'Selecciona tu batería y marca Llena solo si lo está. El tiempo estimado deja un 20 % de reserva.',
                    )}
                  </p>
                )}
                <PackHistory pack={pack} disabled={disabled} />
                {pack.chemistry === 'lihv' && pack.cells === 1 && pack.mah === 680 && (
                  <p class="pt-1 text-paper-2 text-sm">
                    {t('LAVA II 1S · Llena ~ V · Almacenamiento ~ V', figure(4.35, 2), figure(3.85, 2))}
                    {' · '}
                    {t('Baja si anotas menos de ~ V en reposo', figure(3.5, 2))}
                  </p>
                )}
              </div>
            )}
          </li>
        ))}
      </ul>
      <form
        class="flex flex-wrap items-end gap-2 pt-4"
        onSubmit={(event) => {
          event.preventDefault()
          add()
        }}
      >
        <Field
          class="min-w-40 flex-1"
          label={t('Nombre de la batería')}
          placeholder="Neo 1"
          value={name}
          maxLength={40}
          disabled={disabled}
          onInput={setName}
        />
        <Select
          label={t('Tipo de batería')}
          value={chemistry}
          disabled={disabled}
          options={chemistries()}
          onChange={setChemistry}
        />
        <Select
          label={t('Celdas')}
          value={cells}
          disabled={disabled}
          options={['1', '2', '3', '4', '5', '6'].map((value) => ({ value, label: `${value}S` }))}
          onChange={setCells}
        />
        <Field
          class="w-32"
          label={t('Capacidad (mAh)')}
          placeholder="1435"
          value={mah}
          inputMode="numeric"
          maxLength={5}
          disabled={disabled}
          onInput={(value) => setMah(value.replace(/\D/g, ''))}
        />
        <Button icon="plus" disabled={!ready} onClick={add}>
          {t('Añadir')}
        </Button>
      </form>
      {!disabled && (
        <Button
          kind="quiet"
          class="mt-1"
          onClick={() => {
            setCells('1')
            setMah('680')
            setChemistry('lihv')
            const used = new Set(safety.batteries.map((pack) => pack.name.trim().toUpperCase()))
            let number = 1
            while (used.has(`LAVA ${number}`)) number++
            setName(`LAVA ${number}`)
          }}
        >
          {t('Rellenar con LAVA II 1S · 680 mAh')}
        </Button>
      )}
      {safety.demo && (
        <p class="pt-2 text-paper-3 text-sm">{t('En el simulador no se cambian las baterías.')}</p>
      )}
      {safety.battery_locked && (
        <p class="pt-2 text-amber text-sm">{t('Desarma antes de cambiar la batería')}</p>
      )}
      {doomed && !disabled && (
        <Sure
          title={t('¿Quitar la batería ~?', doomed.name)}
          yes={t('Quitar la batería')}
          onClose={() => setDoomed(null)}
          onYes={() => ask('battery.remove', { id: doomed.id })}
        >
          <p>{t('Se borran sus ciclos y su historial. No se puede deshacer.')}</p>
        </Sure>
      )}
    </Section>
  )
}

export default function Safety() {
  const safety = useSlice('safety')
  const settings = useSlice('settings')
  if (!safety || !settings) return null
  const metres = (value: number) => `${figure(value)} m`
  const { source } = slice('flight').value
  // Cometa brings no ELRS drone down by itself, and an autopilot judges its own GPS.
  const limits = source !== 'elrs'
  const autopilot = source === 'mavlink'
  return (
    <Split moment={limits && <Elevation values={settings.values} />}>
      {limits ? (
        <>
          <Section
            title={t('GPS para despegar')}
            note={
              autopilot
                ? t('Con MAVLink se piden 6 satélites como mucho. Lo demás lo comprueba el autopiloto.')
                : undefined
            }
          >
            <Amount of="gps_takeoff_min" title={t('Satélites necesarios')} format={(n) => figure(n)} />
            {!autopilot && (
              <Amount
                of="gps_stable_s"
                title={t('GPS estable antes de despegar')}
                format={(s) => `${figure(s)} s`}
              />
            )}
            {autopilot ? null : safety.no_gps ? (
              <div class="pt-3">
                <Note
                  tone="warn"
                  title={t('Vuelo sin GPS permitido')}
                  action={
                    <Button onClick={() => ask('safety.require_gps')}>{t('Volver a exigir GPS')}</Button>
                  }
                >
                  {t(
                    'Sin GPS no hay vuelta a casa ni límite de distancia. Dura como mucho hasta cerrar Cometa.',
                  )}
                </Note>
              </div>
            ) : (
              <Row
                id="no_gps"
                title={t('Volar sin GPS')}
                detail={t('Solo se permite al confirmar un despegue, y no se guarda nunca.')}
              >
                <span class="text-paper-2 text-sm">{t('No permitido')}</span>
              </Row>
            )}
          </Section>
          <Section
            title={t('Geocerca')}
            note={t('Al salirte, Cometa avisa en la cabina. La distancia necesita GPS y el punto de casa.')}
          >
            <Amount of="geofence_alt_m" title={t('Altura máxima')} format={metres} />
            <Amount of="geofence_dist_m" title={t('Distancia máxima')} format={metres} />
            <Toggle
              of="geofence_land"
              title={t('Bajar si se sale')}
              detail={t('Solo si pasa un 20 % del límite.')}
            />
          </Section>
          <Section
            title={t('Batería')}
            note={
              autopilot
                ? t(
                    'Con el seguro puesto, Cometa solo avisa. Si ArduCopter ya vuelve a casa, ni la batería ni la geocerca de Cometa interrumpen el retorno.',
                  )
                : undefined
            }
          >
            <Amount of="batt_land_soc" title={t('Aterrizar al llegar a')} format={(n) => `${figure(n)} %`} />
          </Section>
        </>
      ) : (
        <>
          <Note tone="warn" title={t('Con ELRS no hay límites automáticos')}>
            {t(
              'No actúan la geocerca, el aterrizaje por batería ni la espera del GPS. Vigila tú la batería y configura el failsafe en el dron.',
            )}
          </Note>
          <Section title={t('Batería')}>
            <Amount
              of="batt_land_soc"
              title={t('Reserva de batería')}
              detail={t('Cometa avisa desde 15 puntos antes, y con urgencia a 5. No aterriza solo.')}
              format={(n) => `${figure(n)} %`}
            />
          </Section>
        </>
      )}
      <Section title={t('Sonidos')}>
        <Toggle
          of="alert_sound"
          title={t('Sonidos de vuelo y avisos')}
          detail={
            limits
              ? t('Despegue, aterrizaje, geocerca, batería baja y pérdida de enlace.')
              : t('Batería baja y pérdida de enlace.')
          }
        />
        <Amount of="sound_volume" title={t('Volumen')} format={(v) => `${figure(v * 100)} %`} />
        <Row title={t('Probar cómo suena')}>
          <Button icon="volume-2" disabled={!settings.values.alert_sound} onClick={() => ask('safety.sound')}>
            {t('Probar sonido')}
          </Button>
        </Row>
      </Section>
      <Batteries safety={safety} />
      {safety.demo && (
        <div class="pt-6">
          <Note title={t('Estás en el simulador')}>{t('Lo que cambies aquí dura hasta que salgas.')}</Note>
        </div>
      )}
    </Split>
  )
}
