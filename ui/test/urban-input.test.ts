import { describe, expect, it } from 'vitest'
import type { CameraPadSample } from '../src/bridge/types'
import { axes } from '../src/maps/CameraPad'
import {
  type CameraControl,
  controllerAxes,
  PAD_TTL,
  type Pads,
  readController,
  toggleController,
} from '../src/maps/flyby-motion'
import { GAS, keysOf, pushOf, type UrbanAxes, urbanInput } from '../src/maps/urban-input'

// The simulator starts here: the level hover of a fresh pack, before the throttle curve.
const HOVER = 0.255429258
const RATES = [10, 30, 60, 120, 200]
type Input = ReturnType<typeof urbanInput>

/** Feed the gas back for some seconds, as the simulator does. */
function fly(input: Input, seconds: number, gas = HOVER, pads?: Pads, hz = 60): UrbanAxes {
  let out: UrbanAxes = [0, gas, 0, 0]
  for (let i = 0; i < Math.round(seconds * hz); i++) {
    const next = input.read(1 / hz, out[GAS], pads)
    if (!next) throw new Error(`Refused step ${i}`)
    out = next
  }
  return out
}

function press(input: Input, ...names: string[]) {
  for (const name of names) {
    const push = pushOf(name, 2)
    if (!push) throw new Error(`${name} does nothing`)
    input.press(name, push)
  }
  return input
}

const sticks = ([x, y]: [number, number], [u, v]: [number, number], mode: 1 | 2 = 2): Pads => ({
  mode,
  left: { x, y },
  right: { x: u, y: v },
})

describe('keys of the simulated Meteor75', () => {
  it('are the two sticks of F9, and mode 1 only swaps the vertical ones', () => {
    const both = { A: [0, -1], D: [0, 1], ArrowLeft: [2, -1], ArrowRight: [2, 1] }
    const layouts = {
      1: { ...both, S: [3, -1], W: [3, 1], ArrowDown: [1, -1], ArrowUp: [1, 1] },
      2: { ...both, S: [1, -1], W: [1, 1], ArrowDown: [3, -1], ArrowUp: [3, 1] },
    }
    for (const mode of [1, 2] as const) {
      for (const [name, [axis, way]] of Object.entries(layouts[mode])) {
        expect(pushOf(name, mode), `${name} in mode ${mode}`).toEqual({ axis, way })
      }
      // The footer draws the keys from the same table that flies.
      expect(Object.values(keysOf(mode)).flat().sort()).toEqual(Object.keys(layouts[mode]).sort())
    }
  })

  it('leave every other key alone', () => {
    for (const name of ['Escape', 'Enter', 'Space', 'Tab', 'Home', 'PageUp', 'PageDown', 'Q', 'E', 'w', '']) {
      expect(pushOf(name, 1)).toBeUndefined()
      expect(pushOf(name, 2)).toBeUndefined()
    }
  })

  it('turn and bank right, climb and push forward with positive axes', () => {
    const [yaw, gas, roll, pitch] = fly(press(urbanInput(), 'D', 'W', 'ArrowRight', 'ArrowUp'), 0.2)
    expect(Math.min(yaw, roll, pitch, gas - HOVER)).toBeGreaterThan(0)
    const [left, less, over, back] = fly(press(urbanInput(), 'A', 'S', 'ArrowLeft', 'ArrowDown'), 0.2)
    expect(Math.max(left, over, back, less - HOVER)).toBeLessThan(0)
    expect([left, over, back]).toEqual([-yaw, -roll, -pitch])
  })
})

describe('gas', () => {
  it.each([0, HOVER, 1 / 3, 1])('stays at exactly %f while nobody touches it', (gas) => {
    expect(fly(urbanInput(), 20, gas)).toEqual([0, gas, 0, 0])
    expect(fly(urbanInput(), 20, gas, sticks([0.1, -0.1], [-0.1, 0.1]))).toEqual([0, gas, 0, 0])
  })

  it.each(RATES)('moves by little more than half a point with a tap at %i Hz', (hz) => {
    // 100 ms, the shortest press that is a whole number of steps at every rate.
    expect(fly(press(urbanInput(), 'W'), 0.1, HOVER, undefined, hz)[GAS] - HOVER).toBeCloseTo(0.00625, 10)
    expect(fly(press(urbanInput(), 'S'), 0.1, HOVER, undefined, hz)[GAS] - HOVER).toBeCloseTo(-0.0071875, 10)
  })

  it.each(RATES)('takes 0.8 s to reach the rates of F9 at %i Hz', (hz) => {
    const input = press(urbanInput(), 'W')
    const soon = fly(input, 0.8, 0.1, undefined, hz)[GAS]
    expect(soon - 0.1).toBeCloseTo(0.085, 10)
    expect(fly(input, 1, soon, undefined, hz)[GAS] - soon).toBeCloseTo(0.2, 10)
    const cut = press(urbanInput(), 'S')
    const late = fly(cut, 0.8, 0.9, undefined, hz)[GAS]
    expect(fly(cut, 1, late, undefined, hz)[GAS] - late).toBeCloseTo(-0.35, 10)
  })

  it('stays where it is let go', () => {
    const input = press(urbanInput(), 'W')
    const gas = fly(input, 0.5)[GAS]
    input.release('W')
    expect(fly(input, 10, gas)).toEqual([0, gas, 0, 0])
  })

  it('stops at both ends and leaves them at once', () => {
    const up = press(urbanInput(), 'W')
    expect(fly(up, 10)[GAS]).toBe(1)
    up.release('W')
    expect(fly(press(up, 'S'), 0.1, 1)[GAS]).toBeLessThan(0.995)
    const down = press(urbanInput(), 'S')
    expect(fly(down, 10)[GAS]).toBe(0)
    down.release('S')
    expect(fly(press(down, 'W'), 0.1, 0)[GAS]).toBeGreaterThan(0.005)
  })

  it('counts once a tap that begins and ends between two steps', () => {
    const input = press(urbanInput(), 'W')
    input.release('W')
    const after = input.read(0.005, HOVER)
    expect(after?.[GAS]).toBeCloseTo(HOVER + 0.005, 4)
    expect(input.read(0.005, HOVER)).toEqual([0, HOVER, 0, 0])
  })

  it('adds up quick taps and never carries the ramp from one to the next', () => {
    const input = urbanInput()
    let gas = HOVER
    for (let i = 0; i < 8; i++) {
      gas = fly(press(input, 'W'), 0.05, gas)[GAS]
      input.release('W')
      // Half of the taps come back before the simulator takes another step.
      if (i % 2) gas = fly(input, 0.05, gas)[GAS]
    }
    expect(gas - HOVER).toBeCloseTo(8 * (0.005 + (0.2 * 0.05 ** 2) / 1.6), 10)
  })

  it('does not rise faster with a key and the button on the screen at once', () => {
    const one = press(urbanInput(), 'W')
    const both = press(urbanInput(), 'W')
    both.press(7, { axis: GAS, way: 1 })
    expect(fly(both, 1)).toEqual(fly(one, 1))
    both.release(7)
    const [, gas] = fly(both, 1, 0.3)
    expect(gas - 0.3).toBeCloseTo(0.2, 10)
  })
})

describe('soft manual throttle on the map', () => {
  it.each(RATES)('matches the symmetric ELRS response at %i Hz', (hz) => {
    for (const [travel, expected] of [
      [0.1, 0],
      [0.55, 0.0625],
      [1, 0.2],
    ] as const) {
      const up = fly(urbanInput(true), 1, HOVER, sticks([0, travel], [0, 0]), hz)[GAS]
      expect(up - HOVER).toBeCloseTo(expected, 10)
      const down = fly(urbanInput(true), 1, up, sticks([0, 0], [0, -travel], 1), hz)[GAS]
      expect(down).toBeCloseTo(HOVER, 10)
    }
    const cut = fly(urbanInput(true), 1, 0.2, sticks([0, -1], [0, 0]), hz)
    expect(cut[GAS]).toBe(0)
  })

  it.each(RATES)('integrates short and long keys symmetrically at %i Hz', (hz) => {
    const held = press(urbanInput(true), 'W')
    const gas = fly(held, 0.8, HOVER, undefined, hz)[GAS]
    expect(gas - HOVER).toBeCloseTo(0.005 + (0.2 * 0.8 * 3) / 8, 10)
    expect(fly(held, 1, gas, undefined, hz)[GAS] - gas).toBeCloseTo(0.2, 10)
    expect(fly(press(urbanInput(true), 'S'), 0.8, gas, undefined, hz)[GAS]).toBeCloseTo(HOVER, 10)
    const up = fly(press(urbanInput(true), 'W'), 0.1, HOVER, undefined, hz)[GAS]
    expect(fly(press(urbanInput(true), 'S'), 0.1, up, undefined, hz)[GAS]).toBeCloseTo(HOVER, 10)
    expect(fly(urbanInput(true), 1, up, undefined, hz)[GAS]).toBe(up)
  })
})

describe('turning and leaning with keys', () => {
  it('starts softly, stops at three quarters of the throw and returns to the centre at once', () => {
    for (const [name, axis] of [
      ['D', 0],
      ['ArrowRight', 2],
      ['ArrowUp', 3],
    ] as const) {
      const input = press(urbanInput(), name)
      const first = fly(input, 1 / 60)[axis]
      expect(first).toBeGreaterThan(0.35 * 0.75)
      expect(first).toBeLessThan(0.28)
      const later = fly(input, 0.4)[axis]
      expect(later).toBeGreaterThan(first)
      expect(later).toBeLessThan(0.75)
      expect(fly(input, 1)[axis]).toBeCloseTo(0.75, 10)
      input.release(name)
      expect(input.read(1 / 60, HOVER)).toEqual([0, HOVER, 0, 0])
    }
  })

  it('leans the same at any frame rate', () => {
    // What turns the aircraft is the area under the stick, not its last value.
    const areas = RATES.map((hz) => {
      const input = press(urbanInput(), 'ArrowLeft')
      let area = 0
      for (let i = 0; i < Math.round(1.1 * hz); i++)
        area += (input.read(1 / hz, HOVER)?.[2] ?? Number.NaN) / hz
      return area
    })
    for (const area of areas) expect(area).toBeCloseTo(areas[0] ?? Number.NaN, 10)
  })

  it('cancels opposite keys, and starts from the centre when one is let go', () => {
    const input = press(urbanInput(), 'D', 'W', 'ArrowUp')
    const [, gas] = fly(input, 1)
    press(input, 'A', 'S', 'ArrowDown')
    expect(fly(input, 1, gas)).toEqual([0, gas, 0, 0])
    for (const name of ['A', 'S', 'ArrowDown']) input.release(name)
    expect(fly(input, 0.3, gas)).toEqual(fly(press(urbanInput(), 'D', 'W', 'ArrowUp'), 0.3, gas))
  })

  it('starts from the centre when the direction changes between two steps', () => {
    const input = press(urbanInput(), 'D')
    fly(input, 2)
    input.release('D')
    const [back] = fly(press(input, 'A'), 0.1)
    expect(back).toBe(-(fly(press(urbanInput(), 'D'), 0.1)[0] ?? 0))
  })

  it('moves the four axes at once without mixing them', () => {
    const all = fly(press(urbanInput(), 'A', 'W', 'ArrowRight', 'ArrowDown'), 0.7)
    const alone = (name: string, axis: 0 | 1 | 2 | 3) => fly(press(urbanInput(), name), 0.7)[axis]
    expect(all).toEqual([alone('A', 0), alone('W', 1), alone('ArrowRight', 2), alone('ArrowDown', 3)])
  })
})

describe('touch sticks and controller', () => {
  it('have a dead zone, a straight response and three quarters of the throw', () => {
    const roll = (value: number) => fly(urbanInput(), 0.1, HOVER, sticks([0, 0], [value, 0]))[2]
    expect([roll(0), roll(0.1), roll(-0.1)]).toEqual([0, 0, 0])
    expect(roll(0.11)).toBeGreaterThan(0)
    expect(roll(0.11)).toBeLessThan(0.01)
    expect(roll(0.55)).toBeCloseTo(0.375, 10)
    expect(roll(-0.55)).toBe(-roll(0.55))
    expect([roll(1), roll(-1), roll(1.4)]).toEqual([0.75, -0.75, 0.75])
  })

  it('change the gas per second and hold it when centred', () => {
    const push = (value: number, gas: number) => fly(urbanInput(), 1, gas, sticks([0, value], [0, 0]))[GAS]
    expect(push(1, 0.3)).toBeCloseTo(0.5, 10)
    expect(push(-1, 0.6)).toBeCloseTo(0.25, 10)
    expect(push(0.55, 0.3)).toBeCloseTo(0.4, 10)
    expect(push(0.1, HOVER)).toBe(HOVER)
    expect(push(-1, 0.1)).toBe(0)
  })

  it('swap the vertical axes with the layout of the touch sticks', () => {
    const touch = { left: { pointer: 1, x: 0.4, y: 1 }, right: { pointer: 2, x: -0.4, y: -1 } }
    const [yaw, gas, roll, pitch] = fly(urbanInput(), 0.5, HOVER, axes(2, touch))
    expect([Math.sign(yaw), Math.sign(roll), pitch]).toEqual([1, -1, -0.75])
    expect(gas - HOVER).toBeCloseTo(0.1, 10)
    const first = fly(urbanInput(), 0.5, 0.5, axes(1, touch))
    expect([first[0], first[2], first[3]]).toEqual([yaw, roll, 0.75])
    expect(first[GAS] - 0.5).toBeCloseTo(-0.175, 10)
    expect(axes(2, {})).toBeUndefined()
  })

  it('add to the keys without passing the end, and opposite ones cancel', () => {
    const input = press(urbanInput(), 'ArrowRight')
    fly(input, 1)
    expect(fly(input, 0.1, HOVER, sticks([0, 0], [1, 0]))[2]).toBe(0.75)
    expect(fly(input, 0.1, HOVER, sticks([0, 0], [-1, 0]))[2]).toBeCloseTo(0, 10)
  })
})

describe('controller in the simulator', () => {
  const sample = (at: number, values: CameraPadSample['sticks'] = [0, 0, 0, 0]): CameraPadSample => ({
    at,
    generation: 1,
    slot: 0,
    sticks: values,
  })
  const pushed = (at: number) => sample(at, [1, 1, -1, -1])
  const activate = () => {
    let control = toggleController(readController(null, sample(0), 0), 0)
    for (let t = 50; t <= 250; t += 50) control = readController(control, sample(t), t)
    return control
  }
  const step = (control: CameraControl | null, now: number) =>
    urbanInput().read(0.05, HOVER, controllerAxes(control, now))

  it('does nothing until it is asked for and centred', () => {
    let control = readController(null, pushed(0), 0)
    expect(step(control, 0)).toEqual([0, HOVER, 0, 0])
    control = toggleController(control, 10)
    for (let t = 50; t <= 400; t += 50) {
      control = readController(control, pushed(t), t)
      expect(step(control, t)).toEqual([0, HOVER, 0, 0])
    }
    const flown = step(readController(activate(), pushed(300), 300), 300)
    expect(flown?.[GAS]).toBeCloseTo(HOVER + 0.01, 10)
    expect([flown?.[0], flown?.[2], flown?.[3]]).toEqual([0.75, -0.75, -0.75])
  })

  it('stops counting when its last reading expires or the controller changes', () => {
    const active = readController(activate(), pushed(300), 300)
    expect(step(active, 300 + PAD_TTL)).toEqual([0, HOVER, 0, 0])
    for (const next of [
      { ...pushed(350), slot: 1 },
      { ...pushed(350), generation: 2 },
    ]) {
      expect(step(readController(active, next, 350), 350)).toEqual([0, HOVER, 0, 0])
    }
  })
})

describe('interruptions', () => {
  it('refuses a step that is not valid without losing what is pressed', () => {
    const input = press(urbanInput(), 'W', 'D')
    input.release('W')
    for (const dt of [0, -0.01, 0.1001, 4, Number.NaN, Number.POSITIVE_INFINITY]) {
      expect(input.read(dt, HOVER)).toBeNull()
    }
    for (const gas of [-0.001, 1.001, Number.NaN, Number.POSITIVE_INFINITY]) {
      expect(input.read(0.02, gas)).toBeNull()
    }
    for (const broken of [Number.NaN, Number.POSITIVE_INFINITY, Number.NEGATIVE_INFINITY]) {
      expect(input.read(0.02, HOVER, sticks([broken, 0], [0, 0]))).toBeNull()
      expect(input.read(0.02, HOVER, sticks([0, 0], [0, broken], 1))).toBeNull()
    }
    expect(input.read(0.02, HOVER)).toEqual(press(urbanInput(), 'W', 'D').read(0.02, HOVER))
    expect(input.read(0.1, HOVER)?.[GAS]).toBe(HOVER)
  })

  it('reads nothing after it is stopped, whatever is pressed, and says it only once', () => {
    const input = press(urbanInput(), 'W', 'D')
    fly(input, 0.5)
    expect(input.stop()).toBe(true)
    expect(input.stop()).toBe(false)
    press(input, 'ArrowUp')
    expect(input.read(0.02, HOVER)).toBeNull()
    expect(input.read(0.02, HOVER, sticks([1, 1], [1, 1]))).toBeNull()
  })

  it('starts the next run with nothing held, though the finger is still on the key', () => {
    const before = press(urbanInput(), 'W', 'D')
    const [, gas] = fly(before, 0.5)
    before.stop()
    const next = urbanInput()
    expect(fly(next, 1, gas)).toEqual([0, gas, 0, 0])
    next.release('W') // the key that was down before the pause goes up now
    expect(fly(next, 1, gas)).toEqual([0, gas, 0, 0])
    expect(fly(press(next, 'W'), 0.1, gas)[GAS]).toBeGreaterThan(gas)
  })

  it('lets go of everything when asked, a tap that was waiting included, and can go on', () => {
    const input = press(urbanInput(), 'S', 'D')
    fly(input, 1, 0.8)
    press(input, 'ArrowUp')
    input.release('ArrowUp')
    input.clear()
    expect(input.read(0.02, HOVER)).toEqual([0, HOVER, 0, 0])
    input.release('S')
    expect(fly(press(input, 'S'), 0.1)).toEqual(fly(press(urbanInput(), 'S'), 0.1))
  })

  it('never gives the simulator a value it would refuse', () => {
    // A fixed sequence, so that a failure repeats.
    let seed = 7
    const random = () => {
      seed = (seed * 48271) % 2147483647
      return seed / 2147483647
    }
    const names = Object.values(keysOf(2)).flat()
    const input = urbanInput()
    const seen = { low: 1, high: 0 }
    let gas = HOVER
    for (let i = 0; i < 20_000; i++) {
      const name = names[Math.floor(random() * names.length)] ?? 'W'
      if (random() < 0.5) input.release(name)
      else if (random() < 0.3) press(input, name)
      const value = () => random() * 2.4 - 1.2
      const pads =
        random() < 0.3 ? sticks([value(), value()], [value(), value()], random() < 0.5 ? 1 : 2) : undefined
      const next = input.read(0.005 + random() * 0.095, gas, pads)
      expect(next).not.toBeNull()
      if (!next) return
      for (const axis of [0, 2, 3] as const) expect(Math.abs(next[axis])).toBeLessThanOrEqual(0.75)
      gas = next[GAS]
      seen.low = Math.min(seen.low, gas)
      seen.high = Math.max(seen.high, gas)
    }
    expect(seen).toEqual({ low: 0, high: 1 })
  })
})
