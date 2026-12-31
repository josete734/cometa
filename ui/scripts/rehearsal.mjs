// From ui: node scripts/rehearsal.mjs. Only the Vite fixtures, never a running Cometa.
import assert from 'node:assert/strict'
import { createServer } from 'vite'
import { openChrome, sleep } from './chrome.mjs'

// Installed before the page imports its stand-in, including the first plan reads.
function observe() {
  const info = console.info
  const orders = []
  console.info = (...args) => {
    const [tag, name, data] = args
    if (tag === '→') orders.push({ name, choice: name === 'maps.choose' ? data.choice : undefined, data })
    info(...args)
  }
  Object.assign(window, {
    orders,
    camera: () => document.querySelector('dialog[open][data-map-camera]'),
    time: () => camera()?.querySelector('input[type="range"]')?.valueAsNumber,
    bearing: () => camera()?.textContent.match(/\b(\d{3})°/)?.[1],
    altitude: () => camera()?.textContent.match(/Cámara (\d+)/)?.[1],
  })
}

const dialog = 'dialog[open][data-map-camera]'
const control = (label) => `${dialog} button[aria-label="${label}"]`
const element = (selector) => `document.querySelector(${JSON.stringify(selector)})`
const slider = `${dialog} input[aria-label="Tiempo del recorrido"]`

async function until(page, condition, message) {
  const limit = Date.now() + 12_000
  do {
    const value = await page.run(condition)
    if (value) return value
    await sleep(25)
  } while (Date.now() < limit)
  const state = await page.run(`({
    clock: window.time?.(),
    focus: document.activeElement?.ariaLabel,
    title: window.camera?.()?.querySelector('h2')?.textContent,
    practice: document.querySelector('[data-practice-panel]')?.dataset.practicePanel,
    commands: window.orders?.map(o => o.name),
  })`)
  throw new Error(`${message} (${page.problems.join(', ') || 'timeout'}) ${JSON.stringify(state)}`)
}

// Drive actual hit targets, including pointer capture on the camera controls.
async function point(page, selector) {
  return until(
    page,
    `(() => {
    const button = ${element(selector)}
    if (!button || button.disabled) return
    const { left, top, width, height } = button.getBoundingClientRect()
    const x = left + width / 2
    const y = top + height / 2
    if (button.contains(document.elementFromPoint(x, y))) return { x, y }
  })()`,
    `Cannot press ${selector}`,
  )
}

async function click(page, selector) {
  const at = await point(page, selector)
  for (const type of ['mousePressed', 'mouseReleased']) {
    await page.ask('Input.dispatchMouseEvent', { ...at, type, button: 'left', clickCount: 1 })
  }
}

async function key(page, key, windowsVirtualKeyCode) {
  for (const type of ['rawKeyDown', 'keyUp']) {
    await page.ask('Input.dispatchKeyEvent', { type, key, code: key, windowsVirtualKeyCode })
  }
}

async function open(page, mode) {
  await click(page, `[data-flyby="${mode}"]`)
  await until(page, 'camera()?.contains(document.activeElement)', 'Camera did not take focus')
}

async function closeCamera(page) {
  await key(page, 'Escape', 27)
  await until(page, '!camera() && document.querySelector("[data-flyby]") != null', 'Escape did not close')
}

// A seek can start new shader work after the map's first idle event. Wait
// for steady frames before pressing play. The player pauses on a one-second stall.
async function settled(page) {
  await until(
    page,
    `(async () => {
    let before = await new Promise(requestAnimationFrame)
    for (let i = 0; i < 4; i++) {
      const after = await new Promise(requestAnimationFrame)
      if (after - before >= 100) return false
      before = after
    }
    return true
  })()`,
    'Map renderer did not settle',
  )
}

// SwiftShader can still stall during motion. Resume only after observing both
// the long frame and the player's own pause, with the original clock intact.
async function playUntil(page, condition, message) {
  const play = control('Reproducir')
  for (let attempt = 0; attempt < 3; attempt++) {
    await settled(page)
    await page.run(`
      window.slowFrame = 0
      ${element(play)}.addEventListener('click', () => {
        let last = performance.now()
        const measure = (now) => {
          if (now - last > 1000) window.slowFrame = now - last
          last = now
          if (${element(control('Pausa'))}) requestAnimationFrame(measure)
        }
        requestAnimationFrame(measure)
      }, { once: true })
    `)
    await click(page, play)
    const outcome = await until(
      page,
      `(${condition}) ? 'ok' : ${element(play)}?.disabled === false && window.slowFrame`,
      message,
    )
    if (outcome === 'ok') return
    console.log(`Playback paused after a ${Math.round(outcome)} ms frame`)
  }
  throw new Error(message)
}

async function free(page) {
  await open(page, 'free')
  await until(page, "!!camera()?.querySelector('.maplibregl-map[data-idle]')", 'Free map did not load')
  assert.equal(await page.run(`${element('[data-canopy]')}.ariaPressed`), 'true')
  // Keep the touch timing test independent of a software GPU compiling
  // terrain shaders. The route case exercises raised terrain separately.
  await click(page, control('Relieve en 3D'))
  await until(page, "camera().textContent.includes('Terreno plano')", 'No flat map')
  await settled(page)
  const initial = await until(page, 'bearing()', 'No heading')
  const inset = '[data-flyby-inset]'
  await click(page, inset)
  await until(page, `!!${element(`${inset} canvas`)}`, 'Inset did not open')
  // The footprint index loads independently of MapLibre. Switching relief
  // rebuilds it. Input is intentionally ignored while the index is pending.
  await until(page, "camera() && !camera().textContent.includes('Leyendo los mapas')", 'Buildings not ready')
  await key(page, 'ArrowRight', 39)
  await until(page, `bearing() && bearing() !== "${initial}"`, 'Arrow did not turn the camera')
  await click(page, inset)
  await until(page, `!${element(`${inset} canvas`)}`, 'Inset did not close')
  // The keyboard tap still has angular momentum. A long render while the
  // camera brakes deliberately cancels held input, including a new touch.
  await settled(page)
  const height = await until(page, 'altitude()', 'No camera height')
  await page.ask('Emulation.setTouchEmulationEnabled', { enabled: true })
  const at = await point(page, control('Ascender'))
  await page.ask('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [at] })
  try {
    await until(page, `Number(altitude()) > ${height}`, 'Touch did not raise the camera')
  } finally {
    await page.ask('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] })
    await page.ask('Emulation.setTouchEmulationEnabled', { enabled: false })
  }
  await closeCamera(page)

  // Change just one signal. No connection request and no command to a device.
  for (const source of ['neo', 'mavlink', 'lost']) {
    await open(page, 'free')
    await page.run(
      source === 'lost'
        ? 'bridge.linked.value = false'
        : `bridge.setSlice('flight', { ...offline, source: '${source}' })`,
    )
    await until(page, '!camera() && !document.querySelector("[data-flyby]")', `Still visible after ${source}`)
    await page.run("bridge.setSlice('flight', offline); bridge.linked.value = true")
    await until(page, '!!document.querySelector("[data-flyby=free]")', 'Did not return to maps')
    assert.equal(await page.run('!!camera()'), false, 'The tour resumed on its own')
  }
}

async function trees(page) {
  await open(page, 'free')
  const canopy = '[data-canopy]'
  const tilt = control('Inclinación de la cámara')
  const photo = control('Foto aérea')
  await until(page, `${element(canopy)}?.ariaPressed === 'false'`, 'Trees active in battery saver')
  await click(page, canopy)
  await until(page, `${element(canopy)}?.ariaPressed === 'true'`, 'Could not show trees')
  await click(page, tilt)
  await click(page, tilt)
  await until(page, `!${element(canopy)}`, 'Trees available overhead')
  await click(page, tilt)
  await until(page, `${element(canopy)}?.ariaPressed === 'true'`, 'Lost tree preference')
  await click(page, photo)
  await until(page, `!${element(canopy)}`, 'Trees available without imagery')
  await click(page, photo)
  await until(page, `${element(canopy)}?.ariaPressed === 'true'`, 'No trees after changing layers')
  await click(page, canopy)
  await until(page, `${element(canopy)}?.ariaPressed === 'false'`, 'Could not hide trees')
  await closeCamera(page)
}

// Inject bridge samples rather than using a real gamepad. Losing the sample,
// slot or page must never automatically take us back into controller mode.
async function controller(page) {
  const button = '[data-camera-controller]'
  const state = `${element(button)}?.dataset.state`
  const is = (value) => until(page, `${state} === '${value}'`, `Expected controller ${value}`)
  await open(page, 'free')
  await until(page, "!!camera()?.querySelector('.maplibregl-map[data-idle]')", 'Waiting for map')
  await settled(page)
  assert.ok(!(await page.run(`!!${element(button)}`)), 'Camera offered a missing pad')
  await page.run(`(() => {
    window.sample = { slot: 0, generation: 1, sticks: [0.8, 0.9, 0, 0] }
    window.feed = () => bridge.setSlice('cameraPad', { ...sample, at: Date.now() })
    window.startFeed = () => { feed(); window.ticker = setInterval(feed, 40) }
    startFeed()
  })()`)
  try {
    const position = '[bearing(), altitude()]'
    const before = await page.run(position)
    await is('off')
    await click(page, button)
    await is('neutral')
    await sleep(350)
    assert.deepEqual(await page.run(position), before, 'Pad not centred at activation')
    await page.run('sample.sticks = [0, 0, 0, 0]')
    await is('active')
    await page.run('sample.sticks = [0.8, 0.9, 0, 0]')
    await until(page, `bearing() !== "${before[0]}" && Number(altitude()) > ${before[1]}`, 'No pad motion')
    await page.run('clearInterval(ticker)')
    await until(page, `${state} !== 'active'`, 'Moved on stale data')
    await page.run('startFeed()')
    await is('off')
    const stopped = await page.run(position)
    await sleep(330)
    assert.deepEqual(await page.run(position), stopped, 'Moved after a stale sample')
    const speed = '[data-camera-speed]'
    for (const limit of [3, 12]) {
      await page.run('sample.sticks = [0, 0, 0, 0]')
      await click(page, button)
      await is('active')
      await click(page, speed)
      await is('off')
      await until(page, `${element(speed)}.textContent.trim() === '${limit} m/s'`, 'Incorrect speed')
      await page.run('sample.sticks = [0.8, 0.9, 0, 0]')
      await sleep(250)
      assert.deepEqual(await page.run(position), stopped, 'Pad restarted after a speed change')
    }
    for (const change of [
      'sample.slot++',
      'sample.generation++',
      "window.dispatchEvent(new Event('blur'))",
      "clearInterval(ticker); bridge.setSlice('cameraPad', null)",
    ]) {
      await page.run('sample.sticks = [0, 0, 0, 0]')
      await is('off')
      await click(page, button)
      await is('active')
      await page.run(change)
      await until(page, `${state} !== 'active'`, `Retained controller after ${change}`)
    }
    await until(page, `!${element(button)}`, 'Controller stayed after disconnect')
    await closeCamera(page)
  } finally {
    await page.run("clearInterval(ticker); bridge.setSlice('cameraPad', null)")
  }
}

async function thumbs(page) {
  const toggle = '[data-camera-touch]'
  const mode = '[data-camera-layout]'
  const lifted = 'document.querySelectorAll("[data-camera-pad][data-held=true]").length === 0'
  await open(page, 'free')
  await click(page, control('Relieve en 3D'))
  await until(page, "camera().textContent.includes('Terreno plano')", 'No flat map')
  await click(page, toggle)
  await until(page, `${element(mode)}?.innerText === 'Modo 2'`, 'Incorrect initial layout')
  const left = await point(page, '[data-camera-pad=left]')
  const right = await point(page, '[data-camera-pad=right]')
  assert.ok(right.x - left.x >= 300, 'Insufficient space to steer')
  const touch = (type, ...touchPoints) => page.ask('Input.dispatchTouchEvent', { type, touchPoints })
  const initial = await page.run('[Number(altitude()), bearing()]')
  await settled(page)
  await page.ask('Emulation.setTouchEmulationEnabled', { enabled: true, maxTouchPoints: 5 })
  try {
    // Both sticks move at the same time. Turn, climb and push forward.
    const a = { id: 1, ...left }
    const b = { id: 2, ...right }
    await touch('touchStart', a, b)
    await until(page, 'document.querySelectorAll("[data-held=true]").length === 2', 'Lost a thumb')
    await touch('touchMove', { ...a, x: a.x + 22, y: a.y - 30 }, { ...b, y: b.y - 35 })
    await until(
      page,
      `Number(altitude()) > ${initial[0]} && bearing() !== "${initial[1]}"`,
      'No combined input',
    )
    await touch('touchCancel')
    await until(page, lifted, 'Pointers still held after cancel')
    await click(page, control('Volver al inicio'))
    await click(page, mode)
    await until(page, `${element(mode)}?.innerText === 'Modo 1'`, 'Cannot switch the vertical controls')
    await settled(page)
    await touch('touchStart', { ...b, y: b.y - 35 })
    await until(page, `Number(altitude()) > ${initial[0]}`, 'Mode 1 did not move height to the right')
    await page.run("window.dispatchEvent(new Event('blur'))")
    await until(page, lifted, 'Held input survived focus loss')
    const height = await page.run('altitude()')
    await touch('touchMove', { ...b, y: b.y - 50 })
    await sleep(350)
    assert.equal(await page.run('altitude()'), height)
    await touch('touchEnd')
  } finally {
    await page.ask('Emulation.setTouchEmulationEnabled', { enabled: false })
  }
  await click(page, toggle)
  await until(page, `!!${element(control('Ascender'))}`, 'Could not return to buttons')
  await closeCamera(page)
}

async function saved(page) {
  const shortcut = '[data-saved-flyby="aerial"]'
  const show = () => page.run(`${element(shortcut)}.scrollIntoView({ block: 'center', behavior: 'instant' })`)
  const here = await page.run('JSON.stringify(bridge.slice("here").value)')
  await until(page, `!!${element(shortcut)}`, 'No shortcut on the saved photo')
  assert.equal(await page.run("document.querySelectorAll('[data-saved-flyby]').length"), 1)
  assert.ok(await page.run(`${element(shortcut)}.getAttribute('aria-label').includes('El Encinar')`))
  assert.ok(
    await page.run(
      `${element(shortcut)}.closest('li').querySelector('[data-saved-near]').textContent.includes('El Encinar')`,
    ),
  )
  await show()
  // Deliver Escape in the first microtask that can see the modal. If its
  // layer is registered after paint the underlying map takes the key.
  await page.run(`window.firstEscape = null
    const opened = new MutationObserver(() => {
      if (!camera()?.contains(document.activeElement)) return
      opened.disconnect()
      const key = new KeyboardEvent('keydown', {
        key: 'Escape', code: 'Escape', bubbles: true, cancelable: true,
      })
      document.activeElement.dispatchEvent(key)
      window.firstEscape = key.defaultPrevented
      document.activeElement.dispatchEvent(new KeyboardEvent('keyup', {
        key: 'Escape', code: 'Escape', bubbles: true, cancelable: true,
      }))
    })
    opened.observe(document.body, { childList: true, subtree: true, attributes: true, attributeFilter: ['open'] })
  `)
  await click(page, shortcut)
  await until(page, 'window.firstEscape != null', 'Saved photo did not open directly')
  assert.equal(await page.run('firstEscape'), true, 'Escape leaked through the new modal')
  await until(page, '!camera()', 'Immediate Escape did not dismiss the viewer')
  assert.equal(await page.run('JSON.stringify(bridge.slice("here").value)'), here)
  assert.ok(await page.run(`document.activeElement === ${element(shortcut)}`), 'Lost the saved area')
  await page.run("bridge.setSlice('flight', { ...offline, source: 'sim' })")
  await until(page, `!${element(shortcut)}`, 'Saved photo still offers rehearsal in the simulator')
  await page.run("bridge.setSlice('flight', offline)")
  await until(page, `!!${element(shortcut)} && !camera()`, 'Stale request to open a saved photo')
}

async function patterns(page) {
  await open(page, 'free')
  await until(page, '!!camera()?.querySelector("[data-move]")', 'No camera movement controls')
  const before = await page.run('[bearing(), altitude()]')
  const practice = async (count) => {
    const active = '[data-practice-run]'
    const at = await page.run('time()')
    await click(page, '[data-practice-open]')
    // The start pose can load a new set of tiles. The exercise deliberately
    // pauses if a frame takes over 250 ms, including on software renderers.
    await until(
      page,
      `!!${element('[data-practice-gate]')} && !!camera()?.querySelector('.maplibregl-map[data-idle]')`,
      'Pattern did not load at the first gate',
    )
    await settled(page)
    await click(page, '[data-practice-resume]')
    await until(page, `${element(active)}?.innerText.includes('1 / ${count}')`, 'Wrong number of stops')
    await click(page, '[data-practice-pause]')
    await click(page, '[data-practice-leave]')
    await until(page, `time() === ${at}`, 'Pattern position not restored')
  }
  const choose = async (id) => {
    const selector = `[data-move="${id}"]`
    await click(page, selector)
    await until(page, `${element(selector)}?.ariaPressed === 'true'`, `Cannot select ${id}`)
  }
  await choose('orbit')
  assert.equal(await page.run('time()'), 0)
  await click(page, control('Avanzar 5 s'))
  await until(page, 'time() === 5', 'Cannot step through the orbit')
  const forward = await page.run('bearing()')
  await practice(4)
  assert.equal(await page.run('bearing()'), forward)
  // A download can replace the map and invalidate the current view.
  await page.run(`window.library = bridge.slice('maps').value
    bridge.setSlice('maps', { ...library, busy: true })`)
  await until(page, `!${element('[data-practice-open]')}`, 'Offered practice while downloading')
  await page.run("bridge.setSlice('maps', library)")
  await until(page, `!!${element('[data-practice-open]')}`, 'No practice after the download')
  await click(page, '[data-move-reverse]')
  await until(page, 'time() === 0', 'Reversal kept a stale playhead')
  await click(page, control('Avanzar 5 s'))
  await until(page, `time() === 5 && bearing() !== "${forward}"`, 'Reversal did not turn the other way')
  const duration = await page.run(`Number(${element(slider)}.max)`)
  await click(page, '[data-move-size]')
  await until(page, `time() === 0 && Number(${element(slider)}.max) > ${duration}`, 'Orbit did not expand')
  await choose('sweep')
  assert.ok(await page.run(`${element('[data-move-size]')}.innerText.includes('160')`))
  await click(page, control('Avanzar 5 s'))
  await until(page, 'time() === 5', 'Cannot step through the sweep')
  await practice(9)
  await choose('free')
  assert.deepEqual(await page.run('[bearing(), altitude()]'), before)
  assert.equal(await page.run(`!!${element(slider)}`), false)
  await closeCamera(page)
}

// A graphics reset can leave holes in a restored style. Require a new canvas,
// the same cursor and an explicit press to resume. Never touch the live map.
async function recover(page) {
  await open(page, 'free')
  const ready = "!!camera()?.querySelector('.maplibregl-map[data-idle]')"
  await until(page, ready, 'No initial map')
  await click(page, '[data-move="orbit"]')
  await click(page, control('Avanzar 5 s'))
  await until(page, 'time() === 5', 'Cannot step through the orbit')
  await playUntil(page, 'time() > 5', 'Could not start the orbit')
  const before = await page.run(`(() => {
    window.oldMap = camera().querySelector('.maplibregl-canvas')
    oldMap.getContext('webgl2').getExtension('WEBGL_lose_context').loseContext()
    return time()
  })()`)
  await until(page, `!!${element('[data-map-retry]')} && !oldMap.isConnected`, 'Map did not stop safely')
  assert.equal(await page.run('time()'), undefined)
  await click(page, '[data-map-retry]')
  await until(page, ready, 'No fresh map')
  assert.ok(await page.run(`!!${element(control('Reproducir'))} && time() >= ${before}`))
  const saved = await page.run('time()')
  await settled(page)
  assert.equal(await page.run('time()'), saved)
  await playUntil(page, `time() > ${saved}`, 'Could not resume after a graphics reset')
  await closeCamera(page)
}

async function circuit(page) {
  const gate = '[data-practice-gate]'
  const distance = `Number(${element('[data-practice-distance]')}?.dataset.practiceDistance)`
  const active = '[data-practice-run]'
  const panel = '[data-practice-panel]'
  const state = (phase) =>
    until(page, `${element(panel)}?.dataset.practicePanel === '${phase}'`, `No ${phase} panel`)
  const start = () => click(page, '[data-practice-resume]')
  await open(page, 'plan')
  const original = await page.run('JSON.stringify(bridge.slice("plan").value)')
  await click(page, control('Punto siguiente'))
  await until(page, 'time() > 0', 'Did not move the preview cursor')
  const cursor = await page.run('time()')
  await click(page, '[data-practice-open]')
  await state('brief')
  await until(
    page,
    `!!${element(gate)} && !!camera()?.querySelector('.maplibregl-map[data-idle]')`,
    'No gate',
  )
  await start()
  await until(page, `${distance} > 7 && ${distance} < 9`, 'Wrong initial target')
  await key(page, 'Escape', 27)
  await state('paused')
  await start()
  await until(page, `!!${element(active)}`, 'No active exercise')
  await page.run("window.dispatchEvent(new Event('blur'))")
  await state('paused')
  await start()
  for (let i = 0; i < 2; i++) {
    await until(page, `${element(active)}?.dataset.practiceRun === '${i}'`, `Missing target ${i + 1}`)
    const keyArgs = { key: 'ArrowUp', code: 'ArrowUp', windowsVirtualKeyCode: 38 }
    await page.ask('Input.dispatchKeyEvent', { type: 'rawKeyDown', ...keyArgs })
    try {
      // Allow for the stopping distance of the free camera at 12 m/s.
      await until(page, `${distance} < 3.2`, 'The camera did not approach the gate')
    } finally {
      await page.ask('Input.dispatchKeyEvent', { type: 'keyUp', ...keyArgs })
    }
    await sleep(350)
    assert.equal(await page.run(`${element(active)}?.dataset.practiceRun`), String(i), 'Counted before 1 s')
  }
  await state('done')
  assert.ok(await page.run(`/\\d+\\/100/.test(${element(panel)}.innerText)`), 'No precision score')
  await click(page, '[data-practice-repeat]')
  await until(page, `${element(active)}?.dataset.practiceRun === '0'`, 'Retry did not reset the course')
  // Disconnect a controller that the pilot actually enabled. A paused
  // exercise must not award a stop just because the last reading was still.
  await page.run(`window.controllerTimer = setInterval(() => {
    bridge.setSlice('cameraPad', { slot: 1, generation: 1, at: Date.now(), sticks: [0,0,0,0] })
  }, 50)`)
  try {
    await click(page, '[data-camera-controller]')
    await until(
      page,
      `${element('[data-camera-controller]')}?.dataset.state === 'active'`,
      'No stick control',
    )
  } finally {
    await page.run("clearInterval(controllerTimer); bridge.setSlice('cameraPad', null)")
  }
  await state('paused')
  await start()
  await click(page, '[data-practice-pause]')
  await state('paused')
  await click(page, '[data-practice-leave]')
  await until(page, `time() === ${cursor} && !${element(gate)}`, 'Lost preview position')
  assert.equal(await page.run('JSON.stringify(bridge.slice("plan").value)'), original, 'The plan changed')
  await closeCamera(page)
}

async function route(page) {
  await open(page, 'plan')
  const play = control('Reproducir')
  const jump = control('Ir al siguiente tramo sin mapa')
  const skip = control('Saltar al siguiente tramo con mapa')
  assert.equal(await page.run('time()'), 0)
  const relief = control('Relieve en 3D')
  const block = control('Edificios en 3D')
  const readout = await page.run('camera().querySelector("footer").innerText')
  assert.equal(await page.run(`!!${element('[data-practice-open]')}`), false, 'Practice with map gaps')
  await click(page, relief)
  await until(page, "camera().textContent.includes('Terreno plano')", 'Could not turn off terrain')
  assert.equal(await page.run('camera().querySelector("footer").innerText'), readout)
  for (const pressed of [false, true]) {
    await click(page, block)
    await until(
      page,
      `${element(block)}.getAttribute('aria-pressed') === '${pressed}'`,
      'Buildings did not toggle',
    )
  }
  await click(page, relief)
  await until(page, "!camera().textContent.includes('Terreno plano')", 'Could not restore the terrain')
  assert.equal(await page.run('time()'), 0)
  await click(page, jump)
  await until(
    page,
    `time() > 0 && camera()?.textContent.includes('Sin mapa en este punto') &&
    ${element(play)}?.disabled && !camera().querySelector('canvas')`,
    'Missing map did not stop playback',
  )
  const gap = await page.run('time()')
  await click(page, skip)
  await until(
    page,
    `time() > ${gap} && !!camera()?.querySelector('.maplibregl-map[data-idle] canvas') &&
    ${element(play)}?.disabled === false`,
    'Did not return to the mapped segment',
  )

  await page.run(`${element(slider)}.focus()`)
  await key(page, 'Home', 36)
  await until(page, 'time() === 0', 'Could not seek to the beginning')
  await playUntil(page, `time() > 0 && !!${element(control('Pausa'))}`, 'Playback never advanced')
  await click(page, control('Pausa'))
  await until(page, `!!${element(play)}`, 'Pause did not stop playback')
  const stopped = await page.run(`(async () => {
    const ticks = [time()]
    for (let i = 0; i < 10; i++) {
      await new Promise(requestAnimationFrame)
      ticks.push(time())
    }
    return ticks
  })()`)
  assert.ok(
    stopped[0] > 0 && stopped.every((t) => t === stopped[0]),
    `The paused clock advanced: ${stopped.join(', ')}`,
  )
  // Seeking to just before the same gap should also stop automatic playback.
  const rate = control('Velocidad de reproducción')
  for (let i = 0; i < 3; i++) await click(page, rate)
  await page.run(`(() => {
    const seek = ${element(slider)}
    seek.valueAsNumber = ${gap} - 0.2
    seek.dispatchEvent(new Event('input', { bubbles: true }))
  })()`)
  await until(page, `Math.abs(time() - (${gap} - 0.2)) < 0.01`, 'Could not seek to the map edge')
  await playUntil(
    page,
    `time() === ${gap} && ${element(play)}?.disabled && !!${element(skip)}`,
    'Automatic playback did not pause in the gap',
  )
  await closeCamera(page)
}

async function noData(page) {
  await open(page, 'free')
  assert.ok(await page.run("camera().textContent.includes('Sin mapa en este punto')"))
  assert.equal(await page.run('orders.some(o => o.name === "maps.choose")'), false)
  await click(page, `${dialog} button[autofocus]`)
  await until(
    page,
    `!camera() && document.body.textContent.includes('Usar el marco del mapa') &&
    orders.some(o => o.name === 'maps.frame')`,
    'No centered selection',
  )
  const choices = await page.run("orders.filter(o => o.name === 'maps.choose').map(o => o.choice)")
  assert.equal(choices.length, 1)
  const { center, reach, aerial, streets, relief } = choices[0]
  assert.deepEqual([reach, aerial, streets, relief], ['view', true, true, true])
  const origin = await page.run("bridge.slice('spots').value.marks.find(m => m.kind === 'drone').at")
  assert.equal(center.length, 2)
  assert.ok(center.every((n, i) => Number.isFinite(n) && Math.abs(n - origin[i]) < 1e-6))
  const heights = '[data-map-part="surface"]'
  const selection = "bridge.slice('download').value"
  const before = await page.run(`${selection}.total`)
  assert.ok(!choices[0].surface)
  await until(page, `!!${element(heights)}`, 'No opt-in for surface heights')
  const check = `${element(heights)}.querySelector('input').checked`
  assert.equal(await page.run(check), false)
  await page.run(`${element(heights)}.scrollIntoView({ block: 'center', behavior: 'instant' })`)
  await click(page, heights)
  await until(page, `${check} && ${selection}.total > ${before}`, 'No size increase after selection')
  assert.equal((await page.run(`${selection}.total`)) - before, 1_200_000)
  await click(page, heights)
  await until(page, `!${check} && ${selection}.total === ${before}`, 'The extra data stayed selected')
  // Changing the square must drop the previous permission. A half-width
  // square should cost a quarter as much, even with the same detail preset.
  await click(page, heights)
  await until(page, check, 'Could not select heights again')
  const resize = (cell) =>
    page.run(`(() => {
    const sheet = document.querySelector('select[aria-label="Terreno que cubre cada foto"]')
    sheet.value = '${cell}'
    sheet.dispatchEvent(new Event('change', { bubbles: true }))
  })()`)
  await resize(500)
  await until(page, `${selection}.with.cell === 500 && !${check}`, 'An old opt-in followed the new area')
  assert.equal(await page.run(`${selection}.parts.find(p => p.part === 'surface').bytes`), 300_000)
  await resize(2000)
  await until(page, `!${element(heights)}`, 'Offered heights outside the supported size')
  assert.equal(await page.run("bridge.slice('download').value.job"), null)
}

async function lidar(page) {
  const toggle = '[data-lidar]'
  await open(page, 'free')
  await until(page, `${element(toggle)}?.ariaPressed === 'true'`, 'Local heights not selected')
  await click(page, toggle)
  await until(page, `${element(toggle)}?.ariaPressed === 'false'`, 'Cannot compare the original map')
  await click(page, toggle)
  await until(page, `${element(toggle)}?.ariaPressed === 'true'`, 'Could not restore local heights')
  assert.equal(await page.run('orders.length'), 1)
  await closeCamera(page)
}

async function wind(page) {
  const button = '[data-wind-trial]'
  const plot = 'dialog[open] [data-wind-plot]'
  const cursor = `${plot} input`
  await page.run(`${element(button)}.scrollIntoView({ block: 'center', behavior: 'instant' })`)
  await click(page, button)
  await until(page, `!!${element(cursor)}`, 'No wind comparison')
  const position = `${element(cursor)}.valueAsNumber`
  const peak = await page.run(position)
  assert.ok(peak > 0)
  const paths = '[data-wind-paths]'
  const gap = `(() => {
    const line = ${element(`${paths} line`)}
    return Math.hypot(line.x1.baseVal.value - line.x2.baseVal.value, line.y1.baseVal.value - line.y2.baseVal.value)
  })()`
  const distance = await page.run(gap)
  await page.run(`${element(paths)}.scrollIntoView({ block: 'center', behavior: 'instant' })`)
  await click(page, paths)
  await until(page, `${gap} > ${distance}`, 'Wind track zoom did not magnify separation')
  await page.run(`${element(cursor)}.focus()`)
  await key(page, 'Home', 36)
  await until(page, `${position} === 0`, 'Could not scrub to start')
  assert.equal(await page.run(gap), 0)
  await key(page, 'ArrowRight', 39)
  await until(page, `${position} > 0 && ${position} < ${peak}`, 'Lost a keyboard step')
  assert.equal(
    await page.run(`${element(`${plot} polyline`)}.getAttribute('vector-effect')`),
    'non-scaling-stroke',
  )
  const windPeak = '[data-wind-peak]'
  const pathPeak = '[data-path-peak]'
  assert.notEqual(
    await page.run(`${element(windPeak)}.ariaLabel`),
    await page.run(`${element(pathPeak)}.ariaLabel`),
  )
  await page.run(`${element(pathPeak)}.scrollIntoView({ block: 'center', behavior: 'instant' })`)
  await click(page, pathPeak)
  await until(page, `${position} > 1`, 'Could not jump to the largest deviation from the path')
  await page.run(`${element(windPeak)}.scrollIntoView({ block: 'center', behavior: 'instant' })`)
  await click(page, windPeak)
  await until(page, `${position} === ${peak}`, 'Did not return to peak separation')
  for (const ms of [150, 400, 0]) {
    const choice = `[data-wind-delay="${ms}"]`
    await page.run(`${element(choice)}.scrollIntoView({ block: 'center', behavior: 'instant' })`)
    await click(page, choice)
    await until(page, `${element(choice)}.ariaPressed === 'true'`, 'Lag preset did not activate')
    const baseline = ms ? 'Distancia al trazado sin retraso' : 'Distancia al trazado sin viento'
    assert.ok(await page.run(`${element(pathPeak)}.ariaLabel.includes("${baseline}")`))
    const name = ms ? `+${ms} ms` : 'Sin viento'
    assert.ok(await page.run(`${element('dialog[open] table')}.textContent.includes("${name}")`))
    assert.equal(await page.run(`${element(paths)}.ariaPressed`), 'false', 'Previous zoom stayed active')
    if (!ms) assert.equal(await page.run(position), peak)
  }
  assert.equal(await page.run("orders.filter(o => o.name === 'pilot.wind').length"), 1)
  await key(page, 'Escape', 27)
  await until(page, `!${element(plot)} && !!${element(button)}`, 'Comparison did not close')
  await click(page, button)
  await until(page, `!!${element(plot)}`, 'Comparison did not reopen')
  await page.run('bridge.linked.value = false')
  await until(page, `!${element(plot)} && !${element(button)}`, 'Trial remained open offline')
  await page.run('bridge.linked.value = true')
  await until(page, `!!${element(button)} && !${element(plot)}`, 'Stale comparison after reconnect')
  assert.equal(await page.run("orders.filter(o => o.name === 'pilot.wind').length"), 2)
}

// Find localized controls, then drive the actual, possibly scrolled, hit target.
async function press(page, text) {
  const found = await page.run(`(() => {
    const text = ${JSON.stringify(text)}
    const control = [...document.querySelectorAll('main button, main label')].find(
      b => b.getAttribute('aria-label') === text || b.innerText.trim() === text)
    if (!control) return false
    document.querySelector('[data-test-press]')?.removeAttribute('data-test-press')
    control.dataset.testPress = ''
    control.scrollIntoView({block: 'center', behavior: 'instant'})
    return true
  })()`)
  assert.ok(found, `Missing ${text}`)
  await click(page, '[data-test-press]')
}

async function orbit(page) {
  const turn = "bridge.slice('pilot').value.plan.orbit"
  await press(page, '3 m')
  await until(page, `${turn}.radius === 3`, 'Radius did not change')
  await press(page, 'Antihorario')
  await until(page, `!${turn}.clockwise`, 'Direction did not change')
  await press(page, '5 m')
  await until(page, `${turn}.radius === 5 && !${turn}.clockwise`, 'Changing radius changed direction')
  assert.deepEqual(await page.run("orders.filter(o => o.name === 'pilot.orbit').map(o => o.data)"), [
    { radius: 3, clockwise: true },
    { radius: 3, clockwise: false },
    { radius: 5, clockwise: false },
  ])
}

const speed = '[data-replay-controls] input[type="radio"]'

async function replay(page) {
  const head = "bridge.slice('playhead').value"
  const recording = "bridge.slice('flown').value"
  const passes = await page.run(`${recording}.passes`)
  assert.equal(passes.filter((p) => p.to != null).length, 2)
  assert.equal(passes[2].to, null)
  assert.equal(passes[3].from, null)
  // There is no 3D scene in this fixture. A missing renderer must leave
  // the existing review and its controls intact without asking the core.
  const view = '[data-replay-view="map"]'
  const before = await page.run(head)
  await press(page, 'Cámara')
  await until(page, `!!${element(`${view} [role="status"]`)}`, 'No camera fallback message')
  assert.equal(await page.run(`!!${element('[data-replay-camera]')}`), false)
  assert.deepEqual(await page.run(head), before)
  // A radio group keeps F9 available while navigating between the speeds.
  await press(page, '2×')
  await until(page, `${head}.speed === 2`, 'Speed did not change')
  assert.ok(await page.run("document.activeElement.matches('input[type=radio]:checked')"))
  await key(page, 'ArrowRight', 39)
  await until(page, `${head}.speed === 4`, 'Speed did not change')
  await press(page, 'Momento anterior')
  await until(page, `${head}.at === ${passes[2].from}`, 'Missed the interrupted section')
  await press(page, 'Reproducir')
  await until(page, `${head}.playing`, 'Replay stayed paused')
  await press(page, 'Momento anterior')
  await until(page, `!${head}.playing && ${head}.speed === 4`, 'Seek should pause and retain the speed')
  await press(page, 'Momento siguiente')
  await until(page, `${head}.at === ${passes[2].from}`, 'Skipped an event')
  await press(page, 'Momento siguiente')
  await until(page, `${head}.at === ${recording}.length`, 'Did not stop at the interruption')
  assert.ok(await page.run(`${element('button[aria-label="Momento siguiente"]')}.disabled`))
}

async function loss(page) {
  const offer = '[aria-label="Simular la pérdida de referencia a los 12 s"]'
  await press(page, 'Se reanuda solo')
  await until(page, 'document.body.innerText.includes("Recuperar la referencia")', 'Missing explanation')
  await press(page, 'Sigue detenido')
  await until(page, 'document.body.innerText.includes("Ese fue el final")', 'Missing retry instruction')
  await key(page, 'Escape', 27)
  await until(page, `!!${element(offer)}`, 'Loss setting not available')
  assert.equal(await page.run(`${element(offer)}.getAttribute('aria-checked')`), 'false')
  await press(page, 'Repasar la última maniobra')
  await until(page, `!!${element(speed)}`, 'Could not reopen the review')
  assert.equal(await page.run('document.body.innerText.includes("Ese fue el final")'), false)
  assert.equal(await page.run('document.body.innerText.includes("Recuperar la referencia")'), false)
}

const prior = 'dialog[open] [data-prior-path]'
const reveal = '[data-challenge-review]'

async function comparison(page, mock) {
  await page.run(`${element(reveal)}.scrollIntoView({ block: 'center', behavior: 'instant' })`)
  await click(page, reveal)
  const scrub = 'dialog[open] input[type="range"]'
  await until(page, `!!${element(scrub)}`, 'No challenge timeline')
  const toggle = 'dialog[open] [role="switch"]'
  if (mock.includes('rehearsal') || !/ghost|newbest/.test(mock)) {
    assert.equal(await page.run(`!!${element(toggle)} || !!${element(prior)}`), false)
    return
  }
  const title = mock.includes('workshop') ? 'Primer intento completado' : 'Mejor intento anterior'
  assert.equal(await page.run(`${element(toggle)}.ariaLabel`), title)
  const points = await page.run(`${element(prior)}.getAttribute('points')`)
  assert.ok(points.length > 10)
  const cursor = await page.run(`${element(scrub)}.value`)
  await page.run(`${element(toggle)}.scrollIntoView({ block: 'center', behavior: 'instant' })`)
  for (const checked of [false, true]) {
    await click(page, toggle)
    await until(page, `${element(toggle)}.ariaChecked === '${checked}'`, 'Previous attempt did not toggle')
    assert.equal(await page.run(`${element(prior)}?.getAttribute('points') ?? null`), checked ? points : null)
    assert.equal(await page.run(`${element(scrub)}.value`), cursor)
  }
}

async function check(browser, base, mock, test, allowed, openings) {
  // Keep the software renderer light without changing the app's clock.
  const page = await browser.page(800, 500, 0.5)
  try {
    await page.ask('Page.addScriptToEvaluateOnNewDocument', { source: `(${observe})()` })
    const cockpit = test === comparison
    const view = [wind, orbit, replay, loss].includes(test) ? 'autopilot' : 'maps'
    const ready = cockpit
      ? reveal
      : view === 'maps'
        ? '[data-flyby]'
        : mock.includes('review')
          ? speed
          : '[data-wind-trial]'
    const tab = cockpit ? '' : `&page=${view}`
    await page.ask('Page.navigate', { url: `${base}?mock=${mock}${tab}&lang=es` })
    await until(page, `!!${element(ready)}`, `Cannot open ${mock}`)
    await page.run(`(async () => {
      window.bridge = await import('/src/bridge/client.ts')
      window.offline = bridge.slice('flight').value
      await document.fonts.ready
      await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(() => resolve())))
    })()`)
    assert.equal(await page.run('offline.source'), cockpit ? 'sim' : 'none')
    let names
    try {
      await test(page, mock)
    } finally {
      // Check even if an interaction failed. All flight commands, mission
      // uploads and maps.download are outside this fixture's allowlist.
      names = await page.run('orders.map(o => o.name)')
      const unexpected = names.filter((name) => name !== 'maps.flyby' && !allowed.includes(name))
      assert.deepEqual(unexpected, [], `Unexpected commands in ${mock}: ${unexpected.join(', ')}`)
    }
    assert.equal(names.filter((name) => name === 'maps.flyby').length, openings)
    assert.deepEqual(page.problems, [])
    console.log(`OK ${mock} (${names.join(', ')})`)
  } finally {
    await page.close()
  }
}

// Pressing Enter during the next lookup must never select the previous point.
async function pendingSearch(page) {
  await page.run(`(() => {
    window.search = document.querySelector('input[placeholder="Pueblo o coordenadas"]')
    window.typeQuery = text => {
      search.value = text
      search.dispatchEvent(new Event('input', { bubbles: true }))
    }
    bridge.setStandIn((name, args) => {
      console.info('→', name, args)
      if (name !== 'maps.find') return
      if (args.q === '1, 2') return [{ name: 'Previous point', at: [2, 1] }]
      return new Promise(resolve => { window.answerSearch = resolve })
    })
    typeQuery('1, 2')
  })()`)
  await until(page, `document.body.innerText.includes('Previous point')`, 'Missing first search result')
  await page.run(`typeQuery('1 N, 2 N')`)
  await page.run(`search.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }))`)
  assert.equal(await page.run('search.value'), '1 N, 2 N')
  assert.equal(await page.run(`document.body.innerText.includes('Previous point')`), false)
  await page.run('answerSearch([])')
  await until(page, `document.body.innerText.includes('Revisa las coordenadas.')`, 'Missing coordinate hint')
}

// Vite otherwise honours COMETA_UI as a proxy to an actual application.
delete process.env.COMETA_UI
const server = await createServer({
  logLevel: 'error',
  server: {
    host: '127.0.0.1',
    port: 0,
    hmr: false,
    watch: null,
    headers: { 'Content-Security-Policy': "connect-src 'self' data: blob:" },
  },
})
let browser
try {
  assert.ok(!server.config.server.proxy)
  await server.listen()
  const base = server.resolvedUrls.local[0]
  assert.equal(new URL(base).hostname, '127.0.0.1')
  browser = await openChrome()
  for (const [mock, test, allowed, openings] of [
    ['off,maps', pendingSearch, ['maps.find'], 0],
    ['off,maps', free, [], 4],
    ['off,maps,saver', trees, [], 1],
    ['off,maps,saver,controller', controller, [], 1],
    ['off,maps,thumbs', thumbs, [], 1],
    ['off,maps,noplace', saved, [], 1],
    ['off,maps', patterns, [], 1],
    ['off,maps,saver', recover, [], 1],
    ['off,maps,plan,gaps', route, ['plan.points', 'plan.profile'], 1],
    ['off,maps,plan,none,circuit,saver', circuit, ['plan.points', 'plan.profile'], 1],
    ['off,maps,nodata', noData, ['maps.choose', 'maps.frame'], 1],
    ['off,maps,lidar', lidar, [], 1],
    ['off,maps,offline,search', wind, ['pilot.wind'], 0],
    ['off,maps,offline,circle', orbit, ['pilot.orbit'], 0],
    ['off,maps,offline,circle,review,halfway', replay, ['pilot.speed', 'pilot.seek', 'pilot.play'], 0],
    ['off,maps,offline,review,trial', loss, ['pilot.close', 'lesson.review'], 0],
    ['flying,orbit,debrief,newbest', comparison, [], 0],
    ['flying,orbit,debrief,rehearsal,ghost', comparison, [], 0],
    ['flying,orbit,paused,ghost', comparison, ['challenge.review'], 0],
    ['workshop,crossing,failed,ghost', comparison, ['challenge.review'], 0],
    ['workshop,crossing,done', comparison, ['challenge.review'], 0],
  ]) {
    try {
      await check(browser, base, mock, test, allowed, openings)
    } catch (error) {
      console.error(`FAIL ${mock}`, error)
      process.exitCode = 1
    }
  }
} finally {
  await browser?.close()
  await server.close()
}
