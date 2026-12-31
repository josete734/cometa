import { type CsvScale, decodeLog, type LogResult } from './decode-log'
import { LOG_BYTES } from './flightlog'

type Request = File | { file: File; scale?: CsvScale; page?: number }

async function readLog(request: Request): Promise<LogResult> {
  let bytes: Uint8Array
  let scale: CsvScale | undefined
  let page: number | undefined
  try {
    const file = 'file' in request ? request.file : request
    if ('file' in request) {
      scale = request.scale
      page = request.page
    }
    if (file.size > LOG_BYTES) return { logs: [], reason: 'size' }
    bytes = new Uint8Array(await file.arrayBuffer())
  } catch {
    return { logs: [], reason: 'read' }
  }
  return decodeLog(bytes, scale, page)
}

self.onmessage = async ({ data }: MessageEvent<Request>) => {
  self.onmessage = null
  self.postMessage(await readLog(data))
  self.close()
}
