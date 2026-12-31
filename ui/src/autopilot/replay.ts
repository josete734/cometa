import type { Pass, Review } from './types'

/** What a pass is when the replay is at that instant. */
export type Stage = 'next' | 'now' | 'done'

export function stage({ from, to }: Pass, at: number): Stage {
  if (from == null || at < from) return 'next'
  return to == null || at < to ? 'now' : 'done'
}

/** Being this close to an instant, in seconds, is being on it. */
export const NEAR = 0.05

/** The start, the end and every instant between them at which something began or ended, in order. */
export function stops({ passes, moments, length }: Review): number[] {
  const all = [0, length, ...passes.flatMap((p) => [p.from, p.to]), ...moments.flatMap((m) => [m.at, m.to])]
  return [...new Set(all.filter((at) => at != null))].sort((a, b) => a - b)
}

/** The next of those instants on one side, if there is any left. */
export const jump = (all: number[], at: number, way: 1 | -1) =>
  way > 0 ? all.find((stop) => stop > at + NEAR) : all.findLast((stop) => stop < at - NEAR)
