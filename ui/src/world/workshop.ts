import type { WorkshopBox } from './types'

/** Side light through the western workshop windows. */
export const WINDOW_LIGHT: [number, number, number] = [-0.902, -0.216, 0.374]
/** Half the side of its shadow map and the middle of the room, so that it covers the room and no more. */
export const WINDOW_REACH: [number, [number, number, number]] = [9.6, [0, 4, 2]]

/** YZ bounds of each window of the west wall. */
export const windowsOf = (boxes: WorkshopBox[]) =>
  new Float32Array(boxes.filter((b) => b[6] === 8 && b[3] < 0).flatMap((b) => [b[1], b[2], b[4], b[5]]))

/** Face positions and surface coordinates are all in metres. */
export const FACE_STRIDE = 13
const WIDTH = 1024
const SAMPLES_PER_METRE = 13

/** Positions, outward normal, material, face coordinates, face dimensions and
 * the ambient-light coordinates. The collision solver owns every dimension. */
export function workshopMesh(boxes: WorkshopBox[]) {
  const vertices: number[] = []
  const indices: number[] = []
  const rows: Uint8Array[] = []
  let column = 0
  let row = 0
  let bottom = 0
  for (const box of boxes) {
    for (const axis of [0, 1, 2] as const) {
      // The first face coordinate runs along the wall, the second up it.
      const u = axis === 0 ? 1 : 0
      const v = axis === 2 ? 1 : 2
      const width = (box[u + 3] as number) - box[u]
      const height = (box[v + 3] as number) - box[v]
      const w = Math.max(2, Math.ceil(width * SAMPLES_PER_METRE) + 1)
      const h = Math.max(2, Math.ceil(height * SAMPLES_PER_METRE) + 1)
      for (const sign of [-1, 1]) {
        const plane = box[axis + (sign > 0 ? 3 : 0)] as number
        if (column + w > WIDTH) {
          column = 0
          row = bottom
        }
        bottom = Math.max(bottom, row + h)
        while (rows.length < bottom) rows.push(new Uint8Array(WIDTH))
        // Bake diffuse contact on the six sides. Neighbours behind the plane
        // or more than one metre away cannot darken this face. This is a soft,
        // low-resolution term; crisp sun shadows come from a separate pass.
        const neighbours: number[] = []
        for (const b of boxes) {
          if (b === box || b[6] === 7 || b[6] === 8) continue
          const front = (b[axis + (sign > 0 ? 3 : 0)] as number) - plane
          if (front * sign <= 0.0001) continue
          const gap = Math.max(0, sign * ((b[axis + (sign > 0 ? 0 : 3)] as number) - plane))
          const x1 = b[u] - box[u]
          const y1 = b[v] - box[v]
          const x2 = (b[u + 3] as number) - box[u]
          const y2 = (b[v + 3] as number) - box[v]
          if (gap > 1 || x1 > width + 1 || x2 < -1 || y1 > height + 1 || y2 < -1) continue
          const falloff = Math.min(1, 0.1 + 0.24 * Math.sqrt((x2 - x1) * (y2 - y1)))
          neighbours.push(x1, y1, x2, y2, gap * gap, 1 / (falloff * falloff))
        }
        for (let j = 0; j < h; j++) {
          const line = rows[row + j] as Uint8Array
          const y = (height * j) / (h - 1)
          for (let i = 0; i < w; i++) {
            const x = (width * i) / (w - 1)
            let light = 1
            for (let k = 0; k < neighbours.length; k += 6) {
              const dx = Math.max(0, (neighbours[k] as number) - x, x - (neighbours[k + 2] as number))
              const dy = Math.max(0, (neighbours[k + 1] as number) - y, y - (neighbours[k + 3] as number))
              const d = dx * dx + dy * dy + (neighbours[k + 4] as number)
              const proximity = Math.max(0, 1 - d * (neighbours[k + 5] as number))
              light = Math.min(light, 1 - 0.33 * proximity ** 2 - 0.41 / (1 + 235 * d))
            }
            line[column + i] = Math.round(255 * light)
          }
        }
        const start = vertices.length / FACE_STRIDE
        for (let i = 0; i < 4; i++) {
          const x = i & 1
          const y = i >> 1
          const p = [box[0], box[1], box[2]]
          p[axis] = plane
          p[u] = box[u] + width * x
          p[v] = box[v] + height * y
          const n = [0, 0, 0]
          n[axis] = sign
          vertices.push(
            ...p,
            ...n,
            box[6],
            width * x,
            height * y,
            width,
            height,
            column + 0.5 + (w - 1) * x,
            row + 0.5 + (h - 1) * y,
          )
        }
        const order = sign === (axis === 1 ? -1 : 1) ? [0, 1, 2, 2, 1, 3] : [0, 2, 1, 1, 2, 3]
        for (const i of order) indices.push(start + i)
        column += w
      }
    }
  }
  const shade = new Uint8Array(WIDTH * bottom)
  for (const [i, line] of rows.entries()) shade.set(line, i * WIDTH)
  return {
    vertices: new Float32Array(vertices),
    indices: new Uint16Array(indices),
    shade,
    width: WIDTH,
    height: bottom,
    windows: windowsOf(boxes),
  }
}

/** Cut each face along the tangencies, then project its edges onto a
 * rounded box. The six patches share normals but keep their own baked UVs. */
function roundBox(
  mesh: ReturnType<typeof workshopMesh>,
  box: WorkshopBox,
  index: number,
  radius: number,
  out: number[],
  indices: number[],
) {
  const size = [box[3] - box[0], box[4] - box[1], box[5] - box[2]] as const
  const r = Math.min(radius, 0.499 * Math.min(...size))
  const cuts = (length: number) => [0, r * 0.57, r, length - r, length - r * 0.57, length]
  for (let face = 0; face < 6; face++) {
    const axis = Math.floor(face / 2)
    const a = axis === 0 ? 1 : 0,
      b = axis === 2 ? 1 : 2
    const width = size[a],
      height = size[b]
    const base = (index * 24 + face * 4) * FACE_STRIDE
    const light = (corner: number, c: number) => mesh.vertices[base + corner * FACE_STRIDE + 11 + c] as number
    const start = out.length / FACE_STRIDE
    const ccw = !!(face & 1) !== (axis === 1)
    for (const [j, v] of cuts(height).entries()) {
      for (const [i, u] of cuts(width).entries()) {
        const local = [0, 0, 0]
        if (face & 1) local[axis] = size[axis] as number
        local[a] = u
        local[b] = v
        const delta = local.map((x, k) => x - Math.max(r, Math.min(x, (size[k] as number) - r)))
        const length = Math.hypot(...delta)
        const normal = delta.map((x) => x / length)
        const p = local.map((x, k) => (box[k] as number) + x + (normal[k] as number) * (r - length))
        out.push(
          ...p,
          ...normal,
          box[6],
          u,
          v,
          width,
          height,
          light(0, 0) + ((light(1, 0) - light(0, 0)) * u) / width,
          light(0, 1) + ((light(2, 1) - light(0, 1)) * v) / height,
        )
        if (i > 0 && j > 0) {
          const k = start + j * 6 + i
          if (ccw) indices.push(k - 7, k - 6, k - 1, k - 1, k - 6, k)
          else indices.push(k - 7, k - 1, k - 6, k - 6, k - 1, k)
        }
      }
    }
  }
}

/** After baking the light on the contact hulls, curve the two vaults and
 * fit folded, two-sided blades inside each plant's collision envelope. */
export function furnish(mesh: ReturnType<typeof workshopMesh>, boxes: WorkshopBox[]) {
  const vertices = Array.from(mesh.vertices)
  const indices: number[] = []
  for (const [i, b] of boxes.entries()) {
    const start = i * 24 * FACE_STRIDE
    const material = b[6]
    const fabric = material === 15 || material === 16
    if (fabric || material === 23 || material === 31 || material === 28) {
      const radius = material === 23 ? 0.065 : material === 15 ? 0.067 : material === 16 ? 0.036 : 0.012
      roundBox(mesh, b, i, radius, vertices, indices)
      continue
    }
    if (b[6] === 30) {
      for (let j = 0; j < 24; j++) {
        const at = start + j * FACE_STRIDE
        if ((vertices[at + 2] as number) > 3.5) continue
        const x = vertices[at] as number
        const rise = Math.sqrt(Math.max(0, 1.96 - x * x))
        vertices[at + 2] = 2.09 + rise
        if (j >= 16 && j < 20) {
          vertices[at + 3] = -x / 1.4
          vertices[at + 5] = -rise / 1.4
        }
      }
    }
    if (b[6] !== 32) {
      indices.push(...mesh.indices.subarray(i * 36, i * 36 + 36))
      continue
    }
    const cx = (b[0] + b[3]) / 2,
      cy = (b[1] + b[4]) / 2
    const radius = cx - b[0],
      height = b[5] - b[2]
    const uv = mesh.vertices.subarray(start + 21 * FACE_STRIDE - 2, start + 21 * FACE_STRIDE)
    for (let blade = 0; blade < 42; blade++) {
      const r = (blade + 1) / 42
      const angle = blade * 2.39996 + cx * cy
      const dx = Math.cos(angle),
        dy = Math.sin(angle)
      const reach = radius * 0.96 * Math.sqrt(r)
      const lift = (0.99 - 0.72 * r) * (0.81 + 0.19 * Math.sin(1.45 * blade + cy))
      for (let j = 0; j <= 9; j++) {
        const t = j / 9
        const bend = Math.sin(Math.PI * t)
        const z = b[2] + height * (lift * t + 0.43 * r * bend)
        const slope = height * (lift + Math.PI * 0.43 * r * Math.cos(Math.PI * t))
        const len = Math.hypot(slope, reach)
        const v = vertices.length / FACE_STRIDE
        for (const k of [-1, 0, 1]) {
          const cross = k * radius * (0.01 + 0.17 * bend ** 0.8 * Math.min(1, t * t * 6))
          vertices.push(
            cx + dx * reach * t - dy * cross,
            cy + dy * reach * t + dx * cross,
            Math.max(b[2], z - Math.abs(cross) * 0.44),
            (-dx * slope) / len - dy * k * 0.42,
            (-dy * slope) / len + dx * k * 0.42,
            reach / len,
            32,
            (k + 1) / 2,
            t,
            1,
            1,
            ...uv,
          )
        }
        if (j > 0)
          for (const a of [v - 3, v - 2]) {
            indices.push(a, a + 3, a + 1, a + 1, a + 3, a + 4, a, a + 1, a + 3, a + 1, a + 4, a + 3)
          }
      }
    }
  }
  if (vertices.length / FACE_STRIDE > 65536) throw Error('Indoor index overflow')
  mesh.vertices = new Float32Array(vertices)
  mesh.indices = new Uint16Array(indices)
}
