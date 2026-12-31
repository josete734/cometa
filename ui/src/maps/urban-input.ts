import { clamp } from '../lib/format'
import type { Pads } from './flyby-motion'

/** Yaw, roll and pitch in -1..1, positive to the right and forward. The gas is absolute, 0..1. */
export type UrbanAxes = [yaw: number, gas: number, roll: number, pitch: number]
/** One step of the simulator: `dt` in seconds and the gas so far. `null` when nobody can be flying. */
export type UrbanReader = (dt: number, gas: number) => UrbanAxes | null

type Mode = Pads['mode']
type Axis = 0 | 1 | 2 | 3
export type Push = { axis: Axis; way: 1 | -1 }
export const GAS = 1

// The classic profile descends faster. Soft uses RAISE both ways.
const RAISE = 0.2
const LOWER = 0.35
// What a tap adds. From a hover it ends up climbing at about 0.35 m/s.
const NUDGE = 0.005
const DEAD_ZONE = 0.1
// Share of the full throw. With the rates of the Meteor75, 25° of bank in Angle and 300°/s in Acro.
const REACH = 0.75
// A key is all or nothing. As in F9, it starts at 35 % and takes 0.8 s to reach the end.
const START = 0.35
const RAMP = 0.8

/** The keys that lower and raise each axis. As in F9 they are two sticks, so the mode swaps the vertical ones. */
export function keysOf(mode: Mode): Record<Axis, readonly [less: string, more: string]> {
  const left = ['S', 'W'] as const
  const right = ['ArrowDown', 'ArrowUp'] as const
  const [gas, pitch] = mode === 1 ? [right, left] : [left, right]
  return [['A', 'D'], gas, ['ArrowLeft', 'ArrowRight'], pitch]
}

export function pushOf(name: string, mode: Mode): Push | undefined {
  const keys = keysOf(mode)
  const axis = ([0, 1, 2, 3] as const).find((axis) => keys[axis].includes(name))
  return axis === undefined ? undefined : { axis, way: keys[axis][1] === name ? 1 : -1 }
}

/** Integral of a push that takes RAMP to reach 1: the size of the steps does not change where it gets. */
const pushed = (time: number) => (time < RAMP ? (time * time) / (2 * RAMP) : time - RAMP / 2)

// Integral of the soft profile's cubic stick response during a key ramp.
// Integrate the curve itself so splitting a press across frames costs nothing.
function softPush(time: number) {
  const x = Math.min(1, time / RAMP)
  return RAMP * (x ** 2 / 4 + x ** 4 / 8) + Math.max(0, time - RAMP)
}

function deflection(value: number) {
  const size = Math.min(1, Math.abs(value))
  return size <= DEAD_ZONE ? 0 : (Math.sign(value) * (size - DEAD_ZONE)) / (1 - DEAD_ZONE)
}

const centre = { x: 0, y: 0 }
/** Which way the keys push an axis, and for how many seconds. */
const idle = { way: 0, time: 0 }

/** All that is held during one run of the simulator. A pause ends the run, and the next one starts with nothing. */
export function urbanInput(soft = false) {
  const held = new Map<string | number, Push & { read?: boolean; up?: boolean }>()
  const thumbs: Record<Axis, typeof idle> = [idle, idle, idle, idle]
  let over = false

  return {
    press(id: string | number, { axis, way }: Push) {
      if (over) return
      held.set(id, { axis, way })
      thumbs[axis] = idle
    },

    /** A tap can begin and end between two steps: it waits for the next one. */
    release(id: string | number) {
      const push = held.get(id)
      if (push?.read) held.delete(id)
      else if (push) push.up = true
    },

    clear() {
      held.clear()
    },

    /** Nothing counts any more, nor what is pressed later. `true` the first time. */
    stop() {
      const first = !over
      over = true
      held.clear()
      return first
    },

    /** `pads` already says which stick has the gas. A step that is not valid changes nothing. */
    read(dt: number, gas: number, pads?: Pads): UrbanAxes | null {
      const { mode, left, right } = pads ?? { mode: 2, left: centre, right: centre }
      const sticks: UrbanAxes =
        mode === 1 ? [left.x, right.y, right.x, left.y] : [left.x, left.y, right.x, right.y]
      if (over || !(dt > 0 && dt <= 0.1 && gas >= 0 && gas <= 1) || !sticks.every(Number.isFinite))
        return null

      const ways: UrbanAxes = [0, 0, 0, 0]
      for (const [id, push] of held) {
        ways[push.axis] += push.way
        push.read = true
        if (push.up) held.delete(id)
      }
      const move = (axis: Axis) => {
        const way = Math.sign(ways[axis])
        // Letting go, or the opposite key, starts again from the centre.
        const fresh = way !== thumbs[axis].way
        const from = fresh ? 0 : thumbs[axis].time
        thumbs[axis] = { way, time: from + dt }
        const full = pushed(from + dt) - pushed(from)
        const stick = deflection(sticks[axis])
        if (axis !== GAS) return clamp(way * (START + ((1 - START) * full) / dt) + stick, -1, 1) * REACH
        const ramp = soft ? (softPush(from + dt) - softPush(from)) * RAISE : (way > 0 ? RAISE : LOWER) * full
        const rate = soft ? 0.5 * (stick + stick ** 3) * RAISE : stick * (stick > 0 ? RAISE : LOWER)
        const next = clamp(gas + way * ((fresh ? NUDGE : 0) + ramp) + rate * dt, 0, 1)
        return next < gas && next <= 1e-12 ? 0 : next
      }
      return [move(0), move(1), move(2), move(3)]
    },
  }
}
