import { isValidElement, toChildArray } from 'preact'
import { assert, expect, it, vi } from 'vitest'
import { setSlice, setStandIn } from '../src/bridge/client'
import type { Alerts, Deck, Flight, Picture, Source, View } from '../src/bridge/types'
import { Landing } from '../src/cockpit/Rails'
import { offlineHint } from '../src/settings/Pad'
import { PadWarning } from '../src/settings/PadWarning'
import { SmallCockpit } from '../src/sidebar'

vi.mock('../src/cockpit/Stage', () => ({ Video: () => null }))
vi.mock('../src/cockpit/MiniMap', () => ({ Ground: () => null }))

function warning(page: 'connect' | 'settings', space: boolean | null, source: Source = 'none') {
  const at = page === 'settings' ? 'pad' : null
  setSlice('view', { page, at, legion_space: space } as View)
  setSlice('flight', { source } as Flight)
  const note = PadWarning({ mute: page === 'settings' })
  const [detail, action] = toChildArray(note?.props.children)
  return { detail, button: isValidElement(action) ? action.props : undefined }
}

it.each(['connect', 'settings'] as const)('opens Legion Space only on a click in %s at Start', (page) => {
  const command = vi.fn()
  setStandIn(command)
  const manual = warning(page, false)
  expect(manual.detail).toContain('Abre Lenovo Legion Space')
  expect(manual.button).toBeUndefined()
  const ready = warning(page, true)
  expect(ready.detail).toBe(manual.detail)
  expect(ready.button?.children).toBe('Abrir Legion Space')
  expect(command).not.toHaveBeenCalled()
  assert(ready.button && 'onClick' in ready.button && typeof ready.button.onClick === 'function')
  ready.button.onClick()
  expect(command).toHaveBeenCalledExactlyOnceWith('pad.legion_space', {})
})

it.each(['elrs', 'neo', 'mavlink', 'sim', 'clip', 'capture'] as const)(
  'ignores stale Legion Space availability with an active %s source',
  (source) => {
    expect(warning('connect', true, source).detail).toBeUndefined()
    const pad = warning('settings', true, source)
    expect(pad.detail).not.toContain('Legion Space')
    expect(pad.button).toBeUndefined()
  },
)

it('keeps the generic warning for other silent controllers in Settings', () => {
  expect(warning('connect', null).detail).toBeUndefined()
  const pad = warning('settings', null)
  expect(pad.detail).toContain('Steam')
  expect(pad.button).toBeUndefined()
  expect(PadWarning({ mute: false })).toBeNull()
})

it('explains a rejected axis only in the offline check and distinguishes a rehearsal from a command', () => {
  const roll = { state: 'idle' as const, prompt: '', left: 0, right: 0, polls: 0 }
  const probe = {
    phase: 'waiting' as const,
    roll,
    practiced: false,
    blocker: { control: 'ry' as const, percent: -6.25 },
  }
  expect(offlineHint(probe)).toContain('Palanca derecha vertical · −6,25 %')
  expect(offlineHint({ ...probe, phase: 'lost' })).toBeNull()
  const ready = { ...probe, phase: 'passed' as const, blocker: null }
  expect(offlineHint(ready)).toContain('LB + RB')
  expect(offlineHint({ ...ready, practiced: true })).toContain('No se han enviado órdenes')
  expect(offlineHint({ ...ready, roll: { ...roll, state: 'running' } })).toBeNull()
})

it.each(['land', 'takeoff', null] as const)('keeps disarm available in the viewer with main %s', (does) => {
  const command = vi.fn()
  setStandIn(command)
  const deck = {
    main: does ? { does, can: true, label: 'main', kind: 'primary' as const, why: null } : null,
    arm: { on: true, label: 'Desarmar', can: true, why: null },
    force: null,
  } as Deck
  setSlice('deck', deck)
  const items = toChildArray(Landing()?.props.children).filter(isValidElement)
  expect(items.map(({ props }) => 'order' in props && props.order)).toEqual(
    does === 'land' ? ['main', 'arm'] : ['arm'],
  )
  expect(items.at(-1)?.props).toMatchObject({ args: { on: false } })
  expect(command).not.toHaveBeenCalled()
  setSlice('flight', { source: 'elrs', link: { tone: 'ok', text: 'link' } } as Flight)
  setSlice('alerts', { main: null } as Alerts)
  setSlice('picture', { live: false, map: false } as Picture)
  const controls = toChildArray(SmallCockpit()?.props.children).filter(isValidElement)
  const disarm = controls.at(-1)?.props
  expect(disarm).toMatchObject({ 'aria-label': 'Desarmar', disabled: false })
  assert(disarm && 'onClick' in disarm && typeof disarm.onClick === 'function')
  disarm.onClick()
  expect(command).toHaveBeenCalledExactlyOnceWith('arm', { on: false })
  assert(deck.arm)
  setSlice('deck', { ...deck, main: null, arm: { ...deck.arm, on: false } })
  expect(Landing()).toBeNull()
})

it('drops the action as soon as the pilot leaves the controller page', () => {
  warning('settings', true)
  setSlice('view', { page: 'settings', at: 'video', legion_space: true } as View)
  expect(PadWarning({ mute: true })).toBeNull()
})
