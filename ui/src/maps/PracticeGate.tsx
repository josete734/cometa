import { useSignal } from '@preact/signals'
import { MercatorCoordinate } from 'maplibre-gl'
import { useLayoutEffect, useMemo, useRef } from 'preact/hooks'
import { clamp } from '../lib/format'
import { type Place, useMap } from '../map/MapView'
import { CAMERA_FOV, type CameraPose } from './flyby-camera'

interface Aim {
  eye: CameraPose
  gate: { at: Place; height: number }
  pitch: number
  roll: number
  ready: boolean
}

interface Frame {
  width: number
  height: number
  latitude: number
  ground?: (at: Place) => number | null
}

type Marker = { x: number; y: number; arrow?: number; foot?: [number, number] }
const RAD = Math.PI / 180
const FOCAL = 0.5 / Math.tan((CAMERA_FOV * RAD) / 2)

/** Project a point above the drawing. Map.project() would anchor it to the
 * ground. Like Lens, use CSS pixels, Mercator scale at the view centre,
 * positive clockwise bearing and the inverse of the camera's roll. */
export function projectGate(
  { eye, gate, pitch, roll, ready }: Aim,
  { width, height, latitude, ground }: Frame,
): Marker | null {
  if (!(width > 0 && height > 0)) return null
  const origin = MercatorCoordinate.fromLngLat(eye.at)
  const target = MercatorCoordinate.fromLngLat(gate.at)
  const unit = MercatorCoordinate.fromLngLat([0, latitude]).meterInMercatorCoordinateUnits()
  const dx = target.x - origin.x
  const east = (dx - Math.round(dx)) / unit
  const north = (origin.y - target.y) / unit
  const rise = gate.height - eye.height
  const up = rise + (ground?.(gate.at) ?? 0) - (ground?.(eye.at) ?? 0)
  const yaw = eye.bearing * RAD
  const forward = east * Math.sin(yaw) + north * Math.cos(yaw)
  const right = east * Math.cos(yaw) - north * Math.sin(yaw)
  const sin = Math.sin(pitch * RAD)
  const cos = Math.cos(pitch * RAD)
  const down = -forward * cos - up * sin
  const depth = forward * sin - up * cos
  const bank = Math.sin(roll * RAD)
  const level = Math.cos(roll * RAD)
  const u = right * level + down * bank
  const v = down * level - right * bank
  if (![u, v, depth].every(Number.isFinite)) return null

  const cx = width / 2
  const cy = height / 2
  const focal = height * FOCAL
  const top = Math.min(88, height * 0.35)
  const bottom = height - Math.min(56, height * 0.25)
  const inset = width < 860 || height < 300 ? 136 : 188
  if (depth > 0.05) {
    const x = cx + (u * focal) / depth
    const y = cy + (v * focal) / depth
    if (x >= 22 && x <= width - 22 && y >= top && y <= bottom - 20 && (x >= inset || y <= height - inset)) {
      // The same vertical projected at the foot. A dashed tether never
      // extends into the credits, even if the ground is below the frame.
      const base = focal / (depth + gate.height * cos)
      const fx = cx + (u + gate.height * sin * bank) * base - x
      const fy = cy + (v + gate.height * sin * level) * base - y
      if (Math.hypot(fx, fy) < 24 || fy <= 0) return { x, y }
      const length = Math.min(1, (bottom - y) / fy)
      return { x, y, foot: [fx * length, fy * length] }
    }
  }

  // Inside the stop the target can be exactly at the lens, or behind it.
  // Keep the hold ring steady instead of flipping the arrow on each side.
  if (ready || Math.hypot(east, north, rise) < 0.05) return { x: cx, y: cy }

  // Use the direction before perspective division. Behind the camera a
  // negative depth would mirror the arrow. Leave space for the inset, the
  // top instruments and the attribution on the smallest supported view.
  const margin = Math.min(22, width / 4, (bottom - top) / 3)
  const mid = (top + bottom) / 2
  // Off screen, an unloaded terrain tile can report zero elevation. Guide
  // by the difference in camera heights, just like the numerical readout.
  const guide = -forward * cos - rise * sin
  const angle =
    Math.hypot(right, guide) < 1e-8
      ? Math.PI / 2
      : Math.atan2(guide * level - right * bank, right * level + guide * bank)
  const ex = Math.cos(angle)
  const ey = Math.sin(angle)
  const scale = Math.min((cx - margin) / Math.abs(ex), ((bottom - top) / 2 - margin) / Math.abs(ey))
  const y = mid + ey * scale
  const x = Math.max(y > height - inset ? Math.min(cx, inset) : margin, cx + ex * scale)
  return { x, y, arrow: angle / RAD }
}

/** A visual cue only. It deliberately remains legible through map geometry
 * and makes no statement about the space between the eye and the goal. */
export function PracticeGate(props: Aim & { progress: number }) {
  const map = useMap()
  const latest = useRef(props)
  const marker = useSignal<Marker | null>(null)
  const draw = useMemo(() => {
    const ground = (at: Place) => map.queryTerrainElevation(at)
    return () => {
      const canvas = map.getCanvas()
      const next = projectGate(latest.current, {
        width: canvas.clientWidth,
        height: canvas.clientHeight,
        latitude: map.getCenter().lat,
        ground: map.getTerrain() ? ground : undefined,
      })
      const last = marker.peek()
      if (
        next?.x !== last?.x ||
        next?.y !== last?.y ||
        next?.arrow !== last?.arrow ||
        next?.foot?.[0] !== last?.foot?.[0] ||
        next?.foot?.[1] !== last?.foot?.[1]
      )
        marker.value = next
    }
  }, [map, marker])
  // Lens requests a render for each camera change. One listener also covers
  // resize and late terrain tiles. A stationary hold only updates the arc.
  useLayoutEffect(() => {
    const previous = latest.current
    latest.current = props
    if (previous.gate !== props.gate || previous.ready !== props.ready) draw()
  }, [draw, props])
  useLayoutEffect(() => {
    draw()
    map.on('render', draw)
    return () => void map.off('render', draw)
  }, [map, draw])

  const point = marker.value
  if (!point) return null
  const { x, y, arrow, foot } = point
  const progress = clamp(props.progress, 0, 1)
  return (
    <svg
      data-practice-gate=""
      data-visible={arrow === undefined ? 'true' : 'false'}
      aria-hidden="true"
      class="pointer-events-none absolute top-0 left-0 overflow-visible"
      style={{
        transform: `translate(${x - 24}px, ${y - 24}px)`,
        color: props.ready ? 'var(--color-mint)' : 'var(--color-ice)',
      }}
      width="48"
      height="48"
      viewBox="-24 -24 48 48"
      stroke="var(--color-night)"
      stroke-linejoin="round"
      fill="currentColor"
    >
      {arrow !== undefined ? (
        <g transform={`rotate(${arrow})`}>
          <path d="M17 0 -12 -12 -6 0 -12 12Z" stroke-width="3" />
          <path d="M-15 -8 -11 0 -15 8" stroke="currentColor" stroke-width="2" fill="none" />
        </g>
      ) : (
        <>
          {foot && (
            <g opacity=".8">
              <line x2={foot[0]} y2={foot[1]} stroke-width="3" />
              <line
                x2={foot[0]}
                y2={foot[1]}
                stroke="currentColor"
                stroke-dasharray="3 4"
                stroke-width="1.5"
              />
            </g>
          )}
          <circle r="16" stroke-width="6" fill="var(--color-night)" fill-opacity=".26" />
          <circle
            r="16"
            stroke="currentColor"
            stroke-opacity={props.ready ? 0.4 : 1}
            stroke-width="2.5"
            stroke-dasharray="8 4.566"
            fill="none"
          />
          <path d="M-5 -21H5 M-5 21H5 M-21 -5V5 M21 -5V5" stroke-width="4" />
          <path d="M-5 -21H5 M-5 21H5 M-21 -5V5 M21 -5V5" stroke="currentColor" stroke-width="2" />
          <circle r="4" stroke-width="2" />
          {progress > 0 && (
            <circle
              r="16"
              pathLength="1"
              transform="rotate(-90)"
              fill="none"
              stroke="var(--color-mint)"
              stroke-width="4"
              stroke-dasharray={`${progress} 1`}
            />
          )}
        </>
      )}
    </svg>
  )
}
