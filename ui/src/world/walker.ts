import { cross, dot, type Grid, groundHeight, unit } from './math'
import type { Pose, Vec } from './types'

/** Enough for every part below. */
export const WALKER_VERTICES = 4096
/** Metres walked in a cycle of two steps: 1.2 m/s for 1.12 s, as the core walks. */
export const STRIDE = 1.344

// The body at rest stands on z = 0 and looks along y, with x to its right. Limbs go in
// pairs, first the left one.
const PELVIS = 0
const CHEST = 1
const PACK = 2
const HEAD = 3
const THIGH = 4
const SHIN = 6
const FOOT = 8
const TOES = 10
const ARM = 12
const FOREARM = 14
const POLE = 16

// Joints of the right side.
const HIP: Vec = [0.092, 0, 0.95]
const KNEE: Vec = [0.09, 0.008, 0.525]
const ANKLE: Vec = [0.082, 0, 0.1]
const SHOULDER: Vec = [0.184, -0.012, 1.415]
const ELBOW: Vec = [0.21, -0.02, 1.13]
const GRIP: Vec = [0.224, 0, 0.845]
const WAIST: Vec = [0, -0.01, 1.08]
const NECK: Vec = [0, 0, 1.5]
/** From the ankle to where the boot bends and to its heel, and from there to its toe. */
const BALL = 0.13
const HEEL = -0.07
const TOE = 0.08
/** How far the sole bends, and from the hand to the tip of the pole. */
const FLEX = 0.5
const SHAFT = 1.0

/** What a part is made of. The shader knows how much each one creases and shines. */
const CLOTH = 0
const SHELL = 1
const NYLON = 2
const SKIN = 3
const LEATHER = 4
const METAL = 5

const orange = 0xe56a1c
const ember = 0xb4501a
const slate = 0x50545a
const patch = 0x383c42
const petrol = 0x2f4146
const teal = 0x3d5355
const black = 0x1b1e21
const khaki = 0xa3906a
const sand = 0xc9b588
const skin = 0xc28a68
const lips = 0xa66e56
const hair = 0x3b2a20
const nubuck = 0x74553a
const rubber = 0x24211f
const foam = 0x6d7764
const steel = 0xa4abb0
const silver = 0xd3d7d2

/** Centre, half width, and depth to the front and to the back of a section. */
type Section = [x: number, y: number, z: number, w: number, front: number, back: number]
/** A point of a strap and half its width and thickness there. */
type Row = [x: number, y: number, z: number, width: number, thick: number]
/** A point of a surface along it and around it, and that far above it. */
type Surface = (along: number, around: number, raise?: number) => Vec
/** Two bones and how much of the second. */
type Rig = (p: Vec) => [number, number, number]

const add = (a: Vec, b: Vec, k = 1): Vec => [a[0] + b[0] * k, a[1] + b[1] * k, a[2] + b[2] * k]
/** `a` without what it has along `b`, with a length of one. */
const across = (a: Vec, b: Vec) => unit(add(a, b, -dot(a, b)))
const smooth = (a: number, b: number, v: number) => {
  const t = Math.min(1, Math.max(0, (v - a) / (b - a)))
  return t * t * (3 - 2 * t)
}

const rigid =
  (bone: number): Rig =>
  () => [bone, bone, 0]
const joint =
  (upper: number, lower: number, high: number, low: number): Rig =>
  ([, , z]) => [upper, lower, smooth(high, low, z)]

/** A smooth curve through rows of numbers, `t` from 0 to 1. */
function curve<R extends number[]>(rows: R[], t: number) {
  const at = Math.min(1, Math.max(0, t)) * (rows.length - 1)
  const i = Math.min(Math.floor(at), rows.length - 2)
  const f = at - i
  const [a, b, c, d] = [-1, 0, 1, 2].map((k) => rows[Math.min(rows.length - 1, Math.max(0, i + k))]) as [
    R,
    R,
    R,
    R,
  ]
  return b.map((p1, k) => {
    const [p0, p2, p3] = [a[k], c[k], d[k]] as Vec
    return p1 + 0.5 * f * (p2 - p0 + f * (2 * p0 - 5 * p1 + 4 * p2 - p3 + f * (3 * (p1 - p2) + p3 - p0)))
  }) as R
}

/** What goes round its sections: round itself, or squarer the lower `corner` is. The left side is a mirror. */
function tube(sections: Section[], corner = 1, side = 1): Surface {
  return (along, around, raise = 0) => {
    const [x, y, z, w, front, back] = curve(sections, along)
    const [c, s] = [Math.cos(2 * Math.PI * around), Math.sin(2 * Math.PI * around)]
    const reach = (v: number, r: number) => Math.sign(v) * Math.abs(v) ** corner * (Math.max(0, r) + raise)
    return [side * (x + reach(c, w)), y + reach(s, s > 0 ? front : back), z]
  }
}

/** Worn cloth: `depth` deep folds go round it aslant, `turns` of them from one end to the other. */
const worn =
  (surface: Surface, depth: number, turns: number): Surface =>
  (along, around, raise = 0) => {
    const v = 2 * Math.PI * around
    const wave = Math.sin(2 * Math.PI * turns * along + 1.9 * Math.sin(v + 0.6) + 0.8 * Math.sin(2 * v))
    return surface(along, around, raise + depth * wave * smooth(0, 0.15, Math.min(along, 1 - along)))
  }

/** A strap along a path, half as wide and thick as each point says, lying on a body that stands at `y`. */
function strap(points: Row[], y = -0.02): Surface {
  const at = (t: number) => curve(points, t).slice(0, 3) as Vec
  return (along, around) => {
    const [, , , width, thick] = curve(points, along)
    const p = at(along)
    const run = unit(add(at(along + 0.02), at(along - 0.02), -1))
    const out = across([p[0], p[1] - y, Math.max(0, p[2] - 1.36) * 2.5], run)
    const turn = 2 * Math.PI * around
    return add(add(p, cross(run, out), width * Math.cos(turn)), out, thick * Math.sin(turn))
  }
}

interface Cut {
  rows: number
  cols: number
  /** Only from here to there along and around it, and that much above it. */
  along?: [number, number]
  around?: [number, number]
  raise?: number
}
type Tint = number | ((p: Vec, along: number) => number)
interface Vertex {
  p: Vec
  n: Vec
  tint: number
  stuff: number
  index: number
}

/** The hiker at rest, made once. */
function hiker() {
  // Vertices that move alike go together, so that the bones are read once for all of them.
  const mixes = new Map<string, { a: number; b: number; k: number; part: number; skin: Vertex[] }>()
  const faces: [Vertex, Vertex, Vertex][] = []

  const sew = (surface: Surface, cut: Cut, tint: Tint, stuff: number, rig: Rig) => {
    const { rows, cols, along = [0, 1], around, raise = 0 } = cut
    const [from, to] = around ?? [0, 1]
    const u = (j: number) => along[0] + ((along[1] - along[0]) * j) / rows
    const v = (i: number) => from + ((to - from) * i) / cols
    // Whichever way it was cut, its good side looks out.
    const [mu, mv] = [u(rows / 2), v(cols / 2)]
    const middle = surface(mu, mv)
    const face = cross(add(surface(mu, mv + 0.01), middle, -1), add(surface(mu + 0.01, mv), middle, -1))
    const good = dot(face, add(middle, surface(mu, mv + 0.5), -1)) > 0
    let before: Vertex[] = []
    for (let j = 0; j <= rows; j++) {
      const row = Array.from({ length: around ? cols + 1 : cols }, (_, i) => {
        // The edge of what is sewn on goes down to the cloth, a hair above it.
        const edge = around && (i === 0 || i === cols || j === 0 || j === rows)
        const p = surface(u(j), v(i), edge ? 0.0015 : raise)
        const vertex: Vertex = {
          p,
          n: [0, 0, 0],
          tint: typeof tint === 'number' ? tint : tint(p, u(j)),
          stuff,
          index: 0,
        }
        const [a, b, share] = rig(p)
        const k = Math.round(share * 24) / 24
        const key = `${a} ${b} ${k}`
        const mix = mixes.get(key) ?? { a, b, k, part: group(k > 0.5 ? b : a), skin: [] }
        mix.skin.push(vertex)
        mixes.set(key, mix)
        return vertex
      })
      before.forEach((p, i) => {
        if (around && i === cols) return
        const next = (i + 1) % row.length
        const [q, r, s] = [before[next], row[next], row[i]] as [Vertex, Vertex, Vertex]
        faces.push(good ? [p, q, r] : [p, r, q], good ? [p, r, s] : [p, s, r])
      })
      before = row
    }
  }

  const spine: Rig = (p) =>
    p[2] > 0.95
      ? [PELVIS, CHEST, smooth(0.97, 1.14, p[2])]
      : // The hem swings with the thighs.
        [
          PELVIS,
          THIGH + (p[0] > 0 ? 1 : 0),
          0.92 * smooth(0.98, 0.86, p[2]) * smooth(0, 0.07, Math.abs(p[0])),
        ]
  const coat = tube(
    [
      [0, 0.004, 0.842, 0.178, 0.12, 0.13],
      [0, 0.004, 0.855, 0.198, 0.138, 0.147],
      [0, 0.002, 0.93, 0.188, 0.13, 0.137],
      [0, -0.004, 1.0, 0.168, 0.111, 0.114],
      [0, -0.006, 1.08, 0.171, 0.122, 0.113],
      [0, -0.004, 1.18, 0.182, 0.131, 0.115],
      [0, 0, 1.28, 0.192, 0.132, 0.118],
      [0, 0, 1.37, 0.19, 0.118, 0.116],
      [0, -0.004, 1.43, 0.16, 0.092, 0.1],
      [0, -0.006, 1.47, 0.11, 0.072, 0.082],
      [0, 0, 1.5, 0.082, 0.068, 0.076],
      [0, 0.006, 1.54, 0.077, 0.074, 0.074],
      [0, 0.006, 1.545, 0.066, 0.062, 0.062],
    ],
    0.88,
  )
  const jacket = worn(coat, 0.0035, 3.5)
  sew(jacket, { rows: 18, cols: 20 }, orange, SHELL, spine)
  sew(
    jacket,
    { rows: 15, cols: 2, along: [2 / 18, 17 / 18], around: [0.243, 0.257], raise: 0.004 },
    ember,
    NYLON,
    spine,
  )
  for (const x of [0.165, 0.335]) {
    sew(
      jacket,
      { rows: 3, cols: 2, along: [6 / 18, 9 / 18], around: [x - 0.006, x + 0.006], raise: 0.004 },
      ember,
      NYLON,
      spine,
    )
  }
  // Hip belt and its buckle.
  sew(jacket, { rows: 2, cols: 16, along: [0.22, 0.29], raise: 0.012 }, black, NYLON, spine)
  sew(
    jacket,
    { rows: 2, cols: 2, along: [0.21, 0.3], around: [0.22, 0.28], raise: 0.024 },
    rubber,
    NYLON,
    spine,
  )

  for (const i of [0, 1]) {
    const side = i ? 1 : -1
    const slacks = tube(
      [
        [0.086, 0, 0.965, 0.082, 0.08, 0.088],
        [0.088, 0, 0.88, 0.094, 0.09, 0.106],
        [0.09, 0.002, 0.78, 0.093, 0.095, 0.102],
        [0.09, 0.006, 0.66, 0.081, 0.086, 0.084],
        [0.09, 0.01, 0.56, 0.071, 0.077, 0.069],
        [0.09, 0.01, 0.5, 0.067, 0.073, 0.066],
        [0.088, 0.002, 0.4, 0.065, 0.062, 0.073],
        [0.086, -0.002, 0.29, 0.063, 0.057, 0.073],
        [0.084, 0, 0.19, 0.058, 0.057, 0.065],
        [0.083, 0.002, 0.125, 0.064, 0.07, 0.076],
        [0.083, 0.002, 0.118, 0.054, 0.058, 0.064],
      ],
      1,
      side,
    )
    const leg = worn(slacks, 0.0032, 4.5)
    const hips: Rig = (p) =>
      p[2] > 0.72
        ? [PELVIS, THIGH + i, smooth(0.99, 0.86, p[2])]
        : [THIGH + i, SHIN + i, smooth(0.585, 0.465, p[2])]
    sew(leg, { rows: 15, cols: 12 }, slate, CLOTH, hips)
    // Reinforced knee and a pocket on the thigh.
    sew(
      leg,
      { rows: 4, cols: 4, along: [5 / 15, 9 / 15], around: [1 / 12, 5 / 12], raise: 0.004 },
      patch,
      NYLON,
      hips,
    )
    sew(
      leg,
      { rows: 2, cols: 2, along: [3 / 15, 5 / 15], around: [-1 / 12, 1 / 12], raise: 0.01 },
      slate,
      CLOTH,
      hips,
    )

    const x = ANKLE[0]
    // The shaft of the boot goes with the shin.
    const foot: Rig = ([, y, z]) =>
      z > 0.1 ? [FOOT + i, SHIN + i, 0.9 * smooth(0.1, 0.17, z)] : [FOOT + i, TOES + i, smooth(0.1, 0.16, y)]
    const sole: Section[] = [
      [x, 0.06, 0.002, 0, 0, 0],
      [x, 0, 0, 0.04, 0.18, 0.07],
      [x, 0, 0.006, 0.05, 0.206, 0.086],
      [x, 0, 0.036, 0.052, 0.21, 0.088],
    ]
    sew(tube(sole, 0.86, side), { rows: 3, cols: 12 }, rubber, LEATHER, foot)
    const upper = tube(
      [
        [x, 0, 0.034, 0.05, 0.206, 0.085],
        [x, 0, 0.06, 0.049, 0.196, 0.083],
        [x, 0, 0.084, 0.045, 0.15, 0.079],
        [x, 0, 0.11, 0.042, 0.092, 0.069],
        [x, 0, 0.14, 0.041, 0.06, 0.058],
        [x, 0, 0.18, 0.04, 0.048, 0.05],
      ],
      0.9,
      side,
    )
    sew(upper, { rows: 7, cols: 12 }, ([, y, z]) => (y > 0.15 && z < 0.07 ? rubber : nubuck), LEATHER, foot)
    for (const u of [0.42, 0.54, 0.66]) {
      sew(
        upper,
        { rows: 2, cols: 2, along: [u, u + 0.05], around: [0.14, 0.36], raise: 0.006 },
        sand,
        CLOTH,
        foot,
      )
    }

    const arms = tube(
      [
        [0.148, -0.012, 1.452, 0.006, 0.006, 0.006],
        [0.16, -0.012, 1.446, 0.034, 0.042, 0.042],
        [0.175, -0.012, 1.42, 0.053, 0.059, 0.061],
        [0.186, -0.013, 1.37, 0.06, 0.062, 0.065],
        [0.195, -0.015, 1.28, 0.057, 0.058, 0.062],
        [0.204, -0.019, 1.19, 0.053, 0.053, 0.058],
        [0.21, -0.02, 1.13, 0.052, 0.05, 0.057],
        [0.214, -0.016, 1.05, 0.049, 0.048, 0.052],
        [0.22, -0.006, 0.96, 0.043, 0.043, 0.043],
        [0.223, 0, 0.9, 0.039, 0.039, 0.039],
        [0.223, 0, 0.894, 0.03, 0.03, 0.03],
      ],
      1,
      side,
    )
    const sleeve = worn(arms, 0.0038, 4.5)
    const arm: Rig = (p) =>
      p[2] > 1.3
        ? [CHEST, ARM + i, smooth(1.485, 1.41, p[2])]
        : [ARM + i, FOREARM + i, smooth(1.185, 1.075, p[2])]
    sew(sleeve, { rows: 14, cols: 11 }, orange, SHELL, arm)
    sew(sleeve, { rows: 2, cols: 11, along: [0.84, 0.985], raise: 0.004 }, ember, NYLON, arm)
    // Wrist and a fist round the grip, in a glove without fingers.
    const [gx, gy, gz] = GRIP
    const wrist: Section[] = [
      [gx, gy, gz + 0.06, 0.028, 0.022, 0.022],
      [gx, gy, gz + 0.01, 0.026, 0.021, 0.021],
    ]
    sew(tube(wrist, 1, side), { rows: 1, cols: 7 }, skin, SKIN, rigid(FOREARM + i))
    const fist: Section[] = [
      [gx, gy, gz + 0.05, 0.012, 0.014, 0.014],
      [gx, gy, gz + 0.043, 0.027, 0.034, 0.03],
      [gx, gy, gz + 0.015, 0.036, 0.042, 0.036],
      [gx, gy, gz - 0.02, 0.034, 0.04, 0.034],
      [gx, gy, gz - 0.045, 0.02, 0.024, 0.02],
    ]
    const held = rigid(POLE + i)
    sew(tube(fist, 0.8, side), { rows: 5, cols: 9 }, ([, y]) => (y > 0.015 ? skin : black), SKIN, held)
    const pole = (rows: [number, number][]) =>
      tube(
        rows.map(([z, r]): Section => [gx, gy, gz + z, r, r, r]),
        1,
        side,
      )
    const grip = pole([
      [0.092, 0.004],
      [0.086, 0.018],
      [0.04, 0.014],
      [-0.11, 0.015],
      [-0.12, 0.006],
    ])
    sew(grip, { rows: 4, cols: 6 }, rubber, LEATHER, held)
    const shaft = pole([
      [-0.11, 0.0095],
      [-SHAFT, 0.0065],
    ])
    sew(shaft, { rows: 1, cols: 5, along: [0, 0.4] }, ember, METAL, held)
    sew(shaft, { rows: 1, cols: 5, along: [0.4, 1] }, steel, METAL, held)
    const basket = pole([
      [0.075 - SHAFT, 0.006],
      [0.068 - SHAFT, 0.032],
      [0.06 - SHAFT, 0.006],
    ])
    sew(basket, { rows: 2, cols: 7 }, rubber, LEATHER, held)
    // The strap of the pack goes over the shoulder and back under the arm.
    const harness: Row[] = [
      [side * 0.07, -0.125, 1.44, 0.026, 0.008],
      [side * 0.084, -0.075, 1.492, 0.03, 0.01],
      [side * 0.096, 0, 1.49, 0.031, 0.011],
      [side * 0.106, 0.085, 1.42, 0.031, 0.011],
      [side * 0.11, 0.122, 1.32, 0.029, 0.01],
      [side * 0.123, 0.12, 1.22, 0.022, 0.009],
      [side * 0.163, 0.085, 1.13, 0.012, 0.004],
      [side * 0.182, -0.02, 1.08, 0.01, 0.003],
      [side * 0.13, -0.13, 1.05, 0.01, 0.003],
    ]
    sew(strap(harness), { rows: 13, cols: 5 }, black, NYLON, rigid(CHEST))
  }
  const sternum: Row[] = [
    [-0.11, 0.129, 1.315, 0.01, 0.007],
    [0, 0.139, 1.31, 0.01, 0.007],
    [0.11, 0.129, 1.315, 0.01, 0.007],
  ]
  sew(strap(sternum), { rows: 3, cols: 4 }, black, NYLON, rigid(CHEST))
  // The hood, folded behind the collar.
  const hood: Row[] = [
    [-0.066, 0.058, 1.488, 0, 0],
    [-0.09, 0.008, 1.5, 0.026, 0.013],
    [-0.066, -0.072, 1.503, 0.038, 0.025],
    [0, -0.104, 1.5, 0.044, 0.032],
    [0.066, -0.072, 1.503, 0.038, 0.025],
    [0.09, 0.008, 1.5, 0.026, 0.013],
    [0.066, 0.058, 1.488, 0, 0],
  ]
  sew(strap(hood), { rows: 12, cols: 7 }, ember, SHELL, rigid(CHEST))

  // Head and neck, with ears, hair and dark glasses.
  const neck: Section[] = [
    [0, 0, 1.47, 0.056, 0.05, 0.06],
    [0, 0.008, 1.57, 0.054, 0.05, 0.06],
  ]
  sew(tube(neck), { rows: 2, cols: 10 }, skin, SKIN, joint(CHEST, HEAD, 1.47, 1.55))
  const skull = tube([
    [0, 0.022, 1.512, 0.02, 0.04, 0.02],
    [0, 0.02, 1.522, 0.042, 0.073, 0.045],
    [0, 0.018, 1.55, 0.058, 0.081, 0.072],
    [0, 0.014, 1.585, 0.068, 0.082, 0.088],
    [0, 0.01, 1.625, 0.074, 0.082, 0.096],
    [0, 0.008, 1.67, 0.075, 0.084, 0.098],
    [0, 0.008, 1.71, 0.066, 0.074, 0.086],
  ])
  const face: Surface = (u, v, raise) => {
    const [x, y, z] = skull(u, v, raise)
    const nose = smooth(1.555, 1.58, z) * smooth(1.64, 1.585, z) * smooth(0.052, 0, Math.abs(v - 0.25))
    return [x, y + 0.026 * nose, z]
  }
  sew(face, { rows: 11, cols: 20 }, skin, SKIN, rigid(HEAD))
  sew(face, { rows: 1, cols: 4, along: [0.34, 0.375], around: [0.205, 0.295] }, lips, SKIN, rigid(HEAD))
  sew(
    skull,
    { rows: 5, cols: 10, along: [0.33, 0.9], around: [0.49, 1.01], raise: 0.012 },
    hair,
    LEATHER,
    rigid(HEAD),
  )
  sew(
    skull,
    { rows: 2, cols: 10, along: [0.6, 0.74], around: [0.02, 0.48], raise: 0.012 },
    rubber,
    METAL,
    rigid(HEAD),
  )
  for (const side of [-1, 1]) {
    const ear: Section[] = [
      [0.072, 0.004, 1.58, 0.003, 0.005, 0.005],
      [0.077, 0, 1.594, 0.009, 0.011, 0.01],
      [0.08, -0.004, 1.617, 0.009, 0.014, 0.013],
      [0.076, -0.005, 1.632, 0.004, 0.007, 0.007],
    ]
    sew(tube(ear, 1, side), { rows: 3, cols: 6 }, skin, SKIN, rigid(HEAD))
  }
  // A soft brim, lower ahead and behind than at the sides.
  const hat = tube([
    [0, 0.006, 1.668, 0.078, 0.088, 0.1],
    [0, 0.004, 1.652, 0.148, 0.162, 0.166],
    [0, 0.004, 1.656, 0.153, 0.167, 0.171],
    [0, 0.005, 1.671, 0.118, 0.13, 0.136],
    [0, 0.006, 1.68, 0.088, 0.099, 0.111],
    [0, 0.006, 1.705, 0.084, 0.095, 0.106],
    [0, 0.005, 1.74, 0.077, 0.087, 0.097],
    [0, 0.004, 1.765, 0.052, 0.06, 0.068],
    [0, 0.003, 1.773, 0.006, 0.006, 0.006],
  ])
  const brim: Surface = (u, v, raise) => {
    const [x, y, z] = hat(u, v, raise)
    const out = smooth(0.09, 0.17, Math.hypot(x, y))
    return [x, y, z + out * (0.012 * Math.cos(4 * Math.PI * v) + 0.004 * Math.sin(10 * Math.PI * v) - 0.004)]
  }
  sew(brim, { rows: 14, cols: 18 }, khaki, NYLON, rigid(HEAD))
  sew(hat, { rows: 1, cols: 18, along: [0.52, 0.62], raise: 0.004 }, orange, CLOTH, rigid(HEAD))

  // A day pack: lid, stretch pocket, a cord across it, a bottle at one side and the mat below.
  const load = rigid(PACK)
  const pack = tube(
    [
      [0, -0.195, 1.035, 0.09, 0.05, 0.05],
      [0, -0.195, 1.045, 0.118, 0.076, 0.07],
      [0, -0.195, 1.12, 0.13, 0.084, 0.086],
      [0, -0.195, 1.24, 0.135, 0.084, 0.092],
      [0, -0.19, 1.36, 0.13, 0.08, 0.084],
      [0, -0.18, 1.45, 0.112, 0.07, 0.07],
    ],
    0.62,
  )
  sew(pack, { rows: 8, cols: 16 }, petrol, NYLON, load)
  sew(pack, { rows: 5, cols: 6, along: [0.22, 0.62], around: [0.61, 0.89], raise: 0.024 }, teal, NYLON, load)
  sew(pack, { rows: 2, cols: 6, along: [0.6, 0.64], around: [0.61, 0.89], raise: 0.016 }, silver, NYLON, load)
  const lid: Section[] = [
    [0, -0.18, 1.425, 0.1, 0.06, 0.07],
    [0, -0.18, 1.43, 0.126, 0.08, 0.094],
    [0, -0.18, 1.462, 0.129, 0.08, 0.096],
    [0, -0.176, 1.496, 0.11, 0.066, 0.078],
    [0, -0.172, 1.51, 0.05, 0.03, 0.034],
  ]
  sew(tube(lid, 0.66), { rows: 7, cols: 14 }, teal, NYLON, load)
  sew(tube(lid, 0.66), { rows: 1, cols: 14, along: [0.27, 0.32], raise: 0.004 }, black, NYLON, load)
  const loop: Row[] = [
    [-0.034, -0.176, 1.5, 0.009, 0.004],
    [0, -0.176, 1.54, 0.009, 0.004],
    [0.034, -0.176, 1.5, 0.009, 0.004],
  ]
  sew(strap(loop, -0.2), { rows: 5, cols: 4 }, black, NYLON, load)
  for (const at of [0, 0.5]) {
    for (const u of [0.46, 0.72]) {
      sew(
        pack,
        { rows: 2, cols: 4, along: [u, u + 0.03], around: [at - 0.09, at + 0.09], raise: 0.006 },
        black,
        NYLON,
        load,
      )
    }
  }
  for (const k of [0, 1, 2, 3, 4, 5]) {
    const v = (k % 3) % 2 === (k < 3 ? 0 : 1) ? 0.67 : 0.83
    const end = (step: number, v: number): Row => [
      ...pack(0.68 + 0.055 * ((k % 3) + step), v, 0.01),
      0.0035,
      0.0035,
    ]
    sew(strap([end(0, v), end(1, 1.5 - v)], -0.19), { rows: 1, cols: 3 }, orange, CLOTH, load)
  }
  const bottle = (rows: [number, number][]) =>
    tube(rows.map(([z, r]): Section => [0.155, -0.195, z, r, r, r]))
  const flask = bottle([
    [1.06, 0.034],
    [1.24, 0.034],
    [1.262, 0.018],
    [1.29, 0.018],
    [1.291, 0.004],
  ])
  sew(flask, { rows: 5, cols: 8 }, (_, u) => (u > 0.45 ? rubber : steel), METAL, load)
  for (const side of [-1, 1]) {
    const mesh: Section[] = [
      [0.14, -0.195, 1.05, 0.03, 0.04, 0.04],
      [0.146, -0.195, 1.06, 0.048, 0.052, 0.052],
      [0.148, -0.195, 1.165, 0.05, 0.054, 0.054],
      [0.146, -0.195, 1.168, 0.03, 0.03, 0.03],
    ]
    sew(tube(mesh, 0.8, side), { rows: 3, cols: 9 }, black, NYLON, load)
  }
  const rolled = tube([
    [0, 0, -0.178, 0.008, 0.008, 0.008],
    [0, 0, -0.18, 0.047, 0.047, 0.047],
    [0, 0, -0.172, 0.054, 0.054, 0.054],
    [0, 0, 0.172, 0.054, 0.054, 0.054],
    [0, 0, 0.18, 0.047, 0.047, 0.047],
    [0, 0, 0.178, 0.008, 0.008, 0.008],
  ])
  const mat: Surface = (u, v, raise) => {
    const [y, z, x] = rolled(u, v, raise)
    return [x, y - 0.2, z + 0.985]
  }
  sew(mat, { rows: 5, cols: 11 }, foam, NYLON, load)
  for (const u of [0.43, 0.55]) {
    sew(mat, { rows: 1, cols: 11, along: [u, u + 0.018], raise: 0.004 }, black, NYLON, load)
  }

  // Normals of the body at rest, each face by its size.
  for (const face of faces) {
    const [a, b, c] = face
    const n = cross(add(b.p, a.p, -1), add(c.p, a.p, -1))
    for (const vertex of face) vertex.n = add(vertex.n, n)
  }
  const place: number[] = []
  const facing: number[] = []
  const looks: number[] = []
  const digits = (base: number, ...values: number[]) =>
    values.reduceRight((sum, v) => sum * base + Math.round(v), 0)
  const moves = [...mixes.values()].map(({ a, b, k, part, skin }) => {
    for (const vertex of skin) {
      const { p, tint, stuff } = vertex
      const n = unit(vertex.n)
      const [red, green, blue] = [16, 8, 0].map((shift) => (((tint >> shift) & 255) / 255) * 63) as Vec
      vertex.index = place.length / 3
      place.push(...p)
      facing.push(...n)
      looks.push(0, 0, 0, digits(64, red, green, blue, 63 * open(p, n, part)), 0)
      // At rest the poles go through the ground.
      looks.push(digits(128, (p[0] + 0.5) * 127, (p[1] + 0.5) * 127, Math.max(0, p[2]) * 63.5, stuff))
    }
    return { a, b, k, part, end: place.length / 3 }
  })
  return {
    vertices: new Float32Array(looks),
    indices: new Uint16Array(faces.flat().map((vertex) => vertex.index)),
    place: new Float32Array(place),
    facing: new Float32Array(facing),
    moves,
  }
}

/** The body, the pack, the head and each limb: none of them shades itself, its own curve does. */
const group = (bone: number) => (bone < 2 ? 0 : bone < 4 ? bone - 1 : (bone < ARM ? 3 : 5) + (bone % 2))
const PARTS = 7
/** What each one is to the light: balls hung from its bones, with their radius. */
const BALLS: [bone: number, x: number, y: number, z: number, r: number][] = [
  [PELVIS, 0, 0, 0.93, 0.15],
  [CHEST, 0, 0, 1.12, 0.145],
  [CHEST, -0.07, 0, 1.3, 0.125],
  [CHEST, 0.07, 0, 1.3, 0.125],
  [PACK, 0, -0.195, 1.13, 0.125],
  [PACK, 0, -0.19, 1.28, 0.13],
  [PACK, 0, -0.18, 1.41, 0.115],
  [PACK, -0.1, -0.2, 0.985, 0.06],
  [PACK, 0.1, -0.2, 0.985, 0.06],
  [HEAD, 0, 0.01, 1.6, 0.09],
  ...[0, 1].flatMap((i): [number, number, number, number, number][] => {
    const side = i ? 1 : -1
    return [
      [THIGH + i, side * 0.09, 0, 0.8, 0.092],
      [THIGH + i, side * 0.09, 0.005, 0.65, 0.082],
      [SHIN + i, side * 0.089, 0, 0.45, 0.068],
      [SHIN + i, side * 0.086, -0.005, 0.27, 0.063],
      [FOOT + i, side * 0.082, 0.05, 0.06, 0.05],
      [ARM + i, side * 0.186, -0.012, 1.36, 0.062],
      [ARM + i, side * 0.2, -0.018, 1.22, 0.056],
      [FOREARM + i, side * 0.214, -0.014, 1.06, 0.05],
      [FOREARM + i, side * 0.222, -0.002, 0.92, 0.043],
    ]
  }),
]
/** Middle and radius of the brim of the hat. */
const BRIM: Vec = [0, 0.002, 1.655]
const BRIM_M = 0.16

/** How much of the sky the rest of the body leaves to a point of it, at rest. */
function open(p: Vec, n: Vec, own: number) {
  let left = own === 2 && p[2] < 1.65 ? 1 - 0.45 * smooth(1.5, 1.64, p[2]) : 1
  for (const [bone, x, y, z, r] of BALLS) {
    if (group(bone) === own) continue
    const to = add([x, y, z], p, -1)
    const d = Math.max(Math.hypot(...to), r)
    left *= 1 - 0.85 * (r / d) ** 2 * Math.max(0, dot(n, to) / d + 0.15)
  }
  return Math.max(0.1, left)
}

/** Where the axes of the body at rest go with a bone, and its origin. */
type Frame = [x: Vec, y: Vec, z: Vec, origin: Vec]
const carry = ([x, y, z, origin]: Frame, p: Vec) => add(add(add(origin, x, p[0]), y, p[1]), z, p[2])

let model: ReturnType<typeof hiker> | undefined

/**
 * An articulated hiker, built where the core says it walks: six numbers a vertex.
 * Its position and three that the shader takes apart: tint and open sky, normal
 * and sun, place on the body and what it is made of. The next call reuses both arrays.
 */
export function walkerMesh([e, n, heading, steps]: NonNullable<Pose['walker']>, grid: Grid, sun: Vec) {
  model ??= hiker()
  const { vertices, indices, place, facing, moves } = model
  const s = Math.sin(heading)
  const c = Math.cos(heading)
  // From the axes of the body to east, north and up.
  const turn = ([x, y, z]: Vec): Vec => [x * c + y * s, y * c - x * s, z]
  const foot: Vec = [e, n, groundHeight(grid, e, n)]
  const ground = (x: number, y: number) => {
    const at = add(foot, turn([x, y, 0]))
    return groundHeight(grid, at[0], at[1]) - foot[2]
  }
  const bones = pose(steps, ground).map(
    ([x, y, z, origin]): Frame => [turn(x), turn(y), turn(z), add(foot, turn(origin))],
  )
  const shades = shadows(bones, sun)
  const [hx, hy, hz] = carry(bones[HEAD] as Frame, BRIM)
  const [sx, sy, sz] = sun

  let i = 0
  for (const { a, b, k, part, end } of moves) {
    const other = bones[b] as Frame
    const [[xe, xn, xu], [ye, yn, yu], [ze, zn, zu], [oe, on, ou]] = (bones[a] as Frame).map((v, j) =>
      add(v, add(other[j] as Vec, v, -1), k),
    ) as Frame
    const others = shades[part] as number[]
    // Plain numbers from here on: this runs for every vertex of every picture.
    for (; i < end; i++) {
      const p = i * 3
      const x = place[p] as number
      const y = place[p + 1] as number
      const z = place[p + 2] as number
      const px = xe * x + ye * y + ze * z + oe
      const py = xn * x + yn * y + zn * z + on
      const pz = xu * x + yu * y + zu * z + ou
      const fx = facing[p] as number
      const fy = facing[p + 1] as number
      const fz = facing[p + 2] as number
      const nx = xe * fx + ye * fy + ze * fz
      const ny = xn * fx + yn * fy + zn * fz
      const nz = xu * fx + yu * fy + zu * fz
      // How much of the sun gets past the other parts of the body.
      let light = 1
      if (nx * sx + ny * sy + nz * sz > -0.1) {
        const rise = (hz - pz) / sz
        if (rise > 0.012) {
          const dx = px + rise * sx - hx
          const dy = py + rise * sy - hy
          light = Math.min(1, Math.max(0, (dx * dx + dy * dy) / (BRIM_M * BRIM_M) - 0.85) / 0.3)
        }
        for (let j = 0; j < others.length && light > 0; j += 4) {
          const dx = (others[j] as number) - px
          const dy = (others[j + 1] as number) - py
          const dz = (others[j + 2] as number) - pz
          const along = dx * sx + dy * sy + dz * sz
          if (along <= 0) continue
          const past = (dx * dx + dy * dy + dz * dz - along * along) / (others[j + 3] as number)
          if (past < 1.25) light *= Math.max(0, past - 0.65) / 0.6
        }
      }
      // The normal, opened out as an octahedron.
      const sum = Math.abs(nx) + Math.abs(ny) + Math.abs(nz) || 1
      let ox = nx / sum
      let oy = ny / sum
      if (nz < 0) {
        const fold = (1 - Math.abs(oy)) * (ox < 0 ? -1 : 1)
        oy = (1 - Math.abs(ox)) * (oy < 0 ? -1 : 1)
        ox = fold
      }
      vertices[i * 6] = px
      vertices[i * 6 + 1] = py
      vertices[i * 6 + 2] = pz
      vertices[i * 6 + 4] =
        Math.round((ox + 1) * 255.5) + 512 * Math.round((oy + 1) * 255.5) + 262144 * Math.round(63 * light)
    }
  }
  return { vertices, indices }
}

/** For each part, the balls of the others that can come between it and the sun: four numbers each. */
function shadows(bones: Frame[], sun: Vec) {
  const shades: number[][] = Array.from({ length: PARTS }, () => [])
  const balls = BALLS.map(([bone, x, y, z, r]) => ({
    at: carry(bones[bone] as Frame, [x, y, z]),
    r,
    part: group(bone),
  }))
  for (const ball of balls) {
    const shaded = new Set([ball.part])
    for (const { at, r, part } of balls) {
      if (shaded.has(part)) continue
      const to = add(ball.at, at, -1)
      const along = dot(to, sun)
      // A part reaches almost twice as far as its balls.
      if (along < -1.8 * r || dot(to, to) - along * along > (1.12 * ball.r + 1.8 * r) ** 2) continue
      shaded.add(part)
      shades[part]?.push(...ball.at, ball.r ** 2)
    }
  }
  return shades
}

/** From `a` to `b` while `u` goes from 0 to 1, leaving and arriving at those speeds. */
const swing = (u: number, a: number, b: number, leave: number, arrive: number) =>
  a + u * (leave + u * (3 * (b - a) - 2 * leave - arrive + u * (2 * (a - b) + leave + arrive)))

/** Where the joint between two bones goes, bending towards `hint`. */
function bend(from: Vec, to: Vec, a: number, b: number, hint: Vec): Vec {
  const line = add(to, from, -1)
  const length = Math.min(Math.hypot(...line), a + b - 1e-3)
  const run = unit(line)
  const along = (a * a - b * b + length * length) / (2 * length)
  return add(add(from, run, along), across(hint, run), Math.sqrt(Math.max(0, a * a - along * along)))
}

/** Turned to the left, then leaning ahead and to the right: where the axes go. */
function turned(yaw: number, lean: number, roll: number): [Vec, Vec, Vec] {
  const ahead: Vec = [-Math.sin(yaw) * Math.cos(lean), Math.cos(yaw) * Math.cos(lean), -Math.sin(lean)]
  const right = across(
    [Math.cos(yaw) * Math.cos(roll), Math.sin(yaw) * Math.cos(roll), -Math.sin(roll)],
    ahead,
  )
  return [right, ahead, cross(right, ahead)]
}

/** Axes and origin of every bone in the axes of the body, whose origin is the ground under it. */
function pose(steps: number, ground: (x: number, y: number) => number) {
  const bones: Frame[] = []
  // At a whole number of steps one leg goes past the other, and the core stops there: on both feet.
  const go = steps % 1 ? 1 : 0
  const phase = (steps + 0.25) % 1
  const turn = 2 * Math.PI * phase
  /** The axes at rest go to these and the point `rest`, to `at`. */
  const set = (bone: number, [x, y, z]: [Vec, Vec, Vec], [rx, ry, rz]: Vec, at: Vec) => {
    bones[bone] = [x, y, z, carry([x, y, z, at], [-rx, -ry, -rz])]
  }
  const through = (bone: number, p: Vec) => carry(bones[bone] as Frame, p)
  /** A bone between two points at rest goes between two others, hinged on `axis`. */
  const limb = (bone: number, a: Vec, b: Vec, from: Vec, to: Vec, axis: Vec) => {
    const z = unit(add(from, to, -1))
    const x = across(axis, z)
    const y = cross(z, x)
    const rest = unit(add(a, b, -1))
    const right = across([1, 0, 0], rest)
    const ahead = cross(rest, right)
    const axisAt = (k: 0 | 1 | 2) => carry([x, y, z, [0, 0, 0]], [right[k], ahead[k], rest[k]])
    set(bone, [axisAt(0), axisAt(1), axisAt(2)], a, from)
  }

  // Feet first. Each one stays where it lands while the body goes over it, first flat
  // and then on its toes; the hips go where both can reach the ground.
  const feet = [-1, 1].map((side) => {
    const t = (phase + (side > 0 ? 0.5 : 0)) % 1
    const [lift, land] = [0.58, 0.94]
    const x = side * 0.078
    let y = go ? 0.3 - STRIDE * (t > land ? t - 1 : t) : 0.03 - side * 0.05
    let clear = 0
    if (go && t > lift && t <= land) {
      const u = (t - lift) / (land - lift)
      y = swing(u, 0.3 - STRIDE * lift, 0.3 + STRIDE * (1 - land), -0.12, -0.3)
      clear = 0.05 * Math.sin(Math.PI * u)
    }
    const push = 0.98 * smooth(0.26, 0.64, t) ** 1.7 * (1 - smooth(0.64, 0.84, t))
    const pitch = go * (push - 0.33 * smooth(0.74, 0.92, t) * (1 - smooth(0.94, 1, t)))
    const rise = Math.atan((ground(x, y + BALL) - ground(x, y + HEEL)) / (BALL - HEEL))
    const pivot = pitch > 0 ? BALL : HEEL
    const [c, s] = [Math.cos(pitch - rise), Math.sin(pitch - rise)]
    // Once the sole bends no more, the boot goes over its toe.
    const over = Math.max(0, pitch - FLEX)
    const z = ground(x, y + pivot) + clear - 0.006 + TOE * Math.sin(over)
    y += TOE * (1 - Math.cos(over))
    const ankle: Vec = [x, y + pivot - pivot * c + ANKLE[2] * s, z + pivot * s + ANKLE[2] * c]
    return { side, ankle, pitch, rise }
  })
  const [thigh, shin] = [HIP[2] - KNEE[2], KNEE[2] - ANKLE[2]]
  const sway = -0.02 * Math.sin(turn)
  let hip = go ? 0.917 - 0.026 * Math.cos(2 * turn - 0.13) : 0.948
  for (const { side, ankle } of feet) {
    const far = (thigh + shin - 0.004) ** 2 - ankle[1] ** 2 - (ankle[0] - sway - side * HIP[0]) ** 2
    hip = Math.min(hip, ankle[2] + Math.sqrt(Math.max(0, far)))
  }
  const slope = (ground(0, 0.4) - ground(0, -0.4)) / 0.8
  set(PELVIS, turned(-0.09 * Math.cos(turn), 0.03, 0.05 * Math.sin(turn)), [0, 0, HIP[2]], [sway, 0, hip])
  const trunk = turned(0.1 * Math.cos(turn), 0.05 + 0.04 * go + 0.45 * slope, -0.012 * Math.sin(turn))
  set(CHEST, trunk, WAIST, through(PELVIS, WAIST))
  // The load comes down a little after the shoulders.
  set(PACK, trunk, WAIST, add(through(PELVIS, WAIST), [0, 0, 0.005 * Math.cos(2 * turn - 0.9)]))
  set(HEAD, turned(0.13 * Math.sin(0.7 * steps), 0.1, 0), NECK, through(CHEST, NECK))

  for (const [i, { side, ankle, pitch, rise }] of feet.entries()) {
    const own = ([x, y, z]: Vec): Vec => [side * x, y, z]
    const toe = unit([side * 0.12, 1, 0])
    const hinge: Vec = [toe[1], -toe[0], 0]
    const top = through(PELVIS, own(HIP))
    const knee = bend(top, ankle, thigh, shin, toe)
    limb(THIGH + i, own(HIP), own(KNEE), top, knee, hinge)
    limb(SHIN + i, own(KNEE), own(ANKLE), knee, ankle, hinge)
    const sole = (angle: number): [Vec, Vec, Vec] => {
      const ahead: Vec = [toe[0] * Math.cos(angle), toe[1] * Math.cos(angle), -Math.sin(angle)]
      return [hinge, ahead, cross(hinge, ahead)]
    }
    set(FOOT + i, sole(pitch - rise), own(ANKLE), ankle)
    const ball: Vec = [side * ANKLE[0], BALL, 0.02]
    set(TOES + i, sole(pitch - rise - Math.min(FLEX, Math.max(0, pitch))), ball, through(FOOT + i, ball))

    // Each pole goes with the foot of the other side, and its tip stays where it is planted.
    const t = (phase + (side < 0 ? 0.5 : 0) + 0.04) % 1
    const u = go * Math.max(0, 2 * t - 1)
    const x = side * 0.32
    const half = STRIDE / 2
    const y = u ? swing(u, 0.25 - half, 0.25, -half, -half) : 0.25 - STRIDE * go * t
    const tip: Vec = [x, y, ground(x, y) + 0.1 * Math.sin(Math.PI * u) - 0.01]
    const hand: Vec = [side * 0.26, go ? 0.18 + 0.18 * Math.cos(2 * Math.PI * t) : 0.2, 0]
    hand[2] = tip[2] + Math.sqrt(SHAFT ** 2 - (hand[0] - x) ** 2 - (hand[1] - y) ** 2)
    const shoulder = through(CHEST, own(SHOULDER))
    const elbow = bend(shoulder, hand, SHOULDER[2] - ELBOW[2], ELBOW[2] - GRIP[2], [side * 0.4, -1, -0.6])
    const fold = unit(cross(add(elbow, shoulder, -1), add(hand, elbow, -1)))
    limb(ARM + i, own(SHOULDER), own(ELBOW), shoulder, elbow, fold)
    limb(FOREARM + i, own(ELBOW), own(GRIP), elbow, hand, fold)
    limb(POLE + i, own(GRIP), own([GRIP[0], GRIP[1], GRIP[2] - SHAFT]), hand, tip, [1, 0, 0])
  }
  return bones
}
