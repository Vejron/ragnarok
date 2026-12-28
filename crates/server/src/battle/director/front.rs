//! What each side of a front has and where it stands at the start (GAME-MODES.md#the-front): at its airfield the main force in the car
//! parks, the aircraft on their stands, the officers and a few guards; and at each of its checkpoints those who man it. What they are
//! sent to do is the staff's ([`staff`]).

use super::*;
use garrison::Garrison;
use shared::airfield::{Field, HEART, House, STANDS, STANDS_AT, BUILDINGS};
use shared::ranks::{COLONEL, GENERAL, MAJOR, OFFICERS};
use std::f32::consts::FRAC_PI_2;

/// The part of an airfield that counts as being home, metres: its middle in the field's frame and how far out it goes, round the
/// car parks too.
const YARD: ([f32; 2], f32) = ([0.0, 35.0], 205.0);
/// Where the fallen come back, points of the field: along the front of the barracks, this far apart, metres.
const BARRACKS: [f32; 2] = [32.0, 63.5];
const ALONG_THEM: f32 = 78.0;
/// How many majors a side has.
const MAJORS: usize = 2;
/// How many guards stand by the general.
const GUARDS: usize = 2;

/// What only a front has.
pub(super) struct Front {
    /// Each side's airfield, by its number in the world.
    pub fields: [(usize, Field); 2],
    pub garrisons: [Vec<Garrison>; 2],
    pub desks: [staff::Desk; 2],
    pub calls: [calls::Calls; 2],
    pub country: country::Country,
}

impl Front {
    /// That of `battle`, if it is a front.
    pub fn between(world: &mut World, battle: &Battle) -> Option<Self> {
        if !battle.is_front() {
            return None;
        }
        let field = |side: usize| {
            let fields = world.map.airfields.iter().map(Field::of).enumerate();
            fields.min_by(|(_, a), (_, b)| far(a.world(HEART), battle.bases[side].at).total_cmp(&far(b.world(HEART), battle.bases[side].at)))
        };
        let fields = [field(0)?, field(1)?];
        let country = country::Country::survey(world, &battle.places().map(|place| place.at).collect::<Vec<_>>());
        Some(Self { fields, garrisons: Default::default(), desks: staff::Desk::both(world), calls: Default::default(), country })
    }

    /// All of `side`'s airfield that counts as being home: its losses come back there.
    pub fn yard(&self, battle: &Battle, side: usize) -> Place {
        Place { name: battle.bases[side].name.clone(), at: self.fields[side].1.world(YARD.0), radius: YARD.1 }
    }

    /// The places in the car parks of `side`'s airfield, the nearest to the apron first.
    pub fn places(&self, side: usize) -> Vec<[f32; 2]> {
        shared::airfield::places().into_iter().map(|at| self.fields[side].1.world(at)).collect()
    }

    /// The way a vehicle in one of them faces: its nose to the service road.
    pub fn nose(&self, side: usize) -> f32 {
        self.fields[side].1.yaw - FRAC_PI_2
    }

    /// Where the `n`-th of `side`'s fallen comes back, by the barracks.
    pub fn barracks(&self, side: usize, n: usize) -> [f32; 2] {
        self.fields[side].1.world([BARRACKS[0] + (n as f32 * 7.3) % ALONG_THEM, BARRACKS[1] + (n % 3) as f32 * 0.9])
    }
}

impl Director {
    /// Adds the vehicle `vid` of `kind` to `side`'s, and says which it is.
    pub(super) fn add_unit(&mut self, world: &mut World, side: usize, vid: u32, unit: Unit) -> usize {
        world.entities.insert(vid, Enlisted(SIDES[side]));
        self.units[side].push(unit);
        self.units[side].len() - 1
    }

    /// Parks what `side` of a front has at its airfield and its checkpoints, and lists its posts.
    pub(super) fn enlist_front(&mut self, game: &mut Game, battle: &Battle, side: usize) {
        let Some(front) = &self.front else { return };
        let (field, nose, mut ground) = (front.fields[side].1, front.nose(side), front.places(side));
        let (mut crews, mut troops) = (Vec::new(), Vec::new());
        let mut numbers = std::collections::HashMap::new();
        // An ambulance is a platoon by itself, after the others.
        let ambulances = std::iter::repeat_n(vec![KIND_BV206], self.army.ambulances);
        for kinds in self.army.platoons.clone().into_iter().chain(ambulances) {
            let Some(middle) = ground.first().copied() else { break };
            let mut units = Vec::new();
            for kind in kinds {
                ground.sort_by(|&a, &b| far(a, middle).total_cmp(&far(b, middle)));
                let Some((vid, spot)) = ground.iter().find_map(|&spot| Some((park(&mut game.world, kind, spot, nose)?, spot))) else {
                    tracing::warn!(side, name = vehicle_def(kind).name, "no place in the car parks for every vehicle");
                    continue;
                };
                ground.retain(|&other| other != spot);
                let number = numbers.entry(kind).or_insert(0);
                *number += 1;
                let unit = Unit::new(vid, kind);
                let (crew, riders) = crewed(&unit, self.units[side].len(), *number, spot, nose);
                crews.extend(crew);
                troops.extend(riders);
                units.push(self.add_unit(&mut game.world, side, vid, unit));
            }
            self.platoons[side].push(Platoon { parks: Some(middle), ..Platoon::new(units) });
            ground.sort_by(|&a, &b| far(a, field.world(HEART)).total_cmp(&far(b, field.world(HEART))));
        }
        // The jeep and the rocket launcher, for whoever wants them: the jeep where people come on, the other out of the way.
        for (kind, spot) in [(KIND_ARMY_JEEP, ground.first().copied()), (KIND_HIMARS, ground.last().copied())] {
            if let Some(vid) = spot.and_then(|spot| park(&mut game.world, kind, spot, nose)) {
                self.add_unit(&mut game.world, side, vid, Unit::new(vid, kind));
            }
        }
        let mut pilots = Vec::new();
        for (n, stand) in STANDS.iter().enumerate() {
            if stand.kind == KIND_HUEY && self.army.helicopters == 0 {
                continue;
            }
            let spot = field.world([stand.along, STANDS_AT]);
            let Some(vid) = park(&mut game.world, stand.kind, spot, field.yaw + FRAC_PI_2) else {
                tracing::warn!(side, name = vehicle_def(stand.kind).name, "no room on its stand");
                continue;
            };
            let unit = Unit { stand: Some(n), ..Unit::new(vid, stand.kind) };
            let u = self.add_unit(&mut game.world, side, vid, unit);
            let name = vehicle_def(stand.kind).name;
            let post = |what: &str, index: usize| Post::new(format!("{name} {} {what}", n + 1), self.front.as_ref().map_or(spot, |front| front.barracks(side, 10 + 3 * n + index)), Some((u, index)));
            match stand.kind {
                // It stands there for whoever wants to fly it.
                KIND_SPITFIRE => continue,
                KIND_HUEY => {
                    pilots.extend([post("pilot", DRIVER), post("gunner", gunner_seat(KIND_HUEY).unwrap_or(1))]);
                    // Two fly drones from where they are set down, and the others keep them company.
                    troops.extend((2..vehicle_def(KIND_HUEY).seats).map(|index| if index < 4 { Post { operator: true, kit: Kit::Drones, ..post("drones", index) } } else { Post { kit: if index == 4 { Kit::Marksman } else { Kit::AntiTank }, ..post("rifle", index) } }));
                }
                kind => {
                    pilots.push(post("pilot", DRIVER));
                    pilots.extend(gunner_seat(kind).filter(|&index| index != DRIVER).map(|index| post("gunner", index)));
                }
            }
        }
        let (outposts, relief) = self.man_checkpoints(game, battle, side, &mut numbers);
        let officers = self.officers(&mut game.world, battle, side);
        // Those who only stand guard come last: as many of them are left out as there are people.
        let guards = (0..self.army.infantry).map(|n| Post { kit: [Kit::Rifle, Kit::Marksman, Kit::K98, Kit::Rifle][n % FOOT_SQUAD], beat: vec![field.world(GUARD_POSTS[n % GUARD_POSTS.len()])], ..Post::new(format!("Guard {}", n + 1), field.world(GUARD_POSTS[n % GUARD_POSTS.len()]), None) });
        self.posts[side] = crews.into_iter().chain(outposts).chain(pilots).chain(officers).chain(troops).chain(relief).chain(guards).collect();
        squad::muster(&mut self.posts[side], &self.units[side]);
        tracing::info!(side, vehicles = self.units[side].len(), soldiers = self.posts[side].len(), "army mustered");
    }

    /// The officers of `side` and the general's guards: the general outside their headquarters, the colonel on rounds of the airfield, and each
    /// major at a checkpoint.
    fn officers(&self, world: &mut World, battle: &Battle, side: usize) -> Vec<Post> {
        let Some(front) = &self.front else { return Vec::new() };
        let field = front.fields[side].1;
        let door = BUILDINGS.iter().find(|building| building.house == House::Headquarters).map_or(HEART, |building| [building.at[0], building.at[1] - building.size[1] / 2.0 - 2.5]);
        let officer = |grade: usize, beat: Vec<[f32; 2]>| Post { officer: Some(grade), kit: Kit::Rifle, beat: beat.clone(), ..Post::new(OFFICERS[grade].0.to_owned(), beat[0], None) };
        let rounds = COLONELS_ROUNDS.map(|at| field.world(at)).to_vec();
        let mut posts = vec![officer(GENERAL, vec![field.world(door)]), officer(COLONEL, rounds)];
        posts.extend((0..GUARDS).map(|n| {
            let at = field.world([door[0] + if n % 2 == 0 { -4.0 } else { 4.0 }, door[1] + 0.5]);
            Post { beat: vec![at], kit: if n % 2 == 0 { Kit::Shotgun } else { Kit::Rifle }, ..Post::new(format!("Headquarters guard {}", n + 1), at, None) }
        }));
        let mut own: Vec<usize> = (0..battle.points.len() + 2).filter(|&n| !battle.is_base(n) && battle.holder(n) == Some(side)).collect();
        for _ in 0..MAJORS.min(own.len()) {
            let place = battle.place(own.swap_remove((world.rng.next_f64() * own.len() as f64) as usize % own.len()));
            let at = spots(world, place, 4.0).into_iter().find(|&spot| far(spot, place.at) > 5.0).unwrap_or(place.at);
            posts.push(officer(MAJOR, vec![at]));
        }
        posts
    }
}

/// Where the guards of an airfield stand, and the rounds its colonel walks, points of the field, metres: along the apron, before
/// the buildings and at the car parks.
const GUARD_POSTS: [[f32; 2]; 6] = [[-24.0, 62.5], [70.0, 55.0], [-108.0, 50.0], [118.0, 62.0], [6.0, 12.0], [-120.0, 62.5]];
const COLONELS_ROUNDS: [[f32; 2]; 5] = [[4.0, 62.5], [-58.0, 57.0], [-58.0, 34.0], [30.0, 34.0], [110.0, 62.5]];
