import { Group, InstancedMesh, mat4 } from '@ragnarok/engine'
import type { Front } from '@/front'
import { Flags } from '@/sim/wasm/sim'
import { FLAG, HUNG, STRIPS } from '@/sim/layout/flag.generated'
import type { BattleModel } from './battle'
import { litMaterial } from './lit'

/*
 * The flagpoles of a battle's places (GAME-MODES.md#the-battle), each flying the flag of the side that holds the
 * place: it comes down as the place is taken and the other side's goes up. Whose flies, how high and how the
 * cloth hangs is `client_core::flag`, in the WASM. Nothing collides with a pole, which stands on the ground of
 * the tiles that are loaded, as the bus stops' signs do. The poles are one instanced mesh, and so is each strip
 * of each side's flag.
 */

/** Poles further than this from the eye are not drawn, metres; and from here on a flag is one flat piece. */
const REACH = 1500
const FLAT_FROM = 250

/** The most places a battle has: eight checkpoints a side, and two bases. */
const PLACES = 18

export class BattleFlags {
  readonly root = new Group()
  private readonly flags = new Flags()
  private readonly poles: InstancedMesh
  /** Each side's flag flat, then its strips. */
  private readonly cloth = new Map<number, InstancedMesh[]>()
  /** Where each pole's foot is, metres, its height filled in as it is drawn. */
  private feet = new Float64Array(0)
  private readonly matrix = mat4.create()

  constructor(model: BattleModel) {
    this.poles = new InstancedMesh(model.pole, litMaterial({ vertexColors: true }), PLACES)
    for (const [team, { flag, strips }] of model.sides) this.cloth.set(team, [flag, ...strips].map((geometry) => new InstancedMesh(geometry, model.cloth, PLACES)))
    for (const mesh of this.meshes()) {
      mesh.count = 0
      mesh.castShadow = true
      this.root.add(mesh)
    }
  }

  private *meshes() {
    yield this.poles
    for (const meshes of this.cloth.values()) yield* meshes
  }

  /** What the server says of the battle. */
  told({ places }: Front) {
    this.flags.told(new Float32Array(places.flatMap(({ owner, taker, progress }) => [owner, taker, progress])))
    if (this.feet.length !== places.length * 3) this.feet = new Float64Array(places.length * 3)
    places.forEach(({ poleX, poleZ }, n) => {
      this.feet[n * 3] = poleX
      this.feet[n * 3 + 2] = poleZ
    })
  }

  /**
   * Draws the flags `dt` seconds on at server tick `tick`: those nearer the eye than `fog` metres whose ground is
   * loaded, `ground` being its height, or null where the tile is not there yet.
   */
  update(eye: { x: number; z: number }, fog: number, tick: number, dt: number, ground: (x: number, z: number) => number | null) {
    for (const mesh of this.meshes()) mesh.count = 0
    const feet = this.feet
    const away: number[] = []
    for (let n = 0; n * 3 < feet.length; n++) {
      const x = feet[n * 3]!, z = feet[n * 3 + 2]!
      const distance = Math.hypot(x - eye.x, z - eye.z)
      const y = distance > Math.min(REACH, fog) ? null : ground(x, z)
      away.push(y === null ? Infinity : distance)
      feet[n * 3 + 1] = y ?? 0
      if (y !== null) this.place(this.poles, x, y, z, 0, 1)
    }
    const hung = this.flags.frame(feet, Number.isFinite(tick) ? tick : 0, dt)
    away.forEach((distance, n) => {
      const cloth = this.cloth.get(hung[n * FLAG]!)
      if (!cloth || distance === Infinity) return
      const near = distance < FLAT_FROM
      for (let part = near ? 1 : 0; part <= (near ? STRIPS : 0); part++) {
        const at = n * FLAG + 1 + part * HUNG
        this.place(cloth[part]!, hung[at]!, hung[at + 1]!, hung[at + 2]!, hung[at + 3]!, hung[at + 4]!)
      }
    })
    for (const mesh of this.meshes()) mesh.needsUpdate()
  }

  /** One more of `mesh` at a place, turned about +Y by the quaternion's `qy` and `qw`. */
  private place(mesh: InstancedMesh, x: number, y: number, z: number, qy: number, qw: number) {
    if (mesh.count >= mesh.capacity) return
    mat4.compose(this.matrix, x, y, z, 0, qy, 0, qw, 1, 1, 1)
    mesh.setMatrixAt(mesh.count++, this.matrix)
  }

  /** Lets go of what the WASM holds for it, and leaves the scene. */
  dispose() {
    this.root.removeFromParent()
    this.flags.free()
  }
}
