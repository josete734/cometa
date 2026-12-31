import { describe, expect, it } from 'vitest'
import { AIRFRAME_STRIDE, airframe, MOTOR_ORDER } from '../src/world/airframe'
import { canopy, groundDetail } from '../src/world/materials'
import {
  cross,
  dot,
  governor,
  groundHeight,
  pictureSize,
  project,
  rehearsalScale,
  sameFrame,
  skyView,
  sortTrees,
  steady,
  terrainOffset,
  terrainTiles,
  viewProjection,
} from '../src/world/math'
import { aircraftBasis, airframeSize, observerCamera } from '../src/world/observer'
import { treeMesh } from '../src/world/trees'
import type { Pose, Vec, WorkshopBox } from '../src/world/types'
import { FACE_STRIDE, furnish, workshopMesh } from '../src/world/workshop'
import cases from './camera.json'

const pose = (at: Vec, f: Vec = [0, 1, 0]): Pose => ({
  at,
  f,
  r: [1, 0, 0],
  u: [0, 0, 1],
  tan: 1,
  drone: at,
  walker: null,
})

describe('the camera of the scene', () => {
  it('retains shared peaks, culls behind the lens and follows the camera off a tile edge', () => {
    const heights = new Float32Array(129 * 129)
    heights[64 * 129 + 64] = 100
    const select = terrainTiles({ nx: 129, ny: 129, west: -128, south: -128, cell: 2, heights }, 128)
    const seen = (p: Pose) => {
      const tiles = select(viewProjection(p, 16 / 9), p.at)
      const list = []
      for (let k = 0; k < tiles.length; k += 2) list.push([tiles[k], tiles[k + 1]])
      return list
    }
    const a = seen(pose([0, -48, 102]))
    expect(a).toContainEqual([64, 64])
    expect(a).toContainEqual([-64, 64])
    expect(a).not.toContainEqual([-64, -192])
    expect(a).not.toContainEqual([192, 64])
    const b = seen(pose([880, 0, 3]))
    expect(b).toContainEqual([832, 64])
    expect(b).not.toContainEqual([-64, 64])
    expect(new Set(b.map(String)).size).toBe(b.length)
  })

  it('puts the points of the core where the core does, to the pixel', () => {
    for (const { pose: camera, point, x, y } of cases) {
      const [px, py] = project(camera as Parameters<typeof project>[0], point as Vec, 16 / 9) ?? [-1, -1]
      expect(px * 960).toBeCloseTo(x * 960, 0)
      expect(py * 540).toBeCloseTo(y * 540, 0)
    }
  })

  it('has nothing behind it', () => {
    expect(project(pose([0, 0, 1]), [0, -5, 1], 16 / 9)).toBeNull()
  })

  it('distinguishes visible changes from updates to the controller sequence', () => {
    const a = pose([0, 0, 1])
    const b = pose([0, 0, 1])
    expect(sameFrame(null, b)).toBe(false)
    expect(sameFrame(a, { ...b, seq: 10, gesture: 3 })).toBe(true)
    expect(sameFrame(a, { ...b, epoch: 2 })).toBe(false)
    expect(sameFrame(a, { ...b, time: 0.05 })).toBe(false)
    expect(sameFrame(a, { ...b, preflight: 0.1 })).toBe(false)
    expect(sameFrame(a, { ...b, wind: true })).toBe(false)
    const grey = skyView(a, 'salina', 'front')
    expect(sameFrame(a, grey)).toBe(false)
    expect(sameFrame(grey, skyView(a, 'salina', 'mist'))).toBe(false)
    expect(skyView(grey, 'salina')).toBe(grey)
    expect(skyView(a, 'woods', 'mist')).toBe(a)
    expect(skyView({ ...a, workshop: true }, 'alba', 'front').sky).toBeUndefined()
    expect(a.sky).toBeUndefined()
    expect(sameFrame(a, { ...b, workshop: true })).toBe(false)
    expect(
      sameFrame({ ...a, workshop: true, interior: 'loft' }, { ...b, workshop: true, interior: 'museum' }),
    ).toBe(false)
    expect(sameFrame(a, { ...b, walker: [1, 2, 0, 4] })).toBe(false)
    expect(sameFrame(a, { ...b, at: [0, 0.001, 1] })).toBe(false)
  })

  it('can see the floor from the 22 mm lens of a landed whoop', () => {
    const camera: Pose = { ...pose([0, 0, 0.022], [0, 0, -1]), u: [0, 1, 0] }
    for (const indoor of [false, true]) {
      const m = viewProjection(camera, 16 / 9, indoor)
      const clip = (m[14] as number) / (m[15] as number)
      expect(clip).toBeGreaterThan(-1)
      expect(clip).toBeLessThan(1)
    }
  })
})

describe('the clock of the picture', () => {
  /** A drone that goes east at 8 m/s and turns, `ms` after it took off. */
  const flown = (ms: number, more: Partial<Pose> = {}): Pose => {
    const [s, c] = [Math.sin(ms / 1000), Math.cos(ms / 1000)]
    return { ...pose([0.008 * ms, 0, 3], [s, c, 0]), r: [c, -s, 0], time: ms / 1000, ...more }
  }

  it('moves the flight evenly on any screen, whatever the core and the link are late', () => {
    for (const hz of [59.94, 60, 72, 75, 120, 144]) {
      const flight = steady()
      const seen: Pose[] = []
      for (let turn = 0, now = 0; now < 20_000; now += 1000 / hz) {
        for (; ; turn++) {
          const told = turn * 16.667 + ((turn * 7) % 5)
          const heard = told + 1 + ((turn * 3) % 4)
          if (heard > now) break
          flight.hear(flown(told), heard)
        }
        const picture = flight.at(now)
        if (!picture || now < 1000) continue
        const late = now - picture.at[0] / 0.008
        expect(late, `${hz} Hz`).toBeGreaterThan(0)
        expect(late, `${hz} Hz`).toBeLessThan(26)
        expect(dot(cross(picture.r, picture.f), picture.u)).toBeCloseTo(1, 9)
        seen.push(picture)
      }
      const uneven = seen
        .slice(1)
        .map((picture, i) => Math.abs((picture.at[0] - (seen[i] as Pose).at[0]) / 0.008 - 1000 / hz))
        .sort((a, b) => b - a)
      // Milliseconds: never still nor backwards, and one picture in 50 a little off. Drawn from
      // the newest pose, one in six comes out twice.
      expect(uneven[0], `${hz} Hz`).toBeLessThan(1000 / hz)
      expect(uneven[Math.ceil(uneven.length / 50)], `${hz} Hz`).toBeLessThan(0.5)
    }
  })

  it('never joins two flights or the two sides of a pause, nor goes ahead of the core', () => {
    const flight = steady()
    expect(flight.at(0)).toBeNull()
    const last = flown(48)
    for (const pose of [flown(0), flown(16), flown(32), last]) {
      const now = 1000 * (pose.time ?? 0)
      flight.hear(pose, now)
      flight.at(now)
    }
    expect(flight.at(5000)).toBe(last)
    const resumed = flown(64)
    flight.hear(resumed, 6000)
    expect(flight.at(6001)).toBe(resumed)
    const restarted = flown(0, { epoch: 2 })
    flight.hear(restarted, 6016)
    expect(flight.at(6017)).toBe(restarted)
    flight.hear(null, 6033)
    expect(flight.at(6034)).toBeNull()
  })

  it('turns the drone the short way and does not halve a somersault', () => {
    const watched = (ms: number, angles: Vec) =>
      flown(ms, { observer: { eye: [0, -3, 2], angles, whoop: true, floor: 0, shafts: [1, 1, 1, 1] } })
    const half = (from: Vec, to: Vec) => {
      const flight = steady()
      flight.hear(watched(0, from), 0)
      flight.at(8)
      flight.hear(watched(16, to), 16)
      return flight.at(16)?.observer?.angles.map(Math.round)
    }
    expect(half([350, 10, 0], [10, 20, -30])).toEqual([360, 15, -15])
    expect(half([10, 89, 0], [190, 87, 180])).toEqual([190, 88, 180])
  })
})

describe('the ground pilot', () => {
  const grid = { nx: 2, ny: 2, cell: 5, west: 0, south: 0, heights: new Float32Array(4) }
  const pilot: NonNullable<Pose['observer']> = {
    eye: [0, -2.7, 1.65],
    angles: [0, 0, 0],
    floor: 0,
    whoop: false,
    shafts: [1, 2, 3, 4],
  }
  const observe = (at: Vec, time = 0): Pose => ({ ...pose(at), observer: pilot, time })
  const aspect = 16 / 9

  it('preserves the source camera and redraws only when the pilot can see a change', () => {
    const step = observerCamera(grid, [])
    const input = observe([0, 0, 3])
    const saved = structuredClone(input)
    expect(step(pose([0, 0, 1]), aspect)).toBeNull()
    const shot = step(input, aspect)
    expect(input).toEqual(saved)
    expect(shot?.view.at).toEqual(pilot.eye)
    expect(shot?.view.tan).toBeLessThan(input.tan)
    expect(sameFrame(input, saved)).toBe(true)
    expect(sameFrame(input, { ...saved, observer: null })).toBe(false)
    for (const change of [
      { eye: [1, 0, 1] as Vec },
      { angles: [45, 0, 0] as Vec },
      { whoop: true },
      { floor: 1 },
    ]) {
      expect(sameFrame(input, { ...saved, observer: { ...pilot, ...change } })).toBe(false)
    }
    expect(sameFrame(input, { ...saved, observer: { ...pilot, shafts: [1, 1, 1, 1] } })).toBe(false)
    expect(step({ ...input, observer: null }, aspect)).toBeNull()
    expect(step(input, aspect)).toEqual(shot)
  })

  it('tracks a crossing over the pilot without a singularity, axis flip or runaway zoom', () => {
    const step = observerCamera(grid, [])
    let right: Vec = [1, 0, 0]
    for (let i = 0; i <= 240; i++) {
      const position: Vec = [0, pilot.eye[1] + (90 - i) / 30, 2.92]
      const shot = step(observe(position, i / 60), aspect)
      if (!shot) throw new Error('pilot missing')
      const view = shot.view
      expect(view.at).toEqual(pilot.eye)
      expect(dot(view.r, right)).toBeGreaterThan(0.99)
      expect(dot(view.f, view.r)).toBeCloseTo(0, 8)
      expect(dot(view.u, view.r)).toBeCloseTo(0, 8)
      expect(dot(view.f, view.u)).toBeCloseTo(0, 8)
      expect(dot(view.u, view.u)).toBeCloseTo(1, 8)
      const projected = project(view, position, aspect)
      expect(projected).not.toBeNull()
      for (const value of projected ?? []) expect(Math.abs(value - 0.5)).toBeLessThan(0.225)
      right = view.r
    }
    expect(right[0]).toBeLessThan(-0.99)
    for (const z of [1.65, 3, 0.4]) {
      const overhead = observerCamera(grid, [])(observe([0, -2.7, z]), aspect)
      expect(overhead?.view.f.every(Number.isFinite)).toBe(true)
      expect(overhead?.view.r.every(Number.isFinite)).toBe(true)
    }
  })

  it('uses the core right-forward-up convention and the four shafts independently', () => {
    const [, forward] = aircraftBasis([90, 0, 0])
    expect(forward[0]).toBeCloseTo(1, 10)
    expect(aircraftBasis([0, 30, 0])[1][2]).toBeCloseTo(0.5, 10)
    expect(aircraftBasis([0, 0, 30])[0][2]).toBeCloseTo(-0.5, 10)
    const step = observerCamera(grid, [])
    const start = step(observe([0, 0, 1]), aspect)
    const moving = step(observe([0, 0, 1], 0.05), aspect)
    const paused = step(observe([0, 0, 1], 0.05), aspect)
    expect(moving?.turns).toEqual(paused?.turns)
    expect(moving?.turns[0]).toBeCloseTo(0.02)
    expect(moving?.turns[1]).toBeCloseTo(0.44)
    expect(moving?.turns[2]).toBeCloseTo(0.72)
    expect(moving?.turns[3]).toBeCloseTo(0.63)
    expect(step({ ...observe([0, 0, 1], 0.07), epoch: 2 }, aspect)?.turns).toEqual(start?.turns)
  })

  it('uses the actual gimbal or fixed lens tilt even on a banked airframe', () => {
    const step = observerCamera(grid, [])
    const tilt = (25 * Math.PI) / 180
    const angles: Vec = [238, -23, 38]
    const [, forward, up] = aircraftBasis(angles)
    const f = forward.map((v, i) => v * Math.cos(tilt) + (up[i] ?? 0) * Math.sin(tilt)) as Vec
    const input = observe([0, 0, 1.4])
    const whoop = step({ ...input, f, observer: { ...pilot, whoop: true, angles } }, aspect)
    expect(whoop?.lens[0]).toBeCloseTo(Math.cos(tilt), 8)
    expect(whoop?.lens[1]).toBeCloseTo(Math.sin(tilt), 8)
    const assisted = step({ ...input, observer: { ...pilot, angles: [0, 30, 0] } }, aspect)
    expect(assisted?.lens[1]).toBeCloseTo(-0.5, 8)
    expect(step({ ...input, f: [0, 0, -1] }, aspect)?.lens).toEqual([0, -1])
  })

  it('uses elapsed flight time for spin and zoom, even if the display skips frames', () => {
    const sample = (hz: number) => {
      const step = observerCamera(grid, [])
      step(observe([0, 0, 1.65]), aspect)
      for (let i = 1; i < hz / 2; i++) step(observe([0, 4, 1.65], i / hz), aspect)
      return step(observe([0, 4, 1.65], 0.5), aspect)
    }
    const reference = sample(120)
    for (const rate of [24, 30, 60]) {
      const shot = sample(rate)
      expect(shot?.view.tan).toBeCloseTo(reference?.view.tan ?? 0, 8)
      for (const [i, turn] of (reference?.turns ?? []).entries()) {
        expect(shot?.turns[i]).toBeCloseTo(turn, 8)
      }
    }
  })

  it('puts the skids on the floor and on a table without lifting an aircraft flying under it', () => {
    const step = observerCamera(grid, [[-1, 6, 1.04, 1, 7, 1.16, 3]])
    for (const whoop of [false, true]) {
      const at = (z: number) =>
        step({ ...observe([0, 6.5, z]), workshop: true, observer: { ...pilot, whoop } }, aspect)
      const { bottom, hull } = airframeSize(whoop)
      expect(at(0)?.centre[2]).toBeCloseTo(bottom)
      expect(at(0.6)?.centre[2]).toBeCloseTo(0.6)
      expect(at(1.16 + hull)?.centre[2]).toBeCloseTo(1.16 + bottom)
      expect(at(1.6)?.centre[2]).toBeCloseTo(1.6)
    }
  })

  it('keeps the guards inside each physical hull and fits four separate propeller discs after the opaque mesh', () => {
    expect(MOTOR_ORDER).toEqual([
      [1, -1],
      [1, 1],
      [-1, -1],
      [-1, 1],
    ])
    for (const whoop of [false, true]) {
      const { vertices, indices, opaque } = airframe(whoop)
      const { hull } = airframeSize(whoop)
      const count = vertices.length / AIRFRAME_STRIDE
      expect(vertices.every(Number.isFinite)).toBe(true)
      expect(indices.length - opaque).toBe(24)
      expect(count).toBeLessThan(65535)
      expect(indices.every((index) => index < count)).toBe(true)
      let outermost = 0
      for (let i = 0; i < (count - 16) * AIRFRAME_STRIDE; i += AIRFRAME_STRIDE) {
        outermost = Math.max(outermost, Math.hypot(...vertices.subarray(i, i + 3)))
      }
      expect(outermost).toBeLessThanOrEqual(hull)
      expect(outermost).toBeGreaterThan(hull * 0.94)
    }
  })
})

describe('the scene', () => {
  it('draws near trees in detail, far ones plainly, both in between and none beyond', () => {
    const stand = new Float32Array(
      [10, 0, 90, 0, 150, 0, 400, 0].flatMap((e, i) => (i % 2 ? [] : [e, 0, 0, 5, 2, 0.2, 0, 0])),
    )
    const near = new Float32Array(stand.length)
    const far = new Float32Array(stand.length)
    expect(sortTrees(stand, [0, 0, 2], near, far)).toEqual([2, 2])
    expect([near[0], near[8], far[0], far[8]]).toEqual([10, 90, 90, 150])
  })

  it('reads the ground between the points of the grid and holds its edges', () => {
    const grid = { nx: 2, ny: 2, cell: 10, west: 0, south: 0, heights: new Float32Array([0, 2, 4, 6]) }
    expect(groundHeight(grid, 5, 5)).toBe(3)
    expect(groundHeight(grid, -100, 0)).toBe(0)
    expect(groundHeight(grid, 100, 100)).toBe(6)
  })

  it('subdivides the near terrain on the elevation grid without changing the outside edge', () => {
    const row = Array.from({ length: 161 }, (_, i) => terrainOffset(3 * (i - 80)))
    expect(row[0]).toBe(-240)
    expect(row.at(-1)).toBe(240)
    expect(row[81]).toBe(0.625)
    expect(row.every((x, i) => x > (row[i - 1] ?? -Infinity))).toBe(true)
    for (let x = -240; x <= 240; x += 5) expect(row).toContain(x)
  })

  it('culls hidden trees while keeping crowns that overhang the camera', () => {
    const stand = new Float32Array([-35, -1, 24, 85, 180].flatMap((n) => [0, n, 0, 5, 2, 0.2, 0, 0]))
    const near = new Float32Array(stand.length)
    const far = new Float32Array(stand.length)
    const eye = pose([0, 0, 1.3])
    expect(sortTrees(stand, eye.at, near, far, eye)).toEqual([3, 2])
    expect([near[1], near[9], near[17], far[1], far[9]]).toEqual([-1, 24, 85, 85, 180])
  })

  it('keeps ground detail, trunk shadows and branch geometry in place across restarts', () => {
    expect(groundDetail(32)).toEqual(groundDetail(32))
    const shade = canopy([{ stand: new Float32Array([0, 0, 0, 6, 3, 0.2, 0, 0]), crown: [0.6, 0.4] }], 8, 64)
    const centre = 2 * (32 * 64 + 32)
    expect(shade[centre]).toBeGreaterThan(200)
    expect(shade[centre + 1]).toBeGreaterThan(200)
    expect(shade[centre + 16]).toBeGreaterThan(90)
    expect(shade[centre + 17]).toBeLessThan(1)
    expect(shade[0]).toBe(0)
    for (const kind of [0, 1, 2]) {
      const [near, far] = [treeMesh(kind, true), treeMesh(kind, false)]
      for (const mesh of [near, far]) {
        expect(mesh.verts.every(Number.isFinite)).toBe(true)
        expect(mesh.indices.length % 3).toBe(0)
        expect(mesh.indices.reduce((a, b) => Math.max(a, b))).toBe(mesh.verts.length / 8 - 1)
        // Each spray, by its middle, inside the ball that the drone collides with.
        let reach = 0
        for (let i = 0; mesh.verts[i + 6] === 2; i += 32) {
          const middle = [0, 1, 2].map(
            (k) => ((mesh.verts[i + k] as number) + (mesh.verts[i + 24 + k] as number)) / 2,
          )
          reach = Math.max(reach, Math.hypot(...middle))
        }
        expect(reach).toBeGreaterThan(0.9)
        expect(reach).toBeLessThan(1.1)
      }
      expect(treeMesh(kind, true)).toEqual(near)
    }
  })

  it('rounds cushion seams without holes, reversed faces or growing the collision envelope', () => {
    const shape: WorkshopBox = [-0.4, -0.5, -0.2, 0.4, 0.5, 0.2, 15]
    const room = workshopMesh([shape])
    furnish(room, [shape])
    const point = (k: number) =>
      Array.from(room.vertices.subarray(k * FACE_STRIDE, k * FACE_STRIDE + 3)) as Vec
    const difference = (a: Vec, b: Vec): Vec => [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
    for (let i = 0; i < room.indices.length; i += 3) {
      const [a, b, c] = Array.from(room.indices.slice(i, i + 3), point) as [Vec, Vec, Vec]
      expect(dot(a, cross(difference(b, a), difference(c, a)))).toBeGreaterThan(0)
      expect(a.every((x, j) => Math.abs(x) <= (shape[j + 3] as number) + 1e-6)).toBe(true)
    }
  })

  it('fits a curved opening and folded leaves to the indoor hull after the light bake', () => {
    const boxes: WorkshopBox[] = [
      [0, 3.65, 3.48, 0.05, 4.07, 3.51, 30],
      [-0.385, 1, 0.407, 0.385, 1.77, 1.42, 32],
    ]
    const room = workshopMesh(boxes)
    const shade = room.shade
    furnish(room, boxes)
    expect(room.shade).toBe(shade)
    expect(room.vertices.every(Number.isFinite)).toBe(true)
    expect(room.vertices[2]).toBeCloseTo(3.49)
    expect(Math.max(...room.indices)).toBeLessThan(room.vertices.length / FACE_STRIDE)
    expect(room.indices.slice(36).every((i) => i >= 48)).toBe(true)
    for (let i = 48 * FACE_STRIDE; i < room.vertices.length; i += FACE_STRIDE) {
      const [x, y, z] = Array.from(room.vertices.subarray(i, i + 3)) as Vec
      if (Math.abs(x) > 0.3851 || y < 0.9999 || y > 1.7701 || z < 0.4069 || z > 1.4201)
        throw Error('Foliage outside planter')
    }
  })

  it('builds outward faces on every solid and darkens the floor where they meet', () => {
    const room = workshopMesh([
      [-6, -4, -0.1, 6, 12, 0, 0],
      [-6, -4, 0, -5.9, 12, 4, 1],
      [-5.9, -3, 1, -5.84, 3, 3, 8],
      [-5.9, 5, 1, -5.84, 11, 3, 8],
    ])
    expect(Array.from(room.windows)).toEqual([-3, 1, 3, 3, 5, 1, 11, 3])
    expect(room.indices).toHaveLength(4 * 6 * 6)
    expect(room.vertices).toHaveLength(4 * 6 * 4 * FACE_STRIDE)
    expect(room.shade).toHaveLength(room.width * room.height)
    const point = (index: number, offset = 0): Vec => {
      const start = index * FACE_STRIDE + offset
      return Array.from(room.vertices.subarray(start, start + 3)) as Vec
    }
    const minus = (a: Vec, b: Vec): Vec => [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
    for (let i = 0; i < room.indices.length; i += 3) {
      const first = room.indices[i] as number
      const a = point(first)
      const b = point(room.indices[i + 1] as number)
      const c = point(room.indices[i + 2] as number)
      expect(dot(cross(minus(b, a), minus(c, a)), point(first, 3))).toBeGreaterThan(0)
    }
    const floor = 5 * 4 * FACE_STRIDE
    const u = Math.floor(room.vertices[floor + 11] as number)
    const v = Math.floor(room.vertices[floor + 12] as number)
    expect(room.shade[v * room.width + u]).toBeLessThan(95)
    expect(room.shade[v * room.width + u + 70]).toBe(255)
  })

  it('draws the pixels of the screen, scaled by the quality, up to 1080p', () => {
    expect(pictureSize(800, 450, 2, 1)).toEqual([1600, 900])
    expect(pictureSize(800, 450, 2, 0.5)).toEqual([800, 450])
    expect(pictureSize(1600, 900, 2, 1)).toEqual([1920, 1080])
    expect(pictureSize(1920, 1080, 2, 1, true)).toEqual([3840, 2160])
    expect(pictureSize(7680, 4320, 1, 1, true)).toEqual([3840, 2160])
    expect(pictureSize(3840, 2160, 1, 0.5, true)).toEqual([1920, 1080])
    expect(pictureSize(7680, 4320, 1, 0.5, true)).toEqual([1920, 1080])
    expect(pictureSize(0, 0, 2, 1)).toEqual([320, 180])
  })

  it('protects rehearsal cadence, resolves a hold in UHD once and resumes at its moving budget', () => {
    const scale = rehearsalScale()
    const rest = 1000 / 30
    // The first timestamp starts the clock. Two full windows follow.
    for (let i = 0; i <= 48; i++) expect(scale(i * rest, i / 30, rest)).toBe(1)
    let moving = 1
    for (let i = 1; i <= 24; i++) moving = scale(48 * rest + i * 50, 48 / 30 + i / 20, rest)
    const stop = 48 * rest + 1200
    const time = 48 / 30 + 1.2
    expect(moving).toBeLessThan(1)
    expect(scale(stop + 50, time, rest)).toBe(moving)
    expect(scale(stop + 200, time, rest)).toBe(1)
    expect(scale(stop + 2000, time, rest)).toBe(1)
    expect(scale(stop + 2040, time + 0.04, rest)).toBe(moving)
    expect(scale(stop + 2060, 0.2, rest)).toBe(moving)
    expect(scale(stop + 9000, 0.25, rest)).toBe(moving)
    expect(scale(stop + 9060, 0.3, 16)).toBe(1)
  })

  it('lowers the resolution of a slow computer and raises it back only after a while', () => {
    const adapt = governor()
    const run = (ms: number, frames: number) =>
      Array.from({ length: frames }, () => adapt(ms)).at(-1) as number
    expect(run(16.7, 900)).toBe(1)
    const low = run(33, 90)
    expect(low).toBeLessThan(1)
    expect(run(16.7, 90 * 10)).toBe(low)
    expect(run(16.7, 90 * 30)).toBe(1)
    expect(run(50, 900)).toBe(0.5)
  })
})
