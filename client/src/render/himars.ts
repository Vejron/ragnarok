import { Matrix4, type Node, Vector3 } from '@ragnarok/engine'
import type { Arms, Turret } from '@/entities/units'
import { HIMARS_CELLS, HIMARS_TUBE_LENGTH } from '@/sim/consts'
import { CarModel } from './car'

/** How long a tube smokes after its rocket has left, seconds. */
export const TUBE_SMOKES = 4

type XYZ = { x: number; y: number; z: number }

/**
 * The HIMARS: a six-wheeled truck with a pack of six rockets on its back. The pack's base (`turret`) turns on
 * its ring and the pack (`gun`) rises about its hinge at the back, both as the server lays them
 * (`Aim::Launcher`), with the two rams that lift it (`ram`, their cylinders on the base, and `rod`, their rods
 * on the pack) laid along the line between their ends. Each rocket that goes takes its lid (`cell_1` to
 * `cell_6`) with it, and all six are back once a new pack is loaded.
 */
export class HimarsModel extends CarModel {
  private readonly turret: Node
  private readonly gun: Node
  private readonly ram: Node
  private readonly rod: Node
  /** The lid over each tube's mouth, in the order they fire. */
  readonly lids: Node[]
  private readonly matrix = new Matrix4()
  /** The rockets it had left when it was last drawn, to tell a launch by; null before it has been. */
  private left: number | null = null
  private launched: number[] = []
  /** The tube that fired last, and how long it still smokes, seconds. */
  smoking: { cell: number; left: number } | null = null

  constructor(id: number) {
    super('himars', id)
    const node = (name: string) => this.root.getObjectByName(name)!
    this.turret = node('turret')
    this.gun = node('gun')
    this.ram = node('ram')
    this.rod = node('rod')
    this.lids = HIMARS_CELLS.map((_, cell) => node(`cell_${cell + 1}`))
    this.layRams()
  }

  /** Places the truck as any car, then lays its pack as the server has it, with a lid on each tube that still holds a rocket. */
  override update(
    position: readonly [number, number, number],
    rotation: readonly [number, number, number, number],
    steer: number,
    _seats?: readonly number[],
    turret?: Turret | null,
    arms?: Arms | null,
  ) {
    super.update(position, rotation, steer)
    this.turret.rotation.y = turret?.yaw ?? 0
    this.gun.rotation.x = turret?.pitch ?? 0
    this.layRams()
    if (!arms) return
    const fired = HIMARS_CELLS.length - arms.bombs
    this.lids.forEach((lid, cell) => (lid.visible = cell >= fired))
    for (let left = this.left ?? arms.bombs; left > arms.bombs; left--) {
      const cell = HIMARS_CELLS.length - left
      this.launched.push(cell)
      this.smoking = { cell, left: TUBE_SMOKES }
    }
    this.left = arms.bombs
  }

  /** Lays the rams along the line from their feet on the base to their eyes on the raised pack. */
  private layRams() {
    const pitch = this.gun.rotation.x
    const [sin, cos] = [Math.sin(pitch), Math.cos(pitch)]
    const { y, z } = this.rod.position
    const up = this.gun.position.y + y * cos - z * sin - this.ram.position.y
    const back = this.gun.position.z + y * sin + z * cos - this.ram.position.z
    this.ram.rotation.x = Math.atan2(up, -back)
    this.rod.rotation.x = Math.atan2(-up, back) - pitch
  }

  /** The tubes that have fired since this was last asked. */
  takeLaunches(): number[] {
    const launched = this.launched
    this.launched = []
    return launched
  }

  /** Where the pack turns, in world space as of the last `update`, and the unit way its tubes point. */
  barrel() {
    this.root.updateMatrixWorld(true)
    const origin = new Vector3().applyMatrix4(this.matrix.fromArray(this.turret.matrixWorld))
    return { origin, direction: this.along() }
  }

  /** The mouth and the open back end of tube `cell` in the world as of the last `update`, and the way it points. */
  tube(cell: number): { mouth: XYZ; back: XYZ; direction: XYZ } {
    this.root.updateMatrixWorld(true)
    const mouth = new Vector3(...HIMARS_CELLS[cell]!).applyMatrix4(this.matrix.fromArray(this.gun.matrixWorld))
    const direction = this.along()
    return { mouth, back: mouth.clone().addScaledVector(direction, -HIMARS_TUBE_LENGTH), direction }
  }

  private along() {
    return new Vector3(0, 0, -1).transformDirection(this.matrix.fromArray(this.gun.matrixWorld))
  }
}
