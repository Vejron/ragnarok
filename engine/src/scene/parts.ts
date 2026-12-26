/** The most levels of detail a mesh's parts have. */
export const MAX_PART_LEVELS = 4

/**
 * What of a mesh is drawn, when it is many things in one geometry (a tile's buildings): each part is culled
 * on its own, in every pass, and drawn at the level of detail its own distance picks. The geometry holds
 * every level of every part, and a part's runs say which of its indices are which. Where parts one after
 * another in this list are drawn at one level, and their indices follow on, they are one draw: put neighbours in
 * space next to each other, and the geometry's indices level by level in the same order.
 *
 * The mesh may be moved, but not turned or scaled.
 */
export class MeshParts {
  readonly count: number
  /** 1 for a part left out of every pass. Written at will: it is read every frame. */
  readonly hidden: Uint8Array

  constructor(
    /** Six numbers a part: the least and the greatest corner of the box round it, metres, in the mesh's own space. */
    readonly boxes: Float32Array,
    /**
     * Four numbers a level of a part, the nearest first: where its indices start among the geometry's and
     * how many they are, then the same for what casts its shadow.
     */
    readonly runs: Uint32Array,
    /** How far from the eye each level takes over at, metres, in order; the first is 0. A narrower view has them further off. */
    readonly from: readonly number[],
  ) {
    this.count = boxes.length / 6
    this.hidden = new Uint8Array(this.count)
    if (from.length > MAX_PART_LEVELS) throw new Error(`${from.length} levels of detail, of ${MAX_PART_LEVELS} at most`)
    if (runs.length !== this.count * from.length * 4) throw new Error(`${runs.length} numbers for ${this.count} parts at ${from.length} levels`)
  }

  /** The level a part `distance2` (metres, squared) from the eye is drawn at, seen `zoom` times as large as by the naked eye. */
  levelAt(distance2: number, zoom: number): number {
    let level = 0
    while (level + 1 < this.from.length && distance2 >= (this.from[level + 1]! * zoom) ** 2) level++
    return level
  }

  /** How far part `part` is from `(x, y, z)`, given in the mesh's own space, metres, squared: 0 inside its box. */
  distance2(part: number, x: number, y: number, z: number): number {
    const b = this.boxes, at = part * 6
    const dx = Math.max(b[at]! - x, 0, x - b[at + 3]!)
    const dy = Math.max(b[at + 1]! - y, 0, y - b[at + 4]!)
    const dz = Math.max(b[at + 2]! - z, 0, z - b[at + 5]!)
    return dx * dx + dy * dy + dz * dz
  }
}

/**
 * Stretches of a geometry's indices gathered one at a time and handed on joined: one that starts where the
 * last of its `lane` ended is added to it.
 */
export class Stretches {
  private readonly first: number[] = []
  private readonly length: number[] = []

  constructor(
    lanes: number,
    private readonly emit: (lane: number, first: number, count: number) => void,
  ) {
    for (let i = 0; i < lanes; i++) {
      this.first.push(0)
      this.length.push(0)
    }
  }

  add(lane: number, first: number, count: number) {
    if (count === 0) return
    const length = this.length[lane]!
    if (length > 0 && this.first[lane]! + length === first) {
      this.length[lane] = length + count
      return
    }
    if (length > 0) this.emit(lane, this.first[lane]!, length)
    this.first[lane] = first
    this.length[lane] = count
  }

  /** Hands on what is still held, and starts anew. */
  end() {
    for (let lane = 0; lane < this.length.length; lane++) {
      if (this.length[lane]! > 0) this.emit(lane, this.first[lane]!, this.length[lane]!)
      this.length[lane] = 0
    }
  }
}
