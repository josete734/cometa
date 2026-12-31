import { ask } from '../bridge/client'
import type { Tone } from '../bridge/types'
import { clock, figure } from '../lib/format'
import { msg } from '../lib/t'

/** The time as the pilot can also type it: tenths only when there are any. */
export const instant = (seconds: number) => {
  const ticks = Math.floor(seconds * 10 + 1e-6)
  const whole = clock(Math.floor(ticks / 10))
  return ticks % 10 ? `${whole}${figure(0.5, 1).charAt(1)}${ticks % 10}` : whole
}

export interface Flights {
  loading: boolean
  /** Address of the list, new each time it changes. `null` while it is first read. */
  rows: string | null
  open: boolean
  journal: {
    on: boolean
    /** Readings of the flight being recorded now. */
    recording: number | null
  }
  recovering: boolean
}

export interface Row {
  id: string
  /** Only flights that come from a file. */
  name: string | null
  /** Seconds since 1970. */
  when: number | null
  source: string
  duration: number | null
  distance: number | null
  alt: number | null
  heights: (number | null)[]
  video: boolean
  photos: number
  sightings: number
  gps: boolean
}

export type Review =
  | { state: 'loading' }
  | { state: 'failed'; message: string }
  | {
      state: 'ready'
      /** Address of the `Data` of the flight. */
      data: string
      report: boolean
      exporting: boolean
      saving: boolean
      /** Name of the last file written. */
      saved: string | null
    }

/** One reading: time, height, speed, battery, link age, distance flown, latitude, longitude, ground, volts. */
export type Sample = [
  number,
  number | null,
  number | null,
  number | null,
  number | null,
  number | null,
  number | null,
  number | null,
  number | null,
  number | null,
]

export type Cause = 'no_video' | 'no_telemetry' | 'stale_telemetry' | 'recorder_drop'
export type Kind = 'manual' | 'fire' | 'trees' | 'fauna'

export interface Photo {
  src: string
  large: string
  at: number
  kind: Kind
  model: string
  confidence: number | null
  lat: number | null
  lon: number | null
}

export interface Clip {
  from: number
  to: number
  hud: boolean
  clean: boolean
  /** Its place in the flight was guessed from the clock of the file. */
  estimated: boolean
  partial: boolean
}

export interface Data {
  name: string | null
  when: number | null
  source: string
  length: number
  distance: number | null
  alt: number | null
  speed: number | null
  battery: number | null
  samples: number
  skipped: number
  /** Sampling stride. Extrema and the final row are always included. */
  every: number
  rows: Sample[]
  altitudeRefs?: (string | null)[] | null
  /** Places of `rows` that come after a gap. */
  cuts: number[]
  /** Additional breaks in individual columns after downsampling. */
  holes?: number[][]
  trace: (number | null)[]
  events: {
    kind: Cause
    from: number
    to: number
    at: number
    includeStart?: boolean
    includeEnd?: boolean
  }[]
  truncated: boolean
  unreadable: number
  dropped: number
  clips: Clip[]
  photos: Photo[]
}

export interface Film {
  at: number
  length: number
  playing: boolean
  repeat: [number, number] | null
  speed: number
  video: 'absent' | 'flying' | 'shown' | 'error' | 'gap' | 'loading'
  why: string | null
  clip: number | null
  hud: boolean | null
  both: boolean
  warning: Cause | null
  reading: {
    datum?: string | null
    alt: number | null
    speed: number | null
    battery: number | null
    sats: number | null
    age: number | null
  } | null
  position: [number, number] | null
  heading: number | null
}

/** Takes the clock of the flight to an instant. */
export const seek = (to: number) => ask('film.seek', { to })

export const CAUSES: Record<Cause, { text: string; tone: Tone }> = {
  no_video: { text: msg('Sin vídeo en este intervalo'), tone: 'info' },
  no_telemetry: { text: msg('Intervalo sin telemetría'), tone: 'danger' },
  stale_telemetry: { text: msg('Telemetría con más de 1 s de antigüedad'), tone: 'warn' },
  recorder_drop: { text: msg('El grabador notificó fotogramas descartados'), tone: 'warn' },
}

export const KINDS: Record<Kind, string> = {
  fauna: msg('Fauna'),
  fire: msg('Incendio'),
  trees: msg('Copas'),
  manual: msg('Manual'),
}

declare module '../bridge/types' {
  interface Slices {
    flights: Flights
    review: Review
    film: Film | null
  }
}
