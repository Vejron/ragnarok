//! Every replicated entity a client has been told of, with the recent snapshots of each, drawn
//! between them at the render tick (NETWORKING.md, "Interpolation"), for both clients. The browser
//! runs it through `crates/sim-wasm/src/others.rs`: each snapshot datagram goes in as the bytes that
//! came (`Entities::receive`), and every entity comes out sampled into one flat list of numbers in the
//! game's units (`EntityStore::sample_all`), which `client/src/entities/others.ts` reads into the
//! objects its presenters draw. The Quest feeds it each snapshot it has decoded (`Entities::take`, in
//! `client.rs`) and reads the same numbers back in Rust (`EntityStore::sample` and `sampled`), through
//! `others.rs`. Either client reads a Titan's limbs as drawn from the store (`EntityStore::limbs`), the
//! browser through `sim-wasm`'s `TitanFrames`.
//!
//! Nothing here knows a component by name: what each field's numbers are, and how they convert and
//! blend, is read from `shared::replicated::schema` and its `UNITS`. The browser's reader of the numbers
//! (`client/src/entities/units.generated.ts`) is generated from the same schema.
//!
//! An entity the newest scene no longer has ends at that scene's tick: it is drawn until the render
//! tick gets there, so it goes when the picture reaches the moment it went, as a rocket must burst
//! where it was last seen.

use crate::messages::{ServerMessage, decode_server};
use crate::replica::{Rebuilt, Replica};
use crate::rounds::Rounds;
use crate::shells::Shells;
use crate::titan::Limbs;
use shared::consts::TICK_RATE;
use shared::protocol::{BulletSpawn, ShotEvent, Snapshot};
use shared::replicated::{Component, Replicated, STRUCTS, Scene, Titan, schema};
use std::collections::{BTreeMap, VecDeque};
use std::f64::consts::{PI, TAU};
use std::rc::Rc;

/// Snapshot history per entity. At 30 Hz this is about a second.
pub const MAX_HISTORY: usize = 32;
/// Entities missing from snapshots for this many ticks are dropped.
pub const STALE_TICKS: i64 = 120;

/// What a field's integer counts (`UNITS`), and so how it converts and blends.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Unit {
    /// Centimetres, metres on the client; blended.
    Cm,
    /// Milliradians, radians on the client; blended the short way round.
    Mrad,
    /// -127..=127 for -1..=1; blended.
    Axis,
    /// 0..=255 for 0..=1; the nearer snapshot's.
    Byte,
    /// Tenths of a metre; the nearer snapshot's.
    Dm,
    /// A count, a set of bits or an id, as it is; the nearer snapshot's.
    Plain,
}

impl Unit {
    fn of(unit: &str) -> Unit {
        match unit {
            "cm" => Unit::Cm,
            "mrad" => Unit::Mrad,
            "axis" => Unit::Axis,
            "byte" => Unit::Byte,
            "dm" => Unit::Dm,
            _ => Unit::Plain,
        }
    }

    /// `raw`, as the wire has it, in the game's units.
    fn convert(self, raw: f64) -> f64 {
        match self {
            Unit::Cm => raw / 100.0,
            Unit::Mrad => raw / 1000.0,
            Unit::Axis => (raw / 127.0).clamp(-1.0, 1.0),
            Unit::Byte => raw / 255.0,
            Unit::Dm => raw / 10.0,
            Unit::Plain => raw,
        }
    }

    /// Converted values `a` and `b` a fraction `t` of the way from `a` to `b`: positions and steering
    /// lerped, angles turned the short way round, and everything else the nearer snapshot's.
    fn blend(self, a: f64, b: f64, t: f64) -> f64 {
        match self {
            Unit::Cm | Unit::Axis => a + (b - a) * t,
            Unit::Mrad => a + wrap_angle(b - a) * t,
            Unit::Byte | Unit::Dm | Unit::Plain => {
                if t < 0.5 {
                    a
                } else {
                    b
                }
            }
        }
    }
}

/// An angle in radians brought into -π..π.
fn wrap_angle(radians: f64) -> f64 {
    radians - TAU * ((radians + PI) / TAU).floor()
}

/// A replicated quaternion's x, y, z (scaled by 32767, `w >= 0`) as x, y, z, w.
fn rotation_of(raw: &[f64]) -> [f64; 4] {
    let [x, y, z] = [raw[0] / 32767.0, raw[1] / 32767.0, raw[2] / 32767.0];
    [x, y, z, (1.0 - x * x - y * y - z * z).max(0.0).sqrt()]
}

/// Normalised lerp between two rotations, which is plenty for two snapshots 33 ms apart; q and -q are
/// the same rotation.
fn rotation(a: [f64; 4], b: [f64; 4], t: f64) -> [f64; 4] {
    let flip = if a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3] < 0.0 { -1.0 } else { 1.0 };
    let q: [f64; 4] = std::array::from_fn(|k| a[k] + (b[k] * flip - a[k]) * t);
    let length = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
    let length = if length == 0.0 { 1.0 } else { length };
    q.map(|v| v / length)
}

/// How one component's numbers convert and blend.
#[derive(Clone, Debug)]
struct Plan {
    /// Each of its numbers' unit, in wire order: a list of structs' members each by its own.
    units: Vec<Unit>,
    /// A rotation (`quat`): three numbers in, four out (`rotation_of`), blended as a whole.
    rotation: bool,
    /// How many numbers it is in the game's units: as many as on the wire, or four for a rotation.
    len: usize,
}

/// Every component's plan, by wire id.
fn plans() -> Vec<Option<Plan>> {
    let components = schema();
    let mut plans = vec![None; components.iter().map(|c| usize::from(c.id) + 1).max().unwrap_or(0)];
    for component in components {
        let rotation = component.fields.iter().any(|(_, _, unit)| *unit == "quat");
        let mut units = Vec::new();
        for ((_, rust, unit), count) in component.fields.iter().zip(component.counts) {
            match STRUCTS.iter().find(|(name, _)| rust.contains(name)) {
                Some((_, members)) => units.extend((0..*count).map(|k| Unit::of(members[k % members.len()].1))),
                None => units.extend(std::iter::repeat_n(Unit::of(unit), *count)),
            }
        }
        let len = if rotation { 4 } else { units.len() };
        plans[usize::from(component.id)] = Some(Plan { units, rotation, len });
    }
    plans
}

/// The most numbers any one component holds.
const MOST: usize = 32;

/// Entity `entity`, which has the components of `mask`, in the game's units: each component in
/// wire-id order, its fields one after another (a rotation as x, y, z, w).
fn to_game(plans: &[Option<Plan>], entity: &Replicated, mask: u64) -> Rc<[f64]> {
    let mut len = 0;
    let mut bits = mask;
    while bits != 0 {
        len += plans[bits.trailing_zeros() as usize].as_ref().map_or(0, |plan| plan.len);
        bits &= bits - 1;
    }
    let mut values = Vec::with_capacity(len);
    let mut raw = [0.0; MOST];
    let mut bits = mask;
    while bits != 0 {
        let component = bits.trailing_zeros() as u8;
        bits &= bits - 1;
        let Some(plan) = &plans[usize::from(component)] else { continue };
        let n = entity.numbers(component, &mut raw).unwrap_or(0);
        if plan.rotation {
            values.extend_from_slice(&rotation_of(&raw[..n]));
        } else {
            values.extend(plan.units.iter().zip(&raw[..n]).map(|(unit, raw)| unit.convert(*raw)));
        }
    }
    values.into()
}

/// One snapshot of one entity.
struct Sample {
    tick: u32,
    /// Shared by the samples next to each other that say the same of it, so one drawn as it was
    /// sent, frame after frame, is the same object to the browser: unique otherwise, never 0.
    serial: u32,
    entity: Replicated,
    /// The bits of the components it has.
    mask: u64,
    /// It in the game's units (`to_game`), converted once.
    values: Rc<[f64]>,
}

struct Track {
    /// Oldest first.
    samples: VecDeque<Sample>,
    /// The tick of the first newest scene without it, once there is one.
    ends: Option<u32>,
    /// The serial of the sample it was last drawn as, unblended, so its numbers need not be written
    /// again; 0 after a blend, or when it was not drawn.
    shown: u32,
}

/// How many numbers lead each entity written: `[id, mask bits 0..32, mask bits 32.., serial, vx, vz,
/// count]`.
pub const HEAD: usize = 7;

/// Where the last `EntityStore::sample` wrote an entity, or `sample_all` a Titan, for
/// `EntityStore::sampled` to read back.
struct Pick {
    id: u32,
    /// The tick of the snapshot nearer the moment drawn: what does not blend is that one's.
    nearer: u32,
    /// Where its head starts in `out`.
    at: usize,
    /// How fast it moves between the snapshots either side, x, y and z, m/s; nothing outside them.
    velocity: Option<[f64; 3]>,
    /// The ticks of the two snapshots it is blended between, and how far from the first to the second;
    /// nothing when it is drawn as one snapshot.
    between: Option<(u32, u32, f64)>,
}

/// One entity as the last `EntityStore::sample` drew it, or a Titan as `sample_all` did, for a reader
/// in Rust (the Quest's `others.rs`, and a Titan's limbs for either client): what the browser reads of
/// `out`, with the snapshot that what does not blend comes from.
#[derive(Clone, Copy)]
pub struct Sampled<'a> {
    pub id: u32,
    /// What the snapshot nearer the moment drawn says of it: what does not blend (its kind, flags, seat,
    /// health and so on) is this one's, and it has just the components drawn.
    pub entity: &'a Replicated,
    /// How fast it moves between the snapshots either side of the moment drawn, x, y and z, m/s;
    /// nothing outside them, where it is drawn still.
    pub velocity: Option<[f64; 3]>,
    /// The two snapshots it is blended between, as they say of it, and how far it is drawn from the
    /// first to the second, 0..1: for what does not blend by its unit but is seen to move (a Titan's
    /// step lifting a foot). Nothing when it is drawn as one snapshot.
    pub between: Option<(&'a Replicated, &'a Replicated, f64)>,
    /// The bits of the components drawn, and their numbers in the game's units, as `out` has them.
    mask: u64,
    values: &'a [f64],
    plans: &'a [Option<Plan>],
}

impl<'a> Sampled<'a> {
    /// Component `C` as drawn, blended: its fields' numbers in wire order in the game's units (metres,
    /// radians, 0..1, a rotation as x, y, z, w), or nothing if it has none.
    pub fn component<C: Component>(&self) -> Option<&'a [f64]> {
        let bit = 1u64 << C::ID;
        if self.mask & bit == 0 {
            return None;
        }
        let mut below = self.mask & (bit - 1);
        let mut start = 0;
        while below != 0 {
            start += self.plans[below.trailing_zeros() as usize].as_ref().map_or(0, |plan| plan.len);
            below &= below - 1;
        }
        let len = self.plans[usize::from(C::ID)].as_ref().map_or(0, |plan| plan.len);
        Some(&self.values[start..start + len])
    }

    /// Field `name` of component `C` as drawn, in the game's units, or nothing if it has no `C`. Not
    /// for a rotation, which is read whole (`component`).
    pub fn field<C: Component>(&self, name: &str) -> Option<f64> {
        let at = C::FIELDS.iter().position(|(field, ..)| *field == name).unwrap_or_else(|| panic!("no field {name} in component {}", C::ID));
        let start: usize = C::COUNTS[..at].iter().sum();
        self.component::<C>().map(|values| values[start])
    }

    /// A Titan's limbs, blended between the two snapshots round the moment drawn, the stepping foot's
    /// lift with them; nothing for one the server has said nothing of them for.
    pub fn limbs(&self) -> Option<Limbs> {
        self.component::<Titan>()?;
        let nearer = self.field::<Titan>("step").unwrap_or(0.0) as u8;
        let step = |entity: &Replicated| entity.titan.as_ref().map_or(nearer, |titan| titan.step);
        let steps = self.between.map_or((nearer, nearer, 0.0), |(was, now, share)| (step(was), step(now), share as f32));
        Some(Limbs::drawn(|name| self.field::<Titan>(name).unwrap_or(0.0) as f32, steps))
    }
}

/// Every entity the client has been told of, with its recent snapshots, sampled at the render tick
/// into one flat list of numbers (`out`).
///
/// Each entity sampled is `HEAD` numbers, then `count` more:
/// - `id`, and the bits of the components it has (wire ids), split at bit 32 so each is exact in a
///   JavaScript bit operation.
/// - `serial`: 0 for a blend of two snapshots, made fresh each frame; otherwise the snapshot it is
///   drawn as, unchanged, which the browser keeps one object for.
/// - `vx`, `vz`: how fast it moves over the ground between the snapshots either side, m/s; NaN
///   outside them (still).
/// - `count` numbers: each component it has, in wire-id order, its fields in the game's units (a
///   rotation as x, y, z, w). None when `serial` is the one this entity was drawn as last frame:
///   the browser's object stands.
pub struct EntityStore {
    tracks: BTreeMap<u32, Track>,
    newest: i64,
    serials: u32,
    plans: Vec<Option<Plan>>,
    out: Vec<f64>,
    /// Where the last `sample` wrote each entity in `out`, or `sample_all` each Titan, in id order.
    picks: Vec<Pick>,
}

impl Default for EntityStore {
    fn default() -> Self {
        EntityStore { tracks: BTreeMap::new(), newest: i64::MIN / 2, serials: 0, plans: plans(), out: Vec::new(), picks: Vec::new() }
    }
}

impl EntityStore {
    /// Takes scene `tick`, as `Replica` rebuilt it. `latest` says it is the newest so far (datagrams
    /// can arrive out of order): then whatever it does not have ends at `tick`.
    pub fn push(&mut self, tick: u32, scene: &Scene, latest: bool) {
        if i64::from(tick) <= self.newest - STALE_TICKS {
            return;
        }
        self.newest = self.newest.max(i64::from(tick));
        for (id, wire) in scene {
            let track = self.tracks.entry(*id).or_insert_with(|| Track { samples: VecDeque::with_capacity(MAX_HISTORY + 1), ends: None, shown: 0 });
            let samples = &mut track.samples;
            let mut index = samples.len();
            while index > 0 && samples[index - 1].tick > tick {
                index -= 1;
            }
            if index > 0 && samples[index - 1].tick == tick {
                continue;
            }
            let sample = match index.checked_sub(1).map(|before| &samples[before]) {
                Some(before) if before.entity == *wire => Sample { tick, serial: before.serial, entity: wire.clone(), mask: before.mask, values: before.values.clone() },
                _ => {
                    self.serials = self.serials.wrapping_add(1).max(1);
                    let mask = wire.mask();
                    Sample { tick, serial: self.serials, entity: wire.clone(), mask, values: to_game(&self.plans, wire, mask) }
                }
            };
            samples.insert(index, sample);
            if samples.len() > MAX_HISTORY {
                samples.pop_front();
            }
            // Back in range before it was dropped: it carries on.
            if latest {
                track.ends = None;
            }
        }
        let newest = self.newest;
        self.tracks.retain(|id, track| {
            if latest && track.ends.is_none() && scene.binary_search_by_key(id, |(id, _)| *id).is_err() {
                track.ends = Some(tick);
            }
            track.samples.back().is_some_and(|last| i64::from(last.tick) >= newest - STALE_TICKS)
        });
    }

    /// Forgets entity `id` at once: a player who left.
    pub fn remove(&mut self, id: u32) {
        self.tracks.remove(&id);
    }

    /// The ids of every entity held.
    pub fn ids(&self) -> impl Iterator<Item = u32> + '_ {
        self.tracks.keys().copied()
    }

    /// The newest state of entity `id`, as the newest snapshot that has it says.
    pub fn newest(&self, id: u32) -> Option<&Replicated> {
        self.tracks.get(&id)?.samples.back().map(|sample| &sample.entity)
    }

    /// How fast entity `id` moves over the ground between its two newest snapshots, x and z, m/s:
    /// nothing with fewer than two, and still when either has no place.
    pub fn latest_velocity(&self, id: u32) -> Option<[f64; 2]> {
        let samples = &self.tracks.get(&id)?.samples;
        let n = samples.len();
        (n >= 2).then(|| velocity(&samples[n - 2], &samples[n - 1]).map_or([0.0; 2], |[x, _, z]| [x, z]))
    }

    /// How fast entity `id` moved between its two newest snapshots, x, y and z, m/s: nothing with fewer
    /// than two, or when either has no place. What a shot held past its newest snapshot as it ends was
    /// last seen to go.
    pub fn newest_velocity(&self, id: u32) -> Option<[f64; 3]> {
        let samples = &self.tracks.get(&id)?.samples;
        let n = samples.len();
        if n < 2 {
            return None;
        }
        velocity(&samples[n - 2], &samples[n - 1])
    }

    /// Every entity at render tick `tick` into `out`, ending the ones whose end the picture has
    /// reached: they are forgotten and not listed. How many were sampled. An entity drawn as the very
    /// snapshot it was drawn as last time has no numbers written: the browser's object stands.
    pub fn sample_all(&mut self, tick: f64) -> usize {
        self.walk(tick, false)
    }

    /// Every entity at render tick `tick`, as `sample_all` draws them but each with all its numbers,
    /// for `sampled` to read back: what the Quest draws everyone else from. How many were sampled.
    pub fn sample(&mut self, tick: f64) -> usize {
        self.walk(tick, true)
    }

    /// Every entity the last `sample` drew, or every Titan the last `sample_all` drew, in id order.
    pub fn sampled(&self) -> impl Iterator<Item = Sampled<'_>> + '_ {
        self.picks.iter().filter_map(|pick| self.read(pick))
    }

    /// Entity `id` as the last `sample` drew it, or a Titan as `sample_all` did.
    pub fn sampled_one(&self, id: u32) -> Option<Sampled<'_>> {
        let at = self.picks.binary_search_by_key(&id, |pick| pick.id).ok()?;
        self.read(&self.picks[at])
    }

    /// A Titan's limbs as the last `sample` or `sample_all` drew entity `id` (`Sampled::limbs`):
    /// nothing for one not drawn, or not a Titan the server has said where its limbs are.
    pub fn limbs(&self, id: u32) -> Option<Limbs> {
        self.sampled_one(id)?.limbs()
    }

    /// The entity `pick` says the last sampling wrote: nothing if it has been forgotten since. One
    /// `sample_all` drew as the very snapshot it drew last time has no numbers in `out`, and is read
    /// from that snapshot's.
    fn read(&self, pick: &Pick) -> Option<Sampled<'_>> {
        let samples = &self.tracks.get(&pick.id)?.samples;
        let nearer = samples.binary_search_by_key(&pick.nearer, |sample| sample.tick).ok()?;
        let head = &self.out[pick.at..pick.at + HEAD];
        let count = head[6] as usize;
        let values = if count == 0 { &samples[nearer].values[..] } else { &self.out[pick.at + HEAD..pick.at + HEAD + count] };
        let at = |tick: u32| samples.binary_search_by_key(&tick, |sample| sample.tick).ok().map(|at| &samples[at].entity);
        let between = match pick.between {
            Some((a, b, t)) => Some((at(a)?, at(b)?, t)),
            None => None,
        };
        Some(Sampled {
            id: pick.id,
            entity: &samples[nearer].entity,
            velocity: pick.velocity,
            between,
            mask: head[1] as u64 | (head[2] as u64) << 32,
            values,
            plans: &self.plans,
        })
    }

    /// Every entity at render tick `tick` into `out`, each with all its numbers and its pick if `whole`
    /// (`sample`), or as `sample_all` says with a pick for each Titan.
    fn walk(&mut self, tick: f64, whole: bool) -> usize {
        let EntityStore { tracks, plans, out, picks, .. } = self;
        out.clear();
        picks.clear();
        let mut count = 0;
        tracks.retain(|id, track| {
            if track.ends.is_some_and(|ends| tick >= f64::from(ends)) {
                return false;
            }
            let samples = &track.samples;
            let (Some(first), Some(last)) = (samples.front(), samples.back()) else { return true };
            // A projectile is not drawn before the picture reaches the moment it was first seen: held
            // there, it would hang at the muzzle before the gun is seen to fire, and leave late.
            if tick < f64::from(first.tick) && first.entity.projectile.is_some() {
                track.shown = 0;
                return true;
            }
            count += 1;
            let at = out.len();
            let shown = if whole { None } else { Some(&mut track.shown) };
            let (nearer, moving, between) = if tick <= f64::from(first.tick) {
                write_one(out, *id, first, None, shown);
                (first.tick, None, None)
            } else if tick >= f64::from(last.tick) {
                write_one(out, *id, last, None, shown);
                (last.tick, None, None)
            } else {
                let mut i = samples.len() - 1;
                while f64::from(samples[i - 1].tick) > tick {
                    i -= 1;
                }
                let (a, b) = (&samples[i - 1], &samples[i]);
                let moving = velocity(a, b);
                let t = (tick - f64::from(a.tick)) / f64::from(b.tick - a.tick);
                if a.serial == b.serial {
                    write_one(out, *id, b, moving, shown);
                    (b.tick, moving, None)
                } else {
                    track.shown = 0;
                    write_blend(out, plans, *id, a, b, t, moving);
                    (if t < 0.5 { a.tick } else { b.tick }, moving, Some((a.tick, b.tick, t)))
                }
            };
            // The browser reads back only a Titan's limbs: picking every entity would cost each frame.
            if whole || (first.mask | last.mask) & 1 << Titan::ID != 0 {
                picks.push(Pick { id: *id, nearer, at, velocity: moving, between });
            }
            true
        });
        count
    }

    /// What the last `sample_all` wrote.
    pub fn out(&self) -> &[f64] {
        &self.out
    }

    /// Writes entity `id` as `entity` says, whole, into `out` in the layout `out` has, with `velocity`
    /// as its `vx`, `vz` and serial 0.
    pub fn write_whole(&self, out: &mut Vec<f64>, id: u32, entity: &Replicated, velocity: [f64; 2]) {
        let mask = entity.mask();
        let values = to_game(&self.plans, entity, mask);
        let at = head(out, id, mask, 0, Some([velocity[0], 0.0, velocity[1]]));
        out.extend_from_slice(&values);
        out[at] = values.len() as f64;
    }

    /// Forgets every entity.
    pub fn clear(&mut self) {
        self.tracks.clear();
        self.picks.clear();
        self.newest = i64::MIN / 2;
    }
}

/// How fast an entity moves from sample `a` to sample `b`, x, y and z, m/s: nothing when either has
/// no place or they are of one tick.
fn velocity(a: &Sample, b: &Sample) -> Option<[f64; 3]> {
    let seconds = f64::from(b.tick - a.tick) / f64::from(TICK_RATE);
    match (a.entity.place, b.entity.place) {
        (Some(p), Some(q)) if seconds > 0.0 => Some([q.x - p.x, q.y - p.y, q.z - p.z].map(|cm| f64::from(cm) / 100.0 / seconds)),
        _ => None,
    }
}

/// Writes an entity's head, with its count to be filled in, and returns where the count goes. Its
/// `vx`, `vz` are `moving`'s x and z.
fn head(out: &mut Vec<f64>, id: u32, mask: u64, serial: u32, moving: Option<[f64; 3]>) -> usize {
    let [vx, _, vz] = moving.unwrap_or([f64::NAN; 3]);
    out.extend_from_slice(&[f64::from(id), (mask & 0xffff_ffff) as f64, (mask >> 32) as f64, f64::from(serial), vx, vz, 0.0]);
    out.len() - 1
}

/// Sample `sample` as it is: its numbers, unless `shown` says it was drawn as this very sample last
/// frame. With no `shown` they are always written.
fn write_one(out: &mut Vec<f64>, id: u32, sample: &Sample, moving: Option<[f64; 3]>, shown: Option<&mut u32>) {
    let at = head(out, id, sample.mask, sample.serial, moving);
    if let Some(shown) = shown {
        if *shown == sample.serial {
            return;
        }
        *shown = sample.serial;
    }
    out.extend_from_slice(&sample.values);
    out[at] = sample.values.len() as f64;
}

/// Samples `a` and `b` a fraction `t` of the way from `a` to `b`: a component both have blends field
/// by field (the nearer's for what does not blend), or is the later's when they are the same; one
/// only one of them has is the nearer's to have or not.
fn write_blend(out: &mut Vec<f64>, plans: &[Option<Plan>], id: u32, a: &Sample, b: &Sample, t: f64, moving: Option<[f64; 3]>) {
    let near_a = t < 0.5;
    let both = a.mask & b.mask;
    let mask = both | if near_a { a.mask } else { b.mask };
    let at = head(out, id, mask, 0, moving);
    let start = out.len();
    let (mut ia, mut ib) = (0, 0);
    let mut bits = a.mask | b.mask;
    while bits != 0 {
        let component = bits.trailing_zeros();
        bits &= bits - 1;
        let bit = 1 << component;
        let Some(plan) = &plans[component as usize] else { continue };
        let len = plan.len;
        if both & bit != 0 {
            let (p, q) = (&a.values[ia..ia + len], &b.values[ib..ib + len]);
            ia += len;
            ib += len;
            if p == q {
                out.extend_from_slice(q);
            } else if plan.rotation {
                out.extend_from_slice(&rotation([p[0], p[1], p[2], p[3]], [q[0], q[1], q[2], q[3]], t));
            } else {
                out.extend(plan.units.iter().zip(p.iter().zip(q)).map(|(unit, (p, q))| unit.blend(*p, *q, t)));
            }
        } else if a.mask & bit != 0 {
            if near_a {
                out.extend_from_slice(&a.values[ia..ia + len]);
            }
            ia += len;
        } else {
            if !near_a {
                out.extend_from_slice(&b.values[ib..ib + len]);
            }
            ib += len;
        }
    }
    out[at] = (out.len() - start) as f64;
}

/// How many numbers lead `Entities::news`: `[tick, ack, ride, rebuilt, latest, shots, bullets, own,
/// vehicles]`.
pub const NEWS_HEAD: usize = 9;
/// How many numbers a shot is in `Entities::news`: `[shooter, weapon, x, y, z, yaw, dip]`.
pub const SHOT: usize = 7;
/// How many numbers a bullet is in `Entities::news`: `[id, shooter, item, x, y, z, vx, vy, vz, tick, reach]`, its reach in decimetres.
pub const BULLET: usize = 11;

/// What `Entities::receive` made of a datagram.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Received {
    /// Not a snapshot, or a malformed one: nothing was written.
    Not,
    /// A snapshot on a baseline not held, dropped: the news has its tick, ack and ride, and the rounds
    /// new in it, which `rounds` flies all the same. The server, which sees no acknowledgement of it,
    /// soon sends a whole one.
    Dropped,
    /// A snapshot rebuilt and kept: the news has all of it.
    Rebuilt,
}

/// The replica, the entity store and the gun rounds in flight together. The browser's game feeds them
/// each snapshot datagram as it came, and reads what it needs of it at once from one flat list of
/// numbers (`news`); the Quest's `Client` has the rounds hear each snapshot it has decoded and feeds
/// the rest the snapshot (`take`).
#[derive(Default)]
pub struct Entities {
    pub replica: Replica,
    pub store: EntityStore,
    /// The hand guns' rounds in flight, flown from where each left.
    pub rounds: Rounds,
    /// The shots the server flies, drawn leaving the barrel of the vehicle one drives.
    pub shells: Shells,
    news: Vec<f64>,
    /// The rounds new in the snapshot `receive` last took, and its shots that ended no round held.
    spawns: Vec<BulletSpawn>,
    ends: Vec<ShotEvent>,
}

impl Entities {
    /// Takes one datagram from the server as it came, for the local player `own` (none before the
    /// welcome). A snapshot's rounds and shots are heard by `rounds` first, whatever becomes of the
    /// rest, and then it is rebuilt on its baseline and kept. What the game reads of it at once is
    /// written to `news`:
    ///
    /// - `NEWS_HEAD` numbers: the snapshot's tick, the newest input it acknowledges, the vehicle the
    ///   player stands on (0 for none), whether it was rebuilt and whether it is the newest so far (1
    ///   or 0), and how many shots, bullets, own entities (1 or 0) and vehicles follow. A dropped
    ///   snapshot has only its bullets.
    /// - Each shot (`SHOT` numbers) and bullet (`BULLET`) in the game's units: metres, m/s, radians,
    ///   and a shot's dip as 0..1. The bullets are the rounds not told before, which are listed in a
    ///   few snapshots running; the shots leave out the ends of the rounds `rounds` flies, which it
    ///   strikes where they end.
    /// - The player's own entity, whole, as `EntityStore::out` writes an entity, with no velocity
    ///   (NaN): what only they are told comes as its components.
    /// - Each entity with a place and a rotation (a vehicle), whole, led by 1 if someone sits in its
    ///   driver's seat and 0 if not, with its velocity between its two newest snapshots (0 with fewer).
    pub fn receive(&mut self, bytes: &[u8], own: Option<u32>) -> Received {
        let Some(ServerMessage::Snapshot(snapshot)) = decode_server(bytes) else { return Received::Not };
        let (spawns, ends) = (&mut self.spawns, &mut self.ends);
        spawns.clear();
        ends.clear();
        self.rounds.hear(&snapshot, |spawn| spawns.push(*spawn), |shot| ends.push(*shot));
        let news = &mut self.news;
        news.clear();
        news.extend_from_slice(&[f64::from(snapshot.tick), f64::from(snapshot.ack), f64::from(snapshot.ride), 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]);
        news[6] = self.spawns.len() as f64;
        let Some(Rebuilt { scene, latest }) = rebuild(&mut self.replica, &mut self.store, &snapshot) else {
            write_bullets(news, &self.spawns);
            return Received::Dropped;
        };
        news[3] = 1.0;
        news[4] = if latest { 1.0 } else { 0.0 };
        news[5] = self.ends.len() as f64;
        for ShotEvent { shooter, weapon, x, y, z, yaw, dip } in &self.ends {
            news.extend_from_slice(&[f64::from(*shooter), f64::from(*weapon), f64::from(*x) / 100.0, f64::from(*y) / 100.0, f64::from(*z) / 100.0, f64::from(*yaw) / 1000.0, f64::from(*dip) / 255.0]);
        }
        write_bullets(news, &self.spawns);
        let find = |id: u32| scene.binary_search_by_key(&id, |(id, _)| *id).ok().map(|at| &scene[at].1);
        if let Some((own, entity)) = own.and_then(|own| find(own).map(|entity| (own, entity))) {
            news[7] = 1.0;
            self.store.write_whole(news, own, entity, [f64::NAN; 2]);
        }
        // The vehicles with someone in the driver's seat.
        let driven: Vec<u32> = scene.iter().filter_map(|(_, entity)| entity.seated.as_ref().filter(|seated| seated.seat == 0).map(|seated| seated.vehicle)).collect();
        let mut vehicles = 0;
        for (id, entity) in scene {
            if entity.orientation.is_none() || entity.place.is_none() {
                continue;
            }
            vehicles += 1;
            news.push(if driven.contains(id) { 1.0 } else { 0.0 });
            let velocity = self.store.latest_velocity(*id).unwrap_or([0.0; 2]);
            self.store.write_whole(news, *id, entity, velocity);
        }
        news[8] = f64::from(vehicles);
        Received::Rebuilt
    }

    /// Rebuilds `snapshot` on its baseline, keeps it and gives its scene to the store: the scene
    /// rebuilt, and whether it is the newest so far. Nothing when its baseline is not held: it is
    /// dropped, and the server, which sees no acknowledgement of it, soon sends a whole one.
    pub fn take(&mut self, snapshot: &Snapshot) -> Option<Rebuilt<'_>> {
        rebuild(&mut self.replica, &mut self.store, snapshot)
    }

    /// What the last `receive` of a snapshot wrote.
    pub fn news(&self) -> &[f64] {
        &self.news
    }

    /// Forgets the baselines and the rounds in flight, for a new session's first snapshot, which
    /// names none: the server's ticks start over, and a round fired on one still to come would wait
    /// for ever.
    pub fn forget_baselines(&mut self) {
        self.replica.reset();
        self.rounds.clear();
    }

    /// Forgets everything, for a new connection.
    pub fn reset(&mut self) {
        self.replica.reset();
        self.store.clear();
        self.rounds.clear();
        self.shells.clear();
    }
}

/// Writes `spawns` to `news` as `Entities::receive` lists bullets.
fn write_bullets(news: &mut Vec<f64>, spawns: &[BulletSpawn]) {
    for BulletSpawn { id, shooter, item, x, y, z, vx, vy, vz, tick, reach } in spawns {
        news.extend_from_slice(&[f64::from(*id), f64::from(*shooter), f64::from(*item)]);
        news.extend([*x, *y, *z].map(|c| f64::from(c) / 100.0));
        news.extend([*vx, *vy, *vz].map(|c| f64::from(c) / 100.0));
        news.push(f64::from(*tick));
        news.push(f64::from(*reach));
    }
}

/// Rebuilds `snapshot` in `replica` and pushes the scene to `store` (`Entities::take`).
fn rebuild<'a>(replica: &'a mut Replica, store: &mut EntityStore, snapshot: &Snapshot) -> Option<Rebuilt<'a>> {
    let rebuilt = replica.receive(snapshot.tick, snapshot.baseline, &snapshot.updates, &snapshot.removed)?;
    store.push(snapshot.tick, rebuilt.scene, rebuilt.latest);
    Some(rebuilt)
}

#[cfg(test)]
mod tests;
