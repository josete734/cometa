import { type InstrumentFrame, PracticeRecorder } from '../bench/practice-log'
import type { Place } from '../map/MapView'
import type { Volumes } from './Footprints'
import type { BlockHit } from './flyby-blocks'
import type { CameraPose, Coverage } from './flyby-camera'
import type { UrbanReader } from './urban-input'
import { type Boundary, type UrbanOrigin, urbanStep } from './urban-scene'

type Reason = Exclude<Boundary, 'loading'> | 'timeout' | 'lost'
export type Stage = 'loading' | 'ready' | 'active' | 'paused' | 'stopped'

export interface UrbanView {
  stage: Stage
  eye: CameraPose
  frame?: InstrumentFrame
  reason?: Reason
  hit?: BlockHit
  partial: boolean
  distance: number
  peak: number
  /** Consecutive and longest hover at the launch point, in simulated seconds. */
  hover: { current: number; best: number }
  trail: Place[]
}

type Reply = { run: number; seq: number; frame: InstrumentFrame }
type Request = (args: Record<string, unknown>) => Promise<Reply | null>
interface Context {
  volumes: () => Volumes | null
  drawn?: () => boolean
  ready: () => boolean
  controls: UrbanReader
  send: Request
  render: (view: UrbanView) => void
}

function sound(frame: InstrumentFrame | undefined, t: number, previous = 0) {
  return (
    !!frame &&
    [
      frame.t,
      frame.east,
      frame.north,
      frame.up,
      frame.yaw,
      frame.pitch,
      frame.roll,
      frame.gx,
      frame.gy,
      frame.gz,
      frame.gas,
      frame.throttle,
      frame.voltage,
      frame.steady,
      frame.soc,
      frame.speed,
      frame.climb,
    ].every(Number.isFinite) &&
    (frame.ended ? frame.t > previous && frame.t <= t + 1e-6 : Math.abs(frame.t - t) < 1e-6) &&
    frame.soc >= 0 &&
    frame.soc <= 100 &&
    frame.ended === frame.soc <= 3 &&
    Array.isArray(frame.rc) &&
    frame.rc.length === 4 &&
    frame.rc.every((value) => Number.isFinite(value) && Math.abs(value) <= 1) &&
    frame.rc[1] === frame.gas &&
    frame.gas >= 0 &&
    frame.gas <= 1 &&
    frame.throttle >= 0 &&
    frame.throttle <= 1
  )
}

// The HUD and the timer use the same test. Give speed priority, so a pilot
// brakes before correcting position. Height is relative to the starting point.
export function hoverCorrection(frame: InstrumentFrame, height: number) {
  if (Math.abs(frame.climb) > 0.5) return frame.climb > 0 ? 'ascending' : 'descending'
  if (frame.speed < 0 || frame.speed > 1) return 'speed'
  if (Math.abs(frame.up - height) > 0.5) return frame.up > height ? 'high' : 'low'
  if (Math.hypot(frame.east, frame.north) > 1) return 'radius'
  return null
}

/** One request at a time. No timer or input device lives in the core. Even a
 * valid reply stays off screen until the full segment has passed the map test. */
export class UrbanRun {
  private id = 0
  private seq = 0
  private disposed = false
  private animation?: number
  private timeout?: number
  private timer?: number
  private lastTick = 0
  private recording?: PracticeRecorder
  private origin?: UrbanOrigin
  private pending?: InstrumentFrame
  private lastMark = 0
  view: UrbanView

  constructor(
    readonly start: CameraPose,
    readonly raised: boolean,
    readonly angle: boolean,
    private coverage: Coverage,
    private ctx: Context,
  ) {
    this.view = {
      stage: 'loading',
      eye: start,
      distance: 0,
      peak: 0,
      hover: { current: 0, best: 0 },
      trail: [start.at],
      partial: false,
    }
  }

  private show(changes: Partial<UrbanView>) {
    if (this.disposed) return
    this.view = { ...this.view, ...changes }
    this.ctx.render(this.view)
  }

  private close(run: number) {
    if (run) void this.ctx.send({ op: 'close', run }).catch(() => {})
  }

  private retire() {
    window.clearTimeout(this.timeout)
    window.clearTimeout(this.timer)
    if (this.animation != null) cancelAnimationFrame(this.animation)
    this.close(this.id)
    this.id = 0
    this.pending = undefined
    this.recording?.finish(this.angle)
    this.recording = undefined
  }

  dispose() {
    this.disposed = true
    this.retire()
  }

  private stop(reason: Reason, hit?: BlockHit) {
    if (this.disposed || this.view.stage === 'stopped') return
    this.retire()
    this.show({ stage: 'stopped', reason, hit })
  }

  private deadline() {
    this.timeout = window.setTimeout(() => this.stop('lost'), 5000)
  }

  async prepare() {
    this.show({})
    this.deadline()
    try {
      const first = await this.ctx.send({
        op: 'start',
        angle: this.angle,
        yaw: this.start.bearing % 360,
        height: this.start.height,
        revision: this.coverage.revision,
      })
      window.clearTimeout(this.timeout)
      this.timeout = undefined
      if (!first || !Number.isInteger(first.run) || first.run <= 0) return this.stop('lost')
      if (this.disposed || this.view.stage === 'stopped') return this.close(first.run)
      this.id = first.run
      if (first.seq !== 0 || !sound(first.frame, 0)) return this.stop('invalid')
      this.evaluate(first.frame)
    } catch {
      this.stop('lost')
    }
  }

  private evaluate(frame: InstrumentFrame, since = performance.now(), terrainSince?: number) {
    if (!this.id) return
    // A cold download may have a building index before GL has drawn any
    // streets. Don't start the clock over a flat background in that window.
    if (!this.origin && terrainSince == null && this.ctx.drawn && !this.ctx.drawn()) {
      if (performance.now() - since >= 20000) return this.stop('timeout')
      this.timer = window.setTimeout(() => this.evaluate(frame, since), 100)
      return
    }
    const volumes = this.ctx.volumes()
    const origin = this.origin ?? {
      at: this.start.at,
      raised: this.raised,
      ground: this.raised ? (volumes?.ground(this.start.at) ?? 0) : 0,
    }
    const result = urbanStep(origin, this.view.eye, frame, this.coverage, volumes)
    if (result.stop === 'loading') {
      // Terrain may settle without a new footprint event. Do not accumulate
      // elapsed time, repeat a stick command or auto-resume over new terrain.
      const waiting = terrainSince ?? performance.now()
      if (performance.now() - waiting >= (volumes?.pending ? 10000 : 5000)) return this.stop('timeout')
      if (this.view.stage !== 'loading') this.show({ stage: 'loading' })
      this.timer = window.setTimeout(() => this.evaluate(frame, since, waiting), 100)
      return
    }
    if (result.stop) return this.stop(result.stop, result.hit)
    this.origin = origin
    const prev = this.view.frame
    if (!prev) this.recording = new PracticeRecorder(frame)
    else this.recording?.add(frame)
    const segment = prev ? Math.hypot(frame.east - prev.east, frame.north - prev.north) : 0
    const distance = this.view.distance + segment
    const dt = prev ? frame.t - prev.t : 0
    // Both samples must qualify. Also check the distance covered between
    // them so a jump inside the hover area cannot earn time.
    const held =
      prev &&
      dt > 0 &&
      !hoverCorrection(prev, this.start.height) &&
      !hoverCorrection(frame, this.start.height) &&
      segment <= dt + 1e-9 &&
      Math.abs(frame.up - prev.up) <= 0.5 * dt + 1e-9
    const current = held ? this.view.hover.current + dt : 0
    let trail = this.view.trail
    if (distance - this.lastMark >= 1) {
      this.lastMark = distance
      trail = [...trail.slice(-149), result.eye.at]
    }
    const active = this.view.stage === 'active' && this.ctx.ready()
    this.show({
      stage: !prev ? 'ready' : active ? 'active' : 'paused',
      eye: result.eye,
      frame,
      partial: result.partial,
      distance,
      trail,
      peak: Math.max(this.view.peak, frame.speed),
      hover: { current, best: Math.max(this.view.hover.best, current) },
    })
    if (active) this.schedule()
  }

  pause = () => {
    if (this.view.stage !== 'active') return
    if (this.animation != null) cancelAnimationFrame(this.animation)
    this.show({ stage: 'paused' })
  }

  resume = () => {
    if (!this.id || !['ready', 'paused'].includes(this.view.stage) || !this.ctx.ready()) return
    this.lastTick = performance.now()
    this.show({ stage: 'active' })
    if (this.pending) {
      const frame = this.pending
      this.pending = undefined
      this.evaluate(frame)
    } else if (this.timeout == null) this.schedule()
  }

  private schedule() {
    this.animation = requestAnimationFrame(() => void this.tick())
  }

  private async tick() {
    if (this.disposed || this.view.stage !== 'active' || !this.view.frame) return
    const now = performance.now()
    const elapsed = (now - this.lastTick) / 1000
    if (!this.ctx.ready() || elapsed > 0.35) return this.pause()
    // Never issue an input faster than the review can retain it.
    if (elapsed < 0.01) return this.schedule()
    this.lastTick = now
    const dt = Math.min(0.1, elapsed)
    const sticks = this.ctx.controls(dt, this.view.frame.throttle)
    if (!sticks) return this.pause()
    const seq = ++this.seq
    const t = this.view.frame.t + dt
    this.deadline()
    try {
      const reply = await this.ctx.send({ op: 'advance', run: this.id, seq, dt, sticks })
      window.clearTimeout(this.timeout)
      this.timeout = undefined
      if (!this.id) return
      if (reply?.run !== this.id || reply.seq !== seq) return this.stop('lost')
      if (!sound(reply.frame, t, this.view.frame.t)) return this.stop('invalid')
      if (!this.ctx.ready() || performance.now() - now > 350) this.pause()
      if (this.view.stage !== 'active') {
        // A step already submitted on pause belongs to this sequence. Resolve
        // it only on an explicit resume. Closing instead discards it.
        this.pending = reply.frame
        return
      }
      this.evaluate(reply.frame)
    } catch {
      this.stop('lost')
    }
  }
}
