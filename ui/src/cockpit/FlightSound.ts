import { useEffect, useRef } from 'preact/hooks'
import { setSlice, useSlice } from '../bridge/client'
import { practiceSky } from '../world/math'
import type { Interior } from '../world/types'

// Early return (seconds), reflected level, and the wall's low-pass cutoff.
// These are synthetic room colours, not measured impulse responses.
const reflections = {
  room: [0.031, 0.23, 3400],
  loft: [0.018, 0.14, 2100],
  museum: [0.046, 0.27, 4600],
  garage: [0.063, 0.3, 3900],
} as const

/** These are synthetic inputs from the local flight model, never a microphone. */
export interface Rotors {
  load: number
  air: number
  impact: number
  material: number
  contacts: number
  epoch: number
  distance: number
  closing: number
  pan: number
  shafts: [number, number, number, number] | null
  whoop: boolean
  inside: boolean
  interior?: Interior
  acoustics?: [number, number, number] | null
  raining?: boolean
  volume: number
}

declare module '../bridge/types' {
  interface Slices {
    rotors: Rotors | null
  }
}

/** Listen from the launch pad outdoors, with early reflections indoors. */
export function mix(s: Rotors) {
  const rpm = Math.sqrt(s.load)
  const distance = s.distance / (s.inside ? 9 : 5)
  const near = 1 / Math.sqrt(1 + distance * distance)
  const doppler = 343 / (343 - Math.min(40, Math.max(-40, s.closing)))
  // The Meteor uses all four physical motor speeds. With a stabilised
  // camera drone we only know the collective effort, not each motor.
  // 376 Hz at the Neo's hover load: a blade-pass near the 1128 Hz of the real one.
  const shaft = 554 * rpm
  // Outdoors the far aircraft almost goes; the workshop keeps it closer.
  const floor = s.inside ? 0.12 : 0.05
  const spread = s.shafts ? [0.998, 0.999, 1.001, 1.002] : [0.985, 0.996, 1.004, 1.017]
  const [early, level, cutoff] = reflections[s.inside && s.interior ? s.interior : 'room']
  const [delay, reflection, mask] = (!s.inside && s.acoustics) || [0, 0, 0]
  return {
    pitches: spread.map((factor, i) => (s.shafts?.[i] ?? shaft) * factor * doppler),
    pan: 0.72 * s.pan,
    volume: s.volume * (floor + (1 - floor) * near) * (1 - mask * 0.62),
    motors: rpm * (s.whoop ? 0.115 : 0.13),
    // Broadband propeller noise, and how far each rotor's pitch wanders in cents.
    hiss: 0.06 * rpm,
    wobble: s.shafts ? 450 : 900,
    // A small camera drone burbles in its own wash when the throttle is cut.
    wash: s.shafts || !rpm ? 0 : Math.min(1, Math.max(0, (0.42 - s.load) / 0.1)),
    air: 0.026 * rpm + 0.155 * s.air * s.air,
    filter: 520 + (280 + 15200 * near) * (1 - mask) ** 2,
    room: s.inside ? level : reflection,
    delay: delay || early,
    cutoff,
    rain: s.raining && s.acoustics && !s.inside ? s.volume * 0.042 : 0,
  }
}

/** Four slightly different rotor speeds create beat frequencies naturally.
 * The blade-pass harmonics share a waveform. Gains leave room for alerts.
 */
export function rotorGraph(ctx: BaseAudioContext) {
  const volume = ctx.createGain()
  volume.gain.value = 0
  const stereo = ctx.createStereoPanner?.()
  if (stereo) volume.connect(stereo).connect(ctx.destination)
  else volume.connect(ctx.destination)
  const lowpass = ctx.createBiquadFilter()
  lowpass.type = 'lowpass'
  lowpass.Q.value = -4
  lowpass.connect(volume)
  const room = ctx.createGain()
  room.gain.value = 0
  const bounce = ctx.createDelay(0.6)
  bounce.delayTime.value = 0.031
  const wall = ctx.createBiquadFilter()
  wall.type = 'lowpass'
  wall.frequency.value = 3400
  lowpass.connect(bounce).connect(wall).connect(room).connect(volume)
  const bank = ctx.createGain()
  bank.gain.value = 0
  bank.connect(lowpass)
  const shape = ctx.createPeriodicWave(
    new Float32Array(10),
    new Float32Array([0, 0.38, 0.5, 0.79, 0.35, 0.19, 0.31, 0.07, 0.045, 0.1]),
  )
  const motors = Array.from({ length: 4 }, (_, i) => {
    const rotor = ctx.createOscillator()
    rotor.setPeriodicWave(shape)
    rotor.connect(bank)
    rotor.start(ctx.currentTime + 0.0007 * i)
    return rotor
  })
  // One short loop supplies turbulent airflow and the texture of a contact.
  const buffer = ctx.createBuffer(1, ctx.sampleRate * 2, ctx.sampleRate)
  const noise = buffer.getChannelData(0)
  for (let i = 0; i < noise.length; i++) noise[i] = Math.random() * 2 - 1
  const air = ctx.createBufferSource()
  air.buffer = buffer
  air.loop = true
  const wind = ctx.createBiquadFilter()
  wind.type = 'lowpass'
  wind.Q.value = -3
  const rush = ctx.createGain()
  rush.gain.value = 0
  air.connect(wind).connect(rush).connect(lowpass)
  air.start()
  // Rain surrounds the listener at the pad. Neither the aircraft's pan nor
  // its distance changes the bed. The same volume, alert duck and mute apply.
  const rain = ctx.createGain()
  rain.gain.value = 0
  rain.connect(ctx.destination)
  for (const [frequency, level] of [
    [820, 0.85],
    [5400, 0.52],
  ] as const) {
    const mist = ctx.createBiquadFilter()
    mist.type = 'bandpass'
    mist.frequency.value = frequency
    mist.Q.value = 0.42
    const strength = ctx.createGain()
    strength.gain.value = level
    air.connect(mist).connect(strength).connect(rain)
  }
  // The hiss of the blades, flat above the harmonics, fluttering in the wash.
  const hiss = ctx.createGain()
  hiss.gain.value = 0
  const flutter = ctx.createGain()
  flutter.connect(hiss).connect(lowpass)
  for (const [hz, level] of [
    [4000, 1],
    [9000, 0.5],
  ] as const) {
    const band = ctx.createBiquadFilter()
    band.type = 'bandpass'
    band.frequency.value = hz
    band.Q.value = 0.7
    const gain = ctx.createGain()
    gain.gain.value = level
    air.connect(band).connect(gain).connect(flutter)
  }
  const wash = ctx.createOscillator()
  wash.frequency.value = 19
  const depth = ctx.createGain()
  depth.gain.value = 0
  wash.connect(depth).connect(flutter.gain)
  wash.start()
  // No two rotors hold their pitch alike: the same noise, read at another
  // place and pace for each, slowed to a few hertz.
  const wobbles = motors.map((rotor, i) => {
    const source = ctx.createBufferSource()
    source.buffer = buffer
    source.loop = true
    source.playbackRate.value = 0.83 + 0.11 * i
    const slow = ctx.createBiquadFilter()
    slow.type = 'lowpass'
    slow.frequency.value = 3
    const cents = ctx.createGain()
    cents.gain.value = 0
    source.connect(slow).connect(cents).connect(rotor.detune)
    source.start(0, 0.5 * i)
    return cents
  })

  function strike(s: Rotors) {
    const time = ctx.currentTime
    const leaves = s.material === 1
    const wood = s.material === 2
    const cloth = s.material === 4
    const metal = s.material === 5
    const duration = leaves ? 0.3 : cloth ? 0.08 : metal ? 0.32 : wood ? 0.135 : 0.2
    const sample = ctx.createBufferSource()
    sample.buffer = buffer
    const body = ctx.createBiquadFilter()
    body.type = leaves ? 'highpass' : 'lowpass'
    body.frequency.value = leaves ? 1030 : cloth ? 340 : metal ? 3870 : wood ? 1390 : 490
    const tap = ctx.createGain()
    tap.gain.setValueAtTime(0, time)
    tap.gain.linearRampToValueAtTime(
      (leaves || cloth ? 0.24 : metal ? 0.47 : 0.74) * s.impact,
      time + (leaves ? 0.03 : 0.004),
    )
    tap.gain.exponentialRampToValueAtTime(0.0001, time + duration)
    sample.connect(body).connect(tap).connect(lowpass)
    sample.start(time, Math.random(), duration)
    if (leaves || cloth) return
    const tone = ctx.createOscillator()
    const resonance = ctx.createGain()
    resonance.gain.value = 0.4
    tone.frequency.setValueAtTime(metal ? 815 : wood ? 197 : 117, time)
    tone.frequency.exponentialRampToValueAtTime(metal ? 793 : wood ? 93 : 52, time + duration)
    tone.connect(resonance).connect(tap)
    tone.start(time)
    tone.stop(time + duration)
  }

  let previous: Rotors | undefined
  return {
    update(s: Rotors) {
      const now = ctx.currentTime
      const { pitches, pan, volume: gain, motors: power, filter, air, room: echo, ...noisy } = mix(s)
      hiss.gain.setTargetAtTime(noisy.hiss, now, noisy.hiss ? 0.028 : 0.095)
      depth.gain.setTargetAtTime(0.6 * noisy.wash, now, 0.05)
      for (const cents of wobbles) cents.gain.setTargetAtTime(noisy.wobble, now, 0.05)
      volume.gain.setTargetAtTime(gain, now, 0.024)
      stereo?.pan.setTargetAtTime(pan, now, 0.06)
      bank.gain.setTargetAtTime(power, now, power ? 0.028 : 0.095)
      for (const [i, rotor] of motors.entries()) {
        rotor.frequency.setTargetAtTime(pitches[i] ?? 0, now, power ? 0.021 : 0.12)
      }
      wall.frequency.setTargetAtTime(noisy.cutoff, now, 0.04)
      if (
        !previous ||
        previous.epoch !== s.epoch ||
        previous.inside !== s.inside ||
        previous.interior !== s.interior ||
        previous.acoustics?.[0] !== s.acoustics?.[0]
      )
        bounce.delayTime.setValueAtTime(noisy.delay, now)
      room.gain.setTargetAtTime(echo, now, 0.028)
      rain.gain.setTargetAtTime(noisy.rain, now, 0.06)
      lowpass.frequency.setTargetAtTime(filter, now, 0.045)
      rush.gain.setTargetAtTime(air, now, 0.04)
      wind.frequency.setTargetAtTime(270 + 610 * s.air, now, 0.045)
      // Landing can sound without adding a collision. Play each impulse once,
      // including when several samples cover the same decaying envelope.
      if (
        s.impact > 0.015 &&
        (!previous ||
          previous.epoch !== s.epoch ||
          previous.contacts !== s.contacts ||
          previous.material !== s.material ||
          s.impact > previous.impact + 0.04)
      )
        strike(s)
      previous = s
    },
    /** `tau` is the time constant of the fade; four of them are silence. */
    quiet(tau = 0.008) {
      volume.gain.setTargetAtTime(0, ctx.currentTime, tau)
      rain.gain.setTargetAtTime(0, ctx.currentTime, tau)
    },
  }
}

/** The graph survives a pause. A later real flight, loss of the link or clip
 * never inherits its context. Autoplay may require a local user gesture. */
export function FlightSound() {
  const state = useSlice('rotors')
  const raining = practiceSky.value === 'rain'
  // The end of a flight fades out; a pause cuts at once.
  const paused = !!useSlice('practice')?.paused
  const output = useRef<ReturnType<typeof speaker> | null>(null)
  useEffect(() => {
    if (state && !output.current && typeof AudioContext !== 'undefined') {
      try {
        output.current = speaker()
      } catch {
        // A system without a sound device can still fly.
        return
      }
    }
    output.current?.apply(state && raining ? { ...state, raining } : state, paused)
  }, [state, paused, raining])
  useEffect(
    () => () => {
      output.current?.close()
      output.current = null
      // Unlike a static settings panel, a new flight must not briefly play
      // the last impact or motor speed from the previous subscription.
      setSlice('rotors', null)
    },
    [],
  )
  return null
}

export function speaker() {
  const ctx = new AudioContext({ latencyHint: 'interactive' })
  const graph = rotorGraph(ctx)
  let playing = false
  let timer: ReturnType<typeof setTimeout> | undefined
  const wake = () => {
    if (playing && ctx.state !== 'running' && !document.hidden) void ctx.resume().catch(() => {})
  }
  // A cut also overtakes a slow fade already on its way.
  const pause = (slow = false) => {
    if (slow && !playing) return
    playing = false
    clearTimeout(timer)
    graph.quiet(slow ? 0.06 : undefined)
    timer = setTimeout(
      () => {
        if (!playing && ctx.state === 'running') void ctx.suspend().catch(() => {})
      },
      slow ? 300 : 60,
    )
  }
  const cut = () => pause()
  const visibility = () => {
    if (document.hidden) pause()
  }
  window.addEventListener('keydown', wake, true)
  window.addEventListener('pointerdown', wake, true)
  window.addEventListener('blur', cut)
  document.addEventListener('visibilitychange', visibility)
  return {
    apply(state?: Rotors | null, paused = false) {
      if (!state || document.hidden) return pause(!paused && !document.hidden)
      if (!playing) {
        clearTimeout(timer)
        playing = true
      }
      // Every sample: one may arrive while a suspend is still on its way.
      wake()
      graph.update(state)
    },
    close() {
      window.removeEventListener('keydown', wake, true)
      window.removeEventListener('pointerdown', wake, true)
      window.removeEventListener('blur', cut)
      document.removeEventListener('visibilitychange', visibility)
      clearTimeout(timer)
      playing = false
      graph.quiet()
      void ctx.close().catch(() => {})
    },
  }
}
