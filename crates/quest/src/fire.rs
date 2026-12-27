//! Gunfire as it is seen: each round in flight a streak of light, a flash where it leaves, sparks
//! and dust where it strikes, rockets, shells and grenades on their way, and the fire, earth and
//! smoke of what bursts. `client_core::rounds` (held in the client's `entities`) says where the hand guns' rounds are,
//! `client_core::mounted` where the vehicles' guns' are and where they stop, and `client_core::others` where the rest
//! is; a round's light is a streak (`vkengine::streaks`), what is solid (a grenade) is drawn as a
//! body, and everything else is particles (`vkengine::effects`).

use anyhow::Result;
use client_core::mounted::Mounted;
use client_core::others::InFlight;
use client_core::rounds::{Leaving, Rounds};
use shared::consts::TICK_RATE;
use shared::protocol::*;
use crate::figures::Kick;
use crate::sound::Launch;
use std::collections::{HashMap, HashSet};
use vkengine::arena::Vertex;
use looks::blasts::COOK_OFFS;
use vkengine::effects::{self, Blast};
use vkengine::engine::{Body, Finish, Engine, MeshData, ShapeId};
use vkengine::particles::{Particle, Pool, Shape};
use looks::tracers::{self, LIVE_GRENADE, tracer_of};
use vkengine::streaks::Streaks;

/// How far the point of light a shell just fired is drawn as reaches from its middle, metres.
const SPARK: f32 = 0.05;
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
/// The hits of vehicles' guns waiting for the picture to reach them at most.
const MOST_HITS: usize = 256;
const MOST_PANES: usize = 128;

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
    /// Someone else's round went by the listener close, nearest them here.
    Crack { at: [f64; 3] },
    /// A round or shell glanced off armour.
    Ricochet { at: [f64; 3] },
    /// Vehicle `vehicle` collided with something.
    Crash { at: [f64; 3], vehicle: u32 },
    /// Vehicle `vehicle` scrapes along something: it grinds (`WEAPON_SCRAPE`).
    Scrape { vehicle: u32 },
    /// Something was launched: a rocket, a bomb or a grenade new in the air.
    Launch { at: [f64; 3], what: Launch },
    /// A round came down in open water: a tall column where it went in (`WEAPON_SPLASH`).
    Splash { at: [f64; 3] },
    /// A Titan went through a wall there (`WEAPON_SMASH`).
    Smash { at: [f64; 3] },
}

/// How a `PROJECTILE_*` new in the air is heard leaving, if it is: a helicopter's rocket pods, a
/// plane's bomb rack and a thrown grenade send no shot of their own (the browser's `LAUNCHED`).
fn launched(projectile: u8) -> Option<Launch> {
    match projectile {
        PROJECTILE_ROCKET | PROJECTILE_TORPEDO => Some(Launch::Rocket),
        PROJECTILE_BOMB => Some(Launch::Bomb),
        PROJECTILE_GRENADE | PROJECTILE_SMOKE => Some(Launch::Grenade),
        _ => None,
    }
}

/// What a shot in flight is drawn as.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Seen {
    /// Its tracer's streak of light alone, and a point of light while it has no heading.
    Streak,
    /// A ball of iron reaching this far, metres.
    Ball(f32),
    /// A light reaching this far, metres.
    Light(f32),
}

/// How a `PROJECTILE_*` in flight is seen, its tracer (`looks::tracers`) behind it; nothing for
/// those of the games (a golf ball, a disc) and for a gun round, which `Rounds` flies.
fn seen(projectile: u8) -> Option<Seen> {
    Some(match projectile {
        PROJECTILE_ROCKET | PROJECTILE_TORPEDO | PROJECTILE_SHELL | PROJECTILE_HE | PROJECTILE_MORTAR | PROJECTILE_AMV_BOMB | PROJECTILE_CANNON | PROJECTILE_CANNON_AP | PROJECTILE_ROTARY => Seen::Streak,
        PROJECTILE_GRENADE | PROJECTILE_SMOKE => Seen::Ball(GRENADE),
        PROJECTILE_BOMB | PROJECTILE_EGG => Seen::Ball(BOMB),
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

/// As it stands, not turned at all.
const UPRIGHT: [f32; 4] = [0.0, 0.0, 0.0, 1.0];

/// The gunfire in sight.
pub struct Fire {
    /// A ball of light and one of iron.
    light: ShapeId,
    iron: ShapeId,
    /// A ball of red light, for a mark.
    red: ShapeId,
    /// The rounds of vehicles' guns in the air: the caller fires each one its gun counts, its arc
    /// cast against the client's physics as it leaves.
    pub mounted: Mounted,
    /// The hits of vehicles' guns the picture has not reached yet: the tick each is seen on,
    /// where, metres, the vehicle whose gun it was, and whether it sparks there (a machine gun's
    /// round; an autocannon's bursts, which is a blast of its own).
    hits: Vec<(u32, [f64; 3], u32, bool)>,
    /// Where each shot in flight was in the frame before, metres, how far it has flown since it
    /// was first seen, metres, and the smoke of its wake it has yet to leave, by its entity.
    behind: HashMap<u32, ([f64; 3], f32, f32)>,
    /// The shots with a streak that were in the air in the frame before, as `hung` keeps them, by
    /// their entity, and the hand guns' rounds that were, by their ids.
    streaked: HashMap<u32, Hung>,
    aloft: HashMap<u32, Hung>,
    /// The streaks of rounds that have stopped, hanging where they were laid until they fade.
    hung: Vec<Hung>,
    /// The blasts the picture has not reached yet.
    waiting: Vec<Waiting>,
    /// What is still to go off in the wrecks that burn: in how many seconds, where, metres, and how
    /// far it would harm if it did, metres.
    cooking: Vec<(f32, [f64; 3], f32)>,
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
    /// The ends of rounds this client never flew (its spawn was lost, or it had already run out of
    /// range) that the picture has not reached yet: the tick each is seen on, and where, metres.
    loose: Vec<(u32, [f64; 3])>,
    /// What was done with something in hand that the picture has not reached yet, told by a shot of
    /// its own (a shotgun's, a flare's, a Carl Gustaf's, a swing, a throw): the tick each is seen on,
    /// and who did what.
    kicks: Vec<(u32, u32, Kick)>,
    /// Who fired, swung or threw that the picture has reached since the caller last took them, the
    /// rounds that left their guns among them: their arm kicks, or the swing plays (the browser's
    /// `Character.fire` and `swing`).
    pub kicked: Vec<(u32, Kick)>,
    /// What is heard of the server's shots that the picture has not reached yet (a glance off
    /// armour, a crash), each with the tick it is seen on.
    told: Vec<(u32, Heard)>,
    /// The shots in flight seen so far, so that one new in the air is heard leaving.
    launched: HashSet<u32>,
    /// Where the listener's head is, metres, and who they are, as the caller last said: someone
    /// else's round going by close is heard.
    pub ear: Option<([f64; 3], Option<u32>)>,
    /// Where gun rounds have ended or gone through a window since the caller last took them,
    /// metres, each with where its shooter is drawn, if they are, and whether it flew on through
    /// glass. The caller breaks the pane there, if there is one, and otherwise has it `strike`.
    pub ended: Vec<Ended>,
}

/// The streak a round laid, as it stops: its light hangs in the air and fades (`Streaks::hanging`),
/// as the browser's ribbon stays where it was laid.
#[derive(Clone, Copy, Debug)]
struct Hung {
    /// Where the round was, or stopped, metres, the way it was going, how fast, m/s, and how far it
    /// had flown, metres.
    at: [f64; 3],
    heading: [f32; 3],
    speed: f32,
    flown: f32,
    /// Its tracer's hot ribbon.
    hot: &'static tracers::Ribbon,
    /// How long ago it stopped, seconds.
    since: f32,
}

/// The streaks hanging at most: more are left out.
const MOST_HUNG: usize = 256;

/// How far it is from `a` to `b`, metres.
fn apart(a: [f64; 3], b: [f64; 3]) -> f32 {
    (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f64>().sqrt() as f32
}

/// A blast the picture has not reached yet.
#[derive(Clone, Copy, Debug)]
struct Waiting {
    /// The tick it is seen on.
    tick: u32,
    /// Where it is, and how far it harms, metres.
    at: [f64; 3],
    radius: f32,
    profile: Blast,
    /// The `WEAPON_*` it was.
    weapon: u8,
    /// The way its shell flew over the ground (x, z), as long as the share of its flight that lay along it.
    lean: [f32; 2],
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
        Ok(Self { light: engine.add_shape(&ball(LIGHT))?, iron: engine.add_shape(&ball(IRON))?, red: engine.add_shape(&ball(RED))?, mounted: Mounted::default(), hits: Vec::new(), behind: HashMap::new(), streaked: HashMap::new(), aloft: HashMap::new(), hung: Vec::new(), waiting: Vec::new(), cooking: Vec::new(), owed: HashMap::new(), heard: Vec::new(), blasted: Vec::new(), muzzles: HashMap::new(), panes: Vec::new(), loose: Vec::new(), kicks: Vec::new(), kicked: Vec::new(), told: Vec::new(), launched: HashSet::new(), ear: None, ended: Vec::new() })
    }

    /// A mark of light at `position`, reaching `size` metres from its middle: yellow, or red.
    pub fn mark(&self, position: [f64; 3], size: f32, red: bool) -> Body {
        Body { shape: if red { self.red } else { self.light }, position, orientation: UPRIGHT, scale: size, glow: if red { 1.0 } else { GLOW }, finish: Finish::PLAIN }
    }

    /// Something went off, told by the snapshot of server tick `tick`. The ends of the rounds the
    /// client flies are not told here (`Rounds::hear` keeps them); one told is a round it never flew.
    pub fn shot(&mut self, tick: u32, shot: &ShotEvent) {
        if let Some(looks::blasts::WeaponBlast { radius, blast: profile, .. }) = looks::blasts::blast_of(shot.weapon)
            && self.waiting.len() < MOST_WAITING
        {
            let (yaw, along) = (f32::from(shot.yaw) / 1000.0, 1.0 - f32::from(shot.dip) / 255.0);
            self.waiting.push(Waiting { tick, at: [shot.x, shot.y, shot.z].map(|c| f64::from(c) / 100.0), radius, profile, weapon: shot.weapon, lean: [-yaw.sin() * along, -yaw.cos() * along] });
        }
        let at = [shot.x, shot.y, shot.z].map(|c| f64::from(c) / 100.0);
        // A vehicle's gun's round that hit something: the shot names the vehicle.
        if matches!(shot.weapon, WEAPON_MG | WEAPON_BLASTER | WEAPON_AUTOCANNON) && self.hits.len() < MOST_HITS {
            self.hits.push((tick, at, shot.shooter, shot.weapon != WEAPON_AUTOCANNON));
        }
        if shot.weapon == WEAPON_GLASS && self.panes.len() < MOST_PANES {
            self.panes.push((tick, at, shot.shooter));
        }
        if shot.weapon == WEAPON_BULLET && self.loose.len() < MOST_PANES {
            self.loose.push((tick, at));
        }
        // A gun whose round is not flown went off; a club was swung or a disc thrown.
        let kick = match shot.weapon {
            WEAPON_SHOTGUN | WEAPON_FLARE | WEAPON_LAUNCHER => Some(Kick::Fired),
            WEAPON_GOLF => Some(Kick::Swung { from_top: false }),
            WEAPON_DISC => Some(Kick::Swung { from_top: true }),
            _ => None,
        };
        if let Some(kick) = kick
            && self.kicks.len() < MOST_WAITING
        {
            self.kicks.push((tick, shot.shooter, kick));
        }
        let heard = match shot.weapon {
            WEAPON_RICOCHET => Some(Heard::Ricochet { at }),
            WEAPON_CRASH => Some(Heard::Crash { at, vehicle: shot.shooter }),
            WEAPON_SCRAPE => Some(Heard::Scrape { vehicle: shot.shooter }),
            WEAPON_SPLASH => Some(Heard::Splash { at }),
            WEAPON_SMASH => Some(Heard::Smash { at }),
            _ => None,
        };
        if let Some(heard) = heard
            && self.told.len() < MOST_WAITING
        {
            self.told.push((tick, heard));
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

    /// What is seen at server tick `tick`, `seconds` after the frame before: adds to `streaks` the
    /// light behind every round of `rounds` and shell in the air, to `bodies` the shots `flying` that
    /// are solid, and to `particles` the flash of each round that
    /// has left (at its shooter's muzzle in `self.muzzles`, if they were drawn), the blasts the
    /// picture has reached and the smoke behind each rocket. Where rounds ended, and the windows
    /// they went through, are left in `self.ended`. What of it makes a sound is added to
    /// `self.heard`, someone else's round going by `self.ear` close among it. `under` says what a blast at a place goes off on. A vehicle's gun's round sparks where it stops on something, as it gets there, and
    /// where the server says one hit, unless `watery` says that is in water, metres. Returns how
    /// many rounds are in the air.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(&mut self, tick: f64, seconds: f32, rounds: &mut Rounds, flying: &[InFlight], bodies: &mut Vec<Body>, streaks: &mut Streaks, particles: &mut Pool, under: impl Fn([f64; 3]) -> effects::Under, watery: impl Fn([f64; 3]) -> bool) -> usize {
        // What cooks off in a wreck is only seen and heard, as the browser's: it shakes and breaks nothing.
        self.cooking.retain_mut(|(due, at, radius)| {
            *due -= seconds;
            if *due > 0.0 {
                return true;
            }
            self.heard.push(Heard::Blast { at: *at, weapon: WEAPON_GRENADE });
            effects::blast(particles, *at, *radius, &Blast::COOK_OFF, under(*at), [0.0; 2]);
            false
        });
        self.waiting.retain(|&Waiting { tick: seen_on, at, radius, profile, weapon, lean }| {
            if f64::from(seen_on) > tick {
                return true;
            }
            self.heard.push(Heard::Blast { at, weapon });
            self.blasted.push((at, radius));
            effects::blast(particles, at, radius, &profile, under(at), lean);
            let [fewest, most] = profile.cooks;
            for _ in 0..particles.roll(fewest as f32, most as f32 + 1.0) as u32 {
                let off = COOK_OFFS.off * radius;
                let from = [particles.roll(-off, off), particles.roll(0.0, off), particles.roll(-off, off)];
                self.cooking.push((particles.roll(COOK_OFFS.after[0], COOK_OFFS.after[1]), std::array::from_fn(|k| at[k] + f64::from(from[k])), particles.roll(COOK_OFFS.size[0], COOK_OFFS.size[1]) * radius));
            }
            false
        });
        self.kicks.retain(|&(seen_on, shooter, kick)| {
            if f64::from(seen_on) > tick {
                return true;
            }
            self.kicked.push((shooter, kick));
            false
        });
        self.told.retain(|&(seen_on, heard)| {
            if f64::from(seen_on) > tick {
                return true;
            }
            // A glance throws sparks.
            if let Heard::Ricochet { at } = heard {
                effects::strike(particles, at);
            }
            self.heard.push(heard);
            false
        });
        // A vehicle's gun's round that hit stops there, and a machine gun's or a blaster's sparks
        // there unless it went into water: as it arrives, if it is still on its way, and now if not.
        // It is heard when the server says, as the browser hears it.
        self.hits.retain(|&(seen_on, at, vehicle, sparks)| {
            if f64::from(seen_on) > tick {
                return true;
            }
            let sparks = sparks && !watery(at);
            if !self.mounted.struck(vehicle, at, sparks) && sparks {
                effects::strike(particles, at);
            }
            if sparks {
                self.heard.push(Heard::Strike { at, soft: false });
            }
            false
        });
        // The light of the rounds that stopped before this frame hangs on, older.
        self.hung.retain_mut(|hung| {
            hung.since += seconds;
            hung.since < hung.hot.life
        });
        let (mounted, stopped) = self.mounted.fly(seconds);
        let hot_of = |bolt: bool| if bolt { &tracers::BOLT } else { &tracers::BULLET }.hot();
        for round in mounted {
            if let Some(hot) = hot_of(round.bolt) {
                streaks.behind(round.position, round.heading, round.speed, round.flown, hot);
            }
        }
        for round in stopped {
            if let Some(hot) = hot_of(round.bolt) {
                self.hung.push(Hung { at: round.position, heading: round.heading, speed: round.speed, flown: round.flown, hot, since: 0.0 });
            }
        }
        // Where one stopped on something it sparks, unheard: what is heard is the server's word of it.
        for round in stopped.iter().filter(|round| round.sparks) {
            effects::strike(particles, round.position);
        }
        let mounted = mounted.len();
        let muzzles = std::mem::take(&mut self.muzzles);
        through_glass(&mut self.panes, tick, &muzzles, &mut self.ended);
        // The ends of rounds never flown strike where the server says, with nothing drawn on the way.
        self.loose.retain(|&(seen_on, at)| {
            if f64::from(seen_on) > tick {
                return true;
            }
            self.ended.push(Ended { at, from: None, through: false, fired: None });
            false
        });
        // Each round reached leaves from where its shooter's gun is drawn, if they are, and is heard there.
        for k in 0..rounds.leaving(tick).len() {
            let Leaving { id, shooter, item, from, heading } = rounds.last_leaving()[k];
            let muzzle = muzzles.get(&shooter).copied();
            if let Some(muzzle) = muzzle {
                rounds.drawn_from(id, muzzle);
            }
            let at = muzzle.unwrap_or(from);
            self.kicked.push((shooter, Kick::Fired));
            self.heard.push(Heard::Shot { at, item });
            effects::muzzle(particles, at, heading, looks::muzzles::small_arms_of(item));
        }
        let flown = rounds.fly(tick, self.ear);
        // A round that stopped on a pane stopped just in front of it, so its glass flies in, away
        // from there, as the browser has it.
        self.ended.extend(flown.struck.iter().map(|round| Ended { at: round.at, from: Some(round.at), through: false, fired: Some((round.shooter, round.item)) }));
        self.heard.extend(flown.cracks.iter().map(|&at| Heard::Crack { at }));
        if let Some(hot) = tracers::BULLET.hot() {
            // One that struck leaves its streak up to where it struck, and one out of range where it
            // was last drawn.
            for (id, at) in flown.struck.iter().map(|round| (round.id, Some(round.at))).chain(flown.gone.iter().map(|&id| (id, None))) {
                if let Some(last) = self.aloft.get(&id) {
                    let at = at.unwrap_or(last.at);
                    self.hung.push(Hung { at, flown: last.flown + apart(last.at, at), ..*last });
                }
            }
            self.aloft.clear();
            for round in &flown.flying {
                streaks.behind(round.position, round.heading, round.speed, round.flown, hot);
                self.aloft.insert(round.id, Hung { at: round.position, heading: round.heading, speed: round.speed, flown: round.flown, hot, since: 0.0 });
            }
        }
        let in_air = flown.flying.len();
        // A shot that is gone leaves its streak where it was last drawn.
        let hung = &mut self.hung;
        self.streaked.retain(|id, last| {
            let flies = flying.iter().any(|shot| shot.id == *id);
            if !flies {
                hung.push(*last);
            }
            flies
        });
        self.behind.retain(|id, _| flying.iter().any(|shot| shot.id == *id));
        self.owed.retain(|id, _| flying.iter().any(|shot| shot.id == *id));
        self.launched.retain(|id| flying.iter().any(|shot| shot.id == *id));
        for shot in flying {
            if self.launched.insert(shot.id)
                && let Some(what) = launched(shot.kind)
            {
                self.heard.push(Heard::Launch { at: shot.position, what });
            }
            let Some(body) = seen(shot.kind) else { continue };
            // What it leaves behind it in the air, the browser's tracer: its streak of light, and
            // its smoke's puffs, a rocket's left by its motor (`effects::trail`).
            let tracer = tracer_of(shot.kind);
            if let Some(heading) = shot.heading {
                // Its light reaches back no further than it has come since it was first seen.
                let (last, flown, owed) = self.behind.entry(shot.id).or_insert((shot.position, 0.0, 0.0));
                *flown += apart(shot.position, *last);
                if let Some(hot) = tracer.hot() {
                    streaks.behind(shot.position, heading, shot.speed, *flown, hot);
                    self.streaked.insert(shot.id, Hung { at: shot.position, heading, speed: shot.speed, flown: *flown, hot, since: 0.0 });
                }
                if let Some(smoke) = tracer.smoke().filter(|_| shot.kind != PROJECTILE_ROCKET) {
                    effects::wake(particles, *last, shot.position, smoke, owed);
                }
                *last = shot.position;
            }
            match (body, shot.heading) {
                (Seen::Streak, Some(_)) => {}
                // One just fired has no heading yet: a point of light where it is.
                (Seen::Streak, None) => bodies.push(Body { shape: self.light, position: shot.position, orientation: UPRIGHT, scale: SPARK, glow: GLOW, finish: Finish::PLAIN }),
                // A grenade blinks until it goes off: lit it is a ball of red light.
                (Seen::Ball(_), _) if shot.kind == PROJECTILE_GRENADE && LIVE_GRENADE.on(tick / f64::from(TICK_RATE)) => {
                    bodies.push(self.mark(shot.position, LIVE_GRENADE.size / 2.0, true));
                    effects::halo(particles, shot.position, LIVE_GRENADE.size, seconds.max(1.0 / 240.0) * 2.0, LIVE_GRENADE.colour, LIVE_GRENADE.glow);
                }
                (Seen::Ball(scale), _) => bodies.push(Body { shape: self.iron, position: shot.position, orientation: UPRIGHT, scale, glow: 0.0, finish: Finish::PLAIN }),
                (Seen::Light(scale), _) => {
                    bodies.push(Body { shape: self.light, position: shot.position, orientation: UPRIGHT, scale, glow: GLOW, finish: Finish::PLAIN });
                    // A flare's glare, born again each frame and gone two frames on, so it is as
                    // bright at any frame rate.
                    particles.spawn(&Particle { position: shot.position, life: seconds.max(1.0 / 240.0) * 2.0, size: [3.0, 3.0], colour: 0xffe2b0, colour_end: 0xffe2b0, glow: 1.5, added: true, shape: Shape::Glare, ..Particle::PLAIN });
                }
            }
            if shot.kind == PROJECTILE_ROCKET
                && let Some(smoke) = tracer.smoke()
            {
                effects::trail(particles, shot.position, seconds, smoke, self.owed.entry(shot.id).or_default());
            }
        }
        // What hangs of the streaks of the rounds that have stopped, the newest if there are too many.
        let over = self.hung.len().saturating_sub(MOST_HUNG);
        self.hung.drain(..over);
        for hung in &self.hung {
            streaks.hanging(hung.at, hung.heading, hung.speed, hung.flown, hung.since, hung.hot);
        }
        in_air + mounted
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_face_of_a_ball_looks_outwards() {
        let round = ball(IRON);
        assert!((round.radius - 1.0).abs() < 1e-5 && round.centre.iter().all(|c| c.abs() < 1e-5), "a ball reaches 1 m from its middle, to be scaled");
        for (name, data) in [("ball", round)] {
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
