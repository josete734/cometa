import { useEffect, useMemo, useState } from 'preact/hooks'
import { useSlice } from '../bridge/client'
import { Button } from '../kit/controls'
import { t } from '../lib/t'
import { MapTools, MapView, type Place, useMap } from '../map/MapView'
import { Mark, Pin } from '../map/Pin'
import { around, curtain, together } from '../map/route'
import type { Over } from '../map/style'
import { useCompact } from './Charts'
import type { Data, Film } from './types'

// A map line does not get better with more points than this.
const MOST = 3000
// Room around the path for the tools: a column on the right, or a row on top when compact.
const FRAME = { top: 24, bottom: 32, left: 24, right: 72 }
const LOW = { top: 68, bottom: 24, left: 24, right: 24 }

/** The path, broken wherever readings are missing. */
export function pieces(data: Data): [...Place, number | null][][] {
  const every = Math.max(1, Math.ceil(data.rows.length / MOST))
  const cuts = new Set([...data.cuts, ...(data.holes?.[6] ?? [])])
  const out: [...Place, number | null][][] = [[]]
  data.rows.forEach((row, i) => {
    const [, alt, , , , , lat, lon] = row
    if (cuts.has(i) || lat == null || lon == null) out.push([])
    if (
      lat != null &&
      lon != null &&
      (i % every === 0 ||
        cuts.has(i) ||
        cuts.has(i + 1) ||
        data.rows[i - 1]?.[6] == null ||
        data.rows[i + 1]?.[6] == null)
    )
      out.at(-1)?.push([lon, lat, data.altitudeRefs ? null : alt])
  })
  return out.filter((piece) => piece.length)
}

function lines(paths: [...Place, number | null][][]): Over {
  const layout = { 'line-join': 'round', 'line-cap': 'round' } as const
  return {
    sources: {
      flown: {
        type: 'geojson',
        data: {
          type: 'Feature',
          properties: {},
          geometry: {
            type: 'MultiLineString',
            coordinates: paths.map((path) => path.map(([lon, lat]) => [lon, lat])),
          },
        },
      },
    },
    layers: [
      {
        id: 'flown-edge',
        type: 'line',
        source: 'flown',
        layout,
        paint: { 'line-color': '#000', 'line-width': 6, 'line-opacity': 0.55 },
      },
      {
        id: 'flown',
        type: 'line',
        source: 'flown',
        layout,
        paint: { 'line-color': '#ff5a2a', 'line-width': 3 },
      },
    ],
  }
}

function Tools({
  film,
  raised,
  onRaise,
  all,
}: {
  film: Film
  raised: boolean
  onRaise?: () => void
  all: Place[]
}) {
  const map = useMap()
  const frame = useCompact() ? LOW : FRAME
  // The map follows its box: without this it keeps the size it was born with.
  useEffect(() => {
    const watch = new ResizeObserver(() => map.resize())
    watch.observe(map.getContainer())
    return () => watch.disconnect()
  }, [map])
  return (
    <MapTools class="top-3 right-3 compact:left-3 compact:flex-row! compact:justify-end">
      <Button
        label={raised ? t('Ver en plano') : t('Ver la altura en 3D')}
        disabled={!onRaise}
        pressed={raised}
        onClick={onRaise}
      >
        3D
      </Button>
      <Button
        icon="locate-fixed"
        label={t('Centrar en el dron')}
        disabled={!film.position}
        onClick={() => film.position && map.easeTo({ center: film.position })}
      />
      <Button
        icon="route"
        label={t('Ver todo el recorrido')}
        onClick={() => map.fitBounds(around(all), { padding: frame, maxZoom: 18 })}
      />
    </MapTools>
  )
}

/** Where the aircraft went, and where it was at this instant. */
export function Track({ data, film }: { data: Data; film: Film }) {
  const has = useSlice('basemap')
  const [raised, setRaised] = useState(false)
  const paths = useMemo(() => pieces(data), [data])
  const compact = useCompact()
  const all = useMemo(() => paths.flatMap((path) => path.map(([lon, lat]) => [lon, lat] as Place)), [paths])
  const over = useMemo(() => {
    const flat = lines(paths)
    if (!raised) return flat
    // The hole between two pieces is a point without height: no curtain hangs across it.
    const hung = paths.flatMap((path) => [
      ...path,
      [path.at(-1)?.[0] ?? 0, path.at(-1)?.[1] ?? 0, null] as [...Place, null],
    ])
    return together(flat, curtain('height', hung))
  }, [paths, raised])
  const start = useMemo(() => ({ bounds: around(all), padding: compact ? LOW : FRAME }), [all, compact])
  const home = all[0]
  if (!home) return null
  return (
    <MapView
      label={t('Recorrido del vuelo')}
      look={{ base: has?.aerial ? 'aerial' : 'streets', relief: true, raised }}
      over={over}
      start={start}
    >
      <Tools
        film={film}
        raised={raised}
        onRaise={data.altitudeRefs ? undefined : () => setRaised(!raised)}
        all={all}
      />
      <Mark at={home} kind="home" />
      {data.photos.slice(0, 200).map(
        (photo) =>
          photo.lat != null &&
          photo.lon != null && (
            <Pin key={photo.src} at={[photo.lon, photo.lat]}>
              <span class="block size-2.5 rotate-45 border border-night bg-paper" />
            </Pin>
          ),
      )}
      {film.position && <Mark at={film.position} kind="drone" turn={film.heading} />}
    </MapView>
  )
}
