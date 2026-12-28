//! The wounded and the ambulance of a side (GAME-MODES.md#the-ambulance). It stands behind the platoons,
//! nearer them than the mortars. A soldier on foot who is badly hurt, with no enemy in sight, goes to it and comes back to the
//! fight when they are whole. Those who have lost a leg it fetches: it drives to them when there is no enemy near
//! them, stands by them until they are whole, and goes back. On a front, where most of the wounded lie at checkpoints far from any attack,
//! one of a side goes round those. What it does for whoever is beside it is `mechanics::aid`.

use super::*;
use crate::entities::Health;
use crate::mechanics::{Ghost, aid, limbs_lost, position_of};
use shared::protocol::{LIMB_ARMS, LIMB_LEGS};

/// Under this health a soldier is badly hurt; or with an arm gone.
const BADLY: u8 = 60;
/// How far off the ambulance may stand, metres, for one who walks, and for one who hops on one leg.
const WALKS: f32 = 250.0;
const HOPS: f32 = 40.0;
/// No more of a side than this are out of the fight for it at once.
const AT_ONCE: usize = 4;
/// They give it up after this long, seconds, and do not try again for that long.
const CARE: u32 = 100;
const AGAIN: u32 = 60;
/// How far from the ambulance they stand, metres.
const BESIDE_IT: f32 = 4.5;
/// It fetches whoever is this near it, metres, with no enemy's vehicle within `VEHICLES` of them and none on foot within
/// `SOLDIERS`. Once it is out it turns back only for one within `NEARER` of that.
const FETCHES: f32 = 300.0;
const VEHICLES: f32 = 120.0;
const SOLDIERS: f32 = 60.0;
const NEARER: f32 = 0.5;
/// It goes slowly from this near them, metres. Its way ends where they lie, and a driver has got to the end of one a
/// good 5 m before it.
const SLOWLY: f32 = 45.0;
/// It is by them within this, metres: near enough to treat them, with a little to spare.
const BY_THEM: f32 = aid::AID_REACH - 1.0;
/// It stands by them for this long at the most, seconds, and gives up when it is not there after `ON_ITS_WAY`; it leaves
/// whoever it gave up alone for `AGAIN`.
const STANDS_BY: u32 = 35;
const ON_ITS_WAY: u32 = 90;
/// On its rounds it leaves a checkpoint after this long there, seconds, whoever still lies about, so that the others have their turn.
const STAYS_AT: u32 = 240;

/// A wounded soldier an ambulance is out to fetch.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Fetch {
    pub whom: u32,
    /// Ticks it has been on its way, and has stood by them.
    going: u32,
    by_them: u32,
}

/// Whether soldier `id` has a leg gone.
fn legless(world: &World, id: u32) -> bool {
    limbs_lost(world, id) & LIMB_LEGS != 0
}

/// Whether there is no enemy of `side` near enough to `at` to make it a bad place to stop: within `VEHICLES` or `SOLDIERS`,
/// or that `share` of them.
fn quiet(world: &World, side: usize, at: [f32; 2], share: f32) -> bool {
    !world.entities.all::<Player>().any(|(id, player)| {
        if player.team != SIDES[1 - side] || !world.entities.alive(id) || world.entities.has::<Ghost>(id) || aid::protected(world, id, player) {
            return false;
        }
        let ridden = player.seat.filter(|seat| !seat.remote).and_then(|seat| world.entities.get::<Vehicle>(seat.vehicle));
        if ridden.is_some_and(|vehicle| vehicle_def(vehicle.kind).body.flies) {
            return false;
        }
        flat_of(world, id).is_some_and(|there| far(there, at) < share * if ridden.is_some() { VEHICLES } else { SOLDIERS })
    })
}

/// Where player `id` is on the map, in a vehicle or on foot.
fn flat_of(world: &World, id: u32) -> Option<[f32; 2]> {
    position_of(world, id).map(|at| [at[0], at[2]])
}

impl Director {
    /// Whether platoon `p` is an ambulance.
    pub(super) fn ambulance(&self, side: usize, p: usize) -> bool {
        self.platoons[side][p].units.first().is_some_and(|&u| self.units[side][u].kind == KIND_BV206)
    }

    /// Whom the ambulances of `side` are out to fetch.
    #[cfg(test)]
    pub fn fetching(&self, side: usize) -> Vec<u32> {
        self.units[side].iter().filter_map(|unit| unit.fetch.map(|fetch| fetch.whom)).collect()
    }

    /// How many of `side` are on their way to an ambulance or stand by it.
    #[cfg(test)]
    pub fn walking_wounded(&self, side: usize) -> usize {
        self.posts[side].iter().filter(|post| post.care.is_some()).count()
    }

    /// Where the ambulances of `side` of a front go. The first stands behind the attack that set out last. Another goes on its rounds, and so does
    /// the first while there is no attack: to the checkpoint of its own where the most lie who have lost a leg, once the enemy leaves that alone, and
    /// then to the next. Home, when there is none.
    pub(super) fn send_ambulances(&mut self, world: &World, battle: &Battle, side: usize) {
        let ambulances: Vec<(usize, Option<[f32; 2]>)> = (0..self.platoons[side].len()).filter(|&p| self.ambulance(side, p)).map(|p| (p, flat(world, self.units[side][self.platoons[side][p].units[0]].vid))).collect();
        let Some(desk) = self.front.as_mut().map(|front| &mut front.desks[side]) else { return };
        let ours = |&(id, player): &(u32, &Player)| player.team == SIDES[side] && player.seat.is_none() && world.entities.alive(id) && legless(world, id);
        let wounded: Vec<[f32; 2]> = world.entities.all::<Player>().filter(ours).filter_map(|(id, _)| flat_of(world, id)).collect();
        let lie = |n: usize| wounded.iter().filter(|&&at| battle.place(n).holds(at)).count();
        desk.rounds.resize(ambulances.len(), None);
        for (n, &(p, here)) in ambulances.iter().enumerate() {
            let attack = desk.attacks().filter(|_| n == 0);
            let calls = |at: usize| !battle.is_base(at) && battle.holder(at) == Some(side) && desk.attacked.iter().all(|&(attacked, _)| attacked != at) && lie(at) > 0;
            let others = |at: usize| desk.rounds.iter().enumerate().any(|(other, round)| other != n && round.is_some_and(|(there, _)| there == at));
            let was = desk.rounds[n].filter(|_| attack.is_none());
            let there = |at: usize| here.is_some_and(|here| far(here, battle.place(at).at) < FETCHES);
            let stays = was.filter(|&(at, since)| calls(at) && since < STAYS_AT * TICK_RATE).map(|(at, since)| (at, since + if there(at) { EVERY } else { 0 }));
            // Back to the one it has just left only when there is no other.
            let next = || (0..battle.points.len() + 2).filter(|&at| calls(at) && !others(at)).max_by_key(|&at| (was.is_none_or(|(last, _)| last != at), lie(at))).map(|at| (at, 0));
            let round = if attack.is_some() { None } else { stays.or_else(next) };
            desk.rounds[n] = round;
            self.platoons[side][p].orders = attack.or(round.map(|(at, _)| at)).map(|at| (battle.place(at).clone(), true));
        }
    }

    /// Half a second of ambulance `u`, which is out: whether it has the wounded to see to rather than a stand to go to. It
    /// stays where it stands while there is someone beside it to treat or on their way to it, and then goes to whoever
    /// is to be fetched, from its stand or on its way there.
    pub(super) fn fetch(&mut self, world: &mut World, side: usize, u: usize) -> bool {
        let vid = self.units[side][u].vid;
        self.units[side][u].gave_up = self.units[side][u].gave_up.and_then(|(whom, left)| Some((whom, left.checked_sub(EVERY)?)));
        let (Some(here), Some(driver)) = (flat(world, vid), self.driver(world, side, u)) else {
            // A person at the wheel goes where they like.
            self.units[side][u].fetch = None;
            return false;
        };
        if let Some(fetch) = self.units[side][u].fetch {
            return self.go_on(world, side, u, driver, here, fetch);
        }
        let stands = aid::stands(world, vid);
        let mut stays = stands && self.posts[side].iter().any(|post| post.care.is_some());
        // Everyone of the side on foot, and what ails them.
        let mut hurt: Vec<(u32, [f32; 2])> = Vec::new();
        for (id, player) in world.entities.all::<Player>() {
            if player.team != SIDES[side] || player.seat.is_some() || !world.entities.alive(id) || world.entities.has::<Ghost>(id) || !aid::ails(world, id) {
                continue;
            }
            stays |= stands && aid::off(world, vid, player.character.position).is_some_and(|off| off < aid::AID_REACH);
            hurt.push((id, [player.character.position[0], player.character.position[2]]));
        }
        // With an enemy this near it would only turn back.
        if !quiet(world, side, here, NEARER) {
            return false;
        }
        if stays {
            self.drill(world, side, u, Drill { halt: true, ..Drill::default() });
            return true;
        }
        let gave_up = self.units[side][u].gave_up.map(|(whom, _)| whom);
        let next = hurt
            .into_iter()
            .filter(|&(id, at)| Some(id) != gave_up && legless(world, id) && far(at, here) < FETCHES && quiet(world, side, at, 1.0))
            .min_by(|a, b| far(a.1, here).total_cmp(&far(b.1, here)));
        let Some((whom, at)) = next else { return false };
        tracing::debug!(side, whom, "ambulance goes to fetch someone");
        self.units[side][u].fetch = Some(Fetch { whom, going: 0, by_them: 0 });
        self.go_to(world, side, u, here, at);
        true
    }

    /// Half a second more of it.
    fn go_on(&mut self, world: &mut World, side: usize, u: usize, driver: u32, here: [f32; 2], mut fetch: Fetch) -> bool {
        let vid = self.units[side][u].vid;
        let lies = world.entities.get::<Player>(fetch.whom).filter(|player| player.seat.is_none() && world.entities.alive(fetch.whom)).map(|player| player.character.position);
        let whole = !aid::ails(world, fetch.whom);
        let by_them = lies.and_then(|at| aid::off(world, vid, at)).is_some_and(|off| off < BY_THEM);
        if by_them { fetch.by_them += EVERY } else { fetch.going += EVERY }
        let at = lies.map(|at| [at[0], at[2]]).filter(|&at| quiet(world, side, at, NEARER) && quiet(world, side, here, NEARER));
        let late = fetch.by_them > STANDS_BY * TICK_RATE || fetch.going > ON_ITS_WAY * TICK_RATE;
        let Some(at) = at.filter(|_| !whole && !late) else {
            tracing::debug!(side, whom = fetch.whom, whole, late, "ambulance goes back");
            let unit = &mut self.units[side][u];
            (unit.fetch, unit.gave_up) = (None, (!whole).then_some((fetch.whom, AGAIN * TICK_RATE)));
            // `support` sends whoever has just taken the wheel to the stand.
            unit.wheel = None;
            return false;
        };
        let unit = &mut self.units[side][u];
        unit.fetch = Some(fetch);
        let lost = unit.wheel != Some(driver) || (unit.still > 0 && unit.still.is_multiple_of(STUCK_FOR * TICK_RATE));
        if !by_them && lost {
            self.go_to(world, side, u, here, at);
        }
        self.drill(world, side, u, Drill { halt: by_them, behind: None, slow: far(here, at) < SLOWLY });
        true
    }

    /// Sends ambulance `u`, which is at `here`, to `at`.
    fn go_to(&mut self, world: &mut World, side: usize, u: usize, here: [f32; 2], at: [f32; 2]) {
        let mut budget = platoon::LOOKED_AT;
        let way = match platoon::across(world, self.units[side][u].kind, stands_on(world, self.units[side][u].vid).unwrap_or(on_ground(world, here)), on_ground(world, at), &mut budget) {
            Some(way) => way,
            None => self.way_to(world, side, u, at, &mut budget),
        };
        self.units[side][u].wheel = self.driver(world, side, u);
        self.drive(world, side, u, way);
    }

    /// Whether soldier `id` of post `n`, on foot at `position`, is on their way to the ambulance or waits for it, rather than under
    /// orders. Crews go back to their vehicles, and drone operators stay at their stand.
    pub(super) fn seen_to(&mut self, world: &mut World, side: usize, n: usize, id: u32, position: [f32; 3]) -> bool {
        let post = &mut self.posts[side][n];
        post.cared = post.cared.saturating_sub(EVERY);
        if post.medic {
            return false;
        }
        let waits = self.units[side].iter().any(|unit| unit.fetch.is_some_and(|fetch| fetch.whom == id));
        let sees = {
            let Some(mut bot) = world.entities.get_mut::<Bot>(id) else { return false };
            bot.waits = waits;
            bot.sight.sees
        };
        if waits {
            // Whoever is fetched has their orders again afterwards.
            (post.sent, post.care) = (None, None);
            return true;
        }
        let here = [position[0], position[2]];
        let ambulance = self.nearest_ambulance(world, side, position);
        let post = &mut self.posts[side][n];
        if let Some(spent) = post.care {
            let whole = !aid::ails(world, id);
            if whole || spent > CARE * TICK_RATE || ambulance.is_none_or(|(_, off)| off > WALKS) {
                tracing::debug!(side, id, whole, "a soldier is back from the ambulance");
                (post.care, post.sent, post.cared) = (None, None, if whole { 0 } else { AGAIN * TICK_RATE });
                return false;
            }
            post.care = Some(spent + EVERY);
            return true;
        }
        let lost = limbs_lost(world, id);
        let badly = lost & (LIMB_ARMS | LIMB_LEGS) != 0 || world.entities.get::<Health>(id).is_some_and(|health| health.hp < BADLY);
        if post.unit.is_some_and(|(unit, index)| !self.units[side][unit].takes_along(index)) || post.cared > 0 || sees || !badly {
            return false;
        }
        let reach = if lost & LIMB_LEGS != 0 { HOPS } else { WALKS };
        let Some((vid, _)) = ambulance.filter(|&(_, off)| off < reach) else { return false };
        if self.posts[side].iter().filter(|post| post.care.is_some()).count() >= AT_ONCE {
            return false;
        }
        let Some(spot) = beside(world, vid, n) else { return false };
        tracing::debug!(side, id, "a soldier goes to the ambulance");
        // By the soldiers' own way when it is near, and by road when it is not.
        let way = if far(here, spot) < WALKS / 2.0 { vec![spot] } else { self.route(world, position, spot, LEG_ON_FOOT) };
        send(world, id, way);
        if let Some(mut bot) = world.entities.get_mut::<Bot>(id) {
            bot.crew = None;
        }
        let post = &mut self.posts[side][n];
        (post.care, post.sent) = (Some(0), None);
        true
    }

    /// The nearest of `side`'s ambulances that stands and is not out to fetch anyone, and how far off it is, metres.
    fn nearest_ambulance(&self, world: &World, side: usize, at: [f32; 3]) -> Option<(u32, f32)> {
        let standing = self.units[side].iter().filter(|unit| unit.kind == KIND_BV206 && unit.fetch.is_none() && aid::stands(world, unit.vid));
        standing.filter_map(|unit| Some((unit.vid, aid::off(world, unit.vid, at)?))).min_by(|a, b| a.1.total_cmp(&b.1))
    }
}

/// How long it stands still on its way before it is sent again, seconds.
const STUCK_FOR: u32 = 4;

/// Open ground beside ambulance `vid`, on one side of either of its cars or the other, the first tried going by `n`.
fn beside(world: &World, vid: u32, n: usize) -> Option<[f32; 2]> {
    let front = world.physics.car_pose(vid)?;
    let cars = [front, front.rear().unwrap_or(front)];
    (n..n + 4).map(|k| cars[k / 2 % 2].world_point([if k.is_multiple_of(2) { BESIDE_IT } else { -BESIDE_IT }, 0.0, 0.0])).map(|at| [at[0], at[2]]).find(|&spot| spawn_usable(world, spot.map(to_cm)))
}
