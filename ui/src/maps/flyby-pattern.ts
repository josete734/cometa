import type { Place } from '../map/MapView'
import { STREET_HEIGHT } from './flyby-camera'
import { type FlybyPath, makePath } from './flyby-path'
import { type Course, course } from './flyby-practice'
import type { Route } from './plan/types'

export type Pattern = 'orbit' | 'sweep'

const RAD = Math.PI / 180
const METRES = 6_371_008.8 * RAD
const compass = (degrees: number) => ((degrees % 360) + 360) % 360

/** A camera track for the local map. All offsets are relative to the reference
 * point and the initial view, with x to the right and y straight ahead. */
export function pattern(
  kind: Pattern,
  centre: Place,
  bearing: number,
  height: number,
  radius: number,
  reverse: boolean,
): { path: FlybyPath; line: Place[]; pitch: number; practice: Course | null } | null {
  if (
    (kind !== 'orbit' && kind !== 'sweep') ||
    !Array.isArray(centre) ||
    centre.length !== 2 ||
    ![centre[0], centre[1], bearing, height].every(Number.isFinite) ||
    Math.abs(centre[0]) > 180 ||
    Math.abs(centre[1]) > 85 ||
    height < STREET_HEIGHT ||
    height > 180 ||
    ![20, 40, 80].includes(radius) ||
    typeof reverse !== 'boolean'
  )
    return null

  const heading = compass(bearing)
  const sin = Math.sin(heading * RAD)
  const cos = Math.cos(heading * RAD)
  const east = METRES * Math.cos(centre[1] * RAD)
  const line: Place[] = []
  const angles: number[] = []
  const stops: boolean[] = []
  function add(x: number, y: number, angle: number, stop: boolean) {
    const lon = centre[0] + (x * cos + y * sin) / east
    const lat = centre[1] + (y * cos - x * sin) / METRES
    line.push([lon > 180 ? lon - 360 : lon < -180 ? lon + 360 : lon, lat])
    angles.push(angle)
    stops.push(stop)
  }

  if (kind === 'orbit') {
    // Close the circle exactly, retaining the full turn for interpolation.
    for (let i = 0; i <= 96; i++) {
      const angle = (i * 360) / 96
      const theta = (angle % 360) * RAD
      add(-radius * Math.sin(theta), -radius * Math.cos(theta), angle, i % 24 === 0)
    }
  } else {
    // Tangent half circles use an extra quarter-radius beyond the ends
    // of the five full-length passes. Each join has a single shared stop.
    const turn = radius / 4
    for (let i = 0; i < 5; i++) {
      const x = -radius + i * 2 * turn
      const direction = i % 2 ? -1 : 1
      const angle = direction === 1 ? 0 : 180
      add(x, -direction * radius, angle, true)
      add(x, direction * radius, angle, true)
      if (i === 4) break
      for (let j = 1; j < 24; j++) {
        const yaw = (j * 180) / 24
        add(
          x + turn * (1 - Math.cos(yaw * RAD)),
          direction * (radius + turn * Math.sin(yaw * RAD)),
          angle + direction * yaw,
          false,
        )
      }
    }
  }
  if (line.some(([, lat]) => Math.abs(lat) > 85)) return null
  if (reverse) {
    line.reverse()
    angles.reverse()
    stops.reverse()
  }

  // Keep the tightest turn below 30 degrees per second at normal playback.
  const speed = Math.min(6, radius / 8)
  const points: Route = line.map(([lon, lat]) => [lon, lat, height, 0, false])
  const path = makePath(points, speed)
  if (!path) return null
  // Retain makePath's private stops for coverage and tracing. A camera
  // looks at the centre or along a tangent, independent of chord bearings.
  const sample = path.sample
  const times = path.arrivals.slice()
  const start = heading + (reverse && kind === 'sweep' ? 180 : 0)
  path.sample = (seconds) => {
    const frame = sample(seconds)
    const i = frame.index
    const angle = angles[i] as number
    const previous = angles[i - 1] ?? angle
    const t = times[i - 1] ?? 0
    const u = i === 0 ? 0 : Math.min(1, (seconds - t) / ((times[i] as number) - t))
    frame.bearing = compass(start + previous + (angle - previous) * u)
    frame.height = height
    return frame
  }
  const pitch = kind === 'orbit' ? Math.min(85, Math.atan2(radius, height) / RAD) : 0
  return { path, line, pitch, practice: course(points, path, null, stops) }
}
