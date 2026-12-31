import { expect, it } from 'vitest'
import type {
  Challenge,
  ChallengeReview,
  ChallengeRoute,
  Practice,
  WorkshopCrossing,
} from '../src/bridge/types'
import { pointAt, reviewMap, routeAt } from '../src/cockpit/ChallengeReview'
import { crossingSteps, framing, offersCrossing } from '../src/cockpit/Challenges'
import type { SimSetup } from '../src/settings/types'

it('offers the indoor exercise only in a paused, manual Meteor free flight', () => {
  const practice = { paused: true, workshop: true } as Practice
  const sim = { running: true, workshop: true, craft: 'gas', external: false } as SimSetup
  expect(offersCrossing(practice, sim)).toBe(true)
  expect(offersCrossing(practice)).toBe(false)
  for (const interior of ['loft', 'museum', 'garage'] as const) {
    expect(offersCrossing(practice, { ...sim, interior })).toBe(false)
  }
  for (const craft of ['neo', 'angle', 'acro', null] as const) {
    expect(offersCrossing(practice, { ...sim, craft })).toBe(false)
  }
  for (const change of [
    { running: false },
    { workshop: false },
    { attempt: true },
    { external: true },
    { video: 'clip' },
  ]) {
    expect(offersCrossing(practice, { ...sim, ...change })).toBe(false)
  }
  for (const change of [
    { paused: false },
    { workshop: false },
    { clip: {} },
    { drill: {} },
    { lesson: {} },
    { challenge: {} },
    { crossing: {} },
  ]) {
    expect(offersCrossing({ ...practice, ...change } as Practice, sim)).toBe(false)
  }
})

it('keeps the previous steps on a failed stop and marks all three only on success', () => {
  const run: WorkshopCrossing = { step: 1, progress: 0.6, height: 1.2, cue: '', complete: null }
  expect(crossingSteps(run).map((step) => step.fill)).toEqual([1, 0.6, 0])
  const failed = crossingSteps({ ...run, step: 2, complete: false })
  expect(failed.map((step) => step.done)).toEqual([true, true, false])
  expect(failed[2].current).toBe(true)
  const success = crossingSteps({ ...run, step: 2, complete: true })
  expect(success.every((step) => step.done && !step.current && step.fill === 1)).toBe(true)
})

const flight: ChallengeReview = {
  result: { complete: true, title: '', contacts: 1, framed: 90, error: 0.6 },
  previous: null,
  best: null,
  path: [
    [-14, 8, 20],
    [-13, 9.5, 21],
    [-10, 4, 23],
    [0.6, 0, 26],
  ],
  reference: [[-10, 11]],
  events: [
    [-21, 12, 20.25, 0],
    [-8, -3, 25, 1],
  ],
  sections: [21],
}

it('keeps north up, true angles, the H and the whole orbit inside the review', () => {
  const { xy, scale, line } = reviewMap(flight, true)
  const home = xy([0, 0])
  expect(xy([1, 0]).cx - home.cx).toBeCloseTo(scale)
  expect(home.cy - xy([0, 1]).cy).toBeCloseTo(scale)
  for (const point of [
    ...flight.path,
    ...flight.events,
    ...flight.reference,
    [-20, 1] as const,
    [0, 21] as const,
    [0, 0] as const,
  ]) {
    const { cx, cy } = xy([point[0], point[1]])
    expect(cx).toBeGreaterThanOrEqual(13.99)
    expect(cx).toBeLessThanOrEqual(286.01)
    expect(cy).toBeGreaterThanOrEqual(13.99)
    expect(cy).toBeLessThanOrEqual(170.01)
  }
  expect(line(flight.path).split(' ')).toHaveLength(4)
})

it('frames the previous best without letting it move the current cursor or the walker', () => {
  const ghost: NonNullable<ChallengeReview['ghost']> = [
    [0, 0],
    [42, -37],
    [-64, 12],
    [0, 0],
  ]
  const walk: ChallengeRoute = { ...flight, reference: flight.path.map(([, , time]) => [time, time * 2]) }
  const review = { ...walk, ghost }
  const { xy, line } = reviewMap(review, false)
  for (const point of ghost) {
    const { cx, cy } = xy(point)
    expect(cx).toBeGreaterThanOrEqual(13.99)
    expect(cx).toBeLessThanOrEqual(286.01)
    expect(cy).toBeGreaterThanOrEqual(13.99)
    expect(cy).toBeLessThanOrEqual(170.01)
  }
  expect(line(ghost)).not.toEqual(line(flight.path))
  for (const at of [20, 20.25, 21, 22.5, 25, 26]) {
    expect(routeAt(review, at)).toEqual(routeAt(walk, at))
  }
})

it('keeps the indoor stop independent of the first successful crossing', () => {
  const route = {
    path: [
      [0, 0, 0],
      [0.2, 4, 5],
      [0, 5.3, 7],
    ],
    ghost: [
      [0, 0],
      [-0.5, 4],
      [-0.3, 4.7],
    ],
    reference: [[0, 4]],
    events: [],
    sections: [],
  } satisfies ChallengeRoute
  const stop = routeAt(route, 7)
  expect(stop.cursor.slice(0, 2)).toEqual([0, 5.3])
  expect(stop.subject).toEqual([0, 4])
  expect(stop.section).toBeUndefined()
  expect(stop.end).toBe(7)
})

it('uses actual section times rather than assuming a constant sampling rate', () => {
  expect(pointAt(flight.path, 0).slice(0, 2)).toEqual([-14, 8])
  expect(pointAt(flight.path, 20.5)).toEqual([-13.5, 8.75])
  expect(pointAt(flight.path, 22)).toEqual([-11.5, 6.75])
  expect(pointAt(flight.path, 120).slice(0, 2)).toEqual([0.6, 0])
  const empty = { ...flight, events: [], reference: [], path: [] }
  expect(pointAt([], 0)).toEqual([0, 0])
  expect(reviewMap(empty, false).xy([0, 0])).toEqual({ cx: 150, cy: 92 })
})

it('marks a lost interval up to recovery and switches causes at a shared boundary', () => {
  const route: ChallengeReview = {
    ...flight,
    events: [
      [-21, 12, 20.25, 0, 20.7],
      [-16, 11, 20.7, 2, 20.9],
      [-8, -3, 25, 1, 25],
    ],
  }
  const atLoss = routeAt(route, 20.25)
  expect(atLoss.cursor).toBe(route.events[0])
  expect(atLoss.section).toBeUndefined()
  expect(routeAt(route, 20.5).cursor).toEqual([-13.5, 8.75])
  expect(routeAt(route, 20.5).event?.[3]).toBe(0)
  expect(routeAt(route, 20.7).event?.[3]).toBe(2)
  expect(routeAt(route, 20.9).event).toBeUndefined()
  expect(routeAt(route, 25).event?.[3]).toBe(1)
  expect(routeAt(route, 25.01).event).toBeUndefined()
})

it('lets the pad jump through incidents and rehearsal points even on a clean flight', () => {
  const choice = routeAt(flight, 21)
  expect(choice).toMatchObject({ section: 21, prior: 20.25, next: 25 })
  expect(routeAt(flight, 20).prior).toBe(26)
  expect(routeAt(flight, 26).next).toBe(20)
  const clean = { ...flight, events: [], sections: [21, 23] }
  expect(routeAt(clean, 26).prior).toBe(23)
  expect(routeAt(clean, 22)).toMatchObject({ section: 21, prior: 21, next: 23 })
  expect(routeAt(clean, 20.9).section).toBeUndefined()
})

it('moves the walker with the drone samples, including a stop in an advanced rehearsal', () => {
  const reference: ChallengeReview['reference'] = [
    [20, 40],
    [21, 42],
    [21, 42],
    [24, 48],
  ]
  const walk = { ...flight, reference }
  expect(routeAt(walk, 20.5).subject).toEqual([20.5, 41])
  expect(routeAt(walk, 22).subject).toEqual([21, 42])
  expect(routeAt(walk, 26).subject?.slice(0, 2)).toEqual([24, 48])
  expect(routeAt(flight, 25).subject).toEqual([-10, 11])
})

it('keeps the walk share on the way home, in amber once it cannot pass', () => {
  const walk = { kind: 'walk', phase: 'home', framed: 50 } as Challenge
  expect(framing(walk)).toEqual({ percent: 50, low: true })
  expect(framing({ ...walk, framed: 65 })?.low).toBe(false)
  expect(framing({ ...walk, kind: 'oak' })).toBeNull()
  expect(framing({ ...walk, framed: null })).toBeNull()
})
