import { Ape, type Troop } from '@/render/ape'

/**
 * Every player's ape (APE.md), by player, for whoever draws it this frame: the soldiers presenter
 * for those on foot and the riders presenter for those in a seat. One not drawn in a frame is let
 * go at the end of it, as a soldier is (`Avatars`).
 */
export class Apes {
  private readonly all = new Map<number, Ape>()
  private readonly drawnNow = new Set<number>()

  constructor(private readonly troop: Troop) {}

  /** Player `id`'s ape, made if need be, to be drawn this frame. Null until the model has come. */
  draw(id: number): Ape | null {
    if (!this.troop.asset) return null
    let ape = this.all.get(id)
    if (!ape) {
      ape = new Ape(this.troop)
      this.all.set(id, ape)
    }
    this.drawnNow.add(id)
    return ape
  }

  /** Player `id`'s ape as it is drawn this frame; null if it has not been, or not yet. */
  drawn(id: number): Ape | null {
    return this.drawnNow.has(id) ? (this.all.get(id) ?? null) : null
  }

  /** Starts a frame. */
  begin() {
    this.drawnNow.clear()
  }

  /** Lets go of every ape not drawn this frame. */
  sweep() {
    for (const [id, ape] of this.all) {
      if (this.drawnNow.has(id)) continue
      ape.dispose()
      this.all.delete(id)
    }
  }

  /** Lets go of them all: a disconnect. */
  forget() {
    for (const ape of this.all.values()) ape.dispose()
    this.all.clear()
  }
}
