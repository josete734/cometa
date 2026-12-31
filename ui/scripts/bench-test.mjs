// From ui: node scripts/bench-test.mjs. Only Vite fixtures in a temporary Chrome profile.
import assert from 'node:assert/strict'
import { createServer } from 'vite'
import { openChrome, sleep } from './chrome.mjs'

const languages = ['es', 'en', 'fr', 'de', 'ru', 'ca', 'zh']

// Installed before the stand-in starts. A missed ?mock must never reach an app.
function observe() {
  const orders = []
  const info = console.info
  console.info = (...args) => {
    if (args[0] === '→') orders.push([args[1], args[2]])
    info(...args)
  }
  window.WebSocket = new Proxy(window.WebSocket, {
    construct() {
      throw new Error('The USB bench test cannot use a WebSocket')
    },
  })
  const panel = () => document.querySelector('main > div > section')
  const body = () => panel()?.lastElementChild
  const part = (index) => document.querySelectorAll('main > fieldset > label')[index]
  const dry = () =>
    [...panel().querySelectorAll('summary')].find(
      (el) => el.textContent.trim() === window.t('Probar el mando sin transmitir'),
    )
  const paint = () =>
    new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(() => resolve())))
  Object.assign(window, {
    orders,
    panel,
    body,
    part,
    dry,
    paint,
    badge: (index) => part(index)?.lastElementChild.lastElementChild.textContent,
    action: (index = 0) => body()?.querySelectorAll('button')[index],
    valueOfSlice: (key) => window.bridge.slice(key).value,
    async show(key, value) {
      window.bridge.setSlice(key, value)
      await paint()
    },
    sticks: () =>
      [...document.querySelectorAll('main figure')].map((figure) => {
        const { left, top } = figure.querySelector('[style*="left"]').style
        return [parseFloat(left), parseFloat(top)]
      }),
  })
}

async function until(page, expression, message) {
  const end = Date.now() + 6000
  do {
    const value = await page.run(expression)
    if (value) return value
    if (page.problems.length) break
    await sleep(20)
  } while (Date.now() < end)
  throw new Error(`${message} (${page.problems.join(', ') || expression})`)
}

async function visit(page, base, words, family = 'usb', lang = 'es') {
  const url = new URL(base)
  url.search = new URLSearchParams({ mock: `off,novideo,${words}`, page: 'connect', family, lang })
  await page.ask('Page.navigate', { url: url.href })
  await until(
    page,
    `location.href === ${JSON.stringify(url.href)} && !!window.inLanguage && !!panel()?.querySelector('h1')`,
    `Cannot open ${url.search}`,
  )
  await page.run(`(async () => {
    window.bridge = await import('/src/bridge/client.ts')
    window.t = (await import('/src/lib/t.ts')).t
    await document.fonts.ready
    await paint()
  })()`)
  assert.deepEqual(
    await page.run(
      `[bridge.linked.value, valueOfSlice('flight').source, valueOfSlice('flight').flying, valueOfSlice('connect').family, document.documentElement.lang]`,
    ),
    [true, 'none', false, family, lang],
  )
  assert.deepEqual(await page.run('orders'), [])
  assert.deepEqual(page.problems, [])
}

// The bench mock supplies static snapshots. Replay its actual payloads through
// the same signals as the app, separately from checking each outgoing click.
async function snapshots(page, base) {
  const cases = {}
  for (const word of [
    'reading',
    'armed',
    'noarmstate',
    'tilted',
    'axes',
    'axesdone',
    'headinghome',
    'centering',
    'holding',
    'axespass',
    'nolink',
    'alerts',
    'failsafe',
    'passed',
    'failed',
    'unsure',
    'waiting',
    'download',
    'saved',
    'broken',
    'noflash',
  ]) {
    await visit(page, base, `live,${word}`)
    cases[word] = await page.run("valueOfSlice('bench')")
  }
  await visit(page, base, '')
  cases.disconnected = await page.run("valueOfSlice('connect')")
  await visit(page, base, 'nopad', 'fpv')
  cases.fpv = await page.run("valueOfSlice('connect')")
  cases.noPad = await page.run("valueOfSlice('sticks')")
  return cases
}

// Use real hit targets. Disabled buttons have no pointer events, so verify their
// native disabled state and that even a programmatic click issues no command.
async function press(page, target, name, args = {}) {
  const point = await until(
    page,
    `(async () => {
    const node = ${target}
    if (!node || node.disabled || node.ariaDisabled === 'true') return
    node.scrollIntoView({ block: 'center', behavior: 'instant' })
    await paint()
    const { left, top, width, height } = node.getBoundingClientRect()
    const x = left + width / 2, y = top + height / 2
    if (node.contains(document.elementFromPoint(x, y))) return { x, y }
  })()`,
    `Cannot press ${target}`,
  )
  for (const type of ['mousePressed', 'mouseReleased']) {
    await page.ask('Input.dispatchMouseEvent', { ...point, type, button: 'left', clickCount: 1 })
  }
  await page.run('paint()')
  if (name) page.expected.push([name, args])
  assert.deepEqual(await page.run('orders'), page.expected, target)
}

async function blocked(page) {
  assert.equal(await page.run('action()?.disabled'), true, 'Expected a disabled button')
  assert.equal(
    await page.run('(() => { const n = orders.length; action().click(); return orders.length === n })()'),
    true,
  )
}

async function tab(page, index) {
  await press(page, `part(${index})`)
  assert.equal(await page.run(`part(${index}).querySelector('input').checked`), true)
}

async function summaryAndAxes(page) {
  assert.equal(
    await page.run(`panel().ariaLabel === t('Banco USB') &&
    document.querySelector('main > fieldset > legend').textContent === t('Partes del banco') &&
    panel().querySelector('h1').textContent === 'BETAFPVG473' &&
    panel().textContent.includes(t('Acelerómetro')) &&
    !body().querySelector('input[type=checkbox]')`),
    true,
    'With the radio on, the calibration must not be offered',
  )
  assert.equal(await page.run("body().querySelectorAll('details').length"), 2)
  await press(page, "body().querySelector('details summary')")
  assert.equal(await page.run("body().querySelector('details').open"), true)
  await press(page, 'action()', 'bench.report')
  await page.run("show('bench', cases.reading)")
  await blocked(page)
  await tab(page, 1)
  await blocked(page)
  await page.run(`(() => {
    const usb = t('La prueba de ejes requiere solo USB, sin batería.')
    const { axes } = cases.live
    return show('bench', {
      ...cases.live,
      power: { ...cases.live.power, cells: 1, volts: 4.12 },
      axes: { ...axes, start: { ...axes.start, can: false, why: usb } },
    })
  })()`)
  await blocked(page)
  assert.equal(
    await page.run("body().textContent.split(t('La prueba de ejes requiere solo USB, sin batería.')).length"),
    2,
    'Show the USB-only warning exactly once',
  )
  for (const name of ['armed', 'noarmstate']) {
    await page.run(`show('bench', cases.${name})`)
    await blocked(page)
    assert.ok(await page.run(`body().textContent.includes(cases.${name}.axes.start.why)`))
    assert.equal(
      await page.run(
        "body().textContent.includes(t('Solo USB, sin batería. Sigue la silueta y vuelve al centro entre movimientos.'))",
      ),
      false,
    )
  }
  assert.ok(
    await page.run("body().textContent.includes(t('Si el aviso persiste, vuelve a conectar el USB.'))"),
  )
  await page.run("show('bench', cases.tilted)")
  await blocked(page)
  assert.ok(await page.run('body().textContent.includes(cases.tilted.axes.start.why)'))
  await page.run("show('bench', cases.live)")
  await press(page, 'action()', 'bench.axes', { do: 'start' })
  for (const name of ['centering', 'headinghome']) {
    await page.run(`show('bench', cases.${name})`)
    await blocked(page)
    assert.ok(
      await page.run(
        "body().textContent.includes(t('Vuelve al centro')) && !body().querySelector('[aria-current=step]') && !action(1).disabled",
      ),
    )
  }
  assert.ok(
    await page.run("body().textContent.includes(t('Gira ~° a la izquierda hasta el rumbo inicial.',29))"),
  )
  await page.run("show('bench', cases.holding)")
  assert.ok(await page.run("body().textContent.includes(t('Mantén posición'))"))
  await page.run("show('bench', cases.axes)")
  assert.ok(
    await page.run(
      "body().querySelector('[aria-current=step]').textContent.includes(cases.axes.axes.steps[2].label)",
    ),
  )
  assert.equal(await page.run(`body().querySelector('[role=progressbar]').ariaValueNow`), '45')
  await press(page, 'action()', 'bench.axes', { do: 'skip' })
  await press(page, 'action(1)', 'bench.axes', { do: 'reset' })
  await page.run("show('bench', cases.axesdone)")
  assert.ok(await page.run("badge(1) === t('~ de 6 bien', 5)"))
  assert.ok(
    await page.run(
      "body().textContent.includes('26°') && body().textContent.includes(cases.axesdone.axes.steps[2].detail)",
    ),
  )
  await page.run("show('bench', cases.axespass)")
  assert.ok(await page.run("badge(1) === t('~ de 6 bien', 6)"))
  await press(page, 'action(1)', 'bench.report')
}

// The only order that can write to the board: one offer, a declared consent and a single send.
async function calibration(page) {
  await tab(page, 0)
  await page.run("show('bench', cases.nolink)")
  const consent = "body().querySelector('input[type=checkbox]')"
  assert.equal(await page.run('action(1)?.disabled'), true, 'Calibrating needs the consent first')
  await press(page, `${consent}.closest('label')`)
  assert.equal(await page.run(`${consent}.checked`), true)
  await press(page, 'action(1)', 'bench.calibrate', { ticket: await page.run('cases.nolink.level.ticket') })
  await page.run(
    "show('bench', {...cases.nolink, level: {...cases.nolink.level, state: 'pending', ticket: null}})",
  )
  assert.ok(
    await page.run(`!${consent} && document.querySelector('main > fieldset').disabled`),
    'While the board saves the calibration nothing else can start',
  )
  await page.run("show('bench', cases.nolink)")
  assert.equal(await page.run(`${consent}.checked`), false, 'A new offer asks for the consent again')
  await page.run("show('bench', cases.live)")
}

async function receiver(page) {
  await tab(page, 2)
  await page.run("show('bench', cases.reading)")
  assert.deepEqual(await page.run('sticks()'), [])
  assert.ok(await page.run("body().textContent.includes(t('Sin canales'))"))
  await page.run("show('bench', cases.noarmstate)")
  assert.ok(
    await page.run(`badge(2) === t('Sin confirmar') &&
    !body().textContent.includes(t('Mueve la emisora')) && !body().textContent.includes(t('No llega la emisora'))`),
    'Channels without board status cannot confirm a live link or a radio loss',
  )
  await page.run("show('bench', cases.live)")
  // MSP_RC is roll, pitch, yaw, throttle. Mode 1 exchanges the two vertical axes.
  assert.deepEqual(await page.run('sticks()'), [
    [50, 90],
    [67.6, 62],
  ])
  await page.run("show('bench', {...cases.live, rc: {...cases.live.rc, mode: 1}})")
  assert.deepEqual(await page.run('sticks()'), [
    [50, 62],
    [67.6, 90],
  ])
  await page.run("show('bench', cases.alerts)")
  assert.ok(
    await page.run(`cases.alerts.rc.alerts.length === 2 &&
    cases.alerts.rc.alerts.every(a => body().textContent.includes(a)) &&
    body().textContent.includes(cases.alerts.rc.quality)`),
    'Missing receiver alerts or sample counts',
  )
  await press(page, 'action()', 'bench.radio', { do: 'reset' })
  await page.run("show('bench', cases.nolink)")
  assert.ok(
    await page.run(`badge(2) === t('Sin emisora') && !action() &&
    body().textContent.includes(t('No llega la emisora')) &&
    Number(getComputedStyle(document.querySelector('main figure').parentElement.parentElement).opacity) < 1`),
    'Lost radio must dim the sticks and remove the live label',
  )
  await page.run("show('bench', cases.waiting)")
  assert.deepEqual(await page.run('sticks()'), [])
}

async function failsafe(page) {
  await tab(page, 3)
  for (const name of ['reading', 'armed', 'download', 'noarmstate']) {
    await page.run(`show('bench', cases.${name})`)
    await blocked(page)
  }
  await page.run("show('bench', cases.live)")
  await press(page, 'action()', 'bench.failsafe', { do: 'start' })
  await page.run("show('bench', cases.failsafe)")
  assert.ok(
    await page.run(`badge(3) === t('En curso') &&
    body().querySelector('[role=status]').textContent === cases.failsafe.failsafe.detail &&
    body().querySelectorAll('ol li').length === 4 && body().querySelectorAll('[aria-current=step]').length === 1`),
    'Running check must display the current step and prompt',
  )
  await press(page, 'action()', 'bench.failsafe', { do: 'reset' })
  for (const [result, badgeKey, marks] of [
    ['passed', 'Superada en la mesa', [0, 0, 0, 0, 0, 1]],
    ['failed', 'Fallado', [0, 0, 2, 1, 1, 1]],
    ['unsure', 'Sin concluir', [0, 0, 0, 1, 0, 1]],
  ]) {
    await page.run("show('bench', cases.live)")
    await press(page, 'action()', 'bench.failsafe', { do: 'start' })
    await page.run("show('bench', cases.failsafe)")
    await page.run(`show('bench', cases.${result})`)
    assert.ok(
      await page.run(`badge(3) === t('${badgeKey}') &&
      body().querySelector('h2').textContent === cases.${result}.failsafe.title &&
      action().textContent.trim() === cases.${result}.failsafe.start.label`),
      result,
    )
    const actual = await page.run(`[...body().querySelectorAll('li')].map(li =>
      ['Visto', 'Sin ver', 'Mal'].findIndex(key => t(key) === li.lastElementChild.textContent))`)
    assert.deepEqual(actual, marks, `${result}: motors in flight must always remain unobserved`)
  }
  await press(page, 'action()', 'bench.failsafe', { do: 'start' })
  await page.run("show('bench', cases.failsafe)")
  await page.run("show('bench', cases.waiting)")
  assert.ok(
    await page.run(`!action() && !body().querySelector('ol, ul, p[role=status]') &&
    body().querySelector('[role=status]').textContent.includes(cases.waiting.waiting) &&
    [0,1,2,3,4].every(i => badge(i) === '—')`),
    'Unplugging must replace the check with the USB warning',
  )
  await page.run("show('bench', cases.live)")
  assert.ok(await page.run("badge(3) === t('Sin probar') && !action().disabled"))
}

async function blackbox(page) {
  await tab(page, 4)
  for (const name of ['reading', 'noflash']) {
    await page.run(`show('bench', cases.${name})`)
    assert.ok(await page.run('!action()'))
  }
  await page.run("show('bench', cases.armed)")
  await blocked(page)
  assert.ok(await page.run('body().textContent.includes(cases.armed.blackbox.start.why)'))
  await page.run("show('bench', cases.live)")
  await press(page, 'action()', 'bench.blackbox', { do: 'download' })
  await page.run("show('bench', cases.download)")
  assert.equal(await page.run("body().querySelector('[role=progressbar]').ariaValueNow"), '41')
  await tab(page, 1)
  await blocked(page)
  await tab(page, 4)
  await press(page, 'action()', 'bench.blackbox', { do: 'cancel' })
  await page.run(`show('bench', {...cases.live, blackbox: {...cases.live.blackbox, state: 'cancelled'}})`)
  assert.ok(
    await page.run(`body().textContent.includes(t('Descarga cancelada')) &&
    !body().querySelector('[role=progressbar]') && !action().disabled`),
    'The copy must be retryable after cancel',
  )
  await press(page, 'action()', 'bench.blackbox', { do: 'download' })
  await page.run("show('bench', cases.broken)")
  assert.ok(await page.run('body().textContent.includes(cases.broken.blackbox.message)'))
  await press(page, 'action()', 'bench.blackbox', { do: 'download' })
  await page.run("show('bench', cases.saved)")
  assert.ok(
    await page.run(`body().textContent.includes(cases.saved.blackbox.file) &&
    body().textContent.includes(cases.saved.blackbox.sha) && body().querySelectorAll('li').length === 2`),
    'Missing file, checksum or log entries',
  )
  await page.run("show('bench', cases.waiting)")
  assert.ok(await page.run('!action() && !body().textContent.includes(cases.saved.blackbox.file)'))
  await page.run("show('bench', cases.live)")
  assert.ok(await page.run('!body().textContent.includes(cases.saved.blackbox.sha)'))
  await press(page, "panel().querySelector('header button')", 'connect.stop')
  await page.run("show('connect', cases.disconnected)")
  assert.ok(await page.run("panel().ariaLabel === 'Betaflight' && !valueOfSlice('connect').usb.open"))
}

async function controller(page) {
  await page.run("show('connect', cases.fpv)")
  const preview = "dry().closest('details')"
  assert.ok(await page.run(`!${preview}.open && !${preview}.querySelector('table')`))
  await press(page, 'dry()')
  await until(page, `!!${preview}.querySelector('table')`, 'No gamepad preview')
  assert.deepEqual(await page.run('sticks()'), [
    [50, 42],
    [70, 62],
  ])
  assert.deepEqual(await page.run(`[...${preview}.querySelectorAll('tbody td')].map(c => c.textContent)`), [
    '+28 %',
    '+41 %',
    '−16 %',
    '−22 %',
    '0 %',
    '0 %',
  ])
  assert.ok(
    await page.run(`${preview}.textContent.includes(t('~ pulsado', 'LB')) &&
    ${preview}.textContent.includes(t('~ suelto', 'RB'))`),
    'Gamepad shoulder buttons differ from the sample',
  )
  for (const [input, key] of [
    ['cases.noPad', 'Conecta un mando para probarlo.'],
    ['null', 'Con los mandos enviándose no hay prueba.'],
  ]) {
    await page.run(`show('sticks', ${input})`)
    assert.ok(
      await page.run(`${preview}.textContent.includes(t('${key}')) &&
      !${preview}.querySelector('table, figure')`),
      key,
    )
  }
  await page.run("show('sticks', cases.pad)")
  await press(page, 'dry()')
  await until(page, `!${preview}.open && !${preview}.querySelector('table, figure')`, 'Stale gamepad preview')
}

// A learner can read the exercises without entering the USB page or
// dispatching any command. Include a wrong answer and a fresh attempt.
async function lesson(page, base, lang) {
  await visit(page, base, 'empty', 'sim', lang)
  page.expected = []
  const element = (selector) => `document.querySelector('${selector}')`
  const enter = element('[data-bench-lesson]')
  const dialog = element('dialog[open][data-bench-case]')
  const score = () => page.run(`${element('[data-bench-score]')}.innerText`)
  await press(page, enter)
  for (const [id, verdict, pick, total] of [
    ['fall', 'passed', 'passed', 1],
    ['small', 'inconclusive', 'passed', 1],
    ['high', 'failed', 'failed', 2],
    ['absent', 'inconclusive', 'inconclusive', 3],
  ]) {
    assert.equal(await page.run(`${dialog}.dataset.benchCase`), id)
    assert.equal(await page.run(`${dialog}.querySelectorAll('dd').length`), 3)
    assert.ok(await page.run('document.activeElement.hasAttribute("data-bench-answer")'))
    await press(page, element(`[data-bench-answer="${pick}"]`))
    assert.equal(await page.run(`${element('[data-bench-verdict]')}.dataset.benchVerdict`), verdict)
    assert.ok((await score()).endsWith(`${total}/4`))
    assert.ok(await page.run('document.activeElement.hasAttribute("data-bench-next")'))
    await press(page, element('[data-bench-next]'))
  }
  assert.ok((await score()).endsWith('0/4'))
  await press(page, element('[data-bench-answer="failed"]'))
  for (const type of ['rawKeyDown', 'keyUp']) {
    await page.ask('Input.dispatchKeyEvent', {
      type,
      key: 'Escape',
      code: 'Escape',
      windowsVirtualKeyCode: 27,
    })
  }
  await until(page, `!${dialog} && document.activeElement === ${enter}`, 'Lesson retained focus')
  await press(page, enter)
  assert.equal(await page.run(`${dialog}.dataset.benchCase`), 'fall')
  assert.equal(await page.run(`!!${element('[data-bench-verdict]')}`), false)
  assert.deepEqual(await page.run('orders'), [])
  assert.deepEqual(page.problems, [])
  console.log(`OK offline failsafe · ${lang} · four cases, retry and close, no commands`)
}

async function check(page, base, lang, cases) {
  await visit(page, base, 'live', 'usb', lang)
  page.expected = []
  if (lang !== 'es') assert.notEqual(await page.run("t('Partes del banco')"), 'Partes del banco')
  await page.run(
    `window.cases = ${JSON.stringify(cases)}; cases.live = valueOfSlice('bench'); cases.pad = valueOfSlice('sticks'); void 0`,
  )
  for (const test of [summaryAndAxes, calibration, receiver, failsafe, blackbox, controller]) {
    try {
      await test(page)
    } catch (error) {
      throw new Error(`${lang} / ${test.name}: ${error.message}`, { cause: error })
    }
  }
  assert.deepEqual(await page.run('orders'), page.expected)
  const names = page.expected.map(([name]) => name)
  assert.deepEqual(
    names.filter(
      (name) =>
        ![
          'bench.report',
          'bench.axes',
          'bench.calibrate',
          'bench.radio',
          'bench.failsafe',
          'bench.blackbox',
          'connect.stop',
        ].includes(name),
    ),
    [],
  )
  assert.equal(await page.run("valueOfSlice('flight').source"), 'none')
  assert.deepEqual(page.problems, [])
  console.log(`OK USB bench · ${lang} · ${names.length} mock commands`)
}

delete process.env.COMETA_UI
const server = await createServer({
  envFile: false,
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
  assert.ok(server.config.plugins.some((p) => p.name === 'cometa-without-a-core'))
  await server.listen()
  const base = server.resolvedUrls.local[0]
  assert.equal(new URL(base).hostname, '127.0.0.1')
  browser = await openChrome()
  const page = await browser.page(800, 500)
  try {
    await page.ask('Page.addScriptToEvaluateOnNewDocument', { source: `(${observe})()` })
    const cases = await snapshots(page, base)
    for (const lang of languages) {
      await lesson(page, base, lang)
      await check(page, base, lang, cases)
    }
  } finally {
    await page.close()
  }
} finally {
  await browser?.close()
  await server.close()
}
