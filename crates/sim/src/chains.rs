//! The chains of disc golf baskets (GAME-MODES.md#disc-golf): ropes of a soft body hanging from each basket's band
//! to its tray, pushed aside by a disc flying into them and set swinging when the server says one was
//! caught. Only the client has them, and only for show: whether a disc is caught is the server's
//! (`shared::disc_golf::chains_meet`).
//!
//! They live in a small Rapier world of their own, as the ragdolls do (`crate::ragdoll`), stepped once
//! a frame at a steady `TICK_DT`. There is no scenery in it: a basket's chains meet only the disc, a
//! ball moved to where the client draws it. Chains at rest fall asleep and cost nothing.

use rapier3d::prelude::*;
use shared::consts::{BASKET_CHAINS_FOOT, BASKET_CHAINS_RADIUS, BASKET_CHAINS_TOP, BASKET_TRAY, DISC_RADIUS, TICK_DT};
use std::collections::BTreeMap;

/// The chains of a basket, each a rope of this many points from the band down to the tray.
pub const CHAIN_ROPES: usize = 12;
pub const CHAIN_POINTS: usize = 6;
/// Floats in a basket's points (`Chains::points`): x, y, z of each point, rope by rope from the top.
pub const CHAIN_FLOATS: usize = CHAIN_ROPES * CHAIN_POINTS * 3;

/// How far above the tray's floor the chains are gathered round the pole, metres.
const FOOT_ABOVE: f32 = 0.05;
/// How much longer a chain is than the straight line between its ends: the slack it hangs with.
const SLACK: f32 = 0.06;
/// A chain's thickness as the disc meets it, metres, and the weight of each of its points, kilograms.
const THICKNESS: f32 = 0.012;
const POINT_MASS: f32 = 0.05;
/// How quickly swinging chains lose their speed, per second.
const DAMPING: f32 = 0.9;
/// The pull of the earth on the chains, m/s²: the real one, not the game's heavier one for soldiers,
/// so they swing as chains do.
const CHAIN_GRAVITY: f32 = 9.81;
/// Of a caught disc's velocity, what the chains near it are given.
const KICK: f32 = 0.35;
/// How far from where the disc met them (metres) chains are still kicked.
const KICK_REACH: f32 = 0.4;
/// Steps owed at most after a long frame.
const MAX_SUBSTEPS: u32 = 3;
/// Slower than this (m/s) everywhere, for `STILL_FOR` seconds, a basket's chains have come to rest.
const STILL_SPEED: f32 = 0.03;
const STILL_FOR: f32 = 0.5;

struct Hung {
    body: SoftBodyHandle,
    foot: [f32; 3],
    /// Seconds its chains have hung all but still.
    still: f32,
    asleep: bool,
}

pub struct Chains {
    bodies: RigidBodySet,
    colliders: ColliderSet,
    joints: ImpulseJointSet,
    multibody: MultibodyJointSet,
    soft: SoftBodySet,
    islands: IslandManager,
    broad_phase: DefaultBroadPhase,
    narrow_phase: NarrowPhase,
    pipeline: PhysicsPipeline,
    ccd: CCDSolver,
    parameters: IntegrationParameters,
    hung: BTreeMap<u32, Hung>,
    /// The disc among the chains, if one is.
    striker: Option<RigidBodyHandle>,
    /// Time not yet stepped, seconds.
    owed: f32,
}

impl Default for Chains {
    fn default() -> Self {
        Self::new()
    }
}

/// Where the points of the chains of a basket standing on `foot` hang at rest, as `Chains::points`
/// gives them: what is drawn for a basket whose chains are not simulated.
pub fn layout(foot: [f32; 3]) -> Vec<f32> {
    let mut out = Vec::with_capacity(CHAIN_FLOATS);
    for rope in 0..CHAIN_ROPES {
        let angle = rope as f32 / CHAIN_ROPES as f32 * std::f32::consts::TAU;
        let (sin, cos) = angle.sin_cos();
        for point in 0..CHAIN_POINTS {
            let t = point as f32 / (CHAIN_POINTS - 1) as f32;
            // Straight from the band's rim to the pole, and sagging outwards and down between.
            let sag = (t * std::f32::consts::PI).sin() * SLACK;
            let radius = BASKET_CHAINS_RADIUS + (BASKET_CHAINS_FOOT - BASKET_CHAINS_RADIUS) * t + sag * 0.6;
            let height = BASKET_CHAINS_TOP + (BASKET_TRAY + FOOT_ABOVE - BASKET_CHAINS_TOP) * t - sag;
            out.extend([foot[0] + cos * radius, foot[1] + height, foot[2] + sin * radius]);
        }
    }
    out
}

impl Chains {
    pub fn new() -> Self {
        Self {
            bodies: RigidBodySet::new(),
            colliders: ColliderSet::new(),
            joints: ImpulseJointSet::new(),
            multibody: MultibodyJointSet::new(),
            soft: SoftBodySet::new(),
            islands: IslandManager::new(),
            broad_phase: DefaultBroadPhase::new(),
            narrow_phase: NarrowPhase::new(),
            pipeline: PhysicsPipeline::new(),
            ccd: CCDSolver::new(),
            parameters: IntegrationParameters { dt: TICK_DT, ..Default::default() },
            hung: BTreeMap::new(),
            striker: None,
            owed: 0.0,
        }
    }

    /// How many baskets' chains are hung.
    pub fn len(&self) -> usize {
        self.hung.len()
    }

    pub fn is_empty(&self) -> bool {
        self.hung.is_empty()
    }

    /// Hangs the chains of basket `key`, standing on `foot`, at rest (replacing any it had).
    pub fn spawn(&mut self, key: u32, foot: [f32; 3]) {
        self.remove(key);
        let points = layout(foot);
        let positions: Vec<Vector> = points.chunks_exact(3).map(|p| Vector::new(p[0], p[1], p[2])).collect();
        let index = |rope: usize, point: usize| (rope * CHAIN_POINTS + point) as u32;
        let edges: Vec<[u32; 2]> = (0..CHAIN_ROPES).flat_map(|rope| (0..CHAIN_POINTS - 1).map(move |point| [index(rope, point), index(rope, point + 1)])).collect();
        // Each chain is fixed to the band at its top and gathered at the pole at its foot.
        let pinned: Vec<u32> = (0..CHAIN_ROPES).flat_map(|rope| [index(rope, 0), index(rope, CHAIN_POINTS - 1)]).collect();
        let builder = SoftBodyBuilder::new(positions).wire(edges.clone()).edges(edges).tension_only().pinned_particles(pinned).particle_radius(THICKNESS).particle_mass(POINT_MASS).linear_damping(DAMPING).can_sleep(false);
        let body = self.soft.insert(builder, &mut self.bodies, &mut self.colliders);
        self.hung.insert(key, Hung { body, foot, still: 0.0, asleep: false });
    }

    /// Takes down the chains of basket `key`.
    pub fn remove(&mut self, key: u32) {
        if let Some(hung) = self.hung.remove(&key) {
            self.soft.remove(hung.body, &mut self.islands, &mut self.bodies, &mut self.colliders, &mut self.joints, &mut self.multibody);
        }
    }

    /// Where the disc among the chains is now, or `None` once none is: the chains it reaches are pushed
    /// aside, and woken.
    pub fn strike(&mut self, at: Option<[f32; 3]>) {
        match (at, self.striker) {
            (Some([x, y, z]), Some(handle)) => {
                if let Some(body) = self.bodies.get_mut(handle) {
                    body.set_next_kinematic_translation(Vector::new(x, y, z));
                }
            }
            (Some([x, y, z]), None) => {
                let body = self.bodies.insert(RigidBodyBuilder::kinematic_position_based().translation(Vector::new(x, y, z)));
                self.colliders.insert_with_parent(ColliderBuilder::ball(DISC_RADIUS).friction(0.2), body, &mut self.bodies);
                self.striker = Some(body);
            }
            (None, Some(handle)) => {
                self.bodies.remove(handle, &mut self.islands, &mut self.colliders, &mut self.joints, &mut self.multibody, &mut self.soft, true);
                self.striker = None;
            }
            (None, None) => {}
        }
        if let Some([x, _, z]) = at {
            for hung in self.hung.values_mut() {
                if (hung.foot[0] - x).hypot(hung.foot[2] - z) < 1.0 {
                    (hung.asleep, hung.still) = (false, 0.0);
                }
            }
        }
    }

    /// A disc flying along `velocity` (m/s) met the chains of basket `key` at `at`: they swing away from it.
    pub fn kick(&mut self, key: u32, at: [f32; 3], velocity: [f32; 3]) {
        let Some(hung) = self.hung.get_mut(&key) else { return };
        let Some(body) = self.soft.get_mut(hung.body) else { return };
        // An impulse is divided by a point's mass: this gives each point near `at` a share of the disc's velocity.
        let impulse = Vector::new(velocity[0], velocity[1], velocity[2]) * (KICK * POINT_MASS);
        body.apply_impulse_at_point(impulse, Vector::new(at[0], at[1], at[2]), KICK_REACH, true);
        (hung.asleep, hung.still) = (false, 0.0);
    }

    /// Whether the chains of basket `key` hang still (or are not hung at all): nothing to draw anew.
    pub fn asleep(&self, key: u32) -> bool {
        self.hung.get(&key).is_none_or(|hung| hung.asleep)
    }

    /// Runs the chains on by `dt` seconds, in steady `TICK_DT` steps. Says whether any are moving.
    pub fn step(&mut self, dt: f32) -> bool {
        if self.striker.is_none() && self.hung.values().all(|hung| hung.asleep) {
            self.owed = 0.0;
            return false;
        }
        self.owed = (self.owed + dt).min(TICK_DT * MAX_SUBSTEPS as f32);
        while self.owed >= TICK_DT {
            self.owed -= TICK_DT;
            for hung in self.hung.values() {
                // Chains hanging still are left out of the step, and put back in when they are woken.
                if let Some(body) = self.soft.get_mut(hung.body)
                    && body.is_enabled() == hung.asleep
                {
                    body.set_enabled(!hung.asleep);
                }
            }
            self.pipeline.step(
                Vector::new(0.0, -CHAIN_GRAVITY, 0.0),
                &self.parameters,
                &mut self.islands,
                &mut self.broad_phase,
                &mut self.narrow_phase,
                &mut self.bodies,
                &mut self.colliders,
                &mut self.joints,
                &mut self.multibody,
                &mut self.soft,
                &mut self.ccd,
                &(),
                &(),
            );
            self.watch_rest();
        }
        self.hung.values().any(|hung| !hung.asleep)
    }

    /// Puts to sleep the chains that have hung still for a while, and hangs again any that have gone
    /// wrong (a point flung out of the basket, or lost to bad arithmetic).
    fn watch_rest(&mut self) {
        let mut wrong = Vec::new();
        for (key, hung) in &mut self.hung {
            if hung.asleep {
                continue;
            }
            let Some(body) = self.soft.get(hung.body) else { continue };
            let centre = Vector::new(hung.foot[0], hung.foot[1] + BASKET_TRAY, hung.foot[2]);
            if body.particle_positions().any(|p| !p.is_finite() || (p - centre).length() > 2.0) {
                wrong.push((*key, hung.foot));
                continue;
            }
            let fastest = body.particle_velocities().map(|v| v.length()).fold(0.0, f32::max);
            hung.still = if fastest < STILL_SPEED { hung.still + TICK_DT } else { 0.0 };
            hung.asleep = hung.still >= STILL_FOR;
        }
        for (key, foot) in wrong {
            self.spawn(key, foot);
        }
    }

    /// Writes where the points of basket `key`'s chains are into `out` (`CHAIN_FLOATS` of them). False,
    /// with `out` untouched, when it has none hung or `out` is too short.
    pub fn points(&self, key: u32, out: &mut [f32]) -> bool {
        let Some(body) = self.hung.get(&key).and_then(|hung| self.soft.get(hung.body)) else { return false };
        if out.len() < CHAIN_FLOATS || body.num_particles() * 3 != CHAIN_FLOATS {
            return false;
        }
        for (slot, p) in out.chunks_exact_mut(3).zip(body.particle_positions()) {
            slot.copy_from_slice(&[p.x, p.y, p.z]);
        }
        true
    }
}

#[cfg(test)]
mod tests;
