import { useLayoutEffect, useMemo, useRef, useState } from 'preact/hooks'
import { Button } from '../kit/controls'
import { clamp, clock } from '../lib/format'
import { t } from '../lib/t'
import type { BlockHit } from './flyby-blocks'
import { enterGap, type FlybyPath, leaveGap, nextGap, playbackDelta, type Span } from './flyby-path'

export function Playback({
  path,
  continuous,
  missing,
  present,
  seconds,
  seek,
  playing,
  play,
  crossing,
  clear,
  practise,
}: {
  path: FlybyPath
  continuous: boolean
  missing: Span[]
  present: boolean
  seconds: number
  seek: (at: number) => void
  playing: boolean
  play: (run: boolean) => void
  crossing: (from: number, to: number) => { at: number; hit: BlockHit | null }
  clear: () => void
  practise?: () => void
}) {
  const [factor, setFactor] = useState(1)
  const { arrivals, duration } = path
  const marks = useMemo(
    () =>
      missing.map(({ start, end }) => `M${(start * 1000) / duration} 0H${(end * 1000) / duration}`).join(''),
    [missing, duration],
  )
  const gap = nextGap(missing, seconds) ?? missing[0]
  const inside = gap && seconds >= gap.start && seconds < gap.end
  const resume = inside && gap.end < duration
  const finished = seconds >= duration
  const position = useRef(seconds)
  position.current = seconds
  const contact = useRef(crossing)
  contact.current = crossing
  // Cancel the scheduled frame before painting a pause, seek or speed change.
  // A passive effect would give that frame a chance to overwrite the new time.
  useLayoutEffect(() => {
    if (!playing) return
    let last = performance.now()
    let tick = 0
    let time = position.current
    const pause = () => play(false)
    const advance = (now: number) => {
      const step = playbackDelta(now - last, factor)
      if (document.hidden || step == null) return pause()
      const next = Math.min(duration, time + step)
      const ahead = nextGap(missing, time)
      const gap = ahead && time <= ahead.start && next > ahead.start ? ahead : null
      const crossed = contact.current(time, gap?.start ?? next)
      if (gap && !crossed.hit && crossed.at >= gap.start) {
        clear()
        seek(enterGap(gap))
        return pause()
      }
      time = crossed.at
      last = now
      seek(time)
      if (time >= duration || crossed.hit) pause()
      else tick = requestAnimationFrame(advance)
    }
    tick = requestAnimationFrame(advance)
    window.addEventListener('blur', pause)
    document.addEventListener('visibilitychange', pause)
    return () => {
      cancelAnimationFrame(tick)
      window.removeEventListener('blur', pause)
      document.removeEventListener('visibilitychange', pause)
    }
  }, [playing, factor, duration, play, seek, missing, clear])
  const skip = (at: number) => {
    clear()
    play(false)
    seek(clamp(at, 0, duration))
  }
  return (
    <div class="flex items-center gap-2 tight:gap-1">
      <Button
        autofocus
        kind="primary"
        disabled={!present && !finished}
        icon={playing ? 'pause' : finished ? 'repeat' : 'play'}
        label={playing ? t('Pausa') : finished ? t('Repetir') : t('Reproducir')}
        onClick={() => {
          if (finished) {
            clear()
            seek(0)
          }
          play(!playing)
        }}
      />
      <Button
        icon="skip-back"
        label={continuous ? t('Retroceder 5 s') : t('Punto anterior')}
        disabled={seconds <= 0}
        onClick={() => skip(continuous ? seconds - 5 : (arrivals.findLast((at) => at < seconds - 0.01) ?? 0))}
      />
      <Button
        icon="skip-forward"
        label={continuous ? t('Avanzar 5 s') : t('Punto siguiente')}
        disabled={finished}
        onClick={() =>
          skip(continuous ? seconds + 5 : (arrivals.find((at) => at > seconds + 0.01) ?? duration))
        }
      />
      <span class="tabular-nums text-sm">{clock(seconds)}</span>
      <div class="relative mx-1 flex min-w-0 flex-1 items-center">
        <input
          aria-label={t('Tiempo del recorrido')}
          aria-valuetext={clock(seconds)}
          type="range"
          class="h-11 w-full min-w-0 accent-flare"
          min={0}
          step={0.1}
          data-steps={10}
          max={Math.ceil(duration * 10) / 10}
          value={seconds}
          onInput={(event) => skip(event.currentTarget.valueAsNumber)}
        />
        {marks && (
          <svg
            aria-hidden="true"
            class="pointer-events-none absolute inset-x-2 bottom-1 h-1 w-[calc(100%-1rem)] text-amber"
            viewBox="0 -2 1000 4"
            preserveAspectRatio="none"
          >
            <path stroke="currentColor" stroke-width="4" stroke-linecap="round" d={marks} />
          </svg>
        )}
      </div>
      <span class="tabular-nums text-sm">{clock(duration)}</span>
      {gap && (
        <Button
          icon={resume ? 'skip-forward' : 'triangle-alert'}
          label={resume ? t('Saltar al siguiente tramo con mapa') : t('Ir al siguiente tramo sin mapa')}
          class="text-amber"
          disabled={inside && !resume && missing.length === 1}
          onClick={() =>
            skip(resume ? leaveGap(missing, gap, duration) : enterGap(inside ? (missing[0] ?? gap) : gap))
          }
        />
      )}
      <Button
        label={t('Velocidad de reproducción')}
        class="w-16 px-1!"
        onClick={() => setFactor(factor === 8 ? 1 : factor * 2)}
      >
        {factor}×
      </Button>
      {practise && (
        <Button data-practice-open icon="crosshair" label={t('Circuito de precisión')} onClick={practise}>
          <span class="tight:hidden">{t('Practicar a mano')}</span>
        </Button>
      )}
    </div>
  )
}
