import { feed, setSlice, setStandIn } from '../bridge/client'
import type { Challenge, Page, SettingsPage, Slices } from '../bridge/types'
import { HEADER, INSET, MAIN, REPLAY } from '../bridge/video'
import type { Family } from '../connect/types'
import { type Lang, setLanguage } from '../lib/t'
import * as bench from './bench'
import { connect, family } from './connect'
import * as flights from './flights'
import * as links from './links'
import * as maps from './maps'
import * as pilot from './pilot'
import * as plan from './plan'
import * as settings from './settings'
import * as vision from './vision'
import { act, has, query } from './words'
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
/** Without a link there are no figures: the core sends none that is old. */
const told = <T>(value: T) => (lost ? null : value)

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
    practice: false,
    section: true,
    canReview: !finished,
    elapsed: 72.5,
    progress: finished ? 1 : 0.49,
    distance: 7.6,
    framed: result.framed,
    centered: false,
    point: [0.72, 0.42],
    figure: null,
    cue: 'Recupera el arco por la izquierda',
    review: finished
      ? {
          result,
          best: { ...result, framed: 92, contacts: 0 },
          previous: { ...result, framed: 82, error: 1.1 },
          path: [
            [0, 0, 0],
            [-4, 6, 12],
            [-16, 6, 25],
            [-16, 16, 40],
            [-4, 16, 52],
            [-4, 6, 65],
            [0.6, 0, 72.5],
          ],
          events: [
            [-16, 6, 25, 0, 29],
            [-4, 6, 65, 1, 66],
          ],
          sections: [0, 12, 65],
          reference: [[-10, 11]],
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
    os: 'mac',
  },
  flight: {
    source: off ? 'none' : whoop ? 'elrs' : mav ? 'mavlink' : has('neo') ? 'neo' : 'sim',
    name: whoop ? 'Meteor75 Pro' : mav ? 'MAVLink' : has('neo') ? 'DJI Neo' : 'Simulador',
    link: lost
      ? { stage: 'lost', text: 'Sin señal', tone: 'danger', age: '6 s' }
      : { stage: 'live', text: '', tone: 'ok', age: '12 ms' },
    flying,
    airborne: flying ? 134 : null,
    battery: lost
      ? { percent: null, volts: null, tone: 'idle', stale: true }
      : whoop
        ? { percent: null, volts: 3.92, tone: 'ok', stale: false }
        : { percent: has('low') ? 18 : 74, volts: 7.6, tone: has('low') ? 'warn' : 'ok', stale: false },
    gps: whoop ? null : { satellites: mav ? told(14) : 14, tone: lost ? 'idle' : 'ok' },
    heightLabel: 'Altura',
    readings: whoop ? ['throttle'] : ['height', 'speed', 'climb', 'distance'],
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
      whoop || mav || has('neo') || has('inset') || off ? '' : 'PNOA y MDT, IGN/CNIG, CC BY 4.0 scne.es',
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
    wind: { text: '3 m/s', from: 315, aloft: null, tone: 'ok' },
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
      credit: 'Mapzen · EU-DEM, Copernicus · SRTM',
    },
    aerial: has('maps') ? { deepest: 19, bounds: [-3.67, 40.6, -3.61, 40.65], credit: 'PNOA, IGN' } : null,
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

/** Clicks change the pretend state just enough to walk through the screens. */
setStandIn((name, args) => {
  console.info('→', name, args)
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
if (!has('novideo') && !mav) picture(MAIN, LAKE, 1280, 720)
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
