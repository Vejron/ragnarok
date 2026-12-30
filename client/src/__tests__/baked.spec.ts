import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { beforeAll, describe, expect, it } from 'vitest'
import { Mesh, Vector3, type Geometry, type LevelData, type Node } from '@ragnarok/engine'
import { openBasis } from '@/render/basis'
import { AmvModel } from '@/render/amv'
import { BV206_SURFACE, Bv206Model, parseBv206Model } from '@/render/bv206'
import { AMV_SURFACE, ARMY_JEEP_SURFACE, CarModel, HIMARS_SURFACE, parseCarModel, RG32_SURFACE } from '@/render/car'
import { CARGO_PLANE_SURFACE, CargoPlaneModel, parseCargoPlaneModel } from '@/render/cargoplane'
import { HimarsModel } from '@/render/himars'
import { HUEY_SURFACE, HueyModel, parseHueyModel } from '@/render/huey'
import { PBV_SURFACE, PbvModel, parsePbvModel } from '@/render/pbv'
import { parsePe2Model, PE2_SURFACE, Pe2Model } from '@/render/pe2'
import { parsePlaneModel, PLANE_SURFACE, PlaneModel } from '@/render/plane'
import { Rg32Model } from '@/render/rg32'
import { STRF_SURFACE, StrfModel, parseStrfModel } from '@/render/strf'
import { STRV_SURFACE, StrvModel, parseStrvModel } from '@/render/strvs'
import { STRV122_SURFACE, Strv122Model, parseStrv122Model } from '@/render/strv122'
import { TANK_SURFACE, TankModel, parseTankModel } from '@/render/tank'
import { parseTitanModel, TITAN_SURFACE, TitanModel } from '@/render/titan'

const read = (path: string) => new Uint8Array(readFileSync(resolve(process.cwd(), path)))

/** The two channels of a texel of BC5 blocks, 0..255: each half of a block is two ends and a step between them for every texel. */
function texelOf({ levels, width }: LevelData, x: number, y: number): [number, number] {
  const block = ((y >> 2) * (width >> 2) + (x >> 2)) * 16
  const at = (y & 3) * 4 + (x & 3)
  const channel = (from: number) => {
    const data = levels[0]!.subarray(from, from + 8)
    const [a, b] = [data[0]!, data[1]!]
    const bits = data.subarray(2).reduce((sum, byte, i) => sum + byte * 2 ** (8 * i), 0)
    const step = Math.floor(bits / 2 ** (3 * at)) % 8
    if (step < 2) return step ? b : a
    if (a > b) return ((8 - step) * a + (step - 1) * b) / 7
    return step === 6 ? 0 : step === 7 ? 255 : ((6 - step) * a + (step - 1) * b) / 5
  }
  return [channel(block), channel(block + 8)]
}

let unpack: Awaited<ReturnType<typeof openBasis>>
const FILES = ['normal', 'surface'] as const
/** Every kind with a baked surface: its model's file, what it is drawn with, one of it, and the names of its body and of a wheel. */
const BAKED = [
  { file: 'bv206', surface: BV206_SURFACE, model: () => new Bv206Model(1), hull: 'hull', wheel: 'wheel_L_1' },
  { file: 'strf', surface: STRF_SURFACE, model: () => new StrfModel(1), hull: 'hull', wheel: 'wheel_L_1' },
  { file: 'pbv', surface: PBV_SURFACE, model: () => new PbvModel(1), hull: 'hull', wheel: 'wheel_L_1' },
  { file: 'tank', surface: TANK_SURFACE, model: () => new TankModel(1), hull: 'hull', wheel: 'wheel_L_1' },
  { file: 'strvs', surface: STRV_SURFACE, model: () => new StrvModel(1), hull: 'hull', wheel: 'wheel_L_1' },
  { file: 'strv122', surface: STRV122_SURFACE, model: () => new Strv122Model(1), hull: 'hull', wheel: 'wheel_L_1' },
  { file: 'rg32', surface: RG32_SURFACE, model: () => new Rg32Model(1), hull: 'body', wheel: 'wheel_FL' },
  { file: 'amv', surface: AMV_SURFACE, model: () => new AmvModel(1), hull: 'body', wheel: 'wheel_FL' },
  { file: 'himars', surface: HIMARS_SURFACE, model: () => new HimarsModel(1), hull: 'body', wheel: 'wheel_FL' },
  { file: 'army_jeep', surface: ARMY_JEEP_SURFACE, model: () => new CarModel('army_jeep', 1), hull: 'body', wheel: 'wheel_FL' },
  { file: 'titan', surface: TITAN_SURFACE, model: () => new TitanModel(1), hull: 'torso', wheel: 'foot_L' },
  { file: 'huey', surface: HUEY_SURFACE, model: () => new HueyModel(), hull: 'hull', wheel: 'rotor' },
  { file: 'pe2', surface: PE2_SURFACE, model: () => new Pe2Model(1), hull: 'hull', wheel: 'gear_L' },
  { file: 'plane', surface: PLANE_SURFACE, model: () => new PlaneModel(1), hull: 'hull', wheel: 'prop' },
  { file: 'cargo_plane', surface: CARGO_PLANE_SURFACE, model: () => new CargoPlaneModel(1), hull: 'hull', wheel: 'gear_L' },
]

beforeAll(async () => {
  unpack = await openBasis(read('src/render/basis.generated.wasm').buffer)
  await parseBv206Model(read('public/models/bv206.glb').buffer)
  await parseStrfModel(read('public/models/strf.glb').buffer)
  await parsePbvModel(read('public/models/pbv.glb').buffer)
  await parseTankModel(read('public/models/tank.glb').buffer)
  await parseStrvModel(read('public/models/strvs.glb').buffer)
  await parseStrv122Model(read('public/models/strv122.glb').buffer)
  await parseCarModel('rg32', read('public/models/rg32.glb').buffer)
  await parseCarModel('amv', read('public/models/amv.glb').buffer)
  await parseCarModel('himars', read('public/models/himars.glb').buffer)
  await parseCarModel('army_jeep', read('public/models/army_jeep.glb').buffer)
  await parseTitanModel(read('public/models/titan.glb').buffer)
  await parseHueyModel(read('public/models/huey.glb').buffer)
  await parsePe2Model(read('public/models/pe2.glb').buffer)
  await parsePlaneModel(read('public/models/plane.glb').buffer)
  await parseCargoPlaneModel(read('public/models/cargo_plane.glb').buffer)
})

/** A geometry's triangles, by their corners' numbers. */
function trianglesOf(geometry: Geometry): [number, number, number][] {
  const count = (geometry.indices?.length ?? geometry.positions.length / 3) / 3
  const corner = (i: number) => geometry.indices?.[i] ?? i
  return Array.from({ length: count }, (_, t) => [corner(t * 3), corner(t * 3 + 1), corner(t * 3 + 2)])
}

it('refuses a file that is not a baked surface', () => {
  expect(() => unpack(new Uint8Array(200), true)).toThrow()
})

it.each([...BAKED.map(({ file }) => file), 'player'])('unpacks the baked surface of %s to the same two channels for a GPU that reads blocks and for one that does not', (file) => {
  for (const name of FILES) {
    const packed = read(`public/models/${file}.${name}.ktx2`)
    const [blocks, plain] = [unpack(packed, true), unpack(packed, false)]
    expect(blocks.levels.length).toBe(Math.log2(blocks.width) + 1)
    expect(plain.levels.map((level) => level.length)).toEqual(blocks.levels.map((_, level) => (blocks.width >> level) ** 2 * 2))
    let most = 0
    for (let i = 0; i < 5000; i++) {
      const [x, y] = [(i * 7919) % blocks.width, (i * 104729) % blocks.height]
      const at = (y * plain.width + x) * 2
      texelOf(blocks, x, y).forEach((value, channel) => (most = Math.max(most, Math.abs(value - plain.levels[0]![at + channel]!))))
    }
    // BC5's own rounding.
    expect(most).toBeLessThan(12)
  }
})

describe.each(BAKED)('the baked surface of $file', ({ file, surface, model: make, hull, wheel }) => {
  it('is drawn on every solid part but the tracks, whose uvs count their links, glass, lamps and a pilot\'s cockpit', () => {
    const model = make()
    const cockpit = new Set<Node>()
    model.root.getObjectByName('cockpit')?.traverse((node) => void cockpit.add(node))
    model.root.traverse((node) => {
      if (!(node instanceof Mesh)) return
      const bare = cockpit.has(node) || node.material.name === 'glass' || !node.material.lit || /track_[LR]$/.test(node.name)
      expect(node.material.surface, node.name).toBe(bare ? null : surface.surface)
      if (!bare) expect(node.material.normalMap).toBe(surface.normal)
    })
    // Parts of several materials are still joined into one draw.
    let draws = 0
    model.root.getObjectByName(wheel)!.traverse((node) => void (draws += node instanceof Mesh ? 1 : 0))
    expect(draws).toBe(1)
    model.dispose()
  })

  it('leans out over the edges it rounds off, along and down the picture alike, so its relief is lit from the right side', () => {
    const normals = unpack(read(`public/models/${file}.normal.ktx2`), false)
    const model = make()
    // The painted body: the largest of its pieces.
    const body = model.root.getObjectByName(hull)!.children.filter((node): node is Mesh => node instanceof Mesh && node.material.normalMap !== null && node.material.name !== 'glass').sort((a, b) => b.geometry.positions.length - a.geometry.positions.length)[0]!
    const { positions, uvs } = body.geometry
    const at = (i: number) => new Vector3(positions[i * 3]!, positions[i * 3 + 1]!, positions[i * 3 + 2]!)
    const uv = (i: number) => new Vector3(uvs![i * 2]!, uvs![i * 2 + 1]!, 0)
    const triangles = trianglesOf(body.geometry)
    const facing = triangles.map(([a, b, c]) => at(b).sub(at(a)).cross(at(c).sub(at(a))).normalize())
    const key = (p: Vector3) => p.toArray().map((value) => Math.round(value * 1000)).join()
    // The faces on either side of each edge.
    const beside = new Map<string, number[]>()
    triangles.forEach((corners, t) => corners.forEach((a, i) => {
      const edge = [key(at(a)), key(at(corners[(i + 1) % 3]!))].sort().join('|')
      beside.set(edge, [...(beside.get(edge) ?? []), t])
    }))
    const leans = { across: [0, 0], down: [0, 0] }
    triangles.forEach((corners, t) => corners.forEach((a, i) => {
      const [b, c] = [corners[(i + 1) % 3]!, corners[(i + 2) % 3]!]
      const faces = beside.get([key(at(a)), key(at(b))].sort().join('|'))!
      if (faces.length !== 2) return
      const other = faces.find((face) => face !== t)
      const [p, q, r] = [at(a), at(b), at(c)]
      const long = p.distanceTo(q)
      const out = q.clone().sub(p).normalize().cross(facing[t]!)
      const deep = -r.clone().sub(p).dot(out)
      // Outward edges of about a right angle, on faces wide enough to have a flat middle.
      if (other === undefined || long < 0.1 || deep < 0.05 || facing[other]!.dot(facing[t]!) > 0.5 || facing[other]!.dot(out) < 0.5) return
      // Just inside the edge's middle, in the picture.
      const [ua, ub, uc] = [uv(a), uv(b), uv(c)]
      const middle = ua.clone().add(ub).multiplyScalar(0.5)
      const spot = middle.clone().lerp(uc, 0.004 / deep)
      // The way out over it there: square to the edge, away from the far corner.
      const along = ub.clone().sub(ua).normalize()
      const outward = middle.sub(uc)
      outward.sub(along.multiplyScalar(outward.dot(along)))
      const texel = (Math.floor(spot.y * normals.height) * normals.width + Math.floor(spot.x * normals.width)) * 2
      const lean = [normals.levels[0]![texel]! - 128, normals.levels[0]![texel + 1]! - 128]
      const way = Math.abs(outward.x) > Math.abs(outward.y) ? 0 : 1
      if (Math.abs(lean[way]!) < 8) return
      const tally = way ? leans.down : leans.across
      tally[lean[way]! * [outward.x, outward.y][way]! > 0 ? 0 : 1]!++
    }))
    // Not all: an edge that stands on another part runs into it, and leans the other way.
    for (const [right, wrong] of [leans.across, leans.down]) {
      expect(right! + wrong!).toBeGreaterThan(20)
      expect(right! / (right! + wrong!)).toBeGreaterThan(0.65)
    }
    model.dispose()
  })
})
