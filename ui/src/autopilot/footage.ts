import { cross, unit } from '../world/math'
import type { Pose, Vec } from '../world/types'
import type { Playhead } from './types'

/** What the camera of the simulator had in front at one recorded instant. The core works it out. */
interface Take extends Pick<Pose, 'at' | 'f' | 'u' | 'drone' | 'walker'> {
  t: number
  gap?: number
  leg?: number
  agl?: number
  air?: Vec
  /** What the manoeuvre was looking at. */
  mark: Vec
}

/** A whole exercise, some ten takes a second. */
export interface Footage {
  interior?: import('../world/types').Interior
  /** The name of the mark. */
  label: string
  /** Whose photo the ground is. */
  credit: string
  tan: number
  wind: boolean
  samples: Take[]
}

/**
 * The picture of any instant. Between two takes it follows the curve through their neighbours,
 * since with straight lines the camera would tremble ten times a second. Beyond the first and
 * the last there is nothing: what was not recorded is never drawn.
 */
export function shot({ samples, tan, wind, interior }: Footage, at: number): { pose: Pose; mark: Vec } {
  const found = samples.findIndex((take) => take.t > at)
  const i = found < 0 ? samples.length - 1 : found
  const b = samples[i]
  if (!b) throw new Error('nothing was recorded')
  const a = samples[i - 1] ?? b
  const before = samples[i - 2] ?? a
  const after = samples[i + 1] ?? b
  const span = b.t - a.t
  const k = span > 0 ? Math.min(1, (at - a.t) / span) : 1
  const l = 1 - k
  const curve = (of: (take: Take) => Vec) => {
    const [o, p, q, r] = [of(before), of(a), of(b), of(after)]
    const along = (j: 0 | 1 | 2) => {
      if (!span) return q[j]
      // The last stretch may be shorter than the others: slopes, not differences.
      const leave = ((q[j] - o[j]) * span) / (b.t - before.t)
      const reach = ((r[j] - p[j]) * span) / (after.t - a.t)
      return l * l * (1 + 2 * k) * p[j] + k * k * (3 - 2 * k) * q[j] + k * l * (l * leave - k * reach)
    }
    return [along(0), along(1), along(2)] satisfies Vec
  }
  const f = unit(curve((take) => take.f))
  const r = unit(
    cross(
      f,
      curve((take) => take.u),
    ),
  )
  const [from, to] = [a.walker, b.walker]
  return {
    mark: interior ? (k === 1 ? b.mark : a.mark) : curve((take) => take.mark),
    pose: {
      ...(interior ? { workshop: true, interior } : {}),
      at: curve((take) => take.at),
      f,
      r,
      u: cross(r, f),
      tan,
      drone: curve((take) => take.drone),
      walker: from &&
        to && [from[0] * l + to[0] * k, from[1] * l + to[1] * k, to[2], from[3] * l + to[3] * k],
      wind,
      air:
        a.air && b.air
          ? [l * a.air[0] + k * b.air[0], l * a.air[1] + k * b.air[1], l * a.air[2] + k * b.air[2]]
          : undefined,
      time: a.t + k * span,
      // No flight has it: the exposure and the blur of one never reach the other.
      epoch: -1,
    },
  }
}

/** Later than this, in milliseconds, it is not a slow message: the replay is somewhere else. */
const LATE = 250

/**
 * The core keeps the time of the replay and says it some thirty times a second. This is the time
 * in between, for every picture. The quickest message is the best guess of when it began.
 */
export function follow() {
  let head: Pick<Playhead, 'at' | 'playing' | 'speed'> | undefined
  let heard = 0
  let zero = 0
  return {
    hear(next: NonNullable<typeof head>, now: number) {
      const began = now - (next.at * 1000) / next.speed
      const goesOn = head?.playing && next.playing && head.speed === next.speed
      zero = goesOn && Math.abs(began - zero) < LATE ? Math.min(zero, began) : began
      head = next
      heard = now
    },
    /** Without news it waits, never far from the last thing it was told. */
    at(now: number) {
      if (!head?.playing) return head?.at ?? 0
      return ((Math.min(now, heard + LATE) - zero) * head.speed) / 1000
    },
  }
}
