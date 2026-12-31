import { describe, expect, it } from 'vitest'
import { jump, stage, stops } from '../src/autopilot/replay'
import type { Pass, Review } from '../src/autopilot/types'

const pass = (from: number | null, to: number | null): Pass => ({ label: '', time: '', line: [], from, to })

describe('the replay of an exercise', () => {
  it('tells flown, under way and still to come by the exact instants', () => {
    const [whole, cut, never] = [pass(2.35, 7.125), pass(8, null), pass(null, null)]
    expect([0, 2.34, 2.35, 7.12, 7.125, 99].map((at) => stage(whole, at))).toEqual([
      'next',
      'next',
      'now',
      'now',
      'done',
      'done',
    ])
    // Interrupted half way, it is never counted as flown.
    expect([7.9, 8, 99].map((at) => stage(cut, at))).toEqual(['next', 'now', 'now'])
    expect([0, 99].map((at) => stage(never, at))).toEqual(['next', 'next'])
  })

  it('jumps through every instant once, in order, and stops at the ends', () => {
    const review = {
      length: 20.01,
      passes: [pass(0.4, 5.5), pass(5.5, 11.2), pass(11.2, null), pass(null, null)],
      moments: [
        { at: 3, to: 7, tone: 'info', text: '', time: '' },
        { at: 20.01, to: null, tone: 'ok', text: '', time: '' },
      ],
    } satisfies Partial<Review>
    const all = stops(review as unknown as Review)
    expect(all).toEqual([0, 0.4, 3, 5.5, 7, 11.2, 20.01])
    const walk = (at: number, way: 1 | -1) => {
      const seen = []
      for (let to = jump(all, at, way); to != null; to = jump(all, to, way)) seen.push(to)
      return seen
    }
    expect(walk(0, 1)).toEqual(all.slice(1))
    expect(walk(20.01, -1)).toEqual(all.slice(0, -1).reverse())
    // Between two of them it goes to the nearest, and one it is already on does not hold it.
    expect([jump(all, 6, -1), jump(all, 6, 1)]).toEqual([5.5, 7])
    expect([jump(all, 5.54, -1), jump(all, 5.46, 1)]).toEqual([3, 7])
  })
})
