import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { Animator, Group, InstancedMesh, Mesh, SkinnedMesh, mat4, parseGlb } from '@ragnarok/engine'
import { describe, expect, it } from 'vitest'
import { Animals } from '@/entities/presenters/animals'
import type { Entity } from '@/entities/units'
import { DEATH_BLAST, DEATH_BODY, FLAG_DEAD, KIND_DEER, KIND_STAG } from '@/net/codec'
import type { Gore } from '@/render/gore'
import { AnimalModel, animalHerds, clipFor, parseAnimalModel } from '@/render/animal'
import { animationFocus } from '@/render/character'

function load(kind: number, name: string) {
  const bytes = readFileSync(resolve(process.cwd(), `public/models/${name}.glb`))
  // A copy made here, so it is an ArrayBuffer of the realm the loader checks against.
  const copy = new Uint8Array(bytes.length)
  copy.set(bytes)
  parseAnimalModel(kind, copy.buffer)
}

/** The model as the glTF has it, before the game makes its materials the game's own. */
function parseGlbOf(name: string) {
  const bytes = readFileSync(resolve(process.cwd(), `public/models/${name}.glb`))
  const copy = new Uint8Array(bytes.length)
  copy.set(bytes)
  return parseGlb(copy.buffer)
}

describe('animal models', () => {
  it.each([
    ['deer', KIND_DEER],
    ['stag', KIND_STAG],
  ])('the %s has the idle, graze, walk, gallop and death clips the game plays, baked for its herd', (name, kind) => {
    load(kind, name)
    const herd = animalHerds().get(kind)!
    expect(herd.crowd.meshCount).toBeGreaterThan(0)
    // The stag's antlers ride on its head bone, unskinned.
    expect(herd.parts.length > 0).toBe(name === 'stag')
    expect([...herd.clips].sort()).toEqual(['death', 'gallop', 'graze', 'idle', 'walk'])
  })

  it.each([
    ['deer', KIND_DEER],
    ['stag', KIND_STAG],
  ])('the %s’s herd poses it as the clips pose the model', (name, kind) => {
    load(kind, name)
    const herd = animalHerds().get(kind)!
    const asset = parseGlbOf(name)
    const body = asset.scene.clone()
    const animator = new Animator(body, asset.clips)
    let skinned: SkinnedMesh | null = null
    const rigid: Mesh[] = []
    body.traverse((node) => {
      if (!skinned && node instanceof SkinnedMesh) skinned = node
      else if (node instanceof Mesh && !(node instanceof SkinnedMesh)) rigid.push(node)
    })
    const { bones, inverseBind } = (skinned as unknown as SkinnedMesh).skeleton
    const pose = new Float32Array(herd.poseSize)
    const expected = mat4.create()
    let worst = 0
    // On a baked frame, between two, and across a blend of two clips.
    for (const [walk, gallop, wWalk] of [[0.4, 0, 1], [0.41, 0, 1], [0.3, 0.2, 0.6]] as const) {
      for (const action of animator.actions.values()) action.weight = 0
      animator.action('walk')!.weight = wWalk
      animator.action('walk')!.time = walk
      animator.action('gallop')!.weight = 1 - wWalk
      animator.action('gallop')!.time = gallop
      animator.apply()
      body.updateWorld(true)
      herd.pose([{ name: 'walk', time: walk, weight: wWalk }, { name: 'gallop', time: gallop, weight: 1 - wWalk }], pose)
      bones.forEach((bone, b) => {
        mat4.multiply(expected, bone.matrixWorld, inverseBind.subarray(b * 16, b * 16 + 16))
        for (let k = 0; k < 16; k++) worst = Math.max(worst, Math.abs(expected[k]! - pose[b * 16 + k]!))
      })
      rigid.forEach((part, p) => {
        const at = (bones.length + p) * 16
        for (let k = 0; k < 16; k++) worst = Math.max(worst, Math.abs(part.matrixWorld[k]! - pose[at + k]!))
      })
    }
    // Between two frames baked a 30th of a second apart the matrices are interpolated, not the turns,
    // which puts a limb up to a centimetre or two off; a cross-fade is blended as the clips themselves are.
    expect(worst).toBeLessThan(0.02)
  })

  it.each([
    ['deer', KIND_DEER],
    ['stag', KIND_STAG],
  ])('the %s’s herd draws it coarser further off, from copies on its own skeleton', (name, kind) => {
    load(kind, name)
    const herd = animalHerds().get(kind)!
    herd.coarsen()
    const meshes: InstancedMesh[] = []
    herd.root.traverse((node) => {
      if (node instanceof InstancedMesh) meshes.push(node)
    })
    const triangles = (level: number) => meshes.reduce((sum, mesh) => sum + (level < 0 ? mesh.geometry : mesh.levels![level]!.geometry).indices!.length / 3, 0)
    const whole = triangles(-1)
    // Each level keeps no more than its share; the coarsest about a tenth of the whole.
    expect(triangles(0)).toBeLessThanOrEqual(whole * 0.5 + 3 * meshes.length)
    expect(triangles(1)).toBeLessThanOrEqual(whole * 0.2 + 3 * meshes.length)
    expect(triangles(2)).toBeLessThanOrEqual(whole * 0.08 + 3 * meshes.length)
    for (const mesh of meshes) {
      expect(mesh.levels!.map((level) => level.from)).toEqual([25, 60, 120])
      expect(mesh.shadowLevel).toBe(1)
      // A skinned copy is moved by the model's own bones.
      for (const level of mesh.levels!) if (mesh.skin && level.geometry.joints) expect(Math.max(...level.geometry.joints)).toBeLessThan(herd.bones)
    }
  })

  it('draws a herd of two hundred at once, every one in its own place', () => {
    load(KIND_STAG, 'stag')
    const herd = animalHerds().get(KIND_STAG)!
    const stags = Array.from({ length: 200 }, (_, i) => {
      const stag = new AnimalModel(KIND_STAG)
      stag.update([i * 3, 0, -i], 0, true, 1 / 60)
      return stag
    })
    herd.flush()
    expect(herd.crowd.drawn).toBe(200)
    expect(herd.parts[0]!.count).toBe(200)
    // The antlers of the last one are about where it stands.
    const m = herd.parts[0]!.matrices
    expect(Math.abs(m[199 * 16 + 12]! - 597)).toBeLessThan(2)
    for (const stag of stags) stag.dispose()
    herd.flush()
    expect(herd.crowd.drawn).toBe(0)
  })

  it('is posed only every fourth frame far off, and drawn where it is every frame', () => {
    load(KIND_DEER, 'deer')
    const deer = new AnimalModel(KIND_DEER)
    const pose = (deer as unknown as { pose: Float32Array }).pose
    Object.assign(animationFocus, { x: 1000, y: 0, z: 0, radius: 40, zoom: 1, frame: 0 })
    let posed = 0
    let before = pose.slice()
    for (let frame = 0; frame < 16; frame++) {
      animationFocus.frame = frame
      deer.update([0, 0, -frame * 0.02], 0, false, 1 / 60)
      if (pose.some((v, i) => v !== before[i])) posed++
      before = pose.slice()
    }
    expect(posed).toBeLessThanOrEqual(5)
    expect(deer.root.position.z).toBeCloseTo(-0.3)
    Object.assign(animationFocus, { x: 0, y: 0, z: 0, radius: Infinity, zoom: 1, frame: 0 })
    deer.dispose()
  })

  it('grazes standing, walks slowly and gallops fast', () => {
    expect(clipFor(0, true)).toBe('graze')
    expect(clipFor(0, false)).toBe('idle')
    expect(clipFor(1.3, true)).toBe('walk')
    expect(clipFor(9, false)).toBe('gallop')
    expect(clipFor(9, false, true)).toBe('death')
  })

  it('stands where it is put, facing its yaw, and blends into a gallop as it runs', () => {
    load(KIND_DEER, 'deer')
    const deer = new AnimalModel(KIND_DEER)
    deer.update([3, 1, -4], 0.5, true, 1 / 60)
    expect(deer.root.position.toArray()).toEqual([3, 1, -4])
    expect(deer.root.rotation.y).toBeCloseTo(0.5)
    for (let i = 0; i < 60; i++) deer.update([3, 1, -4], 0.5, true, 1 / 60)
    expect(deer.playing).toBe('graze')
    for (let i = 1; i <= 60; i++) deer.update([3, 1, -4 - (9 * i) / 60], 0, false, 1 / 60)
    expect(deer.playing).toBe('gallop')
    deer.dispose()
  })
})

describe('animal blood', () => {
  const frame = (now: number) => ({ tick: 0, dt: 1 / 60, now, localId: null })
  const deer = (more: Partial<Entity> = {}): { entity: Entity; velocity: [number, number] } => ({
    entity: { kind: { kind: KIND_DEER }, place: { x: 1, y: 2, z: 3 }, heading: { yaw: 0 }, flags: { flags: 1, stance: 0, held: 0 }, ...more } as Entity,
    velocity: [0, 0],
  })
  const struck = (count: number, amount: number) => ({ count, part: 0, amount, yaw: 0.5, x: 0, y: 0, z: 0 })
  function setup() {
    load(KIND_DEER, 'deer')
    const calls = { wound: 0, fell: [] as [number, number][], drip: 0 }
    const gore = {
      wound: () => calls.wound++,
      fell: (_: unknown, style: number, _from: number, pieces: unknown[]) => calls.fell.push([style, pieces.length]),
      dripAt: () => calls.drip++,
    } as unknown as Gore
    const animals = new Animals({ root: new Group(), blobFoot: () => {}, gore })
    return { animals, calls }
  }

  it('bleeds for each new hit, not for one it took before it was first drawn, and drips while wounded', () => {
    const { animals, calls } = setup()
    animals.update(7, deer({ struck: struck(2, 10) }), frame(0))
    expect(calls.wound).toBe(0)
    animals.update(7, deer({ struck: struck(3, 30) }), frame(16))
    animals.update(7, deer({ struck: struck(3, 30) }), frame(32))
    expect(calls.wound).toBe(1)
    for (let t = 48; t < 3000; t += 16) animals.update(7, deer({ struck: struck(3, 30) }), frame(t))
    expect(calls.drip).toBeGreaterThan(4)
  })

  it('falls and bleeds out when shot dead, and is torn into pieces by a blast', () => {
    const { animals, calls } = setup()
    animals.update(1, deer(), frame(0))
    animals.update(1, deer({ flags: { flags: 1 | FLAG_DEAD, stance: 0, held: 0 }, fell: { style: DEATH_BODY }, struck: struck(1, 60) }), frame(16))
    animals.update(2, deer(), frame(0))
    animals.update(2, deer({ flags: { flags: 1 | FLAG_DEAD, stance: 0, held: 0 }, fell: { style: DEATH_BLAST } }), frame(16))
    expect(calls.fell).toEqual([[DEATH_BODY, 0], [DEATH_BLAST, 10]])
    // One already lying dead when first drawn is just lying there.
    animals.update(3, deer({ flags: { flags: 1 | FLAG_DEAD, stance: 0, held: 0 }, fell: { style: DEATH_BODY } }), frame(0))
    expect(calls.fell.length).toBe(2)
  })
})
