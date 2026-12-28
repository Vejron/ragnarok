import { describe, expect, it } from 'vitest'
import { GUN_MODELS, buildItem } from '@/render/items'
import { ITEM_AK5, ITEM_K98, ITEM_REVOLVER, ITEM_SHOTGUN, ITEM_SNIPER, itemDef } from '@/sim/items'
import { boxOf, readModels, triangleCount } from './helpers'
import { Vector3 } from '@ragnarok/engine'

describe('an item on the ground', () => {
  it('is the model the soldiers hold for each gun that has one, lying along -z at its size in the hands', () => {
    readModels(...GUN_MODELS.values())
    const lengths = new Map<number, number>()
    for (const item of [ITEM_REVOLVER, ITEM_AK5, ITEM_SNIPER, ITEM_K98, ITEM_SHOTGUN]) {
      const model = buildItem(item)
      model.updateWorldMatrix(true, true)
      const box = boxOf(model)
      const size = box.getSize(new Vector3())
      const name = itemDef(item)!.name
      // More than the dozen boxes a gun without a model is made of.
      expect(triangleCount(model), name).toBeGreaterThan(200)
      // Longest along the barrel, which points down -z from the grip at the origin; thin across.
      expect(size.z, name).toBeGreaterThan(size.y)
      expect(size.x, name).toBeLessThan(0.12)
      expect(box.min.z, name).toBeLessThan(-0.1)
      expect(box.min.z, name).toBeLessThan(-box.max.z + 0.2)
      lengths.set(item, size.z)
    }
    expect(lengths.get(ITEM_REVOLVER)!).toBeLessThan(0.35)
    expect(lengths.get(ITEM_AK5)!).toBeGreaterThan(0.75)
    expect(lengths.get(ITEM_SNIPER)!).toBeGreaterThan(lengths.get(ITEM_AK5)!)
    expect(lengths.get(ITEM_K98)!).toBeGreaterThan(lengths.get(ITEM_AK5)!)
    expect(lengths.get(ITEM_SHOTGUN)!).toBeGreaterThan(0.8)
  })
})
