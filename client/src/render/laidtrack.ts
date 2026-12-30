import { Geometry, Matrix4, Mesh, Vector3, type Material, type Node } from '@ragnarok/engine'
import { smoothstep } from '@/math'
import type { Tracks } from './looks'
import { linksPerMetre, trackMaterial, TRACK_BANDS } from './tracks'

/** How long a track takes to run off a vehicle that stands still, seconds; at this many metres a second it takes half as long. */
const RUN_OFF = 1
const HURRY = 4
/** How far apart its cross-sections are, metres, to follow the ground. */
const STEP = 0.25
/** How far over the ground it lies, metres, clear of what is drawn on it. */
const LIFT = 0.02
/** How far to the side its tail ends up at most, metres. */
const STRAY = 0.7
/** How far a track's lowest points may be from level and still be its run on the ground, metres. */
const LEVEL = 0.01

/** A track part's loop as it is modelled: its tread's and its inside's line round it, by how far round they are in links. */
interface Loop {
  links: number
  /** Each point: how far round, then the tread's y and z and the inside's, metres. */
  points: [u: number, ty: number, tz: number, iy: number, iz: number][]
  /** Its two edges across the vehicle, how high its tread is on the ground, and how thick it is, metres. */
  across: readonly [number, number]
  low: number
  thick: number
  /** The front and the back end of its run on the ground: z, and how far round. */
  front: { z: number; u: number }
  back: { z: number; u: number }
  /** 1 when it is counted round from the front to the back along the ground, -1 when the other way. */
  way: number
}

const loops = new WeakMap<Geometry, Loop>()

/** Reads the loop of a track part off its corners (`track` in tools/vehicles/common.py): its tread's have a v of 1 along one edge. */
export function loopOf(geometry: Geometry): Loop {
  let loop = loops.get(geometry)
  if (loop) return loop
  const p = geometry.positions, uv = geometry.uvs!
  const tread = new Map<number, readonly [number, number]>()
  const across: [number, number] = [Infinity, -Infinity]
  for (let i = 0; i < p.length / 3; i++) {
    across[0] = Math.min(across[0], p[i * 3]!)
    across[1] = Math.max(across[1], p[i * 3]!)
    if (uv[i * 2 + 1]! > 0.99) tread.set(uv[i * 2]!, [p[i * 3 + 1]!, p[i * 3 + 2]!])
  }
  // The inside at each place round it is the corner there furthest from the tread.
  const inside = new Map<number, readonly [number, number]>()
  for (let i = 0; i < p.length / 3; i++) {
    const u = uv[i * 2]!, out = tread.get(u)
    if (!out) continue
    const at = [p[i * 3 + 1]!, p[i * 3 + 2]!] as const
    const known = inside.get(u) ?? out
    if (Math.hypot(at[0] - out[0], at[1] - out[1]) > Math.hypot(known[0] - out[0], known[1] - out[1])) inside.set(u, at)
  }
  const points = [...tread].sort((a, b) => a[0] - b[0]).map(([u, [ty, tz]]): Loop['points'][number] => [u, ty, tz, ...(inside.get(u) ?? [ty, tz] as const)])
  const lowest = Math.min(...points.map(([, y]) => y))
  const ground = points.filter(([, y]) => y < lowest + LEVEL)
  const front = ground.reduce((a, b) => (b[2] < a[2] ? b : a)), back = ground.reduce((a, b) => (b[2] > a[2] ? b : a))
  const step = points.findIndex(([, y], i) => i > 0 && y < lowest + LEVEL && points[i - 1]![1] < lowest + LEVEL)
  const thick = Math.hypot(front[3] - front[1], front[4] - front[2])
  loop = { links: points[points.length - 1]![0], points, across, low: lowest, thick, front: { z: front[2], u: front[0] }, back: { z: back[2], u: back[0] }, way: Math.sign(points[step]![2] - points[step - 1]![2]) }
  loops.set(geometry, loop)
  return loop
}

/** The point of `loop` that is `u` links round it, as in `Loop.points`, into `out`. */
function round(loop: Loop, u: number, out: number[]) {
  const at = u - Math.floor(u / loop.links) * loop.links
  let i = loop.points.findIndex((point) => point[0] >= at)
  if (i < 1) i = 1
  const a = loop.points[i - 1]!, b = loop.points[i]!
  const share = (at - a[0]) / (b[0] - a[0])
  for (let k = 0; k < 5; k++) out[k] = a[k]! + (b[k]! - a[k]!) * share
}

/** Where a track lies across the texture on each face of a cross-section: which edge (0 or 1) and whether on the inside, for its two corners, and their v. */
const FACES = [
  { corners: [[1, false], [0, false]], v: TRACK_BANDS.tread },
  { corners: [[0, true], [1, true]], v: TRACK_BANDS.inside },
  { corners: [[0, false], [0, true]], v: TRACK_BANDS.ends },
  { corners: [[1, true], [1, false]], v: TRACK_BANDS.ends },
] as const
const CORNERS = FACES.length * 2

/**
 * A track that has been shot off, lying where its vehicle was. It parts at the end of its run on the ground that the
 * vehicle goes towards; that run stays under the wheels, and the rest runs off over the other end and lies out
 * straight behind them, the tread down, following the ground. It stays until it is let go (`dispose`).
 */
export class LaidTrack {
  private readonly mesh: Mesh
  private readonly loop: Loop
  private readonly perMetre: number
  private readonly frame = new Matrix4()
  private readonly sections: number
  /** Its whole length, and that of its run on the ground, metres. */
  private readonly length: number
  private readonly run: number
  private readonly stray: number
  private readonly lasts: number
  private age = 0
  private readonly point = [0, 0, 0, 0, 0]
  private readonly at = new Vector3()

  /**
   * The track modelled as `part`, on the vehicle where `on` now is (`Mesh.matrixWorld`), going forward at `speed` m/s
   * (backwards, below 0), with links drawn as `look` has them, put into `root`. It runs off behind the vehicle with an
   * `out` of 1 and out ahead of it with -1. `groundAt` is how high the ground is.
   */
  constructor(root: Node, part: Geometry, on: Mesh, look: Tracks, speed: number, private readonly out: 1 | -1, private readonly groundAt: (x: number, z: number) => number) {
    this.loop = loopOf(part)
    this.perMetre = linksPerMetre(part)
    this.frame.fromArray(on.matrixWorld)
    this.length = this.loop.links / this.perMetre
    this.run = this.loop.back.z - this.loop.front.z
    this.stray = (Math.random() * 2 - 1) * STRAY
    this.lasts = RUN_OFF / (1 + Math.abs(speed) / HURRY)
    this.sections = Math.ceil(this.length / STEP) + 1
    this.mesh = new Mesh(this.shape(), trackMaterial(look))
    this.mesh.name = 'laid track'
    const middle = this.at.set((this.loop.across[0] + this.loop.across[1]) / 2, 0, this.loop.front.z + this.run / 2).applyMatrix4(this.frame)
    this.mesh.position.set(middle.x, middle.y, middle.z)
    this.lay(0)
    root.add(this.mesh)
  }

  private shape(): Geometry {
    const { sections } = this
    const uvs = new Float32Array(sections * CORNERS * 2)
    const indices: number[] = []
    for (let s = 0; s < sections; s++) {
      FACES.forEach(({ v }, face) => {
        for (let c = 0; c < 2; c++) {
          uvs[(s * CORNERS + face * 2 + c) * 2] = (s / (sections - 1)) * this.loop.links
          uvs[(s * CORNERS + face * 2 + c) * 2 + 1] = v[c]!
        }
        if (s === 0) return
        const [a, b] = [(s - 1) * CORNERS + face * 2, s * CORNERS + face * 2]
        // Laid out ahead of the vehicle rather than behind it, its faces are the other way round.
        if (this.out > 0) indices.push(a, b, a + 1, a + 1, b, b + 1)
        else indices.push(a, a + 1, b, a + 1, b + 1, b)
      })
    }
    // Its bounds take in all of it wherever it lies.
    return new Geometry({ positions: new Float32Array(sections * CORNERS * 3), uvs, indices: Uint32Array.from(indices), bounds: { x: 0, y: 0, z: 0, radius: this.length } })
  }

  /** Lets it run off for `dt` seconds more, until it lies still. */
  update(dt: number) {
    if (this.age >= this.lasts) return
    this.age += dt
    this.lay(smoothstep(0, 1, Math.min(this.age / this.lasts, 1)))
  }

  /** Lays it with the share `done` of what was up on the wheels run off. */
  private lay(done: number) {
    const { loop, point, at, run, out } = this
    const { geometry, position } = this.mesh
    const from = out > 0 ? loop.front : loop.back
    // What has run off lies on the ground, and the rest goes round the loop as it did, moved out by as much.
    const off = (this.length - run) * done
    for (let s = 0; s < this.sections; s++) {
      const along = (s / (this.sections - 1)) * this.length
      const tail = Math.max(along - run, 0) / (this.length - run)
      const aside = this.stray * tail * tail * done
      const down = along <= run + off
      if (!down) round(loop, from.u + out * loop.way * (along - off) * this.perMetre, point)
      for (let k = 0; k < CORNERS; k++) {
        const [edge, inner] = FACES[k >> 1]!.corners[k & 1]!
        const x = loop.across[edge]! + aside
        if (down) at.set(x, loop.low, from.z + out * along)
        else at.set(x, point[inner ? 3 : 1]!, point[inner ? 4 : 2]! + out * off)
        at.applyMatrix4(this.frame)
        // What is still up on the wheels sinks to the ground as it goes: nothing holds it any more.
        const ground = this.groundAt(at.x, at.z) + LIFT + (inner ? loop.thick : 0)
        at.y += (ground - at.y) * (down ? 1 : done)
        const i = (s * CORNERS + k) * 3
        geometry.positions[i] = at.x - position.x
        geometry.positions[i + 1] = at.y - position.y
        geometry.positions[i + 2] = at.z - position.z
      }
    }
    geometry.computeNormals()
  }

  dispose() {
    this.mesh.removeFromParent()
    this.mesh.geometry.dispose()
    this.mesh.material.dispose()
  }
}
