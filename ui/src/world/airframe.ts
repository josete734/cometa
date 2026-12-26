import { cross, unit } from './math'
import { airframeSize } from './observer'
import type { Vec } from './types'

/** Position, normal, sRGB, finish and rotor coordinates. */
export const AIRFRAME_STRIDE = 12
const MATTE = 0
const METAL = 1
const OPTIC = 2
const LIGHT = 3
const DISC = 4
const CANOPY = 8
const CAMERA = 10

/** Motor order and position in the body frame match motors.rs::MIX. */
export const MOTOR_ORDER = [
  [1, -1],
  [1, 1],
  [-1, -1],
  [-1, 1],
] as const

type Ring = [number, number, number, number, number]
const TAU = Math.PI * 2
const shell = 0xe9ebe5
const trim = 0xb9c2c2
const rubber = 0x151d27
const graphite = 0x303f4b
const steel = 0x718493
const copper = 0xdd7937
const orange = 0xfb5621
const azure = 0x16bede
const teal = 0x0e677e
const carbon = 0x232e36

/**
 * Two original ducted quads in millimetres. Static parts are baked once and
 * the four translucent propellers share a second draw. All axes are local
 * (right, nose, up) regardless of the onboard camera or its gimbal.
 */
export function airframe(whoop: boolean) {
  const size = airframeSize(whoop)
  const verts: number[] = []
  const indices: number[] = []
  const vertex = (p: Vec, n: Vec, rgb: number, finish: number, u = 0, v = 0) => {
    verts.push(
      p[0] / 1000,
      p[1] / 1000,
      p[2] / 1000,
      ...n,
      (rgb >> 16) / 255,
      ((rgb >> 8) & 255) / 255,
      (rgb & 255) / 255,
      finish,
      u,
      v,
    )
    return verts.length / AIRFRAME_STRIDE - 1
  }
  const quad = (a: number, b: number, c: number, d: number) => {
    indices.push(a, b, d, a, d, c)
  }

  /** Tapered round rods, caps, lens barrels and motor bells. */
  const tube = (a: Vec, b: Vec, r: number, s: number, rgb: number, finish = MATTE, sides = 10) => {
    const axis: Vec = [b[0] - a[0], b[1] - a[1], b[2] - a[2]]
    const length = Math.hypot(...axis)
    const n = unit(axis)
    const u = unit(cross(n, Math.abs(n[2]) < 0.9 ? [0, 0, 1] : [1, 0, 0]))
    const v = cross(n, u)
    const lo: Vec = [-n[0], -n[1], -n[2]]
    const base = vertex(a, lo, rgb, finish)
    const cap = vertex(b, n, rgb, finish)
    for (let i = 0; i <= sides; i++) {
      const t = (TAU * i) / sides
      const outer: Vec = [0, 0, 0]
      const lower: Vec = [0, 0, 0]
      const upper: Vec = [0, 0, 0]
      const normal: Vec = [0, 0, 0]
      for (const k of [0, 1, 2] as const) {
        outer[k] = u[k] * Math.cos(t) + v[k] * Math.sin(t)
        lower[k] = a[k] + r * outer[k]
        upper[k] = b[k] + s * outer[k]
        normal[k] = outer[k] + ((r - s) * n[k]) / length
      }
      const side = unit(normal)
      const idx = vertex(lower, side, rgb, finish)
      vertex(upper, side, rgb, finish)
      vertex(lower, lo, rgb, finish)
      vertex(upper, n, rgb, finish)
      if (i) {
        quad(idx - 4, idx, idx - 3, idx + 1)
        indices.push(base, idx + 2, idx - 2, cap, idx - 1, idx + 3)
      }
    }
  }

  /** Rounded horizontal sections, from the belly up to the canopy. */
  const pod = (rings: Ring[], rgb: number, finish = MATTE, power = 0.6) => {
    const sides = 24
    const signed = (v: number) => Math.sign(v) * Math.abs(v) ** power
    const at = (section: number, i: number): Vec => {
      const [x, y, z, rx, ry] = rings[Math.max(0, Math.min(section, rings.length - 1))] as Ring
      const angle = (TAU * i) / sides
      return [x + rx * signed(Math.cos(angle)), y + ry * signed(Math.sin(angle)), z]
    }
    const start = verts.length / AIRFRAME_STRIDE
    for (let j = 0; j < rings.length; j++) {
      for (let i = 0; i < sides; i++) {
        const a = at(j, i - 1)
        const b = at(j, i + 1)
        const c = at(j - 1, i)
        const d = at(j + 1, i)
        const n = unit(cross([b[0] - a[0], b[1] - a[1], 0], [d[0] - c[0], d[1] - c[1], d[2] - c[2]]))
        const here = vertex(at(j, i), n, rgb, finish)
        if (j) {
          const next = start + sides * j + ((i + 1) % sides)
          quad(here - sides, next - sides, here, next)
        }
      }
    }
    for (const j of [0, rings.length - 1]) {
      const [x, y, z] = rings[j] as Ring
      const n: Vec = [0, 0, j === 0 ? -1 : 1]
      const centre = vertex([x, y, z], n, rgb, finish)
      for (let i = 0; i <= sides; i++) {
        const here = vertex(at(j, i), n, rgb, finish)
        if (i) indices.push(centre, here - 1, here)
      }
    }
  }

  /** Each duct has a dark inside, a bevel, two lips and a visible colour band. */
  const duct = (x: number, y: number, r: number, height: number) => {
    const segments = 36
    const wall = whoop ? 1.18 : 1.84
    const arc = (
      inner: number,
      bottom: number,
      outer: number,
      top: number,
      rgb: number,
      from = 0,
      to = 36,
    ) => {
      const delta = unit([top - bottom, 0, inner - outer])
      for (let i = from; i <= to; i++) {
        const angle = (TAU * i) / segments
        const c = Math.cos(angle)
        const s = Math.sin(angle)
        const n: Vec = [delta[0] * c, delta[0] * s, delta[2]]
        const a = vertex([x + inner * c, y + inner * s, bottom], n, rgb, MATTE)
        vertex([x + outer * c, y + outer * s, top], n, rgb, MATTE)
        if (i > from) quad(a - 2, a, a - 1, a + 1)
      }
    }
    const skin = whoop ? azure : shell
    arc(r, -height + 0.65, r, height - 0.65, skin)
    arc(r, height - 0.65, r - 0.65, height, skin)
    arc(r - 0.65, height, r - wall, height, whoop ? 0x7fefff : shell)
    arc(r - wall, height, r - wall, -height, whoop ? teal : graphite)
    arc(r - wall, -height, r - 0.65, -height, whoop ? azure : trim)
    arc(r - 0.65, -height, r, -height + 0.65, skin)
    arc(r + 0.05, -height + 0.85, r + 0.05, -height + 2.45, whoop ? teal : steel)
    const start = y < 0 ? 23 : 5
    arc(r + 0.14, -height + 1.0, r + 0.14, height - 0.72, y > 0 ? orange : graphite, start, start + 8)
    for (const i of [start + 1, start + 3, start + 5]) {
      arc(r + 0.23, -height + 1.95, r + 0.23, height - 1.9, y > 0 ? shell : steel, i, i + 1)
    }
  }

  const x = size.x * 1000
  const y = size.y * 1000
  const radius = size.guard * 1000
  const half = whoop ? 4.7 : 6.7
  const hub = whoop ? 4.35 : 6.3
  const propZ = half - 2.3
  const leg = -1000 * size.bottom
  for (const [sx, sy] of MOTOR_ORDER) {
    const a = sx * x
    const b = sy * y
    duct(a, b, radius, half)
    // Moulded arms below the propeller plane and slim, radial motor struts.
    tube([sx * 8, sy * 8, -5], [a, b, -5], whoop ? 2.3 : 3.8, whoop ? 1.7 : 3.0, whoop ? teal : graphite)
    for (let j = 0; j < 3; j++) {
      const angle = (TAU * j) / 3 + sx * sy * 0.42
      const end: Vec = [a + Math.cos(angle) * (radius - 0.5), b + Math.sin(angle) * (radius - 0.5), 1 - half]
      tube([a, b, -3.5], end, 1.55, 1.0, whoop ? azure : trim, MATTE, 6)
    }
    tube([a, b, leg], [a, b, leg + 2.9], 3.1, 3.5, rubber)
    tube([a, b, leg + 2.85], [a, b, -5], 3.5, hub, whoop ? teal : trim)
    tube([a, b, -6], [a, b, -1.3], hub, hub, copper, METAL, 16)
    tube([a, b, -2], [a, b, propZ], hub + 0.12, hub - 0.22, graphite, METAL, 16)
    tube([a, b, propZ], [a, b, propZ + 1.35], hub * 0.66, hub * 0.57, rubber)
    tube([a, b, propZ + 1.36], [a, b, propZ + 1.84], 1.65, 1.39, steel, METAL, 6)
    // Front marker lights are cold white, rear markers red. Their shapes and
    // locations remain unambiguous in silhouette or when the motors stop.
    const tip = b + sy * radius
    tube([a - 4.8, tip, 0.65], [a + 4.8, tip, 0.65], 2.18, 2.18, rubber)
    tube(
      [a - 3.8, tip + sy * 1.62, 0.65],
      [a + 3.8, tip + sy * 1.62, 0.65],
      1.42,
      1.42,
      sy > 0 ? 0xcdfff9 : 0xff2415,
      LIGHT,
    )
    if (!whoop) {
      // The larger airframe has guards above the props too.
      for (const angle of [0.68, 2.46]) {
        const dx = Math.cos(angle) * (radius - 0.85)
        const dy = Math.sin(angle) * (radius - 0.85)
        tube([a - dx, b - dy, half - 0.1], [a, b, half + 2.0], 0.92, 0.74, trim, MATTE, 6)
        tube([a, b, half + 2.0], [a + dx, b + dy, half - 0.1], 0.74, 0.92, trim, MATTE, 6)
      }
    }
  }

  if (whoop) {
    pod(
      [
        [0, -3, -14.8, 7.5, 23],
        [0, -3, -13.1, 9.0, 24.5],
        [0, -3, -7, 9, 24.5],
        [0, -3, -6.2, 8, 24],
      ],
      graphite,
    )
    pod(
      [
        [0, -5, -14.95, 9.2, 4.0],
        [0, -5, -4.8, 9.2, 4.0],
      ],
      orange,
    )
    pod(
      [
        [0, 0, -6, 11, 15],
        [0, 0, -3, 15, 17],
        [0, 0, 2, 14, 16],
      ],
      carbon,
    )
    pod(
      [
        [0, 2, 0, 14.4, 17.4],
        [0, 2, 7, 13.3, 17.0],
        [0, 3, 14, 10.6, 14.1],
        [0, 5, 20, 7.3, 9.1],
        [0, 5, 21.5, 4.2, 6],
      ],
      orange,
      CANOPY,
      0.78,
    )
    pod(
      [
        [0, 1.8, 19.5, 5.0, 7.5],
        [0, 2.4, 21.2, 4.5, 7.4],
        [0, 2.5, 21.9, 3.8, 7.1],
      ],
      graphite,
    )
    tube([0, -4, 21.85], [0, 4.5, 21.85], 0.62, 0.62, azure)
    for (const sx of [-1, 1]) {
      tube([sx * 13, 9, 0], [sx * 9.8, 6, 16], 1.88, 1.51, graphite)
      tube([sx * 13, -9, 0], [sx * 9.8, 6, 16], 2.1, 1.45, graphite)
      tube([sx * 12.5, 3, 12], [sx * 13.3, 3, 12], 1.35, 1.35, steel, METAL, 6)
      tube([sx * 5, -12, 6], [sx * 6, -19, 12], 1.3, 0.8, steel, METAL)
    }
    tube([0, -8, 6], [0, -28, 20], 1.26, 0.95, rubber)
    tube([0, -28, 20], [0, -36, 25], 2.25, 2.25, graphite)
    tube([-5, -16, 3], [5, -16, 3], 1.65, 1.65, 0xff3316, LIGHT)
  } else {
    pod(
      [
        [0, 0, -16, 10, 26],
        [0, 0, -13, 15.2, 34],
        [0, 0, -6, 18.3, 43],
        [0, 0, 1, 18.7, 46],
      ],
      graphite,
    )
    pod(
      [
        [0, -4, -16.5, 10, 29],
        [0, -4, -13, 12.5, 31],
        [0, -4, -10, 13, 31],
      ],
      trim,
    )
    pod(
      [
        [0, 0, 0, 19, 45],
        [0, 0, 6, 19.5, 46],
        [0, -1, 13, 16.3, 42],
        [0, -1, 18, 11, 33],
        [0, 0, 19.3, 7, 27],
      ],
      shell,
      CANOPY,
    )
    pod(
      [
        [0, -5, 18.9, 5.4, 21],
        [0, -5, 19.7, 4.7, 19],
      ],
      graphite,
    )
    pod(
      [
        [0, -7, 19.7, 3.4, 15.2],
        [0, -7, 19.88, 3.3, 15],
      ],
      orange,
    )
    tube([0, -15, 19.84], [0, -15, 20.2], 2.65, 2.65, graphite, MATTE, 16)
    for (let k = 0; k < 4; k++)
      tube([0, -7 + 3.1 * k, 19.98], [0, -7 + 3.1 * k, 20.22], 0.84, 0.84, 0xbefff3, LIGHT)
    for (const side of [-1, 1]) {
      tube([side * 13, 23, 5], [side * 12, 43, 0], 4.6, 3.8, graphite)
      tube([side * 12, 43, 0], [side * 8, 43, 0], 3.72, 3.3, steel, METAL)
      for (let j = 0; j < 4; j++) {
        tube([side * 16.8, -20 + j * 4, 11], [side * 18.6, -21 + j * 4, 5], 1.28, 1.28, rubber, MATTE, 6)
      }
      tube([side * 10, -39, -5], [side * 15, -44, 3], 2, 1.8, trim)
    }
    tube([-8, -45, 2], [8, -45, 2], 3.2, 3.2, graphite)
    tube([-6, -47, 2], [6, -47, 2], 1.65, 1.65, 0xff271d, LIGHT)
    tube([0, 8, -14], [0, 8, -17], 5.2, 4.35, rubber)
    tube([0, 8, -17], [0, 8, -17.4], 3.45, 3.3, 0x193b51, OPTIC)
  }

  // The barrel points out of the nose. A layered front element reflects the sky.
  const forward = whoop ? 15 : 45
  const lift = whoop ? 11 : 0
  const point = (t: number): Vec => [0, forward + t, lift]
  const optic = whoop ? 6.4 : 9.8
  const bodyW = optic * 1.13
  const bodyL = whoop ? 5.3 : 7
  pod(
    [
      [0, forward - 1, lift - optic, bodyW - 2, bodyL - 1.6],
      [0, forward - 1, lift - optic + 2, bodyW, bodyL],
      [0, forward - 1, lift + optic - 2, bodyW, bodyL],
      [0, forward - 1, lift + optic, bodyW - 2, bodyL - 1.6],
    ],
    rubber,
    CAMERA + MATTE,
  )
  tube(point(2.5), point(6), optic, optic, graphite, CAMERA + MATTE, 24)
  tube(point(6), point(6.7), optic, optic * 0.88, steel, CAMERA + METAL, 24)
  tube(point(6.7), point(7.7), optic * 0.88, optic * 0.84, rubber, CAMERA + METAL, 24)
  tube(point(7.7), point(8.15), optic * 0.68, optic * 0.65, 0x143650, CAMERA + OPTIC, 24)
  tube(point(8.15), point(8.3), optic * 0.41, optic * 0.36, 0x0a1422, CAMERA + OPTIC, 24)

  const opaque = indices.length
  for (const [i, [sx, sy]] of MOTOR_ORDER.entries()) {
    const a = verts.length / AIRFRAME_STRIDE
    for (const v of [-1, 1])
      for (const u of [-1, 1]) {
        const reach = radius - (whoop ? 2.1 : 2.65)
        vertex(
          [sx * x + u * reach, sy * y + v * reach, propZ],
          [0, 0, 1],
          whoop ? 0xf3ebd8 : 0x232932,
          DISC + i,
          u,
          v,
        )
      }
    quad(a, a + 1, a + 2, a + 3)
  }
  return { vertices: new Float32Array(verts), indices: new Uint16Array(indices), opaque }
}
