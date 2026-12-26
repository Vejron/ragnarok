//! The HIMARS's rocket: everything the game knows about it.

use super::*;

/// The HIMARS's guided rocket (`KIND_GMLRS`): a slim rocket 4 m long with folding tail fins, which leaves
/// one of the launcher's tubes along it and is flown from its nose by the gunner who fired it, as the
/// submarine's missile is (`KIND_MISSILE`), whose flight it shares (`Glide`): faster, further and with a
/// bigger warhead, but slower to turn.
pub const GMLRS_SEATS: usize = 1;
pub const GMLRS_HALF_EXTENTS: [f32; 3] = [0.17, 0.17, 1.97];
/// What its motor drives it at along its nose, m/s, how quickly it closes any gap to that, per second, and
/// the hardest it is pushed and sped up, m/s². With the drag that is 300 km/h.
pub const GMLRS_SPEED: f32 = 83.75;
pub const GMLRS_GRIP: f32 = 4.0;
pub const GMLRS_MAX_ACCEL: f32 = 140.0;
pub const GMLRS_SPEED_UP: f32 = 45.0;
/// The speed from which its fins turn it at their full rates, m/s: straight out of the tube they hardly bite.
pub const GMLRS_FIN_SPEED: f32 = 65.0;
/// The most it turns about its own axes, rad/s, and how quickly its angular velocity follows, per second.
pub const GMLRS_PITCH_RATE: f32 = 1.4;
pub const GMLRS_ROLL_RATE: f32 = 5.0;
pub const GMLRS_YAW_RATE: f32 = 1.0;
pub const GMLRS_RESPONSE: f32 = 8.0;
pub const GMLRS_MAX_BANK: f32 = 1.2;
/// How steeply its flier may ask it to climb or dive, radians.
pub const GMLRS_MAX_PITCH: f32 = 1.4;
/// Climbing fades out over the last 20 m below this height, and above it it is pushed down.
pub const GMLRS_CEILING: f32 = 500.0;
/// Air drag on the body, which is all that slows one whose motor has burnt out.
pub const GMLRS_DAMPING: f32 = 0.02;
/// How fast it leaves its tube, m/s.
pub const GMLRS_LAUNCH_SPEED: f32 = 35.0;
/// How long its motor burns, ticks, a little more than it takes to fly as far from its flier's body as it can be
/// flown, metres.
pub const GMLRS_ENERGY_TICKS: u32 = 33 * TICK_RATE;
pub const GMLRS_RANGE: f32 = 2500.0;
/// Its warhead: the biggest that anyone fires.
pub const GMLRS_BLAST_RADIUS: f32 = 13.0;
pub const GMLRS_DAMAGE: f32 = 350.0;
pub const GMLRS_KNOCK: f32 = 28.0;
pub const GMLRS_CRATER: [f32; 2] = [9.0, 0.9];
/// Shot down, its warhead only partly goes off.
pub const GMLRS_POP_RADIUS: f32 = 4.0;
pub const GMLRS_POP_DAMAGE: f32 = 50.0;
pub const GMLRS_POP_CRATER: [f32; 2] = [3.0, 0.3];
/// A contact that takes this much speed (m/s) out of it sets it off, as does coming this close to a
/// soldier (metres); out of fuel or its link lost, it falls this many ticks at most before it goes off.
pub const GMLRS_IMPACT_DV: f32 = 3.0;
pub const GMLRS_PROXIMITY: f32 = 1.5;
pub const GMLRS_FALL_TICKS: u32 = 4 * TICK_RATE;

const FLIGHT: Glide = Glide {
    speed: GMLRS_SPEED,
    grip: GMLRS_GRIP,
    max_accel: GMLRS_MAX_ACCEL,
    speed_up: GMLRS_SPEED_UP,
    fin_speed: GMLRS_FIN_SPEED,
    skid: true,
    pitch_rate: GMLRS_PITCH_RATE,
    yaw_rate: GMLRS_YAW_RATE,
    roll_rate: GMLRS_ROLL_RATE,
    response: GMLRS_RESPONSE,
    max_bank: GMLRS_MAX_BANK,
    max_pitch: GMLRS_MAX_PITCH,
    ceiling: GMLRS_CEILING,
};

/// Fired from a tube, not from a soldier's hand: the launcher places it.
const GUIDED: DroneDef = DroneDef {
    energy_ticks: GMLRS_ENERGY_TICKS,
    range: GMLRS_RANGE,
    blast_radius: GMLRS_BLAST_RADIUS,
    damage: GMLRS_DAMAGE,
    knock: GMLRS_KNOCK,
    pop_radius: GMLRS_POP_RADIUS,
    pop_damage: GMLRS_POP_DAMAGE,
    crater: GMLRS_CRATER,
    pop_crater: GMLRS_POP_CRATER,
    impact_dv: GMLRS_IMPACT_DV,
    proximity: GMLRS_PROXIMITY,
    fall_ticks: GMLRS_FALL_TICKS,
    weapon: WEAPON_GMLRS,
    pop_shown_as: WEAPON_ROCKET,
    launch: Launch::Tube,
};

/// Everything about it that is not its size, its numbers and its flight is the submarine's missile's.
pub(super) const GMLRS: VehicleDef = VehicleDef {
    kind: KIND_GMLRS,
    name: "Guided rocket",
    hp: 40,
    seats: GMLRS_SEATS,
    spec: Spec {
        half_extents: GMLRS_HALF_EXTENTS,
        // About 300 kg.
        density: 660.0,
        lift: Lift::Missile(&FLIGHT),
        linear_damping: GMLRS_DAMPING,
        ..missile::MISSILE.spec
    },
    drone: Some(GUIDED),
    ..missile::MISSILE
};
