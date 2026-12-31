import type { Assets } from './scene'

/** Textures generated once per context. Every retry gets the same litter and foliage. */
export function dice(seed: number) {
  let bits = seed
  return () => {
    bits = (Math.imul(bits, 1664525) + 1013904223) >>> 0
    return bits / 4294967296
  }
}

/**
 * Seamless granular material. The channels are independent, mip-filtered layers:
 * grit, the relief of stones, dry stems, and a coarse mineral grain. The top of
 * the texture faces south, like increasing y on the aerial photo is south.
 */
export function groundDetail(side = 512) {
  const rand = dice(146)
  const data = new Uint8Array(side * side * 4)
  for (let i = 0; i < data.length; i += 4) {
    data[i] = rand() * 255
    data[i + 1] = 128
    data[i + 2] = 128
    data[i + 3] = rand() * 255
  }
  const at = (x: number, y: number) => (((y + side) % side) * side + ((x + side) % side)) * 4
  // Spare patches of small stones. The side facing the sun catches a highlight
  // and a little dust in the lee of each stone anchors it to the path.
  for (let i = 0; i < side * 7; i++) {
    const x = rand() * side
    const y = rand() * side
    const a = 0.8 + rand() ** 3 * 4
    const b = a * (0.45 + rand() * 0.42)
    const angle = rand() * Math.PI
    const c = Math.cos(angle)
    const s = Math.sin(angle)
    const shade = 110 + rand() * 78
    const radius = Math.ceil(1.6 * a)
    for (let j = Math.floor(y) - radius; j <= y + radius; j++) {
      for (let k = Math.floor(x) - radius; k <= x + radius; k++) {
        const u = ((k - x) * c - (j - y) * s) / a
        const v = ((k - x) * s + (j - y) * c) / b
        const r2 = u * u + v * v
        const edge = 0.32 * (k - x) + 0.9 * (j - y)
        const offset = at(k, j) + 1
        if (r2 < 1) data[offset] = Math.max(12, Math.min(255, shade + (edge * 95) / a + rand() * 26))
        else if (r2 < 1.95 && edge < 0) data[offset] = 35 + (r2 - 1) * 92
      }
    }
  }
  // Bits of straw left on the bare patches between clumps.
  for (let i = 0; i < side * 5; i++) {
    const x = rand() * side
    const y = rand() * side
    const angle = rand() * Math.PI * 2
    const n = 3 + rand() ** 2 * 17
    const tint = 92 + rand() * 161
    for (let k = 0; k < n; k++) {
      const col = Math.round(x + k * Math.cos(angle))
      const row = Math.round(y + k * Math.sin(angle))
      data[at(col, row - 1) + 2] = 62
      data[at(col, row) + 2] = tint
    }
  }
  return data
}

/** Metres covered by one tile of each ground texture. The shader divides by them. */
export const MEADOW_M = 2.9
export const RELIEF_M = 11.7
export const BARK_M = 0.8

/**
 * Dry pasture seen from above, a millimetre and a half to the texel: sandy soil, broken
 * straw and swaths that the wind has laid down. Alpha is how high each thing lies, and
 * whatever is higher towards the sun shades it. Its smaller copies average to plain straw.
 */
export function meadow(side = 2048) {
  const rand = dice(5021)
  const data = new Uint8Array(side * side * 4)
  // Whatever crosses an edge comes in through the opposite one: the side is a power of two.
  const wrap = side - 1
  for (let i = 0, bits = 1; i < data.length; i += 4) {
    // The same dice in whole numbers: four million throws.
    bits = (Math.imul(bits, 1664525) + 1013904223) | 0
    const grain = bits >>> 24
    data[i] = 108 + 0.155 * grain
    data[i + 1] = 93 + 0.134 * grain
    data[i + 2] = 75 + 0.107 * grain
    data[i + 3] = 0.12 * grain
  }
  /** Covers part of a texel, unless something higher is already there. */
  const paint = (at: number, cover: number, r: number, g: number, b: number, high: number) => {
    if ((data[at + 3] as number) > high) return
    const rest = 1 - cover
    data[at] = (data[at] as number) * rest + r * cover
    data[at + 1] = (data[at + 1] as number) * rest + g * cover
    data[at + 2] = (data[at + 2] as number) * rest + b * cover
    if (cover > 0.5) data[at + 3] = high
  }
  /** A shallow bow that thins out towards the tip. `low` is the height of its ends and `high` that of its middle. */
  const straw = (
    turn: number,
    long: number,
    wide: number,
    low: number,
    high: number,
    light: number,
    warm: number,
  ) => {
    const x = rand() * side
    const y = rand() * side
    lay(x, y, turn, long, wide, low, high, light, warm)
  }
  const lay = (
    x: number,
    y: number,
    turn: number,
    long: number,
    wide: number,
    low: number,
    high: number,
    light: number,
    warm: number,
  ) => {
    const dx = Math.cos(turn) * long
    const dy = Math.sin(turn) * long
    const lying = Math.abs(dx) > Math.abs(dy)
    const run = lying ? dx : dy
    const rise = lying ? dy : dx
    const bow = (rand() - 0.5) * 0.3 * long
    const [r, g, b] = [200 * light, (188 - 12 * warm) * light, (160 - 42 * warm) * light]
    const n = Math.ceil(Math.abs(run)) || 1
    for (let i = 0; i <= n; i++) {
      const t = i / n
      const arch = 4 * t * (1 - t)
      const middle = (lying ? y : x) + rise * t + bow * arch
      const along = Math.floor((lying ? x : y) + run * t) & wrap
      const half = 0.5 * wide * (1 - 0.6 * t)
      const top = low + (high - low) * arch
      const end = middle + half + 0.5
      for (let p = Math.ceil(middle - half - 0.5); p < end; p++) {
        const at = 4 * (lying ? (p & wrap) * side + along : along * side + (p & wrap))
        paint(at, Math.min(1, half + 0.5 - Math.abs(p - middle)), r, g, b, top)
      }
    }
  }
  const many = (side / 2048) ** 2
  for (let i = 0; i < 4200 * many; i++) {
    // Pebbles, brighter on the side of the sun.
    const [x, y, r, flat, tone] = [
      rand() * side,
      rand() * side,
      1 + 7 * rand() ** 5,
      0.55 + 0.4 * rand(),
      0.8 + 0.4 * rand(),
    ]
    for (let j = Math.floor(-r); j <= r; j++) {
      for (let k = Math.floor(-r); k <= r; k++) {
        const d = Math.sqrt((k / r) ** 2 + (j / (r * flat)) ** 2)
        const light = tone * (1 - (0.28 * j) / r)
        if (d < 1)
          paint(
            4 * (((y + j) & wrap) * side + ((x + k) & wrap)),
            Math.min(1, (1 - d) * r),
            146 * light,
            136 * light,
            121 * light,
            60 - 28 * d,
          )
      }
    }
  }
  // Broken straw all over, then swaths and clumps, then what the wind left on top.
  for (let i = 0; i < 52000 * many; i++) {
    straw(
      6.28 * rand(),
      6 + 40 * rand() ** 2,
      0.7 + 0.8 * rand(),
      24,
      34 + 60 * rand(),
      0.55 + 0.5 * rand(),
      rand(),
    )
  }
  for (let i = 0; i < 960 * many; i++) {
    const [x, y, age, size] = [rand() * side, rand() * side, rand(), 0.55 + 0.65 * rand()]
    const [lean, clump, green] = [0.4 + (rand() + rand() - 1) * 1.7, i % 4 === 0, rand() < 0.05]
    const tuft = rand() < (clump ? 0.15 : 0.3)
    // A clump is a hand or two across, and shades the ground north of it.
    const r = clump ? Math.round(80 * size) : -1
    for (let j = -r; j <= r; j++) {
      const row = ((y + j + 0.6 * r) & wrap) * side
      for (let k = -r; k <= r; k++) {
        const left = 1 - 0.29 * (1 - (j * j + k * k) / (r * r))
        if (left >= 1) continue
        const at = 4 * (row + ((x + k - 0.2 * r) & wrap))
        data[at] = (data[at] as number) * left
        data[at + 1] = (data[at + 1] as number) * left
        data[at + 2] = (data[at + 2] as number) * left
      }
    }
    for (let j = clump ? 84 : 26; j > 0; j--) {
      const off = 6.28 * rand()
      const out = (clump ? 58 : tuft ? 12 : 46) * size * Math.sqrt(rand())
      const turn = tuft ? off + 0.5 * Math.sin(lean - off) : lean + (rand() + rand() + rand() - 1.5) * 1.6
      const light = 0.6 + 0.28 * age + 0.3 * rand()
      lay(
        x + out * Math.cos(off),
        y + out * Math.sin(off),
        turn,
        (22 + 80 * rand()) * size,
        0.8 + 1.1 * rand(),
        40 + 50 * rand(),
        80 + 120 * rand(),
        green ? 0.7 * light : light,
        green ? 1.4 : 0.3 + 0.7 * rand(),
      )
    }
  }
  for (let i = 0; i < 3000 * many; i++) {
    straw(
      6.28 * rand(),
      26 + 90 * rand(),
      0.8 + 0.9 * rand(),
      110,
      150 + 105 * rand(),
      0.86 + 0.2 * rand(),
      0.7 * rand(),
    )
  }
  // Rows go north, and the sun is in the south, a little to the east.
  for (let y = 0; y < side; y++) {
    const near = ((y - 3) & wrap) * side
    const far = ((y - 7) & wrap) * side
    for (let x = 0; x < side; x++) {
      const at = 4 * (y * side + x)
      const own = data[at + 3] as number
      const close = (data[4 * (near + ((x + 1) & wrap)) + 3] as number) - own - 16
      const away = (data[4 * (far + ((x + 3) & wrap)) + 3] as number) - own - 40
      const light = 1 - 0.0024 * (Math.max(close, 0) + Math.max(away, 0))
      if (light === 1) continue
      const left = Math.max(light, 0.5)
      data[at] = (data[at] as number) * left
      data[at + 1] = (data[at + 1] as number) * left
      data[at + 2] = (data[at + 2] as number) * left
    }
  }
  return data
}

/** Seamless noise around zero: as many cells to a side as it is told, and then octaves twice as fine. */
function fractal(rand: () => number, side: number, cells: number, octaves: number, fall: number) {
  const sum = new Float32Array(side * side)
  for (let o = 0, n = cells, a = 1; o < octaves; o++, n *= 2, a *= fall) {
    const grid = Float32Array.from({ length: n * n }, rand)
    const at = (i: number, j: number) => grid[(j % n) * n + (i % n)] as number
    for (let y = 0; y < side; y++) {
      const v = (y * n) / side
      const j = Math.floor(v)
      const fy = v - j
      const sy = fy * fy * (3 - 2 * fy)
      for (let x = 0; x < side; x++) {
        const u = (x * n) / side
        const i = Math.floor(u)
        const fx = u - i
        const sx = fx * fx * (3 - 2 * fx)
        const top = at(i, j) + (at(i + 1, j) - at(i, j)) * sx
        const low = at(i, j + 1) + (at(i + 1, j + 1) - at(i, j + 1)) * sx
        sum[y * side + x] = (sum[y * side + x] as number) + a * (top + (low - top) * sy - 0.5)
      }
    }
  }
  return sum
}

/**
 * Holm oak bark: rough plates a finger wide and longer than that up the trunk, with dark
 * cracks between them and their upper edges in the light. Rows go up. One channel, seamless.
 */
export function bark(side = 512) {
  const rand = dice(417)
  const [across, up] = [54, 17]
  // Where each plate is, and how light.
  const plates = Float32Array.from({ length: 3 * across * up }, rand)
  const rough = fractal(rand, side, 6, 7, 0.72)
  const high = new Float32Array(side * side)
  const tone = new Float32Array(side * side)
  for (let y = 0; y < side; y++) {
    for (let x = 0; x < side; x++) {
      const bent = rough[y * side + x] as number
      const u = (across * x) / side + 0.95 * bent
      const v = (up * y) / side - 0.45 * bent
      const i = Math.floor(u)
      const j = Math.floor(v)
      let first = 9
      let second = 9
      for (let b = j - 1; b <= j + 1; b++) {
        for (let a = i - 1; a <= i + 1; a++) {
          const k = 3 * (((b + up) % up) * across + ((a + across) % across))
          const d = (a + (plates[k] as number) - u) ** 2 + (b + (plates[k + 1] as number) - v) ** 2
          if (d < first) {
            second = first
            first = d
            tone[y * side + x] = 0.78 + 0.34 * (plates[k + 2] as number)
          } else if (d < second) second = d
        }
      }
      const edge = Math.min(1, (Math.sqrt(second) - Math.sqrt(first)) / 0.34)
      high[y * side + x] = edge * (2 - edge) + 0.95 * bent
    }
  }
  const data = new Uint8Array(side * side)
  for (let y = 0; y < side; y++) {
    const above = ((y + 1) % side) * side
    const below = ((y - 1 + side) % side) * side
    for (let x = 0; x < side; x++) {
      const at = y * side + x
      const lit = 1 + 0.9 * ((high[below + x] as number) - (high[above + x] as number))
      const light = (tone[at] as number) * lit * (0.2 + 0.55 * (high[at] as number))
      data[at] = 255 * Math.max(0.04, Math.min(1, light))
    }
  }
  return data
}

/**
 * The lie of the pasture, from the hollows of a hand to those of a cart: slope in
 * red and green, height in blue and, in alpha, where it dried first. Seamless.
 */
export function relief(side = 512) {
  const rand = dice(88)
  const height = fractal(rand, side, 5, 6, 0.62)
  const dry = fractal(rand, side, 2, 5, 0.6)
  const data = new Uint8Array(side * side * 4)
  const byte = (v: number) => Math.max(0, Math.min(255, Math.round(127.5 + 127.5 * v)))
  const h = (x: number, y: number) => height[((y + side) % side) * side + ((x + side) % side)] as number
  for (let y = 0; y < side; y++) {
    for (let x = 0; x < side; x++) {
      const at = (y * side + x) * 4
      data[at] = byte((h(x - 1, y) - h(x + 1, y)) * 3.1)
      data[at + 1] = byte((h(x, y - 1) - h(x, y + 1)) * 3.1)
      data[at + 2] = byte(h(x, y) * 0.95)
      data[at + 3] = byte((dry[y * side + x] as number) * 1.15)
    }
  }
  return data
}

/**
 * Dry grass seen from the side: a low fringe as wide as its quarter, a tuft of fescue, one
 * of thin wild oats and one still green at the foot. The same small sheet serves every
 * blade on screen, with no files and no work per frame.
 */
export function grassAtlas() {
  const rand = dice(703)
  const size = 512
  const straw = (light: number, warm: number) =>
    `rgb(${206 * light},${(192 - 14 * warm) * light},${(150 - 34 * warm) * light})`
  const [sheet, ctx] = canvas(size * 4, size)
  for (let kind = 0; kind < 4; kind++) {
    const low = kind === 0
    const oats = kind === 2
    ctx.setTransform(1, 0, 0, 1, kind * size, 0)
    const many = low ? 116 : oats ? 46 : 130
    for (let i = 0; i < many; i++) {
      const front = i / many
      // They fan out from a round foot: seen from above, the blades behind start higher.
      const foot = low ? 20 + 472 * rand() : 256 + (rand() + rand() - 1) * (oats ? 90 : 84)
      const ground = size - (1 - front) * (low ? 90 : 34) * rand()
      const lean = (rand() + rand() - 1) * (low ? 95 : oats ? 150 : 260) + (low ? 0 : 0.9 * (foot - 256))
      const x = Math.max(10, Math.min(size - 10, foot + lean))
      const tall = oats ? 260 + 220 * rand() : low ? 90 + 400 * rand() ** 2.2 : 120 + 370 * rand() ** 1.5
      // A long blade bends over under its own weight.
      const droop = oats ? 0 : rand() ** 2 * Math.abs(lean) * 0.7
      const wide = oats ? 2.2 : 2.6 + 2.8 * rand()
      const fresh = rand() < (kind === 3 ? 0.4 : 0.03)
      // Scaled, not whitened: a lighter blade keeps the colour of straw.
      const light = 0.62 + 0.24 * front + 0.24 * rand()
      const warm = rand()
      const dead = straw(light, warm)
      const tint = ctx.createLinearGradient(0, ground, 0, size - tall)
      tint.addColorStop(0, fresh ? `rgb(${124 * light},${132 * light},${82 * light})` : dead)
      tint.addColorStop(fresh ? 0.75 : 0, dead)
      ctx.fillStyle = tint
      ctx.beginPath()
      ctx.moveTo(foot - wide / 2, ground)
      const [bx, by] = [foot + lean * 0.3, size - tall - droop]
      ctx.quadraticCurveTo(bx - wide * 0.4, by, x, size - tall + droop)
      ctx.quadraticCurveTo(bx + wide * 0.4, by, foot + wide / 2, ground)
      ctx.fill()
      if (oats) {
        // Husks hang from the last hand of the stem.
        for (let j = 0; j < 6; j++) {
          const down = (0.05 + 0.055 * j) * tall
          const side = j % 2 ? 1 : -1
          leaf(
            ctx,
            x - (lean * 1.4 * down) / tall + side * (3 + 5 * rand()),
            size - tall + down,
            1.57 - side * 0.35,
            9 + 5 * rand(),
            0.17,
            straw(0.92 + 0.14 * rand(), 0.4),
          )
        }
      }
    }
  }
  return sheet
}

function canvas(width: number, height: number) {
  const sheet = document.createElement('canvas')
  sheet.width = width
  sheet.height = height
  const ctx = sheet.getContext('2d', { willReadFrequently: true })
  if (!ctx) throw new Error('canvas')
  return [sheet, ctx] as const
}

type Ctx = CanvasRenderingContext2D

function leaf(ctx: Ctx, x: number, y: number, angle: number, length: number, wide: number, tint: string) {
  const [c, s] = [Math.cos(angle) * length, Math.sin(angle) * length]
  // Along the leaf and across it, both in fractions of its length.
  const at = (u: number, v: number) => [x + c * u - s * v, y + s * u + c * v] as const
  ctx.fillStyle = tint
  ctx.beginPath()
  ctx.moveTo(x, y)
  ctx.bezierCurveTo(...at(0.28, -wide), ...at(0.8, -wide * 0.8), ...at(1, 0))
  ctx.bezierCurveTo(...at(0.8, wide * 0.8), ...at(0.28, wide), x, y)
  ctx.fill()
}

/**
 * One metre of crown in each quarter: two sprays of holm oak, whose leaves are
 * small, dark and grey underneath, one of stone pine needles and one of rockrose.
 */
export function crownSprays() {
  const rand = dice(1733)
  const cell = 512
  const [sheet, ctx] = canvas(cell * 2, cell * 2)
  const hsl = (h: number, s: number, l: number) => `hsl(${h},${s}%,${l}%)`
  for (let kind = 0; kind < 4; kind++) {
    const [x0, y0] = [(kind & 1) * cell + cell / 2, (kind >> 1) * cell + cell / 2]
    const twig = (x: number, y: number, tx: number, ty: number, width: number) => {
      ctx.beginPath()
      ctx.moveTo(x0 + x, y0 + y)
      ctx.lineTo(x0 + tx, y0 + ty)
      ctx.lineWidth = width
      ctx.strokeStyle = hsl(32, 14, 15)
      ctx.stroke()
    }
    const shrub = kind === 3
    const foliage = (x: number, y: number, turn: number, layer: number, roll: () => number) => {
      const n = shrub ? 12 + 11 * roll() : 18 + 12 * roll()
      const light = shrub ? 14 + 6 * layer + 12 * roll() : 7 + 6 * layer + 12 * roll()
      // The leaves of a holm oak are glossy above and grey felt underneath.
      const glint = layer === 2 && roll() < 0.2
      const tint = glint
        ? hsl(82, 8, 40 + 14 * roll())
        : hsl((shrub ? 62 : 72) + 26 * roll(), (shrub ? 17 : 12) + 9 * roll(), light)
      leaf(ctx, x0 + x, y0 + y, turn, n, shrub ? 0.2 : 0.29, tint)
    }
    // Shaded leaves behind, sunlit ones in front: the depth of a spray is painted in.
    for (let layer = 0; layer < 3; layer++) {
      const boughs = 8 - layer
      for (let i = 0; i < boughs; i++) {
        const angle = (6.2832 * (i + 0.9 * rand())) / boughs + layer
        const length = (118 + 116 * rand()) * (1 - 0.07 * layer)
        const [dx, dy] = [Math.cos(angle), Math.sin(angle)]
        if (layer) twig(0, 0, dx * length * 0.9, dy * length * 0.9, 2.4 - 0.5 * layer)
        for (let j = 0; j < 4; j++) {
          const from = length * (0.22 + 0.2 * j + 0.1 * rand())
          const bend = angle + (j % 2 ? 1 : -1) * (0.45 + 0.5 * rand())
          const reach = Math.min(length * (0.52 - 0.07 * j), 236 - from)
          const [sx, sy] = [dx * from, dy * from]
          const [ex, ey] = [Math.cos(bend) * reach, Math.sin(bend) * reach]
          if (layer) twig(sx, sy, sx + ex, sy + ey, 1.3)
          if (kind === 2) {
            // Needles in tufts of a hand's breadth at the end of each shoot.
            for (const k of [0.45, 0.75, 1]) {
              const [cx, cy] = [x0 + sx + ex * k, y0 + sy + ey * k]
              for (let q = 0; q < 34; q++) {
                const turn = bend + (rand() + rand() - 1) * 1.9
                const n = 24 + 32 * rand()
                ctx.beginPath()
                ctx.moveTo(cx, cy)
                ctx.lineTo(cx + Math.cos(turn) * n, cy + Math.sin(turn) * n)
                ctx.lineWidth = 1.5
                ctx.strokeStyle = hsl(72 + 22 * rand(), 17 + 11 * rand(), 12 + 8 * layer + 11 * rand())
                ctx.stroke()
              }
            }
            continue
          }
          const many = shrub ? 17 : 12
          for (let k = 0; k < many; k++) {
            const t = (k + rand()) / many
            const turn = bend + (k % 2 ? 1 : -1) * (0.35 + 0.95 * rand())
            foliage(sx + ex * t, sy + ey * t, turn, layer, rand)
          }
        }
      }
    }
    // The middle has leaves as well: bare, its boughs are the ribs of an umbrella.
    const roll = dice(kind + 1)
    for (let k = 0; kind !== 2 && k < 40; k++) {
      const [at, off, turn] = [6.2832 * roll(), 32 * Math.sqrt(roll()), 6.2832 * roll()]
      const [x, y] = [Math.cos(at) * off - 12 * Math.cos(turn), Math.sin(at) * off - 12 * Math.sin(turn)]
      foliage(x, y, turn, 1 + (k & 1), roll)
    }
  }
  return sheet
}

/** Red is the open shade under the canopy, green the much smaller contact
 * shadow of the trunk. Coordinates have origin at home, north towards +y. */
export function canopy(trees: Assets['trees'], half: number, side = 1024) {
  const data = new Uint8Array(side * side * 2)
  const metre = side / (2 * half)
  for (const { stand } of trees) {
    for (let i = 0; i < stand.length; i += 8) {
      const x = side / 2 + (stand[i] as number) * metre
      const y = side / 2 + (stand[i + 1] as number) * metre
      const r = (stand[i + 4] as number) * 1.36 * metre
      const root = Math.max(1.45, (stand[i + 5] as number) * 3.2 * metre)
      for (let j = Math.max(0, Math.floor(y - r)); j < Math.min(y + r, side); j++) {
        for (let k = Math.max(0, Math.floor(x - r)); k < Math.min(x + r, side); k++) {
          const d2 = (j + 0.5 - y) ** 2 + (k + 0.5 - x) ** 2
          if (d2 >= r * r) continue
          const at = 2 * (j * side + k)
          data[at] = Math.max(data[at] as number, 233 * (1 - d2 / (r * r)) ** 1.5)
          data[at + 1] = Math.max(data[at + 1] as number, 255 * Math.exp(-d2 / (root * root)))
        }
      }
    }
  }
  return data
}
