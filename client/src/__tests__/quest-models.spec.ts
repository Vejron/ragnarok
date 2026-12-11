import { existsSync, readFileSync, writeFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { afterAll, beforeAll, describe, expect, it, vi } from 'vitest'
import { Group, Mesh, type Node } from '@ragnarok/engine'
import { buildBackpack } from '@/render/backpack'
import { DroneModel } from '@/render/drone'
import { LoiterModel } from '@/render/loiter'
import { MissileModel } from '@/render/missile'
import { MortarModel } from '@/render/mortar'
import { PakModel } from '@/render/pak'
import { buildParcel } from '@/render/parcel'
import { RaftModel } from '@/render/raft'
import { ShipModel } from '@/render/ship'
import { ShipGunModel } from '@/render/shipgun'
import { SubmarineModel } from '@/render/submarine'

// The Quest (`crates/quest`) draws every kind from a `.glb` file. The kinds the browser builds in code
// are written here into such files from the browser's own models, at rest: no one aboard, guns laid
// straight ahead, nothing burning. The browser does not read them. This spec fails when a file no
// longer says what its model does; `UPDATE_QUEST_MODELS=1 npx vitest run src/__tests__/quest-models.spec.ts`
// writes them again.
//
// What the Quest's reader (`vkengine::models`) takes: the node tree with each node's name, the opaque
// meshes in their materials' colours (times their vertex colours), a gun's traverse named `turret` and
// its elevation `gun` under it, and a propeller named `prop`. Effects (a glint, foam, a flame) are
// blended and left out. A double-sided surface (a sail) is written as both its faces.

const OUT = resolve(process.cwd(), 'public/models')

/** The model's root at rest, as `update` leaves it at the world's origin with no one aboard. */
type Built = { root: Group; update?: (...args: never[]) => void }
const atRest = (model: Built): Node => {
  ;(model.update as ((position: number[], rotation: number[], steer: number, seats: number[], turret: null) => void) | undefined)?.call(model, [0, 0, 0], [0, 0, 0, 1], 0, [], null)
  return model.root
}

/** A prize lying about (`LyingBackpacks`): raised off the ground and drawn larger than worn. */
const lying = (build: () => Group): Node => {
  const root = new Group()
  const model = build()
  model.position.set(0, 0.15, 0)
  model.scale.setScalar(1.6)
  root.add(model)
  return root
}

/** Each file written, what it holds, and the nodes renamed to what the Quest looks for. */
const MODELS: { file: string; build: () => Node; renames?: Record<string, string> }[] = [
  { file: 'drone', build: () => atRest(new DroneModel(1)) },
  { file: 'loiter', build: () => atRest(new LoiterModel(1)) },
  { file: 'missile', build: () => atRest(new MissileModel(1)) },
  { file: 'mortar', build: () => atRest(new MortarModel(1)), renames: { mount: 'turret' } },
  { file: 'pak', build: () => atRest(new PakModel(1)), renames: { mount: 'turret' } },
  { file: 'raft', build: () => atRest(new RaftModel(1)) },
  { file: 'ship', build: () => atRest(new ShipModel(1)) },
  { file: 'ship_gun', build: () => atRest(new ShipGunModel(1)), renames: { mount: 'turret' } },
  { file: 'submarine', build: () => atRest(new SubmarineModel(1)) },
  { file: 'parcel', build: () => lying(buildParcel) },
  { file: 'backpack', build: () => lying(buildBackpack) },
]

/** Numbers in the description rounded, so a file is the same however the floats came out. */
const round = (value: number) => Math.round(value * 1e6) / 1e6 || 0

/** A `.glb` of the tree under `root`. */
function glb(root: Node, name: string, renames: Record<string, string>): Uint8Array {
  const chunks: Uint8Array[] = []
  let length = 0
  const views: object[] = []
  const accessors: object[] = []
  const nodes: Record<string, unknown>[] = []
  const meshes: object[] = []
  const materials: object[] = []
  const materialIndex = new Map<string, number>()

  /** Adds `data` to the buffer as a view and an accessor of `type` (`VEC3`…) in `component` (5126 float, 5125 uint). */
  const accessor = (data: Float32Array | Uint32Array, type: string, width: number, extra: object = {}) => {
    const bytes = new Uint8Array(data.buffer, data.byteOffset, data.byteLength)
    views.push({ buffer: 0, byteOffset: length, byteLength: bytes.length })
    chunks.push(bytes)
    length += bytes.length
    accessors.push({ bufferView: views.length - 1, componentType: data instanceof Float32Array ? 5126 : 5125, count: data.length / width, type, ...extra })
    return accessors.length - 1
  }

  const material = (mesh: Mesh) => {
    const { color, vertexColors } = mesh.material
    const factor = [color.r, color.g, color.b].map(round)
    const key = `${factor.join()}|${vertexColors}|${mesh.material.name}`
    let index = materialIndex.get(key)
    if (index === undefined) {
      materials.push({ name: mesh.material.name, pbrMetallicRoughness: { baseColorFactor: [...factor, 1], metallicFactor: 0, roughnessFactor: 1 } })
      index = materials.length - 1
      materialIndex.set(key, index)
    }
    return index
  }

  /** The mesh's triangles, its scale taken into them when it is not the same along every axis. */
  const primitive = (mesh: Mesh, stretch: [number, number, number] | null) => {
    const { geometry } = mesh
    const count = geometry.positions.length / 3
    const indices = geometry.indices ? Array.from(geometry.indices) : Array.from({ length: count }, (_, i) => i)
    const positions = Array.from(geometry.positions)
    const normals = geometry.normals ? Array.from(geometry.normals) : Array.from({ length: count * 3 }, (_, i) => (i % 3 === 1 ? 1 : 0))
    if (stretch) {
      for (let i = 0; i < count; i++) {
        let n2 = 0
        for (let k = 0; k < 3; k++) {
          positions[i * 3 + k]! *= stretch[k]!
          normals[i * 3 + k]! /= stretch[k]!
          n2 += normals[i * 3 + k]! ** 2
        }
        const n = Math.sqrt(n2) || 1
        for (let k = 0; k < 3; k++) normals[i * 3 + k]! /= n
      }
    }
    const width = mesh.material.vertexColors && geometry.colors ? geometry.colors.length / count : 0
    const colors = width ? Array.from(geometry.colors!) : []
    const side = mesh.material.side
    let triangles = side === 'back' ? [] : indices
    if (side !== 'front') {
      // The back faces: the same corners again, wound the other way and facing away.
      const first = positions.length / 3
      positions.push(...positions.slice(0, count * 3))
      normals.push(...normals.slice(0, count * 3).map((v) => -v))
      colors.push(...colors.slice(0, count * width))
      const back: number[] = []
      for (let i = 0; i < indices.length; i += 3) back.push(first + indices[i]!, first + indices[i + 2]!, first + indices[i + 1]!)
      triangles = [...triangles, ...back]
    }
    const low = [Infinity, Infinity, Infinity], high = [-Infinity, -Infinity, -Infinity]
    for (let i = 0; i < positions.length; i++) {
      low[i % 3] = Math.min(low[i % 3]!, positions[i]!)
      high[i % 3] = Math.max(high[i % 3]!, positions[i]!)
    }
    const attributes: Record<string, number> = {
      POSITION: accessor(new Float32Array(positions), 'VEC3', 3, { min: low.map(round), max: high.map(round) }),
      NORMAL: accessor(new Float32Array(normals), 'VEC3', 3),
    }
    if (width) attributes.COLOR_0 = accessor(new Float32Array(colors), width === 4 ? 'VEC4' : 'VEC3', width)
    return { attributes, indices: accessor(new Uint32Array(triangles), 'SCALAR', 1), material: material(mesh) }
  }

  /** Writes `node` and what hangs under it, returning its index, or -1 for what is not drawn. */
  const write = (node: Node, nameOf: string): number => {
    if (!node.visible) return -1
    const mesh = node instanceof Mesh ? node : null
    if (mesh && (mesh.material.blend !== 'opaque' || mesh.geometry.positions.length === 0)) return -1
    const { x: sx, y: sy, z: sz } = node.scale
    const even = Math.abs(sx - sy) < 1e-6 && Math.abs(sy - sz) < 1e-6
    expect(even || (mesh && node.children.length === 0), `${name}: a group stretched unevenly`).toBeTruthy()
    const entry: Record<string, unknown> = { name: renames[nameOf] ?? nameOf }
    const { x, y, z } = node.position
    if (x || y || z) entry.translation = [x, y, z].map(round)
    const q = node.quaternion
    if (q.x || q.y || q.z || q.w !== 1) entry.rotation = [q.x, q.y, q.z, q.w].map(round)
    if (even && sx !== 1) entry.scale = [sx, sy, sz].map(round)
    const index = nodes.length
    nodes.push(entry)
    if (mesh) {
      meshes.push({ primitives: [primitive(mesh, even ? null : [sx, sy, sz])] })
      entry.mesh = meshes.length - 1
    }
    const children = node.children.map((child) => write(child, child.name)).filter((child) => child >= 0)
    if (children.length) entry.children = children
    return index
  }
  write(root, name)

  const json = {
    asset: { version: '2.0', generator: 'client/src/__tests__/quest-models.spec.ts' },
    scene: 0,
    scenes: [{ nodes: [0] }],
    nodes,
    meshes,
    materials,
    accessors,
    bufferViews: views,
    buffers: [{ byteLength: length }],
  }
  const text = new TextEncoder().encode(JSON.stringify(json))
  const jsonLength = Math.ceil(text.length / 4) * 4
  const binLength = Math.ceil(length / 4) * 4
  const out = new Uint8Array(12 + 8 + jsonLength + 8 + binLength)
  const view = new DataView(out.buffer)
  view.setUint32(0, 0x46546c67, true)
  view.setUint32(4, 2, true)
  view.setUint32(8, out.length, true)
  view.setUint32(12, jsonLength, true)
  view.setUint32(16, 0x4e4f534a, true)
  out.fill(0x20, 20, 20 + jsonLength)
  out.set(text, 20)
  view.setUint32(20 + jsonLength, binLength, true)
  view.setUint32(24 + jsonLength, 0x004e4942, true)
  let at = 28 + jsonLength
  for (const chunk of chunks) {
    out.set(chunk, at)
    at += chunk.length
  }
  return out
}

describe("the Quest's models of the kinds the browser builds in code", () => {
  // The models animate by the clock and a flame flickers by chance: held still, a file comes out the same each run.
  beforeAll(() => {
    vi.spyOn(performance, 'now').mockReturnValue(1000)
    vi.spyOn(Math, 'random').mockReturnValue(0.5)
  })
  afterAll(() => vi.restoreAllMocks())

  for (const { file, build, renames } of MODELS) {
    it(`${file}.glb is the browser's model`, () => {
      const bytes = glb(build(), file, renames ?? {})
      const path = resolve(OUT, `${file}.glb`)
      if (process.env.UPDATE_QUEST_MODELS) writeFileSync(path, bytes)
      expect(existsSync(path), `${path} is missing: run UPDATE_QUEST_MODELS=1 npx vitest run src/__tests__/quest-models.spec.ts`).toBe(true)
      expect(Buffer.compare(readFileSync(path), Buffer.from(bytes)), `${file}.glb is stale: run UPDATE_QUEST_MODELS=1 npx vitest run src/__tests__/quest-models.spec.ts`).toBe(0)
    })
  }

  it('names a towed gun\'s traverse and elevation as the Quest looks for them', () => {
    const names = (node: Node): string[] => [node.name, ...node.children.flatMap(names)]
    const mortar = names(atRest(new MortarModel(1)))
    expect(mortar).toContain('mount')
    expect(mortar).toContain('gun')
    expect(names(atRest(new SubmarineModel(1)))).toContain('prop')
  })
})
