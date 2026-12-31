import { feed, setSlice, setStandIn } from '../bridge/client'
import type { Challenge, ChallengeRoute, Page, SettingsPage, Slices } from '../bridge/types'
import { HEADER, INSET, MAIN, REPLAY } from '../bridge/video'
import type { Family } from '../connect/types'
import { type Lang, setLanguage, t } from '../lib/t'
import * as bench from './bench'
import { connect, failedLink, family } from './connect'
import * as flights from './flights'
import { lab } from './lab'
import * as links from './links'
import * as maps from './maps'
import * as pilot from './pilot'
import * as plan from './plan'
import * as settings from './settings'
import * as vision from './vision'
import { act, has, query } from './words'
import { workshopMock } from './workshop'
import * as world from './world'

/**
 * Screens without a core, for design and screenshots: `?mock=flying`, or several
 * words: `?mock=ground,confirm&page=connect&lang=de`. Each page adds its own
 * pretend data in ./<page>.ts.
 */

function heights(): number[] {
  const out: number[] = []
  let h = 0
  for (let i = 0; i < 240; i++) {
    const x = i / 240
    const goal =
      x < 0.04 ? 0 : x < 0.16 ? 12 : x < 0.3 ? 26 : x < 0.42 ? 31 : x < 0.55 ? 17 : x < 0.72 ? 28 : 20.6
    h += (goal - h) * 0.075
    out.push(h + (h > 2 ? 0.5 * Math.sin(i * 0.7) + 0.4 * Math.sin(i * 0.23) : 0))
  }
  return out
}

const ground = has('ground')
const off = has('off')
const lost = has('lost')
const whoop = has('whoop') || has('elrs')
const mav = has('mav')
/** These links bring no picture of their own: it comes through HDMI, if at all. */
const pilotOnly = whoop || mav
const grabbing = has('capture') || (whoop && !has('novideo'))
const blind = pilotOnly && !grabbing
const flying = !ground && !off
const meteor =
  (has('meteor') || has('flow')) && !pilotOnly && !['neo', 'orbit', 'lesson', 'drill', 'clip'].some(has)

/** `?mock=meteor` enables the switch. `?mock=flow,left` starts with the comparison visible. */
function visualMotion(on: boolean, autoBrake = false): Slices['flight']['motion'] {
  if (off || !(whoop || meteor)) return null
  const unavailable = lost || blind || ground || has('nocues') || has('repeated')
  const collecting = !unavailable && has('collecting')
  const side = unavailable || collecting ? null : has('left') ? 'left' : 'right'
  return {
    simulated: meteor,
    on: whoop ? grabbing : on,
    autoBrake: meteor && on && autoBrake,
    progress:
      side || collecting
        ? [
            [collecting ? 2 : 4, 4],
            [collecting ? 2 : 3, 3],
            [collecting ? 175 : 400, 400],
          ]
        : null,
    side,
    truth: meteor && on && !lost ? (ground ? 0 : has('left') ? -0.75 : 0.62) : null,
    get state() {
      if (blind) return t('Sin vídeo HDMI')
      if (lost) return t('Sin orientación reciente')
      if (has('nocues')) return t('Imagen sin referencias fiables')
      if (has('repeated')) return t('Imagen repetida')
      if (!side) return t('Observando el fondo')
      return side === 'left'
        ? t('Posible desplazamiento a la izquierda')
        : t('Posible desplazamiento a la derecha')
    },
  }
}

/** Without a link there are no figures: the core sends none that is old. */
const told = <T>(value: T) => (lost ? null : value)

function orbitRoute(finished: boolean): ChallengeRoute {
  const path: ChallengeRoute['path'] = [
    [0, 0, 0],
    [-4, 6, 12],
    [-16, 6, 25],
    [-16, 16, 40],
    [-4, 16, 52],
    [-4, 6, 65],
    [0.6, 0, 72.5],
  ]
  const route: ChallengeRoute = {
    path: path.slice(has('rehearsal') ? 1 : 0, finished ? undefined : 4),
    events: [[-16, 6, 25, 0, 29]],
    sections: has('rehearsal') ? [12] : [0, 12],
    reference: [[-10, 11]],
  }
  if (finished) {
    route.events.push([-4, 6, 65, 1, 66])
    route.sections.push(65)
  }
  if ((has('ghost') || has('newbest')) && !has('rehearsal')) {
    route.ghost = [
      [0, 0],
      [-4, 5],
      [-10, 3],
      [-16, 5],
      [-18, 11],
      [-16, 17],
      [-10, 19],
      [-4, 17],
      [-2, 11],
      [-4, 5],
      [0.6, 0],
    ]
  }
  return route
}

/** Cover the narrow cockpit, the in-progress menu and a populated debrief. */
function practiceOrbit(): Challenge | null {
  if (!has('orbit')) return null
  const finished = has('debrief')
  const result = { title: 'Vuelta completa', complete: true, framed: 89, error: 0.6, contacts: 1 }
  return {
    kind: 'oak',
    phase: finished ? 'home' : 'orbit',
    wind: true,
    quarter: false,
    practice: has('rehearsal'),
    section: true,
    canReview: !finished,
    elapsed: finished ? 72.5 : 40,
    progress: finished ? 1 : 0.49,
    distance: 7.6,
    framed: result.framed,
    centered: false,
    point: [0.72, 0.42],
    figure: null,
    cue: 'Recupera el arco por la izquierda',
    review: finished
      ? {
          ...orbitRoute(true),
          result,
          best: has('rehearsal') ? null : has('newbest') ? result : { ...result, framed: 92, contacts: 0 },
          previous: has('rehearsal') ? null : { ...result, framed: 82, error: 1.1 },
        }
      : null,
  }
}

export const state: Slices = {
  rotors: null,
  view: {
    page: (query.get('page') as Page | null) ?? null,
    at: (query.get('at') as SettingsPage | null) ?? (query.get('page') === 'settings' ? 'flight' : null),
    lang: (query.get('lang') as Lang | null) ?? 'es',
    viewer: has('viewer'),
    hud: true,
    fullscreen: has('full'),
    parts: ['heading', 'horizon', 'speed', 'height', 'battery', 'summary', 'link', 'map'],
    still: false,
    unseen: has('unseen') ? 2 : 0,
    update: has('update') ? '1.15.0' : null,
    version: '1.14.0',
    os: has('windows') || has('legion') ? 'windows' : 'mac',
    legion_space: off && has('mute') && has('legion') ? !has('no-space') : null,
  },
  flight: {
    source: off ? 'none' : whoop ? 'elrs' : mav ? 'mavlink' : has('neo') ? 'neo' : 'sim',
    name: whoop ? 'Meteor75 Pro' : mav ? 'MAVLink' : has('neo') ? 'DJI Neo' : 'Simulador',
    link: off
      ? { stage: failedLink ? 'error' : 'off', text: '', tone: 'idle', age: '' }
      : lost
        ? { stage: 'lost', text: 'Sin señal', tone: 'danger', age: '6 s' }
        : { stage: 'live', text: '', tone: 'ok', age: '12 ms' },
    flying,
    airborne: flying ? 134 : null,
    battery: lost
      ? { percent: null, volts: null, tone: 'idle', stale: true }
      : whoop
        ? {
            percent: has('hot') ? 38 : 72,
            volts: has('hot') ? 3.6 : 3.9,
            tone: has('hot') ? 'warn' : 'ok',
            stale: false,
            estimated: true,
          }
        : {
            percent: has('low') ? 18 : has('fullcell') ? 100 : 74,
            volts: 7.6,
            tone: has('low') ? 'warn' : 'ok',
            stale: false,
          },
    power: whoop
      ? {
          amps: lost ? null : has('hot') ? 12.7 : 6.2,
          mah: lost ? null : has('hot') ? 422 : 190,
          seconds: lost ? null : has('hot') ? 40 : 230,
          temp: has('hot') ? 102 : 58,
          high: has('hot'),
          hot: has('hot'),
        }
      : null,
    gps: whoop ? null : { satellites: mav ? told(14) : 14, tone: lost ? 'idle' : 'ok' },
    heightLabel: 'Altura',
    readings: whoop
      ? ['throttle']
      : meteor
        ? ['throttle', 'height', 'climb', 'speed']
        : ['height', 'speed', 'climb', 'distance'],
    motion: visualMotion(has('flow')),
    level: whoop
      ? {
          angles: lost ? null : [0, 0],
          state: lost ? 'Sin actitud reciente' : 'ANGLE · Dentro de 1°',
          warn: lost,
        }
      : null,
  },
  motion: {
    roll: 0,
    pitch: 0,
    heading: told(319),
    height: told(ground ? 0 : 20.6),
    speed: told(ground ? 0 : 18.7),
    climb: told(ground ? 0 : 0.4),
    distance: told(ground ? 0 : 136),
    sticks: ground ? [0, 0, 0, 0] : [0, 0.45, 0.2, 0],
    gimbal: -15,
    throttle: 42,
  },
  deck: {
    brake: null,
    safe:
      off || whoop
        ? null
        : has('safe')
          ? { ...act('Seguro'), on: true }
          : { ...act('Mandos activos'), on: false },
    arm: whoop ? { ...act('Desarmar'), on: true } : null,
    main: off
      ? null
      : ground && !mav
        ? {
            ...act(
              'Despegar',
              !has('blocked'),
              has('blocked') ? 'Espera al GPS: 7 satélites de 12.' : undefined,
            ),
            does: 'takeoff',
            kind: 'primary',
          }
        : whoop
          ? { ...act('Gas mínimo'), does: 'land', kind: 'warn' }
          : { ...act('Aterrizar'), does: 'land', kind: 'primary' },
    home: ground || pilotOnly ? null : act('Volver a casa'),
    force: ground || whoop ? null : act('Aterrizar ya'),
    input: ground && !whoop ? { ...act('Mando'), now: 'pad' } : null,
    mode: whoop
      ? null
      : mav
        ? told({ ...act('Siguiendo el plan'), sport: null })
        : { ...act('Modo normal'), sport: false },
    photo: blind ? null : act('Foto'),
    record: blind ? null : { ...act('Grabar'), on: has('rec'), since: has('rec') ? 42 : null },
    capture: pilotOnly || grabbing ? { ...act('HDMI'), on: grabbing } : null,
    stream: has('stream') ? { ...act('Emitiendo'), on: true } : null,
    vision: blind ? null : { ...act('Visión'), on: has('vision') },
    gimbal: pilotOnly ? null : { can: !ground, target: -15 },
  },
  hold: has('hold') ? 0.6 : 0,
  alerts: {
    main: lost
      ? {
          title: 'Sin datos desde hace 6 s',
          detail: 'El dron aplicará su propia maniobra; no la podemos comprobar.',
          tone: 'danger',
        }
      : has('low')
        ? { title: 'Batería al 18 %', detail: 'Vuelve ya: aterriza solo al 12 %.', tone: 'warn' }
        : ground && mav
          ? {
              title: 'Despegando',
              detail: 'Arranca los motores y sube a 2 m. Aterrizar lo cancela.',
              tone: 'info',
            }
          : null,
    second: null,
    toasts: has('toast')
      ? [
          { id: 1, title: 'Foto guardada', detail: '1920 × 1080', tone: 'ok' },
          { id: 2, title: 'Visión activada', detail: '', tone: 'info' },
        ]
      : [],
  },
  confirm: has('confirm')
    ? {
        id: 1,
        title: '¿Despegar con teclado?',
        body: 'Vuelas con WASD y flechas. L aterriza.',
        points: [],
        yes: 'Despegar',
        no: 'Cancelar',
        tone: 'danger',
        keyCheck: has('keys') ? 'waiting' : null,
      }
    : null,
  picture: {
    live: !has('novideo') && !mav,
    map: mav,
    title: has('novideo') ? 'Esperando el vídeo' : '',
    detail: has('novideo') ? 'El dron ya responde. La imagen tarda unos segundos.' : '',
    credit:
      whoop || mav || has('neo') || has('inset') || off || has('workshop')
        ? ''
        : settings.slices.sim_setup.woodsCredit,
    fill: true,
    inset: has('inset') ? { label: 'HDMI' } : null,
  },
  boxes: has('vision')
    ? [
        { x: 0.68, y: 0.5, w: 0.09, h: 0.16, label: 'Persona 87 %', tone: 'danger' },
        { x: 0.42, y: 0.43, w: 0.06, h: 0.07, label: 'Jabalí 61 %', tone: 'warn' },
        { x: 0.22, y: 0.55, w: 0.05, h: 0.09, label: '+ Corzo 92 %', tone: 'ok' },
      ]
    : [],
  aim: has('aim')
    ? {
        x: 0.52,
        y: 0.62,
        label: 'Punto de observación',
        tone: 'info',
        ring: Array.from({ length: 48 }, (_, i) => [
          0.52 + 0.14 * Math.cos((i / 24) * Math.PI),
          0.62 + 0.08 * Math.sin((i / 24) * Math.PI),
        ]),
      }
    : null,
  trace: {
    heights: ground || off ? [] : heights(),
    top: 32,
    photos: ground ? [] : [0.34, 0.66],
    takes: ground
      ? []
      : has('rec')
        ? [
            [0.22, 0.56],
            [0.8, 1],
          ]
        : [[0.22, 0.56]],
  },
  // As the core frames it: the aircraft in the middle and everyone else within a third.
  mini: whoop
    ? { ground: null, scale: '', note: 'Sin GPS', lost: '', route: [], trail: [], marks: [] }
    : {
        ground: { src: 'world/demo-ortho-z17.jpg', x: -0.6, y: -1.1, w: 2.4, h: 3.2 },
        scale: ground ? '50 m' : '125 m',
        note: '',
        lost: lost ? 'Sin enlace, hace 6 s' : '',
        route: has('route')
          ? [
              [0.36, 0.68],
              [0.75, 0.75],
              [0.85, 0.3],
            ]
          : [],
        trail: ground
          ? []
          : [
              [0.36, 0.68],
              [0.39, 0.62],
              [0.43, 0.6],
              [0.46, 0.53],
              [0.5, 0.5],
            ],
        marks: [
          {
            kind: 'home',
            x: ground ? 0.5 : 0.36,
            y: ground ? 0.5 : 0.68,
            turn: null,
            label: '',
            stale: false,
          },
          {
            kind: 'pilot',
            x: ground ? 0.48 : 0.35,
            y: ground ? 0.52 : 0.7,
            turn: null,
            label: ground ? '6 m NE' : '136 m NE',
            stale: false,
          },
          { kind: lost ? 'last' : 'drone', x: 0.5, y: 0.5, turn: 42, label: '', stale: lost },
        ],
      },
  around: {
    wind: {
      // The longest there is: gusts, cold and an old reading.
      text: has('gusts') ? '5,2\u00a0m/s, rachas 11,4\u00a0m/s · -12\u00a0°C (antiguo)' : '3 m/s',
      from: 315,
      aloft: null,
      tone: 'ok',
    },
    zone: has('oldzone')
      ? { text: 'Zona publicada · hace 45 días', tone: 'warn' }
      : has('zone')
        ? { text: 'Zona publicada', tone: 'danger' }
        : { text: 'Zona sin comprobar', tone: 'idle' },
  },
  practice: whoop
    ? null
    : {
        paused: has('paused') || has('debrief'),
        workshop: has('workshop'),
        challenge: practiceOrbit(),
        observer: has('clip') || has('lesson') || has('orbit') ? null : has('observer'),
        clip: has('clip')
          ? { paused: false, chapter: 1, chapters: ['Bosque', 'Fauna', 'Incendio'], at: 14, length: 30 }
          : null,
        scene: 'El Encinar',
        crashed: has('crashed'),
        lesson: has('lesson')
          ? {
              state: 'ready',
              title: 'Sígueme',
              status: 'Centra los mandos',
              detail: '',
              tone: 'info',
              start: act('Empezar'),
            }
          : null,
        drill: has('drill')
          ? {
              step: 1,
              label: 'Avanza 4 m al norte',
              detail: '3,0 m adelante, 1,2 m a la izquierda',
              time: '38 s',
              progress: 0.48,
              done: false,
            }
          : null,
      },
  diagnosis: {
    rows: [
      { label: 'Telemetría', value: '12 ms', tone: 'ok' },
      { label: 'Vídeo', value: '29,8 fps, 6,1 Mb/s', tone: 'ok' },
      { label: 'Paquetes perdidos', value: '0,2 %', tone: 'ok' },
      { label: 'Punto de casa', value: 'Fijado', tone: 'ok' },
      { label: 'Mando', value: 'Xbox Wireless Controller', tone: 'ok' },
    ],
    notes: [],
  },
  connect,
  basemap: {
    revision: 1,
    streets: has('maps') ? { deepest: 15, bounds: [-9.5, 35.9, 4.4, 43.9], credit: '© OpenStreetMap' } : null,
    heights: {
      deepest: 14,
      bounds: [-3.99, 40.45, -3.29, 40.8],
      credit:
        'El Encinar (Obra derivada de MDT05-cob1 2008-2015 CC-BY 4.0 scne.es) · Mapzen · EU-DEM, Copernicus · SRTM',
    },
    aerial: has('maps')
      ? {
          deepest: 19,
          bounds: [-3.67, 40.6, -3.61, 40.65],
          credit: 'Obra derivada de PNOA (consulta 2026) CC-BY 4.0 scne.es',
        }
      : null,
    topo: has('maps') ? { deepest: 17, bounds: [-3.7, 40.58, -3.58, 40.67], credit: 'MTN, IGN' } : null,
    forest: null,
  },
  spots: {
    marks: [
      { kind: 'home', at: [-3.63916, 40.62365], turn: null, label: '', stale: false },
      { kind: 'pilot', at: [-3.6394, 40.6235], turn: null, label: '136 m NE', stale: false },
      {
        kind: lost ? 'last' : 'drone',
        at: [-3.6379, 40.6245],
        turn: 42,
        label: lost ? 'Sin enlace, hace 6 s' : '',
        stale: lost,
      },
    ],
    trail: ground
      ? []
      : [
          [-3.63916, 40.62365],
          [-3.6387, 40.6238],
          [-3.6384, 40.6243],
          [-3.6379, 40.6245],
        ],
  },
  ...bench.slices,
  ...flights.slices,
  ...maps.slices,
  ...links.slices,
  ...pilot.slices,
  ...plan.slices,
  ...settings.slices,
  ...vision.slices,
  ...world.slices,
}

for (const [name, value] of Object.entries(state)) setSlice(name as keyof Slices, value as never)
const crossing = workshopMock(state)

/** Clicks change the pretend state just enough to walk through the screens. */
setStandIn((name, args) => {
  if (name === 'maps.meteor' || name === 'blackbox.reference') return lab(name, args)
  console.info('→', name, args)
  if (meteor && (name === 'sim.flow' || name === 'sim.flowBrake')) {
    const motion = state.flight.motion
    if (!motion || (name === 'sim.flowBrake' && !motion.on)) return
    const next = name === 'sim.flow' ? visualMotion(args.on === true) : visualMotion(true, args.on === true)
    state.flight = { ...state.flight, motion: next }
    setSlice('flight', state.flight)
    return
  }
  if (name === 'pilot.wind') {
    const outcome = {
      low: 7.8,
      seconds: 33.25,
      length: 76.4,
      passes: [5, 5],
      complete: true,
      result: 'Maniobra completada',
    }
    const profile = Array.from({ length: 134 }, (_, i) => {
      const gap = (1 - Math.exp(-i / 9)) * (0.32 + 0.19 * Math.sin(i / 10) + 0.08 * Math.cos(i / 2))
      const east = i / 15
      const north = 12 * (1 - Math.abs(1 - (i % 54) / 27))
      return [
        i / 4,
        gap,
        8 + Math.sin(i / 4) * 0.2,
        8 + Math.sin(i / 3) * 0.5,
        east,
        north,
        east + gap * Math.cos(i / 13),
        north + gap * Math.sin(i / 13),
      ] as const
    })
    return {
      orbit: false,
      calm: outcome,
      wind: { ...outcome, seconds: 35.9, length: 79.6, low: 7.5 },
      profile,
      delays: [150, 400].map((ms) => ({
        ms,
        outcome: { ...outcome, seconds: 33.25, length: 79.6 + ms / 20, low: 7.5 - ms / 1000 },
        profile: profile.map(([time, , , height, , , x, y]) => {
          const dx = (ms / 400) * Math.sin(time)
          const dy = (ms / 200) * Math.sin(time / 4)
          return [time, Math.hypot(dx, dy), height, height - dx / 3, x, y, x + dx, y + dy]
        }),
      })),
    }
  }
  const workshop = crossing?.(name)
  if (workshop) return workshop === true ? null : workshop
  if (name === 'challenge.review' && state.practice?.paused && state.practice.challenge?.canReview) {
    return orbitRoute(false)
  }
  if (name === 'page') setSlice('view', { ...state.view, page: args.to as Page })
  if (name === 'menu') {
    state.view = { ...state.view, page: state.view.page ? null : 'connect' }
    setSlice('view', state.view)
  }
  if (name === 'connect.family') setSlice('connect', family(args.to as Family))
  for (const page of [bench, flights, links, maps, pilot, plan, settings, vision, world]) {
    const answer = page.answer(name, args)
    if (answer !== undefined) return answer
  }
})

/** For `scripts/screens.mjs`: the same screen in another language, once it is drawn. */
Object.assign(window, {
  async inLanguage(lang: Lang) {
    await setLanguage(lang)
    if (failedLink || has('simcut')) setSlice('connect', family('sim'))
    state.view = { ...state.view, lang }
    setSlice('view', state.view)
    await new Promise((done) => requestAnimationFrame(() => setTimeout(done)))
  },
})

/** The still picture goes through the same path as the video. */
async function picture(channel: number, src: string, w: number, h: number) {
  const image = new Image()
  image.src = src
  await image.decode()
  const canvas = new OffscreenCanvas(w, h)
  const pen = canvas.getContext('2d')
  if (!pen) return
  const scale = Math.max(w / image.width, h / image.height)
  pen.drawImage(
    image,
    (w - image.width * scale) / 2,
    (h - image.height * scale) / 2,
    image.width * scale,
    image.height * scale,
  )
  const rgba = pen.getImageData(0, 0, w, h).data
  const out = new Uint8Array(HEADER + w * h * 3)
  const head = new DataView(out.buffer)
  head.setUint16(4, w, true)
  head.setUint16(6, h, true)
  head.setUint8(8, channel)
  for (let i = 0, j = HEADER; i < rgba.length; i += 4) {
    out[j++] = rgba[i] ?? 0
    out[j++] = rgba[i + 1] ?? 0
    out[j++] = rgba[i + 2] ?? 0
  }
  setInterval(() => feed(out.buffer), 200)
}
const LAKE = 'grafito/Embalse.jpg'
if (!has('novideo') && !mav) {
  const view = crossing ? new URL('../assets/taller.jpg', import.meta.url).href : LAKE
  picture(MAIN, view, 1280, 720)
}
if (has('inset')) picture(INSET, LAKE, 640, 360)
if (query.get('page') === 'flights') picture(REPLAY, LAKE, 960, 540)

if (has('move')) {
  const start = performance.now()
  const turn = () => {
    const s = (performance.now() - start) / 1000
    setSlice('motion', {
      ...state.motion,
      roll: 12 * Math.sin(s),
      pitch: 6 * Math.sin(s * 0.7),
      heading: (319 + s * 12) % 360,
      height: 20.6 + Math.sin(s),
    })
    requestAnimationFrame(turn)
  }
  turn()
}
