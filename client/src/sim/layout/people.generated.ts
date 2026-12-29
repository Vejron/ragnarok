// GENERATED from crates/sim-wasm/src/people.rs by scripts/gen-consts.ts. Do not edit:
// change the Rust and run `npm run gen:consts`.

/** Added to an ape's key for its ragdoll (`apeFallen`, `doll`), so it is never a soldier's. */
export const APE = 0x40000000

/**
 * What is seen of a soldier, as the browser writes it before `update` (on foot) or `seat` (in a
 * seat): `SEEN` numbers, each where `seen` says, the frame's length, seconds, the last of them.
 */
export const SEEN = 20

/** Where the frame's length is in what is seen: the last of it. */
export const SEEN_DT = SEEN - 1

/** 0 on foot, 1 in a seat. */
export const SEEN_SEATED = 0

/**
 * On foot: x, y, z of its capsule's centre, metres; its yaw, radians; vx, vz and vy, m/s; 1 or 0
 * for grounded; its pitch, radians; then 1 or 0 for crouching, sliding, prone, the chute open, a
 * frame skipped for distance.
 */
export const SEEN_AT = 1
export const SEEN_YAW = 4
export const SEEN_VX = 5
export const SEEN_VZ = 6
export const SEEN_VY = 7
export const SEEN_GROUNDED = 8
export const SEEN_PITCH = 9
export const SEEN_CROUCHING = 10
export const SEEN_SLIDING = 11
export const SEEN_PRONE = 12
export const SEEN_CHUTE = 13
export const SEEN_SKIP = 14

/**
 * In a seat: x, y, z of its head, metres; the vehicle's turn x, y, z, w; its yaw and pitch,
 * radians; 1 or 0 for standing in the seat and for a frame skipped; 1 or 0 for a door, and the
 * door's step, side and spot x, y, z.
 */
export const SEEN_HEAD = 1
export const SEEN_ROTATION = 4
export const SEEN_SEAT_YAW = 8
export const SEEN_SEAT_PITCH = 9
export const SEEN_STANDING = 10
export const SEEN_SEAT_SKIP = 11
export const SEEN_DOOR = 12
export const SEEN_DOOR_STEP = 13
export const SEEN_DOOR_SIDE = 14
export const SEEN_DOOR_SPOT = 15

/**
 * Where the model stands from where the soldier is (its capsule's centre, or its head in a seat),
 * metres, x, y and z; then how it is turned, x, y, z, w.
 */
export const NEWS_OFFSET = 0
export const NEWS_ORIENTATION = 3

/** How far the item is up at the eye, and held ready, 0 to 1. */
export const NEWS_RAISED = 7
export const NEWS_READY = 8

/**
 * What is shown, 1 or 0 each: the item in hand, the magazine in the gun, a loose one, a club, a
 * disc, the skis, the poles, a pack and a parcel.
 */
export const NEWS_SHOWN = 9
export const NEWS_SHOWN_COUNT = 9

/** How high the pack's bottom is over the feet, and how far behind the parcel is, metres. */
export const NEWS_PACK_Y = 18
export const NEWS_PARCEL_Z = 19

/** 1 while only the forearms, the hands and what they hold are drawn. */
export const NEWS_ARMS_ONLY = 20

/**
 * For the skis and poles: the herringbone, the slope sensed, the crouch, the stride's phase, and
 * how much the double poling, the striding and the climbing clips count.
 */
export const NEWS_HERRING = 21
export const NEWS_SKI_RISE = 22
export const NEWS_CROUCH = 23
export const NEWS_PHASE = 24
export const NEWS_POLES = 25

/** How far through a reload, or -1 for none; seconds into getting up, or -1 for none. */
export const NEWS_RELOAD = 28
export const NEWS_RISING = 29

/** Seconds the last pose moved it on by. */
export const NEWS_DT = 30

/** How many ops are written for the bones (`opsPtr`). */
export const NEWS_OPS = 31

/**
 * How many feet came down, and their weights from `STEP` on; how many sounds of the gun, and
 * their codes (`Handling` in order, from 0) from `HANDLING` on.
 */
export const NEWS_STEPS = 32
export const NEWS_HANDLINGS = 33

/** How far the feet lowered the model this frame, metres (0 or less): added to its y after `OFFSET`. */
export const NEWS_LOWERED = 34
export const NEWS_STEP = 35

/** The most of each kept a frame. */
export const NEWS_MOST = 8
export const NEWS_HANDLING = NEWS_STEP + NEWS_MOST

/**
 * What a ragdoll does with it as it is posed: 0 nothing, 2 one moves it, 3 it lies dead as one
 * left it (`doll`'s answers).
 */
export const NEWS_HELD = NEWS_HANDLING + NEWS_MOST

/** 1 if the pose was made for its own bones (`localsPtr`), 0 if into the far crowd's skin. */
export const NEWS_BONES = NEWS_HELD + 1

/**
 * Of a body a ragdoll moves (`doll`): where its model stands, metres, x, y, z; how it is turned,
 * x, y, z, w; and where its pelvis is, the middle of the body, x, y, z.
 */
export const NEWS_DOLL_AT = NEWS_BONES + 1
export const NEWS_DOLL_TURN = NEWS_DOLL_AT + 3
export const NEWS_DOLL_PELVIS = NEWS_DOLL_TURN + 4

/**
 * The parachute over it (`client_core::figure::canopy`), whether it was posed or not: which part of the model is
 * drawn (a stage, or `HEAP`), or -1 for none; where, metres, x, y, z; how it is turned, x, y, z, w; and its size.
 */
export const NEWS_CANOPY = NEWS_DOLL_PELVIS + 3
export const NEWS_CANOPY_AT = NEWS_CANOPY + 1
export const NEWS_CANOPY_TURN = NEWS_CANOPY_AT + 3
export const NEWS_CANOPY_SCALE = NEWS_CANOPY_TURN + 4
export const NEWS_LEN = NEWS_CANOPY_SCALE + 1

/** The most ops written for a soldier's bones a frame (`far::OP` numbers each). */
export const MOST_OPS = 96
