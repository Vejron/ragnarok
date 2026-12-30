import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { Group, Mesh, Vec3 } from '@ragnarok/engine'
import { beforeAll, describe, expect, it } from 'vitest'
import { Presenters, type Frame } from '@/entities/presenter'
import { Turrets } from '@/entities/presenters/guns'
import { Smoke } from '@/entities/presenters/smoke'
import { Seating } from '@/entities/presenters/seating'
import { Vehicles, type Driven, type VehicleWorld } from '@/entities/presenters/vehicles'
import { Wear } from '@/entities/presenters/wear'
import { Emblems } from '@/entities/presenters/emblems'
import { SceneFeed } from './snapshots'
import { DAMAGE_PARTS, DAMAGE_TURRET, DAMAGE_WHEELS_OFF, FLAG_WRECKED, KIND_PLANE, KIND_SKUA, KIND_TANK, TURRET_GONE } from '@/net/codec'
import type { Components } from '@/net/components.generated'
import { GONE, PART_TRACK_LEFT } from '@/sim/armor'
import { TEAM_BLUE, TEAM_RED } from '@/sim/consts'
import { battleModel, parseBattleModel } from '@/render/battle'
import { Particles } from '@/render/particles'
import { Skidmarks } from '@/render/skidmarks'
import { parsePlaneModel } from '@/render/plane'
import { parseSkuaModel, SkuaModel } from '@/render/skua'
import { parseTankModel, TankModel } from '@/render/tank'

/** A model file's bytes, from `client/public/models`. */
function modelFile(name: string): ArrayBuffer {
  const bytes = readFileSync(resolve(process.cwd(), `public/models/${name}.glb`))
  const copy = new Uint8Array(bytes.length)
  copy.set(bytes)
  return copy.buffer
}

beforeAll(async () => {
  await parseBattleModel(modelFile('battle'))
  await parseTankModel(modelFile('tank'))
  await parsePlaneModel(modelFile('plane'))
  await parseSkuaModel(modelFile('skua'))
})

/** A tank as the wire has it: its gun fired `shots` times, `hp` left. */
function tank(x: number, { shots = 0, hp = 250, damage }: { shots?: number; hp?: number; damage?: number[] } = {}): Components {
  return {
    kind: { kind: KIND_TANK }, place: { x: x * 100, y: 120, z: 0 }, orientation: { qx: 0, qy: 0, qz: 0 }, steer: { steer: 0, throttle: 0, slip: 0 },
    turret: { yaw: 0, pitch: 0, shots, range: 0, heat: 0, flags: 0 }, health: { hp },
    ...(damage ? { damage: { parts: damage } } : {}),
  }
}

/** A Camel as the wire has it, gone up (`FLAG_WRECKED`) or not, its parts' states packed in `parts`. */
function plane(x: number, { wrecked = false, parts = 0 }: { wrecked?: boolean; parts?: number } = {}): Components {
  const damage = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]
  damage[DAMAGE_PARTS] = parts & 0xff
  damage[DAMAGE_PARTS + 1] = parts >> 8
  return {
    kind: { kind: KIND_PLANE }, place: { x: x * 100, y: 120, z: 0 }, orientation: { qx: 0, qy: 0, qz: 0 }, steer: { steer: 0, throttle: 0, slip: 0 },
    health: { hp: wrecked ? 0 : 100 }, damage: { parts: damage },
    ...(wrecked ? { flags: { flags: FLAG_WRECKED, stance: 0, held: 0 } } : {}),
  }
}

/** Someone sitting in seat `seat` of vehicle `vehicle`. */
const rider = (vehicle: number, seat: number): Components => ({ kind: { kind: 0 }, seated: { vehicle, seat, step: 0 } })

/** Vehicles drawn into stand-ins that record what is heard, flashed and thrown. */
function harness(driven: Driven | null = null) {
  const log: string[] = []
  /** The heat of each barrel that smoked, frame by frame. */
  const smoking: number[] = []
  const fx = { smoke: new Particles(500), glow: new Particles(100, true), halo: new Particles(64, true, true), blast: new Particles(64, false, true, true), skids: new Skidmarks(100), groundAt: () => 0, surfaceAt: () => 0, camera: new Vec3(0, 5, 10) }
  const world: VehicleWorld = {
    root: new Group(),
    sounds: { vehicle() {}, drop: (id: number) => log.push(`drop ${id}`), thud() {}, footstep() {}, cannon: () => log.push('cannon'), laser() {}, machineGun() {}, turretOff() {} } as never,
    effects: { gunfire: (_m: unknown, _d: unknown, _g: unknown, fired: number) => log.push(fired === 1 ? 'flash' : `flash of ${fired}`), barrelSmoke: (_m: unknown, _d: unknown, heat: number) => smoking.push(heat), muzzle() {} } as never,
    rounds: { fire() {} } as never,
    debris: { throw: () => log.push('turret thrown') } as never,
    lights: { flash: (_x: number, _y: number, _z: number, light: { color: number }) => log.push(light.color === 0xff7a24 ? 'fire' : 'muzzle light') } as never,
    fx: () => fx as never,
    driven: () => driven,
    seated: () => null,
    listen() {},
    ownShot: () => log.push('own shot'),
  }
  const store = new SceneFeed()
  const machines = new Presenters<Frame>()
  const vehicles = machines.add(new Vehicles(world, machines.add(new Seating())))
  const wear = machines.add(new Wear(world, vehicles))
  machines.add(new Emblems(world, vehicles))
  machines.add(new Smoke(world, vehicles))
  machines.add(new Turrets(world, vehicles))
  const frame = (tick: number, localId: number | null = 7): Frame => ({ tick, dt: 1 / 60, now: tick * 33, localId })
  const draw = (tick: number) => machines.run(store.sampleAll(tick), frame(tick))
  return { log, smoking, store, vehicles, wear, draw, world, fx }
}

describe('the vehicle presenters', () => {
  it('draw a vehicle at its pose, and the one the local player drives where it is predicted', () => {
    const predicted: Driven = { id: 4, pose: { position: [9, 1, 9], rotation: [0, 0, 0, 1], steer: 0.5 } as never, jets: 0, throttle: 0, lift: 0 }
    const { store, vehicles, draw } = harness(predicted)
    store.push(10, new Map([[3, tank(1)], [4, tank(2)]]))
    draw(10)
    expect(vehicles.model(3)).toBeInstanceOf(TankModel)
    expect(vehicles.placed.get(3)).toMatchObject({ kind: KIND_TANK, x: 1, y: 1.2, z: 0, hp: 250, seats: [0, 0, 0] })
    expect(vehicles.placed.get(4)).toMatchObject({ x: 9, y: 1, z: 9, steer: 0.5 })
  })

  it('have a vehicle in the game before its model has come, and draw it once it has', () => {
    const { store, vehicles, world, draw } = harness()
    const wanted: number[] = []
    let here = false
    world.models = { ready: () => here, want: (kind) => wanted.push(kind) }
    store.push(10, new Map([[3, tank(1)], [7, rider(3, 1)]]))
    draw(10)
    expect(vehicles.model(3)).toBeUndefined()
    expect(vehicles.placed.get(3)).toMatchObject({ kind: KIND_TANK, x: 1, seats: [0, 7, 0] })
    expect(wanted).toEqual([KIND_TANK])
    here = true
    draw(11)
    expect(vehicles.model(3)).toBeInstanceOf(TankModel)
  })

  it('flash, bang and recoil when a gun’s counter moves, and not at first sight', () => {
    const { log, store, draw } = harness()
    store.push(10, new Map([[3, tank(1, { shots: 5 })], [7, rider(3, 1)]]))
    draw(10)
    expect(log).toEqual([])
    store.push(12, new Map([[3, tank(1, { shots: 6 })], [7, rider(3, 1)]]))
    draw(12)
    // The local player (7) mans the gun, so the HUD's reload starts.
    expect(log).toEqual(['flash', 'muzzle light', 'cannon', 'own shot'])
  })

  it('a gun that has fired smokes from its barrel for some seconds, less and less, and then stops', () => {
    const { smoking, store, draw } = harness()
    store.push(10, new Map([[3, tank(1, { shots: 5 })]]))
    draw(10)
    expect(smoking).toEqual([])
    store.push(12, new Map([[3, tank(1, { shots: 6 })]]))
    draw(12)
    expect(smoking).toEqual([1])
    // A tank's barrel smokes for five seconds: 300 frames of a sixtieth.
    for (let frame = 0; frame < 400; frame++) draw(12)
    expect(smoking.length).toBeGreaterThan(290)
    expect(smoking.length).toBeLessThan(310)
    expect(smoking[smoking.length - 1]).toBeLessThan(0.02)
    expect(smoking.every((heat, i) => i === 0 || heat < smoking[i - 1]!)).toBe(true)
  })

  it('a gun whose counter moved by several between two frames fired them all', () => {
    const { log, store, draw } = harness()
    store.push(10, new Map([[3, tank(1, { shots: 254 })]]))
    draw(10)
    // The counter is a byte, and wraps.
    store.push(12, new Map([[3, tank(1, { shots: 1 })]]))
    draw(12)
    expect(log).toEqual(['flash of 3', 'muzzle light', 'cannon'])
  })

  it('paint an army’s vehicle with its side’s emblem on both sides, on the wing where that is where it goes, until it is a wreck', () => {
    const { store, draw, vehicles } = harness()
    const emblems = (id: number) => {
      const found: Mesh[] = []
      vehicles.model(id)!.root.traverse((node) => void (node instanceof Mesh && node.material.name === 'emblem' && found.push(node)))
      return found
    }
    store.push(10, new Map([[3, { ...tank(1), side: { team: TEAM_RED } }], [4, tank(2)], [5, { ...plane(3), side: { team: TEAM_BLUE } }]]))
    draw(10)
    expect(emblems(3).map((disc) => [Math.sign(disc.position.x), disc.geometry === battleModel()!.sides.get(TEAM_RED)!.emblem])).toEqual([[1, true], [-1, true]])
    expect(emblems(4)).toEqual([])
    expect(emblems(5).map((disc) => disc.parent!.name).filter((name) => name.startsWith('wing')).sort()).toEqual(['wing_L', 'wing_L', 'wing_R', 'wing_R'])
    store.push(12, new Map([[3, { ...tank(1, { hp: 0 }), side: { team: TEAM_RED }, flags: { flags: FLAG_WRECKED, stance: 0, held: 0 } }]]))
    draw(12)
    expect(emblems(3)).toEqual([])
  })

  it('throw a shot-off turret clear once, and smoke and burn as the hull dies', () => {
    const { log, store, draw, wear } = harness()
    const gone = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]
    gone[DAMAGE_TURRET] = TURRET_GONE
    store.push(10, new Map([[3, tank(1, { hp: 0, damage: gone })]]))
    draw(10)
    draw(10.5)
    // The shot event saying so may come too; it is still thrown once.
    wear.shedTurret(3)
    expect(log.filter((line) => line === 'turret thrown')).toHaveLength(1)
    expect(log.filter((line) => line === 'fire')).toHaveLength(2)
  })

  it('leave a broken track lying where it came off and throw the wheel hit with it, and put both back once it is mended', () => {
    const broken = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]
    broken[DAMAGE_WHEELS_OFF] = 0b10
    broken[DAMAGE_PARTS] = GONE << (2 * PART_TRACK_LEFT)
    const { log, store, vehicles, world, draw } = harness()
    const off = () => [world.root.children.filter((node) => node.name === 'laid track').length, log.filter((line) => line === 'turret thrown').length]
    const shown = (id: number) => ['track_L', 'track_R', 'wheel_L_0', 'wheel_L_1'].map((name) => vehicles.model(id)!.root.getObjectByName(name)!.visible)
    store.push(10, new Map([[3, tank(1)], [4, tank(20, { damage: broken })]]))
    draw(10)
    // One first seen so is without them, and what came off it is not there.
    expect([shown(3), shown(4), off()]).toEqual([[true, true, true, true], [false, true, true, false], [0, 0]])
    store.push(12, new Map([[3, tank(1, { damage: broken })], [4, tank(20, { damage: broken })]]))
    draw(12)
    draw(12.5)
    expect([shown(3), off()]).toEqual([[false, true, true, false], [1, 1]])
    store.push(14, new Map([[3, tank(1)], [4, tank(20)]]))
    draw(14)
    expect([shown(3), shown(4), off()]).toEqual([[true, true, true, true], [true, true, true, true], [0, 1]])
  })

  it('blow a tank’s turret clear once as it goes up, and put it back when it is renewed', () => {
    const { log, store, draw, vehicles } = harness()
    store.push(10, new Map([[3, { ...tank(1, { hp: 0 }), flags: { flags: FLAG_WRECKED, stance: 0, held: 0 } }]]))
    draw(10)
    draw(10.5)
    expect(log.filter((line) => line === 'turret thrown')).toHaveLength(1)
    expect((vehicles.model(3) as TankModel).turretOn).toBe(false)
    store.push(12, new Map([[3, tank(1)]]))
    draw(12)
    expect((vehicles.model(3) as TankModel).turretOn).toBe(true)
  })

  it('blow every piece still on a plane clear as it goes up, but not a wing already shot off', () => {
    const { log, store, draw, vehicles } = harness()
    // Its left wing (slot 2) is gone already, and was thrown when it went.
    store.push(10, new Map([[3, plane(1, { parts: 2 << 4 })]]))
    draw(10)
    expect(log.filter((line) => line === 'turret thrown')).toHaveLength(1)
    store.push(12, new Map([[3, plane(1, { wrecked: true, parts: 2 << 4 })]]))
    draw(12)
    draw(12.5)
    const root = vehicles.model(3)!.root
    // The right wing and the propeller.
    expect(log.filter((line) => line === 'turret thrown')).toHaveLength(3)
    for (const name of ['wing_L', 'wing_R', 'prop']) expect(root.getObjectByName(name)!.visible, name).toBe(false)
    store.push(14, new Map([[3, plane(1)]]))
    draw(14)
    for (const name of ['wing_L', 'wing_R', 'prop']) expect(root.getObjectByName(name)!.visible, name).toBe(true)
  })

  it('blow every part of a Skua clear as it goes up, and put them back when it is renewed', () => {
    const { log, store, draw, vehicles } = harness()
    const skua = (wrecked: boolean): Components => ({
      kind: { kind: KIND_SKUA }, place: { x: 100, y: 145, z: 0 }, orientation: { qx: 0, qy: 0, qz: 0 }, steer: { steer: 0, throttle: 0, slip: 0 },
      health: { hp: wrecked ? 0 : 140 },
      ...(wrecked ? { flags: { flags: FLAG_WRECKED, stance: 0, held: 0 } } : {}),
    })
    store.push(10, new Map([[3, skua(false)]]))
    draw(10)
    expect(log.filter((line) => line === 'turret thrown')).toHaveLength(0)
    const model = vehicles.model(3) as SkuaModel
    expect(model).toBeInstanceOf(SkuaModel)
    store.push(12, new Map([[3, skua(true)]]))
    draw(12)
    draw(12.5)
    // Its nose, head, back, pack, wings, arms, pods and both legs' three bones, each once.
    expect(model.parts).toHaveLength(16)
    expect(log.filter((line) => line === 'turret thrown')).toHaveLength(model.parts.length)
    for (const part of model.parts) expect(part.visible, part.name).toBe(false)
    store.push(14, new Map([[3, skua(false)]]))
    draw(14)
    for (const part of model.parts) expect(part.visible, part.name).toBe(true)
  })

  it('let go of a vehicle and all it carried when it goes', () => {
    const { log, store, vehicles, draw } = harness()
    store.push(10, new Map([[3, tank(1)]]))
    draw(10)
    const model = vehicles.model(3)!
    store.push(12, new Map())
    draw(12)
    expect(vehicles.model(3)).toBeUndefined()
    expect(model.root.parent).toBeNull()
    expect(log).toContain('drop 3')
  })
})
