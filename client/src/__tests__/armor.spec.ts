import { describe, expect, it } from 'vitest'
import { Callouts, CALLOUT_MS } from '@/callouts'
import { HIT_DEALT, HIT_TAKEN } from '@/feedback'
import { ARMOR_BLOCKED, ARMOR_PIERCED, ARMOR_SLIT, DAMAGE_PARTS, KIND_HELI, KIND_PLANE, KIND_TANK, KIND_WALKER } from '@/net/codec'
import { GONE, HURT, PART_AMMO, PART_ENGINE, PART_FUEL, PART_LEG_RIGHT, PART_TAIL_ROTOR, PART_TRACK_LEFT, PART_WING_LEFT, SOUND, calloutLines, partState } from '@/sim/armor'

describe('an armoured vehicle as the snapshot carries it', () => {
  it('unpacks each part from two bits of slots 8 and 9, as armor::pack packs them', () => {
    const damage = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]
    // Engine gone (2), ammunition hurt (1 << 10), fuel gone (2 << 12).
    const bits = 2 | (1 << 10) | (2 << 12)
    damage[DAMAGE_PARTS] = bits & 0xff
    damage[DAMAGE_PARTS + 1] = bits >> 8
    expect(partState(damage, PART_ENGINE)).toBe(GONE)
    expect(partState(damage, PART_AMMO)).toBe(HURT)
    expect(partState(damage, PART_FUEL)).toBe(GONE)
    expect(partState(damage, 1)).toBe(SOUND)
  })
})

describe('armour callouts', () => {
  const engine = 1 << PART_ENGINE
  it('tell the shooter it went in and what it broke, and the crew what they lost', () => {
    expect(calloutLines({ role: HIT_DEALT, result: ARMOR_PIERCED, hurt: engine, gone: engine, killed: 1 }, true).map((l) => l.text)).toEqual(['Penetration', 'Driver killed', 'Engine destroyed'])
    expect(calloutLines({ role: HIT_TAKEN, result: ARMOR_SLIT, hurt: 0, gone: 0, killed: 0 }, false)).toEqual([{ text: 'Shot through the slit!', tone: 'bad' }])
  })

  it("name a plane's wing, a walker's leg and a helicopter's tail rotor where a tank has its tracks", () => {
    const texts = (slot: number, gone: boolean, kind: number) =>
      calloutLines({ role: HIT_DEALT, result: ARMOR_PIERCED, hurt: 1 << slot, gone: gone ? 1 << slot : 0, killed: 0 }, true, kind).map((l) => l.text).slice(1)
    expect(texts(PART_WING_LEFT, true, KIND_PLANE)).toEqual(['Left wing shot off!'])
    expect(texts(PART_WING_LEFT, false, KIND_PLANE)).toEqual(['Left wing hit'])
    expect(texts(PART_LEG_RIGHT, true, KIND_WALKER)).toEqual(['Right leg shot off!'])
    expect(texts(PART_TAIL_ROTOR, true, KIND_HELI)).toEqual(['Tail rotor shot off!'])
    expect(texts(PART_TRACK_LEFT, true, KIND_TANK)).toEqual(['Left track broken'])
  })

  it('count a burst of the same instead of stacking it, newest first, and fade', () => {
    const callouts = new Callouts()
    const blocked = { role: HIT_DEALT, result: ARMOR_BLOCKED, hurt: 0, gone: 0, killed: 0 }
    callouts.receive(blocked, 0)
    callouts.receive(blocked, 100)
    callouts.receive(blocked, 200)
    expect(callouts.view(200)).toEqual([{ text: 'No penetration', tone: 'plain', count: 3, alpha: 1 }])
    callouts.receive({ ...blocked, result: ARMOR_PIERCED }, 300)
    expect(callouts.view(300).map((v) => v.text)).toEqual(['Penetration', 'No penetration'])
    expect(callouts.view(300 + CALLOUT_MS)).toEqual([])
  })
})

describe('finding the model surface a round struck', () => {
  it('projects onto a sloped plate and takes its outward normal', async () => {
    const { nearestOnTriangles } = await import('@/render/surface')
    // A glacis leaning back 45 degrees, facing forward (-Z) and up, wound counter-clockwise seen from the front.
    const positions = [-1, 0, 0, 1, 1, 1, 1, 0, 0, -1, 0, 0, -1, 1, 1, 1, 1, 1]
    const hit = nearestOnTriangles(positions, [0, 1, 2, 0, 4, 1], [0, 0.5, -0.2], 1)!
    expect(hit.point[1]).toBeCloseTo(0.15)
    expect(hit.point[2]).toBeCloseTo(0.15)
    expect(hit.normal[1]).toBeCloseTo(Math.SQRT1_2)
    expect(hit.normal[2]).toBeCloseTo(-Math.SQRT1_2)
    expect(nearestOnTriangles(positions, [0, 1, 2], [0, 5, -5], 1)).toBeNull()
  })
})

describe('following a round into the model', () => {
  it('marks a sloped plate where the line of fire meets it, not where the box was', async () => {
    const { nearestOnTriangles, rayTriangles } = await import('@/render/surface')
    // The same 45-degree glacis; the physics box's face is upright at z = -0.2, ahead of it.
    const positions = [-1, 0, 0, 1, 1, 1, 1, 0, 0, -1, 0, 0, -1, 1, 1, 1, 1, 1]
    const indices = [0, 1, 2, 0, 4, 1]
    const box = [0, 0.5, -0.2]
    // A level round going back along +Z at the height it struck the box goes in at that height...
    const hit = rayTriangles(positions, indices, [box[0]!, box[1]!, box[2]! - 0.8], [0, 0, 1], 1.6)!
    expect(box[2]! - 0.8 + hit.t).toBeCloseTo(0.5)
    expect(hit.normal[2]).toBeLessThan(0)
    // ...where the nearest point would have slid it down the slope.
    expect(nearestOnTriangles(positions, indices, box, 1)!.point[1]).toBeCloseTo(0.15)
  })
})

describe('where a hurt vehicle smokes and burns from', () => {
  it('is the newest few holes, not scuffs, wherever the vehicle has got to, and not on a turret thrown off', async () => {
    const { Node, Vec3 } = await import('@ragnarok/engine')
    const { HullMarks, MAX_VENTS } = await import('@/render/hullmarks')
    const root = new Node()
    const turret = new Node()
    root.add(turret)
    const marks = new HullMarks()
    const at = (parent: InstanceType<typeof Node>, z: number) => ({ parent, local: new Vec3(0, 0, z), normal: new Vec3(0, 0, -1), way: new Vec3(0, 0, 1), unit: 1, world: new Vec3(), outward: new Vec3() })
    marks.mark(1, root, at(turret, -1), 'hole')
    for (let z = 0; z < MAX_VENTS; z++) marks.mark(1, root, at(root, z), 'hole')
    marks.mark(1, root, at(root, 9), 'scuff')
    root.position.set(10, 0, 0)
    const vents = marks.vents(1)
    expect(vents.map((v) => Math.round(v.z) + 0)).toEqual([2, 1, 0])
    expect(vents[0]!.x).toBeCloseTo(10)
    expect(vents[0]!.out.z).toBeCloseTo(-1)
    // A hole whose round hurt something inside comes first, however old.
    marks.mark(1, root, at(root, 7), 'hole', 1, true)
    for (let z = 0; z < MAX_VENTS; z++) marks.mark(1, root, at(root, z), 'hole')
    expect(Math.round(marks.vents(1)[0]!.z)).toBe(7)
    // A hole in a turret that has been thrown off is not one.
    turret.removeFromParent()
    marks.clear(1)
    marks.mark(1, root, at(turret, -1), 'hole')
    expect(marks.vents(1)).toEqual([])
  })
})

describe('a tank\'s vision slits', () => {
  it('are drawn where the server has them, turned with the turret, and glint while their seat is taken', async () => {
    const { Node } = await import('@ragnarok/engine')
    const { Slits } = await import('@/entities/presenters/slits')
    const { KIND_TANK } = await import('@/net/codec')
    const root = new Node()
    const placed = { kind: KIND_TANK, hp: 250, seats: [7, 0], turret: { yaw: Math.PI, pitch: 0, shots: 0, range: 0, heat: 0, flags: 0 } }
    const vehicles = { placed: new Map([[1, placed]]), model: () => ({ root }) }
    const slits = new Slits(vehicles as never)
    const frame = { tick: 0, dt: 1 / 60, now: 0, localId: null }
    // A model with no triangles to lay them on: they wait for it, then go on its boxes.
    slits.update(1, undefined, frame)
    expect(root.children).toHaveLength(0)
    for (let i = 0; i < 130; i++) slits.update(1, undefined, frame)
    // A gap and a glint for each of the driver's visor and the gunner's sight.
    expect(root.children).toHaveLength(4)
    const glints = root.children.filter((_, i) => i % 2 === 1) as InstanceType<typeof import('@ragnarok/engine').Mesh>[]
    // The gunner's sight, beside the mantlet, is behind the turret's pivot with the turret turned about.
    expect(glints[1]!.position.x).toBeCloseTo(-0.45, 1)
    expect(glints[1]!.position.z).toBeCloseTo(0.66, 1)
    // The driver is in, the gunner is not.
    expect(glints[0]!.tint[3]).toBeGreaterThan(0)
    expect(glints[1]!.tint[3]).toBe(0)
    placed.hp = 0
    slits.update(1, undefined, frame)
    expect(glints[0]!.tint[3]).toBe(0)
  })
})

describe("a bullet through a car's glass", () => {
  it('breaks the glass where it went in, and nothing smokes out of that hole', async () => {
    const { Geometry, Mesh, Node, SCAR_CRACK, Vec3 } = await import('@ragnarok/engine')
    const { toonMaterial } = await import('@/render/toon')
    const { HullMarks, onGlass } = await import('@/render/hullmarks')
    const added: { style: number; radius: number }[] = []
    const scars = { alloc: () => 1, add: (_slot: number, scar: { style: number; radius: number }) => void added.push(scar), release: () => {}, setGrime: () => {} }
    const marks = new HullMarks(scars as never)
    const root = new Node()
    const glass = new Mesh(new Geometry({ positions: new Float32Array(9) }), toonMaterial({ name: 'glass' }))
    const paint = new Mesh(new Geometry({ positions: new Float32Array(9) }), toonMaterial({ name: 'paint' }))
    root.add(glass)
    root.add(paint)
    const at = (parent: InstanceType<typeof Node>) => ({ parent, local: new Vec3(), normal: new Vec3(1, 0, 0), way: new Vec3(-1, 0, 0), unit: 1, world: new Vec3(), outward: new Vec3() })
    expect(onGlass(at(glass))).toBe(true)
    expect(onGlass(at(paint))).toBe(false)
    // A rifle's hole in each: broken glass in the one, a hole in the paint of the other.
    marks.mark(1, root, at(glass), 'hole', 0.4, false, 1, true)
    marks.mark(1, root, at(paint), 'hole', 0.4, false, 1, true)
    expect(added[0]!.style).toBe(SCAR_CRACK)
    expect(added[1]!.style & SCAR_CRACK).toBe(0)
    expect(added[0]!.radius).toBeGreaterThan(added[1]!.radius)
    expect(marks.vents(1)).toHaveLength(1)
  })
})
