// Walks through the real app as a person would, without its window.
//   COMETA_NO_WINDOW=1 cometa --demo      (a debug build prints its address)
//   CHROME=/path/to/chrome node scripts/drive.mjs ADDRESS OUT_DIR WxH step…
// Steps:
//   wait:MS   until:EXPR   ready (nothing left to load)   eval:EXPR   text   shot:NAME[.webp]   fps:MS
//   click:TEXT   fill:LABEL=TEXT   type:TEXT   key:T[:MS]   key:Shift+E   hold:W   drop:W
//   tap:X,Y   drag:X,Y>X,Y   wheel:X,Y,DELTA   grab:TEXT (keeps it pressed)   free
//   film (starts a film)   hide … show (what the film skips)   cut:NAME.mp4 (ends it; needs ffmpeg)
import { execFileSync } from 'node:child_process'
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { openChrome, READY, sleep } from './chrome.mjs'

const [address, out, size, ...steps] = process.argv.slice(2)
if (!steps.length) {
  console.error('usage: CHROME=… node scripts/drive.mjs ADDRESS OUT_DIR WxH step…')
  process.exit(2)
}
mkdirSync(out, { recursive: true })
const [width, height, scale] = size.split('x')
const chrome = await openChrome(steps.includes('film') ? scale : 1)
const page = await chrome.page(width, height, scale)

const NAMED = {
  Space: [' ', 32],
  Escape: ['Escape', 27],
  Enter: ['Enter', 13],
  Tab: ['Tab', 9],
  Backspace: ['Backspace', 8],
  Home: ['Home', 36],
}
const ARROWS = { ArrowLeft: 37, ArrowUp: 38, ArrowRight: 39, ArrowDown: 40 }
function key(name) {
  if (NAMED[name]) {
    const [value, code] = NAMED[name]
    const text = { Enter: '\r', Space: ' ' }[name]
    return { key: value, code: name, windowsVirtualKeyCode: code, text }
  }
  if (ARROWS[name]) return { key: name, code: name, windowsVirtualKeyCode: ARROWS[name] }
  if (/^F\d+$/.test(name))
    return { key: name, code: name, windowsVirtualKeyCode: 111 + Number(name.slice(1)) }
  const digit = /^\d$/.test(name)
  return {
    key: name.toLowerCase(),
    code: (digit ? 'Digit' : 'Key') + name,
    windowsVirtualKeyCode: name.charCodeAt(0),
    text: name.toLowerCase(),
  }
}
const press = (event, modifiers = 0) =>
  page.ask('Input.dispatchKeyEvent', { type: event.text ? 'keyDown' : 'rawKeyDown', modifiers, ...event })
const release = (event, modifiers = 0) =>
  page.ask('Input.dispatchKeyEvent', { ...event, type: 'keyUp', modifiers, text: undefined })
const mouse = (type, [x, y], buttons = 0) =>
  page.ask('Input.dispatchMouseEvent', { type, x, y, button: 'left', buttons, clickCount: 1 })
const point = (text) => text.split(',').map(Number)

/** Where a control is, or what there was instead. */
const find = (want, selector) => `(() => {
  const want = ${JSON.stringify(want)}
  const all = [...document.querySelectorAll('${selector}')].filter((e) => e.getClientRects().length)
  const name = (e) => (e.getAttribute('aria-label') || e.innerText || e.labels?.[0]?.innerText || '').trim()
  const found = all.find((e) => name(e) === want) ?? all.find((e) => name(e).startsWith(want)) ?? all.find((e) => name(e).includes(want))
  if (!found) return 'there is: ' + all.map(name).filter(Boolean).slice(0, 60).join(' | ')
  found.scrollIntoView({ block: 'nearest' })
  const { x, y, width, height } = found.getBoundingClientRect()
  return [x + width / 2, y + height / 2]
})()`
let end
const gaps = []
let held = [0, 0]
async function grab(want, selector) {
  const at = await page.run(find(want, selector))
  if (typeof at === 'string') throw new Error(`«${want}» is not here; ${at}`)
  held = at
  await mouse('mouseMoved', at)
  await mouse('mousePressed', at, 1)
}
async function click(want, selector) {
  await grab(want, selector)
  await mouse('mouseReleased', held)
}

const DO = {
  wait: (ms) => sleep(Number(ms)),
  async until(test) {
    const met = await page.run(`(async () => {
      const end = performance.now() + 15000
      while (performance.now() < end) {
        if (${test}) return true
        await new Promise((r) => setTimeout(r, 50))
      }
    })()`)
    if (!met) throw new Error(`never: ${test}`)
  },
  eval: async (code) => console.log(code.slice(0, 60), '=>', JSON.stringify(await page.run(code))),
  text: async () =>
    console.log(await page.run(`document.body.innerText.replace(/\\n+/g, ' / ').slice(0, 3000)`)),
  ready: () => page.run(READY),
  async shot(name) {
    const webp = name.endsWith('.webp')
    const path = join(out, webp ? name : `${name}.png`)
    writeFileSync(path, await page.picture(webp ? 'webp' : 'png'))
    console.log('shot', path)
  },
  async film() {
    end = await page.film()
  },
  hide: () => gaps.push([Date.now() / 1000]),
  show: () => gaps.at(-1).push(Date.now() / 1000),
  async cut(name) {
    // What was hidden lasts nothing: only its last picture stays, until the next one.
    const hidden = (at) => gaps.reduce((sum, [from, to]) => sum + Math.max(0, Math.min(at, to) - from), 0)
    const film = (await end()).map(([at, picture]) => [at - hidden(at), picture])
    const dir = mkdtempSync(join(tmpdir(), 'cometa-film-'))
    const list = film.flatMap(([at, picture], i) => {
      const lasts = (film[i + 1]?.[0] ?? at + 0.04) - at
      if (lasts <= 0) return []
      writeFileSync(join(dir, `${i}.jpg`), picture)
      return `file '${i}.jpg'\nduration ${lasts}`
    })
    writeFileSync(join(dir, 'list.txt'), list.join('\n'))
    const h264 = '-c:v libx264 -preset slow -crf 32 -pix_fmt yuv420p -movflags +faststart'.split(' ')
    execFileSync('ffmpeg', [
      ...['-v', 'error', '-y', '-f', 'concat', '-i', join(dir, 'list.txt'), '-vf', 'fps=30', ...h264],
      join(out, name),
    ])
    rmSync(dir, { recursive: true })
    const seconds = film.at(-1)[0] - film[0][0]
    console.log(
      'film',
      join(out, name),
      `${seconds.toFixed(1)} s, ${(film.length / seconds).toFixed(1)} per second`,
    )
  },
  async fps(ms) {
    const from = [await page.run('window.__draws'), Date.now()]
    await sleep(Number(ms))
    const to = [await page.run('window.__draws'), Date.now()]
    console.log('drawings per second', (((to[0] - from[0]) * 1000) / (to[1] - from[1])).toFixed(1))
  },
  click: (want) => click(want, 'button, summary, label, a, select, [role=button], [role=tab], [role=option]'),
  async fill(text) {
    const cut = text.indexOf('=')
    await click(text.slice(0, cut), 'input, textarea')
    await DO.type(text.slice(cut + 1))
  },
  /** In the place of what the field with the focus says. */
  async type(text) {
    await page.run('document.activeElement.select?.()')
    await page.ask('Input.insertText', { text })
  },
  async key(text) {
    const [name, ms] = text.split(':')
    const shift = name.startsWith('Shift+')
    const event = key(shift ? name.slice(6) : name)
    if (shift && event.text) event.key = event.text = event.text.toUpperCase()
    await press(event, shift ? 8 : 0)
    await sleep(Number(ms ?? 60))
    await release(event, shift ? 8 : 0)
  },
  grab: (want) => grab(want, 'button'),
  free: () => mouse('mouseReleased', held),
  hold: (name) => press(key(name)),
  drop: (name) => release(key(name)),
  async tap(text) {
    await mouse('mouseMoved', point(text))
    await mouse('mousePressed', point(text), 1)
    await mouse('mouseReleased', point(text))
  },
  async drag(text) {
    const [from, to] = text.split('>').map(point)
    await mouse('mouseMoved', from)
    await mouse('mousePressed', from, 1)
    for (let i = 1; i <= 12; i++) {
      await mouse(
        'mouseMoved',
        [0, 1].map((n) => from[n] + ((to[n] - from[n]) * i) / 12),
        1,
      )
      await sleep(16)
    }
    await mouse('mouseReleased', to)
  },
  async wheel(text) {
    const [x, y, deltaY] = point(text)
    await page.ask('Input.dispatchMouseEvent', { type: 'mouseWheel', x, y, deltaX: 0, deltaY })
  },
}

let failed = false
try {
  await page.ask('Page.addScriptToEvaluateOnNewDocument', {
    source: `window.__draws = 0
      for (const name of ['drawArrays', 'drawElements']) {
        const draw = WebGL2RenderingContext.prototype[name]
        WebGL2RenderingContext.prototype[name] = function (...args) { window.__draws++; return draw.apply(this, args) }
      }`,
  })
  await page.ask('Page.navigate', { url: address })
  await DO.until(`document.querySelector('main, dialog')`)
  for (const step of steps) {
    const cut = step.indexOf(':')
    const [name, value] = cut < 0 ? [step, ''] : [step.slice(0, cut), step.slice(cut + 1)]
    if (!DO[name]) throw new Error(`unknown step ${step}`)
    try {
      await DO[name](value)
      await sleep(80)
    } catch (error) {
      failed = true
      console.log(`FAILED ${step}: ${error.message}`)
    }
  }
  const problems = [...new Set(page.problems)]
  if (problems.length) {
    failed = true
    console.log(problems.slice(0, 20).join('\n'))
  }
} finally {
  await chrome.close()
}
process.exit(failed ? 1 : 0)
