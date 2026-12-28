import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { InstancedMesh, Mesh, SkinnedMesh, mat4, type Node } from '@ragnarok/engine'
import { afterEach, beforeAll, describe, expect, it } from 'vitest'
import { Character, Crowd, UNIFORM_SURFACE, animationFocus, parseCharacter } from '@/render/character'
import { ITEM_AK5, ITEM_REVOLVER } from '@/sim/items'
import { BACKPACK_MODEL } from '@/render/backpack'
import { readModels, posed } from './helpers'

beforeAll(() => readModels(BACKPACK_MODEL))

const file = resolve(process.cwd(), 'public/models/player.glb')

async function crowd() {
  const bytes = readFileSync(file)
  const copy = new Uint8Array(bytes.length)
  copy.set(bytes)
  const c = new Crowd()
  c.use(await parseCharacter(copy.buffer))
  return posed(c)
}

/** Puts the camera `distance` metres from the origin, posing everyone every frame. */
function cameraAt(distance: number) {
  Object.assign(animationFocus, { x: distance, y: 0, z: 0, radius: Infinity, zoom: 1 })
}

/** Runs the character for `seconds` at the origin, moving at (vx, vz) while facing `yaw` and aiming `pitch`. */
function run(c: Crowd, person: Character, yaw: number, vx: number, vz: number, seconds = 1, pitch = 0) {
  for (let t = 0; t < seconds; t += 1 / 60) {
    person.update([0, 0.85, 0], yaw, vx, vz, true, 1 / 60, pitch)
    c.flush()
  }
}

/** The far crowd's meshes that draw anyone this frame. */
function farMeshes(c: Crowd): InstancedMesh[] {
  return c.far!.root.children.filter((node): node is InstancedMesh => node instanceof InstancedMesh && node.count > 0)
}

afterEach(() => cameraAt(0))

describe('The far crowd', () => {
  it('takes a soldier past the layer’s range out of the scene and draws it instanced', async () => {
    const c = await crowd()
    const person = new Character(c, 3)
    person.held = ITEM_AK5
    cameraAt(100)
    run(c, person, 0, 0, -3)
    const model = c.root.children.find((node) => node !== c.far!.root)
    expect(model).toBeUndefined()
    expect(c.far!.drawn).toBe(1)
    // The body worn and the gun in hand, as the clone shows them.
    const shown = farMeshes(c)
    expect(shown.length).toBeGreaterThan(1)
    expect(shown.every((mesh) => mesh.count === 1)).toBe(true)
    c.dispose()
  })

  it('draws the uniform by its baked surface as the clone does, and nothing else', async () => {
    const c = await crowd()
    const clone = (new Character(c, 3) as unknown as { object: Node }).object
    for (const root of [clone, c.far!.root]) {
      const baked = new Set<string>()
      root.traverse((node) => {
        if (!(node instanceof Mesh)) return
        const { name, normalMap, surface } = node.material
        if (normalMap || surface) baked.add(name)
        if (name === 'uniform') expect([normalMap, surface]).toEqual([UNIFORM_SURFACE.normal, UNIFORM_SURFACE.surface])
      })
      expect([...baked]).toEqual(['uniform'])
    }
    c.dispose()
  })

  it('poses it as its own clone would be drawn', async () => {
    const c = await crowd()
    const person = new Character(c, 5)
    person.held = ITEM_REVOLVER
    cameraAt(100)
    // Walking off to one side and aiming up: the clips, the twist at the waist and the aim's bend.
    run(c, person, 0.7, 2, -1, 1, 0.4)
    const mesh = farMeshes(c)[0]!
    const skin = mesh.skin!
    // The engine's own way: each bone's world matrix by the scene graph, times its inverse bind, its
    // bones given the pose the WASM drew it in.
    const clone = (person as unknown as { object: Node }).object
    ;(person as unknown as { materialize(): void }).materialize()
    clone.updateWorldMatrix(true, true)
    let skinned: SkinnedMesh | null = null
    clone.traverse((node) => {
      if (!skinned && node instanceof SkinnedMesh) skinned = node
    })
    const { bones, inverseBind } = (skinned as unknown as SkinnedMesh).skeleton
    const expected = mat4.create()
    let worst = 0
    bones.forEach((bone, b) => {
      mat4.multiply(expected, bone.matrixWorld, inverseBind.subarray(b * 16, b * 16 + 16))
      for (let k = 0; k < 16; k++) worst = Math.max(worst, Math.abs(expected[k]! - skin.current()[b * 16 + k]!))
    })
    expect(worst).toBeLessThan(1e-4)
    c.dispose()
  })

  it('gives a soldier back to the scene as the camera comes near', async () => {
    const c = await crowd()
    const person = new Character(c, 7)
    cameraAt(100)
    run(c, person, 0, 0, -3, 0.2)
    expect(c.far!.drawn).toBe(1)
    cameraAt(5)
    run(c, person, 0, 0, -3, 0.2)
    expect(c.far!.drawn).toBe(0)
    expect(c.root.children.length).toBe(2)
    c.dispose()
  })

  it('leaves one with a backpack on to be drawn as its own clone', async () => {
    const c = await crowd()
    const person = new Character(c, 9)
    person.pack = true
    cameraAt(100)
    run(c, person, 0, 0, -3, 0.2)
    expect(c.far!.drawn).toBe(0)
    c.dispose()
  })
})
