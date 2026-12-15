import { Node } from '../scene/node'

/** What the renderer lends an effect each frame. */
export interface EffectContext {
  device: GPUDevice
  /** Group 0 of every scene shader: frame uniforms, object records, materials, draw list. */
  sceneLayout: GPUBindGroupLayout
  sceneGroup: GPUBindGroup
  /** The scene's depth at the screen's size, readable while effects draw. */
  depthView: GPUTextureView
  /** Samples per pixel of the target being drawn into (1 for the half-resolution target). */
  sampleCount: number
  /** Samples per pixel of `depthView`, which is always the full-resolution scene depth. */
  depthSamples: number
  /**
   * True while drawing into the half-resolution target, where one pixel stands for four of the screen's.
   * The pass tests against a depth of its own, of `depthFormat`: the scene's at that size, each pixel
   * the nearest of its four. The effects pass tests against `depthView` itself, held read-only.
   */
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
  /** The view and projection this frame is drawn with, as the scene shaders have it (`frame.viewProj`): sixteen numbers, a column after another. */
  viewProj: ArrayLike<number>
  /**
   * Which view is being drawn: 0 the screen's, 1 a scope's picture (`Renderer.scopeView`). `prepare` is
   * called for the screen's alone; `draw` once for each, with that view's `sceneGroup` and `depthView`.
   */
  view: number
}

/**
 * The bind groups of an effect that hold a view's depth, for the views other than the screen's: made
 * when first drawn there, and again when that view's depth or the screen's group is another.
 */
export class ViewGroups<T> {
  private readonly made = new Map<number, { depth: GPUTextureView; screen: T; group: T }>()

  /** The group to draw `ctx`'s view with: `screen` in the screen's, else one `make` binds to `ctx.depthView`. */
  of(ctx: EffectContext, screen: T, make: () => T): T {
    if (ctx.view === 0) return screen
    const had = this.made.get(ctx.view)
    if (had && had.depth === ctx.depthView && had.screen === screen) return had.group
    const group = make()
    this.made.set(ctx.view, { depth: ctx.depthView, screen, group })
    return group
  }
}

/** Bytes of the bounds an effect writes with `Effect.bounds`: four whole numbers of four bytes. */
export const BOUNDS_BYTES = 16
/** What 1 is written as in an effect's bounds: the screen runs from -BOUNDS_UNIT to BOUNDS_UNIT each way. */
export const BOUNDS_UNIT = 32767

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

  /**
   * The part of the screen this frame's `draw` can touch, for an effect drawn at half resolution: the
   * target is only laid over the image there, and the scene's depth only made there, which is most of
   * what a little smoke costs. Records the copy of it into `into` at `offset` (`BOUNDS_BYTES` of it:
   * the least x and y and the greatest, in `BOUNDS_UNIT`s of the screen's -1 to 1, the least above the
   * greatest when there is nothing), and returns true; or returns false when it cannot say, which
   * means the whole screen. Asked after `prepare`, of an effect that is not idle.
   */
  bounds(_encoder: GPUCommandEncoder, _into: GPUBuffer, _offset: number): boolean {
    return false
  }

  /** Called once the frame is submitted, for reading results back. */
  afterSubmit() {}
}
