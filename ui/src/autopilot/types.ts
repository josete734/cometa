import type { Tone } from '../bridge/types'
import type { Place } from '../map/MapView'

export type Task = 'follow' | 'watch' | 'search' | 'orbit' | 'drill'

export interface Fact {
  label: string
  value: string
}

/** Where things fall on the map. The core places all of them. */
export interface Scene {
  /** Degrees the map is turned so that «ahead» is up. */
  bearing: number
  path: Place[]
  reference: Place[]
  ring: Place[] | null
  outline: Place[] | null
  /** What the camera keeps in sight. */
  extent: Place[]
}

export interface Area {
  label: string
  sizes: { value: string; label: string }[]
  /** Empty when it is none of the three. */
  size: string
  /** Null when the shape was drawn. */
  rect: { width: number; depth: number } | null
  handles: { edge: 'width' | 'depth' | 'corner'; at: Place }[]
}

export interface Orbit {
  /** Metres from the drone to the point it goes round. */
  radius: number
  radii: number[]
  /** Seen from above, as on the map. */
  clockwise: boolean
}

export interface Draft {
  grid: [Place, Place][]
  vertices: Place[]
  cursor: Place
  /** Column and row of the cursor. */
  at: [number, number]
  status: string
  tone: Tone
  badEdges: [Place, Place][]
  badPoints: number[]
  strips: [Place, Place][]
  valid: boolean
}

export interface Plan extends Scene {
  facts: Fact[]
  warning: string | null
  /** From here it hits something; from the clearing it would not. */
  fix: 'clearing' | null
  start: Place
  /** Degrees from north: where the nose points when it starts. */
  heading: number
  /** The far mark of the manual exercise. */
  mark: Place | null
  /** Which way an orbit turns, and the point it goes round. */
  arrows: Place[][]
  centre: Place | null
  area: Area | null
  orbit: Orbit | null
  draw: Draft | null
}

/** What the vision sees of a connected aircraft. */
export interface Observed {
  picture: boolean
  rows: { label: string; text: string; tone: Tone }[]
  seen: number | null
  needsModel: boolean
}

export type IndoorRoutes = Record<
  import('../world/types').Interior,
  [import('../world/types').Vec[], import('../world/types').Vec[]]
> & { selected: import('../world/types').Interior | null }

export interface Pilot {
  rooms?: IndoorRoutes | null
  site?: import('../world/types').Site
  chart?: import('../map/style').Look['chart']
  source: 'offline' | 'simulator' | 'blocked' | 'connected'
  observed: Observed | null
  task: Task
  blocked: { why: string; fix: 'camera' | 'profile' | 'air' | null } | null
  plan: Plan | null
  /** A finished exercise is kept and can be looked at. */
  review: boolean
}

export interface Moment {
  at: number
  to: number | null
  tone: Tone
  text: string
  time: string
}

/** A pass of the search or a quarter of the orbit. */
export interface Pass {
  label: string
  time: string
  line: Place[]
  /** When it was really entered and completed. Null if that never happened. */
  from: number | null
  to: number | null
}

export interface Review extends Scene {
  task: Task
  title: string
  end: { text: string; tone: Tone }
  length: number
  /** Recorded only when the simulator triggered the scheduled loss. */
  lossAt?: number | null
  heights: number[]
  top: number
  moments: Moment[]
  facts: Fact[]
  followed: string
  passes: Pass[]
  note: string | null
}

export interface Playhead {
  at: number
  playing: boolean
  /** Times as fast as it was flown. */
  speed: number
  drone: Place
  /** Degrees from north: where the nose pointed, not where it was going. */
  heading: number
  reference: Place | null
  visitor: Place | null
  now: string
}

declare module '../bridge/types' {
  interface Slices {
    pilot: Pilot
    flown: Review | null
    playhead: Playhead | null
  }
}
