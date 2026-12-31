/** Decorative crowns for a single local aerial tile. Positions and sizes are
 * illustrative and have no part in the camera's building index or a plan. */
export type Grove = { at: [number, number]; height: number; radius: number; seed: number }

const SIZE = 512
const AREA = SIZE * SIZE
const TILES = 2 ** 17
const LIMIT = 240
/** Along one side of a tile of measured heights. */
export const CELLS = 128

// Hash world pixels, not the order in which the surrounding tiles arrived.
function seedAt(x: number, y: number) {
  let h = Math.imul(x, 0x9e3779b1) ^ Math.imul(y, 0x85ebca6b)
  h = Math.imul(h ^ (h >>> 16), 0x7feb352d)
  h = Math.imul(h ^ (h >>> 15), 0x846ca68b)
  return (h ^ (h >>> 16)) >>> 0
}

// Four distinct 8-level tones. A pair of alternating paint colours can
// have high contrast in both directions while still failing this test.
function varied(tones: number) {
  for (let i = 0; i < 3; i++) tones &= tones - 1
  return tones !== 0
}

// Keep green-channel light only where the colour is plausible. Shadows
// alone are common on roofs. Reject blue-green water and saturated paint.
function leaves(pixels: Uint8ClampedArray) {
  const green = new Uint8Array(AREA)
  let count = 0
  let tones = 0
  for (let i = 0; i < AREA; i++) {
    const j = i * 4
    const g = pixels[j + 1] as number
    if (g < 32 || g > 142 || pixels[j + 3] !== 255) continue
    const r = pixels[j] as number
    const b = pixels[j + 2] as number
    if (g - r < 7 || g - b < 8 || 2 * g - r - b < Math.max(19, g * 0.24)) continue
    if (r < g * 0.36 || b < g * 0.25 || b > r + 12) continue
    green[i] = g
    count++
    tones |= 1 << (g >>> 3)
  }
  return count >= 14 && varied(tones) ? green : null
}

// Two chamfer passes approximate the distance to the edge of each patch.
// Three units per pixel horizontally, four diagonally. A narrow green verge
// stays narrow even when it runs the full length of a street.
function thickness(green: Uint8Array) {
  const depth = new Uint8Array(AREA)
  for (let y = 1; y < SIZE - 1; y++) {
    for (let i = y * SIZE + 1; i < (y + 1) * SIZE - 1; i++) {
      if (!green[i]) continue
      depth[i] = Math.min(
        255,
        (depth[i - 1] as number) + 3,
        (depth[i - SIZE] as number) + 3,
        (depth[i - SIZE - 1] as number) + 4,
        (depth[i - SIZE + 1] as number) + 4,
      )
    }
  }
  for (let y = SIZE - 2; y > 0; y--) {
    for (let i = (y + 1) * SIZE - 2; i > y * SIZE; i--) {
      if (!depth[i]) continue
      depth[i] = Math.min(
        depth[i] as number,
        (depth[i + 1] as number) + 3,
        (depth[i + SIZE] as number) + 3,
        (depth[i + SIZE - 1] as number) + 4,
        (depth[i + SIZE + 1] as number) + 4,
      )
    }
  }
  return depth
}

// Measure dappled light within the green patch. Contrast with the pavement
// outside a lawn, or a single painted line on a court, must not count.
function textured(green: Uint8Array, centre: number, step: number) {
  let n = 0
  let sum = 0
  let squares = 0
  let tones = 0
  let dapple = 0
  for (let row = -2; row <= 2; row++) {
    for (let col = -2; col <= 2; col++) {
      const i = centre + (row * SIZE + col) * step
      const g = green[i] as number
      if (!g) continue
      n++
      sum += g
      squares += g * g
      tones |= 1 << (g >>> 3)
      const west = col > -2 && green[i - step]
      const north = row > -2 && green[i - step * SIZE]
      // Three different tones at a corner, repeated on opposite sides.
      // A boundary between painted bands can only qualify along one line.
      if (west && north && Math.min(Math.abs(west - g), Math.abs(north - g), Math.abs(west - north)) >= 4)
        dapple |= 1 << (Number(col > 0) + 2 * Number(row > 0))
    }
  }
  return (
    n >= 14 &&
    varied(tones) &&
    sum <= 110 * n &&
    squares * n - sum * sum >= 49 * n * n &&
    ((dapple & 9) === 9 || (dapple & 6) === 6)
  )
}

/** Opaque RGBA in row order, z17 XYZ. Each tile owns its trees independently. */
export function greenery(pixels: Uint8ClampedArray, x: number, y: number): Grove[] {
  if (pixels.length !== AREA * 4 || !Number.isInteger(x) || !Number.isInteger(y)) return []
  if (x < 0 || y < 0 || x >= TILES || y >= TILES) return []
  const green = leaves(pixels)
  if (!green) return []
  const depth = thickness(green)
  const latitude = (v: number) => Math.atan(Math.sinh(Math.PI * (1 - (2 * v) / TILES)))
  const metre = (2 * Math.PI * 6378137 * Math.cos(latitude(y + 0.5))) / (SIZE * TILES)
  const minimum = Math.ceil(3 * (1.1 / metre + 0.5))
  const maximum = Math.ceil(3 * (4 / metre + 0.5))
  const stride = Math.round(2.2 / metre)
  // Give one tile the better chance on a split crown. Even without access to
  // its neighbours the two sides leave over four metres between centres.
  const start = Math.ceil(1.1 / metre)
  const end = SIZE - Math.ceil(3 / metre)
  // One candidate per cell. Rank and pixel index fit exactly in a double.
  const peaks = new Float64Array(Math.ceil((end - start) / stride) ** 2)
  let count = 0
  for (let row = start; row < end; row += stride) {
    for (let col = start; col < end; col += stride) {
      let peak = 0
      for (let v = row; v < Math.min(row + stride, end); v++) {
        for (let u = col; u < Math.min(col + stride, end); u++) {
          const i = v * SIZE + u
          const size = depth[i] as number
          if (size < minimum) continue
          const seed = seedAt(x * SIZE + u, y * SIZE + v)
          // Prefer the middle of a patch. Break plateaus in dense canopy
          // by seed so the sampling grid never becomes a grid of trunks.
          const rank = Math.min(size, maximum) * 4096 + (Math.imul(seed, 0x9e3779b1) >>> 20)
          peak = Math.max(peak, rank * AREA + i)
        }
      }
      if (peak) peaks[count++] = peak
    }
  }
  peaks.subarray(0, count).sort()
  const selected: { u: number; v: number; radius: number; seed: number }[] = []
  // Probe the strongest patches first and stop as soon as the tile is full.
  next: while (count > 0) {
    const i = (peaks[--count] as number) % AREA
    const step = Math.max(1, Math.floor(Math.min(maximum, depth[i] as number) / 9))
    if (!textured(green, i, step)) continue
    const u = i % SIZE
    const v = Math.floor(i / SIZE)
    const seed = seedAt(x * SIZE + u, y * SIZE + v)
    const mass = Math.min(4, ((depth[i] as number) / 3 - 0.5) * metre)
    const radius = Math.max(1, Math.min(4, mass * (0.92 + (seed & 255) / 1700)))
    for (const other of selected) {
      const gap = Math.max(3.8, (radius + other.radius) * 0.85)
      if (((u - other.u) ** 2 + (v - other.v) ** 2) * metre * metre < gap * gap) continue next
    }
    selected.push({ u, v, radius, seed })
    if (selected.length >= LIMIT) break
  }
  return selected.map(({ u, v, radius, seed }) => ({
    at: [((x + (u + 0.5) / SIZE) * 360) / TILES - 180, (latitude(y + (v + 0.5) / SIZE) * 180) / Math.PI],
    height: Math.max(4, Math.min(12, 4.5 * radius, 1.4 + radius * 2.2 + ((seed >>> 8) & 255) / 105)),
    radius,
    seed,
  }))
}

/** The same trees, as tall as the vegetation measured under each crown: decimetres
 * in row order for the same z17 square, 0 where nothing is known. The survey is
 * coarser than a crown and from another date than the photo. It never adds, moves,
 * widens or removes a tree, and one it says nothing clear about keeps its height. */
export function measured(trees: Grove[], heights: Uint8Array, x: number, y: number): Grove[] {
  return trees.map((tree) => {
    const { at, radius } = tree
    const lat = (at[1] * Math.PI) / 180
    const u = CELLS * (TILES * (0.5 + at[0] / 360) - x)
    const v = CELLS * (TILES * (0.5 - Math.asinh(Math.tan(lat)) / (2 * Math.PI)) - y)
    // Photo and survey can be a metre or two apart, more than a small crown is wide.
    const reach = (Math.max(3, radius) * CELLS * TILES) / (2 * Math.PI * 6378137 * Math.cos(lat))
    const tall: number[] = []
    let under = 0
    for (let row = Math.max(0, Math.floor(v - reach)); row < Math.min(CELLS, v + reach); row++) {
      for (let col = Math.max(0, Math.floor(u - reach)); col < Math.min(CELLS, u + reach); col++) {
        if (Math.hypot(col + 0.5 - u, row + 0.5 - v) > reach) continue
        under++
        const height = heights[row * CELLS + col] as number
        // Below 2 m it is grass, scrub or a tree planted since. Above 25 m it is not a height.
        if (height >= 20 && height <= 250) tall.push(height)
      }
    }
    tall.sort((a, b) => a - b)
    const middle = tall[tall.length >> 1] as number
    const agreed = tall.filter((height) => Math.abs(height - middle) * 3 <= middle)
    // Most of the crown has to agree on it. A square of the 2.5 m survey fills up to
    // four cells: with a fifth, a pylon or a stray echo never decides on its own.
    if (agreed.length < 5 || agreed.length * 2 <= under) return tree
    // Nearer the top than the rim, and never a pole or a pancake for the width it has.
    const top = (agreed[(agreed.length * 3) >> 2] as number) / 10
    return { ...tree, height: Math.max(1.5 * radius, Math.min(4.5 * radius, top)) }
  })
}
