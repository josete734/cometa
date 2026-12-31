import type { Bench, Check, Evidence, StickTest } from '../bench/types'
import { setSlice } from '../bridge/client'
import type { Slices, Tone } from '../bridge/types'
import type { Step } from '../connect/types'
import { act, has } from './words'

/**
 * `?mock=live&family=usb&page=connect` opens the bench. Words: axes, axesdone,
 * moved, tilted, nolink, alerts, failsafe, passed, failed, unsure, download,
 * saved, broken, waiting, reading, armed, fine, old, long, noflash, checking;
 * pad and nopad for the dry run of the pad.
 * Level check: nolink to offer calibration, pending, verified, review, unknown.
 */

const check = (id: string, title: string, value: string, why: string, tone: Tone, action = ''): Check => ({
  id,
  title,
  value,
  why,
  action,
  tone,
  flags: [],
})

const reading = has('reading')
const armed = has('armed')
const stalled = has('noarmstate')
const refusal = armed ? 'El dron está armado.' : stalled ? 'La placa no ha dicho si está armada.' : undefined

const review: Check[] = [
  check(
    'B09',
    'Acelerómetro calibrado',
    '',
    'El acelerómetro no está calibrado.',
    'danger',
    'Calíbralo en el Configurator de Betaflight, sobre una superficie plana.',
  ),
  armed
    ? check(
        'B08',
        'Banderas de armado',
        '',
        'El dron está armado.',
        'danger',
        'Quita la batería ya, sin acercar las manos a las hélices.',
      )
    : {
        ...check(
          'B08',
          'Banderas de armado',
          '',
          'Hay banderas que conviene revisar: mira la explicación de cada una.',
          'warn',
        ),
        flags: [
          {
            name: 'CLI',
            why: 'Hay un CLI abierto (lo dejó el Configurator u otro programa). Desenchufa el USB y vuelve a enchufarlo.',
            tone: 'warn',
          },
          {
            name: 'RXLOSS',
            why: 'No llega señal del receptor. Es normal sin emisora encendida y enlazada.',
            tone: 'ok',
          },
        ],
      },
]

const good = [
  'Conexión',
  'Firmware',
  'Placa',
  'Sensores',
  'Ciclo y carga',
  'Temperatura',
  'Acelerómetro (1 G)',
  'Giroscopio en reposo',
  'Nivel',
  'Caja negra',
  'Modos',
  'Receptor y puertos',
  'Failsafe',
].map((title, i) => check(`G${i}`, title, i % 2 ? 'BTFL · API 1.46' : '1,002 G', 'Mide 1 G en reposo.', 'ok'))

const skipped = [
  check('B13', 'Prueba de ejes', '', 'Sin hacer: la prueba está en la pestaña Ejes.', 'idle'),
  check('B14', 'Canales del receptor', '', 'Sin emisora · no aplica', 'idle'),
]

const MOVES = [
  'Inclinar a la derecha',
  'Inclinar a la izquierda',
  'Subir el morro',
  'Bajar el morro',
  'Girar a la derecha',
  'Girar a la izquierda',
]
const axesDone = has('axesdone') || has('axespass')
const home = has('headinghome')
const center = has('centering') || home
const axesRun = has('axes') || center || has('holding')
const current = home ? 5 : 2
const outcome: Step[] = MOVES.map((label, i) =>
  axesDone
    ? i === 2 && !has('axespass')
      ? { label, detail: 'Se mueve otro eje · Alabeo -24°', state: 'failed' }
      : { label, detail: 'Responde bien', state: 'done' }
    : axesRun && i < current
      ? { label, detail: 'Responde bien', state: 'done' }
      : { label, detail: '', state: axesRun && i === current && !center ? 'now' : 'todo' },
)

type Failsafe = Bench['failsafe']
const phase =
  (['failsafe', 'passed', 'failed', 'unsure'] as const).find((word) => has(word)) ?? ('idle' as const)
const failsafeState: Failsafe['state'] = phase === 'failsafe' ? 'running' : phase
const ended = ['passed', 'failed', 'unsure'].includes(failsafeState)
const WORDS: Record<Failsafe['state'], [title: string, detail: string, tone: Tone]> = {
  idle: [
    'Qué hace si pierde la emisora',
    'Quita las hélices. Apagarás y encenderás la emisora mientras Cometa mira.',
    'idle',
  ],
  running: ['Apaga la emisora', 'Hay enlace. Ahora apaga la emisora y espera.', 'warn'],
  passed: [
    'Superada en la mesa',
    'Sin emisora, la placa lo nota y baja el gas sola. Al volver la señal, recupera el enlace. Lo que harían los motores en vuelo no se ha probado.',
    'ok',
  ],
  failed: [
    'El failsafe ha fallado',
    'La señal ha caído a cero y el receptor sigue mandando canales: la placa no se entera. Configúralo para que no mande nada al perder la señal.',
    'danger',
  ],
  unsure: [
    'Sin concluir',
    'La placa nota la pérdida y recupera el enlace, pero no se ha visto bajar el gas: ya estaba abajo o se movía. Mira en la pestaña Failsafe del Configurator que el gas no esté en «Hold».',
    'warn',
  ],
}
const [failsafeTitle, failsafeDetail, failsafeTone] = WORDS[failsafeState]
const failsafeSteps: Step[] = (
  [
    ['Comprobar el enlace', 'Con la emisora encendida'],
    ['Apagar la emisora', 'La placa tiene que notar que no está'],
    ['El gas baja solo', 'Lo hace la placa, sin tocar la palanca'],
    ['Encender la emisora', 'El enlace tiene que volver'],
  ] as const
).map(([label, detail], i) => ({
  label,
  detail,
  state: failsafeState === 'idle' ? 'todo' : ((['done', 'now'] as const)[i] ?? 'todo'),
}))
const evidence: Evidence[] = [
  { label: 'Placa desarmada', detail: 'En 214 lecturas', state: 'seen' },
  { label: 'Enlace con la emisora', detail: '', state: 'seen' },
  { label: 'Aviso de señal perdida', detail: '', state: failsafeState === 'failed' ? 'wrong' : 'seen' },
  {
    label: 'El gas baja solo',
    detail:
      failsafeState === 'failed' ? '' : failsafeState === 'unsure' ? 'De 885 a 885 µs' : 'De 988 a 885 µs',
    state: failsafeState === 'passed' ? 'seen' : 'missing',
  },
  { label: 'Enlace recuperado', detail: '', state: failsafeState === 'failed' ? 'missing' : 'seen' },
  { label: 'Motores en vuelo', detail: 'Desde la mesa no se puede ver', state: 'missing' },
]

const lost = has('nolink') || has('pending') || has('verified') || has('review') || has('unknown')
const alerts = has('alerts')
const tilted = has('tilted')
const download = has('download')
const saved = has('saved')
const broken = has('broken')
const waiting = has('waiting')
const long = has('long')

const flat = has('fine') || has('verified')
const angles = flat ? { roll: 0.1, pitch: -0.2 } : { roll: -1.2, pitch: 3.4 }
const pending: Bench['level'] = {
  state: 'pending',
  detail: 'Comprobando el nivel tras calibrar. No muevas el dron.',
  ticket: null,
  roll: null,
  pitch: null,
}

function level(): Bench['level'] {
  if (reading || waiting) return { ...pending, state: 'checking', detail: 'Midiendo el nivel…' }
  if (armed || has('old') || has('moved') || axesRun || phase === 'failsafe' || download)
    return { ...pending, state: 'blocked', detail: 'Ahora no se puede medir el nivel.' }
  if (has('pending')) return pending
  if (has('unknown')) return { ...pending, state: 'unknown', detail: 'No se pudo verificar el resultado.' }
  if (has('review')) return { ...angles, state: 'review', detail: 'Revisa la inclinación.', ticket: null }
  if (flat)
    return {
      ...angles,
      state: has('verified') ? 'verified' : 'level',
      detail: 'Nivel correcto.',
      ticket: null,
    }
  if (!lost) return { ...angles, state: 'blocked', detail: 'Apaga la emisora.', ticket: null }
  return { ...angles, state: 'ready', detail: 'Comprueba que el dron esté nivelado.', ticket: 'mock' }
}

const bench: Bench = {
  board: long ? 'BETAFPVG473_CON_UN_NOMBRE_LARGUISIMO_QUE_NO_CABE' : 'BETAFPVG473',
  firmware: waiting || reading ? null : 'Betaflight 4.5.3',
  waiting: waiting ? 'Desenchufado: esperando a que vuelva (3 de 8 s)' : null,
  statusStalled: stalled,
  attitude:
    waiting || reading
      ? null
      : has('moved') || tilted
        ? { roll: 24, pitch: -9, yaw: 214, turn: 30 }
        : axesRun
          ? {
              roll: center && !home ? -19 : 0,
              pitch: center ? 0 : has('holding') ? 24 : 8,
              yaw: home ? 116 : 87,
              turn: home ? 29 : 0,
            }
          : { ...angles, yaw: 87, turn: 0 },
  level: level(),
  verdict: reading ? 'Leyendo la placa' : flat ? 'Lo comprobado, bien' : `${review.length} cosas por revisar`,
  tone: reading ? 'idle' : flat ? 'ok' : 'danger',
  review: reading || flat || waiting ? [] : review,
  good: reading || waiting ? [] : good,
  skipped: reading || waiting ? [] : skipped,
  power: {
    cells: reading ? null : armed ? 1 : 0,
    volts: reading ? null : armed ? 4.12 : 0.69,
    amps: armed ? 0.12 : null,
    age: has('old') ? 7 : null,
    load: reading ? null : 35,
    celsius: reading ? null : 48,
  },
  axes: {
    interrupted: stalled,
    state: axesDone ? 'done' : axesRun ? 'running' : 'idle',
    move: home ? 'yawLeft' : axesRun ? 'pitchUp' : null,
    prompt: home
      ? 'Gira el dron en sentido antihorario (unos 30°).'
      : axesRun
        ? 'Levanta el morro (unos 25°).'
        : null,
    stage: center ? 'center' : has('holding') ? 'hold' : 'move',
    index: axesRun ? current : 0,
    degrees: home ? 29 : center ? 19 : has('holding') ? 24 : 8,
    homeTurn: home ? -29 : 0,
    seconds: center ? 12 : 9,
    peaks: [26, 24, has('axesdone') ? 0 : 25, 22, 29, 30],
    target: home ? 20 : 18,
    progress: center ? 0 : axesRun ? 0.45 : null,
    passed: has('axespass') ? 6 : axesDone ? 5 : axesRun ? current : 0,
    steps: outcome,
    start: act(
      axesDone ? 'Repetir la prueba' : 'Empezar la prueba',
      !reading && !download && !tilted && !refusal,
      refusal ?? (tilted ? 'Pon la placa plana para empezar.' : undefined),
    ),
  },
  rc: {
    channels: reading
      ? []
      : [
          'Alabeo',
          'Cabeceo',
          'Guiñada',
          'Gas',
          'AUX1',
          'AUX2',
          'AUX3',
          'AUX4',
          'AUX5',
          'AUX6',
          'AUX7',
          'AUX8',
        ].map((name, i) => ({
          name,
          does: ['ARM', 'ANGLE, HORIZON', 'FLIP OVER AFTER CRASH', 'BEEPER'][i - 4] ?? '',
          us: lost ? (i === 3 ? 885 : 1500) : ([1720, 1350, 1500, 988, 2000, 1500, 1000, 1000][i] ?? 1500),
          min: lost ? null : ([988, 1012, 1190, 988, 1000, 1000, 1000, 1000][i] ?? 1500),
          max: lost ? null : ([2012, 2012, 1840, 988, 2000, 2000, 1000, 1000][i] ?? 1500),
        })),
    lost: stalled ? null : lost,
    mode: 2,
    sticks:
      reading || lost
        ? []
        : [
            { label: 'Alabeo', detail: `De 988 a 2012 µs · reposo ${alerts ? 1532 : 1500}, temblor 1` },
            { label: 'Cabeceo', detail: 'De 1012 a 2012 µs · reposo 1501, temblor 2' },
            { label: 'Guiñada', detail: 'De 1190 a 1840 µs · sin ver en reposo' },
            { label: 'Gas', detail: 'De 988 a 988 µs · reposo 988, temblor 0' },
          ],
    alerts: alerts
      ? [
          'Alabeo: suelta da 1532 µs y el centro es 1500. Revisa el trim o calibra la palanca en la emisora.',
          'Cortes del enlace que han vuelto solos: 3. Acerca la emisora y revisa las antenas.',
        ]
      : [],
    quality: reading || lost ? null : '412 lecturas con enlace, 3 sin respuesta',
  },
  failsafe: {
    state: failsafeState,
    title: failsafeTitle,
    detail: failsafeDetail,
    tone: failsafeTone,
    steps: ended ? [] : failsafeSteps,
    evidence: ended ? evidence : [],
    start: act(ended ? 'Repetir la prueba' : 'Empezar la prueba', !reading && !download && !refusal, refusal),
  },
  blackbox: {
    supported: reading ? null : !has('noflash'),
    used: reading ? null : 1_269_760,
    total: reading ? null : 16_777_216,
    state: download ? 'downloading' : saved ? 'done' : broken ? 'failed' : 'idle',
    done: download ? 520_000 : 0,
    size: download ? 1_269_760 : 0,
    message: broken ? 'La descarga se ha quedado a medias. Repítela.' : '',
    file: saved ? 'blackbox-20261222-101500.bbl' : null,
    sha: saved ? '3f2a9c41d07b5e18' : null,
    logs: saved
      ? [
          { index: 1, bytes: 812_000, date: '2026-12-20T10:12:00', volts: 4.2 },
          { index: 2, bytes: 457_760, date: null, volts: null },
        ]
      : [],
    start: act(
      'Descargar la caja negra',
      !refusal,
      armed ? 'No se descarga la caja negra con el dron armado.' : refusal,
    ),
  },
  update: has('checking')
    ? { note: 'Preguntando en GitHub…', tone: 'info', busy: true }
    : {
        note: 'Sin comprobar en internet: se compara con las versiones que trae Cometa.',
        tone: 'idle',
        busy: false,
      },
  report: act('Guardar el informe', !reading && !waiting),
  reads: '1520 lecturas pedidas, 0 rechazadas',
}

const sticks: StickTest = has('nopad')
  ? { pad: null }
  : {
      pad: {
        left: [0, 0.2],
        right: [0.5, -0.3],
        axes: [
          { name: 'Alabeo', plain: 28, angle: 41 },
          { name: 'Cabeceo', plain: -16, angle: -22 },
          { name: 'Guiñada', plain: 0, angle: 0 },
        ],
        lb: true,
        rb: false,
      },
    }

/** What this page would receive from the core. */
export const slices = { bench, sticks } satisfies Partial<Slices>

/** What a click would change in it. */
export function answer(name: string, args: Record<string, unknown>): unknown {
  if (name === 'bench.calibrate' && bench.level.ticket && args.ticket === bench.level.ticket)
    setSlice('bench', { ...bench, level: pending })
  return undefined
}
