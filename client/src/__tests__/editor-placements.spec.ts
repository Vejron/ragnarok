import { describe, expect, it } from 'vitest'
import { ANIMAL_KINDS, BOT_TEAMS, HERD_RADIUS, headingOf, ITEM_KINDS, nearest, teamColour, yawOf } from '../editor/placements'
import { LOADOUT_ITEMS } from '../editor/scenario'
import { DEER_HERD_RADIUS, KIND_DEER, KIND_STAG } from '../sim/consts'
import { ITEM_GOLDEN_EGG, itemDef } from '../sim/items'

describe('editor placements', () => {
  it('turns a compass heading into the simulation yaw and back', () => {
    expect(yawOf(0)).toBe(0)
    expect(yawOf(2)).toBeCloseTo(-Math.PI / 2) // east is a right turn from north
    for (let h = 0; h < 8; h++) expect(headingOf(yawOf(h))).toBe(h)
  })

  it('picks the nearest point within reach', () => {
    const points = [{ x: 0, y: 0 }, { x: 10, y: 0 }]
    expect(nearest(points, 9, 1, 5)).toBe(1)
    expect(nearest(points, 50, 50, 5)).toBe(-1)
  })

  it('places the wild animals the server knows, and draws their herds as far as they graze', () => {
    expect(ANIMAL_KINDS.map((k) => k.kind)).toEqual([KIND_DEER, KIND_STAG])
    expect(HERD_RADIUS).toBe(DEER_HERD_RADIUS)
  })
})

describe('editor bots', () => {
  it('gives every team its own colour', () => {
    expect(new Set(BOT_TEAMS.map((t) => teamColour(t.team))).size).toBe(BOT_TEAMS.length)
  })
})

describe('the editor item lists', () => {
  // Every item but the golden egg (only a rooster drops it) can be placed, and every item can be in a loadout.
  const items = Array.from({ length: 64 }, (_, id) => ({ id, def: itemDef(id) })).filter(({ def }) => def !== undefined)

  it('offer every item to place, under its own name', () => {
    const placeable = items.filter(({ id }) => id !== ITEM_GOLDEN_EGG).map(({ id, def }) => ({ item: id, name: def!.name }))
    const listed = ITEM_KINDS.filter(({ item }) => item !== ITEM_GOLDEN_EGG).map(({ item, name }) => ({ item, name }))
    expect(listed).toEqual(expect.arrayContaining(placeable))
    expect(listed).toHaveLength(placeable.length)
  })

  it('know every item for a loadout', () => {
    expect([...LOADOUT_ITEMS].sort()).toEqual(items.map(({ def }) => def!.name).sort())
  })
})
