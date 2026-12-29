import { afterEach, expect, it, vi } from 'vitest'
import type { ShaderMaterial } from '@ragnarok/engine'
import { emptyAtlas, IMPOSTOR_ATLAS_PX } from '@/render/impostors'
import { leafSpray } from '@/render/leafspray'
import { bakeTreesAgain, bakeTreesAhead, type BakeReply } from '@/render/treebake'
import { buildTrees } from '@/render/trees'
import { TREE_PINE, type Tree } from '@/world'

const tree: Tree = { x: 0, z: 0, base: 0, height: 10, crown: 3, kind: TREE_PINE, solid: true, trunkRadius: 0.2, trunkHeight: 8 }

/** Workers that answer when the test says so. */
function workers() {
  const made: { onmessage?: (event: { data: BakeReply }) => void }[] = []
  vi.stubGlobal('Worker', class {
    onmessage?: (event: { data: BakeReply }) => void
    constructor() {
      made.push(this)
    }
    postMessage() {}
    terminate() {}
  })
  return { made, say: (data: BakeReply) => made[made.length - 1]!.onmessage!({ data }) }
}

afterEach(() => vi.unstubAllGlobals())

it('draws trees built before their impostors are baked with blank ones, and with the baked ones once they come, on a new graphics device too', async () => {
  const { made, say } = workers()
  const bake = bakeTreesAhead()
  say({ kind: 'leaves', spray: leafSpray() })
  await bake.leaves
  const { impostorAlbedo, impostorNormalDepth } = (buildTrees([tree])[0]!.material as ShaderMaterial).textures as Record<string, { source: { data: Uint8Array; width: number }; version: number }>
  const widths = () => [impostorAlbedo!.source.width, impostorNormalDepth!.source.width]
  expect(widths()).toEqual([1, 1])

  const atlas = emptyAtlas()
  say({ kind: 'atlas', atlas })
  await bake.done
  expect(widths()).toEqual([IMPOSTOR_ATLAS_PX, IMPOSTOR_ATLAS_PX])
  expect(impostorAlbedo!.source.data).toBe(atlas.albedo)
  expect(impostorNormalDepth!.source.data).toBe(atlas.normalDepth)

  bakeTreesAgain()
  expect(made).toHaveLength(2)
  expect(widths()).toEqual([1, 1])
  say({ kind: 'atlas', atlas: emptyAtlas() })
  expect(widths()).toEqual([IMPOSTOR_ATLAS_PX, IMPOSTOR_ATLAS_PX])
})
