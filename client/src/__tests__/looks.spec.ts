import { describe, expect, it } from 'vitest'
import { SCAR_BLOOD, SCAR_CRACK, SCAR_DENT, SCAR_GOUGE, SCAR_HOLE, SCAR_HOT, SCAR_SOOT } from '@ragnarok/engine'
import { HULL, SPIN, UNDERFOOT, enclosedSeat, followSpeed, hullHit, propOf, propSpeed, rotorOf, rotorSpeed, sootCalibre } from '@/render/looks'
import { groundOf } from '@/sim/groundsound'
import { surfaceWetness } from '@/sim/surface'
import { KIND_AMV, KIND_JEEP, KIND_LOITER, KIND_PLANE, KIND_RAFT, KIND_SUBMARINE, KIND_TANK, KIND_VOLVO_240, MARK_GLANCE, MARK_HEAVY, MARK_PIERCED, MARK_VITAL } from '@/net/codec'

// What `crates/looks` says and the browser keeps in its own code is held to the cases the Rust writes
// into `looks.generated.json`.

describe('the ground as it is heard', () => {
  it('is what looks::ground says for every kind of ground, in winter and with the lakes frozen', () => {
    for (const [surface, winter, iced, ground] of UNDERFOOT.groundChecks as [number, boolean, boolean, string][]) {
      expect(groundOf(surface, winter, iced), `${surface} winter ${winter} iced ${iced}`).toBe(ground)
    }
    expect(UNDERFOOT.groundChecks.length).toBeGreaterThan(30)
  })

  it('is as wet as looks::ground says', () => {
    for (const [surface, wetness] of UNDERFOOT.wetChecks as [number, number][]) expect(surfaceWetness(surface), `${surface}`).toBeCloseTo(wetness, 6)
  })
})

describe('the marks on armour', () => {
  it("have the scar bits the engine's shader reads", () => {
    expect(HULL.scarBits).toEqual({ dent: SCAR_DENT, hole: SCAR_HOLE, gouge: SCAR_GOUGE, soot: SCAR_SOOT, hot: SCAR_HOT, crack: SCAR_CRACK, blood: SCAR_BLOOD })
  })

  it("are a shell's big hole, a bullet's chip, whatever a round hurt inside", () => {
    const shell = hullHit(MARK_PIERCED | MARK_VITAL)
    expect([shell.met, shell.look, shell.big, shell.calibre, shell.strength]).toEqual(['hole', 'hole', true, 1.2, 1])
    expect(hullHit(MARK_GLANCE).look).toBe('chip')
    expect(hullHit(MARK_GLANCE | MARK_HEAVY).look).toBe('glance')
    expect(hullHit(MARK_GLANCE).jolt).toBe(0)
  })
})

describe("a blast's soot on armour", () => {
  it('is as big as looks::hull::soot says, by the root of the vehicle\'s size', () => {
    for (const [radius, share, size, soot] of HULL.soot.checks) expect(sootCalibre(radius, share) * Math.sqrt(size), `${radius} ${share} ${size}`).toBeCloseTo(soot, 5)
  })
})

describe('rotors, propellers and screws', () => {
  it("turn a helicopter's rotors as looks::spin says", () => {
    for (const [kind, share, piloted, speed] of SPIN.rotorChecks as [number, number | null, boolean, number][]) {
      expect(rotorSpeed(rotorOf(kind), share, piloted), `${kind} ${share} ${piloted}`).toBeCloseTo(speed, 5)
    }
  })

  it("turn each kind's propeller or screw by its own rule, not all by the plane's", () => {
    for (const [kind, piloted, cut, ground, speed] of SPIN.propChecks as [number, boolean, boolean, number, number][]) {
      expect(propSpeed(propOf(kind), piloted, cut, ground), `${kind} ${piloted} ${cut} ${ground}`).toBeCloseTo(speed, 4)
    }
    const kinds = new Set((SPIN.propChecks as [number][]).map(([kind]) => kind))
    expect([KIND_PLANE, KIND_SUBMARINE, KIND_RAFT, KIND_LOITER].every((kind) => kinds.has(kind))).toBe(true)
    expect(propSpeed(propOf(KIND_SUBMARINE), true, false, 0)).toBe(9)
  })

  it('follow the speed they are told at their rates', () => {
    for (const [drawn, told, up, down, dt, speed] of SPIN.followChecks as [number, number, number, number, number, number][]) expect(followSpeed(drawn, told, up, down, dt), `${drawn} ${told} ${dt}`).toBeCloseTo(speed, 4)
  })
})

describe('closed seats', () => {
  it("muffle a saloon's passengers but not a jeep's crew or a tank's roof gunner", () => {
    expect([0, 1, 4].every((seat) => enclosedSeat(KIND_VOLVO_240, seat))).toBe(true)
    expect(enclosedSeat(KIND_JEEP, 0)).toBe(false)
    expect([enclosedSeat(KIND_TANK, 0), enclosedSeat(KIND_TANK, 1), enclosedSeat(KIND_TANK, 2)]).toEqual([true, true, false])
    expect([enclosedSeat(KIND_AMV, 0), enclosedSeat(KIND_AMV, 1), enclosedSeat(KIND_AMV, 2)]).toEqual([true, false, true])
  })
})
