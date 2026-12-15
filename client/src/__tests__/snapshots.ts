/**
 * Snapshots as the server sends them, made up for the specs and `scripts/frame-bench.mjs`, and an entity
 * store on them: every scene goes in as the bytes of a whole snapshot on no baseline, as a newcomer is
 * sent one, through the game's own `OthersView` and the WASM behind it.
 */

import { encode } from '@msgpack/msgpack'
import { SCHEMA, type Components } from '@/net/components.generated'
import { S_SNAPSHOT, type BulletSpawn, type ShotEvent } from '@/net/messages.generated'
import { OthersView, type Sampled } from '@/entities/others'
import { Others, initSync } from '@/sim/wasm/sim'

/** A field as the wire has it: an integer, or a list of them, or a list of structs' fields in order. */
function wireField(value: unknown, struct: readonly { name: string }[] | undefined): unknown {
  if (struct) return (value as Record<string, number>[]).map((item) => struct.map(({ name }) => Math.round(item[name] ?? 0)))
  if (Array.isArray(value)) return value.map((v: number) => Math.round(v))
  return Math.round((value as number | undefined) ?? 0)
}

/** Entity `id` as a whole update: every component it has, set. A field left out is sent as 0. */
function wholeUpdate(id: number, entity: Components): unknown[] {
  let set = 0
  const fields: unknown[] = []
  for (const component of SCHEMA) {
    const value = entity[component.name] as Record<string, unknown> | undefined
    if (!value) continue
    set += 2 ** component.id
    for (const field of component.fields) fields.push(wireField(value[field.name], field.struct))
  }
  return [id, set, ...fields]
}

export interface SnapshotExtras {
  ack?: number
  ride?: number
  shots?: ShotEvent[]
  bullets?: BulletSpawn[]
}

/**
 * Snapshot `tick` of `scene` (entities as the wire has them, in centimetres and milliradians) on no
 * baseline, as the bytes the server would send. Shots and bullets are in the game's units, as the
 * client reads them.
 */
export function snapshotBytes(tick: number, scene: ReadonlyMap<number, Components>, { ack = 0, ride = 0, shots = [], bullets = [] }: SnapshotExtras = {}): Uint8Array {
  const updates = [...scene].sort(([a], [b]) => a - b).map(([id, entity]) => wholeUpdate(id, entity))
  const cm = (m: number) => Math.round(m * 100)
  return encode([
    S_SNAPSHOT, tick, 0, ack, ride, updates, [],
    shots.map((s) => [s.shooter, s.weapon, cm(s.x), cm(s.y), cm(s.z), Math.round(s.yaw * 1000), Math.round(s.dip * 255)]),
    bullets.map((b) => [b.id, b.shooter, b.item, cm(b.x), cm(b.y), cm(b.z), cm(b.vx), cm(b.vy), cm(b.vz), b.tick, b.reach]),
  ])
}

/** A view of everyone else on a WASM of its own making, its memory read where the WASM was set up. */
export function othersView(): OthersView {
  // Set up already (`setup.ts`), this hands back what was made then.
  const { memory } = initSync({ module: new Uint8Array() })
  return new OthersView(new Others(), memory)
}

/** The game's entity store as the specs feed it: whole scenes in, sampled entities out. */
export class SceneFeed {
  readonly view = othersView()

  /** Takes scene `tick`. Whether it is the newest so far is the WASM's to say, by its tick. */
  push(tick: number, scene: ReadonlyMap<number, Components>) {
    if (!this.view.receive(snapshotBytes(tick, scene), null)?.rebuilt) throw new Error(`scene ${tick} was not taken`)
  }

  sampleAll(tick: number): ReadonlyMap<number, Sampled> {
    return this.view.sampleAll(tick)
  }
}
