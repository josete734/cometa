import type { Map as MapLibreMap } from 'maplibre-gl'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import type { Place } from '../src/map/MapView'
import { type Volumes, watchFootprints } from '../src/maps/Footprints'

vi.mock('../src/map/MapView', () => ({ useMap: vi.fn() }))

const centre: Place = [180 / 32768, (Math.atan(Math.sinh(Math.PI / 32768)) * 180) / Math.PI]
const eye = { at: centre, height: 20, bearing: 0, pitch: 72 }
const empty = { extent: 4096, limited: false, parts: [] }
const reply = (data: unknown = empty) => ({ status: 200, json: async () => data })
type Reply = { status: number; json?: () => Promise<unknown> }
const fetchTile = vi.fn<(url: URL, init: { signal: AbortSignal }) => Promise<Reply>>()

function deferred<T>() {
  let release: (value: T) => void
  const promise = new Promise<T>((resolve) => {
    release = resolve
  })
  return { promise, resolve: (value: T) => release(value) }
}

beforeEach(() => {
  vi.useFakeTimers()
  vi.stubGlobal('window', globalThis)
  vi.stubGlobal('document', { baseURI: 'http://localhost/preview/' })
  vi.stubGlobal('fetch', fetchTile)
})

afterEach(() => {
  fetchTile.mockReset()
  vi.useRealTimers()
  vi.unstubAllGlobals()
})

function watch(revision = 7, at = centre) {
  const map = {
    getSource: () => ({}),
    getTerrain: () => null,
    querySourceFeatures: () => [],
    on: vi.fn(),
    off: vi.fn(),
  } as unknown as MapLibreMap
  const publish = vi.fn<(v: Volumes | null) => void>()
  const observer = watchFootprints(map, publish, revision)
  observer.move({ ...eye, at })
  return { ...observer, latest: () => publish.mock.calls.at(-1)?.[0] }
}

it('recovers once from a transport failure without a camera move', async () => {
  fetchTile.mockRejectedValueOnce(new TypeError('network')).mockResolvedValue(reply())
  const { latest, dispose } = watch()
  await vi.advanceTimersByTimeAsync(249)
  expect(latest()?.pending).toBe(true)
  expect(fetchTile).toHaveBeenCalledOnce()
  await vi.advanceTimersByTimeAsync(4)
  expect(fetchTile).toHaveBeenCalledTimes(2)
  expect(latest()).toMatchObject({ pending: false, partial: false })
  expect(latest()?.whole).toHaveLength(1)
  dispose()
})

it('keeps already read tiles available while a neighbour is retrying', async () => {
  fetchTile
    .mockResolvedValueOnce({ status: 200, json: async () => Promise.reject(new TypeError('body')) })
    .mockResolvedValue(reply())
  const { latest, dispose } = watch(7, [0, 0])
  await vi.advanceTimersByTimeAsync(10)
  expect(latest()?.pending).toBe(true)
  expect(latest()?.whole).toHaveLength(3)
  await vi.advanceTimersByTimeAsync(250)
  expect(latest()?.pending).toBe(false)
  expect(latest()?.whole).toHaveLength(4)
  expect(fetchTile).toHaveBeenCalledTimes(5)
  dispose()
})

it('stays idle after both deadlines until a new rehearsal explicitly retries', async () => {
  const stale = deferred<Reply>()
  fetchTile.mockReturnValueOnce(stale.promise).mockReturnValueOnce(stale.promise).mockResolvedValue(reply())
  const { latest, dispose } = watch()
  await vi.advanceTimersByTimeAsync(9249)
  expect(latest()?.pending).toBe(true)
  await vi.advanceTimersByTimeAsync(2)
  expect(latest()).toMatchObject({ pending: false, partial: true, whole: [] })
  expect(fetchTile.mock.calls.every(([, init]) => init.signal.aborted)).toBe(true)
  await vi.advanceTimersByTimeAsync(30000)
  expect(fetchTile).toHaveBeenCalledTimes(2)
  latest()?.retry?.()
  await vi.advanceTimersByTimeAsync(2)
  expect(fetchTile).toHaveBeenCalledTimes(3)
  expect(latest()).toMatchObject({ pending: false, partial: false })
  const recovered = latest()
  stale.resolve({ status: 404 })
  await vi.advanceTimersByTimeAsync(2)
  expect(latest()).toBe(recovered)
  dispose()
})

it('uses a fresh signal and a longer second deadline, ignoring a late first body', async () => {
  const first = deferred<unknown>()
  const second = deferred<Reply>()
  fetchTile
    .mockResolvedValueOnce({ status: 200, json: () => first.promise })
    .mockReturnValueOnce(second.promise)
  const { latest, dispose } = watch()
  await vi.advanceTimersByTimeAsync(7250)
  expect(fetchTile.mock.calls[0]?.[1].signal.aborted).toBe(true)
  expect(fetchTile.mock.calls[1]?.[1].signal.aborted).toBe(false)
  expect(latest()?.pending).toBe(true)
  second.resolve(reply())
  await vi.advanceTimersByTimeAsync(2)
  const recovered = latest()
  expect(recovered).toMatchObject({ pending: false, partial: false })
  first.resolve({ ...empty, extent: 0 })
  await vi.advanceTimersByTimeAsync(10000)
  expect(latest()).toBe(recovered)
  expect(fetchTile).toHaveBeenCalledTimes(2)
  dispose()
})

it.each([
  ['missing tile', { status: 404 }],
  ['invalid tile', reply({ ...empty, extent: 0 })],
  ['malformed JSON', { status: 200, json: async () => JSON.parse('{') }],
] as const)('keeps a definitive %s cached even on repeat', async (_, result) => {
  fetchTile.mockResolvedValue(result)
  const { latest, dispose, move } = watch()
  await vi.advanceTimersByTimeAsync(2)
  expect(latest()).toMatchObject({ pending: false, partial: true, whole: [] })
  latest()?.retry?.()
  move({ ...eye, bearing: 45 })
  await vi.advanceTimersByTimeAsync(20000)
  expect(fetchTile).toHaveBeenCalledOnce()
  dispose()
})

it('bounds retries across redraws and refreshes only transient failures on repeat', async () => {
  let failures = 2
  fetchTile.mockImplementation(async (url) => {
    if (url.pathname.endsWith('/16384/16384') && failures-- > 0) return { status: 503 }
    if (url.pathname.endsWith('/16383/16383')) return { status: 404 }
    return reply()
  })
  const { latest, dispose, move } = watch(7, [0, 0])
  await vi.advanceTimersByTimeAsync(10000)
  expect(latest()).toMatchObject({ pending: false, partial: true })
  expect(latest()?.whole).toHaveLength(2)
  for (const metres of [35, 0, 35, 0]) {
    move({ ...eye, at: [metres / 111320, 0] })
    await vi.advanceTimersByTimeAsync(500)
  }
  expect(fetchTile).toHaveBeenCalledTimes(5)
  latest()?.retry?.()
  latest()?.retry?.()
  expect(latest()?.pending).toBe(true)
  await vi.advanceTimersByTimeAsync(2)
  expect(fetchTile).toHaveBeenCalledTimes(6)
  expect(latest()).toMatchObject({ pending: false, partial: true })
  expect(latest()?.whole).toHaveLength(3)
  dispose()
})

it('cancels the delay on close and isolates a replacement map revision', async () => {
  fetchTile.mockResolvedValueOnce({ status: 500 }).mockResolvedValue(reply())
  const old = watch(7)
  await vi.advanceTimersByTimeAsync(50)
  old.dispose()
  const current = watch(8)
  await vi.advanceTimersByTimeAsync(10000)
  expect(fetchTile.mock.calls.map(([url]) => url.pathname)).toEqual([
    '/preview/tiles/footprints/7/15/16384/16383',
    '/preview/tiles/footprints/8/15/16384/16383',
  ])
  expect(old.latest()).toBeNull()
  expect(current.latest()?.whole).toHaveLength(1)
  current.dispose()
  expect(vi.getTimerCount()).toBe(0)
})

it('aborts an active second attempt on close, even if the request ignores cancellation', async () => {
  const pending = deferred<Reply>()
  fetchTile.mockResolvedValueOnce({ status: 502 }).mockReturnValueOnce(pending.promise)
  const { latest, dispose } = watch()
  await vi.advanceTimersByTimeAsync(300)
  dispose()
  expect(fetchTile.mock.calls[1]?.[1].signal.aborted).toBe(true)
  expect(vi.getTimerCount()).toBe(0)
  pending.resolve(reply())
  await vi.advanceTimersByTimeAsync(10000)
  expect(latest()).toBeNull()
  expect(fetchTile).toHaveBeenCalledTimes(2)
})

it('withdraws whole-tile coverage when the index cannot keep a local polygon', async () => {
  const ring = Array.from({ length: 2048 }, (_, i) => {
    const t = (Math.PI * i) / 1024
    return [2048 + Math.round(500 * Math.cos(t)), 2048 + Math.round(500 * Math.sin(t))]
  })
  fetchTile.mockResolvedValue(reply({ ...empty, parts: [['1', 18, 0, [ring]]] }))
  const { latest, dispose } = watch()
  await vi.advanceTimersByTimeAsync(2)
  expect(latest()).toMatchObject({ index: { limited: true }, pending: false, partial: true, whole: [] })
  dispose()
})
