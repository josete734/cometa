// A Chrome without a window, driven through its own protocol. No dependencies.
// CHROME is the path of the program, if it is not in one of the usual places.
import { spawn } from 'node:child_process'
import { existsSync, mkdtempSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'

const CHROME = [
  process.env.CHROME,
  '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',
  '/usr/bin/google-chrome',
  'C:/Program Files/Google/Chrome/Application/chrome.exe',
].find((path) => path && existsSync(path))

export const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms))

/** `page()` opens a tab; `close()` leaves nothing behind. Only a film needs the scale here too. */
export async function openChrome(scale = 1) {
  if (!CHROME) throw new Error('CHROME=/path/to/chrome is missing')
  const profile = mkdtempSync(join(tmpdir(), 'cometa-chrome-'))
  const chrome = spawn(CHROME, [
    '--headless=new',
    '--remote-debugging-port=0',
    '--no-first-run',
    '--hide-scrollbars',
    // A machine without a GPU, like those of GitHub, draws the maps and the video too.
    '--enable-unsafe-swiftshader',
    `--force-device-scale-factor=${scale}`,
    '--autoplay-policy=no-user-gesture-required',
    `--user-data-dir=${profile}`,
    'about:blank',
  ])
  const address = await new Promise((resolve, reject) => {
    let text = ''
    chrome.stderr.on('data', (chunk) => {
      text += chunk
      const found = /DevTools listening on (ws:\S+)/.exec(text)
      if (found) resolve(found[1])
    })
    chrome.on('exit', () => reject(new Error(text)))
  })
  const socket = new WebSocket(address)
  await new Promise((resolve) => socket.addEventListener('open', resolve))
  let id = 0
  const waiting = new Map()
  const tabs = new Map()
  socket.addEventListener('message', ({ data }) => {
    const message = JSON.parse(data)
    if (message.id) {
      const pending = waiting.get(message.id)
      if (!pending) return // A late reply after a timeout.
      const { resolve, reject, timer } = pending
      clearTimeout(timer)
      waiting.delete(message.id)
      message.error ? reject(new Error(message.error.message)) : resolve(message.result)
    } else tabs.get(message.sessionId)?.(message)
  })
  const send = (method, params = {}, sessionId) =>
    new Promise((resolve, reject) => {
      const mine = ++id
      // READY may wait for the page, its images, canvases and map in sequence.
      const timer = setTimeout(
        () => {
          waiting.delete(mine)
          reject(new Error(`${method}: no answer`))
        },
        method === 'Runtime.evaluate' ? 45_000 : 20_000,
      ).unref()
      waiting.set(mine, { resolve, reject, timer })
      socket.send(JSON.stringify({ id: mine, method, params, sessionId }))
    })

  return {
    /** A tab of that size. `problems` fills with everything the page complains about. */
    async page(width, height, scale = 1) {
      const { targetId } = await send('Target.createTarget', { url: 'about:blank' })
      const { sessionId } = await send('Target.attachToTarget', { targetId, flatten: true })
      const problems = []
      let film
      tabs.set(sessionId, ({ method, params }) => {
        if (method === 'Page.screencastFrame') {
          film?.push([params.metadata.timestamp, Buffer.from(params.data, 'base64')])
          ask('Page.screencastFrameAck', { sessionId: params.sessionId }).catch(() => {})
        }
        if (method === 'Runtime.exceptionThrown') {
          const { exception, text } = params.exceptionDetails
          problems.push(`error: ${exception?.description ?? text}`)
        }
        if (method === 'Log.entryAdded' && params.entry.level === 'error')
          problems.push(`error: ${params.entry.text} ${params.entry.url ?? ''}`)
        if (method === 'Runtime.consoleAPICalled' && ['warning', 'error'].includes(params.type))
          problems.push(`${params.type}: ${params.args.map((a) => a.value ?? a.description).join(' ')}`)
      })
      const ask = (method, params) => send(method, params, sessionId)
      for (const domain of ['Runtime', 'Log', 'Page']) await ask(`${domain}.enable`)
      await ask('Emulation.setFocusEmulationEnabled', { enabled: true })
      await ask('Emulation.setDeviceMetricsOverride', {
        width: Number(width),
        height: Number(height),
        deviceScaleFactor: Number(scale),
        mobile: false,
      })
      return {
        ask,
        problems,
        async run(expression) {
          const { result, exceptionDetails } = await ask('Runtime.evaluate', {
            expression,
            awaitPromise: true,
            returnByValue: true,
            userGesture: true,
          })
          if (exceptionDetails)
            throw new Error(exceptionDetails.exception?.description ?? exceptionDetails.text)
          return result.value
        },
        async picture(format = 'png') {
          const quality = format === 'png' ? undefined : 84
          const { data } = await ask('Page.captureScreenshot', { format, quality })
          return Buffer.from(data, 'base64')
        },
        /** Everything the tab shows from here on; the function it gives ends it and returns [second, JPEG]… */
        async film() {
          film = []
          await ask('Page.startScreencast', { format: 'jpeg', quality: 92 })
          return async () => {
            await ask('Page.stopScreencast')
            return film
          }
        },
        async close() {
          tabs.delete(sessionId)
          await send('Target.closeTarget', { targetId })
        },
      }
    },
    async close() {
      chrome.kill()
      await new Promise((resolve) => chrome.once('exit', resolve))
      rmSync(profile, { recursive: true, force: true, maxRetries: 5 })
    },
  }
}

/** Text cut without an ellipsis, labels of a control cut at all, things outside the window or their column or under others, and controls without a name. */
export const PROBE = `(() => {
  const bad = []
  const top = [...document.querySelectorAll('dialog[open]')].at(-1) ?? document
  const scroller = (el) => {
    for (let up = el.parentElement; up; up = up.parentElement) {
      const { overflowX, overflowY } = getComputedStyle(up)
      if (/auto|scroll/.test(overflowX + overflowY)) return up
    }
  }
  // What scrolls goes under the foot of its own column.
  const sticky = (el) => {
    for (let up = el; up; up = up.parentElement) if (getComputedStyle(up).position === 'sticky') return true
  }
  const covered = (el) => {
    const box = el.getBoundingClientRect()
    const port = scroller(el)?.getBoundingClientRect()
    return [0.2, 0.5, 0.8].some((part) => {
      const x = box.left + box.width * part
      const middle = box.top + box.height / 2
      if (port && (x < port.left || x >= port.right || middle < port.top || middle >= port.bottom)) return false
      // Fractional scroll edges can round onto the adjacent footer in hit testing.
      // Keep probing the label itself, one pixel inside the visible part.
      const y = port ? Math.max(port.top + 1, Math.min(middle, port.bottom - 1)) : middle
      const hit = document.elementFromPoint(x, y >= box.top && y < box.bottom ? y : middle)
      return hit && !el.contains(hit) && !hit.contains(el) && !(port && sticky(hit))
    })
  }
  for (const el of top.querySelectorAll('button, input, select, textarea, a[href], summary, [role=slider], h1, h2, p, dt, dd, span')) {
    const style = getComputedStyle(el)
    const box = el.getBoundingClientRect()
    if (box.width < 2 || el.disabled || !el.checkVisibility() || style.pointerEvents === 'none' || el.closest('.sr-only, [aria-hidden=true], .maplibregl-marker')) continue
    // A mark without words may be drawn under a control.
    const name = el.getAttribute('aria-label') || el.textContent.trim()
    if ((name || !el.matches('span, p')) && covered(el)) bad.push('covered: ' + (name || el.tagName).slice(0, 50))
  }
  for (const el of document.querySelectorAll('button, p, h1, h2, h3, label, dt, dd, span, legend')) {
    const style = getComputedStyle(el)
    const box = el.getBoundingClientRect()
    if (box.width < 2 || !el.checkVisibility() || style.visibility === 'hidden' || el.closest('.sr-only, [aria-hidden=true], .num')) continue
    if (el.scrollWidth > el.clientWidth + 1 && style.overflowX !== 'visible' && style.textOverflow !== 'ellipsis' && style.display !== 'inline')
      bad.push('cut: ' + el.textContent.trim().slice(0, 50))
    // Data may end in «…»; the name of a choice may not. A sign on a map may leave it.
    if (el.scrollWidth > el.clientWidth + 1 && style.textOverflow === 'ellipsis' && el.closest('fieldset label, nav'))
      bad.push('cut label: ' + el.textContent.trim().slice(0, 50))
    const leaves = box.right > innerWidth + 1 || box.bottom > innerHeight + 1 || box.left < -1 || box.top < -1
    if (leaves && !scroller(el) && !el.closest('.maplibregl-marker'))
      bad.push('outside: ' + el.textContent.trim().slice(0, 50))
  }
  for (const el of document.querySelectorAll('button, input, select, textarea, a[href], summary'))
    if (el.checkVisibility() && !(el.getAttribute('aria-label') || el.getAttribute('aria-labelledby') || el.labels?.length || el.innerText?.trim()))
      bad.push('no name: ' + el.outerHTML.slice(0, 80))
  if (document.documentElement.scrollWidth > innerWidth) bad.push('page scrolls sideways')
  // Words that touch the edge of their button.
  for (const el of top.querySelectorAll('button.inline-flex')) {
    const box = el.getBoundingClientRect()
    for (const node of el.childNodes) {
      const words = document.createRange()
      words.selectNodeContents(node)
      const inner = (node.getBoundingClientRect ? node : words).getBoundingClientRect()
      if (node.textContent.trim() && inner.width > 1 && (inner.left < box.left + 8 || inner.right > box.right - 8))
        bad.push('no air: ' + node.textContent.trim().slice(0, 50))
    }
  }
  // Words past the inner edge of their own column, over its padding.
  for (const el of top.querySelectorAll('button, input, output, p, h1, h2, h3, dt, dd, span')) {
    const words = el.textContent.trim() || el.getAttribute('aria-label')
    const { right, width } = el.getBoundingClientRect()
    if (!words || width < 2 || !el.checkVisibility() || el.closest('.sr-only, [aria-hidden=true], .maplibregl-map')) continue
    for (let up = el; up.parentElement; up = up.parentElement) {
      const own = getComputedStyle(up)
      if (/absolute|fixed/.test(own.position) || parseFloat(own.marginRight) < 0) break
      const column = up.parentElement
      const style = getComputedStyle(column)
      if (style.overflowX === 'hidden' || column.scrollWidth > column.clientWidth + 1) break
      const air = parseFloat(style.paddingRight)
      if (air < 8) continue
      if (right > column.getBoundingClientRect().right - parseFloat(style.borderRightWidth) - air + 1.5)
        bad.push('past its column: ' + words.slice(0, 50))
      break
    }
  }
  const menu = document.querySelector('aside nav')
  if (menu && menu.scrollHeight > menu.clientHeight + 1) bad.push('the menu does not fit')
  return [...new Set(bad)]
})()`

/** Resolves when the screen has its fonts, its pictures and its first drawing. */
export const READY = `(async () => {
  const until = performance.now() + 15000
  while (!document.querySelector('main, dialog') && performance.now() < until) await new Promise((r) => setTimeout(r, 50))
  await document.fonts.ready
  await Promise.all([...document.images].map((image) => image.decode().catch(() => {})))
  await new Promise((r) => setTimeout(r, 900))
  // A busy computer may still be bringing a part of the screen.
  for (let seen = -1, i = 0; i < 20; i++) {
    const now = performance.getEntriesByType('resource').length
    if (now === seen) break
    seen = now
    await new Promise((r) => setTimeout(r, 250))
  }
  // A canvas is 300 pixels wide until its first picture; some screens never get one.
  const blank = () => [...document.querySelectorAll('canvas')].some((c) => c.width === 300)
  for (let i = 0; i < 40 && blank(); i++) await new Promise((r) => setTimeout(r, 50))
  const drawing = () => document.querySelector('.maplibregl-map:not([data-idle])')
  for (let i = 0; i < 100 && drawing(); i++) await new Promise((r) => setTimeout(r, 50))
})()`
