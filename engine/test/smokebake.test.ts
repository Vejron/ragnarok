import { describe, expect, it } from 'vitest'
import { FLIPBOOK_SIZE } from '../src/fx/flipbook.wgsl'
import { SMOKE_FINE, SMOKE_GRID, SMOKE_SOLVES, SMOKE_STEPS } from '../src/fx/smokebake.wgsl'

describe('the bake of the smoke\'s book', () => {
  it('has the smoke back in the texture a frame is read from after a frame\'s steps', () => {
    // Each step carries the smoke from one of its two textures into the other, and a frame is marched from the first.
    expect(SMOKE_STEPS % 2).toBe(0)
  })

  it('ends a step\'s solving with the pressure in the texture the flow is pushed by', () => {
    // The spreading is written beside the pressure into the second texture, and each round goes from one to the other.
    expect(SMOKE_SOLVES % 2).toBe(1)
  })

  it('keeps the smoke as finely as a frame shows it, in whole groups of four cells', () => {
    expect(SMOKE_FINE).toBe(FLIPBOOK_SIZE)
    expect(SMOKE_FINE % SMOKE_GRID).toBe(0)
    expect(SMOKE_GRID % 4).toBe(0)
  })
})
