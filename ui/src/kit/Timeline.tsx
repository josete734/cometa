import type { Tone } from '../bridge/types'
import { clamp, clock, cx } from '../lib/format'
import { FILL } from './layout'
import { type Drawn, END, Thread, threadPath } from './Thread'

export interface Moment {
  id?: string
  /** Seconds from the start. */
  at: number
  /** The end of a stretch. Without it, one instant. */
  to?: number
  tone: Tone
}

/** How finely the pointer seeks, in seconds. The arrows go second by second. */
const FINE = 0.1

/**
 * The time bar of something already flown: its thread, what happened along it
 * and where the player is. The page also lists the moments in words.
 */
export function Timeline({
  label,
  trace,
  length,
  at,
  moments = [],
  repeat,
  onSeek,
  class: cls,
}: {
  label: string
  trace: Drawn
  /** Seconds. */
  length: number
  at: number
  moments?: Moment[]
  repeat?: [number, number] | null
  onSeek: (seconds: number) => void
  class?: string
}) {
  const left = (seconds: number) => `${clamp(seconds / (length || 1), 0, 1) * END * 100}%`
  const height = threadPath(trace.heights, trace.top).at(clamp(at / (length || 1), 0, 1))
  return (
    <div class={cx('relative h-16', cls)}>
      <div class="absolute inset-x-0 top-0 h-11">
        <Thread trace={trace} class="absolute inset-0 h-full w-full" />
        {/* What is still to come. */}
        <span class="absolute inset-y-0 right-0 bg-night/65" style={{ left: left(at) }} />
      </div>
      <span class="absolute inset-x-0 bottom-1.5 h-px bg-line-2" />
      {repeat && (
        <span
          aria-hidden="true"
          data-flight-range=""
          class="pointer-events-none absolute inset-y-0 min-w-px border-flare border-x-2 bg-flare/15"
          style={{ left: left(repeat[0]), right: `calc(100% - ${left(repeat[1])})` }}
        />
      )}
      {moments.map((moment) =>
        moment.to == null ? (
          <span
            key={moment.id ?? moment.at}
            class={cx('absolute bottom-0.5 size-2 -translate-x-1/2 rotate-45', FILL[moment.tone])}
            style={{ left: left(moment.at) }}
          />
        ) : (
          <span
            key={moment.id ?? moment.at}
            class={cx('absolute bottom-0.75 h-1.5 min-w-1', FILL[moment.tone])}
            style={{ left: left(moment.at), right: `calc(100% - ${left(moment.to)})` }}
          />
        ),
      )}
      <span class="absolute inset-y-0 w-px bg-paper" style={{ left: left(at) }}>
        <span
          class="absolute left-1/2 size-2.5 -translate-x-1/2 -translate-y-1/2 rotate-45 bg-paper"
          style={{ top: `${height}px` }}
        />
      </span>
      <input
        type="range"
        class="absolute inset-0 h-full w-full cursor-pointer appearance-none bg-transparent [&::-webkit-slider-thumb]:h-0 [&::-webkit-slider-thumb]:w-0 [&::-webkit-slider-thumb]:appearance-none"
        aria-label={label}
        aria-valuetext={clock(at)}
        min={0}
        max={length}
        step={FINE}
        data-steps={1 / FINE}
        value={at}
        onInput={(event) => onSeek(event.currentTarget.valueAsNumber)}
        onKeyDown={(event) => {
          const way = { ArrowLeft: -1, ArrowDown: -1, ArrowRight: 1, ArrowUp: 1 }[event.key]
          if (!way) return
          event.preventDefault()
          onSeek(clamp(at + way * (event.shiftKey ? 10 : 1), 0, length))
        }}
      />
    </div>
  )
}
