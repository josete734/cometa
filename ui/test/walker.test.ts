import { describe, expect, it } from 'vitest'
import { cross, dot, type Grid, groundHeight, unit } from '../src/world/math'
import type { Vec } from '../src/world/types'
import { STRIDE, WALKER_VERTICES, walkerMesh } from '../src/world/walker'

type Walker = [east: number, north: number, heading: number, steps: number]

const SUN: Vec = [0.22, -0.604, 0.766]
const flat: Grid = { nx: 2, ny: 2, cell: 100, west: -50, south: -50, heights: new Float32Array(4) }
// Up 15 cm a metre to the north and down 5 to the east.
const slope: Grid = { ...flat, heights: new Float32Array([2.5, -2.5, 17.5, 12.5]) }

/** The digits of a number in a base, the smallest first, as the shader takes them out. */
const digits = (n: number, base: number) =>
  [0, 1, 2].map((k) => Math.floor(n / base ** k) % base) as unknown as Vec

/** The mesh as the shader sees it. `rest` is the place on the body: to the right, ahead and up. */
function hiker(walker: Walker, grid = flat, sun = SUN) {
  const { vertices, indices } = walkerMesh(walker, grid, sun)
  const points = Array.from({ length: vertices.length / 6 }, (_, i) => {
    const [x, y, z, look, facing, cloth] = Array.from(vertices.subarray(i * 6, i * 6 + 6)) as [...Vec, ...Vec]
    const [ox, oy, light] = digits(facing, 512)
    const [rx, ry, rz] = digits(cloth, 128)
    const [nx, ny] = [ox / 255.5 - 1, oy / 255.5 - 1]
    const nz = 1 - Math.abs(nx) - Math.abs(ny)
    const under = Math.max(-nz, 0)
    return {
      at: [x, y, z] as Vec,
      tint: digits(look, 64).map((v) => v / 63) as Vec,
      normal: unit([nx - Math.sign(nx) * under, ny - Math.sign(ny) * under, nz]),
      light: light / 63,
      rest: [rx / 127 - 0.5, ry / 127 - 0.5, rz / 63.5] as Vec,
    }
  })
  return { points, vertices, indices }
}
type Point = ReturnType<typeof hiker>['points'][number]

const minus = (a: Vec, b: Vec): Vec => [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
const orange = ({ tint: [red, green, blue] }: Point) => red > 0.8 && green > 0.3 && green < 0.5 && blue < 0.2
const jacket = (point: Point) => orange(point) && point.rest[2] > 1 && point.rest[2] < 1.45
const boot = (side: number, { rest: [x, , z] }: Point) => z < 0.04 && x * side > 0.02 && x * side < 0.15
/** The walk of the core: straight on, as far as its steps say. */
const walk = (steps: number, heading = 0): Walker => [
  Math.sin(heading) * STRIDE * steps,
  Math.cos(heading) * STRIDE * steps,
  heading,
  steps,
]
// Never on a whole number, which is where the core stops.
const cycle = Array.from({ length: 80 }, (_, i) => 3 + (i + 0.5) / 80)

describe('the hiker', () => {
  it('fits in the buffers of the renderer, and what it packs survives as a float', () => {
    const { vertices, indices } = hiker(walk(5.3))
    expect(vertices.length / 6).toBeLessThanOrEqual(WALKER_VERTICES)
    expect(indices.length).toBeLessThanOrEqual(WALKER_VERTICES * 6)
    expect(Math.max(...indices)).toBeLessThan(vertices.length / 6)
    expect(vertices.every(Number.isFinite)).toBe(true)
    const packed = vertices.filter((_, i) => i % 6 > 2)
    expect(packed.every((v) => Number.isInteger(v) && v >= 0 && v < 2 ** 24)).toBe(true)
  })

  it('is as tall as the person the core follows, and stays where the core says', () => {
    for (const steps of cycle) {
      const [east, north] = walk(steps)
      const { points } = hiker([east, north, 0, steps])
      const top = Math.max(...points.map(({ at }) => at[2]))
      expect(Math.abs(top - 1.75)).toBeLessThan(0.05)
      const chest = points.filter(jacket)
      const mean = (axis: 0 | 1) => chest.reduce((sum, { at }) => sum + at[axis], 0) / chest.length
      expect(Math.hypot(mean(0) - east, mean(1) - north)).toBeLessThan(0.1)
    }
  })

  it('turns with its heading', () => {
    const north = hiker([0, 0, 0, 2.3]).points
    const east = hiker([0, 0, Math.PI / 2, 2.3]).points
    for (const [i, { at }] of north.entries()) {
      expect(Math.hypot(...minus(east[i]?.at as Vec, [at[1], -at[0], at[2]]))).toBeLessThan(1e-5)
    }
  })

  it('walks without jumps, also from one cycle to the next', () => {
    let before = hiker(walk(cycle[79] as number, 0.4)).points
    for (const steps of cycle) {
      const { points } = hiker(walk(steps + 1, 0.4))
      // An eightieth of a cycle, 14 ms: nothing on them goes faster than 6 m/s.
      const fastest = Math.max(...points.map(({ at }, i) => Math.hypot(...minus(at, before[i]?.at as Vec))))
      expect(fastest).toBeLessThan(0.084)
      before = points
    }
  })

  it('keeps on the ground whatever carries its weight, uphill too', () => {
    for (const grid of [flat, slope]) {
      const above = ({ at }: Point) => at[2] - groundHeight(grid, at[0], at[1])
      let before: Point[] | undefined
      for (const steps of cycle) {
        const { points } = hiker(walk(steps, 0.4), grid)
        const lowest = [-1, 1].map((side) => Math.min(...points.filter((p) => boot(side, p)).map(above)))
        expect(Math.min(...lowest)).toBeGreaterThan(-0.015)
        expect(Math.min(...lowest)).toBeLessThan(0)
        // The soles and the tips of the poles that press it do not slide.
        points.forEach((point, i) => {
          const last = before?.[i]
          if (!last || point.rest[2] > 0.02 || above(point) > -0.004 || above(last) > -0.004) return
          expect(Math.hypot(...minus(point.at, last.at))).toBeLessThan(0.007)
        })
        before = points
      }
    }
  })

  it('stands on both feet when the core stops', () => {
    for (const grid of [flat, slope]) {
      const { points } = hiker(walk(21, 0.4), grid)
      for (const side of [-1, 1]) {
        const heights = points
          .filter((point) => boot(side, point) && point.rest[2] < 0.01)
          .map(({ at }) => at[2] - groundHeight(grid, at[0], at[1]))
        expect(heights.length).toBeGreaterThan(10)
        expect(Math.max(...heights.map(Math.abs))).toBeLessThan(0.02)
      }
    }
  })

  it('shows its good side: every closed part has its normals out', () => {
    const { points, indices } = hiker(walk(5.3))
    const part = points.map((_, i) => i)
    const root = (i: number): number => (part[i] === i ? i : root(part[i] as number))
    const corners = (i: number) => Array.from(indices.subarray(i, i + 3)) as unknown as Vec
    for (let i = 0; i < indices.length; i += 3) {
      const [a, b, c] = corners(i).map(root) as Vec
      part[b] = part[c] = part[a] = Math.min(a, b, c)
    }
    const volumes = new Map<number, number>()
    for (let i = 0; i < indices.length; i += 3) {
      const own = root(indices[i] as number)
      const origin = (points[own] as Point).at
      const [a, b, c] = corners(i).map((v) => minus((points[v] as Point).at, origin)) as [Vec, Vec, Vec]
      const normal = corners(i).reduce(
        (sum, v) => sum + dot((points[v] as Point).normal, unit(cross(a, b))),
        0,
      )
      expect(normal).not.toBeNaN()
      volumes.set(own, (volumes.get(own) ?? 0) + dot(a, cross(b, c)) / 6)
    }
    expect(volumes.size).toBeGreaterThan(40)
    expect(Math.min(...volumes.values())).toBeGreaterThan(-2e-5)
  })

  it('is lit by the sun on its side and shades itself', () => {
    // From behind and from ahead, as high as in El Encinar.
    const [behind, ahead] = [-1, 1].map((y) => hiker(walk(5.3), flat, unit([0, y * 0.64, 0.77])).points)
    const light = (points: Point[] | undefined, where: (point: Point) => boolean) => {
      const some = (points ?? []).filter(where)
      return some.reduce((sum, point) => sum + point.light, 0) / some.length
    }
    const face = ({ rest: [x, y, z] }: Point) => Math.abs(x) < 0.05 && y > 0.06 && z > 1.57 && z < 1.62
    const pack = ({ rest: [x, y, z] }: Point) => Math.abs(x) < 0.1 && y < -0.26 && z > 1.1 && z < 1.4
    const back = (point: Point) => {
      const [x, y, z] = point.rest
      return jacket(point) && Math.abs(x) < 0.09 && y < -0.09 && z > 1.15 && z < 1.35
    }
    expect(light(ahead, face)).toBeLessThan(0.3)
    expect(light(behind, pack)).toBeGreaterThan(0.95)
    expect(light(behind, back)).toBeLessThan(0.1)
  })

  it('can be told by its orange jacket from any side', () => {
    const { points, indices } = hiker(walk(5.3))
    for (const az of [0, 45, 90, 135, 180, 225, 270, 315]) {
      const eye: Vec = [Math.sin((az * Math.PI) / 180), Math.cos((az * Math.PI) / 180), 0]
      let area = 0
      for (let i = 0; i < indices.length; i += 3) {
        const [a, b, c] = Array.from(indices.subarray(i, i + 3), (v) => points[v]) as [Point, Point, Point]
        if (![a, b, c].every(jacket)) continue
        area += Math.max(0, dot(cross(minus(b.at, a.at), minus(c.at, a.at)), eye)) / 2
      }
      expect(area).toBeGreaterThan(0.12)
    }
  })
})
