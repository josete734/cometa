import { useEffect, useRef, useState } from 'preact/hooks'
import { ask, leaving, linked } from '../bridge/client'
import { Button, Switch } from '../kit/controls'
import { Progress } from '../kit/lists'
import { bytes, cx } from '../lib/format'
import { t } from '../lib/t'
import type { Voice } from './types'

const BARS = 64

/**
 * The thread over the question field. While Cometa listens it draws the voice:
 * one stroke per level heard, the newest on the right.
 */
export function Wave({ voice }: { voice: Voice }) {
  const [heard, setHeard] = useState<number[]>([])
  const listening = voice.state === 'listening'
  const level = useRef(voice.level)
  level.current = voice.level
  useEffect(() => {
    if (!listening) return setHeard([])
    const timer = setInterval(() => setHeard((was) => [...was, level.current].slice(-BARS)), 80)
    return () => clearInterval(timer)
  }, [listening])
  return (
    <svg class="h-6 w-full" viewBox={`0 0 ${BARS * 8} 24`} preserveAspectRatio="none" aria-hidden="true">
      <path
        d={`M0 12H${BARS * 8}`}
        stroke={listening ? 'var(--color-flare)' : 'var(--color-line)'}
        stroke-width="2"
        vector-effect="non-scaling-stroke"
      />
      <path
        d={heard
          .map((v, i) => {
            const half = 1 + v * 11
            return `M${(BARS - heard.length + i) * 8 + 4} ${12 - half}V${12 + half}`
          })
          .join('')}
        stroke="var(--color-flare)"
        stroke-width="3"
        vector-effect="non-scaling-stroke"
      />
    </svg>
  )
}

/**
 * Hold to talk. With a mouse or a finger it listens while pressed; with the
 * keyboard or the gamepad, one press starts and the next one ends.
 */
export function Talk({ voice }: { voice: Voice }) {
  const [held, setHeld] = useState(false)
  const allowed = linked.value && !leaving.value && voice.state !== 'transcribing'
  useEffect(() => {
    if (!held) return
    if (!allowed || document.hidden) {
      setHeld(false)
      return
    }
    // The core lets go by itself if the page stops saying so.
    const say = () => ask('voice.hold', { on: true })
    say()
    const beat = setInterval(say, 400)
    const release = () => setHeld(false)
    const stop = setTimeout(release, voice.limit * 1000)
    window.addEventListener('blur', release)
    window.addEventListener('pagehide', release)
    document.addEventListener('visibilitychange', release)
    return () => {
      window.removeEventListener('blur', release)
      window.removeEventListener('pagehide', release)
      document.removeEventListener('visibilitychange', release)
      clearInterval(beat)
      clearTimeout(stop)
      ask('voice.hold', { on: false })
    }
  }, [held, voice.limit, allowed])
  return (
    <Button
      data-talk
      disabled={!allowed}
      icon="mic"
      label={held ? t('Dejar de hablar') : t('Mantén para hablar')}
      pressed={held}
      busy={voice.state === 'transcribing'}
      class="touch-none"
      onPointerDown={(event) => {
        if (!event.isPrimary || event.button !== 0) return
        event.currentTarget.setPointerCapture(event.pointerId)
        setHeld(true)
      }}
      onPointerUp={() => setHeld(false)}
      onPointerCancel={() => setHeld(false)}
      onLostPointerCapture={() => setHeld(false)}
      // A click without a pointer: Enter, Space or the A of the gamepad.
      onClick={(event) => event.detail === 0 && setHeld(!held)}
    />
  )
}

/** The switch that lets the microphone be used, and the model it needs. */
export function VoiceSetup({ voice }: { voice: Voice }) {
  const { download } = voice
  return (
    <section class="grid grid-cols-1 gap-2">
      <div class="flex items-center gap-3">
        <h2 class="mr-auto font-semibold text-md">{t('Voz')}</h2>
        <Switch
          label={t('Preguntar hablando')}
          on={voice.on}
          onChange={(on) => ask('voice.enable', { on })}
        />
      </div>
      <p class="text-paper-2 text-sm">
        {t('Mantén F12 o el botón del micrófono y pregunta. El audio no sale de este equipo ni se guarda.')}
      </p>
      {voice.on && !voice.compiled && (
        <p class="text-amber text-sm">{t('Esta versión de Cometa no incluye la voz.')}</p>
      )}
      {voice.on && voice.flying && (
        <p class="text-amber text-sm">{t('En vuelo real el micrófono no escucha.')}</p>
      )}
      {voice.on && voice.compiled && voice.model === 'missing' && (
        <div class="grid justify-items-start gap-2">
          {download ? (
            <>
              <div class="w-full">
                <Progress
                  label={t('Descargando la voz')}
                  detail={t('Descargados ~ de ~', bytes(download.done), bytes(download.total))}
                  value={download.total ? download.done / download.total : null}
                />
              </div>
              <Button kind="quiet" onClick={() => ask('voice.download.cancel')}>
                {t('Cancelar la descarga')}
              </Button>
            </>
          ) : voice.canDownload ? (
            <>
              <p class={cx('text-sm', voice.downloadError ? 'text-red' : 'text-paper-2')}>
                {voice.downloadError ?? t('Para entenderte hace falta descargar un archivo, una sola vez.')}
              </p>
              <Button onClick={() => ask('voice.download')}>
                {t('Descargar (~)', bytes(voice.modelBytes))}
              </Button>
            </>
          ) : (
            <p class="text-amber text-sm">{t('No se encuentra el archivo de voz elegido en los ajustes.')}</p>
          )}
        </div>
      )}
    </section>
  )
}
