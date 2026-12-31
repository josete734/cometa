import { signal } from '@preact/signals'
import { onNav, post } from './client'
import { closeOwn, navigate, typing } from './nav'

/**
 * Raw keyboard for the core. The page never turns keys into flight orders: it
 * reports what is held and whether the window has focus, and Rust applies the
 * input gate. Without a heartbeat the core goes back to neutral by itself.
 */
const down = new Set<string>()
/** The «land now» button is being held. */
export const holding = signal(false)
const HEARTBEAT_MS = 50

/** Letters by what they print; on other alphabets, by where they are. */
export function keyName(event: Pick<KeyboardEvent, 'key' | 'code'>): string {
  if (/^[a-z0-9]$/i.test(event.key)) return event.key.toUpperCase()
  const place = /^(?:Key|Digit)(.)$/.exec(event.code)
  return place?.[1] ?? (event.key === ' ' ? 'Space' : event.key)
}

function beat() {
  post({
    t: 'hb',
    down: [...down],
    focus: document.hasFocus(),
    typing: typing(document.activeElement),
    force: holding.value,
  })
}

function release() {
  down.clear()
  holding.value = false
  beat()
}

export function startKeyboard() {
  const root = document.documentElement
  const camera = new Set<string>()
  const onKey = (event: KeyboardEvent) => {
    const name = keyName(event)
    const pressed = event.type === 'keydown'
    root.classList.remove('pad')
    // A button can disappear while held, briefly returning focus to body.
    // Keep movement in the viewer, including repeats after it closes. A
    // release for a key already reported before opening must still get out.
    if (!pressed && camera.delete(name) && !down.has(name)) return
    if (pressed && camera.has(name) && event.repeat) return
    if (pressed && /^(Arrow|PageUp$|PageDown$|[WASD]$)/.test(name)) {
      camera.delete(name)
      const owner =
        (event.target instanceof Element && event.target.closest('dialog')) ||
        document.querySelector('dialog[data-map-camera][open]')
      if (owner?.hasAttribute('data-map-camera') && (name.length > 1 || owner.hasAttribute('data-urban'))) {
        camera.add(name)
        return
      }
    }
    if (pressed) down.add(name)
    else down.delete(name)
    // While Cmd is held macOS never says that the other keys went up.
    if (name === 'Meta' && !pressed) down.clear()
    const { layer } = root.dataset
    const inField = typing(event.target)
    if (name === 'Escape' && pressed && closeOwn()) {
      event.preventDefault()
      return
    }
    // In the cockpit these belong to the aircraft. Enter would press again the last button used.
    const flight = layer === 'cockpit' && !inField && /^(Arrow|(Tab|Space|Enter|Home)$)/.test(name)
    if (flight || /^F\d+$/.test(name)) event.preventDefault()
    // The buttons of a question sit side by side.
    if (layer === 'dialog' && pressed && !inField && /^Arrow(Left|Right)$/.test(name))
      navigate(name === 'ArrowLeft' ? 'left' : 'right')
    post({
      t: 'key',
      k: name,
      d: pressed,
      r: event.repeat,
      shift: event.shiftKey,
      ctrl: event.ctrlKey,
      alt: event.altKey,
      meta: event.metaKey,
      typing: inField,
    })
  }
  onNav(navigate)
  addEventListener('pointerdown', () => root.classList.remove('pad'), true)
  // The browser's menu offers «Reload». In a field or over selected text it is the one to copy and paste.
  addEventListener('contextmenu', (event) => {
    const field = typing(event.target) && !(event.target instanceof HTMLSelectElement)
    if (!field && getSelection()?.isCollapsed !== false) event.preventDefault()
  })
  addEventListener('keydown', onKey, true)
  addEventListener('keyup', onKey, true)
  addEventListener('blur', release)
  addEventListener('focus', beat)
  addEventListener('focusin', beat)
  addEventListener('focusout', beat)
  document.addEventListener('visibilitychange', () => document.hidden && release())
  holding.subscribe(beat)
  let ticks = 0
  setInterval(() => {
    // Held input beats at 20 Hz; an idle page once a second, to say it is alive.
    if (down.size || holding.value || ++ticks % 20 === 0) beat()
  }, HEARTBEAT_MS)
}
