import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { Mesh } from '@ragnarok/engine'
import { describe, expect, it } from 'vitest'
import { parseTankAsset } from '@/render/tank'
import { lookOf } from '@/render/looks'
import { linksPerMetre, trackPixels } from '@/render/tracks'
import { KIND_PBV, KIND_STRF, KIND_STRV, KIND_STRV122, KIND_TANK } from '@/net/codec'

/** Each tracked model and its links' pitch, metres, as its builder's `TRACK_PITCH` has it. */
const TRACKED = [
  { file: 'tank', kind: KIND_TANK, pitch: 0.16 },
  { file: 'strvs', kind: KIND_STRV, pitch: 0.16 },
  { file: 'strf', kind: KIND_STRF, pitch: 0.15 },
  { file: 'pbv', kind: KIND_PBV, pitch: 0.13 },
  { file: 'strv122', kind: KIND_STRV122, pitch: 0.18 },
]

async function load(file: string) {
  const bytes = readFileSync(resolve(process.cwd(), `public/models/${file}.glb`))
  const copy = new Uint8Array(bytes.length)
  copy.set(bytes)
  return parseTankAsset(copy.buffer)
}

describe('tracks', () => {
  it.each(TRACKED)('$file has a track a side, its links round the loop at its pitch and closing on a whole link', async ({ file, kind, pitch }) => {
    const model = await load(file)
    expect(lookOf(kind).tracks).not.toBeNull()
    for (const side of ['L', 'R']) {
      const track = model.getObjectByName(`track_${side}`)
      expect(track).toBeInstanceOf(Mesh)
      const geometry = (track as Mesh).geometry
      expect(geometry.uvs).toBeTruthy()
      // Not weathered: its links are drawn moving instead.
      expect(geometry.custom).toBeFalsy()
      expect(1 / linksPerMetre(geometry)).toBeGreaterThan(pitch * 0.97)
      expect(1 / linksPerMetre(geometry)).toBeLessThan(pitch * 1.03)
      const u = geometry.uvs!.filter((_, i) => i % 2 === 0)
      const links = Math.max(...u)
      expect(Math.min(...u)).toBe(0)
      expect(links).toBeCloseTo(Math.round(links), 4)
    }
  })

  it('draws steel links with a grouser, or rubber pads on them, and both with relief', () => {
    const steel = trackPixels(lookOf(KIND_TANK).tracks!)
    const padded = trackPixels(lookOf(KIND_STRV122).tracks!)
    const flat = (normal: { data: Uint8Array }) => {
      let leaning = 0
      for (let i = 0; i < normal.data.length; i += 4) if (Math.abs(normal.data[i]! - 128) > 20 || Math.abs(normal.data[i + 1]! - 128) > 20) leaning++
      return leaning / (normal.data.length / 4)
    }
    // Some of each link's surface slopes, as the edges of its shoe, grouser, pads and horns do.
    expect(flat(steel.normal)).toBeGreaterThan(0.05)
    expect(flat(padded.normal)).toBeGreaterThan(0.05)
    // The padded tread is darker for its rubber than the bare steel one.
    const tread = (color: { data: Uint8Array; width: number; height: number }) => {
      let sum = 0
      for (let y = Math.floor(color.height * 0.6); y < color.height * 0.9; y++) for (let x = 0; x < color.width; x++) sum += color.data[(y * color.width + x) * 4]!
      return sum
    }
    expect(tread(padded.color)).toBeLessThan(tread(steel.color))
  })
})
