//! Whom there is to see. Every bot looks for an enemy a few times a second, and most of a front is too far off, dead or of its own
//! side, so who they are and where is found out once a tick for all of them.

use super::distance_2d;
use crate::game::{Player, TEAM_NONE, World};
use crate::mechanics::{is_noncombatant, position_of};

/// How far somebody may get while the bots think, metres: out of their vehicle, at the most.
const STEPS_OUT: f32 = 20.0;

struct Person {
    id: u32,
    team: u8,
    at: [f32; 3],
}

/// Everyone alive as the tick begins who may be somebody's enemy, in id order.
#[derive(Default)]
pub(super) struct People(Vec<Person>);

impl People {
    pub fn of(world: &World) -> Self {
        let people = world.entities.all::<Player>().filter(|&(id, _)| world.entities.alive(id) && !is_noncombatant(world, id));
        Self(people.map(|(id, player)| Person { id, team: player.team, at: position_of(world, id).unwrap_or(player.character.position) }).collect())
    }

    /// Those not on player `id`'s side who may be within `sight` metres of `eye`, in id order. Some of them may be a little further off,
    /// and some may be ones bots leave alone.
    pub fn about<'a>(&'a self, world: &'a World, id: u32, eye: [f32; 3], sight: f32) -> impl Iterator<Item = (u32, &'a Player)> {
        let own = world.entities.get::<Player>(id).map_or(TEAM_NONE, |player| player.team);
        let foes = self.0.iter().filter(move |other| other.id != id && (own == TEAM_NONE || other.team != own));
        foes.filter(move |other| distance_2d(eye, other.at) <= sight + STEPS_OUT).filter_map(|other| Some((other.id, world.entities.get::<Player>(other.id)?)))
    }
}
