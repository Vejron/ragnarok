import init, { ClientSim, Soldier } from './wasm/sim'
import { DAMAGE_TURRET, TURRET_GONE, type InputFrame } from '@/net/codec'
import type { TileRef } from '@/world'

export type Vec3 = [number, number, number]

/**
 * Mirrors `sim::Character`. Position is the capsule centre. It crosses to the WASM as a `Soldier`
 * (`crates/sim-wasm/src/predict.rs`), filled by `fillSoldier` and read back by `stateOf`.
 */
export interface CharacterState {
  position: Vec3
  yaw: number
  vy: number
  grounded: boolean
  /** Leftover knockback velocity `[x, z]`, m/s. */
  knock: [number, number]
  /** Id of the vehicle stood on, or 0. The predicted frame is then the one where that vehicle is still. */
  ride: number
  /** Lying down. */
  prone: boolean
  /** Hanging under an open parachute; `knock` is then the glide. */
  chute: boolean
  /** Stamina used up, 0 (rested) ..= `STAMINA_FULL`, in whole points. */
  spent: number
  /** Ran out of stamina and has not got enough back: running is walking, jumps are low. */
  winded: boolean
  /** The limbs lost (`LIMB_*`): one leg hops, none crawls. The server's to change. */
  lost: number
  /** Ticks of knockdown left: thrown by a blast and lying helpless, counted on the ground (KNOCKDOWN.md). */
  down: number
  /** On skis: `knock` is all the speed, and walking is off. */
  skis: boolean
  /** Ticks the skis have been too far across the way they are going. */
  skiStrain: number
  /** Swimming in deep water: no gravity, no gun, and `vy` is the stroke's. */
  swimming: boolean
  /** A ghost (GHOSTS.md): flies through everything, `knock` and `vy` its velocity. The server's to change. */
  ghost: boolean
}

/** The soldier as the game reads it, from what the WASM wrote into `soldier`. */
export function stateOf(soldier: Soldier): CharacterState {
  const s = soldier
  return {
    position: [s.x, s.y, s.z], yaw: s.yaw, vy: s.vy, grounded: s.grounded, knock: [s.knockX, s.knockZ], ride: s.ride, prone: s.prone, chute: s.chute,
    spent: s.spent, winded: s.winded, lost: s.lost, down: s.down, skis: s.skis, skiStrain: s.skiStrain, swimming: s.swimming, ghost: s.ghost,
  }
}

/** Writes `state` into `soldier` for the WASM to read. */
export function fillSoldier(soldier: Soldier, state: CharacterState): Soldier {
  const s = soldier
  s.x = state.position[0]
  s.y = state.position[1]
  s.z = state.position[2]
  s.yaw = state.yaw
  s.vy = state.vy
  s.grounded = state.grounded
  s.knockX = state.knock[0]
  s.knockZ = state.knock[1]
  s.ride = state.ride
  s.prone = state.prone
  s.chute = state.chute
  s.spent = state.spent
  s.winded = state.winded
  s.lost = state.lost
  s.down = state.down
  s.skis = state.skis
  s.skiStrain = state.skiStrain
  s.swimming = state.swimming
  s.ghost = state.ghost
  return s
}

/** What a driver asks of a vehicle this tick, as `sim::CarControls`. */
export interface CarControls {
  /** -1 (reverse) ..= 1 (forward). */
  throttle: number
  /** -1 (left) ..= 1 (right). */
  steer: number
  handbrake: boolean
  /** -1 (sink) ..= 1 (climb). Only a helicopter has it. */
  lift: number
  /** A pilot is aboard and the rotor or propeller turns. */
  powered: boolean
  /** Where a plane's or a drone's pilot looks, `[yaw, pitch]`: it turns towards it. Null flies straight on. */
  aim?: [number, number] | null
  /** A Sentinel's rear nozzles are held open. */
  boost?: boolean
  /** A Sentinel hops, then hovers; a hen leaps, then flaps or glides. */
  hop?: boolean
  /** A plane's pilot holds the bomb sight: it flies itself level, and the steer works the rudder alone. */
  bombsight?: boolean
}

/** A simulated vehicle's state, as `ClientSim::car_state` gives it. */
export interface CarBodyState {
  position: [number, number, number]
  /** Unit quaternion `[x, y, z, w]`. */
  rotation: [number, number, number, number]
  linvel: [number, number, number]
  angvel: [number, number, number]
  /** Front wheel angle, radians, and the yaw rate a tank has ramped to. */
  steer: number
  spin: number
  /** A Sentinel's air or a hen's stamina (`SCANNER_AIR` and `HEN_STAMINA` full); null for a kind without either. */
  tank: number | null
  /** The `THRUST_*` nozzles that fired in the last step. */
  firing: number
  /** Steering as a fraction of the lock, for drawing the front wheels. */
  steerFraction: number
}

/** Physics time on this client since the debug readout last reset it (see `render/perf.ts`). */
export const physicsClock = { ms: 0, calls: 0 }

/** Runs `work` and adds its time to `physicsClock`. */
export function timedPhysics<T>(work: () => T): T {
  const started = performance.now()
  try {
    return work()
  } finally {
    physicsClock.ms += performance.now() - started
    physicsClock.calls++
  }
}
const timed = timedPhysics

const flag = (b: boolean | undefined) => (b ? 1 : 0)

/** What a driver's `input` asks of a vehicle of `kind`, read as the server reads it (`CarControls::driven`). */
export function controlsOf(input: InputFrame, kind: number): CarControls {
  const c = ClientSim.controlsFor(kind, input.strafe, input.forward, input.yaw, input.pitch, input.buttons, input.collective)
  return { throttle: c[0]!, steer: c[1]!, handbrake: c[2] === 1, lift: c[3]!, powered: c[4] === 1, aim: c[5] === 1 ? [c[6]!, c[7]!] : null, boost: c[8] === 1, hop: c[9] === 1, bombsight: c[10] === 1 }
}

/** A vehicle as the newest snapshot has it, which its driver's prediction starts from. Metres. */
export interface VehiclePose {
  id: number
  kind: number
  x: number
  y: number
  z: number
  qx: number
  qy: number
  qz: number
  qw: number
  hp: number
  /** `VehicleState::damage`'s parts, all 0 while unhurt. */
  damage: readonly number[]
  /** Air, stamina or battery left, 0..1, for a vehicle that has any. */
  air: number | null
  /** The fuel left in its tank, 0..1: 0 is dry, and its engine gives nothing. Null for a kind that burns none. */
  fuel: number | null
}

/** A vehicle of the newest snapshot, as a solid for the soldier, with its horizontal velocity. */
export type Obstacle = Pick<VehiclePose, 'id' | 'x' | 'y' | 'z' | 'qx' | 'qy' | 'qz' | 'qw'> & { kind?: number; vx?: number; vz?: number; damage?: readonly number[] }

/**
 * A vehicle of the newest snapshot near the one the player drives, to be simulated beside it: its
 * speed over the ground, its front wheels' share of their lock and its throttle (its `steer`
 * component), and whether anyone is in its driver's seat.
 */
export interface Neighbour extends VehiclePose {
  vx: number
  vz: number
  steer: number
  throttle: number
  driven: boolean
}

/** Fetches and compiles the physics' WebAssembly module. Safe to call again: it is loaded once. */
export const loadSim = (): Promise<unknown> => init()

/**
 * The local soldier's world: the server's own physics (`crates/sim`, built to WASM by
 * `npm run build:wasm`), fed the tiles the client streams and the vehicles of the newest snapshot,
 * stepping the soldier exactly as the server does. It replaces the hand-written mirror of the
 * server's character controller.
 */
export class SimMotor {
  /** The soldier `step` hands the WASM to step. */
  private readonly soldier = new Soldier()

  /**
   * @param sim The physics itself, which also predicts the local soldier and the vehicle they drive
   * (`Predictor` and `VehicleDriver` wrap those bindings).
   */
  private constructor(readonly sim: ClientSim) {}

  /** A world from its `world.msgpack` bytes, with no tile in it yet. */
  static async create(manifest: Uint8Array): Promise<SimMotor> {
    await init()
    return new SimMotor(new ClientSim(manifest))
  }

  /** Adds a streamed tile from its file's bytes. Its buildings wait to be made solid (`buildBuildings`). */
  addTile(ref: Pick<TileRef, 'col' | 'row'>, bytes: Uint8Array) {
    timed(() => this.sim.addTile(ref.col, ref.row, bytes))
  }

  /** What making one streamed building solid has been taking, ms, on average of late. */
  private msPerBuilding = 0.5

  /**
   * Makes solid the streamed buildings waiting for it: every one within `near` metres of `(x, z)`,
   * however long that takes, and as many more as fit in about `budgetMs`, nearest first. Returns how
   * many it made.
   */
  buildBuildings(x: number, z: number, near: number, budgetMs: number): number {
    return timed(() => {
      if (this.sim.buildingsPending() === 0) return 0
      const most = Math.max(1, Math.floor(budgetMs / this.msPerBuilding))
      const start = performance.now()
      const built = this.sim.buildPending(x, z, near, most)
      if (built === 0) return 0
      this.sim.refresh()
      this.msPerBuilding = 0.7 * this.msPerBuilding + 0.3 * Math.max(0.01, (performance.now() - start) / built)
      return built
    })
  }

  /** Gives the tile its ground after a crater: `heights` in whole centimetres, as the tile file has them. */
  setTileGround(ref: Pick<TileRef, 'col' | 'row'>, heights: Int32Array) {
    timed(() => this.sim.setTileGround(ref.col, ref.row, heights))
  }

  removeTile(ref: Pick<TileRef, 'col' | 'row'>) {
    timed(() => this.sim.removeTile(ref.col, ref.row))
  }

  /** Nesting of `batch`es under way, and whether a refresh was put off till they end. */
  private batching = 0
  private putOff = false

  /**
   * Runs `work`, putting off the refresh each change in it would make till it is done, and then
   * refreshing once: a tile streaming in replays every gate opened, tree felled and fence broken on it.
   */
  batch<T>(work: () => T): T {
    this.batching++
    try {
      return work()
    } finally {
      if (--this.batching === 0 && this.putOff) {
        this.putOff = false
        timed(() => this.sim.refresh())
      }
    }
  }

  /** Brings the queries up to date now, or at the end of the `batch` under way. */
  private refresh() {
    if (this.batching > 0) this.putOff = true
    else this.sim.refresh()
  }

  /** Fells tree `index` of tile `(col, row)`. */
  fellTree(col: number, row: number, index: number) {
    timed(() => {
      if (this.sim.fellTree(col, row, index)) this.refresh()
    })
  }

  /** Breaks piece `index` of the fences and walls of tile `(col, row)`. */
  breakLine(col: number, row: number, index: number) {
    timed(() => {
      if (this.sim.breakLine(col, row, index)) this.refresh()
    })
  }

  /** Tree `index` of tile `(col, row)` has grown back: solid at `scale` of its size, or not at all for 0 (a sapling). */
  growTree(col: number, row: number, index: number, scale: number) {
    timed(() => {
      if (this.sim.growTree(col, row, index, scale)) this.refresh()
    })
  }

  /** Mends piece `index` of the fences and walls of tile `(col, row)`. */
  mendLine(col: number, row: number, index: number) {
    timed(() => {
      if (this.sim.mendLine(col, row, index)) this.refresh()
    })
  }

  /**
   * Gives each of the tile's `carved` buildings its shape without the cells listed for it, as the
   * server has them.
   */
  setBuildings(col: number, row: number, carved: ReadonlyMap<number, ReadonlySet<number>>) {
    timed(() => {
      for (const [index, cells] of carved) this.sim.carveBuilding(col, row, index, Uint32Array.from(cells))
      this.refresh()
    })
  }

  /**
   * Shuts the gates `shut` of building `index` of tile `(col, row)` (their numbers among its
   * openings) and opens its others, as the server has them: a shut gate is wall.
   */
  setGates(col: number, row: number, index: number, shut: readonly number[]) {
    timed(() => {
      this.sim.setGates(col, row, index, Uint32Array.from(shut))
      this.refresh()
    })
  }

  /**
   * Gives each chunk of placed cubes in `chunks` the shape of its cubes (`cells`, one byte a cube,
   * 0 for none), as the server has them; a chunk with none stops being solid.
   */
  setConstruct(chunks: Iterable<{ chunk: readonly [number, number, number]; cells: Uint8Array }>) {
    timed(() => {
      for (const { chunk, cells } of chunks) this.sim.setConstructChunk(chunk[0], chunk[1], chunk[2], cells)
      this.sim.refresh()
    })
  }

  /** Whether a cube of half side `half` centred at `centre` would overlap a building, tree, vehicle or placed cubes. */
  cubeBlocked(centre: Vec3, half: number): boolean {
    return this.sim.cubeBlocked(centre[0], centre[1], centre[2], half)
  }

  /** Whether a building's standing cells reach within `radius` of `point`. */
  buildingNear(point: Vec3, radius: number): boolean {
    return this.sim.buildingNear(point[0], point[1], point[2], radius)
  }

  /**
   * Makes the vehicles solid for the soldier at the poses of the newest snapshot; the ones missing
   * from `vehicles` go. The server runs them as dynamic bodies; here they only need to block the
   * predicted soldier like they block the real one, and carry it off at their speed when it leaves them.
   */
  setVehicles(vehicles: readonly Obstacle[]) {
    timed(() => {
      const alive = new Set<number>()
      for (const car of vehicles) {
        alive.add(car.id)
        const turret = car.damage?.[DAMAGE_TURRET] !== TURRET_GONE
        this.sim.setObstacle(car.id, car.kind ?? 0, car.x, car.y, car.z, car.qx, car.qy, car.qz, car.qw, car.vx ?? 0, 0, car.vz ?? 0, turret)
      }
      for (const id of this.sim.obstacleIds()) if (!alive.has(id)) this.sim.removeObstacle(id)
      this.sim.refresh()
    })
  }

  /**
   * How far a ray travels before it meets the world or a vehicle, and the surface normal there; null
   * when it reaches `max` clear. Used to draw where a grenade will go.
   */
  castRay(origin: Vec3, dir: Vec3, max: number): { t: number; normal: Vec3 } | null {
    const hit = this.sim.castRay(origin[0], origin[1], origin[2], dir[0], dir[1], dir[2], max)
    if (hit.length < 4) return null
    return { t: hit[0]!, normal: [hit[1]!, hit[2]!, hit[3]!] }
  }

  /**
   * The flight of a full, pure throw of the disc `item` from `eye`, looking along `yaw` and `pitch`,
   * thrown high with `high` (`shared::disc_golf::path`, the server's own): `[flying, x0, y0, z0, …]`,
   * a point every `every` ticks and where it comes to lie. Empty for an item that is no disc.
   */
  discPath(item: number, eye: Vec3, yaw: number, pitch: number, high: boolean, every: number): Float32Array {
    return timed(() => this.sim.discPath(item, eye[0], eye[1], eye[2], yaw, pitch, high, every))
  }

  /** Hangs the chains of disc golf basket `key`, standing on `foot`, at rest (`crates/sim/src/chains.rs`). */
  spawnChains(key: number, foot: Vec3) {
    this.sim.spawnChains(key, foot[0], foot[1], foot[2])
  }

  removeChains(key: number) {
    this.sim.removeChains(key)
  }

  /** Where the disc among the chains is now, or null once none is. */
  strikeChains(at: Vec3 | null) {
    this.sim.strikeChains(at?.[0] ?? 0, at?.[1] ?? 0, at?.[2] ?? 0, at !== null)
  }

  /** A disc flying at `velocity` (m/s) met the chains of basket `key` at `at`. */
  kickChains(key: number, at: Vec3, velocity: Vec3) {
    this.sim.kickChains(key, at[0], at[1], at[2], velocity[0], velocity[1], velocity[2])
  }

  /** Runs every basket's chains on by `dt` seconds. Whether any are moving. */
  stepChains(dt: number): boolean {
    return timed(() => this.sim.stepChains(dt))
  }

  /** Writes where the points of basket `key`'s chains are into `out`. False when they hang still or are not hung: nothing new to draw. */
  chainPoints(key: number, out: Float32Array): boolean {
    return this.sim.chainPoints(key, out)
  }

  /**
   * Makes ragdoll `key` (`crates/sim/src/ragdoll.rs`) from `segments`, thrown at `velocity` turning at
   * `spin`, without the limbs in `lost`. Whether it was made.
   */
  spawnRagdoll(key: number, segments: Float32Array, side: Vec3, velocity: Vec3, spin: Vec3, lost: number): boolean {
    return timed(() => this.sim.spawnRagdoll(key, segments, side[0], side[1], side[2], velocity[0], velocity[1], velocity[2], spin[0], spin[1], spin[2], lost))
  }

  /** Where ragdoll `key`'s soldier really is: its pelvis is pulled there. */
  setRagdollTarget(key: number, at: Vec3) {
    this.sim.setRagdollTarget(key, at[0], at[1], at[2])
  }

  stepRagdolls(dt: number) {
    timed(() => this.sim.stepRagdolls(dt))
  }

  /** Ragdoll `key`'s parts (position and rotation each), or null when there is no such ragdoll. */
  ragdollPose(key: number): Float32Array | null {
    const pose = this.sim.ragdollPose(key)
    return pose.length ? pose : null
  }

  removeRagdoll(key: number) {
    this.sim.removeRagdoll(key)
  }

  /** Lets ragdoll `key`'s pelvis go: a dead body flies free. */
  clearRagdollTarget(key: number) {
    this.sim.clearRagdollTarget(key)
  }

  /** Adds `velocity` (m/s) to every part of ragdoll `key`, or to `part` alone (`RAGDOLL_HEAD` and so on). */
  pushRagdoll(key: number, velocity: Vec3, part = -1) {
    this.sim.pushRagdoll(key, velocity[0], velocity[1], velocity[2], part < 0 ? 0xffffffff : part)
  }

  /** Takes the limbs in `limbs` (`LIMB_*`) off ragdoll `key`. */
  severRagdoll(key: number, limbs: number) {
    this.sim.severRagdoll(key, limbs)
  }

  /** Whether every part of ragdoll `key` lies still. */
  ragdollAsleep(key: number): boolean {
    return this.sim.ragdollAsleep(key)
  }

  /**
   * Starts simulating vehicle `id` of `kind` here in place of its stand-in, driven by `driveCar`: for
   * the physics' own tests and benches. The vehicle the player drives is `VehicleDriver`'s.
   */
  startCar(id: number, kind: number, position: Vec3, yaw = 0) {
    this.sim.startCar(id, kind, position[0], position[1], position[2], yaw)
  }

  /** Stops simulating vehicle `id`, one `startCar` started; only the physics bench uses it. */
  stopCar(id: number) {
    this.sim.stopCar(id)
  }

  /** Puts simulated vehicle `id` in a state of the caller's making, the rest as it is when new; for tests. */
  placeCar(id: number, state: { position: Vec3; rotation?: [number, number, number, number]; linvel?: Vec3; angvel?: Vec3; hp?: number; damage?: readonly number[]; turret?: boolean }) {
    const { position, rotation = [0, 0, 0, 1], linvel = [0, 0, 0], angvel = [0, 0, 0], hp = 255, damage = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0], turret = true } = state
    this.sim.setCarState(id, ...position, ...rotation, ...linvel, ...angvel, 0, 0, Number.NaN, hp, Uint8Array.from(damage), false, turret)
  }

  /**
   * One tick of vehicle `id`, as `startCar` started it, under `controls`: the server's `drive_car`
   * then `step_cars`. Returns whether it broke through a wall it rammed, as the server's will: the
   * hole is made here at once, and the vehicle goes on through it with part of its speed.
   */
  driveCar(id: number, controls: CarControls, dt: number): boolean {
    const aim = controls.aim ?? null
    const c = [controls.throttle, controls.steer, flag(controls.handbrake), controls.lift, flag(controls.powered), flag(aim !== null), aim?.[0] ?? 0, aim?.[1] ?? 0, flag(controls.boost), flag(controls.hop), flag(controls.bombsight)]
    return timed(() => this.sim.driveCar(id, Float32Array.from(c), dt))
  }

  /**
   * Writes into `out` where each wheel's centre is held by its spring on a vehicle of `kind` at
   * `position`, turned by `rotation`, on the world there: its height in the vehicle's frame, metres.
   * One for each wheel whose hub is at `(x, z)` in `hubs`, taken in pairs in the vehicle's frame.
   */
  wheelHeights(kind: number, position: readonly [number, number, number], rotation: readonly [number, number, number, number], hubs: Float32Array, out: Float32Array) {
    this.sim.wheelHeights(kind, position[0], position[1], position[2], rotation[0], rotation[1], rotation[2], rotation[3], hubs, out)
  }

  /** Simulated vehicle `id`'s state, or null when it is not simulated here. */
  carState(id: number): CarBodyState | null {
    const s = this.sim.carState(id)
    if (s.length < 18) return null
    return {
      position: [s[0]!, s[1]!, s[2]!],
      rotation: [s[3]!, s[4]!, s[5]!, s[6]!],
      linvel: [s[7]!, s[8]!, s[9]!],
      angvel: [s[10]!, s[11]!, s[12]!],
      steer: s[13]!,
      spin: s[14]!,
      tank: Number.isNaN(s[15]!) ? null : s[15]!,
      firing: s[16]!,
      steerFraction: s[17]!,
    }
  }

  /** Whether the standing body fits with its centre at `position`. */
  fits(position: Vec3): boolean {
    return this.sim.fits(position[0], position[1], position[2])
  }

  /**
   * One tick of the soldier, as `Physics::step_character` does it on the server and the prediction
   * steps it (`client_core::predict::Stepper`), at `speedScale` of walking speed and with or without
   * a gun in hand (`armed`): for the physics' own tests. The game steps the soldier through `Predictor`.
   */
  step(state: CharacterState, input: InputFrame, speedScale = 1, armed = false): CharacterState {
    return timed(() => {
      const s = fillSoldier(this.soldier, state)
      this.sim.stepSoldier(s, input.seq, input.strafe, input.forward, input.yaw, input.buttons, input.pitch, input.view, input.slot, input.collective, speedScale, armed)
      return stateOf(s)
    })
  }

  dispose() {
    this.sim.free()
  }
}
