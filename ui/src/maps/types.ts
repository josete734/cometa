import type { Tone } from '../bridge/types'
import type { Place } from '../map/MapView'

export interface Named {
  id: 'drone' | 'pilot' | 'home' | 'encinar'
  name: string
  at: Place | null
  /** How far from the pilot (from them, how rough their position is), or why there is nowhere to go. */
  detail: string | null
  /** Only the last position of a drone that is gone: seconds since 1970, and metres. */
  when?: number | null
  height?: number
}

export interface Saved {
  id: string
  kind: 'spain' | 'streets' | 'photo' | 'relief' | 'surface'
  layer: 'aerial' | 'topo' | 'forest' | null
  zoom: number | null
  sheets: number | null
  /** Ground covered by a pixel of the photo. */
  metres: number | null
  /** `YYYY-MM-DD` */
  date: string | null
  bytes: number
  bounds: [Place, Place]
  /** A point on a saved sheet, even in a ring-shaped collection. */
  anchor: Place
  /** Nearby town from the offline catalogue. The anchor stays authoritative. */
  near: string | null
  /** From you to the anchor, when your position is known. */
  away: string | null
}

export interface Library {
  canRehearse: boolean
  places: Named[]
  /** `null` while the folder is being read. */
  saved: Saved[] | null
  exporting: string | null
  /** A download is under way: nothing can be deleted. */
  busy: boolean
}

export type Found = { name: string } & ({ at: Place } | { bounds: [Place, Place] })

export type Part = 'streets' | 'aerial' | 'topo' | 'relief' | 'surface'

export interface Choice {
  reach: 'view' | 'route' | 'spain'
  center?: Place
  streets: boolean
  aerial: boolean
  topo: boolean
  relief: boolean
  /** The 3D preset never opts in. Only offered for small pinned areas. */
  surface?: boolean
  /** 0…2 */
  detail: number
  /** The rare ones: `null` is whatever the level of detail says. */
  px: number | null
  png: boolean
  cell_m: number | null
  relief_zoom: number | null
  street_zoom: number | null
}

export interface Download {
  choice: Choice
  centered: { bounds: [Place, Place]; metres: number } | null
  /** Points of the route of the plan; under two there is no route. */
  route: number
  corridor: Place[]
  parts: { part: Part; bytes: number | null; have: boolean; why: string | null }[]
  /** The sizes answer what is chosen now; otherwise they are the previous ones. */
  ready: boolean
  total: number
  free: number | null
  fits: boolean
  with: { streetZoom: number; reliefZoom: number; cell: number; px: number; metres: number }
  job: { part: Part; value: number; bytes: number; of: number; stopping: boolean } | null
  done: { part: Part; why: string | null }[] | null
}

export interface ZoneHit {
  title: string
  layer: number
  kind: string
  group: string
  limits: string
  reason: string
  message: string
  contact: string
  active: boolean
}

export interface Here {
  at: Place
  coords: string
  from: string | null
  looking: boolean
  /** Ground height in metres above sea level, or `null` without relief data. */
  height: number | null
  zones:
    | null
    | { data: false }
    | { data: true; title: string; tone: Tone; hits: ZoneHit[]; more: number; date: string | null }
  wind: {
    wind: { text: string; from: number | null; aloft: string | null; tone: Tone } | null
    why: string | null
  }
}

export interface Airspace {
  zones: {
    loading: boolean
    updating: boolean
    error: string | null
    data: {
      updated: string | null
      downloaded: string | null
      days: number | null
      old: boolean
      /** Aeronautical, urban and infrastructure. */
      counts: [number, number, number]
      discarded: number
    } | null
    overlay: string | null
  }
  pilot: {
    fix: string | null
    status: string
    searching: boolean
    port: string
    windows: boolean
    ip: boolean
    canSearch: boolean
  }
  weather: {
    demo: boolean
    wind: { text: string; from: number | null; aloft: string | null; tone: Tone } | null
    loading: boolean
    error: string | null
    place: string | null
    located: boolean
    /** Only a Neo link can have the takeoff held by the wind. */
    neo: boolean
  }
  traffic: {
    demo: boolean
    status: { text: string; tone: Tone }
    url: string
    cloud: boolean
    hasKey: boolean
  }
}

export type Traffic = {
  seen: {
    id: string
    at: Place
    turn: number | null
    name: string
    height: string
    distance: string | null
    near: boolean
  }[]
  total: number
} | null

declare module '../bridge/types' {
  interface Slices {
    maps: Library
    download: Download
    here: Here | null
    airspace: Airspace
    traffic: Traffic
  }
}
