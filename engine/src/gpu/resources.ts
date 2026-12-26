import { compileCustom, mirrorCode, type CustomShader } from '../materials/custom'
import type { Material, ShaderMaterial } from '../scene/material'
import type { Texture } from '../scene/texture'
import type { TextureStore } from './textures'

/** A compiled ShaderMaterial program: shared by every material with the same code and resource layout. */
export interface CustomProgram {
  shader: CustomShader
  module: GPUShaderModule
  /** The module for the mirror image's draw, which clips at the water (`mirrorModule`). */
  mirror: GPUShaderModule | null
  groupLayout: GPUBindGroupLayout
}

interface TextureGroup {
  id: number
  group: GPUBindGroup
  used: number
  /** Cleared when `sweep` drops it, so a material that remembers it asks again. */
  live: boolean
}

/** The group a standard material was last given, and the textures (with their versions) it was given for. */
interface Remembered {
  map: Texture | null
  mapVersion: number
  normal: Texture | null
  normalVersion: number
  stones: Texture | null
  stonesVersion: number
  grain: Material['grain']
  /** Both pictures' versions, added up: they only grow. */
  grainVersion: number
  walls: Texture | null
  wallsVersion: number
  entry: TextureGroup
}

interface CustomState {
  program: CustomProgram
  buffer: GPUBuffer
  data: Float32Array<ArrayBuffer>
  version: number
  /** The id and version of each texture the group was made with, two numbers a texture. */
  bound: number[]
  id: number
  group: GPUBindGroup | null
}

/** Frames an unused texture bind group is kept before it is dropped. */
const RETAIN_FRAMES = 300

/**
 * The bind groups that differ between materials: textures for standard materials (shared by every
 * material with the same maps, so they still batch), and uniforms plus textures for ShaderMaterials.
 * Each group has a small integer id the renderer sorts and batches by; id 0 is "no textures".
 */
export class MaterialResources {
  readonly texturesLayout: GPUBindGroupLayout
  private readonly groups = new Map<number, GPUBindGroup>()
  private readonly textureGroups = new Map<string, TextureGroup>()
  /** Each standard material's last answer, so a frame asks with a few compares and builds no key. */
  private readonly remembered = new WeakMap<Material, Remembered>()
  private readonly customs = new Map<ShaderMaterial, CustomState>()
  private readonly programs = new Map<string, CustomProgram>()
  private readonly compiled = new WeakMap<ShaderMaterial, CustomShader>()
  private nextId = 1
  private frame = 0

  constructor(private readonly device: GPUDevice, private readonly textures: TextureStore) {
    const fragment = GPUShaderStage.FRAGMENT
    this.texturesLayout = device.createBindGroupLayout({
      label: 'material textures',
      entries: [
        { binding: 0, visibility: fragment, texture: {} },
        { binding: 1, visibility: fragment, texture: {} },
        { binding: 2, visibility: fragment, sampler: {} },
        { binding: 3, visibility: fragment, texture: {} },
        // The ground's grain and the walls' patterns, which have a sampler of their own as they repeat.
        { binding: 4, visibility: fragment, texture: {} },
        { binding: 5, visibility: fragment, texture: {} },
        { binding: 6, visibility: fragment, sampler: {} },
        { binding: 7, visibility: fragment, texture: { viewDimension: '2d-array' } },
      ],
    })
    this.groups.set(0, this.makeTextureGroup(null, null, null, null, null))
  }

  group(id: number): GPUBindGroup {
    return this.groups.get(id)!
  }

  /** The group id for a standard material's textures, uploading textures as needed. */
  standard(material: Material): number {
    const map = material.map
    const normal = material.normalMap
    // What a surface is baked with is bound where the ground has its stones.
    const stones = material.surface ?? material.stones
    const grain = material.grain
    const grainVersion = grain ? grain.turf.version + grain.soil.version : 0
    const walls = material.walls
    const wallsVersion = walls ? walls.version : 0
    if (!map && !normal && !stones && !grain && !walls) return 0
    const last = this.remembered.get(material)
    if (
      last && last.entry.live &&
      last.map === map && last.normal === normal && last.stones === stones && last.grain === grain && last.grainVersion === grainVersion && last.walls === walls && last.wallsVersion === wallsVersion &&
      last.mapVersion === (map ? map.version : 0) && last.normalVersion === (normal ? normal.version : 0) && last.stonesVersion === (stones ? stones.version : 0)
    ) {
      last.entry.used = this.frame
      return last.entry.id
    }
    const key = [map, normal, stones, grain?.turf, grain?.soil, walls].map((t) => (t ? `${t.id}:${t.version}` : '-')).join('|')
    let entry = this.textureGroups.get(key)
    if (!entry) {
      const id = this.nextId++
      entry = { id, group: this.makeTextureGroup(map, normal, stones, grain, walls), used: this.frame, live: true }
      this.textureGroups.set(key, entry)
      this.groups.set(id, entry.group)
    }
    entry.used = this.frame
    this.remembered.set(material, { map, mapVersion: map ? map.version : 0, normal, normalVersion: normal ? normal.version : 0, stones, stonesVersion: stones ? stones.version : 0, grain, grainVersion, walls, wallsVersion, entry })
    return entry.id
  }

  /** `program`'s module for the mirror image's draw, made when first asked for (`mirrorCode`). */
  mirrorModule(program: CustomProgram): GPUShaderModule {
    return (program.mirror ??= this.device.createShaderModule({ label: 'shader material, mirrored', code: mirrorCode(program.shader.code) }))
  }

  /** The program a ShaderMaterial compiles to. */
  program(material: ShaderMaterial): CustomProgram {
    let shader = this.compiled.get(material)
    if (!shader) {
      shader = compileCustom(material)
      this.compiled.set(material, shader)
    }
    let program = this.programs.get(shader.key)
    if (!program) {
      const fragment = GPUShaderStage.FRAGMENT
      // A material with vertex code reads its uniforms and textures there too.
      const uniforms = material.vertex !== undefined ? fragment | GPUShaderStage.VERTEX : fragment
      program = {
        shader,
        module: this.device.createShaderModule({ label: 'shader material', code: shader.code }),
        mirror: null,
        groupLayout: this.device.createBindGroupLayout({
          label: 'shader material',
          entries: [
            { binding: 0, visibility: uniforms, buffer: { type: 'uniform' } },
            { binding: 1, visibility: uniforms, sampler: {} },
            ...shader.textureNames.map((_, i) => ({ binding: i + 2, visibility: uniforms, texture: {} })),
          ],
        }),
      }
      this.programs.set(shader.key, program)
    }
    return program
  }

  /**
   * A texture the renderer fills each frame only if something reads it (the sky panorama), and whether
   * a material asked for since `watchSeen` was last cleared binds it.
   */
  watch: Texture | null = null
  watchSeen = false

  /** The group id for a ShaderMaterial: its uniforms (re-sent when its version changes) and textures. */
  custom(material: ShaderMaterial): number {
    let state = this.customs.get(material)
    if (!state) {
      const program = this.program(material)
      state = {
        program,
        buffer: this.device.createBuffer({ label: 'shader material params', size: program.shader.uniformBytes, usage: GPUBufferUsage.UNIFORM | GPUBufferUsage.COPY_DST }),
        data: new Float32Array(program.shader.uniformBytes / 4),
        version: -1,
        bound: [],
        id: this.nextId++,
        group: null,
      }
      this.customs.set(material, state)
    }
    if (material.disposed) {
      state.buffer.destroy()
      this.customs.delete(material)
      this.groups.delete(state.id)
      return 0
    }
    if (state.version !== material.version) {
      state.version = material.version
      state.program.shader.pack(material, state.data)
      this.device.queue.writeBuffer(state.buffer, 0, state.data)
    }
    const names = state.program.shader.textureNames
    // Asked every frame for every material in sight: the textures are compared by number, with no key built.
    const bound = state.bound
    let changed = state.group === null
    for (let i = 0; i < names.length; i++) {
      const t = material.textures[names[i]!]
      const id = t ? t.id : 0
      const version = t ? t.version : 0
      if (t && t === this.watch) this.watchSeen = true
      if (bound[i * 2] !== id || bound[i * 2 + 1] !== version) {
        bound[i * 2] = id
        bound[i * 2 + 1] = version
        changed = true
      }
    }
    if (changed) {
      const first = names.length ? material.textures[names[0]!] ?? null : null
      state.group = this.device.createBindGroup({
        label: 'shader material',
        layout: state.program.groupLayout,
        entries: [
          { binding: 0, resource: { buffer: state.buffer } },
          { binding: 1, resource: this.textures.sampler(first) },
          ...names.map((name, i) => {
            const t = material.textures[name]
            return { binding: i + 2, resource: t ? this.textures.view(t) : this.textures.white }
          }),
        ],
      })
      this.groups.set(state.id, state.group)
    }
    return state.id
  }

  /** Drops texture groups nobody has used for a while. Call once per frame. */
  sweep() {
    this.frame++
    if (this.frame % 60) return
    for (const [key, entry] of this.textureGroups) {
      if (this.frame - entry.used < RETAIN_FRAMES) continue
      this.textureGroups.delete(key)
      this.groups.delete(entry.id)
      entry.live = false
    }
  }

  private makeTextureGroup(map: Material['map'], normal: Material['normalMap'], stones: Material['stones'], grain: Material['grain'], walls: Material['walls']): GPUBindGroup {
    return this.device.createBindGroup({
      label: 'material textures',
      layout: this.texturesLayout,
      entries: [
        { binding: 0, resource: map ? this.textures.view(map) : this.textures.white },
        { binding: 1, resource: normal ? this.textures.view(normal) : this.textures.flat },
        { binding: 2, resource: this.textures.sampler(map ?? normal ?? stones) },
        { binding: 3, resource: stones ? this.textures.view(stones) : this.textures.black },
        { binding: 4, resource: grain ? this.textures.view(grain.turf) : this.textures.even },
        { binding: 5, resource: grain ? this.textures.view(grain.soil) : this.textures.even },
        { binding: 6, resource: this.textures.sampler(grain?.turf ?? walls) },
        { binding: 7, resource: walls ? this.textures.view(walls) : this.textures.evenLayers },
      ],
    })
  }
}

