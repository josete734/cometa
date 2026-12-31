import { useEffect, useRef, useState } from 'preact/hooks'
import DRONES from '../connect/drones.json'
import { cx } from '../lib/format'
import { t } from '../lib/t'
import { attitude, css } from './tilt'
import type { Bench, Move } from './types'

/** How far each movement goes, on the drawing: roll, pitch, turn. */
const MOVES: Record<Move, [number, number, number]> = {
  rollRight: [25, 0, 0],
  rollLeft: [-25, 0, 0],
  pitchUp: [0, 25, 0],
  pitchDown: [0, -25, 0],
  yawRight: [0, 0, 30],
  yawLeft: [0, 0, -30],
}

const still = () => matchMedia('(prefers-reduced-motion: reduce)').matches

/** The board on a table, seen from behind and above, held the way the real one is. */
export function Board({ at, axes, dim }: { at: Bench['attitude']; axes?: Bench['axes']; dim?: boolean }) {
  const passed = axes?.passed ?? 0
  const returning = axes?.stage === 'center'
  const move = returning ? null : axes?.move
  const [seen, setSeen] = useState(false)
  const before = useRef(passed)
  useEffect(() => {
    const more = passed > before.current
    before.current = passed
    if (!more) return
    setSeen(true)
    const timer = setTimeout(() => setSeen(false), 900)
    return () => {
      clearTimeout(timer)
      setSeen(false)
    }
  }, [passed])
  const { roll = 0, pitch = 0, turn = 0 } = at ?? {}
  return (
    <div
      role="img"
      aria-label={t('La placa, inclinada como está de verdad')}
      class="relative grid aspect-square h-full max-h-180 max-w-full place-items-center [perspective:1100px]"
    >
      {axes && <div class="absolute inset-[4%] rounded-full bg-night/75" />}
      <div
        class={cx(
          'relative aspect-square [transform-style:preserve-3d] [transform:rotateX(44deg)]',
          axes ? 'w-[56%]' : 'w-[74%]',
        )}
      >
        {/* What it covers on the table. */}
        <div
          class="absolute inset-[12%] rounded-[16%] bg-line"
          style={{ transform: `translateZ(-90px) rotateZ(${turn}deg)`, filter: 'blur(14px)' }}
        />
        {returning && (
          <div
            class="absolute inset-[12.5%] rounded-[7%] border-2 border-ice border-dashed"
            style={{ transform: css(attitude(0, 0, turn + axes.homeTurn)) }}
          />
        )}
        {move && <Ghost move={move} turn={turn} />}
        <div
          class={cx(
            'absolute inset-0 transition-[transform,color] duration-100 [transform-style:preserve-3d]',
            dim
              ? 'text-paper-3'
              : seen || axes?.stage === 'hold' || passed === 6
                ? 'text-mint'
                : 'text-paper',
          )}
          style={{ transform: css(attitude(roll, pitch, turn)) }}
        >
          <Drawing class="text-line-2 [transform:translateZ(-9px)]" />
          <Drawing />
          {/* The front, which the drawing alone does not tell. */}
          <span class="absolute -top-[2%] left-1/2 h-[6%] w-[9%] -translate-x-1/2 bg-current [clip-path:polygon(50%_0,100%_100%,0_100%)]" />
        </div>
      </div>
      {axes && <Dial axes={axes} turn={turn} />}
    </div>
  )
}

// Reuse fixed graduations across live attitude frames.
const ticks = Array.from({ length: 120 }, (_, i) => (
  // biome-ignore lint/suspicious/noArrayIndexKey: each tick is identified by its angle
  <path key={i * 3} d={i % 5 === 0 ? 'M0 -181v9' : 'M0 -181v4'} transform={`rotate(${i * 3})`} />
))

/** Six sectors record the outcome of each movement. The inner arc follows the current gesture. */
function Dial({ axes, turn }: { axes: Bench['axes']; turn: number }) {
  const running = axes.state === 'running'
  const centering = axes.stage === 'center'
  const wrong = axes.stage === 'cross' || axes.stage === 'reverse'
  const tone = centering
    ? 'text-ice'
    : wrong
      ? 'text-red'
      : axes.stage === 'hold' || axes.passed === 6
        ? 'text-mint'
        : 'text-flare'
  const arc = axes.stage === 'hold' ? 120 : 120 * (axes.progress ?? 0)
  return (
    <svg
      viewBox="-200 -200 400 400"
      aria-hidden="true"
      fill="none"
      class="pointer-events-none absolute inset-0 h-full w-full"
    >
      <g stroke="currentColor" class="text-paper-3/60" stroke-width="0.8">
        {ticks}
      </g>
      {axes.steps.map(({ label, state }, i) => (
        <circle
          key={label}
          r="190"
          pathLength="360"
          stroke="currentColor"
          stroke-width="3"
          stroke-dasharray="58 302"
          transform={`rotate(${-89 + i * 60})`}
          class={cx(
            'transition-colors',
            state === 'done'
              ? 'text-mint'
              : state === 'failed'
                ? 'text-red'
                : running && i === axes.index
                  ? tone
                  : axes.state === 'done'
                    ? 'text-amber'
                    : 'text-line-2',
          )}
        />
      ))}
      <path d="M-169 0h17m304 0h17M0 -169v10M0 159v10" class="stroke-paper-3" />
      <path d="M-149 -12v24M149 -12v24M-156 0h14M142 0h14" class="stroke-paper-3/60" stroke-width=".7" />
      {running && axes.stage === 'move' && axes.move && <Cue turn={turn} move={axes.move} />}
      {centering && !!axes.homeTurn && (
        <Cue turn={turn} move={axes.homeTurn > 0 ? 'yawRight' : 'yawLeft'} returning />
      )}
      <text class="fill-paper-2 font-mono text-[13px] tracking-[2px]" text-anchor="middle" y="-132">
        {String(running && !centering ? axes.index + 1 : axes.passed).padStart(2, '0')} / 06
      </text>
      {running && (
        <g class={tone} stroke="currentColor">
          <circle
            r="164"
            stroke-opacity=".22"
            stroke-width="2"
            pathLength="360"
            stroke-dasharray="120 240"
            transform="rotate(150) scale(1 -1)"
          />
          <circle
            r="164"
            stroke-width="3"
            pathLength="360"
            stroke-dasharray={`${arc} 360`}
            transform="rotate(150) scale(1 -1)"
          />
          <path d="M164 -5l5 5-5 5-5-5Z" fill="currentColor" transform={`rotate(${150 - arc})`} />
          <text y="143" text-anchor="middle" fill="currentColor" stroke="none" class="display text-[26px]">
            {axes.degrees}°
          </text>
        </g>
      )}
      {!running && (
        <g
          transform="translate(0 136)"
          stroke="currentColor"
          stroke-width="2.5"
          class={axes.passed === 6 ? 'text-mint' : axes.state === 'done' ? 'text-amber' : 'text-flare'}
        >
          <path d="M0 -12L12 0 0 12 -12 0Z" />
          <path
            d={
              axes.passed === 6
                ? 'M-5 0l3 3 6-7'
                : axes.state === 'done'
                  ? 'M0 -5v6M0 3v2'
                  : 'M-3 -3L3 0 -3 3Z'
            }
          />
        </g>
      )}
    </svg>
  )
}

/** An arrow beside the edge to lower or lift, or around the nose for a turn. */
function Cue({ move, turn, returning }: { move: Move; turn: number; returning?: boolean }) {
  const [roll, pitch, yaw] = MOVES[move]
  // Keep the cue clear of the count and of the lower gauge.
  const heading = Math.max(-35, Math.min(35, turn))
  return (
    <g
      class={returning ? 'text-ice' : 'text-flare'}
      stroke="currentColor"
      stroke-width="3"
      stroke-linecap="round"
      transform={`rotate(${heading})`}
    >
      {yaw ? (
        <g transform={`scale(${Math.sign(yaw)} 1)`}>
          <path d="M37 -118Q77 -111 99 -78l-16 -2M99 -78l1 -16" />
        </g>
      ) : roll ? (
        <g transform={`scale(${Math.sign(roll)} 1)`}>
          <path d="M113 -40Q127 -10 116 22l-9 -14M116 22l14 -7" />
        </g>
      ) : (
        <g transform={`translate(51 -102) scale(1 ${Math.sign(pitch)})`}>
          <path d="M0 13v-28l-9 10M0 -15l9 10" />
        </g>
      )}
    </g>
  )
}

function Drawing({ class: cls }: { class?: string }) {
  return (
    <svg
      class={cx('absolute inset-0 h-full w-full', cls)}
      viewBox={DRONES.board.vb}
      fill="none"
      stroke="currentColor"
      stroke-width="1.8"
      aria-hidden="true"
      // biome-ignore lint/security/noDangerouslySetInnerHtml: our own drawings
      dangerouslySetInnerHTML={{ __html: DRONES.board.g }}
    />
  )
}

/** The movement that is asked for, shown by an outline that keeps making it. */
function Ghost({ move, turn }: { move: Move; turn: number }) {
  const element = useRef<HTMLDivElement>(null)
  // Where the board pointed when the step began: the outline does not run away from it.
  const from = useRef({ move, turn })
  if (from.current.move !== move) from.current = { move, turn }
  const [roll, pitch, yaw] = MOVES[move]
  const start = from.current.turn
  const rest = css(attitude(0, 0, start))
  const goal = css(attitude(roll, pitch, start + yaw))
  useEffect(() => {
    if (still()) return
    const loop = element.current?.animate(
      [{ transform: rest }, { transform: goal, offset: 0.6 }, { transform: goal }],
      { duration: 1800, iterations: Number.POSITIVE_INFINITY, easing: 'ease-in-out' },
    )
    return () => loop?.cancel()
  }, [rest, goal])
  return (
    <div
      ref={element}
      class="absolute inset-[12.5%] rounded-[7%] border-2 border-flare border-dashed"
      style={{ transform: goal }}
    />
  )
}
