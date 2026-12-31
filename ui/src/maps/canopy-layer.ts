import type { CustomLayerInterface, CustomRenderMethodInput, Map as MapLibreMap } from 'maplibre-gl'
import { shader } from '../bridge/video'
import { crownSprays } from '../world/materials'
import { cross, dot } from '../world/math'
import { treeMesh } from '../world/trees'
import type { Vec } from '../world/types'
import { CANOPY } from './canopy-shaders'

/** Scenery, never an obstacle. Longitude and latitude; metres; an unsigned 32-bit seed. */
export type Crown = {
  at: [number, number]
  /** What `queryTerrainElevation` answers there. On a flat map the ground is at zero whatever it says. */
  ground: number
  height: number
  radius: number
  seed: number
}

/** Metres from the lens: where a tree changes mesh, and where the last ones sink into the photo. */
const SWAP = [55, 80] as const
const EDGE = [160, 185] as const
const CIRCUMFERENCE = 2 * Math.PI * 6371008.8
const RAD = Math.PI / 180
/** Bytes of a vertex, and numbers of a tree. */
const STRIDE = 24
const ROW = 8

type Gl = WebGL2RenderingContext
type Tree = { east: number; north: number; away: number; fade: number; size: number } & Omit<Crown, 'at'>

/** Between 0 and 1. Seeds may be consecutive, or picked by their own bits: neither may make twins. */
function scatter(seed: number) {
  let h = Math.imul(seed ^ (seed >>> 16), 0x85ebca6b)
  h = Math.imul(h ^ (h >>> 13), 0xc2b2ae35)
  return ((h ^ (h >>> 16)) >>> 0) / 2 ** 32
}

const mercator = ([lon, lat]: Crown['at']) =>
  [0.5 + lon / 360, 0.5 - Math.asinh(Math.tan(lat * RAD)) / (2 * Math.PI)] as const

/** The tree of the simulator, with every spray apart from its place so that its size is free,
 * and the wood and the heart ahead of the leaves: their edges blend with what is behind. */
function mesh(near: boolean) {
  const { verts, indices } = treeMesh(0, near)
  const count = verts.length / 8
  const data = new ArrayBuffer(count * STRIDE)
  const places = new Float32Array(data)
  const bytes = new Int8Array(data)
  const vec = (i: number): Vec => [
    verts[i * 8] as number,
    verts[i * 8 + 1] as number,
    verts[i * 8 + 2] as number,
  ]
  const minus = (a: Vec, b: Vec): Vec => [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
  let sprays = 0
  for (let i = 0; i < count; i++) {
    const part = verts[i * 8 + 6] as number
    let middle = vec(i)
    if (part === 2) {
      sprays = i + 1
      const [a, b, c] = [vec(i & ~3), vec((i & ~3) + 1), vec((i & ~3) + 2)]
      const corner = middle
      middle = [(b[0] + c[0]) / 2, (b[1] + c[1]) / 2, (b[2] + c[2]) / 2]
      // The mesh stretches its sprays upwards for a crown wider than tall. Not here.
      const flat = (v: Vec): Vec => [v[0], v[1], v[2] / 1.5]
      const face = cross(flat(minus(b, a)), flat(minus(c, a)))
      const size = Math.hypot(...face)
      bytes.set(
        flat(minus(corner, middle)).map((v) => (v / 0.3) * 127),
        i * STRIDE + 12,
      )
      bytes.set(
        face.map((v) => (v / size) * 127),
        i * STRIDE + 20,
      )
    }
    places.set(middle, (i * STRIDE) / 4)
    for (const k of [0, 1, 2]) bytes[i * STRIDE + 16 + k] = (verts[i * 8 + 3 + k] as number) * 127
    bytes[i * STRIDE + 19] = (verts[i * 8 + 7] as number) * 127
    bytes[i * STRIDE + 23] = part * 63.5
  }
  const leaves = (sprays / 4) * 6
  const order = new Uint16Array(indices.length)
  order.set(indices.subarray(leaves))
  order.set(indices.subarray(0, leaves), indices.length - leaves)
  return { data, order }
}

/** Decorative trees over the photo of a map. If the graphics card refuses them, the map goes on without. */
export function canopyLayer() {
  let map: MapLibreMap | undefined
  let trees: Tree[] = []
  let anchor = { x: 0, y: 0, metre: 1 }
  let rows = new Float32Array(0)
  let grove: ReturnType<typeof plant> | undefined
  let broken = false
  const spent: (() => void)[] = []
  const free = () => {
    for (const drop of spent.splice(0)) drop()
    grove = undefined
  }

  /** Everything on the graphics card. Made inside a frame, where MapLibre puts its own state back. */
  function plant(gl: Gl) {
    const buffer = (target: number, data?: BufferSource) => {
      const made = gl.createBuffer()
      spent.push(() => gl.deleteBuffer(made))
      gl.bindBuffer(target, made)
      if (data) gl.bufferData(target, data, gl.STATIC_DRAW)
      return made
    }
    const parallel = gl.getExtension('KHR_parallel_shader_compile')
    const program = ([vertex, fragment]: readonly [string, string]) => {
      const made = shader(gl, vertex, fragment)
      spent.push(() => gl.deleteProgram(made))
      for (const part of gl.getAttachedShaders(made) ?? []) gl.deleteShader(part)
      const found = new Map<string, WebGLUniformLocation | null>()
      const at = (name: string) => {
        // WebKit asks another process each time.
        if (!found.has(name)) found.set(name, gl.getUniformLocation(made, name))
        return found.get(name) ?? null
      }
      const linked = () => {
        if (parallel && !gl.getProgramParameter(made, parallel.COMPLETION_STATUS_KHR)) return false
        if (gl.getProgramParameter(made, gl.LINK_STATUS)) return true
        throw new Error(gl.getProgramInfoLog(made) ?? 'link')
      }
      return { use: () => gl.useProgram(made), at, linked }
    }
    const tree = program(CANOPY.tree)
    const shade = program(CANOPY.shade)
    const stand = buffer(gl.ARRAY_BUFFER)
    const rack = (fill: () => number) => {
      const vao = gl.createVertexArray()
      spent.push(() => gl.deleteVertexArray(vao))
      gl.bindVertexArray(vao)
      const count = fill()
      for (const index of [4, 5]) {
        gl.enableVertexAttribArray(index)
        gl.vertexAttribDivisor(index, 1)
      }
      return { vao, count }
    }
    const meshes = [false, true].map((near) =>
      rack(() => {
        const { data, order } = mesh(near)
        buffer(gl.ELEMENT_ARRAY_BUFFER, order)
        buffer(gl.ARRAY_BUFFER, data)
        for (const [index, size, kind, at] of [
          [0, 3, gl.FLOAT, 0],
          [1, 3, gl.BYTE, 12],
          [2, 4, gl.BYTE, 16],
          [3, 4, gl.BYTE, 20],
        ] as const) {
          gl.enableVertexAttribArray(index)
          gl.vertexAttribPointer(index, size, kind, true, STRIDE, at)
        }
        return order.length
      }),
    )
    const pool = rack(() => 4)
    const leaves = gl.createTexture()
    spent.push(() => gl.deleteTexture(leaves))
    gl.bindTexture(gl.TEXTURE_2D, leaves)
    gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, true)
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, gl.RGBA, gl.UNSIGNED_BYTE, crownSprays())
    gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, false)
    gl.generateMipmap(gl.TEXTURE_2D)
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR)
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE)
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE)
    const sharp = gl.getExtension('EXT_texture_filter_anisotropic')
    if (sharp) gl.texParameterf(gl.TEXTURE_2D, sharp.TEXTURE_MAX_ANISOTROPY_EXT, 4)
    return { tree, shade, stand, meshes, pool, leaves, ready: false }
  }

  function draw(gl: Gl, owner: MapLibreMap, args: CustomRenderMethodInput) {
    // Whole coordinates of the world do not fit in the numbers of a shader. The matrix of the
    // map does its large sums here, in doubles, and gives the card metres from the anchor.
    // Heights come from its other matrix, which takes them as the terrain has them.
    const main = args.defaultProjectionData.mainMatrix
    const view = args.modelViewProjectionMatrix
    const m = new Float64Array(16)
    for (let i = 0; i < 4; i++) {
      const [x, y] = [main[i] as number, main[4 + i] as number]
      m[i] = x * anchor.metre
      m[4 + i] = -y * anchor.metre
      m[8 + i] = view[8 + i] as number
      m[12 + i] = x * anchor.x + y * anchor.y + (main[12 + i] as number)
    }
    const row = (i: number): [Vec, number] => [
      [m[i] as number, m[4 + i] as number, m[8 + i] as number],
      m[12 + i] as number,
    ]
    const [[right, dx], [up, dy], [ahead, dw]] = [row(0), row(1), row(3)]
    // The lens is where all three are zero.
    const planes = [cross(up, ahead), cross(ahead, right), cross(right, up)] as const
    const scale = -1 / dot(right, planes[0])
    const eye = [0, 1, 2].map(
      (k) =>
        scale *
        ((planes[0][k] as number) * dx + (planes[1][k] as number) * dy + (planes[2][k] as number) * dw),
    ) as Vec
    const [wide, tall, deep] = [Math.hypot(...right), Math.hypot(...up), Math.hypot(...ahead)]
    const raised = !!owner.getTerrain()
    const seen: Tree[] = []
    for (const tree of trees) {
      const { east, north, height, radius } = tree
      const p: Vec = [east, north, (raised ? tree.ground : 0) + height / 2]
      const depth = dot(ahead, p) + dw
      const reach = Math.hypot(height * 0.55, radius * 1.3)
      if (
        Math.abs(dot(right, p) + dx) > depth + reach * (wide + deep) ||
        Math.abs(dot(up, p) + dy) > depth + reach * (tall + deep)
      )
        continue
      // The near plane must not cut a crown open.
      const close = ((depth - args.nearZ) / deep - radius) / radius
      tree.fade = Math.min(1, close)
      // Far away they grow out of the photo: a small tree looks right, a transparent one does not.
      const flat = Math.hypot(east - eye[0], north - eye[1])
      tree.size = Math.min(1, (EDGE[1] - flat) / (EDGE[1] - EDGE[0]))
      tree.away = Math.hypot(flat, p[2] - eye[2])
      if (tree.fade > 0 && tree.size > 0) seen.push(tree)
    }
    if (!seen.length) return
    // From back to front: the soft edge of a leaf shows the tree behind it.
    seen.sort((a, b) => b.away - a.away)
    seen.forEach(({ east, north, ground, height, radius, seed, fade, size, away }, i) => {
      rows.set([east, north, raised ? ground : 0, height * size, radius * size, seed, fade, away], i * ROW)
    })

    grove ??= plant(gl)
    const { tree, shade, stand, meshes, pool, leaves } = grove
    // The first time ever, a card may take a third of a second to compile. The map does not wait for it.
    grove.ready ||= tree.linked() && shade.linked()
    if (!grove.ready) return owner.triggerRepaint()
    gl.bindBuffer(gl.ARRAY_BUFFER, stand)
    gl.bufferData(gl.ARRAY_BUFFER, rows.subarray(0, seen.length * ROW), gl.STREAM_DRAW)
    const light = owner.getLight().position
    const [, turn, lean] = (Array.isArray(light) && light.length === 3 ? light : [1.15, 210, 30]) as Vec
    const flat = Math.sin(lean * RAD)
    const sun: Vec = [Math.sin(turn * RAD) * flat, Math.cos(turn * RAD) * flat, Math.cos(lean * RAD)]
    const start = ({ use, at }: typeof tree) => {
      use()
      gl.uniformMatrix4fv(at('u_matrix'), false, new Float32Array(m))
      gl.uniform3fv(at('u_eye'), eye)
      gl.uniform3fv(at('u_sun'), sun)
    }
    const from = (vao: WebGLVertexArrayObject, first: number) => {
      gl.bindVertexArray(vao)
      gl.vertexAttribPointer(4, 4, gl.FLOAT, false, ROW * 4, first * ROW * 4)
      gl.vertexAttribPointer(5, 4, gl.FLOAT, false, ROW * 4, first * ROW * 4 + 16)
    }
    start(shade)
    gl.depthMask(false)
    from(pool.vao, 0)
    gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, seen.length)
    gl.depthMask(true)
    start(tree)
    gl.uniform1i(tree.at('u_leaves'), 0)
    gl.bindTexture(gl.TEXTURE_2D, leaves)
    // Over terrain the trunk goes on underground, where the surface drawn may be a little lower.
    gl.uniform1f(tree.at('u_sink'), raised ? 1.2 : 0)
    const within = (metres: number) => seen.findLastIndex((t) => t.away > metres) + 1
    for (const near of [0, 1] as const) {
      const [first, end] = near ? [within(SWAP[1]), seen.length] : [0, within(SWAP[0])]
      if (end <= first) continue
      const { vao, count } = meshes[near] as (typeof meshes)[0]
      from(vao, first)
      gl.uniform3f(tree.at('u_swap'), ...SWAP, near)
      gl.drawElementsInstanced(gl.TRIANGLES, count, gl.UNSIGNED_SHORT, 0, end - first)
    }
    gl.bindVertexArray(null)
  }

  return {
    id: 'flyby-canopy',
    type: 'custom' as const,
    renderingMode: '3d' as const,
    onAdd(owner: MapLibreMap) {
      map = owner
      broken = false
    },
    onRemove() {
      free()
      map = undefined
    },
    render(gl: Gl, args: CustomRenderMethodInput) {
      if (broken || !map || !trees.length) return
      try {
        draw(gl, map, args)
      } catch (error) {
        // Stay on the map, empty: a layer that is missing would be added again and fail again.
        broken = true
        free()
        console.warn('canopy', error)
      }
    },
    setCrowns(items: readonly Crown[]) {
      const sound = items.filter(
        ({ at, ground, height, radius }) =>
          Number.isFinite(at[0] + at[1] + ground + height + radius) && height > 0 && radius > 0,
      )
      const at = sound[0]?.at ?? [0, 0]
      const [x, y] = mercator(at)
      const metre = 1 / (CIRCUMFERENCE * Math.cos(at[1] * RAD))
      anchor = { x, y, metre }
      trees = sound.map(({ at, ground, height, radius, seed }) => {
        const [u, v] = mercator(at)
        return {
          east: (u - x) / metre,
          north: (y - v) / metre,
          ground,
          height,
          radius,
          seed: scatter(seed),
          away: 0,
          fade: 0,
          size: 0,
        }
      })
      rows = new Float32Array(trees.length * ROW)
      map?.triggerRepaint()
    },
  } satisfies CustomLayerInterface & { setCrowns: (items: readonly Crown[]) => void }
}
