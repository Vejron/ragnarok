//! Which of the enemy's vehicles each side has in sight in a battle, for its people to have them marked
//! (GAME-MODES.md#people-in-it). Bots see what their own eyes and guns have found; a person, whatever is in
//! the open round them, wherever they look: who can fire at them from in sight can be found.

use super::side_of;
use crate::entities::With;
use crate::game::{Bot, Player, Seats, Vehicle, World};
use crate::mechanics::{Ghost, human, in_the_open};
use shared::consts::TICK_RATE;
use shared::vehicles::vehicle_def;

/// How far a person sees them, metres: as far as they are sent what is there (`INTEREST_RADIUS`).
const SEES: f32 = 300.0;
/// How long one stays marked once nobody sees it, seconds.
const KEPT: u32 = 4;
/// How high over a vehicle's roof whoever is in it looks from, metres.
const OVER_THE_ROOF: f32 = 1.0;

/// An enemy's vehicle that side `by` has in sight, or had until lately: marked until tick `until`. A component on
/// the vehicle's entity.
#[derive(crate::entities::Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spotted {
    by: usize,
    until: u32,
    /// The person who found it, when nobody else of their side had it in sight.
    pub finder: Option<u32>,
}

impl Spotted {
    /// Whether `side` has it marked as of `tick`.
    pub fn marked(&self, side: usize, tick: u32) -> bool {
        self.by == side && tick < self.until
    }
}

/// The side of those in vehicle `vid`, if anyone living is in it.
fn crewed_by(world: &World, vid: u32) -> Option<usize> {
    let seats = world.entities.get::<Seats>(vid)?;
    seats.riders().filter(|&id| world.entities.alive(id)).find_map(|id| side_of(world.entities.get::<Player>(id)?.team))
}

/// Has every side look round once.
pub fn look(world: &mut World) {
    let foes: Vec<(u32, usize, [f32; 3])> = world
        .entities
        .ids::<With<Vehicle>>()
        .into_iter()
        .filter(|&vid| !world.entities.dead(vid))
        .filter_map(|vid| Some((vid, crewed_by(world, vid)?, world.physics.car_pose(vid)?.position)))
        .collect();
    // Whom the bots have found, by who found them.
    let found: Vec<(usize, u32)> = world
        .entities
        .all::<Bot>()
        .filter(|&(id, bot)| bot.sight.sees && world.entities.alive(id))
        .filter_map(|(id, bot)| {
            let seat = world.entities.get::<Player>(bot.sight.target?)?.seat.filter(|seat| !seat.remote)?;
            Some((side_of(world.entities.get::<Player>(id)?.team)?, seat.vehicle))
        })
        .collect();
    // Where the people of each side look from, and the vehicle they are in.
    let eyes: Vec<(u32, usize, [f32; 3], u32)> = world
        .entities
        .all::<Player>()
        .filter(|&(id, _)| human(world, id) && world.entities.alive(id) && !world.entities.has::<Ghost>(id))
        .filter_map(|(id, player)| {
            let side = side_of(player.team)?;
            let Some(seat) = player.seat.filter(|seat| !seat.remote) else { return Some((id, side, player.eye(), 0)) };
            let roof = vehicle_def(world.entities.get::<Vehicle>(seat.vehicle)?.kind).spec.half_extents[1] + OVER_THE_ROOF;
            Some((id, side, world.physics.car_pose(seat.vehicle)?.world_point([0.0, roof, 0.0]), seat.vehicle))
        })
        .collect();
    let until = world.tick + KEPT * TICK_RATE;
    for (vid, theirs, at) in foes {
        let by = 1 - theirs;
        let mut people = eyes.iter().filter(|&&(_, side, eye, own)| side == by && shared::vec3::distance(eye, at) < SEES && in_the_open(world, eye, own, vid, at)).map(|&(id, ..)| id);
        let by_a_bot = found.contains(&(by, vid));
        let person = if by_a_bot { None } else { people.next() };
        if !by_a_bot && person.is_none() {
            continue;
        }
        // Whoever found it has it to their credit for as long as it stays marked.
        let marked = world.entities.get::<Spotted>(vid).filter(|spotted| spotted.marked(by, world.tick)).map(|spotted| spotted.finder);
        let finder = marked.unwrap_or_else(|| person.filter(|_| people.next().is_none()));
        world.entities.insert(vid, Spotted { by, until, finder });
    }
}
