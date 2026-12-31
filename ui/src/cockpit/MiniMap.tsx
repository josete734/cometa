import type { ComponentChildren } from 'preact'
import { slice } from '../bridge/client'
import type { Around, MiniMap as Chart } from '../bridge/types'
import { Icon } from '../kit/Icon'
import { TEXT } from '../kit/layout'
import { MarkShape } from '../kit/marks'
import { cx, figure } from '../lib/format'
import { t } from '../lib/t'
import { siteName } from './FlightOptions'

/** The box the core draws for. */
const W = 176
const H = 132

function Wind({ wind }: { wind: NonNullable<Around['wind']> }) {
  return (
    <span class={cx('flex items-center gap-1', wind.tone !== 'ok' && TEXT[wind.tone])}>
      {wind.from != null && (
        // The arrow points where the wind goes, as it pushes the aircraft.
        <span style={{ transform: `rotate(${wind.from + 180}deg)` }} class="flex">
          <Icon name="navigation-2" size={13} />
        </span>
      )}
      <span class="sr-only">{t('Viento')}</span>
      {wind.text}
    </span>
  )
}

/** Where the aircraft is, and what the air around it is like. The core chooses the ground; the page draws the marks. */
export function MiniMap() {
  // With the map in the place of the picture, only what is said about the air.
  const map = slice('picture').value.map ? null : slice('mini').value
  const { wind, zone } = slice('around').value
  if (map?.workshop) return <Workshop room={map.workshop} />
  if (!map && !wind && !zone) return null
  // Without signal, how old this is matters more than the airspace.
  const line = map?.lost ? { text: map.lost, tone: 'warn' as const } : zone
  const air = wind && (
    <p class={cx('bg-night pr-2.5 pl-1.5 font-medium text-xs', map ? 'ml-auto' : 'relative py-1.5')}>
      <Wind wind={wind} />
    </p>
  )
  return (
    <figure
      aria-label={t('Mapa')}
      class={cx('cut edge bg-plate', map ? 'h-33 w-44 compact:h-30 compact:w-40' : 'w-max max-w-60')}
    >
      {map && <Ground map={map}>{air}</Ground>}
      {line && (
        <p
          class={cx(
            'relative text-balance bg-night px-1.5 font-semibold text-xs',
            map ? 'w-max max-w-[calc(100%-20px)] pl-2.5' : 'py-1.5',
            line.tone === 'ok' ? 'text-paper-2' : TEXT[line.tone],
          )}
        >
          {line.text}
        </p>
      )}
      {!map && air}
    </figure>
  )
}

function Workshop({ room }: { room: NonNullable<Chart['workshop']> }) {
  const { x, y, yaw, height, solid, outline, blocked } = room
  const level = figure(height / 100, 1)
  return (
    <figure
      class="cut edge flex h-33 w-44 items-center justify-between bg-plate px-2.5 compact:h-30 compact:w-40"
      aria-label={`${siteName(room.interior ?? 'room')} · ${t('Altura')} ${level} m`}
    >
      <svg class="h-full w-4/6" viewBox="-710 -1340 1420 1880" aria-hidden="true">
        <path d="M-600 -1200H600V400H-600Z" class="fill-plate-2" />
        <path
          d="M-600 -800H600M-600 -400H600M-600 0H600M-200 -1200V400M200 -1200V400"
          class="stroke-line"
          stroke-width="9"
        />
        <path d={outline} class="fill-line-2" />
        <path d={solid} class="fill-paper-2 stroke-paper-2" stroke-width="7" />
        <g fill="none" stroke-width="17" class="stroke-ice">
          <circle r="92" />
          <path d="M-32 -46V46M32 -46V46M-32 0H32" />
        </g>
        <g transform={`translate(${x} ${y}) rotate(${yaw})`}>
          <path d="M0 0L-194 -258Q0 -375 194 -258Z" class="fill-flare opacity-25" />
          <path d="M0 -118L78 78L0 40L-78 78Z" class="fill-flare stroke-night" stroke-width="18" />
        </g>
      </svg>
      <div class="flex h-4/5 w-[32%] flex-col items-center justify-between text-xs tabular-nums">
        <span class="text-paper-2">4 m</span>
        <svg class="min-h-0 flex-1" viewBox="0 0 120 400" aria-hidden="true">
          <path d="M33 0H87V400H33Z" class="fill-line-2" />
          {blocked.map(([low, high]) => (
            <rect key={low} x="33" y={400 - high} width="54" height={high - low} class="fill-paper-2" />
          ))}
          <path
            d="M0 0H120M0 400H120M33 100H65M33 200H65M33 300H65"
            stroke-width="6"
            class="stroke-paper-3"
          />
          <path d={`M0 ${400 - height}H120`} stroke-width="20" class="stroke-flare" />
        </svg>
        <span class="whitespace-nowrap font-medium">{level} m</span>
      </div>
    </figure>
  )
}

const line = (points: [number, number][]) => points.map(([x, y]) => `${x * W},${y * H}`).join(' ')

/** `children` share the last row with the scale, or go under it when both do not fit. */
export function Ground({ map, children }: { map: Chart; children?: ComponentChildren }) {
  const { ground, marks } = map
  const pilot = marks.find((mark) => mark.kind === 'pilot')
  const drone = marks.find((mark) => mark.kind === 'drone' || mark.kind === 'last')
  return (
    <>
      {ground && (
        // The photo is larger than its box: loose, it would stretch what the cockpit can scroll.
        <span class="absolute inset-0 contain-paint">
          <img
            src={ground.src}
            alt=""
            class="absolute max-w-none brightness-[.82] saturate-[.85]"
            style={{
              left: `${ground.x * 100}%`,
              top: `${ground.y * 100}%`,
              width: `${ground.w * 100}%`,
              height: `${ground.h * 100}%`,
            }}
          />
        </span>
      )}
      <svg class="absolute inset-0 h-full w-full" viewBox={`0 0 ${W} ${H}`} aria-hidden="true">
        {map.route.length > 1 && (
          <polyline
            points={line(map.route)}
            fill="none"
            stroke="var(--color-paper)"
            stroke-width="1.5"
            stroke-dasharray="4 3"
          />
        )}
        {map.trail.length > 1 && (
          <polyline points={line(map.trail)} fill="none" stroke="var(--color-flare)" stroke-width="2.5" />
        )}
        {pilot && drone && (
          <polyline
            points={line([
              [pilot.x, pilot.y],
              [drone.x, drone.y],
            ])}
            stroke="var(--color-ice)"
            stroke-width="1"
          />
        )}
        {marks.map((mark) => (
          <Mark key={`${mark.kind}${mark.x}${mark.y}`} mark={mark} drone={drone} />
        ))}
      </svg>
      <span class="absolute top-0 right-0 bg-night px-1.5 font-semibold text-xs">{t('N')}</span>
      <div class="absolute inset-x-0 bottom-0 flex flex-wrap items-end">
        {map.scale && (
          <span class="mb-1.5 ml-2 w-3/16 whitespace-nowrap border-paper border-b-2 text-xs [text-shadow:0_0_3px_#000,0_0_3px_#000]">
            {map.scale}
          </span>
        )}
        {children}
      </div>
      {map.note && (
        <p class="absolute inset-x-3 top-1/2 -translate-y-1/2 text-center text-paper-2 text-xs">{map.note}</p>
      )}
    </>
  )
}

type Spot = Chart['marks'][number]

function Mark({ mark: { kind, x, y, turn, label, stale }, drone }: { mark: Spot; drone?: Spot }) {
  // The drone is drawn last: beside it, the label goes over or under its row.
  const below = drone ? (y - drone.y) * H : H
  return (
    <g transform={`translate(${x * W} ${y * H})`} opacity={stale ? 0.55 : 1}>
      <g transform={`rotate(${turn ?? 0})`}>
        <MarkShape kind={kind} />
      </g>
      {label && (
        // On the side where it fits.
        <text
          x={x > 0.5 ? -9 : 9}
          y={Math.abs(below) > 16 ? 4 : below < 0 ? -12 : 20}
          text-anchor={x > 0.5 ? 'end' : 'start'}
          // The drawing shrinks with a small window; its words do not.
          class="fill-paper text-xs compact:text-sm"
          stroke="#000"
          stroke-width="3"
          paint-order="stroke"
        >
          {label}
        </text>
      )}
    </g>
  )
}
