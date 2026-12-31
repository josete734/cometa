import type { Act, Part } from '../bridge/types'

/** Settings any page may change by its key. Their rules and limits live in the core. */
export interface Values {
  gain: number
  expo: number
  deadzone: number
  mode: number
  invert_throttle: boolean
  invert_yaw: boolean
  invert_pitch: boolean
  invert_roll: boolean
  batt_land_soc: number
  geofence_alt_m: number
  geofence_dist_m: number
  geofence_land: boolean
  gps_takeoff_min: number
  gps_stable_s: number
  alert_sound: boolean
  sound_volume: number
  hud: boolean
  video_fill: boolean
  performance: 'saver' | 'balanced' | 'max'
  fast_render: boolean
  capture_link: boolean
  reduced_motion: boolean
  ui_zoom: number
  check_updates: boolean
  detect_conf: number
  detect_mode: 'Surveillance' | 'Census' | 'Fire'
  detect_sound: boolean
  detect_vibration: boolean
  enaire_show: boolean
  enaire_aero: boolean
  enaire_urbano: boolean
  enaire_infra: boolean
  weather_enabled: boolean
  weather_block_takeoff: boolean
  traffic_enabled: boolean
}

/** The numbers with a ruler: lowest, highest and step. */
export type Measured =
  | 'gain'
  | 'expo'
  | 'deadzone'
  | 'batt_land_soc'
  | 'geofence_alt_m'
  | 'geofence_dist_m'
  | 'gps_takeoff_min'
  | 'gps_stable_s'
  | 'detect_conf'
  | 'sound_volume'
  | 'ui_zoom'

/** One entry of the search of Settings: the `id` of its row, its name and other words for it. */
export interface Find {
  id: string
  title: string
  words?: string
}

declare module '../bridge/types' {
  interface Slices {
    settings: { values: Values; limits: Record<Measured, [number, number, number]> }
  }
}

export type Axis = 'throttle' | 'yaw' | 'pitch' | 'roll'
/** Left up/down, left sideways, right up/down, right sideways. */
export type Axes = [Axis, Axis, Axis, Axis]

export interface Profile {
  id: string
  name: string
  own: boolean
  /** The settings are exactly these. */
  current: boolean
  gain: number
  battery: number
  height: number
  distance: number
  vision: boolean
}

export interface FlightSetup {
  /** What the drone gets for each stick position, from full one way to full the other. */
  curve: number[]
  axes: Axes
  profiles: Profile[]
  /** The aircraft ignores speed and smoothness. */
  own_rates: boolean
  demo: boolean
}

export interface Battery {
  id: string
  name: string
  cells: number
  mah: number
  cycles: number
  chemistry: 'unknown' | 'lipo' | 'lihv'
  charge: 'unknown' | 'full' | 'storage' | 'empty'
  reminder: boolean
  /** Volts per cell, the lowest seen. */
  min_cell: number | null
  /** Voltage lost per amp, and how much it changed (%) since the first flights. */
  resistance?: { mohm: number; change: number | null } | null
  measurements?: { when: number; mah: number }[]
  runs?: {
    when: number
    seconds: number
    min_mv: number
    peak_ma: number
    used_mah: number | null
    incident: boolean
    mohm: number | null
  }[]
  health: string
  tone: 'ok' | 'warn' | 'danger'
  active: boolean
}

export interface Safety {
  /** Flying without GPS is allowed until Cometa closes. */
  no_gps: boolean
  batteries: Battery[]
  battery_locked: boolean
  demo: boolean
}

export interface ViewerPart {
  id: Part
  name: string
  x: number
  y: number
  on: boolean
}

export interface VideoSetup {
  parts: ViewerPart[]
  dual: boolean
  csv: boolean
  drops: { original: number; queue: number; waiting: number; replaced: number } | null
  viewer: Act
}

export type Craft = 'neo' | 'gas' | 'angle' | 'acro'

export interface SimSetup {
  site?: import('../world/types').Site
  running: boolean
  workshop: boolean
  interior?: import('../world/types').Interior
  woodsCredit: string
  wind: boolean
  sound: boolean
  attempt: boolean
  start: Act
  craft: Craft | null
  crafts: { id: Craft; name: string }[]
  detail: string
  meteor: {
    wind: boolean
    angle: boolean
    soft: boolean
    pack: { charge: number; volts: number; hover: number } | null
  } | null
  camera: { tilt: number; fov: number } | null
  /** Percent. */
  quality: number
  /** A video of the pilot's own, by its file name. */
  video: string | null
  external: boolean
  /** `null`: the guide of scenes is not on offer. */
  guide: boolean | null
}

export type Control =
  'a' | 'b' | 'x' | 'y' | 'back' | 'start' | 'lb' | 'rb' | 'ls' | 'rs' | 'up' | 'down' | 'left' | 'right'

/** What the check asks to see besides the buttons. */
export type Move = 'lx-' | 'lx+' | 'ly-' | 'ly+' | 'rx-' | 'rx+' | 'ry-' | 'ry+' | 'lt' | 'rt'

export interface PadLive {
  pad: { sticks: [number, number, number, number]; triggers: [number, number]; held: Control[] } | null
}

export interface WizardStep {
  step: number
  total: number
  name: string
  prompt: string
  /** Which stick axis it asks for: left x, left y, right x, right y. */
  stick: number | null
  control: Control | null
  /** Axes seen while calibrating, of 4. */
  seen: number
  advance: boolean
  assigned: Control[]
  /** Only on the summary: what the new map already reads. */
  sticks: [number, number, number, number] | null
  held: Control[] | null
}

export interface PadSetup {
  source: 'pad' | 'keyboard'
  elrs: boolean
  /** Why the source cannot be changed now. */
  switch: string | null
  axes: Axes
  pads: { slot: number | null; name: string; active: boolean }[]
  profile: 'custom' | 'standard' | 'unknown' | null
  /** Why the controller cannot be configured while a drone is on the link. */
  linked: string | null
  /** Programs holding the controller. */
  steam: string | null
  mute: boolean
  /** Handhelds need a mode of their own there. */
  windows: boolean
  can_wizard: Act
  can_check: Act
  check: {
    seen: (Control | Move)[]
    total: number
    neutral: boolean
    complete: boolean
    elrs: {
      phase: 'waiting' | 'minimum' | 'release' | 'passed' | 'lost'
      blocker: { control: 'lx' | 'ly' | 'rx' | 'ry' | 'lt' | 'rt' | 'button'; percent: number } | null
      practiced: boolean
      roll: {
        state: 'idle' | 'running' | 'warn' | 'done'
        prompt: string
        left: number
        right: number
        polls: number
      }
      direction: 'leftDown' | 'leftUp' | 'rightDown' | 'rightUp'
    } | null
  } | null
  wizard: WizardStep | null
}

export interface System {
  language: string
  version: string
  update: {
    stage: 'idle' | 'checking' | 'current' | 'available' | 'installing' | 'installed' | 'failed'
    version: string | null
    /** Release notes, or why it failed. */
    detail: string | null
    blocker: string | null
    installs: boolean
    from_source: boolean
    guide: boolean
  }
  motion_forced: boolean
}

export interface LogCounts {
  /** Number of the newest line. */
  last: number
  /** Grows each time the log is cleared: what a page holds is gone. */
  cleared: number
  warnings: number
  errors: number
  /** A diagnostic is waiting to be read before it goes. */
  sending: boolean
}

export interface LogLine {
  seq: number
  level: 'debug' | 'info' | 'warn' | 'error'
  stamp: string
  text: string
}

declare module '../bridge/types' {
  interface Slices {
    flight_setup: FlightSetup
    safety: Safety
    video_setup: VideoSetup
    sim_setup: SimSetup
    pad: PadSetup
    pad_live: PadLive
    system: System
    log: LogCounts
  }
}
