import { afterEach, expect, it, vi } from 'vitest'
import { decodeLog, type LogResult } from '../src/bench/decode-log'
import { type DecodedLog, LOG_BYTES, LOG_SESSIONS } from '../src/bench/flightlog'
import { readLog } from '../src/bench/read-log'

const binary = vi.hoisted(() => vi.fn<(bytes: Uint8Array) => DecodedLog[]>(() => []))
vi.mock('../src/bench/blackbox-binary', () => ({ decodeBinary: binary }))

const csv =
  '"Product","Blackbox flight data recorder"\n"firmwareVersion","4.5.3"\n"blackbox_high_resolution",0\ntime (us),rcCommand[0]\n0,250\n20000,0\n'
const marker = 'H Product:Blackbox flight data recorder by Nicholas Sherlock\nH Data version:2\n'
const log = {
  rows: [
    { t: 0, roll: 0.5 },
    { t: 0.02, roll: 0 },
  ],
  skipped: 0,
  truncated: false,
}
const invalid = { logs: [], reason: 'format' }

afterEach(() => {
  vi.unstubAllGlobals()
  binary.mockReset()
})

async function worker(file: unknown) {
  vi.resetModules()
  const scope = {
    onmessage: null as null | ((event: { data: unknown }) => Promise<void>),
    postMessage: vi.fn<(result: LogResult) => void>(),
    close: vi.fn(),
  }
  vi.stubGlobal('self', scope)
  await import('../src/bench/blackbox.worker')
  if (!scope.onmessage) throw new Error('Missing worker message handler')
  const pending = scope.onmessage({ data: file })
  expect(scope.onmessage).toBeNull()
  await pending
  expect(scope.close).toHaveBeenCalledOnce()
  expect(scope.postMessage).toHaveBeenCalledOnce()
  return scope.postMessage.mock.calls[0]?.[0]
}

it('decodes the file contents once without disclosing the name or relying on type hints', async () => {
  const file = new File([csv], 'misleading.bbl', { type: 'application/octet-stream' })
  expect(await worker(file)).toEqual({ logs: [log] })
  expect(binary).not.toHaveBeenCalled()
})

it('distinguishes a missing CSV scale from an unreadable file and accepts a retry with a choice', async () => {
  const file = new File(['time (us),rcCommand[0]\n0,250\n20000,0\n'], 'controls.csv')
  expect(await worker(file)).toEqual({ logs: [], needsScale: true })
  expect(await worker({ file, scale: 'legacy' })).toEqual({ logs: [log] })
  expect(binary).not.toHaveBeenCalled()
})

it('requests a scale only for the current page and preserves that page on retry', async () => {
  const file = new File([csv.repeat(8), 'time (us),rcCommand[0]\n0,250\n20000,0\n'], 'controls.csv')
  const first = await worker({ file, page: 0 })
  expect(first).toMatchObject({ page: 0, total: 9 })
  expect(first?.needsScale).toBeUndefined()
  expect(await worker({ file, page: 1 })).toEqual({ logs: [], needsScale: true, page: 1, total: 9 })
  expect(await worker({ file, page: 1, scale: 'legacy' })).toEqual({
    logs: [{ ...log, ordinal: 9 }],
    page: 1,
    total: 9,
  })
})

it('passes the page and scale together to a disposable worker', async () => {
  const file = new File([csv.repeat(9)], 'controls.csv')
  const result = { logs: [{ ...log, ordinal: 9 }], page: 1, total: 9 }
  const postMessage = vi.fn()
  const terminate = vi.fn()
  vi.stubGlobal(
    'Worker',
    class {
      onmessage?: (event: { data: LogResult }) => void
      terminate = terminate
      postMessage(data: unknown) {
        postMessage(data)
        this.onmessage?.({ data: result })
      }
    },
  )
  expect(await readLog(file, 'legacy', new AbortController().signal, 1)).toEqual(result)
  expect(postMessage).toHaveBeenCalledWith({ file, scale: 'legacy', page: 1 })
  expect(terminate).toHaveBeenCalledOnce()
})

it('rejects invalid page numbers before decoding any rows', () => {
  for (const page of [-1, 0.1, NaN, Infinity, Number.MAX_SAFE_INTEGER]) {
    expect(decodeLog(new TextEncoder().encode(csv), undefined, page)).toEqual(invalid)
  }
})

it('recognizes a header split across blocks after padding and caps the result at eight sessions', async () => {
  const file = new File([new Uint8Array(65_532), marker], 'misleading.csv', { type: 'text/csv' })
  binary.mockReturnValueOnce(Array(LOG_SESSIONS + 3).fill(log))
  expect(await worker(file)).toEqual({ logs: Array(LOG_SESSIONS).fill(log) })
  expect(binary).toHaveBeenCalledOnce()
  expect(binary.mock.calls[0]?.[0].length).toBe(file.size)
})

it('never retries binary bytes as CSV or exposes parser errors', () => {
  const bytes = new TextEncoder().encode(marker + csv)
  expect(decodeLog(bytes)).toEqual(invalid)
  binary.mockImplementationOnce(() => {
    throw new Error('File contents')
  })
  expect(decodeLog(bytes)).toEqual(invalid)
  expect(binary).toHaveBeenCalledTimes(2)
})

it('rejects empty or unrecognized binary input while allowing UTF-16 tables', () => {
  expect(decodeLog(new Uint8Array())).toEqual(invalid)
  expect(decodeLog(new TextEncoder().encode('not a log'))).toEqual(invalid)
  expect(decodeLog(new TextEncoder().encode(`\0\n${csv}`))).toEqual(invalid)
  const utf16 = new Uint8Array([0xff, 0xfe, ...Array.from(csv).flatMap((c) => [c.charCodeAt(0), 0])])
  expect(decodeLog(utf16)).toEqual({ logs: [log] })
  expect(binary).not.toHaveBeenCalled()
})

it('checks the byte limit before reading and again on the resulting buffer', async () => {
  const arrayBuffer = vi.fn(async () => new ArrayBuffer(LOG_BYTES + 1))
  const sizeError = { logs: [], reason: 'size' }
  expect(await worker({ size: LOG_BYTES + 1, arrayBuffer })).toEqual(sizeError)
  expect(arrayBuffer).not.toHaveBeenCalled()
  expect(await worker({ size: LOG_BYTES, arrayBuffer })).toEqual(sizeError)
  expect(arrayBuffer).toHaveBeenCalledOnce()
  expect(binary).not.toHaveBeenCalled()
})

it('reports read failures without passing through error details', async () => {
  const arrayBuffer = vi.fn().mockRejectedValue(new Error('File name or path'))
  expect(await worker({ size: 2, arrayBuffer })).toEqual({ logs: [], reason: 'read' })
  expect(arrayBuffer).toHaveBeenCalledOnce()
  expect(binary).not.toHaveBeenCalled()
})
