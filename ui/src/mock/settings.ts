import { setSlice, slice } from '../bridge/client'
import type { SettingsPage, Slices } from '../bridge/types'
import type { Battery, Control, Profile } from '../settings/types'
import { act, has } from './words'

/**
 * Words: elrs, nopad, unknown, custom, checking, wizard, calibrate, summary, steam, mute,
 * sim, meteor, nogps, long, many, empty, linked, available, installing, failed, sending, quiet.
 */
const LONG = 'Perfil de la finca del abuelo para volar entre encinas con mucho viento de poniente'

const profile = (name: string, more: Partial<Profile> = {}): Profile => ({
  id: name,
  name,
  own: false,
  current: false,
  gain: 0.6,
  battery: 15,
  height: 60,
  distance: 60,
  vision: false,
  ...more,
})

const pack = (i: number, more: Partial<Battery> = {}): Battery => ({
  id: `b${i}`,
  name: `Neo ${i}`,
  cells: 2,
  mah: 1435,
  cycles: 14 * i,
  chemistry: 'unknown',
  charge: 'unknown',
  reminder: false,
  min_cell: 3.55,
  health: 'Buena',
  tone: 'ok',
  active: i === 1,
  ...more,
})

const curve = Array.from({ length: 101 }, (_, i) => {
  const x = (i - 50) / 50
  const out = Math.abs(x) < 0.08 ? 0 : (Math.abs(x) - 0.08) / 0.92
  return Math.round(Math.sign(x) * (0.8 * out + 0.2 * out ** 3) * 0.6 * 1000) / 1000
})

const PARTS = [
  ['heading', 'Rumbo', 0.5, 0.07],
  ['horizon', 'Horizonte', 0.5, 0.5],
  ['speed', 'Velocidad', 0.075, 0.5],
  ['height', 'Altura', 0.925, 0.5],
  ['battery', 'Batería', 0.91, 0.046],
  ['summary', 'Resumen', 0.5, 0.86],
  ['link', 'Vídeo', 0.1, 0.1],
  ['map', 'Mapa', 0.91, 0.85],
] as const

const held: Control[] = has('checking') ? ['a'] : ['rb']

const wizardStep = () => {
  const step = has('calibrate') ? 0 : has('summary') ? 13 : has('wizard') ? 6 : null
  if (step == null) return null
  return {
    step,
    total: 14,
    name: has('long') ? LONG : 'TX16S Joystick',
    prompt:
      step === 0
        ? 'Mueve las dos palancas en círculo hasta los topes y suéltalas. Si el gas no tiene muelle, déjalo abajo.'
        : step === 13
          ? 'Prueba las palancas y los controles antes de guardar'
          : 'Aterrizar',
    stick: null,
    control: step === 6 ? ('b' as const) : null,
    seen: 3,
    advance: false,
    assigned: [],
    sticks: step === 13 ? ([0.6, 0.4, -0.3, 0] as [number, number, number, number]) : null,
    held: step === 13 ? (['y'] as Control[]) : null,
  }
}

/** What this page would receive from the core. */
export const slices = {
  settings: {
    values: {
      gain: 0.6,
      expo: 0.2,
      deadzone: 0.08,
      mode: 2,
      invert_throttle: false,
      invert_yaw: false,
      invert_pitch: false,
      invert_roll: false,
      batt_land_soc: 12,
      geofence_alt_m: 60,
      geofence_dist_m: 60,
      geofence_land: false,
      gps_takeoff_min: 12,
      gps_stable_s: 10,
      alert_sound: true,
      sound_volume: 0.7,
      hud: true,
      video_fill: false,
      performance: 'balanced',
      fast_render: false,
      capture_link: false,
      reduced_motion: false,
      ui_zoom: 1,
      check_updates: true,
      detect_conf: 0.25,
      detect_mode: 'Surveillance',
      detect_sound: true,
      detect_vibration: true,
      enaire_show: true,
      enaire_aero: true,
      enaire_urbano: true,
      enaire_infra: true,
      weather_enabled: false,
      weather_block_takeoff: false,
      traffic_enabled: false,
    },
    limits: {
      gain: [0.1, 1, 0.05],
      expo: [0, 0.6, 0.05],
      deadzone: [0.03, 0.25, 0.01],
      batt_land_soc: [5, 40, 1],
      geofence_alt_m: [10, 120, 5],
      geofence_dist_m: [10, 200, 5],
      gps_takeoff_min: [0, 20, 1],
      gps_stable_s: [0, 120, 5],
      detect_conf: [0.05, 0.95, 0.05],
      sound_volume: [0, 1, 0.05],
      ui_zoom: [1, 2, 0.1],
    },
  },
  flight_setup: {
    curve,
    axes: ['throttle', 'yaw', 'pitch', 'roll'],
    profiles: [
      profile('primer-vuelo', { name: 'Primer vuelo', gain: 0.4, height: 30, distance: 30 }),
      profile('fauna', { name: 'Fauna', battery: 20, current: true }),
      profile('bosque', { name: 'Bosque', gain: 0.35 }),
      ...(has('empty')
        ? []
        : has('many')
          ? Array.from({ length: 8 }, (_, i) => profile(`Mío ${i + 1}`, { own: true }))
          : [profile(has('long') ? LONG : 'Mi campo', { own: true })]),
    ],
    own_rates: has('mav') || has('acro'),
    demo: has('sim'),
  },
  safety: {
    no_gps: has('nogps'),
    battery_locked: has('flying') && !has('sim'),
    batteries: has('empty')
      ? []
      : has('many')
        ? Array.from({ length: 24 }, (_, i) => pack(i + 1))
        : [
            pack(1, has('long') ? { name: LONG } : {}),
            pack(2, { health: 'Vigilar', tone: 'warn', min_cell: 3.31 }),
            pack(3, { health: 'Retirar', tone: 'danger', cycles: 312, min_cell: null }),
            pack(4, {
              name: 'LAVA II',
              cells: 1,
              mah: 680,
              chemistry: 'lihv',
              charge: 'full',
              resistance: { mohm: 41, change: 28 },
              measurements: [{ when: 1798000000, mah: 612 }],
              runs: [
                [1798400000, 3190, 15300, true],
                [1798300000, 3400, 11200, false],
              ].map(([when, min_mv, peak_ma, incident]) => ({
                when: Number(when),
                seconds: 122,
                min_mv: Number(min_mv),
                peak_ma: Number(peak_ma),
                used_mah: 155,
                incident: Boolean(incident),
                mohm: 41,
              })),
            }),
          ],
    demo: has('sim'),
  },
  video_setup: {
    parts: PARTS.map(([id, name, x, y]) => ({ id, name, x, y, on: id !== 'speed' })),
    dual: false,
    csv: false,
    drops: has('quiet') ? null : { original: 0, queue: 3, waiting: 12, replaced: 41 },
    viewer: act(
      'Ver a pantalla completa',
      !has('quiet'),
      has('quiet') ? 'Esperando señal de vídeo' : undefined,
    ),
  },
  sim_setup: {
    running: has('sim'),
    site: has('alba') ? 'alba' : has('cobre') ? 'cobre' : has('salina') ? 'salina' : 'woods',
    workshop: has('workshop') || has('loft') || has('museum') || has('garage'),
    interior: has('loft') ? 'loft' : has('museum') ? 'museum' : has('garage') ? 'garage' : 'room',
    woodsCredit: 'Obra derivada de PNOA (consulta 2026) y MDT05-cob1 2008-2015 CC-BY 4.0 scne.es',
    wind: !has('workshop'),
    sound: true,
    attempt: false,
    start: act(
      'Volar en el simulador',
      !has('linked'),
      has('linked') ? 'Desconecta el dron para abrir el simulador' : undefined,
    ),
    craft: has('meteor') || has('elrs') ? 'gas' : 'neo',
    crafts: [
      { id: 'neo', name: 'Neo, estable' },
      { id: 'gas', name: 'Meteor75, gas manual' },
      { id: 'angle', name: 'Meteor75, Angle' },
      { id: 'acro', name: 'Meteor75, Acro' },
    ],
    detail: has('meteor')
      ? 'Empieza en tierra. Al centrar el gas se mantiene. No retiene la posición'
      : 'Vuelo estabilizado por GPS con la cámara nivelada',
    meteor:
      has('meteor') && has('sim')
        ? {
            wind: true,
            angle: false,
            soft: true,
            pack: has('workshop') ? null : { charge: 100, volts: 4.149, hover: 25.5 },
          }
        : null,
    camera: has('meteor') && has('sim') ? { tilt: 25, fov: 115 } : null,
    quality: 75,
    video: has('long') ? `${LONG}.mp4` : null,
    external: has('long'),
    guide: has('sim') ? false : null,
  },
  pad: {
    source: 'pad',
    elrs: has('elrs'),
    switch: has('linked') ? 'Centra las palancas para cambiarlo' : null,
    axes: ['throttle', 'yaw', 'pitch', 'roll'],
    pads: has('nopad')
      ? []
      : [
          { slot: 0, name: has('long') ? LONG : 'Xbox Wireless Controller', active: true },
          ...(has('many') ? [{ slot: 1, name: 'TX16S Joystick', active: false }] : []),
        ],
    profile: has('nopad') ? null : has('unknown') ? 'unknown' : has('custom') ? 'custom' : 'standard',
    linked: has('linked') ? 'Desconecta el dron para cambiarlo' : null,
    steam: has('steam') ? 'Steam' : null,
    mute: has('mute'),
    windows: has('windows'),
    can_wizard: act(
      'Enseñarle mi mando',
      !has('nopad') && !has('linked'),
      has('linked') ? 'Desconecta el dron para configurar el mando' : undefined,
    ),
    can_check: act(
      'Comprobar',
      !has('nopad') && !has('linked') && !has('sim'),
      has('linked') || has('sim') ? 'Sal del simulador o desconecta el dron para comprobarlo' : undefined,
    ),
    check: has('checking')
      ? {
          seen: ['a', 'b', 'x', 'up', 'lb', 'lx-', 'lx+', 'ly+', 'lt'],
          elrs: has('elrs')
            ? {
                phase: 'minimum',
                blocker: null,
                practiced: false,
                direction: 'leftDown',
                roll: { state: 'idle', prompt: '', left: 0, right: 0, polls: 0 },
              }
            : null,
          total: 24,
          neutral: false,
          complete: false,
        }
      : null,
    wizard: wizardStep(),
  },
  pad_live: {
    pad: has('nopad')
      ? null
      : { sticks: [0, 0.2, 0.55, 0.3], triggers: [0, has('checking') ? 0 : 0.6], held },
  },
  system: {
    language: 'system',
    version: '1.14.0',
    update: {
      stage: has('available')
        ? 'available'
        : has('installing')
          ? 'installing'
          : has('failed')
            ? 'failed'
            : 'current',
      version: has('available') || has('installing') ? '1.15.0' : null,
      detail: has('failed')
        ? 'sin conexión con GitHub'
        : has('available')
          ? '### Nuevo\n- Mapas sin conexión en la cabina\n- El mando vibra al llegar a la geocerca'
          : null,
      blocker: has('linked') ? 'Desconecta el dron para actualizar: el reinicio corta el enlace.' : null,
      installs: true,
      from_source: false,
      guide: false,
    },
    motion_forced: false,
  },
  log: {
    last: has('empty') ? 0 : has('many') ? 2000 : 40,
    cleared: 0,
    warnings: has('empty') ? 0 : 4,
    errors: has('empty') ? 0 : 2,
    sending: has('sending'),
  },
} satisfies Partial<Slices>

const LINES = Array.from({ length: has('empty') ? 0 : has('many') ? 2000 : 40 }, (_, i) => ({
  seq: i + 1,
  level: (i % 19 === 7 ? 'error' : i % 11 === 3 ? 'warn' : i % 3 ? 'info' : 'debug') as 'info',
  stamp: `12:04:${String(i % 60).padStart(2, '0')}`,
  text:
    i % 19 === 7
      ? '[video] decoder_reset reason="no keyframe for 2 s" frames_lost=14'
      : has('long') && i % 5 === 0
        ? `[link] ${'telemetry_gap ms=1200 reason=weak_signal '.repeat(8)}`
        : `[ui] settings_changed gain=0.60 expo=0.20 n=${i}`,
}))

/** What a click would change in it. */
export function answer(name: string, args: Record<string, unknown>): unknown {
  if (name === 'page' && args.to === 'settings') {
    setSlice('view', { ...slice('view').value, page: 'settings', at: (args.at ?? 'flight') as SettingsPage })
    return null
  }
  if (name === 'log.lines') return { lines: LINES.filter((line) => line.seq > (args.after as number)) }
  if (name === 'log.history')
    return {
      events: has('empty')
        ? []
        : [
            {
              at: 4,
              title: 'Mando · Entrada neutra · SEGURO',
              detail: 'Intentos 12 · Envíos 12 · Descartados 0 · Errores 0',
            },
            { at: 71.5, title: 'Sonido · Batería baja', detail: 'Reproducido' },
            {
              at: 96,
              title: 'Teclado · Entrada activa · Cola de envío llena · Menú abierto',
              detail: 'Intentos 640 · Envíos 638 · Descartados 2 · Errores 0',
            },
          ],
    }
  if (name === 'log.preview')
    return {
      text: `cometa: 1.14.0\nos: macos aarch64\nstage: idle\nlogs:\n${LINES.map((l) => l.text).join('\n')}`,
      file: has('long') ? 'cometa-diagnostic-20261222.txt' : null,
    }
  if (name === 'system.notes')
    return {
      versions: [
        { title: '1.14.0 · 2026-12-18', body: '### Nuevo\n- Interfaz nueva\n- Mapas en la cabina' },
        { title: '1.13.0 · 2026-12-10', body: '- Arreglos' },
      ],
    }
  if (name === 'system.licences')
    return {
      papers: [
        { title: 'Componentes de Cometa', body: 'MIT' },
        { title: 'Geist', body: 'SIL Open Font License 1.1' },
      ],
    }
  if (name === 'system.about') return { lines: ['os: macos', 'data: ~/Library/Application Support/Cometa'] }
  if (name !== 'settings.set') return undefined
  const { values } = slices.settings
  slices.settings = { ...slices.settings, values: { ...values, [args.key as string]: args.value } }
  setSlice('settings', slices.settings)
  return null
}
