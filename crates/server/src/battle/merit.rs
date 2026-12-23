//! What a battle costs each side, and what those who make the other pay for it earn (GAME-MODES.md#ranks): the
//! soldiers killed and the vehicles destroyed by kind, whose doing each was, and the ranks they rise to by it.

use super::{Battle, Enlisted, side_of};
use crate::game::{Damaged, Died, Game, Player, Vehicle, World};
use crate::mechanics::human;
use shared::consts::KIND_SOLDIER;
use shared::ranks::{LOSSES, PERSON_MERIT, loss_of, rank_of};

/// What someone has done in the battle: a component on the player, there once they have done something.
#[derive(crate::entities::Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Merit {
    pub points: u16,
    /// How many of the enemy's they have killed or destroyed, by the rows of `LOSSES`.
    pub downed: [u16; LOSSES.len()],
}

/// The merit of player `id`, nothing for one who has done nothing yet.
pub fn merit_of(world: &World, id: u32) -> Merit {
    world.entities.get::<Merit>(id).copied().unwrap_or_default()
}

/// One thing a side has lost.
struct Lost {
    side: usize,
    row: usize,
    worth: u16,
    /// Whoever did it, if someone of the other side.
    by: Option<u32>,
}

/// Counts what the tick has cost each side, credits those who did it and promotes them. Nothing counts once the battle is over.
pub(super) fn count(game: &mut Game, battle: &mut Battle) {
    if battle.ended.is_some() {
        return;
    }
    let world = &game.world;
    let side = |id: u32| world.entities.get::<Player>(id).and_then(|player| side_of(player.team));
    let enemy = |of: usize, by: Option<u32>| by.filter(|&by| side(by) == Some(1 - of));
    let soldiers = world.happened::<Died>().filter_map(|died| {
        let (side, row) = (side(died.victim)?, loss_of(KIND_SOLDIER)?);
        let worth = if human(world, died.victim) { PERSON_MERIT } else { LOSSES[row].1 };
        Some(Lost { side, row, worth, by: enemy(side, died.killer) })
    });
    let vehicles = world.happened::<Damaged>().filter(|hit| hit.killed).filter_map(|hit| {
        let side = side_of(world.entities.get::<Enlisted>(hit.victim)?.0)?;
        let row = loss_of(world.entities.get::<Vehicle>(hit.victim)?.kind)?;
        Some(Lost { side, row, worth: LOSSES[row].1, by: enemy(side, hit.attacker).filter(|by| !hit.aboard.contains(by)) })
    });
    let lost: Vec<Lost> = soldiers.chain(vehicles).collect();
    // Whoever has done something this tick, with the rank they had before it.
    let mut ranked: Vec<(u32, usize)> = Vec::new();
    for Lost { side, row, worth, by } in lost {
        battle.lost[row][side] = battle.lost[row][side].saturating_add(1);
        let Some(by) = by else { continue };
        if LOSSES[row].0 == KIND_SOLDIER {
            battle.kills[1 - side] += 1;
        }
        let mut merit = merit_of(&game.world, by);
        if ranked.iter().all(|&(id, _)| id != by) {
            ranked.push((by, rank_of(merit.points)));
        }
        merit.points = merit.points.saturating_add(worth);
        merit.downed[row] = merit.downed[row].saturating_add(1);
        game.world.entities.insert(by, merit);
    }
    for (id, before) in ranked {
        let rank = rank_of(merit_of(&game.world, id).points);
        if rank > before {
            game.promote(id, rank);
        }
    }
}
