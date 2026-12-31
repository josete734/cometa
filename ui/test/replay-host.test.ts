import { afterEach, describe, expect, it, vi } from 'vitest'
import type { Pose } from '../src/world/types'

/**
 * A replay shares the canvas and the scene of the live simulator. What may never happen is that
 * the core hears of it, or takes its picture for the one of the flight.
 */
const at = vi.hoisted(() => ({
  scene: null as null | Record<string, unknown>,
  now: 0,
  broken: false,
  hear: (_pose: Pose | null) => {},
  /** Everything that happens to a picture, in order. */
  log: [] as string[],
  reports: [] as Record<string, unknown>[],
  pictures: [] as string[],
  last: '',
  pending: '',
}))
vi.mock('../src/bridge/client', () => ({
  slice: () => ({
    peek: () => at.scene,
    subscribe(hear: typeof at.hear) {
      at.hear = hear
    },
  }),
  postBinary(message: Uint8Array) {
    if (message[0] === 2) return void at.pictures.push(new TextDecoder().decode(message.subarray(1)))
    at.reports.push({ now: at.now, ...JSON.parse(new TextDecoder().decode(message.subarray(1))) })
  },
}))
vi.mock('../src/world/scene', () => ({ load: async () => ({ photos: [] }) }))
/** A picture on its way to the core is whatever was drawn last, as on the card. */
vi.mock('../src/world/renderer', () => ({
  READBACK: [960, 540],
  createRenderer: () => ({
    draw(view: Pose, width: number) {
      at.last = view.epoch === -1 ? 'replay' : 'live'
      if (at.broken && at.last === 'replay') throw new Error('broken')
      at.log.push(`${at.last} ${width}`)
    },
    discard() {
      at.pending = ''
    },
    capture() {
      if (at.pending) return false
      at.pending = at.last
      return true
    },
    collect() {
      if (!at.pending) return null
      const picture = new Uint8Array([2, ...new TextEncoder().encode(at.pending)])
      at.pending = ''
      return picture
    },
  }),
}))

/** What the canvas needs of a page: who is inside whom, and what cannot be seen. */
class Box {
  style = {}
  dataset = {}
  width = 0
  height = 0
  parent: Box | null = null
  names = new Set<string>()
  on: Record<string, (event: { preventDefault: () => void }) => void> = {}
  classList = {
    add: (name: string) => this.names.add(name),
    remove: (name: string) => this.names.delete(name),
    toggle: (name: string, on: boolean) => (on ? this.names.add(name) : this.names.delete(name)),
  }
  constructor(
    public clientWidth = 0,
    public clientHeight = (clientWidth * 9) / 16,
  ) {}
  get isConnected() {
    return !!this.parent
  }
  set className(names: string) {
    this.names = new Set(names.split(' '))
  }
  get className() {
    return [...this.names].join(' ')
  }
  setAttribute() {}
  addEventListener(name: string, handler: (typeof this.on)[string]) {
    this.on[name] = handler
  }
  append(child: Box) {
    child.parent = this
  }
  remove() {
    this.parent = null
  }
  getContext(kind: string) {
    return kind === '2d'
      ? { drawImage: () => at.log.push('copy') }
      : { isContextLost: () => false, getExtension: () => null }
  }
}

const POSE = {
  at: [0, 0, 4],
  f: [0, 1, 0],
  r: [1, 0, 0],
  u: [0, 0, 1],
  tan: 1.2,
  drone: [0, 0, 4],
  walker: null,
} satisfies Pose

/** A page 60 times a second, with the simulator at `corner` pixels wide unless told that nobody shows it. */
async function page({ corner = 320 as number | null, rest = 0 } = {}) {
  let turn: FrameRequestCallback | null = null
  let visibility = () => {}
  const made: Box[] = []
  const document = {
    hidden: false,
    createElement() {
      const box = new Box()
      made.push(box)
      return box
    },
    addEventListener(_: string, handler: () => void) {
      visibility = handler
    },
  }
  vi.stubGlobal('devicePixelRatio', 1)
  vi.stubGlobal('document', document)
  vi.stubGlobal('requestAnimationFrame', (next: FrameRequestCallback) => {
    turn = next
    return 1
  })
  vi.stubGlobal('cancelAnimationFrame', () => {
    turn = null
  })
  vi.spyOn(console, 'warn').mockImplementation(() => {})
  vi.resetModules()
  at.scene = { version: '1', quality: 1, readback: false, fast: false, rest }
  at.now = 1000
  at.broken = false
  at.pending = at.last = ''
  at.log = []
  at.reports = []
  at.pictures = []
  const { show, showReplay } = await import('../src/world/host')
  const canvas = made[0] as Box
  let flown = 0
  let seq = 0
  /** Some turns of the screen. The simulator stands still unless it `flies`. */
  const run = async (turns: number, flies = false, patch: Partial<Pose> = {}) => {
    at.log = []
    for (let i = 0; i < turns; i++) {
      at.now += 1000 / 60
      if (flies) flown += 1 / 60
      at.hear({ ...POSE, epoch: 1, seq: ++seq, time: flown, ...patch })
      const next = turn
      turn = null
      next?.(at.now)
      // The world loads between two turns.
      await Promise.resolve()
    }
    return at.log
  }
  const review = () => {
    const box = new Box(1280)
    const film = { box, time: 0, onEnd: vi.fn() }
    const view = vi.fn(() => ({ ...POSE, epoch: -1, time: film.time }))
    const close = showReplay({ box, view, onEnd: film.onEnd } as unknown as Parameters<typeof showReplay>[0])
    return Object.assign(film, { view, close })
  }
  const cockpit = new Box(corner ?? 0)
  const world = (box: Box) => show(box as unknown as HTMLElement)
  const leave = corner == null ? () => {} : world(cockpit)
  await run(3)
  return {
    canvas,
    cockpit,
    leave,
    run,
    review,
    world,
    going: () => !!turn,
    seen: (box: Box) => canvas.parent === box && !canvas.names.has('invisible'),
    /** Those of every host but the canvas. */
    copies: () => made.slice(1).filter((box) => box.parent && !box.names.has('invisible')),
    hide(on: boolean) {
      document.hidden = on
      visibility()
    },
  }
}

describe('a replay on the canvas of the simulator', () => {
  afterEach(() => {
    vi.unstubAllGlobals()
    vi.restoreAllMocks()
  })

  it('tells the core exactly the same as if there was none', async () => {
    const session = async (watched: boolean) => {
      const { run, review } = await page()
      await run(60, true)
      await run(30)
      const film = watched ? review() : null
      for (let i = 0; i < 90; i++) {
        if (film) film.time += 1 / 60
        await run(1)
      }
      // The flight behind goes on and gets a command and a restart while it is on.
      await run(30, true, { gesture: 7 })
      await run(30, true, { epoch: 2, gesture: null })
      film?.close()
      await run(60, true, { epoch: 2 })
      if (film) expect(film.view.mock.calls.length).toBeGreaterThan(100)
      return at.reports
    }
    const alone = await session(false)
    const watched = await session(true)
    expect(alone.length).toBeGreaterThan(15)
    const beat = ({ now, state, why, w, h, epoch, seq, gesture }: Record<string, unknown>) => [
      Math.round(now as number),
      ...[state, why, w, h, epoch, seq, gesture],
    ]
    expect(watched.map(beat)).toEqual(alone.map(beat))
    // Taking the canvas and giving it back costs one live picture each. It tells no others.
    const drawn = (all: typeof alone) => all.reduce((sum, { drawn = 0 }) => sum + (drawn as number), 0)
    expect(drawn(watched) - drawn(alone)).toBeLessThanOrEqual(2)
    expect(drawn(watched)).toBeGreaterThanOrEqual(drawn(alone))
  })

  it('leaves the live picture in its corner, copied before the replay is drawn over it', async () => {
    const { canvas, cockpit, run, review, seen, copies } = await page()
    expect(seen(cockpit)).toBe(true)
    const film = review()
    // Nobody sees the picture of the other while the canvas moves.
    expect(canvas.names.has('invisible')).toBe(true)
    expect(await run(1)).toEqual(['live 320', 'copy', 'replay 1280'])
    expect(seen(film.box)).toBe(true)
    expect(copies()).toMatchObject([{ parent: cockpit, width: 320, height: 180 }])
    expect(await run(2, true)).toEqual(['live 320', 'copy', 'replay 1280', 'live 320', 'copy', 'replay 1280'])

    film.close()
    expect(canvas.names.has('invisible')).toBe(true)
    expect(await run(1)).toEqual(['live 320'])
    expect(seen(cockpit)).toBe(true)
    expect(copies()).toEqual([])
    expect(film.onEnd).not.toHaveBeenCalled()
  })

  it('draws nothing twice in a pause and rests as the simulator does', async () => {
    const { run, review } = await page({ rest: 33 })
    await run(120, true)
    const film = review()
    await run(1)
    expect(await run(60)).toEqual([])
    let drawn = 0
    for (let i = 0; i < 60; i++) {
      film.time += 1 / 60
      drawn += (await run(1)).length
    }
    expect(drawn).toBe(30)
  })

  it('ends before anything is detected or streamed, and the core gets the live picture', async () => {
    const { cockpit, run, review, seen } = await page()
    const film = review()
    film.time = 5
    await run(5)
    at.scene = { ...at.scene, readback: true }
    expect((await run(1))[0]).toMatch(/^live/)
    expect(film.onEnd).toHaveBeenCalledOnce()
    await run(60)
    expect(at.pictures.length).toBeGreaterThan(25)
    expect(new Set(at.pictures)).toEqual(new Set(['live']))
    expect(seen(cockpit)).toBe(true)

    // Asked for with the vision already on, it draws nothing at all.
    const late = review()
    await run(30)
    expect(late.onEnd).toHaveBeenCalledOnce()
    expect(late.view).not.toHaveBeenCalled()
    expect(new Set(at.pictures)).toEqual(new Set(['live']))
  })

  it('stops alone when it cannot be drawn: the simulator goes on', async () => {
    for (const fault of ['draw', 'view'] as const) {
      const { cockpit, run, review, seen } = await page()
      const film = review()
      await run(3)
      if (fault === 'draw') at.broken = true
      else film.view.mockImplementation(() => assertNever())
      film.time = 1
      await run(1)
      expect(film.onEnd).toHaveBeenCalledOnce()
      await run(30, true)
      expect(film.onEnd).toHaveBeenCalledOnce()
      expect(seen(cockpit)).toBe(true)
      expect(at.reports.at(-1)).toMatchObject({ state: 'on', w: 320 })
      expect(at.reports.map(({ state }) => state)).not.toContain('off')
    }
  })

  it('goes with the scene or with the graphics card', async () => {
    const gone = await page()
    const film = gone.review()
    await gone.run(3)
    at.scene = null
    await gone.run(2)
    expect(film.onEnd).toHaveBeenCalledOnce()

    const lost = await page()
    const other = lost.review()
    await lost.run(3)
    lost.canvas.on.webglcontextlost?.({ preventDefault() {} })
    expect(at.reports.at(-1)).toMatchObject({ state: 'off', why: 'context lost' })
    await lost.run(2)
    expect(other.onEnd).toHaveBeenCalledOnce()
  })

  it('is never heard when nobody shows the simulator', async () => {
    const { run, review, hide, going, seen, canvas } = await page({ corner: null })
    const film = review()
    await run(5)
    expect(seen(film.box)).toBe(true)
    hide(true)
    expect(going()).toBe(false)
    hide(false)
    // What the window lost while hidden is drawn again, also in a pause.
    expect(await run(3)).toEqual(['replay 1280'])
    at.broken = true
    film.time = 1
    await run(2)
    expect(film.onEnd).toHaveBeenCalledOnce()
    expect([going(), canvas.parent]).toEqual([false, null])
    expect(at.reports).toEqual([])
  })

  it('hands the canvas to the cockpit whoever goes first', async () => {
    for (const first of ['replay', 'cockpit'] as const) {
      const { run, review, world, leave, seen } = await page()
      const film = review()
      await run(3)
      const whole = new Box(1920)
      if (first === 'replay') {
        film.close()
        leave()
        world(whole)
      } else {
        world(whole)
        leave()
        film.close()
      }
      expect(await run(2)).toEqual(['live 1920'])
      expect(seen(whole)).toBe(true)
      // It says so with its next beat, a quarter of a second later at most.
      await run(16)
      expect(at.reports.at(-1)).toMatchObject({ state: 'on', w: 1920 })
    }
  })
})

function assertNever(): never {
  throw new Error('no such take')
}
