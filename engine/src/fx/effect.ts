import { Node } from '../scene/node'

/** What the renderer lends an effect each frame. */
export interface EffectContext {
  device: GPUDevice
  /** Group 0 of every scene shader: frame uniforms, object records, materials, draw list. */
  sceneLayout: GPUBindGroupLayout
  sceneGroup: GPUBindGroup
  /** The scene's depth, readable while effects draw (the effects pass holds it read-only). */
  depthView: GPUTextureView
  /** Samples per pixel of the target being drawn into (1 for the half-resolution target). */
  sampleCount: number
  /** Samples per pixel of `depthView`, which is always the full-resolution scene depth. */
  depthSamples: number
  /** True while drawing into the half-resolution target: no depth attachment, depth is only sampled. */
  half: boolean
  colorFormat: GPUTextureFormat
  depthFormat: GPUTextureFormat
  /** Changes when the render targets are recreated (a resize): bind groups holding `depthView` must be rebuilt. */
  targetsVersion: number
  /**
   * The geometry arena's vertex and index buffers (`GeometryArena`), for an effect that writes a mesh's
   * vertices on the GPU (`MeshRefiner`): they are replaced when the arena grows, so take them each frame.
   */
  vertices: GPUBuffer
  indices: GPUBuffer
  /**
   * The frame's point lights as the scene shaders read them (`LIGHTS_WGSL`), for an effect's compute
   * pass: the records, the grid's cells, the grid's corner (world x, z), 1 / its cell size and how many
   * lights are listed. With none listed the buffers hold an earlier frame's.
   */
  lights: { records: GPUBuffer; cells: GPUBuffer; originX: number; originZ: number; perCell: number; count: number }
  /**
   * The books of frames (`Flipbook`), for the particles that play them: the two arrays of frames and
   * what reads them, and the air's swirls that bend them with what reads those.
   */
  flipbook: { colour: GPUTextureView; motion: GPUTextureView; sampler: GPUSampler; swirl: GPUTextureView; swirlSampler: GPUSampler }
}

/**
 * Something drawn by its own GPU code rather than as meshes: particles, trails, analytic effects. The
 * renderer calls `prepare` before the main pass (for compute work and uploads) and `draw` in the effects
 * pass, which comes after all meshes, transparent ones included, and can read the scene's depth.
 * Effects draw in `renderOrder`.
 */
export abstract class Effect extends Node {
  renderOrder = 0
  /**
   * Draw at half the screen's width and height and blend the result over the image, for effects that are
   * mostly large soft overdraw (smoke), where cost goes with the pixels covered. Drawn before the others.
   */
  halfResolution = false

  abstract prepare(ctx: EffectContext, encoder: GPUCommandEncoder): void

  /**
   * True when this frame's `draw` would draw nothing, asked after `prepare`. The renderer leaves out a
   * pass that every effect in it is idle for: the effects pass reloads and stores the whole image, and
   * the half-resolution one clears and blends a target, whatever is drawn.
   */
  get idle(): boolean {
    return false
  }

  /** Records the draws; returns how many draw calls it made. */
  abstract draw(ctx: EffectContext, pass: GPURenderPassEncoder): number

  /** Called once the frame is submitted, for reading results back. */
  afterSubmit() {}
}
