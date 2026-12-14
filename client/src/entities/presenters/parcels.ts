import type { LyingBackpacks } from '@/render/backpack'
import { KIND_PARCEL } from '@/net/codec'
import type { Presenter, Frame } from '../presenter'
import type { Sampled } from '../others'
import type { Entity } from '../units'

/** Delivery parcels lying on the ground (GAME-MODES.md#deliveries). Carried, a parcel is drawn on its carrier's back by `Soldiers`. */
export class Parcels implements Presenter<Frame> {
  private readonly lying: { id: number; x: number; y: number; z: number }[] = []

  constructor(private readonly models: LyingBackpacks) {}

  wants(entity: Entity) {
    return entity.kind?.kind === KIND_PARCEL && entity.place !== undefined
  }

  begin() {
    this.lying.length = 0
  }

  update(id: number, { entity }: Sampled) {
    const { x, y, z } = entity.place!
    this.lying.push({ id, x, y, z })
  }

  end(frame: Frame) {
    this.models.set(this.lying, frame.now / 1000)
  }

  // `end` sets the drawn ones to exactly this frame's.
  remove() {}
}
