import { useState } from 'preact/hooks'
import { ask, useSlice } from '../bridge/client'
import { Challenges } from '../cockpit/Challenges'
import { FlightOptions, SkyChoices, siteName } from '../cockpit/FlightOptions'
import { recordedLean } from '../cockpit/hover'
import DRONES from '../connect/drones.json'
import { Button, Choices, Segmented, Slider, Switch } from '../kit/controls'
import { Row, Section } from '../kit/layout'
import { cx, figure } from '../lib/format'
import { t } from '../lib/t'
import { practiceSky } from '../world/math'
import { Split } from './parts'
import type { SimSetup } from './types'

function Craft({ sim }: { sim: SimSetup }) {
  const { vb, g } = DRONES[sim.craft === 'neo' || !sim.craft ? 'neo' : 'whoop']
  return (
    <figure class="grid gap-4">
      <div class="flex justify-center py-2">
        <svg
          class="size-64 compact:size-40 min-[1500px]:size-100"
          viewBox={vb}
          fill="none"
          stroke="currentColor"
          stroke-width="1.6"
          aria-hidden="true"
          // biome-ignore lint/security/noDangerouslySetInnerHtml: our own drawings
          dangerouslySetInnerHTML={{ __html: g }}
        />
      </div>
      <Choices
        class="grid grid-cols-2 gap-1"
        label={t('Dron del simulador')}
        value={sim.craft ?? 'neo'}
        options={sim.crafts.map((craft) => craft.id)}
        onChange={(craft) => ask('sim.set', { craft })}
        each={(_, here) =>
          cx(
            'cut cut-8 flex min-h-11 items-center justify-center px-3 py-2 text-center font-medium transition-colors',
            here
              ? 'bg-plate-3 shadow-[inset_0_-2px_var(--color-paper)]'
              : 'bg-plate text-paper-2 hover:text-paper',
          )
        }
      >
        {(id) => sim.crafts.find((craft) => craft.id === id)?.name}
      </Choices>
      <p class="min-h-11 text-center text-paper-2">{sim.detail}</p>
      <div class="flex flex-col items-center gap-2">
        {sim.running ? (
          <Button kind="primary" icon="play" onClick={() => ask('page', { to: '' })}>
            {t('Ir a la cabina')}
          </Button>
        ) : (
          <Button kind="primary" icon="play" disabled={!sim.start.can} onClick={() => ask('sim.start')}>
            {sim.start.label}
          </Button>
        )}
        <Challenges disabled={!sim.running && !sim.start.can} />
        {sim.start.why && <p class="text-paper-3 text-sm">{sim.start.why}</p>}
      </div>
    </figure>
  )
}

export default function Simulator() {
  const [landed, setLanded] = useState(false)
  const seed = recordedLean.value
  const [roll, setRoll] = useState(0)
  const [pitch, setPitch] = useState(0)
  function preset(angle: number) {
    setRoll(angle)
    setPitch(0)
  }
  const sim = useSlice('sim_setup')
  if (!sim) return null
  const off = !sim.running
  const pack = sim.meteor?.pack
  const qualities = [
    { value: '50', label: t('Baja') },
    { value: '75', label: t('Media') },
    { value: '100', label: t('Alta') },
    { value: '200', label: '4K' },
  ]
  return (
    <Split moment={<Craft sim={sim} />}>
      <p class="max-w-prose pt-4 text-paper-2">
        {t('Vuela sin dron, con el mando o el teclado. Lo que cambies aquí no toca tus ajustes reales.')}
      </p>
      {off && (
        <p class="pt-2 text-paper-3 text-sm">
          {t('La cámara, el vídeo y la calidad se cambian con el simulador abierto.')}
        </p>
      )}
      <FlightOptions />
      {pack && (
        <Section title={t('Batería del simulador')}>
          <Row
            id="pack"
            title={t('Carga inicial')}
            detail={t('Se aplica al reiniciar el vuelo libre en exteriores.')}
            wide
          >
            <Slider
              label={t('Carga inicial')}
              value={pack.charge}
              min={50}
              max={100}
              step={5}
              format={(charge) => `${figure(charge)} %`}
              onChange={(to) => ask('sim.pack', { to })}
            />
          </Row>
          <div class="grid gap-3 pt-4">
            <div class="grid grid-cols-2 gap-3" aria-live="polite">
              {[
                [t('Gas en estacionario'), `${figure(pack.hover, 1)} %`],
                [t('Tensión en estacionario'), `${figure(pack.volts, 2)} V`],
              ].map(([label, value]) => (
                <div
                  key={label}
                  class="grid content-between gap-1 border-line border-l-2 pl-3 first:border-ice"
                >
                  <span class="text-paper-2 text-sm">{label}</span>
                  <span class="display text-d2 tabular-nums">{value}</span>
                </div>
              ))}
            </div>
            <p class="max-w-prose text-paper-2 text-sm">
              {t('Estimación inicial con el dron nivelado y sin viento. La altura sigue en tus manos.')}
            </p>
            <div class="flex flex-wrap gap-2">
              <Button icon="plane-takeoff" onClick={() => ask('sim.packStart', { landed: true })}>
                {t('Empezar en tierra')}
              </Button>
              <Button icon="rotate-ccw" onClick={() => ask('sim.packStart', { landed: false })}>
                {t('Empezar de nuevo en el aire')}
              </Button>
            </div>
            <div class="grid gap-2 border-line border-t pt-4">
              <h3 class="font-semibold">{t('Control de deriva')}</h3>
              <p class="max-w-prose text-paper-2 text-sm">
                {t(
                  'Mantén el punto dentro del círculo durante 5 s, a 3 m de altura. Margen lateral de 50 cm y vertical de 25 cm.',
                )}
              </p>
              <p class="max-w-prose text-paper-2 text-sm">
                {t(
                  'Elige un lado para simular una inclinación de 0,8° o Centro para practicar sin ese sesgo.',
                )}
              </p>
              {seed && (
                <div class="grid gap-2 bg-plate-2 p-3 text-sm">
                  <strong>
                    {t('Caja negra')}
                    {seed.ordinal && (
                      <>
                        {' '}
                        · {t('Vuelo')} {seed.ordinal}
                      </>
                    )}
                  </strong>
                  <span class="tabular-nums">
                    {t('Alabeo')} {figure(seed.roll / 10, 1, true)}° · {t('Cabeceo')}{' '}
                    {figure(seed.pitch / 10, 1, true)}°
                  </span>
                  <div class="flex flex-wrap gap-2">
                    <Button
                      data-hover-load
                      pressed={landed && roll === seed.roll && pitch === seed.pitch}
                      onClick={() => {
                        setRoll(seed.roll)
                        setPitch(seed.pitch)
                        setLanded(true)
                      }}
                    >
                      {t('Usar en tierra')}
                    </Button>
                    <Button
                      kind="quiet"
                      onClick={() => {
                        recordedLean.value = null
                      }}
                    >
                      {t('Quitar')}
                    </Button>
                  </div>
                </div>
              )}
              <div class="flex items-center justify-between gap-2">
                <span>{t('Empezar en tierra')}</span>
                <Switch label={t('Empezar en tierra')} on={landed} onChange={setLanded} />
              </div>
              <div class="grid grid-cols-3 gap-2">
                <Button onClick={() => preset(-8)}>{t('Izquierda')}</Button>
                <Button onClick={() => preset(0)}>{t('Centro')}</Button>
                <Button onClick={() => preset(8)}>{t('Derecha')}</Button>
              </div>
              <div class="grid grid-cols-[auto_1fr] items-center gap-x-4 gap-y-2 text-sm">
                <span>{t('Alabeo')}</span>
                <Slider
                  label={t('Alabeo')}
                  value={roll}
                  min={-20}
                  max={20}
                  format={(v) => `${figure(v / 10, 1, true)}°`}
                  onChange={setRoll}
                />
                <span>{t('Cabeceo')}</span>
                <Slider
                  label={t('Cabeceo')}
                  value={pitch}
                  min={-20}
                  max={20}
                  format={(v) => `${figure(v / 10, 1, true)}°`}
                  onChange={setPitch}
                />
              </div>
              <Button
                kind="primary"
                icon="play"
                data-hover-start
                onClick={() => ask('sim.hoverStart', { landed, roll, pitch })}
              >
                {t('Empezar')}
              </Button>
            </div>
          </div>
        </Section>
      )}
      {sim.meteor && (
        <Section title={t('Aire y respuesta')}>
          {!sim.workshop && !sim.attempt && (
            <Row
              id="soft"
              title={t('Gas suave')}
              detail={t(
                'Sube y baja el gas por igual. A fondo cambia 20 puntos por segundo. Al soltar, el gas queda fijo. La altura es manual.',
              )}
            >
              <Switch
                label={t('Gas suave')}
                on={sim.meteor.soft}
                onChange={(on) => ask('sim.soft', { on })}
              />
            </Row>
          )}
          <Row
            id="angle"
            title={t('Respuesta progresiva en ANGLE')}
            detail={t('Suave en el centro y completa al final.')}
          >
            <Switch
              label={t('Respuesta progresiva en ANGLE')}
              on={sim.meteor.angle}
              onChange={(on) => ask('sim.angle', { on })}
            />
          </Row>
        </Section>
      )}
      <Section title={t('Cámara y escena')}>
        {sim.camera && (
          <>
            <Row id="tilt" title={t('Inclinación de la cámara')} wide>
              <Slider
                label={t('Inclinación de la cámara')}
                value={sim.camera.tilt}
                min={0}
                max={50}
                step={5}
                format={(deg) => `${figure(deg)}°`}
                onChange={(to) => ask('sim.tilt', { to })}
              />
            </Row>
            <Row id="fov" title={t('Campo de visión')} wide>
              <Slider
                label={t('Campo de visión')}
                value={sim.camera.fov}
                min={95}
                max={130}
                step={5}
                format={(deg) => `${figure(deg)}°`}
                onChange={(to) => ask('sim.fov', { to })}
              />
            </Row>
          </>
        )}
        {sim.site && sim.site !== 'woods' && !sim.workshop && !sim.external && (
          <Row
            id="sky"
            title={t('Visibilidad')}
            detail={t('Cambia la luz y la distancia visible en la cámara 3D. El viento se ajusta aparte.')}
            wide
          >
            <SkyChoices
              value={practiceSky.value}
              onChange={(to) => {
                practiceSky.value = to
              }}
            />
          </Row>
        )}
        <Row
          id="quality"
          title={t('Calidad del escenario')}
          wide
          detail={
            sim.quality === 200
              ? t(
                  'Hasta 3840 × 2160 según la pantalla y el rendimiento. La grabación mantiene su resolución.',
                )
              : undefined
          }
        >
          <Segmented
            class="text-sm *:px-2 tight:*:px-1.5"
            label={t('Calidad del escenario')}
            value={String(sim.quality)}
            options={qualities.map((q) => ({ ...q, disabled: off }))}
            onChange={(to) => ask('sim.quality', { to: Number(to) })}
          />
        </Row>
        <Row
          id="scene"
          title={t('Vídeo de fondo')}
          detail={
            sim.video ??
            (sim.external
              ? t('Vídeo propio')
              : siteName(sim.workshop ? (sim.interior ?? 'room') : (sim.site ?? 'woods')))
          }
        >
          {sim.external && (
            <Button kind="quiet" icon="rotate-ccw" onClick={() => ask('sim.original')}>
              {sim.workshop
                ? sim.interior && sim.interior !== 'room'
                  ? t('Volver a la H')
                  : t('Volver al taller')
                : t('Volver al claro')}
            </Button>
          )}
          <Button icon="film" disabled={off} onClick={() => ask('sim.video')}>
            {t('Elegir vídeo')}
          </Button>
        </Row>
        {sim.guide != null && (
          <Row id="guide" title={t('Guía de escenas')} detail={t('Anotaciones de ejemplo sobre el claro.')}>
            <Switch label={t('Guía de escenas')} on={sim.guide} onChange={(on) => ask('sim.guide', { on })} />
          </Row>
        )}
      </Section>
    </Split>
  )
}
