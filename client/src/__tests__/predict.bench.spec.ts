// What predicting the local player costs over the fixture world: the soldier's and a driven vehicle's
// inputs stepped as they are made, and snapshots replayed over, best of seven runs. For comparing the
// prediction before and after a change to it (PARITY.md, step 4). Skipped unless asked for:
//
//   npm run build:wasm -- --release && BENCH=1 npx vitest run predict.bench --silent=false
import { readFileSync, readdirSync } from 'node:fs'
import { resolve } from 'node:path'
import { it } from 'vitest'
import { SimMotor, type CharacterState, type Neighbour, type VehiclePose } from '@/sim/motor'
import { Predictor } from '@/sim/predict'
import { VehicleDriver } from '@/sim/driver'
import { KIND_JEEP, KIND_TANK, KIND_HELI, type InputFrame } from '@/net/codec'
import type { DriveState } from '@/entities/units'

const root = resolve(process.cwd(), '../fixtures/world')

it.skipIf(!process.env.BENCH)('prediction hot paths', { timeout: 300_000 }, async () => {
  const motor = await SimMotor.create(new Uint8Array(readFileSync(resolve(root, 'world.msgpack'))))
  for (const name of readdirSync(resolve(root, 'tiles')).filter((n) => n.endsWith('.msgpack'))) {
    const [col, row] = name.replace('.msgpack', '').split('_').map(Number) as [number, number]
    motor.addTile({ col, row }, new Uint8Array(readFileSync(resolve(root, 'tiles', name))))
  }
  motor.buildBuildings(0, 0, Infinity, 0)
  const results: Record<string, number> = {}
  const walk = (seq: number): InputFrame => ({ seq, strafe: Math.round(Math.sin(seq / 50) * 127), forward: 127, yaw: (seq * 10) % 6000, buttons: 0, pitch: 0, view: 0, slot: 0, collective: 0, hands: null })
  const drive = (seq: number): InputFrame => ({ seq, strafe: Math.round(Math.sin(seq / 25) * 100), forward: Math.floor(seq / 90) % 3 === 2 ? -127 : 127, yaw: 0, pitch: 0, view: 0, slot: 0, collective: 0, hands: null, buttons: 0 })
  const start: CharacterState = { position: [0, 3, 0], yaw: 0, vy: 0, grounded: false, knock: [0, 0], ride: 0, prone: false, chute: false, spent: 0, winded: false, lost: 0, down: 0, skis: false, skiStrain: 0, swimming: false, ghost: false }

  /** `ticks` inputs stepped as they are made. */
  const soldierApply = (ticks: number) => {
    const predictor = new Predictor(motor, start)
    const begun = performance.now()
    for (let seq = 1; seq <= ticks; seq++) predictor.apply(walk(seq), 1000 + seq)
    return performance.now() - begun
  }
  /** `times` snapshots, each replaying `pending` inputs over the state from that many ticks back. */
  const soldierReconcile = (pending: number, times: number) => {
    const predictor = new Predictor(motor, start)
    for (let seq = 1; seq <= 200; seq++) predictor.apply(walk(seq), 1000 + seq)
    const told = { ...predictor.state, position: [...predictor.state.position] as CharacterState['position'], knock: [...predictor.state.knock] as CharacterState['knock'] }
    for (let seq = 201; seq <= 200 + pending; seq++) predictor.apply(walk(seq), 1000 + seq)
    const begun = performance.now()
    for (let i = 0; i < times; i++) predictor.reconcile(200, told, 1201)
    return performance.now() - begun
  }

  /** A vehicle of `kind` as a snapshot would have it, standing still at `(x, z)`. */
  const parked = (id: number, kind: number, x: number, z: number): VehiclePose => ({ id, kind, x, y: 4, z, qx: 0, qy: 0, qz: 0, qw: 1, hp: 255, damage: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0], air: null, fuel: 1 })
  const still: DriveState = { vx: 0, vy: 0, vz: 0, wx: 0, wy: 0, wz: 0, steer: 0, spin: 0 }
  /** Six parked jeeps round the driven vehicle, within its reach, offered as the snapshot's others. */
  const around = (x: number, z: number): Neighbour[] => Array.from({ length: 6 }, (_, i) => ({ ...parked(10 + i, KIND_JEEP, x + Math.cos(i) * 12, z + Math.sin(i) * 12), vx: 0, vz: 0, steer: 0, throttle: 0, driven: false }))

  /** `ticks` inputs of a vehicle of `kind` driven as they are made. */
  const vehicleApply = (kind: number, ticks: number) => {
    const driver = new VehicleDriver(motor)
    driver.reconcile(0, parked(3, kind, -30, -20), still, 1000)
    const begun = performance.now()
    for (let seq = 1; seq <= ticks; seq++) driver.apply(drive(seq))
    const ms = performance.now() - begun
    driver.dispose()
    return ms
  }
  /** `times` snapshots of a driven jeep, each replaying `pending` inputs, with `neighbours` parked round it. */
  const vehicleReconcile = (pending: number, times: number, neighbours: boolean) => {
    const driver = new VehicleDriver(motor)
    const at = parked(3, KIND_JEEP, -30, -20)
    const others = neighbours ? around(at.x, at.z) : []
    driver.reconcile(0, at, still, 1000, null, others)
    for (let seq = 1; seq <= 120; seq++) driver.apply(drive(seq))
    driver.acknowledge(120 - pending)
    const begun = performance.now()
    for (let i = 0; i < times; i++) driver.reconcile(120 - pending, at, still, 1000, null, others)
    const ms = performance.now() - begun
    driver.dispose()
    return ms
  }

  // Warm up the JIT, then take the best of several runs.
  soldierApply(500); soldierReconcile(8, 100); vehicleApply(KIND_JEEP, 200); vehicleReconcile(8, 20, true)
  const best = (run: () => number) => Math.min(...Array.from({ length: 7 }, run))
  results['soldier apply x 5000'] = best(() => soldierApply(5000))
  results['soldier reconcile 8 x 1000'] = best(() => soldierReconcile(8, 1000))
  results['soldier reconcile 60 x 200'] = best(() => soldierReconcile(60, 200))
  results['jeep apply x 1200'] = best(() => vehicleApply(KIND_JEEP, 1200))
  results['tank apply x 1200'] = best(() => vehicleApply(KIND_TANK, 1200))
  results['heli apply x 1200'] = best(() => vehicleApply(KIND_HELI, 1200))
  results['jeep reconcile 8 x 300'] = best(() => vehicleReconcile(8, 300, false))
  results['jeep reconcile 8 x 300, 6 by'] = best(() => vehicleReconcile(8, 300, true))
  console.log(Object.entries(results).map(([k, v]) => `${k.padEnd(32)}${v.toFixed(1).padStart(9)} ms`).join('\n'))
  motor.dispose()
})
