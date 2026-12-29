//! The helicopter of a side (GAME-MODES.md#the-huey). It takes a few riflemen from the base to the next place their side can
//! take, sets them down on its own side of it and then circles over the fight with its door gun until it is
//! lost; the next one brings a squad again. How its pilot flies is `bots::rotor`.
//!
//! On a front its squad is a team with drones. It waits at the airfield until the staff has a checkpoint for them to harry, sets them down
//! some way off, keeps out of the way while they are at it, and fetches them again.

use super::*;
use crate::mechanics::{Course, glide, skids_over};
use std::collections::HashMap;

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
/// The side of the squares that trees are sorted into, metres.
const SQUARE: f32 = 32.0;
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

/// How many a team with drones is at least for it to go. How far from a checkpoint it sets them down, metres; how long they have there, seconds; and how far back towards home it
/// circles meanwhile, metres.
const TEAM_OF: usize = 2;
const TEAM_FROM: f32 = 270.0;
const TEAM_HAS: u32 = 200;
const KEEPS_BACK: f32 = 550.0;
/// How long it takes to fetch them at most, seconds, and how near it they climb in from, metres.
const FETCHES: u32 = 100;
const CLIMB_IN: f32 = 14.0;
/// How far round where they were set down its men stay, metres.
const ABOUT: f32 = 22.0;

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
    /// On its way home: for a gunner, having lost its own, or with its team on a front.
    Returns,
    /// Out of the way for so many ticks, while its team is at work about `zone`.
    Waits { zone: [f32; 2], left: u32 },
    /// Fetching them there, for so many ticks at most.
    Fetches { zone: [f32; 2], left: u32 },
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

/// The trees of a stretch of country, by the squares of it that they stand in: which are near a spot is asked of very many spots.
pub(super) struct Wood {
    squares: HashMap<[i32; 2], Vec<Tree>>,
    /// How far the widest crown among them reaches, metres.
    widest: f32,
}

impl Wood {
    pub fn of(trees: Vec<Tree>) -> Self {
        let widest = trees.iter().map(|&(_, crown, _)| crown).fold(0.0, f32::max);
        let mut squares: HashMap<_, Vec<_>> = HashMap::new();
        for tree in trees {
            squares.entry(tree.0.map(Self::square)).or_default().push(tree);
        }
        Self { squares, widest }
    }

    fn square(v: f32) -> i32 {
        (v / SQUARE).floor() as i32
    }

    /// Those whose crowns come nearer to `at` than `reach` metres.
    pub fn near(&self, at: [f32; 2], reach: f32) -> impl Iterator<Item = Tree> + '_ {
        let [x, z] = at.map(|v| Self::square(v - reach - self.widest)..=Self::square(v + reach + self.widest));
        x.flat_map(move |x| z.clone().map(move |z| [x, z])).filter_map(|square| self.squares.get(&square)).flatten().copied().filter(move |&(tree, crown, _)| far(tree, at) < reach + crown)
    }
}

/// Whether one that comes from `from` gets in to land at `spot` between and over the trees of the `wood` there.
fn past_trees(wood: &Wood, from: [f32; 2], spot: [f32; 2]) -> bool {
    let off = far(from, spot).max(1.0);
    let back = [(from[0] - spot[0]) / off, (from[1] - spot[1]) / off];
    wood.near(spot, COMES_IN_OVER).all(|(at, crown, height)| {
        let [dx, dz] = [at[0] - spot[0], at[1] - spot[1]];
        let (along, aside) = (dx * back[0] + dz * back[1], (dx * back[1] - dz * back[0]).abs());
        let below = along > 0.0 && aside < crown + PAST_TREES;
        !below || height + OVER_TREES < glide(along - crown)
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
                if std::mem::discriminant(&next) != std::mem::discriminant(&lift) {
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
        let fetches = matches!(lift, Lift::Fetches { .. });
        // A person at the stick goes where they like, and the squad gets out where they land.
        if down && !in_base && lift != Lift::Unloads && !fetches && !(self.front.is_some() && lift == Lift::Returns) && !self.squad(world, side, u).is_empty() {
            return Lift::Unloads;
        }
        // Down with its bots in it, and not wrecked, it does not get up again.
        let stuck = down && lift != Lift::Unloads && !fetches && !riders.is_empty() && !riders.iter().any(|&id| human(world, id));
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
                let Some(now) = self.goes_for(battle, side, u).map(|place| place.at) else { return Lift::Returns };
                let looks = (world.tick / EVERY).is_multiple_of(LOOKS_AGAIN);
                let again = far(at, zone) > COMMITTED && (now != to || looks && hot(&foes(world, side), zone, TOO_NEAR));
                let (to, zone) = if again { (now, self.zone(world, battle, side, u, at).unwrap_or(zone)) } else { (to, zone) };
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
                None if self.front.is_some() => Lift::Waits { zone: self.units[side][u].set_down.unwrap_or(at), left: TEAM_HAS * TICK_RATE },
                None => self.hover(world, battle, side, u),
            },
            Lift::Waits { zone, left } => {
                let off = far(zone, base.at).max(1.0);
                let over = std::array::from_fn(|k| zone[k] + (base.at[k] - zone[k]) / off * KEEPS_BACK.min(off));
                self.fly(world, side, u, Course::Circles { over, home: base.at });
                if self.team(world, side, u).is_empty() {
                    Lift::Returns
                } else if left == 0 {
                    Lift::Fetches { zone, left: FETCHES * TICK_RATE }
                } else {
                    Lift::Waits { zone, left: left.saturating_sub(EVERY) }
                }
            }
            Lift::Fetches { zone, left } => {
                // Where the enemy has come too near they are fetched elsewhere, and make for that.
                let looks = far(at, zone) > COMMITTED && (world.tick / EVERY).is_multiple_of(LOOKS_AGAIN) && hot(&foes(world, side), zone, TOO_NEAR);
                let zone = if looks { self.zone(world, battle, side, u, at).unwrap_or(zone) } else { zone };
                self.units[side][u].set_down = Some(zone);
                self.fly(world, side, u, Course::Lands(zone));
                let team = self.team(world, side, u);
                if down && let Some(&(id, index)) = team.iter().find(|&&(id, _)| flat(world, id).is_some_and(|there| far(there, at) < CLIMB_IN)) {
                    // One by one, as they got out.
                    let free = std::iter::once(index).chain(2..vehicle_def(self.units[side][u].kind).seats).find(|&index| world.entities.get::<Seats>(vid).is_some_and(|seats| seats.rider(index).is_none()));
                    if let Some(index) = free.filter(|&index| seat(world, id, vid, index)) {
                        self.climbed_in(world, side, id, vid, index);
                    }
                }
                if team.is_empty() || left == 0 { Lift::Returns } else { Lift::Fetches { zone, left: left.saturating_sub(EVERY) } }
            }
            Lift::Supports => {
                let gunner = gunner_seat(self.units[side][u].kind).and_then(|index| world.entities.get::<Seats>(vid)?.rider(index));
                if (gunner.is_none() || self.front.is_some()) && !person {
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
            // With the base alone left everyone holds that, on foot. On a front they walk home from wherever they were left.
            if self.front.is_some() && flat(world, id).is_none_or(|at| far(at, base.at) > base.radius + HOME) {
                continue;
            }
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
        self.units[side][u].set_down = None;
        if self.front.is_some() {
            // It waits for something to do, and for enough of its team.
            if self.units[side][u].raids.is_none() || self.squad(world, side, u).len() < TEAM_OF {
                garrison::all_at_rest(world, vid);
                return Lift::Boards;
            }
            awake(world, vid);
        }
        if self.squad(world, side, u).is_empty() {
            return self.hover(world, battle, side, u);
        }
        let from = flat(world, vid).unwrap_or(base.at);
        let Some(place) = self.goes_for(battle, side, u) else { return Lift::Boards };
        match self.zone(world, battle, side, u, from) {
            Some(zone) => {
                self.fly(world, side, u, Course::Lands(zone));
                Lift::GoesIn { to: place.at, zone }
            }
            None if self.front.is_some() => {
                tracing::debug!(side, place = place.name, "nowhere to set a team down");
                self.units[side][u].raids = None;
                Lift::Boards
            }
            None => {
                tracing::warn!(side, place = place.name, "nowhere for a helicopter to land");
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

    /// The place helicopter `u` is to take its squad to: on a front what the staff has for them, if anything still held by the enemy.
    fn goes_for<'a>(&self, battle: &'a Battle, side: usize, u: usize) -> Option<&'a Place> {
        if self.front.is_none() {
            return Some(battle.target(side));
        }
        self.units[side][u].raids.filter(|&n| battle.holder(n) == Some(1 - side)).map(|n| battle.place(n))
    }

    /// Those of the squad of helicopter `u` who are out in the field, near where it set them down, and the seat each has.
    fn team(&self, world: &World, side: usize, u: usize) -> Vec<(u32, usize)> {
        let Some(zone) = self.units[side][u].set_down else { return Vec::new() };
        let out = |id: u32| world.entities.alive(id) && world.entities.get::<Player>(id).is_some_and(|player| player.seat.is_none_or(|seat| seat.remote)) && flat(world, id).is_some_and(|at| far(at, zone) < 4.0 * ABOUT);
        self.posts[side].iter().filter_map(|post| Some((post.bot?, post.unit?))).filter(|&(id, (unit, index))| unit == u && index >= 2 && out(id)).map(|(id, (_, index))| (id, index)).collect()
    }

    /// Bot `id` of the team has climbed back into the helicopter.
    fn climbed_in(&mut self, world: &mut World, side: usize, id: u32, vid: u32, index: usize) {
        if let Some(mut bot) = world.entities.get_mut::<Bot>(id) {
            (bot.crew, bot.fires_on) = (Some(Crew { vehicle: vid, seat: index }), None);
        }
        if let Some(post) = self.posts[side].iter_mut().find(|post| post.bot == Some(id)) {
            post.sent = None;
        }
    }

    /// Where the men helicopter `u` of a front has set down are to stay until it fetches them.
    pub(super) fn set_down_at(&self, side: usize, u: usize) -> Option<Place> {
        self.units[side][u].set_down.map(|at| Place { name: String::new(), at, radius: ABOUT })
    }

    /// The drone operator in post `n`, on foot at `here`: about where they were set down they fly their drones at the checkpoint, and at home they wait for the
    /// helicopter.
    pub(super) fn team_flies(&mut self, world: &mut World, battle: &Battle, side: usize, n: usize, here: [f32; 2]) {
        let (Some(id), Some((u, index))) = (self.posts[side][n].bot, self.posts[side][n].unit) else { return };
        let zone = self.units[side][u].set_down;
        let leaves = matches!(self.units[side][u].lift, Some(Lift::Fetches { .. } | Lift::Returns));
        let place = self.goes_for(battle, side, u).filter(|_| !leaves && zone.is_some_and(|zone| far(zone, here) < 4.0 * ABOUT)).map(|place| (place.at, place.radius));
        // A few steps from where they got out, so that a team does not all stand in one spot; and back there when it comes for them.
        let to = match zone {
            Some([x, z]) if leaves => [x, z + 3.0 * (index as f32 - 3.0)],
            Some([x, z]) => {
                let (sin, cos) = (index as f32 * 2.1).sin_cos();
                [x + ABOUT * 0.6 * sin, z + ABOUT * 0.6 * cos]
            }
            None => self.posts[side][n].home,
        };
        let sent = Some((Place { name: String::new(), at: to, radius: 0.0 }, false));
        if self.posts[side][n].sent != sent {
            let way = if far(here, to) < 4.0 * ABOUT { vec![to] } else { self.route(world, on_ground(world, here), to, LEG_ON_FOOT) };
            send(world, id, way);
            self.posts[side][n].sent = sent;
        }
        if let Some(mut bot) = world.entities.get_mut::<Bot>(id) {
            bot.fires_on = place;
            if let Some(operator) = &mut bot.operator {
                operator.stand = place.map(|_| to);
            }
        }
    }

    /// Puts bot `id` out of the helicopter, to be told where to go on foot.
    fn put_down(&mut self, world: &mut World, side: usize, id: u32) {
        let at = flat(world, id);
        alight(world, id);
        if let Some(mut bot) = world.entities.get_mut::<Bot>(id) {
            bot.crew = None;
        }
        if let Some((unit, _)) = self.posts[side].iter().find(|post| post.bot == Some(id)).and_then(|post| post.unit) {
            self.units[side][unit].set_down = at;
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
    /// towards the base. A team with drones it sets down well short of the place.
    fn zone(&self, world: &World, battle: &Battle, side: usize, u: usize, from: [f32; 2]) -> Option<[f32; 2]> {
        let (vid, place, base) = (self.units[side][u].vid, self.goes_for(battle, side, u)?, &battle.bases[side]);
        let foes = foes(world, side);
        let clear_of_base = base.radius + HOME + ROUND;
        let n = (ROUND / APART) as i32;
        let mut grid: Vec<[f32; 2]> = (-n..=n).flat_map(|i| (-n..=n).map(move |j| [i as f32 * APART, j as f32 * APART])).filter(|&at| far(at, [0.0; 2]) <= ROUND).collect();
        grid.sort_by(|&a, &b| far(a, [0.0; 2]).total_cmp(&far(b, [0.0; 2])));
        let short_of = |start: [f32; 2], first: f32, end: [f32; 2], last: f32| {
            let off = far(end, start).max(1.0);
            let back: [f32; 2] = std::array::from_fn(|k| (end[k] - start[k]) / off);
            // All those there can be in the way of any of the spots, once: a world has very many.
            let wood = Wood::of(trees(world, std::array::from_fn(|k| (start[k] + end[k]) / 2.0), off / 2.0 + ASIDE[3] + ROUND + COMES_IN_OVER));
            let own_side = |spot: [f32; 2]| (spot[0] - start[0]) * back[0] + (spot[1] - start[1]) * back[1] > 0.0;
            (0..).map(|n| first + n as f32 * BACK).take_while(|&short| short < off - last).flat_map(|short| ASIDE.map(|aside| (short, aside))).find_map(|(short, aside)| {
                let at = [start[0] + back[0] * short - back[1] * aside, start[1] + back[1] * short + back[0] * aside];
                // What takes the least looking for comes first, as there are many spots to try.
                let close: Vec<_> = wood.near(at, ROUND + ROOM).collect();
                let clear = |spot: [f32; 2]| close.iter().all(|&(tree, crown, _)| far(tree, spot) > ROOM + crown);
                let good = |spot: [f32; 2]| own_side(spot) && clear(spot) && !hot(&foes, spot, 1.0) && past_trees(&wood, from, spot) && spawn_usable(world, spot.map(to_cm)) && room(world, vid, spot);
                grid.iter().map(|by| [at[0] + by[0], at[1] + by[1]]).find(|&spot| good(spot))
            })
        };
        if self.front.is_some() {
            return short_of(place.at, TEAM_FROM, base.at, clear_of_base);
        }
        let first = place.radius * INSIDE;
        if battle.held[side] == 0 {
            return short_of(place.at, first, base.at, clear_of_base);
        }
        let front = battle.front(side).at;
        short_of(place.at, first, front, 0.0).or_else(|| short_of(front, 0.0, base.at, clear_of_base))
    }
}
