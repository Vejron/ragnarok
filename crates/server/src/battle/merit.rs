//! What a battle costs each side, and what those who make the other pay for it earn (GAME-MODES.md#ranks): the
//! soldiers killed and the vehicles destroyed by kind, whose doing each was, who helped, who took and held the
//! places, and the ranks they rise to by it.

use super::{Battle, Commander, Enlisted, Feat, Outcome, Spotted, fighters_in, side_of};
use crate::entities::{Health, With};
use crate::events::Treated;
use crate::game::{Bot, Damaged, Died, Game, Player, Vehicle, World};
use crate::mechanics::{Account, credit, human};
use shared::consts::{KIND_SOLDIER, TICK_RATE};
use shared::ranks::{HELD_MERIT, HELPED_SECONDS, HELPED_SHARE, LOSSES, OFFICERS, PERSON_MERIT, SPOTTED_MERIT, TAKEN_MERIT, WON_MERIT, loss_of, rank_of};
use shared::vehicles::vehicle_def;

/// What someone has done in the battle: a component on the player, there once they have done something.
#[derive(crate::entities::Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Merit {
    pub points: u16,
    /// How many of the enemy's they have killed or destroyed, by the rows of `LOSSES`.
    pub downed: [u16; LOSSES.len()],
    /// Health given back to others at the wheel of an ambulance that has not come to a point of merit yet.
    pub healed: u16,
}

/// So much health given back to others is worth a point of merit, and so is a limb put back.
const HEALTH_A_POINT: u16 = 100;

/// The merit of player `id`, nothing for one who has done nothing yet.
pub fn merit_of(world: &World, id: u32) -> Merit {
    world.entities.get::<Merit>(id).copied().unwrap_or_default()
}

/// What everyone has earned in a tick, and what for in the words they are told it in.
#[derive(Default)]
pub(super) struct Earnings(Vec<(u32, u16, String)>);

impl Earnings {
    fn add(&mut self, id: u32, merit: u16, what: String) {
        if merit > 0 {
            self.0.push((id, merit, what));
        }
    }

    /// Everyone gets what they have earned and is told so, and whoever has come to a higher rank by it is promoted.
    pub(super) fn pay(self, game: &mut Game) {
        // With the rank each had before.
        let mut ranked: Vec<(u32, usize)> = Vec::new();
        for (id, earned, what) in self.0 {
            let mut merit = merit_of(&game.world, id);
            if ranked.iter().all(|&(other, _)| other != id) {
                ranked.push((id, rank_of(merit.points)));
            }
            merit.points = merit.points.saturating_add(earned);
            game.world.entities.insert(id, merit);
            credit(&mut game.world, id, |stats| {
                stats.merit += u32::from(earned);
                stats.best_merit = stats.best_merit.max(u32::from(merit.points));
            });
            game.earned(id, earned, what);
        }
        for (id, before) in ranked {
            let rank = rank_of(merit_of(&game.world, id).points);
            if rank > before {
                game.promote(id, rank);
            }
        }
    }
}

/// Who of the other side has hurt a soldier or an army's vehicle lately, how much of its health each of them took, and when: a component on
/// whoever was hurt, for those who helped to have their share once someone else finishes it.
#[derive(crate::entities::Component, Clone, Debug, Default)]
struct Hurt(Vec<(u32, u16, u32)>);

/// One thing a side has lost.
struct Lost {
    victim: u32,
    side: usize,
    row: usize,
    worth: u16,
    /// Whoever did it, if someone of the other side.
    by: Option<u32>,
}

/// The side of soldier or army's vehicle `id`.
fn side_in(world: &World, id: u32) -> Option<usize> {
    let team = world.entities.get::<Player>(id).map(|player| player.team).or_else(|| world.entities.get::<Enlisted>(id).map(|enlisted| enlisted.0))?;
    side_of(team)
}

/// Notes who has hurt whom this tick. What a part of a vehicle takes is not taken off its health.
fn note_the_hurt(world: &mut World) {
    let now = world.tick;
    let hits: Vec<(u32, u32, u16)> = world
        .happened::<Damaged>()
        .filter_map(|hit| {
            let by = hit.attacker?;
            (side_in(world, by)? == 1 - side_in(world, hit.victim)?).then_some((hit.victim, by, if hit.part { 0 } else { u16::from(hit.lost) }))
        })
        .collect();
    for (victim, by, lost) in hits {
        let mut hurt = world.entities.get::<Hurt>(victim).cloned().unwrap_or_default();
        hurt.0.retain(|&(.., tick)| now.wrapping_sub(tick) < HELPED_SECONDS * TICK_RATE);
        // The rounds of a burst are one.
        match hurt.0.last_mut() {
            Some((last, sum, tick)) if *last == by && now.wrapping_sub(*tick) < TICK_RATE => *sum += lost,
            _ => hurt.0.push((by, lost, now)),
        }
        world.entities.insert(victim, hurt);
    }
}

/// Those who have a share in `victim`, whom `by` has finished.
fn helpers(world: &World, victim: u32, by: u32) -> Vec<u32> {
    let (Some(hurt), Some(health)) = (world.entities.get::<Hurt>(victim), world.entities.get::<Health>(victim)) else { return Vec::new() };
    let lately = || hurt.0.iter().filter(|&&(.., tick)| world.tick.wrapping_sub(tick) < HELPED_SECONDS * TICK_RATE);
    let mut who: Vec<u32> = lately().map(|&(who, ..)| who).filter(|&who| who != by && world.entities.has::<Player>(who)).collect();
    who.sort_unstable();
    who.dedup();
    who.retain(|&who| lately().filter(|&&(other, ..)| other == who).map(|&(_, lost, _)| f32::from(lost)).sum::<f32>() >= HELPED_SHARE * f32::from(health.max));
    who
}

/// Whoever of the enemy last hit aircraft `victim`, which has flown into the ground: with a wing shot off it is their doing all the same.
fn brought_down(world: &World, victim: u32) -> Option<u32> {
    let flies = world.entities.get::<Vehicle>(victim).is_some_and(|vehicle| vehicle_def(vehicle.kind).body.flies);
    let &(by, _, tick) = world.entities.get::<Hurt>(victim).filter(|_| flies)?.0.last()?;
    (world.tick.wrapping_sub(tick) < HELPED_SECONDS * TICK_RATE).then_some(by)
}

/// Counts what the tick has cost each side, and what those who did it and those who healed earn: the officers who have fallen in it, each with
/// their side and grade. Nothing counts once the battle is over.
pub(super) fn count(world: &mut World, battle: &mut Battle, earnings: &mut Earnings) -> Vec<(usize, usize)> {
    if battle.ended.is_some() {
        return Vec::new();
    }
    note_the_hurt(world);
    let enemy = |of: usize, by: Option<u32>| by.filter(|&by| side_in(world, by) == Some(1 - of));
    let soldiers = world.happened::<Died>().filter_map(|died| {
        let victim = died.victim;
        let (side, row) = (side_of(world.entities.get::<Player>(victim)?.team)?, loss_of(KIND_SOLDIER)?);
        // The crew of an ambulance are worth nothing, as it is itself.
        let medic = world.entities.get::<Bot>(victim).is_some_and(|bot| bot.medic);
        let grade = world.entities.get::<Commander>(victim).map(|commander| commander.0);
        let worth = if medic { 0 } else if human(world, victim) { PERSON_MERIT } else { grade.map_or(LOSSES[row].1, |grade| OFFICERS[grade].1) };
        Some(Lost { victim, side, row, worth, by: enemy(side, died.killer) })
    });
    let vehicles = world.happened::<Damaged>().filter(|hit| hit.killed).filter_map(|hit| {
        let victim = hit.victim;
        let side = side_of(world.entities.get::<Enlisted>(victim)?.0)?;
        let row = loss_of(world.entities.get::<Vehicle>(victim)?.kind)?;
        let by = if hit.attacker.is_some_and(|by| !hit.aboard.contains(&by)) { hit.attacker } else { brought_down(world, victim) };
        Some(Lost { victim, side, row, worth: LOSSES[row].1, by: enemy(side, by) })
    });
    let lost: Vec<Lost> = soldiers.chain(vehicles).collect();
    let treated: Vec<(u32, Treated)> = world.happened::<Treated>().filter_map(|&treated| Some((treated.by.filter(|&by| by != treated.victim)?, treated))).collect();
    // How many soldiers each has killed at once, and their worth.
    let mut kills: Vec<(u32, u16, u16)> = Vec::new();
    let mut fallen = Vec::new();
    for Lost { victim, side, row, worth, by } in lost {
        battle.lost[row][side] = battle.lost[row][side].saturating_add(1);
        let officer = world.entities.get::<Commander>(victim).map(|commander| commander.0);
        fallen.extend(officer.map(|grade| (side, grade)));
        let Some(by) = by else { continue };
        let mut merit = merit_of(world, by);
        merit.downed[row] = merit.downed[row].saturating_add(1);
        world.entities.insert(by, merit);
        let name = if let Some(grade) = officer {
            battle.kills[1 - side] += 1;
            earnings.add(by, worth, format!("{} killed", OFFICERS[grade].0));
            OFFICERS[grade].0
        } else if LOSSES[row].0 == KIND_SOLDIER {
            battle.kills[1 - side] += 1;
            match kills.iter_mut().find(|(who, ..)| *who == by) {
                Some((_, of, all)) => (*of, *all) = (*of + 1, *all + worth),
                None => kills.push((by, 1, worth)),
            }
            "soldier"
        } else {
            let name = vehicle_def(LOSSES[row].0).name;
            earnings.add(by, worth, format!("{name} destroyed"));
            let finder = world.entities.get::<Spotted>(victim).filter(|spotted| spotted.marked(1 - side, world.tick)).and_then(|spotted| spotted.finder);
            if let Some(finder) = finder.filter(|&finder| finder != by) {
                earnings.add(finder, SPOTTED_MERIT, format!("Spotted: {name}"));
            }
            name
        };
        for helper in helpers(world, victim, by) {
            earnings.add(helper, worth / 2, format!("Assist: {name}"));
            credit(world, helper, |stats| stats.assists += 1);
        }
        world.entities.remove::<Hurt>(victim);
    }
    for (by, of, worth) in kills {
        earnings.add(by, worth, if of == 1 { "Soldier killed".to_string() } else { format!("{of} soldiers killed") });
    }
    for (by, treated) in treated {
        let mut merit = merit_of(world, by);
        merit.healed += u16::from(treated.health);
        let earned = merit.healed / HEALTH_A_POINT + u16::from(treated.woken);
        merit.healed %= HEALTH_A_POINT;
        world.entities.insert(by, merit);
        earnings.add(by, earned, "Wounded healed".to_string());
    }
    fallen
}

/// What those of the side that has brought off each of `feats` earn who were there for it.
pub(super) fn reward(world: &mut World, battle: &Battle, feats: &[Feat], earnings: &mut Earnings) {
    for feat in feats {
        let Some(place) = battle.places().nth(feat.place) else { continue };
        let base = battle.bases.contains(place);
        let (merit, done) = if !feat.taken { (HELD_MERIT, "held") } else { (if base { WON_MERIT } else { TAKEN_MERIT }, "taken") };
        let there: Vec<u32> = fighters_in(world, place).filter(|&(_, side)| side == feat.side).map(|(id, _)| id).collect();
        for id in there {
            earnings.add(id, merit, format!("{} {done}", place.name));
            credit(world, id, |stats| stats.points_taken += u32::from(feat.taken));
        }
    }
}

/// The battle has ended like this: one more for everyone signed in who is there, and one more won for the winners.
pub(super) fn settle(world: &mut World, outcome: Outcome) {
    for id in world.entities.ids::<With<Account>>() {
        let Some(side) = side_in(world, id) else { continue };
        credit(world, id, |stats| {
            stats.battles += 1;
            stats.battles_won += u32::from(outcome == Outcome::Won(side));
        });
    }
}
