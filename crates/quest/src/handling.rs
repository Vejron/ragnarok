//! A gun being worked, heard: the clicks and clacks of a reload at the moments its clip has them
//! (`RELOAD_SOUNDS` in `client_core::figure::gait`), for the player's own gun and an ape's. Everyone
//! else's are heard as their gait reloads it (`figures::Figures::handlings`).

use shared::consts::{ONE_ARM_RELOAD, TICK_RATE};
use shared::items::{ITEM_AK5, ITEM_AT_RIFLE, ITEM_REVOLVER, ITEM_SHOTGUN, ITEM_SNIPER};
use std::collections::HashMap;

/// A sound of a gun being worked (`GunHandling`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Handling {
    MagOut,
    MagIn,
    Rack,
    Release,
    Shell,
    Pump,
    CylinderOut,
    CylinderIn,
    /// The trigger pulled on an empty gun.
    Dry,
}

impl Handling {
    /// Every one of them, and the name of each in the sound bank.
    pub const ALL: [Handling; 9] = [Handling::MagOut, Handling::MagIn, Handling::Rack, Handling::Release, Handling::Shell, Handling::Pump, Handling::CylinderOut, Handling::CylinderIn, Handling::Dry];

    pub fn name(self) -> &'static str {
        match self {
            Handling::MagOut => "gun_mag_out",
            Handling::MagIn => "gun_mag_in",
            Handling::Rack => "gun_rack",
            Handling::Release => "gun_release",
            Handling::Shell => "gun_shell",
            Handling::Pump => "gun_pump",
            Handling::CylinderOut => "gun_cylinder_out",
            Handling::CylinderIn => "gun_cylinder_in",
            Handling::Dry => "gun_dry",
        }
    }
}

impl From<client_core::figure::gait::Handling> for Handling {
    fn from(heard: client_core::figure::gait::Handling) -> Self {
        use client_core::figure::gait::Handling as Gait;
        match heard {
            Gait::MagOut => Handling::MagOut,
            Gait::MagIn => Handling::MagIn,
            Gait::Rack => Handling::Rack,
            Gait::Release => Handling::Release,
            Gait::Shell => Handling::Shell,
            Gait::Pump => Handling::Pump,
            Gait::CylinderOut => Handling::CylinderOut,
            Gait::CylinderIn => Handling::CylinderIn,
        }
    }
}

/// The phases of a magazine's reload at which it leaves the gun and a new one goes in (`MAG_OUT`,
/// `MAG_IN`).
const MAG_OUT: f32 = 0.23;
const MAG_IN: f32 = 0.65;
const MAGAZINE: [(f32, Handling); 4] = [(MAG_OUT, Handling::MagOut), (MAG_IN, Handling::MagIn), (0.83, Handling::Rack), (0.86, Handling::Release)];
const SHELLS: [(f32, Handling); 6] = [(0.24, Handling::Shell), (0.4, Handling::Shell), (0.56, Handling::Shell), (0.72, Handling::Shell), (0.86, Handling::Pump), (0.91, Handling::Release)];
const CYLINDER: [(f32, Handling); 4] = [(0.18, Handling::CylinderOut), (0.5, Handling::Shell), (0.6, Handling::Shell), (0.7, Handling::CylinderIn)];

/// What is heard through the reload of `item` (`ITEM_*`), at its phases: none for what is not
/// reloaded by hand (`RELOAD_CLIP`).
fn heard_through(item: u8) -> &'static [(f32, Handling)] {
    match item {
        ITEM_AK5 | ITEM_SNIPER | ITEM_AT_RIFLE => &MAGAZINE,
        ITEM_SHOTGUN => &SHELLS,
        ITEM_REVOLVER => &CYLINDER,
        _ => &[],
    }
}

/// How far a reload's progress as the server knows it may be from where it is heard before it is
/// put right (`RELOAD_SLIP`).
const RELOAD_SLIP: f32 = 0.15;

/// One person's reload: what is in hand, and how far through it is, 0 to 1.
struct Reload {
    item: u8,
    progress: f32,
    frame: u64,
}

/// Everyone's reloads, the player's own among them.
#[derive(Default)]
pub struct Reloads {
    going: HashMap<u32, Reload>,
    frame: u64,
}

impl Reloads {
    /// Starts a frame: reloads not told of in the one before are over.
    pub fn begin(&mut self) {
        let frame = self.frame;
        self.going.retain(|_, reload| reload.frame == frame);
        self.frame += 1;
    }

    /// `id` is reloading `item`, as far as `known` (0 to 1) where that is known, the player's own
    /// from the server; `one_arm` with an arm gone, which takes twice as long. Between what is
    /// known the reload runs on by itself over the gun's reload, so another's, known only as a
    /// flag, is heard from when it began. Returns what has come due in the `dt` seconds since.
    pub fn run(&mut self, id: u32, item: u8, known: Option<f32>, one_arm: bool, dt: f32) -> impl Iterator<Item = Handling> + use<> {
        let frame = self.frame;
        let reload = self.going.entry(id).or_insert(Reload { item, progress: known.unwrap_or(0.0), frame });
        if reload.item != item {
            *reload = Reload { item, progress: known.unwrap_or(0.0), frame };
        }
        reload.frame = frame;
        if let Some(known) = known.filter(|known| (known - reload.progress).abs() > RELOAD_SLIP) {
            reload.progress = known;
        }
        let ticks = shared::items::def(item).map_or(0, |def| def.reload_ticks) * if one_arm { ONE_ARM_RELOAD } else { 1 };
        let before = reload.progress;
        if ticks > 0 {
            // Held just short of the end until the server says it is done.
            reload.progress = (reload.progress + dt * TICK_RATE as f32 / ticks as f32).min(1.0 - 1e-3);
        }
        let after = reload.progress;
        heard_through(item).iter().filter(move |(phase, _)| before < *phase && after >= *phase).map(|&(_, sound)| sound)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What is heard of `id` reloading `item` frame by frame at 90 a second for `seconds`.
    fn heard(reloads: &mut Reloads, id: u32, item: u8, seconds: f32) -> Vec<Handling> {
        let mut heard = Vec::new();
        for _ in 0..(seconds * 90.0) as usize {
            reloads.begin();
            heard.extend(reloads.run(id, item, None, false, 1.0 / 90.0));
        }
        heard
    }

    #[test]
    fn a_magazine_comes_out_goes_in_and_is_racked_and_a_shotgun_is_fed_its_shells_one_by_one() {
        let mut reloads = Reloads::default();
        let seconds = shared::items::def(ITEM_AK5).unwrap().reload_ticks as f32 / TICK_RATE as f32;
        assert_eq!(heard(&mut reloads, 1, ITEM_AK5, seconds * 1.2), [Handling::MagOut, Handling::MagIn, Handling::Rack, Handling::Release]);
        let mut reloads = Reloads::default();
        let seconds = shared::items::def(ITEM_SHOTGUN).unwrap().reload_ticks as f32 / TICK_RATE as f32;
        let shells = heard(&mut reloads, 2, ITEM_SHOTGUN, seconds * 1.2);
        assert_eq!(shells.iter().filter(|&&sound| sound == Handling::Shell).count(), 4);
        assert_eq!(shells.last(), Some(&Handling::Release));
    }

    #[test]
    fn a_reload_is_put_right_by_what_the_server_knows_and_heard_again_once_it_starts_again() {
        let mut reloads = Reloads::default();
        reloads.begin();
        assert_eq!(reloads.run(1, ITEM_AK5, Some(0.0), false, 0.01).count(), 0);
        // The server says it is further on than it was heard: it goes on from there, and what lay
        // between is not heard, as in the browser.
        reloads.begin();
        assert_eq!(reloads.run(1, ITEM_AK5, Some(0.7), false, 0.01).count(), 0);
        let rest: Vec<Handling> = (0..90).flat_map(|_| {
            reloads.begin();
            reloads.run(1, ITEM_AK5, None, false, 1.0 / 30.0).collect::<Vec<_>>()
        }).collect();
        assert_eq!(rest, [Handling::Rack, Handling::Release]);
        // A frame without it ends it; the next one starts from the start.
        reloads.begin();
        reloads.begin();
        reloads.begin();
        assert_eq!(reloads.run(1, ITEM_AK5, None, false, 0.01).count(), 0);
        let seconds = shared::items::def(ITEM_AK5).unwrap().reload_ticks as f32 / TICK_RATE as f32;
        assert_eq!(heard(&mut reloads, 1, ITEM_AK5, seconds * 1.2), [Handling::MagOut, Handling::MagIn, Handling::Rack, Handling::Release], "from the start again");
    }

    #[test]
    fn a_grenade_or_a_bandage_is_not_reloaded_with_a_sound() {
        let mut reloads = Reloads::default();
        assert!(heard(&mut reloads, 1, shared::items::ITEM_BANDAGE, 5.0).is_empty());
    }
}
