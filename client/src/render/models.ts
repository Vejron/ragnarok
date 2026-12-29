import { Geometry, Material, Mesh, loadTextures, parseGlb, type Gltf, type Node, type Texture } from '@ragnarok/engine'
import { FIGURE, GLASSY, litMaterial } from './lit'
import { assetUrl } from '@/assets'

/** What a model's surface is baked into (`Material.surface` and its normals), by `tools/vehicles/surface.py`. */
export interface Surface {
  normal: Texture
  surface: Texture
}

/** A lit material's settings drawn with `baked`, if there is any. */
export const surfaced = (baked: Surface | null | undefined) => (baked ? { normalMap: baked.normal, tangentNormals: true, surface: baked.surface } : {})

/** The same for one drawn as `source` is. */
export const surfacedAs = ({ normalMap: normal, surface }: Material) => surfaced(normal && surface ? { normal, surface } : null)

interface ModelOptions {
  merge?: boolean
  keep?: readonly string[]
  /** Its baked surface: every lit part with uvs is drawn with it, but the tracks, whose uvs count links. */
  surface?: Surface
}

/** A track part's name: drawn as moving links of its own (`tracks.ts`). */
export const TRACK = /^(rear_)?track_[LR]$/

/**
 * Parses a `.glb` into a node tree whose materials are the game's flat lit ones with a figure's rim
 * light (`FIGURE`, glass mirroring the sky, `GLASSY`), keeping each one's name and base colour (so `paint`, `lamp` and the rest can be found and replaced). Every mesh casts a
 * shadow. `convert` can swap a material for something else (a headlight is unlit). `merge` joins plain
 * parts into fewer draws, except those whose material is `paint` or named in `keep`, so they can still be
 * recoloured, and the nodes named in `keep`, so they can still be found and moved: a node of one material
 * at its parent's origin is otherwise joined into its parent.
 */
export function parseModel(
  data: ArrayBuffer,
  convert?: (source: Material) => Material | null,
  options: ModelOptions = {},
): Node {
  return modelOf(parseGlb(data), convert, options)
}

/**
 * As `parseModel`, for a model painted by a picture (the gunship's): each material keeps the picture it
 * is painted by as its `map`, decoded first. Where the browser cannot decode pictures (a spec), it is
 * drawn without them.
 */
export async function parsePaintedModel(
  data: ArrayBuffer,
  convert?: (source: Material) => Material | null,
  options: ModelOptions = {},
): Promise<Node> {
  const gltf = parseGlb(data)
  if (typeof createImageBitmap === 'function') await loadTextures(gltf)
  return modelOf(gltf, convert, options)
}

function modelOf(gltf: Gltf, convert: ((source: Material) => Material | null) | undefined, options: ModelOptions): Node {
  const { scene } = gltf
  scene.traverse((node) => {
    if (!(node instanceof Mesh)) return
    const source = node.material
    node.material = convert?.(source) ?? litMaterial({ color: source.color, name: source.name, map: source.map, ...FIGURE, ...(source.name === 'glass' ? GLASSY : {}) })
    node.castShadow = true
    if (options.surface && node.geometry.uvs && node.material.lit && !node.material.glass && !TRACK.test(node.name)) Object.assign(node.material, surfaced(options.surface))
  })
  if (options.merge) {
    mergeParts(scene, options.keep ?? [])
    shareEqualGeometry(scene)
  }
  return scene
}

/** What every merged part is drawn with: the colour of each piece is in its vertices. */
const mergedMaterial = litMaterial({ vertexColors: true, name: 'merged', ...FIGURE })
/** The same for a model with a baked surface, by that surface. */
const mergedSurfaces = new WeakMap<Texture, Material>()

function mergedFor(source: Material): Material {
  const { surface, normalMap: normal } = source
  if (!surface || !normal) return mergedMaterial
  let material = mergedSurfaces.get(surface)
  if (!material) mergedSurfaces.set(surface, (material = litMaterial({ vertexColors: true, name: 'merged', ...FIGURE, ...surfaced({ normal, surface }) })))
  return material
}

/**
 * Cuts a model's draws down. Under every node that holds several meshes (a glTF node with several
 * materials), the plain lit ones are joined into one mesh whose vertices carry each piece's colour.
 * Left alone: the `paint` (every vehicle recolours it) and the materials in `keep`, unlit lamps, anything textured or with uvs for a texture (a tank's tracks) but a baked surface's, which every part is drawn by, double
 * sided or transparent, and the nodes themselves, so every part the game moves by name still moves.
 */
function mergeParts(root: Node, keep: readonly string[]) {
  const mergeable = (child: Node): child is Mesh => {
    if (child.constructor !== Mesh) return false
    const mesh = child as Mesh
    const m = mesh.material
    return (
      mesh.visible &&
      mesh.castShadow &&
      m.lit &&
      m.name !== 'paint' &&
      !keep.includes(m.name) &&
      !keep.includes(mesh.name) &&
      !m.map &&
      (m.surface !== null || (!m.normalMap && !mesh.geometry.uvs)) &&
      m.side === 'front' &&
      m.blend === 'opaque' &&
      m.opacity === 1 &&
      m.depthBias === 0 &&
      mesh.children.length === 0 &&
      mesh.position.lengthSq() === 0 &&
      mesh.scale.x === 1 &&
      mesh.scale.y === 1 &&
      mesh.scale.z === 1 &&
      mesh.quaternion.w === 1
    )
  }
  const parents: Node[] = []
  root.traverse((node) => {
    if (node.children.filter(mergeable).length >= 2) parents.push(node)
  })
  for (const parent of parents) {
    const parts = parent.children.filter(mergeable)
    const pieces = parts.map((mesh) => {
      const geometry = mesh.geometry.clone()
      const { r, g, b } = mesh.material.color
      const count = geometry.vertexCount
      const colors = new Float32Array(count * 3)
      for (let i = 0; i < count; i++) {
        const own = geometry.colors ? geometry.colors.length / count : 0
        colors[i * 3] = r * (own ? geometry.colors![i * own]! : 1)
        colors[i * 3 + 1] = g * (own ? geometry.colors![i * own + 1]! : 1)
        colors[i * 3 + 2] = b * (own ? geometry.colors![i * own + 2]! : 1)
      }
      geometry.colors = colors
      return geometry
    })
    const merged = new Mesh(Geometry.merge(pieces), mergedFor(parts[0]!.material))
    merged.name = `${parent.name}_parts`
    merged.castShadow = true
    for (const mesh of parts) parent.remove(mesh)
    parent.add(merged)
  }
}

/** Meshes whose geometry holds the same numbers (the wheels of a tank) are pointed at one copy, so they draw as one instanced call. */
function shareEqualGeometry(root: Node) {
  const seen = new Map<string, Geometry>()
  root.traverse((node) => {
    if (node.constructor !== Mesh) return
    const mesh = node as Mesh
    const g = mesh.geometry
    let hash = 2166136261
    const mix = (array: ArrayLike<number> | undefined) => {
      if (!array) return
      for (let i = 0; i < array.length; i++) hash = Math.imul(hash ^ (Math.round(array[i]! * 1e5) | 0), 16777619)
    }
    mix(g.positions)
    mix(g.colors)
    mix(g.indices)
    const key = `${g.vertexCount}:${g.indexCount}:${hash >>> 0}`
    const found = seen.get(key)
    if (found && found !== g) mesh.geometry = found
    else seen.set(key, g)
  })
}

/** An unlit material of `source`'s colour: lamps and the like. */
export const unlitMaterial = (source: Material) => new Material({ color: source.color, name: source.name, lit: false })

/** Gives every mesh under `root` drawn in the material named `name` `material` instead. */
export function swapMaterial(root: Node, name: string, material: Material) {
  root.traverse((node) => {
    if (node instanceof Mesh && node.material.name === name) node.material = material
  })
}

/** Every model file's materials as the browser built those models in code: flat lit, with no rim light. */
export const plainMaterial = (source: Material) => litMaterial({ color: source.color, name: source.name })

/**
 * A model every thing of its kind clones: `client/public/models/<file>.glb`, parsed once (`parse`, by
 * default `parseModel` merged with its materials plain). It must be loaded (`load`, or `read` from bytes in
 * a spec) before the first clone.
 */
export class ModelFile {
  private node: Node | null = null

  constructor(
    readonly file: string,
    private readonly parse: (data: ArrayBuffer) => Node = (data) => parseModel(data, plainMaterial, { merge: true }),
  ) {}

  /** Whether it can be cloned yet. */
  get loaded() {
    return this.node !== null
  }

  readonly load = async () => {
    const url = assetUrl(`models/${this.file}.glb`)
    const response = await fetch(url)
    if (!response.ok) throw new Error(`could not load ${url}: ${response.status}`)
    this.read(await response.arrayBuffer())
  }

  read(data: ArrayBuffer) {
    this.node = this.parse(data)
  }

  /** A copy of the model, its materials shared with every other copy until one is replaced. */
  clone(): Node {
    if (!this.node) throw new Error(`${this.file}.glb must finish loading before it is drawn`)
    return this.node.clone()
  }
}
