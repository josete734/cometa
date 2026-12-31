import { describe, expect, it } from 'vitest'
import {
  alike,
  braking,
  brief,
  changes,
  type Incidents,
  type IncidentTrial,
  isolate,
  NOTHING,
  type Run,
  reunion,
  story,
  ticks,
} from '../src/autopilot/incidents'
import { type Sample, Scrub, type Trial, windPlot } from '../src/autopilot/WindTrial'

const gust = { from: 2000, lasts: 1000, speed: 6 }
const delay = { from: 4000, lasts: 1500, late: 400 }

const run = (what: Partial<Incidents>, more: Partial<Run> = {}): Run => ({
  what: { ...NOTHING, ...what },
  happened: {
    gust: what.gust ? [what.gust.from / 1000, (what.gust.from + what.gust.lasts) / 1000] : null,
    delay: what.delay ? [what.delay.from / 1000, (what.delay.from + what.delay.lasts) / 1000] : null,
    loss: what.loss ? what.loss.from / 1000 : null,
  },
  seconds: 7,
  length: 20,
  low: 3,
  passes: null,
  complete: true,
  result: 'Maniobra completada',
  facts: [],
  coast: null,
  ...more,
})
/** One sample a second, that far apart. */
const trial = (reference: Run, test: Run, gaps = [0, 0, 0, 0, 0, 0, 0, 0]): IncidentTrial => ({
  moved: false,
  same: null,
  reference,
  test,
  profile: gaps.map((gap, i) => [i, gap, 5, 5, i, 0, i, gap]) as IncidentTrial['profile'],
  rest: [[], []],
})
const told = (one: IncidentTrial) => story(one).map(({ at, who, title, detail }) => [at, who, title, detail])

describe('what differs between the two copies', () => {
  it('says each figure that is not the same, and only those', () => {
    const before = { gust, delay, loss: null }
    expect(changes(before, { ...before, gust: { ...gust, speed: 8 } })).toEqual([
      { kind: 'gust', field: 'speed', text: 'Fuerza: 6 m/s → 8 m/s' },
    ])
    expect(
      changes(before, { ...before, delay: { from: 4500, lasts: 1500, late: 1000 } }).map(({ text }) => text),
    ).toEqual(['Empieza: 4 s → 4,5 s', 'Retraso: 400 ms → 1000 ms'])
  })

  it('counts an incident that is new or gone as one thing', () => {
    expect(changes(NOTHING, { ...NOTHING, delay })).toEqual([{ kind: 'delay', text: '4–5,5 s · 400 ms' }])
    expect(changes({ ...NOTHING, loss: { from: 12_000 } }, { ...NOTHING, gust })).toEqual([
      { kind: 'gust', text: '2–3 s · 6 m/s' },
      { kind: 'loss', text: '12 s → —' },
    ])
  })

  it('takes two with the same figures for the same, whatever their order', () => {
    expect(alike({ gust, delay: null, loss: null }, { loss: null, delay: null, gust: { ...gust } })).toBe(
      true,
    )
    expect(alike(NOTHING, { ...NOTHING, gust })).toBe(false)
  })

  it('isolates any one setting against the unchanged combined trial, without parsing its label', () => {
    const base = { gust, delay, loss: { from: 8500 } }
    const combined = {
      gust: { from: 0, lasts: 3500, speed: 8 },
      delay: { from: 2500, lasts: 1000, late: 900 },
      loss: { from: 12000 },
    }
    const copy = structuredClone([base, combined])
    const diffs = changes(base, combined)
    expect(diffs).toHaveLength(7)
    for (const diff of diffs) {
      const local = isolate(base, combined, { ...diff, text: 'unused' })
      expect(changes(local, combined)).toEqual([diff])
      expect(changes(base, local)).toHaveLength(6)
    }
    expect([base, combined]).toEqual(copy)
  })

  it('isolates events being enabled or removed, including a loss during a gust', () => {
    const full = { gust, delay, loss: { from: 2500 } }
    for (const [base, test] of [
      [NOTHING, full],
      [full, NOTHING],
    ] as const) {
      const diffs = changes(base, test)
      expect(diffs).toHaveLength(3)
      for (const diff of diffs) {
        const one = isolate(base, test, diff)
        expect(changes(one, test)).toEqual([diff])
        expect(one[diff.kind]).toEqual(base[diff.kind])
      }
    }
  })

  it('puts the figures of an incident in one line', () => {
    expect(brief('gust', { from: 0, lasts: 45_000, speed: 10 })).toBe('0–45 s · 10 m/s')
    expect(brief('delay', { from: 44_000, lasts: 45_000, late: 400 })).toBe('44 s + 45 s · 400 ms')
    expect(brief('loss', { from: 12_500 })).toBe('12,5 s')
  })

  it('distinguishes gusts that only differ during braking after the 45 second mark', () => {
    const late = (lasts: number) => ({ from: 40_000, lasts, speed: 8 })
    expect(brief('gust', late(5000))).toBe('40–45 s · 8 m/s')
    expect(brief('gust', late(10000))).toBe('40 s + 10 s · 8 m/s')
  })
})

describe('sustained return to the same horizontal position', () => {
  it('uses the last of both disturbances and ignores an earlier brief reunion', () => {
    const one = trial(run({ gust }), run({ delay }), [0, 0, 0.3, 0, 0, 0.2, 0.1, 0.08])
    expect(reunion(one)).toEqual({ at: 6, elapsed: 0.5 })
    expect(story(one).find((event) => event.title.includes('10 cm'))).toMatchObject({
      at: 6,
      who: 'both',
      tone: 'ok',
    })
    expect(reunion({ ...one, reference: one.test, test: one.reference })).toEqual({ at: 6, elapsed: 0.5 })
  })

  it('requires a full second until the common end and reports a later departure', () => {
    expect(reunion(trial(run({}), run({ gust }), [0, 0, 0.3, 0.1, 0.1]))).toEqual({ at: 3, elapsed: 0 })
    expect(reunion(trial(run({}), run({ gust }), [0, 0, 0.3, 0, 0, 0.11, 0]))).toEqual({
      at: 6,
      elapsed: null,
    })
    expect(reunion(trial(run({}), run({ gust }), [0, 0, 0.3, 0, 0, 0.1001]))).toEqual({
      at: 5,
      elapsed: null,
    })
  })

  it('does not claim recovery without a prior separation or enough shared samples', () => {
    expect(reunion(trial(run({}), run({ gust }), [0, 0, 0.1, 0, 0]))).toBeNull()
    expect(reunion(trial(run({}), run({ gust }), [0, 0, 0.2, 0]))).toBeNull()
    expect(reunion(trial(run({}), run({ delay }), [0, 0, 0, 0, 0, 0.2, 0]))).toBeNull()
    expect(reunion(trial(run({}), run({ loss: { from: 4500 } })))).toBeNull()
  })
})

describe('what happened, in order', () => {
  it('says once what was the same in both, and whose is the rest', () => {
    expect(told(trial(run({ gust }), run({ gust, delay })))).toEqual([
      [2, 'both', 'Empieza la racha', '6 m/s'],
      [3, 'both', 'Termina la racha', ''],
      [4, 'test', 'Empieza el retraso', '400 ms'],
      [5.5, 'test', 'Termina el retraso', ''],
      [7, 'both', 'Maniobra completada', ''],
    ])
    const [first, second] = told(trial(run({ gust }), run({ gust: { ...gust, speed: 9 } })))
    expect([first, second]).toEqual([
      [2, 'reference', 'Empieza la racha', '6 m/s'],
      [2, 'test', 'Empieza la racha', '9 m/s'],
    ])
  })

  it('gives each thing that differs its own largest separation, until the next one starts', () => {
    const apart = (one: IncidentTrial) =>
      told(one).filter(([, , title]) => title?.toString().startsWith('Mayor'))
    const gaps = [0, 0, 0.1, 0.4, 0.2, 1.5, 0.3, 0]
    expect(apart(trial(run({}), run({ gust, delay }), gaps))).toEqual([
      [3, 'both', 'Mayor separación tras empezar', '40,0 cm'],
      [5, 'both', 'Mayor separación tras empezar', '1,50 m'],
    ])
    // The gust is in both: what comes before the delay is not of its making.
    expect(apart(trial(run({ gust }), run({ gust, delay }), gaps))).toEqual([
      [5, 'both', 'Mayor separación tras empezar', '1,50 m'],
    ])
    expect(apart(trial(run({ gust }), run({ gust }), gaps))).toEqual([])
  })

  it('does not end what the exercise cut short, and owns up to what never happened', () => {
    const cut = run(
      { gust, delay },
      {
        seconds: 2.6,
        complete: false,
        result: 'Contacto con un obstáculo',
        happened: { gust: [2, 2.6], delay: null, loss: null },
      },
    )
    expect(told(trial(run({}), cut, [0, 0, 0]))).toEqual([
      [2, 'test', 'Empieza la racha', '6 m/s'],
      [2.6, 'test', 'Contacto con un obstáculo', ''],
      [7, 'reference', 'Maniobra completada', ''],
      [null, 'test', 'Retraso de los mandos', 'No llegó a ocurrir: el ejercicio terminó antes'],
    ])
  })

  it('marks a shortcut across the centre once, even if it is in both runs', () => {
    const a = run({}, { cut: 2.5 })
    expect(story(trial(a, a)).find((one) => one.at === 2.5)).toMatchObject({
      who: 'both',
      title: 'Se acercó demasiado al centro',
      tone: 'warn',
    })
  })

  it('reports a disturbance starting or continuing during braking only for its actual duration', () => {
    const stop = run(
      { loss: { from: 5000 }, gust: { from: 5500, lasts: 4000, speed: 8 }, delay },
      {
        seconds: 5,
        complete: false,
        result: 'Se perdió la referencia',
        happened: { gust: null, delay: [4, 5], loss: 5 },
        coast: {
          path: [
            [5, 0, 0],
            [5.82, 0, 0.53],
          ],
          stopped: true,
          hit: false,
        },
      },
    )
    const events = story(trial(run({}), stop))
    expect(events.find((one) => one.at === 5.5)).toMatchObject({
      title: 'Racha de viento al frenar',
      detail: '0,32 s · 8 m/s',
    })
    expect(events.find((one) => one.title === 'Retraso de los mandos al frenar')).toMatchObject({
      at: 5,
      detail: '0,50 s · 400 ms',
    })
    expect(events.every((one) => one.at != null)).toBe(true)
    const after = { ...stop, what: { ...stop.what, gust: { ...gust, from: 6000 } } }
    expect(story(trial(run({}), after)).some((one) => one.at == null)).toBe(true)
  })

  it('tells what it hit as it braked, and does not say that it stopped', () => {
    const lost = run(
      { loss: { from: 5000 } },
      {
        seconds: 5,
        complete: false,
        result: 'Se perdió la referencia',
        coast: {
          path: [
            [5, 0, 0],
            [5.9, 0, 2],
          ],
          stopped: false,
          hit: true,
        },
      },
    )
    expect(told(trial(run({}), lost)).slice(0, 2)).toEqual([
      [5, 'test', 'Se perdió la referencia', ''],
      [5.9, 'test', 'Contacto con un obstáculo', 'Al frenar, tras recorrer 2,00 m'],
    ])
  })

  it('tells how the drone stopped after losing what it followed', () => {
    const path: [number, number, number][] = [
      [5, 1, 1],
      [5.4, 4, 5],
      [5.8, 4, 6],
    ]
    expect(braking({ path, stopped: true, hit: false })).toEqual({ time: expect.closeTo(0.8), way: 6 })
    expect(braking({ path: [], stopped: true, hit: false })).toEqual({ time: 0, way: 0 })
    const lost = (stopped: boolean) =>
      run(
        { loss: { from: 5000 } },
        {
          seconds: 5,
          complete: false,
          result: 'Se perdió la referencia',
          coast: { path, stopped, hit: false },
        },
      )
    expect(told(trial(run({}), lost(true)))[0]).toEqual([
      5,
      'test',
      'Se perdió la referencia',
      'Tardó 0,8 s en quedarse quieto y recorrió 6,00 m',
    ])
    expect(told(trial(run({}), lost(false)))[0]?.[3]).toBe('Al cabo de 0,8 s aún se movía')
  })
})

describe('the axis and the two distances', () => {
  it('marks round seconds and never past the end', () => {
    expect(ticks(4.6)).toEqual([0, 1, 2, 3, 4])
    expect(ticks(21.9)).toEqual([0, 5, 10, 15, 20])
    expect(ticks(45)).toEqual([0, 10, 20, 30, 40])
  })

  it('moves by samples from where the cursor is, also in the trial that repeats it', () => {
    const flight = (): Trial['profile'] => [
      [0, 0, 5, 5, 0, 0, 0, 0],
      [0.5, 1, 5, 5, 1, 0, 1, 1],
      [1, 2, 5, 5, 2, 0, 2, 2],
      [1.5, 1, 5, 5, 3, 0, 3, 1],
    ]
    const [before, profile] = [flight(), flight()]
    const press = (key: string, sample?: Sample, shiftKey = false) => {
      let to: Sample | undefined
      const select = (one: Sample) => {
        to = one
      }
      const { props } = Scrub({ plot: windPlot(profile), profile, sample: sample ?? profile[0], select })
      props.onKeyDown({ key, shiftKey, preventDefault() {} })
      return to?.[0]
    }
    // Equal to the one of this profile and not the same: the page keeps it from the trial before.
    expect(press('ArrowRight', before[1])).toBe(1)
    expect(press('ArrowLeft', before[2])).toBe(0.5)
    expect(press('ArrowRight', before[1], true)).toBe(1.5)
    expect(press('ArrowRight', before[3])).toBe(1.5)
    expect(press('ArrowLeft', before[0])).toBe(0)
    expect(press('Tab', before[1])).toBeUndefined()
  })

  it('measures to all the line of a base that outlives the test', () => {
    const rows: Trial['profile'] = [
      [0, 0, 5, 5, 0, 0, 0, 0],
      [1, 3, 5, 5, 2, 0, 5, 0],
    ]
    const [, ahead] = rows
    if (!ahead) throw Error('no row')
    // Ahead of the base, but where the base went later: apart from it and on its line.
    expect(windPlot(rows).distance(ahead)).toBe(3)
    const plot = windPlot(rows, [
      [4, 0],
      [6, 0],
    ])
    expect(plot.distance(ahead)).toBe(0)
    expect(plot.peak).toBe(ahead)
    expect(plot.away).toBe('0.00,96.00 1000.00,96.00')
    expect(plot.points).toBe('0.00,96.00 1000.00,4.00')
  })
})
