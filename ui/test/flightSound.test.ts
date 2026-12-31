import { afterEach, describe, expect, it, vi } from 'vitest'
import { mix, type Rotors, speaker } from '../src/cockpit/FlightSound'

const hover: Rotors = {
  load: 0.46,
  air: 0,
  impact: 0,
  material: 0,
  contacts: 0,
  epoch: 0,
  distance: 1.35,
  closing: 0,
  pan: 0,
  shafts: null,
  whoop: false,
  inside: false,
  volume: 0.7,
}

describe('the sound of the local aircraft', () => {
  it('starts silent on the ground, rises with the motor load, and adds air separately', () => {
    const idle = mix({ ...hover, load: 0 })
    const cruise = mix(hover)
    const climb = mix({ ...hover, load: 0.88 })
    const wind = mix({ ...hover, air: 0.9 })
    expect(idle.air + idle.motors).toBe(0)
    expect(climb.motors).toBeGreaterThan(cruise.motors)
    expect(climb.pitches[0]).toBeGreaterThan(cruise.pitches[0] ?? Number.NaN)
    expect(wind.air).toBeGreaterThan(cruise.air)
    expect(wind.pitches).toEqual(cruise.pitches)
    expect(mix({ ...hover, volume: 0 }).volume).toBe(0)
  })

  it('follows four independent Meteor shafts including a slowing motor', () => {
    const meteor = mix({ ...hover, whoop: true, shafts: [0, 360, 340, 620] })
    for (const [i, hz] of [0, 360, 340, 620].entries()) {
      expect(Math.abs((meteor.pitches[i] ?? Number.NaN) - hz)).toBeLessThan(2)
    }
  })

  it('passes the listener with Doppler, softer high frequencies and workshop reflections', () => {
    const near = mix(hover)
    const left = mix({ ...hover, distance: 12, closing: 6, pan: -1 })
    const right = mix({ ...hover, distance: 12, closing: -6, pan: 1 })
    expect(left.pan).toBe(-right.pan)
    expect(left.pan).toBeLessThan(0)
    expect(left.pitches[0]).toBeGreaterThan(right.pitches[0] ?? Number.NaN)
    expect(left.volume).toBeLessThan(near.volume)
    expect(left.filter).toBeLessThan(near.filter)
    expect(near.room).toBe(0)
    expect(mix({ ...hover, inside: true }).room).toBeGreaterThan(0)
  })

  it('damps early reflections in the loft and lets hard walls ring longer', () => {
    const indoor = {
      ...hover,
      inside: true,
      raining: true,
      acoustics: [0.5, 0.9, 1] as [number, number, number],
    }
    const loft = mix({ ...indoor, interior: 'loft' })
    const hall = mix({ ...indoor, interior: 'museum' })
    const garage = mix({ ...indoor, interior: 'garage' })
    expect(loft.delay).toBeLessThan(hall.delay)
    expect(hall.delay).toBeLessThan(garage.delay)
    expect(loft.cutoff).toBeLessThan(hall.cutoff)
    expect(garage.room).toBeGreaterThan(loft.room)
    expect(garage.rain).toBe(0)
    expect(mix({ ...hover, interior: 'loft' })).toEqual(mix(hover))
  })

  it('screens a hidden aircraft and keeps rain at the listener under the same mute', () => {
    const open = mix({ ...hover, acoustics: [0.26, 0.12, 0], raining: true })
    const behind = mix({ ...hover, acoustics: [0.26, 0.12, 1], raining: true })
    expect(behind.delay).toBe(0.26)
    expect(behind.room).toBe(0.12)
    expect(behind.filter).toBeLessThan(open.filter)
    expect(behind.volume).toBeLessThan(open.volume)
    expect(behind.rain).toBe(open.rain)
    expect(open.rain).toBeGreaterThan(0)
    expect(mix({ ...hover, raining: true }).rain).toBe(0)
    expect(mix({ ...hover, acoustics: [0, 0, 0], raining: true, volume: 0 }).rain).toBe(0)
  })

  it('puts the hovering Neo near its measured blade pass of 1128 Hz, with hiss while it turns', () => {
    const { pitches } = mix(hover)
    const blade = (3 * pitches.reduce((a, b) => a + b)) / 4
    expect(Math.abs(blade - 1128)).toBeLessThan(15)
    expect(mix(hover).hiss).toBeGreaterThan(0)
    expect(mix({ ...hover, load: 0 }).hiss).toBe(0)
  })

  it('flutters only when a camera drone cuts its throttle, and fades further off outdoors', () => {
    expect(mix(hover).wash).toBe(0)
    expect(mix({ ...hover, load: 0.3 }).wash).toBe(1)
    expect(mix({ ...hover, load: 0 }).wash).toBe(0)
    expect(mix({ ...hover, load: 0.3, shafts: [300, 300, 300, 300] }).wash).toBe(0)
    const far = { ...hover, distance: 100_000, volume: 1 }
    expect(mix(far).volume).toBeCloseTo(0.05, 2)
    expect(mix({ ...far, inside: true }).volume).toBeCloseTo(0.12, 2)
  })
})

describe('the speaker', () => {
  afterEach(() => {
    vi.useRealTimers()
    vi.unstubAllGlobals()
  })

  /** Every node and parameter of the graph is the same stand-in that accepts anything. */
  function fake() {
    const faded: number[] = []
    const node: unknown = new Proxy(() => {}, {
      get: (_, key) =>
        key === 'setTargetAtTime'
          ? (target: number, _at: number, tau: number) => target === 0 && faded.push(tau)
          : node,
      apply: () => node,
      set: () => true,
    })
    const ctx = {
      state: 'running',
      sampleRate: 8,
      currentTime: 0,
      resume: vi.fn(async () => {}),
      suspend: vi.fn(async () => {}),
      close: async () => {},
    }
    const context = new Proxy(ctx, {
      get: (own, key) =>
        key in own
          ? own[key as keyof typeof own]
          : key === 'createBuffer'
            ? () => ({ getChannelData: () => new Float32Array(16) })
            : node,
    })
    // `new` hands back what the function returns.
    vi.stubGlobal('AudioContext', function audioContext() {
      return context
    })
    vi.stubGlobal('window', { addEventListener() {}, removeEventListener() {} })
    vi.stubGlobal('document', { hidden: false, addEventListener() {}, removeEventListener() {} })
    return { ctx, faded }
  }

  it('wakes a context that suspended after the sound had already come back', () => {
    const { ctx } = fake()
    const out = speaker()
    out.apply(hover)
    expect(ctx.resume).not.toHaveBeenCalled()
    ctx.state = 'suspended'
    out.apply(hover)
    expect(ctx.resume).toHaveBeenCalledTimes(1)
  })

  it('fades out the end of a flight but cuts a pause, even one that arrives late', () => {
    vi.useFakeTimers()
    const { ctx, faded } = fake()
    const out = speaker()
    out.apply(hover)
    faded.length = 0
    out.apply(null)
    expect(faded.at(-1)).toBe(0.06)
    vi.advanceTimersByTime(100)
    expect(ctx.suspend).not.toHaveBeenCalled()
    out.apply(null, true)
    expect(faded.at(-1)).toBe(0.008)
    vi.advanceTimersByTime(60)
    expect(ctx.suspend).toHaveBeenCalledTimes(1)
  })
})
