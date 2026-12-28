import { Geometry, Group, InstancedMesh, Material, boxGeometry, mat4 } from '@ragnarok/engine'
import { ClientSim } from '@/sim/wasm/sim'
import type { Airfield } from '@/world'
import { LAMP_HALO_RANGE, halo, type Particles } from './particles'
import { painted } from './lines'
import { litMaterial } from './lit'
import { winter } from './season'

/*
 * What is painted on the world's military airfields and stands about on them (`WorldData.airfields`,
 * GAME-MODES.md#the-front): the strips' bars, strokes and edge lines, the line aircraft taxi by, the marks on
 * the stands, the helicopter's pad, the windsock, and the lamps along the strips, which are lit as it
 * gets dark. The asphalt they lie on and the buildings are in the tiles.
 *
 * Every airfield has the same ones in its own frame (`shared::airfield::fittings`, through the WASM's
 * `airfieldFittings`), so each layer is one instanced mesh for all of them.
 */

/** What is no thicker than this lies flat on the asphalt, metres. */
const FLAT = 0.03
/** Airfields further than this from the eye are not drawn, metres. */
const AIRFIELD_REACH = 2500
/** How bright a lamp is, unlit by day and at full night, times its colour. */
const DIM = 0.35
const LIT = 3
/** How bright a lamp's glow counts as at full night, and how far across the lamp is taken to be, metres. */
const GLOW = 4
const GLOW_SIZE = 0.8

/** Something on an airfield: a box, its middle and half its size in the drawn model's axes (+X right of the strips, -Z along them), its colour, and whether it is a lamp. */
interface Fitting {
  at: [number, number, number]
  half: [number, number, number]
  colour: number
  lamp: boolean
}

/** All that is painted on an airfield and stands about on it. */
function fittings(): Fitting[] {
  const flat = ClientSim.airfieldFittings()
  return Array.from({ length: flat.length / 8 }, (_, i) => {
    const [u, y, v, hu, hy, hv, colour, lamp] = flat.slice(i * 8, i * 8 + 8) as unknown as [number, number, number, number, number, number, number, number]
    return { at: [v, y, -u], half: [hv, hy, hu], colour, lamp: lamp > 0 }
  })
}

function boxes(all: readonly Fitting[]): Geometry {
  return Geometry.merge(all.map(({ at, half, colour }) => painted(boxGeometry(half[0] * 2, half[1] * 2, half[2] * 2).translate(...at), colour)))
}

/** The world's airfields, drawn. */
export class Airfields {
  readonly root = new Group()
  private readonly meshes: InstancedMesh[] = []
  private readonly lampMaterial: Material | null = null
  private readonly lamps: Fitting[] = []
  private readonly matrix = mat4.create()

  constructor(private readonly fields: readonly Airfield[]) {
    if (fields.length === 0) return
    const all = fittings()
    this.lamps = all.filter(({ lamp }) => lamp)
    const rest = all.filter(({ lamp }) => !lamp)
    const add = (parts: Fitting[], material: Material, shadow: boolean) => {
      const mesh = new InstancedMesh(boxes(parts), material, fields.length)
      mesh.count = 0
      mesh.castShadow = shadow
      mesh.receiveShadow = true
      this.meshes.push(mesh)
      this.root.add(mesh)
    }
    // The paint lies a couple of centimetres over the asphalt, which from the air is less than its layers are pulled apart by.
    add(rest.filter(({ half }) => half[1] < FLAT), litMaterial({ vertexColors: true, snow: winter, depthBias: 40, depthBiasSlope: 2 }), false)
    add(rest.filter(({ half }) => half[1] >= FLAT), litMaterial({ vertexColors: true }), true)
    this.lampMaterial = new Material({ vertexColors: true, lit: false })
    add(this.lamps, this.lampMaterial, false)
  }

  /**
   * Places every airfield nearer the eye than `fog` metres (where the distance fog is whole) and lights
   * its lamps by `night` (0 by day, 1 at night): those near the eye glow into `glow`. `dt` is the seconds
   * since the last frame.
   */
  update(eye: { x: number; z: number }, fog: number, night: number, dt: number, glow: Pick<Particles, 'spawn'>) {
    if (!this.lampMaterial) return
    const reach = Math.min(AIRFIELD_REACH, fog) + 300
    let placed = 0
    for (const field of this.fields) {
      if (Math.hypot(field.x - eye.x, field.z - eye.z) > reach) continue
      const [sin, cos] = [Math.sin(field.yaw), Math.cos(field.yaw)]
      mat4.compose(this.matrix, field.x, field.base, field.z, 0, Math.sin(field.yaw / 2), 0, Math.cos(field.yaw / 2), 1, 1, 1)
      for (const mesh of this.meshes) mesh.setMatrixAt(placed, this.matrix)
      placed++
      if (night < 0.05) continue
      for (const { at: [x, y, z], colour } of this.lamps) {
        const [wx, wz] = [field.x + x * cos + z * sin, field.z - x * sin + z * cos]
        if (Math.hypot(wx - eye.x, wz - eye.z) < LAMP_HALO_RANGE) halo(glow, [wx, field.base + y + 0.15, wz], GLOW_SIZE, Math.max(dt, 1 / 240) * 2, colour, GLOW * night)
      }
    }
    for (const mesh of this.meshes) {
      mesh.count = placed
      mesh.needsUpdate()
    }
    const bright = DIM + (LIT - DIM) * night
    this.lampMaterial.color.set(bright, bright, bright)
    this.lampMaterial.needsUpdate()
  }
}
