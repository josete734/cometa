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

/**
 * Dry pasture seen from above: tussocks that lie over each other, darker between
 * them, on sandy soil full of broken straw. Drawn from dark underneath to light on
 * top, it needs no lamp of its own, and its smaller copies average to plain straw.
 */
export function meadow(side = 2048) {
  const rand = dice(5021)
  const [sheet, ctx] = canvas(side, side)
  const k = side / 1024
  ctx.fillStyle = 'hsl(33,25%,37%)'
  ctx.fillRect(0, 0, side, side)
  /** Whatever crosses an edge comes in through the opposite one. */
  const tiled = (x: number, y: number, r: number, paint: (x: number, y: number) => void) => {
    for (const dx of [-side, 0, side]) {
      for (const dy of [-side, 0, side]) {
        const [u, v] = [x + dx, y + dy]
        if (u > -r && u < side + r && v > -r && v < side + r) paint(u, v)
      }
    }
  }
  for (let i = 0; i < 2600; i++) {
    const r = (0.8 + 4.4 * rand() ** 4) * k
    const tint = `hsl(${28 + 14 * rand()},${10 + 16 * rand()}%,${30 + 36 * rand()}%)`
    const turn = rand() * 3.14
    tiled(rand() * side, rand() * side, r + 2, (x, y) => {
      ctx.fillStyle = 'hsla(28,30%,14%,0.5)'
      ctx.beginPath()
      ctx.ellipse(x - 0.2 * r, y + 0.5 * r, r, r * 0.8, turn, 0, 7)
      ctx.fill()
      ctx.fillStyle = tint
      ctx.beginPath()
      ctx.ellipse(x, y, r, r * 0.72, turn, 0, 7)
      ctx.fill()
    })
  }
  // Strokes of one colour go to the canvas together: thousands of them, one call.
  const pens = new Map<string, Path2D>()
  const stroke = (x: number, y: number, turn: number, n: number, bow: number, pen: string) => {
    const [c, s] = [Math.cos(turn), Math.sin(turn)]
    const path = pens.get(pen) ?? new Path2D()
    pens.set(pen, path)
    path.moveTo(x, y)
    path.quadraticCurveTo(x + c * n * 0.55 - s * bow, y + s * n * 0.55 + c * bow, x + c * n, y + s * n)
  }
  const ink = () => {
    for (const [pen, path] of pens) {
      const [width, tint] = pen.split('|') as [string, string]
      ctx.lineWidth = Number(width) * k
      ctx.strokeStyle = tint
      ctx.stroke(path)
    }
    pens.clear()
  }
  for (let i = 0; i < 9000; i++) {
    const n = (3 + 17 * rand() ** 2) * k
    const light = 22 + 6 * Math.floor(8 * rand())
    const [turn, bow] = [rand() * 6.28, (rand() - 0.5) * 0.3 * n]
    tiled(rand() * side, rand() * side, n, (x, y) => stroke(x, y, turn, n, bow, `0.9|hsl(38,24%,${light}%)`))
  }
  ink()
  for (let i = 0; i < 980; i++) {
    // The wind has laid most of the pasture down the same way.
    const lean = 0.35 + (rand() - 0.5) * 1.5
    const size = (0.5 + 0.85 * rand()) * k
    const fresh = rand() < 0.11
    const pale = rand()
    const blades: [number, number, number, number, string][] = []
    for (let j = 0; j < 36; j++) {
      const layer = j / 36
      const turn = lean + (rand() + rand() + rand() - 1.5) * 1.9 * (1 - 0.35 * layer)
      const light = 19 + 34 * layer ** 0.8 + 11 * pale + 12 * rand()
      const tint = fresh
        ? `hsl(${62 + 18 * rand()},${18 + 14 * rand()}%,${light * 0.68}%)`
        : `hsl(${35 + 11 * rand()},${26 + 18 * rand()}%,${light}%)`
      blades.push([
        turn,
        (22 + 46 * rand()) * size,
        (rand() - 0.5) * 20 * size,
        rand(),
        `${0.7 + 0.8 * rand()}|${tint}`,
      ])
    }
    tiled(rand() * side, rand() * side, 80 * size, (x, y) => {
      ctx.fillStyle = 'hsla(30,32%,12%,0.3)'
      ctx.beginPath()
      ctx.arc(x, y, 17 * size, 0, 7)
      ctx.fill()
      for (const [turn, n, bow, off, pen] of blades) {
        const from = 9 * size * off
        stroke(x + from * Math.cos(turn * 3), y + from * Math.sin(turn * 3), turn, n, bow, pen)
      }
      ink()
    })
  }
  return sheet
}

/**
 * The lie of the pasture, from the hollows of a hand to those of a cart: slope in
 * red and green, height in blue and, in alpha, where it dried first. Seamless.
 */
export function relief(side = 512) {
  const rand = dice(88)
  const fractal = (cells: number, octaves: number, fall: number) => {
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
  const height = fractal(5, 6, 0.62)
  const dry = fractal(2, 5, 0.6)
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
 * Four tufts seen from the side: two of laid straw, one of thin wild oats and one
 * still green at the foot. The same small sheet serves every blade on screen,
 * with no files and no work per frame.
 */
export function grassAtlas() {
  const rand = dice(703)
  const size = 256
  const [sheet, ctx] = canvas(size * 4, size)
  ctx.lineCap = 'round'
  for (let kind = 0; kind < 4; kind++) {
    const oats = kind === 2
    ctx.setTransform(1, 0, 0, 1, kind * size, 0)
    // The stalks meet below ground so there is no straight edge above it.
    const many = oats ? 46 : 120
    for (let i = 0; i < many; i++) {
      const front = i / many
      const start = 128 + (rand() + rand() - 1) * 84
      const lean = (rand() + rand() - 1) * 92 + 10
      const x = Math.max(6, Math.min(250, start + lean))
      const y = oats ? 14 + 110 * rand() : 40 + Math.abs(x - 128) * 0.62 + 120 * rand() ** 1.4
      const green = kind === 3 ? rand() < 0.55 : rand() < 0.08
      const light = 30 + 30 * front + 13 * rand()
      ctx.strokeStyle = green
        ? `hsl(${64 + rand() * 20},${17 + rand() * 13}%,${light * 0.7}%)`
        : `hsl(${36 + rand() * 10},${25 + rand() * 18}%,${light}%)`
      ctx.lineWidth = oats ? 1 + 0.7 * rand() : 1.1 + 1.7 * rand()
      ctx.beginPath()
      ctx.moveTo(start, 256)
      ctx.quadraticCurveTo(start + lean * 0.22, y + (256 - y) * 0.34, x, y)
      ctx.stroke()
      if (oats || rand() < 0.07) {
        for (let j = 0; j < 5; j++) {
          const drop = 6 + 6 * j
          leaf(ctx, x - lean * 0.05 * j, y + drop, 1.1 + (j % 2 ? 1.1 : 0) + 0.3 * rand(), 7, 0.24, '#cdb98a')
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
        ? hsl(84, 10, 40 + 14 * roll())
        : hsl((shrub ? 66 : 80) + 26 * roll(), (shrub ? 22 : 17) + 10 * roll(), light)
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
                ctx.strokeStyle = hsl(74 + 22 * rand(), 21 + 12 * rand(), 12 + 8 * layer + 11 * rand())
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
