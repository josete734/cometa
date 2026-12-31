import { describe, expect, it, vi } from 'vitest'
import { leaving, linked, setSlice, slice } from '../src/bridge/client'
import type { CameraPadSample, Flight, View } from '../src/bridge/types'
import { axes, cameraReady } from '../src/maps/CameraPad'
import type { Direction } from '../src/maps/flyby-camera'
import {
  type CameraControl,
  cameraSpeed,
  controllerAxes,
  drift,
  freshPad,
  type Motion,
  moving,
  PAD_TTL,
  type Pads,
  readController,
  resting,
  toggleController,
} from '../src/maps/flyby-motion'

const start = resting({ at: [0, 0], height: 35, bearing: 0 })
const keys = (...held: Direction[]) => new Set(held)
const idle = keys()

function run(from: Motion, held: Set<Direction>, seconds: number, hz = 60, pads?: Pads) {
  let eye = from
  for (let i = 0; i < Math.round(seconds * hz); i++) eye = drift(eye, held, 1 / hz, pads)
  return eye
}

describe('precision camera', () => {
  const slow = (initial: Motion, held: Set<Direction>, seconds: number, hz = 60, pads?: Pads) => {
    let eye = initial
    for (let i = 0; i < Math.round(seconds * hz); i++) eye = drift(eye, held, 1 / hz, pads, true)
    return eye
  }
  it('leans only under acceleration, levels in cruise and brakes in 0.9 m', () => {
    const accelerating = slow(start, keys('forward'), 0.2)
    expect(accelerating.tilt).toBeLessThan(0)
    expect(accelerating.speed).toBeCloseTo(1)
    const cruise = slow(accelerating, keys('forward'), 1)
    expect(cruise.speed).toBe(cameraSpeed(true))
    expect(cruise.tilt).toBe(0)
    const braking = slow(cruise, idle, 0.2)
    expect(braking.tilt).toBeGreaterThan(0)
    const stopped = slow(braking, idle, 1)
    expect(stopped).toEqual(resting(stopped))
    expect((stopped.at[1] - cruise.at[1]) * 111320).toBeCloseTo(0.9, 3)
    expect(cameraSpeed(false)).toBe(12)
  })

  it('keeps the same speed limits with both stick layouts and across frame rates', () => {
    for (const hz of [30, 60, 120]) {
      const manual = slow(start, keys('forward', 'east', 'rise', 'right'), 1, hz)
      expect(manual.speed).toBeCloseTo(3)
      expect(manual.climb).toBeCloseTo(2)
      expect(manual.turn).toBeCloseTo(30)
      for (const mode of [1, 2] as const) {
        const up = { x: 0, y: 1 }
        expect(slow(start, idle, 1, hz, { mode, left: up, right: up })).toEqual(
          slow(start, keys('forward', 'rise'), 1, hz),
        )
        // Each physical stick has a circular range, even when both axes read 1.
        const shot = slow(start, idle, 1, hz, { mode, left: { x: 1, y: 1 }, right: { x: 1, y: 1 } })
        expect(shot.speed).toBeCloseTo(3)
        expect(shot.climb).toBeCloseTo(Math.SQRT2)
        expect(shot.turn).toBeCloseTo(30 / Math.SQRT2)
      }
      expect(drift(manual, keys('forward'), 1, undefined, true)).toEqual(resting(manual))
      expect(slow(start, keys('east'), 0.2, hz).roll).toBeGreaterThan(0)
    }
  })
})

describe('free map camera motion', () => {
  it('rests indefinitely and opposing controls cancel without moving the original pose', () => {
    const opposed = keys('forward', 'back', 'east', 'west', 'rise', 'sink', 'left', 'right')
    expect(drift(start, opposed, 0.1)).toEqual(start)
    expect(run(start, idle, 20)).toBe(start)
    expect(moving(start)).toBe(false)
    drift(start, keys('forward'), 0.1)
    expect(start.at).toEqual([0, 0])
    expect(start.speed).toBe(0)
  })

  it('gives a 100 ms tap a small step, coasts briefly, then stops exactly', () => {
    const tap = drift(start, keys('forward', 'rise', 'right'), 0.1)
    const coasting = drift(tap, idle, 0.05)
    expect(tap.speed).toBeGreaterThan(0)
    expect(tap.speed).toBeLessThan(12)
    expect(coasting.speed).toBeLessThan(tap.speed)
    expect(coasting.at[1]).toBeGreaterThan(tap.at[1])
    expect(coasting.bearing).toBeGreaterThan(tap.bearing)
    expect(moving(coasting)).toBe(true)
    const stopped = run(coasting, idle, 0.5)
    expect(stopped.at[1] * 111320).toBeCloseTo(0.4, 1)
    expect(stopped.height).toBeCloseTo(35.3)
    expect(stopped.bearing).toBeCloseTo(3.25)
    expect(stopped).toEqual(resting(stopped))
    expect(run(stopped, idle, 3)).toBe(stopped)
  })

  it('bounds diagonal speed and the change in velocity even when reversing', () => {
    const cruise = run(start, keys('forward', 'east', 'rise'), 1)
    expect(cruise.speed).toBeCloseTo(12)
    expect(cruise.east).toBeCloseTo(cruise.north)
    expect(cruise.climb).toBe(9)
    expect(cruise.roll).toBeGreaterThan(0)
    expect(cruise.tilt).toBeLessThan(0)
    const reverse = keys('back', 'west', 'sink')
    const first = drift(cruise, reverse, 1 / 120)
    expect(Math.hypot(first.east - cruise.east, first.north - cruise.north)).toBeCloseTo(36 / 120)
    expect(first.at[0]).toBeGreaterThan(cruise.at[0])
    const back = run(first, reverse, 1)
    expect(back.east).toBeCloseTo(-cruise.east)
    expect(back.north).toBeCloseTo(-cruise.north)
    expect(back.climb).toBe(-9)
    expect(back.roll).toBeLessThan(0)
    expect(back.tilt).toBeGreaterThan(0)
  })

  it('brakes from cruise in 0.4 seconds and can cancel the coast on blur', () => {
    const cruise = run(start, keys('forward'), 1)
    const halfway = drift(cruise, idle, 0.2)
    expect(halfway.speed).toBeCloseTo(6)
    const stopped = drift(halfway, idle, 0.2)
    expect(moving(stopped)).toBe(false)
    expect((stopped.at[1] - cruise.at[1]) * 111320).toBeCloseTo(2.4)
    const reset = resting(halfway)
    expect(reset.at).toEqual(halfway.at)
    expect(drift(reset, idle, 0.1)).toBe(reset)
  })

  it('turns smoothly through north and carries the old velocity in map coordinates', () => {
    const north = run(start, keys('forward'), 1)
    const turn = drift(north, keys('left'), 0.1)
    expect(turn.turn).toBeCloseTo(-32.5)
    expect(turn.bearing).toBeCloseTo(358.375)
    expect(turn.roll).toBeLessThan(0)
    expect(turn.east).toBe(0)
    expect(turn.north).toBeGreaterThan(0)
    const right = run(turn, keys('right', 'forward'), 1.5)
    expect(right.turn).toBe(65)
    expect(right.bearing).toBeGreaterThan(60)
    expect(right.east).toBeGreaterThan(right.north)
    expect(right.roll).toBeGreaterThan(0)
    expect(right.roll).toBeLessThanOrEqual(8)
  })

  it('uses the heading for both axes and scales longitude with latitude', () => {
    const facingEast = resting({ at: [0, 60], height: 35, bearing: -270 })
    const east = run(facingEast, keys('forward'), 1)
    const south = run(facingEast, keys('east'), 1)
    expect(east.bearing).toBe(90)
    expect(east.at[0] * 111320).toBeCloseTo(20)
    expect(south.at[1]).toBeCloseTo(60 - 10 / 111320, 9)
    expect(south.at[0]).toBe(0)
  })

  it('stops at the map and height limits and can slide or move away immediately', () => {
    const corner = resting({ at: [179.99999, 84.99999], height: 179.9, bearing: 0 })
    const edge = run(corner, keys('forward', 'east', 'rise'), 1)
    expect(edge.at).toEqual([180, 85])
    expect(edge.height).toBe(180)
    expect(moving(edge)).toBe(false)
    const sliding = drift(edge, keys('forward', 'west', 'sink'), 0.1)
    expect(sliding.at[0]).toBeLessThan(180)
    expect(sliding.at[1]).toBe(85)
    expect(sliding.height).toBeLessThan(180)
    const opposite = resting({ at: [-180, -85], height: 2, bearing: 270 })
    expect(run(opposite, keys('forward', 'sink'), 1)).toEqual(opposite)
  })

  it.each([30, 60, 120])('stays at street level after a stop at %i Hz', (hz) => {
    const low = run(start, keys('sink'), 6, hz)
    expect(low.height).toBe(2)
    expect(moving(low)).toBe(false)
    expect(resting(low)).toEqual(low)
    const along = drift(low, keys('sink', 'forward'), 0.1, undefined, true)
    expect(along.height).toBe(2)
    expect(along.at[1]).toBeGreaterThan(low.at[1])
    expect(drift(along, keys('rise'), 0.1).height).toBeGreaterThan(2)
  })

  it('subdivides slow frames and never replays controls after a long pause', () => {
    const held = keys('forward', 'right', 'rise')
    const slow = drift(start, held, 0.2)
    expect(slow).toEqual(run(start, held, 0.2, 120))
    for (const seconds of [0, -0.5, Number.NaN]) expect(drift(slow, held, seconds)).toBe(slow)
    expect(drift(slow, held, 0.35)).toEqual(drift(slow, held, 0.25))
    expect(drift(slow, held, 10)).toEqual(resting(slow))
  })

  it('follows the same arc at 30, 60 and 120 Hz including a tap and braking', () => {
    const arc = (hz: number) => {
      const tap = run(start, keys('east'), 0.1, hz)
      const bend = run(tap, keys('forward', 'right', 'rise'), 1.5, hz)
      const coast = run(bend, idle, 0.1, hz)
      const stop = run(coast, idle, 1, hz)
      return { tap, bend, coast, stop }
    }
    expect(arc(30)).toEqual(arc(120))
    expect(arc(60)).toEqual(arc(120))
  })
})

describe('optional controller in the free map camera', () => {
  const sample = (at: number, sticks: CameraPadSample['sticks'] = [0, 0, 0, 0]): CameraPadSample => ({
    at,
    generation: 1,
    slot: 0,
    sticks,
  })
  const push = (at: number) => sample(at, [0, 1, 0, -1])
  const activate = () => {
    let control = toggleController(readController(null, push(0), 0), 0)
    for (let t = 50; t <= 250; t += 50) control = readController(control, sample(t), t)
    expect(control?.state).toBe('active')
    return control
  }

  it('checks focus, the current page and connection again before moving', () => {
    let focus = true
    const page = { hidden: false, hasFocus: () => focus }
    const prior = {
      view: slice('view').peek(),
      flight: slice('flight').peek(),
      maps: slice('maps').peek(),
      linked: linked.peek(),
      leaving: leaving.peek(),
    }
    const off = { source: 'none', link: { stage: 'off' }, flying: false } as Flight
    const maps = { canRehearse: true, places: [], saved: null, exporting: null, busy: false }
    vi.stubGlobal('document', page)
    try {
      linked.value = true
      leaving.value = false
      setSlice('maps', maps)
      setSlice('view', { page: 'maps' } as View)
      setSlice('flight', off)
      expect(cameraReady()).toBe(true)
      focus = false
      expect(cameraReady()).toBe(false)
      focus = true
      page.hidden = true
      expect(cameraReady()).toBe(false)
      page.hidden = false
      linked.value = false
      expect(cameraReady()).toBe(false)
      linked.value = true
      leaving.value = true
      expect(cameraReady()).toBe(false)
      leaving.value = false
      setSlice('view', { page: 'connect' } as View)
      expect(cameraReady()).toBe(false)
      setSlice('view', { page: 'maps' } as View)
      setSlice('maps', { ...maps, canRehearse: false })
      expect(cameraReady()).toBe(false)
      setSlice('maps', maps)
      expect(cameraReady()).toBe(true)
      setSlice('flight', { ...off, link: { ...off.link, stage: 'connecting' } })
      expect(cameraReady()).toBe(false)
    } finally {
      vi.unstubAllGlobals()
      setSlice('view', prior.view)
      setSlice('flight', prior.flight)
      setSlice('maps', prior.maps)
      linked.value = prior.linked
      leaving.value = prior.leaving
    }
  })

  it('requires a press and a continuous neutral interval after that press', () => {
    let control: CameraControl | null = null
    for (let t = 0; t <= 500; t += 50) control = readController(control, push(t), t)
    expect(control?.state).toBe('off')
    expect(controllerAxes(control, 500)).toBeUndefined()
    control = toggleController(control, 520)
    control = readController(control, sample(510), 530) // queued before the click
    expect(control?.centred).toBeUndefined()
    control = readController(control, sample(550), 550)
    control = readController(control, sample(700), 700)
    expect(control?.state).toBe('neutral')
    control = readController(control, sample(720, [0.06, 0.06, 0, 0]), 720)
    expect(control?.centred).toBeUndefined() // outside the radial dead zone
    expect(controllerAxes(control, 720)).toBeUndefined()
    const justInside = sample(750, [0.08, 0, 0, 0.08])
    control = readController(control, justInside, 750)
    control = readController(control, justInside, 929)
    expect(control?.state).toBe('neutral')
    control = readController(control, sample(930), 930)
    expect(control?.state).toBe('active')
    expect(controllerAxes(control, 930)).toBeUndefined()
    expect(toggleController(control, 930)?.state).toBe('off')
  })

  it('uses the assigned controller axes independently of the touch layout', () => {
    const control = readController(activate(), push(300), 305)
    const physical = controllerAxes(control, 310)
    const touches = { left: { pointer: 1, x: 0, y: 1 }, right: { pointer: 2, x: 0, y: -1 } }
    expect(drift(start, idle, 0.1, physical)).toEqual(drift(start, keys('back', 'rise'), 0.1))
    expect(drift(start, keys('forward', 'sink'), 0.1, physical)).toBe(start)
    expect(drift(start, idle, 0.1, axes(1, touches))).toEqual(drift(start, keys('forward', 'sink'), 0.1))
    expect(drift(start, idle, 0.1, axes(2, touches))).toEqual(drift(start, keys('back', 'rise'), 0.1))
    expect(controllerAxes(control, 320)).toEqual(physical)
    const turned = readController(control, sample(350, [-1, 0, 1, 0]), 350)
    expect(drift(start, idle, 0.1, controllerAxes(turned, 350))).toEqual(
      drift(start, keys('left', 'east'), 0.1),
    )
  })

  it('never restores permission on return, reconnection, a new slot or a reader change', () => {
    const active = readController(activate(), push(300), 300)
    const resumed = push(350)
    for (const next of [
      readController(null, resumed, 350), // new free camera or focus restored
      readController(readController(active, null, 325), resumed, 350),
      readController(active, { ...resumed, slot: 1 }, 350),
      readController(active, { ...resumed, generation: 2 }, 350),
      readController(active, push(280), 350),
      readController(active, sample(300), 350), // conflicting readings with the same timestamp
      readController(active, push(300 + PAD_TTL), 300 + PAD_TTL),
    ]) {
      expect(next?.state).toBe('off')
      expect(controllerAxes(next, 350)).toBeUndefined()
    }
  })

  it('expires even a held stick and never renews from an old or repeated reading', () => {
    const active = readController(activate(), push(300), 300)
    const repeated = readController(active, push(300), 300 + PAD_TTL - 1)
    expect(repeated).toBe(active)
    expect(controllerAxes(repeated, 300 + PAD_TTL - 1)).toBeDefined()
    expect(controllerAxes(repeated, 300 + PAD_TTL)).toBeUndefined()
    expect(toggleController(repeated, 300 + PAD_TTL)).toBeNull()
    expect(readController(active, push(300), 300 + PAD_TTL)).toBeNull()
    expect(toggleController(null, 300)).toBeNull()
  })

  it.each([1, 16, 20])('allows a %i ms clock lead without extending the 250 ms deadline', (skew) => {
    expect(freshPad(sample(1000 + skew), 1000)).toBe(true)
    let control = toggleController(readController(null, push(1000 + skew), 1000), 1000)
    control = readController(control, sample(1050 + skew), 1050)
    control = readController(control, sample(1229 + skew), 1229)
    expect(control?.state).toBe('neutral')
    control = readController(control, sample(1230 + skew), 1230)
    expect(control?.state).toBe('active')
    const active = readController(control, push(1300 + skew), 1300)
    expect(controllerAxes(active, 1300)).toBeDefined()
    expect(readController(active, push(1300 + skew - 1), 1301)?.state).toBe('off')
    expect(readController(active, push(1300 + skew), 1500)).toBe(active)
    expect(controllerAxes(active, 1549)).toBeDefined()
    expect(controllerAxes(active, 1550)).toBeUndefined()
    expect(readController(active, push(1300 + skew), 1550)).toBeNull()
    expect(readController(active, push(1550 + skew), 1550)?.state).toBe('off')
    expect(toggleController(active, 1550)).toBeNull()
  })

  it('does not count the clock lead itself towards neutral or renew a delayed sample', () => {
    let control = toggleController(readController(null, sample(20), 0), 0)
    control = readController(control, sample(50), 50)
    control = readController(control, sample(230), 210)
    expect(control?.state).toBe('neutral')
    expect(freshPad(sample(321), 300)).toBe(false)
    expect(freshPad(sample(51), 300)).toBe(true)
    expect(freshPad(sample(50), 300)).toBe(false)
    const delayed = readController(activate(), push(300), 450)
    expect(controllerAxes(delayed, 549)).toBeDefined()
    expect(controllerAxes(delayed, 550)).toBeUndefined()
  })

  it('drops malformed, nonfinite and overly advanced samples before they can move the camera', () => {
    const active = activate()
    for (const bad of [
      null,
      undefined,
      sample(321),
      sample(Number.NaN),
      sample(300, [0, Infinity, 0, 1]),
      sample(300, [0, 0, -1.01, 0]),
      { ...push(300), slot: -1 },
      { ...push(300), slot: 256 },
      { ...push(300), generation: 0.5 },
      { ...push(300), generation: 2 ** 32 },
    ]) {
      expect(freshPad(bad, 300)).toBe(false)
      expect(readController(active, bad, 300)).toBeNull()
    }
  })
})

describe('local camera sticks', () => {
  const pads = ([x, y]: [number, number], [u, v]: [number, number], mode: 1 | 2 = 2): Pads => ({
    left: { x, y },
    right: { x: u, y: v },
    mode,
  })

  it('swaps just the vertical axes between modes and keeps positive y pointing up', () => {
    const first = pads([0, 1], [0, -1], 1)
    const second = pads([0, 1], [0, -1], 2)
    expect(run(start, idle, 1, 60, first)).toEqual(run(start, keys('forward', 'sink'), 1))
    expect(run(start, idle, 1, 60, second)).toEqual(run(start, keys('rise', 'back'), 1))
    for (const mode of [1, 2] as const) {
      const horizontal = pads([-1, 0], [1, 0], mode)
      expect(run(start, idle, 1, 60, horizontal)).toEqual(run(start, keys('left', 'east'), 1))
    }
  })

  it('uses a radial dead zone and a fine progressive response without drift at rest', () => {
    const centre = pads([0.048, 0.064], [-0.08, 0])
    expect(run(start, idle, 5, 120, centre)).toBe(start)
    expect(run(start, keys('forward'), 1, 60, centre)).toEqual(run(start, keys('forward'), 1))
    const fine = drift(start, idle, 0.1, pads([0, 0], [0.06, 0.06]))
    expect(fine.speed).toBeGreaterThan(0)
    expect(fine.speed).toBeLessThan(0.01)
    expect(fine.east).toBeCloseTo(fine.north, 10)
    const speed = (y: number) => run(start, idle, 1, 60, pads([0, 0], [0, y])).speed
    expect(speed(0.2)).toBeLessThan(1)
    expect(speed(0.4)).toBeGreaterThan(2 * speed(0.2))
    expect(speed(0.54)).toBeCloseTo(6)
    expect(speed(0.8)).toBeGreaterThan(6)
    expect(speed(1)).toBe(12)
  })

  it('limits each stick radially and caps combined horizontal motion in both modes', () => {
    const full = run(start, idle, 1, 60, pads([0, 0], [2, 1]))
    expect(full.speed).toBeCloseTo(12)
    expect(full.east).toBeCloseTo(2 * full.north)
    const diagonal = run(start, idle, 1, 60, pads([-1, 1], [1, 1]))
    expect(diagonal.speed).toBeCloseTo(12)
    expect(Math.hypot(diagonal.turn / 65, diagonal.climb / 9)).toBeCloseTo(1)
    const split = run(start, idle, 1, 60, pads([0, 1], [1, 0], 1))
    expect(split).toEqual(run(start, keys('forward', 'east'), 1))
  })

  it('zeroes each nonfinite axis without losing the other input or mutating the sticks', () => {
    const broken = pads([NaN, 1], [-1, Infinity])
    expect(run(start, idle, 1, 60, broken)).toEqual(run(start, keys('rise', 'west'), 1))
    expect(broken).toEqual(pads([NaN, 1], [-1, Infinity]))
    expect(drift(start, idle, 0.1, pads([Infinity, NaN], [NaN, -Infinity]))).toBe(start)
  })

  it('cancels conflicts per axis and never amplifies a gesture with a matching key', () => {
    const gesture = pads([-0.5, 0.4], [0.3, -0.4])
    const matching = keys('left', 'rise', 'east', 'back')
    const opposing = keys('right', 'sink', 'west', 'forward')
    expect(run(start, matching, 1, 60, gesture)).toEqual(run(start, idle, 1, 60, gesture))
    expect(drift(start, opposing, 0.1, gesture)).toBe(start)
    const mixed = drift(start, keys('forward', 'back', 'east'), 0.1, pads([0, 1], [0, 0.7]))
    expect(mixed).toEqual(drift(start, keys('east', 'rise'), 0.1))
  })

  it('brakes after release and discards both momentum and stale input on a pause', () => {
    const gesture = pads([0.8, 0.6], [0.6, 0.8])
    const cruise = run(start, idle, 1, 60, gesture)
    const coast = drift(cruise, idle, 0.1, pads([0, 0], [0, 0]))
    expect(coast.speed).toBeGreaterThan(0)
    expect(coast.speed).toBeLessThan(cruise.speed)
    const stopped = run(coast, idle, 1)
    expect(stopped).toEqual(resting(stopped))
    expect(drift(stopped, idle, 0.1, pads([0.01, 0], [0, 0.03]))).toBe(stopped)
    expect(drift(cruise, idle, 0.36, gesture)).toEqual(resting(cruise))
    expect(drift(start, idle, 4, gesture)).toBe(start)
  })

  it.each([1, 2] as const)('matches a tap, turn and release at 30, 60 and 120 Hz in mode %i', (mode) => {
    const arc = (hz: number) => {
      const tap = run(start, idle, 0.1, hz, pads([0.7, 0.3], [0.1, 0.9], mode))
      const turn = run(tap, idle, 1.5, hz, pads([-0.4, 0.6], [-0.3, 0.2], mode))
      return { tap, turn, stop: run(turn, idle, 1, hz) }
    }
    expect(arc(30)).toEqual(arc(120))
    expect(arc(60)).toEqual(arc(120))
  })
})
