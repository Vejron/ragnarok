import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { InstancedMesh } from '@ragnarok/engine'
import { beforeAll, expect, it } from 'vitest'
import type { Front } from '@/front'
import { parseBattleModel, type BattleModel } from '@/render/battle'
import { BattleFlags } from '@/render/flags'
import { TEAM_BLUE, TEAM_RED } from '@/sim/consts'

let model: BattleModel

beforeAll(async () => {
  model = await parseBattleModel(new Uint8Array(readFileSync(resolve(process.cwd(), 'public/models/battle.glb'))).buffer)
})

const place = (poleX: number, owner: number, taker = 0, progress = 0) => ({ name: '', x: poleX + 5, z: 0, poleX, poleZ: 0, radius: 45, owner, taker, progress, contested: false })

it('a pole stands at every place on loaded ground, flying its holder’s flag lower the more of it is taken, in strips near by and whole far off', () => {
  const flags = new BattleFlags(model)
  const front = { places: [place(0, TEAM_BLUE), place(40, TEAM_BLUE, TEAM_RED, 0.25), place(80, 0), place(400, TEAM_RED), place(500, TEAM_RED)] } as unknown as Front
  flags.told(front)
  flags.update({ x: 0, z: 0 }, 1000, 600, 1 / 60, (x) => (x === 500 ? null : 12))
  const drawn = (geometry: unknown) => {
    const mesh = flags.root.children.find((node): node is InstancedMesh => node instanceof InstancedMesh && node.geometry === geometry)!
    return Array.from({ length: mesh.count }, (_, i) => mesh.matrices.slice(i * 16 + 12, i * 16 + 15))
  }
  // Not the one whose ground is not there yet.
  expect(drawn(model.pole).map(([x, y]) => [x, y])).toEqual([[0, 12], [40, 12], [80, 12], [400, 12]])
  const blue = model.sides.get(TEAM_BLUE)!, red = model.sides.get(TEAM_RED)!
  for (const strip of blue.strips) expect(drawn(strip)).toHaveLength(2)
  const [whole, half] = drawn(blue.strips[0])
  expect(whole![1]! - half![1]!).toBeGreaterThan(2)
  expect(half![1]!).toBeGreaterThan(13)
  expect(drawn(blue.flag)).toHaveLength(0)
  expect(drawn(red.flag)).toHaveLength(1)
  expect(drawn(red.strips[0])).toHaveLength(0)
  flags.dispose()
})
