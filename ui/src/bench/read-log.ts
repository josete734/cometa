import type { CsvScale, LogResult } from './decode-log'
import { LOG_BYTES } from './flightlog'

/** One module worker per choice, no worker pool or URL that can outlive
 * the dialog. A change of source interrupts even a synchronous decoder. */
export async function readLog(
  file: File,
  scale: CsvScale | undefined,
  signal: AbortSignal,
  page = 0,
): Promise<LogResult> {
  signal.throwIfAborted()
  if (file.size > LOG_BYTES) return { logs: [], reason: 'size' }
  const worker = new Worker(new URL('./blackbox.worker.ts', import.meta.url), { type: 'module' })
  return new Promise<LogResult>((resolve, reject) => {
    const done = (result?: LogResult) => {
      clearTimeout(timer)
      signal.removeEventListener('abort', abort)
      worker.terminate()
      if (signal.aborted) reject(signal.reason)
      else resolve(result ?? { logs: [], reason: 'read' })
    }
    const abort = () => done()
    const timer = setTimeout(abort, 30000)
    signal.addEventListener('abort', abort, { once: true })
    worker.onmessage = (event: MessageEvent<LogResult>) => done(event.data)
    worker.onmessageerror = abort
    worker.onerror = (error) => {
      error.preventDefault()
      done()
    }
    try {
      worker.postMessage({ file, scale, page })
    } catch {
      done()
    }
  })
}
