import { describe, expect, it } from 'vitest'
import { FAMILY_NAMES, familyOf } from '../src/materials/families'
import { standardWgsl } from '../src/materials/standard.wgsl'
import { Material } from '../src/scene/material'
import { Texture } from '../src/scene/texture'

const declared = (wgsl: string) => new Set([...wgsl.matchAll(/^(?:fn|struct|const) (\w+)/gm)].map(([, name]) => name!))

describe('the standard shader by family', () => {
  it('has everything each family calls, though only what it may need', () => {
    const all = declared(standardWgsl('any', true))
    for (const family of FAMILY_NAMES) {
      const wgsl = standardWgsl(family, true, true)
      const has = declared(wgsl)
      const missing = new Set((wgsl.replace(/\/\/.*$/gm, '').match(/\w+/g) ?? []).filter((word) => all.has(word) && !has.has(word)))
      expect([...missing], family).toEqual([])
    }
  })

  it('draws a material that mixes families with all there is', () => {
    const walls = new Texture({ data: new Uint8Array(4), width: 1, height: 1, layers: 1 })
    expect(familyOf(new Material({ walls }))).toBe('wall')
    expect(familyOf(new Material({ craters: true, asphalt: true }))).toBe('road')
    expect(familyOf(new Material({ craters: true, worn: true }))).toBe('path')
    expect(familyOf(new Material({ walls, craters: true }))).toBe('any')
  })
})
