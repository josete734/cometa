import { describe, expect, it } from 'vitest'
import { bark, meadow } from '../src/world/materials'
import type { WorkshopBox } from '../src/world/types'
import { FACE_STRIDE, WINDOW_LIGHT, workshopMesh } from '../src/world/workshop'
import { workshopLight } from '../src/world/workshop-light'
import { SUNBEAM } from '../src/world/workshop-shaders'

// The workshop as the core collides with it, from its own source.
const [core = ''] = Object.values(
  import.meta.glob<string>('../../crates/core/src/demo_workshop.rs', {
    query: '?raw',
    import: 'default',
    eager: true,
  }),
)
const boxes = [...core.matchAll(/^ {4}\[(-?[\d.]+(?:, -?[\d.]+){6})\],$/gm)].map(
  ([, row = '']) => row.split(', ').map(Number) as WorkshopBox,
)

describe('the light of the workshop', () => {
  const mesh = workshopMesh(boxes)
  const light = workshopLight(boxes, mesh)
  // Contact, sky, sunlit floor and lamps at a point of the floor or of the ceiling.
  const [UNDERGROUND, FLOOR, CEILING] = [4, 5, 10]
  const at = (face: number, x: number, y: number) => {
    const texel = (k: number, share: number) => {
      const [from, to] = [0, 3].map((i) => mesh.vertices[(4 * face + i) * FACE_STRIDE + k] as number)
      return Math.floor((from as number) + share * ((to as number) - (from as number)))
    }
    const i = 4 * (texel(12, (y + 4) / 16) * mesh.width + texel(11, (x + 6) / 12))
    return Array.from(light.subarray(i, i + 4)) as [number, number, number, number]
  }

  it('comes from its windows, its lamps and the sun on its floor, and stops at its furniture', () => {
    const [, byTheWindow, , ,] = at(FLOOR, -4.5, -1)
    expect(byTheWindow).toBeGreaterThan(1.5 * at(FLOOR, 4.5, -1)[1])
    expect(at(FLOOR, 0, 7)[3]).toBeLessThan(0.5 * at(FLOOR, 0, 5)[3])
    expect(at(CEILING, 0, 0)[2]).toBeGreaterThan(0)
    expect(at(UNDERGROUND, 0, 0).slice(1)).toEqual([0, 0, 0])
  })

  it('keeps the contact of the mesh and is the same in every session', () => {
    expect(mesh.shade.every((shade, i) => light[4 * i] === shade)).toBe(true)
    const again = workshopLight(boxes, mesh)
    expect(light.every((value, i) => again[i] === value)).toBe(true)
  })

  it('is cut by the frames of the core, as deep as they are', () => {
    const bars = boxes.filter((b) => b[6] === 4 && b[0] === -6 && b[3] < -5.8)
    // The sun slants while it goes past a bar: from inside, the bar looks wider on that side.
    const drift = (b: WorkshopBox, axis: 1 | 2) => ((b[0] - b[3]) * WINDOW_LIGHT[axis]) / WINDOW_LIGHT[0]
    const number = '(-?[\\d.]+)'
    const cut = SUNBEAM.match(
      `mod\\(q.x - glass.x \\+ ${number}, ${number}\\)[^]*band\\(mullion, ${number}, ${number}, soft\\)[^]*band\\(q.y, ${number}, glass.w, soft\\)[^]*band\\(q.y, ${number}, ${number}, soft\\)`,
    )
    const [, half = 0, pitch = 0, left = 0, right = 0, sill = 0, low = 0, high = 0] = (cut ?? []).map(Number)
    expect(half).toBe(pitch / 2)
    const windows = boxes.filter((b) => b[6] === 8 && b[3] < 0)
    expect(bars).toHaveLength(windows.length * 8)
    for (const b of bars) {
      const middle = (b[1] + b[4]) / 2
      if (b[4] - b[1] < 0.1) {
        const bay = Math.min(...windows.map((w) => Math.abs(((middle - w[1]) / pitch) % 1)))
        expect(bay).toBeCloseTo(0, 6)
        expect(b[1] - middle + drift(b, 1)).toBeCloseTo(left, 2)
        expect(b[4] - middle).toBeCloseTo(right, 2)
      } else if (b[2] < 2) expect(b[5] + drift(b, 2)).toBeCloseTo(sill, 2)
      else if (b[2] < 3)
        expect([b[2], b[5] + drift(b, 2)].map((z) => z.toFixed(2))).toEqual(
          [low, high].map((z) => z.toFixed(2)),
        )
    }
  })
})

it('repeats the pasture and the bark without a seam, the same in every session', () => {
  for (const [bake, channels, side] of [
    [meadow, 4, 1024],
    [bark, 1, 512],
  ] as const) {
    const data = bake(side)
    const again = bake(side)
    expect(data.every((value, i) => again[i] === value)).toBe(true)
    // Mean step from each column, or row, to the next one, and from the last to the first.
    for (const [next, along] of [
      [1, side],
      [side, 1],
    ] as const) {
      const steps = Array.from({ length: side }, (_, line) => {
        let sum = 0
        for (let i = 0; i < side; i++) {
          const from = data[(line * next + i * along) * channels] as number
          sum += Math.abs(from - (data[(((line + 1) % side) * next + i * along) * channels] as number))
        }
        return sum / side
      })
      const seam = steps.pop() as number
      expect(seam).toBeLessThanOrEqual(Math.max(...steps))
    }
  }
})
