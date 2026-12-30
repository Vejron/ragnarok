//! Wire protocol: MessagePack arrays with a leading tag byte. Field names are never sent.
//!
//! The structs have named fields for the code's sake, but `rmp_serde::to_vec` writes a struct as an
//! array of its fields in declaration order, so **the order of the fields is the wire format**:
//! never reorder or insert one without bumping `PROTOCOL_VERSION`.
//!
//! Every message is listed once, in the `messages!` invocation below. The client's codec is generated
//! from it (`client/src/net/messages.generated.ts`, refreshed with `UPDATE_PARITY=1 cargo test -p
//! shared`), with the bytes of every message as Rust encodes them (`messages.fixture.json`), so a new
//! message is one entry there. See NETWORKING.md for the full table.

use crate::replicated::Update;
use serde::{Deserialize, Serialize};

/// Client → server tags.
pub const C_INPUT: u8 = 0;
pub const C_PING: u8 = 1;
/// Voice signaling, sent on a client-opened reliable stream rather than as a datagram.
pub const C_RTC: u8 = 2;
/// Where a Titan's pilot wants its fists (`ClientHands`).
pub const C_HANDS: u8 = 3;
/// The page is closing its session (`Bye`).
pub const C_BYE: u8 = 4;
/// A tap on the delivery phone (`Phone`).
pub const C_PHONE: u8 = 5;
/// Where a player in a headset holds their gun (`ClientAim`).
pub const C_AIM: u8 = 6;

/// Server → client tags.
pub const S_WELCOME: u8 = 0;
pub const S_SNAPSHOT: u8 = 1;
pub const S_PONG: u8 = 2;
pub const S_LEAVE: u8 = 3;
pub const S_KILL: u8 = 4;
pub const S_SCORES: u8 = 5;
pub const S_DESTROYED: u8 = 6;
pub const S_DAMAGED: u8 = 7;
pub const S_HIT: u8 = 8;
pub const S_RTC: u8 = 9;
pub const S_CARVED: u8 = 10;
pub const S_PROFILES: u8 = 11;
pub const S_NOTICE: u8 = 12;
pub const S_BUILT: u8 = 13;
pub const S_CRATERED: u8 = 14;
pub const S_DUG: u8 = 15;
pub const S_ARMOR: u8 = 16;
pub const S_MARKS: u8 = 17;
pub const S_BACKPACK: u8 = 18;
pub const S_GATES: u8 = 19;
pub const S_JOBS: u8 = 20;
pub const S_DELIVERED: u8 = 21;
pub const S_HEALED: u8 = 22;
pub const S_REGROWN: u8 = 23;
pub const S_WASHED: u8 = 24;
pub const S_ORDERED: u8 = 25;
pub const S_SOLD: u8 = 26;
pub const S_FRONT: u8 = 27;
pub const S_PROMOTED: u8 = 28;
pub const S_TOLL: u8 = 29;
pub const S_EARNED: u8 = 30;

/// `Hit` roles: whose feedback it is.
/// You hurt something.
pub const HIT_DEALT: u8 = 0;
/// Something hurt you (or the vehicle you sit in).
pub const HIT_TAKEN: u8 = 1;

/// `Hit` kinds: what took the damage.
pub const HIT_BODY: u8 = 0;
pub const HIT_VEHICLE: u8 = 1;
/// A soldier or rooster that this hit finished.
pub const HIT_KILL: u8 = 2;
pub const HIT_ROOSTER: u8 = 3;
pub const HIT_DEER: u8 = 4;

/// `Destroyed` entry kinds: what part of the static world fell.
pub const OBJ_TREE: u8 = 0;
pub const OBJ_BUILDING: u8 = 1;
/// A piece of a fence or wall (`shared::world::line_pieces`).
pub const OBJ_LINE: u8 = 2;
/// A tombstone (`shared::world::Grave`).
pub const OBJ_GRAVE: u8 = 3;

pub use crate::consts::{KIND_HIMARS, KIND_GMLRS, KIND_AIR_AMBULANCE, KIND_AMBULANCE, KIND_MEDIC, KIND_OFFICER, KIND_POLICE_CAR, KIND_HUEY, KIND_POLICE_VAN, KIND_AMV, KIND_ARMY_JEEP, KIND_BUS, KIND_BV206, KIND_CARGO_PLANE, KIND_CB90, KIND_COMMANDER, KIND_DEER, KIND_DRONE, KIND_EPA, KIND_SAAB_900, KIND_SAAB_9000, KIND_VOLVO_240, KIND_VOLVO_740, KIND_GTI, KIND_TRANSPORTER, KIND_KADETT, KIND_OMEGA, KIND_SIERRA, KIND_ESCORT, KIND_SKUA, KIND_SKUA_ROBOT, KIND_GOLF_CART, KIND_HELI, KIND_HEN, KIND_ION, KIND_ANVIL, KIND_JEEP, KIND_LOITER, KIND_MISSILE, KIND_MORTAR, KIND_PAK, KIND_PBV, KIND_PE2, KIND_PLANE, KIND_RAFT, KIND_ROADSTER, KIND_SCANNER, KIND_ROOSTER, KIND_SEAPLANE, KIND_SNOWMOBILE, KIND_SNOWRACER, KIND_SOLDIER, KIND_SPITFIRE, KIND_SPORTS, KIND_STAG, KIND_STRF, KIND_STRV, KIND_STRV122, KIND_SUBMARINE, KIND_TANK, KIND_RG32, KIND_TITAN, KIND_TUPP, KIND_WALKER, KIND_ZOMBIE};

/// Whether `kind` is a drone: flown from a remote seat by whoever launched it (see the `Drones` mechanic).
pub fn is_drone(kind: u8) -> bool {
    crate::vehicles::vehicle_def(kind).drone.is_some()
}

/// Health of a fresh vehicle of `kind`. Zero on the wire means wrecked.
pub fn vehicle_hp(kind: u8) -> u8 {
    crate::vehicles::vehicle_def(kind).hp
}

/// Seats in a vehicle of `kind`. Seat 0 is the driver (a helicopter's or a plane's pilot); seat 1 of a tank, a
/// helicopter or a plane is the gunner.
pub fn seat_count(kind: u8) -> usize {
    crate::vehicles::vehicle_def(kind).seats
}

/// `replicated::Flags::flags` bits.
pub const FLAG_GROUNDED: u8 = 1 << 0;
/// Dead and waiting to respawn: lying where they fell, and neither hit nor hurt by anything.
pub const FLAG_DEAD: u8 = 1 << 1;
/// Holding crouch, so other clients can pose them low.
pub const FLAG_CROUCHING: u8 = 1 << 2;
/// A soldier holds aim with a gun in hand, so other clients draw it brought up to the eye
/// (PEOPLE.md#gun-handling).
pub const FLAG_AIMING: u8 = 1 << 3;
/// A soldier is reloading the gun in hand, so other clients play the reload from when the bit comes on,
/// over the gun's `reload_ticks` (PEOPLE.md#gun-handling).
pub const FLAG_RELOADING: u8 = 1 << 4;
/// A rooster is mid-crow, so clients play its crow animation and sound.
pub const FLAG_CROWING: u8 = 1 << 7;
/// A deer has its head down grazing. The rooster's crowing bit: no creature does both.
pub const FLAG_GRAZING: u8 = FLAG_CROWING;
/// A zombie is clawing at someone, from its wind-up to the blow. The rooster's crowing bit: a
/// soldier never sets it.
pub const FLAG_CLAWING: u8 = FLAG_CROWING;
/// A vehicle's lamps are on (headlights, or a helicopter's or a Titan's searchlight). The grounded
/// bit: a vehicle sends nothing else in its flags.
pub const FLAG_LAMP: u8 = FLAG_GROUNDED;
/// A vehicle's siren and the beacons of its light bar are on (a police car's or an ambulance's). The
/// dead bit: a vehicle is wrecked by its health, never by this, and only a vehicle sends it.
pub const FLAG_SIREN: u8 = FLAG_DEAD;
/// A vehicle has gone up (its last blast, after it burnt with its health gone), and is now a burnt-out
/// wreck: clients char its paint only from then. The crouching bit: a vehicle never crouches.
pub const FLAG_WRECKED: u8 = FLAG_CROUCHING;

/// Weapons, as named in shot and kill events.
/// The AK5, and what an unarmed death (out of the world) is credited to.
pub const WEAPON_RIFLE: u8 = 0;
pub const WEAPON_SHELL: u8 = 1;
pub const WEAPON_ROCKET: u8 = 2;
/// A vehicle going up. Only ever the weapon of a shot event or a kill.
pub const WEAPON_WRECK: u8 = 3;
pub const WEAPON_REVOLVER: u8 = 4;
pub const WEAPON_GRENADE: u8 = 5;
/// The helicopter's nose autocannon: a shell's burst, smaller.
pub const WEAPON_AUTOCANNON: u8 = 6;
pub const WEAPON_SNIPER: u8 = 7;
/// Shot events only, never a kill: vehicle `shooter` crashed into something at `x, y, z`.
pub const WEAPON_CRASH: u8 = 8;
/// Shot events only: vehicle `shooter` is scraping along something at `x, y, z`, throwing sparks.
pub const WEAPON_SCRAPE: u8 = 9;
/// A plane's machine guns, forward or rear. Shot events only for a round that hit something: the
/// client draws every round's tracer itself, from the gun's shot counter.
pub const WEAPON_MG: u8 = 10;
pub const WEAPON_BOMB: u8 = 11;
/// A vehicle running a soldier down. Only ever the weapon of a kill.
pub const WEAPON_ROADKILL: u8 = 12;
/// Ten pellets in one pull; this event is the first of them (muzzle flash and sound) and marks where it ended.
pub const WEAPON_SHOTGUN: u8 = 13;
/// Each further pellet of a multi-ray pull: only where it landed is drawn.
pub const WEAPON_PELLET: u8 = 14;
/// A flying bullet ended here (hit something, or the ground). Its shot event's `shooter` is the
/// bullet's id, as in `BulletSpawn`, not a player.
pub const WEAPON_BULLET: u8 = 15;
/// Shot events only: a shot glanced off vehicle `shooter` at `x, y, z`, for a spark and a ping.
pub const WEAPON_RICOCHET: u8 = 16;
/// Shot events only: the turret of tank `shooter` was shot off at `x, y, z`.
pub const WEAPON_TURRET: u8 = 17;
/// A mortar bomb going off.
pub const WEAPON_MORTAR: u8 = 18;
/// An FPV drone's charge going off; a shot-down one's pop too.
pub const WEAPON_DRONE: u8 = 19;
/// A hen's egg going off.
pub const WEAPON_EGG: u8 = 20;
/// A loitering drone's warhead going off.
pub const WEAPON_LOITER: u8 = 21;
/// Shot events only: a flare gun fired from `shooter`'s hand, at `x, y, z`.
pub const WEAPON_FLARE: u8 = 22;
/// Falling masonry: cells of a building that lost their hold, landing on someone. Only ever the weapon of a kill.
pub const WEAPON_RUBBLE: u8 = 23;
/// Shot events only: a Carl Gustaf fired from `shooter`'s shoulder, its rocket leaving at `x, y, z`.
/// What the rocket does is `WEAPON_ROCKET`'s.
pub const WEAPON_LAUNCHER: u8 = 24;
/// Running out of air under water. Only ever the weapon of a kill, with no killer.
pub const WEAPON_DROWN: u8 = 25;
/// An armour-piercing shell's small burst (`PROJECTILE_SHELL`); `WEAPON_SHELL` is high explosive's.
pub const WEAPON_AP: u8 = 27;
/// A tupp's laser eyes: sent for every burn, hit or miss, from `shooter`, the vehicle, ending at `x, y, z`.
pub const WEAPON_LASER: u8 = 28;
/// Shot events only: a round ended in open water at `x, y, z`, the surface there: a splash.
pub const WEAPON_SPLASH: u8 = 30;
/// Shot events only: `shooter` swung a golf club, its head at `x, y, z`; at a ball, it is struck.
pub const WEAPON_GOLF: u8 = 31;
/// Shot events only: a golf ball dropped into the cup at `x, y, z`. `shooter` is who struck it last.
pub const WEAPON_CUP: u8 = 32;
/// Shot events only: a round went through a window's glass at `x, y, z`, for every client to break that pane.
pub const WEAPON_GLASS: u8 = 33;
/// A zombie's claws.
pub const WEAPON_CLAW: u8 = 34;
/// A submarine's guided missile going off (`KIND_MISSILE`).
pub const WEAPON_MISSILE: u8 = 35;
/// A Titan's fist or foot (`KIND_TITAN`): punched, thrown or stepped on.
pub const WEAPON_TITAN: u8 = 36;
/// A Titan's rotary cannon's heavy round bursting (`PROJECTILE_ROTARY`).
pub const WEAPON_ROTARY: u8 = 37;
/// Shot events only: `shooter` threw a disc golf disc, which left their hand at `x, y, z`.
pub const WEAPON_DISC: u8 = 38;
/// Shot events only: a disc met a basket's chains, the middle of them at `x, y, z`, flying along
/// `yaw` and `dip`: caught, or too fast and through them. `shooter` is who threw it.
pub const WEAPON_BASKET: u8 = 39;
/// An Ion's green blaster bolt (`KIND_ION`): flown as a mounted gun's round, and announced from
/// `shooter`, the fighter, where it strikes something.
pub const WEAPON_BLASTER: u8 = 40;
/// An Anvil's torpedo (`PROJECTILE_TORPEDO`) bursting.
pub const WEAPON_TORPEDO: u8 = 41;
/// An ape's two hands pulling a limb or the head off a soldier (APE.md). Only ever the weapon of a kill
/// or of a hit.
pub const WEAPON_TEAR: u8 = 42;
/// A HIMARS's guided rocket going off (`KIND_GMLRS`).
pub const WEAPON_GMLRS: u8 = 43;
/// A Titan going through a wall (TITAN.md): masonry breaking there. The shooter is the Titan. Never the weapon of
/// a kill.
pub const WEAPON_SMASH: u8 = 44;
pub const WEAPON_K98: u8 = 45;
/// Hitting the ground too fast. Only ever the weapon of a kill or of a hurt, with no killer.
pub const WEAPON_FALL: u8 = 46;

/// `ClientHands::flags` and `replicated::Titan::flags` bits: a hand is closed (it holds what it closes
/// on), and a hand is being moved by its pilot (otherwise it hangs).
pub const HANDS_GRIP_LEFT: u8 = 1 << 0;
pub const HANDS_GRIP_RIGHT: u8 = 1 << 1;
pub const HANDS_REACH_LEFT: u8 = 1 << 2;
pub const HANDS_REACH_RIGHT: u8 = 1 << 3;
/// `replicated::Titan::flags` only: the hand holds something (a soldier or a vehicle).
pub const HANDS_FULL_LEFT: u8 = 1 << 4;
pub const HANDS_FULL_RIGHT: u8 = 1 << 5;

/// `replicated::Limbs::lost` bits: the limbs a dead soldier lies without.
pub const LIMB_ARM_L: u8 = 1 << 0;
pub const LIMB_ARM_R: u8 = 1 << 1;
pub const LIMB_LEG_L: u8 = 1 << 2;
pub const LIMB_LEG_R: u8 = 1 << 3;
pub const LIMB_ARMS: u8 = LIMB_ARM_L | LIMB_ARM_R;
pub const LIMB_LEGS: u8 = LIMB_LEG_L | LIMB_LEG_R;
pub const LIMB_ALL: u8 = LIMB_ARMS | LIMB_LEGS;
/// `replicated::Gripped`: a hand of the ape that holds nothing of the soldier.
pub const GRIP_NONE: u8 = 0xFF;
/// `replicated::Struck::part` and `Hit::part`: where a soldier was hit. The low bits (`PART_REGION`) say which region
/// of the body, for the flinch and the blood: the torso, the head, or a limb by its `LIMB_*` bit. The bits above them
/// say what in there a round went through (`shared::anatomy`), if anything worth telling.
pub const PART_TORSO: u8 = 0;
pub const PART_HEAD: u8 = 16;
pub const PART_REGION: u8 = 31;
pub const PART_FACE: u8 = 48;
pub const PART_BRAIN: u8 = 80;
pub const PART_NECK: u8 = 112;
pub const PART_HEART: u8 = 32;
pub const PART_LUNGS: u8 = 64;
pub const PART_LIVER: u8 = 96;
pub const PART_GUT: u8 = 128;

/// `HullMark::style`: what a round left where it met a vehicle's armour.
/// It glanced off: sparks and a ping, and no mark.
pub const MARK_GLANCE: u8 = 0;
/// The plate stopped it: a scuff.
pub const MARK_SCUFF: u8 = 1;
/// A bullet through a slit or a thin plate: a small hole.
pub const MARK_HOLE: u8 = 2;
/// A shell through the plate: a big hole, and fragments.
pub const MARK_PIERCED: u8 = 3;
/// Set on a hole's style when the round that made it hurt a part inside (the engine, the fuel): the
/// hole the smoke and fire come out of.
pub const MARK_VITAL: u8 = 1 << 7;
/// Set on a glance's or a scuff's style when the round was a shell or a cannon's (`SPALL_CALIBRE` or
/// more), not a bullet: a dent and a scorch worth keeping, where a bullet's is a chip in the paint.
pub const MARK_HEAVY: u8 = 1 << 6;

/// `Armor::result`: what a vehicle's armour made of a round.
pub const ARMOR_RICOCHET: u8 = 0;
pub const ARMOR_BLOCKED: u8 = 1;
pub const ARMOR_PIERCED: u8 = 2;
/// Through a slit or a visor, not a plate.
pub const ARMOR_SLIT: u8 = 3;

/// How a soldier died, as sent in a `Kill`, so every client can stage the death to match.
pub const DEATH_BODY: u8 = 0;
pub const DEATH_HEAD: u8 = 1;
pub const DEATH_BLAST: u8 = 2;
pub const DEATH_ROADKILL: u8 = 3;
/// A blast far past what was left to take: the body bursts.
pub const DEATH_OVERKILL: u8 = 4;
/// Bled out where they lay, passed out (BOTS.md#wounded-and-giving-in): nothing throws the body.
pub const DEATH_BLED: u8 = 5;

/// `replicated::Projectile` kinds.
pub const PROJECTILE_ROCKET: u8 = 0;
pub const PROJECTILE_GRENADE: u8 = 1;
pub const PROJECTILE_SHELL: u8 = 2;
/// An autocannon round: flies like a shell, bursts smaller.
pub const PROJECTILE_CANNON: u8 = 3;
/// A sniper round: fast and nearly flat, it hurts whoever it meets and does not burst.
pub const PROJECTILE_BULLET: u8 = 4;
/// A bomb dropped from a plane: it falls from the plane's speed and bursts on the first thing it meets.
pub const PROJECTILE_BOMB: u8 = 5;
/// A mortar bomb: a high lob that falls steeply and bursts on the first thing it meets.
pub const PROJECTILE_MORTAR: u8 = 6;
/// A hen's egg: it falls and bounces like a grenade and bursts when its fuse runs out, or at once when it lands hard.
pub const PROJECTILE_EGG: u8 = 7;
/// A flare: it climbs, then hangs under its parachute, burning brightly as it drifts down, and burns
/// out where it lies. It hurts nobody.
pub const PROJECTILE_FLARE: u8 = 8;
/// A tank gun's high-explosive shell: flies as `PROJECTILE_SHELL` does (which is armour-piercing), and
/// bursts much bigger, but goes through little armour.
pub const PROJECTILE_HE: u8 = 9;
/// A golf ball: it flies, bounces and rolls, rests where it stops, and is struck by a club
/// (`Golf`). It hurts nobody and never bursts.
pub const PROJECTILE_GOLF_BALL: u8 = 11;
/// An autocannon's armour-piercing round: flies as `PROJECTILE_CANNON` does, goes through light armour
/// and bursts small behind it.
pub const PROJECTILE_CANNON_AP: u8 = 12;
/// A Titan's rotary cannon's heavy round: a shell as big as a mortar bomb, fired flat, that bursts
/// on what it meets, smaller than a mortar bomb.
pub const PROJECTILE_ROTARY: u8 = 13;
/// A mortar carrier's bomb (`KIND_AMV`): lobbed as `PROJECTILE_MORTAR` is, and bursting a little smaller.
pub const PROJECTILE_AMV_BOMB: u8 = 14;
/// A disc golf driver in the air or lying where it landed (`DiscGolf`): it glides, turns and fades,
/// skids to a stop, and hurts nobody.
pub const PROJECTILE_DISC_DRIVER: u8 = 15;
/// A disc golf putter: as the driver, but it flies short and straight.
pub const PROJECTILE_DISC_PUTTER: u8 = 16;
/// A smoke canister from a tank's dischargers: it is thrown, comes to rest where it lands and smokes
/// there for `SMOKE_TICKS`, hiding what is behind its cloud from bots. It hurts nobody.
pub const PROJECTILE_SMOKE: u8 = 17;
/// An Anvil's torpedo: a glowing charge that leaves its tube slowly and speeds up under its own drive,
/// flies straight without falling, and goes off as a shaped charge on what it meets, through any armour.
pub const PROJECTILE_TORPEDO: u8 = 18;

/// A message's field: its name, its Rust type and its unit (`UNITS`), or `""` for a count, a set of
/// bits, an id or text, which have none.
pub type Field = (&'static str, &'static str, &'static str);

/// What a field's integer counts, and so how the client turns it into its own units:
///
/// - `cm`: centimetres (or cm/s), metres on the client.
/// - `mrad`: milliradians, radians on the client.
/// - `byte`: 0..=255 for 0..=1.
/// - `fifth`: fifths of a metre a second, m/s on the client.
pub const UNITS: &[&str] = &["cm", "mrad", "byte", "fifth"];

/// One message, or one struct of a message's lists, as `messages!` lists it: its name, its tags (the
/// constants that name it on the wire, `C_*` to the server and `S_*` from it; none for a struct) and its
/// fields after the tag, in wire order.
#[derive(Clone, Copy, Debug)]
pub struct Message {
    pub name: &'static str,
    pub tags: &'static [(&'static str, u8)],
    pub fields: &'static [Field],
}

/// One message's struct: a leading `tag` when it has tags.
macro_rules! message {
    ([] $(#[$meta:meta])* $Name:ident { $( $(#[$fmeta:meta])* $f:ident : $t:ty ),* }) => {
        $(#[$meta])*
        #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
        pub struct $Name { $( $(#[$fmeta])* pub $f: $t, )* }
    };
    ([$($tag:ident),+] $(#[$meta:meta])* $Name:ident { $( $(#[$fmeta:meta])* $f:ident : $t:ty ),* }) => {
        $(#[$meta])*
        #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
        pub struct $Name {
            /// Which message it is: one of its tags.
            pub tag: u8,
            $( $(#[$fmeta])* pub $f: $t, )*
        }
    };
}

/// Every message and the structs of their lists, and the `MESSAGES` schema the client's codec is
/// generated from (`client/src/net/messages.generated.ts`). Each is a MessagePack array of its fields
/// in the order listed, after its tag.
macro_rules! messages {
    ($( $(#[$meta:meta])* [$($tag:ident),*] $Name:ident { $( $(#[$fmeta:meta])* $f:ident : $t:ty $(as $unit:ident)? ),* $(,)? } )*) => {
        $( message!([$($tag),*] $(#[$meta])* $Name { $( $(#[$fmeta])* $f : $t ),* }); )*

        /// Every message and struct, in the order `messages!` lists them.
        pub const MESSAGES: &[Message] = &[$(
            Message { name: stringify!($Name), tags: &[$( (stringify!($tag), $tag) ),*], fields: &[$( (stringify!($f), stringify!($t), stringify!($($unit)?)) ),*] }
        ),*];
    };
}

messages! {
    /// A bullet leaving a gun, in centimetres and cm/s. Sent once (in two snapshots, in case one is
    /// lost) and not listed again: the path is deterministic, so a client works out where the bullet is
    /// from `tick` on. It moves `v * dt` a tick and then `v.y` loses `GRAVITY * BULLET_GRAVITY_SCALE *
    /// dt`, so after `n` ticks it is at `p + v * n * dt - (0, g * dt^2 * n * (n + 1) / 2, 0)` with `g =
    /// GRAVITY * BULLET_GRAVITY_SCALE`. It ends with a `ShotEvent` of `WEAPON_BULLET` carrying `id`, or
    /// when `item`'s range runs out. `item` is the gun, so a client knows its range and look. `tick` is
    /// the server tick it was fired on. `reach` is how far along its line the first wall or soldier stood
    /// when it was fired, decimetres, or 0 for nothing within range: where it is likely to end, which a
    /// client draws it leaving the gun straight towards before the server has said.
    #[derive(Copy, Eq)]
    [] BulletSpawn { id: u32, shooter: u32, item: u8, x: i32 as cm, y: i32 as cm, z: i32 as cm, vx: i16 as cm, vy: i16 as cm, vz: i16 as cm, tick: u32, reach: u16 }

    /// One simulation tick of player intent. The client predicts with exactly these quantized values,
    /// so client and server feed the simulation identical inputs.
    #[derive(Copy, Default, Eq)]
    [] InputFrame {
        /// Monotonic per-connection sequence number, starting at 1. One frame per client tick.
        seq: u32,
        /// Strafe axis, -127 (left) ..= 127 (right).
        strafe: i8,
        /// Forward axis, -127 (back) ..= 127 (forward).
        forward: i8,
        /// Facing in milliradians, `[-π, π)`. 0 faces -Z.
        yaw: i16,
        /// `BUTTON_*` bits.
        buttons: u32,
        /// Where the player looks up or down, milliradians (+ is up). Used by a tank gunner and the rifle.
        pitch: i16,
        /// The server tick this frame's picture showed, modulo 65536: the interpolated world the player was looking at when they pulled the trigger. The server rewinds other players to it.
        view: u16,
        /// The hotbar slot the player has selected, `0..HOTBAR_SLOTS`.
        slot: u8,
        /// Where a helicopter pilot has left the collective lever, 0 (down) ..= 255 (full up). The client
        /// moves it while jump or run is held, so it stays where it is let go.
        collective: u8,
        /// Where an ape's two hands are (APE.md), left then right: each from the middle of its capsule
        /// along the world's axes (+Y up), millimetres. `None` from everyone who is not one. They are
        /// what moves an ape, so they are part of the tick's input and not a message of their own.
        hands: Option<[i16; 6]>,
    }

    /// The newest `INPUT_REDUNDANCY` frames, oldest first. `baseline` is the tick of the newest snapshot
    /// the client has rebuilt, or 0 for none: the server diffs the next snapshot against it.
    [C_INPUT] ClientInput { version: u8, baseline: u32, frames: Vec<InputFrame> }

    /// A latency probe, echoed as a `Pong`.
    [C_PING] Ping { nonce: u32 }

    /// The page is closing its session: `reason` is `BYE_LEAVING` (the tab is closing or reloading) or
    /// `BYE_REJOINING` (it rejoins to heal the session). Sent a few times over, as a datagram can be lost.
    /// The server cannot see a WebTransport session close on a connection that stays open, so without
    /// it the player would stand on in the world until the idle timeout. `why` says what a rejoining
    /// page found wrong (`WHY_*`), for the server's log.
    [C_BYE] Bye { reason: u8, why: u8 }

    /// Where a Titan's pilot wants its two fists, in centimetres in its hull frame (+X right, +Y up, -Z ahead), and
    /// `HANDS_*` flags: which hands are closed and which are being moved at all. Sent every tick while
    /// piloting one, newest wins; a pilot who stops sending lets the arms hang.
    #[derive(Copy, Default, Eq)]
    [C_HANDS] ClientHands { lx: i16, ly: i16, lz: i16, rx: i16, ry: i16, rz: i16, flags: u8 }

    /// Where a player on foot holds their gun in their own hands, as one in a headset does: the muzzle
    /// from the middle of their capsule, centimetres along the world's axes, and the way the barrel
    /// points, tenths of a milliradian (`quant::to_tenth_mrad`; `yaw` 0 faces -Z and grows to the left,
    /// + `pitch` is up), fine enough that a scope's crosshair and the shot are one line. Sent every tick
    /// while a gun is in hand, newest wins. A shot then leaves that muzzle along that barrel rather than
    /// along the camera's line. A player who stops sending it aims by their look again. With a grenade
    /// in hand it is the hand instead: where it is, the way it moves, and `speed`, how fast, cm/s, which
    /// a grenade thrown then leaves it at (0 with a gun).
    #[derive(Copy, Default, Eq)]
    [C_AIM] ClientAim { x: i16, y: i16, z: i16, yaw: i16, pitch: i16, speed: u16 }

    /// A tap on the delivery phone (GAME-MODES.md#deliveries): `action` is `PHONE_ACCEPT` to take job `job` off the
    /// board, `PHONE_CANCEL` to give it back before its parcel is fetched, or `PHONE_ORDER` to buy a
    /// vehicle of kind `job` at the dealer the player stands by (GAME-MODES.md#vehicle-dealers).
    #[derive(Copy, Eq)]
    [C_PHONE] Phone { action: u8, job: u32 }

    /// Sent once on a reliable stream. `world_hash` is the FNV hash of the `world.msgpack` the server
    /// runs, and `build` that of the client build it hands out (0 when it hands out none, in
    /// development): a page whose world or build differs must reload rather than play. `day_start` and
    /// `day_seconds` are how its days go (`shared::day::Day`).
    [S_WELCOME] Welcome { version: u8, id: u32, tick_rate: u8, snapshot_every: u8, world_hash: u32, build: u32, rules: u32, day_start: u16, day_seconds: u16 }

    /// Where a round met vehicle `vehicle`'s armour and what it left there (`MARK_*`): the point in the
    /// vehicle's own frame (+X right, +Y up, -Z forward) and the way the round was going in that frame,
    /// as a unit vector times 127. In the vehicle's frame, so the client puts it on the vehicle as it
    /// draws it, wherever that has got to.
    #[derive(Copy, Eq)]
    [] HullMark { vehicle: u32, style: u8, x: i16 as cm, y: i16 as cm, z: i16 as cm, dx: i8, dy: i8, dz: i8 }

    /// Something that went off since the previous snapshot, and where it ended. A burst also says the
    /// way its shell was flying, as a crater does (`CraterEntry`): `yaw` its heading over the ground
    /// and `dip` how steeply it came in, for the earth it throws ahead of it. Everything else is sent
    /// with `SHOT_NO_YAW` and `SHOT_NO_DIP`: no heading.
    #[derive(Copy, Eq)]
    [] ShotEvent { shooter: u32, weapon: u8, x: i32 as cm, y: i32 as cm, z: i32 as cm, yaw: i16 as mrad, dip: u8 as byte }

    /// Sent as a datagram. `baseline` is the tick of the snapshot the updates are relative to, or 0
    /// when they are not (every entity in range then comes whole). Each update is one entity's
    /// components (`shared::replicated::Update`): soldiers, creatures, vehicles, projectiles and items
    /// on the ground alike. `ack` is the newest input of the *receiving* player that the state already
    /// includes. `ride` is the id of the vehicle the receiving player stands on top of, or 0: it is
    /// carried with that vehicle, so the client must predict relative to it. What only the receiving
    /// player is told (their health and hotbar, the exact motion of what they drive) are `[owner]`
    /// components of their own entity and their vehicle's, among the updates. `shots` are the effects
    /// since the previous snapshot, capped at `MAX_SHOT_EVENTS`, and `bullets` the gun rounds fired
    /// since a few snapshots ago, which the client then flies itself.
    [S_SNAPSHOT] Snapshot { tick: u32, baseline: u32, ack: u32, ride: u32, updates: Vec<Update>, removed: Vec<u32>, shots: Vec<ShotEvent>, bullets: Vec<BulletSpawn> }

    [S_PONG] Pong { nonce: u32 }

    /// Sent on a reliable stream when a player leaves.
    [S_LEAVE] Leave { id: u32 }

    /// Sent on a reliable stream to everyone. `killer` is 0 when the world did it (a fall); the totals
    /// are the new ones, so clients keep no tally of their own. `style` is `DEATH_*`; `yaw` (0 faces
    /// -Z, as for a look) is the way the body is thrown and `power` how hard.
    #[derive(Eq)]
    [S_KILL] Kill { killer: u32, victim: u32, weapon: u8, killer_kills: u16, victim_deaths: u16, style: u8, yaw: i16 as mrad, power: u8 as fifth }

    /// `held` is the seconds they have carried the backpack (GAME-MODES.md#the-backpack), 0 where there is none, and
    /// `cash` what they have to spend: `STARTING_CASH` on joining, plus what they have earned
    /// delivering (GAME-MODES.md#deliveries), less what they have bought (GAME-MODES.md#vehicle-dealers). `rank` is
    /// the index in `ranks::RANKS` of what they have risen to in a battle (GAME-MODES.md#ranks).
    #[derive(Eq)]
    [] Score { id: u32, kills: u16, deaths: u16, held: u16, cash: u32, rank: u8 }

    /// Sent on a reliable stream to a player who just joined.
    #[derive(Eq)]
    [S_SCORES] Scores { scores: Vec<Score> }

    /// What a player chose. `color` indexes `PLAYER_COLOR_COUNT` colours. `team` is 0 for people, who
    /// are all against all; players on the same other team are on one side. `bot` is a bot (see BOTS.md).
    #[derive(Eq)]
    [] ProfileEntry { id: u32, name: String, color: u8, team: u8, bot: bool }

    /// Sent on a reliable stream: to a player who just joined with everyone's, and to everyone else with
    /// the joiner's (a bot's when it is added).
    #[derive(Eq)]
    [S_PROFILES] Profiles { players: Vec<ProfileEntry> }

    /// Sent on a reliable stream to everyone when a world's scenario has something to say (see
    /// BOTS.md). `kind` is `NOTICE_*`.
    #[derive(Eq)]
    [S_NOTICE] Notice { kind: u8, text: String }

    /// A building or tree that is gone. `kind` is `OBJ_*`; `(col, row, index)` is the object's `ObjId`;
    /// `yaw` is the way a tree falls, or the direction a blast came from for a building; `force` how
    /// violently it went (0 for a joiner's catch-up); `stage` how far it has grown back since
    /// (`GROWN_*`, DESTRUCTION.md#regrowth): `GROWN_LOG` when it has just gone.
    #[derive(Eq)]
    [] DestroyedObject { kind: u8, col: u16, row: u16, index: u32, yaw: i16 as mrad, force: u8 as byte, stage: u8 }

    /// Sent on a reliable stream: to everyone when buildings or trees are destroyed, and to a player who
    /// just joined with all that already are.
    #[derive(Eq)]
    [S_DESTROYED] Destroyed { objects: Vec<DestroyedObject> }

    /// A building that is hurt but stands. `(col, row, index)` is its `ObjId`; `stage` is
    /// `0..=DAMAGE_STAGES` (higher is worse, the last is about to collapse); `mark` is where a blast
    /// landed and left a scorch mark, if one did.
    #[derive(Eq)]
    [] DamagedBuilding { col: u16, row: u16, index: u32, stage: u8, mark: Option<[i32; 3]> as cm }

    /// Sent on a reliable stream: to everyone when buildings are hurt but still stand, and to a player
    /// who just joined with every hurt one.
    #[derive(Eq)]
    [S_DAMAGED] Damaged { buildings: Vec<DamagedBuilding> }

    /// Cells a blast took out of a standing building. `(col, row, index)` is the building's `ObjId`;
    /// `point` is where the blast landed; `blasted` are the cells it broke and `fell` the cells it left
    /// unsupported (`carve::Shell::index`).
    #[derive(Eq)]
    [] CarvedBuilding { col: u16, row: u16, index: u32, point: [i32; 3] as cm, blasted: Vec<u32>, fell: Vec<u32> }

    /// Sent on a reliable stream: to everyone when a blast takes cells out of a standing building, and
    /// to a player who just joined with every cell already gone (`live` false, so it is state and not
    /// news). A joiner's catch-up lists every removed cell under `blasted`.
    #[derive(Eq)]
    [S_CARVED] Carved { live: bool, buildings: Vec<CarvedBuilding> }

    /// A cube placed with bricks: its place on the world lattice (`construct::Pos`, so its corner is
    /// `CELL` centimetres times it), its colour, the builder's (`PLAYER_COLOR_COUNT` colours), and its
    /// material (`construct::MATERIALS`).
    #[derive(Copy, Eq)]
    [] BuiltCube { x: i32, y: i32, z: i32, color: u8, material: u8 }

    /// A place on the world lattice of cubes (`construct::Pos`).
    #[derive(Copy, Eq)]
    [] CubePos { x: i32, y: i32, z: i32 }

    /// Sent on a reliable stream: to everyone when cubes are placed, dug out, blasted or fall, and to
    /// a player who just joined with every cube there is (`live` false, so it is state and not news).
    /// `placed` are new cubes; `removed` the cubes dug out or blasted, and `fell` those left with
    /// nothing holding them up, which come down; both as lattice places (`construct::Pos`).
    #[derive(Eq)]
    [S_BUILT] Built { live: bool, placed: Vec<BuiltCube>, removed: Vec<CubePos>, fell: Vec<CubePos> }

    /// A gate (a barn's, a hall's, a garage's: `windows::Window::is_gate`) and whether it stands open.
    /// `(col, row, index)` is its building's `ObjId` and `door` its number among the building's
    /// openings (`windows::openings_of`).
    #[derive(Copy, Eq)]
    [] GateState { col: u16, row: u16, index: u32, door: u16, open: bool }

    /// Sent on a reliable stream: to everyone when gates are opened or shut, and to a player who just
    /// joined with every gate that stands open (`live` false, so it is state and not news). A gate
    /// nobody has touched is shut.
    #[derive(Eq)]
    [S_GATES] Gates { live: bool, gates: Vec<GateState> }

    /// A crater a blast dug: where it is centred on the ground plane, how wide it is and how deep at the
    /// middle, all in whole centimetres (`terrain::Ground::dig`, which the client mirrors sample for
    /// sample), and how long ago it was dug, seconds (0 when live). Then how the shell struck, which
    /// only the marks painted on the ground read (DESTRUCTION.md#scorch): `yaw` the heading it flew along over the
    /// ground (`look`'s convention: 0 faces -Z), `dip` how steeply (0 skimming the ground, 1 straight
    /// down or with no heading at all), `contact` how squarely it burst on the ground (1 in it, towards
    /// 0 as it burst above it or on a vehicle), and `solid` for a solid shot, which burns nothing.
    /// A `print` is no blast's: a Titan's foot pressed it, its toes along `yaw`, and it is marked with
    /// the shape of the sole.
    #[derive(Copy, Eq)]
    [] CraterEntry { x: i32, z: i32, radius: i32, depth: i32, yaw: i16 as mrad, dip: u8 as byte, contact: u8 as byte, solid: bool, print: bool, age: u16 }

    /// Sent on a reliable stream: to everyone when blasts dig craters, to be dug into the ground and
    /// marked; and to a player who just joined with the craters of the last `CRATER_FADE_SECONDS`, in
    /// the order they were dug (`live` false), to be marked only: their heights come in `Dug`.
    #[derive(Eq)]
    [S_CRATERED] Cratered { live: bool, craters: Vec<CraterEntry> }

    /// A tile's ground as craters left it: the difference from its file's heights, whole centimetres,
    /// as runs over its `side × side` samples (row-major, as `Tile::ground`): `[skip, count, value…]`
    /// repeated, `skip` samples unchanged, then `count` changed ones.
    #[derive(Eq)]
    [] DugTile { col: u16, row: u16, runs: Vec<i32> }

    /// Sent on a reliable stream to a player who just joined, before the craters: every tile whose
    /// ground was dug, in batches (DESTRUCTION.md#craters, "Lasting ground").
    #[derive(Eq)]
    [S_DUG] Dug { tiles: Vec<DugTile> }

    /// A felled tree that has sunk away or grown back a stage, or a broken piece of fence or wall mended: `kind` is `OBJ_*`,
    /// `(col, row, index)` its `ObjId`, `stage` the `GROWN_*` it is at now. `GROWN_WHOLE` is as it was.
    #[derive(Copy, Eq)]
    [] RegrownObject { kind: u8, col: u16, row: u16, index: u32, stage: u8 }

    /// Sent on a reliable stream to everyone when felled trees sink into the ground (`GROWN_CLEARED`), seen or
    /// not, and when they grow back a stage or broken fences and walls are mended, nowhere a player could
    /// see it happen (DESTRUCTION.md#regrowth).
    #[derive(Eq)]
    [S_REGROWN] Regrown { objects: Vec<RegrownObject> }

    /// A tile whose ground has healed back to its file's heights (`HealedTile`).
    #[derive(Copy, Eq)]
    [] HealedTile { col: u16, row: u16 }

    /// Sent on a reliable stream to everyone when craters have healed (DESTRUCTION.md#craters, "Healing"): these
    /// tiles' ground is as the importer left it again, and the craters that reached only them, or
    /// tiles never dug, are forgotten with their marks.
    #[derive(Eq)]
    [S_HEALED] Healed { tiles: Vec<HealedTile> }

    /// Sent on a reliable stream with each snapshot to the players near any: the marks rounds left on
    /// vehicles' armour since the last, as of `tick`, so they are drawn when the picture gets there.
    #[derive(Eq)]
    [S_MARKS] Marks { tick: u32, marks: Vec<HullMark> }

    /// Sent on a reliable stream to everyone, in a world with the backpack (GAME-MODES.md#the-backpack): when its
    /// circle moves or it changes hands, once a second besides, and to a joiner. The backpack is
    /// somewhere within `radius` of `(x, z)`, not necessarily near the middle. `carrier` is who has it, 0
    /// when it lies on the ground, and `held` their seconds carrying it in all.
    #[derive(Copy, Eq)]
    [S_BACKPACK] Backpack { x: i32 as cm, z: i32 as cm, radius: u16 as cm, carrier: u32, held: u16 }

    /// A job on the delivery board (GAME-MODES.md#deliveries): fetch a parcel at the shop's door `(shop_x, shop_z)`
    /// and carry it to the house's door `(house_x, house_z)`, for `pay` in full within `par` seconds
    /// of fetching it.
    #[derive(Copy, Eq)]
    [] JobOffer { id: u32, shop_x: i32 as cm, shop_z: i32 as cm, house_x: i32 as cm, house_z: i32 as cm, pay: u32, par: u16 }

    /// A job of yours, or the parcel you carry, which may be someone else's job. `stage` is `JOB_*`;
    /// `(x, z)` where to go now: the shop's door to fetch, the house's to hand in, or where your lost
    /// parcel was dropped. `pay` is what handing it in would pay now, and `left` the seconds of its par
    /// time still to go (negative once over it; the par time itself before it is fetched).
    #[derive(Copy, Eq)]
    [] JobState { id: u32, stage: u8, x: i32 as cm, z: i32 as cm, pay: u32, left: i16 }

    /// Sent on a reliable stream to one player, in a world with deliveries: the board and their own
    /// jobs, when either changes, once a second while they have one, and on joining.
    #[derive(Eq)]
    [S_JOBS] Jobs { offers: Vec<JobOffer>, mine: Vec<JobState> }

    /// A base or a point of a battle (GAME-MODES.md#the-battle): a circle `radius` round `(x, z)`. `owner` is the
    /// side holding it (`TEAM_BLUE`, `TEAM_RED`, or 0 for neither), `taker` the side taking it, 0 for
    /// nobody, `progress` how far they are with that, and `contested` whether both sides are in it.
    /// Its flagpole stands at `(pole_x, pole_z)`. `home` is the side whose half it lies in, 0 for neither, as between
    /// the bases of a line, and `alarm` what threatens it, `ALARM_*` bits.
    #[derive(Eq)]
    [] FrontPlace { name: String, x: i32 as cm, z: i32 as cm, pole_x: i32 as cm, pole_z: i32 as cm, radius: u16 as cm, owner: u8, taker: u8, progress: u8 as byte, contested: bool, home: u8, alarm: u8 }

    /// Something the reader's own side of a front has going, `ORDER_*`: those who carry it out are at `(x, z)`, and it
    /// is about place `place` of `Front::places`. `left` is the seconds until they set out, 0 once they have.
    #[derive(Copy, Eq)]
    [] FrontOrder { kind: u8, place: u8, x: i32 as cm, z: i32 as cm, left: u8 }

    /// A vehicle of the player's own side, crewed or not, wherever it is, as a snapshot reaches only so far; or
    /// one of the enemy's that is in sight.
    #[derive(Copy, Eq)]
    [] FrontVehicle { id: u32, kind: u8, x: i32 as cm, z: i32 as cm }

    /// Sent on a reliable stream to everyone in a battle, twice a second and when a point is taken or the
    /// battle ends. `blue` and `red` are what the sides are called. `places` run from blue's base to red's, `left` is the seconds left to fight, and
    /// `outcome` the side that won, `BATTLE_DRAW` for neither, or 0 while it goes on. `vehicles` are
    /// the side's own, `seen` the enemy's that someone of the side has in sight, or had a moment ago, `orders`
    /// what the side has going, in a front, and `next` which of its attacks is about to set out and when, in words, empty for none. `drop` says how the side's
    /// air drop stands (`DROP_*`), and while it is on its way it comes down at `(drop_x, drop_z)` in `drop_left` seconds.
    #[derive(Eq)]
    [S_FRONT] Front { blue: String, red: String, places: Vec<FrontPlace>, left: u16, blue_kills: u16, red_kills: u16, outcome: u8, vehicles: Vec<FrontVehicle>, seen: Vec<FrontVehicle>, orders: Vec<FrontOrder>, next: String, drop: u8, drop_x: i32 as cm, drop_z: i32 as cm, drop_left: u16 }

    /// Sent on a reliable stream to everyone in a battle when player `id` rises to `rank`, an index in
    /// `ranks::RANKS`.
    #[derive(Copy, Eq)]
    [S_PROMOTED] Promoted { id: u32, rank: u8 }

    /// Sent on a reliable stream to a player who has earned `merit` in a battle, with `what` for in words, as
    /// "Junction taken".
    #[derive(Eq)]
    [S_EARNED] Earned { merit: u16, what: String }

    /// How many of `kind` each side of a battle has lost, `KIND_SOLDIER` for its soldiers, and how many of the
    /// enemy's the player it is sent to has killed or destroyed.
    #[derive(Copy, Eq)]
    [] Loss { kind: u8, blue: u16, red: u16, yours: u16 }

    /// Sent on a reliable stream with every `Front`, to each player with their own share and merit: what the
    /// battle has cost, a row for each kind the armies have, in the order of `ranks::LOSSES`.
    #[derive(Eq)]
    [S_TOLL] Toll { losses: Vec<Loss>, merit: u16 }

    /// Sent on a reliable stream to everyone when vehicles come out of a fuel station's wash, healed
    /// (VEHICLES.md#the-car-wash): the ids of those that did this tick, so every client takes the dents, holes, scorch
    /// and blood off them.
    #[derive(Eq)]
    [S_WASHED] Washed { vehicles: Vec<u32> }

    /// Sent on a reliable stream to everyone when a vehicle is bought at a dealer (GAME-MODES.md#vehicle-dealers): `by`
    /// paid for vehicle `vehicle` of kind `kind`, which left them `cash`, at the dealer that is index
    /// `dealer` of the manifest's `dealers`, whose carport door rolls up.
    #[derive(Copy, Eq)]
    [S_ORDERED] Ordered { by: u32, kind: u8, vehicle: u32, cash: u32, dealer: u16 }

    /// Sent on a reliable stream to everyone when a vehicle is sold to a dealer (GAME-MODES.md#vehicle-dealers): `by`
    /// drove vehicle `vehicle` of kind `kind` in through the door of the dealer that is index `dealer`
    /// of the manifest's `dealers`, and was paid `pay`, which makes `cash` in all.
    #[derive(Copy, Eq)]
    [S_SOLD] Sold { by: u32, kind: u8, vehicle: u32, pay: u32, cash: u32, dealer: u16 }

    /// Sent on a reliable stream to everyone when a parcel is handed in: `by` delivered job `job`, which
    /// was `courier`'s (someone else's when `by` took it from them), and was paid `pay`, which makes
    /// `cash` in all.
    #[derive(Copy, Eq)]
    [S_DELIVERED] Delivered { by: u32, courier: u32, job: u32, pay: u32, cash: u32 }

    /// Sent on a reliable stream to whoever fired a round that met a vehicle's armour (`role`
    /// `HIT_DEALT`), and to its crew (`HIT_TAKEN`): what the armour made of it (`ARMOR_*`), the parts it
    /// hurt and the ones it finished off (bits by `armor::Part::slot`), and the seats whose occupant it
    /// killed (bits by seat). `(x, y, z)` is where it struck, so the shooter's callout can sit there.
    #[derive(Eq)]
    [S_ARMOR] Armor { role: u8, vehicle: u32, result: u8, hurt: u8, gone: u8, killed: u8, x: i32 as cm, y: i32 as cm, z: i32 as cm }

    /// Sent on a reliable stream to the one player it is about, once per tick per `(role, kind)` with
    /// the amounts summed. `role` is `HIT_*`: dealt (you hurt something) or taken (something hurt you
    /// or your vehicle); `kind` is `HIT_*` too; `amount` is the health lost; `weapon` is `WEAPON_*`. For
    /// a taken hit `bearing` is the yaw (0 faces -Z, as for a look) from you towards where it came
    /// from, if it came from anywhere. `(x, y, z)` is about where the thing hit is, chest height for a
    /// soldier, and `target` is its id, so clients can show a number and a flash on it. `part` is what of a
    /// soldier was hit (`PART_*`, or a limb's `LIMB_*`).
    #[derive(Eq)]
    [S_HIT] Hit { role: u8, kind: u8, amount: u8, weapon: u8, bearing: Option<i16> as mrad, x: i32 as cm, y: i32 as cm, z: i32 as cm, target: u32, part: u8 }

    /// WebRTC signaling for channel voice, relayed by the server between players on the same voice
    /// channel and never interpreted. Client → server (`C_RTC`, on a reliable stream) `peer` is the
    /// player it is for; server → client (`S_RTC`, on the reliable stream) `peer` is the player it is
    /// from, which the server fills in, so it cannot be forged. `kind` is `RTC_*` and `json` the
    /// session description or ICE candidate as a JSON string; `RTC_JOIN` comes from the server alone
    /// and introduces a player on your channel. The voice itself goes peer to peer.
    #[derive(Eq)]
    [C_RTC, S_RTC] Rtc { peer: u32, kind: u8, json: String }
}

impl InputFrame {
    pub fn seq(&self) -> u32 {
        self.seq
    }
    pub fn buttons(&self) -> u32 {
        self.buttons
    }
    pub fn pitch(&self) -> i16 {
        self.pitch
    }
    pub fn view(&self) -> u16 {
        self.view
    }
    pub fn slot(&self) -> u8 {
        self.slot
    }
    /// The collective lever as a share of its travel, 0..=1.
    pub fn collective(&self) -> f32 {
        f32::from(self.collective) / 255.0
    }
}

/// Indices into a vehicle's damage: the four sides of the body, then the wheels front left,
/// front right, rear left, rear right (a helicopter's wheels are never hurt, and a tracked kind's have
/// `DAMAGE_WHEELS_OFF`).
pub const DAMAGE_FRONT: usize = 0;
pub const DAMAGE_REAR: usize = 1;
pub const DAMAGE_LEFT: usize = 2;
pub const DAMAGE_RIGHT: usize = 3;
pub const DAMAGE_WHEELS: usize = 4;
/// A tank's slot 4: `TURRET_GONE` once the turret has been shot off.
pub const DAMAGE_TURRET: usize = 4;
pub const TURRET_GONE: u8 = 255;
/// Slots 5 and 6 of a tracked kind: which road wheels have been shot off under its left track and its
/// right, a bit each, the front one lowest (`armor::Module::wheels`). None is off while its track is on.
pub const DAMAGE_WHEELS_OFF: usize = 5;
/// Slots 8 and 9, after a car's wheels: the state of each of a vehicle's parts, engine to fuel, two
/// bits each (`armor::pack`).
pub const DAMAGE_PARTS: usize = 8;
/// Slot 10: `BURNING` while its fuel is on fire.
pub const DAMAGE_FIRE: usize = 10;
/// Slots in a vehicle's damage.
pub const DAMAGE_SLOTS: usize = 11;
pub const BURNING: u8 = 1;
/// A wheel damaged this much has come off.
pub const WHEEL_GONE: u8 = 255;

/// `replicated::Turret::flags`: a field mortar is hitched to a car, so it is drawn folded up for travel.
pub const TURRET_STOWED: u8 = 1;
/// `replicated::Turret::flags`: the gun has its second kind of round loaded (`Fire::Shell::alt`), a
/// tank gun's high explosive.
pub const TURRET_ALT: u8 = 1 << 1;
/// `Turret`'s flags: a beam is charging (`Fire::Beam`), and it is burning.
pub const TURRET_CHARGING: u8 = 1 << 2;
pub const TURRET_BEAM: u8 = 1 << 3;
/// `replicated::Turret::flags`: a machine gun on a mount has overheated and jammed (`MountDef::heat`).
pub const TURRET_JAMMED: u8 = 1 << 4;
/// `replicated::Turret::flags`: a gun that is loaded all at once (`Refill::Reload`) has fired its last
/// round and is being loaded again.
pub const TURRET_EMPTY: u8 = 1 << 5;

/// `replicated::Pintle::flags`: the gun is jammed.
pub const PINTLE_JAMMED: u8 = 1 << 0;

/// `replicated::Sub::flags`: the submarine's periscope is raised, its weapons officer looking through it.
pub const SUB_MAST_UP: u8 = 1 << 0;
/// `replicated::Arms::flags`: the blip switch is cutting the engine, and either set of guns is jammed.
pub const ARMS_CUT: u8 = 1 << 0;
pub const ARMS_JAMMED: u8 = 1 << 1;
pub const ARMS_REAR_JAMMED: u8 = 1 << 2;

/// `replicated::Thrust::flags`: the rear (boost) nozzles and the lift (hop and hover) nozzles.
pub const THRUST_BOOST: u8 = 1 << 0;
pub const THRUST_LIFT: u8 = 1 << 1;
/// A drone's: its pilot is still flying it, rather than it falling with the link lost.
pub const THRUST_LINKED: u8 = 1 << 2;
/// A hen's: its wings are spread and still, holding its fall to a glide.
pub const THRUST_GLIDE: u8 = 1 << 3;
/// A hen's: neither foot is on the ground.
pub const THRUST_AIR: u8 = 1 << 4;
/// A helicopter's (which sends its rotor's speed as `air`): the rotor is turning slower than
/// `HELI_LOW_ROTOR` of its governed speed with a pilot aboard, and its lift is going.
pub const THRUST_LOW_ROTOR: u8 = 1 << 5;
/// A Skua robot's: the thrusters in its feet are slowing it from flying speed (`Jets::brake`).
pub const THRUST_BRAKE: u8 = 1 << 6;

/// One hotbar slot: `[item, count, ammo]`. `item` is `ITEM_NONE` for an empty slot; `ammo` is the
/// rounds left in the magazine of a gun. An FPV drone with a `count` of 0 is on its way back (in a battle), and
/// `ammo` is the seconds until it is there.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemSlot {
    pub item: u8,
    pub count: u8,
    pub ammo: u8,
}

/// A `Snapshot` as the server sends it, borrowing its lists: the same bytes, with nothing copied to
/// encode them.
#[derive(Serialize)]
pub struct SnapshotOut<'a> {
    pub tag: u8,
    pub tick: u32,
    pub baseline: u32,
    pub ack: u32,
    pub ride: u32,
    pub updates: &'a [Update],
    pub removed: &'a [u32],
    pub shots: &'a [ShotEvent],
    pub bullets: &'a [BulletSpawn],
}

/// `Notice` kinds: what a scenario is telling everyone.
/// A message, shown for a few seconds.
pub const NOTICE_SAY: u8 = 0;
/// What to do now, shown until the next one; empty clears it. A joiner gets the current one.
pub const NOTICE_OBJECTIVE: u8 = 1;
/// The scenario is over: won, or lost. It starts again a little later.
pub const NOTICE_WON: u8 = 2;
pub const NOTICE_LOST: u8 = 3;
/// What the reader's side of a front is about to do, and what the enemy is seen to do to it (GAME-MODES.md#the-front): each
/// shown for a few seconds, and heard.
pub const NOTICE_ORDER: u8 = 4;
pub const NOTICE_ALARM: u8 = 5;

/// `FrontOrder` kinds: an attack on a place of the enemy's, one to win a place back, help for one that is being
/// attacked, mortars that fire on one, a team with drones flown to one, and bombers.
pub const ORDER_ATTACK: u8 = 0;
pub const ORDER_COUNTER: u8 = 1;
pub const ORDER_HELP: u8 = 2;
pub const ORDER_SHELLING: u8 = 3;
pub const ORDER_DRONES: u8 = 4;
pub const ORDER_RAID: u8 = 5;

/// `FrontPlace::alarm` bits: the enemy is at the place in force and has been seen there, which only the side that holds it
/// is told; and bombers are on their way to this airfield, whose siren sounds.
pub const ALARM_ATTACK: u8 = 1 << 0;
pub const ALARM_BOMBERS: u8 = 1 << 1;

/// `RTC_*` kinds: what an `Rtc` payload is.
pub const RTC_OFFER: u8 = 0;
pub const RTC_ANSWER: u8 = 1;
pub const RTC_ICE: u8 = 2;
/// Server → client only, with an empty `json`: `peer` is on the same voice channel as you. Sent to
/// both sides when a player joins a channel someone is already on, and never relayed from a client.
pub const RTC_JOIN: u8 = 3;
/// Longest `Rtc` payload the server relays, bytes. A voice-only SDP is under 2 KiB.
pub const RTC_MAX_PAYLOAD: usize = 8192;

/// Reads the tag of a `[tag, ...]` message without decoding the rest. Every message is an array
/// (a fixarray header, or array16 once there are more than 15 fields, as a snapshot has) whose
/// first element is a positive fixint.
pub fn peek_tag(bytes: &[u8]) -> Option<u8> {
    match bytes {
        [0x91..=0x9f, tag @ 0x00..=0x7f, ..] | [0xdc, _, _, tag @ 0x00..=0x7f, ..] => Some(*tag),
        _ => None,
    }
}

pub fn encode<T: Serialize>(message: &T) -> Vec<u8> {
    rmp_serde::to_vec(message).expect("protocol messages always serialize")
}

pub fn decode<'a, T: Deserialize<'a>>(bytes: &'a [u8]) -> Option<T> {
    rmp_serde::from_slice(bytes).ok()
}

#[cfg(test)]
mod tests;
