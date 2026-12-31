import type { Act, Tone } from '../bridge/types'
import type { Step } from '../connect/types'

export interface Flag {
  name: string
  why: string
  tone: Tone
}

/** One of the 22 things the core looks at. */
export interface Check {
  id: string
  title: string
  value: string
  why: string
  action: string
  tone: Tone
  flags: Flag[]
}

export type Move = 'rollRight' | 'rollLeft' | 'pitchUp' | 'pitchDown' | 'yawRight' | 'yawLeft'

export interface Channel {
  name: string
  /** What the switch does, for the AUX channels. */
  does: string
  us: number
  /** How far it has gone with the link up. Null until then. */
  min: number | null
  max: number | null
}

/** What a finished failsafe check saw of one thing. Not seen is not wrong. */
export interface Evidence {
  label: string
  detail: string
  state: 'seen' | 'missing' | 'wrong'
}

export interface Log {
  index: number
  bytes: number
  date: string | null
  volts: number | null
}

export interface Bench {
  board: string | null
  firmware: string | null
  /** The cable is out and the board is expected back. */
  waiting: string | null
  statusStalled: boolean
  /** Degrees. `turn` is the heading since it was plugged in. */
  attitude: { roll: number; pitch: number; yaw: number; turn: number } | null
  /** The automatic level check, separate from the live attitude. */
  level: {
    state: 'checking' | 'blocked' | 'ready' | 'level' | 'pending' | 'verified' | 'review' | 'unknown'
    detail: string
    roll: number | null
    pitch: number | null
    ticket: string | null
  }
  verdict: string
  tone: Tone
  review: Check[]
  good: Check[]
  skipped: Check[]
  power: {
    cells: number | null
    /** Null also when the board does not measure them. */
    volts: number | null
    amps: number | null
    /** Seconds, only once the battery figures are old. */
    age: number | null
    load: number | null
    celsius: number | null
  }
  axes: {
    state: 'idle' | 'running' | 'done'
    interrupted: boolean
    /** The movement being asked for. */
    move: Move | null
    stage: 'center' | 'move' | 'hold' | 'reverse' | 'cross'
    index: number
    degrees: number
    target: number
    seconds: number
    /** Signed turn back to the original heading between the two yaw steps. */
    homeTurn: number
    peaks: number[]
    prompt: string | null
    progress: number | null
    passed: number
    steps: Step[]
    start: Act
  }
  rc: {
    channels: Channel[]
    /** Unknown when the board has not reported its current link state. */
    lost: boolean | null
    mode: number
    /** How far each stick has gone and how it sits once let go. */
    sticks: { label: string; detail: string }[]
    alerts: string[]
    /** How many reads those figures rest on. */
    quality: string | null
  }
  failsafe: {
    state: 'idle' | 'running' | 'passed' | 'failed' | 'unsure'
    title: string
    detail: string
    tone: Tone
    /** What to do. Empty once it ends. */
    steps: Step[]
    /** What was seen and what was not. Empty until it ends. */
    evidence: Evidence[]
    start: Act
  }
  blackbox: {
    /** Null until the board has said whether it has the chip. */
    supported: boolean | null
    used: number | null
    total: number | null
    state: 'idle' | 'downloading' | 'done' | 'cancelled' | 'failed'
    done: number
    size: number
    message: string
    file: string | null
    sha: string | null
    logs: Log[]
    start: Act
  }
  update: { note: string; tone: Tone; busy: boolean }
  report: Act
  reads: string
}

/** The pad read as for an ELRS radio. Null while the sticks are going out. */
export type StickTest = {
  pad: {
    left: [number, number]
    right: [number, number]
    /** Percent that would be sent, with the normal curve and with the ANGLE one. */
    axes: { name: string; plain: number; angle: number }[]
    lb: boolean
    rb: boolean
  } | null
} | null

declare module '../bridge/types' {
  interface Slices {
    bench: Bench
    sticks: StickTest
  }
}
