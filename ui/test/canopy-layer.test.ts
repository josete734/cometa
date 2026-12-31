import type { CustomRenderMethodInput, Map as MapLibreMap } from 'maplibre-gl'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { type Crown, canopyLayer } from '../src/maps/canopy-layer'
import { cross, dot } from '../src/world/math'
import type { Vec } from '../src/world/types'

vi.mock('../src/bridge/client', () => ({ linked: {}, onBinary: vi.fn(), post: vi.fn() }))
vi.mock(import('../src/world/materials'), async (original) => ({
  ...(await original()),
  crownSprays: () => ({}) as HTMLCanvasElement,
}))
afterEach(() => vi.restoreAllMocks())

// A made up place in the ocean, and metres around it.
const HOME = [-30, 40] as const
const METRE = 1 / (2 * Math.PI * 6371008.8 * Math.cos((HOME[1] * Math.PI) / 180))
const mercator = ([lon, lat]: readonly [number, number]) =>
  [0.5 + lon / 360, 0.5 - Math.log(Math.tan(Math.PI / 4 + (lat * Math.PI) / 360)) / (2 * Math.PI)] as const
const place = (east: number, north: number): Crown['at'] => {
  const [x, y] = mercator(HOME)
  const turn = Math.PI * (1 - 2 * (y - north * METRE))
  return [(x + east * METRE - 0.5) * 360, (Math.atan(Math.sinh(turn)) * 180) / Math.PI]
}
const crown = (east: number, north: number, more: Partial<Crown> = {}): Crown => ({
  at: place(east, north),
  ground: 0,
  height: 8,
  radius: 3,
  seed: 1,
  ...more,
})

/** What MapLibre hands to a layer with its lens there. One unit of depth is one metre. */
function frame(eye: Vec, bearing = 0, pitch = 80) {
  const [b, p] = [(bearing * Math.PI) / 180, (pitch * Math.PI) / 180]
  const ahead: Vec = [Math.sin(b) * Math.sin(p), Math.cos(b) * Math.sin(p), -Math.cos(p)]
  const right: Vec = [Math.cos(b), -Math.sin(b), 0]
  const rows = [
    right.map((v) => 1.2 * v) as Vec,
    cross(right, ahead).map((v) => 1.92 * v) as Vec,
    ahead,
    ahead,
  ]
  const [x, y] = mercator(HOME)
  const mainMatrix = new Array<number>(16).fill(0)
  const modelViewProjectionMatrix = new Array<number>(16).fill(0)
  rows.forEach((row, i) => {
    const [u, v] = [row[0] / METRE, -row[1] / METRE]
    mainMatrix[i] = u
    mainMatrix[4 + i] = v
    mainMatrix[12 + i] = -dot(row, eye) - u * x - v * y
    modelViewProjectionMatrix[8 + i] = row[2]
  })
  return { defaultProjectionData: { mainMatrix }, modelViewProjectionMatrix, nearZ: 0.5 }
}

/** A graphics card that only keeps count. */
function card(compiles: boolean, compiling: { left: number }) {
  const alive = new Set<unknown>()
  const parts = new Map<unknown, unknown[]>()
  const uniforms = new Map<string, ArrayLike<number>>()
  const seen = { trees: [] as number[][], meshes: [] as [first: number, count: number][] }
  let first = 0
  const own: Record<string, (...a: never[]) => unknown> = {
    getShaderParameter: () => compiles,
    getShaderInfoLog: () => 'refused',
    getProgramParameter: (_: object, what: string) => what !== 'COMPLETION' || compiling.left-- <= 0,
    attachShader: (program: object, part: object) =>
      parts.set(program, [...(parts.get(program) ?? []), part]),
    getAttachedShaders: (program: object) => parts.get(program),
    getUniformLocation: (_: object, name: string) => name,
    getExtension: (name: string) =>
      name === 'KHR_parallel_shader_compile' ? { COMPLETION_STATUS_KHR: 'COMPLETION' } : null,
    uniformMatrix4fv: (name: string, _: boolean, value: Float32Array) => uniforms.set(name, value),
    bufferData(_: string, data: Float32Array, use: string) {
      if (use !== 'STREAM_DRAW') return
      seen.meshes = []
      seen.trees = Array.from({ length: data.length / 8 }, (_, i) => [...data.subarray(i * 8, i * 8 + 8)])
    },
    vertexAttribPointer(index: number, _s: number, _k: string, _n: boolean, _t: number, at: number) {
      if (index === 4) first = at / 32
    },
    drawElementsInstanced: (_m: string, _c: number, _k: string, _o: number, count: number) =>
      seen.meshes.push([first, count]),
  }
  const gl = new Proxy(own, {
    get(_, name: string) {
      if (name in own) return own[name]
      if (name.startsWith('create')) {
        return () => {
          const made = {}
          alive.add(made)
          return made
        }
      }
      if (name.startsWith('delete')) return (made: unknown) => alive.delete(made)
      return /^[A-Z]/.test(name) ? name : () => undefined
    },
  }) as unknown as WebGL2RenderingContext
  return { gl, alive, uniforms, seen }
}

function stage({ raised = false, compiles = true, frames = 0 } = {}) {
  const layer = canopyLayer()
  const screen = card(compiles, { left: frames })
  const relief = { raised }
  const triggerRepaint = vi.fn()
  const owner = {
    getTerrain: () => (relief.raised ? {} : null),
    getLight: () => ({ position: [1.5, 205, 43] }),
    triggerRepaint,
  } as unknown as MapLibreMap
  layer.onAdd(owner)
  /** What was sent to draw in this frame: east, north, foot, height, radius, roll, opacity, metres away. */
  const draw = (args = frame([0, -20, 6])) => {
    screen.seen.trees = []
    layer.render(screen.gl, args as unknown as CustomRenderMethodInput)
    return screen.seen.trees
  }
  return { layer, owner, relief, triggerRepaint, draw, ...screen }
}

describe('scenery trees over the photo', () => {
  it('stand where the map puts their coordinates, to a tenth of a pixel, at street zoom', () => {
    const { layer, draw, uniforms } = stage({ raised: true })
    // Three metres from the lens, and far from the first tree, which is where the numbers start.
    const near = crown(170, 0, { ground: 655, height: 0.5, radius: 0.2 })
    layer.setCrowns([crown(0, 0, { ground: 650 }), near])
    const args = frame([170, -3, 656.7], 7, 84)
    const [east, north, foot] = draw(args).at(-1) as unknown as Vec
    const m = uniforms.get('u_matrix') as Float32Array
    const [x, y] = mercator(near.at)
    const f = Math.fround
    const { mainMatrix: main } = args.defaultProjectionData
    // As the shader adds it, in single precision, and as MapLibre does it, in doubles.
    const both = (i: number) => {
      const ours = (c: number) => m[c * 4 + i] as number
      const theirs = (c: number) => main[c * 4 + i] as number
      const rise = args.modelViewProjectionMatrix[8 + i] as number
      return [
        f(f(f(f(ours(0) * east) + f(ours(1) * north)) + f(ours(2) * foot)) + ours(3)),
        theirs(0) * x + theirs(1) * y + rise * 655 + theirs(3),
      ] as const
    }
    const [right, up, depth] = [both(0), both(1), both(3)]
    expect(depth[1]).toBeGreaterThan(2)
    expect(depth[1]).toBeLessThan(4)
    expect(Math.abs(right[0] / depth[0] - right[1] / depth[1]) * 1280).toBeLessThan(0.1)
    expect(Math.abs(up[0] / depth[0] - up[1] / depth[1]) * 800).toBeLessThan(0.1)
  })

  it('stand on the relief while there is one, and at zero on a flat map', () => {
    const { layer, relief, draw } = stage()
    layer.setCrowns([crown(0, 0, { ground: 12 })])
    expect(draw()[0]?.[2]).toBe(0)
    relief.raised = true
    expect(draw(frame([0, -20, 18]))[0]?.[2]).toBe(12)
  })

  it('go from back to front, each mesh with its own, and none behind the lens or beyond reach', () => {
    const { layer, draw, seen } = stage()
    layer.setCrowns([10, 184, 60, -60, 172.5, 100, 190].map((north) => crown(0, north)))
    const trees = draw(frame([0, 0, 6]))
    const rounded = (k: number) => trees.map((t) => Math.round((t[k] as number) * 10) / 10)
    expect(rounded(1)).toEqual([174, 162.5, 90, 50, 0])
    // Whole up to 160 m, half as tall and as wide halfway to 185 m.
    expect(rounded(3)).toEqual([0.3, 4, 8, 8, 8])
    expect(rounded(4)).toEqual([0.1, 1.5, 3, 3, 3])
    // At 60 m a tree is changing from one mesh to the other, and is in both.
    expect(seen.meshes).toEqual([
      [0, 4],
      [3, 2],
    ])
  })

  it('fade before the near plane cuts them open', () => {
    const { layer, draw } = stage()
    layer.setCrowns([crown(0, 0)])
    const at = (metres: number) => draw(frame([0, -metres, 5], 0, 90))[0]?.[6]
    expect(at(12)).toBe(1)
    expect(at(5)).toBeCloseTo(0.5, 5)
    expect(at(3)).toBeUndefined()
  })

  it('have no twins, whether seeds are consecutive or picked by their own bits', () => {
    const { layer, draw } = stage()
    const every = Array.from({ length: 200 }, (_, i) => i)
    const picked = Array.from({ length: 200000 }, (_, i) => i).filter(
      (i) => Math.imul(i, 0x9e3779b1) >>> 0 > 0.999 * 2 ** 32,
    )
    for (const seeds of [every, picked]) {
      layer.setCrowns(seeds.map((seed, i) => crown((i % 15) - 7, 20 + i / 15, { seed })))
      const rolls = draw().map((t) => t[5] as number)
      expect(rolls).toHaveLength(seeds.length)
      expect(new Set(rolls).size).toBe(seeds.length)
      const mean = rolls.reduce((a, b) => a + b, 0) / rolls.length
      expect(Math.abs(mean - 0.5)).toBeLessThan(0.1)
      expect(Math.max(...rolls) - Math.min(...rolls)).toBeGreaterThan(0.9)
    }
  })

  it('leave nothing on the graphics card, and can be planted again', () => {
    const { layer, owner, draw, alive } = stage()
    layer.setCrowns([crown(0, 0)])
    expect(alive.size).toBe(0)
    draw()
    const held = alive.size
    draw()
    expect(alive.size).toBe(held)
    layer.onRemove()
    expect(held).toBeGreaterThan(0)
    expect(alive.size).toBe(0)
    layer.onAdd(owner)
    expect(draw()).toHaveLength(1)
    expect(alive.size).toBe(held)
  })

  it('wait for their shaders a frame at a time, and then ask for no more', () => {
    const { layer, draw, seen, triggerRepaint } = stage({ frames: 2 })
    layer.setCrowns([crown(0, 0)])
    triggerRepaint.mockClear()
    expect([draw().length, draw().length, draw().length]).toEqual([0, 0, 1])
    expect(seen.meshes).toHaveLength(1)
    draw()
    expect(triggerRepaint).toHaveBeenCalledTimes(2)
  })

  it('stay out of the way for good if the graphics card refuses them', () => {
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => {})
    const { layer, draw, seen, triggerRepaint } = stage({ compiles: false })
    layer.setCrowns([crown(0, 0)])
    draw()
    layer.setCrowns([crown(0, 1)])
    draw()
    expect(warn).toHaveBeenCalledOnce()
    expect(seen.meshes).toEqual([])
    // Only the two that `setCrowns` asks for: a frame that fails does not ask for another.
    expect(triggerRepaint).toHaveBeenCalledTimes(2)
  })

  it('skip what is not a tree, and repaint once for all of them', () => {
    const { layer, draw, triggerRepaint } = stage()
    layer.setCrowns([
      crown(0, 0, { ground: Number.NaN }),
      crown(0, 0, { height: 0 }),
      crown(0, 0, { radius: -1 }),
      { ...crown(0, 0), at: [Number.NaN, 40] },
      crown(0, 5),
    ])
    expect(triggerRepaint).toHaveBeenCalledOnce()
    expect(draw()).toHaveLength(1)
  })
})
