import type { Map as MapLibreMap, MapSourceDataEvent } from 'maplibre-gl'
import { useLayoutEffect, useRef } from 'preact/hooks'
import { type Place, useMap } from '../map/MapView'
import { type BlockIndex, blockIndex } from './flyby-blocks'
import type { CameraPose } from './flyby-camera'
import { readTile, type Tile, vicinity } from './footprint-tiles'

/** A cache of the shapes actually available to the local renderer. Never
 * persisted, used for a route check, or sent to the flight controller. */
export interface Volumes {
  index: BlockIndex
  ground: (at: Place) => number | null
  pending: boolean
  partial: boolean
  /** Saved z15 squares read whole into this index. Missing squares are unknown. */
  whole?: readonly Tile[]
  /** Explicitly retry exhausted reads when starting a new rehearsal. */
  retry?: () => void
}

type View = CameraPose & { pitch: number }
type Publish = (v: Volumes | null) => void

type Result = ReturnType<typeof readTile>
type Entry = { controller?: AbortController; timer?: number; result?: Result; transient?: boolean }

/** Reuse only the saved squares immediately around the camera. A steep lens can
 * discard the very roof we are descending onto. Read it independently of GL. */
function neighbourhood(revision: number, lidar: boolean, ready: () => void) {
  const entries = new Map<number, Entry>()
  const key = (t: Tile) => t.y * 32768 + t.x
  // A 404 or invalid payload is permanent for this revision. A transport
  // failure, including one while reading the body, leaves the result unknown.
  const load = async (tile: Tile, signal: AbortSignal): Promise<Result | undefined> => {
    let reply: Response
    try {
      const source = lidar ? 'structures' : 'footprints'
      const path = `tiles/${source}/${revision}/15/${tile.x}/${tile.y}`
      reply = await fetch(new URL(path, document.baseURI), {
        signal,
        mode: 'same-origin',
        redirect: 'error',
        cache: 'no-store',
      })
    } catch {
      return
    }
    if (signal.aborted) return
    if (reply.status === 404) return null
    if (reply.status !== 200) return
    try {
      const body = await reply.json()
      if (!signal.aborted) return readTile(tile, body)
    } catch (error) {
      if (error instanceof SyntaxError) return null
    }
  }
  const begin = (tile: Tile, entry: Entry, second = false) => {
    const controller = new AbortController()
    entry.controller = controller
    const finish = (result?: Result) => {
      // A seek, close or deadline can overtake the body of the previous read.
      if (entries.get(key(tile)) !== entry || entry.controller !== controller) return
      window.clearTimeout(entry.timer)
      entry.timer = undefined
      entry.controller = undefined
      if (result === undefined && !second) {
        entry.timer = window.setTimeout(() => begin(tile, entry, true), 250)
        return
      }
      entry.transient = result === undefined
      entry.result = result ?? null
      // The starting square may be usable while a neighbour is still loading.
      ready()
    }
    entry.timer = window.setTimeout(
      () => {
        controller.abort()
        finish()
      },
      second ? 6000 : 3000,
    )
    void load(tile, controller.signal).then(finish)
  }
  const keep = (wanted: Tile[]) => {
    for (const [id, entry] of entries) {
      if (!wanted.some((t) => key(t) === id)) {
        entries.delete(id)
        window.clearTimeout(entry.timer)
        entry.controller?.abort()
      }
    }
  }
  return {
    read(at: Place) {
      const wanted = vicinity(at)
      keep(wanted)
      const results = wanted.map((tile) => {
        const id = key(tile)
        let entry = entries.get(id)
        if (!entry) {
          entry = {}
          entries.set(id, entry)
          begin(tile, entry)
        }
        return entry.result
      })
      return {
        pending: results.includes(undefined),
        partial: results.some((result) => result === null || result?.limited),
        whole: wanted.filter((_, i) => results[i]?.limited === false),
        local: results.some(Boolean),
        features: results.flatMap((result) => result?.features ?? []),
      }
    },
    retry() {
      const previous = entries.size
      for (const [id, entry] of entries) if (entry.transient) entries.delete(id)
      return entries.size !== previous
    },
    close: () => keep([]),
  }
}

function metres([lon, lat]: Place, [x, y]: Place) {
  const delta = x - lon
  const east = delta > 180 ? delta - 360 : delta < -180 ? delta + 360 : delta
  const distance = 111320 * Math.hypot(east * Math.cos(((lat + y) * Math.PI) / 360), y - lat)
  // Round to the millimetre so roundoff at 30 m cannot delay a refresh.
  return Math.round(distance * 1000) / 1000
}

/** Re-entering cached tiles need not produce a source event. Compare against
 * the last completed read, so slow moves accumulate across animation frames. */
export function watchFootprints(map: MapLibreMap, publish: Publish, revision?: number, lidar = false) {
  let latest: View | undefined
  let sampled: View | undefined
  let timer: number | undefined
  let independent = false
  const saved =
    revision == null
      ? null
      : neighbourhood(revision, lidar, () => {
          window.clearTimeout(timer)
          timer = window.setTimeout(read, 0)
        })
  const ground = (p: Place) => (map.getTerrain() ? map.queryTerrainElevation(p) : null)
  const read = () => {
    timer = undefined
    sampled = latest
    if (!sampled) return
    const cells = saved?.read(sampled.at)
    independent = !!cells?.local || !!cells?.pending
    // A missing archive falls back to the available display fragments. Never
    // combine split map fragments with complete local polygons.
    const visible = () =>
      map.getSource('footprints')
        ? map.querySourceFeatures('footprints', {
            sourceLayer: 'buildings',
            filter: ['in', ['get', 'kind'], ['literal', ['building', 'building_part']]],
          })
        : []
    const index = blockIndex(independent && cells ? cells.features : visible(), sampled.at)
    publish({
      index,
      ground,
      pending: !!cells?.pending,
      partial: !!cells?.partial || index.limited,
      // The shared index budget cannot tell us which tile lost a polygon.
      whole: index.limited ? [] : cells?.whole,
      retry,
    })
  }
  const retry = () => {
    if (!saved?.retry()) return
    window.clearTimeout(timer)
    read()
  }
  // Keep the first deadline even during continuous turns or tile bursts.
  const schedule = () => {
    timer ??= window.setTimeout(read, 200)
  }
  const changed = (event: MapSourceDataEvent) => {
    if (!independent && event.sourceId === 'footprints') schedule()
  }
  map.on('sourcedata', changed)
  map.on('style.load', schedule)
  return {
    move(view: View) {
      latest = view
      if (!sampled) return saved ? read() : schedule()
      const distance = metres(sampled.at, view.at)
      const turn = Math.abs(view.bearing - sampled.bearing) % 360
      const height = Math.abs(view.height - sampled.height)
      if (distance >= 60) {
        // A seek skipped two refresh intervals. Drop the previous area now.
        if (saved) {
          window.clearTimeout(timer)
          return read()
        }
        sampled = undefined
        publish(null)
        return schedule()
      }
      if (independent) {
        if (distance >= 30) schedule()
        return
      }
      if (
        distance >= 30 ||
        Math.min(turn, 360 - turn) >= 15 ||
        sampled.pitch !== view.pitch ||
        height >= Math.max(2, Math.min(20, sampled.height * 0.1))
      )
        schedule()
    },
    dispose() {
      saved?.close()
      window.clearTimeout(timer)
      map.off('sourcedata', changed)
      map.off('style.load', schedule)
      publish(null)
    },
  }
}

export function Footprints({
  publish,
  revision,
  lidar,
  ...view
}: View & { publish: Publish; revision: number; lidar?: boolean }) {
  const map = useMap()
  const watcher = useRef<ReturnType<typeof watchFootprints> | null>(null)
  useLayoutEffect(() => {
    const current = watchFootprints(map, publish, revision, lidar)
    watcher.current = current
    return () => {
      watcher.current = null
      current.dispose()
    }
  }, [map, publish, revision, lidar])
  useLayoutEffect(() => watcher.current?.move(view))
  return null
}
