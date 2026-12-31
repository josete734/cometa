import { afterEach, describe, expect, it, vi } from 'vitest'
import type { Place } from '../src/map/MapView'
import { type GroveReader, groveCache, photoTiles, treesAround } from '../src/maps/canopy-cache'
import { blockIndex } from '../src/maps/flyby-blocks'
import type { Coverage } from '../src/maps/flyby-camera'
import type { Grove } from '../src/maps/greenery'

const one: Coverage['aerial'] = [[0.0001, -0.002, 0.002, -0.0001]]
const all: Coverage['aerial'] = [[-180, -85, 180, 85]]
const start: Place = [0.001, -0.001]
const tree = (at: Place, seed = 1): Grove => ({ at, seed, height: 7, radius: 2 })

describe('saved photo neighbourhood', () => {
  afterEach(() => vi.useRealTimers())

  it('only considers covered photo cells and centres first', () => {
    const tile = { x: 65536, y: 65536 }
    expect(photoTiles(start, one)).toEqual([tile])
    expect(photoTiles(start, all)[0]).toEqual(tile)
    expect(photoTiles([1, 1], one)).toEqual([])
    expect(photoTiles([0, 86], all)).toEqual([])
    expect(photoTiles([NaN, 0], all)).toEqual([])
  })

  it('wraps the photo addresses across the date line and never spans more than nine tiles', () => {
    const crosses: Coverage['aerial'] = [[179.999, -1, -179.999, 1]]
    const tiles = photoTiles([-179.99999, 0], crosses)
    expect(new Set(tiles.map((t) => t.x))).toEqual(new Set([0, 2 ** 17 - 1]))
    expect(photoTiles([0, 85], all).length).toBeLessThanOrEqual(9)
    const near = tree([179.9998, 0])
    expect(treesAround([-179.9998, 0], [[near]], undefined, () => 0)).toEqual([{ ...near, ground: 0 }])
  })

  it('filters mapped footprints and missing heights without changing the collision index', () => {
    const roof = [
      [0, 0],
      [0, 0.0002],
      [0.0002, 0.0002],
      [0.0002, 0],
      [0, 0],
    ]
    const blocks = blockIndex([
      { properties: { kind: 'building', height: 12 }, geometry: { type: 'Polygon', coordinates: [roof] } },
    ])
    const open = tree([0.0004, 0.0001])
    const inHouse = tree([0.0001, 0.0001])
    const outside = tree([0.000201, 0.0001])
    const tiles = [[tree([0.01, 0.01]), tree([-0.0007, -0.0002]), open, inHouse, outside]]
    expect(treesAround([0, 0], tiles, blocks, ([lon]) => (lon < 0 ? null : 17))).toEqual([
      { ...open, ground: 17 },
    ])
    expect(blocks.at({ at: open.at, height: 4, bearing: 0 })).toBeNull()
    expect(blocks.size).toBe(1)
  })

  it('takes at most 600 nearest crowns independently of completion order', () => {
    const a = Array.from({ length: 720 }, (_, i) => tree([i / 1_000_000, 0], i))
    const expected = treesAround([0, 0], [a], undefined, () => 0)
    expect(expected).toHaveLength(600)
    expect(expected.at(-1)?.seed).toBe(599)
    expect(treesAround([0, 0], [a.slice(300), a.slice(0, 300)], undefined, () => 0)).toEqual(expected)
  })

  it('reads one cell at a time, reuses it and releases the whole cache on close', async () => {
    vi.useFakeTimers()
    let active = 0
    let peak = 0
    const read = vi.fn<GroveReader>(async () => {
      peak = Math.max(peak, ++active)
      await new Promise((resolve) => setTimeout(resolve, 35))
      active--
      return [tree(start)]
    })
    const cache = groveCache(all, read, vi.fn())
    cache.move(start)
    cache.move(start)
    await vi.runAllTimersAsync()
    expect(peak).toBe(1)
    expect(read).toHaveBeenCalledTimes(photoTiles(start, all).length)
    cache.move([0.0013, -0.0012])
    await vi.runAllTimersAsync()
    expect([...cache.values()]).toHaveLength(photoTiles([0.0013, -0.0012], all).length)
    cache.close()
    expect([...cache.values()]).toEqual([])
    expect(vi.getTimerCount()).toBe(0)
  })

  it('retries a slow square once after its neighbours without dropping the visible fallback', async () => {
    vi.useFakeTimers()
    const here = photoTiles(start, all)[0]
    let calls = 0
    const read = vi.fn<GroveReader>(async (tile, _, slow) => {
      if (tile.x !== here?.x || tile.y !== here?.y) return []
      slow?.()
      return [tree(start, ++calls)]
    })
    const cache = groveCache(all, read, vi.fn())
    cache.move(start)
    await vi.advanceTimersByTimeAsync(3000)
    expect(read).toHaveBeenCalledTimes(photoTiles(start, all).length)
    expect([...cache.values()].flat()).toEqual([tree(start, 1)])
    await vi.runAllTimersAsync()
    expect(read).toHaveBeenCalledTimes(photoTiles(start, all).length + 1)
    expect([...cache.values()].flat()).toEqual([tree(start, 2)])
    cache.close()
    expect(vi.getTimerCount()).toBe(0)
  })

  it.each(['leave', 'close', 'switch'])('drops a pending retry on %s', async (action) => {
    vi.useFakeTimers()
    const read = vi.fn<GroveReader>(async (_, __, slow) => {
      if (read.mock.calls.length === 1) slow?.()
      return []
    })
    const cache = groveCache(one, read, vi.fn())
    cache.move(start)
    await vi.advanceTimersByTimeAsync(10)
    expect(vi.getTimerCount()).toBe(1)
    if (action === 'leave') cache.move([1, 1])
    else if (action === 'switch') cache.move(start, true)
    else cache.close()
    await vi.runAllTimersAsync()
    expect(read).toHaveBeenCalledTimes(action === 'switch' ? 2 : 1)
    cache.close()
    expect(vi.getTimerCount()).toBe(0)
  })

  it('reads its squares again on demand, each keeping its trees until the new ones are in', async () => {
    vi.useFakeTimers()
    let height = 7
    const read = vi.fn<GroveReader>(async () => {
      const found = [{ ...tree(start), height }]
      await new Promise((resolve) => setTimeout(resolve, 35))
      return found
    })
    const changed = vi.fn()
    const cache = groveCache(all, read, changed)
    const heights = () => [...cache.values()].flat().map((item) => item.height)
    cache.move(start)
    await vi.runAllTimersAsync()
    const count = photoTiles(start, all).length
    expect(heights()).toEqual(Array(count).fill(7))
    height = 12
    cache.move(start)
    await vi.runAllTimersAsync()
    expect(read).toHaveBeenCalledTimes(count)
    cache.move(start, true)
    expect(heights()).toEqual(Array(count).fill(7))
    await vi.advanceTimersByTimeAsync(40)
    expect(heights()).toEqual([12, ...Array(count - 1).fill(7)])
    // Asked once more with the second square on its way, none stays as it was going to be.
    await vi.advanceTimersByTimeAsync(30)
    height = 9
    cache.move(start, true)
    expect(read.mock.lastCall?.[1].aborted).toBe(true)
    await vi.runAllTimersAsync()
    expect(heights()).toEqual(Array(count).fill(9))
    height = 5
    read.mockRejectedValueOnce(new Error('disk'))
    cache.move(start, true)
    await vi.runAllTimersAsync()
    expect(heights()).toEqual([9, ...Array(count - 1).fill(5)])
    // Once read they are as good as any other: moving on asks only for what is new.
    const next: Place = [0.0013, -0.0012]
    const known = photoTiles(start, all).map(({ x, y }) => `${x}/${y}`)
    const fresh = photoTiles(next, all).filter(({ x, y }) => !known.includes(`${x}/${y}`))
    read.mockClear()
    cache.move(next)
    await vi.runAllTimersAsync()
    expect(read.mock.calls.map(([tile]) => tile)).toEqual(fresh)
    cache.close()
    changed.mockClear()
    cache.move(start, true)
    expect(changed).not.toHaveBeenCalled()
  })

  it('keeps stale and cancelled responses out after a seek or a close', async () => {
    vi.useFakeTimers()
    const resolves: ((items: Grove[]) => void)[] = []
    const read = vi.fn<GroveReader>(() => new Promise((resolve) => resolves.push(resolve)))
    const changed = vi.fn()
    const cache = groveCache(all, read, changed)
    cache.move(start)
    cache.move([1, 1])
    expect(read.mock.calls[0]?.[1].aborted).toBe(true)
    resolves[0]?.([tree(start)])
    await vi.advanceTimersByTimeAsync(30)
    expect([...cache.values()]).toEqual([])
    cache.close()
    const calls = changed.mock.calls.length
    resolves[1]?.([tree([1, 1])])
    await vi.runAllTimersAsync()
    expect(changed).toHaveBeenCalledTimes(calls)
    expect(read.mock.calls[1]?.[1].aborted).toBe(true)
    expect(read).toHaveBeenCalledTimes(2)
    expect([...cache.values()]).toEqual([])
  })
})
