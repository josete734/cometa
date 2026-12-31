import { describe, expect, it } from 'vitest'
import { lossMoment } from '../src/autopilot/LossTrial'
import type { Moment } from '../src/autopilot/types'

const loss: Moment = { at: 12, to: null, text: 'Referencia perdida', tone: 'warn', time: '12,0 s' }
const recording = { task: 'follow' as const, length: 12, moments: [loss] }

describe('the optional simulated reference loss', () => {
  it('uses the recorded event and its own display time, even at a fractional last step', () => {
    const at = 11.99999999999979
    const event = { ...loss, at, text: 'Reference lost', time: '12.0 s' }
    expect(lossMoment({ ...recording, lossAt: at, length: at, moments: [event] })).toBe(event)
  })

  it('never infers an injected loss from a time or the words of a manual or natural loss', () => {
    expect(lossMoment(recording)).toBeNull()
    expect(lossMoment({ ...recording, lossAt: null })).toBeNull()
  })

  it('requires the matching terminal moment from this recording', () => {
    const trial = { ...recording, lossAt: 12 }
    expect(lossMoment({ ...trial, moments: [] })).toBeNull()
    expect(lossMoment({ ...trial, moments: [{ ...loss, at: 11 }] })).toBeNull()
    expect(lossMoment({ ...trial, length: 13 })).toBeNull()
    expect(lossMoment({ ...trial, moments: [loss, { ...loss, at: 13 }] })).toBeNull()
    for (const task of ['watch', 'search', 'orbit', 'drill'] as const) {
      expect(lossMoment({ ...trial, task })).toBeNull()
    }
  })

  it('ignores malformed event times even if the recording repeats them', () => {
    for (const at of [0, -1, NaN, Infinity, -Infinity]) {
      expect(lossMoment({ ...recording, lossAt: at, length: at, moments: [{ ...loss, at }] })).toBeNull()
    }
  })
})
