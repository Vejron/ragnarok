import { existsSync, readFileSync, writeFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { crc32, deflateSync } from 'node:zlib'
import { describe, expect, it } from 'vitest'
import { IMPOSTOR_FRAMES, IMPOSTOR_MARGIN, IMPOSTOR_TILES, QUEST_IMPOSTOR_SHEET } from '@/render/impostors'
import { LEAF_SPRAY_PX, LEAF_SPRAY_SPREAD, LEAF_SPRAY_WIDTH, leafSpray } from '@/render/leafspray'
import { TREES } from '@/render/looks'
import { bakeTreeAtlas, treeGeometries } from '@/render/trees'

// The Quest's engine (`crates/vkengine`) draws the browser's own trees: every kind's solid with its
// leaf cards, the picture the cards are cut from, and the atlas of pictures its impostors show (on a
// finer sheet than the browser's own, `QUEST_IMPOSTOR_SHEET`), all made here by the browser's code and
// read by `vkengine::trees`. This spec fails when the files no
// longer say what the browser's trees are;
// `UPDATE_QUEST_TREES=1 npx vitest run src/__tests__/quest-trees.spec.ts` writes them again.

const OUT = resolve(process.cwd(), '../crates/vkengine/src/trees')
const SHAPES = resolve(OUT, 'shapes.generated.bin')
const SPRAY = resolve(OUT, 'spray.generated.png')
const ALBEDO = resolve(OUT, 'albedo.generated.png')
const DEPTH = resolve(OUT, 'depth.generated.png')
/** The numbers the Quest's shader and its reader hold, and a sum of each picture's texels, which its tests check. */
const FACTS = resolve(OUT, 'facts.generated.json')

/** The floats a vertex is in `shapes.generated.bin`: place, normal, colour (linear), where on its picture or its bark, and what it is of (`custom.w`). */
const VERTEX_FLOATS = 12

/** Every kind's solid and what its impostor's pictures frame, as `vkengine::trees::read` takes them: little-endian, a kind after another. */
function shapes(): Uint8Array {
  const kinds = (TREES.kinds as unknown as [number, unknown][]).map(([kind]) => kind)
  const parts: (Uint32Array | Float32Array)[] = [new Uint32Array([kinds.length])]
  for (const [tile, kind] of kinds.entries()) {
    const { full, frame } = treeGeometries(kind)
    const indices = full.indices!
    parts.push(new Uint32Array([kind, tile, full.vertexCount, indices.length]))
    parts.push(new Float32Array([...frame.center, frame.radius, frame.across, frame.half, full.bounds.x, full.bounds.y, full.bounds.z, full.bounds.radius]))
    const vertices = new Float32Array(full.vertexCount * VERTEX_FLOATS)
    for (let i = 0; i < full.vertexCount; i++) {
      vertices.set(full.positions.subarray(i * 3, i * 3 + 3), i * VERTEX_FLOATS)
      vertices.set(full.normals!.subarray(i * 3, i * 3 + 3), i * VERTEX_FLOATS + 3)
      vertices.set(full.colors!.subarray(i * 3, i * 3 + 3), i * VERTEX_FLOATS + 6)
      vertices.set(full.uvs!.subarray(i * 2, i * 2 + 2), i * VERTEX_FLOATS + 9)
      vertices[i * VERTEX_FLOATS + 11] = full.custom![i * 4 + 3]!
    }
    parts.push(vertices, Uint32Array.from(indices))
  }
  const bytes = new Uint8Array(parts.reduce((sum, part) => sum + part.byteLength, 0))
  let at = 0
  for (const part of parts) {
    bytes.set(new Uint8Array(part.buffer, part.byteOffset, part.byteLength), at)
    at += part.byteLength
  }
  return bytes
}

/** A picture of red, green, blue and alpha bytes as a PNG file. */
function png(pixels: Uint8Array, width: number, height: number): Uint8Array {
  const chunk = (kind: string, data: Uint8Array) => {
    const out = new Uint8Array(12 + data.length)
    const view = new DataView(out.buffer)
    view.setUint32(0, data.length)
    out.set(new TextEncoder().encode(kind), 4)
    out.set(data, 8)
    view.setUint32(8 + data.length, crc32(out.subarray(4, 8 + data.length)))
    return out
  }
  const header = new Uint8Array(13)
  const view = new DataView(header.buffer)
  view.setUint32(0, width)
  view.setUint32(4, height)
  header.set([8, 6, 0, 0, 0], 8)
  // Each row as its difference from the row above (the filter "up"), which the atlas's even stretches pack well under.
  const stride = width * 4
  const rows = new Uint8Array((stride + 1) * height)
  for (let y = 0; y < height; y++) {
    rows[y * (stride + 1)] = 2
    for (let x = 0; x < stride; x++) rows[y * (stride + 1) + 1 + x] = pixels[y * stride + x]! - (y > 0 ? pixels[(y - 1) * stride + x]! : 0)
  }
  const chunks = [new Uint8Array([137, 80, 78, 71, 13, 10, 26, 10]), chunk('IHDR', header), chunk('IDAT', deflateSync(rows, { level: 9 })), chunk('IEND', new Uint8Array(0))]
  const out = new Uint8Array(chunks.reduce((sum, c) => sum + c.length, 0))
  let at = 0
  for (const c of chunks) {
    out.set(c, at)
    at += c.length
  }
  return out
}

/** A sum of `bytes` that the Quest's tests work out the same way (FNV-1a, 32 bits), as eight hex digits. */
function sum(bytes: Uint8Array): string {
  let hash = 0x811c9dc5
  for (const byte of bytes) hash = Math.imul(hash ^ byte, 0x01000193) >>> 0
  return hash.toString(16).padStart(8, '0')
}

describe("the Quest's trees", () => {
  it("are the browser's: its solids, its leaves' picture and its impostors' atlas", () => {
    const solids = shapes()
    const spray = leafSpray()
    const sheet = QUEST_IMPOSTOR_SHEET
    const atlas = bakeTreeAtlas(sheet)
    const facts = JSON.stringify({
      frames: IMPOSTOR_FRAMES,
      framePx: sheet.framePx,
      tiles: IMPOSTOR_TILES,
      atlasPx: sheet.atlasPx,
      margin: IMPOSTOR_MARGIN,
      spread: sheet.spread,
      sprayWidth: LEAF_SPRAY_WIDTH,
      sprayPx: LEAF_SPRAY_PX,
      spraySpread: LEAF_SPRAY_SPREAD,
      sums: { shapes: sum(solids), spray: sum(spray), albedo: sum(atlas.albedo), depth: sum(atlas.normalDepth) },
    }, null, 2) + '\n'
    if (process.env.UPDATE_QUEST_TREES) {
      writeFileSync(SHAPES, solids)
      writeFileSync(SPRAY, png(spray, LEAF_SPRAY_WIDTH, LEAF_SPRAY_PX))
      writeFileSync(ALBEDO, png(atlas.albedo, sheet.atlasPx, sheet.atlasPx))
      writeFileSync(DEPTH, png(atlas.normalDepth, sheet.atlasPx, sheet.atlasPx))
      writeFileSync(FACTS, facts)
    }
    const stale = 'run UPDATE_QUEST_TREES=1 npx vitest run src/__tests__/quest-trees.spec.ts'
    expect(existsSync(FACTS), stale).toBe(true)
    expect(readFileSync(FACTS, 'utf8'), stale).toBe(facts)
    expect(sum(new Uint8Array(readFileSync(SHAPES))), stale).toBe(sum(solids))
    // The finer atlas is several seconds of baking.
  }, 60_000)
})
