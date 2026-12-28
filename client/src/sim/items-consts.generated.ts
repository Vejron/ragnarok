// GENERATED from crates/shared/src/items.rs by scripts/gen-consts.ts. Do not edit:
// change the Rust and run `npm run gen:consts`.

/** Slots in the hotbar. A player picks one with the `slot` field of their input. */
export const HOTBAR_SLOTS = 5

/** `ItemSlot::0` on the wire and in ground pickups. Zero is an empty slot. */
export const ITEM_NONE = 0
export const ITEM_REVOLVER = 1
export const ITEM_AK5 = 2
export const ITEM_GRENADE = 3
export const ITEM_BANDAGE = 4
export const ITEM_SNIPER = 5

/** Dropped by a rooster, never scattered. Heals to full. */
export const ITEM_GOLDEN_EGG = 6
export const ITEM_SHOTGUN = 7

/** An FPV drone: launched from the hand and flown in its owner's place until it blows up. */
export const ITEM_DRONE = 8

/** A loitering drone: launched high above and behind its owner, and flown into a target. */
export const ITEM_LOITER = 9

/** A flare gun: one shot sends a flare up that hangs under a parachute, lighting the ground below. */
export const ITEM_FLARE = 10

/**
 * Bricks: fire puts a cube where the crosshair is, aim and fire digs one out (`crate::construct`).
 * Never used up.
 */
export const ITEM_BRICKS = 11

/**
 * A Carl Gustaf recoilless rifle, over the shoulder: each shot is a rocket (`PROJECTILE_ROCKET`), and
 * it goes when the last of its `stack` is fired. Aim held looks down its sight.
 */
export const ITEM_CARL_GUSTAF = 12

/**
 * An anti-tank rifle: one hard-cored round at a time, which goes through a tank's sides, turret sides
 * and rear (not its front), a Strv S's sides and casemate, or a Pak's shield (`crate::armor`).
 */
export const ITEM_AT_RIFLE = 13

/**
 * Golf clubs: hold fire to charge a swing, let go to hit the ball at your feet (`crate::consts::GOLF_*`).
 * The driver sends it far, and higher with aim held; the putter rolls it along the green.
 */
export const ITEM_DRIVER = 14
export const ITEM_PUTTER = 15

/**
 * Disc golf discs: thrown on the golf swing's meter (`crate::disc_golf`), and never used up: the disc
 * lies where it lands, and its thrower's next throw is made from there. The driver flies far, turning
 * and fading; the putter flies short and straight, for the basket.
 */
export const ITEM_DISC_DRIVER = 16
export const ITEM_DISC_PUTTER = 17

/** A Mauser K98, a bolt-action rifle with plain sights: a round a second, twelve to its magazine. */
export const ITEM_K98 = 18

/** One past the largest item id. */
export const ITEM_COUNT = 19

/** The input's `slot` with nothing in hand: the gun is slung, the hands are free. */
export const SLOT_NONE = 255

/** What a soldier carries, a slot each, unless their player chose otherwise (`can_start_with`). */
export const STANDARD_LOADOUT = [ITEM_AK5, ITEM_SNIPER, ITEM_FLARE, ITEM_DRONE, ITEM_BRICKS] as const

/** Grenades: thrown along the look direction, they fall, bounce, and burst when the fuse runs out. */
export const GRENADE_SPEED = 21.0
export const GRENADE_BLAST_RADIUS = 5.0
export const GRENADE_DAMAGE = 100.0
export const GRENADE_KNOCK = 12.0

/** How much of its speed a grenade keeps when it bounces. */
export const GRENADE_BOUNCE = 0.4

/**
 * A throw is aimed this far above the look direction, radians, so it arcs, and starts this far
 * in front of the eye, metres.
 */
export const GRENADE_LOFT = 0.15
export const GRENADE_MUZZLE = 0.6

/**
 * The fastest a grenade leaves a hand that throws it (a headset's, `ClientAim::speed`), m/s: a
 * little more than a throw along the look, for an arm swung hard.
 */
export const GRENADE_THROW_MAX = 26.0

/** Collision radius of a grenade, metres. */
export const GRENADE_RADIUS = 0.1

/** Grenades in flight at once, which bounds the projectile list: no other projectile counts towards it. */
export const MAX_GRENADES = 16

/**
 * Flares: fired `FLARE_LOFT` radians above the look direction at `FLARE_SPEED` (the on-foot look
 * only reaches 0.6 up, and a flare wants to go high), they climb under gravity. Once falling their
 * parachute opens: the sink eases to `FLARE_SINK` and the sideways drift dies away at `FLARE_DRAG`
 * a second. They stop on whatever they meet and burn out `FLARE_BURN_TICKS` after firing, which
 * for a steep shot is still in the air.
 */
export const FLARE_SPEED = 55.0
export const FLARE_SINK = 2.5
export const FLARE_DRAG = 1.5
export const FLARE_LOFT = 0.6

/** It leaves this far in front of the eye, metres, and is this big for collision. */
export const FLARE_MUZZLE = 0.6
export const FLARE_RADIUS = 0.1

/** Flares burning at once. They burn long, so they get their own bound on top of the grenades'. */
export const MAX_FLARES = 8
export const DRONE_RANGE = 400.0
export const DRONE_LAUNCH_AHEAD = 1.0
export const DRONE_LAUNCH_UP = 0.5

/** What its charge does when it goes off: on fire, on a hard hit, or on the ground after the link is lost. */
export const DRONE_BLAST_RADIUS = 4.0
export const DRONE_DAMAGE = 120.0
export const DRONE_KNOCK = 10.0

/** The crater (radius, depth, metres) its charge digs on the ground, and its pop's. */
export const DRONE_CRATER = [3.2, 0.3] as const
export const DRONE_POP_CRATER = [1.2, 0.15] as const

/** Shot down, it only pops. */
export const DRONE_POP_RADIUS = 1.5
export const DRONE_POP_DAMAGE = 20.0

/** A contact that takes this much speed (m/s) out of a flown drone sets it off; a falling one goes off on any. */
export const DRONE_IMPACT_DV = 4.0

/** A drone this close (metres) to the axis of a soldier's capsule sets itself off. */
export const DRONE_PROXIMITY = 0.7
export const LOITER_RANGE = 600.0
export const LOITER_LAUNCH_BACK = 50.0
export const LOITER_LAUNCH_UP = 100.0

/** Its warhead. */
export const LOITER_BLAST_RADIUS = 12.0
export const LOITER_DAMAGE = 300.0
export const LOITER_KNOCK = 25.0

/** The crater (radius, depth, metres) its warhead digs on the ground, and its pop's. */
export const LOITER_CRATER = [9.6, 0.8] as const
export const LOITER_POP_CRATER = [3.2, 0.3] as const

/** Shot down, its warhead only partly goes off. */
export const LOITER_POP_RADIUS = 4.0
export const LOITER_POP_DAMAGE = 60.0
export const LOITER_IMPACT_DV = 4.0
export const LOITER_PROXIMITY = 2.0

/** Ground pickups. A player in `PICKUP_RADIUS` of one who presses use takes it. */
export const PICKUP_RADIUS = 2.0

/** Most pickups one snapshot lists: they are static, so the rest arrive as the player nears them. */
export const MAX_PICKUPS_PER_SNAPSHOT = 24
