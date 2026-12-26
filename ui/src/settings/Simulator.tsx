import { ask, useSlice } from '../bridge/client'
import { Challenges } from '../cockpit/Challenges'
import { FlightOptions } from '../cockpit/FlightOptions'
import DRONES from '../connect/drones.json'
import { Button, Choices, Segmented, Slider, Switch } from '../kit/controls'
import { Row, Section } from '../kit/layout'
import { cx, figure } from '../lib/format'
import { t } from '../lib/t'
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
  const sim = useSlice('sim_setup')
  if (!sim) return null
  const off = !sim.running
  const qualities = [
    { value: '50', label: t('Baja') },
    { value: '75', label: t('Media') },
    { value: '100', label: t('Alta') },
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
      {sim.meteor && (
        <Section title={t('Aire y respuesta')}>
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
        <Row id="quality" title={t('Calidad del escenario')}>
          <Segmented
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
            (sim.external ? t('Vídeo propio') : sim.workshop ? t('Taller') : t('El claro del bosque'))
          }
        >
          {sim.external && (
            <Button kind="quiet" icon="rotate-ccw" onClick={() => ask('sim.original')}>
              {sim.workshop ? t('Volver al taller') : t('Volver al claro')}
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
