import { useEffect, useLayoutEffect, useState } from 'preact/hooks'
import { call } from '../bridge/client'
import { Sites, siteName } from '../cockpit/FlightOptions'
import { Button, Segmented, Slider } from '../kit/controls'
import { clock, figure } from '../lib/format'
import { t } from '../lib/t'
import type { Interior, Site, Vec } from '../world/types'
import { Forecast, type Trial } from './Forecast'
import { Side } from './Side'
import type { IndoorRoutes } from './types'

interface Run extends Trial {
  interior: Interior
  solids: [number, number, number, number, number, number][]
  distance: number
  nearest: number
  closest: number
  reached: number
  end: 'complete' | 'clearance' | 'timeout' | 'flight'
  webgl: boolean
}

const axes = [
  [-5.7, 5.7],
  [-3.7, 11.7],
  [0.35, 3.45],
] as const

/** The drawing is a horizontal cut at the selected gate. The verdict uses all
 * three dimensions and the actual trajectory, including climbs and braking. */
function Plan({
  points,
  selected,
  select,
  film,
  pending,
  move,
}: {
  points: Vec[]
  selected: number
  select: (i: number) => void
  film: Run
  pending: boolean
  move: (p: Vec) => void
}) {
  const z = points[selected]?.[2] ?? 1.2
  const closest = film.samples.find((s) => s.t === film.closest)?.drone
  const xy = ([x, y]: Vec) => `${x},${-y}`
  const ink = film.complete ? '#8fe3b0' : '#ffb759'
  return (
    <div class="absolute inset-0 flex flex-col items-center gap-2 p-3 pt-16">
      <button
        type="button"
        class="relative min-h-0 flex-1 w-full cursor-crosshair"
        aria-label={t('Colocar el punto en el plano')}
        tabIndex={-1}
        onClick={(e) => {
          if (!e.detail) return
          const matrix = e.currentTarget.querySelector('svg')?.getScreenCTM()
          if (!matrix) return
          const { x, y } = new DOMPoint(e.clientX, e.clientY).matrixTransform(matrix.inverse())
          if (Math.abs(x) > 6 || y < -12 || y > 4) return
          const target = points.findIndex((p) => Math.hypot(p[0] - x, p[1] + y) <= 0.4)
          if (target >= 0 && target !== selected) {
            select(target)
            return
          }
          move([
            Math.max(-5.7, Math.min(5.7, Math.round(x * 20) / 20)),
            Math.max(-3.7, Math.min(11.7, -Math.round(y * 20) / 20)),
            z,
          ])
        }}
      >
        <svg aria-hidden="true" viewBox="-6.6 -12.6 13.2 17.2" class="size-full absolute inset-0">
          <defs>
            <pattern id="metres" x="0" y="0" width="1" height="1" patternUnits="userSpaceOnUse">
              <path d="M1 0H0V1" fill="none" stroke="#45505b" stroke-width=".023" />
            </pattern>
          </defs>
          <rect x="-6" y="-12" width="12" height="16" fill="#192027" />
          <rect x="-6" y="-12" width="12" height="16" fill="url(#metres)" />
          {film.solids.map(([x, y, a, r, b, c], i) => (
            <rect
              key={[i, x, y, a].join()}
              x={x}
              y={-b}
              width={r - x}
              height={b - y}
              fill={a <= z && z <= c ? '#89929a' : '#445059'}
              stroke="#a9b5b9"
              stroke-width=".02"
              opacity={a <= z && z <= c ? 1 : 0.34}
            />
          ))}
          <polyline
            points={`0,0 ${points.map(xy).join(' ')}`}
            fill="none"
            stroke="white"
            opacity=".8"
            stroke-dasharray=".18 .16"
            stroke-width=".064"
          />
          {!pending && (
            <polyline
              points={film.samples.map((s) => xy(s.drone)).join(' ')}
              fill="none"
              stroke={ink}
              stroke-width=".107"
              stroke-linejoin="round"
            />
          )}
          <circle r=".37" fill="#222" stroke="white" stroke-width=".04" />
          <text fill="white" font-size=".42" text-anchor="middle" y=".14">
            H
          </text>
          {points.map((p, i) => (
            <g key={[i, ...p].join()} transform={`translate(${xy(p)})`}>
              <circle
                r=".4"
                stroke="white"
                stroke-width=".037"
                fill={i === selected ? '#ee5020' : '#18232b'}
              />
              <text fill="white" font-size=".46" font-weight="600" text-anchor="middle" y=".155">
                {i + 1}
              </text>
            </g>
          ))}
          {!pending && closest && (
            <circle cx={closest[0]} cy={-closest[1]} r=".54" fill="none" stroke={ink} stroke-width=".078" />
          )}
        </svg>
      </button>
      <p class="text-sm text-ice text-center">{t('Toca el plano para mover el punto')} · 1 m</p>
    </div>
  )
}

// Four in-memory drafts only. They survive tab changes but never enter a pilot
// profile, map library, flight recorder or cockpit command.
type Draft = { route: 'direct' | 'loop'; points: Vec[]; selected: number; speed: number }
const drafts = new Map<Interior, Draft>()
let lastRoom: Interior = 'room'

export function Indoor({ rooms, site, back }: { rooms: IndoorRoutes; site: Site; back: () => void }) {
  const [room, setRoom] = useState(rooms.selected ?? lastRoom)
  const saved = drafts.get(room)
  const [route, setRoute] = useState<Draft['route']>(saved?.route ?? 'direct')
  const [points, setPoints] = useState(saved?.points ?? rooms[room][0])
  const [selected, select] = useState(saved?.selected ?? 0)
  const [speed, setSpeed] = useState(saved?.speed ?? 1.15)
  useLayoutEffect(() => {
    lastRoom = room
    drafts.set(room, { route, points, selected, speed })
  }, [room, route, points, selected, speed])
  const [result, setResult] = useState<{ key: string; film: Run | null }>()
  const key = JSON.stringify({ room, points, speed, site })
  const pending = result?.key !== key
  const film =
    !pending || (result?.film?.site === site && result.film.interior === room) ? result?.film : undefined
  useEffect(() => {
    let current = true
    const delay = setTimeout(() => {
      const finish = (data: Run | null) => {
        if (current)
          setResult({
            key,
            film: data?.interior === room && data.site === site && data.samples.length ? data : null,
          })
      }
      call<Run | null>('pilot.indoor', { room, points, speed }).then(finish, () => finish(null))
    }, 130)
    return () => {
      current = false
      clearTimeout(delay)
    }
  }, [key, room, points, speed, site])
  const preset = (to: Interior, kind: typeof route) => {
    setRoom(to)
    setRoute(kind)
    select(0)
    setPoints(rooms[to][kind === 'loop' ? 1 : 0])
  }
  const changeRoom = (to: Interior) => {
    const draft = drafts.get(to)
    if (!draft) {
      preset(to, route)
      return
    }
    setRoom(to)
    setRoute(draft.route)
    select(draft.selected)
    setPoints(draft.points)
    setSpeed(draft.speed)
  }
  const point = points[selected]
  if (!point) return null
  const move = (p: Vec) => setPoints(points.map((v, i) => (i === selected ? p : v)))
  const map = film && (
    <Plan pending={pending} points={points} select={select} selected={selected} film={film} move={move} />
  )
  return (
    <>
      <Side
        foot={
          <div role="status" aria-busy={pending} data-indoor={room} class="grid gap-1">
            {pending && film ? (
              t('Calculando…')
            ) : film ? (
              <>
                <p class={film.complete ? 'text-ice' : 'text-amber'}>
                  {film.complete
                    ? t('Completado')
                    : film.end === 'clearance'
                      ? t('Parada por proximidad')
                      : film.end === 'timeout'
                        ? t('Tiempo agotado')
                        : t('Vuelo interrumpido')}{' '}
                  · {film.reached}/{points.length}
                </p>
                <p class="text-sm tabular-nums">
                  {figure(film.distance, 1)} m · {clock(film.samples.at(-1)?.t ?? 0)} · {t('Margen mínimo')}{' '}
                  {figure(film.nearest * 100, 0)} cm
                </p>
              </>
            ) : film === null ? (
              t('No disponible')
            ) : (
              t('Preparando la escena')
            )}
          </div>
        }
      >
        <div class="grid gap-2 p-4 compact:p-3">
          <Button onClick={back}>{t('Exteriores')}</Button>
          <h2 class="font-medium">
            {t('Vuelo en interiores')} · {siteName(room)}
          </h2>
          <Sites value={room} planner indoor={changeRoom} />
          <Segmented
            label={t('Ruta')}
            value={route}
            options={[
              { value: 'direct', label: t('Directa') },
              { value: 'loop', label: t('Circuito') },
            ]}
            onChange={(to) => preset(room, to)}
          />
          <div>
            {t('Velocidad')}
            <Slider
              label={t('Velocidad')}
              min={0.5}
              max={1.6}
              step={0.05}
              value={speed}
              format={(n) => `${figure(n, 2)} m/s`}
              onChange={setSpeed}
            />
          </div>
          <Segmented
            class="*:px-1 text-sm"
            label={t('Punto de paso')}
            value={String(selected)}
            options={points.map((_, i) => ({ value: String(i), label: String(i + 1) }))}
            onChange={(to) => select(Number(to))}
          />
          {axes.map(([min, max], i) => {
            const label = [t('Este'), t('Norte'), t('Altura')][i] ?? ''
            return (
              <div key={label} class="text-sm text-ice">
                {label}
                <Slider
                  label={label}
                  min={min}
                  max={max}
                  step={0.05}
                  value={point[i] ?? 0}
                  format={(n) => `${figure(n, 2)} m`}
                  onChange={(v) => {
                    const p: Vec = [...point]
                    p[i] = v
                    move(p)
                  }}
                />
              </div>
            )
          })}
          <div class="grid grid-cols-2 gap-1">
            <Button
              class="px-1! text-sm"
              disabled={points.length >= 8}
              onClick={() => {
                const next = points.slice()
                next.splice(selected + 1, 0, [
                  point[0],
                  Math.round((point[1] + (point[1] <= 10.7 ? 1 : -1)) * 100) / 100,
                  point[2],
                ])
                setPoints(next)
                select(selected + 1)
              }}
            >
              {t('Añadir')}
            </Button>
            <Button
              class="px-1! text-sm"
              disabled={points.length <= 1}
              onClick={() => {
                setPoints(points.filter((_, i) => i !== selected))
                select(Math.max(0, selected - 1))
              }}
            >
              {t('Quitar')}
            </Button>
          </div>
          <Button class="text-sm" onClick={() => preset(room, route)}>
            {t('Restaurar ruta')}
          </Button>
          <p class="text-sm text-ice">
            {t('Simulación local con vuelo asistido. Se detiene a 9 cm de un obstáculo.')}
          </p>
        </div>
      </Side>
      <div class="relative tight:min-h-[30rem] min-w-0 flex-1 bg-night">
        {film?.webgl ? (
          <Forecast site={site} indoor={film} pending={pending} timedLoss={false}>
            {map}
          </Forecast>
        ) : (
          map
        )}
      </div>
    </>
  )
}
