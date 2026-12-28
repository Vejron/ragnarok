//! The squads of a side on foot (GAME-MODES.md#how-the-armies-fight): the troops of a carrier, those a helicopter brings, and those who walk
//! from the base, in fours. The men of one stand together in a line across the way the enemy comes. Troops go in behind their
//! carrier and stay there, and a squad that has none, or has lost it, has a place of its own in the circle. How the two halves of one
//! cover each other is `bots`.

use super::*;
use crate::game::Squad;

/// How far apart the men of a squad stand, metres, and how much room one needs to the next where there is less.
const MEN_APART: f32 = 5.0;
const ELBOW_ROOM: f32 = 2.5;
/// How far behind its carrier the middle of a squad is, metres.
const BEHIND_IT: f32 = 8.0;
/// The squads with places of their own stand so many abreast, this far apart, and in rows this far apart, metres. The first row is this far out
/// from the middle of the place, as a share of its radius, and none stands further out than that.
const ABREAST: usize = 5;
const SQUADS_APART: f32 = 14.0;
const ROWS_APART: f32 = 11.0;
const FIRST_ROW: f32 = 0.35;
const FURTHEST_OUT: f32 = 0.85;
/// Within this of their carrier the men go the way it drives, metres, and else their own.
const BY_IT: f32 = 45.0;
/// On the way one who is this much nearer the place than another of the squad within so far of them walks until that one has caught up, metres.
const AHEAD_BY: f32 = 7.0;
const IN_TOUCH: f32 = 60.0;

/// Which squad of its side a man is in, and which man of it he is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Member {
    pub squad: usize,
    pub man: usize,
}

/// Where a squad is to be, and the way it looks there, one metre long.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Stand {
    pub at: [f32; 2],
    pub look: [f32; 2],
}

impl Stand {
    /// The point `ahead` metres before it and `aside` to its right.
    fn off(&self, ahead: f32, aside: f32) -> [f32; 2] {
        let [x, z] = self.look;
        [self.at[0] + x * ahead - z * aside, self.at[1] + z * ahead + x * aside]
    }
}

/// Puts those of `posts` who fight on foot into squads. Those who walk come first, then those who are flown in: they have no carrier, and get the
/// places in the middle. The walkers of a garrison are a squad of their own, and those who have a place of their own to be at are in none.
pub(super) fn muster(posts: &mut [Post], units: &[Unit]) {
    let mut walkers = 0;
    let mut keys = Vec::with_capacity(posts.len());
    for post in posts.iter() {
        keys.push(match post.unit {
            _ if post.operator || !post.beat.is_empty() => None,
            None if post.garrison.is_some() => post.garrison.map(|garrison| (0, garrison)),
            None => {
                walkers += 1;
                Some((0, (walkers - 1) / FOOT_SQUAD))
            }
            Some((unit, index)) if units[unit].takes_along(index) => Some((if units[unit].hovers() { 1 } else { 2 }, unit)),
            _ => None,
        });
    }
    let mut squads: Vec<(usize, usize)> = keys.iter().flatten().copied().collect();
    squads.sort_unstable();
    squads.dedup();
    let mut men = vec![0; squads.len()];
    for (post, key) in posts.iter_mut().zip(keys) {
        post.member = key.and_then(|key| squads.binary_search(&key).ok()).map(|squad| {
            men[squad] += 1;
            Member { squad, man: men[squad] - 1 }
        });
    }
}

/// The open ground nearest `wanted` that is clear of `taken`.
fn open_near(world: &World, wanted: [f32; 2], taken: &[[f32; 2]]) -> Option<[f32; 2]> {
    let round = (1..=4).flat_map(|ring| (0..8).map(move |k| (ring as f32 * ELBOW_ROOM, k as f32 * std::f32::consts::FRAC_PI_4)));
    std::iter::once(wanted)
        .chain(round.map(|(out, turn)| [wanted[0] + out * turn.cos(), wanted[1] + out * turn.sin()]))
        .find(|&spot| taken.iter().all(|&at| far(at, spot) > ELBOW_ROOM * 0.9) && spawn_usable(world, spot.map(to_cm)))
}

impl Director {
    /// Where the squad `member` is in is to be for the place `goal`: behind its carrier `unit` while that is in the fight with its platoon, and else in
    /// the circle. None while its carrier has no place yet.
    pub(super) fn squad_stand(&self, world: &World, battle: &Battle, side: usize, member: Member, unit: Option<usize>, goal: &Place) -> Option<Stand> {
        if let Some((spot, look)) = unit.and_then(|u| self.covers(world, battle, side, u)) {
            let spot = Stand { at: spot?, look };
            return Some(Stand { at: spot.off(-BEHIND_IT, 0.0), look });
        }
        let takes = battle.places().position(|place| place.at == goal.at).is_some_and(|n| battle.can_take(side, n));
        let look = platoon::out_from(battle, side, goal, !takes).map(|v| if takes { -v } else { v });
        // From the middle out, one to the right and one to the left. On a front few squads ever come to one place.
        let (row, n) = (if battle.is_front() { 0 } else { member.squad / ABREAST }, member.squad % ABREAST);
        let aside = n.div_ceil(2) as f32 * SQUADS_APART * if n % 2 == 1 { 1.0 } else { -1.0 };
        let ahead = goal.radius * if takes { -FIRST_ROW } else { FIRST_ROW } - row as f32 * ROWS_APART;
        let most = goal.radius * FURTHEST_OUT / ahead.hypot(aside).max(goal.radius * FURTHEST_OUT);
        Some(Stand { at: Stand { at: goal.at, look }.off(ahead * most, aside * most), look })
    }

    /// Whether carrier `u` is in the fight with its platoon, for its troops to keep behind: its place there, if it has one yet, and the way
    /// it looks from there. One that nobody drives, or that goes nowhere any more, covers nobody.
    fn covers(&self, world: &World, battle: &Battle, side: usize, u: usize) -> Option<(Option<[f32; 2]>, [f32; 2])> {
        let platoon = &self.platoons[side][self.platoon_of(side, u)?];
        let (unit, (place, holds)) = (&self.units[side][u], platoon.place.as_ref()?);
        let fights = platoon.state == platoon::State::Fighting && unit.out && !unit.left;
        (fights && self.driver(world, side, u).is_some() && !disabled(world, unit.vid)).then(|| {
            let out = platoon.faces(battle, side, place, *holds);
            (unit.spot, if *holds { out } else { out.map(|v| -v) })
        })
    }

    /// Where each man of a squad of `men` stands at `stand`, up to number `man`: in a line, on open ground.
    fn in_line(world: &World, stand: &Stand, man: usize, men: usize) -> Option<[f32; 2]> {
        let mut taken = Vec::with_capacity(man + 1);
        for n in 0..=man {
            let wanted = stand.off(0.0, (n as f32 - (men as f32 - 1.0) / 2.0) * MEN_APART);
            taken.push(open_near(world, wanted, &taken)?);
        }
        taken.pop()
    }

    /// Sends the man in post `n`, on foot at `position`, to his place in his squad's `stand` for `goal`.
    pub(super) fn send_man(&self, world: &mut World, side: usize, n: usize, position: [f32; 3], stand: &Stand, goal: &Place) {
        let post = &self.posts[side][n];
        let (Some(member), Some(id)) = (post.member, post.bot) else { return };
        let men = self.posts[side].iter().filter(|post| post.member.is_some_and(|other| other.squad == member.squad)).count();
        let spot = Self::in_line(world, stand, member.man, men).unwrap_or_else(|| super::stand(world, goal, n));
        let route = self.with_carrier(world, side, post.unit.map(|(unit, _)| unit), position, spot).unwrap_or_else(|| self.route(world, position, spot, LEG_ON_FOOT));
        send(world, id, route);
        if let Some(mut bot) = world.entities.get_mut::<Bot>(id) {
            bot.crew = None;
            bot.squad = Some(Squad { id: (2 * member.squad + side) as u32, half: (member.man % 2) as u32, facing: (-stand.look[0]).atan2(-stand.look[1]), eases: false });
        }
    }

    /// Has the man in post `n`, bot `id` at `here` on his way to `stand`, wait for those of his squad who are behind him on it.
    pub(super) fn keep_together(&self, world: &mut World, side: usize, n: usize, id: u32, here: [f32; 2], stand: &Stand) {
        let post = &self.posts[side][n];
        let mates = self.posts[side].iter().filter(|other| other.bot != post.bot && other.sent == post.sent && other.member.zip(post.member).is_some_and(|(other, own)| other.squad == own.squad));
        let behind = |at: [f32; 2]| far(at, here) < IN_TOUCH && far(at, stand.at) > far(here, stand.at) + AHEAD_BY;
        let eases = mates.filter_map(|mate| mate.bot).filter(|&mate| world.entities.alive(mate)).filter_map(|mate| flat(world, mate)).any(behind);
        if let Some(squad) = world.entities.get_mut::<Bot>(id).as_mut().and_then(|bot| bot.squad.as_mut()) {
            squad.eases = eases;
        }
    }

    /// The way carrier `unit` drives, for one of its troops beside it who goes from `position` to `spot`.
    fn with_carrier(&self, world: &World, side: usize, unit: Option<usize>, position: [f32; 3], spot: [f32; 2]) -> Option<Vec<[f32; 2]>> {
        // The way a helicopter came by is none for those it has set down.
        let unit = unit.filter(|&unit| !self.units[side][unit].flies())?;
        let here = [position[0], position[2]];
        flat(world, self.units[side][unit].vid).filter(|&at| far(at, here) < BY_IT)?;
        let driver = world.entities.get::<Bot>(self.driver(world, side, unit)?)?;
        let ahead = driver.route.iter().skip(driver.next).copied().filter(|&at| far(at, spot) > BEHIND_IT * 1.5);
        let mut way = Vec::new();
        let mut last = here;
        for next in ahead.chain([spot]) {
            // In legs short enough to look for a way round things on.
            let legs = (far(last, next) / LEG_ON_FOOT).ceil().max(1.0);
            way.extend((1..=legs as usize).map(|n| std::array::from_fn(|i| last[i] + (next[i] - last[i]) * n as f32 / legs)));
            last = next;
        }
        Some(way)
    }
}
