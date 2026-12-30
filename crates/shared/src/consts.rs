//! Simulation and network constants. `client/scripts/gen-consts.ts` generates the client's copy from this file: run `npm run gen:consts` in `client` after editing.

pub use crate::vehicles::air_ambulance::*;
pub use crate::vehicles::amv::*;
pub use crate::vehicles::drone::*;
pub use crate::vehicles::epa::*;
pub use crate::vehicles::bus::*;
pub use crate::vehicles::bv206::*;
pub use crate::vehicles::cb90::*;
pub use crate::vehicles::raft::*;
pub use crate::vehicles::golf_cart::*;
pub use crate::vehicles::heli::*;
pub use crate::vehicles::hen::*;
pub use crate::vehicles::rg32::*;
pub use crate::vehicles::tupp::*;
pub use crate::vehicles::jeep::*;
pub use crate::vehicles::loiter::*;
pub use crate::vehicles::missile::*;
pub use crate::vehicles::mortar::*;
pub use crate::vehicles::pak::*;
pub use crate::vehicles::pbv::*;
pub use crate::vehicles::plane::*;
pub use crate::vehicles::roadster::*;
pub use crate::vehicles::scanner::*;
pub use crate::vehicles::seaplane::*;
pub use crate::vehicles::spitfire::*;
pub use crate::vehicles::snowmobile::*;
pub use crate::vehicles::snowracer::*;
pub use crate::vehicles::sports::*;
pub use crate::vehicles::strv::*;
pub use crate::vehicles::strf::*;
pub use crate::vehicles::strv122::*;
pub use crate::vehicles::submarine::*;
pub use crate::vehicles::tank::*;
pub use crate::vehicles::titan::*;
pub use crate::vehicles::walker::*;
pub use crate::vehicles::saab_900::*;
pub use crate::vehicles::saab_9000::*;
pub use crate::vehicles::volvo_240::*;
pub use crate::vehicles::volvo_740::*;
pub use crate::vehicles::gti::*;
pub use crate::vehicles::transporter::*;
pub use crate::vehicles::kadett::*;
pub use crate::vehicles::omega::*;
pub use crate::vehicles::sierra::*;
pub use crate::vehicles::escort::*;
pub use crate::vehicles::police_car::*;
pub use crate::vehicles::ambulance::*;
pub use crate::vehicles::police_van::*;
pub use crate::vehicles::huey::*;
pub use crate::vehicles::ion::*;
pub use crate::vehicles::anvil::*;
pub use crate::vehicles::skua::*;
pub use crate::vehicles::himars::*;
pub use crate::vehicles::gmlrs::*;
pub use crate::vehicles::pe2::*;
pub use crate::vehicles::army_jeep::*;
pub use crate::vehicles::cargo_plane::*;

/// Wire schema version. Bumped on any incompatible protocol or world-format change.
pub const PROTOCOL_VERSION: u8 = 147;

/// Why a page closes its session (`Bye`): the tab is closing or reloading.
pub const BYE_LEAVING: u8 = 0;
/// Why a page closes its session (`Bye`): it rejoins, because the session went dead or out of step.
pub const BYE_REJOINING: u8 = 1;
/// What a page that rejoins found wrong with its session (`Bye::why`), for the server's log: nothing
/// (it is leaving), the server fell silent, ...
pub const WHY_NONE: u8 = 0;
pub const WHY_SILENT: u8 = 1;
/// ... the soldier or the vehicle they drive was put right by a lot again and again, or snapped back,
pub const WHY_CORRECTED: u8 = 2;
pub const WHY_SNAPPED: u8 = 3;
/// ... its inputs went unacknowledged, or its snapshots could not be rebuilt.
pub const WHY_UNACKED: u8 = 4;
pub const WHY_UNREBUILT: u8 = 5;

/// Entity kinds, the `kind` component: which model a client draws. A vehicle kind's definition is
/// `crate::vehicles`.
pub const KIND_SOLDIER: u8 = 0;
/// A Hedemora rooster, an NPC. Replicated like a soldier, with its own model.
pub const KIND_ROOSTER: u8 = 5;
/// Vehicle kinds: replicated with an `orientation`.
pub const KIND_JEEP: u8 = 1;
pub const KIND_TANK: u8 = 2;
pub const KIND_HELI: u8 = 3;
pub const KIND_SPORTS: u8 = 4;
/// The Sopwith Camel: a one-seat biplane fighter. 5 is the rooster's.
pub const KIND_PLANE: u8 = 6;
/// The two-legged walker. 5 is the rooster's.
pub const KIND_WALKER: u8 = 7;
/// The turretless Strv S tank, one seat.
pub const KIND_STRV: u8 = 8;
/// The towed field mortar, one seat for its gunner.
pub const KIND_MORTAR: u8 = 9;
/// The Roadster, shown as the Gullwing: a steel wedge coupé on gull-wing doors. Two seats.
pub const KIND_ROADSTER: u8 = 10;
/// An FPV drone, flown from afar by the player who launched it. Gone once it blows up or its pilot lets go.
pub const KIND_DRONE: u8 = 11;
/// The hen: a giant robot hen on the walker's legs that jumps, flaps and glides, and lays egg bombs. One seat.
pub const KIND_HEN: u8 = 12;
/// A loitering drone: a Shahed-sized delta wing with a big warhead, flown from afar like an FPV drone
/// but launched high above and behind its pilot, and always cruising forward.
pub const KIND_LOITER: u8 = 13;
/// The Pak 38: a towed anti-tank gun with a shield and one gunner, who lays it like a tank's gun.
pub const KIND_PAK: u8 = 14;
/// The Intinor Compact Backpack lying on the ground (see `BACKPACK_*`). Replicated as a place and this kind.
pub const KIND_BACKPACK: u8 = 15;
/// The tupp: a giant robot Hedemora rooster on the hen's legs and wings, with laser eyes. One seat.
pub const KIND_TUPP: u8 = 16;
/// The snowmobile: a mountain sled for two that tows a Pak or a mortar up slopes no car can climb.
pub const KIND_SNOWMOBILE: u8 = 17;
/// Wildlife: a deer (a hind) and a stag, NPCs that graze in herds and bolt from people and gunfire.
/// Replicated like the rooster, with their own models.
pub const KIND_DEER: u8 = 20;
pub const KIND_STAG: u8 = 21;
/// The golf cart: two seats side by side under a roof, an electric motor, and a bag rack on the back.
pub const KIND_GOLF_CART: u8 = 22;
/// The RG-32: a mine-protected patrol car for four, one of them on the machine gun in its roof hatch.
pub const KIND_RG32: u8 = 23;
/// A zombie: a soldier's body with no gun and no mind but hunger, that rises at night in a scenario's
/// zombie areas (GAME-MODES.md#zombies). Replicated like a soldier, drawn with the soldier's model in rags.
pub const KIND_ZOMBIE: u8 = 24;
/// The submarine: a captain who steers and dives it, and a weapons officer at the periscope who fires
/// guided missiles from its launch tubes.
pub const KIND_SUBMARINE: u8 = 25;
/// A submarine's guided missile, flown from its nose by the officer who fired it, as a drone is.
pub const KIND_MISSILE: u8 = 26;
/// The seaplane: a two-seat biplane on pontoons that carry small wheels, which flies from water or a road.
/// Armed as the Camel is, and with a gunner behind.
pub const KIND_SEAPLANE: u8 = 27;
/// The Strf 90: a tracked infantry fighting vehicle with a 40 mm autocannon in its turret and two
/// troops in the back, who get out by the rear ramp.
pub const KIND_STRF: u8 = 28;
/// The snowracer: a steerable sled for two with a small motor, which slides down a ski slope as fast
/// as a snowmobile drives and creeps back up it.
pub const KIND_SNOWRACER: u8 = 29;
/// The Titan: a giant robot fifty metres high, whose pilot moves its fists: it punches, picks up and
/// throws, and crushes what it steps on.
pub const KIND_TITAN: u8 = 30;
/// The bus: a twelve-metre city bus with a driver and twelve passengers. On a world with bus lines the
/// server drives them along the major roads, from stop to stop.
pub const KIND_BUS: u8 = 31;
/// The Pbv 302: an amphibious tracked troop carrier with a 20 mm automatic cannon in a small turret. It
/// floats, and its tracks paddle it slowly across open water.
pub const KIND_PBV: u8 = 32;
/// The AMV XA-361: an eight-wheeled armoured mortar carrier, its turret's two 120 mm tubes lobbing a
/// pair of bombs in quick succession before a reload.
pub const KIND_AMV: u8 = 33;
/// The Stridsbåt 90: a fast assault craft on waterjets, its driver working twin machine guns on the bow
/// and its gunner a 25 mm automatic cannon in a turret on the wheelhouse roof.
pub const KIND_CB90: u8 = 34;
/// The raft: a small inflatable river-rafting boat for two with a powerful outboard, light and shallow
/// enough to run a rapid.
pub const KIND_RAFT: u8 = 35;
/// A delivery's parcel lying on the ground (GAME-MODES.md#deliveries), dropped by a courier who died. Replicated as
/// a place and this kind.
pub const KIND_PARCEL: u8 = 36;
/// The air ambulance: an unarmed helicopter for a pilot and three passengers, with a shrouded tail fan.
pub const KIND_AIR_AMBULANCE: u8 = 37;
/// The EPA traktor: an old saloon cut down into a two-seat pickup and held to 30 km/h, a Swedish
/// teenager's first car.
pub const KIND_EPA: u8 = 38;
/// Someone who drives a car of the traffic (TRAFFIC.md): at its wheel, or on foot once they have
/// left it or been dragged out. Drawn as a soldier with nothing in hand.
pub const KIND_CIVILIAN: u8 = 39;
/// The period cars of the traffic, 1980 to 1995 (VEHICLE-KINDS.md#period-cars); the jeep and the sports car are two more.
/// The Saab 900 Turbo: a three-door hatchback with a wraparound windscreen, slow off the line and the
/// fastest of the everyday cars flat out.
pub const KIND_SAAB_900: u8 = 40;
/// The Saab 9000: a big, quick five-door hatchback with a turbo.
pub const KIND_SAAB_9000: u8 = 41;
/// The Volvo 240 estate: the brick, heavy, slow and softly sprung.
pub const KIND_VOLVO_240: u8 = 42;
/// The Volvo 740: a square-cut saloon, in the middle of the pack for pace.
pub const KIND_VOLVO_740: u8 = 43;
/// The Volkswagen Golf GTI: a light hot hatch, the quickest of the everyday cars off the line.
pub const KIND_GTI: u8 = 44;
/// The Volkswagen Transporter: a flat-fronted van for seven, tall and slow.
pub const KIND_TRANSPORTER: u8 = 45;
/// The Opel Kadett: a wedge-shaped five-door hatchback, the everyday small car.
pub const KIND_KADETT: u8 = 46;
/// The Opel Omega: a long, smooth saloon that cruises fast.
pub const KIND_OMEGA: u8 = 47;
/// The Ford Sierra: a rounded five-door family hatchback.
pub const KIND_SIERRA: u8 = 48;
/// The Ford Escort: a small, light, slow hatchback.
pub const KIND_ESCORT: u8 = 49;
/// A police car: a white Volvo 240 with a blue stripe, a light bar and a siren (`FLAG_SIREN`).
pub const KIND_POLICE_CAR: u8 = 50;
/// An ambulance on the road: a Transporter van with a light bar and a siren. Not the helicopter
/// (`KIND_AIR_AMBULANCE`).
pub const KIND_AMBULANCE: u8 = 51;
/// A police officer on foot or in a seat: a person the server runs, drawn as a soldier in a dark
/// blue uniform. Replicated as a civilian is.
pub const KIND_OFFICER: u8 = 52;
/// An ambulance medic on foot or in a seat: a person the server runs, drawn as a soldier in green
/// and yellow. Replicated as a civilian is.
pub const KIND_MEDIC: u8 = 53;
/// A police van: a Transporter van in police white and blue with a light bar and a siren, which
/// brings four armed officers.
pub const KIND_POLICE_VAN: u8 = 54;
/// The Strv 122: the heaviest tank, a Leopard 2 with a wedge turret, a driver, a gunner on the 120 mm
/// gun and a commander on a roof machine gun.
pub const KIND_STRV122: u8 = 56;
/// The Sentinel: a long, low black coupé with a red scanner sweeping across its nose and the cold-gas
/// thrusters: boost, hop and hover. Two seats.
pub const KIND_SCANNER: u8 = 57;
/// The Huey: an army transport helicopter with a pilot, a door gunner on a heavy machine gun in the
/// right-hand door, four more seats and a searchlight.
pub const KIND_HUEY: u8 = 58;
/// The Ion: a one-seat space fighter, a ball cockpit hung between two big flat wing panels, that
/// hovers, strafes and flies its nose to where its pilot looks, firing green blaster bolts.
pub const KIND_ION: u8 = 59;
/// The Anvil: a two-seat space bomber, a flat armoured arrowhead between two engine pods, that flies as
/// the Ion does but heavier, with a blaster on each pod, a blaster turret on its back and slow torpedoes
/// that go through any armour.
pub const KIND_ANVIL: u8 = 60;
/// The Skua: a one-seat delta-winged jet that hovers and flies as the Ion does, and folds into
/// `KIND_SKUA_ROBOT` where it stands or flies (`BUTTON_FOLD`).
pub const KIND_SKUA: u8 = 62;
/// The Skua on its legs: the jet's nose stood upright over two bird legs that its tail splits into, its
/// wings folded back as a cape and its engine pods swung out as arms. It walks, leaps on its thrusters
/// and folds back into `KIND_SKUA`.
pub const KIND_SKUA_ROBOT: u8 = 63;
/// The Spitfire: a one-seat fighter that flies as the Camel does, faster and tougher, with a 20 mm cannon in
/// each wing and the Camel's bombs.
pub const KIND_SPITFIRE: u8 = 64;
/// The Bv 206: a tracked carrier of two cars that bends at the joint between them, here a military ambulance. Not
/// the ambulance of the emergency services (`KIND_AMBULANCE`).
pub const KIND_BV206: u8 = 65;
/// The HIMARS: a six-wheeled truck that stands still to raise a pack of six guided rockets off its back.
pub const KIND_HIMARS: u8 = 66;
/// The HIMARS's guided rocket, flown from its nose by the gunner who fired it, as `KIND_MISSILE` is.
pub const KIND_GMLRS: u8 = 67;
/// The Pe-2: a light bomber with two engines, a crew of two and twelve bombs.
pub const KIND_PE2: u8 = 68;
/// The army jeep: a short, open four-by-four with a roll cage and four seats.
pub const KIND_ARMY_JEEP: u8 = 69;
/// A soldier who is an army's officer (GAME-MODES.md#the-front): replicated as a soldier is, and drawn in
/// a peaked cap and a dark tunic, so they can be told from the rest.
pub const KIND_COMMANDER: u8 = 70;
/// The transport plane: two engines, a ramp in its tail, and a hold for two vehicles that go down by parachute.
pub const KIND_CARGO_PLANE: u8 = 71;
/// An ape (APE.md): a player in a headset who has become one, and swings along on their hands.
pub const KIND_APE: u8 = 61;

/// Fixed simulation rate, in ticks per second.
pub const TICK_RATE: u32 = 60;
/// Seconds per simulation tick.
pub const TICK_DT: f32 = 1.0 / TICK_RATE as f32;
/// A snapshot is sent every this many ticks (60 / 2 = 30 Hz).
pub const SNAPSHOT_EVERY: u32 = 2;

/// Players admitted to the single room. Interest management and the packet budget (`MAX_PACKET`)
/// keep a snapshot within one datagram however many of them are in view.
pub const MAX_PLAYERS: usize = 64;
/// The two sides of a battle (GAME-MODES.md#the-battle), as `ProfileEntry::team`, and the outfits they wear.
pub const TEAM_BLUE: u8 = 10;
pub const TEAM_RED: u8 = 11;
/// A battle nobody won, where a side's team would stand for who did.
pub const BATTLE_DRAW: u8 = 1;
pub const BLUE_COLOR: u8 = 4;
pub const RED_COLOR: u8 = 0;
/// Outfit colours a player can pick from (`client/src/profile.ts` holds the colours themselves).
pub const PLAYER_COLOR_COUNT: u8 = 12;
/// Spawn points a player may choose, used in turn each time they spawn.
pub const MAX_SPAWNS: usize = 5;
/// Longest player name, in characters.
pub const MAX_NAME_CHARS: usize = 16;
/// The largest datagram either side sends, bytes; bigger ones are dropped unread. QUIC starts every
/// connection at a 1200-byte packet and only grows it once path MTU discovery has probed (and never on
/// some VPN and mobile paths), and its header, the AEAD tag and the datagram and WebTransport framing
/// take about 50 of those 1200, so a snapshot filled to this still fits the smallest path.
pub const MAX_PACKET: usize = 1100;
/// A player is sent the entities, vehicles and effects within this many metres of their soldier
/// (measured on the ground plane), and keeps them until they are `INTEREST_HYSTERESIS` further out,
/// so something at the edge does not flicker in and out.
pub const INTEREST_RADIUS: f32 = 300.0;
pub const INTEREST_HYSTERESIS: f32 = 40.0;
/// Snapshots the server remembers per player to diff against, and the client remembers to
/// rebuild from. The client keeps at least as many as the server, so any baseline the server
/// still offers is one the client still has. At 30 Hz, 32 is about a second.
pub const BASELINE_WINDOW: usize = 32;
pub const BASELINE_WINDOW_CLIENT: usize = 64;
/// Each input datagram repeats this many of the most recent frames, so a lost packet costs nothing.
pub const INPUT_REDUNDANCY: usize = 4;

/// Input buttons, as bits of `InputFrame::buttons`.
pub const BUTTON_JUMP: u32 = 1 << 0;
pub const BUTTON_RUN: u32 = 1 << 1;
pub const BUTTON_USE: u32 = 1 << 2;
/// Gunner's trigger. Held to keep firing; the gun's reload paces it.
pub const BUTTON_FIRE: u32 = 1 << 3;
/// Aim held (right mouse): looks down the scope of a gun that has one, and tightens any gun's spread.
pub const BUTTON_ALT: u32 = 1 << 4;
/// Held to crouch: slower, and a lower eye.
pub const BUTTON_CROUCH: u32 = 1 << 5;
/// One press, sent with run and crouch held: starts a slide. Like a jump it is not repeated.
pub const BUTTON_SLIDE: u32 = 1 << 6;
/// One press: reload the selected gun. Like a jump it is not repeated.
pub const BUTTON_RELOAD: u32 = 1 << 7;
/// Held to lie down: slower, and a low eye. Lets go to stand again, if there is room overhead.
pub const BUTTON_PRONE: u32 = 1 << 8;
/// One press: hitch a free mortar to the car in front of you, or unhitch the one it tows. Like a jump it is not repeated.
pub const BUTTON_HITCH: u32 = 1 << 9;
/// Held by a mortar's gunner to walk the range dial out and in (W and S).
pub const BUTTON_RANGE_UP: u32 = 1 << 10;
pub const BUTTON_RANGE_DOWN: u32 = 1 << 11;
/// One press: open or cut the parachute while in the air, or, for a Titan's pilot, send up a missile
/// from its shoulder (G). Like a jump it is not repeated.
pub const BUTTON_CHUTE: u32 = 1 << 12;
/// One press, at a gun that has two kinds of round: load the other one (Q). Like a jump it is not repeated.
pub const BUTTON_AMMO: u32 = 1 << 13;
/// One press: the headlamp on or off (L). Like a jump it is not repeated.
pub const BUTTON_LAMP: u32 = 1 << 14;
/// Puts skis on or takes them off, in a winter world, nearly still (`SKI_CLIP_SPEED`).
pub const BUTTON_SKIS: u32 = 1 << 15;
/// Held while the player looks in first person (B): the camera is the eye, so a shot or a brick goes
/// straight along the look from the eye (the head, in a seat) rather than along the line from behind the
/// shoulder, and a gunner looks from the gun's sight (`SIGHT_EYE_UP` over its pivot).
pub const BUTTON_FIRST_PERSON: u32 = 1 << 16;
/// A tank's smoke dischargers: a salvo of smoke canisters thrown ahead of the turret (`Fire::Salvo`).
pub const BUTTON_SMOKE: u32 = 1 << 17;
/// One press: the siren and the beacons on or off, for whoever is at the wheel of a vehicle that has
/// them (`vehicles::has_siren`), N. Like a jump it is not repeated.
pub const BUTTON_SIREN: u32 = 1 << 18;
/// One press: a kind with two forms (`VehicleDef::folds`) folds into its other one (Y). The server
/// acts on the press alone, so holding it folds once.
pub const BUTTON_FOLD: u32 = 1 << 19;
/// Held, an ape's left hand grips what it is on or within `APE_GRAB` of and does not come off it
/// however it is pulled: how a wall or a trunk is climbed. `BUTTON_GRAB_RIGHT` is its right hand's.
pub const BUTTON_GRAB_LEFT: u32 = 1 << 20;
pub const BUTTON_GRAB_RIGHT: u32 = 1 << 21;

/// A machine with two forms folds only while it is this upright (the Y of its up axis): not on its
/// side, on its back or mid-roll.
pub const FOLD_UPRIGHT: f32 = 0.8;

/// Soldier movement, in metres and seconds.
pub const WALK_SPEED: f32 = 4.0;
pub const RUN_SPEED: f32 = 7.5;
/// Crouching overrides running.
pub const CROUCH_SPEED: f32 = 2.0;
/// Lying down overrides both: crawling.
pub const PRONE_SPEED: f32 = 1.0;
/// A slide is a burst of knockback along the run direction that bleeds off slowly while crouch is held.
pub const SLIDE_SPEED: f32 = 12.0;
pub const SLIDE_KEEP: f32 = 0.96;
/// A new slide can start once the last has slowed below this, in m/s.
pub const SLIDE_RETRIGGER: f32 = 1.0;
/// Above this much leftover velocity, a grounded crouching player is sliding.
pub const SLIDE_MIN_SPEED: f32 = 2.0;
/// A rested jump's take-off speed, m/s: 1.6 times the height of a winded one (`JUMP_SPEED_WINDED`), as height goes by its square.
pub const JUMP_SPEED: f32 = 8.22;
pub const JUMP_SPEED_WINDED: f32 = 6.5;
/// Stamina on foot, in whole points so the server and the prediction agree on it exactly. Running on the
/// ground spends `STAMINA_RUN_DRAIN` a tick (a full bar lasts 5 s) and a jump `STAMINA_JUMP_COST`;
/// otherwise, with a foot down, `STAMINA_REFILL` a tick comes back. In the air it neither drains nor fills.
pub const STAMINA_FULL: u16 = 6000;
pub const STAMINA_RUN_DRAIN: u16 = 20;
pub const STAMINA_JUMP_COST: u16 = 900;
pub const STAMINA_REFILL: u16 = 15;
/// Once it runs out the player is winded: running is walking and a jump is a `JUMP_SPEED_WINDED` one,
/// until this much has come back.
pub const STAMINA_RECOVER: u16 = 1800;
pub const GRAVITY: f32 = 20.0;
/// Knockback (a car hitting a soldier) is a horizontal velocity added to the walking velocity.
/// Each tick it keeps this fraction of itself: quickly on the ground, barely in the air.
pub const KNOCK_KEEP_GROUND: f32 = 0.92;
pub const KNOCK_KEEP_AIR: f32 = 0.99;
/// Below this speed (m/s) knockback is dropped, so it always dies out exactly.
pub const KNOCK_MIN_SPEED: f32 = 0.05;
/// Fastest knockback the wire can carry and the server will give, m/s.
pub const KNOCK_MAX_SPEED: f32 = 20.0;
/// Terminal fall speed, so `vy` always fits its i16 cm/s wire field.
pub const MAX_FALL_SPEED: f32 = 50.0;
/// Parachute. An open canopy settles the fall at this speed, m/s; a faster fall is braked at `CHUTE_DRAG` m/s².
pub const CHUTE_DESCENT: f32 = 5.0;
pub const CHUTE_DRAG: f32 = 40.0;
/// Glide speed under a canopy: full forward, backward (braking) and sideways, m/s.
pub const CHUTE_FORWARD: f32 = 15.0;
pub const CHUTE_BACK: f32 = 3.0;
pub const CHUTE_SIDE: f32 = 8.0;
/// How much of the gap to the wanted glide velocity is closed each tick: a canopy turns lazily.
pub const CHUTE_STEER: f32 = 0.03;
/// Where the canopy's risers leave the shoulders, metres over the feet, and where the fists are closed on them from
/// there, metres: out to each side, up and ahead. The model of the canopy and the pose under it are built to these.
pub const CHUTE_HARNESS: f32 = 1.4;
pub const CHUTE_GRIP: [f32; 3] = [0.26, 0.36, 0.1];
/// The three canopies a vehicle dropped from an aeroplane hangs from (VEHICLES.md#dropped-by-parachute): the seconds after it is let go of until they begin
/// to fill and that they take to, how fast it comes down under them, m/s, and how fast they glide towards where it is to stand, m/s.
pub const CARGO_CHUTE_OPENS: f32 = 0.6;
pub const CARGO_CHUTE_FILLS: f32 = 1.8;
pub const CARGO_CHUTE_SINK: f32 = 6.5;
pub const CARGO_CHUTE_GLIDE: f32 = 4.0;
/// Falling (SOLDIER.md#falling-and-the-parachute). A landing as hard as a fall from this high, metres, hurts and knocks
/// down, evenly more the higher it was, up to all of a soldier's health from `FALL_FULL_HEIGHT`.
pub const FALL_SAFE_HEIGHT: f32 = 6.0;
pub const FALL_FULL_HEIGHT: f32 = 15.0;
/// Respawns drop in from this far above the ground, metres, with the canopy open.
pub const SPAWN_ALTITUDE: f32 = 100.0;

/// A river runs white from the first of these speeds of its current, m/s, and all of it is white by
/// the second. The importer makes its foam there (`riverflow::foam`) and the water shader whitens it.
pub const WHITE_WATER_SPEEDS: [f32; 2] = [1.5, 3.2];
/// The colour of a river's water where it is deep, sRGB red, green and blue, on a world that does
/// not set its own (`Manifest::river_tint`): the brown-green of a northern forest river, stained by
/// the bogs it drains.
pub const RIVER_TINT: [u8; 3] = [87, 82, 42];

/// Swimming (SOLDIER.md#swimming). Depths, the float height and whether the eyes are under all follow the
/// waves on the water (`shared::waves`). Water this deep over the feet, metres, floats a soldier off them: wading turns
/// into swimming. Swimming stops once it is no deeper than `SWIM_LEAVE_DEPTH`, so the change does not
/// flicker on a bank; a swimmer floating at `SWIM_FLOAT` has exactly `SWIM_DEPTH` over the feet.
pub const SWIM_DEPTH: f32 = 1.3;
pub const SWIM_LEAVE_DEPTH: f32 = 1.1;
/// How far below the still surface a floating swimmer's capsule centre is, metres: the eye
/// (`EYE_HEIGHT` over the centre) is just out of the water.
pub const SWIM_FLOAT: f32 = 0.45;
/// Swimming speed, m/s, and with run held, which spends stamina as running does.
pub const SWIM_SPEED: f32 = 2.0;
pub const SWIM_FAST_SPEED: f32 = 3.2;
/// Space kicks a swimmer up at this speed, m/s, and crouch takes them down at `SWIM_SINK`.
pub const SWIM_RISE: f32 = 1.6;
pub const SWIM_SINK: f32 = 1.4;
/// A diver who is not swimming drifts up at this speed, m/s.
pub const SWIM_DRIFT: f32 = 0.5;
/// A swimmer this far below the float height, metres, is under: looking up or down steers where they
/// swim. Above it the water floats them back up unless they are diving, so nobody hangs just under the
/// surface with their eyes in and out of it.
pub const SWIM_UNDER: f32 = 0.9;
/// At the surface, swimming forward while looking down by more than this, radians (52°, near the feet),
/// dives: far past where the camera looks while swimming along, so only a swimmer who means it goes under.
pub const SWIM_DIVE_PITCH: f32 = 0.9;
/// A dive from the surface goes down at least this fast, m/s, until the swimmer is under (`SWIM_UNDER`).
pub const SWIM_DUCK: f32 = 1.5;
/// How hard the water pulls a swimmer back to the float height, m/s for each metre off it.
pub const SWIM_BUOYANCY: f32 = 4.0;
/// How fast a swimmer's vertical speed comes round to what they want, m/s², plus `SWIM_DRAG` m/s²
/// for every m/s it is off: a plunge from a height is braked hard, a stroke changes gently.
pub const SWIM_ACCEL: f32 = 6.0;
pub const SWIM_DRAG: f32 = 3.0;
/// Each tick in the water knockback keeps this fraction of itself.
pub const SWIM_KNOCK_KEEP: f32 = 0.9;
/// A swimmer climbs out over a bank or a jetty's edge this high, metres, and up slopes this steep, degrees.
pub const SWIM_CLIMB: f32 = 0.6;
pub const SWIM_CLIMB_DEG: f32 = 75.0;
/// Air held on one breath, ticks (30 s at `TICK_RATE`), and air regained every tick with the eyes out
/// of the water (empty to full in 5 s).
pub const BREATH_FULL: u16 = 1800;
pub const BREATH_REFILL: u16 = 6;
/// Out of air, a diver drowns: this much off the torso every `DROWN_EVERY` ticks (15 hp a second, so
/// full health lasts 10 s) until they come up for air.
pub const DROWN_DAMAGE: u8 = 15;
pub const DROWN_EVERY: u16 = 60;

/// Soldier collision capsule. Total height is `2 * (half_height + radius)` = 1.7 m, with the
/// body origin at the capsule centre.
pub const CAPSULE_HALF_HEIGHT: f32 = 0.5;
pub const CAPSULE_RADIUS: f32 = 0.35;
/// Lying down, the body is a ball of this radius (0.6 m across) resting on the ground. Its bottom is
/// where the standing capsule's is, so going prone drops the centre by `STAND_CENTRE - PRONE_CENTRE`.
pub const PRONE_RADIUS: f32 = 0.3;
/// Capsule-centre height above the feet, standing and prone.
pub const STAND_CENTRE: f32 = CAPSULE_HALF_HEIGHT + CAPSULE_RADIUS;
pub const PRONE_CENTRE: f32 = PRONE_RADIUS;
/// Stance, as `replicated::Flags::stance` on the wire. Crouching is a held button, not a stance.
pub const STANCE_STANDING: u8 = 0;
pub const STANCE_PRONE: u8 = 1;
/// Hanging under an open parachute.
pub const STANCE_CHUTE: u8 = 2;
/// Knocked down by a blast: thrown, then lying helpless until they start to get up (`Character::lying`, SOLDIER.md#knockdown).
pub const STANCE_DOWN: u8 = 3;
/// Hands up: a bot that has given in.
pub const STANCE_SURRENDER: u8 = 4;
/// Swimming in deep water with the head out (`Character::swimming`). The gun is put away.
pub const STANCE_SWIM: u8 = 5;
/// Swimming under the water, the eyes below its surface: holding the breath (`BREATH_FULL`).
pub const STANCE_DIVE: u8 = 6;
/// A zombie climbing out of the ground (`ZOMBIE_RISE_TICKS`): it neither moves nor claws until it is up.
pub const STANCE_RISE: u8 = 7;
/// A dead player come back as a ghost (SOLDIER.md#ghosts): a shadowy cloud that flies through everything and
/// can touch nothing, and nothing can touch it.
pub const STANCE_GHOST: u8 = 8;
/// A ghost taking shape again (`GHOST_FORM_TICKS`): a dark swirl sinking to the ground, still
/// untouchable and unable to act, that stands up as the soldier.
pub const STANCE_FORM: u8 = 9;
/// A blast that throws a soldier at least this hard, m/s, knocks them down.
pub const KNOCKDOWN_POWER: f32 = 7.0;
/// Ticks a bot or a civilian lies there once landed: this many at `KNOCKDOWN_POWER`, rising evenly to
/// `KNOCKDOWN_MAX_TICKS` at `KNOCK_MAX_SPEED`. A person lies for `KNOCKDOWN_SETTLE_TICKS`.
pub const KNOCKDOWN_MIN_TICKS: u8 = 48;
pub const KNOCKDOWN_MAX_TICKS: u8 = 150;
/// Someone knocked down has come to rest once they slide no faster than this, m/s, and does not start
/// getting up until this many ticks later, for the body to finish falling over. A person lies no
/// longer than that.
pub const KNOCKDOWN_REST_SPEED: f32 = 0.5;
pub const KNOCKDOWN_SETTLE_TICKS: u8 = 4;
/// Ticks getting up off the ground takes, the last of `Character::down` (the `getup_back` clip at the
/// pace it was made at, and `getup_front` at about two and a half times Mixamo's): they are held where
/// they are and can do nothing until they are on their feet.
pub const GETUP_TICKS: u8 = 90;
// The lying and the getting up are counted together, in a byte.
const _: () = assert!(KNOCKDOWN_MAX_TICKS as u32 + GETUP_TICKS as u32 <= u8::MAX as u32);
/// A round that hits above this height over the capsule centre hit the head: above the dummy's neck,
/// 1.42 m over its feet.
pub const HEAD_ZONE_Y: f32 = 0.57;
/// A blast that kills with at least this much damage takes the limb nearest it off the body.
pub const BLAST_TAKES_LIMB: u8 = 60;
/// A soldier mends by themselves: once they have gone `MEND_DELAY_SECONDS` unhurt, they heal evenly back to
/// full over `MEND_SECONDS` from nothing. Bots and zombies do not mend.
pub const MEND_SECONDS: f32 = 60.0;
pub const MEND_DELAY_SECONDS: f32 = 5.0;

/// The body's coarse zones, for a round that passes between its parts (`shared::anatomy`) and for what is no round.
/// One below this height over the capsule centre hit a leg (below the dummy's pelvis, 0.8 m
/// up), and one between there and the head this far or more to the side of the body's middle (past the
/// sides of its chest), an arm.
pub const HIP_ZONE_Y: f32 = -0.05;
pub const ARM_ZONE_X: f32 = 0.18;
/// How far out a round finds a soldier from the middle of their body: wider than the 0.35 m they
/// move with, for the arms as they are drawn.
pub const HURT_RADIUS: f32 = 0.43;

/// Character controller tuning. The client builds its Rapier controller from the same values.
pub const CONTROLLER_OFFSET: f32 = 0.02;
pub const MAX_SLOPE_CLIMB_DEG: f32 = 50.0;
pub const AUTOSTEP_HEIGHT: f32 = 0.35;
pub const AUTOSTEP_MIN_WIDTH: f32 = 0.2;
/// How far below its feet a standing character is pulled back onto the ground when it walks off
/// a slope, metres. Without it, running downhill is a series of small falls.
pub const SNAP_DISTANCE: f32 = 0.3;
/// Share of walking speed lost per unit of grade (height over distance) going uphill, and the least
/// that can leave. A 10% climb costs 15%; the steepest is a slog. Going down costs nothing, and gives
/// nothing: any faster and a runner leaves the ground.
pub const SLOPE_CLIMB_DRAG: f32 = 1.5;
pub const SLOPE_SCALE_MIN: f32 = 0.4;
/// Share of walking speed stony ground takes at its stoniest (`Tile::stones`), for cobbles and for a
/// boulder field's blocks: ISOM's grades come out near slow running 0.85, walk 0.6 and fight 0.4.
pub const STONY_DRAG: f32 = 0.6;
pub const BOULDER_DRAG: f32 = 0.66;
/// Further than this above the terrain, metres, a soldier is on a roof or a bridge, and its slope is not theirs.
pub const SLOPE_MAX_CLEARANCE: f32 = 2.0;

/// Anything that falls below this is respawned (e.g. a player squeezed through a gap in the mesh).
pub const KILL_Y: f32 = -50.0;

/// Vehicles. Chassis and wheel geometry are shared with the client, which draws the car from them.
/// Body-local axes: +X right, +Y up, -Z forward (yaw 0 faces -Z, like a soldier).
/// Seats in a jeep.
pub const CAR_SEATS: usize = 4;
/// The most seats any vehicle has (the bus); bounds the seat list of any vehicle.
pub const MAX_SEATS: usize = 13;
/// Vehicles in the world; bounds the vehicle list in a snapshot. The map editor's placed vehicles and the
/// drones players launch share it, so it leaves room past the editor's full count for drones to launch into.
pub const MAX_VEHICLES: usize = 512;
/// A player can enter a vehicle whose centre is within this distance of their capsule centre.
pub const ENTER_RADIUS: f32 = 4.0;
/// How far a car's door swings open, radians, and the damage it takes before it comes off (VEHICLES.md#doors).
pub const DOOR_SWING: f32 = 1.1;
pub const DOOR_HP: u8 = 120;
/// How far a door in the back wall swings open, radians: past square to the wall, out of the way.
pub const BACK_DOOR_SWING: f32 = 1.75;
/// How far a gull wing lifts open about its roof hinge, radians: up past level, clear of a head.
pub const GULL_SWING: f32 = 1.4;
/// How long a door takes to swing open or shut, seconds: who gets out waits for it to open first.
pub const DOOR_OPEN_S: f32 = 0.25;
/// How long getting out of a seat by its door takes, once the door is open, seconds; getting in
/// takes as long, the same moves the other way round.
pub const STEP_OUT_S: f32 = 0.8;
/// How long after they are out someone shuts the door behind them, seconds.
pub const DOOR_SHUT_S: f32 = 0.25;
/// How hard the air pushes on a door standing open, per (m/s)² of the wind across it, over the door's
/// mass, per metre: driving forwards blows an open door shut, reversing blows it open.
pub const DOOR_AIR: f32 = 0.03;
/// How fast a swinging door's hinge slows its swing, per second.
pub const DOOR_DAMPING: f32 = 1.5;
/// A door left standing still on its hinge stays where it is until something swings it harder than
/// this, radians a second squared: a parked car's door on a gentle slope stays open.
pub const DOOR_HINGE_HOLD: f32 = 1.0;
/// A door that slams onto its open stop faster than this, radians a second, is wrenched by it, and
/// takes `DOOR_STOP_HURT` for each radian a second over.
pub const DOOR_STOP_TEAR: f32 = 2.0;
pub const DOOR_STOP_HURT: f32 = 80.0;
/// A door held against its open stop harder than this, radians a second squared (by the wind of a car
/// reversing fast), is bent past it, and takes `DOOR_STRAIN_HURT` a second for each radian a second
/// squared over.
pub const DOOR_STOP_STRAIN: f32 = 1.5;
pub const DOOR_STRAIN_HURT: f32 = 150.0;
/// How much of its swing a door keeps as it bounces back off its open stop.
pub const DOOR_STOP_BOUNCE: f32 = 0.3;
/// An open door that snags on something going faster than this past it, m/s, is torn off at once.
pub const DOOR_SNAG_TEAR: f32 = 2.5;
/// What an open door takes for each second it scrapes past something slower than `DOOR_SNAG_TEAR`,
/// for each m/s it goes past it.
pub const DOOR_SNAG_HURT: f32 = 60.0;
/// Where someone who got out by a door stands: this far out from the side of the body, metres, and
/// this share of the way back along the door from its hinge, in the gap between the open door and the car.
pub const STEP_OUT_SIDE: f32 = 0.55;
pub const STEP_OUT_BACK: f32 = 0.7;
/// Leaving a car going faster than this, m/s, is bailing out: no door, no climbing out, but falling out
/// onto the road at the car's speed, knocked down.
pub const BAIL_SPEED: f32 = 6.0;

/// Gravity acting on vehicle bodies. Soldiers use `GRAVITY`; the ray-cast suspension is tuned
/// around the real-world value.
pub const CAR_GRAVITY: f32 = 9.81;

/// Highest relief a world may have, metres from its lowest dry ground (y = 0) to its highest. The
/// importer refuses more; the boundary walls reach above it, and fliers find the terrain under them by
/// a ray from just over it.
pub const MAX_RELIEF: f32 = 1500.0;

pub const ROCKET_ACCEL: f32 = 110.0;
pub const ROCKET_MAX_SPEED: f32 = 170.0;
/// The blast of an autocannon round: a third of a tank shell's radius, a third of its damage.
pub const CANNON_RADIUS: f32 = EXPLOSION_RADIUS / 3.0;
pub const CANNON_DAMAGE: f32 = EXPLOSION_DAMAGE / 3.0;
pub const CANNON_KNOCK: f32 = EXPLOSION_KNOCK / 2.0;

pub const GUN_COOL: f32 = 1.0;
pub const GUN_UNJAM: f32 = 77.0;
pub const BOMB_RADIUS: f32 = 6.0;
pub const BOMB_DAMAGE: f32 = 110.0;
pub const BOMB_KNOCK: f32 = 16.0;

/// Craters (DESTRUCTION.md#craters): anything explosive that bursts on the ground dents it in a smooth bowl
/// `radius` metres across the way out and `depth` metres deep at the middle. The lighter blasts dig
/// about 0.8 of their blast radius, as the tank shell does.
pub const CRATER_SHELL_RADIUS: f32 = 5.6;
pub const CRATER_SHELL_DEPTH: f32 = 0.55;
pub const CRATER_MORTAR_RADIUS: f32 = 8.8;
pub const CRATER_MORTAR_DEPTH: f32 = 0.7;
pub const CRATER_BOMB_RADIUS: f32 = 7.0;
pub const CRATER_BOMB_DEPTH: f32 = 0.9;
pub const CRATER_ROCKET_RADIUS: f32 = 4.0;
pub const CRATER_ROCKET_DEPTH: f32 = 0.4;
pub const CRATER_GRENADE_RADIUS: f32 = 3.5;
pub const CRATER_GRENADE_DEPTH: f32 = 0.3;
pub const CRATER_CANNON_RADIUS: f32 = 2.0;
pub const CRATER_CANNON_DEPTH: f32 = 0.2;
pub const CRATER_EGG_RADIUS: f32 = 5.0;
pub const CRATER_EGG_DEPTH: f32 = 0.5;
/// A shell digs only if it bursts within this far above the terrain, metres: not on a roof or in the air.
pub const CRATER_REACH: f32 = 1.5;
/// A `ShotEvent`'s `yaw` and `dip` when what went off had no heading: straight down.
pub const SHOT_NO_YAW: i16 = 0;
pub const SHOT_NO_DIP: u8 = 255;
/// How much of its contact with the ground a burst keeps when its shell struck a vehicle and not the
/// ground itself (`CraterEntry::contact`): the crater is marked as one blown from above.
pub const CRATER_DIRECT_CONTACT: f32 = 0.5;
/// How deep under the still water a gun's round, hitscan or in flight, goes before the water has
/// stopped it, metres, and the most it goes through the water on the way, metres: enough for a
/// submarine's sail just under the surface, not for one at periscope depth.
pub const ROUND_WATER_DEPTH: f32 = 1.0;
pub const ROUND_WATER_PATH: f32 = 4.0;
/// The same for a shell or a rocket, metres: it reaches a submarine's hull at periscope depth. What it
/// meets under there is struck as it would be in the air; what it does not, it bursts on the surface.
pub const SHELL_WATER_DEPTH: f32 = 3.5;
pub const SHELL_WATER_PATH: f32 = 12.0;
/// However many craters land on a place, the ground goes no lower than this under what it was, metres.
pub const CRATER_MAX_DEPTH: f32 = 1.5;
/// The most craters whose marks a joiner is sent (the oldest are dropped first). Their heights are sent whole, in `Dug`.
pub const CRATER_MAX_KEPT: usize = 2000;
/// A crater's scorch fades out over this long, seconds; then it is forgotten. Its hole stays.
pub const CRATER_FADE_SECONDS: u32 = 30 * 60;
/// Craters heal (DESTRUCTION.md#craters, "Healing"): ground a crater dug goes back to what the importer left this
/// long after the last crater that dug it, seconds, once nobody can see it happen.
pub const CRATER_HEAL_SECONDS: u32 = 7 * 60;
/// The world does not heal (craters filling in, trees growing back, fences mended) where a player is
/// nearer than this, metres on the ground plane, so that nobody sees it happen.
pub const HEAL_CLEAR: f32 = 400.0;
/// Ground does not heal while anything (a soldier, a vehicle, an item, a placed cube) is within this
/// of it, metres, so that nothing is buried as the ground rises.
pub const CRATER_HEAL_MARGIN: f32 = 4.0;
/// How often the server looks for ground to heal and trees to grow, ticks.
pub const HEAL_CHECK_TICKS: u32 = 60;

/// Regrowth (DESTRUCTION.md#regrowth): a felled tree grows back through stages, each but the first taken only
/// where nobody can see it. `GROWN_LOG`: it lies felled. `GROWN_CLEARED`: the log has sunk into the ground, and
/// nothing is there. `GROWN_SAPLING`: a sapling stands, not solid. `GROWN_YOUNG`: a young tree, solid, which can
/// be felled again. `GROWN_WHOLE`: as it was.
/// A broken piece of fence or wall goes from `GROWN_LOG` (broken) straight to `GROWN_WHOLE`.
pub const GROWN_LOG: u8 = 0;
pub const GROWN_CLEARED: u8 = 1;
pub const GROWN_SAPLING: u8 = 2;
pub const GROWN_YOUNG: u8 = 3;
pub const GROWN_WHOLE: u8 = 4;
/// How big a sapling and a young tree are, as a share of the tree they grow into: drawn, and for a
/// young tree its trunk and its health too.
pub const TREE_SAPLING_SCALE: f32 = 0.25;
pub const TREE_YOUNG_SCALE: f32 = 0.6;
/// A felled tree lies this long before it sinks into the ground, seconds, whoever is watching: logs left lying
/// would hide the view. A client takes `TREE_SINK_SECONDS` to lower it out of sight.
pub const LOG_CLEAR_SECONDS: u32 = 30;
pub const TREE_SINK_SECONDS: f32 = 2.0;
/// When each stage after that may come, seconds after the tree was felled.
pub const REGROW_SAPLING_SECONDS: u32 = 4 * 60;
pub const REGROW_YOUNG_SECONDS: u32 = 9 * 60;
pub const REGROW_WHOLE_SECONDS: u32 = 15 * 60;
/// When a broken piece of fence or wall may be mended, seconds after it broke.
pub const LINE_MEND_SECONDS: u32 = 15 * 60;
/// What becomes solid again waits while anything is within this of it, metres: a tree's trunk, a piece
/// of fence or wall.
pub const REGROW_CLEARANCE: f32 = 1.0;

/// The tank gun.
pub const SHELL_COOLDOWN_TICKS: u32 = 90;
/// Speed a shell leaves the muzzle at, m/s. It falls under `GRAVITY` from there, so at 100 m it has
/// dropped about 5 m and at 200 m about 20.
pub const SHELL_SPEED: f32 = 140.0;
/// A sniper round flies at twice a tank shell's speed, m/s, and falls under a quarter of gravity, so
/// at 200 m (0.7 s) it has dropped about 1 m.
pub const BULLET_SPEED: f32 = 2.0 * SHELL_SPEED;
pub const BULLET_GRAVITY_SCALE: f32 = 0.25;

/// A tank's smoke dischargers (`Fire::Salvo`): how many canisters a salvo throws, fanned across this
/// many radians ahead of the turret, at this speed, m/s, and this far above level, radians, so they
/// land in an arc about 20-30 m out.
pub const SMOKE_CANISTERS: u8 = 4;
pub const SMOKE_FAN: f32 = 1.2;
pub const SMOKE_SPEED: f32 = 16.0;
pub const SMOKE_LIFT: f32 = 0.45;
/// Salvos a tank carries, ticks between two, and ticks after the last before the crew has them all
/// loaded again.
pub const SMOKE_SALVOS: u8 = 2;
pub const SMOKE_COOLDOWN_TICKS: u32 = 3 * TICK_RATE;
pub const SMOKE_RELOAD_TICKS: u32 = 60 * TICK_RATE;
/// How long a canister smokes, ticks from when it is thrown.
pub const SMOKE_TICKS: u32 = 30 * TICK_RATE;
/// How long its cloud takes to grow to full size, ticks, and how long it takes to thin away at the end
/// of `SMOKE_TICKS`.
pub const SMOKE_BLOOM_TICKS: u32 = 3 * TICK_RATE;
pub const SMOKE_THIN_TICKS: u32 = 5 * TICK_RATE;
/// A canister's cloud at full size: a ball this wide, metres, its middle this high over the canister.
/// Bots cannot see through it (`smoke_cover`), and the client draws its puffs within it.
pub const SMOKE_RADIUS: f32 = 7.0;
pub const SMOKE_RISE: f32 = 4.0;
/// A canister as a ball, metres, for where it comes to rest.
pub const SMOKE_CANISTER_RADIUS: f32 = 0.08;
/// Where the camera behind a mounted gun sits: this far back from the gun's pivot along the look, and
/// this far above that, looking along the look. The middle of the screen is that ray, and the server
/// points the gun at what the ray meets (`MountDef::eye`), so a round goes where the reticle is.
/// A gunner's: an RG-32's, a helicopter's nose gun, a plane's rear gun, a Pak's.
pub const GUNNER_BACK: f32 = 6.5;
pub const GUNNER_UP: f32 = 2.6;
/// Behind the turret's gun of a tank or a tracked carrier, as high as any gunner's, the driver's view too when they
/// are alone: far enough back that a look from the side shows the road wheels and the tracks.
pub const TANK_AIM_BACK: f32 = 10.0;
/// Over the shoulder of the gunner on a tank's roof.
pub const ROOF_AIM_BACK: f32 = 3.5;
pub const ROOF_AIM_UP: f32 = 1.2;
/// Behind a walker's guns or a tupp's eyes, high enough to see over the cab.
pub const WALKER_AIM_BACK: f32 = 12.0;
pub const WALKER_AIM_UP: f32 = 5.0;
/// Behind a Strv S's gun trunnion.
pub const STRV_AIM_BACK: f32 = 11.0;
pub const STRV_AIM_UP: f32 = 3.6;
/// How far the camera's ray is followed to find what a mounted gun's reticle is on, metres, when the
/// gun's own reach does not say.
pub const MOUNT_AIM_RANGE: f32 = 1500.0;
/// A gun sight's eye sits this far above the gun's pivot, on the mantlet, and looks along the look.
pub const SIGHT_EYE_UP: f32 = 0.5;
/// How quickly, seconds, a mounted gun's lay eases to a new distance when the reticle moves onto
/// something nearer or further: long enough that the barrel glides, short enough to be laid before a
/// shot is lined up. Eased in proportion (a log scale), so 10 m to 300 m takes as long as 300 m to 10 m.
pub const MOUNT_AIM_EASE: f32 = 0.25;
/// Out to this far, metres, a mounted gun's barrel is raised for the shell's fall and the shell lands
/// where the reticle is; further off it falls short of it, and the gunner aims high to make up the rest.
pub const MOUNT_ZERO_RANGE: f32 = 100.0;
/// The reticle camera is lifted to stay this far above the ground, metres, still looking along the look.
pub const MOUNT_EYE_CLEARANCE: f32 = 0.3;
/// A gun fired with aim held scatters over this fraction of its hip-fire cone (a bot's shot, a shotgun's pellets).
pub const AIM_SPREAD_SCALE: f32 = 0.25;
/// How long a shell flies before it bursts where it is.
pub const SHELL_TTL_TICKS: u32 = 6 * TICK_RATE;
/// Speed a fired shell takes from the tank, m/s, backwards along the barrel.
pub const SHELL_RECOIL: f32 = 1.6;

/// The tow point sits this far behind a car's rear face, metres.
pub const TOW_BACK: f32 = 0.25;
/// How close a mortar's tongue must be to a car's tow point to hitch, metres.
pub const HITCH_REACH: f32 = 2.5;
/// A hitch or an unhitch needs the car at a near standstill, m/s.
pub const HITCH_MAX_SPEED: f32 = 1.5;
pub const EXPLOSION_RADIUS: f32 = 7.0;
/// Knockback speed at the centre of a blast, m/s; it fades to zero at the edge.
pub const EXPLOSION_KNOCK: f32 = 18.0;

/// The backpack mode (GAME-MODES.md#the-backpack): a world whose scenario places one Intinor Compact Backpack. Whoever
/// carries it walks `BACKPACK_SPEED` times as fast on foot and heals `BACKPACK_REGEN` health a second.
/// Its modems give it away: everyone's map shows a circle with it somewhere inside, `BACKPACK_WIDE`
/// metres across while it is new to its carrier (or lying about), narrowing to `BACKPACK_NARROW` over
/// `BACKPACK_NARROW_SECONDS` in one carrier's hands.
pub const BACKPACK_SPEED: f32 = 2.0;
pub const BACKPACK_REGEN: f32 = 5.0;
pub const BACKPACK_WIDE: f32 = 150.0;
pub const BACKPACK_NARROW: f32 = 20.0;
pub const BACKPACK_NARROW_SECONDS: f32 = 300.0;
/// How near a soldier on foot must walk to take it, metres across the ground and up or down.
pub const BACKPACK_REACH: f32 = 1.5;
pub const BACKPACK_REACH_Y: f32 = 2.5;
/// Seconds it may lie untouched before it goes back where the scenario put it.
pub const BACKPACK_RETURN_SECONDS: f32 = 60.0;
/// The `carry` component's value for the backpack.
pub const CARRY_BACKPACK: u8 = 1;
/// Skis on: `carry` is a mask of what is worn.
pub const CARRY_SKIS: u8 = 2;
/// The headlamp is on.
pub const CARRY_LAMP: u8 = 4;
/// Poling hard: on skis on the ground, pushing with run held.
pub const CARRY_POLING: u8 = 8;
/// A delivery's parcel on the back (GAME-MODES.md#deliveries).
pub const CARRY_PARCEL: u8 = 16;

/// The delivery mode (GAME-MODES.md#deliveries): jobs on a phone to fetch a parcel at a shop's door and carry it to a
/// house's. Whoever hands it in is paid `DELIVERY_BASE` plus `DELIVERY_PER_KM` for each kilometre from
/// the shop to the house, in full within the job's par time (`DELIVERY_PAR_GRACE` seconds plus the
/// distance at `DELIVERY_PAR_SPEED`), then less and less, down to `DELIVERY_FLOOR` of it once as long
/// again has gone by.
pub const DELIVERY_BASE: f32 = 20.0;
pub const DELIVERY_PER_KM: f32 = 60.0;
/// Seconds every job's par time starts with, for the walk to the street.
pub const DELIVERY_PAR_GRACE: f32 = 60.0;
/// The speed a job's par time allows for the way from shop to house, m/s: a brisk run.
pub const DELIVERY_PAR_SPEED: f32 = 5.0;
/// The share of a job's pay that is left however late it is handed in.
pub const DELIVERY_FLOOR: f32 = 0.25;
/// How far apart a job's shop and house may be, metres across the ground.
pub const DELIVERY_MIN_DISTANCE: f32 = 150.0;
pub const DELIVERY_MAX_DISTANCE: f32 = 1500.0;
/// How near a door a soldier on foot must walk to fetch or hand in a parcel, or to a parcel lying on
/// the ground to take it, metres across the ground and up or down.
pub const DELIVERY_REACH: f32 = 3.0;
pub const DELIVERY_REACH_Y: f32 = 2.5;
/// Seconds a dropped parcel may lie untouched before it spoils and its job is over.
pub const DELIVERY_SPOIL_SECONDS: f32 = 120.0;
/// Jobs on the board at once, unless the scenario says otherwise.
pub const DELIVERY_JOBS: u32 = 6;
/// What a `Phone` message asks: to take a job off the board, or to give back one not yet fetched.
pub const PHONE_ACCEPT: u8 = 0;
pub const PHONE_CANCEL: u8 = 1;
/// A `Phone` message's action to buy a vehicle at the dealer the player stands by (GAME-MODES.md#vehicle-dealers): its
/// `job` is then the kind (`DEALER_KINDS`).
pub const PHONE_ORDER: u8 = 2;
/// A `Phone` message's action to call the air drop of the player's side of a front (GAME-MODES.md#the-air-drop); its `job` is 0.
pub const PHONE_AIRDROP: u8 = 3;
/// `Front::drop`: what the air drop of the reader's side of a front is about. There is none in this battle; it can be called; its transport
/// plane is not ready; it is on its way; or it has been used, or lost.
pub const DROP_NONE: u8 = 0;
pub const DROP_READY: u8 = 1;
pub const DROP_AWAY: u8 = 2;
pub const DROP_COMING: u8 = 3;
pub const DROP_SPENT: u8 = 4;
/// `JobState::stage`: on the way to the shop, carrying the parcel to the house, or your job's parcel
/// lost (dropped where you died, or in someone else's hands).
pub const JOB_FETCH: u8 = 0;
pub const JOB_CARRY: u8 = 1;
pub const JOB_LOST: u8 = 2;

/// Pull of gravity on a skier's slope, m/s². Real, unlike the game's heavier `GRAVITY` for flight.
pub const SKI_GRAVITY: f32 = 9.81;
/// Friction on a groomed track and on loose snow.
pub const SKI_MU_TRACK: f32 = 0.03;
pub const SKI_MU_SNOW: f32 = 0.08;
/// Friction in a groove of a track: the best going there is.
pub const SKI_MU_GROOVE: f32 = 0.022;
/// How far each classic groove lies from a track's centre line, metres.
pub const SKI_GROOVE_OFFSET: f32 = 0.8;
/// Cosine of how far off a groove skis can point or go and stay in it, or drop into it (28°).
pub const SKI_GROOVE_HOLD: f32 = 0.883;
/// How hard a groove draws skis to its line: m/s sideways per metre off it, and the most.
pub const SKI_GROOVE_PULL: f32 = 7.0;
pub const SKI_GROOVE_PULL_MAX: f32 = 2.5;
/// Air drag per (m/s)², upright and in a tuck.
pub const SKI_DRAG: f32 = 0.005;
pub const SKI_DRAG_TUCK: f32 = 0.0025;
/// What the poles put out, W/kg: over speed, it is the push.
pub const SKI_POWER: f32 = 3.0;
/// What the legs alone put out, W/kg: a gun in hand leaves no hand for the poles.
pub const SKI_KICK_POWER: f32 = 1.0;
/// What run held adds to the push from a standstill, m/s². It fades away to nothing at `SKI_BOOST_TOP`.
pub const SKI_BOOST: f32 = 3.5;
/// The speed past which poling hard gives no more, m/s: 43 km/h.
pub const SKI_BOOST_TOP: f32 = 12.0;
/// The speed a push is worked out from below this: a standing start does not push forever harder.
pub const SKI_PUSH_MIN_SPEED: f32 = 0.6;
/// Climbing steeper than this along the skis is a herringbone: stepping up on the inner edges, radians (12°).
pub const SKI_HERRING_FROM: f32 = 0.21;
/// The steepest a herringbone gets up, radians: 30° at a walk, 42° with run held.
pub const SKI_HERRING_SLOPE: f32 = 0.524;
pub const SKI_HERRING_SLOPE_RUN: f32 = 0.733;
/// The pace it keeps on easy ground, m/s, walking and with run held. It falls by `SKI_HERRING_SLOWING` at the limit.
pub const SKI_HERRING_PACE: f32 = 1.5;
pub const SKI_HERRING_PACE_RUN: f32 = 2.4;
pub const SKI_HERRING_SLOWING: f32 = 0.6;
/// How fast a herringbone gets up to its pace, m/s².
pub const SKI_HERRING_ACCEL: f32 = 5.0;
/// Skiing hard spends stamina this many times slower than running.
pub const SKI_STAMINA_SHARE: u16 = 3;
pub const SKI_MAX_SPEED: f32 = 25.0;
/// Fastest a skier slides backwards.
pub const SKI_SLIP_SPEED: f32 = 4.0;
pub const SKI_JUMP_SPEED: f32 = 4.5;
/// Gravity on a skier in the air, m/s²: lighter than `GRAVITY`, the game's heavy one for runners.
pub const SKI_AIR_GRAVITY: f32 = 13.0;
/// Over a crest the ground ahead is felt this far off, seconds of travel, and from this speed, m/s.
pub const SKI_CREST_LOOK: f32 = 0.12;
pub const SKI_CREST_SPEED: f32 = 6.0;
/// How much the ground's climb rate can fall over that look before the legs cannot follow it, m/s.
pub const SKI_CREST_DROP: f32 = 1.7;
/// Slowing a full snowplow adds, m/s², and how much better it holds a turn.
pub const SKI_PLOW_BRAKE: f32 = 3.5;
pub const SKI_PLOW_GRIP: f32 = 1.6;
/// Most sideways acceleration the edges give, m/s²: how fast the velocity follows the skis.
pub const SKI_GRIP: f32 = 7.0;
/// Below this the skis are stepped round and the velocity goes where they point, m/s.
pub const SKI_SHUFFLE_SPEED: f32 = 1.5;
/// How far strafing turns the skis from the look (the tangent of 45°).
pub const SKI_STRAFE_TURN: f32 = 1.0;
/// Too tight: speed × the angle between skis and travel past this (m/s × radians) strains the edges.
pub const SKI_EDGE: f32 = 11.0;
/// No speed under this catches an edge, m/s.
pub const SKI_FALL_MIN_SPEED: f32 = 5.0;
/// Ticks of strain that are a fall, and how fast it eases off.
pub const SKI_STRAIN_FALL: u8 = 12;
pub const SKI_STRAIN_EASE: u8 = 2;
/// Hardest landing the legs take, m/s across the ground, and how much more in a tuck.
pub const SKI_LANDING: f32 = 8.0;
pub const SKI_LANDING_TUCK: f32 = 1.3;
/// Landing above this speed with the skis more than this off the way they are going is a fall.
pub const SKI_LANDING_SKEW_SPEED: f32 = 6.0;
pub const SKI_LANDING_SKEW: f32 = 0.524;
/// Above this speed, being stopped short by something is a crash, m/s.
pub const SKI_CRASH_SPEED: f32 = 8.0;
/// Share of the wanted move that counts as stopped short.
pub const SKI_CRASH_MOVED: f32 = 0.4;
/// How far a fall bounces the skier up, m/s.
pub const SKI_FALL_HOP: f32 = 2.5;
/// Share of the speed a fall keeps each tick on the ground: a tumble, not a stop.
pub const SKI_TUMBLE_KEEP: f32 = 0.975;
/// Snap to the ground on skis, metres. Under the walkers': at speed a crest falls away faster than
/// this a tick, and the skier flies.
pub const SKI_SNAP_DISTANCE: f32 = 0.12;
/// Fastest skis go on or off, m/s.
pub const SKI_CLIP_SPEED: f32 = 2.0;

/// Combat. Every player starts a life with `PLAYER_MAX_HP` and dies at zero.
pub const PLAYER_MAX_HP: u8 = 150;
/// Ticks a dead player waits before respawning.
pub const RESPAWN_TICKS: u32 = 3 * TICK_RATE;

/// Ghosts (SOLDIER.md#ghosts). A killed player comes back as a ghost after `RESPAWN_TICKS`, and stays one at
/// most this many ticks (30 s): then it takes shape where it is, or drops at an entry point if it may not.
pub const GHOST_TICKS: u32 = 1800;
/// A ghost may choose to take shape only after this many ticks (5 s) as one.
pub const GHOST_MIN_TICKS: u32 = 300;
/// Ticks a ghost takes to take shape again (2 s), seen by everyone around it.
pub const GHOST_FORM_TICKS: u32 = 120;
/// A ghost may not take shape within this far of a living enemy, metres along the ground: nobody
/// comes back right beside someone to shoot them in the back.
pub const GHOST_KEEPOUT: f32 = 40.0;
/// Apes (APE.md). An ape's body is a capsule shorter than a soldier's, 1.3 m in all, with the body
/// origin at its centre.
pub const APE_HALF_HEIGHT: f32 = 0.35;
pub const APE_RADIUS: f32 = 0.3;
/// An ape's capsule-centre height above its feet, metres.
pub const APE_CENTRE: f32 = APE_HALF_HEIGHT + APE_RADIUS;
/// An ape's eyes above its capsule's centre, metres: 0.95 m over its feet, low enough that a player
/// stood upright has the ground where their hands, on an ape's longer arms, meet it ahead of them.
pub const APE_EYE_HEIGHT: f32 = 0.3;
/// Which way an ape's elbow bends as its arm is drawn to its hand, in the model's axes: out to its
/// own side (x, by the side's sign, +1 the left), down and back.
pub const APE_ELBOW: [f32; 3] = [0.6, -0.6, -0.5];
/// An ape drawn with its feet no further than this over the ground, and no hand on anything, stands on it, metres.
pub const APE_STOOD: f32 = 0.2;
/// How fast a drawn ape's body goes from one clip to the next, a share of the way a second.
pub const APE_EASE: f32 = 8.0;
/// How far over the ground the middle of a dead ape lies, on its side, metres.
pub const APE_LAID: f32 = 0.25;
/// A hit this far above the middle of an ape's capsule or higher is to its head, metres.
pub const APE_HEAD_ZONE_Y: f32 = 0.2;
/// The ball an ape's hand meets the world as, metres across its radius.
pub const APE_HAND_RADIUS: f32 = 0.06;
/// The furthest an ape's hand can be from the middle of its capsule, metres: a hand asked for further
/// out is brought in to here.
pub const APE_REACH: f32 = 1.4;
/// The fastest an ape's hand moves from its body, metres per second: one asked to go faster, as a
/// hand that jumps from one place to another would be, follows at this speed. A hard slap is under it.
pub const APE_HAND_SPEED: f32 = 12.0;
/// How far a hand that meets something stops short of it, metres.
pub const APE_SKIN: f32 = 0.005;
/// A hand this near a surface or nearer is still on it, metres.
pub const APE_HOLD: f32 = 0.03;
/// A hand on a surface comes off it when it is asked to move more than this far away from it in a
/// tick, metres. Under that it stays where it is and the body moves instead.
pub const APE_LET_GO: f32 = 0.001;
/// A hand that grips (`BUTTON_GRAB_LEFT`) takes hold of a surface this near it or nearer, metres.
pub const APE_GRAB: f32 = 0.12;
/// A hand held further than this from where it is asked to be, metres, because the body could not
/// follow it, lets go.
pub const APE_UNSTICK: f32 = 0.3;
/// Gravity on an ape, m/s²: the real one, not the game's heavy `GRAVITY`, since its leaps are thrown
/// by a player's real arms.
pub const APE_GRAVITY: f32 = 9.81;
/// The share of the gap between an ape's velocity and the one its hands are moving it at that is
/// closed each tick a hand is on something: the velocity it leaves with is that of the last few ticks.
pub const APE_VELOCITY_BLEND: f32 = 0.3;
/// What an ape's velocity is multiplied by as its last hand lets go: a push throws it half as fast
/// again as the arm moved it, so a hard swing is a long leap.
pub const APE_FLING: f32 = 1.5;
/// The fastest an ape goes, metres per second.
pub const APE_MAX_SPEED: f32 = 12.0;
/// The share of its speed along the ground an ape sitting on it, with no hand down, keeps each tick.
pub const APE_GROUND_KEEP: f32 = 0.95;
/// `Character::touching` and `replicated::Reach::flags` bits: an ape's hand is on something.
/// How much farther apart than when the second of them took hold an ape's two hands on one soldier
/// must be pulled for the limb or the head in one of them to come off, metres.
pub const APE_TEAR: f32 = 0.4;
/// A gripping hand loses its hold of a soldier who gets this far from it, metres from their body.
pub const APE_TEAR_SLIP: f32 = 0.6;
/// A soldier an ape lets go of flies off no faster than this, m/s.
pub const APE_THROW: f32 = 10.0;
pub const REACH_LEFT: u8 = 1 << 0;
pub const REACH_RIGHT: u8 = 1 << 1;

/// How fast a ghost flies where it looks, metres per second.
pub const GHOST_SPEED: f32 = 20.0;
/// How fast a ghost rises with jump held, or sinks with run held, metres per second.
pub const GHOST_CLIMB: f32 = 10.0;
/// How quickly a ghost comes up to the velocity it wants, m/s².
pub const GHOST_ACCEL: f32 = 60.0;
/// A ghost's centre is kept at least this far over the ground, metres: it goes through walls and
/// roofs, but not under the earth.
pub const GHOST_FLOOR: f32 = 0.6;
/// And at most this far over it, metres, as high as a drone flies.
pub const GHOST_CEILING: f32 = 150.0;
/// How far over the body a ghost rises out of it, metres.
pub const GHOST_RISE: f32 = 1.0;
/// Why a ghost may not take shape where it is (`replicated::Vitals::block`): it may; it has not been one
/// for `GHOST_MIN_TICKS` yet; a living enemy is within `GHOST_KEEPOUT`; or the ground under it is no place
/// to stand (water, a building, outside the world).
pub const GHOST_BLOCK_NONE: u8 = 0;
pub const GHOST_BLOCK_SOON: u8 = 1;
pub const GHOST_BLOCK_ENEMY: u8 = 2;
pub const GHOST_BLOCK_GROUND: u8 = 3;
/// In a battle, not in the ghost's own base nor on a point its side holds.
pub const GHOST_BLOCK_FRONT: u8 = 4;
/// Guns are hitscans fired from the eye along the look direction; their stats are in `items`.
/// Height of a soldier's eye above its capsule centre, where a rifle shot leaves.
pub const EYE_HEIGHT: f32 = 0.6;
/// How far a crouch lowers the eye. The capsule keeps its size, so collision is unchanged.
pub const CROUCH_EYE_DROP: f32 = 0.3;
/// How far a crouch lowers the top of the hurtbox, with the head zone and the hips, on the move: as far as the eye.
pub const CROUCH_DROP: f32 = CROUCH_EYE_DROP;
/// How far it lowers them once the soldier is still and down on one knee, as the clip `crouch_idle` draws them.
pub const KNEEL_DROP: f32 = 0.54;
/// Slower than this a soldier on foot is drawn standing or kneeling still rather than stepping, m/s.
pub const STILL_SPEED: f32 = 0.3;
/// Lying down, the hurtbox is a capsule on its side along the heading, the head at the front: this far
/// from the centre to the centre of either end, and this thick. 1.7 m long and under 0.8 m high.
pub const PRONE_HURT_HALF_LENGTH: f32 = 0.47;
pub const PRONE_HURT_RADIUS: f32 = 0.38;
/// A whole day and night, seconds (an hour), and where in it (0 midnight, 0.5 noon) tick 0 falls, in a
/// world whose scenario says nothing else (`day::Day`).
pub const DAY_SECONDS: f32 = 3600.0;
pub const DAY_START_PHASE: f32 = 0.36;
/// A prone soldier lies along the way they face with the hips over the capsule centre and the head at
/// the front, where the lying hurtbox has it, propped on the elbows. Their eye is 0.4 m above the
/// ground, so this is relative to the capsule centre, and `PRONE_EYE_AHEAD` metres ahead of the centre.
pub const PRONE_EYE_HEIGHT: f32 = 0.4 - PRONE_CENTRE;
pub const PRONE_EYE_AHEAD: f32 = 0.75;
/// How high a field of wheat stands, metres (`Tile::crops`): over a crouched soldier's head and under
/// a standing one's shoulders, so the first is hidden in it and the second is not.
pub const CROP_HEIGHT: f32 = 1.3;

/// The on-foot camera sits behind a pivot this far to the right of the capsule centre and this far
/// above it, metres: beside the head. The server rebuilds the camera ray from it, so a shot lands where
/// the crosshair is.
pub const ON_FOOT_SHOULDER: f32 = 0.3;
pub const ON_FOOT_HEIGHT: f32 = 0.6;

/// Building with bricks (`ITEM_BRICKS`, `crate::construct`). Fire puts a cube where the crosshair ray
/// from the on-foot camera pivot meets the world, on the near side of the face it meets; aim (`BUTTON_ALT`)
/// with fire digs the placed cube there out instead. Neither reaches further than `BUILD_REACH` metres
/// from the eye to the cube's middle.
pub const BUILD_REACH: f32 = 6.0;
/// Ticks between two cubes placed or dug by one player while fire is held.
pub const BUILD_COOLDOWN_TICKS: u32 = TICK_RATE / 6;
/// Most cubes placed in the whole world at once: past it bricks place nothing until some are dug or
/// blasted. It bounds the memory, the catch-up a joiner gets and what is drawn.
pub const MAX_BUILT: usize = 200_000;
/// A piece of cubes cut off from what held it is looked through no further than this many cubes; a
/// bigger one is taken as held, so one blast never costs a long tick.
pub const BUILD_SUPPORT_SEARCH: usize = 4096;

/// The seated capsule's centre is this far below the head point, and it spans `SEATED_HALF_HEIGHT`
/// above and below that, plus `SEATED_RADIUS`.
pub const SEATED_CENTRE_DROP: f32 = 0.3;
pub const SEATED_HALF_HEIGHT: f32 = 0.25;
pub const SEATED_RADIUS: f32 = 0.25;
/// A round that hits a seated body above this far below its head point hit the head.
pub const SEATED_HEAD_ZONE: f32 = 0.12;
/// A passenger who can shoot looks over their own shoulder: the camera's pivot is this far to the
/// right of their head point and this far above it, and the camera sits `PASSENGER_DISTANCE` behind.
/// The server rebuilds the crosshair ray from it, as on foot.
pub const PASSENGER_SHOULDER: f32 = 0.6;
pub const PASSENGER_HEIGHT: f32 = 0.5;
pub const PASSENGER_DISTANCE: f32 = 3.0;

/// Where the eye is from the capsule centre, metres, for a player holding `buttons`, lying down or not,
/// whose body faces `yaw` (radians, 0 faces -Z): over it, or lying down over the head at the front.
pub fn eye_offset(buttons: u32, prone: bool, yaw: f32) -> [f32; 3] {
    let ahead = if prone { PRONE_EYE_AHEAD } else { 0.0 };
    [-yaw.sin() * ahead, eye_height(buttons, prone), -yaw.cos() * ahead]
}

/// Eye height above the capsule centre for a player holding `buttons`, lying down or not.
pub fn eye_height(buttons: u32, prone: bool) -> f32 {
    if prone {
        PRONE_EYE_HEIGHT
    } else if buttons & BUTTON_CROUCH != 0 {
        EYE_HEIGHT - CROUCH_EYE_DROP
    } else {
        EYE_HEIGHT
    }
}
/// A hurt building is drawn in this many worse states. Stage `n` begins when its health falls to
/// `DAMAGE_STAGE_HEALTH[n - 1]` of full (percent); the last is about to collapse.
pub const DAMAGE_STAGES: u8 = 3;
pub const DAMAGE_STAGE_HEALTH: [u32; DAMAGE_STAGES as usize] = [66, 33, 15];
/// A blast hurting a building by at least this much leaves a scorch mark, and is announced.
pub const DAMAGE_MARK_MIN: u16 = 5;

/// Damage at the centre of an explosion; it falls off linearly to zero at `EXPLOSION_RADIUS`.
/// More than a full life, so a shell that lands within about 1.4 m kills outright.
pub const EXPLOSION_DAMAGE: f32 = 125.0;
/// An armour-piercing shell's small bursting charge, which goes off behind the plate it gets through.
pub const AP_BLAST_RADIUS: f32 = 3.0;
pub const AP_BLAST_DAMAGE: f32 = 70.0;
pub const AP_BLAST_KNOCK: f32 = 8.0;
pub const CRATER_AP_RADIUS: f32 = 1.6;
pub const CRATER_AP_DEPTH: f32 = 0.2;
/// The knock a round gives the vehicle it strikes, where it strikes it (`Physics::strike_car`): the
/// change in the whole vehicle's speed, m/s, pushed at the point it met, so a hit high on a tall hull
/// rocks it. On top of what its burst does (the blast pushes from the middle). An armour-piercing
/// shell's is the hardest, solid steel at speed; then a bomb's, a high-explosive
/// shell's, a rocket's and a mortar bomb's, and an autocannon's rounds'. Bullets give none.
pub const AP_HIT_KNOCK: f32 = 0.6;
pub const BOMB_HIT_KNOCK: f32 = 0.5;
pub const SHELL_HIT_KNOCK: f32 = 0.4;
pub const ROCKET_HIT_KNOCK: f32 = 0.3;
pub const MORTAR_HIT_KNOCK: f32 = 0.3;
pub const CANNON_AP_HIT_KNOCK: f32 = 0.25;
pub const CANNON_HIT_KNOCK: f32 = 0.15;
/// How far round the point where an autocannon's armour-piercing round strikes a wall it punches the
/// wall out, metres: a cell or two (`carve::CELL`, 0.72 m) a round. Its little charge is too small to
/// bite a wall by itself (`CARVE_MIN_RADIUS` in `combat.rs`).
pub const CANNON_AP_WALL_HOLE: f32 = 0.85;
/// The share of its knock a round that glances off gives.
pub const RICOCHET_KNOCK_SHARE: f32 = 0.3;
/// Most shot events one snapshot carries; the rest are cosmetic and dropped. A shotgun pull is ten.
pub const MAX_SHOT_EVENTS: usize = 24;
/// Most hull marks (`S_MARKS`) a player is sent with one snapshot.
pub const MAX_HULL_MARKS: usize = 32;
/// Most bullet spawns one snapshot carries (nearest first); they are cheap, and are sent twice.
pub const MAX_BULLET_SPAWNS: usize = 32;

/// The rocket launcher: a projectile that flies straight and bursts on the first thing it meets.
pub const ROCKET_SPEED: f32 = 45.0;
pub const ROCKET_TTL_TICKS: u32 = 4 * TICK_RATE;
/// How far in front of the eye a rocket starts.
pub const ROCKET_MUZZLE: f32 = 1.0;
pub const ROCKET_BLAST_RADIUS: f32 = 5.0;
pub const ROCKET_DAMAGE: f32 = 110.0;
/// Knockback speed at the centre of a rocket's blast, m/s.
pub const ROCKET_KNOCK: f32 = 16.0;
/// Rockets in flight at once, which bounds the projectile list in a snapshot.
pub const MAX_ROCKETS: usize = 8;

/// An Anvil's torpedo (`PROJECTILE_TORPEDO`): a glowing charge that leaves its tube slowly and builds up
/// speed under its own drive, m/s² up to m/s, about a third of a rocket's top speed, so a quick target
/// can get out of its way. It does not fall, and bursts on its own after `TORPEDO_TTL_TICKS` (about
/// 600 m out).
pub const TORPEDO_ACCEL: f32 = 25.0;
pub const TORPEDO_MAX_SPEED: f32 = 55.0;
pub const TORPEDO_TTL_TICKS: u32 = 12 * TICK_RATE;
/// Its burst: what it does to a soldier at its middle and to a vehicle it strikes, its radius, metres,
/// and the knock at its middle, m/s.
pub const TORPEDO_DAMAGE: f32 = 350.0;
pub const TORPEDO_BLAST_RADIUS: f32 = 4.0;
pub const TORPEDO_KNOCK: f32 = 18.0;
/// How hard it knocks a vehicle it strikes, as a rocket's `ROCKET_HIT_KNOCK`.
pub const TORPEDO_HIT_KNOCK: f32 = 0.6;
/// The crater it leaves, metres across and deep.
pub const CRATER_TORPEDO_RADIUS: f32 = 4.5;
pub const CRATER_TORPEDO_DEPTH: f32 = 0.5;
/// It goes off as a shaped charge on the plate it meets, through this many millimetres, and is this
/// many millimetres across: through any tank's front, and a Titan's chest takes about ten of them
/// before it is badly hurt.
pub const TORPEDO_PEN_MM: f32 = 300.0;
pub const TORPEDO_CALIBRE: f32 = 100.0;

/// How long a destroyed vehicle burns before it is put back at its home, and the blast it goes up in.
pub const WRECK_TICKS: u32 = 10 * TICK_RATE;
/// Angular speed (rad/s) a wreck is thrown into, about a horizontal axis: about one turn in the air.
pub const WRECK_SPIN: f32 = 6.5;
pub const WRECK_BLAST_RADIUS: f32 = 8.0;
pub const WRECK_BLAST_DAMAGE: f32 = 100.0;
pub const WRECK_BLAST_KNOCK: f32 = 14.0;
/// How long a vehicle whose health is gone burns before it goes up, ticks: the time its crew has to
/// get out. Whoever is still aboard when it goes up dies with it.
pub const DOOM_TICKS: u32 = 3 * TICK_RATE;
/// Angular speed (rad/s) a wreck on legs is pushed over with, away from the blow that finished it: only
/// a start, since gravity does the rest once its legs let go.
pub const WRECK_TOPPLE_SPIN: f32 = 0.3;
/// A wreck on legs goes up once it lies, its up axis no higher than this (y of it, 1 upright), or this
/// many ticks after `DOOM_TICKS` at the latest: a Titan takes about five seconds to come down.
pub const WRECK_LIES_UP: f32 = 0.3;
pub const WRECK_TOPPLE_TICKS: u32 = 3 * TICK_RATE;
/// How fast (m/s) a heavy wreck is jolted upwards as it goes up: enough to be seen, not to leave the ground.
pub const WRECK_JOLT: f32 = 2.0;

/// How far apart two fuel stations of a map are at least, metres: the importer makes one of the
/// pumps, the canopy and the shop that OpenStreetMap maps for the same station.
pub const FUEL_STATION_APART: f32 = 60.0;

/// A fuel station's lot (`shared::station`), metres: along the road it faces (X of the station's own
/// frame, which its wash lane runs along), then back from that road (Z, the road on the -Z side). It is
/// paved, levelled, and cleared of OpenStreetMap's own buildings and trees.
pub const STATION_LOT: [f32; 2] = [36.0, 24.0];
/// How far the front edge of a station's lot keeps from the edge of the road it faces, metres.
pub const STATION_ROAD_CLEAR: f32 = 3.0;
/// How far from a station the importer looks for the road it faces, metres. A station with no road
/// that near faces north.
pub const STATION_ROAD_REACH: f32 = 80.0;
/// The canopy over the pumps: its middle in the station's frame, metres. The wash bay is behind it,
/// on the same middle along X, so a car leaves the bay either way with the lot clear ahead of it.
pub const STATION_CANOPY_AT: [f32; 2] = [0.0, -4.0];
/// The canopy's roof, metres: along X, along Z.
pub const STATION_CANOPY_SIZE: [f32; 2] = [14.0, 10.0];
/// How high the underside of the canopy is over the lot, metres, and how deep its roof and fascia are.
pub const STATION_CANOPY_HEIGHT: f32 = 4.8;
pub const STATION_CANOPY_DEPTH: f32 = 0.8;
/// The foot of the sign's post in the station's frame, metres: the front corner nearest the road.
pub const STATION_SIGN_AT: [f32; 2] = [-16.0, -10.0];
/// How high the middle of the round sign stands, metres, and its radius.
pub const STATION_SIGN_HEIGHT: f32 = 10.5;
pub const STATION_SIGN_RADIUS: f32 = 1.6;
/// The wash bay's doors, metres along X of the station's frame: the two ends of the lane through it.
/// A car may go through either way.
pub const WASH_BAY_X: [f32; 2] = [-6.0, 6.0];
/// How far back from the lot's middle the wash lane runs, metres along Z of the station's frame.
pub const WASH_BAY_Z: f32 = 7.5;
/// The clear width and height inside the bay and through its doors, metres.
pub const WASH_BAY_WIDTH: f32 = 5.0;
pub const WASH_BAY_HEIGHT: f32 = 3.8;
/// How far out in front of either door the wash takes the wheel and the door opens, metres.
pub const WASH_LEAD: f32 = 5.0;
/// How fast the wash pulls a car through, m/s: a walking pace.
pub const WASH_SPEED: f32 = 2.5;
/// How far a car may head off the line of the lane and still be taken, radians either way.
pub const WASH_TAKE_ANGLE: f32 = 0.9;
/// How far a car's middle may be off the middle of the lane and still be taken, metres.
pub const WASH_TAKE_ASIDE: f32 = 2.0;
/// How far ahead along the lane the wash steers for, metres.
pub const WASH_STEER_AHEAD: f32 = 4.0;

/// A vehicle dealer's carport (GAME-MODES.md#vehicle-dealers, `shared::dealer`), built against a store's wall over its
/// parking: its clear width across the mouth and its depth from the wall out to the mouth, metres. Room
/// for the bus and a tank with its gun.
pub const DEALER_PORT: [f32; 2] = [8.0, 14.0];
/// The clear height under the carport's roof, metres.
pub const DEALER_PORT_HEIGHT: f32 = 5.0;
/// How near the carport's mouth a soldier on foot must stand to order from its dealer, metres across the ground.
pub const DEALER_REACH: f32 = 25.0;
/// The least distance between two dealers, metres: about one or two to a square kilometre in town.
pub const DEALER_APART: f32 = 700.0;
/// The least area of car park near a store for its carport to face the car park rather than its road, square metres.
pub const DEALER_MIN_PARKING: f32 = 800.0;
/// How far out from the carport's mouth an ordered helicopter is set down on the lot, metres, clear
/// of the carport's roof under its rotor.
pub const DEALER_HELI_OUT: f32 = 14.0;
/// What a dealer sells, in the order its phone app lists them, and what each costs from a player's
/// delivery cash (`DEALER_PRICES`, the same order). No planes, walkers, boats or the Titan.
pub const DEALER_KINDS: [u8; 31] = [KIND_SNOWRACER, KIND_GOLF_CART, KIND_EPA, KIND_SNOWMOBILE, KIND_KADETT, KIND_ESCORT, KIND_SIERRA, KIND_VOLVO_240, KIND_GTI, KIND_VOLVO_740, KIND_OMEGA, KIND_SAAB_900, KIND_SAAB_9000, KIND_TRANSPORTER, KIND_JEEP, KIND_ROADSTER, KIND_SCANNER, KIND_SPORTS, KIND_POLICE_CAR, KIND_AMBULANCE, KIND_BUS, KIND_RG32, KIND_PAK, KIND_MORTAR, KIND_PBV, KIND_AMV, KIND_AIR_AMBULANCE, KIND_HELI, KIND_STRF, KIND_TANK, KIND_STRV];
/// A dealer buys back a vehicle driven in through its door for its price (`DEALER_PRICES`) over this,
/// when whole; less as its health is less.
pub const DEALER_RESALE_DIVISOR: u32 = 6;
/// How near the carport's back wall a vehicle's nose must come for the dealer to take it, metres:
/// driven up to the roller door.
pub const DEALER_SELL_REACH: f32 = 1.0;
/// The cash a player joins with, to spend at a dealer before their first delivery (GAME-MODES.md#vehicle-dealers).
pub const STARTING_CASH: u32 = 1000;
/// What each of `DEALER_KINDS` costs: a delivery pays about 20 to 110.
pub const DEALER_PRICES: [u32; 31] = [20, 40, 60, 80, 120, 120, 140, 150, 160, 170, 170, 180, 200, 180, 250, 300, 350, 400, 350, 350, 450, 600, 400, 600, 700, 900, 900, 1000, 1200, 1400, 1500];

/// How far back the server will rewind other players to meet a shooter's view, in ticks (250 ms).
/// A shot never reaches further into the past than this, so a laggy shooter has a cap on how far
/// ahead of themselves they can lead their targets.
pub const MAX_REWIND_TICKS: u32 = 15;

/// The Hedemora rooster NPC. It meanders around `ROOSTER_HOME` (latitude, longitude), stops to crow
/// now and then, and drops a golden egg when killed. If the home is outside the world it lives at the first spawn.
pub const ROOSTER_HOME: (f64, f64) = (63.840784, 20.326410);
/// How far from home it wanders, metres.
pub const ROOSTER_WANDER_RADIUS: f32 = 8.0;
/// Walking speed, m/s, and how fast it turns, rad/s.
pub const ROOSTER_SPEED: f32 = 1.2;
pub const ROOSTER_TURN_RATE: f32 = 4.0;
pub const ROOSTER_HP: u8 = 30;
/// A killed rooster is back at home after this long.
pub const ROOSTER_RESPAWN_TICKS: u32 = 60 * TICK_RATE;
/// Length of a crow; the client's `crow` clip is the same length.
pub const ROOSTER_CROW_TICKS: u32 = 100;
/// Hit capsule: centre this high above its feet, metres.
pub const ROOSTER_CAPSULE_CENTRE: f32 = 0.4;
pub const ROOSTER_CAPSULE_HALF_HEIGHT: f32 = 0.1;
pub const ROOSTER_CAPSULE_RADIUS: f32 = 0.3;

/// Deer, placed in herds by the map editor (`animals` in area.json). They graze about their herd's
/// home, turn to look at someone who comes near and bolt from one who comes nearer, from gunfire and
/// blasts, and from being hurt; a herd bolts together. The stag lets people come closer.
/// How far from home a grazing herd drifts, metres.
pub const DEER_HERD_RADIUS: f32 = 14.0;
/// Walking speed and galloping (fleeing) speed, m/s, and how fast it turns walking and galloping, rad/s.
pub const DEER_WALK_SPEED: f32 = 1.3;
pub const DEER_GALLOP_SPEED: f32 = 9.0;
pub const DEER_TURN_RATE: f32 = 2.5;
pub const DEER_FLEE_TURN_RATE: f32 = 5.0;
/// How far it runs from what scared it, metres.
pub const DEER_FLEE_DISTANCE: f32 = 70.0;
/// Someone this close looks up from grazing, metres: walking, running, and crouched or prone and
/// still. Someone in a vehicle is noticed at the running distance plus a half.
pub const DEER_NOTICE_WALK: f32 = 24.0;
pub const DEER_NOTICE_RUN: f32 = 36.0;
pub const DEER_NOTICE_SNEAK: f32 = 8.0;
/// Of the noticing distance: someone nearer than this share of it makes it bolt.
pub const DEER_BOLT_SHARE: f32 = 0.6;
/// The stag's noticing distances are the hind's times this.
pub const STAG_NERVE: f32 = 0.7;
pub const DEER_HP: u8 = 60;
pub const STAG_HP: u8 = 90;
/// A killed deer is back at its herd's home after this long.
pub const DEER_RESPAWN_TICKS: u32 = 90 * TICK_RATE;
/// Hit capsule: centre this high above its hooves, metres. Hurtboxes stand upright, so it is a fat one
/// that takes in the body from chest to rump, and the head held up.
pub const DEER_CAPSULE_CENTRE: f32 = 0.9;
pub const DEER_CAPSULE_HALF_HEIGHT: f32 = 0.25;
pub const DEER_CAPSULE_RADIUS: f32 = 0.55;
pub const STAG_CAPSULE_CENTRE: f32 = 1.05;
pub const STAG_CAPSULE_HALF_HEIGHT: f32 = 0.3;
pub const STAG_CAPSULE_RADIUS: f32 = 0.6;

/// Zombies (GAME-MODES.md#zombies): soldiers' bodies that rise in hordes at night and hunt the living by smell.
/// They walk as soldiers do, and are shot as soldiers are.
/// How far a zombie smells the living, metres: it needs no line of sight.
pub const ZOMBIE_SMELL_RANGE: f32 = 80.0;
/// Its shambling pace, slowest and fastest, as a forward axis value of 127: each zombie has its own.
pub const ZOMBIE_PACE: [i8; 2] = [55, 95];
/// Within this of its prey, metres, it lunges at full walking pace.
pub const ZOMBIE_LUNGE: f32 = 5.0;
/// One zombie in this many runs instead of shambling.
pub const ZOMBIE_RUNNER_ONE_IN: u32 = 8;
/// It claws at someone within this of its body's centre, metres.
pub const ZOMBIE_CLAW_REACH: f32 = 1.4;
/// A claw: ticks of reaching back before it lands, and of recovering after.
pub const ZOMBIE_CLAW_WINDUP: u32 = 24;
pub const ZOMBIE_CLAW_RECOVER: u32 = 30;
/// The harm a claw does.
pub const ZOMBIE_CLAW_DAMAGE: u8 = 22;
/// Ticks a zombie takes to claw its way out of the ground (6 s at `TICK_RATE`): a hand first, then the
/// head, then it heaves itself out and stands. It does nothing else meanwhile, but can be shot.
pub const ZOMBIE_RISE_TICKS: u32 = 360;
/// The zombies of a horde come up one by one over this many ticks (10 s), each at a moment of its own.
pub const ZOMBIE_RISE_STAGGER: u32 = 600;
/// The most zombies up at once in a room, whatever a scenario asks for.
pub const MAX_ZOMBIES: usize = 96;
/// The zombies' side: they never hurt each other, and everyone else is their prey. Their profiles say
/// so, for the client to keep them off the scoreboard.
pub const TEAM_ZOMBIES: u8 = 255;

/// Golf (`ITEM_DRIVER`, `ITEM_PUTTER`, `PROJECTILE_GOLF_BALL`). A ball falls at this share of
/// `GRAVITY`, which is twice the earth's: a ball wants the real thing to carry like one.
pub const GOLF_GRAVITY_SCALE: f32 = 0.5;
pub const GOLF_BALL_RADIUS: f32 = 0.05;
/// A full swing's speed off the club, m/s, and how far above level it leaves, radians: the driver's
/// own, and with aim held, a high pitch that stops quickly.
pub const GOLF_DRIVER_SPEED: f32 = 70.0;
pub const GOLF_DRIVER_LOFT: f32 = 0.21;
pub const GOLF_DRIVER_HIGH_LOFT: f32 = 0.75;
pub const GOLF_PUTTER_SPEED: f32 = 6.0;
/// The swing meter (`golf::Meter`), counted in input frames, one a tick. Held fire fills it to a full
/// swing in `GOLF_CHARGE_TICKS`, and on into an overswing to `GOLF_OVERSWING`, where it lets go by
/// itself. Let go, a marker runs back across it, a full bar in `GOLF_RETURN_FRAMES`, to the line.
pub const GOLF_CHARGE_TICKS: u32 = TICK_RATE * 6 / 5;
pub const GOLF_OVERSWING: f32 = 1.1;
pub const GOLF_RETURN_FRAMES: u32 = TICK_RATE * 9 / 10;
/// Fire pressed again this many frames either side of the line strikes the ball dead straight; further
/// off it curves, early to the left and late to the right, fully `GOLF_CURVE_FRAMES` beyond that; more
/// than `GOLF_MISS_FRAMES` off (or never) is a mishit, topped, with `GOLF_MISHIT_POWER` of the power.
pub const GOLF_PURE_FRAMES: u32 = 1;
pub const GOLF_CURVE_FRAMES: u32 = 6;
pub const GOLF_MISS_FRAMES: u32 = 9;
pub const GOLF_MISHIT_POWER: f32 = 0.4;
/// Frames after a strike before the meter can be started again.
pub const GOLF_REST_FRAMES: u32 = TICK_RATE;
/// A fully curved ball's sideways pull in the air, m/s² for each m/s it flies at; a putt has no air to
/// curve in, so it is pulled or pushed off line by this much, radians.
pub const GOLF_SPIN: f32 = 0.12;
pub const GOLF_PUTT_PULL: f32 = 0.1;
/// A ball this far (metres, along the ground) from the golfer's feet, ahead of them, is in reach.
pub const GOLF_REACH: f32 = 1.6;
/// How much of its speed into a surface a ball keeps bouncing off it, and of its speed along it.
pub const GOLF_BOUNCE: f32 = 0.35;
pub const GOLF_SKID: f32 = 0.75;
/// Rolling friction, of the ball's weight: on a green, a fairway or tee, a bunker, and anywhere else.
pub const GOLF_ROLL_GREEN: f32 = 0.065;
pub const GOLF_ROLL_FAIRWAY: f32 = 0.16;
pub const GOLF_ROLL_BUNKER: f32 = 2.0;
pub const GOLF_ROLL_ROUGH: f32 = 0.4;
/// Slower than this (m/s) on a slope gentler than its friction holds, a rolling ball stops.
pub const GOLF_REST_SPEED: f32 = 0.08;
/// A ball within this of the cup's middle (metres) going slower than `GOLF_CUP_SPEED` (m/s) drops in.
pub const GOLF_CUP_RADIUS: f32 = 0.16;
pub const GOLF_CUP_SPEED: f32 = 1.8;
/// A ball nobody has struck for this long is gone; another waits on its tee.
pub const GOLF_BALL_TTL_TICKS: u32 = 300 * TICK_RATE;
/// Golf balls in the world at once.
pub const MAX_GOLF_BALLS: usize = 32;

/// Disc golf (`ITEM_DISC_DRIVER`, `ITEM_DISC_PUTTER`, `crate::disc_golf`). A disc falls at this share of
/// `GRAVITY`, as a golf ball does, less what its wing carries.
pub const DISC_GRAVITY_SCALE: f32 = 0.5;
/// A disc's radius as it is drawn, and as it meets the ground and what stands on it, metres: it flies
/// flat, so it is much thinner to the world than it is wide.
pub const DISC_RADIUS: f32 = 0.105;
pub const DISC_CONTACT: f32 = 0.03;
/// A full throw's speed out of the hand, m/s, and how far above the look it leaves, radians: a flat
/// throw's, the same for both discs, and each disc's with aim held, thrown high.
pub const DISC_DRIVER_SPEED: f32 = 24.0;
pub const DISC_PUTTER_SPEED: f32 = 14.0;
pub const DISC_LOFT: f32 = 0.12;
pub const DISC_DRIVER_HIGH_LOFT: f32 = 0.5;
pub const DISC_PUTTER_HIGH_LOFT: f32 = 0.55;
/// The speed along the ground (m/s) at which each disc's wing carries all its weight, and the most of
/// its weight a wing ever carries: all of it, so a hard throw holds the line it left on.
pub const DISC_DRIVER_FLOAT: f32 = 17.0;
pub const DISC_PUTTER_FLOAT: f32 = 14.0;
pub const DISC_LIFT_MAX: f32 = 1.0;
/// Speed a disc loses to the air each second, for each (m/s)² it flies at.
pub const DISC_DRIVER_DRAG: f32 = 0.008;
pub const DISC_PUTTER_DRAG: f32 = 0.016;
/// A driver thrown at its full speed turns to the right by this, rad/s, less as it slows to
/// `DISC_TURN_FROM` of that speed and not at all below; from there every disc fades to the left, by
/// its fade (rad/s) when it has all but stopped.
pub const DISC_DRIVER_TURN: f32 = 0.06;
pub const DISC_DRIVER_FADE: f32 = 0.35;
pub const DISC_PUTTER_FADE: f32 = 0.12;
pub const DISC_TURN_FROM: f32 = 0.8;
/// A throw let go off the meter's line is tilted: a full curve bends its flight by this much, rad/s,
/// to the left let go early (a hyzer) and to the right let go late (an anhyzer).
pub const DISC_HYZER: f32 = 0.06;
/// A mishit wobbles: its wing carries this share of what it would, and the air drags it this many
/// times harder. It also leaves this share of the loft it was thrown with.
pub const DISC_WOBBLE_LIFT: f32 = 0.4;
pub const DISC_WOBBLE_DRAG: f32 = 2.5;
pub const DISC_WOBBLE_LOFT: f32 = 0.5;
/// Landing, a disc keeps this share of its speed along the ground; sliding, the ground holds it back
/// with this share of its weight; slower than `DISC_REST_SPEED` (m/s) where the slope cannot move it,
/// it lies still. Off a trunk or a wall it keeps `DISC_KICK` of its speed and drops.
pub const DISC_SKID: f32 = 0.6;
pub const DISC_SLIDE: f32 = 1.5;
pub const DISC_REST_SPEED: f32 = 0.3;
pub const DISC_KICK: f32 = 0.3;
/// Where a throw leaves the hand: this far below the eye and this far out along the throw, metres.
pub const DISC_RELEASE_DROP: f32 = 0.45;
pub const DISC_MUZZLE: f32 = 0.6;
/// A player this close (metres, along the ground) to their disc where it lies throws it from that lie:
/// the throw counts on its card. And this close to a tee, a throw with no lie starts that hole.
pub const DISC_REACH: f32 = 2.0;
pub const DISC_TEE_REACH: f32 = 3.0;
/// A disc into a basket's chains at up to this speed (m/s) drops into the tray; faster, it goes
/// through them, keeping `DISC_CHAIN_KEEP` of its speed.
pub const DISC_CATCH_SPEED: f32 = 18.0;
pub const DISC_CHAIN_KEEP: f32 = 0.3;
/// A disc that hits someone hurts them, by how hard it was going: this much at a driver's full speed
/// or more (a revolver round's), and in proportion below. At `DISC_KNOCKDOWN_SPEED` (m/s) or faster it
/// also knocks them off their feet, shoved `DISC_KNOCK_PUSH` m/s along its way.
pub const DISC_DAMAGE: u8 = 35;
pub const DISC_KNOCKDOWN_SPEED: f32 = 15.0;
pub const DISC_KNOCK_PUSH: f32 = 3.0;
/// A disc golf basket (`world::TREE_BASKET`), metres above its foot: the top of its band, the floor of
/// its tray (the top of its solid part), and the top of its chains, which hang inside `BASKET_CHAINS_RADIUS`
/// of its pole and are gathered `BASKET_CHAINS_FOOT` from it at the tray. The tray is `BASKET_RADIUS` wide
/// and `BASKET_TRAY_DEPTH` deep, the band `BASKET_BAND_RADIUS` wide, and the pole `BASKET_POLE_RADIUS` thick.
pub const BASKET_HEIGHT: f32 = 1.34;
pub const BASKET_TRAY: f32 = 0.67;
pub const BASKET_CHAINS_TOP: f32 = 1.28;
pub const BASKET_CHAINS_RADIUS: f32 = 0.27;
pub const BASKET_CHAINS_FOOT: f32 = 0.06;
pub const BASKET_RADIUS: f32 = 0.33;
pub const BASKET_TRAY_DEPTH: f32 = 0.18;
pub const BASKET_BAND_RADIUS: f32 = 0.29;
pub const BASKET_POLE_RADIUS: f32 = 0.025;
/// A disc nobody has thrown for this long is gone; one in a basket, sooner.
pub const DISC_TTL_TICKS: u32 = 900 * TICK_RATE;
pub const DISC_HOLED_TTL_TICKS: u32 = 10 * TICK_RATE;
/// The longest flight the aiming arc follows, ticks.
pub const DISC_PATH_TICKS: u32 = 15 * TICK_RATE;

/// Speed of a ski lift's cable and its chairs, m/s: quicker than a real chair lift, so a ride up a
/// hill takes minutes, not a quarter of an hour (BUILDINGS.md#ski-lifts).
pub const LIFT_SPEED: f32 = 4.0;
/// Distance between chairs along the cable, metres, about: a lift's loop holds a whole number of them.
pub const LIFT_CHAIR_SPACING: f32 = 40.0;
/// Distance between the cable going up and the one coming down, metres: the bull wheel's diameter.
pub const LIFT_GAUGE: f32 = 4.4;
/// How far a chair's seat hangs under the cable, metres.
pub const LIFT_CHAIR_DROP: f32 = 2.6;
/// Height of the cable over the ground at a station, metres: the seat is at a rider's knees there.
pub const LIFT_STATION_CABLE: f32 = 3.1;
/// Height of the cable over the ground at a pylon, metres, at the least, and at the most.
pub const LIFT_PYLON_CABLE: f32 = 9.0;
pub const LIFT_PYLON_MAX: f32 = 30.0;
/// Height a chair's seat keeps over the ground between the pylons, metres, at the least, once it is
/// clear of the stations.
pub const LIFT_CLEARANCE: f32 = 2.5;
/// Longest span between two pylons, metres: a longer one gets pylons put in.
pub const LIFT_SPAN: f32 = 220.0;
/// Width of one rider's place on a chair, metres.
pub const LIFT_SEAT_PITCH: f32 = 0.6;
/// Riders a chair carries when OpenStreetMap does not say, and the most it carries.
pub const LIFT_SEATS: u8 = 2;
pub const LIFT_MAX_SEATS: u8 = 4;
/// A soldier this near a chair's seat (metres, across the ground), where the seat is no higher
/// than `LIFT_BOARD_HEIGHT` (metres) over the ground, can sit down on it: only at the stations.
pub const LIFT_BOARD_RADIUS: f32 = 2.2;
pub const LIFT_BOARD_HEIGHT: f32 = 1.3;
/// Segments of the half circle a chair goes round a station's bull wheel on.
pub const LIFT_WHEEL_SEGMENTS: usize = 8;
/// Height of a riding soldier's capsule centre over the chair's seat, metres: the legs hang below it,
/// and the eye (crouched) is a sitting one's.
pub const LIFT_RIDER_CENTRE: f32 = 0.45;
