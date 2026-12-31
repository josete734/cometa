import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { forgetPractice, type InstrumentFrame, lastPractice } from '../src/bench/practice-log'
import type { CameraPose, Coverage } from '../src/maps/flyby-camera'
import type { UrbanAxes, UrbanReader } from '../src/maps/urban-input'
import { hoverCorrection, UrbanRun } from '../src/maps/urban-run'

// Keep the clock and transport under test independent of the renderer. The
// scene can defer a verdict while the same observation waits for terrain.
const inspect = vi.hoisted(() => vi.fn())
vi.mock('../src/maps/urban-scene', () => ({ urbanStep: inspect }))

type Context = ConstructorParameters<typeof UrbanRun>[4]
type Reply = NonNullable<Awaited<ReturnType<Context['send']>>>
const start: CameraPose = { at: [0, 0], height: 18, bearing: 725 }
const coverage: Coverage = { revision: 17, aerial: [], streets: [], relief: [], buildings: [] }
const sticks: UrbanAxes = [0.1, 0.21, -0.3, 0.4]
const frames = new Map<number, FrameRequestCallback>()
const sessions: UrbanRun[] = []

function reply(seq: number, t: number, patch: Partial<InstrumentFrame> = {}): Reply {
  return {
    run: 42,
    seq,
    frame: {
      t,
      east: seq * 3,
      north: seq * 4,
      up: 18,
      yaw: 5,
      pitch: 0,
      roll: seq,
      gx: 2,
      gy: 3,
      gz: 4,
      gas: 0.3,
      rc: [sticks[0], 0.3, sticks[2], sticks[3]],
      throttle: seq ? sticks[1] : 0.2,
      voltage: 4,
      steady: 4.1,
      soc: 90,
      speed: seq === 2 ? 10 : 2,
      climb: 0,
      ended: false,
      ...patch,
    },
  }
}

function session(drawn?: () => boolean, volumes: Context['volumes'] = () => null) {
  let t = 0
  const ready = vi.fn(() => true)
  const controls = vi.fn<UrbanReader>(() => sticks)
  const render = vi.fn<Context['render']>()
  const send = vi.fn<Context['send']>(async ({ op, seq, dt }) => {
    if (op === 'start') return reply(0, 0)
    if (op === 'close') return null
    if (op !== 'advance') throw new Error('Unexpected request')
    t += Number(dt)
    return reply(Number(seq), t)
  })
  const run = new UrbanRun(start, false, true, coverage, {
    drawn,
    ready,
    controls,
    render,
    send,
    volumes,
  })
  sessions.push(run)
  const sent = () => send.mock.calls.map(([args]) => args)
  const defer = () => {
    let resolve: (value: Reply) => void
    send.mockReturnValueOnce(
      new Promise<Reply>((done) => {
        resolve = done
      }),
    )
    return async (value: Reply) => {
      t = value.frame.t
      resolve(value)
      await Promise.resolve()
    }
  }
  return { run, render, send, ready, controls, sent, defer }
}

beforeEach(() => {
  vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] })
  vi.stubGlobal('window', globalThis)
  let next = 0
  vi.stubGlobal('requestAnimationFrame', (cb: FrameRequestCallback) => {
    frames.set(++next, cb)
    return next
  })
  vi.stubGlobal('cancelAnimationFrame', (id: number) => frames.delete(id))
  inspect.mockReset().mockImplementation((_origin, _prev, frame: InstrumentFrame) => ({
    eye: { ...start, at: [frame.east, frame.north] },
    partial: frame.t > 0,
  }))
})

afterEach(() => {
  try {
    for (const run of sessions.splice(0)) run.dispose()
    expect(frames.size).toBe(0)
    expect(vi.getTimerCount()).toBe(0)
  } finally {
    frames.clear()
    forgetPractice()
    vi.useRealTimers()
    vi.unstubAllGlobals()
  }
})

async function tick(ms: number) {
  vi.advanceTimersByTime(ms)
  expect(frames.size).toBe(1)
  const [next] = frames.values()
  frames.clear()
  next?.(performance.now())
  await Promise.resolve()
}

function hovering(seq: number, t: number, patch: Partial<InstrumentFrame> = {}) {
  return reply(seq, t, { east: 0, north: 0, speed: 0, ...patch })
}

async function startHover() {
  const ctx = session()
  ctx.send.mockResolvedValueOnce(hovering(0, 0))
  await ctx.run.prepare()
  ctx.run.resume()
  return ctx
}

describe('simulated hover streaks', () => {
  it('explains the limiting axis and suggests braking before correcting position', () => {
    const hint = (patch: Partial<InstrumentFrame>) =>
      hoverCorrection(hovering(1, 0.1, patch).frame, start.height)
    expect(hint({ east: 1, up: 18.5, speed: 1, climb: -0.5 })).toBeNull()
    expect(hint({ up: 17, climb: -0.501 })).toBe('descending')
    expect(hint({ up: 19, climb: 0.501 })).toBe('ascending')
    expect(hint({ east: 1.5, speed: 1.001 })).toBe('speed')
    expect(hint({ east: 0.6, north: 0.81 })).toBe('radius')
    expect(hint({ up: 18.501 })).toBe('high')
    expect(hint({ up: 17.499 })).toBe('low')
  })

  it.each([-1, 1])(
    'includes all four limits with vertical direction %i, independent of terrain',
    async (sign) => {
      const { run, send } = await startHover()
      // The camera is now over a different ground elevation.
      inspect.mockReturnValue({ eye: { ...start, height: 24 }, partial: false })
      for (let i = 1; i <= 10; i++) {
        send.mockResolvedValueOnce(
          hovering(i, i / 10, {
            east: (i * 3) / 50,
            north: (i * 4) / 50,
            up: start.height + (sign * i) / 20,
            speed: 1,
            climb: sign * 0.5,
          }),
        )
        await tick(350)
      }
      expect(run.view.eye.height).toBe(24)
      expect(run.view.hover).toEqual({ current: 1, best: 1 })
    },
  )

  it.each([
    { east: 0.601, north: 0.8 },
    { up: 18.501 },
    { up: 17.499 },
    { speed: 1.001 },
    { climb: -0.501 },
    { climb: 0.501 },
  ])('breaks the streak outside %o and requires two qualifying samples on return', async (outside) => {
    const { run, send } = await startHover()
    const step = async (seq: number, patch: Partial<InstrumentFrame> = {}) => {
      send.mockResolvedValueOnce(hovering(seq, seq / 10, patch))
      await tick(100)
    }
    await step(1)
    const first = run.view.hover
    await step(2, outside)
    await step(3, outside)
    await step(4)
    expect(first).toEqual({ current: 0.1, best: 0.1 })
    expect(run.view.hover).toEqual({ current: 0, best: 0.1 })
    await step(5)
    await step(6)
    expect(run.view.hover.current).toBeCloseTo(0.2)
    expect(run.view.hover.best).toBeCloseTo(0.2)
  })

  it.each([{ east: 0.08, north: 0.08 }, { up: 18.051 }, { up: 17.949 }])(
    'does not count a jump between two otherwise eligible endpoints %o',
    async (jump) => {
      const { run, send } = await startHover()
      send.mockResolvedValueOnce(hovering(1, 0.1)).mockResolvedValueOnce(hovering(2, 0.2, jump))
      await tick(100)
      await tick(100)
      expect(run.view.stage).toBe('active')
      expect(run.view.hover).toEqual({ current: 0, best: 0.1 })
    },
  )

  it('counts a paused reply and a delayed terrain check once, and starts a fresh attempt at zero', async () => {
    const { run, send, defer } = await startHover()
    send.mockResolvedValueOnce(hovering(1, 0.04))
    await tick(40)
    const deliver = defer()
    await tick(60)
    run.pause()
    await deliver(hovering(2, 0.1))
    vi.advanceTimersByTime(6000)
    expect(run.view.hover).toEqual({ current: 0.04, best: 0.04 })
    run.resume()
    expect(run.view.hover).toEqual({ current: 0.1, best: 0.1 })
    send.mockResolvedValueOnce(hovering(3, 0.12))
    inspect.mockReturnValueOnce({ stop: 'loading' }).mockReturnValueOnce({ stop: 'loading' })
    await tick(20)
    vi.advanceTimersByTime(199)
    expect(run.view.hover).toEqual({ current: 0.1, best: 0.1 })
    vi.advanceTimersByTime(6000)
    expect(run.view.stage).toBe('paused')
    expect(run.view.hover).toEqual({ current: 0.12, best: 0.12 })
    run.dispose()
    const next = await startHover()
    expect(next.run.view.hover).toEqual({ current: 0, best: 0 })
  })

  it.each(['dispose', 'timeout', 'building', 'invalid', 'lost'])(
    'preserves the last accepted streak on %s',
    async (cause) => {
      const { run, send, defer } = await startHover()
      send.mockResolvedValueOnce(hovering(1, 0.05))
      await tick(50)
      if (cause === 'lost') {
        send.mockRejectedValueOnce(new Error('offline'))
        await tick(50)
      } else {
        const deliver = defer()
        await tick(50)
        if (cause === 'dispose') run.dispose()
        if (cause === 'timeout') vi.advanceTimersByTime(5000)
        if (cause === 'building') inspect.mockReturnValueOnce({ stop: 'building' })
        await deliver(hovering(2, cause === 'invalid' ? 0.11 : 0.1))
      }
      if (cause !== 'dispose') expect(run.view.stage).toBe('stopped')
      expect(run.view.hover).toEqual({ current: 0.05, best: 0.05 })
    },
  )
})

describe('offline map rehearsal loop', () => {
  it('starts on demand without sending a map position and bounds the input clock to 10–100 ms', async () => {
    const { run, ready, controls, sent } = session()
    await run.prepare()
    expect(sent()).toEqual([{ op: 'start', angle: true, height: 18, yaw: 5, revision: 17 }])
    expect(run.view.stage).toBe('ready')
    expect(inspect).toHaveBeenCalledWith(
      { at: start.at, raised: false, ground: 0 },
      start,
      reply(0, 0).frame,
      coverage,
      null,
    )
    ready.mockReturnValueOnce(false)
    run.resume()
    expect(frames.size).toBe(0)
    run.resume()
    run.resume()
    await tick(9)
    expect(controls).not.toHaveBeenCalled()
    await tick(1)
    await tick(350)
    expect(controls.mock.calls).toEqual([
      [0.01, 0.2],
      [0.1, 0.21],
    ])
    expect(sent().slice(1)).toEqual([
      { op: 'advance', run: 42, seq: 1, dt: 0.01, sticks },
      { op: 'advance', run: 42, seq: 2, dt: 0.1, sticks },
    ])
    expect(run.view).toMatchObject({ stage: 'active', distance: 10, peak: 10, partial: true })
    await tick(351)
    expect(run.view.stage).toBe('paused')
    expect(sent()).toHaveLength(3)
    vi.advanceTimersByTime(6000)
    run.resume()
    await tick(20)
    expect(sent().at(-1)).toMatchObject({ seq: 3, dt: 0.02 })
  })

  it('gives terrain its own deadline after a slow first drawing of the streets', async () => {
    const drawn = vi.fn(() => false)
    const { run, sent } = session(drawn)
    await run.prepare()
    vi.advanceTimersByTime(14_000)
    expect(inspect).not.toHaveBeenCalled()
    inspect.mockReturnValueOnce({ stop: 'loading' })
    drawn.mockReturnValue(true)
    vi.advanceTimersByTime(100)
    expect(run.view.stage).toBe('loading')
    vi.advanceTimersByTime(100)
    expect(run.view.stage).toBe('ready')
    expect(sent()).toHaveLength(1)
  })

  it('closes the model if the first map render never arrives', async () => {
    const { run, sent } = session(() => false)
    await run.prepare()
    vi.advanceTimersByTime(19_999)
    expect(run.view.stage).toBe('loading')
    vi.advanceTimersByTime(1)
    expect(run.view).toMatchObject({ stage: 'stopped', reason: 'timeout' })
    expect(sent().at(-1)).toEqual({ op: 'close', run: 42 })
    expect(inspect).not.toHaveBeenCalled()
  })

  it('lets a pending footprint retry finish without advancing any controls', async () => {
    const pending = { pending: true } as ReturnType<Context['volumes']>
    const { run, sent } = session(undefined, () => pending)
    inspect.mockReturnValue({ stop: 'loading' })
    await run.prepare()
    vi.advanceTimersByTime(9300)
    expect(run.view.stage).toBe('loading')
    expect(sent()).toHaveLength(1)
    vi.advanceTimersByTime(700)
    expect(run.view).toMatchObject({ stage: 'stopped', reason: 'timeout' })
    expect(sent().at(-1)).toEqual({ op: 'close', run: 42 })
  })

  it('pauses without advancing if the page or controls are no longer available', async () => {
    const { run, ready, controls, sent } = session()
    await run.prepare()
    run.resume()
    ready.mockReturnValueOnce(false)
    await tick(30)
    expect(controls).not.toHaveBeenCalled()
    expect(run.view.stage).toBe('paused')
    run.resume()
    controls.mockReturnValueOnce(null)
    await tick(20)
    expect(run.view.stage).toBe('paused')
    expect(sent()).toHaveLength(1)
    expect(frames.size).toBe(0)
  })

  it.each(['pause', 'hidden', 'slow'])(
    'holds an in-flight reply until explicit resume after %s',
    async (cause) => {
      const { run, ready, sent, defer } = session()
      await run.prepare()
      run.resume()
      const deliver = defer()
      await tick(50)
      if (cause === 'pause') run.pause()
      if (cause === 'hidden') ready.mockReturnValue(false)
      if (cause === 'slow') vi.advanceTimersByTime(351)
      await deliver(reply(1, 0.05))
      expect(run.view).toMatchObject({ stage: 'paused', frame: { t: 0 }, distance: 0 })
      expect(frames.size).toBe(0)
      expect(inspect).toHaveBeenCalledTimes(1)
      vi.advanceTimersByTime(6000)
      ready.mockReturnValue(true)
      run.resume()
      expect(run.view).toMatchObject({ stage: 'active', frame: { t: 0.05 }, distance: 5 })
      expect(inspect).toHaveBeenCalledTimes(2)
      expect(sent()).toHaveLength(2)
      await tick(20)
      expect(sent().at(-1)).toMatchObject({ seq: 2, dt: 0.02 })
      expect(run.view.frame?.t).toBeCloseTo(0.07)
    },
  )

  it('cannot schedule a second command on resuming before the first reply', async () => {
    const { run, defer, sent } = session()
    await run.prepare()
    run.resume()
    const deliver = defer()
    await tick(20)
    run.pause()
    run.resume()
    expect(frames.size).toBe(0)
    await deliver(reply(1, 0.02))
    expect(frames.size).toBe(1)
    await tick(10)
    expect(sent().map((r) => r.seq)).toEqual([undefined, 1, 2])
  })

  it.each(['dispose', 'timeout'])(
    'closes a start that arrives after %s without drawing it',
    async (cause) => {
      const { run, defer, render, sent } = session()
      const deliver = defer()
      const preparing = run.prepare()
      if (cause === 'dispose') run.dispose()
      else {
        vi.advanceTimersByTime(4999)
        expect(run.view.stage).toBe('loading')
        vi.advanceTimersByTime(1)
        expect(run.view).toMatchObject({ stage: 'stopped', reason: 'lost' })
      }
      const draws = render.mock.calls.length
      await deliver(reply(0, 0))
      await preparing
      expect(render).toHaveBeenCalledTimes(draws)
      expect(inspect).not.toHaveBeenCalled()
      expect(sent().slice(1)).toEqual([{ op: 'close', run: 42 }])
      expect(frames.size).toBe(0)
    },
  )

  it.each(['dispose', 'timeout', 'pending'])(
    'retires a step on %s and ignores it on any later resume',
    async (cause) => {
      const { run, defer, render, sent } = session()
      await run.prepare()
      run.resume()
      const deliver = defer()
      await tick(20)
      if (cause === 'pending') {
        run.pause()
        await deliver(reply(1, 0.02))
      }
      if (cause === 'timeout') {
        vi.advanceTimersByTime(5000)
        expect(run.view).toMatchObject({ stage: 'stopped', reason: 'lost' })
      } else run.dispose()
      const draws = render.mock.calls.length
      if (cause !== 'pending') await deliver(reply(1, 0.02))
      run.resume()
      run.dispose()
      expect(render).toHaveBeenCalledTimes(draws)
      expect(inspect).toHaveBeenCalledTimes(1)
      expect(sent().slice(2)).toEqual([{ op: 'close', run: 42 }])
      expect(lastPractice()).toBeUndefined()
    },
  )

  it('waits for terrain without a second command, then pauses on the newly accepted segment', async () => {
    const { run, sent } = session()
    inspect.mockReturnValueOnce({ stop: 'loading' })
    await run.prepare()
    expect(run.view.stage).toBe('loading')
    vi.advanceTimersByTime(100)
    expect(run.view.stage).toBe('ready')
    run.resume()
    inspect.mockReturnValueOnce({ stop: 'loading' }).mockReturnValueOnce({ stop: 'loading' })
    await tick(20)
    vi.advanceTimersByTime(199)
    expect(run.view).toMatchObject({ stage: 'loading', frame: { t: 0 } })
    vi.advanceTimersByTime(1)
    expect(run.view).toMatchObject({ stage: 'paused', frame: { t: 0.02 } })
    expect(inspect.mock.calls.slice(-3).map((args) => args[2].t)).toEqual([0.02, 0.02, 0.02])
    expect(sent()).toHaveLength(2)
    expect(frames.size).toBe(0)
  })

  it('times out a missing scene separately from a missing transport reply', async () => {
    const { run, sent } = session()
    inspect.mockReturnValue({ stop: 'loading' })
    await run.prepare()
    vi.advanceTimersByTime(4999)
    expect(run.view.stage).toBe('loading')
    vi.advanceTimersByTime(1)
    expect(run.view).toMatchObject({ stage: 'stopped', reason: 'timeout' })
    expect(sent().slice(1)).toEqual([{ op: 'close', run: 42 }])
    expect(vi.getTimerCount()).toBe(0)
  })

  it('cancels terrain retries when the preview closes and ignores a late start from an older preview', async () => {
    const older = session()
    const deliver = older.defer()
    const starting = older.run.prepare()
    older.run.dispose()
    const current = session()
    current.send.mockResolvedValueOnce({ ...reply(0, 0), run: 84 })
    inspect.mockReturnValue({ stop: 'loading' })
    await current.run.prepare()
    await deliver(reply(0, 0))
    await starting
    expect(older.sent().slice(1)).toEqual([{ op: 'close', run: 42 }])
    expect(current.sent()).toHaveLength(1)
    current.run.dispose()
    vi.advanceTimersByTime(6000)
    expect(current.sent().slice(1)).toEqual([{ op: 'close', run: 84 }])
    expect(inspect).toHaveBeenCalledTimes(1)
    expect(frames.size).toBe(0)
  })

  it.each(['map', 'radius', 'floor', 'ceiling', 'terrain', 'ended'])(
    'keeps the previous eye and stops on a %s verdict even after a pending pause',
    async (reason) => {
      const { run, defer, sent } = session()
      await run.prepare()
      const accepted = run.view
      run.resume()
      const deliver = defer()
      await tick(40)
      run.pause()
      await deliver(reason === 'ended' ? reply(1, 0.017, { ended: true, soc: 2.999 }) : reply(1, 0.04))
      inspect.mockReturnValueOnce({ stop: reason })
      run.resume()
      expect(run.view).toEqual({ ...accepted, stage: 'stopped', reason })
      run.resume()
      expect(sent().slice(2)).toEqual([{ op: 'close', run: 42 }])
      expect(frames.size).toBe(0)
    },
  )

  it('keeps the last 150 marks and never paints or records a rejected crossing', async () => {
    const { run, sent } = session()
    await run.prepare()
    run.resume()
    for (let i = 0; i < 155; i++) await tick(10)
    expect(run.view.trail).toHaveLength(150)
    expect(run.view.trail[0]).toEqual([18, 24])
    expect(run.view.peak).toBe(10)
    const accepted = run.view
    const hit = { estimated: false, base: 0, height: 21, fraction: 0.4 }
    inspect.mockReturnValueOnce({ stop: 'building', hit })
    await tick(10)
    expect(run.view).toEqual({ ...accepted, stage: 'stopped', reason: 'building', hit })
    expect(sent().at(-1)).toEqual({ op: 'close', run: 42 })
    expect(lastPractice()?.rows).toHaveLength(156)
    expect(lastPractice()?.rows.at(-1)?.t).toBeCloseTo(1.55)
    expect(frames.size).toBe(0)
  })

  it('discards unavailable, stale or invalid starts without checking terrain', async () => {
    for (const bad of [null, { ...reply(0, 0), run: 0 }, reply(1, 0), reply(0, 0.02)]) {
      const { run, send, sent } = session()
      send.mockResolvedValueOnce(bad)
      await run.prepare()
      expect(run.view).toMatchObject({ stage: 'stopped', reason: bad?.run ? 'invalid' : 'lost' })
      expect(sent().slice(1)).toEqual(bad?.run ? [{ op: 'close', run: 42 }] : [])
    }
    expect(inspect).not.toHaveBeenCalled()
  })

  it('never applies an out-of-sequence, malformed or failed step', async () => {
    const valid = reply(1, 0.02)
    const bad: [Reply | null | Error, 'lost' | 'invalid'][] = [
      [null, 'lost'],
      [new Error('offline'), 'lost'],
      [{ ...valid, run: 43 }, 'lost'],
      [{ ...valid, seq: 0 }, 'lost'],
      [reply(1, 0.03), 'invalid'],
      [reply(1, 0.02, { gas: -0.01 }), 'invalid'],
      [reply(1, 0.02, { rc: [1, 0.4, 0, 0] }), 'invalid'],
      [reply(1, 0.02, { rc: [NaN, 0.3, 0, 0] }), 'invalid'],
      [reply(1, 0.02, { throttle: 1.01 }), 'invalid'],
      [reply(1, 0.02, { steady: NaN }), 'invalid'],
      [reply(1, 0.02, { ended: true }), 'invalid'],
      [reply(1, 0.01, { soc: 2.99 }), 'invalid'],
      [reply(1, 0.021, { ended: true, soc: 2.99 }), 'invalid'],
      [reply(1, 0, { ended: true, soc: 2.99 }), 'invalid'],
      [reply(1, 0.02, { gz: NaN }), 'invalid'],
      [reply(1, 0.02, { up: Infinity }), 'invalid'],
    ]
    for (const [packet, reason] of bad) {
      const { run, send, sent } = session()
      await run.prepare()
      run.resume()
      if (packet instanceof Error) send.mockRejectedValueOnce(packet)
      else send.mockResolvedValueOnce(packet)
      await tick(20)
      expect(run.view).toMatchObject({ stage: 'stopped', frame: { t: 0 }, reason })
      expect(sent().slice(2)).toEqual([{ op: 'close', run: 42 }])
      expect(frames.size).toBe(0)
    }
    expect(inspect).toHaveBeenCalledTimes(bad.length)
  })
})
