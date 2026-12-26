//! The helicopter of a side (GAME-MODES.md#the-huey). It takes a few riflemen from the base to the next place their side can
//! take, sets them down on its own side of it and then circles over the fight with its door gun until it is
//! lost; the next one brings a squad again. How its pilot flies is `bots::rotor`.

use super::*;
use crate::mechanics::{Course, glide, skids_over};

/// How much room it needs round its middle to land and to stand, metres: its tail reaches nearly 10 m behind it.
pub(super) const ROOM: f32 = 11.0;
/// How far off the ground its skids may stand on, metres, are from level, and how far the ground its tail swings over may rise.
const LEVEL: f32 = 0.5;
const RISES: f32 = 0.9;
/// How many ways round it looks for walls and trunks, at these heights over the ground, metres, and how far up for anything overhead.
const WAYS: usize = 12;
const HEIGHTS: [f32; 2] = [1.2, 3.3];
const OVERHEAD: f32 = 40.0;
/// How far from a spot it looks for trees it would come in over, metres, and how far it keeps over them and to the side.
const COMES_IN_OVER: f32 = 70.0;
const OVER_TREES: f32 = 3.0;
const PAST_TREES: f32 = 9.0;
/// How far apart the spots tried are, metres, and those further and further back from the place, each time in a circle this wide.
const APART: f32 = 5.0;
const BACK: f32 = 30.0;
const ROUND: f32 = 30.0;
/// How far to the sides of the straight way back it tries as well, metres, each time nearest to that way first.
const ASIDE: [f32; 5] = [0.0, 50.0, -50.0, 100.0, -100.0];
/// It lands inside the circle of a quiet place, this share of the way out. Everywhere it keeps this far from the enemy's vehicles and
/// from their soldiers on foot, metres, and on its way it looks for another spot when one of them has come this much nearer than that.
const INSIDE: f32 = 0.6;
const OFF_VEHICLES: f32 = 200.0;
const OFF_SOLDIERS: f32 = 90.0;
const TOO_NEAR: f32 = 0.7;
/// Further off than this from where it is to land it may still be sent elsewhere, metres.
const COMMITTED: f32 = 90.0;
/// How often it looks for another at most, half seconds: it has all the ground on the way back to search.
const LOOKS_AGAIN: u32 = 6;
/// How far from the middle of the place it supports the middle of its circle is, towards its own side, metres: with its gun on the
/// place it is out of reach of the cannons there (`crew::HELICOPTERS_FROM`), and the place is in reach of its gun.
const STANDS_BACK: f32 = 120.0;
/// Its skids are this near the ground, metres, when it is down.
const DOWN: f32 = 0.6;

/// What a helicopter is about.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Lift {
    /// In the base, until its crew is aboard, or on its way back there as a wreck.
    Boards,
    /// On its way to set its squad down at `zone`, for the place at `to`.
    GoesIn { to: [f32; 2], zone: [f32; 2] },
    /// Down there, while they get out one by one.
    Unloads,
    /// Over the fight.
    Supports,
    /// On its way home for a gunner, having lost its own.
    Returns,
}

/// Whether there is room for a helicopter, `vid` if it is there already, to land and stand at `spot`: level dry ground with
/// nothing on it or over it.
pub(super) fn room(world: &World, vid: u32, spot: [f32; 2]) -> bool {
    let floor = world.map.ground.height_at(spot[0], spot[1]);
    let round = |reach: f32| (0..WAYS).map(move |n| (n as f32 * std::f32::consts::TAU / WAYS as f32).sin_cos()).map(move |(sin, cos)| [spot[0] + sin * reach, spot[1] + cos * reach]);
    let height = |[x, z]: [f32; 2]| world.map.ground.height_at(x, z);
    let dry = |at: [f32; 2]| world.physics.water_level(at[0], at[1]).is_none_or(|level| level < height(at));
    let level = round(3.0).all(|at| dry(at) && (height(at) - floor).abs() < LEVEL) && round(ROOM - 1.5).all(|at| height(at) - floor < RISES);
    let others = || world.entities.ids::<With<Vehicle>>().into_iter().filter(|&other| other != vid).filter_map(|other| flat(world, other));
    let open = |up: f32| (0..WAYS).map(|n| (n as f32 * std::f32::consts::TAU / WAYS as f32).sin_cos()).all(|(sin, cos)| world.physics.cast_ray([spot[0], floor + up, spot[1]], [sin, 0.0, cos], ROOM, vid).is_none());
    level && others().all(|at| far(at, spot) > ROOM + 3.0) && world.physics.cast_ray([spot[0], floor + HEIGHTS[0], spot[1]], [0.0, 1.0, 0.0], OVERHEAD, vid).is_none() && HEIGHTS.into_iter().all(open)
}

/// Whether one that comes from `from` gets in to land at `spot` between and over the `trees` there.
fn past_trees(trees: &[([f32; 2], f32, f32)], from: [f32; 2], spot: [f32; 2]) -> bool {
    let off = far(from, spot).max(1.0);
    let back = [(from[0] - spot[0]) / off, (from[1] - spot[1]) / off];
    trees.iter().filter(|&&(at, crown, _)| far(at, spot) < COMES_IN_OVER + crown).all(|&(at, crown, height)| {
        let [dx, dz] = [at[0] - spot[0], at[1] - spot[1]];
        let (along, aside) = (dx * back[0] + dz * back[1], (dx * back[1] - dz * back[0]).abs());
        let below = along > 0.0 && aside < crown + PAST_TREES;
        far(at, spot) > ROOM + crown && (!below || height + OVER_TREES < glide(along - crown))
    })
}

/// Where the enemies of `side` on the ground are, and whether each is in a vehicle.
fn foes(world: &World, side: usize) -> Vec<([f32; 2], bool)> {
    let of = |id: u32, player: &Player| {
        let ridden = player.seat.filter(|seat| !seat.remote).and_then(|seat| world.entities.get::<Vehicle>(seat.vehicle));
        let on_the_ground = ridden.is_none_or(|vehicle| !vehicle_def(vehicle.kind).body.flies);
        (player.team == SIDES[1 - side] && on_the_ground && world.entities.alive(id)).then(|| Some((flat(world, id)?, ridden.is_some())))?
    };
    world.entities.all::<Player>().filter_map(|(id, player)| of(id, player)).collect()
}

/// Whether one of `foes` is near enough to `spot` to make it a bad place to land: as near as it keeps from them, or that `share` of it.
fn hot(foes: &[([f32; 2], bool)], spot: [f32; 2], share: f32) -> bool {
    foes.iter().any(|&(at, rides)| far(at, spot) < share * if rides { OFF_VEHICLES } else { OFF_SOLDIERS })
}

impl Director {
    /// What the helicopters of `side` are about, and where the riflemen they brought are to go: for the tests and the balance.
    #[cfg(test)]
    pub fn lifts(&self, side: usize) -> Vec<(u32, String)> {
        self.units[side].iter().filter_map(|unit| Some((unit.vid, format!("{:?}", unit.lift?)))).collect()
    }

    /// Half a second of `side`'s helicopters.
    pub(super) fn lift(&mut self, world: &mut World, battle: &Battle, side: usize) {
        for u in 0..self.units[side].len() {
            if let Some(lift) = self.units[side][u].lift {
                let next = self.go_about(world, battle, side, u, lift);
                if next != lift {
                    tracing::debug!(side, ?next, "helicopter");
                    self.units[side][u].waited = 0;
                }
                self.units[side][u].lift = Some(next);
            }
        }
    }

    /// Half a second of helicopter `u`, which is about `lift`, and what it is about next.
    fn go_about(&mut self, world: &mut World, battle: &Battle, side: usize, u: usize, lift: Lift) -> Lift {
        let vid = self.units[side][u].vid;
        let Some(pose) = world.physics.car_pose(vid).filter(|_| !world.entities.dead(vid)) else { return Lift::Boards };
        let (base, at) = (&battle.bases[side], [pose.position[0], pose.position[2]]);
        let down = skids_over(world, self.units[side][u].kind, &pose) < DOWN && vec3::length(pose.velocity) < DISMOUNT;
        let riders: Vec<u32> = world.entities.get::<Seats>(vid).map(|seats| seats.riders().collect()).unwrap_or_default();
        // Its pad may be at the very edge of the base.
        let in_base = far(at, base.at) < base.radius + HOME;
        // Someone took it out and has left it in the base.
        if lift == Lift::Boards || (riders.is_empty() && down && in_base) {
            return self.board(world, battle, side, u);
        }
        let person = world.entities.get::<Seats>(vid).and_then(|seats| seats.rider(DRIVER)).is_some_and(|id| human(world, id));
        // A person at the stick goes where they like, and the squad gets out where they land.
        if down && !in_base && lift != Lift::Unloads && !self.squad(world, side, u).is_empty() {
            return Lift::Unloads;
        }
        // Down with its bots in it, and not wrecked, it does not get up again.
        let stuck = down && lift != Lift::Unloads && !riders.is_empty() && !riders.iter().any(|&id| human(world, id));
        self.units[side][u].waited = if stuck { self.units[side][u].waited + EVERY } else { 0 };
        if stuck && self.units[side][u].waited > WAIT_FOR_GUNNER * TICK_RATE {
            for id in riders {
                self.put_down(world, side, id);
            }
            take_home(world, vid);
            self.units[side][u].held = self.posture(side).vehicle_back() * TICK_RATE;
            return Lift::Boards;
        }
        match lift {
            Lift::Boards => Lift::Boards,
            Lift::GoesIn { to, zone } => {
                let now = battle.target(side).at;
                let looks = (world.tick / EVERY).is_multiple_of(LOOKS_AGAIN);
                let again = far(at, zone) > COMMITTED && (now != to || looks && hot(&foes(world, side), zone, TOO_NEAR));
                let (to, zone) = if again { (now, self.zone(world, battle, side, vid, at).unwrap_or(zone)) } else { (to, zone) };
                self.fly(world, side, u, Course::Lands(zone));
                Lift::GoesIn { to, zone }
            }
            Lift::Unloads => match self.squad(world, side, u).first().copied() {
                Some(id) if down => {
                    self.put_down(world, side, id);
                    Lift::Unloads
                }
                // A person has taken off again with the rest of them.
                Some(_) if person => Lift::Supports,
                Some(_) => Lift::Unloads,
                None => self.hover(world, battle, side, u),
            },
            Lift::Supports => {
                let gunner = gunner_seat(self.units[side][u].kind).and_then(|index| world.entities.get::<Seats>(vid)?.rider(index));
                if gunner.is_none() && !person {
                    return Lift::Returns;
                }
                self.hover(world, battle, side, u)
            }
            Lift::Returns => {
                let Some([x, _, z]) = world.entities.get::<Vehicle>(vid).map(|vehicle| vehicle.home.0) else { return Lift::Boards };
                self.fly(world, side, u, Course::Lands([x, z]));
                if down && in_base { Lift::Boards } else { Lift::Returns }
            }
        }
    }

    /// It stands in the base: whoever of its crew and squad is there climbs in, and so does who is still out in the field and nobody
    /// sees go. Off it goes with a pilot and a gunner, or with a pilot alone when no gunner comes.
    fn board(&mut self, world: &mut World, battle: &Battle, side: usize, u: usize) -> Lift {
        let (vid, base) = (self.units[side][u].vid, &battle.bases[side]);
        if self.units[side][u].held > 0 {
            return Lift::Boards;
        }
        for n in 0..self.posts[side].len() {
            let post = &self.posts[side][n];
            let Some((id, index)) = post.unit.filter(|&(unit, _)| unit == u).and_then(|(_, index)| Some((post.bot?, index))) else { continue };
            // With the base alone left everyone holds that, on foot.
            if !world.entities.alive(id) || world.entities.get::<Player>(id).is_none_or(|player| player.seat.is_some()) || (index >= 2 && self.at_bay[side]) {
                continue;
            }
            let Some(at) = flat(world, id) else { continue };
            let watched = || world.entities.all::<Player>().any(|(other, player)| human(world, other) && far([player.character.position[0], player.character.position[2]], at) < UNSEEN);
            if far(at, base.at) > base.radius + HOME && watched() {
                continue;
            }
            // Either of the crew takes the other's seat if their own is taken.
            let Some(index) = [index, 1 - index.min(1)].into_iter().take(if index < 2 { 2 } else { 1 }).find(|&index| seat(world, id, vid, index)) else { continue };
            if let Some(mut bot) = world.entities.get_mut::<Bot>(id) {
                bot.crew = Some(Crew { vehicle: vid, seat: index });
            }
            (self.posts[side][n].sent, self.posts[side][n].care) = (None, None);
        }
        let taken = |index: usize| world.entities.get::<Seats>(vid).is_some_and(|seats| seats.rider(index).is_some());
        let ready = taken(DRIVER) && (gunner_seat(self.units[side][u].kind).is_none_or(taken) || self.units[side][u].waited > WAIT * TICK_RATE);
        if !ready {
            self.units[side][u].waited += EVERY;
            return Lift::Boards;
        }
        if self.squad(world, side, u).is_empty() {
            return self.hover(world, battle, side, u);
        }
        let from = flat(world, vid).unwrap_or(base.at);
        match self.zone(world, battle, side, vid, from) {
            Some(zone) => {
                self.fly(world, side, u, Course::Lands(zone));
                Lift::GoesIn { to: battle.target(side).at, zone }
            }
            None => {
                tracing::warn!(side, place = battle.target(side).name, "nowhere for a helicopter to land");
                for id in self.squad(world, side, u) {
                    self.put_down(world, side, id);
                }
                self.hover(world, battle, side, u)
            }
        }
    }

    /// The riflemen of helicopter `u` who are aboard it.
    fn squad(&self, world: &World, side: usize, u: usize) -> Vec<u32> {
        let vid = self.units[side][u].vid;
        let aboard = |id: u32| world.entities.get::<Player>(id).and_then(|player| player.seat).is_some_and(|seat| seat.vehicle == vid && seat.index >= 2);
        self.posts[side].iter().filter(|post| post.unit.is_some_and(|(unit, index)| unit == u && index >= 2)).filter_map(|post| post.bot).filter(|&id| aboard(id)).collect()
    }

    /// Puts bot `id` out of the helicopter, to be told where to go on foot.
    fn put_down(&mut self, world: &mut World, side: usize, id: u32) {
        alight(world, id);
        if let Some(mut bot) = world.entities.get_mut::<Bot>(id) {
            bot.crew = None;
        }
        if let Some(post) = self.posts[side].iter_mut().find(|post| post.bot == Some(id)) {
            post.sent = None;
        }
    }

    /// Tells the bot at the stick of helicopter `u`, if one is, where to go.
    fn fly(&self, world: &mut World, side: usize, u: usize, course: Course) {
        let Some(mut bot) = self.driver(world, side, u).and_then(|id| world.entities.get_mut::<Bot>(id)) else { return };
        bot.flight.course = course;
    }

    /// Over the place its side fights for, or its base when that is all it has.
    fn hover(&self, world: &mut World, battle: &Battle, side: usize, u: usize) -> Lift {
        let home = battle.bases[side].at;
        let over = self.supports(battle, side).map_or(home, |place| {
            let off = far(home, place.at).max(1.0);
            std::array::from_fn(|k| place.at[k] + (home[k] - place.at[k]) / off * STANDS_BACK.min(off))
        });
        self.fly(world, side, u, Course::Circles { over, home });
        Lift::Supports
    }

    /// Where helicopter `vid`, coming from `from`, sets its squad down for the place `side` goes for: in the circle, on its own side of the
    /// middle, or with the enemy near or no room for it there the nearest to that further back, past the place its side holds and on
    /// towards the base.
    fn zone(&self, world: &World, battle: &Battle, side: usize, vid: u32, from: [f32; 2]) -> Option<[f32; 2]> {
        let (place, base) = (battle.target(side), &battle.bases[side]);
        let foes = foes(world, side);
        let clear_of_base = base.radius + HOME + ROUND;
        let n = (ROUND / APART) as i32;
        let mut grid: Vec<[f32; 2]> = (-n..=n).flat_map(|i| (-n..=n).map(move |j| [i as f32 * APART, j as f32 * APART])).filter(|&at| far(at, [0.0; 2]) <= ROUND).collect();
        grid.sort_by(|&a, &b| far(a, [0.0; 2]).total_cmp(&far(b, [0.0; 2])));
        let short_of = |start: [f32; 2], first: f32, end: [f32; 2], last: f32| {
            let off = far(end, start).max(1.0);
            let back: [f32; 2] = std::array::from_fn(|k| (end[k] - start[k]) / off);
            // All those there can be in the way of any of the spots, once: a world has very many.
            let trees = trees(world, std::array::from_fn(|k| (start[k] + end[k]) / 2.0), off / 2.0 + ASIDE[3] + ROUND + COMES_IN_OVER);
            let own_side = |spot: [f32; 2]| (spot[0] - start[0]) * back[0] + (spot[1] - start[1]) * back[1] > 0.0;
            (0..).map(|n| first + n as f32 * BACK).take_while(|&short| short < off - last).flat_map(|short| ASIDE.map(|aside| (short, aside))).find_map(|(short, aside)| {
                let at = [start[0] + back[0] * short - back[1] * aside, start[1] + back[1] * short + back[0] * aside];
                // What takes the least looking for comes first, as there are many spots to try.
                let near: Vec<_> = trees.iter().copied().filter(|&(tree, crown, _)| far(tree, at) < ROUND + COMES_IN_OVER + crown).collect();
                let good = |spot: [f32; 2]| own_side(spot) && !hot(&foes, spot, 1.0) && past_trees(&near, from, spot) && spawn_usable(world, spot.map(to_cm)) && room(world, vid, spot);
                grid.iter().map(|by| [at[0] + by[0], at[1] + by[1]]).find(|&spot| good(spot))
            })
        };
        let first = place.radius * INSIDE;
        if battle.held[side] == 0 {
            return short_of(place.at, first, base.at, clear_of_base);
        }
        let front = battle.front(side).at;
        short_of(place.at, first, front, 0.0).or_else(|| short_of(front, 0.0, base.at, clear_of_base))
    }
}
