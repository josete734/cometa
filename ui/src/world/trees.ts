import { dice } from './materials'
import { cross, unit } from './math'
import type { Vec } from './types'

/**
 * The trees of El Encinar: holm oak, stone pine and scrub, in the order the core
 * sends them. Wood is measured in trunk radii and fractions of the height. The
 * crown lives in the unit ball that the simulator collides with. Only the tips of
 * the outermost sprays leave it, and a twig that thin does not stop a drone.
 */
export interface TreeMesh {
  /** Position, normal, part (0 wood, 1 the dark heart of the crown, 2 sprays of leaves) and open sky. */
  verts: Float32Array<ArrayBuffer>
  indices: Uint32Array<ArrayBuffer>
}

interface Habit {
  /** Width of the crown over its height, to keep its leaves and its clumps round. */
  tall: number
  /** Where the underside is browsed flat, from -1 (a whole ball) to 0. */
  floor: number
  /** Rounded masses of leaves and sprays on each: near the camera and far away. */
  clumps: readonly [number, number]
  sprays: readonly [number, number]
  /** Half a side of each spray. */
  size: readonly [number, number]
}

const HABITS: readonly Habit[] = [
  { tall: 1.5, floor: -0.66, clumps: [36, 17], sprays: [34, 15], size: [0.1, 0.17] },
  { tall: 2.15, floor: -0.4, clumps: [28, 13], sprays: [30, 13], size: [0.1, 0.18] },
  { tall: 2.4, floor: -0.9, clumps: [15, 6], sprays: [22, 10], size: [0.15, 0.27] },
]

type Joint = [number, number, number, number]

export function treeMesh(kind: number, near: boolean, fir = false): TreeMesh {
  const habit = HABITS[kind] as Habit
  const rand = dice(294 + kind)
  const points: number[] = []
  const triangles: number[] = []
  const limb = (bones: Joint[], sides: number) => {
    const joints = near ? supple(bones) : bones
    const base = points.length / 8
    for (const [j, [x, y, z, width]] of joints.entries()) {
      const a = joints[Math.max(0, j - 1)] as Joint
      const b = joints[Math.min(joints.length - 1, j + 1)] as Joint
      const axis = unit([b[0] - a[0], b[1] - a[1], (b[2] - a[2]) * 25])
      const side = unit(cross(axis, [1, 0, 0]))
      const up = cross(axis, side)
      for (let k = 0; k < sides; k++) {
        const angle = (2 * Math.PI * k) / sides + (near ? 0.043 : 0.13) * j
        const n: Vec = [0, 0, 0]
        for (const i of [0, 1, 2] as const) n[i] = Math.cos(angle) * side[i] + Math.sin(angle) * up[i]
        const radius = width * (0.92 + 0.15 * rand())
        const light = 0.56 + 0.24 * Math.min(1, Math.max(0, z * 8)) + 0.09 * n[2]
        points.push(x + radius * n[0], y + radius * n[1], z + (radius * n[2]) / 25, ...n, 0, light)
        if (!j) continue
        const u = base + j * sides + k
        const v = base + j * sides + ((k + 1) % sides)
        triangles.push(u - sides, v - sides, v, v, u, u - sides)
      }
    }
  }
  // Leaves first: the corner of a spray comes from the index of its vertex.
  if (fir) whorls(points, triangles, rand, near)
  else leaves(habit, near ? 0 : 1, points, triangles, rand)
  // Its own dice: the same boughs near and far away, however many leaves were drawn.
  const grain = dice(911 + kind)
  if (kind === 0) oak(limb, grain, near)
  if (fir)
    limb(
      [
        [0, 0, -0.05, 1.3],
        [0, 0, 0.2, 0.88],
        [0.12, 0, 0.57, 0.56],
        [0, 0, 0.98, 0.05],
      ],
      near ? 9 : 5,
    )
  else if (kind === 1) pine(limb, grain, near)
  return { verts: new Float32Array(points), indices: new Uint32Array(triangles) }
}

// Drooping overlapping sprays on a spiral around one leader. Both LODs,
// their shadows and the four distant portraits use the same crown envelope.
function whorls(points: number[], triangles: number[], rand: () => number, near: boolean) {
  const count = near ? 132 : 63
  for (let i = 0; i < count; i++) {
    const t = (i + 0.5) / count
    const a = 2.399963 * i + 0.18 * rand()
    const c = Math.cos(a),
      s = Math.sin(a)
    const reach = (0.79 + 0.21 * rand()) * (1 - t) ** 0.72 * Math.min(1, 0.64 + 4 * t)
    const z = -0.77 + 1.76 * t
    const open = 0.36 + t * 0.49
    const n: Vec = [c * 0.8, s * 0.8, 0.6]
    for (let j = 0; j < (near ? 5 : 3); j++) {
      const along = j === 0 ? 0.34 : 0.66 + 0.34 * rand()
      const len = (j === 0 ? 0.48 : 0.295) * reach
      const half = (near ? 0.24 : 0.43) * Math.max(0.18, reach)
      const base = points.length / 8
      const tilt = (rand() - 0.5) * 1.3
      for (const [x, y] of [
        [-1, -1],
        [1, -1],
        [-1, 1],
        [1, 1],
      ] as const) {
        const d = reach * along + x * len
        const w = y * half + tilt * reach * 0.34
        points.push(
          c * d - s * w,
          s * d + c * w,
          z - x * 0.08 - d * 0.13 + tilt * y * 0.13,
          ...n,
          2,
          open + 0.13 * x,
        )
      }
      triangles.push(base, base + 1, base + 3, base, base + 3, base + 2)
    }
  }
}

/**
 * A crown reads as a heap of rounded masses with dark gaps between them, not as
 * one ball of leaves. Every spray faces its own way, so an outline is always
 * made of leaves and never of the edge of a sheet.
 */
function leaves(habit: Habit, level: 0 | 1, points: number[], triangles: number[], rand: () => number) {
  const { tall, floor } = habit
  const count = habit.clumps[level]
  const sprays = habit.sprays[level]
  const size = habit.size[level]
  const any = (): Vec => [rand() * 2 - 1, rand() * 2 - 1, rand() * 2 - 1]
  const flat = (z: number) => Math.max(z, floor + 0.09 * (z - floor))
  for (let i = 0; i < count; i++) {
    const z = 1 - ((1 - floor) * (i + 0.4)) / count
    const turn = i * 2.399963 + rand() * 0.7
    const ring = Math.sqrt(1 - z * z)
    const out: Vec = [ring * Math.cos(turn), ring * Math.sin(turn), z]
    const radius = (0.29 + 0.1 * rand()) * (level ? 1.25 : 1)
    const reach = 0.93 + 0.07 * rand()
    const centre: Vec = [
      out[0] * (reach - radius),
      out[1] * (reach - radius),
      out[2] * Math.max(0.1, reach - radius * Math.min(tall, 1.5)),
    ]
    const right = unit(cross(out, [0.31, 0.17, 0.94]))
    const up = cross(right, out)
    for (let j = 0; j < sprays; j++) {
      // From the outermost point of the mass to a little behind its waist.
      const along = 1 - (1.22 * (j + 0.5)) / sprays
      const wide = Math.sqrt(1 - along * along)
      const spin = j * 2.399963 + turn
      const [a, b] = [wide * Math.cos(spin), wide * Math.sin(spin)]
      const d: Vec = [0, 0, 0]
      for (const k of [0, 1, 2] as const) d[k] = out[k] * along + right[k] * a + up[k] * b
      const far = radius * (0.84 + 0.24 * rand())
      const p: Vec = [
        centre[0] + d[0] * far,
        centre[1] + d[1] * far,
        flat(centre[2] + d[2] * far * Math.min(tall, 1.5)),
      ]
      const tilt = any()
      const face = unit([d[0] + 0.95 * tilt[0], d[1] + 0.95 * tilt[1], d[2] + 0.95 * tilt[2]])
      const side = unit(cross(face, any()))
      const rise = cross(side, face)
      const outer = unit([p[0], p[1], p[2] * tall])
      const n = unit([
        d[0] * 0.56 + outer[0] * 0.44,
        d[1] * 0.56 + outer[1] * 0.44,
        d[2] * 0.56 + outer[2] * 0.44 + 0.1,
      ])
      // Little sky reaches the underside and the creases between two masses.
      const high = Math.min(1, Math.max(0, (p[2] - floor) / (0.86 - floor)))
      const open = (0.42 + 0.58 * high) * (0.46 + 0.54 * Math.min(1, Math.max(0, 0.25 + along)))
      const half = size * (0.82 + 0.36 * rand())
      const base = points.length / 8
      for (const [s, t] of [
        [-1, -1],
        [1, -1],
        [-1, 1],
        [1, 1],
      ] as const) {
        const at = (k: 0 | 1 | 2) => (side[k] * s + rise[k] * t) * half
        points.push(p[0] + at(0), p[1] + at(1), p[2] + at(2) * Math.min(tall, 1.5), ...n, 2, open)
      }
      triangles.push(base, base + 1, base + 3, base, base + 3, base + 2)
    }
  }
  // The heart stops the sky from showing through the whole crown.
  const [rings, segments] = level ? [4, 8] : [7, 12]
  const base = points.length / 8
  for (let r = 0; r <= rings; r++) {
    const phi = (Math.PI * r) / rings
    for (let s = 0; s <= segments; s++) {
      const theta = (2 * Math.PI * s) / segments
      const n: Vec = [Math.sin(phi) * Math.cos(theta), Math.sin(phi) * Math.sin(theta), Math.cos(phi)]
      const k = 0.68 + 0.08 * Math.sin(3 * theta + 2.1 * phi) * Math.sin(phi)
      // Hollow underneath, where the boughs come in.
      const z = Math.max(n[2] * k, floor * (0.45 + 0.2 * Math.sin(2 * theta + 1)))
      points.push(n[0] * k, n[1] * k, z, ...n, 1, 0.24 + 0.16 * (n[2] + 1))
      if (r === rings || s === segments) continue
      const a = base + r * (segments + 1) + s
      const c = a + segments + 1
      triangles.push(a, c, a + 1, a + 1, c, c + 1)
    }
  }
}

/** Wood grows in curves: two more joints between every pair, on a line through all of them. */
function supple(bones: Joint[]) {
  const joints: Joint[] = []
  for (let i = 0; i < bones.length - 1; i++) {
    const [a, b, c, d] = [i - 1, i, i + 1, i + 2].map(
      (j) => bones[Math.min(Math.max(j, 0), bones.length - 1)] as Joint,
    )
    for (const t of [0, 1 / 3, 2 / 3]) {
      joints.push(
        ([0, 1, 2, 3] as const).map((k) => {
          const [p, q, r, s] = [a, b, c, d].map((bone) => (bone as Joint)[k]) as Joint
          return q + 0.5 * t * (r - p + t * (2 * p - 5 * q + 4 * r - s + t * (3 * (q - r) + s - p)))
        }) as Joint,
      )
    }
  }
  joints.push(bones.at(-1) as Joint)
  return joints
}

type Limb = (joints: Joint[], sides: number) => void

/** The stone pine sheds its lower branches: stubs on a long bole, then the forks of an umbrella. */
function pine(limb: Limb, rand: () => number, near: boolean) {
  const bole: Joint[] = [
    [0, 0, -0.04, 1.34],
    [0, 0, 0.02, 1.1],
    [0.09, 0, 0.1, 0.97],
    [-0.08, 0.03, 0.28, 0.9],
    [0.1, 0.12, 0.44, 0.78],
    [-0.12, 0, 0.53, 0.71],
    [0.18, 0.15, 0.62, 0.62],
    [-0.02, 0.26, 0.74, 0.43],
    [0.8, 0.1, 0.86, 0.17],
  ]
  limb(near ? bole : bole.filter((_, i) => i % 3 === 0 || i === 7), near ? 10 : 5)
  for (let k = 0; k < 14; k++) {
    const turn = k * 2.4
    const x = Math.cos(turn)
    const y = Math.sin(turn)
    if (k < 7) {
      const base = 0.18 + 0.047 * k
      const reach = 1.05 + rand() * 1.46
      if (!near) continue
      limb(
        [
          [0, 0, base, 0.23],
          [x, y, base + 0.012, 0.19],
          [x * reach, y * reach, base + 0.007 + 0.024 * rand(), 0.07],
        ],
        4,
      )
    } else {
      const base = 0.48 + 0.026 * (k - 7)
      const elbow: Joint = [x * 3.4, y * 3.4, base + 0.08, 0.26]
      if (!near) {
        limb([[0, 0, base, 0.42], elbow, [6.9 * x, 6.9 * y, 0.69, 0.21]], 3)
        continue
      }
      limb(
        [
          [0, 0, base, 0.42],
          [x * 1.8, y * 1.8, base + 0.064, 0.34],
          elbow,
          [6.9 * x, 6.9 * y, 0.69, 0.21],
          [10 * x, 10 * y, 0.78, 0.06],
        ],
        5,
      )
      limb([elbow, [x * 5 + y * 2, y * 5 - x * 2, 0.68, 0.15], [x * 7 + y * 4, y * 7 - x * 4, 0.79, 0.05]], 4)
    }
  }
}

/** A short, flared trunk and five boughs that leave it below the leaves. */
function oak(limb: Limb, rand: () => number, near: boolean) {
  const bole: Joint[] = [
    [0, 0, -0.035, 1.6],
    [0, 0, 0.018, 1.23],
    [0.1, 0, 0.07, 1.02],
    [-0.06, 0.02, 0.13, 0.89],
    [0.13, -0.06, 0.185, 0.95],
    [0.16, 0.05, 0.235, 0.74],
    [0.71, 0.26, 0.31, 0.48],
    [0.47, 0.33, 0.45, 0.4],
    [1.5, 0, 0.68, 0.1],
  ]
  limb(near ? bole : bole.filter((_, i) => i % 2 === 0), near ? 14 : 5)
  for (let i = 0; near && i < 7; i++) {
    const angle = i * 0.898 + 0.34
    const c = Math.cos(angle)
    const s = Math.sin(angle)
    limb(
      [
        [c * 0.7, s * 0.7, 0.066, 0.34],
        [c * 1.25, s * 1.25, 0.012, 0.33],
        [c * 2.6, s * 2.6, -0.021, 0.05],
      ],
      5,
    )
  }
  // Drawn before the twigs, which only the near mesh has.
  const boughs = Array.from({ length: 5 }, () => [rand(), rand()] as const)
  for (const [i, [turn, sway]] of boughs.entries()) {
    const angle = i * 1.257 + 0.37 * turn
    const c = Math.cos(angle)
    const s = Math.sin(angle)
    const start = 0.155 + 0.019 * i
    const joint = (r: number, x: number, z: number, w: number): Joint => [r * c + x * s, r * s - x * c, z, w]
    const bend = 0.4 + sway * 0.5
    const shoulder = joint(3.2, bend, start + 0.13, 0.34)
    const bough = [
      joint(0, 0, start, 0.58),
      joint(1.3, 0.23, start + 0.035, 0.52),
      joint(2.5, 0.22, start + 0.07, 0.37),
      shoulder,
      joint(5.1, 0.78, 0.425, 0.25),
      joint(6.7, 0.6, 0.51, 0.17),
      joint(9.5, -0.13, 0.62, 0.04),
    ]
    limb(near ? bough : bough.filter((_, j) => j % 3 !== 1), near ? 7 : 4)
    if (!near) continue
    for (const sign of [-1, 1]) {
      const fork = joint(5.4, sign * 2.23, 0.392 + 0.038 * rand(), 0.14)
      limb(
        [
          [shoulder[0], shoulder[1], shoulder[2], 0.23],
          joint(4.5, bend + sign * 1.2, 0.368, 0.21),
          fork,
          joint(7.5, sign * 3.5, 0.49, 0.09),
          joint(8.9, sign * 5.2, 0.58, 0.025),
        ],
        5,
      )
      limb(
        [
          fork,
          joint(7.9, sign * 1.8, 0.403 + 0.042 * rand(), 0.075),
          joint(10.4, sign * 2.7, 0.48 + 0.04 * rand(), 0.015),
        ],
        4,
      )
    }
  }
}
