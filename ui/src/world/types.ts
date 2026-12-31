/** The camera of the simulator as the core has it: metres east, north and up. */
export interface Camera {
  at: Vec
  f: Vec
  r: Vec
  u: Vec
  /** Tangent of half the horizontal field of view. */
  tan: number
}
export type Vec = [number, number, number]

export type Site = 'woods' | 'cobre' | 'alba' | 'salina'

export type Interior = 'room' | 'loft' | 'museum' | 'garage'

export type Sky = 'day' | 'front' | 'mist' | 'rain'

export interface Pose extends Camera {
  sky?: Sky
  site?: Site
  drone: Vec
  /** East, north, heading (clockwise from north) and steps taken. */
  walker: [number, number, number, number] | null
  /** Simulation time, in seconds. Stands still when the pilot pauses. */
  time?: number
  /** Visual phase of clouds, foliage and propellers before the first command. */
  preflight?: number
  wind?: boolean
  /** Local wind in east, north and up metres per second. */
  air?: Vec
  workshop?: boolean
  interior?: Interior
  /** The camera on board is the one of a whoop: a fisheye. */
  whoop?: boolean
  /** One generation per restart, one sequence number per update. */
  epoch?: number
  seq?: number
  /** Sequence at the start of the command awaiting its first rendered image. */
  gesture?: number | null
  /** Optional fixed pilot view. Flight, overlays and the onboard camera remain in ENU. */
  observer?: {
    eye: Vec
    /** Yaw clockwise from north, pitch nose up, roll right down, in degrees. */
    angles: Vec
    whoop: boolean
    /** Rear right, front right, rear left, front left, in revolutions per second. */
    shafts: [number, number, number, number]
    floor: number
  } | null
}

/** Lower and upper corners in metres, then the material from demo_workshop.rs. */
export type WorkshopBox = [number, number, number, number, number, number, number]

/** The simulator's camera is on screen and the page may draw it. */
export interface Scene {
  site?: Site
  version: string
  quality: number
  /** The core needs the pixels back: detection or a stream. */
  readback: boolean
  fast: boolean
  /** Milliseconds between two pictures, more or less: the closest number of refreshes. */
  rest: number
}

declare module '../bridge/types' {
  interface Slices {
    scene: Scene | null
    pose: Pose | null
  }
}
