//! Footsteps on the headset: what a foot or an ape's hand comes down on (the browser's
//! `stepGround` and `groundOf`), and which of an ape's hands have just come down on something.
//! Someone on foot's feet come down where their stride says (`figures.rs`); an ape goes on its
//! hands, and each hand put down is heard as a step.

use crate::revs::Ground;
use std::collections::HashMap;
use worldmesh::ground::surface::{SURFACE_ASPHALT, SURFACE_DIRT, SURFACE_MUD, SURFACE_MUD_DEEP, SURFACE_MUD_FAINT, SURFACE_SAND, SURFACE_WATER};

/// Water deeper than this over the feet is waded through, metres (`STEP_WADE`).
const STEP_WADE: f32 = 0.08;
/// Feet this far over the bare ground are on a floor (a house's, a deck's), metres (`STEP_FLOOR`).
const STEP_FLOOR: f32 = 0.35;
/// How soon one of an ape's hands is heard coming down again after it last was, seconds: a hand
/// that brushes the ground and lifts again is one step.
const HAND_AGAIN: f32 = 0.18;
/// How fast an ape goes when its hands come down at their hardest, m/s.
const HAND_HARDEST: f32 = 6.0;

/// What a foot comes down on: the ground as a wheel hears it, or water waded through, or a floor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Footing {
    Ground(Ground),
    Wade,
    Floor,
}

impl Footing {
    /// The name of its steps in the sound bank.
    pub fn name(self) -> &'static str {
        match self {
            Footing::Ground(Ground::Tarmac) => "step_tarmac",
            Footing::Ground(Ground::Gravel) => "step_gravel",
            Footing::Ground(Ground::Grass) => "step_grass",
            Footing::Ground(Ground::Sand) => "step_sand",
            Footing::Ground(Ground::Mud) => "step_mud",
            Footing::Ground(Ground::Snow) => "step_snow",
            Footing::Ground(Ground::Ice) => "step_ice",
            Footing::Ground(Ground::Water) | Footing::Wade => "step_water",
            Footing::Floor => "step_floor",
        }
    }
}

/// How wet `surface` (`SURFACE_*`) is, 0 to 1 (`surfaceWetness`): 0 for anything but marsh.
pub fn wetness(surface: u8) -> f32 {
    match surface {
        SURFACE_MUD_DEEP => 1.0,
        SURFACE_MUD => 0.65,
        SURFACE_MUD_FAINT => 0.35,
        _ => 0.0,
    }
}

/// How `surface` (`SURFACE_*`) is heard underfoot or under a wheel (`groundOf`): in a `winter`
/// world everything off the ploughed roads is snow and the marsh is frozen, and so is the water
/// where it is `iced`.
pub fn ground_of(surface: u8, winter: bool, iced: bool) -> Ground {
    match surface {
        SURFACE_WATER if iced => Ground::Ice,
        SURFACE_WATER => Ground::Water,
        SURFACE_ASPHALT => Ground::Tarmac,
        _ if winter => {
            if wetness(surface) > 0.0 {
                Ground::Ice
            } else {
                Ground::Snow
            }
        }
        _ if wetness(surface) > 0.0 => Ground::Mud,
        SURFACE_DIRT => Ground::Gravel,
        SURFACE_SAND => Ground::Sand,
        _ => Ground::Grass,
    }
}

/// What feet at height `feet` come down on (`stepGround`): water over the ankles (`water`, its
/// surface, unless it is `iced`) is a wade, a step well above the bare ground (`ground`) is a floor,
/// and otherwise the ground's `surface` as `ground_of` hears it, grass where it is not known.
pub fn footing(feet: f32, ground: Option<f32>, water: Option<f32>, surface: Option<u8>, winter: bool, iced: bool) -> Footing {
    if !iced && water.is_some_and(|water| water - feet > STEP_WADE) {
        return Footing::Wade;
    }
    if ground.is_some_and(|ground| feet - ground > STEP_FLOOR) {
        return Footing::Floor;
    }
    Footing::Ground(ground_of(surface.unwrap_or(worldmesh::ground::surface::SURFACE_GRASS), winter, iced))
}

/// What feet at `at` come down on, from the bare ground and the water the physics knows and what
/// the streamed ground is made of.
pub fn footing_at(physics: &sim::Physics, streamer: &vkengine::world::Streamer, at: [f64; 3], winter: bool, iced: bool) -> Footing {
    let [x, y, z] = at.map(|c| c as f32);
    footing(y, physics.ground_under([x, y, z]), physics.water_surface(x, z), streamer.surface_at(at[0], at[2]), winter, iced)
}

/// One ape's hands as they were: which were on something, and how long since each came down.
struct Hands {
    touching: u8,
    since: [f32; 2],
    frame: u64,
}

/// Every ape's hands, to hear each come down.
#[derive(Default)]
pub struct Apes {
    hands: HashMap<u32, Hands>,
    frame: u64,
}

impl Apes {
    /// Starts a frame: apes not heard in the one before are forgotten.
    pub fn begin(&mut self) {
        let frame = self.frame;
        self.hands.retain(|_, hands| hands.frame == frame);
        self.frame += 1;
    }

    /// Ape `id`'s hands are on something as `touching` says (`REACH_*` bits), it goes at `speed`
    /// m/s, and `dt` seconds have passed: each hand just put down, 0 the left and 1 the right,
    /// with how hard, 0 to 1. Nothing is heard of an ape the first time it is seen.
    pub fn hands(&mut self, id: u32, touching: u8, speed: f32, dt: f32) -> impl Iterator<Item = (usize, f32)> + use<> {
        let frame = self.frame;
        let mut down = [None; 2];
        match self.hands.get_mut(&id) {
            Some(hands) => {
                for (side, since) in hands.since.iter_mut().enumerate() {
                    *since += dt;
                    let bit = 1 << side;
                    if touching & bit != 0 && hands.touching & bit == 0 && *since >= HAND_AGAIN {
                        *since = 0.0;
                        down[side] = Some((side, (0.2 + 0.8 * speed / HAND_HARDEST).min(1.0)));
                    }
                }
                hands.touching = touching;
                hands.frame = frame;
            }
            None => {
                self.hands.insert(id, Hands { touching, since: [HAND_AGAIN; 2], frame });
            }
        }
        down.into_iter().flatten()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_footing_is_the_ground_as_heard_a_wade_in_water_or_a_floor_above_the_ground() {
        assert_eq!(footing(10.0, Some(10.0), None, Some(SURFACE_ASPHALT), false, false), Footing::Ground(Ground::Tarmac));
        assert_eq!(footing(10.0, Some(10.0), None, Some(SURFACE_DIRT), false, false), Footing::Ground(Ground::Gravel));
        assert_eq!(footing(10.0, Some(10.0), None, None, false, false), Footing::Ground(Ground::Grass), "grass where the ground is not known yet");
        assert_eq!(footing(10.0, Some(10.0), None, Some(SURFACE_MUD), false, false), Footing::Ground(Ground::Mud));
        assert_eq!(footing(10.0, Some(9.7), Some(10.3), Some(SURFACE_WATER), false, false), Footing::Wade);
        assert_eq!(footing(10.0, Some(9.9), Some(10.05), Some(SURFACE_DIRT), false, false), Footing::Ground(Ground::Gravel), "a puddle under the ankles is the ground");
        assert_eq!(footing(13.0, Some(10.0), None, Some(SURFACE_ASPHALT), false, false), Footing::Floor);
    }

    #[test]
    fn in_winter_the_ground_is_snow_but_the_ploughed_road_and_the_marsh_and_lakes_are_ice() {
        assert_eq!(ground_of(SURFACE_DIRT, true, true), Ground::Snow);
        assert_eq!(ground_of(SURFACE_ASPHALT, true, true), Ground::Tarmac);
        assert_eq!(ground_of(SURFACE_MUD_FAINT, true, true), Ground::Ice);
        assert_eq!(ground_of(SURFACE_WATER, true, true), Ground::Ice);
        assert_eq!(ground_of(SURFACE_WATER, true, false), Ground::Water, "a winter world that keeps its open water");
        // Frozen water is walked on, not waded.
        assert_eq!(footing(10.0, Some(9.0), Some(10.0 + 0.5), Some(SURFACE_WATER), true, true), Footing::Floor);
    }

    #[test]
    fn an_apes_hand_is_heard_as_it_comes_down_harder_the_faster_it_goes_and_not_again_at_once() {
        let mut apes = Apes::default();
        let heard = |apes: &mut Apes, touching: u8, speed: f32, dt: f32| {
            apes.begin();
            apes.hands(7, touching, speed, dt).collect::<Vec<_>>()
        };
        assert!(heard(&mut apes, 0b11, 1.0, 0.1).is_empty(), "nothing the first time it is seen");
        assert!(heard(&mut apes, 0b10, 1.0, 0.1).is_empty(), "lifting a hand is not heard");
        let slow = heard(&mut apes, 0b11, 1.0, 0.2);
        assert_eq!(slow.len(), 1);
        assert_eq!(slow[0].0, 0);
        assert!(heard(&mut apes, 0b00, 6.0, 0.05).is_empty());
        let fast = heard(&mut apes, 0b01, 6.0, 0.05);
        assert!(fast.is_empty(), "a hand that only just came down is not heard again");
        assert!(heard(&mut apes, 0b00, 6.0, 0.2).is_empty());
        let fast = heard(&mut apes, 0b11, 6.0, 0.05);
        assert_eq!(fast.len(), 2, "{fast:?}");
        assert!(fast[0].1 > slow[0].1 && fast[0].1 <= 1.0);
        // An ape not seen for a frame is forgotten, and nothing is heard of it when it comes back.
        assert!(heard(&mut apes, 0b00, 1.0, 0.3).is_empty());
        apes.begin();
        assert!(heard(&mut apes, 0b11, 1.0, 0.3).is_empty());
    }
}
