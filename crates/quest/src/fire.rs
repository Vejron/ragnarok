//! Gunfire as it is seen: each round in flight a streak of light, a flash where it leaves, sparks
//! and dust where it strikes, rockets, shells and grenades on their way, and the fire, earth and
//! smoke of what bursts. `client_core::rounds` says where the rounds are and `client_core::others`
//! where the rest is; what is solid (a streak, a grenade) is drawn as a body, and everything else
//! is particles (`vkengine::effects`).

use anyhow::Result;
use client_core::others::InFlight;
use client_core::rounds::Rounds;
use shared::consts::{AP_BLAST_RADIUS, BOMB_RADIUS, CANNON_RADIUS, EXPLOSION_RADIUS, ROCKET_BLAST_RADIUS, WRECK_BLAST_RADIUS};
use shared::items::{DRONE_BLAST_RADIUS, GRENADE_BLAST_RADIUS, LOITER_BLAST_RADIUS};
use shared::protocol::*;
use shared::vehicles::{missile::MISSILE_BLAST_RADIUS, mortar::MORTAR_RADIUS, ship_gun::BALL_BLAST_RADIUS, titan::TITAN_ROUND_RADIUS};
use std::collections::HashMap;
use vkengine::arena::Vertex;
use vkengine::effects::{self, Blast};
use vkengine::engine::{Body, Finish, Engine, MeshData, ShapeId};
use vkengine::particles::{Particle, Pool, Shape};

/// How long a round's streak is, metres. A round is not drawn until it has flown this far, so the
/// streak never reaches back through the gun it left.
const STREAK: f32 = 2.0;
/// How thick the streak is, metres: about a pixel wide in the headset 70 m off.
const STREAK_WIDTH: f32 = 0.03;
/// How many times a rocket's or a shell's streak is a round's size.
const SHELL_STREAK: f32 = 1.5;
/// How far a grenade and a bomb reach from their middles, metres.
const GRENADE: f32 = 0.05;
const BOMB: f32 = 0.15;
/// The colour of a round's light and of iron, sRGB, and how many times over a light gives its
/// colour off.
const LIGHT: [u8; 4] = [255, 214, 120, 255];
const IRON: [u8; 4] = [40, 44, 40, 255];
const RED: [u8; 4] = [255, 70, 40, 255];
const GLOW: f32 = 4.0;
/// The blasts waiting for the picture to reach them at most, and the panes rounds have gone through.
const MOST_WAITING: usize = 64;
const MOST_PANES: usize = 128;

/// How far the blast of what went off harms, metres, as the browser's `BLAST_OF` has it, and how
/// much of each layer it has; nothing
/// for what does not burst (a round striking, a crash).
fn blast(weapon: u8) -> Option<(f32, Blast)> {
    Some(match weapon {
        WEAPON_ROCKET => (ROCKET_BLAST_RADIUS, Blast::ROCKET),
        WEAPON_GRENADE => (GRENADE_BLAST_RADIUS, Blast::GRENADE),
        WEAPON_SHELL => (EXPLOSION_RADIUS, Blast::SHELL),
        WEAPON_AP => (AP_BLAST_RADIUS, Blast::CANNON),
        WEAPON_MORTAR => (MORTAR_RADIUS, Blast::SHELL),
        WEAPON_ROTARY => (TITAN_ROUND_RADIUS, Blast::CANNON),
        WEAPON_BALL => (BALL_BLAST_RADIUS, Blast::SHELL),
        WEAPON_WRECK => (WRECK_BLAST_RADIUS, Blast::BOMB),
        WEAPON_DRONE => (DRONE_BLAST_RADIUS, Blast::GRENADE),
        WEAPON_LOITER => (LOITER_BLAST_RADIUS, Blast::ROCKET),
        WEAPON_MISSILE => (MISSILE_BLAST_RADIUS, Blast::ROCKET),
        WEAPON_AUTOCANNON => (CANNON_RADIUS, Blast::CANNON),
        WEAPON_BOMB | WEAPON_EGG => (BOMB_RADIUS, Blast::BOMB),
        _ => return None,
    })
}

/// The panes rounds went through (each the tick it is seen on, where, metres, and who fired) that
/// the picture has reached at server tick `tick`, moved to `ended`, each from where its shooter's gun
/// is drawn (`muzzles`), if it is.
fn through_glass(panes: &mut Vec<(u32, [f64; 3], u32)>, tick: f64, muzzles: &HashMap<u32, [f64; 3]>, ended: &mut Vec<Ended>) {
    panes.retain(|&(seen_on, at, shooter)| {
        if f64::from(seen_on) > tick {
            return true;
        }
        ended.push(Ended { at, from: muzzles.get(&shooter).copied(), through: true, fired: None });
        false
    });
}

/// Something of the gunfire that makes a sound, and where, metres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Heard {
    /// A round left a gun holding this `ITEM_*`.
    Shot { at: [f64; 3], item: u8 },
    /// A round struck, the ground if `soft`.
    Strike { at: [f64; 3], soft: bool },
    /// What this `WEAPON_*` fired went off.
    Blast { at: [f64; 3], weapon: u8 },
}

/// What a shot in flight is drawn as.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Seen {
    /// A streak of light behind it, this many times a round's.
    Streak(f32),
    /// A ball of iron reaching this far, metres.
    Ball(f32),
    /// A light reaching this far, metres.
    Light(f32),
}

/// How a `PROJECTILE_*` in flight is seen; nothing for those of the games (a golf ball, a disc)
/// and for a gun round, which `Rounds` flies.
fn seen(projectile: u8) -> Option<Seen> {
    Some(match projectile {
        PROJECTILE_ROCKET | PROJECTILE_TORPEDO | PROJECTILE_SHELL | PROJECTILE_HE | PROJECTILE_CANNON | PROJECTILE_CANNON_AP | PROJECTILE_ROTARY => Seen::Streak(SHELL_STREAK),
        PROJECTILE_GRENADE | PROJECTILE_SMOKE => Seen::Ball(GRENADE),
        PROJECTILE_BOMB | PROJECTILE_MORTAR | PROJECTILE_AMV_BOMB | PROJECTILE_EGG | PROJECTILE_BALL => Seen::Ball(BOMB),
        PROJECTILE_FLARE => Seen::Light(BOMB),
        _ => return None,
    })
}

/// A solid with flat faces, each a triangle of `points`, wound to face away from the solid's
/// middle whichever way it was listed. The solid must bulge outwards everywhere.
fn solid(points: &[[f32; 3]], faces: &[[usize; 3]], colour: [u8; 4]) -> MeshData {
    let count = points.len() as f32;
    let centre: [f32; 3] = std::array::from_fn(|k| points.iter().map(|p| p[k]).sum::<f32>() / count);
    let radius = points.iter().map(|p| (0..3).map(|k| (p[k] - centre[k]).powi(2)).sum::<f32>().sqrt()).fold(0.0, f32::max);
    let mut data = MeshData { centre, radius, ..MeshData::default() };
    for face in faces {
        let [a, b, c] = face.map(|i| points[i]);
        let (u, v): ([f32; 3], [f32; 3]) = (std::array::from_fn(|k| b[k] - a[k]), std::array::from_fn(|k| c[k] - a[k]));
        let mut normal = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
        let outwards = (0..3).map(|k| normal[k] * (a[k] - centre[k])).sum::<f32>() >= 0.0;
        let length = normal.iter().map(|n| n * n).sum::<f32>().sqrt().max(1e-12);
        normal = normal.map(|n| if outwards { n / length } else { -n / length });
        let first = data.vertices.len() as u32;
        for position in if outwards { [a, b, c] } else { [a, c, b] } {
            data.vertices.push(Vertex { position, normal: [(normal[0] * 127.0) as i8, (normal[1] * 127.0) as i8, (normal[2] * 127.0) as i8, 0], colour, extra: [0; 4] });
        }
        data.indices.extend([first, first + 1, first + 2]);
    }
    data
}

/// A round's streak: a bar from the round, at the origin, back along +z, so that turned to head
/// along -z it trails behind.
fn streak() -> MeshData {
    let h = STREAK_WIDTH / 2.0;
    let points: Vec<[f32; 3]> = (0..8).map(|i| [if i & 1 == 0 { -h } else { h }, if i & 2 == 0 { -h } else { h }, if i & 4 == 0 { 0.0 } else { STREAK }]).collect();
    let faces = [[0, 1, 3], [0, 3, 2], [4, 5, 7], [4, 7, 6], [0, 1, 5], [0, 5, 4], [2, 3, 7], [2, 7, 6], [0, 2, 6], [0, 6, 4], [1, 3, 7], [1, 7, 5]];
    solid(&points, &faces, LIGHT)
}

/// A ball of `colour` reaching 1 m from its middle, to be scaled: twenty flat faces.
fn ball(colour: [u8; 4]) -> MeshData {
    let g = (1.0 + 5f32.sqrt()) / 2.0;
    let length = (1.0 + g * g).sqrt();
    let points = [[-1.0, g, 0.0], [1.0, g, 0.0], [-1.0, -g, 0.0], [1.0, -g, 0.0], [0.0, -1.0, g], [0.0, 1.0, g], [0.0, -1.0, -g], [0.0, 1.0, -g], [g, 0.0, -1.0], [g, 0.0, 1.0], [-g, 0.0, -1.0], [-g, 0.0, 1.0]].map(|p: [f32; 3]| p.map(|c| c / length));
    let faces = [
        [0, 11, 5], [0, 5, 1], [0, 1, 7], [0, 7, 10], [0, 10, 11], [1, 5, 9], [5, 11, 4], [11, 10, 2], [10, 7, 6], [7, 1, 8],
        [3, 9, 4], [3, 4, 2], [3, 2, 6], [3, 6, 8], [3, 8, 9], [4, 9, 5], [2, 4, 11], [6, 2, 10], [8, 6, 7], [9, 8, 1],
    ];
    solid(&points, &faces, colour)
}

/// The turn that takes -z to `heading`, a unit vector, by the shortest way: a unit quaternion.
fn heading_along(heading: [f32; 3]) -> [f32; 4] {
    let [x, y, z] = heading;
    // -z crossed with the heading, and one more than their dot product.
    let (qx, qy, w) = (y, -x, 1.0 - z);
    let length = (qx * qx + qy * qy + w * w).sqrt();
    // Straight back along +z there is no shortest way: half a turn about the vertical.
    if length < 1e-6 { [0.0, 1.0, 0.0, 0.0] } else { [qx / length, qy / length, 0.0, w / length] }
}

/// As it stands, not turned at all.
const UPRIGHT: [f32; 4] = [0.0, 0.0, 0.0, 1.0];

/// The gunfire in sight.
pub struct Fire {
    streak: ShapeId,
    /// A ball of light and one of iron.
    light: ShapeId,
    iron: ShapeId,
    /// A ball of red light, for a mark.
    red: ShapeId,
    rounds: Rounds,
    /// The blasts the picture has not reached yet: the tick each is seen on, where it is, metres,
    /// how far it harms, metres, how much of each layer it has, and the `WEAPON_*` it was.
    waiting: Vec<(u32, [f64; 3], f32, Blast, u8)>,
    /// The smoke each rocket in flight has yet to leave behind it (`effects::trail`), by its entity.
    owed: HashMap<u32, f32>,
    /// What of the gunfire made a sound since the caller last took them.
    pub heard: Vec<Heard>,
    /// The blasts that went off since the caller last took them: where, metres, and how far each harms.
    pub blasted: Vec<([f64; 3], f32)>,
    /// Where each soldier's gun muzzle is drawn, metres, by their entity, as the caller last drew
    /// them: a round leaves from there. Emptied by each `draw`.
    pub muzzles: HashMap<u32, [f64; 3]>,
    /// The panes rounds have flown through that the picture has not reached yet: the tick each is
    /// seen on, where, metres, and who fired.
    panes: Vec<(u32, [f64; 3], u32)>,
    /// Where gun rounds have ended or gone through a window since the caller last took them,
    /// metres, each with where its shooter is drawn, if they are, and whether it flew on through
    /// glass. The caller breaks the pane there, if there is one, and otherwise has it `strike`.
    pub ended: Vec<Ended>,
}

/// A gun round that ended, or flew on through a window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ended {
    /// Where, metres.
    pub at: [f64; 3],
    /// The side of the window the round came from, metres: where the gun that fired it is drawn,
    /// or where a round that stopped did, if known.
    pub from: Option<[f64; 3]>,
    /// Whether the server said it went through a window's glass and flew on, not that it stopped.
    pub through: bool,
    /// Who fired a round that stopped, and the `ITEM_*` they fired it from.
    pub fired: Option<(u32, u8)>,
}

impl Fire {
    pub fn new(engine: &mut Engine) -> Result<Self> {
        Ok(Self { streak: engine.add_shape(&streak())?, light: engine.add_shape(&ball(LIGHT))?, iron: engine.add_shape(&ball(IRON))?, red: engine.add_shape(&ball(RED))?, rounds: Rounds::default(), waiting: Vec::new(), owed: HashMap::new(), heard: Vec::new(), blasted: Vec::new(), muzzles: HashMap::new(), panes: Vec::new(), ended: Vec::new() })
    }

    /// A mark of light at `position`, reaching `size` metres from its middle: yellow, or red.
    pub fn mark(&self, position: [f64; 3], size: f32, red: bool) -> Body {
        Body { shape: if red { self.red } else { self.light }, position, orientation: UPRIGHT, scale: size, glow: if red { 1.0 } else { GLOW }, finish: Finish::PLAIN }
    }

    /// A round has left a gun.
    pub fn fired(&mut self, spawn: &BulletSpawn) {
        self.rounds.fired(spawn);
    }

    /// Something went off, told by the snapshot of server tick `tick`.
    pub fn shot(&mut self, tick: u32, shot: &ShotEvent) {
        self.rounds.shot(shot);
        if let Some((radius, profile)) = blast(shot.weapon)
            && self.waiting.len() < MOST_WAITING
        {
            self.waiting.push((tick, [shot.x, shot.y, shot.z].map(|c| f64::from(c) / 100.0), radius, profile, shot.weapon));
        }
        if shot.weapon == WEAPON_GLASS && self.panes.len() < MOST_PANES {
            self.panes.push((tick, [shot.x, shot.y, shot.z].map(|c| f64::from(c) / 100.0), shot.shooter));
        }
    }

    /// A round struck at `at` (metres) and broke no glass: sparks and dust there, earth if `soft`
    /// (it went into the ground), heard.
    pub fn strike(&mut self, at: [f64; 3], soft: bool, particles: &mut Pool) {
        self.heard.push(Heard::Strike { at, soft });
        if soft {
            effects::strike_dirt(particles, at, effects::EARTH);
        } else {
            effects::strike(particles, at);
        }
    }

    /// What is seen at server tick `tick`, `seconds` after the frame before: adds to `bodies` the
    /// rounds in the air and the shots `flying`, and to `particles` the flash of each round that
    /// has left (at its shooter's muzzle in `self.muzzles`, if they were drawn), the blasts the
    /// picture has reached and the smoke behind each rocket. Where rounds ended, and the windows
    /// they went through, are left in `self.ended`. What of it makes a sound is added to
    /// `self.heard`. Returns how many rounds are in the air.
    pub fn draw(&mut self, tick: f64, seconds: f32, flying: &[InFlight], bodies: &mut Vec<Body>, particles: &mut Pool) -> usize {
        self.waiting.retain(|&(seen_on, at, radius, profile, weapon)| {
            if f64::from(seen_on) > tick {
                return true;
            }
            self.heard.push(Heard::Blast { at, weapon });
            self.blasted.push((at, radius));
            effects::blast(particles, at, radius, &profile, effects::EARTH);
            false
        });
        let (mut left, mut struck) = (Vec::new(), Vec::new());
        let muzzles = std::mem::take(&mut self.muzzles);
        through_glass(&mut self.panes, tick, &muzzles, &mut self.ended);
        let in_air = self.rounds.fly(
            tick,
            |shooter, from, heading, item| {
                let muzzle = muzzles.get(&shooter).copied();
                left.push((muzzle.unwrap_or(from), heading, item));
                muzzle
            },
            |at, shooter, item| struck.push((at, shooter, item)),
        );
        // A round that stopped on a pane stopped just in front of it, so its glass flies in, away
        // from there, as the browser has it.
        self.ended.extend(struck.into_iter().map(|(at, shooter, item)| Ended { at, from: Some(at), through: false, fired: Some((shooter, item)) }));
        for (from, heading, item) in left {
            self.heard.push(Heard::Shot { at: from, item });
            effects::muzzle(particles, from, heading);
        }
        for round in in_air.iter().filter(|round| round.flown >= STREAK) {
            bodies.push(Body { shape: self.streak, position: round.position, orientation: heading_along(round.heading), scale: 1.0, glow: GLOW, finish: Finish::PLAIN });
        }
        self.owed.retain(|id, _| flying.iter().any(|shot| shot.id == *id));
        for shot in flying {
            match (seen(shot.kind), shot.heading) {
                (Some(Seen::Streak(scale)), Some(heading)) => bodies.push(Body { shape: self.streak, position: shot.position, orientation: heading_along(heading), scale, glow: GLOW, finish: Finish::PLAIN }),
                // One just fired has no heading yet: a point of light where it is.
                (Some(Seen::Streak(scale)), None) => bodies.push(Body { shape: self.light, position: shot.position, orientation: UPRIGHT, scale: STREAK_WIDTH * scale, glow: GLOW, finish: Finish::PLAIN }),
                (Some(Seen::Ball(scale)), _) => bodies.push(Body { shape: self.iron, position: shot.position, orientation: UPRIGHT, scale, glow: 0.0, finish: Finish::PLAIN }),
                (Some(Seen::Light(scale)), _) => {
                    bodies.push(Body { shape: self.light, position: shot.position, orientation: UPRIGHT, scale, glow: GLOW, finish: Finish::PLAIN });
                    // A flare's glare, born again each frame and gone two frames on, so it is as
                    // bright at any frame rate.
                    particles.spawn(&Particle { position: shot.position, life: seconds.max(1.0 / 240.0) * 2.0, size: [3.0, 3.0], colour: 0xffe2b0, colour_end: 0xffe2b0, glow: 1.5, added: true, shape: Shape::Glare, ..Particle::PLAIN });
                }
                (None, _) => {}
            }
            if shot.kind == PROJECTILE_ROCKET {
                effects::trail(particles, shot.position, seconds, self.owed.entry(shot.id).or_default());
            }
        }
        in_air.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vkengine::maths::rotate;

    #[test]
    fn a_streak_is_turned_to_head_the_way_its_round_goes() {
        for heading in [[0.0, 0.0, -1.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [0.6, -0.48, 0.64], [-0.36, 0.8, -0.48]] {
            let turned = rotate(heading_along(heading), [0.0, 0.0, -1.0]);
            for k in 0..3 {
                assert!((turned[k] - heading[k]).abs() < 1e-5, "{heading:?} came out as {turned:?}");
            }
        }
    }

    #[test]
    fn a_streak_trails_behind_its_round_and_every_face_of_it_and_of_a_ball_looks_outwards() {
        let bar = streak();
        assert!(bar.vertices.iter().all(|v| v.position[2] >= 0.0), "the bar is behind the round, which heads along -z");
        let round = ball(IRON);
        assert!((round.radius - 1.0).abs() < 1e-5 && round.centre.iter().all(|c| c.abs() < 1e-5), "a ball reaches 1 m from its middle, to be scaled");
        for (name, data) in [("streak", bar), ("ball", round)] {
            for face in data.indices.chunks(3) {
                let [a, b, c] = [face[0], face[1], face[2]].map(|i| data.vertices[i as usize].position);
                let (u, v): ([f32; 3], [f32; 3]) = (std::array::from_fn(|k| b[k] - a[k]), std::array::from_fn(|k| c[k] - a[k]));
                // Wound anticlockwise seen from outside, which is the side the engine draws.
                let wound = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
                let out: [f32; 3] = std::array::from_fn(|k| a[k] - data.centre[k]);
                assert!((0..3).map(|k| wound[k] * out[k]).sum::<f32>() > 0.0, "a face of the {name} is wound inwards");
                let normal = data.vertices[face[0] as usize].normal;
                assert!((0..3).map(|k| f32::from(normal[k]) * out[k]).sum::<f32>() > 0.0, "a face of the {name} is lit from inside");
            }
        }
    }

    #[test]
    fn what_bursts_has_a_blast_and_what_only_strikes_has_none() {
        for weapon in [WEAPON_ROCKET, WEAPON_GRENADE, WEAPON_SHELL, WEAPON_MORTAR, WEAPON_WRECK, WEAPON_BOMB] {
            assert!(blast(weapon).is_some_and(|(radius, _)| radius > 1.0), "weapon {weapon}");
        }
        for weapon in [WEAPON_BULLET, WEAPON_RIFLE, WEAPON_CRASH, WEAPON_ROADKILL] {
            assert_eq!(blast(weapon), None, "weapon {weapon}");
        }
        assert_eq!(seen(PROJECTILE_BULLET), None, "a gun round is flown from where it left, not as a shot the server flies");
        assert!(matches!(seen(PROJECTILE_ROCKET), Some(Seen::Streak(_))) && matches!(seen(PROJECTILE_GRENADE), Some(Seen::Ball(_))));
    }

    #[test]
    fn a_window_a_round_went_through_breaks_when_the_picture_reaches_it_from_the_side_its_gun_is_drawn_on() {
        let mut panes = vec![(100, [1.0, 2.0, 3.0], 7), (102, [4.0, 5.0, 6.0], 8)];
        let muzzles = HashMap::from([(7, [0.0, 1.5, 0.0])]);
        let mut ended = Vec::new();
        through_glass(&mut panes, 99.5, &muzzles, &mut ended);
        assert!(ended.is_empty(), "the picture is still behind both");
        through_glass(&mut panes, 101.0, &muzzles, &mut ended);
        assert_eq!(ended, [Ended { at: [1.0, 2.0, 3.0], from: Some([0.0, 1.5, 0.0]), through: true, fired: None }]);
        through_glass(&mut panes, 102.0, &muzzles, &mut ended);
        assert_eq!(ended[1], Ended { at: [4.0, 5.0, 6.0], from: None, through: true, fired: None }, "a shooter not drawn leaves the side unknown");
        assert!(panes.is_empty());
    }
}
