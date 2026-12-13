import { Geometry, Group, Mesh, Quaternion, Vector3, type Node } from '@ragnarok/engine'
import type { VehicleModel } from './car'
import { litMaterial } from './lit'
import { ModelFile, parseModel, plainMaterial, unlitMaterial } from './models'
import { SHIP_MAST_HEIGHT } from '@/sim/consts'
import { boom, pointOfSail } from '@/sim/wind'

/**
 * The wind every ship's sail is drawn in this frame, which way it blows (a unit `[x, z]`): `Game` sets
 * it from the server's tick (`sim/wind`), as it sets the waves' clock.
 */
export const seaWind: { blowing: readonly [number, number] } = { blowing: [1, 0] }

/** Her mast against the 12 m one of the brig the sail was first drawn for. */
const M = SHIP_MAST_HEIGHT / 12
/** The sail under the yard, how wide and how deep, metres. */
const SAIL_WIDTH = 0.68 * SHIP_MAST_HEIGHT
const SAIL_DROP = 0.57 * SHIP_MAST_HEIGHT
const SAIL_COLUMNS = 8
const SAIL_ROWS = 6
/** How deep the sail's belly is, metres, hanging slack and full. */
const BELLY_SLACK = 0.25 * M
const BELLY_FULL = 1.6 * M
/** How quickly the sail fills or slackens, and is let out or braced round, per second. */
const SAIL_EASE = 1.5
/** The sail's canvas and the flag's black, as the model's furled sail and still flag have them. */
const CANVAS = 0xe9e0c9
const FLAG = 0x141414

/**
 * `ship.glb` (built by `tools/vehicles/build_ship.py`): her hull, mast, rigging, helm and gunports, the
 * `yard` with the sail `furled` on it, and the `flag` at the masthead with its cloth hanging still
 * (`flag_cloth`). Her lantern (`lamp`) is unlit.
 */
export const SHIP_MODEL = new ModelFile('ship', (data) => parseModel(data, (source) => (source.name === 'lamp' ? unlitMaterial(source) : plainMaterial(source)), { merge: true }))

/** A flat grid of `columns` × `rows` quads, to be bent each frame: a sail or a flag. */
function cloth(columns: number, rows: number): Geometry {
  const count = (columns + 1) * (rows + 1)
  const indices: number[] = []
  for (let j = 0; j < rows; j++) {
    for (let i = 0; i < columns; i++) {
      const a = j * (columns + 1) + i
      indices.push(a, a + columns + 1, a + 1, a + 1, a + columns + 1, a + columns + 2)
    }
  }
  return new Geometry({ positions: new Float32Array(count * 3), normals: new Float32Array(count * 3), indices: new Uint16Array(indices), bounds: { x: 0, y: 0, z: 0, radius: 8 } })
}

const ease = (from: number, to: number, rate: number) => from + (to - from) * Math.min(1, rate)

/**
 * A pirate brig: a dark hull with an ochre wale and a red bottom, tapering to its stem and rising at
 * bow and stern, a plank deck inside its bulwarks, one mast with a square sail on its yard, a
 * bowsprit, the helm at the stern and a black flag at the masthead. Her six guns are vehicles of their
 * own, drawn where they stand on her deck.
 *
 * The sail is furled while nobody has the helm. Set, it is braced round to the wind (`sim/wind`'s
 * boom) and bellies out as far as the wind fills it, or is taken aback into the wind; the flag streams
 * downwind. Neither is on the wire: both are drawn from the server's wind at the frame's tick.
 */
export class ShipModel implements VehicleModel {
  readonly root = new Group()
  private readonly canvas = litMaterial({ color: CANVAS, side: 'double' })
  private readonly black = litMaterial({ color: FLAG, side: 'double' })
  private readonly yard: Node
  private readonly sail = cloth(SAIL_COLUMNS, SAIL_ROWS)
  private readonly sailMesh: Mesh
  private readonly furled: Node
  private readonly flagPole: Node
  private readonly flag = cloth(6, 3)
  private readonly turn = new Quaternion()
  private readonly local = new Vector3()
  /** The boom's swing and the sail's fill (negative taken aback), as drawn. */
  private swing = 0
  private fill = 0
  private set = 0
  private lastAt = 0

  constructor(_id: number) {
    const model = SHIP_MODEL.clone()
    this.root.add(model)
    this.yard = model.getObjectByName('yard')!
    this.furled = model.getObjectByName('furled')!
    this.flagPole = model.getObjectByName('flag')!
    // The sail set under the yard, and the flag that flutters in place of the one hanging still.
    this.sailMesh = new Mesh(this.sail, this.canvas)
    this.sailMesh.position.set(0, 0, 0.25)
    this.sailMesh.castShadow = true
    this.yard.add(this.sailMesh)
    model.getObjectByName('flag_cloth')!.visible = false
    const flag = new Mesh(this.flag, this.black)
    flag.castShadow = false
    this.flagPole.add(flag)
    this.bend(0, 1)
  }

  update(
    position: readonly [number, number, number],
    rotation: readonly [number, number, number, number],
    _steer: number,
    seats: readonly number[],
  ) {
    this.root.position.set(...position)
    this.root.quaternion.set(...rotation)
    const now = performance.now()
    const dt = this.lastAt ? Math.min(0.1, (now - this.lastAt) / 1000) : 1
    this.lastAt = now

    // The wind in the hull's frame, and her heading.
    this.turn.set(...rotation).invert()
    const [wx, wz] = seaWind.blowing
    this.local.set(wx, 0, wz).applyQuaternion(this.turn)
    const nose = new Vector3(0, 0, -1).applyQuaternion(this.root.quaternion)
    const flat = Math.hypot(nose.x, nose.z) || 1
    const heading: [number, number] = [nose.x / flat, nose.z / flat]
    // Set while someone has the helm, braced round and filling as the wind allows; furled otherwise.
    const manned = (seats[0] ?? 0) !== 0
    this.set = ease(this.set, manned ? 1 : 0, dt * SAIL_EASE)
    this.swing = ease(this.swing, manned ? boom(heading, seaWind.blowing) : 0, dt * SAIL_EASE)
    // The sail bellies forward, along its yard's -Z, with the wind behind it; blowing onto its front
    // it is taken aback, pressed back against the mast.
    const behind = this.local.x * -Math.sin(this.swing) + this.local.z * -Math.cos(this.swing) >= 0 ? 1 : -1
    this.fill = ease(this.fill, manned ? behind * pointOfSail(heading, seaWind.blowing) : 0, dt * SAIL_EASE)
    this.yard.rotation.y = this.swing
    this.sailMesh.visible = this.set > 0.05
    this.furled.visible = this.set < 0.95
    this.bend(this.fill, this.set)

    // The flag streams downwind, fluttering.
    this.flagPole.rotation.y = Math.atan2(-this.local.z, this.local.x)
    this.wave(now / 1000)
  }

  /** Shapes the sail: let down `set` of the way from the yard, and bellied out by `fill` (forward, or aft taken aback). */
  private bend(fill: number, set: number) {
    const positions = this.sail.positions
    const depth = (BELLY_SLACK + (BELLY_FULL - BELLY_SLACK) * Math.abs(fill)) * Math.sign(fill || 1)
    const drop = SAIL_DROP * Math.max(0.05, set)
    let at = 0
    for (let j = 0; j <= SAIL_ROWS; j++) {
      const v = j / SAIL_ROWS
      for (let i = 0; i <= SAIL_COLUMNS; i++) {
        const u = i / SAIL_COLUMNS
        const belly = Math.sin(Math.PI * u) * (0.3 + 0.7 * Math.sin(Math.PI * (0.15 + 0.8 * v)))
        // The foot is narrower than the head, sheeted in to the rail.
        const width = SAIL_WIDTH * (1 - 0.12 * v)
        positions[at++] = (u - 0.5) * width
        positions[at++] = -v * drop
        positions[at++] = -depth * belly * set
      }
    }
    this.sail.computeNormals()
    this.sail.needsUpdate()
  }

  /** The flag's flutter at `time` seconds. */
  private wave(time: number) {
    const positions = this.flag.positions
    let at = 0
    for (let j = 0; j <= 3; j++) {
      for (let i = 0; i <= 6; i++) {
        const u = i / 6
        positions[at++] = u * 1.3
        positions[at++] = -(j / 3) * 0.85
        positions[at++] = Math.sin(time * 7 - u * 5) * 0.12 * u
      }
    }
    this.flag.computeNormals()
    this.flag.needsUpdate()
  }

  dispose() {
    for (const material of [this.canvas, this.black]) material.dispose()
    this.sail.dispose()
    this.flag.dispose()
    this.root.removeFromParent()
  }
}
