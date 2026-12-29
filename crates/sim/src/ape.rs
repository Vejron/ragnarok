//! An ape (APE.md): a soldier that moves by its hands alone. Each hand is a small ball that cannot
//! pass through the world. A hand on something stays where it is, and the body is moved instead, so
//! pushing down on the ground lifts the ape and pulling a hand back along it sends the ape forward.
//! When the last hand lets go the ape flies on with the speed its arms gave it.

use crate::{Ape, Character, Physics};
use rapier3d::parry::query::ShapeCastOptions;
use rapier3d::prelude::*;
use shared::ape::{hands, velocity_after};
use shared::consts::*;
use shared::movement::{decay_knock, fall_share};
use shared::protocol::InputFrame;

/// Where an ape's hands hang before the first input says where they are, metres from the middle of
/// its capsule: at its sides.
const REST: [[f32; 3]; 2] = [[-0.35, -0.2, 0.0], [0.35, -0.2, 0.0]];

impl Character {
    /// Makes an ape a soldier again where it is, its feet where they were, whether or not there is
    /// room to stand: what deep water, death and a seat do.
    pub fn end_ape(&mut self) {
        if self.ape.take().is_some() {
            self.position[1] += STAND_CENTRE - APE_CENTRE;
        }
    }
}

impl Physics {
    /// Puts an ape on its hands: its feet where they were and its hands where `input` has them.
    /// Lying down, under a canopy, swimming or as a ghost it stays as it is (`false`).
    pub fn become_ape(&self, character: &mut Character, input: &InputFrame) -> bool {
        if character.ape.is_some() || character.prone || character.chute || character.swimming || character.ghost {
            return false;
        }
        // The ape's capsule is the smaller one and stands on the same spot, so it fits wherever the soldier did.
        character.position[1] -= STAND_CENTRE - APE_CENTRE;
        character.ape = Some(Ape { reach: input.hands.map_or(REST, hands), touching: 0 });
        character.skis = false;
        character.ski_strain = 0;
        character.down = 0;
        true
    }

    /// How deep the water is over an ape's feet, metres, or `None` where it is dry.
    pub(crate) fn water_over_ape(&self, character: &Character) -> Option<f32> {
        self.surface_at(character.position).map(|surface| surface.height - (character.position[1] - APE_CENTRE))
    }

    /// One tick of an ape. Its velocity is `knock` and `vy`. Gravity pulls it, each hand goes where
    /// `input` asks unless something is in the way, a hand on something holds the body to it, and
    /// the body, a capsule, is moved through the world by what is left.
    ///
    /// Knocked down (`Character::down`), it is limp: its hands hang at its sides and hold nothing,
    /// it flies as it was thrown and slides to a stop as a soldier does, and the knockdown wears off
    /// on the ground (SOLDIER.md#knockdown).
    ///
    /// Returns what landing this tick takes of its health, 0 to 1 (`fall_share`), on its body or on an open hand
    /// put down under it. A hand that grips saves it.
    pub(crate) fn swing(&self, character: &mut Character, input: &InputFrame, dt: f32) -> f32 {
        let Some(ape) = character.ape else { return 0.0 };
        if character.down > 0 {
            return self.tumble(character, dt);
        }
        let aloft = !character.grounded && ape.touching == 0;
        // A hand goes no faster than `APE_HAND_SPEED` from where it was.
        let wanted = input.hands.map_or(ape.reach, hands);
        let asked: [Vector; 2] = std::array::from_fn(|hand| {
            let was = Vector::from(ape.reach[hand]);
            was + (Vector::from(wanted[hand]) - was).clamp_length_max(APE_HAND_SPEED * dt)
        });
        let velocity = [character.knock[0], character.vy, character.knock[1]];
        let fall = Vector::new(velocity[0], velocity[1] - APE_GRAVITY * dt, velocity[2]) * dt;
        let start = Vector::from(character.position);
        let queries = self.broad_phase.as_query_pipeline(&crate::sweep::Sweep, &self.bodies, &self.colliders, QueryFilter::default());
        let ball = Ball::new(APE_HAND_RADIUS);
        let grips = [BUTTON_GRAB_LEFT, BUTTON_GRAB_RIGHT].map(|button| input.buttons & button != 0);

        // Where each hand ends up if the body only falls, and how far the body must be moved for a
        // hand that met something, or held on, to be where the player has it.
        let mut at = [Vector::ZERO; 2];
        let mut held = [false; 2];
        let mut pushes = [Vector::ZERO; 2];
        let mut landed = false;
        for hand in 0..2 {
            let last = start + Vector::from(ape.reach[hand]);
            let target = start + fall + asked[hand];
            let was = ape.touching & (1 << hand) != 0;
            (at[hand], held[hand]) = hold(&queries, &ball, last, target, was, grips[hand]);
            pushes[hand] = at[hand] - target;
            landed |= aloft && held[hand] && !grips[hand] && surface_normal(&queries, at[hand]).is_some_and(|normal| normal.y > LANDS_ON);
        }
        // Two hands holding share the body between them.
        let push = if held[0] && held[1] { (pushes[0] + pushes[1]) * 0.5 } else { pushes[0] + pushes[1] };
        let desired = fall + push;

        // Along the ground and up or down are separate passes, as the soldier's are.
        let shape = self.ape_shape.shape();
        let horizontal = self.controller.move_shape(dt, &queries, shape, &Pose::from_translation(start), Vector::new(desired.x, 0.0, desired.z), |_| {});
        let middle = start + horizontal.translation;
        let vertical = self.controller.move_shape(dt, &queries, shape, &Pose::from_translation(middle), Vector::new(0.0, desired.y, 0.0), |_| {});
        let end = middle + vertical.translation;
        let grounded = vertical.grounded && desired.y <= 0.0;

        // The hands again, now that the body is where it got to: a hand that holds stays put unless
        // the body could not follow it, and then it slides towards where it is asked to be, or lets
        // go when that is too far.
        let mut reach = [[0.0; 3]; 2];
        let mut touching = 0;
        for hand in 0..2 {
            let wanted = end + asked[hand];
            if held[hand] && grips[hand] {
                // A hand that grips stays where it took hold, wherever the body got to.
            } else if held[hand] {
                let gap = wanted - at[hand];
                if gap.length() > APE_UNSTICK {
                    held[hand] = false;
                    at[hand] = wanted;
                } else if gap.length() > 1e-5 {
                    at[hand] = sweep(&queries, &ball, at[hand], gap).unwrap_or(wanted);
                }
            } else {
                at[hand] = wanted;
            }
            reach[hand] = (at[hand] - end).into();
            touching |= u8::from(held[hand]) << hand;
        }

        let moved = end - start;
        let [vx, vy, vz] = velocity_after(velocity, moved.into(), touching != 0, ape.touching != 0, grounded, dt);
        character.position = end.into();
        character.knock = [vx, vz];
        character.vy = vy;
        character.grounded = grounded;
        character.yaw = shared::quant::from_mrad(input.yaw);
        character.ape = Some(Ape { reach, touching });
        character.prone = false;
        character.chute = false;
        character.swimming = false;
        character.skis = false;
        let gripping = (0..2).any(|hand| held[hand] && grips[hand]);
        let hurt = if aloft && !gripping && (landed || grounded) { fall_share(-fall.y / dt, APE_GRAVITY) } else { 0.0 };
        if hurt > 0.0 {
            self.knock_down(character, KNOCKDOWN_SETTLE_TICKS);
        }
        hurt
    }

    /// One tick of an ape knocked down: thrown by its velocity and gravity, its hands limp at its
    /// sides, sliding to a stop on the ground as a soldier knocked down does. Returns what landing takes of its health.
    fn tumble(&self, character: &mut Character, dt: f32) -> f32 {
        let was_grounded = character.grounded;
        let fall = Vector::new(character.knock[0], character.vy - APE_GRAVITY * dt, character.knock[1]) * dt;
        let start = Vector::from(character.position);
        let queries = self.broad_phase.as_query_pipeline(&crate::sweep::Sweep, &self.bodies, &self.colliders, QueryFilter::default());
        let shape = self.ape_shape.shape();
        let horizontal = self.controller.move_shape(dt, &queries, shape, &Pose::from_translation(start), Vector::new(fall.x, 0.0, fall.z), |_| {});
        let middle = start + horizontal.translation;
        let vertical = self.controller.move_shape(dt, &queries, shape, &Pose::from_translation(middle), Vector::new(0.0, fall.y, 0.0), |_| {});
        let end = middle + vertical.translation;
        let grounded = vertical.grounded && fall.y <= 0.0;
        let moved = (end - start) / dt;
        character.position = end.into();
        character.knock = decay_knock([moved.x, moved.z], grounded, false);
        character.vy = if grounded { 0.0 } else { moved.y };
        character.grounded = grounded;
        character.ape = Some(Ape { reach: REST, touching: 0 });
        character.prone = false;
        character.chute = false;
        character.swimming = false;
        character.skis = false;
        if grounded {
            character.recover();
            // It has no clip of getting up: once at rest it is back on its hands.
            if !character.lying() {
                character.down = 0;
            }
        }
        let hurt = if grounded && !was_grounded { fall_share(-fall.y / dt, APE_GRAVITY) } else { 0.0 };
        if hurt > 0.0 {
            self.knock_down(character, KNOCKDOWN_SETTLE_TICKS);
        }
        hurt
    }
}

/// How much of a surface's way out must point up for a hand to have landed on it rather than met a wall.
const LANDS_ON: f32 = 0.5;

/// Where a hand that was at `last` and is asked to be at `target` ends up, and whether it is on
/// something there. One that `was` on something stays where it is unless it is asked away from the
/// surface; a free one goes to `target`, or as far as the first thing in its way.
///
/// A hand that `grips` stays on what it was on whichever way it is asked, and a free one takes
/// hold where it is of anything within `APE_GRAB`.
fn hold(queries: &QueryPipeline, ball: &Ball, last: Vector, target: Vector, was: bool, grips: bool) -> (Vector, bool) {
    let motion = target - last;
    if grips && (was || queries.project_point(last, APE_HAND_RADIUS + APE_GRAB, true).is_some()) {
        return (last, true);
    }
    if was
        && let Some(normal) = surface_normal(queries, last)
        && motion.dot(normal) <= APE_LET_GO
    {
        return (last, true);
    }
    match sweep(queries, ball, last, motion) {
        Some(stop) => (stop, true),
        None => (target, false),
    }
}

/// The way out of the nearest surface from a hand at `point`, if one is within `APE_HOLD` of the hand.
fn surface_normal(queries: &QueryPipeline, point: Vector) -> Option<Vector> {
    let (_, nearest) = queries.project_point(point, APE_HAND_RADIUS + APE_HOLD, true)?;
    let away = point - nearest.point;
    (!nearest.is_inside && away.length() > 1e-6).then(|| away.normalize())
}

/// Where a hand moved from `from` by `motion` stops if something is in its way: `APE_SKIN` short of
/// it. A hand that starts inside something and goes deeper stays where it is.
fn sweep(queries: &QueryPipeline, ball: &Ball, from: Vector, motion: Vector) -> Option<Vector> {
    if motion.length() < 1e-6 {
        return None;
    }
    let options = ShapeCastOptions { max_time_of_impact: 1.0, target_distance: 0.0, stop_at_penetration: false, compute_impact_geometry_on_penetration: false };
    let (_, hit) = queries.cast_shape(&Pose::from_translation(from), motion, ball, options)?;
    if hit.time_of_impact <= 0.0 {
        return Some(from);
    }
    let out = if hit.normal1.dot(motion) > 0.0 { -hit.normal1 } else { hit.normal1 };
    Some(from + motion * hit.time_of_impact + out * APE_SKIN)
}

#[cfg(test)]
mod tests;
