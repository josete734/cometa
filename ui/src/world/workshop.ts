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
