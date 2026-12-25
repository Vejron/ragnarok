import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { Mesh } from '@ragnarok/engine'
import { beforeAll, describe, expect, it } from 'vitest'
import { boxOf, drawnTriangleCount } from './helpers'
import { FAR_WHEELS } from '@/render/looks'
import { parseTankModel, TANK_SURFACE, TankModel } from '@/render/tank'
import { TANK_BARREL_LENGTH, TANK_TURRET_PIVOT } from '@/sim/consts'

const IDENTITY: [number, number, number, number] = [0, 0, 0, 1]

beforeAll(async () => {
  const bytes = readFileSync(resolve(process.cwd(), 'public/models/tank.glb'))
  // A copy made here, so it is an ArrayBuffer of the realm the loader checks against.
  const copy = new Uint8Array(bytes.length)
  copy.set(bytes)
  await parseTankModel(copy.buffer)
})

function named(tank: TankModel, name: string) {
  return tank.root.getObjectByName(name)!
}

describe('TankModel', () => {
  it('has six road wheels, a sprocket and an idler a side, and a turret on the game’s ring', () => {
    const tank = new TankModel(1)
    for (const side of ['L', 'R']) for (let n = 0; n < 8; n++) expect(named(tank, `wheel_${side}_${n}`)).toBeTruthy()
    const turret = named(tank, 'turret')
    TANK_TURRET_PIVOT.forEach((v, i) => expect(turret.position.toArray()[i]).toBeCloseTo(v, 4))
    expect(named(tank, 'gun').parent).toBe(turret)
    tank.dispose()
  })

  it('stays low-poly, and from far off draws its wheels plain for a good deal less', () => {
    const tank = new TankModel(1)
    const near = drawnTriangleCount(tank.root)
    expect(near).toBeLessThan(6900)
    tank.setDistance(FAR_WHEELS + 1)
    expect(drawnTriangleCount(tank.root)).toBeLessThan(0.75 * near)
    tank.setDistance(FAR_WHEELS - 1)
    expect(drawnTriangleCount(tank.root)).toBe(near)
    tank.dispose()
  })

  it('wears its camouflage beside its baked surface, each at its own place on the paint', () => {
    const tank = new TankModel(1)
    const painted: Mesh[] = []
    tank.root.traverse((node) => void (node instanceof Mesh && node.material.name === '' && node.material.map && node.material.mapCustom && painted.push(node)))
    // The hull, the turret, the gun and the machine gun's cradle.
    expect(painted.length).toBeGreaterThan(3)
    for (const { material, geometry } of painted) {
      expect(material.surface).toBe(TANK_SURFACE.surface)
      // The camo runs on over the hull at one scale, many times over; the baked surface's uvs stay on its picture.
      expect(geometry.custom!.length).toBe(geometry.vertexCount * 4)
      expect(Math.max(...geometry.uvs!)).toBeLessThanOrEqual(1)
    }
    tank.dispose()
  })

  it('points the barrel where the turret says, and ends it at the shell’s range', () => {
    const tank = new TankModel(1)
    tank.update([10, 2, 5], IDENTITY, 0, [0, 0], { yaw: 0, pitch: 0, shots: 0, range: 0, heat: 0, flags: 0 })
    const level = tank.barrel()
    expect(level.direction.z).toBeCloseTo(-1, 3)
    expect(level.origin.y).toBeCloseTo(2 + TANK_TURRET_PIVOT[1], 3)
    const bounds = boxOf(named(tank, 'gun'))
    expect(bounds.min.z).toBeCloseTo(5 + TANK_TURRET_PIVOT[2] - TANK_BARREL_LENGTH, 1)

    tank.update([10, 2, 5], IDENTITY, 0, [0, 0], { yaw: Math.PI / 2, pitch: 0.3, shots: 0, range: 0, heat: 0, flags: 0 })
    const turned = tank.barrel().direction
    // A quarter turn to the left points at -X, and the nod lifts it.
    expect(turned.x).toBeLessThan(-0.9)
    expect(turned.y).toBeGreaterThan(0.2)
    tank.dispose()
  })

  it('rolls both tracks the same way when driving and opposite ways when pivoting', () => {
    const tank = new TankModel(1)
    const wheel = (side: string) => named(tank, `wheel_${side}_2`).rotation.x
    tank.update([0, 1, 0], IDENTITY, 0, [0, 0])
    tank.update([0, 1, -1], IDENTITY, 0, [0, 0])
    expect(wheel('L')).toBeCloseTo(wheel('R'), 6)
    expect(Math.abs(wheel('L'))).toBeGreaterThan(1)

    const spun = new TankModel(2)
    const yawed = (angle: number): [number, number, number, number] => [0, Math.sin(angle / 2), 0, Math.cos(angle / 2)]
    spun.update([0, 1, 0], yawed(0), 0, [0, 0])
    spun.update([0, 1, 0], yawed(0.2), 0, [0, 0])
    const [left, right] = ['L', 'R'].map((side) => spun.root.getObjectByName(`wheel_${side}_2`)!.rotation.x)
    expect(left! * right!).toBeLessThan(0)
    tank.dispose()
    spun.dispose()
  })

  it('runs both tracks\' links round as far as their wheels roll, the same way driving and opposite ways pivoting', () => {
    const tank = new TankModel(1)
    const offset = (side: string) => (named(tank, `track_${side}`) as Mesh).material.uvOffset[0]
    tank.update([0, 1, 0], IDENTITY, 0, [0, 0])
    tank.update([0, 1, -1], IDENTITY, 0, [0, 0])
    // A metre on: the ground run goes a metre back under the hull, so the links move on round the loop.
    expect(offset('L')).toBeCloseTo(offset('R'), 6)
    expect(offset('L')).toBeGreaterThan(0.01)

    const spun = new TankModel(2)
    const yawed = (angle: number): [number, number, number, number] => [0, Math.sin(angle / 2), 0, Math.cos(angle / 2)]
    const turned = (side: string) => (spun.root.getObjectByName(`track_${side}`) as Mesh).material.uvOffset[0]
    spun.update([0, 1, 0], yawed(0), 0, [0, 0])
    spun.update([0, 1, 0], yawed(0.2), 0, [0, 0])
    // Each is kept within one turn of the texture, so as far one way as the other is the other's rest of a turn.
    expect((turned('L') + turned('R')) % 1).toBeCloseTo(0, 5)
    expect(turned('L')).not.toBeCloseTo(0, 2)
    tank.dispose()
    spun.dispose()
  })

  it('shows a head for each occupied seat, tinted by player', () => {
    const tank = new TankModel(1)
    const visible = () => tank.root.children.filter((c) => c instanceof Mesh && c.visible).length
    tank.update([0, 1, 0], IDENTITY, 0, [0, 0])
    expect(visible()).toBe(0)
    tank.update([0, 1, 0], IDENTITY, 0, [7, 0])
    expect(visible()).toBe(1)
    tank.update([0, 1, 0], IDENTITY, 0, [7, 9])
    expect(visible()).toBe(1)
    expect(named(tank, 'turret').children.some((c) => c instanceof Mesh && c.visible)).toBe(true)
    tank.dispose()
  })
})
