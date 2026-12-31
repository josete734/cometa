import type { Place } from '../map/MapView'
import type { Crown } from './canopy-layer'
import type { BlockIndex } from './flyby-blocks'
import type { Coverage } from './flyby-camera'
import type { Grove } from './greenery'

const COUNT = 2 ** 17
const RAD = Math.PI / 180
const METRES = 111320
const REACH = 205
const LIMIT = 600

type Bounds = Coverage['aerial']
export type PhotoTile = { x: number; y: number }
export type GroveReader = (id: PhotoTile, signal: AbortSignal, slow?: () => void) => Promise<Grove[]>

const address = (tile: PhotoTile) => tile.y * COUNT + tile.x
const latitude = (row: number) => Math.atan(Math.sinh(Math.PI * (1 - (2 * row) / COUNT))) / RAD
const distance = ([x, y]: Place, [lon, lat]: Place) => {
  const delta = Math.abs(x - lon)
  return METRES * Math.hypot(Math.min(delta, 360 - delta) * Math.cos(y * RAD), y - lat)
}

/** At most nine small reads, all from the local tile service. Skip cells
 * outside the saved photo rectangles, even when the map draws streets there. */
export function photoTiles(at: Place, bounds: Bounds) {
  const [lon, lat] = at
  if (!Number.isFinite(lon + lat) || Math.abs(lon) > 180 || Math.abs(lat) > 85.05113) return []
  const col = Math.floor((0.5 + lon / 360) * COUNT)
  const row = Math.floor((0.5 - Math.asinh(Math.tan(lat * RAD)) / (2 * Math.PI)) * COUNT)
  const chosen: (PhotoTile & { distance: number })[] = []
  for (let y = row - 1; y <= row + 1; y++) {
    if (y < 0 || y >= COUNT) continue
    const min = latitude(y + 1)
    const max = latitude(y)
    for (let c = col - 1; c <= col + 1; c++) {
      const x = (c + COUNT) % COUNT
      const left = (360 * x) / COUNT - 180
      const right = left + 360 / COUNT
      if (
        !bounds.some(
          ([w, s, e, n]) =>
            n >= min && s <= max && (w <= e ? e >= left && w <= right : e >= left || w <= right),
        )
      )
        continue
      const px = lon + 360 * Math.round(((left + right) / 2 - lon) / 360)
      const gap = distance(
        [px, lat],
        [Math.min(right, Math.max(left, px)), Math.min(max, Math.max(min, lat))],
      )
      if (gap < REACH + 30) chosen.push({ x, y, distance: gap })
    }
  }
  return chosen.sort((a, b) => a.distance - b.distance).map(({ x, y }) => ({ x, y }))
}

/** Synthetic scenery only. Leaving a square discards its candidates. The
 * index is read-only and no resulting tree participates in contact tests. */
export function treesAround(
  at: Place,
  tiles: Iterable<Grove[]>,
  blocks: BlockIndex | undefined,
  elevation: (at: Place) => number | null,
): Crown[] {
  const near: { item: Grove; gap: number }[] = []
  for (const tile of tiles) {
    for (const item of tile) {
      const gap = distance(at, item.at)
      if (gap <= REACH) near.push({ item, gap })
    }
  }
  near.sort((a, b) => a.gap - b.gap || a.item.seed - b.item.seed)
  const trees: Crown[] = []
  for (const { item } of near) {
    // Keep trunks and most of their foliage away from mapped footprints.
    const eye = { at: item.at, bearing: 0, height: 1 }
    if (blocks?.nearest(eye, Math.min(1.7, item.radius * 0.6))) continue
    const ground = elevation(item.at)
    if (ground == null || !Number.isFinite(ground)) continue
    trees.push({ ...item, ground })
    if (trees.length === LIMIT) break
  }
  return trees
}

/** One decoder at a time. A fast seek cancels work for the previous area.
 * The lifetime and revision are exactly those of this camera overlay. */
export function groveCache(bounds: Bounds, read: GroveReader, changed: () => void) {
  const cache = new Map<number, Grove[]>()
  const stale = new Set<number>()
  // A slow local tile gets one more turn behind the other photos. Keep
  // the handle even after it fires to bound retries for this neighbourhood.
  const retries = new Map<number, ReturnType<typeof setTimeout>>()
  function forget(key: number) {
    clearTimeout(retries.get(key))
    retries.delete(key)
  }
  let anchor: Place | undefined
  let queue: PhotoTile[] = []
  let active: { key: number; controller: AbortController } | undefined
  let closed = false
  let timer: ReturnType<typeof setTimeout> | undefined
  async function next() {
    timer = undefined
    if (closed || active) return
    const tile = queue.shift()
    if (!tile) return
    const key = address(tile)
    const controller = new AbortController()
    active = { key, controller }
    const previous = cache.get(key)
    let rows = previous ?? []
    let slow = false
    try {
      rows = await read(tile, controller.signal, () => {
        slow = true
      })
    } catch {
      // The ground photo stays visible even if an optional tree tile failed.
    }
    active = undefined
    if (closed) return
    if (!controller.signal.aborted) {
      cache.set(key, rows)
      stale.delete(key)
      if (slow && !retries.has(key)) {
        const handle = setTimeout(() => {
          if (closed || !cache.has(key)) return
          stale.add(key)
          queue.push(tile)
          if (!active && timer === undefined) void next()
        }, 3100)
        retries.set(key, handle)
      }
      if (rows.length || previous?.length) changed()
    }
    if (queue.length) timer = setTimeout(next, 24)
  }
  return {
    values: () => cache.values(),
    /** With `again`, every square is read once more. Its trees stay until the new ones are in. */
    move(at: Place, again = false) {
      if (closed || (!again && anchor && distance(anchor, at) < 20)) return
      anchor = at
      if (again) {
        for (const key of retries.keys()) forget(key)
        for (const key of cache.keys()) stale.add(key)
        active?.controller.abort()
      }
      const wanted = photoTiles(at, bounds)
      const keys = new Set(wanted.map(address))
      for (const key of cache.keys()) {
        if (keys.has(key)) continue
        forget(key)
        stale.delete(key)
        cache.delete(key)
      }
      if (active && !keys.has(active.key)) active.controller.abort()
      queue = wanted.filter((tile) => {
        const key = address(tile)
        return (
          (!cache.has(key) || stale.has(key)) &&
          (!active || active.controller.signal.aborted || key !== active.key)
        )
      })
      if (!active && timer === undefined) void next()
      changed()
    },
    close() {
      closed = true
      clearTimeout(timer)
      active?.controller.abort()
      for (const key of retries.keys()) forget(key)
      cache.clear()
      stale.clear()
      queue = []
    },
  }
}
