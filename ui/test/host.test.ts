import { afterEach, describe, expect, it, vi } from 'vitest'
import type { Pose } from '../src/world/types'

/** A screen without a browser: its clock only moves when a test says so. */
const at = vi.hoisted(() => ({
  scene: { version: '1', quality: 1, readback: false, fast: false, rest: 0 },
  pose: null as Pose | null,
  size: '',
  now: 0,
  copying: -1,
  draws: [] as number[],
  pictures: [] as number[],
  views: [] as Pose[],
  reports: [] as Record<string, unknown>[],
  hear: (_pose: Pose | null) => {},
}))
vi.mock('../src/bridge/client', () => ({
  slice: () => ({
    peek: () => at.scene,
    subscribe(hear: typeof at.hear) {
      at.hear = hear
    },
  }),
  postBinary: (message: Uint8Array) => {
    if (message[0] === 2) return void at.pictures.push(at.now)
    const report = JSON.parse(new TextDecoder().decode(message.subarray(1)))
    at.reports.push(report)
    const { state, w, h } = report
    if (state === 'on') at.size = `${w}x${h}`
  },
}))
vi.mock('../src/world/scene', () => ({ load: async () => ({ photos: [] }) }))
/** The card copies one picture at a time, and has it ready on the next turn. */
vi.mock('../src/world/renderer', () => ({
  READBACK: [960, 540],
  createRenderer: () => ({
    draw: (view: Pose) => {
      at.views.push(view)
      at.draws.push(at.now)
    },
    discard() {
      at.copying = -1
    },
    capture() {
      if (at.copying >= 0) return false
      at.copying = at.now
      return true
    },
    collect() {
      if (at.copying < 0 || at.copying === at.now) return null
      at.copying = -1
      return new Uint8Array([2])
    },
  }),
}))

const element = () =>
  ({
    style: {},
    dataset: {},
    classList: { toggle() {} },
    clientWidth: 1920,
    clientHeight: 1080,
    setAttribute() {},
    addEventListener() {},
    append() {},
    remove() {},
    getContext: () => ({ isContextLost: () => false }),
  }) as unknown as HTMLElement

/** Milliseconds that the card takes for a picture, at a moment. */
const idle = (_now: number) => 0

/** Drive individual frames, including a delayed one after a window was hidden. */
async function screen({ readback = false, rest = 0 } = {}) {
  let turn: FrameRequestCallback = () => {}
  let visibility = () => {}
  let scheduled = false
  const page = {
    hidden: false,
    createElement: element,
    addEventListener(name: string, handler: () => void) {
      if (name === 'visibilitychange') visibility = handler
    },
  }
  vi.stubGlobal('devicePixelRatio', 1)
  vi.stubGlobal('document', page)
  vi.stubGlobal('requestAnimationFrame', (next: FrameRequestCallback) => {
    scheduled = true
    turn = next
    return 1
  })
  vi.stubGlobal('cancelAnimationFrame', () => {
    scheduled = false
  })
  vi.resetModules()
  at.scene = { ...at.scene, readback, rest }
  at.copying = -1
  at.views = []
  at.draws = []
  at.reports = []
  at.pictures = []
  const { show } = await import('../src/world/host')
  show(element())
  const draw = (now: number, patch: Partial<Pose> = {}) => {
    at.now = now
    at.pose = {
      at: [0, 0, 1],
      f: [0, 1, 0],
      r: [1, 0, 0],
      u: [0, 0, 1],
      tan: 1,
      drone: [0, 0, 1],
      walker: null,
      epoch: 1,
      seq: 1,
      ...patch,
    }
    at.hear(at.pose)
    turn(now)
  }
  draw(1000)
  await Promise.resolve()
  return {
    draw,
    hidden(value: boolean) {
      page.hidden = value
      visibility()
      return scheduled
    },
  }
}

/**
 * Flies for 20 s on a screen of `hz`, whose clock trembles half a millisecond, with a card as
 * busy as `card` says. As a browser does, it gives no turn with two pictures still to paint.
 */
async function fly(hz: number, rest: number, { card = idle, readback = false } = {}) {
  let turn: FrameRequestCallback = () => {}
  vi.stubGlobal('devicePixelRatio', 1)
  vi.stubGlobal('document', { createElement: element, addEventListener() {} })
  vi.stubGlobal('requestAnimationFrame', (next: FrameRequestCallback) => {
    turn = next
    return 1
  })
  vi.resetModules()
  at.scene = { ...at.scene, rest, readback }
  at.draws = []
  at.pictures = []
  at.views = []
  at.reports = []
  at.copying = -1
  const { show } = await import('../src/world/host')
  show(element())
  const painting: number[] = []
  for (let i = 1; i <= hz * 20; i++) {
    const now = 1000 + (i * 1000) / hz
    while ((painting[0] ?? Infinity) <= now) painting.shift()
    if (painting.length > 1) continue
    const drawn = at.draws.length
    at.now = now + ((i * 7) % 11) / 10 - 0.5
    at.pose = {
      at: [i, 0, 9],
      f: [0, 1, 0],
      r: [1, 0, 0],
      u: [0, 0, 1],
      tan: 1,
      drone: [i, 0, 9],
      walker: null,
    }
    at.hear(at.pose)
    turn(at.now)
    if (at.draws.length > drawn) painting.push(Math.max(now, painting.at(-1) ?? 0) + card(now))
    // The world loads between two turns.
    await Promise.resolve()
  }
  return { size: at.size, pictures: at.pictures, draws: at.draws }
}

/** A Legion Go says 144 Hz, and its window gets 133. */
const SCREENS = [60, 75, 90, 120, 133, 144, 165, 240]
/** Maximum, Balanced and Saver, as `Performance::picture_ms` has them. */
const RESTS = [0, 14, 19.5]

/** The shortest and longest wait between two moments. */
function spread(moments: number[]) {
  const gaps = moments.slice(1).map((t, i) => t - (moments[i] as number))
  return Math.max(...gaps) - Math.min(...gaps)
}

describe('the canvas of the simulator', () => {
  afterEach(() => vi.unstubAllGlobals())

  it('switches the view while paused and always records the onboard lens, even with a late pose', async () => {
    const { draw } = await screen()
    const observer: NonNullable<Pose['observer']> = {
      eye: [0, -2.7, 1.65],
      angles: [0, 0, 0],
      whoop: true,
      floor: 0,
      shafts: [330, 330, 330, 330],
    }
    draw(1016)
    draw(1032, { observer })
    expect(at.views.at(-1)?.observer).toBe(observer)
    draw(1048, { observer: { ...observer, shafts: [330, 330, 330, 330] } })
    expect(at.views).toHaveLength(2)
    at.scene.readback = true
    draw(1064, { observer })
    expect(at.views.at(-1)?.observer).toBeNull()
    expect(at.copying).toBe(1064)
    expect(observer.eye).toEqual([0, -2.7, 1.65])
    draw(1080)
    expect(at.pictures).toEqual([1080])
    expect(at.views).toHaveLength(3)
  })

  it('presents the latest pose immediately and acknowledges the first image once per gesture and epoch', async () => {
    const { draw } = await screen({ rest: 19.5 })
    draw(1016)
    draw(1020, { at: [0.2, 0, 1], seq: 5, gesture: 3 })
    expect(at.views.at(-1)?.at[0]).toBe(0.2)
    expect(at.reports.at(-1)).toEqual({ state: 'painted', epoch: 1, seq: 5, gesture: 3 })
    draw(1040, { at: [0.4, 0, 1], seq: 6, gesture: 3 })
    draw(1060, { at: [0.7, 0, 1], seq: 8, gesture: 8 })
    draw(1065, { at: [0, 0, 1], seq: 8, gesture: 8, epoch: 2, workshop: true })
    expect(at.reports.filter((r) => r.state === 'painted')).toEqual([
      { state: 'painted', epoch: 1, seq: 5, gesture: 3 },
      { state: 'painted', epoch: 1, seq: 8, gesture: 8 },
      { state: 'painted', epoch: 2, seq: 8, gesture: 8 },
    ])
    expect(at.views.at(-1)?.at[0]).toBe(0)
  })

  it('counts changed pictures, keeps long stalls and records the last image during a pause', async () => {
    const { draw } = await screen({ readback: true })
    draw(1016)
    draw(1032, { seq: 2 })
    draw(1050, { seq: 3, time: 0.1 })
    draw(1350, { seq: 4, time: 0.4 })
    expect(at.reports.at(-1)).toMatchObject({ state: 'on', drawn: 2, ms: [34, 300] })
    expect(at.reports.at(-1)?.fps).toBeCloseTo(2000 / 334)
    for (let i = 1; i <= 20; i++) draw(1350 + 17 * i, { seq: 4 + i, time: 0.4 })
    expect(at.views).toHaveLength(3)
    expect(at.pictures.length).toBeGreaterThan(9)
    expect(at.reports.at(-1)).toMatchObject({ state: 'on', drawn: 0, fps: 0, ms: [] })
  })

  it('drops pending pixels on restart, cancels hidden work and resumes without catch-up', async () => {
    const { draw, hidden } = await screen({ readback: true })
    draw(1016)
    expect(at.copying).toBe(1016)
    draw(1032, { epoch: 2, workshop: true })
    expect(at.pictures).toEqual([])
    expect(at.copying).toBe(1032)
    expect(hidden(true)).toBe(false)
    expect(at.copying).toBe(-1)
    expect(at.reports.at(-1)).toEqual({ state: 'off', why: 'hidden' })
    draw(1500)
    expect(at.views).toHaveLength(2)
    expect(hidden(false)).toBe(true)
    expect(at.reports.at(-1)).toEqual({ state: 'loading' })
    draw(8000, { epoch: 2, workshop: true })
    draw(8016, { epoch: 2, workshop: true })
    expect(at.views).toHaveLength(3)
    expect(at.pictures).toEqual([8016])
    expect(at.copying).toBe(-1)
    expect(at.reports.at(-1)).toMatchObject({ state: 'on', ms: [], drawn: 1 })
  })

  it('draws one of every so many turns, always as many', async () => {
    const turns = async (hz: number, card = idle) => {
      const all: number[] = []
      for (const rest of RESTS) {
        const { draws } = await fly(hz, rest, { card })
        // It takes a moment to know the screen.
        const steady = draws.filter((t) => t > 5000)
        if (card === idle) expect(spread(steady), `${hz} Hz, ${rest} ms`).toBeLessThan(3)
        all.push(Math.round((hz * 16) / steady.length))
      }
      return all
    }
    expect(await turns(60)).toEqual([1, 1, 1])
    expect(await turns(75)).toEqual([1, 1, 1])
    expect(await turns(90)).toEqual([1, 1, 2])
    expect(await turns(120)).toEqual([1, 2, 2])
    expect(await turns(133)).toEqual([1, 2, 3])
    expect(await turns(144)).toEqual([1, 2, 3])
    expect(await turns(165)).toEqual([1, 2, 3])
    expect(await turns(240)).toEqual([1, 3, 5])
    // A card that cannot follow the screen gets its rest too, also after a hard moment.
    expect(await turns(133, (now) => (now < 4000 ? 30 : 11))).toEqual([1, 2, 3])
  })

  it('keeps its resolution when it rests to save power', async () => {
    for (const hz of SCREENS)
      for (const rest of RESTS)
        expect([hz, rest, (await fly(hz, rest)).size]).toEqual([hz, rest, '1920x1080'])
  })

  it('lowers it when the computer is slow, whatever it rests', async () => {
    for (const rest of RESTS) {
      expect([rest, (await fly(60, rest, { card: () => 30 })).size]).toEqual([rest, '960x540'])
      expect([rest, (await fly(144, rest, { card: () => 24 })).size]).toEqual([rest, '960x540'])
    }
  })

  it('gives the core 30 pictures a second on any screen', async () => {
    for (const hz of SCREENS)
      for (const rest of RESTS) {
        const { pictures } = await fly(hz, rest, { readback: true })
        expect([hz, rest, Math.round(pictures.length / 20)]).toEqual([hz, rest, 30])
      }
    const { pictures } = await fly(60, 0, { readback: true })
    expect(spread(pictures), 'evenly on the usual one').toBeLessThan(5)
  })
})
