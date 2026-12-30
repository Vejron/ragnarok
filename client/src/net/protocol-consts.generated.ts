// GENERATED from crates/shared/src/protocol.rs by scripts/gen-consts.ts. Do not edit:
// change the Rust and run `npm run gen:consts`.

/** Client → server tags. */
export const C_INPUT = 0
export const C_PING = 1

/** Voice signaling, sent on a client-opened reliable stream rather than as a datagram. */
export const C_RTC = 2

/** Where a Titan's pilot wants its fists (`ClientHands`). */
export const C_HANDS = 3

/** The page is closing its session (`Bye`). */
export const C_BYE = 4

/** A tap on the delivery phone (`Phone`). */
export const C_PHONE = 5

/** Where a player in a headset holds their gun (`ClientAim`). */
export const C_AIM = 6

/** Server → client tags. */
export const S_WELCOME = 0
export const S_SNAPSHOT = 1
export const S_PONG = 2
export const S_LEAVE = 3
export const S_KILL = 4
export const S_SCORES = 5
export const S_DESTROYED = 6
export const S_DAMAGED = 7
export const S_HIT = 8
export const S_RTC = 9
export const S_CARVED = 10
export const S_PROFILES = 11
export const S_NOTICE = 12
export const S_BUILT = 13
export const S_CRATERED = 14
export const S_DUG = 15
export const S_ARMOR = 16
export const S_MARKS = 17
export const S_BACKPACK = 18
export const S_GATES = 19
export const S_JOBS = 20
export const S_DELIVERED = 21
export const S_HEALED = 22
export const S_REGROWN = 23
export const S_WASHED = 24
export const S_ORDERED = 25
export const S_SOLD = 26
export const S_FRONT = 27
export const S_PROMOTED = 28
export const S_TOLL = 29
export const S_EARNED = 30

/**
 * `Hit` roles: whose feedback it is.
 * You hurt something.
 */
export const HIT_DEALT = 0

/** Something hurt you (or the vehicle you sit in). */
export const HIT_TAKEN = 1

/** `Hit` kinds: what took the damage. */
export const HIT_BODY = 0
export const HIT_VEHICLE = 1

/** A soldier or rooster that this hit finished. */
export const HIT_KILL = 2
export const HIT_ROOSTER = 3
export const HIT_DEER = 4

/** `Destroyed` entry kinds: what part of the static world fell. */
export const OBJ_TREE = 0
export const OBJ_BUILDING = 1

/** A piece of a fence or wall (`shared::world::line_pieces`). */
export const OBJ_LINE = 2

/** A tombstone (`shared::world::Grave`). */
export const OBJ_GRAVE = 3

/** `replicated::Flags::flags` bits. */
export const FLAG_GROUNDED = 1 << 0

/** Dead and waiting to respawn: lying where they fell, and neither hit nor hurt by anything. */
export const FLAG_DEAD = 1 << 1

/** Holding crouch, so other clients can pose them low. */
export const FLAG_CROUCHING = 1 << 2

/**
 * A soldier holds aim with a gun in hand, so other clients draw it brought up to the eye
 * (PEOPLE.md#gun-handling).
 */
export const FLAG_AIMING = 1 << 3

/**
 * A soldier is reloading the gun in hand, so other clients play the reload from when the bit comes on,
 * over the gun's `reload_ticks` (PEOPLE.md#gun-handling).
 */
export const FLAG_RELOADING = 1 << 4

/** A rooster is mid-crow, so clients play its crow animation and sound. */
export const FLAG_CROWING = 1 << 7

/** A deer has its head down grazing. The rooster's crowing bit: no creature does both. */
export const FLAG_GRAZING = FLAG_CROWING

/**
 * A zombie is clawing at someone, from its wind-up to the blow. The rooster's crowing bit: a
 * soldier never sets it.
 */
export const FLAG_CLAWING = FLAG_CROWING

/**
 * A vehicle's lamps are on (headlights, or a helicopter's or a Titan's searchlight). The grounded
 * bit: a vehicle sends nothing else in its flags.
 */
export const FLAG_LAMP = FLAG_GROUNDED

/**
 * A vehicle's siren and the beacons of its light bar are on (a police car's or an ambulance's). The
 * dead bit: a vehicle is wrecked by its health, never by this, and only a vehicle sends it.
 */
export const FLAG_SIREN = FLAG_DEAD

/**
 * A vehicle has gone up (its last blast, after it burnt with its health gone), and is now a burnt-out
 * wreck: clients char its paint only from then. The crouching bit: a vehicle never crouches.
 */
export const FLAG_WRECKED = FLAG_CROUCHING

/**
 * Weapons, as named in shot and kill events.
 * The AK5, and what an unarmed death (out of the world) is credited to.
 */
export const WEAPON_RIFLE = 0
export const WEAPON_SHELL = 1
export const WEAPON_ROCKET = 2

/** A vehicle going up. Only ever the weapon of a shot event or a kill. */
export const WEAPON_WRECK = 3
export const WEAPON_REVOLVER = 4
export const WEAPON_GRENADE = 5

/** The helicopter's nose autocannon: a shell's burst, smaller. */
export const WEAPON_AUTOCANNON = 6
export const WEAPON_SNIPER = 7

/** Shot events only, never a kill: vehicle `shooter` crashed into something at `x, y, z`. */
export const WEAPON_CRASH = 8

/** Shot events only: vehicle `shooter` is scraping along something at `x, y, z`, throwing sparks. */
export const WEAPON_SCRAPE = 9

/**
 * A plane's machine guns, forward or rear. Shot events only for a round that hit something: the
 * client draws every round's tracer itself, from the gun's shot counter.
 */
export const WEAPON_MG = 10
export const WEAPON_BOMB = 11

/** A vehicle running a soldier down. Only ever the weapon of a kill. */
export const WEAPON_ROADKILL = 12

/** Ten pellets in one pull; this event is the first of them (muzzle flash and sound) and marks where it ended. */
export const WEAPON_SHOTGUN = 13

/** Each further pellet of a multi-ray pull: only where it landed is drawn. */
export const WEAPON_PELLET = 14

/**
 * A flying bullet ended here (hit something, or the ground). Its shot event's `shooter` is the
 * bullet's id, as in `BulletSpawn`, not a player.
 */
export const WEAPON_BULLET = 15

/** Shot events only: a shot glanced off vehicle `shooter` at `x, y, z`, for a spark and a ping. */
export const WEAPON_RICOCHET = 16

/** Shot events only: the turret of tank `shooter` was shot off at `x, y, z`. */
export const WEAPON_TURRET = 17

/** A mortar bomb going off. */
export const WEAPON_MORTAR = 18

/** An FPV drone's charge going off; a shot-down one's pop too. */
export const WEAPON_DRONE = 19

/** A hen's egg going off. */
export const WEAPON_EGG = 20

/** A loitering drone's warhead going off. */
export const WEAPON_LOITER = 21

/** Shot events only: a flare gun fired from `shooter`'s hand, at `x, y, z`. */
export const WEAPON_FLARE = 22

/** Falling masonry: cells of a building that lost their hold, landing on someone. Only ever the weapon of a kill. */
export const WEAPON_RUBBLE = 23

/**
 * Shot events only: a Carl Gustaf fired from `shooter`'s shoulder, its rocket leaving at `x, y, z`.
 * What the rocket does is `WEAPON_ROCKET`'s.
 */
export const WEAPON_LAUNCHER = 24

/** Running out of air under water. Only ever the weapon of a kill, with no killer. */
export const WEAPON_DROWN = 25

/** An armour-piercing shell's small burst (`PROJECTILE_SHELL`); `WEAPON_SHELL` is high explosive's. */
export const WEAPON_AP = 27

/** A tupp's laser eyes: sent for every burn, hit or miss, from `shooter`, the vehicle, ending at `x, y, z`. */
export const WEAPON_LASER = 28

/** Shot events only: a round ended in open water at `x, y, z`, the surface there: a splash. */
export const WEAPON_SPLASH = 30

/** Shot events only: `shooter` swung a golf club, its head at `x, y, z`; at a ball, it is struck. */
export const WEAPON_GOLF = 31

/** Shot events only: a golf ball dropped into the cup at `x, y, z`. `shooter` is who struck it last. */
export const WEAPON_CUP = 32

/** Shot events only: a round went through a window's glass at `x, y, z`, for every client to break that pane. */
export const WEAPON_GLASS = 33

/** A zombie's claws. */
export const WEAPON_CLAW = 34

/** A submarine's guided missile going off (`KIND_MISSILE`). */
export const WEAPON_MISSILE = 35

/** A Titan's fist or foot (`KIND_TITAN`): punched, thrown or stepped on. */
export const WEAPON_TITAN = 36

/** A Titan's rotary cannon's heavy round bursting (`PROJECTILE_ROTARY`). */
export const WEAPON_ROTARY = 37

/** Shot events only: `shooter` threw a disc golf disc, which left their hand at `x, y, z`. */
export const WEAPON_DISC = 38

/**
 * Shot events only: a disc met a basket's chains, the middle of them at `x, y, z`, flying along
 * `yaw` and `dip`: caught, or too fast and through them. `shooter` is who threw it.
 */
export const WEAPON_BASKET = 39

/**
 * An Ion's green blaster bolt (`KIND_ION`): flown as a mounted gun's round, and announced from
 * `shooter`, the fighter, where it strikes something.
 */
export const WEAPON_BLASTER = 40

/** An Anvil's torpedo (`PROJECTILE_TORPEDO`) bursting. */
export const WEAPON_TORPEDO = 41

/**
 * An ape's two hands pulling a limb or the head off a soldier (APE.md). Only ever the weapon of a kill
 * or of a hit.
 */
export const WEAPON_TEAR = 42

/** A HIMARS's guided rocket going off (`KIND_GMLRS`). */
export const WEAPON_GMLRS = 43

/**
 * A Titan going through a wall (TITAN.md): masonry breaking there. The shooter is the Titan. Never the weapon of
 * a kill.
 */
export const WEAPON_SMASH = 44
export const WEAPON_K98 = 45

/** Hitting the ground too fast. Only ever the weapon of a kill or of a hurt, with no killer. */
export const WEAPON_FALL = 46

/**
 * `ClientHands::flags` and `replicated::Titan::flags` bits: a hand is closed (it holds what it closes
 * on), and a hand is being moved by its pilot (otherwise it hangs).
 */
export const HANDS_GRIP_LEFT = 1 << 0
export const HANDS_GRIP_RIGHT = 1 << 1
export const HANDS_REACH_LEFT = 1 << 2
export const HANDS_REACH_RIGHT = 1 << 3

/** `replicated::Titan::flags` only: the hand holds something (a soldier or a vehicle). */
export const HANDS_FULL_LEFT = 1 << 4
export const HANDS_FULL_RIGHT = 1 << 5

/** `replicated::Limbs::lost` bits: the limbs a dead soldier lies without. */
export const LIMB_ARM_L = 1 << 0
export const LIMB_ARM_R = 1 << 1
export const LIMB_LEG_L = 1 << 2
export const LIMB_LEG_R = 1 << 3

/** `replicated::Gripped`: a hand of the ape that holds nothing of the soldier. */
export const GRIP_NONE = 0xFF

/**
 * `replicated::Struck::part` and `Hit::part`: where a soldier was hit. The low bits (`PART_REGION`) say which region
 * of the body, for the flinch and the blood: the torso, the head, or a limb by its `LIMB_*` bit. The bits above them
 * say what in there a round went through (`shared::anatomy`), if anything worth telling.
 */
export const PART_TORSO = 0
export const PART_HEAD = 16
export const PART_REGION = 31
export const PART_FACE = 48
export const PART_BRAIN = 80
export const PART_NECK = 112
export const PART_HEART = 32
export const PART_LUNGS = 64
export const PART_LIVER = 96
export const PART_GUT = 128

/**
 * `HullMark::style`: what a round left where it met a vehicle's armour.
 * It glanced off: sparks and a ping, and no mark.
 */
export const MARK_GLANCE = 0

/** The plate stopped it: a scuff. */
export const MARK_SCUFF = 1

/** A bullet through a slit or a thin plate: a small hole. */
export const MARK_HOLE = 2

/** A shell through the plate: a big hole, and fragments. */
export const MARK_PIERCED = 3

/**
 * Set on a hole's style when the round that made it hurt a part inside (the engine, the fuel): the
 * hole the smoke and fire come out of.
 */
export const MARK_VITAL = 1 << 7

/**
 * Set on a glance's or a scuff's style when the round was a shell or a cannon's (`SPALL_CALIBRE` or
 * more), not a bullet: a dent and a scorch worth keeping, where a bullet's is a chip in the paint.
 */
export const MARK_HEAVY = 1 << 6

/** `Armor::result`: what a vehicle's armour made of a round. */
export const ARMOR_RICOCHET = 0
export const ARMOR_BLOCKED = 1
export const ARMOR_PIERCED = 2

/** Through a slit or a visor, not a plate. */
export const ARMOR_SLIT = 3

/** How a soldier died, as sent in a `Kill`, so every client can stage the death to match. */
export const DEATH_BODY = 0
export const DEATH_HEAD = 1
export const DEATH_BLAST = 2
export const DEATH_ROADKILL = 3

/** A blast far past what was left to take: the body bursts. */
export const DEATH_OVERKILL = 4

/** Bled out where they lay, passed out (BOTS.md#wounded-and-giving-in): nothing throws the body. */
export const DEATH_BLED = 5

/** `replicated::Projectile` kinds. */
export const PROJECTILE_ROCKET = 0
export const PROJECTILE_GRENADE = 1
export const PROJECTILE_SHELL = 2

/** An autocannon round: flies like a shell, bursts smaller. */
export const PROJECTILE_CANNON = 3

/** A sniper round: fast and nearly flat, it hurts whoever it meets and does not burst. */
export const PROJECTILE_BULLET = 4

/** A bomb dropped from a plane: it falls from the plane's speed and bursts on the first thing it meets. */
export const PROJECTILE_BOMB = 5

/** A mortar bomb: a high lob that falls steeply and bursts on the first thing it meets. */
export const PROJECTILE_MORTAR = 6

/** A hen's egg: it falls and bounces like a grenade and bursts when its fuse runs out, or at once when it lands hard. */
export const PROJECTILE_EGG = 7

/**
 * A flare: it climbs, then hangs under its parachute, burning brightly as it drifts down, and burns
 * out where it lies. It hurts nobody.
 */
export const PROJECTILE_FLARE = 8

/**
 * A tank gun's high-explosive shell: flies as `PROJECTILE_SHELL` does (which is armour-piercing), and
 * bursts much bigger, but goes through little armour.
 */
export const PROJECTILE_HE = 9

/**
 * A golf ball: it flies, bounces and rolls, rests where it stops, and is struck by a club
 * (`Golf`). It hurts nobody and never bursts.
 */
export const PROJECTILE_GOLF_BALL = 11

/**
 * An autocannon's armour-piercing round: flies as `PROJECTILE_CANNON` does, goes through light armour
 * and bursts small behind it.
 */
export const PROJECTILE_CANNON_AP = 12

/**
 * A Titan's rotary cannon's heavy round: a shell as big as a mortar bomb, fired flat, that bursts
 * on what it meets, smaller than a mortar bomb.
 */
export const PROJECTILE_ROTARY = 13

/** A mortar carrier's bomb (`KIND_AMV`): lobbed as `PROJECTILE_MORTAR` is, and bursting a little smaller. */
export const PROJECTILE_AMV_BOMB = 14

/**
 * A disc golf driver in the air or lying where it landed (`DiscGolf`): it glides, turns and fades,
 * skids to a stop, and hurts nobody.
 */
export const PROJECTILE_DISC_DRIVER = 15

/** A disc golf putter: as the driver, but it flies short and straight. */
export const PROJECTILE_DISC_PUTTER = 16

/**
 * A smoke canister from a tank's dischargers: it is thrown, comes to rest where it lands and smokes
 * there for `SMOKE_TICKS`, hiding what is behind its cloud from bots. It hurts nobody.
 */
export const PROJECTILE_SMOKE = 17

/**
 * An Anvil's torpedo: a glowing charge that leaves its tube slowly and speeds up under its own drive,
 * flies straight without falling, and goes off as a shaped charge on what it meets, through any armour.
 */
export const PROJECTILE_TORPEDO = 18

/**
 * Indices into a vehicle's damage: the four sides of the body, then the wheels front left,
 * front right, rear left, rear right (a helicopter's wheels are never hurt, and a tracked kind's have
 * `DAMAGE_WHEELS_OFF`).
 */
export const DAMAGE_FRONT = 0
export const DAMAGE_REAR = 1
export const DAMAGE_LEFT = 2
export const DAMAGE_RIGHT = 3
export const DAMAGE_WHEELS = 4

/** A tank's slot 4: `TURRET_GONE` once the turret has been shot off. */
export const DAMAGE_TURRET = 4
export const TURRET_GONE = 255

/**
 * Slots 5 and 6 of a tracked kind: which road wheels have been shot off under its left track and its
 * right, a bit each, the front one lowest (`armor::Module::wheels`). None is off while its track is on.
 */
export const DAMAGE_WHEELS_OFF = 5

/**
 * Slots 8 and 9, after a car's wheels: the state of each of a vehicle's parts, engine to fuel, two
 * bits each (`armor::pack`).
 */
export const DAMAGE_PARTS = 8

/** Slot 10: `BURNING` while its fuel is on fire. */
export const DAMAGE_FIRE = 10

/** Slots in a vehicle's damage. */
export const DAMAGE_SLOTS = 11
export const BURNING = 1

/** A wheel damaged this much has come off. */
export const WHEEL_GONE = 255

/** `replicated::Turret::flags`: a field mortar is hitched to a car, so it is drawn folded up for travel. */
export const TURRET_STOWED = 1

/**
 * `replicated::Turret::flags`: the gun has its second kind of round loaded (`Fire::Shell::alt`), a
 * tank gun's high explosive.
 */
export const TURRET_ALT = 1 << 1

/** `Turret`'s flags: a beam is charging (`Fire::Beam`), and it is burning. */
export const TURRET_CHARGING = 1 << 2
export const TURRET_BEAM = 1 << 3

/** `replicated::Turret::flags`: a machine gun on a mount has overheated and jammed (`MountDef::heat`). */
export const TURRET_JAMMED = 1 << 4

/**
 * `replicated::Turret::flags`: a gun that is loaded all at once (`Refill::Reload`) has fired its last
 * round and is being loaded again.
 */
export const TURRET_EMPTY = 1 << 5

/** `replicated::Pintle::flags`: the gun is jammed. */
export const PINTLE_JAMMED = 1 << 0

/** `replicated::Sub::flags`: the submarine's periscope is raised, its weapons officer looking through it. */
export const SUB_MAST_UP = 1 << 0

/** `replicated::Arms::flags`: the blip switch is cutting the engine, and either set of guns is jammed. */
export const ARMS_CUT = 1 << 0
export const ARMS_JAMMED = 1 << 1
export const ARMS_REAR_JAMMED = 1 << 2

/** `replicated::Thrust::flags`: the rear (boost) nozzles and the lift (hop and hover) nozzles. */
export const THRUST_BOOST = 1 << 0
export const THRUST_LIFT = 1 << 1

/** A drone's: its pilot is still flying it, rather than it falling with the link lost. */
export const THRUST_LINKED = 1 << 2

/** A hen's: its wings are spread and still, holding its fall to a glide. */
export const THRUST_GLIDE = 1 << 3

/** A hen's: neither foot is on the ground. */
export const THRUST_AIR = 1 << 4

/**
 * A helicopter's (which sends its rotor's speed as `air`): the rotor is turning slower than
 * `HELI_LOW_ROTOR` of its governed speed with a pilot aboard, and its lift is going.
 */
export const THRUST_LOW_ROTOR = 1 << 5

/** A Skua robot's: the thrusters in its feet are slowing it from flying speed (`Jets::brake`). */
export const THRUST_BRAKE = 1 << 6

/**
 * `Notice` kinds: what a scenario is telling everyone.
 * A message, shown for a few seconds.
 */
export const NOTICE_SAY = 0

/** What to do now, shown until the next one; empty clears it. A joiner gets the current one. */
export const NOTICE_OBJECTIVE = 1

/** The scenario is over: won, or lost. It starts again a little later. */
export const NOTICE_WON = 2
export const NOTICE_LOST = 3

/**
 * What the reader's side of a front is about to do, and what the enemy is seen to do to it (GAME-MODES.md#the-front): each
 * shown for a few seconds, and heard.
 */
export const NOTICE_ORDER = 4
export const NOTICE_ALARM = 5

/**
 * `FrontOrder` kinds: an attack on a place of the enemy's, one to win a place back, help for one that is being
 * attacked, mortars that fire on one, a team with drones flown to one, and bombers.
 */
export const ORDER_ATTACK = 0
export const ORDER_COUNTER = 1
export const ORDER_HELP = 2
export const ORDER_SHELLING = 3
export const ORDER_DRONES = 4
export const ORDER_RAID = 5

/**
 * `FrontPlace::alarm` bits: the enemy is at the place in force and has been seen there, which only the side that holds it
 * is told; and bombers are on their way to this airfield, whose siren sounds.
 */
export const ALARM_ATTACK = 1 << 0
export const ALARM_BOMBERS = 1 << 1

/** `RTC_*` kinds: what an `Rtc` payload is. */
export const RTC_OFFER = 0
export const RTC_ANSWER = 1
export const RTC_ICE = 2

/**
 * Server → client only, with an empty `json`: `peer` is on the same voice channel as you. Sent to
 * both sides when a player joins a channel someone is already on, and never relayed from a client.
 */
export const RTC_JOIN = 3

/** Longest `Rtc` payload the server relays, bytes. A voice-only SDP is under 2 KiB. */
export const RTC_MAX_PAYLOAD = 8192
