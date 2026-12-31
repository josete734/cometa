import type { Lang } from '../lib/t'

/**
 * What the core pushes, one interface per slice. It mirrors the structs in
 * crates/cometa/src/bridge: change both sides together. Texts arrive already
 * translated. `null` means «no data» and is drawn as a dash, never as zero.
 */
export type Tone = 'ok' | 'info' | 'warn' | 'danger' | 'idle'

/** Menu pages. The cockpit is the absence of a page. */
export type Page = 'connect' | 'maps' | 'flights' | 'vision' | 'autopilot' | 'assistant' | 'settings'

/** Pages inside Settings. */
export type SettingsPage =
  | 'flight'
  | 'safety'
  | 'zones'
  | 'video'
  | 'practice'
  | 'links'
  | 'system'
  | 'keys'
  | 'stream'
  | 'log'
  | 'pad'

export type Part = 'heading' | 'horizon' | 'speed' | 'height' | 'battery' | 'summary' | 'link' | 'map'

export interface View {
  page: Page | null
  /** Only with `page: 'settings'`. */
  at: SettingsPage | null
  lang: Lang
  /** F8: the picture alone, with the instruments the pilot chose. */
  viewer: boolean
  /** H: flight data over the picture. */
  hud: boolean
  fullscreen: boolean
  /** What the F8 viewer shows over the picture. */
  parts: Part[]
  /** Reduced motion, from the settings or from the system. */
  still: boolean
  /** Problems logged since the pilot last looked. */
  unseen: number
  /** A newer version is waiting: its number. */
  update: string | null
  version: string
  os: 'mac' | 'windows' | 'linux'
  /** Silent Legion Go at Start: true can open Space, false needs a manual launch, null hides the hint. */
  legion_space: boolean | null
}

export type Source = 'none' | 'neo' | 'elrs' | 'mavlink' | 'sim' | 'clip' | 'capture'

/** Up to 10 Hz. */
export interface Flight {
  source: Source
  /** «DJI Neo», «Simulador»… */
  name: string
  link: {
    stage: 'off' | 'connecting' | 'live' | 'lost' | 'error'
    /** «Conectando», «Sin señal». Empty while everything is right. */
    text: string
    tone: Tone
    /** Age of the last telemetry, ready to read: «12 ms». */
    age: string
  }
  flying: boolean
  /** Seconds in the air. Over ELRS, since it was armed. */
  airborne: number | null
  /** ELRS telemetry, and the P1 temperature read from its picture. */
  power?: {
    amps: number | null
    mah: number | null
    /** Down to a 20 % reserve. */
    seconds: number | null
    temp: number | null
    still?: boolean
    offline?: boolean
    high: boolean
    hot: boolean
  } | null
  battery: {
    percent: number | null
    volts: number | null
    tone: Tone
    stale: boolean
    byVolts?: boolean
    /** By the current used since a full charge, not by voltage. */
    estimated?: boolean
  } | null
  gps: { satellites: number | null; tone: Tone } | null
  /** «Altura» over the take-off point, «Altitud» by GPS. */
  heightLabel: string
  /** The figures this aircraft can give, in order. */
  readings: Reading[]
  /** FC attitude in degrees, independent of the selected camera. */
  level: { angles: [number, number] | null; state: string; warn: boolean } | null
  /** Visual estimate of aircraft motion, separate from the high-rate motion slice. */
  motion: {
    simulated: boolean
    on: boolean
    autoBrake: boolean
    /** Completed / required image pairs, independent attitudes and elapsed milliseconds. */
    progress: [[number, number], [number, number], [number, number]] | null
    state: string
    /** Possible movement of the aircraft, opposite to the background. */
    side: 'left' | 'right' | null
    /** Simulator ground velocity across the aircraft, positive to the right, in m/s. */
    truth: number | null
  } | null
}

export type Reading = 'height' | 'speed' | 'climb' | 'distance' | 'throttle'

/** Up to 60 Hz: only what moves. */
export interface Motion {
  roll: number | null
  pitch: number | null
  heading: number | null
  height: number | null
  /** km/h */
  speed: number | null
  /** m/s, up is positive. */
  climb: number | null
  /** Metres to the take-off point. */
  distance: number | null
  /** Left x, left y, right x, right y, −1…1: what is being sent. */
  sticks: [number, number, number, number]
  gimbal: number | null
  /** 0…100 where the pilot flies the throttle directly. */
  throttle: number | null
}

export interface Act {
  label: string
  can: boolean
  /** Why not, or what to know before pressing. */
  why?: string | null
}

/**
 * The controls of the cockpit. The core decides what each source offers. Every
 * order says what it wants («safe on», «land»): what the pilot saw may be a
 * tenth of a second old, and «the other way round» could then be the opposite.
 */
export interface Deck {
  /** SAFE: sticks do not reach the aircraft. */
  safe: (Act & { on: boolean }) | null
  main: (Act & { does: 'takeoff' | 'land'; kind: 'primary' | 'warn' | 'danger' }) | null
  /** ELRS: hand the controls to the radio, or disarm. */
  arm: (Act & { on: boolean; review?: boolean }) | null
  home: Act | null
  /** Only the simulator can measure and brake horizontal velocity. */
  brake: (Act & { on: boolean; speed: number }) | null
  /** «Aterrizar ya», held for a second. */
  force: Act | null
  input: (Act & { now: 'pad' | 'keys' }) | null
  /** `sport: null`: the mode of an autopilot, which Cometa reads and does not change. */
  mode: (Act & { sport: boolean | null }) | null
  photo: Act | null
  record: (Act & { on: boolean; since: number | null }) | null
  capture: (Act & { on: boolean }) | null
  stream: (Act & { on: boolean }) | null
  vision: (Act & { on: boolean }) | null
  gimbal: { can: boolean; target: number } | null
}

/** Progress of the held button, 0…1. */
export type Hold = number

export interface Notice {
  title: string
  detail: string
  tone: Tone
}
export interface Toast extends Notice {
  id: number
}
export interface Alerts {
  /** The one thing to know now. */
  main: Notice | null
  second: Notice | null
  toasts: Toast[]
}

export interface Confirm {
  id: number
  title: string
  body: string
  /** Facts to check before answering. */
  points: string[]
  yes: string
  no: string
  tone: 'plain' | 'danger'
  /** Take-off by keyboard: the T key has to be proved first. */
  keyCheck: 'waiting' | 'done' | null
}

export interface Picture {
  live: boolean
  /** No camera on this link, but it says where the aircraft is: the map goes in its place. */
  map: boolean
  /** Empty while the picture is right: «Esperando el vídeo», «Vídeo detenido». */
  title: string
  detail: string
  credit: string
  fill: boolean
  inset: { label: string } | null
}

export interface Box {
  /** 0…1 of the picture. */
  x: number
  y: number
  w: number
  h: number
  label: string
  tone: Tone
}

/** Height since take-off: the line between the picture and the instruments. */
export interface Trace {
  /** One height per step, in metres. */
  heights: number[]
  /** Height at the top of the drawing. */
  top: number
  /** 0…1 along the flight. */
  photos: number[]
  takes: [number, number][]
}

/** Positions are 0…1 of the box: 176 × 132, or the same shape smaller. */
export interface MiniMap {
  /** A sheet larger than the box, already placed. Null: no ground to show here. */
  ground: { src: string; x: number; y: number; w: number; h: number } | null
  /** Length of the bar, which always takes 3/16 of the width. */
  scale: string
  note: string
  /** «Última posición…», while there is no signal. */
  lost: string
  trail: [number, number][]
  /** The active plan. */
  route: [number, number][]
  marks: (Spot & { x: number; y: number })[]
  /** Local plan in centimetres, north up. The bright slice intersects the prop guards. */
  workshop?: {
    interior?: import('../world/types').Interior
    x: number
    y: number
    yaw: number
    height: number
    solid: string
    outline: string
    blocked: [number, number][]
  }
}

/** Something drawn on every map. */
export interface Spot {
  kind: 'drone' | 'pilot' | 'home' | 'last' | 'traffic'
  /** Heading from the north. */
  turn: number | null
  label: string
  stale: boolean
  /** When it was last seen, in an earlier flight. */
  when?: number | null
}

/** Everyone in degrees, longitude first, for the large maps. */
export interface Spots {
  marks: (Spot & { at: [number, number] })[]
  /** This flight so far. */
  trail: [number, number][]
}

/** What the lesson or the exercise wants the pilot to look at, 0…1 of the picture. */
export interface Aim {
  x: number
  y: number
  label: string
  tone: Tone
  ring: [number, number][] | null
}

export interface Around {
  wind: { text: string; from: number | null; aloft: string | null; tone: Tone } | null
  zone: { text: string; tone: Tone } | null
}

export interface Diagnosis {
  rows: { label: string; value: string; tone: Tone }[]
  /** What is holding the aircraft on the ground, in words. */
  notes: string[]
}

/** A manual challenge never produces a flight log. */
export interface ChallengeMark {
  complete: boolean
  title: string
  framed: number | null
  error: number | null
  contacts: number
}

export interface ChallengeRoute {
  /** Initial cursor for a failure or a mid-flight review, in seconds. */
  focus?: number
  /** Metres east and north from the H, followed by simulator seconds. */
  path: [number, number, number][]
  /** Best eligible path from before this attempt. Spatial only, no playback clock. */
  ghost?: [number, number][]
  /** East, north, time, issue (frame, contact, distance, height, hidden), recovery time. */
  events: [number, number, number, 0 | 1 | 2 | 3 | 4, number?][]
  sections: number[]
  reference: [number, number][]
}

export interface ChallengeReview extends ChallengeRoute {
  result: ChallengeMark
  previous: ChallengeMark | null
  best: ChallengeMark | null
}

export interface Challenge {
  canReview?: boolean
  kind: 'oak' | 'walk' | 'pad'
  phase: 'approach' | 'orbit' | 'follow' | 'outbound' | 'home'
  quarter: boolean
  wind: boolean
  practice: boolean
  section: boolean
  progress: number
  elapsed: number
  framed: number | null
  distance: number
  centered: boolean
  /** Only when visible, in fractions of the uncropped camera image. */
  point: [number, number] | null
  /** The same mark in the world: metres east, north and up. */
  spot?: [number, number, number] | null
  figure: { point: [number, number]; height: number; steps: number } | null
  cue: string
  review: ChallengeReview | null
}

/** Manual Meteor75 exercise, separate from the outdoor Neo courses. */
export interface WorkshopCrossing {
  canReview?: boolean
  step: 0 | 1 | 2
  progress: number
  height: number
  cue: string
  /** null while flying or paused, false after a failed attempt. */
  complete: boolean | null
}

/** Only in the simulator and its recorded clips. */
export interface Practice {
  hover?: {
    bias: [number, number]
    rewind: number
    canCompare: boolean
    offset: [number, number]
    velocity: [number, number]
    heightError: number
    running: boolean
    landed: boolean
    streak: number
    best: number
    gas: number
    rpm: [number, number, number, number]
  }
  paused: boolean
  workshop?: boolean
  /** Unavailable when an exercise or a video consumer needs the onboard lens. */
  observer?: boolean | null
  challenge?: Challenge | null
  crossing?: WorkshopCrossing
  clip: {
    paused: boolean
    chapter: number
    chapters: string[]
    at: number
    /** Unknown for a video of the pilot. */
    length: number | null
  } | null
  scene: string
  /** A guided manoeuvre: waiting for the pilot, flying or just finished. */
  lesson: {
    state: 'ready' | 'running' | 'ended'
    title: string
    status: string
    detail: string
    tone: Tone
    start: Act | null
  } | null
  /** Manual exercise in three steps. */
  drill: {
    step: number
    label: string
    detail: string
    time: string
    progress: number
    done: boolean
  } | null
  /** It has just hit something. */
  crashed: boolean
}

/** One layer of the maps on this computer. */
export interface Ground {
  /** Beyond this zoom there is nothing finer to ask for. */
  deepest: number
  /** West, south, east, north, in degrees. */
  bounds: [number, number, number, number]
  credit: string
}
/** What the maps can be drawn from. The addresses are `tiles/<layer>/<revision>/{z}/{x}/{y}`. */
export interface Basemap {
  /** Changes when a map is added or deleted. */
  revision: number
  streets: Ground | null
  heights: Ground
  aerial: Ground | null
  topo: Ground | null
  forest: Ground | null
}

/** Local free camera only. A gap or a controller change starts a new generation. */
export interface CameraPadSample {
  at: number
  generation: number
  slot: number
  /** Turn, climb, slide, forward after the controller's mode and inversions. */
  sticks: [number, number, number, number]
}

export interface Slices {
  cameraPad: CameraPadSample | null
  view: View
  flight: Flight
  motion: Motion
  deck: Deck
  hold: Hold
  alerts: Alerts
  confirm: Confirm | null
  picture: Picture
  boxes: Box[]
  aim: Aim | null
  trace: Trace
  mini: MiniMap | null
  around: Around
  practice: Practice | null
  /** Only while the link panel is open. */
  diagnosis: Diagnosis
  /** Null while the folder is being read. */
  basemap: Basemap | null
  spots: Spots
}
