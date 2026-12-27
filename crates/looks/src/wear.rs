//! How a car shows the crash damage the server reports (`DAMAGE_*`): at what damage to a side its
//! lamps break, its windscreen cracks and its bumper and door come off, how deep it dents and how far
//! its wheels lean, how a door follows the server and what is thrown off. The browser's `carwear.ts`
//! and the Quest's `wear.rs` draw from these.

/// Damage to the front or the back at which the lamps on that end break, and to the front at which
/// the windscreen cracks.
pub const LIGHTS_BREAK: u8 = 90;
pub const GLASS_CRACKS: u8 = 120;
/// Damage to a side at which a bumper, and a door of a car whose doors are not hung, comes off.
pub const BUMPER_FALLS: u8 = 160;
pub const DOOR_FALLS: u8 = 200;
/// How deep a side's full damage dents it, metres, and how far round the hit a dent reaches, metres.
pub const MAX_DENT: f32 = 0.3;
pub const DENT_REACH: f32 = 0.9;
/// How far a wheel leans at full damage, radians. Rolling, the lean shows as a wobble.
pub const MAX_CAMBER: f32 = 0.32;
/// How fast a drawn door catches up with how far open the server last said it is, per second: it
/// smooths the steps between snapshots.
pub const DOOR_FOLLOW: f32 = 25.0;
/// A door that comes off standing open was snagged and torn off: it is left behind with this share of
/// the car's velocity.
pub const TORN_KEEPS: f32 = 0.15;
/// How much of the car's velocity a piece thrown off keeps, and how hard it is thrown away from the
/// car, the least and the most, m/s.
pub const FLUNG_KEEPS: f32 = 0.7;
pub const FLING: [f32; 2] = [2.5, 4.5];
/// The colours of a broken lamp and of cracked glass, sRGB (0xrrggbb).
pub const BROKEN: u32 = 0x262626;
pub const CRACKED: u32 = 0xd9e3e8;

/// What comes off any vehicle when it goes up (`FLAG_WRECKED`), by the names its model gives the
/// pieces: a turret with its gun, a plane's or a hen's wings (an Anvil's halves of its crossbar, each with
/// its nacelle), a propeller or two, a helicopter's rotors, a walker's legs from the hip, the doors, and a car's
/// wheels. Each one still on is thrown clear once; what was shot off before is already gone.
pub const WRECK_PIECES: [&str; 17] = ["turret", "wing_L", "wing_R", "prop", "prop_L", "prop_R", "rotor", "tail_rotor", "hip_L", "hip_R", "door_FL", "door_FR", "door_B", "wheel_FL", "wheel_FR", "wheel_RL", "wheel_RR"];
/// How hard a piece is thrown when its vehicle goes up, on top of the vehicle's own velocity, m/s: out
/// from the vehicle's middle through the piece, the least and the most, and upwards, the least and the
/// most. A piece over the middle (a turret, a rotor) goes out whichever way chance has it.
pub const WRECK_OUT: [f32; 2] = [4.0, 8.0];
pub const WRECK_UP: [f32; 2] = [6.0, 11.0];
/// How fast a thrown piece tumbles, at most, rad/s about each axis.
pub const WRECK_SPIN: f32 = 6.0;
