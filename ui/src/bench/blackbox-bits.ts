// What both readers of Betaflight logs need and holds no state. Imports nothing, on purpose.

const degrees = (radians: number) => (radians * 180) / Math.PI

/**
 * Attitude in degrees from `imuQuaternion[0]`, `[1]` and `[2]` exactly as recorded, where 32767 is 1.
 * Betaflight stores them from 2025.12 and leaves w out because it is never negative.
 * Right bank, nose-up and clockwise from north (0 to 360) are positive. Undefined if a value is missing
 * or the three cannot belong to a unit quaternion.
 */
export function attitude(x: number, y: number, z: number) {
  const [i, j, k] = [x / 0x7fff, y / 0x7fff, z / 0x7fff]
  const square = i * i + j * j + k * k
  if (!(square < 1.001)) return
  const w = Math.sqrt(Math.max(0, 1 - square))
  const turn = degrees(Math.atan2(2 * (w * k + i * j), 1 - 2 * (j * j + k * k)))
  return {
    bank: degrees(Math.atan2(2 * (w * i + j * k), 1 - 2 * (i * i + j * j))),
    // The firmware counts nose-down as positive.
    tilt: degrees(Math.asin(Math.max(-1, Math.min(1, 2 * (i * k - w * j))))),
    heading: (360 - turn) % 360,
  }
}

// Field encodings, by their number in the header.
export const SIGNED_VB = 0
export const UNSIGNED_VB = 1
export const NEG_14BIT = 3
export const TAG8_8SVB = 6
export const TAG2_3S32 = 7
export const TAG8_4S16 = 8
export const NO_BYTES = 9

/** Fields packed together: how, and how many. */
export type Block = [encoding: number, size: number]

/** Undefined if a field is packed in a way that Betaflight does not use, or that cannot be told apart. */
export function blocks(encodings: number[]): Block[] | undefined {
  const layout: Block[] = []
  for (let i = 0; i < encodings.length; ) {
    const encoding = encodings[i] ?? -1
    let run = 1
    while (encodings[i + run] === encoding) run++
    let size = 1
    if (encoding === TAG8_8SVB) size = run
    else if (encoding === TAG2_3S32) size = 3
    else if (encoding === TAG8_4S16) size = 4
    else if (![SIGNED_VB, UNSIGNED_VB, NEG_14BIT, NO_BYTES].includes(encoding)) return
    if (run % size || size > 8) return
    layout.push([encoding, size])
    i += size
  }
  return layout
}

const extend = (value: number, bits: number) => (value << (32 - bits)) >> (32 - bits)

/** Reads one flight and never leaves it. Damage sets `bad` and reads as zero. */
export class BitReader {
  readonly bytes: Uint8Array
  readonly end: number
  at: number
  bad = false

  constructor(bytes: Uint8Array, at: number, end: number) {
    this.bytes = bytes
    this.at = at
    this.end = end
  }

  byte() {
    if (this.at < this.end) return this.bytes[this.at++] ?? 0
    this.bad = true
    return 0
  }

  /** 32 bits, seven per byte, low ones first. */
  unsigned() {
    let value = 0
    for (let shift = 0; shift <= 28; shift += 7) {
      const byte = this.byte()
      value |= (byte & 0x7f) << shift
      if (byte < (shift === 28 ? 0x10 : 0x80)) return value >>> 0
    }
    this.bad = true
    return 0
  }

  signed() {
    const value = this.unsigned()
    return (value >>> 1) ^ -(value & 1)
  }

  fields(layout: Block[], out: number[]) {
    let i = 0
    for (const [encoding, size] of layout) {
      switch (encoding) {
        case SIGNED_VB:
          out[i] = this.signed()
          break
        case UNSIGNED_VB:
          out[i] = this.unsigned()
          break
        case NEG_14BIT: {
          const value = this.unsigned()
          if (value >= 1 << 14) this.bad = true
          out[i] = -extend(value, 14)
          break
        }
        case TAG8_8SVB: {
          // One bit per field that changed. A field on its own goes without it.
          const changed = size > 1 ? this.byte() : 1
          if (changed >> size) this.bad = true
          for (let k = 0; k < size; k++) out[i + k] = (changed >> k) & 1 ? this.signed() : 0
          break
        }
        case TAG2_3S32:
          this.three(out, i)
          break
        case TAG8_4S16:
          this.four(out, i)
          break
        default:
          out[i] = 0
      }
      i += size
    }
  }

  /** Two, four or six bits each, or one to four bytes each with the low one first. */
  private three(out: number[], i: number) {
    const lead = this.byte()
    switch (lead >> 6) {
      case 0:
        for (let k = 0; k < 3; k++) out[i + k] = extend(lead >> (4 - 2 * k), 2)
        break
      case 1: {
        const next = this.byte()
        out[i] = extend(lead, 4)
        out[i + 1] = extend(next >> 4, 4)
        out[i + 2] = extend(next, 4)
        break
      }
      case 2:
        out[i] = extend(lead, 6)
        out[i + 1] = extend(this.byte(), 6)
        out[i + 2] = extend(this.byte(), 6)
        break
      default:
        for (let k = 0; k < 3; k++) {
          const bits = 8 * (((lead >> (2 * k)) & 3) + 1)
          let value = 0
          for (let shift = 0; shift < bits; shift += 8) value |= this.byte() << shift
          out[i + k] = extend(value, bits)
        }
    }
  }

  /** Nothing, four, eight or sixteen bits each, high ones first and running across bytes. */
  private four(out: number[], i: number) {
    const widths = this.byte()
    let pool = 0
    let held = 0
    for (let k = 0; k < 4; k++) {
      const bits = [0, 4, 8, 16][(widths >> (2 * k)) & 3] ?? 0
      for (; held < bits; held += 8) pool = (pool << 8) | this.byte()
      held -= bits
      out[i + k] = bits && extend(pool >> held, bits)
    }
  }
}
