import type { Act, Notice, Tone } from '../bridge/types'
import type { Option } from '../kit/controls'

export type Family = 'neo' | 'fpv' | 'usb' | 'mav' | 'sim'

export interface Step {
  label: string
  detail: string
  state: 'todo' | 'now' | 'done' | 'failed'
}

/** The HDMI grabber: the picture of the goggles, next to any link. */
export interface Grabber {
  devices: Option<string>[]
  device: string
  open: boolean
  can: boolean
  note: string
  tone: Tone
  /** Windows without a list: the name, written by hand. */
  manual: string | null
}

export interface Connect {
  /** What the pilot is looking at; it starts on the last one used. */
  family: Family
  stage: 'idle' | 'connecting' | 'live' | 'closing' | 'error'
  /** Under the name: what it is, or how the link is. */
  note: string
  tone: Tone
  /** The white button. Null while the bench is being read: its page is this one. */
  go: Act | null
  /** Cancel while connecting, disconnect afterwards. */
  stop: Act | null
  steps: Step[]
  problem: Notice | null
  /** Other ways in when the usual one has failed. */
  offers: { does: 'connect.repair' | 'connect.udp' | 'connect.dismiss' | 'connect.release'; label: string }[]
  neo: { ssid: string; hasKey: boolean }
  fpv: {
    ports: Option<string>[]
    port: string
    searching: boolean
    channel: string
    channels: Option<string>[]
    baud: string
    bauds: Option<string>[]
    /** The softer curve for ANGLE. Null while it cannot be chosen. */
    angle: boolean | null
    soft: boolean | null
    reach: [number, number] | null
    /** Roll and pitch at rest, to see that both sides agree on what is level. */
    level: [number, number] | null
  }
  video: Grabber
  mav: { endpoint: string; presets: Option<string>[]; note: string; tone: Tone }
  /** `open`: the board is being read and the page of the bench takes over. */
  usb: { open: boolean; ports: Option<string>[]; port: string }
  sim: { craft: string; crafts: { value: string; label: string; detail: string }[] }
}

declare module '../bridge/types' {
  interface Slices {
    connect: Connect
  }
}
