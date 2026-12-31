import { describe, expect, it } from 'vitest'
import { type Footage, follow, shot } from '../src/autopilot/footage'
import { cross, dot, project, unit } from '../src/world/math'
import type { Vec } from '../src/world/types'

/** Once round a point on the ground in 16.2 s, from 3 m away and 4 m up. */
function truth(t: number): Footage['samples'][number] {
  const turn = (t * 2 * Math.PI) / 16.2
  const at: Vec = [3 * Math.sin(turn), 3 * Math.cos(turn), 4]
  const f = unit([-at[0], -at[1], -at[2]])
  const u = cross(unit(cross(f, [0, 0, 1])), f)
  return { t, at, f, u, drone: at, mark: [0, 0, 0], walker: null }
}
const film = (samples: Footage['samples']): Footage => ({
  label: '',
  credit: '',
  tan: 1.2,
  wind: true,
  samples,
})
/** As the simulator records: ten times a second, and the end wherever it falls. */
const orbit = film([...Array.from({ length: 162 }, (_, i) => i / 10), 16.13].map(truth))

it('plays the measured local breeze back without overshooting or inventing samples', () => {
  const take = film([
    { ...truth(0), air: [3, 0, -0.5] },
    { ...truth(1), air: [1, 4, 0.5] },
  ])
  expect(shot(take, 0.25).pose.air).toEqual([2.5, 1, -0.25])
  expect(shot(take, 9).pose.air).toEqual([1, 4, 0.5])
  expect(shot(orbit, 1).pose.air).toBeUndefined()
})

it('retains the room and holds each indoor target until the next gate', () => {
  const take: Footage = { ...film([truth(0), { ...truth(1), mark: [1, 3, 2] }]), interior: 'garage' }
  expect(shot(take, 0.5).pose).toMatchObject({ workshop: true, interior: 'garage' })
  expect(shot(take, 0.5).mark).toEqual([0, 0, 0])
  expect(shot(take, 1).mark).toEqual([1, 3, 2])
  expect(shot(orbit, 1).pose.workshop).toBeUndefined()
})

const apart = (a: Vec, b: Vec) => Math.hypot(a[0] - b[0], a[1] - b[1], a[2] - b[2])

describe('the camera of a finished manoeuvre', () => {
  it('goes through every recorded take and through nothing beyond the first and the last', () => {
    for (const take of orbit.samples) {
      const { pose, mark } = shot(orbit, take.t)
      expect(pose.time).toBeCloseTo(take.t, 9)
      for (const [seen, was] of [
        [pose.at, take.at],
        [pose.f, take.f],
        [pose.u, take.u],
        [pose.drone, take.drone],
        [mark, take.mark],
      ] as const)
        expect(apart(seen, was)).toBeLessThan(1e-9)
    }
    expect(shot(orbit, -3)).toEqual(shot(orbit, 0))
    expect(shot(orbit, 99)).toEqual(shot(orbit, 16.13))
    expect(shot(orbit, 99).pose.time).toBeCloseTo(16.13, 9)
  })

  it('sees between two takes what the simulator saw, with the mark in the middle and to scale', () => {
    for (let t = 0; t <= 16.13; t += 0.01) {
      const { pose, mark } = shot(orbit, t)
      const was = truth(t)
      expect(apart(pose.at, was.at), `where it was at ${t}`).toBeLessThan(0.002)
      expect(apart(pose.f, was.f), `where it looked at ${t}`).toBeLessThan(0.001)
      // Square, straight and right-handed: a mirror would be neither.
      expect(dot(pose.f, pose.r)).toBeCloseTo(0, 9)
      expect(dot(pose.r, pose.r)).toBeCloseTo(1, 9)
      expect(apart(cross(pose.r, pose.f), pose.u)).toBeLessThan(1e-9)
      const [x, y] = project(pose, mark, 16 / 9) ?? []
      expect(x).toBeCloseTo(0.5, 2)
      expect(y).toBeCloseTo(0.5, 2)
    }
    // One metre to the right at five metres takes 1 / (5 · tan) of half the picture.
    const { pose } = shot(orbit, 0)
    const [x = 0] = project(pose, [pose.r[0], pose.r[1], pose.r[2]], 16 / 9) ?? []
    expect(x).toBeCloseTo(0.5 + 0.5 / (5 * orbit.tan), 6)
  })

  it('keeps its pace when the last stretch is shorter than the others', () => {
    const straight = film(
      [0, 0.1, 0.2, 0.3, 0.32].map((t) => ({ ...truth(0), t, at: [t * 5, 0, 4], drone: [t * 5, 0, 4] })),
    )
    for (let t = 0; t < 0.32; t += 0.004) expect(shot(straight, t).pose.at[0]).toBeCloseTo(t * 5, 9)
  })

  it('makes do with one take, and with none it says so', () => {
    const one = film([truth(0)])
    for (const at of [0, 5]) expect(shot(one, at).pose.at).toEqual([0, 3, 4])
    expect(() => shot(film([]), 0)).toThrow()
  })

  it('shows whoever walks only between two takes that have them, facing as the later one', () => {
    const walked = film([
      { ...truth(0), walker: null },
      { ...truth(0.1), walker: [0, 0, 3.1, 4] },
      { ...truth(0.2), walker: [0.2, 0.1, -3.1, 5] },
    ])
    expect(shot(walked, 0.05).pose.walker).toBeNull()
    const [e, n, heading, steps] = shot(walked, 0.15).pose.walker ?? []
    expect([e, n, steps].map((v) => v?.toFixed(3))).toEqual(['0.100', '0.050', '4.500'])
    // Half way between 3.1 and −3.1 radians is behind them, not in front.
    expect(heading).toBe(-3.1)
  })

  it('never passes for a frame of a flight', () => {
    expect(shot(orbit, 5).pose.epoch).toBe(-1)
    expect(shot(orbit, 5).pose).not.toHaveProperty('gesture')
  })
})

describe('the clock of a review', () => {
  it('fills in the time between two messages at the speed of the core, and stands still in a pause', () => {
    for (const speed of [0.5, 1, 2, 4]) {
      const clock = follow()
      expect(clock.at(5)).toBe(0)
      clock.hear({ at: 3, playing: true, speed }, 1000)
      expect(clock.at(1016)).toBeCloseTo(3 + 0.016 * speed, 9)
      clock.hear({ at: 3 + 0.033 * speed, playing: true, speed }, 1033)
      expect(clock.at(1050)).toBeCloseTo(3 + 0.05 * speed, 9)
      clock.hear({ at: 3.5, playing: false, speed }, 1100)
      expect([clock.at(1100), clock.at(9000)]).toEqual([3.5, 3.5])
    }
  })

  it('never goes back for a message that came late', () => {
    const clock = follow()
    let last = 0
    for (let i = 0; i < 300; i++) {
      // The core says it every 33 ms. The computer takes from 0 to 24 ms to pass it on.
      const said = i * 33
      clock.hear({ at: said / 1000, playing: true, speed: 1 }, 1000 + said + ((i * 7) % 5) * 6)
      for (const turn of [25, 41]) {
        const at = clock.at(1000 + said + turn)
        expect(at).toBeGreaterThanOrEqual(last)
        expect(at).toBeCloseTo((said + turn) / 1000, 9)
        last = at
      }
    }
  })

  it('jumps with a seek, changes speed without a jump and ends where the core says', () => {
    const clock = follow()
    clock.hear({ at: 10, playing: true, speed: 1 }, 1000)
    clock.hear({ at: 2, playing: false, speed: 1 }, 1033)
    expect(clock.at(1040)).toBe(2)
    clock.hear({ at: 2, playing: true, speed: 1 }, 2000)
    expect(clock.at(2010)).toBeCloseTo(2.01, 9)
    // Straight from one place to another, without a pause between.
    clock.hear({ at: 9, playing: true, speed: 1 }, 2033)
    expect(clock.at(2033)).toBeCloseTo(9, 9)
    clock.hear({ at: 9.033, playing: true, speed: 4 }, 2066)
    expect(clock.at(2076)).toBeCloseTo(9.073, 9)
    clock.hear({ at: 16.13, playing: false, speed: 4 }, 2100)
    expect(clock.at(5000)).toBe(16.13)
  })

  it('waits when the core says nothing more', () => {
    const clock = follow()
    clock.hear({ at: 1, playing: true, speed: 4 }, 1000)
    expect(clock.at(60_000)).toBeCloseTo(2, 9)
  })
})
