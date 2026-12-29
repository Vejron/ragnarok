//! Those who man the checkpoints of a front (GAME-MODES.md#the-front): a troop carrier, an armoured car, now and then a lone tank, and four
//! to six soldiers on foot. They stand there from the start. Whoever falls comes back at the airfield and has the whole
//! way out again, so a checkpoint that has been raided stays weak for some minutes. A garrison whose
//! checkpoint is lost mans one that its side has taken from the enemy, if there is one.

use super::*;
use platoon::{State, in_line, out_from};
use shared::airfield::STANDS;
use shared::consts::{KIND_CARGO_PLANE, KIND_PE2};

/// The vehicles of every garrison.
const VEHICLES: [u8; 2] = [KIND_PBV, KIND_RG32];
/// How many of a side's checkpoints have a tank besides, at least and at most.
const TANKS: [usize; 2] = [1, 2];
/// How many soldiers a garrison has besides those who ride, at least and at most: they walk there.
const WALKERS: [usize; 2] = [0, 2];
/// What its soldiers carry, one after the other.
const KITS: [Kit; 6] = [Kit::AntiTank, Kit::Marksman, Kit::Rifle, Kit::Shotgun, Kit::K98, Kit::Marksman];
/// The officers of a side and the guards of its headquarters.
const HEADQUARTERS: usize = 6;
/// How long a vehicle waits for its troops and its gunner before it drives out without them, seconds.
const WAITS: u32 = 14;
/// A vehicle is at its place within this, metres; and one that stands still further from it than that is told the way again
/// after so long, seconds.
const AT_ITS_PLACE: f32 = 12.0;
const TOLD_AGAIN: u32 = 10;

/// The garrison of a checkpoint.
pub(super) struct Garrison {
    /// The platoon its vehicles are.
    platoon: usize,
    /// Its own checkpoint, and the one it mans now, by their numbers in [`Battle::places`]. None while its own is lost and there is no other.
    home: usize,
    pub place: Option<usize>,
}

/// How many soldiers a side of a front with `army` and so many `checkpoints` has at most.
pub fn garrisoned(army: &Army, checkpoints: usize) -> usize {
    let riders: usize = VEHICLES.iter().map(|&kind| vehicle_def(kind).seats).sum();
    let pilots: usize = STANDS.iter().map(|stand| match stand.kind {
        KIND_PLANE => 1,
        KIND_PE2 => 2,
        // Its pilot, and the squad it drops.
        KIND_CARGO_PLANE => 1 + airdrop::SQUAD,
        _ => 0,
    }).sum();
    army.soldiers() + checkpoints * (riders + WALKERS[1]) + 2 * TANKS[1] + pilots + HEADQUARTERS
}

/// A whole number from `least` to `most`.
fn draw(world: &mut World, [least, most]: [usize; 2]) -> usize {
    (least + (world.rng.next_f64() * (most - least + 1) as f64) as usize).min(most)
}

/// Lets bot `id`, who is where they are to be, rest there while nothing goes on (`bots::rest`).
pub(super) fn at_rest(world: &mut World, id: u32) {
    if let Some(mut bot) = world.entities.get_mut::<Bot>(id)
        && bot.rest == Rest::Never
        && bot.next >= bot.route.len().saturating_sub(1)
    {
        bot.rest = Rest::Awake(0);
    }
}

/// The same for all in vehicle `vid`.
pub(super) fn all_at_rest(world: &mut World, vid: u32) {
    let riders: Vec<u32> = world.entities.get::<Seats>(vid).map(|seats| seats.riders().collect()).unwrap_or_default();
    for id in riders {
        at_rest(world, id);
    }
}

impl Director {
    /// Puts a garrison at each of `side`'s checkpoints: the crews and the soldiers of all of them.
    pub(super) fn man_checkpoints(&mut self, game: &mut Game, battle: &Battle, side: usize, numbers: &mut std::collections::HashMap<u8, usize>) -> (Vec<Post>, Vec<Post>) {
        let own: Vec<usize> = (0..battle.points.len() + 2).filter(|&n| !battle.is_base(n) && battle.holder(n) == Some(side)).collect();
        let mut without: Vec<usize> = own.clone();
        let mut with_tank = Vec::new();
        for _ in 0..draw(&mut game.world, TANKS).min(own.len()) {
            let n = draw(&mut game.world, [0, without.len() - 1]);
            with_tank.push(without.swap_remove(n));
        }
        let (mut crews, mut soldiers) = (Vec::new(), Vec::new());
        for (g, &n) in own.iter().enumerate() {
            let place = battle.place(n);
            let out = out_from(battle, side, place, true);
            let yaw = (-out[0]).atan2(-out[1]);
            let kinds: Vec<u8> = VEHICLES.into_iter().chain(with_tank.contains(&n).then_some(KIND_TANK)).collect();
            let mut ground = self.parking(place).to_vec();
            let mut units = Vec::new();
            let mut men = 0;
            let mut kit = || {
                men += 1;
                KITS[(men - 1) % KITS.len()]
            };
            for (k, &kind) in kinds.iter().enumerate() {
                let wanted = in_line(place, out, place.radius * 0.55, place.radius * 0.6, k, kinds.len());
                ground.sort_by(|&a, &b| far(a, wanted).total_cmp(&far(b, wanted)));
                let Some((vid, spot)) = ground.iter().find_map(|&spot| Some((park(&mut game.world, kind, spot, yaw)?, spot))) else {
                    tracing::warn!(side, checkpoint = place.name, name = vehicle_def(kind).name, "no room at the checkpoint");
                    continue;
                };
                ground.retain(|&other| far(other, spot) > CLEAR_OF_VEHICLES);
                let number = numbers.entry(kind).or_insert(0);
                *number += 1;
                let unit = Unit { troops: kind != KIND_TANK, out: true, spot: Some(spot), ..Unit::new(vid, kind) };
                let (crew, riders) = crewed(&unit, self.units[side].len(), *number, spot, yaw);
                crews.extend(crew);
                // They have been there a while, and stand about.
                soldiers.extend(riders.into_iter().map(|post| Post { kit: kit(), rides: false, ..post }));
                units.push(self.add_unit(&mut game.world, side, vid, unit));
            }
            for m in 0..draw(&mut game.world, WALKERS) {
                soldiers.push(Post { kit: kit(), garrison: Some(g), ..Post::new(format!("{} {}", place.name, m + 1), stand(&game.world, place, 5 + 3 * m), None) });
            }
            let task = Some((place.clone(), true));
            let platoon = Platoon { state: State::Fighting, inside: true, place: task.clone(), orders: task, garrison: true, ..Platoon::new(units) };
            self.platoons[side].push(platoon);
            let platoon = self.platoons[side].len() - 1;
            if let Some(front) = &mut self.front {
                front.garrisons[side].push(Garrison { platoon, home: n, place: Some(n) });
            }
        }
        (crews, soldiers)
    }

    /// Says which checkpoint each garrison of `side` mans: its own while its side has that, and else the nearest taken from the enemy that nobody
    /// mans yet.
    pub(super) fn assign(&mut self, battle: &Battle, side: usize) {
        let Some(front) = &mut self.front else { return };
        let garrisons = &mut front.garrisons[side];
        let has = |n: usize| battle.holder(n) == Some(side);
        for garrison in garrisons.iter_mut() {
            garrison.place = if has(garrison.home) { Some(garrison.home) } else { garrison.place.filter(|&n| n != garrison.home && has(n)) };
        }
        for g in 0..garrisons.len() {
            // One whose own checkpoint is back has left the one it manned for another.
            if garrisons[g].place.is_some() && garrisons[g].place == Some(garrisons[g].home) {
                continue;
            }
            let own = battle.place(garrisons[g].home).at;
            let manned = |n: usize| garrisons.iter().enumerate().any(|(other, garrison)| other != g && garrison.place == Some(n));
            if garrisons[g].place.is_none_or(manned) {
                let free = (0..battle.points.len() + 2).filter(|&n| !battle.is_base(n) && has(n) && !manned(n));
                garrisons[g].place = free.min_by(|&a, &b| far(battle.place(a).at, own).total_cmp(&far(battle.place(b).at, own)));
            }
        }
        for garrison in garrisons {
            self.platoons[side][garrison.platoon].orders = garrison.place.map(|n| (battle.place(n).clone(), true));
        }
    }

    /// The checkpoint garrison `g` of `side` mans.
    pub(super) fn manned_by<'a>(&self, battle: &'a Battle, side: usize, g: usize) -> Option<&'a Place> {
        self.front.as_ref()?.garrisons[side].get(g)?.place.map(|n| battle.place(n))
    }

    /// Whether anyone of the garrison that mans place `n` for `side` is there with a vehicle.
    pub(super) fn relieved(&self, world: &World, battle: &Battle, side: usize, n: usize) -> bool {
        let Some(garrison) = self.front.as_ref().and_then(|front| front.garrisons[side].iter().find(|garrison| garrison.place == Some(n))) else { return false };
        self.platoons[side][garrison.platoon].units.iter().any(|&u| self.driver(world, side, u).is_some() && flat(world, self.units[side][u].vid).is_some_and(|at| battle.place(n).holds(at)))
    }

    /// Half a second of the vehicles of garrison `p`, which has a checkpoint to man: each drives out there once it is crewed, without waiting for the
    /// others, and stands guard.
    pub(super) fn man(&mut self, world: &mut World, battle: &Battle, side: usize, p: usize, task: (Place, bool)) {
        for u in self.platoons[side][p].units.clone() {
            if self.units[side][u].out || self.units[side][u].held > 0 || self.driver(world, side, u).is_none() {
                continue;
            }
            let gunner = gunner_seat(self.units[side][u].kind).is_none_or(|index| world.entities.get::<Seats>(self.units[side][u].vid).is_some_and(|seats| seats.rider(index).is_some()));
            let all = gunner && !self.troops_out(world, side, u);
            let unit = &mut self.units[side][u];
            unit.waited += EVERY;
            if all || unit.waited > WAITS * TICK_RATE {
                (unit.out, unit.spot, unit.still, unit.wheel, unit.waited) = (true, None, 0, None, 0);
            }
        }
        let out: Vec<usize> = self.platoons[side][p].units.iter().copied().filter(|&u| self.units[side][u].out && !world.entities.dead(self.units[side][u].vid)).collect();
        let platoon = &mut self.platoons[side][p];
        if out.is_empty() {
            platoon.place = None;
            platoon.begin(State::Forming);
            return;
        }
        if platoon.place.as_ref() != Some(&task) || platoon.state != State::Fighting {
            platoon.begin(State::Fighting);
            platoon.place = Some(task.clone());
            for &u in &out {
                self.units[side][u].spot = None;
            }
        }
        self.platoons[side][p].inside = true;
        for &u in &out {
            let driver = self.driver(world, side, u);
            let off = self.units[side][u].spot.zip(flat(world, self.units[side][u].vid)).map_or(f32::MAX, |(spot, at)| far(spot, at));
            let troops_in = self.troops_in(world, side, u);
            let unit = &mut self.units[side][u];
            let told_again = off > AT_ITS_PLACE && unit.still > 0 && unit.still.is_multiple_of(TOLD_AGAIN * TICK_RATE);
            if driver.is_some() && (driver != unit.wheel || told_again) {
                // One who stands guard already need not be moved by a new man at the wheel.
                (unit.wheel, unit.spot) = (driver, unit.spot.filter(|_| off <= AT_ITS_PLACE));
            }
            if off <= AT_ITS_PLACE {
                if troops_in {
                    unit.unloads = platoon::UNLOADING * TICK_RATE;
                }
                let vid = unit.vid;
                all_at_rest(world, vid);
            }
        }
        self.fight(world, battle, side, p, &out, false);
    }
}
