import { Geometry, Group, Mesh, PerspectiveCamera, ShaderMaterial, type Node, type Texture } from '@ragnarok/engine'
import { PERSON } from './looks'

/*
 * The lens of the scope on the gun in the local player's hands (PEOPLE.md#scopes). Aiming a gun with a
 * scope, the view moves in behind its eyepiece and the lens shows the world along the look, larger, with
 * a crosshair over it, while the world round the gun stays near life-size. The picture is the engine's
 * second view (`Renderer.scopeView`), taken from the eye the server fires a scoped shot from, so the
 * crosshair's middle is where the round leaves for. The Quest draws the same lenses from the gun in the
 * hand (`quest/scope.rs`); both read where they are from `looks::sights`.
 */

/** A gun's scope (`looks::sights::Sight`): its lens from the gun's muzzle, metres, and what it shows. */
export interface Sight {
  item: number
  back: number
  up: number
  left: number
  radius: number
  zoom: number
  dot: boolean
  /** How far under the crosshair's middle each range mark is, radians. */
  marks: number[]
}

const SIGHTS = new Map<number, Sight>((PERSON.sights as Sight[]).map((sight) => [sight.item, sight]))

/** The scope of item `item`, if it has one. */
export const sightOf = (item: number): Sight | undefined => SIGHTS.get(item)

/**
 * Half the angle the lens spans from the eye behind it, radians: about a third of the way up the view,
 * the share of a headset's view a scope held to the cheek takes.
 */
export const LENS_ANGLE = 0.14
/** How far behind the back of the sight's tube the lens is drawn, metres, so it is not in its wall (the Quest's `PROUD`). */
const PROUD = 0.002
/** The lens is a disc of this many sides. */
const SIDES = 32
/** A crosshair's line is this wide, in lens radii, where a pixel is not wider. */
const HAIR = 0.004
/** A red dot's radius, in lens radii. */
const DOT = 0.03

/** How far behind `sight`'s lens the eye of the one aiming is, metres: where the lens spans `LENS_ANGLE`. */
export const eyeRelief = (sight: Sight) => sight.radius / Math.tan(LENS_ANGLE)

/**
 * The field of view of `sight`'s picture, degrees: the angle its lens spans from the eye, over its
 * magnification, so a thing in the lens is that many times the size it is beside it.
 */
export const pictureFov = (sight: Sight) => ((2 * LENS_ANGLE) / sight.zoom) * (180 / Math.PI)

const LENS_WGSL = /* wgsl */ `
// The glass with nobody looking through it.
const GLASS = vec3f(0.004, 0.006, 0.01);
const INK = vec3f(0.0, 0.0, 0.0);

// How much of a line \`wide\` across, \`off\` from its middle, a pixel \`pixel\` wide holds.
fn stroke(off: f32, wide: f32, pixel: f32) -> f32 {
  let half = max(wide, pixel) * 0.5;
  return (1.0 - smoothstep(half - pixel * 0.5, half + pixel * 0.5, abs(off))) * min(1.0, wide / pixel + 0.35);
}

fn surface(s: Surface) -> vec4f {
  // From the lens's middle, in its radii: x to the right of the one looking through, y down.
  let p = s.uv * 2.0 - 1.0;
  let r = length(p);
  let pixel = max(fwidth(p.x), fwidth(p.y));
  var colour = textureSampleLevel(picture, materialSampler, s.uv, 0.0).rgb;
  var ink = 0.0;
  if (params.style.x > 0.5) {
    // A red dot: lit, so it shows over anything.
    let dot = 1.0 - smoothstep(${DOT} - pixel, ${DOT} + pixel, r);
    colour = mix(colour, vec3f(6.0, 0.18, 0.06), dot);
  } else {
    // Fine lines that cross in the middle, and posts in from the rim on three sides.
    let hair = ${HAIR};
    ink = max(stroke(p.x, hair, pixel), stroke(p.y, hair, pixel));
    let outer = step(0.5, r);
    ink = max(ink, stroke(p.y, hair * 4.0, pixel) * outer);
    ink = max(ink, stroke(p.x, hair * 4.0, pixel) * outer * step(0.0, p.y));
    // A mark across the line under the middle for each range: where the round is by then.
    for (var i = 0; i < 4; i++) {
      let y = params.marks[i];
      let wide = 0.1 - 0.02 * f32(i);
      if (y > 0.0 && y < 0.4) {
        ink = max(ink, stroke(p.y - y, hair, pixel) * step(abs(p.x), wide));
      }
    }
  }
  colour = mix(colour, INK, ink * 0.95);
  // The tube shades the picture's edge.
  colour *= 1.0 - 0.92 * smoothstep(0.78, 1.0, r);
  return vec4f(mix(GLASS, colour, params.through), 1.0);
}
`

/** A disc of radius 1 facing +y, its top +z: as the muzzle's bone lies, the lens faces back along the barrel. */
function lensGeometry(): Geometry {
  const positions = new Float32Array((SIDES + 1) * 3)
  const normals = new Float32Array((SIDES + 1) * 3)
  const uvs = new Float32Array((SIDES + 1) * 2).fill(0.5)
  const indices = new Uint16Array(SIDES * 3)
  normals[1] = 1
  for (let i = 0; i < SIDES; i++) {
    const angle = (i / SIDES) * Math.PI * 2
    const [across, upward] = [Math.cos(angle), Math.sin(angle)]
    // The bone's +x is the gun's left: the right of the one behind it is -x.
    positions.set([-across, 0, upward], (i + 1) * 3)
    normals[(i + 1) * 3 + 1] = 1
    uvs.set([0.5 + 0.5 * across, 0.5 - 0.5 * upward], (i + 1) * 2)
    indices.set([0, i + 1, ((i + 1) % SIDES) + 1], i * 3)
  }
  return new Geometry({ positions, normals, uvs, indices })
}

/** The local player's scope: the lens on their gun, and the camera its picture is taken with. */
export class ScopeLens {
  /** The view the picture is taken from: hand it to `Renderer.scopeView` while `through` is over 0. */
  readonly camera = new PerspectiveCamera(10, 1, 0.25, 2000)
  private readonly holder = new Group()
  private readonly material: ShaderMaterial
  private mounted: { bone: Node; sight: Sight } | null = null
  private shown = 0

  constructor(picture: Texture) {
    this.material = new ShaderMaterial({
      wgsl: LENS_WGSL,
      uniforms: { through: 0, style: [0, 0], marks: [0, 0, 0, 0] },
      textures: { picture },
      side: 'double',
      fog: false,
    })
    const mesh = new Mesh(lensGeometry(), this.material)
    // The picture must not hold its own lens.
    mesh.inScope = false
    this.holder.name = 'scope lens'
    this.holder.add(mesh)
  }

  /**
   * Hangs the lens on `bone`, the muzzle's bone of the gun in hand (which lies as the gun does: x its
   * left, y back along the barrel, z up), where `sight` says its scope ends; or takes it off, with
   * either null.
   */
  mount(bone: Node | null, sight: Sight | undefined) {
    if (this.mounted?.bone === (bone ?? undefined) && this.mounted?.sight === sight) return
    this.holder.removeFromParent()
    this.mounted = null
    if (!bone || !sight) return
    this.mounted = { bone, sight }
    this.holder.position.set(sight.left, sight.back + PROUD, sight.up)
    this.holder.scale.setScalar(sight.radius)
    bone.add(this.holder)
    const half = Math.tan(LENS_ANGLE / sight.zoom)
    const marks = [0, 1, 2, 3].map((i) => (i < sight.marks.length ? Math.tan(sight.marks[i]!) / half : 0)) as [number, number, number, number]
    this.material.uniforms.style = [sight.dot ? 1 : 0, 0]
    this.material.uniforms.marks = marks
    this.camera.fov = pictureFov(sight)
    this.material.needsUpdate()
  }

  /** The sight the lens is on, if it is on one. */
  get sight(): Sight | undefined {
    return this.mounted?.sight
  }

  /** Where the middle of the lens is in the world, for bones already posed this frame; null with no lens on. */
  centre(out: { x: number; y: number; z: number }): boolean {
    if (!this.mounted) return false
    // The gun is held a little canted: the lens is turned in its tube so its crosshair stands upright.
    const bone = this.mounted.bone
    bone.updateWorldMatrix(true, false)
    this.holder.rotation.set(0, Math.atan2(bone.matrixWorld[1]!, bone.matrixWorld[9]!), 0)
    this.holder.updateWorldMatrix(true, false)
    const m = this.holder.matrixWorld
    out.x = m[12]!
    out.y = m[13]!
    out.z = m[14]!
    return Number.isFinite(out.x + out.y + out.z)
  }

  /**
   * How far the one aiming is in behind the lens, 0 to 1: the picture shows through the glass by as
   * much. Returns whether a picture is wanted at all.
   */
  through(share: number): boolean {
    const through = this.mounted ? share : 0
    if (through !== this.shown) {
      this.shown = through
      this.material.uniforms.through = through
      this.material.needsUpdate()
    }
    return through > 0
  }

  /** Takes the picture from `eye` along the look, the line a scoped shot leaves on; `swing` turns it with a shake. */
  look(eye: readonly number[], yaw: number, pitch: number, swing: readonly number[] = [0, 0, 0]) {
    this.camera.position.set(eye[0]!, eye[1]!, eye[2]!)
    this.camera.lookAt(
      eye[0]! - Math.sin(yaw) * Math.cos(pitch) + swing[0]!,
      eye[1]! + Math.sin(pitch) + swing[1]!,
      eye[2]! - Math.cos(yaw) * Math.cos(pitch) + swing[2]!,
    )
  }
}
