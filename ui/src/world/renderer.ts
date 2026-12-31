import { shader } from '../bridge/video'
import { AIRFRAME_STRIDE, airframe } from './airframe'
import { AIRFRAME } from './airframe-shaders'
import { forest } from './forest'
import { bark, canopy, crownSprays, grassAtlas, groundDetail, meadow, relief } from './materials'
import {
  dot,
  FAR,
  groundHeight,
  NEAR,
  sortTrees,
  sunMatrix,
  terrainOffset,
  terrainTiles,
  viewProjection,
} from './math'
import { airframeSize, type Observation, observerCamera } from './observer'
import type { Assets } from './scene'
import { EDGE, forSite, GRASS_STEP, SHADERS } from './shaders'
import { treeMesh } from './trees'
import type { Interior, Pose, Vec } from './types'
import { WALKER_VERTICES, walkerMesh } from './walker'
import { FACE_STRIDE, furnish, WINDOW_LIGHT, WINDOW_REACH, windowsOf, workshopMesh } from './workshop'
import { workshopLight } from './workshop-light'
import { WORKSHOP } from './workshop-shaders'

/** The size of the picture the core asks back, and of the simulator's own camera. */
export const READBACK = [960, 540] as const
/** Type, padding and age ahead of the pixels. */
const HEADER = 8
const SHADOW = 2048
const SHADOW_HALF = 260
const FOCUS_HALF = 52
const FOCUS_SIZE = 1536
const CANOPY_SIZE = 1024
/** Holm oak, pine and scrub: reflectance in the heart of the crown, and their quarters of the sheet of leaves. */
const LEAVES: { heart: [number, number, number]; sheet: [number, number] }[] = [
  { heart: [0.021, 0.027, 0.013], sheet: [0, 2] },
  { heart: [0.02, 0.032, 0.013], sheet: [2, 1] },
  { heart: [0.036, 0.04, 0.018], sheet: [3, 1] },
]
/** The bend of the glass, then sharpening, colour fringes, dark corners and grain. */
const CAMERAS = {
  // One gimbal and a good chip: straight lines, crisp and clean.
  neo: { bend: 0, chip: [0.34, 0, 0.13, 0.012] },
  // A plastic fisheye the size of a lentil.
  whoop: { bend: 0.3, chip: [0.5, 0.0025, 0.3, 0.035] },
  // The eyes of the pilot.
  eye: { bend: 0, chip: [0, 0, 0, 0.008] },
} as const
/** Seconds of exposure. Longer than in real sunlight: it is what joins one picture to the next. */
const SHUTTER = 1 / 160
const GRASS_SIDE = 90
const SITE_ID = { woods: 0, cobre: 1, alba: 2, salina: 3 }

type Gl = WebGL2RenderingContext

interface Mesh {
  vao: WebGLVertexArrayObject
  count: number
}

function program(gl: Gl, [vertex, fragment]: readonly [string, string]) {
  const made = shader(gl, vertex, fragment)
  if (!gl.getProgramParameter(made, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(made) ?? 'link')
  const found = new Map<string, WebGLUniformLocation | null>()
  const at = (name: string) => {
    if (!found.has(name)) found.set(name, gl.getUniformLocation(made, name))
    return found.get(name) ?? null
  }
  return { use: () => gl.useProgram(made), at, dispose: () => gl.deleteProgram(made) }
}

function atmosphere(gl: Gl, p: ReturnType<typeof program>, pose: Pose) {
  gl.uniform1i(p.at('u_weather'), { day: 0, front: 1, mist: 2, rain: 3 }[pose.sky ?? 'day'])
  gl.uniform3fv(p.at('u_viewOrigin'), pose.at)
  gl.uniform1f(p.at('u_time'), (pose.time ?? 0) + (pose.preflight ?? 0))
}

function texture(gl: Gl, unit: number, filter: number) {
  const made = gl.createTexture()
  gl.activeTexture(gl.TEXTURE0 + unit)
  gl.bindTexture(gl.TEXTURE_2D, made)
  const settings: [number, number][] = [
    [gl.TEXTURE_MIN_FILTER, filter],
    [gl.TEXTURE_MAG_FILTER, filter === gl.NEAREST ? gl.NEAREST : gl.LINEAR],
    [gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE],
    [gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE],
  ]
  for (const [key, value] of settings) gl.texParameteri(gl.TEXTURE_2D, key, value)
  return made
}

function buffer(gl: Gl, target: number, data: BufferSource | number, usage: number = gl.STATIC_DRAW) {
  const made = gl.createBuffer()
  gl.bindBuffer(target, made)
  gl.bufferData(target, data as number, usage)
  return made
}

/** Mean reflectance of a picture and, in alpha, mean height. */
function average(data: Uint8Array) {
  const sum: [number, number, number, number] = [0, 0, 0, 0]
  // One pixel in 29 is plenty, and 29 shares no factor with the width.
  const step = 4 * 29
  for (let i = 0; i < data.length; i += step) {
    for (const k of [0, 1, 2] as const) sum[k] += ((data[i + k] as number) / 255) ** 2.2
    sum[3] += (data[i + 3] as number) / 255
  }
  return sum.map((v) => (v * step) / data.length) as typeof sum
}

function attribute(gl: Gl, index: number, size: number, stride: number, offset: number, divisor = 0) {
  gl.enableVertexAttribArray(index)
  gl.vertexAttribPointer(index, size, gl.FLOAT, false, stride, offset)
  gl.vertexAttribDivisor(index, divisor)
}

/** Where the aircraft that casts the shadow is. */
function contact(gl: Gl, p: ReturnType<typeof program>, pose: Pose, shot: Observation | null) {
  if (shot) {
    gl.uniform4f(p.at('u_aircraft'), ...shot.centre, airframeSize(!!shot.view.observer?.whoop).guard)
    gl.uniformMatrix3fv(p.at('u_body'), false, shot.basis)
    return
  }
  // From on board nothing tells how the drone leans: level, with its nose where the lens points.
  const { guard, bottom } = airframeSize(!!pose.whoop)
  const [x, y, z] = pose.drone
  const flat = Math.hypot(pose.r[0], pose.r[1]) || 1
  const [e, n] = [pose.r[0] / flat, pose.r[1] / flat]
  gl.uniform4f(p.at('u_aircraft'), x, y, z + bottom, guard)
  gl.uniformMatrix3fv(p.at('u_body'), false, [e, n, 0, -n, e, 0, 0, 0, 1])
}

/** The first switch to the pilot view prepares the model. The onboard view
 * never has to compile the shader, upload the geometry or draw a propeller. */
function createAircraft(
  gl: Gl,
  { sun, workshop: boxes, site: field }: Assets,
  light: Float32Array<ArrayBuffer>,
  focus: Float32Array<ArrayBuffer>,
) {
  const surface = program(gl, AIRFRAME)
  const window = sunMatrix(WINDOW_LIGHT, ...WINDOW_REACH)
  const windows = windowsOf(boxes)
  const noWindows = new Float32Array(8)
  const create = (whoop: boolean) => {
    const { vertices, indices, opaque } = airframe(whoop)
    const vao = gl.createVertexArray()
    gl.bindVertexArray(vao)
    buffer(gl, gl.ARRAY_BUFFER, vertices)
    buffer(gl, gl.ELEMENT_ARRAY_BUFFER, indices)
    attribute(gl, 0, 3, AIRFRAME_STRIDE * 4, 0)
    attribute(gl, 1, 3, AIRFRAME_STRIDE * 4, 12)
    attribute(gl, 2, 3, AIRFRAME_STRIDE * 4, 24)
    attribute(gl, 3, 1, AIRFRAME_STRIDE * 4, 36)
    attribute(gl, 4, 2, AIRFRAME_STRIDE * 4, 40)
    return { vao, opaque, props: indices.length - opaque }
  }
  const models = new Map<boolean, ReturnType<typeof create>>()
  return (shot: Observation, vp: Float32Array<ArrayBuffer>, exposure: number) => {
    const { centre, basis, turns, view } = shot
    const { observer, workshop } = view
    if (!observer) return
    const { whoop, shafts } = observer
    const model = models.get(whoop) ?? create(whoop)
    models.set(whoop, model)
    gl.bindVertexArray(model.vao)
    surface.use()
    atmosphere(gl, surface, view)
    gl.uniform1i(surface.at('u_site'), SITE_ID[field])
    gl.uniformMatrix4fv(surface.at('u_vp'), false, vp)
    gl.uniformMatrix3fv(surface.at('u_body'), false, basis)
    gl.uniformMatrix4fv(surface.at('u_light'), false, workshop ? window : light)
    gl.uniformMatrix4fv(surface.at('u_focus'), false, focus)
    gl.uniform3fv(surface.at('u_sun'), workshop ? WINDOW_LIGHT : sun)
    if (workshop) gl.uniform4fv(surface.at('u_windows[0]'), view.interior === 'garage' ? noWindows : windows)
    gl.uniform3fv(surface.at('u_eye'), observer.eye)
    gl.uniform3fv(surface.at('u_centre'), centre)
    gl.uniform4fv(surface.at('u_turns'), turns)
    gl.uniform4fv(surface.at('u_hz'), shafts)
    gl.uniform2fv(surface.at('u_lens'), shot.lens)
    gl.uniform1i(surface.at('u_shadow'), workshop ? 10 : 4)
    gl.uniform1i(surface.at('u_close'), 6)
    gl.uniform1i(surface.at('u_canopy'), 5)
    gl.uniform1i(surface.at('u_whoop'), whoop ? 1 : 0)
    gl.uniform1i(surface.at('u_indoor'), workshop ? 1 : 0)
    gl.uniform1f(surface.at('u_exposure'), workshop ? roomExposure(view.interior) : exposure)
    // Keep scene depth intact. A wall, trunk or shelf can hide the aircraft.
    gl.enable(gl.DEPTH_TEST)
    gl.disable(gl.CULL_FACE)
    gl.drawElements(gl.TRIANGLES, model.opaque, gl.UNSIGNED_SHORT, 0)
    gl.depthMask(false)
    gl.enable(gl.BLEND)
    gl.blendFuncSeparate(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA, gl.ZERO, gl.ONE)
    gl.drawElements(gl.TRIANGLES, model.props, gl.UNSIGNED_SHORT, model.opaque * 2)
    gl.disable(gl.BLEND)
    gl.depthMask(true)
    gl.bindVertexArray(null)
  }
}

function roomExposure(room: Interior = 'room') {
  return room === 'room' ? 1.15 : room === 'garage' ? 1.04 : 0.98
}

/** Draw one interior at a time. Furniture, glazing and walls are in a single mesh. */
function createWorkshop(gl: Gl, assets: Assets, id: Interior) {
  const { sun } = assets
  const boxes = id === 'room' ? assets.workshop : (assets.interiors?.[id] ?? [])
  if (!boxes.length) throw new Error('Empty workshop')
  const layout = workshopMesh(boxes)
  const illumination = workshopLight(boxes, layout)
  if (id !== 'room') furnish(layout, boxes)
  const vao = gl.createVertexArray()
  gl.bindVertexArray(vao)
  const vertices = buffer(gl, gl.ARRAY_BUFFER, layout.vertices)
  const indices = buffer(gl, gl.ELEMENT_ARRAY_BUFFER, layout.indices)
  attribute(gl, 0, 3, FACE_STRIDE * 4, 0)
  attribute(gl, 1, 3, FACE_STRIDE * 4, 12)
  attribute(gl, 2, 1, FACE_STRIDE * 4, 24)
  attribute(gl, 3, 4, FACE_STRIDE * 4, 28)
  attribute(gl, 4, 2, FACE_STRIDE * 4, 44)
  const ambient = texture(gl, 9, gl.LINEAR)
  gl.texImage2D(
    gl.TEXTURE_2D,
    0,
    gl.RGBA8,
    layout.width,
    layout.height,
    0,
    gl.RGBA,
    gl.UNSIGNED_BYTE,
    illumination,
  )
  const daylight = texture(gl, 10, gl.LINEAR)
  const side = 1536
  gl.texStorage2D(gl.TEXTURE_2D, 1, gl.DEPTH_COMPONENT24, side, side)
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_COMPARE_MODE, gl.COMPARE_REF_TO_TEXTURE)
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_COMPARE_FUNC, gl.LEQUAL)
  const shadow = program(gl, WORKSHOP.shade)
  const room = program(gl, WORKSHOP.room)
  const matrix = sunMatrix(WINDOW_LIGHT, ...WINDOW_REACH)
  const bake = gl.createFramebuffer()
  gl.bindFramebuffer(gl.FRAMEBUFFER, bake)
  gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.DEPTH_ATTACHMENT, gl.TEXTURE_2D, daylight, 0)
  gl.drawBuffers([gl.NONE])
  gl.readBuffer(gl.NONE)
  gl.viewport(0, 0, side, side)
  gl.enable(gl.DEPTH_TEST)
  gl.disable(gl.CULL_FACE)
  gl.clear(gl.DEPTH_BUFFER_BIT)
  shadow.use()
  gl.uniformMatrix4fv(shadow.at('u_vp'), false, matrix)
  // Slope bias prevents the window light from striping the floor at grazing angles.
  gl.enable(gl.POLYGON_OFFSET_FILL)
  gl.polygonOffset(2.4, 2)
  gl.drawElements(gl.TRIANGLES, layout.indices.length, gl.UNSIGNED_SHORT, 0)
  gl.disable(gl.POLYGON_OFFSET_FILL)
  gl.deleteFramebuffer(bake)
  gl.bindVertexArray(null)
  const count = layout.indices.length
  room.use()
  gl.uniformMatrix4fv(room.at('u_light'), false, matrix)
  gl.uniform4fv(room.at('u_windows[0]'), layout.windows.length === 8 ? layout.windows : new Float32Array(8))
  gl.uniform1i(room.at('u_room'), { room: 0, loft: 1, museum: 2, garage: 3 }[id])
  gl.uniform3fv(room.at('u_sun'), WINDOW_LIGHT)
  gl.uniform1i(room.at('u_ambient'), 9)
  gl.uniform1i(room.at('u_daylight'), 10)
  gl.uniform1i(room.at('u_detail'), 7)
  gl.uniform1i(room.at('u_dome'), 14)
  gl.uniform1f(room.at('u_turn'), Math.atan2(sun[0], sun[1]) - Math.atan2(WINDOW_LIGHT[0], WINDOW_LIGHT[1]))
  gl.uniform1f(room.at('u_exposure'), roomExposure(id))
  shadow.dispose()
  const mirror = id !== 'room' ? gl.createFramebuffer() : null
  const floor = mirror ? texture(gl, 19, gl.LINEAR_MIPMAP_LINEAR) : null
  const depth = mirror ? gl.createRenderbuffer() : null
  const w = 768,
    h = 432
  if (mirror && floor) {
    gl.bindFramebuffer(gl.FRAMEBUFFER, mirror)
    gl.texStorage2D(gl.TEXTURE_2D, 10, gl.RGBA8, w, h)
    gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, floor, 0)
    gl.bindRenderbuffer(gl.RENDERBUFFER, depth)
    gl.renderbufferStorage(gl.RENDERBUFFER, gl.DEPTH_COMPONENT24, w, h)
    gl.framebufferRenderbuffer(gl.FRAMEBUFFER, gl.DEPTH_ATTACHMENT, gl.RENDERBUFFER, depth)
    if (gl.checkFramebufferStatus(gl.FRAMEBUFFER) !== gl.FRAMEBUFFER_COMPLETE)
      throw new Error('floor reflection')
  }
  const dispose = () => {
    gl.deleteBuffer(vertices)
    gl.deleteBuffer(indices)
    gl.deleteVertexArray(vao)
    gl.deleteFramebuffer(mirror)
    gl.deleteRenderbuffer(depth)
    for (const map of [floor, ambient, daylight]) gl.deleteTexture(map)
    room.dispose()
  }
  function draw(
    pose: Pose,
    vp: Float32Array<ArrayBuffer>,
    shot: Observation | null,
    frame: WebGLFramebuffer | null,
    width: number,
    height: number,
  ) {
    gl.enable(gl.CULL_FACE)
    gl.enable(gl.DEPTH_TEST)
    gl.clear(gl.COLOR_BUFFER_BIT)
    gl.bindVertexArray(vao)
    room.use()
    contact(gl, room, pose, shot)
    gl.uniformMatrix4fv(room.at('u_vp'), false, vp)
    gl.uniform3fv(room.at('u_drone'), pose.drone)
    gl.uniform2f(room.at('u_size'), width, height)
    gl.uniform1i(room.at('u_return'), 14)
    if (mirror && floor) {
      // Reflect the scene about the floor, then roughen it with a mip chain.
      // No reads from the active colour attachment, even in a hidden branch.
      gl.bindFramebuffer(gl.FRAMEBUFFER, mirror)
      gl.viewport(0, 0, w, h)
      gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT)
      gl.frontFace(gl.CW)
      gl.uniform1i(room.at('u_mirror'), 1)
      gl.uniform3f(room.at('u_eye'), pose.at[0], pose.at[1], -pose.at[2])
      gl.drawElements(gl.TRIANGLES, count, gl.UNSIGNED_SHORT, 0)
      gl.frontFace(gl.CCW)
      gl.bindFramebuffer(gl.FRAMEBUFFER, frame)
      gl.viewport(0, 0, width, height)
      gl.activeTexture(gl.TEXTURE0 + 19)
      gl.bindTexture(gl.TEXTURE_2D, floor)
      gl.generateMipmap(gl.TEXTURE_2D)
      gl.uniform1i(room.at('u_mirror'), 0)
      gl.uniform1i(room.at('u_return'), 19)
    }
    gl.uniform3fv(room.at('u_eye'), pose.at)
    gl.drawElements(gl.TRIANGLES, count, gl.UNSIGNED_SHORT, 0)
    gl.disable(gl.CULL_FACE)
    gl.bindVertexArray(null)
  }
  return { id, draw, dispose }
}

/** East, north, base, height, crown radius, kind (4 more: always a picture), turn and seed of every tree. */
function everyTree({ trees, photos, grid }: Assets) {
  const rows: number[] = []
  trees.forEach(({ stand }, kind) => {
    for (let i = 0; i < stand.length; i += 8) {
      const row = Array.from(stand.subarray(i, i + 8))
      row[5] = kind
      rows.push(...row)
    }
  })
  const [near, wide] = photos
  if (near && wide) {
    const { width, height } = wide.image
    const sheet = new OffscreenCanvas(width, height)
    const ctx = sheet.getContext('2d', { willReadFrequently: true })
    if (!ctx) throw new Error('canvas')
    ctx.drawImage(wide.image, 0, 0)
    const [u = 0, v = 0, perE = 1, perN = 1] = near.xform
    const inner = { west: -u / perE, east: (1 - u) / perE, south: (v - 1) / perN, north: v / perN }
    const crowns = forest(ctx.getImageData(0, 0, width, height).data, width, height, wide.xform, inner)
    for (let i = 0; i < crowns.length; i += 4) {
      const [e = 0, n = 0, r = 0, seed = 0] = crowns.subarray(i, i + 4)
      // The same proportions as the ones the core plants.
      const kind = r < 2 ? 2 : r > 2.4 && seed < 0.05 ? 1 : 0
      const tall = [1.7 * r, 3.1 * r, 1.05 * r][kind] as number
      rows.push(
        e,
        n,
        groundHeight(grid, e, n),
        tall * (0.88 + 0.24 * ((seed * 97) % 1)),
        r,
        4 + kind,
        0,
        seed,
      )
    }
  }
  return new Float32Array(rows)
}

/**
 * Trees too far for a mesh: those of the core past `FAR`, and the thousands that only
 * the aerial photo knows. Each is a picture of its own kind, taken here once.
 */
function createWoods(
  gl: Gl,
  stand: Float32Array<ArrayBuffer>,
  kinds: {
    crown: [number, number]
    meshes: { vao: WebGLVertexArrayObject; count: number; places: WebGLBuffer }[]
  }[],
) {
  const portrait = program(gl, SHADERS.portrait)
  const far = program(gl, SHADERS.far)
  const [cell, sides] = [256, 4]
  const bake = gl.createFramebuffer()
  gl.bindFramebuffer(gl.FRAMEBUFFER, bake)
  for (const i of [0, 1]) {
    const sheet = texture(gl, 15 + i, gl.LINEAR_MIPMAP_LINEAR)
    gl.texStorage2D(gl.TEXTURE_2D, 6, gl.RGBA8, cell * sides, cell * kinds.length)
    gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0 + i, gl.TEXTURE_2D, sheet, 0)
  }
  const depth = gl.createRenderbuffer()
  gl.bindRenderbuffer(gl.RENDERBUFFER, depth)
  gl.renderbufferStorage(gl.RENDERBUFFER, gl.DEPTH_COMPONENT24, cell * sides, cell * kinds.length)
  gl.framebufferRenderbuffer(gl.FRAMEBUFFER, gl.DEPTH_ATTACHMENT, gl.RENDERBUFFER, depth)
  gl.drawBuffers([gl.COLOR_ATTACHMENT0, gl.COLOR_ATTACHMENT1])
  if (gl.checkFramebufferStatus(gl.FRAMEBUFFER) !== gl.FRAMEBUFFER_COMPLETE) throw new Error('framebuffer')
  gl.viewport(0, 0, cell * sides, cell * kinds.length)
  gl.enable(gl.DEPTH_TEST)
  gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT)
  portrait.use()
  gl.uniform1i(portrait.at('u_bark'), 18)
  gl.uniform1i(portrait.at('u_leaves'), 11)
  kinds.forEach(({ crown, meshes: [near] }, kind) => {
    const leaf = LEAVES[kind]
    if (!near || !leaf) return
    const [height, radius] = [
      [6, 3.4],
      [11, 3.6],
      [1.9, 1.7],
    ][kind] as [number, number]
    gl.uniform2fv(portrait.at('u_crown'), crown)
    gl.uniform3fv(portrait.at('u_heart'), leaf.heart)
    gl.uniform2iv(portrait.at('u_sheet'), leaf.sheet)
    // From the south, straight ahead: x to the east, y up and depth to the north.
    const [x, y] = [1 / (EDGE[0] * radius), 1 / (EDGE[1] * height)]
    // biome-ignore format: a matrix reads as a matrix
    gl.uniformMatrix4fv(portrait.at('u_vp'), false, [
      x, 0, 0, 0,
      0, 0, 0.5 / radius, 0,
      0, y, 0, 0,
      0, -0.5 * height * y, 0, 1,
    ])
    gl.bindVertexArray(near.vao)
    gl.bindBuffer(gl.ARRAY_BUFFER, near.places)
    // Seeds whose tint is neutral: every tree adds its own.
    for (const [side, whole] of [2, 8, 14, 21].entries()) {
      const seed = (0.5 + whole) / 25.71
      const one = [0, 0, 0, height, radius, radius * 0.067, side * 1.7, seed]
      gl.bufferSubData(gl.ARRAY_BUFFER, 0, new Float32Array(one))
      gl.viewport(side * cell, kind * cell, cell, cell)
      gl.drawElementsInstanced(gl.TRIANGLES, near.count, gl.UNSIGNED_INT, 0, 1)
    }
  })
  gl.deleteFramebuffer(bake)
  gl.deleteRenderbuffer(depth)
  for (const i of [0, 1]) {
    gl.activeTexture(gl.TEXTURE0 + 15 + i)
    gl.generateMipmap(gl.TEXTURE_2D)
  }
  const vao = gl.createVertexArray()
  gl.bindVertexArray(vao)
  buffer(gl, gl.ARRAY_BUFFER, stand)
  attribute(gl, 0, 4, 32, 0, 1)
  attribute(gl, 1, 4, 32, 16, 1)
  gl.bindVertexArray(null)
  return {
    far,
    draw() {
      gl.uniform1i(far.at('u_tint'), 15)
      gl.uniform1i(far.at('u_face'), 16)
      gl.uniform2fv(far.at('u_swap'), FAR)
      gl.bindVertexArray(vao)
      gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, stand.length / 8)
    },
  }
}

export function createRenderer(gl: Gl, assets: Assets) {
  const everywhere = everyTree(assets)
  const site = SITE_ID[assets.site]
  const sky = program(gl, forSite(SHADERS.sky, site))
  const terrain = program(gl, forSite(SHADERS.terrain, site))
  const tree = program(gl, SHADERS.tree)
  const shade = program(gl, SHADERS.shadow)
  const grass = program(gl, SHADERS.grass)
  const walker = program(gl, SHADERS.walker)
  const empty = gl.createVertexArray()
  const { grid, sun } = assets
  const light = sunMatrix(sun, SHADOW_HALF)
  const focus = sunMatrix(sun, FOCUS_HALF)
  const ambient = canopy(assets.trees, SHADOW_HALF, CANOPY_SIZE)

  // Textures: 0 heights, 1 to 3 photos, 4 sun shadow, 5 crowns.
  texture(gl, 0, gl.NEAREST)
  gl.pixelStorei(gl.UNPACK_ALIGNMENT, 1)
  gl.texImage2D(gl.TEXTURE_2D, 0, gl.R32F, grid.nx, grid.ny, 0, gl.RED, gl.FLOAT, grid.heights)
  if (assets.surface.length) {
    if (assets.surface.length !== 4 * grid.nx * grid.ny) throw new Error('landscape surface')
    texture(gl, 1, gl.LINEAR_MIPMAP_LINEAR)
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, grid.nx, grid.ny, 0, gl.RGBA, gl.UNSIGNED_BYTE, assets.surface)
    gl.generateMipmap(gl.TEXTURE_2D)
  }
  const sharp = gl.getExtension('EXT_texture_filter_anisotropic')
  assets.photos.forEach((photo, level) => {
    texture(gl, 1 + level, gl.LINEAR_MIPMAP_LINEAR)
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, gl.RGBA, gl.UNSIGNED_BYTE, photo.image)
    photo.image.close()
    gl.generateMipmap(gl.TEXTURE_2D)
    if (sharp) gl.texParameterf(gl.TEXTURE_2D, sharp.TEXTURE_MAX_ANISOTROPY_EXT, 8)
  })
  const shadowMap = (unit: number, size: number) => {
    const shadow = texture(gl, unit, gl.LINEAR)
    gl.texStorage2D(gl.TEXTURE_2D, 1, gl.DEPTH_COMPONENT24, size, size)
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_COMPARE_MODE, gl.COMPARE_REF_TO_TEXTURE)
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_COMPARE_FUNC, gl.LEQUAL)
    return shadow
  }
  const shadow = shadowMap(4, SHADOW)
  texture(gl, 5, gl.LINEAR)
  gl.texImage2D(gl.TEXTURE_2D, 0, gl.RG8, CANOPY_SIZE, CANOPY_SIZE, 0, gl.RG, gl.UNSIGNED_BYTE, ambient)
  const close = shadowMap(6, FOCUS_SIZE)
  texture(gl, 7, gl.LINEAR_MIPMAP_LINEAR)
  gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, 512, 512, 0, gl.RGBA, gl.UNSIGNED_BYTE, groundDetail())
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.REPEAT)
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.REPEAT)
  gl.generateMipmap(gl.TEXTURE_2D)
  const repeat = () => {
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.REPEAT)
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.REPEAT)
    gl.generateMipmap(gl.TEXTURE_2D)
    if (sharp) gl.texParameterf(gl.TEXTURE_2D, sharp.TEXTURE_MAX_ANISOTROPY_EXT, 8)
  }
  const pasture = meadow()
  texture(gl, 12, gl.LINEAR_MIPMAP_LINEAR)
  const wide = Math.sqrt(pasture.length / 4)
  gl.texImage2D(gl.TEXTURE_2D, 0, gl.SRGB8_ALPHA8, wide, wide, 0, gl.RGBA, gl.UNSIGNED_BYTE, pasture)
  repeat()
  const straw = average(pasture)
  texture(gl, 13, gl.LINEAR_MIPMAP_LINEAR)
  gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, 512, 512, 0, gl.RGBA, gl.UNSIGNED_BYTE, relief())
  repeat()
  texture(gl, 18, gl.LINEAR_MIPMAP_LINEAR)
  gl.texImage2D(gl.TEXTURE_2D, 0, gl.R8, 512, 512, 0, gl.RED, gl.UNSIGNED_BYTE, bark())
  repeat()
  texture(gl, 14, gl.LINEAR)
  gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, gl.RGBA, gl.UNSIGNED_BYTE, assets.sky)
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.REPEAT)
  assets.sky.close()
  texture(gl, 8, gl.LINEAR_MIPMAP_LINEAR)
  gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, true)
  gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, gl.RGBA, gl.UNSIGNED_BYTE, grassAtlas())
  gl.generateMipmap(gl.TEXTURE_2D)
  texture(gl, 11, gl.LINEAR_MIPMAP_LINEAR)
  gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, gl.RGBA, gl.UNSIGNED_BYTE, crownSprays())
  gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, false)
  gl.generateMipmap(gl.TEXTURE_2D)
  if (sharp) gl.texParameterf(gl.TEXTURE_2D, sharp.TEXTURE_MAX_ANISOTROPY_EXT, 4)

  const rings = assets.rings.map((ring, level) => {
    const vao = gl.createVertexArray()
    gl.bindVertexArray(vao)
    const align = !level && ring.step === 3 && grid.cell === 5
    buffer(gl, gl.ARRAY_BUFFER, align ? ring.verts.map(terrainOffset) : ring.verts)
    attribute(gl, 0, 2, 8, 0)
    buffer(gl, gl.ELEMENT_ARRAY_BUFFER, ring.indices)
    const tiled = site && assets.rings.length === 1
    const tiles = tiled ? terrainTiles(grid, -2 * (ring.verts[0] as number)) : null
    const origins = tiled ? buffer(gl, gl.ARRAY_BUFFER, 0, gl.DYNAMIC_DRAW) : null
    if (tiled) attribute(gl, 1, 2, 8, 0, 1)
    return { vao, tiles, origins, count: ring.indices.length, step: align ? grid.cell : ring.step }
  })

  // Each mesh of each kind has its own list of where its trees stand.
  const kinds = assets.trees.map(({ crown, stand }, kind) => ({
    crown,
    stand,
    lists: [new Float32Array(stand.length), new Float32Array(stand.length)],
    meshes: [true, false].map((near) => {
      const { verts, indices } = treeMesh(kind, near, assets.site === 'alba' && kind === 1)
      const vao = gl.createVertexArray()
      gl.bindVertexArray(vao)
      buffer(gl, gl.ARRAY_BUFFER, verts)
      attribute(gl, 0, 3, 32, 0)
      attribute(gl, 1, 3, 32, 12)
      attribute(gl, 2, 2, 32, 24)
      buffer(gl, gl.ELEMENT_ARRAY_BUFFER, indices)
      // The portrait pass needs a single instance even for an absent species.
      const places = buffer(gl, gl.ARRAY_BUFFER, Math.max(32, stand.byteLength), gl.DYNAMIC_DRAW)
      attribute(gl, 3, 4, 32, 0, 1)
      attribute(gl, 4, 4, 32, 16, 1)
      return { vao, count: indices.length, places }
    }),
  }))

  const woods = createWoods(gl, everywhere, kinds)

  const hiker: Mesh & { verts: WebGLBuffer | null; index: WebGLBuffer | null } = {
    vao: gl.createVertexArray(),
    count: 0,
    verts: null,
    index: null,
  }
  gl.bindVertexArray(hiker.vao)
  hiker.verts = buffer(gl, gl.ARRAY_BUFFER, WALKER_VERTICES * 24, gl.DYNAMIC_DRAW)
  attribute(gl, 0, 3, 24, 0)
  attribute(gl, 1, 3, 24, 12)
  hiker.index = buffer(gl, gl.ELEMENT_ARRAY_BUFFER, WALKER_VERTICES * 12, gl.DYNAMIC_DRAW)
  // A tuft of grass: three sheets of four corners. The shader works out where they go.
  const tuft = gl.createVertexArray()
  gl.bindVertexArray(tuft)
  const sheets = [0, 4, 8].flatMap((at) => [0, 1, 2, 2, 1, 3].map((corner) => at + corner))
  buffer(gl, gl.ELEMENT_ARRAY_BUFFER, new Uint16Array(sheets))
  gl.bindVertexArray(null)

  // The sun does not move: its shadows are baked once.
  const bake = gl.createFramebuffer()
  gl.bindFramebuffer(gl.FRAMEBUFFER, bake)
  gl.drawBuffers([gl.NONE])
  gl.readBuffer(gl.NONE)
  gl.enable(gl.DEPTH_TEST)
  shade.use()
  for (const [map, matrix, size] of [
    [shadow, light, SHADOW],
    [close, focus, FOCUS_SIZE],
  ] as const) {
    gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.DEPTH_ATTACHMENT, gl.TEXTURE_2D, map, 0)
    gl.viewport(0, 0, size, size)
    gl.clear(gl.DEPTH_BUFFER_BIT)
    gl.uniformMatrix4fv(shade.at('u_vp'), false, matrix)
    for (const kind of kinds) {
      const near = kind.meshes[0]
      if (!near) continue
      gl.uniform2fv(shade.at('u_crown'), kind.crown)
      gl.bindVertexArray(near.vao)
      gl.bindBuffer(gl.ARRAY_BUFFER, near.places)
      const [list, rest] = kind.lists
      if (!list || !rest) continue
      const count = map === close ? sortTrees(kind.stand, [0, 0, 0], list, rest)[0] : kind.stand.length / 8
      if (!count) continue
      gl.bufferSubData(gl.ARRAY_BUFFER, 0, map === close ? list : kind.stand, 0, count * 8)
      gl.drawElementsInstanced(gl.TRIANGLES, near.count, gl.UNSIGNED_INT, 0, count)
    }
  }
  gl.deleteFramebuffer(bake)

  const lens = program(gl, SHADERS.lens)
  const samples = Math.min(4, gl.getParameter(gl.MAX_SAMPLES))
  const supported = (format: number) =>
    Array.from(gl.getInternalformatParameter(gl.RENDERBUFFER, format, gl.SAMPLES) as Int32Array)
  const dual = [gl.RGBA8, gl.DEPTH_COMPONENT24].every((format) => supported(format).includes(2))
  const [smooth, flat, small] = [gl.createFramebuffer(), gl.createFramebuffer(), gl.createFramebuffer()]
  const colour = gl.createRenderbuffer()
  const depth = gl.createRenderbuffer()
  const reduced = gl.createRenderbuffer()
  const picture = texture(gl, 17, gl.LINEAR)
  function target(
    frame: WebGLFramebuffer | null,
    parts: [number, WebGLRenderbuffer | null, number, number, number, number][],
  ) {
    gl.bindFramebuffer(gl.FRAMEBUFFER, frame)
    for (const [where, store, format, w, h, many] of parts) {
      gl.bindRenderbuffer(gl.RENDERBUFFER, store)
      gl.renderbufferStorageMultisample(gl.RENDERBUFFER, many, format, w, h)
      gl.framebufferRenderbuffer(gl.FRAMEBUFFER, where, gl.RENDERBUFFER, store)
    }
    if (gl.checkFramebufferStatus(gl.FRAMEBUFFER) !== gl.FRAMEBUFFER_COMPLETE) throw new Error('framebuffer')
  }
  target(small, [[gl.COLOR_ATTACHMENT0, reduced, gl.RGBA8, READBACK[0], READBACK[1], 0]])
  let size = [0, 0]
  function resize(w: number, h: number) {
    if (size[0] === w && size[1] === h) return
    size = [w, h]
    // At UHD an extra pair of colour/depth samples costs about 127 MiB.
    const count = dual && w * h > 2560 * 1440 ? 2 : samples
    target(smooth, [
      [gl.COLOR_ATTACHMENT0, colour, gl.RGBA8, w, h, count],
      [gl.DEPTH_ATTACHMENT, depth, gl.DEPTH_COMPONENT24, w, h, count],
    ])
    gl.activeTexture(gl.TEXTURE0 + 17)
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, w, h, 0, gl.RGBA, gl.UNSIGNED_BYTE, null)
    gl.bindFramebuffer(gl.FRAMEBUFFER, flat)
    gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, picture, 0)
  }

  /** Puts the picture through the camera: on the screen or, upside down, for the core. */
  function develop(frame: WebGLFramebuffer | null, w: number, h: number) {
    gl.bindFramebuffer(gl.FRAMEBUFFER, frame)
    gl.viewport(0, 0, w, h)
    gl.disable(gl.DEPTH_TEST)
    gl.disable(gl.CULL_FACE)
    lens.use()
    gl.uniform4f(lens.at('u_lens'), glass[0], glass[1], glass[2], frame ? -1 : 1)
    gl.bindVertexArray(empty)
    gl.drawArrays(gl.TRIANGLES, 0, 3)
  }

  /** Half the view drawn, width over height and bend, for whoever develops it. */
  let glass: [number, number, number] = [1, 1, 0]
  let taken: Pose | undefined
  /** Everything the camera adds to the picture of `pose`, drawn `tan` wide. */
  function expose(
    pose: Pose,
    tan: number,
    aspect: number,
    { bend, chip }: (typeof CAMERAS)[keyof typeof CAMERAS],
  ) {
    glass = [tan, aspect, bend]
    const { f, r, u } = pose
    const last = taken ?? pose
    const lapse = (pose.time ?? 0) - (last.time ?? 0)
    const delta: Vec = [pose.at[0] - last.at[0], pose.at[1] - last.at[1], pose.at[2] - last.at[2]]
    const follows =
      lapse > 0 &&
      lapse < 0.1 &&
      last.epoch === pose.epoch &&
      !last.observer &&
      !pose.observer &&
      last.workshop === pose.workshop &&
      last.interior === pose.interior &&
      last.site === pose.site &&
      last.tan === pose.tan &&
      Math.hypot(...delta) < 0.2 + 32 * lapse
    lens.use()
    gl.uniform1i(lens.at('u_picture'), 17)
    gl.uniform3f(lens.at('u_shift'), dot(last.r, delta), dot(last.u, delta), dot(last.f, delta))
    gl.uniform1f(lens.at('u_time'), pose.time ?? 0)
    gl.uniform4fv(lens.at('u_chip'), chip)
    gl.uniform1f(lens.at('u_shutter'), follows ? Math.min(1, SHUTTER / lapse) : 0)
    gl.uniformMatrix3fv(
      lens.at('u_was'),
      false,
      [r, u, f].flatMap((axis) => [dot(last.r, axis), dot(last.u, axis), dot(last.f, axis)]),
    )
    // Indoors the light comes from the windows, and none of them shows the sun.
    gl.uniform3f(
      lens.at('u_sun'),
      dot(sun, r),
      dot(sun, u),
      pose.workshop || pose.sky === 'front' || pose.sky === 'rain' ? 0 : dot(sun, f),
    )
    taken = pose
  }

  const fades = [
    [0, 0, NEAR[0], NEAR[1]],
    [NEAR[0], NEAR[1], FAR[0], FAR[1]],
  ] as const

  // A low-cost meter looks slightly ahead and distinguishes a crown above
  // the camera from the same crown seen from high in the air.
  let exposure = 1
  let previous: Pose | undefined
  function meter(pose: Pose) {
    const [x, y, z] = pose.at
    const px = Math.floor(((x + pose.f[0] * 1.5) / (2 * SHADOW_HALF) + 0.5) * CANOPY_SIZE)
    const py = Math.floor(((y + pose.f[1] * 1.5) / (2 * SHADOW_HALF) + 0.5) * CANOPY_SIZE)
    const cover =
      px >= 0 && px < CANOPY_SIZE && py >= 0 && py < CANOPY_SIZE
        ? (ambient[(px + py * CANOPY_SIZE) * 2] ?? 0) / 255
        : 0
    const agl = z - groundHeight(grid, x, y)
    const shade = cover * Math.max(0, Math.min(1, (8 - agl) / 4))
    const target = (pose.sky === 'front' ? 1.17 : 1.02) + 0.41 * shade - 0.24 * Math.max(0, pose.f[2])
    const elapsed = (pose.time ?? 0) - (previous?.time ?? 0)
    if (
      !previous ||
      pose.epoch !== previous.epoch ||
      pose.sky !== previous.sky ||
      pose.workshop !== previous.workshop ||
      !!pose.observer !== !!previous.observer ||
      elapsed < 0
    ) {
      exposure = target
    } else {
      exposure += (target - exposure) * (1 - Math.exp(-elapsed / (target < exposure ? 0.22 : 0.54)))
    }
    previous = pose
    return agl
  }

  let rain: ReturnType<typeof program> | undefined
  let room: ReturnType<typeof createWorkshop> | undefined
  let aircraft: ReturnType<typeof createAircraft> | undefined
  let observe = observerCamera(grid, assets.workshop)

  /** Draws the scene from `pose` into the canvas, which must be `width` × `height`. */
  function draw(source: Pose, width: number, height: number, hike: Pose['walker']) {
    resize(width, height)
    const aspect = width / height
    if (source.workshop && room?.id !== (source.interior ?? 'room')) {
      const id = source.interior ?? 'room'
      room?.dispose()
      room = createWorkshop(gl, assets, id)
      observe = observerCamera(grid, assets.interiors?.[id] ?? assets.workshop)
    }
    const shot = observe(source, aspect)
    const camera = CAMERAS[shot ? 'eye' : source.whoop ? 'whoop' : 'neo']
    // A curved glass needs a wider picture to keep the same view at the sides.
    const wide = (1 + camera.bend * (1 + 1 / (aspect * aspect))) / (1 + camera.bend)
    const seen = shot?.view ?? source
    const pose = { ...seen, tan: seen.tan * wide }
    const vp = viewProjection(pose, aspect, pose.workshop)
    gl.bindFramebuffer(gl.FRAMEBUFFER, smooth)
    gl.viewport(0, 0, width, height)
    gl.depthMask(true)
    gl.clear(gl.DEPTH_BUFFER_BIT)

    if (pose.workshop && room) {
      room.draw(pose, vp, shot, smooth, width, height)
      previous = undefined
    } else {
      outdoors(pose, vp, aspect, hike, shot)
    }
    if (shot) {
      aircraft ??= createAircraft(gl, assets, light, focus)
      aircraft(shot, vp, exposure)
    }
    if (pose.sky === 'rain' && site && !pose.workshop) {
      rain ??= program(gl, SHADERS.rain)
      rain.use()
      atmosphere(gl, rain, pose)
      gl.uniformMatrix4fv(rain.at('u_vp'), false, vp)
      gl.uniform1i(rain.at('u_wind'), pose.wind ? 1 : 0)
      gl.uniform3fv(rain.at('u_air'), pose.air ?? (pose.wind ? [2.82, 1.03, 0] : [0, 0, 0]))
      gl.uniform1f(rain.at('u_pixel'), (2 * pose.tan) / width)
      const dt = (pose.time ?? 0) - (taken?.time ?? 0)
      const last = taken
      const velocity =
        last && last.epoch === pose.epoch && dt > 0 && dt < 0.15 && !!last.observer === !!pose.observer
          ? pose.at.map((x, i) => Math.min(20, Math.max(-20, (x - (last.at[i] ?? x)) / dt)))
          : [0, 0, 0]
      gl.uniform3fv(rain.at('u_velocity'), velocity)
      gl.bindVertexArray(empty)
      gl.enable(gl.DEPTH_TEST)
      gl.disable(gl.CULL_FACE)
      gl.depthMask(false)
      gl.enable(gl.BLEND)
      gl.blendFuncSeparate(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA, gl.ZERO, gl.ONE)
      gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, 12500)
      gl.disable(gl.BLEND)
      gl.depthMask(true)
      gl.bindVertexArray(null)
    }
    gl.bindFramebuffer(gl.READ_FRAMEBUFFER, smooth)
    gl.bindFramebuffer(gl.DRAW_FRAMEBUFFER, flat)
    gl.blitFramebuffer(0, 0, width, height, 0, 0, width, height, gl.COLOR_BUFFER_BIT, gl.NEAREST)
    expose(pose, pose.tan, aspect, camera)
    develop(null, width, height)
  }

  function outdoors(
    pose: Pose,
    vp: Float32Array<ArrayBuffer>,
    aspect: number,
    hike: Pose['walker'],
    shot: Observation | null,
  ) {
    const agl = meter(pose)
    const time = pose.time ?? 0
    const sunlit = (p: ReturnType<typeof program>) => {
      p.use()
      gl.uniform1f(p.at('u_exposure'), exposure)
      atmosphere(gl, p, pose)
      gl.uniform1f(p.at('u_windTime'), time)
      gl.uniform1i(p.at('u_wind'), pose.wind ? 1 : 0)
      gl.uniform1i(p.at('u_site'), site)
      gl.uniform3fv(p.at('u_sun'), sun)
      gl.uniform3fv(p.at('u_eye'), pose.at)
      gl.uniformMatrix4fv(p.at('u_vp'), false, vp)
      gl.uniformMatrix4fv(p.at('u_light'), false, light)
      gl.uniformMatrix4fv(p.at('u_focus'), false, focus)
      gl.uniform1i(p.at('u_shadow'), 4)
      gl.uniform1i(p.at('u_canopy'), 5)
      gl.uniform1i(p.at('u_close'), 6)
      gl.uniform1i(p.at('u_detail'), 7)
      gl.uniform1i(p.at('u_sprays'), 8)
      gl.uniform1i(p.at('u_leaves'), 11)
      gl.uniform1i(p.at('u_bark'), 18)
      gl.uniform3fv(p.at('u_drone'), pose.drone)
    }
    gl.enable(gl.DEPTH_TEST)
    const ground = (p: ReturnType<typeof program>) => {
      sunlit(p)
      gl.uniform4f(p.at('u_grid'), grid.west, grid.south, grid.cell, 0)
      gl.uniform1i(p.at('u_heights'), 0)
      gl.uniform3fv(p.at('u_mean'), assets.mean)
      if (assets.surface.length) gl.uniform1i(p.at('u_ortho0'), 1)
      assets.photos.forEach((photo, level) => {
        gl.uniform1i(p.at(`u_ortho${level}`), 1 + level)
        gl.uniform4fv(p.at(`u_xform[${level}]`), photo.xform)
        gl.uniform2fv(p.at(`u_edge[${level}]`), photo.edge)
      })
    }

    ground(terrain)
    gl.uniform1i(terrain.at('u_meadow'), 12)
    gl.uniform1i(terrain.at('u_relief'), 13)
    gl.uniform4fv(terrain.at('u_straw'), straw)
    contact(gl, terrain, pose, shot)
    gl.uniform3f(terrain.at('u_walker'), hike?.[0] ?? 0, hike?.[1] ?? 0, hike ? 1 : 0)
    gl.enable(gl.CULL_FACE)
    rings.forEach((ring, i) => {
      if (ring.tiles) {
        const centres = ring.tiles(vp, pose.at)
        gl.bindVertexArray(ring.vao)
        gl.bindBuffer(gl.ARRAY_BUFFER, ring.origins)
        gl.bufferData(gl.ARRAY_BUFFER, centres, gl.DYNAMIC_DRAW)
        gl.drawElementsInstanced(gl.TRIANGLES, ring.count, gl.UNSIGNED_INT, 0, centres.length / 2)
        return
      }
      // The outer rings yield to the inner ones where they overlap.
      if (i) gl.enable(gl.POLYGON_OFFSET_FILL)
      gl.polygonOffset(i, 1.5 * i)
      // Whole steps of the grid, so that vertices do not swim as the drone moves.
      gl.uniform2f(
        terrain.at('u_origin'),
        Math.round(pose.at[0] / ring.step) * ring.step,
        Math.round(pose.at[1] / ring.step) * ring.step,
      )
      gl.bindVertexArray(ring.vao)
      gl.drawElements(gl.TRIANGLES, ring.count, gl.UNSIGNED_INT, 0)
    })
    gl.disable(gl.POLYGON_OFFSET_FILL)
    gl.disable(gl.CULL_FACE)

    // The sky triangle is at the far plane. Skip the cloud layers on
    // samples already covered by terrain, including the edges with MSAA.
    gl.depthFunc(gl.EQUAL)
    sunlit(sky)
    gl.uniform1i(sky.at('u_dome'), 14)
    gl.uniform3fv(sky.at('u_f'), pose.f)
    gl.uniform3f(sky.at('u_r'), pose.r[0] * pose.tan, pose.r[1] * pose.tan, pose.r[2] * pose.tan)
    const tall = pose.tan / aspect
    gl.uniform3f(sky.at('u_u'), pose.u[0] * tall, pose.u[1] * tall, pose.u[2] * tall)
    gl.bindVertexArray(empty)
    gl.drawArrays(gl.TRIANGLES, 0, 3)
    gl.depthFunc(gl.LESS)

    gl.enable(gl.SAMPLE_ALPHA_TO_COVERAGE)
    gl.colorMask(true, true, true, false)
    sunlit(tree)
    kinds.forEach((kind, k) => {
      const [near, far] = kind.lists
      const leaf = LEAVES[k]
      if (!near || !far || !leaf) return
      const counts = sortTrees(kind.stand, pose.at, near, far, pose, aspect)
      gl.uniform2fv(tree.at('u_crown'), kind.crown)
      gl.uniform3fv(tree.at('u_heart'), leaf.heart)
      gl.uniform2iv(tree.at('u_sheet'), leaf.sheet)
      kind.meshes.forEach((mesh, level) => {
        const count = counts[level]
        const list = kind.lists[level]
        const fade = fades[level]
        if (!count || !list || !fade) return
        gl.uniform4fv(tree.at('u_fade'), fade)
        gl.bindVertexArray(mesh.vao)
        gl.bindBuffer(gl.ARRAY_BUFFER, mesh.places)
        gl.bufferSubData(gl.ARRAY_BUFFER, 0, list, 0, count * 8)
        gl.drawElementsInstanced(gl.TRIANGLES, mesh.count, gl.UNSIGNED_INT, 0, count)
      })
    })
    sunlit(woods.far)
    woods.draw()

    gl.colorMask(true, true, true, true)
    gl.disable(gl.SAMPLE_ALPHA_TO_COVERAGE)
    if (hike) {
      const mesh = walkerMesh(hike, grid, sun)
      sunlit(walker)
      gl.bindVertexArray(hiker.vao)
      gl.bindBuffer(gl.ARRAY_BUFFER, hiker.verts)
      gl.bufferSubData(gl.ARRAY_BUFFER, 0, mesh.vertices)
      gl.bufferSubData(gl.ELEMENT_ARRAY_BUFFER, 0, mesh.indices)
      gl.drawElements(gl.TRIANGLES, mesh.indices.length, gl.UNSIGNED_SHORT, 0)
    }

    // Too high to make out, tufts are not worth their vertices.
    if (agl < 25) {
      gl.enable(gl.SAMPLE_ALPHA_TO_COVERAGE)
      gl.colorMask(true, true, true, false)
      ground(grass)
      gl.bindVertexArray(tuft)
      for (const step of [GRASS_STEP, GRASS_STEP * 0.44]) {
        const reach = GRASS_SIDE * step * 0.5
        if (agl > reach + 1) continue
        const snap = (i: 0 | 1) => Math.round((pose.at[i] + pose.f[i] * reach * 0.4) / step) * step
        gl.uniform2f(grass.at('u_origin'), snap(0), snap(1))
        gl.uniform1f(grass.at('u_step'), step)
        gl.uniform1i(grass.at('u_side'), GRASS_SIDE)
        gl.drawElementsInstanced(gl.TRIANGLES, sheets.length, gl.UNSIGNED_SHORT, 0, GRASS_SIDE * GRASS_SIDE)
      }
      gl.colorMask(true, true, true, true)
      gl.disable(gl.SAMPLE_ALPHA_TO_COVERAGE)
    }
    gl.bindVertexArray(null)
  }

  // The pixels come back without stopping the drawing: asked for now, read when ready.
  const message = new Uint8Array(HEADER + READBACK[0] * READBACK[1] * 4)
  message[0] = 2
  const pixels = gl.createBuffer()
  let pending: { sync: WebGLSync; at: number } | null = null

  /** Starts copying the picture just drawn. Not if one is still on its way. */
  function capture(now: number) {
    if (pending) return false
    const [w, h] = READBACK
    // Upside down: the first row read is the top of the picture.
    develop(small, w, h)
    gl.bindFramebuffer(gl.READ_FRAMEBUFFER, small)
    gl.bindBuffer(gl.PIXEL_PACK_BUFFER, pixels)
    // Replace the previous store before writing. Otherwise ANGLE on Metal
    // keeps a fenced CPU copy which is thrown away on every subsequent frame.
    gl.bufferData(gl.PIXEL_PACK_BUFFER, w * h * 4, gl.STREAM_READ)
    gl.readPixels(0, 0, w, h, gl.RGBA, gl.UNSIGNED_BYTE, 0)
    gl.bindBuffer(gl.PIXEL_PACK_BUFFER, null)
    const sync = gl.fenceSync(gl.SYNC_GPU_COMMANDS_COMPLETE, 0)
    if (sync) pending = { sync, at: now }
    gl.flush()
    return true
  }

  /** The message for the core with the copy, once the card has finished it. */
  function collect(now: number) {
    if (!pending) return null
    const state = gl.clientWaitSync(pending.sync, 0, 0)
    if (state === gl.TIMEOUT_EXPIRED) return null
    const { sync, at } = pending
    pending = null
    gl.deleteSync(sync)
    if (state === gl.WAIT_FAILED) return null
    gl.bindBuffer(gl.PIXEL_PACK_BUFFER, pixels)
    gl.getBufferSubData(gl.PIXEL_PACK_BUFFER, 0, message, HEADER)
    gl.bindBuffer(gl.PIXEL_PACK_BUFFER, null)
    new DataView(message.buffer).setUint32(4, Math.max(0, Math.round(now - at)), true)
    return message
  }

  /** A copy from a previous flight must never reach this one. */
  function discard() {
    if (pending) gl.deleteSync(pending.sync)
    pending = null
  }

  const card = gl.getExtension('WEBGL_debug_renderer_info')
  return {
    draw,
    capture,
    collect,
    discard,
    card: String(gl.getParameter(card ? card.UNMASKED_RENDERER_WEBGL : gl.RENDERER)),
  }
}
