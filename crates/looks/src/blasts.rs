//! How what goes off looks: how much fire, sparks, smoke, earth and wreckage each kind of blast has,
//! which weapon goes off as which and how wide, and the light a blast throws on the ground and what
//! stands on it. Each client lays out its own particles from these (the browser's `explosion.ts`, the
//! Quest's `vkengine::effects::blast`, with fewer layers).

use shared::consts::{AP_BLAST_RADIUS, BOMB_RADIUS, CANNON_RADIUS, EXPLOSION_RADIUS, ROCKET_BLAST_RADIUS, TORPEDO_BLAST_RADIUS, WRECK_BLAST_RADIUS};
use shared::items::{DRONE_BLAST_RADIUS, GRENADE_BLAST_RADIUS, LOITER_BLAST_RADIUS};
use shared::protocol::*;
use shared::vehicles::{missile::MISSILE_BLAST_RADIUS, mortar::MORTAR_RADIUS, ship_gun::BALL_BLAST_RADIUS, titan::TITAN_ROUND_RADIUS};

/// How much of each layer a kind of blast has; 1 is a grenade's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Blast {
    /// Its name in the browser's copy.
    pub name: &'static str,
    /// Fireball and flame.
    pub fire: f32,
    /// Sparks and embers thrown out.
    pub sparks: f32,
    /// The smoke that rises and stands after the fire.
    pub smoke: f32,
    /// Dirt thrown up, and the ring of dust along the ground.
    pub dirt: f32,
    /// Solid chunks and fragments that tumble clear of it. The Quest throws none yet.
    pub chunks: f32,
    /// Whether its dust goes out in an even ring and hangs after it, and a shockwave races over the
    /// ground. Not for a rapid-fire gun's small rounds, whose dust is thrown out in a ragged spray, or
    /// the same ring would repeat with every round and thirty would hang at once.
    pub ring: bool,
    /// Whether it is a vehicle going up: soot and bits of metal where another throws earth.
    pub wreck: bool,
}

impl Blast {
    const fn of(name: &'static str, fire: f32, sparks: f32, smoke: f32, dirt: f32, chunks: f32) -> Self {
        Self { name, fire, sparks, smoke, dirt, chunks, ring: true, wreck: false }
    }

    pub const GRENADE: Self = Self::of("grenade", 1.0, 1.0, 1.0, 0.8, 0.5);
    pub const ROCKET: Self = Self::of("rocket", 1.0, 1.2, 1.2, 1.0, 0.7);
    pub const SHELL: Self = Self::of("shell", 1.3, 1.3, 1.5, 1.6, 1.2);
    /// A solid shot's little charge, or round shot's powder: a sharp crack, not a fireball.
    pub const CANNON: Self = Self::of("cannon", 0.6, 1.6, 0.6, 0.6, 0.3);
    /// An autocannon's 20-40 mm rounds, landing several a second: sparks and a puff of earth, no ring.
    pub const AUTOCANNON: Self = Self { ring: false, ..Self::of("autocannon", 0.5, 1.4, 0.5, 0.45, 0.2) };
    pub const BOMB: Self = Self::of("bomb", 1.5, 1.4, 1.8, 1.8, 1.5);
    /// A vehicle going up: a sooty fire and thick black smoke, little earth.
    pub const WRECK: Self = Self { wreck: true, ..Self::of("wreck", 1.2, 1.1, 2.0, 0.5, 1.0) };
}

/// Every kind of blast.
pub const BLASTS: [Blast; 7] = [Blast::GRENADE, Blast::ROCKET, Blast::SHELL, Blast::CANNON, Blast::AUTOCANNON, Blast::BOMB, Blast::WRECK];

/// A weapon that goes off where it lands: how far its blast reaches, metres, and how it looks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WeaponBlast {
    pub weapon: u8,
    pub radius: f32,
    pub blast: Blast,
}

const fn goes_off(weapon: u8, radius: f32, blast: Blast) -> WeaponBlast {
    WeaponBlast { weapon, radius, blast }
}

/// Each weapon that goes off where it lands.
pub const WEAPON_BLASTS: [WeaponBlast; 16] = [
    goes_off(WEAPON_ROCKET, ROCKET_BLAST_RADIUS, Blast::ROCKET),
    goes_off(WEAPON_GRENADE, GRENADE_BLAST_RADIUS, Blast::GRENADE),
    goes_off(WEAPON_SHELL, EXPLOSION_RADIUS, Blast::SHELL),
    goes_off(WEAPON_AP, AP_BLAST_RADIUS, Blast::CANNON),
    goes_off(WEAPON_MORTAR, MORTAR_RADIUS, Blast::SHELL),
    // A Titan's rotary cannon's heavy round: a shell's fireball, smaller than a mortar bomb's.
    goes_off(WEAPON_ROTARY, TITAN_ROUND_RADIUS, Blast::SHELL),
    // Round shot: iron, and a little powder where it lands.
    goes_off(WEAPON_BALL, BALL_BLAST_RADIUS, Blast::CANNON),
    goes_off(WEAPON_WRECK, WRECK_BLAST_RADIUS, Blast::WRECK),
    goes_off(WEAPON_DRONE, DRONE_BLAST_RADIUS, Blast::GRENADE),
    goes_off(WEAPON_LOITER, LOITER_BLAST_RADIUS, Blast::SHELL),
    goes_off(WEAPON_MISSILE, MISSILE_BLAST_RADIUS, Blast::SHELL),
    goes_off(WEAPON_AUTOCANNON, CANNON_RADIUS, Blast::AUTOCANNON),
    // A turret torn off its ring goes off as a cannon's shot does.
    goes_off(WEAPON_TURRET, CANNON_RADIUS, Blast::CANNON),
    goes_off(WEAPON_BOMB, BOMB_RADIUS, Blast::BOMB),
    // A hen's egg goes off like a plane's bomb, and as wide.
    goes_off(WEAPON_EGG, BOMB_RADIUS, Blast::BOMB),
    // An Anvil's torpedo: a shell's fireball.
    goes_off(WEAPON_TORPEDO, TORPEDO_BLAST_RADIUS, Blast::SHELL),
];

/// How weapon `weapon` goes off where it lands, or `None` for one that does not burst (a round
/// striking, a crash).
pub fn blast_of(weapon: u8) -> Option<WeaponBlast> {
    WEAPON_BLASTS.iter().find(|blast| blast.weapon == weapon).copied()
}

/// A light a blast throws for a moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BlastLight {
    /// Its colour, sRGB.
    pub colour: u32,
    /// Its strength, before it is scaled by the blast's size (`size_of`) and, if `by_fire`, by its fire.
    pub strength: f32,
    /// Whether its strength goes with the blast's fire, up to one and a half times.
    pub by_fire: bool,
    /// How far it reaches, metres a metre of the blast's radius.
    pub reach: f32,
    /// How long it lasts, seconds.
    pub life: f32,
    /// How high over the blast it is: metres, and metres a metre of the blast's radius.
    pub rise: [f32; 2],
}

/// The flash of a blast, which lights the ground and what stands on it.
pub const FLASH: BlastLight = BlastLight { colour: 0xffa040, strength: 5.0, by_fire: false, reach: 8.0, life: 0.6, rise: [1.5, 0.0] };
/// The fire burning on after the flash: a dimmer, redder light from inside it, on its own smoke and the
/// ground under it.
pub const AFTERGLOW: BlastLight = BlastLight { colour: 0xff7a28, strength: 1.8, by_fire: true, reach: 4.0, life: 1.6, rise: [0.0, 0.4] };
/// A blast's lights are as strong as its radius over this many metres, held between `SIZE_BOUNDS`.
pub const SIZE_RADIUS: f32 = 5.0;
pub const SIZE_BOUNDS: [f32; 2] = [0.6, 2.0];

/// A light at a height over what it is round, of a colour, strength and reach, for a time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lit {
    /// How high over the blast it is, metres.
    pub rise: f32,
    /// Its colour, sRGB.
    pub colour: u32,
    pub strength: f32,
    /// How far it reaches, metres.
    pub reach: f32,
    /// How long it lasts, seconds.
    pub life: f32,
}

impl BlastLight {
    /// This light as a blast of `radius` metres with `blast`'s layers throws it (the browser's
    /// `blastLights` in `render/looks.ts`).
    pub fn of(&self, radius: f32, blast: &Blast) -> Lit {
        let size = (radius / SIZE_RADIUS).clamp(SIZE_BOUNDS[0], SIZE_BOUNDS[1]);
        let fire = if self.by_fire { blast.fire.min(1.5) } else { 1.0 };
        Lit { rise: self.rise[0] + self.rise[1] * radius, colour: self.colour, strength: self.strength * size * fire, reach: self.reach * radius, life: self.life }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_goes_off_has_one_blast_and_a_round_striking_none() {
        for (k, blast) in WEAPON_BLASTS.iter().enumerate() {
            assert!(WEAPON_BLASTS[..k].iter().all(|other| other.weapon != blast.weapon), "weapon {} twice", blast.weapon);
            assert!(blast.radius > 0.0);
        }
        assert_eq!(blast_of(WEAPON_SHELL).map(|blast| blast.blast), Some(Blast::SHELL));
        assert_eq!(blast_of(WEAPON_BULLET), None);
        assert!(BLASTS.iter().filter(|blast| !blast.ring).eq([&Blast::AUTOCANNON]), "only an autocannon's rounds throw no ring");
    }

    #[test]
    fn a_bigger_blast_lights_more_ground_and_its_fire_burns_on_redder_and_dimmer() {
        let flash = FLASH.of(EXPLOSION_RADIUS, &Blast::SHELL);
        let glow = AFTERGLOW.of(EXPLOSION_RADIUS, &Blast::SHELL);
        assert!(glow.strength < flash.strength && glow.life > flash.life && glow.reach < flash.reach);
        assert!(FLASH.of(1.0, &Blast::GRENADE).strength == FLASH.strength * SIZE_BOUNDS[0], "a small one is held to the least");
        assert!(FLASH.of(100.0, &Blast::BOMB).strength == FLASH.strength * SIZE_BOUNDS[1]);
        assert_eq!(FLASH.of(5.0, &Blast::GRENADE).rise, 1.5);
    }
}
