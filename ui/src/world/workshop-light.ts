import type { Vec, WorkshopBox } from './types'
import { FACE_STRIDE, WINDOW_LIGHT, type workshopMesh } from './workshop'

/** Points worked out per metre. Between two of them, the light of a window has no edges. */
const DENSITY = 2.5
/** Metres off a surface, so that it does not shade itself. */
const LIFT = 0.012
/** Materials of demo_workshop.rs that matter to the light. */
const [CONCRETE, LAMP, GLASS] = [0, 7, 8]
/** Sky, sunlit floor and lamps: what makes each fill the range of a byte. The shader gives them their colour. */
const GAIN = [1.6, 2.2, 14] as const

/** Whether one of the solids, six numbers each, stands between a point and another `d` away. */
function blocked(solids: Float64Array, x: number, y: number, z: number, dx: number, dy: number, dz: number) {
  const ix = 1 / (dx || 1e-9)
  const iy = 1 / (dy || 1e-9)
  const iz = 1 / (dz || 1e-9)
  for (let i = 0; i < solids.length; i += 6) {
    const x0 = ((solids[i] as number) - x) * ix
    const x1 = ((solids[i + 3] as number) - x) * ix
    let near = Math.min(x0, x1)
    let far = Math.max(x0, x1)
    if (far <= 0 || near >= 1) continue
    const y0 = ((solids[i + 1] as number) - y) * iy
    const y1 = ((solids[i + 4] as number) - y) * iy
    near = Math.max(near, Math.min(y0, y1))
    far = Math.min(far, Math.max(y0, y1))
    if (near >= far) continue
    const z0 = ((solids[i + 2] as number) - z) * iz
    const z1 = ((solids[i + 5] as number) - z) * iz
    if (Math.max(0, near, Math.min(z0, z1)) < Math.min(1, far, Math.max(z0, z1))) return true
  }
  return false
}

const packed = (boxes: WorkshopBox[]) => Float64Array.from(boxes.flatMap((b) => b.slice(0, 6)))

/** Position, front, area and channel of every flat piece of the room that shines on the rest. */
function sources(boxes: WorkshopBox[], solids: Float64Array) {
  const list: { at: Vec; front: Vec; area: number; channel: 0 | 1 | 2 }[] = []
  const floor = boxes.find((b) => b[6] === CONCRETE)
  if (!floor) return list
  const panes: { box: WorkshopBox; axis: 0 | 1; front: Vec }[] = []
  for (const box of boxes) {
    const [w, d, h] = [box[3] - box[0], box[4] - box[1], box[5] - box[2]]
    if (box[6] === LAMP) {
      list.push({
        at: [box[0] + w / 2, box[1] + d / 2, box[2] - LIFT],
        front: [0, 0, -1],
        area: w * d,
        channel: 2,
      })
    }
    if (box[6] !== GLASS) continue
    const axis = w < d ? 0 : 1
    const inwards = Math.sign((floor[axis] + (floor[axis + 3] as number)) / 2 - box[axis])
    const front: Vec = axis ? [0, inwards, 0] : [inwards, 0, 0]
    panes.push({ box, axis, front })
    const run = axis ? w : d
    const [across, up] = [Math.ceil(run / 1.5), Math.ceil(h / 1.2)]
    for (let i = 0; i < across * up; i++) {
      const side = (run * ((i % across) + 0.5)) / across
      const inner = (box[inwards > 0 ? axis + 3 : axis] as number) + inwards * LIFT
      const z = box[2] + (h * (Math.floor(i / across) + 0.5)) / up
      const at: Vec = axis ? [box[0] + side, inner, z] : [inner, box[1] + side, z]
      list.push({ at, front, area: (run * h) / (across * up), channel: 0 })
    }
  }
  // The sun comes in through the panes, and the floor it falls on lights the room from below.
  const [sx, sy, sz] = WINDOW_LIGHT
  const z = floor[5] + LIFT
  const lit = (x: number, y: number) =>
    panes.some(({ box, axis, front }) => {
      const t = ((box[axis] as number) - (axis ? y : x)) / WINDOW_LIGHT[axis]
      const [side, rise] = [axis ? x + t * sx : y + t * sy, z + t * sz]
      const run = 1 - axis
      return (
        t > 0 &&
        front[axis] * WINDOW_LIGHT[axis] < 0 &&
        side > (box[run] as number) &&
        side < (box[run + 3] as number) &&
        rise > box[2] &&
        rise < box[5] &&
        !blocked(solids, x, y, z, t * sx, t * sy, t * sz)
      )
    })
  const [w, d] = [floor[3] - floor[0], floor[4] - floor[1]]
  const [cols, rows] = [Math.ceil(w / 1.6), Math.ceil(d / 1.6)]
  for (let i = 0; i < cols * rows; i++) {
    const [x, y] = [
      floor[0] + (w * ((i % cols) + 0.5)) / cols,
      floor[1] + (d * (Math.floor(i / cols) + 0.5)) / rows,
    ]
    let seen = 0
    for (let k = 0; k < 16; k++) {
      seen += +lit(x + (w * ((k & 3) - 1.5)) / (4 * cols), y + (d * ((k >> 2) - 1.5)) / (4 * rows))
    }
    if (seen)
      list.push({ at: [x, y, z], front: [0, 0, 1], area: (w * d * seen) / (16 * cols * rows), channel: 1 })
  }
  return list
}

/**
 * What every point of the workshop receives, red to alpha: contact with its neighbours, sky
 * through the windows, sun returned by the floor, and lamps. Solids block the last three, which
 * are stored as square roots. Nothing here moves: worked out once, it costs one lookup.
 */
export function workshopLight(
  boxes: WorkshopBox[],
  { vertices, shade, width, height }: ReturnType<typeof workshopMesh>,
) {
  // Frames, legs and rails are thinner than the light between two points.
  const solid = boxes.filter((b) => {
    const [, second = 0] = [b[3] - b[0], b[4] - b[1], b[5] - b[2]].sort((p, q) => q - p)
    return b[6] !== LAMP && b[6] !== GLASS && second > 0.25
  })
  const floor = boxes.find((b) => b[6] === CONCRETE)
  const shining = sources(boxes, packed(solid))
  const light = new Uint8Array(width * height * 4)
  for (let i = 0; i < shade.length; i++) light[4 * i] = shade[i] as number

  for (let face = 0; face < vertices.length; face += 4 * FACE_STRIDE) {
    const corner = (i: number, k: number) => vertices[face + i * FACE_STRIDE + k] as number
    if (!floor || corner(0, 6) === LAMP || corner(0, 6) === GLASS) continue
    const [nx, ny, nz] = [corner(0, 3), corner(0, 4), corner(0, 5)]
    const [wide, tall] = [corner(3, 9), corner(3, 10)]
    // The first coordinate runs along the wall and the second up it. Stay a hair off the edges.
    const [along, up] = [nx ? 1 : 0, nz ? 1 : 2] as const
    const at: Vec = [0, 0, 0]
    const place = (u: number, v: number) => {
      for (const k of [0, 1, 2] as const) at[k] = corner(0, k) + LIFT * corner(0, 3 + k)
      at[along] += Math.min(Math.max(u * wide, Math.min(LIFT, wide / 2)), wide - Math.min(LIFT, wide / 2))
      at[up] += Math.min(Math.max(v * tall, Math.min(LIFT, tall / 2)), tall - Math.min(LIFT, tall / 2))
    }
    place(0.5, 0.5)
    // Nobody sees the outside of the walls or what rests on the floor.
    if (at[0] < floor[0] || at[0] > floor[3] || at[1] < floor[1] || at[1] > floor[4] || at[2] < floor[5])
      continue
    const plane = corner(0, 0) * nx + corner(0, 1) * ny + corner(0, 2) * nz
    const ahead = (x: number, y: number, z: number) => x * nx + y * ny + z * nz - plane > LIFT
    const walls = packed(solid.filter((b) => ahead(b[0], b[1], b[2]) || ahead(b[3], b[4], b[5])))
    const lamps = shining.filter(({ at }) => ahead(...at))

    const [cols, rows] = [Math.ceil(wide * DENSITY) + 1, Math.ceil(tall * DENSITY) + 1]
    const points = new Float32Array(cols * rows * 3)
    const open: number[] = []
    const buried: number[] = []
    for (let i = 0; i < cols * rows; i++) {
      place((i % cols) / (cols - 1), Math.floor(i / cols) / (rows - 1))
      const [x, y, z] = at
      // No solid holds a point that sees a hair to its own front.
      if (blocked(walls, x, y, z, nx * 1e-4, ny * 1e-4, nz * 1e-4)) {
        buried.push(i)
        continue
      }
      open.push(i)
      for (const { at: from, front, area, channel } of lamps) {
        const dx = from[0] - x
        const dy = from[1] - y
        const dz = from[2] - z
        const seen = dx * nx + dy * ny + dz * nz
        const shown = -(dx * front[0] + dy * front[1] + dz * front[2])
        if (seen <= 0 || shown <= 0) continue
        const d2 = dx * dx + dy * dy + dz * dz
        const share = (GAIN[channel] * area * seen * shown) / (d2 * (Math.PI * d2 + area))
        if (share < 0.001 || blocked(walls, x, y, z, dx, dy, dz)) continue
        points[3 * i + channel] = (points[3 * i + channel] as number) + share
      }
    }
    // Under a cabinet there is no light. Left dark, it would come out around it as a stain.
    for (const i of buried) {
      const gap = (j: number) =>
        ((j % cols) - (i % cols)) ** 2 + (Math.floor(j / cols) - Math.floor(i / cols)) ** 2
      const from = open.reduce((best, j) => (gap(j) < gap(best) ? j : best), open[0] ?? i)
      points.copyWithin(3 * i, 3 * from, 3 * from + 3)
    }

    const start = 4 * ((corner(0, 12) - 0.5) * width + corner(0, 11) - 0.5)
    const [w, h] = [corner(1, 11) - corner(0, 11), corner(2, 12) - corner(0, 12)]
    for (let j = 0; j <= h; j++) {
      const v = (j / h) * (rows - 1)
      const b = Math.min(rows - 2, Math.floor(v))
      for (let i = 0; i <= w; i++) {
        const u = (i / w) * (cols - 1)
        const a = Math.min(cols - 2, Math.floor(u))
        const from = 3 * (b * cols + a)
        for (let k = 0; k < 3; k++) {
          const low = (points[from + k] as number) * (a + 1 - u) + (points[from + 3 + k] as number) * (u - a)
          const next = from + 3 * cols + k
          const high = (points[next] as number) * (a + 1 - u) + (points[next + 3] as number) * (u - a)
          light[start + 4 * (j * width + i) + 1 + k] =
            255 * Math.sqrt(Math.min(1, low + (high - low) * (v - b))) + 0.5
        }
      }
    }
  }
  return light
}
