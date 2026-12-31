import { setSlice, slice } from '../bridge/client'
import type { Act, ChallengeRoute, Slices, WorkshopCrossing } from '../bridge/types'
import { t } from '../lib/t'
import { act, has } from './words'

/** Development fixtures only. From ?mock=workshop,crossing,offer, choose the
 * exercise, then T, ↑ and ↓ for a stop or ↑ again for an overshoot. */
type Stage = 'free' | 'retry' | 'door' | 'brake' | 'failed' | 'done'

function exercise(stage: Stage): WorkshopCrossing | undefined {
  if (stage === 'free') return
  const first = stage === 'retry'
  return {
    canReview: !first,
    step: first ? 0 : stage === 'door' ? 1 : 2,
    progress: first || stage === 'failed' ? 0 : stage === 'done' ? 1 : 0.62,
    height: first ? 0 : 1.25,
    complete: stage === 'done' ? true : stage === 'failed' ? false : null,
    get cue() {
      switch (stage) {
        case 'retry':
          return t('T inicia los motores')
        case 'door':
          return t('Cruza despacio entre 0,7 y 1,7 m.')
        case 'brake':
          return t('Quieto aquí')
        case 'failed':
          return t('Has llegado hasta la mesa. Empieza a frenar en la puerta.')
        default:
          return t('Has cruzado sin tocar nada y has frenado antes de la mesa.')
      }
    },
  }
}

export function workshopMock(state: Slices) {
  if (!has('workshop') || !has('crossing') || state.flight.source !== 'sim') return
  const deck = state.deck
  const local = <A extends Act>(action: A | null) =>
    action && {
      ...action,
      get label() {
        return t(action.label)
      },
    }
  let stage: Stage = 'free'
  let route: ChallengeRoute | undefined
  let ghost: ChallengeRoute['ghost'] = has('ghost')
    ? [
        [0, 0],
        [0.15, 0.6],
        [0.53, 2.8],
        [0.36, 4],
        [0.06, 5.1],
      ]
    : undefined
  function show(next: Stage, paused = next === 'failed' || next === 'done') {
    if (stage === 'done' && next !== 'done') ghost ??= route?.path.map(([e, n]) => [e, n])
    stage = next
    const crossing = exercise(stage)
    const flying = stage !== 'retry' && stage !== 'free'
    const height = crossing?.height ?? 0
    const distance = !flying ? 0 : stage === 'door' ? 2.6 : stage === 'failed' ? 6.26 : 5.17
    route = undefined
    if (crossing?.canReview) {
      const path: ChallengeRoute['path'] = [
        [0, 0, 0],
        [-0.08, 0.15, 3],
        [-0.47, 2.6, 6],
      ]
      if (stage !== 'door') path.push([-0.32, 4, 7.5], [0, distance, 10])
      route = { path, ghost, reference: [[0, 4]], sections: [], events: [] }
    }
    state.practice = {
      get scene() {
        return t('Taller')
      },
      workshop: true,
      paused,
      crossing,
      observer: crossing ? null : false,
      lesson: null,
      drill: null,
      clip: null,
      crashed: false,
    }
    state.sim_setup = {
      ...state.sim_setup,
      running: true,
      workshop: true,
      attempt: !!crossing,
      craft: 'gas',
      wind: false,
      meteor: { wind: false, angle: false, soft: false, pack: null },
      camera: { tilt: 25, fov: 115 },
      video: null,
      external: false,
    }
    state.flight = {
      ...state.flight,
      get name() {
        return t('Simulador')
      },
      get heightLabel() {
        return t('Altura')
      },
      link: { ...state.flight.link, age: '60 fps' },
      flying,
      airborne: flying ? 8 : null,
      gps: null,
      battery: { percent: 86, volts: 3.92, tone: 'ok', stale: false, byVolts: true },
      readings: ['throttle', 'height', 'speed', 'distance'],
    }
    state.motion = {
      ...state.motion,
      height,
      distance,
      heading: 0,
      speed: stage === 'door' ? 4.1 : 0,
      climb: 0,
      throttle: flying ? 21 : 0,
      sticks: [0, 0, 0, 0],
    }
    state.deck = {
      ...deck,
      safe: local(deck.safe),
      mode: local(deck.mode),
      photo: local(deck.photo),
      record: local(deck.record),
      vision: local(deck.vision),
      gimbal: null,
      home: null,
      main: {
        get label() {
          return flying ? t('Aterrizar') : t('Despegar')
        },
        can: true,
        does: flying ? 'land' : 'takeoff',
        kind: 'primary',
      },
      force: flying ? local(act('Aterrizar ya')) : null,
      input: flying ? null : local({ ...act('Teclado'), now: 'keys' as const }),
    }
    state.trace = { heights: flying ? [0, 0.6, 1.15, 1.2, height] : [], top: 4, photos: [], takes: [] }
    state.mini = {
      ground: null,
      scale: '',
      note: '',
      lost: '',
      trail: [],
      route: [],
      marks: [],
      workshop: {
        x: 0,
        y: -100 * distance,
        yaw: 0,
        height: 100 * height,
        blocked: [],
        solid: 'M-600 -416H-100V-384H-600ZM100 -416H600V-384H100Z',
        outline: 'M-150 -770H150V-632H-150Z',
      },
    }
    for (const key of ['practice', 'sim_setup', 'flight', 'motion', 'deck', 'mini', 'trace'] as const) {
      setSlice(key, state[key])
    }
  }
  if (has('offer')) show('free', true)
  else if (has('failed')) show('failed')
  else if (has('done')) show('done')
  else if (has('retry')) show('retry')
  else show('door', has('paused'))

  function answer(name: string) {
    const p = state.practice
    if (!p || slice('view').value.page) return false
    if (name === 'challenge.review' && p.paused && route) return route
    if (name === 'challenge.crossing' && p.paused) show('retry')
    else if (name === 'challenge.free' && p.paused) show('free')
    else if (name === 'sim.pause' || name === 'challenge.pause') show(stage, true)
    else if (name === 'sim.resume' && p.crossing?.complete == null) show(stage, false)
    else if (name === 'main' && stage === 'retry') show('door')
    else if (name === 'viewer') {
      state.view = { ...state.view, viewer: !state.view.viewer }
      setSlice('view', state.view)
    } else if (name === 'sim.exit') {
      setSlice('view', { ...state.view, page: 'connect' })
    } else return false
    return true
  }

  addEventListener('keydown', (event) => {
    if (event.repeat || slice('view').value.page || !state.practice) return
    if (event.key === 'Escape' && event.defaultPrevented) return
    if (!state.practice.paused && (event.key === 'F8' || (event.key === 'Escape' && state.view.viewer))) {
      answer('viewer')
    } else if (event.key === 'Escape') answer(state.practice.paused ? 'sim.resume' : 'sim.pause')
    else if (!state.practice.paused) {
      if (event.code === 'KeyT' && stage === 'retry') show('door')
      if (event.key === 'ArrowUp' && stage === 'door') show('brake')
      else if (stage === 'brake' && event.key === 'ArrowDown') show('done')
      else if (stage === 'brake' && event.key === 'ArrowUp') show('failed')
    }
  })
  return answer
}
