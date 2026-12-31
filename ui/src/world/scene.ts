import type { Grid } from './math'
import type { Interior, Site, Vec, WorkshopBox } from './types'

/** 4096 × 1024: the upper half of a sky whose sun stands where the scene has it. */
export const SKY = new URL('../assets/sky.webp', import.meta.url).href

/** The file of `crates/cometa/src/app/world/scene.rs`: a JSON header and the arrays it points into. */
export interface Assets {
  site: Site
  surface: Uint8Array<ArrayBuffer>
  grid: Grid
  rings: { step: number; verts: Float32Array<ArrayBuffer>; indices: Uint32Array<ArrayBuffer> }[]
  trees: {
    /** Centre and half height of the crown, as fractions of the height. */
    crown: [number, number]
    /** East, north, base, height, crown and trunk radii, turn and seed of each. */
    stand: Float32Array<ArrayBuffer>
  }[]
  photos: { image: ImageBitmap; xform: number[]; edge: number[] }[]
  sky: ImageBitmap
  mean: Vec
  sun: Vec
  workshop: WorkshopBox[]
  interiors?: Partial<Record<Interior, WorkshopBox[]>>
}

interface Slot {
  at: number
  len: number
}

export function unpack(file: ArrayBuffer) {
  const length = new DataView(file).getUint32(0, true)
  const head = JSON.parse(new TextDecoder().decode(new Uint8Array(file, 4, length)))
  const data = 4 + length
  const floats = ({ at, len }: Slot) => new Float32Array(file, data + at, len)
  const ints = ({ at, len }: Slot) => new Uint32Array(file, data + at, len)
  return {
    site: (head.site ?? 'woods') as Site,
    surface: head.surface
      ? new Uint8Array(file, data + head.surface.at, head.surface.len * 4)
      : new Uint8Array(0),
    grid: { ...head.grid, heights: floats(head.grid.heights) } as Grid,
    rings: head.rings.map((r: { step: number; verts: Slot; indices: Slot }) => ({
      step: r.step,
      verts: floats(r.verts),
      indices: ints(r.indices),
    })) as Assets['rings'],
    trees: head.trees.map((t: { crown: [number, number]; stand: Slot }) => ({
      crown: t.crown,
      stand: floats(t.stand),
    })) as Assets['trees'],
    ortho: head.ortho as { xform: number[]; fade: number[] }[],
    mean: head.mean as Vec,
    sun: head.sun as Vec,
    interiors: head.interiors as Assets['interiors'],
    workshop: (head.workshop ?? []) as WorkshopBox[],
  }
}

export async function load(version: string, site: Site = 'woods'): Promise<Assets> {
  const get = async (file: string | URL) => {
    const reply = await fetch(file)
    if (!reply.ok) throw new Error(`${file}: ${reply.status}`)
    return reply
  }
  const part = (file: string) =>
    new URL(`scene/${version}/${site === 'woods' ? '' : `${site}/`}${file}`, document.baseURI)
  const picture = async (file: string | URL) => createImageBitmap(await (await get(file)).blob())
  const { ortho, ...scene } = unpack(await (await get(part('scene.bin'))).arrayBuffer())
  if (scene.site !== site) throw new Error('scene identity')
  const [sky, ...photos] = await Promise.all([
    picture(SKY),
    ...ortho.map(async ({ xform, fade }, level) => ({
      image: await picture(part(`ortho${level}.jpg`)),
      xform,
      edge: fade,
    })),
  ])
  return { ...scene, photos, sky }
}
