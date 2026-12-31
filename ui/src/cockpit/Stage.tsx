import type { ComponentChildren } from 'preact'
import { useEffect, useRef, useState } from 'preact/hooks'
import { slice } from '../bridge/client'
import type { Box, Aim as Reference } from '../bridge/types'
import { MAIN, playVideo } from '../bridge/video'
import { FILL, TEXT } from '../kit/layout'
import { cx } from '../lib/format'
import { World } from '../world/World'

/** A picture from the core. It keeps its shape: `fill` crops, otherwise it shows whole. */
export function Video({
  channel,
  fill,
  creditClass = 'right-1 bottom-1 max-w-[calc(100%-8px)]',
  children,
  class: cls,
}: {
  channel: number
  fill?: boolean
  /** Position in the visible frame, independent of how the camera is cropped. */
  creditClass?: string
  /** Drawn over the picture, in its own coordinates. */
  children?: ComponentChildren
  class?: string
}) {
  const canvas = useRef<HTMLCanvasElement>(null)
  const credit = channel === MAIN ? slice('picture').value.credit : ''
  const [ratio, setRatio] = useState(16 / 9)
  useEffect(() => {
    if (!canvas.current) return
    return playVideo(canvas.current, channel, (w, h) => setRatio(w / h))
  }, [channel])
  return (
    <div class={cx('@container-size absolute inset-0 overflow-hidden', cls)}>
      <div
        class="absolute top-1/2 left-1/2 -translate-x-1/2 -translate-y-1/2"
        style={{
          aspectRatio: ratio,
          width: `${fill ? 'max' : 'min'}(100cqw, calc(100cqh * ${ratio}))`,
        }}
      >
        <canvas ref={canvas} class="block h-full w-full" />
        {channel === MAIN && <World onShow={() => setRatio(16 / 9)} />}
        {children}
      </div>
      {credit && (
        <span
          class={cx('absolute bg-night/70 px-1 text-right text-paper text-xs', creditClass)}
          title={credit}
        >
          <span class="@max-[200px]:sr-only">{credit}</span>
          {/* The sidebar thumbnail may be only 72 px wide. */}
          <span aria-hidden="true" class="hidden @max-[200px]:inline">
            <span class="@max-[128px]:hidden">CC-BY 4.0 </span>scne.es
          </span>
        </span>
      )}
    </div>
  )
}

/** What vision sees. The label sits on the box so that nothing has to be matched by colour. */
export function Boxes({ boxes }: { boxes: Box[] }) {
  return (
    <>
      {boxes.map((box) => (
        <div
          key={`${box.label}${box.x}${box.y}`}
          class={cx('absolute border-2 border-current shadow-[0_0_0_1px_rgb(0_0_0/.5)]', TEXT[box.tone])}
          style={{
            left: `${box.x * 100}%`,
            top: `${box.y * 100}%`,
            width: `${box.w * 100}%`,
            height: `${box.h * 100}%`,
          }}
        >
          <span
            class={cx(
              'absolute left-[-2px] whitespace-nowrap px-1.5 font-semibold text-ink text-xs',
              FILL[box.tone],
              box.y > 0.05 ? 'bottom-full' : 'top-0',
            )}
          >
            {box.label}
          </span>
        </div>
      ))}
    </>
  )
}

/** What a guided manoeuvre wants the pilot to look at. Never something vision found. */
function Aim({ x, y, label, tone, ring }: Reference) {
  return (
    <div class={cx('absolute inset-0', TEXT[tone])}>
      {ring && (
        <svg
          class="absolute inset-0 h-full w-full"
          viewBox="0 0 1 1"
          preserveAspectRatio="none"
          aria-hidden="true"
        >
          <polygon
            points={ring.map((point) => point.join()).join(' ')}
            fill="none"
            stroke="currentColor"
            stroke-width="2"
            stroke-dasharray="6 5"
            vector-effect="non-scaling-stroke"
          />
        </svg>
      )}
      {x >= 0 && x <= 1 && y >= 0 && y <= 1 && (
        <span
          class="absolute grid -translate-x-1/2 -translate-y-full justify-items-center gap-1 pb-1"
          style={{ left: `${x * 100}%`, top: `${y * 100}%` }}
        >
          <span class="on-video whitespace-nowrap font-medium text-sm">{label}</span>
          <span class="size-2 rotate-45 bg-current" />
        </span>
      )}
    </div>
  )
}

/** `children` go between the picture and what is marked on it. */
export function Stage({ children, creditClass }: { children?: ComponentChildren; creditClass: string }) {
  const picture = slice('picture').value
  const boxes = slice('boxes').value
  const aim = slice('aim').value
  return (
    <Video
      channel={MAIN}
      fill={picture.fill}
      creditClass={creditClass}
      class={cx(!picture.live && '[&_canvas]:opacity-35')}
    >
      {children}
      {aim && <Aim {...aim} />}
      <Boxes boxes={boxes} />
    </Video>
  )
}
