//! What a Titan goes through, it breaks (TITAN.md, "What it goes through"). Its physics lets its arms, legs
//! and torso into houses, trees and placed cubes as if they were not there (`sim`'s `limbs`): this takes
//! out what is in the way of each part that moves, a little ahead of it, so that walls burst as it comes to
//! them. A leg swinging low also kicks whoever is in front of it. Vehicles are the physics' business: a limb
//! is solid to them, and a hard knock from one is a crash.
//!
//! A bridge is steel and concrete, and is only walked on; a fist bites it (`strike`).

use super::{HOP, PUNCH_SLACK, throw};
use crate::entities::{Health, Hurtbox, Transform, With};
use crate::game::{Player, World};
use crate::mechanics::life::{Harm, damage_entity};
use shared::consts::*;
use shared::protocol::{ShotEvent, WEAPON_SMASH, WEAPON_TITAN};
use shared::quant::to_cm;
use shared::vec3;
use sim::{GiantPart, Limb, Obj};

/// How often what is in its way is broken, ticks: ten times a second, each as far ahead as it goes by the next.
const EVERY: u32 = TICK_RATE / 10;
/// A part slower than this breaks nothing, m/s: standing in a ruin, a Titan sways a little.
const LEAST_SPEED: f32 = 1.0;
/// A part that went further than this between two looks was put there, metres (a wreck set back at its place).
const PUT: f32 = 12.0;
/// What a building's health loses for each cell taken out of it, of the 150 to 1,200 it has: how scarred
/// what is left of it looks.
const DAMAGE_PER_CELL: usize = 2;
/// What a tree or a piece of a wall loses for each m/s of what meets it.
const FELL_PER_SPEED: f32 = 60.0;
/// The fewest cells broken at once that are heard as a wall giving way.
const HEARD_CELLS: usize = 12;

/// Where a Titan's parts were when it last broke what was in their way.
#[derive(Default)]
pub struct Smash {
    parts: Vec<GiantPart>,
}

/// A part on its way: where it will have been by the next look, and how fast it goes.
struct Sweep {
    limb: Limb,
    from: [f32; 3],
    to: [f32; 3],
    radius: f32,
    velocity: [f32; 3],
    speed: f32,
}

impl Sweep {
    /// `now`, that was at `was` one look ago.
    fn of(was: &GiantPart, now: &GiantPart) -> Option<Self> {
        let (from, to) = (vec3::sub(now.from, was.from), vec3::sub(now.to, was.to));
        // Its faster end's.
        let travel = if vec3::length(from) > vec3::length(to) { from } else { to };
        let far = vec3::length(travel);
        let speed = far / (EVERY as f32 * TICK_DT);
        if speed < LEAST_SPEED || far > PUT {
            return None;
        }
        // From here to where it will be is a capsule about the middle of the way, as much wider as half of it.
        let half = |at: [f32; 3], moved: [f32; 3]| std::array::from_fn(|k| at[k] + moved[k] * 0.5);
        Some(Self { limb: now.limb, from: half(now.from, from), to: half(now.to, to), radius: now.radius + far * 0.5, velocity: travel.map(|v| v / (EVERY as f32 * TICK_DT)), speed })
    }

    /// The point of its line nearest `at`.
    fn nearest(&self, at: [f32; 3]) -> [f32; 3] {
        let line = vec3::sub(self.to, self.from);
        let length2 = vec3::dot(line, line);
        let along = if length2 > 1e-6 { (vec3::dot(vec3::sub(at, self.from), line) / length2).clamp(0.0, 1.0) } else { 0.0 };
        std::array::from_fn(|k| self.from[k] + line[k] * along)
    }
}

impl Smash {
    /// One tick of Titan `vid`, whose `pilot` gets the blame.
    pub fn work(&mut self, world: &mut World, vid: u32, pilot: Option<u32>) {
        if !(world.tick.wrapping_add(vid)).is_multiple_of(EVERY) {
            return;
        }
        let now = world.physics.giant_parts(vid);
        let was = std::mem::replace(&mut self.parts, now.clone());
        let mut broke = (0, [0.0; 3]);
        for sweep in was.iter().zip(&now).filter_map(|(was, now)| Sweep::of(was, now)) {
            let (cells, at) = break_through(world, &sweep, pilot);
            if cells > broke.0 {
                broke = (cells, at);
            }
            // Its arms are left to its fists: an open hand reaching down for someone does them no harm.
            if matches!(sweep.limb, Limb::Leg | Limb::Sole) && sweep.speed >= TITAN_KICK_SPEED {
                kick(world, &sweep, pilot);
            }
        }
        let (cells, at) = broke;
        if cells >= HEARD_CELLS {
            let [x, y, z] = at.map(to_cm);
            world.shots.push(ShotEvent { shooter: vid, weapon: WEAPON_SMASH, x, y, z, yaw: SHOT_NO_YAW, dip: SHOT_NO_DIP });
        }
    }
}

/// Breaks what stands in the way of `sweep`. Returns how many cells of buildings that took out, and where.
fn break_through(world: &mut World, sweep: &Sweep, pilot: Option<u32>) -> (usize, [f32; 3]) {
    let (mut objects, cubes) = world.physics.standing_in(sweep.from, sweep.to, sweep.radius);
    let middle = std::array::from_fn(|k| (sweep.from[k] + sweep.to[k]) * 0.5);
    let mut broke = (0, middle);
    // What it hits falls the way it goes: struck from behind.
    let behind = |at: [f32; 3]| std::array::from_fn(|k| at[k] - sweep.velocity[k]);
    let fell = (sweep.speed * FELL_PER_SPEED) as u16;
    objects.retain(|object| !matches!(object, Obj::Building(id) if world.is_bridge(*id)));
    for object in objects {
        match object {
            Obj::Building(id) => {
                let Some(cut) = world.gouge(id, sweep.from, sweep.to, sweep.radius, sweep.velocity) else { continue };
                let cells = cut.blasted.len();
                if let Some(at) = world.carves.get(&id).zip(cut.blasted.get(cells / 2)).map(|(carving, &cell)| carving.shell.centre(cell).map(|cm| cm as f32 / 100.0))
                    && cells > broke.0
                {
                    broke = (cells, at);
                }
                crate::mechanics::combat::damage_object(world, object, (cells * DAMAGE_PER_CELL).min(usize::from(u16::MAX)) as u16, broke.1, None);
            }
            Obj::Tree(id) => {
                let Some(at) = world.tree(id).map(|tree| [tree.x as f32 / 100.0, middle[1], tree.z as f32 / 100.0]) else { continue };
                crate::mechanics::combat::damage_object(world, object, fell, behind(at), pilot);
            }
            Obj::Line(id) => {
                let Some(at) = world.line_piece(id).map(|piece| piece.centre()) else { continue };
                crate::mechanics::combat::damage_object(world, object, fell, behind(at), pilot);
            }
            Obj::Grave(id) => {
                let Some(at) = world.grave(id).map(|grave| [grave.x, grave.base, grave.z].map(shared::quant::from_cm)) else { continue };
                crate::mechanics::combat::damage_object(world, object, fell, behind(at), pilot);
            }
        }
    }
    if cubes {
        // Balls along it, close enough that nothing is left between them.
        let length = vec3::distance(sweep.from, sweep.to);
        let balls = (length / sweep.radius).ceil() as u32;
        for ball in 0..=balls {
            let along = if balls == 0 { 0.0 } else { ball as f32 / balls as f32 };
            world.blast_cubes(std::array::from_fn(|k| sweep.from[k] + (sweep.to[k] - sweep.from[k]) * along), sweep.radius);
        }
    }
    broke
}

/// A leg swung as `sweep` kicks the soldiers and the animals in front of it: they fly the way it goes, hurt by its speed.
fn kick(world: &mut World, sweep: &Sweep, pilot: Option<u32>) {
    let reach = sweep.radius + PUNCH_SLACK;
    let hurt = (sweep.speed * TITAN_KICK_DAMAGE).min(255.0) as u8;
    let met = world.entities.ids_where::<Player>(|id, player| {
        let at = player.character.position;
        world.entities.alive(id) && player.embodied() && player.seat.is_none() && player.held.is_none() && player.hit_cooldown == 0 && vec3::distance(at, sweep.nearest(at)) <= reach
    });
    for id in met {
        let from = sweep.nearest(world.entities.of::<Player>(id).character.position);
        throw(world, id, [sweep.velocity[0], sweep.velocity[1].max(0.0) + HOP, sweep.velocity[2]]);
        damage_entity(world, id, Harm::new(hurt, pilot, WEAPON_TITAN).from(from));
    }
    let animals = world.entities.ids::<(With<Transform>, With<Hurtbox>, With<Health>)>().into_iter().filter(|&id| {
        let at = world.entities.of::<Hurtbox>(id).centre(world.entities.of::<Transform>(id).position);
        !world.entities.dead(id) && vec3::distance(at, sweep.nearest(at)) <= reach
    });
    for id in animals.collect::<Vec<_>>() {
        damage_entity(world, id, Harm::new(hurt, pilot, WEAPON_TITAN));
    }
}
