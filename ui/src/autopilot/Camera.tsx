import { useEffect, useRef, useState } from 'preact/hooks'
import { call, slice } from '../bridge/client'
import { cx } from '../lib/format'
import { msg, t } from '../lib/t'
import { showReplay } from '../world/host'
import { project } from '../world/math'
import { type Footage, follow, shot } from './footage'

/** The shape of the picture in the cockpit. */
const RATIO = 16 / 9

/** What keeps the scene from drawing a replay. The core comes first: it needs the pictures of the flight. */
export const trouble = () =>
  slice('scene').peek()?.readback
    ? msg('Con la visión o la emisión en marcha, el repaso solo se ve en el mapa.')
    : msg('No se puede mostrar la cámara. El repaso sigue en el mapa.')

/** Whether it is worth trying. */
export const canFilm = () => slice('scene').peek()?.readback === false

/**
 * What the camera had in front during the finished manoeuvre, drawn again from what was recorded.
 * It follows the clock of the review and only reads: `onFail` hears when it cannot be shown.
 */
export function Camera({ onFail }: { onFail: () => void }) {
  const box = useRef<HTMLDivElement>(null)
  const mark = useRef<HTMLSpanElement>(null)
  const [footage, setFootage] = useState<Footage | null>(null)
  const [ready, setReady] = useState(false)
  // biome-ignore lint/correctness/useExhaustiveDependencies: another review mounts another camera.
  useEffect(() => {
    const clock = follow()
    const quiet = slice('playhead').subscribe((head) => head && clock.hear(head, performance.now()))
    let gone = false
    let leave = () => {}
    const show = (got: Footage | null) => {
      if (gone) return
      if (!got?.samples.length || !box.current) return onFail()
      setFootage(got)
      const view = (now: number) => {
        const { pose, mark: to } = shot(got, clock.at(now))
        const pin = mark.current
        if (pin) {
          const [x, y] = project(pose, to, RATIO) ?? [-1, -1]
          pin.hidden = !(x >= 0 && x <= 1 && y >= 0 && y <= 1)
          pin.style.left = `${x * 100}%`
          pin.style.top = `${y * 100}%`
        }
        if (box.current) box.current.dataset.replayAt = pose.time?.toFixed(2)
        setReady(true)
        return pose
      }
      leave = showReplay({ box: box.current, view, onEnd: onFail })
    }
    call<Footage | null>('pilot.camera').then(show, () => show(null))
    return () => {
      gone = true
      leave()
      quiet()
    }
  }, [])
  return (
    <div data-replay-camera={ready ? 'on' : 'loading'} class="@container-size absolute inset-0 bg-night">
      <div
        class="absolute top-1/2 left-1/2 -translate-x-1/2 -translate-y-1/2 overflow-hidden"
        style={{ aspectRatio: RATIO, width: `min(100cqw, calc(100cqh * ${RATIO}))` }}
      >
        <div ref={box} class="absolute inset-0" />
        <span
          ref={mark}
          data-replay-mark
          hidden
          class="absolute grid -translate-x-1/2 -translate-y-full justify-items-center gap-1 pb-1 text-ice"
        >
          <span class="on-video whitespace-nowrap font-medium text-sm">{footage?.label}</span>
          <span class="size-2 rotate-45 bg-current" />
        </span>
      </div>
      <p
        role="status"
        class={cx(
          'absolute bg-night/70 px-2 py-1 font-medium text-sm',
          ready
            ? 'top-3 right-3 compact:top-1 compact:right-1'
            : 'top-1/2 left-1/2 -translate-x-1/2 -translate-y-1/2 text-paper-2',
        )}
      >
        {ready ? t('Reconstrucción 3D') : t('Preparando la escena')}
      </p>
      {ready && (
        <span class="absolute right-1 bottom-1 max-w-[calc(100%-8px)] bg-night/70 px-1 text-right text-paper text-xs">
          {footage?.credit}
        </span>
      )}
    </div>
  )
}
