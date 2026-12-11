//! Harm as the player meets it (QUEST.md's "Being hit, blood and dying"): what is laid over their
//! view when they are hit, bleed, die and fly as a ghost, how hard their hands are shaken, the
//! blood thrown from anyone struck and the stains it leaves, and a ghost's smoke.

use anyhow::Result;
use client_core::Client;
use client_core::feedback::{Feedback, beat_heard, heartbeat};
use shared::consts::{GHOST_BLOCK_NONE, PLAYER_MAX_HP};
use shared::protocol::{DEATH_BLAST, DEATH_BODY, DEATH_OVERKILL, FLAG_DEAD, HIT_DEALT, HIT_KILL, Hit, Kill};
use shared::quant::from_mrad;
use shared::replicated::Replicated;
use std::collections::{HashMap, HashSet, VecDeque};
use std::f32::consts::TAU;
use vkengine::arena::Vertex;
use vkengine::effects;
use vkengine::engine::{Body, Finish, Engine, MeshData, Overlay, ShapeId};
use vkengine::particles::{Particle, Pool, Shape};

/// How long one's own blood stays in the view after a hit, seconds.
const OWN_BLOOD: f64 = 4.0;
/// How long the dark takes to close in on the dead, and a ghost's veil to come and go, seconds.
const WASH_IN: f32 = 0.8;
/// The most stains kept: the oldest gives way.
const STAINS: usize = 160;
/// How long a stain is wet, and how long it lies before it is gone, seconds.
const STAIN_WET: f64 = 25.0;
const STAIN_LIFE: f64 = 120.0;
/// How far over the ground a stain lies, metres, so that it does not flicker in it.
const STAIN_LIFT: f64 = 0.03;
/// The colours of a stain wet and dried, sRGB.
const WET: [u8; 4] = [0x7a, 0x05, 0x05, 0xff];
const DRIED: [u8; 4] = [0x3a, 0x12, 0x0c, 0xff];
/// How high over a soldier's place their chest is, metres: where blood leaves one struck by
/// something that did not say where.
const CHEST: f64 = 0.3;

/// The longest a dead body's pool waits for it to come to rest, seconds.
const POOL_AFTER: f32 = 4.0;
/// How many puffs of smoke a ghost gives off a second.
const GHOST_PUFFS: f32 = 14.0;
/// How strongly and for how long, seconds, the hands are shaken by the hardest hit taken, by a shot
/// of one's own that landed, and by one that killed.
const SHAKE: (f32, f32) = (1.0, 0.18);
const TICK: (f32, f32) = (0.25, 0.03);
const KILL_TICK: (f32, f32) = (0.7, 0.09);

/// Blood lying on the ground.
struct Stain {
    position: [f64; 3],
    size: f32,
    turn: f32,
    born: f64,
}

/// What the hands should feel: how strongly, 0 to 1, and for how long, seconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shake {
    pub amplitude: f32,
    pub seconds: f32,
    /// Both hands, as a hit taken is felt; a shot of one's own that landed is felt in the firing hand.
    pub both: bool,
}

pub struct Harm {
    pub feedback: Feedback,
    /// The hits each soldier in sight had taken when last seen, and whether they were dead.
    seen: HashMap<u32, (Option<u8>, bool)>,
    /// The soldiers given to `soldier` this frame.
    sighted: HashSet<u32>,
    /// How those the server said were killed died (`DEATH_*`), until their bodies are seen dead.
    styles: HashMap<u32, u8>,
    /// The dead whose pool is still to spread, once their body comes to rest, and seconds since they died.
    pooling: HashMap<u32, f32>,
    stains: VecDeque<Stain>,
    wet: ShapeId,
    dried: ShapeId,
    /// The hits the player's own soldier had taken when last looked at, and when the last one was.
    own_struck: Option<u8>,
    own_bled: f64,
    /// How far the dark of the dead and the ghost's veil have come, 0 to 1.
    wash: f32,
    veil: f32,
    /// When the heartbeat was last listened for, seconds.
    listened: f64,
}

/// A blot of `colour` lying flat, reaching about 1 m from its middle: ragged, as a splash is.
fn blot(colour: [u8; 4]) -> MeshData {
    const POINTS: u32 = 14;
    let mut data = MeshData { centre: [0.0; 3], radius: 1.0, ..MeshData::default() };
    let up = [0, 127, 0, 0];
    data.vertices.push(Vertex { position: [0.0; 3], normal: up, colour, extra: [0; 4] });
    for k in 0..POINTS {
        let angle = k as f32 / POINTS as f32 * TAU;
        // Lobes of three sizes round the rim.
        let reach = 0.62 + 0.2 * (angle * 3.0).sin() + 0.14 * (angle * 5.0 + 1.3).cos();
        data.vertices.push(Vertex { position: [angle.cos() * reach, 0.0, angle.sin() * reach], normal: up, colour, extra: [0; 4] });
    }
    for k in 0..POINTS {
        data.indices.extend([0, 1 + (k + 1) % POINTS, 1 + k]);
    }
    data
}

/// The unit vector a harm from the bearing `yaw` goes on along (0 faces -Z, + turns left; the
/// bearing is where it came from).
fn onward(yaw: f32) -> [f32; 3] {
    [yaw.sin(), 0.0, yaw.cos()]
}

impl Harm {
    pub fn new(engine: &mut Engine) -> Result<Self> {
        Ok(Self {
            feedback: Feedback::default(),
            seen: HashMap::new(),
            sighted: HashSet::new(),
            styles: HashMap::new(),
            pooling: HashMap::new(),
            stains: VecDeque::new(),
            wet: engine.add_shape(&blot(WET))?,
            dried: engine.add_shape(&blot(DRIED))?,
            own_struck: None,
            own_bled: f64::NEG_INFINITY,
            wash: 0.0,
            veil: 0.0,
            listened: 0.0,
        })
    }

    /// The server told the player of a hit they dealt or took, at `now`, seconds. Returns what
    /// their hands should feel of it.
    pub fn hit(&mut self, hit: &Hit, now: f64) -> Shake {
        let taken = self.feedback.receive(hit, now);
        if hit.role == HIT_DEALT {
            let (amplitude, seconds) = if hit.kind == HIT_KILL { KILL_TICK } else { TICK };
            Shake { amplitude, seconds, both: false }
        } else {
            Shake { amplitude: SHAKE.0 * taken.max(0.3), seconds: SHAKE.1 * (0.5 + taken), both: true }
        }
    }

    /// The server said someone was killed: how is kept until their body is seen to drop.
    pub fn killed(&mut self, kill: &Kill) {
        self.styles.insert(kill.victim, kill.style);
    }

    /// A stain of blood `size` metres across on the ground at `position`, turned `turn` radians,
    /// laid at `now`, seconds.
    pub fn stain(&mut self, position: [f64; 3], size: f32, turn: f32, now: f64) {
        if self.stains.len() == STAINS {
            self.stains.pop_front();
        }
        self.stains.push_back(Stain { position: [position[0], position[1] + STAIN_LIFT, position[2]], size, turn, born: now });
    }

    /// A soldier in sight, each frame of `seconds`: `at` is where they are drawn from, `wound` where
    /// on their posed body their last hit was (`gibs::wound`), if the pose says, `still` whether
    /// their body is at rest (a ragdoll still falling is not), and `ground` the height of the ground
    /// under them, metres. A hit they took since the last frame throws their blood from the wound on
    /// the way it was going and stains the ground past them; dying throws more for the deaths that
    /// tear a body apart, and leaves a pool where the body comes to rest.
    pub fn soldier(&mut self, id: u32, entity: &Replicated, (at, wound, still): ([f64; 3], Option<[f64; 3]>, bool), (ground, seconds): (f64, f32), now: f64, pool: &mut Pool) {
        let count = entity.struck.as_ref().map(|struck| struck.count);
        let dead = entity.flags.as_ref().is_some_and(|flags| flags.flags & FLAG_DEAD != 0);
        self.sighted.insert(id);
        let Some((had, was_dead)) = self.seen.insert(id, (count, dead)) else { return };
        if let Some(struck) = entity.struck.as_ref().filter(|_| count != had) {
            let along = onward(from_mrad(struck.yaw));
            let from = wound.unwrap_or([at[0], at[1] + CHEST, at[2]]);
            let amount = f32::from(struck.amount) / 40.0;
            effects::blood(pool, from, along, amount, ground);
            let reach = f64::from(pool.roll(0.5, 1.4));
            self.stain([at[0] + f64::from(along[0]) * reach, ground, at[2] + f64::from(along[2]) * reach], pool.roll(0.12, 0.2) + 0.15 * amount.min(1.5), pool.roll(0.0, TAU), now);
        }
        if !dead {
            self.pooling.remove(&id);
        } else if let Some(since) = self.pooling.get_mut(&id) {
            *since += seconds;
            if still || *since >= POOL_AFTER {
                self.pooling.remove(&id);
                self.stain([at[0], ground, at[2]], 0.55, pool.roll(0.0, TAU), now);
            }
        }
        if dead && !was_dead {
            let style = self.styles.remove(&id).unwrap_or(DEATH_BODY);
            self.pooling.insert(id, 0.0);
            if matches!(style, DEATH_BLAST | DEATH_OVERKILL) {
                for _ in 0..3 {
                    let heading = pool.roll(0.0, TAU);
                    effects::blood(pool, [at[0], at[1] + CHEST, at[2]], [heading.cos() * 0.6, 0.6, heading.sin() * 0.6], 1.5, ground);
                    let reach = f64::from(pool.roll(0.6, 2.2));
                    self.stain([at[0] + f64::from(heading.cos()) * reach, ground, at[2] + f64::from(heading.sin()) * reach], pool.roll(0.2, 0.4), heading, now);
                }
            }
        }
    }

    /// A ghost at `at`, each frame of `seconds`: the smoke it is seen as, thicker as it takes shape.
    pub fn ghost(&self, at: [f64; 3], forming: bool, seconds: f32, pool: &mut Pool) {
        let rate = if forming { GHOST_PUFFS * 2.0 } else { GHOST_PUFFS };
        if pool.roll(0.0, 1.0) > rate * seconds {
            return;
        }
        let heading = pool.roll(0.0, TAU);
        let born = Particle {
            position: [at[0] + f64::from(heading.cos() * pool.roll(0.0, 0.25)), at[1] + f64::from(pool.roll(-0.6, 0.5)), at[2] + f64::from(heading.sin() * pool.roll(0.0, 0.25))],
            velocity: [heading.cos() * 0.15, pool.roll(0.1, 0.5), heading.sin() * 0.15],
            life: pool.roll(0.8, 1.5),
            size: [0.25, pool.roll(0.6, 0.9)],
            colour: if forming { 0x18161c } else { 0x5c6470 },
            colour_end: 0x2a2c34,
            alpha: if forming { 0.7 } else { 0.4 },
            hold: true,
            shape: Shape::Puff,
            spin: pool.roll(-1.0, 1.0),
            drag: 1.0,
            turbulence: 0.5,
            ..Particle::PLAIN
        };
        pool.spawn(&born);
    }

    /// Forgets the soldiers no longer in sight, so that one who comes back is not taken for struck.
    /// Called once a frame, after every soldier in sight was given to `soldier`.
    pub fn keep(&mut self) {
        let sighted = std::mem::take(&mut self.sighted);
        self.seen.retain(|id, _| sighted.contains(id));
        self.pooling.retain(|id, _| sighted.contains(id));
    }

    /// The stains still lying at `now`, added to the frame's `bodies`.
    pub fn draw(&mut self, now: f64, bodies: &mut Vec<Body>) {
        while self.stains.front().is_some_and(|stain| now - stain.born > STAIN_LIFE) {
            self.stains.pop_front();
        }
        for stain in &self.stains {
            let age = now - stain.born;
            // It spreads in its first moments, and shrinks away at the end.
            let size = stain.size * ((age / 0.4).min(1.0) as f32 * 0.5 + 0.5) * ((STAIN_LIFE - age) / 10.0).min(1.0) as f32;
            bodies.push(Body { shape: if age < STAIN_WET { self.wet } else { self.dried }, position: stain.position, orientation: [0.0, (stain.turn * 0.5).sin(), 0.0, (stain.turn * 0.5).cos()], scale: size, glow: 0.0, finish: Finish::PLAIN });
        }
    }

    /// How loud a heartbeat that began since this was last asked is heard, 0 to 1, in time with
    /// the one laid over the view; `None` if none began, or the soldier is dead or a ghost.
    pub fn beat(&mut self, client: &Client, now: f64) -> Option<f32> {
        let before = std::mem::replace(&mut self.listened, now);
        let hp = client.vitals()?.hp;
        if client.dead() || client.ghost() {
            return None;
        }
        beat_heard(hp, before, now)
    }

    /// What is laid over the player's view at `now`, `seconds` after the frame before, with their
    /// head looking along `yaw` (0 faces -Z, + turns left).
    pub fn overlay(&mut self, client: &Client, now: f64, seconds: f32, yaw: f32) -> Overlay {
        let dead = client.dead();
        let ghost = client.ghost();
        self.feedback.alive_or_dead(dead || ghost, now);
        let vitals = client.vitals();
        let hp = vitals.map_or(PLAYER_MAX_HP, |vitals| vitals.hp);
        // One's own blood in the view for a while after each hit that drew it.
        let struck = client.own.as_ref().and_then(|own| own.struck.as_ref()).map(|struck| struck.count);
        if struck != self.own_struck {
            if struck.is_some() && self.own_struck.is_some() || struck.is_some_and(|count| count > 0) {
                self.own_bled = now;
            }
            self.own_struck = struck;
        }
        let towards = |value: &mut f32, target: f32| *value += (target - *value).clamp(-seconds / WASH_IN, seconds / WASH_IN);
        towards(&mut self.wash, if dead { 1.0 } else { 0.0 });
        towards(&mut self.veil, if ghost { 1.0 } else { 0.0 });
        let view = self.feedback.view(now, yaw);
        let mut overlay = Overlay {
            hurt: view.vignette.max(if dead || ghost { 0.0 } else { heartbeat(hp, now) }),
            blood: if dead || ghost { 0.0 } else { (1.0 - (now - self.own_bled) / OWN_BLOOD).clamp(0.0, 1.0) as f32 },
            wash: self.wash,
            ghost: self.veil,
            blocked: if ghost && vitals.is_some_and(|vitals| vitals.block != GHOST_BLOCK_NONE) { 1.0 } else { 0.0 },
            marker: view.marker.map_or(0.0, |marker| 1.0 - marker.progress * marker.progress),
            kill: view.marker.is_some_and(|marker| marker.kill),
            count: if dead { self.feedback.rising_in(now).map(|left| left.min(9) as u8) } else { None },
            ..Overlay::default()
        };
        for (slot, arc) in overlay.arcs.iter_mut().zip(&view.arcs) {
            *slot = [arc.angle, arc.alpha];
        }
        overlay
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_harm_from_the_north_goes_on_south_and_one_from_the_west_east() {
        // A bearing of 0 faces -Z, where it came from: it goes on along +Z.
        assert_eq!(onward(0.0), [0.0, 0.0, 1.0]);
        // A quarter turn left of -Z is -X: it goes on along +X.
        let east = onward(std::f32::consts::FRAC_PI_2);
        assert!((east[0] - 1.0).abs() < 1e-6 && east[2].abs() < 1e-6);
    }

    #[test]
    fn a_blot_lies_flat_within_a_metre_and_faces_up() {
        let blot = blot(WET);
        assert!(blot.vertices.iter().all(|vertex| vertex.position[1] == 0.0 && vertex.position[0].hypot(vertex.position[2]) <= 1.0));
        // Each face's winding turns about +y, so it is seen from above.
        for face in blot.indices.chunks(3) {
            let [a, b, c] = [face[0], face[1], face[2]].map(|index| blot.vertices[index as usize].position);
            let up = (b[2] - a[2]) * (c[0] - a[0]) - (b[0] - a[0]) * (c[2] - a[2]);
            assert!(up > 0.0);
        }
    }
}
