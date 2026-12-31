import { useLayoutEffect, useRef, useState } from 'preact/hooks'
import { Icon } from '../kit/Icon'
import { cx } from '../lib/format'
import { t } from '../lib/t'
import type { Place } from '../map/MapView'
import type { BlockIndex } from './flyby-blocks'
import type { CameraPose } from './flyby-camera'

interface View {
  pads?: boolean
  eye: CameraPose
  origin: Place
  index?: BlockIndex
  line?: Place[]
  target?: number
  pattern?: 'preview' | 'practice'
}

const RADIUS = 72
const SIDE = 2 * RADIUS
const METRES = (6_371_008.8 * Math.PI) / 180

/** Local metres east and north, taking the short way across the date line. */
export function offset([lon, lat]: Place, [x, y]: Place): Place {
  const delta = x - lon
  const east = delta > 180 ? delta - 360 : delta < -180 ? delta + 360 : delta
  return [east * METRES * Math.cos((lat * Math.PI) / 180), (y - lat) * METRES]
}

function dot(c: CanvasRenderingContext2D, [x, y]: Place, radius: number, colour: string) {
  c.beginPath()
  c.arc(x, y, radius, 0, 2 * Math.PI)
  c.fillStyle = colour
  c.fill()
  c.strokeStyle = '#0b0b0b'
  c.lineWidth = 1.25
  c.stroke()
}

/** North up. Reuse the map's bounded neighbourhood, never start a second
 * renderer or request additional data to draw the inset. */
function draw(c: CanvasRenderingContext2D, { eye, origin, index, line, target, pattern }: View) {
  c.setTransform(2, 0, 0, -2, SIDE, SIDE)
  c.clearRect(-RADIUS, -RADIUS, SIDE, SIDE)
  for (const block of index?.nearby(eye.at, RADIUS) ?? []) {
    c.beginPath()
    for (const ring of block.rings) {
      for (const [i, [x, y]] of ring.entries()) {
        if (i === 0) c.moveTo(x, y)
        else c.lineTo(x, y)
      }
      c.closePath()
    }
    c.fillStyle = block.estimated ? '#424c52' : '#74695f'
    c.fill('evenodd')
  }
  c.beginPath()
  c.arc(0, 0, 50, 0, 2 * Math.PI)
  c.moveTo(0, -RADIUS)
  c.lineTo(0, RADIUS)
  c.moveTo(-RADIUS, 0)
  c.lineTo(RADIUS, 0)
  c.lineWidth = 1
  c.strokeStyle = 'rgba(255,255,255,0.28)'
  c.stroke()

  if (line && target != null) {
    // Keep the work per frame independent of the length of an imported plan.
    const first = pattern ? 0 : Math.max(0, target - 12)
    const points = line.slice(first, pattern ? line.length : target + 13).map((at) => offset(eye.at, at))
    c.beginPath()
    for (const [i, [x, y]] of points.entries()) {
      const previous = points[i - 1]
      if (!previous || Math.abs(previous[0] - x) > 180 * METRES * Math.cos((eye.at[1] * Math.PI) / 180))
        c.moveTo(x, y)
      else c.lineTo(x, y)
    }
    c.strokeStyle = '#ff5a2a'
    c.lineWidth = 2
    c.stroke()
    if (pattern) {
      dot(c, offset(eye.at, origin), 4, '#9ccbff')
      const next = points[target]
      if (pattern === 'practice' && next) dot(c, next, 4, '#ffb45c')
    } else {
      for (const [i, point] of points.entries()) {
        if (first + i === target) dot(c, point, 4, '#ffb45c')
        else dot(c, point, 2.5, '#f7f6f2')
      }
    }
  } else {
    const [east, north] = offset(eye.at, origin)
    const scale = 60 / Math.max(60, Math.hypot(east, north))
    if (scale < 1) {
      c.beginPath()
      c.moveTo(0, 0)
      c.lineTo(east * scale, north * scale)
      c.strokeStyle = '#9ccbff'
      c.stroke()
    }
    dot(c, [east * scale, north * scale], 4, '#9ccbff')
  }
  c.rotate((-eye.bearing * Math.PI) / 180)
  c.beginPath()
  c.moveTo(0, 10)
  c.lineTo(7, -7)
  c.lineTo(0, -4)
  c.lineTo(-7, -7)
  c.closePath()
  c.lineWidth = 1.5
  c.strokeStyle = '#0b0b0b'
  c.stroke()
  c.fillStyle = '#f7f6f2'
  c.fill()
}

export function FlybyInset(view: View) {
  const [open, toggle] = useState(() => !window.matchMedia('(max-height: 519px), (max-width: 760px)').matches)
  const canvas = useRef<HTMLCanvasElement>(null)
  useLayoutEffect(() => {
    const ctx = canvas.current?.getContext('2d')
    if (ctx) draw(ctx, view)
  })
  const title = t('Plano de orientación')
  return (
    <button
      type="button"
      title={title}
      aria-label={title}
      aria-pressed={open}
      data-flyby-inset
      class={cx(
        'pointer-events-auto cut cut-8 edge relative m-3 grid shrink-0 place-items-center bg-night/85 hover:bg-night',
        open ? 'size-36 compact:size-30 tight:size-24' : 'size-11',
        view.pads && 'absolute! bottom-40 compact:bottom-36 tight:hidden',
      )}
      onClick={() => toggle(!open)}
    >
      {open ? (
        <>
          <canvas ref={canvas} width={SIDE * 2} height={SIDE * 2} class="block h-full w-full" />
          <span class="absolute top-0 left-1/2 -translate-x-1/2 bg-plate px-1 text-xs">{t('N')}</span>
          <span class="absolute right-1 bottom-1 bg-plate px-1 text-xs">50 m</span>
        </>
      ) : (
        <Icon name="map" />
      )}
    </button>
  )
}
