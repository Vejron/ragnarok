/// <reference lib="webworker" />
import { IMPOSTOR_ATLAS_PX } from './impostors'
import { adoptLeafSpray, leafSpray, LEAF_SPRAY_PX, LEAF_SPRAY_WIDTH } from './leafspray'
import { setWinter } from './season'
import type { BakeAsk, BakeReply } from './treebake'
import { bakeTreeAtlas, treeSolids } from './trees'
import { keepPictures, keptPicture, nameOf } from './treekeep'

/*
 * Makes the trees' pictures off the main thread while the game starts (`bakeTreesAhead`), or finds the ones
 * an earlier load kept: told the season, it answers with the leaves' picture and then the impostors' atlas,
 * puts away what it had to make, and ends.
 */

declare const self: DedicatedWorkerGlobalScope

const reply = (message: BakeReply, moved: Transferable[] = []) => self.postMessage(message, moved)

self.onmessage = async ({ data }: MessageEvent<BakeAsk>) => {
  try {
    await bake(data)
  } catch (error) {
    reply({ kind: 'failed', message: error instanceof Error ? error.message : String(error) })
  }
  self.close()
}

async function bake({ winter, sources }: BakeAsk) {
  setWinter(winter)
  const name = sources && nameOf([sources, String(winter), ...treeSolids().flatMap((solid) => [solid.positions, solid.normals, solid.colors, solid.uvs, solid.custom, solid.indices])])
  const atlasBytes = IMPOSTOR_ATLAS_PX * IMPOSTOR_ATLAS_PX * 4
  const [keptLeaves, keptAlbedo, keptNormalDepth] = name
    ? await Promise.all([
        keptPicture(name, 'leaves', LEAF_SPRAY_WIDTH * LEAF_SPRAY_PX * 4),
        keptPicture(name, 'albedo', atlasBytes),
        keptPicture(name, 'normal-depth', atlasBytes),
      ])
    : [null, null, null]
  if (keptLeaves) adoptLeafSpray(keptLeaves)
  // A copy of its own is sent: the bake cuts the leaf cards from this one.
  reply({ kind: 'leaves', spray: leafSpray() })
  const found = keptAlbedo && keptNormalDepth ? { albedo: keptAlbedo, normalDepth: keptNormalDepth } : null
  const atlas = found ?? bakeTreeAtlas()
  // Copied before the pixels are handed over.
  const pictures = name && !(found && keptLeaves) ? { leaves: blobOf(leafSpray()), albedo: blobOf(atlas.albedo), 'normal-depth': blobOf(atlas.normalDepth) } : null
  reply({ kind: 'atlas', atlas }, [atlas.albedo.buffer, atlas.normalDepth.buffer])
  if (pictures) await keepPictures(name, pictures)
}

const blobOf = (bytes: Uint8Array) => new Blob([bytes as Uint8Array<ArrayBuffer>])
