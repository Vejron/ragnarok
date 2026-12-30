import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { Group, Mesh, Quaternion, Vector3, type Node } from '@ragnarok/engine'
import { describe, expect, it } from 'vitest'
import { parseTankAsset } from '@/render/tank'
import { lookOf } from '@/render/looks'
import { LaidTrack } from '@/render/laidtrack'
import { RunningGear } from '@/render/runninggear'
import { linksPerMetre } from '@/render/tracks'
import { KIND_BV206, KIND_PBV, KIND_STRF, KIND_STRV, KIND_STRV122, KIND_TANK } from '@/net/codec'
import { BV206_WHEELS_Z, PBV_WHEELS_Z, STRF_WHEELS_Z, STRV122_WHEELS_Z, STRV_WHEELS_Z, TANK_WHEELS_Z } from '@/sim/consts'

/** Each tracked model and its links' pitch, metres, as its builder's `TRACK_PITCH` has it; each car of one built of two, by what its nodes' names start with. */
const TRACKED = [
  { file: 'tank', kind: KIND_TANK, pitch: 0.16 },
  { file: 'strvs', kind: KIND_STRV, pitch: 0.16 },
  { file: 'strf', kind: KIND_STRF, pitch: 0.15 },
  { file: 'pbv', kind: KIND_PBV, pitch: 0.13 },
  { file: 'strv122', kind: KIND_STRV122, pitch: 0.18 },
  { file: 'bv206', kind: KIND_BV206, pitch: 0.095 },
  { file: 'bv206', kind: KIND_BV206, pitch: 0.095, prefix: 'rear_' },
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

/** The sprocket of one side of a tracked model (`side` its letter, after the car's prefix): the wheel that carries its teeth's number. */
function sprocketOf(root: Node, side: string, prefix: string): Node {
  let found: Node | null = null
  root.traverse((node) => {
    if (node.name.startsWith(`${prefix}wheel_${side}_`) && typeof node.userData.teeth === 'number') found = node
  })
  return found!
}

/**
 * Where along a link the end of each of a sprocket's teeth is, for the teeth under the track: 0 and 1
 * where two links meet, 0.5 the middle of one. The track's tread carries how far round the loop each of
 * its points is, in links, and its material how far the links have run on.
 */
function teethAlongLinks(root: Node, side: string, prefix: string): number[] {
  const sprocket = sprocketOf(root, side, prefix)
  const track = root.getObjectByName(`${prefix}track_${side}`) as Mesh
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
  it.each(TRACKED)('$file $prefix has a sprocket whose teeth stand in the middle of the links, and stay there as it drives and turns', async ({ file, kind, prefix = '' }) => {
    const asset = await load(file)
    const wheelRadius = reachOf(asset.getObjectByName(`${prefix}wheel_L_0`)!)
    const part = asset.clone()
    const gear = new RunningGear(part, lookOf(kind).tracks, wheelRadius, 1.4, prefix)
    // Still, then 0.37 m on, then further and turned, which runs the two tracks apart.
    const moves = [[0, 0], [-0.37, 0], [-1.9, 0.4]] as const
    for (const [z, yaw] of moves) {
      gear.follow(new Vector3(0, 1, z), new Quaternion(0, Math.sin(yaw / 2), 0, Math.cos(yaw / 2)))
      for (const side of ['L', 'R']) {
        const sprocket = sprocketOf(part, side, prefix)
        expect(Number.isInteger(sprocket.userData.teeth)).toBe(true)
        const along = teethAlongLinks(part, side, prefix)
        // Its meshes turn with it, not once more by themselves.
        for (const mesh of sprocket.children) expect(mesh.rotation.x).toBeCloseTo(0)
        // Every tooth round the half of the sprocket the track lies on, each with four corners at its end on each of two rings.
        expect(along.length).toBeGreaterThan((sprocket.userData.teeth as number) * 2)
        for (const share of along) {
          expect(share).toBeGreaterThan(0.3)
          expect(share).toBeLessThan(0.7)
        }
      }
    }
    gear.dispose()
  })

  it.each(TRACKED)('$file $prefix has a track a side, its links round the loop at its pitch and closing on a whole link', async ({ file, kind, pitch, prefix = '' }) => {
    const model = await load(file)
    expect(lookOf(kind).tracks).not.toBeNull()
    for (const side of ['L', 'R']) {
      const track = model.getObjectByName(`${prefix}track_${side}`)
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

  it('bends under a road wheel that rides up, with the wheel and no other, and stays on the sprocket and the idler', async () => {
    for (const { file, kind, prefix = '' } of TRACKED) {
      const asset = await load(file)
      const [part, other] = [asset.clone(), asset.clone()]
      const settled = -0.7
      const road = (root: Node) => {
        const wheels: Node[] = []
        root.traverse((node) => {
          // Not the sprocket or the idler, nor the meshes a wheel of several materials is made of.
          if (node.name.startsWith(`${prefix}wheel_L_`) && node.userData.gearing === undefined && !node.parent!.name.startsWith(`${prefix}wheel_L_`)) wheels.push(node)
        })
        return wheels.sort((a, b) => a.position.z - b.position.z)
      }
      const [wheels, still] = [road(part), road(other)]
      const gear = new RunningGear(part, lookOf(kind).tracks, reachOf(wheels[2]!), 1, prefix, settled)
      expect(gear.hubPoints.length, file).toBe(wheels.length * 4)
      const [before, wheel, after] = wheels.slice(1, 4) as [Node, Node, Node]
      const home = wheel.position.y
      // The third wheel on the left has the ground 10 cm up under it.
      const heights = Array.from({ length: wheels.length * 2 }, (_, i) => settled + (gear.hubPoints[i * 2] === Math.fround(wheel.position.x) && gear.hubPoints[i * 2 + 1] === Math.fround(wheel.position.z) ? 0.1 : 0))
      for (let frame = 0; frame < 60; frame++) gear.setHeights(heights, 1 / 60)
      expect(wheel.position.y - home).toBeCloseTo(0.1, 3)
      expect(before.position.y).toBe(still[1]!.position.y)
      const positions = (root: Node, side: string) => (root.getObjectByName(`${prefix}track_${side}`) as Mesh).geometry.positions
      const [bent, flat] = [positions(part, 'L'), positions(other, 'L')]
      let under = 0
      for (let i = 0; i < flat.length; i += 3) {
        const [y, z] = [flat[i + 1]!, flat[i + 2]!]
        const up = bent[i + 1]! - y
        if (y < home && Math.abs(z - wheel.position.z) < 0.01) {
          under++
          expect(up, file).toBeCloseTo(0.1, 3)
        } else if (y > home || z < before.position.z || z > after.position.z) {
          expect(up, file).toBeCloseTo(0, 5)
        }
      }
      expect(under, `${file} has points under its wheels`).toBeGreaterThan(0)
      // The other track, and every other one's, lie as they were.
      expect(positions(part, 'R')).toEqual(positions(other, 'R'))
      gear.dispose()
    }
  })

  it('has its road wheels where the server takes them off, front first, on both sides', async () => {
    const places = [['tank', TANK_WHEELS_Z], ['strvs', STRV_WHEELS_Z], ['strf', STRF_WHEELS_Z], ['pbv', PBV_WHEELS_Z], ['strv122', STRV122_WHEELS_Z], ['bv206', BV206_WHEELS_Z]] as const
    for (const [file, wheels] of places) {
      const model = await load(file)
      const gears = TRACKED.filter((tracked) => tracked.file === file).map(({ kind, prefix = '' }) => new RunningGear(model, lookOf(kind).tracks, 0.3, 1, prefix, -0.7))
      model.updateMatrixWorld(true)
      for (const side of [0, 1]) {
        // Every wheel off, each in turn from the front.
        const nodes = gears.flatMap((gear) => Array.from({ length: gear.roadWheels }, (_, wheel) => gear.setOff(side, true, (2 << wheel) - 1)[0]!))
        expect(nodes.map((node) => +node.getWorldPosition(new Vector3()).z.toFixed(3)), file).toEqual([...wheels])
        for (const node of nodes) expect([node.visible, Math.sign(node.position.x)]).toEqual([false, side ? 1 : -1])
      }
    }
  })

  it('shot off, lies along the ground from under the front wheel out behind, its tread down', async () => {
    const model = await load('tank')
    model.position.set(5, 1.6, 0)
    model.updateMatrixWorld(true)
    const part = model.getObjectByName('track_L') as Mesh
    const ground = (_: number, z: number) => 0.5 + z * 0.05
    const root = new Group()
    const laid = new LaidTrack(root, part.geometry, part, lookOf(KIND_TANK).tracks!, 0, 1, ground)
    for (let frame = 0; frame < 90; frame++) laid.update(1 / 60)
    const { geometry, position } = root.children[0] as Mesh
    const p = geometry.positions
    let [front, back] = [Infinity, -Infinity]
    for (let i = 0; i < p.length; i += 3) {
      const [x, y, z] = [p[i]! + position.x, p[i + 1]! + position.y, p[i + 2]! + position.z]
      expect(y - ground(x, z)).toBeGreaterThan(0)
      expect(y - ground(x, z)).toBeLessThan(0.15)
      front = Math.min(front, z)
      back = Math.max(back, z)
    }
    expect(front).toBeCloseTo(TANK_WHEELS_Z[0]!, 0)
    expect(back - front).toBeCloseTo(Math.max(...part.geometry.uvs!.filter((_, i) => i % 2 === 0)) / linksPerMetre(part.geometry), 2)
    // The tread is the half of the link's texture past 0.5, and nothing else has a v of 1.
    for (let i = 0; i < p.length / 3; i++) if (geometry.uvs![i * 2 + 1] === 1) expect(geometry.normals![i * 3 + 1]).toBeLessThan(-0.9)
    laid.dispose()
    expect(root.children).toEqual([])
  })
})
