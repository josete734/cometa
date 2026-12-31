import { postBinary, slice } from '../bridge/client'
import { camera, governor, pictureSize, rehearsalScale, sameFrame, skyView, steady } from './math'
import { createRenderer, READBACK } from './renderer'
import { load } from './scene'
import type { Pose, Scene } from './types'

/**
 * One canvas for the whole application: it moves between the cockpit and the
 * pages without loading anything again, and whoever showed it before keeps a
 * copy. It draws while it is on screen and tells the core so; when it cannot,
 * the core paints instead.
 */

/** How often the core hears that the page is drawing. */
const REPORT_MS = 250
const RETRY_MS = 10_000
/** The core gets 30 pictures a second on average: few screens give a turn every thirtieth. */
const PICTURE_MS = 1000 / 30
/** Without anyone to show it to, the world is let go: it takes 200 MB. */
const UNUSED_MS = 30_000
const RELEASED = 'released'

function makeCanvas() {
  const surface = document.createElement('canvas')
  surface.className = 'invisible block h-full w-full'
  surface.setAttribute('aria-hidden', 'true')
  surface.addEventListener('webglcontextlost', (event) => {
    if (surface === canvas) lost(event)
  })
  surface.addEventListener('webglcontextrestored', () => {
    if (surface === canvas) failed = ''
  })
  return surface
}
let canvas = makeCanvas()
let loaded: Scene['site']

type Renderer = ReturnType<typeof createRenderer>
let renderer: Renderer | null = null
let gl: WebGL2RenderingContext | null = null
let failed = ''
let loading = false

/** Everyone showing the world. The last one has the canvas; the others, their copy. */
const hosts: { box: HTMLElement; copy: HTMLCanvasElement }[] = []

/** A finished manoeuvre, drawn again with the same scene for whoever reviews it. */
export interface Replay {
  box: HTMLElement
  /** A disposable forecast can be viewed before any simulator starts. */
  offline?: Scene
  /** What its camera had in front, for the picture of `now`. */
  view: (now: number) => Pose
  /** It had to stop on its own. */
  onEnd: () => void
}
/**
 * It borrows the canvas from the live world, which keeps its copies and its beat. The core never
 * hears of it: no report, picture or mark of a replay may pass for the flight behind it.
 */
let guest: (Replay & { drawn: Pose | null; at: number; scale: ReturnType<typeof rehearsalScale> }) | null =
  null
let frame = 0
let unused = 0

let current: Pose | null = null
let drawn: Pose | null = null
/** Width and height of the last live picture: a replay has others. */
let size = [0, 0]
let painted: number | null = null
let lastDraw = 0
/** When the core is owed its next picture. */
let due = 0
let reported = 0
/**
 * Usual time between two turns of the screen, and whether the last one drew. It starts below
 * that of any screen: resting too much is what shows how long they are.
 */
let turn = 4
let drew = false
let lastTurn = 0
let lastTick = 0
let intervals: number[] = []
let images = 0
let adapt = governor()
let factor = 1

const flight = steady()
slice('pose').subscribe((pose) => flight.hear(pose, performance.now()))

const encoder = new TextEncoder()
function say(report: Record<string, unknown>) {
  if (guest && (!hosts.length || !slice('scene').peek())) return
  const json = encoder.encode(JSON.stringify(report))
  const message = new Uint8Array(json.length + 1)
  message[0] = 1
  message.set(json, 1)
  postBinary(message)
}

/** A new flight, renderer or visible session starts with a fresh frame and clock. */
function resetFrames() {
  renderer?.discard()
  drawn = null
  if (guest) guest.drawn = null
  due = reported = lastTick = lastTurn = lastDraw = images = 0
  drew = false
  intervals = []
}

/** Shows or hides every picture of the world: hidden, the one of the core is seen. */
function reveal(on: boolean) {
  if (!on) camera.value = null
  if (!guest) canvas.classList.toggle('invisible', !on)
  for (const { copy } of hosts) copy.classList.toggle('invisible', !on)
}

/** A canvas that changes size loses its picture: only for whoever is about to draw. */
function fitCanvas(width: number, height: number) {
  if (canvas.width === width && canvas.height === height) return
  canvas.width = width
  canvas.height = height
}

/** Whether it is too soon after `last`: the nearest whole number of refreshes, allowing for jitter. */
const early = (now: number, last: number, rest: number) => now - last < (Math.round(rest / turn) - 0.5) * turn

/** What has just been drawn, for the small ones. Only valid in the turn that drew it. */
function mirror() {
  for (const { box, copy } of hosts) {
    if (!copy.isConnected) continue
    const [width, height] = pictureSize(box.clientWidth, box.clientHeight, devicePixelRatio, 1)
    if (copy.width !== width || copy.height !== height) {
      copy.width = width
      copy.height = height
    }
    copy.getContext('2d', { alpha: false })?.drawImage(canvas, 0, 0, width, height)
  }
}

function fail(why: unknown, retry = true) {
  failed = String(why instanceof Error ? why.message : why).slice(0, 200)
  resetFrames()
  renderer = null
  reveal(false)
  say({ state: 'off', why: failed })
  console.warn('world', failed)
  if (retry)
    setTimeout(() => {
      failed = ''
    }, RETRY_MS)
}

async function prepare(scene: Scene) {
  loading = true
  say({ state: 'loading' })
  try {
    gl ??= canvas.getContext('webgl2', {
      alpha: false,
      antialias: false,
      depth: false,
      powerPreference: 'high-performance',
    })
    if (!gl) throw new Error('WebGL 2')
    const assets = await load(scene.version, scene.site)
    if (
      !(hosts.length || guest) ||
      document.hidden ||
      gl.isContextLost() ||
      (slice('scene').peek() ?? guest?.offline)?.site !== scene.site
    ) {
      for (const image of [assets.sky, ...assets.photos.map((photo) => photo.image)]) image.close()
      if (gl.isContextLost()) throw new Error('context lost')
      return
    }
    renderer = createRenderer(gl, assets)
    loaded = scene.site
    resetFrames()
  } catch (error) {
    fail(error)
  } finally {
    loading = false
  }
}

function lost(event: Event) {
  // Asks the browser to give the context back.
  event.preventDefault()
  if (failed !== RELEASED) fail('context lost', false)
}

// Release all textures, shadow maps and mesh buffers together. The old
// canvas must not signal a lost context on behalf of the next landscape.
function changeField() {
  resetFrames()
  reveal(false)
  current = null
  painted = null
  renderer = null
  const previous = canvas
  canvas = makeCanvas()
  previous.replaceWith(canvas)
  gl?.getExtension('WEBGL_lose_context')?.loseContext()
  gl = null
  factor = 1
  adapt = governor()
}

function visibility() {
  if (!hosts.length && !guest) return
  if (document.hidden) {
    if (frame) cancelAnimationFrame(frame)
    frame = 0
    resetFrames()
    say({ state: 'off', why: 'hidden' })
  } else if (!frame) {
    say({ state: 'loading' })
    frame = requestAnimationFrame(tick)
  }
}
document.addEventListener('visibilitychange', visibility)

function tick(now: number) {
  if (document.hidden || !(hosts.length || guest)) return
  frame = requestAnimationFrame(tick)
  const liveScene = slice('scene').peek()
  const scene = liveScene ?? guest?.offline
  // Before anything else: what is detected, recorded or streamed is never a replay.
  if (
    guest &&
    (!scene ||
      scene.readback ||
      (guest.offline && guest.offline.site !== scene.site) ||
      (failed && failed !== RELEASED))
  )
    stop(guest)
  if (scene && renderer && scene.site !== loaded) {
    if (guest?.drawn && !guest.offline) stop(guest)
    changeField()
  }
  if (hosts.length) live(now, liveScene)
  if (guest && scene) again(guest, now, scene)
}

function live(now: number, scene: Scene | null) {
  if (!scene) {
    if (current) resetFrames()
    current = null
    painted = null
    reveal(false)
    return
  }
  if (!renderer) {
    if (!loading && !failed) void prepare(scene)
    if (now - reported >= REPORT_MS) {
      reported = now
      say(failed ? { state: 'off', why: failed } : { state: 'loading' })
    }
    return
  }
  const received = flight.at(now)
  if (!received || received.site !== scene.site) return
  // Scene and pose travel on different schedules. If the readback request
  // wins the race, the very first recorded image must still be onboard.
  const view = skyView(
    scene.readback && received.observer ? { ...received, observer: null } : received,
    scene.site,
  )
  if (
    current &&
    (current.epoch !== view.epoch ||
      current.workshop !== view.workshop ||
      current.interior !== view.interior ||
      !!current.observer !== !!view.observer)
  ) {
    resetFrames()
    painted = null
  }
  current = view
  // The pending pixels belong to the old view until this check, even on a
  // refresh we later skip to save power.
  if (scene.readback) {
    const picture = renderer.collect(performance.now())
    if (picture) postBinary(picture)
  } else if (due) {
    renderer.discard()
    due = 0
  }

  const wait = now - lastTurn
  lastTurn = now
  if (wait > 0 && wait < 100 && (!drew || wait < turn * 0.75)) turn += (wait - turn) / 20
  drew = false
  const ack = view.gesture != null && view.gesture !== painted
  // The first picture of a command takes the very next turn. Normally rest.
  if (!ack && lastTick && early(now, lastTick, scene.rest)) return
  lastTick = now
  const host = hosts.at(-1)?.box
  if (!host?.clientWidth || !host.clientHeight) return

  // A recording goes on with the menu open: it must not become the picture of its corner.
  const grow = scene.readback ? Math.max(1, READBACK[0] / host.clientWidth / devicePixelRatio) : 1
  const [width, height] = pictureSize(
    host.clientWidth * grow,
    host.clientHeight * grow,
    devicePixelRatio,
    Math.min(scene.quality, 1) * factor,
    scene.quality === 2,
  )
  if (size[0] !== width || size[1] !== height) {
    size = [width, height]
    drawn = null
  }
  canvas.style.imageRendering = scene.fast ? 'pixelated' : 'auto'

  const changed = !sameFrame(drawn, view)
  try {
    if (changed || ack) {
      fitCanvas(width, height)
      renderer.draw(view, width, height, view.walker)
      drew = true
      if (guest) guest.drawn = null
      if (ack) {
        painted = view.gesture ?? null
        say({ state: 'painted', epoch: view.epoch, seq: view.seq, gesture: painted })
      }
      mirror()
      drawn = view
      camera.value = view.observer ? null : view
      reveal(true)
    }
    // The resolved buffer survives presentation. Recording a motionless view
    // needs a copy, not a second render. After a stall never queue a backlog.
    if (scene.readback && now >= due - 3 && renderer.capture(now)) {
      due = (now - due < PICTURE_MS ? due : now) + PICTURE_MS
    }
  } catch (error) {
    fail(error)
    return
  }

  if (changed) {
    // Keep long stalls. The governor sees a single screen turn, not the
    // deliberate rest between images or the time spent in a paused menu.
    if (lastDraw && now > lastDraw) {
      intervals.push(Math.round((now - lastDraw) * 100) / 100)
      factor = adapt(wait)
    }
    lastDraw = now
    images++
  } else if (now - lastDraw >= REPORT_MS) {
    lastDraw = 0
  }
  if (!reported || now - reported >= REPORT_MS) {
    const fps = reported ? (images * 1000) / (now - reported) : 0
    reported = now
    canvas.dataset.fps = fps.toFixed(0)
    canvas.dataset.size = `${width}x${height}`
    say({
      state: 'on',
      w: width,
      h: height,
      fps,
      gpu: renderer.card,
      ms: intervals,
      epoch: view.epoch,
      seq: view.seq,
      drawn: images,
    })
    intervals = []
    images = 0
  }
}

/** Draws the replay, last: whatever the live world left on the canvas this turn is already copied. */
function again(replay: NonNullable<typeof guest>, now: number, scene: Scene) {
  if (!renderer) {
    if (!loading && !failed) void prepare(scene)
    return
  }
  const { box } = replay
  if (!box.clientWidth || !box.clientHeight) return
  if (replay.drawn && early(now, replay.at, scene.rest)) return
  try {
    const view = skyView(replay.view(now), scene.site)
    const scale = replay.offline && scene.quality === 2 ? replay.scale(now, view.time, scene.rest) : factor
    const [width, height] = pictureSize(
      box.clientWidth,
      box.clientHeight,
      devicePixelRatio,
      Math.min(scene.quality, 1) * scale,
      scene.quality === 2,
    )
    if (sameFrame(replay.drawn, view) && canvas.width === width && canvas.height === height) return
    fitCanvas(width, height)
    canvas.style.imageRendering = scene.fast ? 'pixelated' : 'auto'
    renderer.draw(view, width, height, view.walker)
    canvas.classList.remove('invisible')
    replay.drawn = view
    replay.at = now
    drew = true
  } catch (error) {
    console.warn('replay', error)
    stop(replay)
  }
}

/** The last one gets the canvas and the rest their copy, drawn again at once. */
function settle() {
  for (const { box, copy } of guest ? hosts : hosts.slice(0, -1)) box.append(copy)
  const last = hosts.at(-1)
  if (guest) guest.box.append(canvas)
  else if (last) {
    last.copy.remove()
    last.box.append(canvas)
  } else canvas.remove()
  drawn = null
  lastTick = 0
}

/** Losing the context frees its pictures. It comes back empty, for the next time. */
function release() {
  const context = gl?.getExtension('WEBGL_lose_context')
  if (!context) return
  failed = RELEASED
  renderer = null
  reveal(false)
  context.loseContext()
  setTimeout(() => context.restoreContext(), 1000)
}

/** Shows the world inside `box` until the function it returns is called. */
export function show(box: HTMLElement) {
  const copy = document.createElement('canvas')
  copy.className = canvas.className
  copy.setAttribute('aria-hidden', 'true')
  const host = { box, copy }
  hosts.push(host)
  clearTimeout(unused)
  settle()
  if (!frame) visibility()
  return () => {
    hosts.splice(hosts.indexOf(host), 1)
    copy.remove()
    leave()
  }
}

/** Someone has gone. Without anybody left, everything stops. */
function leave() {
  settle()
  if (hosts.length) return
  resetFrames()
  current = null
  painted = null
  if (guest) return
  if (frame) cancelAnimationFrame(frame)
  frame = 0
  unused = setTimeout(release, UNUSED_MS)
}

/** Shows a finished manoeuvre inside its box until the function it returns is called. */
export function showReplay(replay: Replay) {
  const mine = { ...replay, drawn: null, at: 0, scale: rehearsalScale() }
  guest = mine
  // Each side hides the picture of the other until it draws its own.
  canvas.classList.add('invisible')
  clearTimeout(unused)
  settle()
  if (!frame) visibility()
  return () => close(mine)
}

function close(replay: Replay) {
  if (guest !== replay) return
  guest = null
  canvas.classList.add('invisible')
  leave()
}

function stop(replay: Replay) {
  close(replay)
  replay.onEnd()
}
