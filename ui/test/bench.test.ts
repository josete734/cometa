import { signal } from '@preact/signals'
import { beforeEach, expect, it, vi } from 'vitest'
import { requestCalibration } from '../src/bench/Bench'
import type { Bench } from '../src/bench/types'
import { leaving, linked, setSlice, setStandIn } from '../src/bridge/client'
import { states } from './states'

const sample = states.bench[0]
if (!sample) throw new Error('Missing bench scene')
const ready: Bench = {
  ...sample,
  waiting: null,
  power: { ...sample.power, age: null, cells: 0 },
  level: { state: 'ready', detail: '', pitch: 2, roll: -1, ticket: 'first' },
}
const send = vi.fn()
const confirmed = () => signal<'off' | 'confirmed' | 'sent'>('confirmed')

beforeEach(() => {
  leaving.value = false
  setStandIn(send.mockClear())
  setSlice('bench', ready)
})

it('requires a separate acknowledgement and consumes it before a second click', () => {
  const consent = signal<'off' | 'confirmed' | 'sent'>('off')
  requestCalibration('first', consent)
  expect(send).not.toHaveBeenCalled()
  consent.value = 'confirmed'
  requestCalibration('first', consent)
  requestCalibration('first', consent)
  expect(send.mock.calls).toEqual([['bench.calibrate', { ticket: 'first' }]])
})

it('rejects a stale click if the offer changed before the page could redraw', () => {
  for (const ticket of ['second', '', null]) {
    setSlice('bench', { ...ready, level: { ...ready.level, ticket } })
    requestCalibration('first', confirmed())
  }
  setSlice('bench', { ...ready, level: { ...ready.level, ticket: '' } })
  requestCalibration('', confirmed())
  expect(send).not.toHaveBeenCalled()
})

it('never accepts a ticket in another state', () => {
  for (const state of ['checking', 'blocked', 'level', 'pending', 'verified', 'review', 'unknown'] as const) {
    setSlice('bench', { ...ready, level: { ...ready.level, state } })
    requestCalibration('first', confirmed())
  }
  expect(send).not.toHaveBeenCalled()
})

it('drops consent on old readings, a disconnected cable, a lost bridge or shutdown', () => {
  setSlice('bench', { ...ready, power: { ...ready.power, age: 7 } })
  requestCalibration('first', confirmed())
  setSlice('bench', { ...ready, waiting: 'USB' })
  requestCalibration('first', confirmed())
  setSlice('bench', ready)
  const consent = confirmed()
  linked.value = false
  requestCalibration('first', consent)
  expect(consent.value).toBe('off')
  linked.value = true
  requestCalibration('first', consent)
  leaving.value = true
  requestCalibration('first', confirmed())
  expect(send).not.toHaveBeenCalled()
})
