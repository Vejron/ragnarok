import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { Matrix4, Mesh, Vector3 } from '@ragnarok/engine'
import { kindView } from '@/kinds'
import { beforeAll, describe, expect, it } from 'vitest'
import { CarModel, parseCarModel } from '@/render/car'
import { Debris } from '@/render/debris'
import {
  CAR_DIAL_TOP, BUS_AXLE_Z, BUS_RIDE_HEIGHT, BUS_SEATS, BUS_TRACK_HALF, BUS_WHEEL_RADIUS, EPA_AXLE_Z, EPA_RIDE_HEIGHT, EPA_SEATS, EPA_TRACK_HALF, EPA_WHEEL_RADIUS,
  JEEP_AXLE_Z, JEEP_RIDE_HEIGHT, JEEP_TRACK_HALF, JEEP_WHEEL_RADIUS, ROADSTER_AXLE_Z, ROADSTER_HALF_EXTENTS, ROADSTER_RIDE_HEIGHT, ROADSTER_SEATS, ROADSTER_TRACK_HALF, SCANNER_AXLE_Z, SCANNER_HALF_EXTENTS, SCANNER_LAMPS, SCANNER_RIDE_HEIGHT, SCANNER_SEATS, SCANNER_TRACK_HALF, SCANNER_WHEEL_RADIUS,
  ROADSTER_WHEEL_RADIUS, SPORTS_AXLE_Z, SPORTS_RIDE_HEIGHT, SPORTS_SEATS, SPORTS_TRACK_HALF,
  SPORTS_WHEEL_RADIUS, TECHNICAL_AXLES_Z, TECHNICAL_RIDE_HEIGHT, TECHNICAL_SEATS, TECHNICAL_TRACK_HALF, TECHNICAL_WHEEL_RADIUS,
  SAAB_900_AXLE_Z, SAAB_900_RIDE_HEIGHT, SAAB_900_SEATS, SAAB_900_TRACK_HALF, SAAB_900_WHEEL_RADIUS, SAAB_9000_AXLE_Z, SAAB_9000_RIDE_HEIGHT, SAAB_9000_SEATS, SAAB_9000_TRACK_HALF, SAAB_9000_WHEEL_RADIUS, VOLVO_240_AXLE_Z, VOLVO_240_RIDE_HEIGHT, VOLVO_240_SEATS, VOLVO_240_TRACK_HALF, VOLVO_240_WHEEL_RADIUS, VOLVO_740_AXLE_Z, VOLVO_740_RIDE_HEIGHT, VOLVO_740_SEATS, VOLVO_740_TRACK_HALF, VOLVO_740_WHEEL_RADIUS, GTI_AXLE_Z, GTI_RIDE_HEIGHT, GTI_SEATS, GTI_TRACK_HALF, GTI_WHEEL_RADIUS, TRANSPORTER_AXLE_Z, TRANSPORTER_RIDE_HEIGHT, TRANSPORTER_SEATS, TRANSPORTER_TRACK_HALF, TRANSPORTER_WHEEL_RADIUS, KADETT_AXLE_Z, KADETT_RIDE_HEIGHT, KADETT_SEATS, KADETT_TRACK_HALF, KADETT_WHEEL_RADIUS, OMEGA_AXLE_Z, OMEGA_RIDE_HEIGHT, OMEGA_SEATS, OMEGA_TRACK_HALF, OMEGA_WHEEL_RADIUS, SIERRA_AXLE_Z, SIERRA_RIDE_HEIGHT, SIERRA_SEATS, SIERRA_TRACK_HALF, SIERRA_WHEEL_RADIUS, ESCORT_AXLE_Z, ESCORT_RIDE_HEIGHT, ESCORT_SEATS, ESCORT_TRACK_HALF, ESCORT_WHEEL_RADIUS,
  DOOR_SWING, POLICE_CAR_AXLE_Z, POLICE_CAR_RIDE_HEIGHT, POLICE_CAR_SEATS, POLICE_CAR_TRACK_HALF, POLICE_CAR_WHEEL_RADIUS, AMBULANCE_AXLE_Z, AMBULANCE_RIDE_HEIGHT, AMBULANCE_SEATS, AMBULANCE_TRACK_HALF, AMBULANCE_WHEEL_RADIUS, POLICE_VAN_AXLE_Z, POLICE_VAN_RIDE_HEIGHT, POLICE_VAN_SEATS, POLICE_VAN_TRACK_HALF, POLICE_VAN_WHEEL_RADIUS,
} from '@/sim/consts'
import { KIND_BUS, KIND_EPA, KIND_JEEP, KIND_ROADSTER, KIND_SCANNER, KIND_SPORTS, KIND_TECHNICAL, KIND_SAAB_900, KIND_SAAB_9000, KIND_VOLVO_240, KIND_VOLVO_740, KIND_GTI, KIND_TRANSPORTER, KIND_KADETT, KIND_OMEGA, KIND_SIERRA, KIND_ESCORT, KIND_POLICE_CAR, KIND_AMBULANCE, KIND_POLICE_VAN, THRUST_BOOST, THRUST_LIFT } from '@/net/codec'
import { triangleCount } from './helpers'
import { vehicleDef } from '@/sim/vehicles'

const IDENTITY: [number, number, number, number] = [0, 0, 0, 1]

/** The period cars of the traffic (VEHICLE-KINDS.md#period-cars) besides the jeep and the sports car. */
const PERIOD = ['saab_900', 'saab_9000', 'volvo_240', 'volvo_740', 'gti', 'transporter', 'kadett', 'omega', 'sierra', 'escort', 'police_car', 'ambulance', 'police_van'] as const

async function load(kind: 'jeep' | 'sports' | 'roadster' | 'scanner' | 'technical' | 'bus' | 'epa' | (typeof PERIOD)[number]) {
  const bytes = readFileSync(resolve(process.cwd(), `public/models/${kind}.glb`))
  // A copy made here, so it is an ArrayBuffer of the realm the loader checks against.
  const copy = new Uint8Array(bytes.length)
  copy.set(bytes)
  await parseCarModel(kind, copy.buffer)
}

beforeAll(async () => {
  await load('jeep')
  await load('sports')
  await load('roadster')
  await load('scanner')
  await load('technical')
  await load('bus')
  await load('epa')
  for (const kind of PERIOD) await load(kind)
})

const triangles = (car: CarModel) => triangleCount(car.root)

describe.each([
  ['jeep', KIND_JEEP, JEEP_TRACK_HALF, [-JEEP_AXLE_Z, JEEP_AXLE_Z], JEEP_WHEEL_RADIUS, JEEP_RIDE_HEIGHT, 4],
  ['sports car', KIND_SPORTS, SPORTS_TRACK_HALF, [-SPORTS_AXLE_Z, SPORTS_AXLE_Z], SPORTS_WHEEL_RADIUS, SPORTS_RIDE_HEIGHT, SPORTS_SEATS],
  ['Roadster', KIND_ROADSTER, ROADSTER_TRACK_HALF, [-ROADSTER_AXLE_Z, ROADSTER_AXLE_Z], ROADSTER_WHEEL_RADIUS, ROADSTER_RIDE_HEIGHT, ROADSTER_SEATS],
  ['Sentinel', KIND_SCANNER, SCANNER_TRACK_HALF, [-SCANNER_AXLE_Z, SCANNER_AXLE_Z], SCANNER_WHEEL_RADIUS, SCANNER_RIDE_HEIGHT, SCANNER_SEATS],
  ['technical', KIND_TECHNICAL, TECHNICAL_TRACK_HALF, TECHNICAL_AXLES_Z, TECHNICAL_WHEEL_RADIUS, TECHNICAL_RIDE_HEIGHT, TECHNICAL_SEATS],
  ['bus', KIND_BUS, BUS_TRACK_HALF, [-BUS_AXLE_Z, BUS_AXLE_Z], BUS_WHEEL_RADIUS, BUS_RIDE_HEIGHT, BUS_SEATS],
  ['EPA traktor', KIND_EPA, EPA_TRACK_HALF, [-EPA_AXLE_Z, EPA_AXLE_Z], EPA_WHEEL_RADIUS, EPA_RIDE_HEIGHT, EPA_SEATS],
  ['Saab 900 Turbo', KIND_SAAB_900, SAAB_900_TRACK_HALF, [-SAAB_900_AXLE_Z, SAAB_900_AXLE_Z], SAAB_900_WHEEL_RADIUS, SAAB_900_RIDE_HEIGHT, SAAB_900_SEATS],
  ['Saab 9000', KIND_SAAB_9000, SAAB_9000_TRACK_HALF, [-SAAB_9000_AXLE_Z, SAAB_9000_AXLE_Z], SAAB_9000_WHEEL_RADIUS, SAAB_9000_RIDE_HEIGHT, SAAB_9000_SEATS],
  ['Volvo 240', KIND_VOLVO_240, VOLVO_240_TRACK_HALF, [-VOLVO_240_AXLE_Z, VOLVO_240_AXLE_Z], VOLVO_240_WHEEL_RADIUS, VOLVO_240_RIDE_HEIGHT, VOLVO_240_SEATS],
  ['Volvo 740', KIND_VOLVO_740, VOLVO_740_TRACK_HALF, [-VOLVO_740_AXLE_Z, VOLVO_740_AXLE_Z], VOLVO_740_WHEEL_RADIUS, VOLVO_740_RIDE_HEIGHT, VOLVO_740_SEATS],
  ['Golf GTI', KIND_GTI, GTI_TRACK_HALF, [-GTI_AXLE_Z, GTI_AXLE_Z], GTI_WHEEL_RADIUS, GTI_RIDE_HEIGHT, GTI_SEATS],
  ['VW Transporter', KIND_TRANSPORTER, TRANSPORTER_TRACK_HALF, [-TRANSPORTER_AXLE_Z, TRANSPORTER_AXLE_Z], TRANSPORTER_WHEEL_RADIUS, TRANSPORTER_RIDE_HEIGHT, TRANSPORTER_SEATS],
  ['Opel Kadett', KIND_KADETT, KADETT_TRACK_HALF, [-KADETT_AXLE_Z, KADETT_AXLE_Z], KADETT_WHEEL_RADIUS, KADETT_RIDE_HEIGHT, KADETT_SEATS],
  ['Opel Omega', KIND_OMEGA, OMEGA_TRACK_HALF, [-OMEGA_AXLE_Z, OMEGA_AXLE_Z], OMEGA_WHEEL_RADIUS, OMEGA_RIDE_HEIGHT, OMEGA_SEATS],
  ['Ford Sierra', KIND_SIERRA, SIERRA_TRACK_HALF, [-SIERRA_AXLE_Z, SIERRA_AXLE_Z], SIERRA_WHEEL_RADIUS, SIERRA_RIDE_HEIGHT, SIERRA_SEATS],
  ['Ford Escort', KIND_ESCORT, ESCORT_TRACK_HALF, [-ESCORT_AXLE_Z, ESCORT_AXLE_Z], ESCORT_WHEEL_RADIUS, ESCORT_RIDE_HEIGHT, ESCORT_SEATS],
  ['police car', KIND_POLICE_CAR, POLICE_CAR_TRACK_HALF, [-POLICE_CAR_AXLE_Z, POLICE_CAR_AXLE_Z], POLICE_CAR_WHEEL_RADIUS, POLICE_CAR_RIDE_HEIGHT, POLICE_CAR_SEATS],
  ['ambulance', KIND_AMBULANCE, AMBULANCE_TRACK_HALF, [-AMBULANCE_AXLE_Z, AMBULANCE_AXLE_Z], AMBULANCE_WHEEL_RADIUS, AMBULANCE_RIDE_HEIGHT, AMBULANCE_SEATS],
  ['police van', KIND_POLICE_VAN, POLICE_VAN_TRACK_HALF, [-POLICE_VAN_AXLE_Z, POLICE_VAN_AXLE_Z], POLICE_VAN_WHEEL_RADIUS, POLICE_VAN_RIDE_HEIGHT, POLICE_VAN_SEATS],
] as const)('the %s model', (_name, kind, trackHalf, [front, rear], radius, ride, seats) => {
  it('has its wheels where the physics has them, touching the ground at its ride height', () => {
    const car = (kindView(kind).model(1) as CarModel)
    car.update([0, 0, 0], IDENTITY, 0)
    car.root.updateMatrixWorld(true)
    for (const [tag, x, z] of [['FL', -trackHalf, front], ['FR', trackHalf, front], ['RL', -trackHalf, rear], ['RR', trackHalf, rear]] as const) {
      const wheel = car.root.getObjectByName(`wheel_${tag}`)!
      const at = wheel.getWorldPosition(new Vector3())
      expect(at.x).toBeCloseTo(x, 3)
      expect(at.z).toBeCloseTo(z, 3)
      // The wheel's lowest point is on the ground, `ride` below the chassis centre.
      expect(at.y - radius).toBeCloseTo(-ride, 3)
    }
    car.dispose()
  })

  it('reads its springs under its hard points and rides each wheel up on its own, back to where it is modelled', () => {
    const car = (kindView(kind).model(1) as CarModel)
    // Each wheel's spring is read where the physics hangs it.
    const hubs = [...car.hubPoints].map((v) => Math.round(v * 1000) / 1000)
    expect(hubs).toHaveLength(8)
    for (const [x, z] of [[-trackHalf, front], [trackHalf, front], [-trackHalf, rear], [trackHalf, rear]] as const) {
      expect(hubs.some((_, i) => i % 2 === 0 && Math.abs(hubs[i]! - x) < 1e-3 && Math.abs(hubs[i + 1]! - z) < 1e-3)).toBe(true)
    }
    car.update([0, 0, 0], IDENTITY, 0)
    const height = (n: number) => {
      car.root.updateMatrixWorld(true)
      const wheel = car.root.getObjectByName(`wheel_${(['FL', 'FR', 'RL', 'RR'] as const).find((tag) => {
        const at = car.root.getObjectByName(`wheel_${tag}`)!.getWorldPosition(new Vector3())
        return Math.abs(at.x - car.hubPoints[2 * n]!) < 1e-3 && Math.abs(at.z - car.hubPoints[2 * n + 1]!) < 1e-3
      })}`)!
      return wheel.getWorldPosition(new Vector3()).y
    }
    // Settled on flat ground the springs hold each wheel where the model has it: on the ground at the ride height.
    const settled = radius - ride
    for (let frame = 0; frame < 60; frame++) car.setHeights([settled, settled, settled, settled], 1 / 60)
    for (const n of [0, 1, 2, 3]) expect(height(n)).toBeCloseTo(settled, 3)
    // A second over a 5 cm kerb under the first wheel only: it rides up the whole way, the others stay.
    for (let frame = 0; frame < 60; frame++) car.setHeights([settled + 0.05, settled, settled, settled], 1 / 60)
    expect(height(0) - settled).toBeCloseTo(0.05, 3)
    for (const n of [1, 2, 3]) expect(height(n)).toBeCloseTo(settled, 3)
    // In a single frame it goes only part of the way: a jump in the pose never snaps a wheel.
    car.setHeights(null, 1 / 60)
    expect(height(0) - settled).toBeGreaterThan(0.01)
    for (let frame = 0; frame < 60; frame++) car.setHeights(null, 1 / 60)
    expect(height(0)).toBeCloseTo(settled, 3)
    car.dispose()
  })

  it('hangs its front doors on the hinges the server has, swings them open outwards and throws one off', () => {
    const doors = vehicleDef(kind).doors
    const car = (kindView(kind).model(1) as CarModel)
    if (doors.length === 0) {
      expect(car.root.getObjectByName('door_FL')).toBeUndefined()
      car.dispose()
      return
    }
    expect(doors).toHaveLength(2)
    doors.forEach((door, n) => {
      const node = car.root.getObjectByName(n === 0 ? 'door_FL' : 'door_FR')!
      expect([node.position.x, node.position.y, node.position.z].map((v) => Math.round(v * 1000) / 1000)).toEqual([...door.pivot])
    })
    const door = doors[0]!
    car.update([0, 0, 0], IDENTITY, 0)
    // The door's free edge: a front door's back edge, or a gull wing's foot, halfway along it.
    const freeEdge = () => {
      car.root.updateMatrixWorld(true)
      const node = car.root.getObjectByName('door_FL')!
      const local = door.gull
        ? new Vector3(door.hinge[0] - door.pivot[0], door.hinge[1] - door.pivot[1], door.length / 2)
        : new Vector3(0, 0, door.length)
      return local.applyMatrix4(new Matrix4().fromArray(node.matrixWorld))
    }
    const shut = freeEdge()
    // It eases towards how far open the server says, between snapshots, and gets there.
    car.swingDoors(1, 0, 0, 1 / 60, null, new Vector3())
    expect(car.doorsOpen[0]).toBeGreaterThan(0.1 * door.swing)
    expect(car.doorsOpen[0]).toBeLessThan(0.6 * door.swing)
    car.swingDoors(1, 0, 0, 1, null, new Vector3())
    expect(car.doorsOpen).toEqual([door.swing, 0])
    const open = freeEdge()
    if (door.gull) {
      // A gull wing lifts its foot up and out, over the roof's height.
      expect(open.x).toBeLessThan(shut.x - 0.1)
      expect(open.y).toBeGreaterThan(door.pivot[1])
      expect(open.z).toBeCloseTo(shut.z, 3)
    } else {
      expect(door.swing).toBe(DOOR_SWING)
      expect(open.x).toBeLessThan(shut.x - 0.8 * door.length * Math.sin(DOOR_SWING))
      expect(open.z).toBeLessThan(shut.z)
    }
    // Off it comes, and is not drawn on the car.
    car.swingDoors(1, 0, 0b10, 1 / 60, null, new Vector3())
    expect(car.root.getObjectByName('door_FR')!.visible).toBe(false)
    expect(car.root.getObjectByName('door_FL')!.visible).toBe(true)
    car.dispose()
  })

  it('has a seat marker where the server puts each rider\'s head', () => {
    const car = (kindView(kind).model(1) as CarModel)
    const heads = vehicleDef(kind).seatHeads
    expect(car.seatMarkers).toHaveLength(seats)
    expect(heads).toHaveLength(seats)
    car.seatMarkers.forEach((marker, seat) => {
      expect([marker.x, marker.y, marker.z].map((v) => Math.round(v * 1000) / 1000)).toEqual([...heads[seat]!])
    })
    car.dispose()
  })

  it('shines its headlights from the front lamps, along the nose and dipped toward the road', () => {
    const car = (kindView(kind).model(1) as CarModel)
    // Turned a quarter to the left: the nose points along -x.
    car.update([10, 0, 0], [0, Math.SQRT1_2, 0, Math.SQRT1_2], 0)
    const beam = car.headlight()!
    expect(beam.at.x).toBeLessThan(10 + front)
    expect(Math.abs(beam.at.z)).toBeLessThan(0.05)
    expect(beam.at.y).toBeGreaterThan(-ride)
    expect(beam.at.y).toBeLessThan(1.5)
    expect(beam.direction.x).toBeLessThan(-0.99)
    expect(beam.direction.y).toBeLessThan(0)
    car.dispose()
  })

  it('steers the front wheels only and stays low-poly', () => {
    const car = (kindView(kind).model(1) as CarModel)
    car.update([0, 0, 0], IDENTITY, 1)
    expect(car.root.getObjectByName('pivot_FL')!.rotation.y).toBeLessThan(-0.3)
    expect(car.root.getObjectByName('pivot_RL')!.rotation.y).toBe(0)
    // The technical is a ready-made model, painted by its pictures, at about four times a built car's triangles.
    expect(triangles(car)).toBeLessThan(kind === KIND_TECHNICAL ? 10_000 : 2500)
    car.dispose()
  })

  it('turns its speedometer\u2019s needle from down and to the left standing to the right going fast', () => {
    const car = (kindView(kind).model(1) as CarModel)
    const needle = car.root.getObjectByName('needle_speed')!
    // The needle points up the dial's face; its tip seen from the driver's seat, looking along -z.
    const tip = () => new Vector3(0, 1, 0).applyQuaternion(needle.quaternion)
    car.setSpeed(0)
    expect(tip().x).toBeLessThan(-0.5)
    car.setSpeed(CAR_DIAL_TOP)
    expect(tip().x).toBeGreaterThan(0.5)
    car.dispose()
  })
})

describe('a car’s parts merged', () => {
  const meshesOf = (car: CarModel) => {
    const meshes: Mesh[] = []
    car.root.traverse((node) => {
      if (node instanceof Mesh) meshes.push(node)
    })
    return meshes
  }

  it('draws a period car with some ten meshes, its wheels sharing a geometry a side', () => {
    const car = kindView(KIND_VOLVO_240).model(1) as CarModel
    // The speedometer's needle is one of them: it turns by itself, as the steering wheel does.
    expect(meshesOf(car).length).toBeLessThanOrEqual(17)
    const wheel = (name: string) => meshesOf(car).find((mesh) => mesh.parent?.name === name || mesh.parent?.parent?.name === name)!.geometry
    expect(wheel('wheel_FL')).toBe(wheel('wheel_RL'))
    expect(wheel('wheel_FR')).toBe(wheel('wheel_RR'))
    car.dispose()
  })

  it('still breaks its lights, cracks its glass and throws off a bumper in its own colours', () => {
    const car = kindView(KIND_VOLVO_240).model(1) as CarModel
    const names = () => meshesOf(car).map((mesh) => mesh.material.name)
    expect(names()).toEqual(expect.arrayContaining(['lamp', 'red', 'glass', 'merged']))
    const debris = new Debris()
    // A battered front and back, and the right rear wheel gone.
    car.wear([200, 200, 0, 0, 0, 0, 0, 255], false, debris, new Vector3())
    expect(names()).not.toContain('lamp')
    expect(names()).not.toContain('red')
    expect(names()).toContain('broken')
    expect(names()).toContain('cracked')
    expect(debris.count).toBeGreaterThanOrEqual(2)
    // Every merged piece that flew off carries a colour for each of its corners.
    let pieces = 0
    debris.root.traverse((node) => {
      if (!(node instanceof Mesh) || node.material.name !== 'merged') return
      pieces++
      expect([3, 4].map((size) => size * node.geometry.vertexCount)).toContain(node.geometry.colors?.length)
    })
    expect(pieces).toBeGreaterThan(0)
    car.wear([0, 0, 0, 0, 0, 0, 0, 0], false, debris, new Vector3())
    expect(names()).toEqual(expect.arrayContaining(['lamp', 'red', 'glass']))
    car.dispose()
  })
})

describe('the inside of a car', () => {
  const linings = (car: CarModel) => {
    const meshes: Mesh[] = []
    car.root.traverse((node) => {
      if (node instanceof Mesh && node.material.name === 'lining') meshes.push(node)
    })
    return meshes
  }
  const place = (car: CarModel, steer = 0) => car.update([100, 5, 100], IDENTITY, steer)

  it('is not drawn, nor even built, for a car seen from a way off', () => {
    const car = kindView(KIND_VOLVO_240).model(1) as CarModel
    place(car)
    // The chase camera, nine metres behind.
    car.showInside({ x: 100, y: 7, z: 109 })
    expect(car.insideShown).toBe(false)
    expect(linings(car)).toHaveLength(0)
    car.dispose()
  })

  it('is the backs of the body, drawn from the driver’s seat and gone again from outside', () => {
    const car = kindView(KIND_VOLVO_240).model(1) as CarModel
    place(car)
    const [hx, hy, hz] = vehicleDef(KIND_VOLVO_240).seatHeads[0]!
    car.showInside({ x: 100 + hx, y: 5 + hy, z: 100 + hz })
    expect(car.insideShown).toBe(true)
    const inside = linings(car)
    expect(inside.length).toBeGreaterThanOrEqual(2)
    for (const lining of inside) {
      expect(lining.material.side).toBe('back')
      expect(lining.castShadow).toBe(false)
      // The same faces as a mesh of the body beside it, not a copy of them.
      expect(lining.parent!.children.some((skin) => skin !== lining && skin instanceof Mesh && skin.geometry === lining.geometry)).toBe(true)
    }
    car.showInside({ x: 100, y: 7, z: 109 })
    expect(car.insideShown).toBe(false)
    car.dispose()
  })

  it('follows the body as it is dented and loses a bumper', () => {
    const car = kindView(KIND_VOLVO_240).model(1) as CarModel
    place(car)
    car.showInside({ x: 100, y: 5.6, z: 100 })
    const before = linings(car).map((lining) => lining.geometry)
    car.wear([200, 200, 0, 0, 0, 0, 0, 0], false, new Debris(), new Vector3())
    car.showInside({ x: 100, y: 5.6, z: 100 })
    const after = linings(car)
    expect(after.some((lining, i) => lining.geometry !== before[i])).toBe(true)
    for (const lining of after) expect(lining.parent!.children.some((skin) => skin !== lining && skin instanceof Mesh && skin.geometry === lining.geometry)).toBe(true)
    car.dispose()
  })

  it.each([KIND_VOLVO_240, KIND_TRANSPORTER, KIND_JEEP, KIND_BUS, KIND_EPA, KIND_TECHNICAL])('has a steering wheel before the driver that turns with the front wheels (kind %i)', (kind) => {
    const car = kindView(kind).model(1) as CarModel
    const wheel = car.root.getObjectByName('steering')!
    expect(wheel).toBeDefined()
    // Ahead of the driver's head and below it, on their side of the car.
    const [hx, hy, hz] = vehicleDef(kind).seatHeads[0]!
    expect(wheel.position.x).toBeCloseTo(hx, 1)
    expect(wheel.position.z).toBeLessThan(hz - 0.2)
    expect(wheel.position.y).toBeLessThan(hy)
    place(car, 0)
    expect(wheel.rotation.z).toBeCloseTo(0)
    // To the right is clockwise from the seat, which looks along -Z: a negative turn about +Z.
    place(car, 1)
    expect(wheel.rotation.z).toBeLessThan(-1)
    const pivot = car.root.getObjectByName('pivot_FL')!
    expect(Math.sign(wheel.rotation.z)).toBe(Math.sign(pivot.rotation.y))
    car.dispose()
  })
})

describe('a car\u2019s wheels as its tyres slip', () => {
  const roll = (car: CarModel, tag: string) => car.root.getObjectByName(`wheel_${tag}`)!.rotation.x
  /** Drives `car` along its nose at `speed` m/s for a second, its tyres slipping by `slip` on `throttle`. */
  const drive = (car: CarModel, speed: number, slip: number, throttle: number) => {
    for (let frame = 0; frame <= 60; frame++) {
      car.setSlip(slip, throttle, 1 / 60)
      car.update([0, 0, (-speed * frame) / 60], IDENTITY, 0)
    }
  }

  it('spins a rear-driven car\u2019s rear wheels where it stands, and not its front ones', () => {
    const car = kindView(KIND_VOLVO_740).model(1) as CarModel
    drive(car, 0, 1, 1)
    expect(Math.abs(roll(car, 'RL'))).toBeGreaterThan(10)
    expect(roll(car, 'FL')).toBe(0)
    car.dispose()
  })

  it('spins a front-driven car\u2019s front wheels', () => {
    const car = kindView(KIND_GTI).model(1) as CarModel
    drive(car, 0, 1, 1)
    expect(Math.abs(roll(car, 'FL'))).toBeGreaterThan(10)
    expect(roll(car, 'RL')).toBe(0)
    car.dispose()
  })

  it('stops every wheel dead under the locked brake, and only the rear ones on the handbrake', () => {
    const braked = kindView(KIND_VOLVO_740).model(1) as CarModel
    drive(braked, 15, -1, -1)
    expect(roll(braked, 'FL')).toBe(0)
    expect(roll(braked, 'RR')).toBe(0)
    const held = kindView(KIND_VOLVO_740).model(1) as CarModel
    drive(held, 15, -1, 0)
    expect(roll(held, 'RL')).toBe(0)
    expect(Math.abs(roll(held, 'FL'))).toBeCloseTo(15 / VOLVO_740_WHEEL_RADIUS, 1)
    braked.dispose()
    held.dispose()
  })
})

describe('the two cars', () => {
  it('differ in clearance: the jeep sits much higher', () => {
    expect(JEEP_RIDE_HEIGHT).toBeGreaterThan(SPORTS_RIDE_HEIGHT * 2)
    expect(JEEP_WHEEL_RADIUS).toBeGreaterThan(SPORTS_WHEEL_RADIUS * 1.5)
  })
})

describe('the EPA traktor model', () => {
  const glassOf = (car: CarModel) => {
    const panes: number[] = []
    car.root.traverse((node) => {
      if (node instanceof Mesh && node.material.name === 'glass') panes.push(node.material.opacity)
    })
    return panes
  }

  it.each([KIND_EPA, KIND_TECHNICAL, KIND_BUS])('is seen through its glass, so whoever sits behind it shows (kind %i)', (kind) => {
    const car = kindView(kind).model(1) as CarModel
    expect(glassOf(car).length).toBeGreaterThan(0)
    expect(glassOf(car).every((opacity) => opacity < 0.6)).toBe(true)
    car.dispose()
  })

  it('keeps the glass of a kind that gives it no opacity solid, as the jeep\'s windscreen', () => {
    const jeep = kindView(KIND_JEEP).model(1) as CarModel
    expect(glassOf(jeep).length).toBeGreaterThan(0)
    expect(glassOf(jeep).every((opacity) => opacity === 1)).toBe(true)
    jeep.dispose()
  })
})

describe('the cold-gas nozzles', () => {
  it('blow back out of the Gullwing\'s tail on its boost', () => {
    const car = kindView(KIND_ROADSTER).model(1) as CarModel
    car.update([10, 2, -5], IDENTITY, 0)
    expect(car.jets(0)).toHaveLength(0)
    const rear = car.jets(THRUST_BOOST)
    expect(rear).toHaveLength(4)
    const [, , hz] = ROADSTER_HALF_EXTENTS
    for (const { at, direction } of rear) {
      // Out of the tail (+Z is behind), blowing backwards.
      expect(at.z - -5).toBeGreaterThan(hz)
      expect(direction.z).toBeCloseTo(1)
    }
    // Turned half round, the rear jets blow the other way.
    car.update([0, 0, 0], [0, 1, 0, 0], 0)
    expect(car.jets(THRUST_BOOST)[0]!.direction.z).toBeCloseTo(-1)
    car.dispose()
  })

  it('blow down from six nozzles under the Sentinel as it hops and hovers, and it has none at the back', () => {
    const car = kindView(KIND_SCANNER).model(1) as CarModel
    car.update([10, 2, -5], IDENTITY, 0)
    const lift = car.jets(THRUST_LIFT)
    expect(lift).toHaveLength(6)
    expect(car.jets(THRUST_BOOST)).toHaveLength(0)
    const [hx, hy] = SCANNER_HALF_EXTENTS
    for (const { at, direction } of lift) {
      expect(Math.abs(at.x - 10)).toBeLessThan(hx)
      expect(at.y - 2).toBeLessThan(-hy * 0.5)
      expect(direction.y).toBeCloseTo(-1)
    }
    car.dispose()
  })
})

describe('the Sentinel model', () => {
  it('has its scanner lamps in a row across the nose, the driver\'s side first, and no other car has them', () => {
    const car = kindView(KIND_SCANNER).model(1) as CarModel
    expect(car.scannerLamps).toBe(SCANNER_LAMPS)
    const [hx, , hz] = SCANNER_HALF_EXTENTS
    const at = Array.from({ length: SCANNER_LAMPS }, (_, index) => car.root.getObjectByName(`scanner_${index}`)!.position)
    for (const [index, lamp] of at.entries()) {
      // On the nose (-Z is ahead), within its width, each to the right of the one before.
      expect(lamp.z).toBeLessThan(-hz + 0.1)
      expect(Math.abs(lamp.x)).toBeLessThan(hx)
      if (index > 0) expect(lamp.x).toBeGreaterThan(at[index - 1]!.x)
    }
    car.dispose()
    for (const kind of [KIND_ROADSTER, KIND_SPORTS]) {
      const other = kindView(kind).model(1) as CarModel
      expect(other.scannerLamps).toBe(0)
      expect(other.scan(3)).toBeNull()
      other.dispose()
    }
  })
})
