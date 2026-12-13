import { FLAG_LAMP, KIND_SCANNER } from '@/net/codec'
import { CarModel } from '@/render/car'
import { dayPhase, nightAt } from '@/render/daynight'
import { SCANNER_SWEEP_MS, TICK_RATE } from '@/sim/consts'
import type { Frame, Presenter } from '../presenter'
import type { Sampled } from '../others'
import type { Entity } from '../units'
import type { VehicleWorld, Vehicles } from './vehicles'

/** The red the scanner throws on the road ahead. */
const COLOR = 0xff2a1a
/** Strength at full dark (`PointLights` intensity). */
const INTENSITY = 2.5
/** The share of its strength it has by day, so it still tints the ground under the nose at noon. */
const BY_DAY = 0.25
/** How far its light reaches, metres. */
const REACH = 8
/** How many lamps glow dimmer behind the lit one as it sweeps. */
const TRAIL = 2

/**
 * Which of `lamps` lamps the scanner lights at `now` milliseconds, and the ones just left behind it
 * (nearest first): the light runs from the driver's side to the other in `SCANNER_SWEEP_MS`, then back,
 * pausing for a moment at each end as it turns.
 */
export function scannerAt(now: number, lamps: number): { lit: number; trail: number[] } {
  const span = lamps - 1
  // One sweep there and back, the lamp at each end held for a beat as long as a step.
  const steps = 2 * (span + 1)
  const step = Math.floor((now / SCANNER_SWEEP_MS) * (span + 1)) % steps
  const outward = step <= span
  const lit = outward ? step : steps - 1 - step
  const back = outward ? -1 : 1
  const trail: number[] = []
  for (let k = 1; k <= TRAIL; k++) {
    const at = lit + back * k
    if (at >= 0 && at <= span) trail.push(at)
  }
  return { lit, trail }
}

/**
 * A Sentinel's scanner, the row of red lamps across its nose, sweeping from side to side while its
 * lamps are on (`FLAG_LAMP`, which its driver switches with L and which go out when they leave) and it
 * is not a wreck. A red point light follows the lit lamp, at full strength in the dark and `BY_DAY` of
 * it by day. Every Sentinel sweeps in step with the frame's clock.
 *
 * Runs after the vehicles are placed, since the lamps are where the model is drawn.
 */
export class Scanners implements Presenter<Frame> {
  /** The Sentinels whose scanners are running: one that stops has its lamps put out once. */
  private readonly running = new Set<number>()
  private night = 0

  constructor(private readonly world: Pick<VehicleWorld, 'lights'>, private readonly vehicles: Vehicles) {}

  wants(entity: Entity) {
    return entity.orientation !== undefined && entity.kind?.kind === KIND_SCANNER
  }

  begin(frame: Frame) {
    this.night = nightAt(dayPhase(frame.tick, TICK_RATE))
  }

  update(id: number, { entity }: Sampled, frame: Frame) {
    const model = this.vehicles.model(id)
    const placed = this.vehicles.placed.get(id)
    if (!(model instanceof CarModel) || model.scannerLamps === 0 || !placed) return
    const on = ((entity.flags?.flags ?? 0) & FLAG_LAMP) !== 0 && placed.hp > 0
    if (!on) {
      if (this.running.delete(id)) model.scan(null)
      return
    }
    this.running.add(id)
    const { lit, trail } = scannerAt(frame.now, model.scannerLamps)
    const at = model.scan(lit, trail)!
    this.world.lights.hold(at.x, at.y, at.z, { color: COLOR, intensity: INTENSITY * (BY_DAY + (1 - BY_DAY) * this.night), radius: REACH })
  }

  // Its model goes with the vehicle (`Vehicles`), lamps and all.
  remove(id: number) {
    this.running.delete(id)
  }
}
