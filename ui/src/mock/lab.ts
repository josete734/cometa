/** Stand-in for the two lab screens. Scripted camera motion and chart
 * signals only. The flight model lives in Rust. */
const MAP = 'maps.meteor'
const LOG = 'blackbox.reference'
const HOVER = 0.255429258

// The map displays the stick and records the post-curve demand separately.
function gas(stick: number) {
  const table = [0, 170, 288, 368, 425, 475, 529, 600, 695, 823, 1000]
  const channel = Math.round(172 + 1640 * stick)
  const us = Math.trunc(Math.fround(Math.fround(channel * Math.fround(0.6247712)) + 881))
  const value = Math.trunc(((Math.min(2000, Math.max(1050, us)) - 1050) * 1000) / 950)
  const i = Math.floor(value / 100)
  const base = table[i] ?? 0
  return (base + Math.trunc(((value % 100) * ((table[i + 1] ?? base) - base)) / 100)) / 1000
}

function initial(up: number, yaw: number, pitch: number, roll: number) {
  return {
    t: 0,
    east: 0,
    north: 0,
    up,
    yaw: (yaw + 360) % 360,
    pitch,
    roll,
    gx: 0,
    gy: 0,
    gz: 0,
    speed: 0,
    climb: 0,
    ended: false,
    throttle: HOVER,
    gas: gas(HOVER),
    rc: [0, gas(HOVER), 0, 0],
    voltage: 4.15,
    steady: 4.15,
    soc: 100,
  }
}

type Frame = ReturnType<typeof initial>
type Step = [dt: number, yaw: number, throttle: number, roll: number, pitch: number]

let generation = 0
let current: { name: string; angle: boolean; seq: number; frame: Frame } | undefined

function instruments(f: Frame) {
  return [f.t, f.roll, f.pitch, f.yaw, f.voltage, f.gx, f.gy, f.gz]
}

function between(x: unknown, min: number, max: number): x is number {
  return typeof x === 'number' && x >= min && x <= max
}

function valid(step: unknown): step is Step {
  if (!Array.isArray(step) || step.length !== 5) return false
  const [dt, yaw, throttle, roll, pitch] = step
  return (
    between(dt, 0, 0.1) &&
    dt > 0 &&
    between(throttle, 0, 1) &&
    [yaw, roll, pitch].every((v) => between(v, -1, 1))
  )
}

function move(f: Frame, [dt, yaw, throttle, roll, pitch]: Step, angle: boolean, log: boolean) {
  f.t += dt
  f.gx = 120 * roll
  f.gy = 120 * pitch
  f.gz = -90 * yaw
  f.roll = angle ? 35 * roll : ((f.roll + f.gx * dt + 540) % 360) - 180
  f.pitch = angle ? -35 * pitch : Math.max(-90, Math.min(90, f.pitch - f.gy * dt))
  f.yaw = (f.yaw - f.gz * dt + 360) % 360
  const rad = (f.yaw * Math.PI) / 180
  f.east += 6 * dt * (pitch * Math.sin(rad) + roll * Math.cos(rad))
  f.north += 6 * dt * (pitch * Math.cos(rad) - roll * Math.sin(rad))
  f.speed = 6 * Math.hypot(roll, pitch)
  if (!log) f.throttle = throttle
  f.gas = log ? throttle : gas(throttle)
  f.rc = [yaw, f.gas, roll, pitch]
  f.climb = 10 * (f.gas - gas(HOVER))
  // The map checks clearance above local terrain. The launch plane can be
  // higher than the drone on a downhill run.
  if (!log) f.up += f.climb * dt
  f.soc = Math.max(0, f.soc - (log ? 0.2 + 0.6 * f.gas : 0.3) * dt)
  f.voltage = 3.15 + f.soc / 100
  f.steady += (f.voltage - f.steady) * (1 - Math.exp(-dt / 3))
  f.ended = f.soc <= 3
}

export function lab(name: string, a: Record<string, unknown>): unknown {
  if (name !== MAP && name !== LOG) return
  const log = name === LOG
  if (a.op === 'start') {
    // The local map fixture in mock/maps.ts only offers revision 1.
    if (!log && a.revision !== 1) return null
    const height = log ? 30 : a.height
    const pitch = log ? a.pitch : 0
    const roll = log ? a.roll : 0
    if (
      typeof a.angle !== 'boolean' ||
      !between(height, 2, 80) ||
      !between(pitch, -90, 90) ||
      !between(roll, -180, 180) ||
      !between(a.yaw, -360, 360)
    )
      return null
    const frame = initial(height, a.yaw, pitch, roll)
    current = { name, angle: a.angle, seq: 0, frame }
    return { run: ++generation, seq: 0, frame: log ? instruments(frame) : { ...frame } }
  }
  if (!current || current.name !== name || a.run !== generation) return null
  if (a.op === 'close') {
    current = undefined
    return null
  }
  const { angle, frame } = current
  if (a.op !== 'advance' || a.seq !== current.seq + 1 || frame.ended) return null
  if (!log) {
    if (!Array.isArray(a.sticks) || a.sticks.length !== 4) return null
    const step = [a.dt, ...a.sticks]
    if (!valid(step)) return null
    move(frame, step, angle, false)
    return { run: generation, seq: ++current.seq, frame: { ...frame } }
  }
  const steps = a.steps
  if (!Array.isArray(steps) || steps.length < 1 || steps.length > 128 || !steps.every(valid)) return null
  const duration = steps.reduce((sum, step) => sum + step[0], 0)
  if (duration > 1.25 || frame.t + duration > 180.000001) return null
  const rows = []
  for (const step of steps) {
    move(frame, step, angle, true)
    rows.push(instruments(frame))
    if (frame.ended) break
  }
  return { run: generation, seq: ++current.seq, rows, ended: frame.ended }
}
