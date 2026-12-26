/** Metres from home: farther crowns are not worth their triangles. */
const RANGE = 850
/** Pixels to each side of the window whose mean a crown has to stand out from. */
const WINDOW = 12
// How dark a crown is (8-bit luminance): below its surroundings, by a share of them for shaded slopes and bright
// valleys alike, and never paler than LEAF, or the shore of a pale field would read as trees.
const DROP = 14
const SHARE = 0.13
const LEAF = 108
/** Closed canopy is its own surroundings: anything this dark is leaves whatever the mean says. */
const SHADE = 82

/**
 * Crowns the simulator does not know, read off the aerial photo itself.
 * shortcut: scenery only, a drone flies through them; move this to the core if anybody plays that far from the H.
 */
export function forest(
  pixels: Uint8ClampedArray,
  width: number,
  height: number,
  xform: readonly number[],
  inner: { west: number; east: number; south: number; north: number },
  limit = 26000,
): Float32Array {
  const [homeU = 0, homeV = 0, perE = 1, perN = 1] = xform
  const metre = 1 / (width * perE)
  const score = darkness(pixels, width, height)

  // Peaks claim their place first, the darkest ahead; then a coarser sweep closes the gaps of continuous canopy.
  const peaks: number[][] = Array.from({ length: 256 }, () => [])
  const fill: number[] = []
  for (let y = 1; y < height - 1; y++)
    for (let x = 1; x < width - 1; x++) {
      const i = y * width + x
      const s = score[i] as number
      if (s <= 0) continue
      // Ties go to the first pixel in reading order.
      if (
        s > (score[i - width - 1] as number) &&
        s > (score[i - width] as number) &&
        s > (score[i - width + 1] as number) &&
        s > (score[i - 1] as number) &&
        s >= (score[i + 1] as number) &&
        s >= (score[i + width - 1] as number) &&
        s >= (score[i + width] as number) &&
        s >= (score[i + width + 1] as number)
      )
        peaks[Math.min(255, (s / 9) | 0)]?.push(i)
      else if (x % 3 === 0 && y % 3 === 0) fill.push(i)
    }

  // One bucket is as wide as the farthest two crowns can push each other.
  const cell = 7
  const columns = Math.ceil((width * metre) / cell) + 2
  const last = new Int32Array(columns * (Math.ceil(height / (width * perN * cell)) + 2)).fill(-1)
  const before: number[] = []
  const found: number[] = []
  const order: number[] = []
  // Pixels of blob on from i in one direction; 7 are already the widest crown.
  const run = (i: number, step: number) => {
    let k = 1
    while (k < 7 && (score[i + k * step] as number) > 0) k++
    return k - 1
  }
  const take = (i: number) => {
    let x = i % width
    let y = (i - x) / width
    if (Math.hypot(((x + 0.5) / width - homeU) / perE, (homeV - (y + 0.5) / height) / perN) > RANGE) return

    // The darkest pixel is off centre: move to the middle of the blob before measuring it.
    x += (run(i, 1) - run(i, -1)) >> 1
    y += (run(i, width) - run(i, -width)) >> 1
    const j = y * width + x
    const e = ((x + 0.5) / width - homeU) / perE
    const n = (homeV - (y + 0.5) / height) / perN
    if (e > inner.west && e < inner.east && n > inner.south && n < inner.north) return

    // Half the width of the blob along its two narrower axes, so a row of touching crowns stays a row.
    const a = run(j, 1) + run(j, -1) + 1
    const b = run(j, width) + run(j, -width) + 1
    const c = (run(j, width + 1) + run(j, -width - 1) + 1) * Math.SQRT2
    const d = (run(j, width - 1) + run(j, 1 - width) + 1) * Math.SQRT2
    const low = Math.min(a, b, c, d)
    const next = Math.min(Math.max(a, b), Math.max(c, d), Math.max(Math.min(a, b), Math.min(c, d)))
    const radius = Math.min(5, Math.max(1.3, ((low + next) / 4) * metre))

    const column = Math.floor((x * metre) / cell) + 1
    const row = Math.floor(y / (width * perN) / cell) + 1
    for (let r = row - 1; r <= row + 1; r++)
      for (let c = column - 1; c <= column + 1; c++)
        for (let k = last[r * columns + c] as number; k >= 0; k = before[k / 4] as number) {
          // Crowns may share a third of their radii, no more.
          const near = (radius + (found[k + 2] as number)) * (2 / 3)
          if ((e - (found[k] as number)) ** 2 + (n - (found[k + 1] as number)) ** 2 < near * near) return
        }
    before.push(last[row * columns + column] as number)
    last[row * columns + column] = found.length
    order.push(found.length)
    // The same spot always grows the same tree.
    found.push(e, n, radius, (Math.imul(x, 0x9e3779b1) ^ Math.imul(y + 1, 0x85ebca6b)) >>> 8)
  }
  for (let s = 255; s >= 0; s--) for (const i of peaks[s] as number[]) take(i)
  for (const i of fill) take(i)

  const away = (k: number) => (found[k] as number) ** 2 + (found[k + 1] as number) ** 2
  order.sort((a, b) => away(a) - away(b))
  const count = Math.min(limit, order.length)
  const trees = new Float32Array(count * 4)
  for (let t = 0; t < count; t++) {
    const k = order[t] as number
    trees.set(
      [
        found[k] as number,
        found[k + 1] as number,
        found[k + 2] as number,
        (found[k + 3] as number) / 2 ** 24,
      ],
      t * 4,
    )
  }
  return trees
}

/** How far past crown dark each pixel is, summed over 3×3; zero or less is ground. */
function darkness(pixels: Uint8ClampedArray, width: number, height: number): Int16Array {
  const light = new Uint8Array(width * height)
  for (let i = 0; i < light.length; i++)
    light[i] =
      (77 * (pixels[i * 4] as number) +
        150 * (pixels[i * 4 + 1] as number) +
        29 * (pixels[i * 4 + 2] as number)) >>
      8

  // The local mean from running sums: one column total per x, slid down the photo, then across.
  const raw = new Int16Array(width * height)
  const column = new Int32Array(width)
  for (let y = -WINDOW; y < height; y++) {
    const enter = y + WINDOW
    const leave = y - WINDOW - 1
    if (enter < height) add(enter, 1)
    if (leave >= 0) add(leave, -1)
    if (y < 0) continue
    const tall = Math.min(height - 1, enter) - Math.max(0, y - WINDOW) + 1
    let sum = 0
    let wide = 0
    let share = 0
    for (let x = -WINDOW; x < width; x++) {
      if (x + WINDOW < width) {
        sum += column[x + WINDOW] as number
        wide++
        share = 1 / (wide * tall)
      }
      if (x - WINDOW - 1 >= 0) {
        sum -= column[x - WINDOW - 1] as number
        wide--
        share = 1 / (wide * tall)
      }
      if (x < 0) continue
      const mean = sum * share
      const i = y * width + x
      raw[i] = Math.max(Math.min(LEAF, mean - Math.max(DROP, mean * SHARE)), SHADE) - (light[i] as number)
    }
  }
  function add(y: number, sign: number) {
    for (let x = 0; x < width; x++)
      column[x] = (column[x] as number) + sign * (light[y * width + x] as number)
  }

  // Across, then down.
  const across = new Int16Array(width * height)
  for (let i = 1; i < across.length - 1; i++)
    across[i] = (raw[i - 1] as number) + (raw[i] as number) + (raw[i + 1] as number)
  const score = new Int16Array(width * height)
  for (let i = width + 1; i < score.length - width - 1; i++)
    score[i] = (across[i - width] as number) + (across[i] as number) + (across[i + width] as number)
  return score
}
