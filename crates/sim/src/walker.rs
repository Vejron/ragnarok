//! How a body on foot goes through the world: it slides along walls, climbs steps and slopes, and keeps to the ground it walks down.
//! The rules are those of Rapier's `KinematicCharacterController` (Apache-2.0), cut down to what soldiers and apes use of it.
//!
//! It is one of the dearest things the server does, for every soldier on foot every tick, so it differs in how it finds things out:
//! what is near is looked up once a step (`Around`) and not for every question, and whether the body stands on the ground or the
//! floor of a building is worked out by plain geometry (`sweep::apart`), where Rapier builds the whole contact between them.

use crate::sweep::{Round, Sweep, any_of_ground, apart};
use rapier3d::parry::bounding_volume::BoundingVolume;
use rapier3d::parry::query::{DefaultQueryDispatcher, PersistentQueryDispatcher, QueryDispatcher, ShapeCastOptions};
use rapier3d::prelude::*;

/// A way shorter than this is none, metres.
const NO_WAY: f32 = 1e-5;
/// The body stands on what is within this of it past its offset, metres, if that is under it: its way out points up by `UNDER` at least.
const STANDS_WITHIN: f32 = 0.05;
const UNDER: f32 = 1e-3;
/// How many times it turns along what it meets in one step, at the most.
const TURNS: usize = 20;
/// It is pushed out of what has moved into it, in so many goes at the most and by no more than this of its height.
const PUSHES: usize = 4;
const PUSHED: f32 = 0.25;
/// How far a body is moved off what it slides along, metres, so that the next look does not begin in it.
const NUDGE: f32 = 1e-4;

/// What sort of thing a collider is on.
#[derive(Clone, Copy, PartialEq)]
enum Moves {
    Not,
    /// Pushed about by the physics: a vehicle. Nobody climbs one as a step.
    Freely,
    /// Moved by the game: a vehicle on rails, a giant's limbs. It carries whoever it touches.
    ByTheGame(RigidBodyHandle),
}

struct Near<'a> {
    collider: &'a Collider,
    aabb: Aabb,
    moves: Moves,
}

/// Everything near a body that takes a step.
pub(crate) struct Around<'a> {
    shape: &'a dyn Shape,
    /// How high the body is, metres.
    height: f32,
    /// The gap it keeps to what is round it, metres.
    offset: f32,
    bodies: &'a RigidBodySet,
    near: Vec<Near<'a>>,
}

/// What a body on its way meets: how far off, and the way out of it.
struct Met {
    far: f32,
    normal: Vector,
    moves: Moves,
}

impl<'a> Around<'a> {
    /// All that is within `reach` metres of `shape` at `at`. A step must not take it further than that.
    pub fn new(queries: &QueryPipeline<'a>, shape: &'a dyn Shape, at: Vector, reach: f32, offset: f32) -> Self {
        let aabb = shape.compute_aabb(&Pose::from_translation(at));
        let region = aabb.loosened(reach);
        let near = queries
            .bvh
            .leaves(|node| node.aabb().intersects(&region))
            .filter_map(|leaf| {
                let (collider, handle) = queries.colliders.get_unknown_gen(leaf)?;
                let parent = collider.parent();
                let moves = match parent.and_then(|parent| queries.bodies.get(parent)) {
                    Some(body) if body.is_dynamic() => Moves::Freely,
                    Some(body) if body.is_kinematic() => Moves::ByTheGame(parent?),
                    _ => Moves::Not,
                };
                queries.filter.test(queries.bodies, handle, collider).then(|| Near { collider, aabb: collider.compute_aabb(), moves })
            })
            .collect();
        Self { shape, height: aabb.extents().y, offset, bodies: queries.bodies, near }
    }

    fn aabb(&self, at: Vector) -> Aabb {
        self.shape.compute_aabb(&Pose::from_translation(at))
    }

    /// The first thing the body meets on its way from `from` along the unit `way`, within `within` metres.
    fn first(&self, from: Vector, way: Vector, within: f32, fixed_only: bool) -> Option<Met> {
        let pose = Pose::from_translation(from);
        let gone = self.aabb(from).merged(&self.aabb(from + way * within)).loosened(self.offset);
        let mut first: Option<Met> = None;
        for near in self.near.iter().filter(|near| (!fixed_only || near.moves != Moves::Freely) && near.aabb.intersects(&gone)) {
            let at = near.collider.position();
            let options = ShapeCastOptions {
                target_distance: self.offset,
                stop_at_penetration: false,
                max_time_of_impact: first.as_ref().map_or(within, |met| met.far),
                compute_impact_geometry_on_penetration: true,
            };
            let hit = Sweep.cast_shapes(&at.inv_mul(&pose), at.rotation.inverse() * way, near.collider.shape(), self.shape, options);
            if let Ok(Some(hit)) = hit
                && first.as_ref().is_none_or(|first| hit.time_of_impact < first.far)
            {
                first = Some(Met { far: hit.time_of_impact, normal: at.rotation * hit.normal1, moves: near.moves });
            }
        }
        first
    }

    /// Whether the body at `at` stands on something.
    pub fn stands(&self, at: Vector) -> bool {
        let pose = Pose::from_translation(at);
        let within = self.offset + STANDS_WITHIN;
        let aabb = self.aabb(at).loosened(within);
        self.near.iter().filter(|near| near.aabb.intersects(&aabb)).any(|near| {
            let to = near.collider.position();
            let pose = to.inv_mul(&pose);
            self.stands_on(near.collider.shape(), &pose, to.rotation.inverse() * Vector::Y, within).unwrap_or_else(|| {
                contacts(&pose.inverse(), self.shape, near.collider.shape(), within).iter().any(|contact| {
                    -contact.local_n1.y >= UNDER && contact.points.iter().any(|point| point.dist <= within)
                })
            })
        })
    }

    /// Whether the body at `pose` in the frame of `shape`, whose up is `up`, stands on it: `None` if that takes more than the ground's or
    /// a building's triangles to say, or the body has gone through one.
    fn stands_on(&self, shape: &dyn Shape, pose: &Pose, up: Vector, within: f32) -> Option<bool> {
        let round = Round::of(pose, self.shape)?;
        let reach = Vector::splat(round.radius + within);
        // Under the body only its lower end is nearest: beside it, the way out points level.
        let foot = if round.ends[0].dot(up) <= round.ends[1].dot(up) { round.ends[0] } else { round.ends[1] };
        let mut through = false;
        let mut under = |triangle: &Triangle| {
            let (ours, theirs) = apart(triangle, round.ends);
            let off = ours - theirs;
            let far = off.length();
            through |= far < 1e-3;
            far <= round.radius + within && ours == foot && off.dot(up) >= UNDER * far
        };
        let (low, high) = (round.ends[0].min(round.ends[1]) - reach, round.ends[0].max(round.ends[1]) + reach);
        let stands = if let Some(ground) = shape.as_heightfield() {
            any_of_ground(ground, low, high, &mut under)
        } else {
            let (walls, region) = (shape.as_trimesh()?, Aabb::new(low, high));
            walls.bvh().leaves(|node| node.aabb().intersects(&region)).any(|leaf| under(&walls.triangle(leaf)))
        };
        (stands || !through).then_some(stands)
    }

    /// Whether the body at `pose` in the frame of `shape` is surely clear of it.
    fn clear_of(&self, shape: &dyn Shape, pose: &Pose) -> bool {
        let Some(round) = Round::of(pose, self.shape) else { return false };
        let reach = Vector::splat(round.radius);
        let (low, high) = (round.ends[0].min(round.ends[1]) - reach, round.ends[0].max(round.ends[1]) + reach);
        let touches = |triangle: &Triangle| {
            let (ours, theirs) = apart(triangle, round.ends);
            ours.distance_squared(theirs) < round.radius * round.radius
        };
        if let Some(ground) = shape.as_heightfield() {
            !any_of_ground(ground, low, high, touches)
        } else if let Some(walls) = shape.as_trimesh() {
            let region = Aabb::new(low, high);
            !walls.bvh().leaves(|node| node.aabb().intersects(&region)).any(|leaf| touches(&walls.triangle(leaf)))
        } else {
            false
        }
    }

    /// How far the body at `at`, which goes nowhere itself, is pushed by what has moved into it.
    fn push_out(&self, at: Vector) -> Vector {
        let most = self.height * PUSHED;
        let (mut moved, mut pushed) = (Vector::ZERO, 0.0);
        for _ in 0..PUSHES {
            let aabb = self.aabb(at + moved).loosened(self.offset);
            let mut again = false;
            for near in self.near.iter().filter(|near| !near.collider.is_sensor() && near.aabb.intersects(&aabb)) {
                let (pose, to) = (Pose::from_translation(at + moved), near.collider.position());
                if self.clear_of(near.collider.shape(), &to.inv_mul(&pose)) {
                    continue;
                }
                let Ok(Some(contact)) = DefaultQueryDispatcher.contact(&pose.inv_mul(to), self.shape, near.collider.shape(), 0.0) else { continue };
                if contact.dist < -NO_WAY {
                    let push = (self.offset - contact.dist).min(most - pushed);
                    if push <= 0.0 {
                        return moved;
                    }
                    moved -= contact.normal1 * push;
                    pushed += push;
                    again = true;
                }
            }
            if !again {
                break;
            }
        }
        moved
    }

    /// What the game moves carries the body at `at` along: adds to `carried`, and changes what is `left` of its way.
    fn carry(&self, at: Vector, dt: f32, carried: &mut Vector, left: &mut Vector) {
        let within = self.offset + STANDS_WITHIN;
        let aabb = self.aabb(at).loosened(within);
        for near in self.near.iter().filter(|near| near.aabb.intersects(&aabb)) {
            let Moves::ByTheGame(body) = near.moves else { continue };
            let Some(body) = self.bodies.get(body) else { continue };
            let (before, to) = (*carried, near.collider.position());
            for contact in contacts(&Pose::from_translation(at).inv_mul(to), self.shape, near.collider.shape(), within) {
                let normal = -contact.local_n1;
                let (mut middle, mut count) = (Vector::ZERO, 0.0);
                for point in contact.points.iter().filter(|point| point.dist <= within) {
                    let point = to * point.local_p2;
                    *left += normal * (body.velocity_at_point(point).dot(normal) * dt - left.dot(normal));
                    middle += point;
                    count += 1.0;
                }
                if count > 0.0 {
                    let velocity = body.velocity_at_point(middle / count);
                    let along = (velocity - normal * velocity.dot(normal)) * dt;
                    // The one that carries it furthest does, each way by itself.
                    let further = |a: f32, b: f32| if a.abs() > b.abs() { a } else { b };
                    *carried = Vector::new(further(along.x, carried.x), further(along.y, carried.y), further(along.z, carried.z));
                }
            }
            *left += *carried - before;
        }
    }
}

/// Parry's whole contact between two shapes, `to` being where the second is from the first.
fn contacts(to: &Pose, body: &dyn Shape, other: &dyn Shape, within: f32) -> Vec<ContactManifold> {
    let mut contacts = Vec::new();
    let _ = DefaultQueryDispatcher.contact_manifolds(to, body, other, within, &mut contacts, &mut None);
    contacts
}

/// How a body goes: what it climbs, and whether it keeps to the ground.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Walker {
    /// The highest step it climbs, metres, and how much room there must be on it.
    pub step: f32,
    pub room: f32,
    /// The steepest slope it climbs, radians.
    pub climbs: f32,
    /// How far down it follows the ground it stood on, metres, if it does.
    pub snap: Option<f32>,
}

impl Walker {
    /// How far from where it starts a body that is to go along `way` may come, metres.
    pub fn reach(&self, way: Vector, height: f32) -> f32 {
        way.length() + self.step + self.room + self.snap.unwrap_or(0.0) + height * PUSHED + 0.1
    }

    /// How far a body at `start` comes that is to go along `way` this tick.
    pub fn go(&self, around: &Around, start: Vector, way: Vector, dt: f32) -> Vector {
        let mut moved = if way.length() > NO_WAY { Vector::ZERO } else { around.push_out(start) };
        let stood = self.snap.is_some() && around.stands(start + moved);
        let (mut left, mut carried) = (way, Vector::ZERO);
        for _ in 0..TURNS {
            let length = left.length();
            if length <= NO_WAY {
                break;
            }
            let ahead = left / length;
            let Some(met) = around.first(start + moved, ahead, length, false) else {
                moved += left;
                break;
            };
            moved += ahead * met.far;
            left -= ahead * met.far;
            let up = Vector::Y.angle_between(met.normal);
            let wall = up >= self.climbs && met.normal.y >= 0.0;
            let stepped = if wall { self.stepped(around, start + moved, &met, left) } else { None };
            match stepped {
                Some((step, rest)) => (moved, left) = (moved + step, rest),
                None => left = along(&met, wall, up <= self.climbs, way, left),
            }
            around.carry(start + moved, dt, &mut carried, &mut left);
        }
        if let Some(snap) = self.snap.filter(|_| stood && moved.y <= 0.0)
            && let Some(met) = around.first(start + moved, -Vector::Y, snap, false)
        {
            moved.y -= met.far;
        }
        moved
    }

    /// How a body at `at` with `left` to go steps up on the wall it has `met`, and what is left of its way then, if that is a step and
    /// there is room for it there.
    fn stepped(&self, around: &Around, at: Vector, met: &Met, left: Vector) -> Option<(Vector, Vector)> {
        if met.moves == Moves::Freely {
            return None;
        }
        let (room, high) = (self.room + around.offset, self.step + around.offset);
        let ahead = Vector::new(left.x, 0.0, left.z).try_normalize()?;
        let over = at + Vector::Y * high;
        if around.first(at, Vector::Y, high, true).is_some() || around.first(over, ahead, room, true).is_some() {
            return None;
        }
        let top = around.first(over + ahead * room, -Vector::Y, high, true);
        if let Some(top) = &top {
            // Not onto a ramp that is too steep for it.
            let level = Vector::new(left.x, 0.0, left.z);
            let on = [level, left - level].map(|part| part + top.normal * ((-part).dot(top.normal).max(0.0) * (1.0 + 1e-5)));
            if (on[0] + on[1]).y >= 0.0 && Vector::Y.angle_between(top.normal) > self.climbs {
                return None;
            }
        }
        let step = Vector::Y * (high - top.map_or(high, |top| top.far));
        let left = left - step;
        let on = ahead * ahead.dot(left).min(room);
        Some((step + on, left - on))
    }
}

/// What is left of its way for a body that was to go along `way` and has met something: along it, up it if it is no `wall` and down it only
/// if it `holds` nobody.
fn along(met: &Met, wall: bool, holds: bool, way: Vector, left: Vector) -> Vector {
    let normal = met.normal;
    let level = normal.cross(Vector::Y).try_normalize().unwrap_or(Vector::ZERO);
    // What of a way goes off it, level along it, and up or down along it.
    let parts = |way: Vector| {
        let out = way.dot(normal);
        let off = normal * out.max(0.0);
        let on = way - normal * out;
        let across = level * on.dot(level);
        (off, across, on - across)
    };
    let (_, _, wanted) = parts(Vector::new(way.x, 0.0, way.z));
    let (off, across, rising) = parts(left);
    let climbs = wall && rising.y > 0.0 && way.y <= 0.0;
    let slips = holds && rising.y < 0.0 && wanted.y >= 0.0;
    let on = if climbs || slips { off + across } else { off + across + rising };
    on + normal * NUDGE
}

#[cfg(test)]
mod tests;
