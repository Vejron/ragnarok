//! How a gun's shot looks at its muzzle, by the kind of gun (docs/EFFECTS.md#gunfire): how big the flash and
//! the flame, how much smoke it blows out and how long that hangs, what a muzzle brake throws sideways,
//! the burning grains, the dust it lifts, how long the barrel goes on smoking afterwards, and the light
//! the flash throws. The browser draws all of it (`Effects.gunfire`, `Effects.barrelSmoke`); the Quest
//! draws the flash at its size against a rifle's, its sparks and a wisp of smoke, and throws its light.

use crate::effects::BOLT_GREEN;
use shared::items::{ITEM_AK5, ITEM_AT_RIFLE, ITEM_FLARE, ITEM_REVOLVER, ITEM_SHOTGUN, ITEM_SNIPER};

/// The light a muzzle's flash throws on the world round it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MuzzleLight {
    /// Its colour, sRGB.
    pub colour: u32,
    pub strength: f32,
    /// How far it reaches, metres.
    pub reach: f32,
    /// How long it lasts, seconds.
    pub life: f32,
}

/// How a kind of gun's shot looks at its muzzle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Muzzle {
    /// Its name in the browser's copy.
    pub name: &'static str,
    /// How wide the flash at the muzzle is, metres.
    pub flash: f32,
    /// Half the width of the star of petals seen straight down the bore, metres; 0 for none.
    pub star: f32,
    /// How far the tongue of flame reaches along the bore, metres; 0 for none.
    pub flame: f32,
    /// Puffs of smoke blown out ahead of the muzzle.
    pub smoke: f32,
    /// How wide one of those puffs has swollen by the time it is gone, metres.
    pub puff: f32,
    /// The smoke's colours, each puff one of them, sRGB.
    pub tone: &'static [u32],
    /// How opaque the smoke is as it leaves, 0 to 1.
    pub alpha: f32,
    /// Seconds the blown smoke hangs.
    pub hang: f32,
    /// Puffs thrown out of each side of a muzzle brake; 0 for a bare muzzle.
    pub brake: f32,
    /// Burning grains of propellant thrown out ahead: fast, hot and gone in a fifth of a second.
    pub sparks: f32,
    /// Slower grains that go on burning, arc down and bounce.
    pub embers: f32,
    /// How wide a cloud of dust the blast lifts off ground near the muzzle, metres; 0 for none.
    pub dust: f32,
    /// Seconds the barrel goes on smoking after its last shot; 0 for a gun that does not.
    pub linger: f32,
    /// Wisps a second out of the muzzle when the barrel is at its hottest.
    pub wisps: f32,
    /// How much of its full heat one shot gives the barrel: 1 for a gun that smokes its most after every
    /// shot, less for one that builds up to it.
    pub heat: f32,
    /// The flash's light.
    pub light: MuzzleLight,
}

impl Muzzle {
    /// How many times `SIZE_ONE` its flash is: what the Quest scales its flash, sparks and smoke by.
    pub fn size(&self) -> f32 {
        self.flash / SIZE_ONE
    }

    /// Whether it fires light and not powder: a flash and its light, no flame, smoke or grains.
    pub fn of_light(&self) -> bool {
        self.flame == 0.0 && self.smoke == 0.0
    }
}

/// The flash the Quest's muzzle effect is drawn for at its own size, metres wide.
const SIZE_ONE: f32 = 0.8;

const GREY: &[u32] = &[0xa8a6a2, 0x8a8885, 0x74726f];
const PALE: &[u32] = &[0x9a9895, 0x858380, 0xa8a6a2];
const POWDER: &[u32] = &[0x2a2826, 0x3a3734, 0x1e1d1c, 0x4a4743];
/// Thin, pale smoke off smokeless powder.
const HAZE: &[u32] = &[0xc4c2be, 0xb2b0ac, 0xa09e9a];

const fn light(colour: u32, strength: f32, reach: f32, life: f32) -> MuzzleLight {
    MuzzleLight { colour, strength, reach, life }
}

/// A tank's or an anti-tank gun's cannon: a great flash, jets out of both sides of the brake, a bank of
/// smoke and the ground blown clean.
pub const CANNON: Muzzle = Muzzle {
    name: "cannon", flash: 4.5, star: 1.6, flame: 3.0, smoke: 18.0, puff: 4.2, tone: GREY, alpha: 0.8, hang: 5.5, brake: 4.0, sparks: 30.0, embers: 8.0, dust: 5.0,
    linger: 5.0, wisps: 14.0, heat: 1.0, light: light(0xffc060, 7.0, 22.0, 0.12),
};

/// An autocannon: a small sharp flash and thin smoke each round, and a barrel that smokes more the
/// longer it fires.
pub const AUTOCANNON: Muzzle = Muzzle {
    name: "autocannon", flash: 2.0, star: 0.7, flame: 1.2, smoke: 4.0, puff: 2.0, tone: PALE, alpha: 0.4, hang: 2.0, brake: 0.0, sparks: 10.0, embers: 2.0, dust: 0.0,
    linger: 3.0, wisps: 10.0, heat: 0.3, light: light(0xffc060, 4.0, 14.0, 0.09),
};

/// A Titan's rotary cannon: an autocannon's shot, larger, with a haze that thickens while the barrels
/// turn.
pub const ROTARY: Muzzle = Muzzle {
    name: "rotary", flash: 2.8, star: 0.9, flame: 1.8, smoke: 5.0, puff: 2.6, tone: PALE, alpha: 0.45, hang: 2.5, brake: 0.0, sparks: 14.0, embers: 3.0, dust: 0.0,
    linger: 4.0, wisps: 16.0, heat: 0.2, light: light(0xffc060, 6.0, 24.0, 0.12),
};

/// A mortar: a flash and a column of smoke up out of the tube, and dust off the ground round its
/// baseplate.
pub const MORTAR: Muzzle = Muzzle {
    name: "mortar", flash: 2.6, star: 0.8, flame: 1.5, smoke: 10.0, puff: 3.4, tone: PALE, alpha: 0.5, hang: 3.5, brake: 0.0, sparks: 10.0, embers: 4.0, dust: 4.0,
    linger: 3.5, wisps: 10.0, heat: 1.0, light: light(0xffc060, 5.0, 16.0, 0.1),
};

/// A black-powder gun: a long tongue of fire and a great bank of thick, dark smoke that hangs as the
/// wind takes it.
pub const BLACK_POWDER: Muzzle = Muzzle {
    name: "blackPowder", flash: 4.5, star: 1.5, flame: 2.8, smoke: 18.0, puff: 6.5, tone: POWDER, alpha: 0.75, hang: 7.0, brake: 0.0, sparks: 20.0, embers: 10.0, dust: 0.0,
    linger: 6.0, wisps: 12.0, heat: 1.0, light: light(0xffa040, 6.0, 20.0, 0.15),
};

/// A recoilless launcher's muzzle: a flash and a little smoke ahead (its backblast is drawn apart).
pub const LAUNCHER: Muzzle = Muzzle {
    name: "launcher", flash: 2.4, star: 0.8, flame: 1.0, smoke: 4.0, puff: 2.2, tone: PALE, alpha: 0.35, hang: 1.8, brake: 0.0, sparks: 6.0, embers: 2.0, dust: 0.0,
    linger: 0.0, wisps: 0.0, heat: 0.0, light: light(0xffb060, 3.0, 10.0, 0.09),
};

/// A walker's gun, which fires light and not powder: the flash alone.
pub const BEAM: Muzzle = Muzzle {
    name: "beam", flash: 2.4, star: 0.0, flame: 0.0, smoke: 0.0, puff: 0.0, tone: PALE, alpha: 0.0, hang: 0.0, brake: 0.0, sparks: 0.0, embers: 0.0, dust: 0.0,
    linger: 0.0, wisps: 0.0, heat: 0.0, light: light(0xffc060, 4.0, 14.0, 0.09),
};

/// An Ion's blasters, which fire light and not powder: no flame or smoke, only a green light thrown
/// about (the browser's `Effects.blasterFlash` draws its flash).
pub const BLASTER: Muzzle = Muzzle {
    name: "blaster", flash: 1.3, star: 0.0, flame: 0.0, smoke: 0.0, puff: 0.0, tone: PALE, alpha: 0.0, hang: 0.0, brake: 0.0, sparks: 0.0, embers: 0.0, dust: 0.0,
    linger: 0.0, wisps: 0.0, heat: 0.0, light: light(BOLT_GREEN, 4.0, 12.0, 0.08),
};

/// A revolver or a flare gun: a short bright flash and a little puff that soon thins.
pub const PISTOL: Muzzle = Muzzle {
    name: "pistol", flash: 0.525, star: 0.21, flame: 0.19, smoke: 2.0, puff: 0.8, tone: HAZE, alpha: 0.32, hang: 1.2, brake: 0.0, sparks: 3.0, embers: 1.0, dust: 0.0,
    linger: 0.0, wisps: 0.0, heat: 0.0, light: light(0xffd890, 1.04, 6.0, 0.07),
};

/// An assault rifle: a star of a flash, a puff of haze each round, and a barrel that wisps after a long
/// burst.
pub const RIFLE: Muzzle = Muzzle {
    name: "rifle", flash: 0.6, star: 0.22, flame: 0.26, smoke: 2.0, puff: 0.9, tone: HAZE, alpha: 0.26, hang: 1.5, brake: 0.0, sparks: 5.0, embers: 1.0, dust: 0.0,
    linger: 2.5, wisps: 6.0, heat: 0.08, light: light(0xffd890, 1.04, 6.0, 0.06),
};

/// A sniper's or an anti-tank rifle: a big flash with jets out of its muzzle brake, a cloud of haze that hangs, dust off the ground when
/// fired low, and a smoking barrel.
pub const SNIPER: Muzzle = Muzzle {
    name: "sniper", flash: 0.9, star: 0.38, flame: 0.45, smoke: 5.0, puff: 1.4, tone: HAZE, alpha: 0.32, hang: 2.2, brake: 1.0, sparks: 8.0, embers: 3.0, dust: 1.6,
    linger: 2.0, wisps: 6.0, heat: 1.0, light: light(0xffd890, 1.56, 8.0, 0.08),
};

/// A shotgun: a fat flash, a long tongue of fire and a puff of grey smoke.
pub const SHOTGUN: Muzzle = Muzzle {
    name: "shotgun", flash: 0.975, star: 0.34, flame: 0.6, smoke: 4.0, puff: 1.2, tone: PALE, alpha: 0.32, hang: 1.6, brake: 0.0, sparks: 11.0, embers: 4.0, dust: 0.0,
    linger: 1.5, wisps: 5.0, heat: 1.0, light: light(0xffc070, 1.43, 7.0, 0.08),
};

/// A vehicle's machine gun: a rifle's flash and a little haze each round.
pub const MACHINE_GUN: Muzzle = Muzzle {
    name: "machineGun", flash: 0.675, star: 0.24, flame: 0.3, smoke: 1.0, puff: 1.0, tone: HAZE, alpha: 0.22, hang: 1.4, brake: 0.0, sparks: 4.0, embers: 1.0, dust: 0.0,
    linger: 0.0, wisps: 0.0, heat: 0.0, light: light(0xffd890, 1.04, 6.0, 0.05),
};

/// Every kind of gun's muzzle.
pub const MUZZLES: [&Muzzle; 13] = [&CANNON, &AUTOCANNON, &ROTARY, &MORTAR, &BLACK_POWDER, &LAUNCHER, &BEAM, &BLASTER, &PISTOL, &RIFLE, &SNIPER, &SHOTGUN, &MACHINE_GUN];

/// How each hand-held gun goes off, by its item; any not named goes off as a rifle.
pub const SMALL_ARMS: [(u8, &Muzzle); 6] = [(ITEM_REVOLVER, &PISTOL), (ITEM_FLARE, &PISTOL), (ITEM_AK5, &RIFLE), (ITEM_SNIPER, &SNIPER), (ITEM_AT_RIFLE, &SNIPER), (ITEM_SHOTGUN, &SHOTGUN)];

/// How hand-held gun `item` goes off.
pub fn small_arms_of(item: u8) -> &'static Muzzle {
    SMALL_ARMS.iter().find(|(gun, _)| *gun == item).map_or(&RIFLE, |(_, muzzle)| muzzle)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cannons_flash_is_bigger_than_a_rifles_and_a_gun_of_light_throws_no_smoke() {
        assert!(RIFLE.size() < 1.0, "a rifle's flash is drawn smaller than the Quest's own");
        assert!(CANNON.size() > AUTOCANNON.size() && AUTOCANNON.size() > MACHINE_GUN.size());
        assert!(BEAM.of_light() && BLASTER.of_light() && !RIFLE.of_light());
        assert_eq!(small_arms_of(ITEM_SNIPER), &SNIPER);
        assert_eq!(small_arms_of(shared::items::ITEM_GRENADE), &RIFLE);
        for (k, muzzle) in MUZZLES.iter().enumerate() {
            assert!(MUZZLES[..k].iter().all(|other| other.name != muzzle.name), "{} twice", muzzle.name);
        }
    }
}
