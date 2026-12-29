import { beforeAll, describe, expect, it } from 'vitest'
import { Group, type Node } from '@ragnarok/engine'
import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { CARGO_CHUTE_MODEL, CargoChutes } from '@/render/cargochutes'

beforeAll(() => {
  const bytes = readFileSync(resolve(process.cwd(), 'public/models/cargo_chute.glb'))
  // A copy made here, so it is an ArrayBuffer of the realm the loader checks against.
  const copy = new Uint8Array(bytes.length)
  copy.set(bytes)
  CARGO_CHUTE_MODEL.read(copy.buffer)
})

describe('a dropped vehicle\'s canopies', () => {
  const seen = (scene: Group) => {
    const shown: string[] = []
    const walk = (node: Node) => {
      if (!node.visible) return
      // A part's meshes, one a material, are named after it.
      if (/^(stage|heap|sling)/.test(node.name)) shown.push(node.name)
      else node.children.forEach(walk)
    }
    walk(scene)
    return shown.sort()
  }

  it('fills three over the vehicle on one sling, leaves them in heaps round it once it is down, and takes them away', () => {
    const scene = new Group()
    const chutes = new CargoChutes(scene, { at: () => 0 })
    const eye = { x: 0, y: 10, z: 60 }
    for (let frame = 0; frame < 120; frame++) {
      chutes.hang(7, [0, 40 - frame * 0.1, 0], [0, 0, 0, 1], Math.min(1, frame / 60))
      chutes.frame(1 / 60, eye)
    }
    expect(seen(scene)).toEqual(['sling', 'stage_3', 'stage_3', 'stage_3'])
    chutes.hang(7, [0, 1, 0], [0, 0, 0, 1], 1)
    for (let frame = 0; frame < 180; frame++) chutes.frame(1 / 60, eye)
    expect(seen(scene)).toEqual(['heap', 'heap', 'heap'])
    for (let frame = 0; frame < 400; frame++) chutes.frame(1 / 60, eye)
    expect(seen(scene)).toEqual([])
    chutes.dispose()
  })
})
