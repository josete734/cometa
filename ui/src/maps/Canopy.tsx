import type { Map as MapLibreMap, MapSourceDataEvent } from 'maplibre-gl'
import { useLayoutEffect, useRef } from 'preact/hooks'
import { type Place, useMap } from '../map/MapView'
import { type GroveReader, groveCache, treesAround } from './canopy-cache'
import { canopyLayer } from './canopy-layer'
import type { BlockIndex } from './flyby-blocks'
import { type Coverage, covers } from './flyby-camera'
import { CELLS, type Grove, greenery, measured } from './greenery'

/** A slow optional tile must not hold up the whole queue. Image decoding has
 * no AbortSignal, so release even when a decoder answers after the deadline. */
async function bounded<T>(
  signal: AbortSignal,
  timeout: number,
  read: (signal: AbortSignal) => Promise<T | null>,
  slow?: () => void,
): Promise<T | null> {
  if (signal.aborted) return null
  const local = new AbortController()
  const stop = () => local.abort()
  const stopped = new Promise<null>((resolve) =>
    local.signal.addEventListener('abort', () => resolve(null), { once: true }),
  )
  signal.addEventListener('abort', stop, { once: true })
  const timer = window.setTimeout(() => {
    slow?.()
    stop()
  }, timeout)
  try {
    return await Promise.race([read(local.signal), stopped])
  } catch {
    return null
  } finally {
    window.clearTimeout(timer)
    signal.removeEventListener('abort', stop)
    stop()
  }
}

async function survey(url: URL, signal: AbortSignal) {
  const reply = await fetch(url, { signal, mode: 'same-origin', redirect: 'error' })
  if (reply.status !== 200 || !reply.body) return null
  const heights = new Uint8Array(CELLS * CELLS)
  const body = reply.body.getReader()
  let size = 0
  for (let part = await body.read(); !part.done; part = await body.read()) {
    if (size + part.value.length > heights.length) return null
    heights.set(part.value, size)
    size += part.value.length
  }
  return size === heights.length ? heights : null
}

/** One overlay has one immutable revision. Keep both sets of crowns for at
 * most nine recent squares so a comparison doesn't reread the photos. Never
 * keep the pixels, send them to a device or write them to disk. */
export function photos(revision: number, surfaces: () => Coverage['aerial'] | undefined): GroveReader {
  const canvas = document.createElement('canvas')
  canvas.width = canvas.height = 512
  const ctx = canvas.getContext('2d', { willReadFrequently: true })
  const recent = new Map<string, { plain: Grove[]; surveyed?: Grove[] }>()
  let retryAfter = 0
  let first = true
  return async ({ x, y }, signal, slow) => {
    if (!ctx || !globalThis.createImageBitmap || signal.aborted) return []
    const key = `${x}/${y}`
    const url = (layer: string) => new URL(`tiles/${layer}/${revision}/17/${key}`, document.baseURI)
    let square = recent.get(key)
    if (!square) {
      // The central tile shares its first read with the map opening a
      // whole aerial sheet and filling the viewport. Only it gets extra time.
      const timeout = first ? 12000 : 3000
      first = false
      const plain = await bounded(
        signal,
        timeout,
        async (request) => {
          const reply = await fetch(url('aerial'), {
            signal: request,
            mode: 'same-origin',
            redirect: 'error',
          })
          if (reply.status !== 200 || request.aborted) return null
          const image = await createImageBitmap(await reply.blob())
          try {
            if (request.aborted || image.width !== 512 || image.height !== 512) return null
            ctx.clearRect(0, 0, 512, 512)
            ctx.drawImage(image, 0, 0)
            return greenery(ctx.getImageData(0, 0, 512, 512).data, x, y)
          } finally {
            image.close()
          }
        },
        slow,
      )
      if (!plain || signal.aborted) return []
      square = { plain }
    }
    recent.delete(key)
    recent.set(key, square)
    if (recent.size > 9) recent.delete(recent.keys().next().value as string)
    // A square can be half inside an area. Ask only if some tree of it is.
    const areas = surfaces() ?? []
    if (!square.plain.some((tree) => covers(areas, tree.at))) return square.plain
    if (square.surveyed) return square.surveyed
    if (performance.now() < retryAfter) {
      slow?.()
      return square.plain
    }
    const heights = await bounded(
      signal,
      3000,
      (request) => survey(url('crowns'), request),
      // One stalled height service is enough. Finish the neighbours with
      // synthetic trees until the cache gives them a second turn.
      () => {
        retryAfter = performance.now() + 3000
        slow?.()
      },
    )
    if (!heights || signal.aborted) return square.plain
    square.surveyed = measured(square.plain, heights, x, y)
    return square.surveyed
  }
}

interface View {
  at: Place
  raised?: boolean
  blocks?: BlockIndex
  /** Where vegetation heights are saved, while they are wanted. Turning them on or
   * off reads the squares again. The same areas in a new array do not. */
  surfaces?: Coverage['aerial']
}
type Options = { revision: number; bounds: Coverage['aerial'] }

function install(map: MapLibreMap, revision: number, bounds: Options['bounds']) {
  let view: View | undefined
  let layer: ReturnType<typeof canopyLayer> | undefined
  let timer: number | undefined
  let closed = false
  const refresh = () => {
    timer = undefined
    if (closed || !view) return
    const raised = view.raised && map.getTerrain()
    const trees = treesAround(view.at, cache.values(), view.blocks, (p) =>
      raised ? map.queryTerrainElevation(p) : 0,
    )
    if (!layer && !trees.length) return
    if (!layer || !map.getLayer(layer.id)) {
      // Changing relief or base imagery may have replaced the style.
      if (!map.isStyleLoaded()) return
      layer = canopyLayer()
      map.addLayer(layer)
    }
    layer.setCrowns(trees)
  }
  const schedule = () => {
    if (!closed) timer ??= window.setTimeout(refresh, 120)
  }
  const cache = groveCache(
    bounds,
    photos(revision, () => view?.surfaces),
    schedule,
  )
  const missing = () => {
    if ((!layer || !map.getLayer(layer.id)) && !cache.values().next().done) schedule()
  }
  const terrain = (e: MapSourceDataEvent) => {
    if (e.sourceId === 'ground' && view?.raised) schedule()
  }
  const remove = () => {
    if (closed) return
    closed = true
    cache.close()
    window.clearTimeout(timer)
    map.off('sourcedata', terrain)
    map.off('style.load', schedule)
    map.off('idle', missing)
    map.off('remove', remove)
  }
  map.on('sourcedata', terrain)
  map.on('style.load', schedule)
  map.on('idle', missing)
  map.on('remove', remove)
  return {
    move(next: View) {
      if (view?.blocks !== next.blocks || view?.raised !== next.raised) schedule()
      const [before, after] = [view?.surfaces, next.surfaces]
      view = next
      cache.move(next.at, before !== after && JSON.stringify(before) !== JSON.stringify(after))
    },
    close() {
      if (closed) return
      remove()
      if (layer && map.getLayer(layer.id)) map.removeLayer(layer.id)
    },
  }
}

export function Canopy({ revision, bounds, ...view }: View & Options) {
  const map = useMap()
  const scenery = useRef<ReturnType<typeof install> | null>(null)
  useLayoutEffect(() => {
    const current = install(map, revision, bounds)
    scenery.current = current
    return () => {
      current.close()
      scenery.current = null
    }
  }, [map, revision, bounds])
  useLayoutEffect(() => scenery.current?.move(view))
  return null
}
