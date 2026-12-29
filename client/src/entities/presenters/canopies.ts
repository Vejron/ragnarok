import type { CargoChutes } from '@/render/cargochutes'
import type { Frame, Presenter } from '../presenter'
import type { Entity } from '../units'
import type { VehicleWorld, Vehicles } from './vehicles'

/** The canopies over vehicles dropped from an aeroplane (`canopy`, VEHICLES.md#dropped-by-parachute), where each vehicle is drawn, and those left behind once it is down. */
export class Canopies implements Presenter<Frame> {
  constructor(private readonly world: Pick<VehicleWorld, 'fx'>, private readonly vehicles: Pick<Vehicles, 'placed'>, private readonly chutes: Pick<CargoChutes, 'hang' | 'frame'>) {}

  wants(entity: Entity) {
    return entity.canopy !== undefined
  }

  update(id: number, { entity }: { entity: Entity }) {
    const placed = this.vehicles.placed.get(id)
    if (placed) this.chutes.hang(id, [placed.x, placed.y, placed.z], placed.rotation, entity.canopy!.fill)
  }

  end({ dt }: Frame) {
    this.chutes.frame(dt, this.world.fx().camera)
  }

  remove() {}
}
