import { decodeBinary } from './blackbox-binary'
import { type CsvScale, decodeCsvFile } from './blackbox-csv'
import { type DecodedLog, LOG_BYTES, LOG_SESSIONS } from './flightlog'

export type { CsvScale }
export type LogResult = {
  logs: DecodedLog[]
  reason?: 'size' | 'read' | 'format'
  needsScale?: boolean
  /** Zero-based page of original recordings, including those we couldn't decode. */
  page?: number
  total?: number
}

export interface SessionPage {
  /** Count the next recording and decide whether to decode its measurements. */
  next(): boolean
  /** Remember its position only if the recording produced a usable log. */
  keep(): void
}

const SIGNATURE = 'H Product:Blackbox'
const BLOCK = 64 * 1024

// A flash dump can start with padding or a partial flight. Once we see a
// recorder header, never interpret any of the stream as a table of text.
function hasBinaryHeader(bytes: Uint8Array) {
  const decoder = new TextDecoder('latin1')
  // Overlap by one partial signature so a header can straddle two blocks.
  for (let offset = 0; offset < bytes.length; offset += BLOCK) {
    const block = bytes.subarray(offset, offset + BLOCK + SIGNATURE.length - 1)
    if (decoder.decode(block).includes(SIGNATURE)) return true
  }
  return false
}

export function decodeLog(bytes: Uint8Array, scale?: CsvScale, page = 0): LogResult {
  if (bytes.byteLength > LOG_BYTES) return { logs: [], reason: 'size' }
  if (!Number.isSafeInteger(page) || page < 0 || page > bytes.length) return { logs: [], reason: 'format' }
  try {
    const binary = hasBinaryHeader(bytes)
    const utf16 = (bytes[0] === 0xff && bytes[1] === 0xfe) || (bytes[0] === 0xfe && bytes[1] === 0xff)
    if (!binary && !utf16 && bytes.includes(0)) return { logs: [], reason: 'format' }
    const offset = page * LOG_SESSIONS
    const ordinals: number[] = []
    let total = 0
    const selection: SessionPage = {
      next() {
        total++
        return total > offset && total <= offset + LOG_SESSIONS
      },
      keep() {
        ordinals.push(total)
      },
    }
    const result: LogResult = binary
      ? { logs: decodeBinary(bytes, selection).slice(0, LOG_SESSIONS) }
      : decodeCsvFile(bytes, scale, selection)
    if (page > 0 && offset >= total) return { logs: [], reason: 'format' }
    if (total > 1) {
      result.page = page
      result.total = total
      for (const [index, log] of result.logs.entries()) log.ordinal = ordinals[index]
      return result
    }
    if (result.logs.length || result.needsScale) return result
  } catch {
    // Never forward a decoder exception. It may contain bytes from the file.
  }
  return { logs: [], reason: 'format' }
}
