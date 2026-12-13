import { Group, Matrix4, Quaternion, Vector3, type Node } from '@ragnarok/engine'
import { MATTE, litMaterial } from './lit'
import { ModelFile, parseModel } from './models'
import type { VehicleModel } from './car'

/**
 * A gun's model file (built by `tools/vehicles/build_guns.py`), its `paint` matt and the rest plain, as
 * every `TowedGun` reads it, with the nodes it moves kept apart.
 */
export const gunModel = (file: string) =>
  new ModelFile(file, (data) => parseModel(data, (source) => litMaterial({ color: source.color, name: source.name, ...(source.name === 'paint' ? MATTE : {}) }), { merge: true, keep: ['turret', 'gun', 'recoil'] }))

/**
 * What a gun on a wheeled carriage is made of, whichever gun: its model's `turret` that traverses, the
 * `gun` that elevates on it and the `recoil` that runs back when it fires (`build_guns.py` names them), the
 * gunner's place, and the wheels.
 */
export abstract class TowedGun implements Pick<VehicleModel, 'root'> {
  readonly root = new Group()
  /** Turns with the traverse: the hull-relative yaw. */
  protected readonly mount: Node
  /** Lifts with the elevation, about the trunnions. */
  protected readonly elevation: Node
  /** Runs back along the barrel's line when it fires. */
  protected readonly recoiling: Node
  /** Where the gunner's head is. */
  protected readonly seat = new Group()
  protected readonly spinners: Node[] = []
  /** This gun's copy of its model. */
  protected readonly model: Node
  protected roll = 0
  protected placed = false
  /** 0 set up to fire, 1 folded for travel. */
  protected stow = 0
  /** `performance.now()` of the last `update`, for the fold's pace. */
  protected updatedAt = 0
  /** `performance.now()` of the last shot, for the barrel's recoil. */
  protected firedAt = -Infinity
  protected readonly last = new Vector3()
  protected readonly forward = new Vector3()
  private readonly pivot = new Vector3()
  private readonly aim = new Vector3()
  private readonly matrix = new Matrix4()

  constructor(file: ModelFile) {
    this.model = file.clone()
    this.root.add(this.model)
    this.mount = this.named('turret')
    this.elevation = this.named('gun')
    this.recoiling = this.named('recoil')
  }

  /** The node of its model named `name`, which `build_guns.py` gives it. */
  protected named(name: string): Node {
    const node = this.model.getObjectByName(name)
    if (!node) throw new Error(`the gun's model has no ${name}`)
    return node
  }

  /** The gunner's head point in the world and the mount's turn, as of the last `update`. */
  seatFrame(head: Vector3, rotation: Quaternion) {
    this.root.updateMatrixWorld(true)
    this.seat.getWorldPosition(head)
    const q = this.mount.getWorldQuaternion(new Quaternion())
    rotation.set(q.x, q.y, q.z, q.w)
  }

  /** A round was just fired: the barrel kicks back. */
  recoil() {
    this.firedAt = performance.now()
  }

  /** The barrel's root in world space as of the last `update`, and its unit aim direction. */
  barrel() {
    this.root.updateMatrixWorld(true)
    this.elevation.getWorldPosition(this.pivot)
    this.aim.set(0, 0, -1).transformDirection(this.matrix.fromArray(this.elevation.matrixWorld))
    return { origin: this.pivot.clone(), direction: this.aim.clone() }
  }

  /** Takes the gun out of the scene; its model's parts are shared and stay. */
  dispose() {
    this.root.removeFromParent()
  }
}
