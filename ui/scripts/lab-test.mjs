// From ui: node scripts/lab-test.mjs. Only the Vite fixtures in a temporary profile.
import assert from 'node:assert/strict'
import { createServer } from 'vite'
import { openChrome, sleep } from './chrome.mjs'

function isolate() {
  window.WebSocket = new Proxy(window.WebSocket, {
    construct() {
      throw new Error('No socket in a lab fixture')
    },
  })
  window.$ = (selector) => document.querySelector(selector)
  window.orders = []
  // Catch any command before the screen is ready, without printing its payload.
  const info = console.info
  console.info = (...args) => {
    if (args[0] === '→') window.orders.push('unexpected')
    else info(...args)
  }
}

// Keep the existing local replies, but observe even the commands deliberately
// omitted from the console. Record only operation names and counts.
async function observe(allowed) {
  const bridge = await import('/src/bridge/client.ts')
  const { lab } = await import('/src/mock/lab.ts')
  const maps = await import('/src/mock/maps.ts')
  const pilot = await import('/src/mock/pilot.ts')
  const flights = await import('/src/mock/flights.ts')
  window.bridge = bridge
  window.steps = 0
  const keys = (value, names) => value != null && Object.keys(value).sort().join(' ') === names
  const vector = (v, n) => Array.isArray(v) && v.length === n && v.every(Number.isFinite)
  const preset = (value) =>
    keys(value, 'delay gust loss') &&
    value.loss === null &&
    ['gust', 'delay'].every((key) => {
      const event = value[key]
      return (
        event === null ||
        (keys(event, key === 'gust' ? 'from lasts speed' : 'from lasts late') &&
          Object.values(event).every(Number.isFinite))
      )
    })
  const valid = (name, data) => {
    if (name === 'film.loop')
      return (
        keys(data, 'from to') &&
        vector([data.from, data.to], 2) &&
        data.from >= 0 &&
        data.to <= 272 &&
        data.to - data.from >= 1 - 1e-9
      )
    if (name === 'film.unloop') return keys(data, '')
    if (name === 'film.event') return keys(data, 'n') && data.n === 2
    if (name === 'film.seek')
      return keys(data, 'to') && Number.isFinite(data.to) && data.to >= 0 && data.to <= 272
    if (name === 'film.step') return keys(data, 'by') && [0.1, -0.1, 1].includes(data.by)
    if (name === 'film.speed') return keys(data, 'x') && data.x === 0.25
    if (name === 'sim.hoverCompare' || name === 'sim.driftCompare' || name === 'sim.hoverBack')
      return keys(data, '')
    if (name === 'sim.hoverStart')
      return keys(data, 'landed pitch roll') && data.landed === true && data.roll === 8 && data.pitch === -4
    if (name === 'connect.release' || name === 'connect.dismiss') return keys(data, '')
    if (name === 'page') return keys(data, 'at to') && data.to === 'connect' && data.at === 'sim'
    if (name === 'maps.flyby' || name === 'pilot.incidents') return keys(data, '')
    if (name === 'pilot.keep') return keys(data, 'what') && preset(data.what)
    if (name === 'pilot.trial')
      return keys(data, 'reference test') && preset(data.reference) && preset(data.test)
    const log = name === 'blackbox.reference'
    const { op, ...args } = data
    if (op === 'start')
      return (
        typeof args.angle === 'boolean' &&
        (log
          ? keys(args, 'angle pitch roll yaw') && vector([args.roll, args.pitch, args.yaw], 3)
          : keys(args, 'angle height revision yaw') && vector([args.height, args.revision, args.yaw], 3))
      )
    if (!Number.isInteger(args.run)) return false
    if (op === 'close') return keys(args, 'run')
    if (op !== 'advance' || !Number.isInteger(args.seq)) return false
    return log
      ? keys(args, 'run seq steps') && Array.isArray(args.steps) && args.steps.every((row) => vector(row, 5))
      : keys(args, 'dt run seq sticks') && Number.isFinite(args.dt) && vector(args.sticks, 4)
  }
  bridge.setStandIn((name, args) => {
    const log = name === 'blackbox.reference'
    const motion = log || name === 'maps.meteor'
    if (!allowed.includes(name) || !valid(name, args)) {
      window.orders.push('unexpected')
      return null
    }
    window.orders.push(motion ? args.op : name)
    if (name.startsWith('film.')) return flights.answer(name, args)
    if (name === 'sim.hoverBack' || name === 'sim.hoverStart') return null
    if (name === 'sim.hoverCompare' || name === 'sim.driftCompare') {
      return [20, 40, 60].map((ticks) => ({
        ticks,
        branches: [-1, 0, 1].map((rate) => ({
          stopped: rate < 0,
          touchdown: rate < 0,
          arrest: rate > 0 ? [47, -0.25] : null,
          path: Array.from({ length: rate < 0 ? 6 : 11 }, (_, i) => [
            10 * i,
            (rate * i) / 10,
            rate,
            15 + (rate * ticks) / 20,
            i / 10,
          ]),
        })),
      }))
    }
    if (name === 'page') {
      bridge.setSlice('view', { ...bridge.slice('view').value, page: args.to })
      return null
    }
    if (name === 'maps.flyby') return maps.answer(name, args)
    if (name === 'connect.release' || name === 'connect.dismiss') return null
    if (!motion) return pilot.answer(name, args)
    const result = lab(name, args)
    if (log && args.op === 'advance') {
      window.steps += args.steps.length
      // Make cancellation reproducible even when the stand-in replies synchronously.
      if (window.hold)
        return new Promise((resolve) => {
          window.hold = false
          window.release = () => resolve(result)
        })
    }
    return result
  })
  await document.fonts.ready
}

async function until(page, expression) {
  const end = Date.now() + 12_000
  do {
    const value = await page.run(expression)
    if (value) return value
    if (page.problems.length) break
    await sleep(30)
  } while (Date.now() < end)
  const reason = await page.run("document.querySelector('[data-urban-reason]')?.dataset.urbanReason")
  throw new Error(`Waiting for ${expression} (${reason || page.problems.join(', ') || 'timeout'})`)
}

// Use real pointer events, including capture and release on a gas button.
async function click(page, selector) {
  const point = await until(
    page,
    `(() => {
    const node = $(${JSON.stringify(selector)})
    if (!node || node.disabled) return
    node.scrollIntoView({ block: 'center', behavior: 'instant' })
    const { left, top, width, height } = node.getBoundingClientRect()
    const x = left + width / 2, y = top + height / 2
    if (node.contains(document.elementFromPoint(x, y))) return { x, y }
  })()`,
  )
  for (const type of ['mousePressed', 'mouseReleased']) {
    await page.ask('Input.dispatchMouseEvent', { ...point, type, button: 'left', clickCount: 1 })
  }
}

function importCsv(count = 1, gaps = false) {
  const csv = [
    'H Craft name:LOCAL_ONLY',
    ...(gaps ? ['H Firmware revision:Betaflight 4.5.3', 'H blackbox_high_resolution:0'] : []),
    'time (us),rcCommand[0],rcCommand[1],rcCommand[2],rcCommand[3],roll,pitch,heading,GPS_coord[0],device',
    ...[0, 20000, 40000].map((t) => `${t},100,200,-250,1300,1,2,3,9999999999,LOCAL_ONLY`),
    ...(gaps
      ? [
          'invalid',
          ...[140000, 160000, 510000, 530000].map((t) => `${t},0,0,0,1300,1,2,3,9999999999,LOCAL_ONLY`),
        ]
      : []),
  ].join('\n')
  const transfer = new DataTransfer()
  transfer.items.add(new File([Array(count).fill(csv).join('\n')], 'LOCAL_ONLY.CSV', { type: 'text/csv' }))
  const input = document.querySelector('[data-log-file]')
  input.files = transfer.files
  input.dispatchEvent(new Event('change', { bubbles: true }))
}

async function failedLink(page) {
  const action = (await page.run("location.search.includes('simfailed')"))
    ? 'connect.release'
    : 'connect.dismiss'
  await until(page, `!!$('[data-connect-offer="${action}"]')`)
  assert.ok(await page.run("!!$('[data-blackbox-open]') && !$('[data-bench-lesson]')"))
  await click(page, '[data-blackbox-open]')
  await until(page, "!!$('[data-log-restricted]') && !$('[data-log-example]')")
  await click(page, '[data-log-close]')
  assert.deepEqual(await page.run('orders'), [])
  await click(page, `[data-connect-offer="${action}"]`)
  await until(page, 'orders.length > 0')
  assert.deepEqual(await page.run('orders'), [action])
}

async function restrictedLog(page) {
  await page.run(`window.beforeCut = bridge.slice('connect').value
    window.beforeFlight = bridge.slice('flight').value
    bridge.setSlice('connect', {
      ...beforeCut, go: { ...beforeCut.go, can: false, why: 'Vuelo pendiente de confirmar' },
    })`)
  await until(page, "!!$('[data-blackbox-open]') && !$('[data-bench-lesson]')")
  await click(page, '[data-blackbox-open]')
  await until(page, "!!$('[data-log-restricted]') && !!$('[data-log-file]')")
  assert.ok(await page.run("!!$('[data-blackbox]').innerText.includes('Vuelo pendiente de confirmar')"))
  assert.ok(await page.run("!$('[data-log-example]')"))
  await page.run(`(${importCsv})(1, true)`)
  await until(page, `!!$('[data-log-samples="7"]') && !!$('[data-log-chart]')`)
  assert.ok(await page.run("!$('[data-log-sim]') && !$('[data-log-hold]') && !$('[data-log-reference]')"))
  await click(page, '[data-log-play]')
  await until(page, "+$('[data-log-time]').value > 0")
  await page.run("bridge.setSlice('flight', { ...beforeFlight, flying: true })")
  await until(page, "!$('[data-blackbox]') && !$('[data-blackbox-open]')")
  await page.run(`bridge.setSlice('flight', { ...beforeFlight, link: { ...beforeFlight.link, stage: 'error' } })
    bridge.setSlice('connect', beforeCut)`)
  await click(page, '[data-blackbox-open]')
  await until(page, "!!$('[data-log-restricted]') && !$('[data-log-example]') && !$('[data-log-samples]')")
  await click(page, '[data-log-close]')
  await page.run("bridge.setSlice('flight', beforeFlight)")
  await click(page, '[data-blackbox-open]')
  await until(page, "!!$('[data-log-example]') && !$('[data-log-restricted]')")
  await click(page, '[data-log-close]')
  assert.deepEqual(await page.run('orders'), [])
}

async function blackbox(page) {
  await click(page, '[data-blackbox-open]')
  await click(page, '[data-log-example]')
  await until(page, `!!$('[data-log-samples="1201"]') && !!$('[data-log-reference="1201"]')`)
  assert.equal(await page.run('steps'), 1200)
  const values = "[...document.querySelectorAll('[data-log-chart] dd')].map(e => e.textContent)"
  const [first, initial] = await page.run(values)
  assert.notEqual(first, initial)
  await click(page, '[data-log-align]')
  await until(page, `!!$('[data-log-offset="150"]')`)
  assert.equal(await page.run("!!$('[data-log-bands]')"), false, 'A sensor gap is not a control gap')
  const [record, reference] = await page.run(values)
  assert.equal(record, first)
  assert.equal(record, reference)
  await click(page, '[data-log-zoom="1"]')
  await until(page, `$('[data-log-zoom="1"]').ariaPressed === 'true'`)
  assert.ok(await page.run("Math.abs(+$('[data-log-time]').min - 0.85) < 1e-6"))
  assert.ok(await page.run("Math.abs(+$('[data-log-duration]').dataset.logDuration - 1) < 1e-6"))
  await click(page, '[data-log-pan=forward]')
  await until(page, "Math.abs(+$('[data-log-time]').min - 1.35) < 1e-6")
  await click(page, '[data-log-zoom=all]')
  await until(page, "+$('[data-log-time]').max === 12")
  await page.run(`const ruler = $('[data-log-time]')
    ruler.value = 6
    ruler.dispatchEvent(new Event('input', { bubbles: true }))`)
  await until(page, `${values}[0] === 'Sin datos'`)
  const [, still, delta] = await page.run(values)
  assert.notEqual(still, 'Sin datos')
  assert.equal(delta, '—')
  await page.run(`(async () => {
    const { navigate } = await import('/src/bridge/nav.ts')
    $('[data-log-offset]').parentElement.nextElementSibling.querySelector('input[type=range]').focus()
    navigate('right')
  })()`)
  await until(page, `!!$('[data-log-offset="160"]')`)
  await click(page, '[data-log-reset]')
  await until(page, `!!$('[data-log-offset="0"]')`)
  await click(page, '[data-log-clear]')
  await page.run('window.hold = true')
  await click(page, '[data-log-sim]')
  await until(page, '!!window.release')
  await click(page, '[data-log-cancel]')
  await page.run('release()')
  await until(page, "orders.filter(op => op === 'close').length === 2")
  assert.equal(await page.run("!!$('[data-log-reference]')"), false)

  const before = await page.run('orders.length')
  await page.run(`(${importCsv})()`)
  await until(page, `!!$('[data-log-samples="3"]') && !!$('[data-log-units] select')`)
  assert.ok(await page.run("$('[data-log-sim]').disabled"))
  await page.run(`const scale = $('[data-log-units] select')
    scale.value = 'legacy'
    scale.dispatchEvent(new Event('change', { bubbles: true }))`)
  await until(page, "!!$('[data-log-sim]:enabled')")
  assert.equal(await page.run('orders.length'), before, 'Reading the CSV must stay local')
  await click(page, '[data-log-sim]')
  await until(page, `!!$('[data-log-reference="3"]')`)
  assert.deepEqual(await page.run(`orders.slice(${before})`), ['start', 'advance', 'close'])
  assert.equal(await page.run("document.body.innerText.includes('LOCAL_ONLY')"), false)
  await page.run(`(${importCsv})(10, true)`)
  await until(page, `!!$('[data-log-page="0"]') && !!$('[data-log-hold]')`)
  await click(page, '[data-log-forward]')
  await until(page, `!!$('[data-log-page="1"]') && !!$('[data-log-samples="7"]')`)
  assert.equal(await page.run(`$('[aria-label="Sesión"]').options.length`), 2)
  assert.ok(await page.run(`$('[aria-label="Sesión"]').options[0].text.includes('9 de 10')`))
  assert.equal(await page.run('orders.length'), before + 3, 'Switching pages must stay local')
  await until(page, `!!$('[data-log-gaps="2"]')`)
  assert.equal(await page.run("$('[data-log-bands]').getAttribute('d').split('M').length - 1"), 2)
  for (const [action, time] of [
    ['from', 0.04],
    ['to', 0.14],
    ['next', 0.16],
    ['to', 0.51],
    ['previous', 0.04],
  ]) {
    await click(page, `[data-log-gap=${action}]`)
    await until(page, `Math.abs(+$('[data-log-time]').value - ${time}) < 1e-6`)
  }
  await click(page, '[data-log-rewind]')
  await until(page, "+$('[data-log-time]').value === 0")
  assert.equal(await page.run('orders.length'), before + 3, 'Inspecting gaps must not start a simulation')
  await click(page, '[data-log-sim]')
  await until(page, `!!$('[data-log-end=gap]') && !!$('[data-log-reference="3"]')`)
  await click(page, '[data-log-hold] [role=switch]')
  await click(page, '[data-log-sim]')
  await until(page, `!!$('[data-log-held]') && !!$('[data-log-reference="5"]')`)
  await click(page, '[data-log-next]')
  await until(page, "+$('[data-log-time]').value === 0.51 && !$('[data-log-reference]')")
  await click(page, '[data-log-close]')
  await until(page, "!$('[data-blackbox]')")
  await click(page, '[data-blackbox-open]')
  await until(page, "!!$('[data-log-example]') && !$('[data-log-samples]')")
  await click(page, '[data-log-close]')
  assert.deepEqual(await page.run("orders.filter(op => op !== 'advance')"), [
    'start',
    'close',
    'start',
    'close',
    'start',
    'close',
    'start',
    'close',
    'start',
    'close',
  ])
}

async function openMeteor(page) {
  await click(page, '[data-flyby=free]')
  await until(page, "!!$('[data-map-camera] .maplibregl-map[data-idle]')")
  assert.equal(await page.run(`$('[aria-label="Relieve en 3D"]').ariaPressed`), 'false')
  await click(page, '[data-urban-enter]')
  await until(page, "!!$('[data-urban=ready]')")
}

async function review(page) {
  await openMeteor(page)
  const fits =
    "(() => { const p = $('[data-urban-panel]'); return p && p.scrollHeight <= p.clientHeight + 1 && p.scrollWidth <= p.clientWidth + 1 })()"
  assert.ok(await page.run(fits), 'Show the hover limits and start controls without scrolling')
  await click(page, '[data-urban-start]')
  await until(page, "+$('[data-urban-time]').dataset.urbanTime > 0.3")
  await click(page, '[data-urban-pause]')
  await until(page, "!!$('[data-urban-review]')")
  assert.ok(await page.run(fits), 'Keep the Blackbox shortcut and resume button visible together')
  await click(page, '[data-urban-review]')
  await until(page, "!!$('[data-blackbox] [data-log-chart]') && !$('[data-map-camera]')")
  await click(page, '[data-log-close]')
  await click(page, '[data-blackbox-open]')
  await until(page, "!!$('[data-log-last]') && !$('[data-log-chart]')")
  await click(page, '[data-log-forget]')
  await until(page, "!$('[data-log-last]')")
  assert.deepEqual(await page.run("orders.filter(op => op !== 'advance')"), [
    'maps.flyby',
    'start',
    'close',
    'page',
  ])
}

async function meteor(page) {
  await openMeteor(page)
  const gas = "+$('[data-urban-gas]').dataset.urbanGas"
  const time = "+$('[data-urban-time]').dataset.urbanTime"
  const hover = await page.run(gas)
  await click(page, '[data-urban-start]')
  await until(page, "+$('[data-urban-hover]')?.dataset.urbanHover > 0.1")
  await click(page, '[data-urban-controls] [aria-label="Subir el gas"]')
  await until(page, `${gas} > ${hover} && ${time} >= 0.25`)
  await click(page, '[data-urban-pause]')
  await until(page, "!!$('[data-urban=paused]')")
  const stopped = await page.run(time)
  const score = "+$('[data-urban-best]').dataset.urbanBest"
  const held = await page.run(score)
  assert.ok(held > 0.1 && held <= stopped)
  await page.run('new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)))')
  assert.equal(await page.run(time), stopped)
  assert.equal(await page.run(score), held)
  await click(page, '[data-urban-start]')
  await until(page, `${time} > ${stopped}`)
  await page.run('bridge.linked.value = false')
  await until(page, "!$('[data-map-camera]') && !$('[data-flyby]') && orders.at(-1) === 'close'")
  await page.run('bridge.linked.value = true')
  await until(page, "!!$('[data-flyby=free]')")
  assert.equal(await page.run("!!$('[data-map-camera]')"), false)
  assert.deepEqual(await page.run("orders.filter(op => op !== 'advance')"), ['maps.flyby', 'start', 'close'])
}

async function incidents(page) {
  await click(page, '[data-incident-lab]')
  const delay = '[data-incident=delay] [role=switch]'
  await click(page, delay)
  await until(page, `$('${delay}').ariaChecked === 'true'`)
  await click(page, '[data-incident-run]')
  await until(page, "!!$('[data-incident-result] [data-incident-peak]')")
  await until(page, "$('[data-incident-result]').getBoundingClientRect().top < innerHeight / 2")
  await click(page, '[data-incident-only=delay]')
  await until(page, "!!$('[data-incident-all]') && !$('[data-incident-only]')")
  const inside = () => page.run('document.scrollingElement.scrollHeight === innerHeight && scrollY === 0')
  assert.ok(await inside(), 'An isolated comparison must not scroll the page header away')
  await click(page, '[data-incident-all]')
  await until(page, "!!$('[data-incident-only=delay]') && !$('[data-incident-all]')")
  await click(page, '[data-incident-pin]')
  await until(page, "$('[data-incident-pin]').ariaPressed === 'true'")
  await click(page, '[data-incident-save]')
  await until(page, `!!$('[data-incident-saved][aria-pressed=true]')`)
  assert.ok(await inside(), 'Saved labels must stay inside their scrolling column')
  await click(page, delay)
  await until(page, "$('[data-incident-saved]').ariaPressed === 'false'")
  await click(page, '[data-incident-saved]')
  await until(page, `$('${delay}').ariaChecked === 'true'`)
  assert.deepEqual(await page.run('orders'), [
    'pilot.incidents',
    'pilot.trial',
    'pilot.trial',
    'pilot.trial',
    'pilot.keep',
  ])
}

async function loadLean(page) {
  await page.run(`import('/src/cockpit/hover.ts').then(({recordedLean}) => {
    recordedLean.value = {roll:8,pitch:-4,ordinal:2}
  })`)
  // The settings tab resets its scroll position once its lazy content mounts.
  await until(page, "!!$('[data-hover-load]')")
  await page.run('new Promise(done => requestAnimationFrame(() => requestAnimationFrame(() => done(true))))')
  await click(page, '[data-hover-load]')
  await until(page, `$('[data-hover-load]').getAttribute('aria-pressed') === 'true'`)
  assert.deepEqual(await page.run('orders'), [])
  await click(page, '[data-hover-start]')
  await until(page, 'orders.length === 1')
  assert.deepEqual(await page.run('orders'), ['sim.hoverStart'])
}

async function hover(page) {
  await page.run(`bridge.setSlice('practice', { ...bridge.slice('practice').value, paused: true,
    hover: { bias: [0.8, -0.4], heightError: 0, rpm: [3000,3500,4000,5000], streak: 1, best: 2,
    offset: [0,0], velocity: [0,0], gas: 15, running: true, landed: false, rewind: 2, canCompare: true } })`)
  await click(page, '[data-hover-compare]')
  await until(page, "!!$('[data-hover-lab]')")
  assert.equal(await page.run("document.querySelectorAll('[data-hover-lab] polyline').length"), 3)
  assert.equal(await page.run("document.querySelectorAll('[data-hover-lab] tbody tr').length"), 3)
  assert.ok(
    await page.run(`(() => {
    const pane = $('[data-hover-lab]').parentElement
    return pane.scrollWidth <= pane.clientWidth + 1
  })()`),
  )
  for (const ticks of [40, 60, 20]) {
    const selector = `[data-hover-duration="${ticks}"]`
    await click(page, selector)
    await until(page, `$('${selector}').getAttribute('aria-pressed') === 'true'`)
    assert.equal(await page.run("$('[data-hover-lab] rect').width.baseVal.value"), ticks * 6)
    assert.ok(
      await page.run(
        `$('[data-hover-lab] tbody tr:last-child td:nth-child(2)').textContent.includes('${15 + ticks / 20}')`,
      ),
    )
  }
  assert.deepEqual(await page.run('orders'), ['sim.hoverCompare'])
  const positions = "[...document.querySelectorAll('[data-hover-lab] circle')].map(c => c.cx.baseVal.value)"
  assert.deepEqual(await page.run(positions), [300, 600, 600])
  assert.ok(await page.run("!!$('[data-hover-arrest]') && !!$('[data-hover-stopped]')"))
  await page.run(`(() => {
    const slider = $('[data-hover-lab] input[type=range]')
    slider.value = '20'
    slider.dispatchEvent(new Event('input',{bubbles:true}))
    slider.dispatchEvent(new Event('change',{bubbles:true}))
  })()`)
  await until(page, `${positions}.every(x => x === 120)`)
  assert.ok(await page.run("!$('[data-hover-arrest]') && !$('[data-hover-stopped]')"))
  await click(page, '[data-hover-return]')
  await click(page, '[data-drift-compare]')
  await until(page, "!!$('[data-hover-lab]')")
  assert.equal(await page.run("document.querySelectorAll('[data-hover-lab] polyline').length"), 3)
  assert.ok(
    await page.run("$('[data-hover-lab] tbody tr:last-child td:nth-child(2)').textContent.endsWith(' m')"),
  )
  await click(page, '[data-hover-duration="60"]')
  await until(page, "$('[data-hover-lab] rect').width.baseVal.value === 360")
  await click(page, '[data-hover-return]')
  await click(page, '[data-hover-back]')
  await until(page, 'orders.length === 3')
  assert.deepEqual(await page.run('orders'), ['sim.hoverCompare', 'sim.driftCompare', 'sim.hoverBack'])
}

async function retryFlight(page) {
  await until(page, `!!$('[data-flight-values]')`)
  await page.run(`(() => {
    const review=bridge.slice('review').value
    const fetch=window.fetch
    let broken=true
    const address=review.data+'#new'
    window.fetch=(url,options)=>{
      if(url===address && broken) {
        broken=false
        return Promise.resolve(new Response('unavailable',{status:503}))
      }
      return fetch(url,options)
    }
    bridge.setSlice('review',{...review,data:address})
  })()`)
  await until(page, `!!$('[data-flight-retry]') && !$('[data-flight-values]')`)
  await click(page, '[data-flight-retry]')
  await until(page, `!!$('[data-flight-values]') && !$('[data-flight-retry]')`)
  await page.run(`(() => {
    const flights=bridge.slice('flights').value
    const fetch=window.fetch
    let broken=true
    window.fetch=(url,options)=>{
      if(url===flights.rows && broken) {
        broken=false
        return Promise.resolve(new Response('{'))
      }
      return fetch(url,options)
    }
    bridge.setSlice('flights',{...flights,open:false})
  })()`)
  await click(page, '[data-flight-retry]')
  await until(page, `!!$('input[aria-label="Buscar vuelos"]') && !$('[data-flight-retry]')`)
}

async function flightReview(page) {
  const film = "bridge.slice('film').value"
  await until(page, `!!$('section[aria-label="Tensión"]')`)
  assert.equal(await page.run(`!!$('section[aria-label="Altura"]')`), false)
  await click(page, '[data-flight-event="2"]')
  await until(page, `$('button[data-flight-event="2"]').getAttribute('aria-current')==='true'`)
  await click(page, '[data-flight-around="2"]')
  await until(page, `!!$('[data-flight-range]') && ${film}.playing`)
  assert.deepEqual(await page.run(`${film}.repeat`), [116, 120])
  await click(page, '[data-flight-start]')
  await until(page, `!${film}.playing && ${film}.at===116`)
  await click(page, '[data-flight-unloop]')
  await until(page, `!${film}.repeat`)
  await click(page, 'aside fieldset label:last-of-type')
  await click(page, '[data-flight-peak="volts"]')
  await until(page, `${film}.at===132`)
  await page.run(
    `(() => {const node=$('select[aria-label="Velocidad de reproducción"]');node.value='0.25';node.dispatchEvent(new Event('change',{bubbles:true}))})()`,
  )
  await until(page, `${film}.speed===0.25`)
  await click(page, '[data-flight-a]')
  await click(page, '[data-flight-next]')
  await until(page, `${film}.at===132.1 && $('[data-flight-b]').disabled`)
  await click(page, '[data-flight-back]')
  await until(page, `${film}.at===132`)
  await page.ask('Input.dispatchKeyEvent', { type: 'keyDown', key: 'ArrowRight', code: 'ArrowRight' })
  await page.ask('Input.dispatchKeyEvent', { type: 'keyUp', key: 'ArrowRight', code: 'ArrowRight' })
  await click(page, '[data-flight-b]')
  await until(page, `${film}.playing && !!$('[data-flight-range]')`)
  assert.deepEqual(await page.run(`${film}.repeat`), [132, 133])
  await until(
    page,
    `!!$('[data-flight-peak="ab-volts"]') && $('button[data-flight-peak="ab-volts"]').innerText.includes('3,14')`,
  )
  assert.equal(await page.run(`$('input[aria-label="Tensión"]').min`), '132')
  assert.equal(await page.run(`$('input[aria-label="Tensión"]').max`), '133')
  await click(page, '[data-flight-peak="link"]')
  await until(page, `${film}.at===96 && !${film}.playing && !${film}.repeat`)
  await click(page, '[data-flight-values]')
  await until(page, `$('dialog[open]')?.innerText.includes(' V')`)
  assert.equal(await page.run('document.documentElement.scrollWidth > innerWidth'), false)
}

async function check(browser, base, query, test, allowed, width = 1120, height = 700) {
  const page = await browser.page(width, height, 0.5)
  try {
    await page.ask('Page.addScriptToEvaluateOnNewDocument', { source: `(${isolate})()` })
    await page.ask('Page.navigate', { url: `${base}?mock=${query}&lang=es` })
    await until(page, "!!window.inLanguage && !!document.querySelector('main')")
    await page.run(`(${observe})(${JSON.stringify(allowed)})`)
    try {
      await test(page)
    } finally {
      assert.equal(await page.run("orders.includes('unexpected')"), false, 'Unexpected command or payload')
    }
    assert.deepEqual(page.problems, [])
    console.log(`OK ${test.name} ${width}×${height}`)
  } finally {
    await page.close()
  }
}

delete process.env.COMETA_UI
const server = await createServer({
  logLevel: 'error',
  server: {
    host: '127.0.0.1',
    port: 0,
    hmr: false,
    watch: null,
    headers: {
      'Content-Security-Policy': "default-src 'self' data: blob:; style-src 'self' 'unsafe-inline'",
    },
  },
})
let browser
try {
  assert.ok(!server.config.server.proxy)
  await server.listen()
  const base = server.resolvedUrls.local[0]
  assert.equal(new URL(base).hostname, '127.0.0.1')
  browser = await openChrome()
  const reviewCommands = ['film.loop', 'film.unloop', 'film.step', 'film.event', 'film.seek', 'film.speed']
  const journal = 'ground,open,nogps,novideo,voltage,nophotos&page=flights'
  await check(browser, base, journal, retryFlight, [], 640, 400)
  await check(browser, base, journal, flightReview, reviewCommands)
  await check(browser, base, journal, flightReview, reviewCommands, 640, 400)
  const practice = ['sim.hoverCompare', 'sim.driftCompare', 'sim.hoverBack']
  const settings = 'sim,meteor&page=settings&at=practice'
  await check(browser, base, settings, loadLean, ['sim.hoverStart'])
  await check(browser, base, settings, loadLean, ['sim.hoverStart'], 640, 400)
  await check(browser, base, 'sim,meteor,paused', hover, practice)
  await check(browser, base, 'sim,meteor,paused', hover, practice, 640, 400)
  await check(browser, base, 'off&page=connect&family=sim', blackbox, ['blackbox.reference'])
  await check(browser, base, 'off&page=connect&family=sim', restrictedLog, [], 640, 400)
  await check(
    browser,
    base,
    'off,simerror&page=connect&family=sim',
    failedLink,
    ['connect.dismiss'],
    640,
    400,
  )
  await check(
    browser,
    base,
    'off,simfailed&page=connect&family=sim',
    failedLink,
    ['connect.release'],
    640,
    400,
  )
  await check(browser, base, 'off,maps,saver,urban&page=maps', meteor, ['maps.flyby', 'maps.meteor'])
  const city = 'off,maps,saver,urban&page=maps&family=sim'
  const handoff = ['maps.flyby', 'maps.meteor', 'page']
  await check(browser, base, city, review, handoff)
  await check(browser, base, city, review, handoff, 640, 400)
  const trials = ['pilot.incidents', 'pilot.trial', 'pilot.keep']
  await check(browser, base, 'flying,maps&page=autopilot', incidents, trials)
  await check(browser, base, 'flying,maps&page=autopilot', incidents, trials, 640, 400)
} finally {
  await browser?.close()
  await server.close()
}
