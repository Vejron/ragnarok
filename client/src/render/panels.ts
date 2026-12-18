import { PanelLayer, Texture } from '@ragnarok/engine'
import type { Instruments } from '@/entities/presenters/vehicles'
import { dashMarks, panelAtlas, speedoMarks } from '@/sim/wasm/sim'

/**
 * The panels hung over a cockpit's dash and a car's speedometer (`client_core::instruments`, through
 * the WASM): the same marks the Quest draws, laid out by the same Rust, drawn by the engine's panel
 * pass (`engine/src/passes/panels.ts`) from the same atlas of letters.
 */
export class Panels implements Instruments {
  readonly layer = new PanelLayer()

  /** Decodes the letters' atlas from the WASM, which must be up: nothing is drawn before it is. */
  async load() {
    if (typeof createImageBitmap !== 'function') return
    // Its icons are kept multiplied by their alpha, and its letters' alpha is a distance: both as they are.
    const picture = await createImageBitmap(new Blob([panelAtlas() as Uint8Array<ArrayBuffer>], { type: 'image/png' }), { premultiplyAlpha: 'none', colorSpaceConversion: 'none' })
    this.layer.atlas = new Texture(picture, { srgb: false, wrap: 'clamp' })
  }

  dash(kind: number, at: readonly [number, number, number], turn: readonly [number, number, number, number], speed: number, climb: number, height: number, power: number) {
    if (!this.layer.atlas) return
    this.layer.add(dashMarks(kind, at[0], at[1], at[2], turn[0], turn[1], turn[2], turn[3], speed, climb, height, power))
  }

  speedo(pivot: readonly [number, number, number], at: readonly [number, number, number], turn: readonly [number, number, number, number], speed: number) {
    if (!this.layer.atlas) return
    this.layer.add(speedoMarks(pivot[0], pivot[1], pivot[2], at[0], at[1], at[2], turn[0], turn[1], turn[2], turn[3], speed))
  }
}
