import type { Tone } from '../../bridge/types'

/** One point of the plan, as the selected one is shown. */
export interface Waypoint {
  index: number
  lat: number
  lon: number
  alt: number
  /** Seconds it waits there. */
  hold: number
  photo: boolean
}

export type Terrain = 'empty' | 'computing' | 'example' | 'none' | 'error' | 'partial' | 'checked'

export interface Plan {
  /** Goes up with every change to the points: they are fetched again. */
  rev: number
  id: string
  name: string
  count: number
  distance: number
  seconds: number
  highest: number
  speed: number
  /** Height of the next point. */
  alt: number
  margin: number
  spacing: number
  heading: number
  selected: Waypoint | null
  dirty: boolean
  saved: boolean
  /** A change that waits for a yes. */
  ask: 'discard' | 'clear' | 'grid' | null
  plans: { id: string; name: string; count: number }[]
  terrain: Terrain
  terrainRev: number
  surveyRev: number
  /** Legs under the margin. */
  low: number
  worst: { point: number; clearance: number } | null
  fromHome: boolean
  upload: 'sending' | 'other' | 'ready' | 'position' | 'blocked'
  /** What is about to be sent, until it is sent or left. */
  review: {
    id: number
    zones: { state: string; tone: Tone; names: string[]; more: number; age: number | null }
    photos: number
    /** Points beyond the geofence of Cometa, by height alone without a take-off point. */
    fence: { out: number; far: number; high: number; lands: boolean }
  } | null
}

/** Longitude, latitude, height, wait and photo of every point. */
export type Route = [number, number, number, number, boolean][]

export interface Profile {
  rev: number
  dist: number[]
  ground: (number | null)[]
  route: (number | null)[]
  low: boolean[]
  at: [number, number][]
  lowPoints: number[]
}

/** A saved sheet: one square picture of the ground. */
export interface Sheet {
  id: string
  layer: 'aerial' | 'topo' | 'forest'
  corners: [[number, number], [number, number], [number, number], [number, number]]
  /** Side on the ground. */
  metres: number
  perPixel: number
  date: number | null
  /** Only the mock gives one: the page builds the address from the id. */
  url?: string
}

export interface Compare {
  a: string | null
  b: string | null
  /** Where the curtain is, 5…95 from the left. */
  split: number
  sheets: Sheet[]
}

export interface Forest {
  busy: boolean
  /** The aerial photos. */
  sheets: Sheet[]
  result: {
    sheet: Sheet
    fraction: number
    area: number
    green: number
    total: number
    cell: number
  } | null
  /** False until the maps folder has been read. */
  read: boolean
}

declare module '../../bridge/types' {
  interface Slices {
    plan: Plan
    compare: Compare
    forest: Forest
  }
}
