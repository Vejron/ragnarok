//! A vehicle's guns as their rounds leave them, as the browser's `presenters/guns.ts` has it: each
//! gun counts its rounds in a component the server replicates (`turret`, a tank's roof gun's
//! `pintle`, a plane's forward guns' `arms`), and a count gone up since the frame before is that
//! many rounds fired, each seen as a flash at the muzzle and heard as its gun's bang. Its shells
//! fly as projectiles the server sends. Its bullets the server never sends: `bullets` says which
//! guns fire them and how far, and each one counted is flown from the muzzle here
//! (`client_core::mounted`).

use shared::mounts::{Fire, Muzzle, Show};
use shared::protocol::*;
use shared::vehicles::vehicle_def;
use shared::vehicles::{amv::AMV_BARREL_LENGTH, cb90::CB90_CANNON_LENGTH, cb90::CB90_MG_LENGTH, mortar::MORTAR_BARREL_LENGTH, pak::PAK_BARREL_LENGTH, pbv::PBV_BARREL_LENGTH};
use shared::vehicles::{huey::HUEY_GUN_LENGTH, strf::STRF_BARREL_LENGTH, strv::STRV_BARREL_LENGTH, strv122::STRV122_BARREL_LENGTH, strv122::STRV122_MG_LENGTH};
use shared::vehicles::{skua::SKUA_ARM_LENGTH, tank::TANK_BARREL_LENGTH, tank::TANK_MG_LENGTH, rg32::RG32_MG_LENGTH, titan::TITAN_GUN_LENGTH, walker::WALKER_GUN_LENGTH};
use std::collections::HashMap;

pub use client_core::mounted::MOST_ROUNDS;

/// What a gun sounds like as it fires.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bang {
    /// A gun that fires shells: a tank's, louder and deeper (`heavy`), or an autocannon's.
    Cannon { heavy: bool },
    /// A machine gun, a crack and a thump each round; a plane's ring gun (`rear`) is lighter.
    MachineGun { rear: bool },
    /// An Ion's or an Anvil's blaster bolt.
    Blaster,
    /// A walker's laser.
    Laser,
}

/// How a plane's forward guns' shot looks at their muzzles, as the browser's `Turrets` draws it: an
/// Ion's and an Anvil's blasters, the rest autocannons. A turret's gun is its kind's
/// `looks::KindLook::gun`, and a roof gun a machine gun.
pub fn forward_muzzle(kind: u8) -> &'static looks::muzzles::Muzzle {
    if matches!(kind, KIND_ION | KIND_ANVIL) { &looks::muzzles::BLASTER } else { &looks::muzzles::AUTOCANNON }
}

/// Which of a vehicle's guns counts its rounds where.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Counter {
    /// The `turret` component's count.
    Turret,
    /// A tank's roof gun's, in `pintle`.
    Roof,
    /// A plane's forward guns', in `arms`.
    Forward,
}

/// How the gun a kind counts in its `turret` is heard, and how far its muzzle is from the point
/// its barrel nods about, metres (the browser's `cannonOf`, and its ring and machine guns). A
/// robot rooster's eyes charge and are not heard here.
pub fn turret_gun(kind: u8) -> Option<(Bang, f32)> {
    let heavy = Bang::Cannon { heavy: true };
    let light = Bang::Cannon { heavy: false };
    Some(match kind {
        KIND_TITAN => (heavy, TITAN_GUN_LENGTH),
        KIND_WALKER => (Bang::Laser, WALKER_GUN_LENGTH),
        KIND_SKUA_ROBOT => (light, SKUA_ARM_LENGTH),
        KIND_STRV => (heavy, STRV_BARREL_LENGTH),
        KIND_STRV122 => (heavy, STRV122_BARREL_LENGTH),
        KIND_TANK => (heavy, TANK_BARREL_LENGTH),
        KIND_STRF => (light, STRF_BARREL_LENGTH),
        KIND_CB90 => (light, CB90_CANNON_LENGTH),
        KIND_PBV => (light, PBV_BARREL_LENGTH),
        KIND_AMV => (light, AMV_BARREL_LENGTH),
        KIND_MORTAR => (light, MORTAR_BARREL_LENGTH),
        KIND_PAK => (light, PAK_BARREL_LENGTH),
        // A plane's rear ring gun, which on an Ion or an Anvil is a blaster.
        KIND_SEAPLANE | KIND_PE2 => (Bang::MachineGun { rear: true }, 0.0),
        KIND_ION | KIND_ANVIL => (Bang::Blaster, 0.0),
        KIND_RG32 => (Bang::MachineGun { rear: false }, RG32_MG_LENGTH),
        KIND_HUEY => (Bang::MachineGun { rear: false }, HUEY_GUN_LENGTH),
        _ => return None,
    })
}

/// How a kind's roof gun is heard, and how far its muzzle is from the point it nods about, metres.
pub fn roof_gun(kind: u8) -> (Bang, f32) {
    let length = match kind {
        KIND_CB90 => CB90_MG_LENGTH,
        KIND_STRV122 => STRV122_MG_LENGTH,
        _ => TANK_MG_LENGTH,
    };
    (Bang::MachineGun { rear: false }, length)
}

/// Whether a kind's `arms` count a plane's forward guns.
pub fn has_forward_guns(kind: u8) -> bool {
    matches!(kind, KIND_PLANE | KIND_SEAPLANE | KIND_SPITFIRE | KIND_PE2 | KIND_ION | KIND_ANVIL | KIND_SKUA)
}

/// How a plane's forward guns are heard: an Ion's and an Anvil's are blasters, the rest
/// autocannons, each round on its own.
pub fn forward_guns(kind: u8) -> Bang {
    if matches!(kind, KIND_ION | KIND_ANVIL) { Bang::Blaster } else { Bang::Cannon { heavy: false } }
}

/// How far the rounds of the gun a kind counts in `counter` fly, metres, and its weapon (`WEAPON_MG`,
/// `WEAPON_BLASTER` for an Ion's bolts, `WEAPON_AUTOCANNON`), if that gun fires bullets: rounds the
/// server flies and does not send, which are drawn from the count. Nothing for a gun whose shells
/// the server sends, and for no gun.
pub fn bullets(kind: u8, counter: Counter) -> Option<(f32, u8)> {
    let show = match counter {
        Counter::Turret => Show::Turret,
        Counter::Roof => Show::Pintle,
        Counter::Forward => Show::Guns,
    };
    vehicle_def(kind).mounts.iter().filter(|mount| mount.show == show).find_map(|mount| match mount.fire {
        Fire::Bullet { range, weapon, .. } => Some((range, weapon)),
        _ => None,
    })
}

/// Where round number `round` of a plane's forward guns leaves it and the way it goes, unit, in the hull
/// frame: from each gun's muzzle in turn, as the server fires them, along the nose or toed in to where they
/// cross. Nothing for a kind without them.
pub fn forward_round(kind: u8, round: u8) -> Option<([f32; 3], [f32; 3])> {
    let mount = vehicle_def(kind).mounts.iter().find(|mount| mount.show == Show::Guns)?;
    let at = match mount.muzzle {
        Muzzle::Turns(muzzles) => muzzles[usize::from(round) % muzzles.len()],
        Muzzle::One(at) => at,
        _ => return None,
    };
    Some((at, mount.aim.fixed(at)))
}

/// Every gun's count of rounds as last seen, by its vehicle and which of its guns.
#[derive(Default)]
pub struct Counts {
    seen: HashMap<(u32, Counter), (u8, bool)>,
}

impl Counts {
    /// Forgets the guns that were not seen in the frame before, and starts a frame.
    pub fn begin(&mut self) {
        self.seen.retain(|_, (_, seen)| std::mem::take(seen));
    }

    /// How many rounds vehicle `id`'s gun `counter` has fired since the frame before, its count
    /// now `shots`: none at its first sight, and at most `MOST_ROUNDS`.
    pub fn fired(&mut self, id: u32, counter: Counter, shots: u8) -> u8 {
        let (before, seen) = self.seen.entry((id, counter)).or_insert((shots, false));
        let fired = shots.wrapping_sub(*before).min(MOST_ROUNDS);
        (*before, *seen) = (shots, true);
        fired
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_gun_first_seen_has_not_fired_and_after_that_each_round_its_count_goes_up_is_fired() {
        let mut counts = Counts::default();
        counts.begin();
        assert_eq!(counts.fired(7, Counter::Turret, 250), 0, "first seen");
        assert_eq!(counts.fired(7, Counter::Roof, 3), 0, "its roof gun is another gun");
        counts.begin();
        assert_eq!(counts.fired(7, Counter::Turret, 252), 2);
        assert_eq!(counts.fired(7, Counter::Roof, 3), 0);
        counts.begin();
        assert_eq!(counts.fired(7, Counter::Turret, 1), MOST_ROUNDS, "past 255 the count goes round, and five at once is a gap, not a burst");
        counts.begin();
        counts.begin();
        assert_eq!(counts.fired(7, Counter::Turret, 9), 0, "a gun not seen for a frame is forgotten, and seen again for the first time");
    }

    #[test]
    fn a_planes_forward_rounds_leave_its_muzzles_in_turn_and_wing_guns_cross_ahead() {
        for def in shared::vehicles::VEHICLES.iter().filter(|def| has_forward_guns(def.kind)) {
            assert!(forward_round(def.kind, 0).is_some(), "{} fires from somewhere", def.name);
        }
        let ([left, up, front], way) = forward_round(KIND_SPITFIRE, 0).unwrap();
        let ([right, ..], _) = forward_round(KIND_SPITFIRE, 1).unwrap();
        assert!(left < -1.5 && right == -left, "{left} {right}");
        let reach = shared::consts::SPITFIRE_GUN_CONVERGE / -way[2];
        assert!((left + way[0] * reach).abs() < 1e-3 && (up + way[1] * reach).abs() < 1e-3, "{way:?} from {front}");
        assert_eq!(forward_round(KIND_PLANE, 1).unwrap().1, [0.0, 0.0, -1.0], "the Camel's point along its nose");
    }

    #[test]
    fn the_guns_whose_rounds_the_server_does_not_send_are_the_ones_that_fire_bullets() {
        use shared::vehicles::pbv::PBV_CANNON_RANGE;
        assert_eq!(bullets(KIND_PBV, Counter::Turret), Some((PBV_CANNON_RANGE, WEAPON_AUTOCANNON)), "a Pbv's 20 mm rounds are bullets");
        assert_eq!(bullets(KIND_HELI, Counter::Turret), None, "the gunship has only its rockets, which are sent");
        assert!(bullets(KIND_SEAPLANE, Counter::Forward).is_some() && bullets(KIND_SEAPLANE, Counter::Turret).is_some(), "a plane's forward guns and its ring gun");
        assert_eq!(bullets(KIND_PLANE, Counter::Turret), None, "a Camel has no ring gun");
        assert!(bullets(KIND_TANK, Counter::Roof).is_some_and(|(range, weapon)| range > 100.0 && weapon == WEAPON_MG), "a tank's roof gun");
        assert_eq!(bullets(KIND_TANK, Counter::Turret), None, "its main gun's shells are sent");
        assert_eq!(bullets(KIND_STRF, Counter::Turret), None, "and so are a Strf 90's 40 mm rounds");
        assert!(bullets(KIND_ION, Counter::Forward).is_some_and(|(_, weapon)| weapon == WEAPON_BLASTER), "an Ion's are bolts");
        assert_eq!(bullets(KIND_JEEP, Counter::Turret), None, "a jeep has no gun");
    }
}
