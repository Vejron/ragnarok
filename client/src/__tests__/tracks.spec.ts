import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { Mesh, type Node } from '@ragnarok/engine'
import { describe, expect, it } from 'vitest'
import { parseTankAsset, TankModel } from '@/render/tank'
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

/** Every corner of a wheel's meshes (its paint is drawn apart from its other parts), about its axle: x, y, z after each other, metres. */
function cornersOf(wheel: Node): number[] {
  const corners: number[] = []
  wheel.traverse((node) => {
    if (node instanceof Mesh) corners.push(...node.geometry.positions)
  })
  return corners
}

/** How far out from its axle a wheel reaches, metres. */
function reachOf(wheel: Node) {
  const p = cornersOf(wheel)
  let reach = 0
  for (let i = 0; i < p.length; i += 3) reach = Math.max(reach, Math.hypot(p[i + 1]!, p[i + 2]!))
  return reach
}

/** The sprocket of one side of a tracked model: the wheel that carries its teeth's number. */
function sprocketOf(root: Node, side: string): Node {
  let found: Node | null = null
  root.traverse((node) => {
    if (node.name.startsWith(`wheel_${side}_`) && typeof node.userData.teeth === 'number') found = node
  })
  return found!
}

/**
 * Where along a link the end of each of a sprocket's teeth is, for the teeth under the track: 0 and 1
 * where two links meet, 0.5 the middle of one. The track's tread carries how far round the loop each of
 * its points is, in links, and its material how far the links have run on.
 */
function teethAlongLinks(root: Node, side: string): number[] {
  const sprocket = sprocketOf(root, side)
  const track = root.getObjectByName(`track_${side}`) as Mesh
  const centre = [sprocket.position.y, sprocket.position.z] as const
  // The tread's corners that lie round the sprocket, by their angle about its axle from the middle of the arc.
  const { positions, uvs } = track.geometry
  let near = Infinity
  const tread: { y: number; z: number; u: number }[] = []
  for (let i = 0; i < positions.length / 3; i++) {
    if (uvs![i * 2 + 1]! < 0.99) continue
    const y = positions[i * 3 + 1]! - centre[0], z = positions[i * 3 + 2]! - centre[1]
    tread.push({ y, z, u: uvs![i * 2]! })
    near = Math.min(near, Math.hypot(y, z))
  }
  const arc = tread.filter((corner) => Math.hypot(corner.y, corner.z) < near + 1e-3)
  const middle = [arc.reduce((sum, c) => sum + c.y, 0), arc.reduce((sum, c) => sum + c.z, 0)] as const
  const from = (y: number, z: number) => Math.atan2(middle[0] * z - middle[1] * y, middle[0] * y + middle[1] * z)
  const steps = new Map<number, number[]>()
  for (const corner of arc) {
    const angle = Math.round(from(corner.y, corner.z) * 1e4) / 1e4
    steps.set(angle, [...(steps.get(angle) ?? []), corner.u])
  }
  const angles = [...steps.keys()].sort((a, b) => a - b)
  // The teeth's ends, turned as the sprocket is.
  const p = cornersOf(sprocket)
  const reach = reachOf(sprocket)
  const turn = sprocket.rotation.x
  const offset = track.material.uvOffset[0]!
  const along: number[] = []
  for (let i = 0; i < p.length; i += 3) {
    if (Math.hypot(p[i + 1]!, p[i + 2]!) < reach - 1e-3) continue
    const y = p[i + 1]! * Math.cos(turn) - p[i + 2]! * Math.sin(turn), z = p[i + 1]! * Math.sin(turn) + p[i + 2]! * Math.cos(turn)
    const angle = from(y, z)
    const k = angles.findIndex((a, index) => index + 1 < angles.length && a <= angle && angle <= angles[index + 1]!)
    if (k < 0) continue
    // Where the loop closes two corners share a place: the pair a link apart or less is the one that runs on.
    let [u0, u1] = [0, Infinity]
    for (const a of steps.get(angles[k]!)!) for (const b of steps.get(angles[k + 1]!)!) if (Math.abs(b - a) < Math.abs(u1 - u0)) [u0, u1] = [a, b]
    const u = u0 + ((u1 - u0) * (angle - angles[k]!)) / (angles[k + 1]! - angles[k]!) + offset
    along.push(u - Math.floor(u))
  }
  return along
}

describe('tracks', () => {
  it.each(TRACKED)('$file has a sprocket whose teeth stand in the middle of the links, and stay there as it drives and turns', async ({ file, kind }) => {
    const asset = await load(file)
    const wheelRadius = reachOf(asset.getObjectByName('wheel_L_0')!)
    const model = new TankModel(1, asset, { kind, wheelRadius, trackHalf: 1.4 })
    const part = model.root.children[0]!
    const yawed = (angle: number): [number, number, number, number] => [0, Math.sin(angle / 2), 0, Math.cos(angle / 2)]
    // Still, then 0.37 m on, then further and turned, which runs the two tracks apart.
    const moves = [[0, 0], [-0.37, 0], [-1.9, 0.4]] as const
    for (const [z, yaw] of moves) {
      model.update([0, 1, z], yawed(yaw), 0, [0, 0])
      for (const side of ['L', 'R']) {
        const sprocket = sprocketOf(part, side)
        expect(Number.isInteger(sprocket.userData.teeth)).toBe(true)
        const along = teethAlongLinks(part, side)
        // Every tooth round the half of the sprocket the track lies on, each with four corners at its end on each of two rings.
        expect(along.length).toBeGreaterThan((sprocket.userData.teeth as number) * 2)
        for (const share of along) {
          expect(share).toBeGreaterThan(0.3)
          expect(share).toBeLessThan(0.7)
        }
      }
    }
    model.dispose()
  })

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
