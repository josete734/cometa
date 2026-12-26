import { describe, expect, it } from 'vitest'
import { forest } from '../src/world/forest'

// One pixel per metre, home in the middle: a pale field, a brighter half, a path and crowns of known size.
const SIZE = 200
const XFORM = [0.5, 0.5, 1 / SIZE, 1 / SIZE]
const NOWHERE = { west: 0, east: 0, south: 0, north: 0 }
const CROWNS = [
  { e: -60, n: 50, r: 2 },
  { e: -20, n: 10, r: 4 },
  { e: 30, n: -40, r: 3 },
  { e: 70, n: 60, r: 4.5 },
  { e: -70, n: -70, r: 2.5 },
]

function photo(): Uint8ClampedArray {
  const pixels = new Uint8ClampedArray(SIZE * SIZE * 4)
  for (let y = 0; y < SIZE; y++)
    for (let x = 0; x < SIZE; x++) {
      const e = x + 0.5 - SIZE / 2
      const n = SIZE / 2 - y - 0.5
      let grey = e > 40 ? 170 : 130
      if (Math.abs(e - 10) < 3) grey = 205
      if (CROWNS.some((c) => Math.hypot(e - c.e, n - c.n) <= c.r)) grey = 60
      pixels.set([grey, grey, grey, 255], (y * SIZE + x) * 4)
    }
  return pixels
}

const trees = (inner = NOWHERE, limit?: number) => {
  const found = forest(photo(), SIZE, SIZE, XFORM, inner, limit)
  return Array.from({ length: found.length / 4 }, (_, i) => {
    const [e = 0, n = 0, r = 0, seed = 0] = found.subarray(i * 4, i * 4 + 4)
    return { e, n, r, seed }
  })
}

describe('the far forest, read off the photo', () => {
  it('plants one tree on each dark blob, about its size, and none on path or bare field', () => {
    const found = trees()
    expect(found).toHaveLength(CROWNS.length)
    for (const crown of CROWNS) {
      const tree = found.find((t) => Math.hypot(t.e - crown.e, t.n - crown.n) < 1.5)
      expect(tree, `crown at ${crown.e}, ${crown.n}`).toBeDefined()
      expect(Math.abs((tree?.r ?? 0) - crown.r)).toBeLessThan(1)
    }
    for (const { seed } of found) {
      expect(seed).toBeGreaterThanOrEqual(0)
      expect(seed).toBeLessThan(1)
    }
  })

  it('lists them from home outwards, the same every time, and no more than asked', () => {
    const all = trees()
    const away = all.map((t) => Math.hypot(t.e, t.n))
    expect(away).toEqual([...away].sort((a, b) => a - b))
    expect(trees()).toEqual(all)
    expect(trees(NOWHERE, 2)).toEqual(all.slice(0, 2))
  })

  it('leaves the ground the simulator plants to the simulator', () => {
    const found = trees({ west: -40, east: 50, south: -50, north: 30 })
    expect(found).toHaveLength(CROWNS.length - 2)
  })
})
