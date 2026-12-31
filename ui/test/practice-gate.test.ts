import { describe, expect, it, vi } from 'vitest'
import type { Place } from '../src/map/MapView'
import { CAMERA_FOV } from '../src/maps/flyby-camera'
import { projectGate } from '../src/maps/PracticeGate'

vi.mock('../src/map/MapView', () => ({ useMap: vi.fn() }))

type Aim = Parameters<typeof projectGate>[0]
type Frame = Parameters<typeof projectGate>[1]
const rad = Math.PI / 180
const frame: Frame = { width: 1024, height: 600, latitude: 0 }
const focal = frame.height / (2 * Math.tan((CAMERA_FOV * rad) / 2))
const eye = { at: [0, 0] as Place, height: 35, bearing: 0 }

// Exact inverse Web Mercator grid, in metres at the equator. All points
// and elevations are synthetic and the test never needs a map or WebGL.
function gate(east: number, north: number, height = 35) {
  const radius = 6371008.8
  const at: Place = [east / radius / rad, Math.atan(Math.sinh(north / radius)) / rad]
  return { at, height }
}

function project(target: Aim['gate'], options: Partial<Aim> = {}, display = frame) {
  const marker = projectGate({ eye, gate: target, pitch: 83, roll: 0, ready: false, ...options }, display)
  if (!marker) throw new Error('No marker on a sized canvas')
  return marker
}

describe('practice target in the camera perspective', () => {
  it('uses the camera field of view, the CSS height and the optical axis', () => {
    for (const pitch of [0, 45, 72, 83, 85]) {
      const centre = gate(0, 20 * Math.tan(pitch * rad), 15)
      const point = project(centre, { pitch })
      expect(point.arrow).toBeUndefined()
      expect(point.x).toBeCloseTo(512, 6)
      expect(point.y).toBeCloseTo(300, 6)
    }
    const point = project(gate(10, 100))
    expect(point.x).toBeCloseTo(512 + (10 * focal) / (100 * Math.cos(7 * rad)), 6)
    expect(point.y).toBeCloseTo(300 - focal * Math.tan(7 * rad), 6)
    const wide = project(gate(10, 100), {}, { ...frame, width: 1400 })
    expect(wide.x - point.x).toBeCloseTo((1400 - 1024) / 2, 6)
    expect(wide.y).toBe(point.y)
  })

  it('rotates a banked eastward view counterclockwise in screen coordinates', () => {
    const target = gate(100, -12, 35 - 100 * Math.tan(7 * rad))
    const east = { ...eye, bearing: 90 }
    const flat = project(target, { eye: east })
    expect(flat.x).toBeGreaterThan(512)
    expect(flat.y).toBeCloseTo(300, 6)
    for (const roll of [-8, 8]) {
      const banked = project(target, { eye: east, roll })
      expect(banked.x).toBeCloseTo(512 + (flat.x - 512) * Math.cos(roll * rad), 6)
      expect(banked.y).toBeCloseTo(300 - (flat.x - 512) * Math.sin(roll * rad), 6)
    }
  })

  it('accounts for both elevations and projects the tether down to local ground', () => {
    const target = gate(8, 180, 25)
    const raised = project(target, {}, { ...frame, ground: (at) => (at === eye.at ? 200 : 210) })
    const level = project(gate(8, 180))
    expect(raised.x).toBeCloseTo(level.x, 6)
    expect(raised.y).toBeCloseTo(level.y, 6)
    expect(raised.foot).toBeDefined()
    const base = project(gate(8, 180, 10))
    expect(raised.x + (raised.foot?.[0] ?? 0)).toBeCloseTo(base.x, 6)
    expect(raised.y + (raised.foot?.[1] ?? 0)).toBeCloseTo(base.y, 6)
    expect(project(target, {}, { ...frame, ground: () => null })).toEqual(project(target))
  })

  it('applies the view-centre scale near the poles and takes the short way across the dateline', () => {
    for (const lat of [-85, 85]) {
      const polar = { ...eye, at: [179.9999, lat] as Place }
      const target = { at: [-179.9999, lat] as Place, height: 15 }
      const edge = project(target, { eye: polar, pitch: 0 }, { ...frame, latitude: lat })
      const east = 0.0002 * rad * 6371008.8 * Math.cos(lat * rad)
      expect(edge.x).toBeCloseTo(512 + (east * focal) / 20, 6)
      expect(edge.y).toBeCloseTo(300, 6)
      expect(edge.arrow).toBeUndefined()
    }
  })

  it('does not mirror the arrow behind the camera or divide by zero in a vertical view', () => {
    const right = project(gate(40, -20))
    const left = project(gate(-40, -20))
    expect(right.x).toBeGreaterThan(512)
    expect(left.x).toBeLessThan(512)
    expect(Math.abs(right.arrow ?? 180)).toBeLessThan(45)
    expect(Math.abs(left.arrow ?? 0)).toBeGreaterThan(135)
    expect(project(gate(0, -20)).arrow).toBeCloseTo(90)
    expect(project(gate(0, 20), { pitch: 0 }).arrow).toBeCloseTo(-90)
    expect(project(gate(0, 0, 40)).arrow).toBeCloseTo(-90)
    expect(project(gate(0, 0, 30)).arrow).toBeCloseTo(90)
  })

  it('keeps the hold ring steady when the goal falls on or just behind the eye', () => {
    expect(project(gate(0, 0))).toEqual({ x: 512, y: 300 })
    expect(project(gate(0.25, -0.5), { ready: true })).toEqual({ x: 512, y: 300 })
    expect(project(gate(0.25, -0.5)).arrow).toBeDefined()
  })

  it('keeps the off-screen arrow level when the distant terrain tile is missing', () => {
    const terrain = { ...frame, ground: (at: Place) => (at === eye.at ? 650 : 0) }
    const east = gate(100, 0)
    expect(project(east, {}, terrain).arrow).toBeCloseTo(0)
    expect(project(east, { roll: 12 }, terrain).arrow).toBeCloseTo(-12)
    expect(project(gate(100, 0, 60), {}, terrain).arrow).toBeLessThan(-10)
  })

  it('keeps arrows clear of telemetry, credits and inset, including short maps at 640×400', () => {
    for (const [width, height] of [
      [640, 210],
      [640, 230],
      [1280, 600],
    ] as const) {
      const screen = { ...frame, width, height }
      for (let angle = 0; angle < 360; angle += 5) {
        const a = angle * rad
        const target = gate(50 * Math.cos(a), 50 * Math.sin(a))
        const point = project(target, { pitch: 0 }, screen)
        expect(Number.isFinite(point.arrow)).toBe(true)
        expect(point.x).toBeGreaterThanOrEqual(20)
        expect(point.x).toBeLessThanOrEqual(width - 20)
        expect(point.y).toBeGreaterThanOrEqual(70 + 18)
        expect(point.y).toBeLessThanOrEqual(height - 48 - 18)
        const corner = width === 640 ? 136 : 188
        expect(point.x >= corner || point.y <= height - corner).toBe(true)
      }
      const level = project(gate(0, 100), {}, screen)
      expect(level.arrow).toBeUndefined()
      expect(level.y + (level.foot?.[1] ?? 0)).toBeLessThanOrEqual(height - 48)
    }
  })

  it('hides the cue on an unsized canvas or a nonfinite terrain value', () => {
    const aim = { eye, gate: gate(0, 100), pitch: 83, roll: 0, ready: false }
    expect(projectGate(aim, { ...frame, width: 0 })).toBeNull()
    expect(projectGate(aim, { ...frame, height: 0 })).toBeNull()
    expect(projectGate(aim, { ...frame, ground: () => NaN })).toBeNull()
  })
})
