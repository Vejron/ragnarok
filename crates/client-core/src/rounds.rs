//! Gun rounds in flight, for both clients. The server says where a round left, how fast and on which
//! tick (`BulletSpawn`, listed in a few snapshots running in case one is lost), and later, if it struck
//! something, where it ended (a `ShotEvent` of `WEAPON_BULLET` naming the round). Between the two a
//! client flies it itself. `Entities` holds them, hearing each snapshot as it comes; the Quest flies
//! them in `quest/fire.rs`, and the browser through `sim-wasm`'s `Others` (`roundsLeaving` and
//! `flyRounds`, read by `client/src/entities/others.ts` and drawn by `events.ts`).

use shared::consts::{BULLET_GRAVITY_SCALE, GRAVITY, TICK_DT, TICK_RATE};
use shared::items;
use shared::protocol::{BulletSpawn, ShotEvent, Snapshot, WEAPON_BULLET};
use std::collections::VecDeque;

/// How fast a round's fall grows, m/s².
const FALL: f32 = GRAVITY * BULLET_GRAVITY_SCALE;

/// The rounds flown at once at most. A round past its gun's range is dropped, so this is only
/// reached in a fight far bigger than a frame has bodies to draw.
const MOST: usize = 512;

/// How many of the newest rounds' ids are remembered, so one a later snapshot repeats is not flown
/// twice. The server lists a round for four ticks (`SNAPSHOT_EVERY` twice), which 256 rounds outlast
/// at any rate of fire a room sees.
pub const ROUNDS_KNOWN: usize = 256;

/// How close to the listener's head someone else's round passes to be heard going by, metres (the
/// browser's `CRACK_DISTANCE` before it moved here).
pub const CRACK_DISTANCE: f64 = 6.0;

/// How many ticks past its range a round is kept for a client that has not flown it there, before a
/// snapshot drops it: a second, which the picture is never that far behind.
const KEPT_PAST: f32 = TICK_RATE as f32;

/// A round in flight.
#[derive(Clone, Copy, Debug)]
struct Round {
    id: u32,
    /// Who fired it.
    shooter: u32,
    /// Where it left, metres.
    from: [f64; 3],
    /// How fast it left, m/s.
    velocity: [f32; 3],
    /// The server tick it was fired on.
    tick: u32,
    /// How many ticks it flies before its gun's range runs out.
    life: f32,
    /// How many ticks after firing it struck something, and where, once the server has said.
    end: Option<(f32, [f64; 3])>,
    /// The `ITEM_*` it was fired from.
    item: u8,
    /// Whether `leaving` has reached its firing.
    left: bool,
    /// From where it left to the muzzle it is drawn leaving, metres. The round leaves the gun as the
    /// shooter is drawn, which is not where the server fired it (from the eye, of a soldier drawn a
    /// little in the past, or one's own a little ahead), and the difference closes over its whole
    /// flight, so it is drawn on one straight line from the muzzle to where it ends (`Closing`).
    offset: [f64; 3],
    /// How `offset` closes as it flies.
    closing: Closing,
    /// How far it had flown by the frame before, metres.
    flew: f32,
    /// Where it truly was in the frame before, metres, once it has been flown a frame.
    last: Option<[f64; 3]>,
    /// Whether it has been heard going by the listener.
    cracked: bool,
}

/// How much of a round's `offset` is left as it flies: all of `kept` at `from` metres flown, closing
/// linearly to none at `to`, where it ends: where it struck, once the server has said, or before that
/// where the server saw its line meet something (`BulletSpawn::reach`), or else where its gun's range
/// runs out.
#[derive(Clone, Copy, Debug)]
struct Closing {
    from: f32,
    kept: f32,
    to: f32,
}

impl Closing {
    /// How much of the offset is left `flew` metres out.
    fn at(&self, flew: f32) -> f32 {
        let span = self.to - self.from;
        if span <= 0.0 { 0.0 } else { (self.kept * (1.0 - (flew - self.from) / span)).clamp(0.0, self.kept) }
    }
}

/// A round as a frame draws it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flying {
    /// The round, and who fired it.
    pub id: u32,
    pub shooter: u32,
    /// Where it is drawn, metres.
    pub position: [f64; 3],
    /// The way it is going, a unit vector.
    pub heading: [f32; 3],
    /// How far it has flown, metres.
    pub flown: f32,
    /// How fast it is going, m/s.
    pub speed: f32,
}

/// A round leaving its gun, told once, on the first frame that reaches its firing while it is still in
/// the air.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Leaving {
    pub id: u32,
    /// Who fired it, and the `ITEM_*` they fired it from.
    pub shooter: u32,
    pub item: u8,
    /// Where it left, metres: where the server fired it from.
    pub from: [f64; 3],
    /// The way it left, a unit vector.
    pub heading: [f32; 3],
}

/// A round that got to where the server said it struck something.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Struck {
    pub id: u32,
    /// Who fired it, and the `ITEM_*` they fired it from.
    pub shooter: u32,
    pub item: u8,
    /// Where it struck, metres.
    pub at: [f64; 3],
}

/// What one frame of `Rounds::fly` made of the rounds.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Flown {
    /// The rounds in the air.
    pub flying: Vec<Flying>,
    /// The rounds that got to where they struck, and are gone.
    pub struck: Vec<Struck>,
    /// The rounds gone without striking anything: out of their gun's range, by their ids.
    pub gone: Vec<u32>,
    /// Where someone else's rounds went by the listener close, nearest their head, metres.
    pub cracks: Vec<[f64; 3]>,
}

/// Where a round is `n` ticks after it was fired, metres: as the server steps it, a tick moves it
/// `v * dt` and then `v.y` loses `FALL * dt`. `n` may be between two ticks.
fn position(round: &Round, n: f32) -> [f64; 3] {
    let t = n * TICK_DT;
    let drop = 0.5 * FALL * TICK_DT * TICK_DT * n * (n + 1.0);
    let [vx, vy, vz] = round.velocity;
    [round.from[0] + f64::from(vx * t), round.from[1] + f64::from(vy * t - drop), round.from[2] + f64::from(vz * t)]
}

/// How fast a velocity goes, m/s.
fn speed_of(velocity: [f32; 3]) -> f32 {
    velocity.iter().map(|v| v * v).sum::<f32>().sqrt()
}

/// Where a round that went from `from` to `to` passed nearest `ear`, if within `CRACK_DISTANCE`.
fn passing(from: [f64; 3], to: [f64; 3], ear: [f64; 3]) -> Option<[f64; 3]> {
    let d: [f64; 3] = std::array::from_fn(|k| to[k] - from[k]);
    let length = d.iter().map(|c| c * c).sum::<f64>();
    let along = if length > 0.0 { ((0..3).map(|k| (ear[k] - from[k]) * d[k]).sum::<f64>() / length).clamp(0.0, 1.0) } else { 0.0 };
    let nearest: [f64; 3] = std::array::from_fn(|k| from[k] + d[k] * along);
    ((0..3).map(|k| (nearest[k] - ear[k]).powi(2)).sum::<f64>().sqrt() < CRACK_DISTANCE).then_some(nearest)
}

/// Every round in flight, and the ids of the newest told.
#[derive(Default)]
pub struct Rounds {
    live: Vec<Round>,
    /// The ids of the newest rounds told, oldest first, at most `ROUNDS_KNOWN`.
    known: VecDeque<u32>,
    /// The rounds a snapshot dropped once they had left, which the next `fly` says are gone.
    dropped: Vec<u32>,
    /// The last `leaving`'s answer, and the last `fly`'s, kept to be written over.
    leaving: Vec<Leaving>,
    flown: Flown,
}

impl Rounds {
    /// Hears one snapshot, its rounds before its shots, so a round and its end in the same one meet:
    /// each round not told before is taken, and handed to `new` (whether or not there was room to fly
    /// it); each shot that is not the end of a round held is handed to `unclaimed`. A round a second
    /// past its range by the snapshot's tick is dropped here too, so a client that never flies them
    /// does not fill up.
    pub fn hear(&mut self, snapshot: &Snapshot, mut new: impl FnMut(&BulletSpawn), mut unclaimed: impl FnMut(&ShotEvent)) {
        let dropped = &mut self.dropped;
        self.live.retain(|round| {
            let keep = ((f64::from(snapshot.tick) - f64::from(round.tick)) as f32) < round.life + KEPT_PAST;
            if !keep && round.left {
                dropped.push(round.id);
            }
            keep
        });
        for spawn in &snapshot.bullets {
            if self.fired(spawn) {
                new(spawn);
            }
        }
        for shot in &snapshot.shots {
            if !self.shot(shot) {
                unclaimed(shot);
            }
        }
    }

    /// A round has left a gun: false when it was told before, and is not flown again.
    pub fn fired(&mut self, spawn: &BulletSpawn) -> bool {
        if self.known.contains(&spawn.id) {
            return false;
        }
        self.known.push_back(spawn.id);
        if self.known.len() > ROUNDS_KNOWN {
            self.known.pop_front();
        }
        let velocity = [spawn.vx, spawn.vy, spawn.vz].map(|v| f32::from(v) / 100.0);
        let speed = speed_of(velocity);
        let range = items::def(spawn.item).map_or(0.0, |item| item.range);
        if speed > 0.0 && self.live.len() < MOST {
            let from = [spawn.x, spawn.y, spawn.z].map(|c| f64::from(c) / 100.0);
            let life = (range / speed * TICK_RATE as f32).ceil();
            // It closes on where the server saw its line meet something, or else where its range runs out.
            let to = if spawn.reach > 0 { f32::from(spawn.reach) / 10.0 } else { life * TICK_DT * speed };
            let closing = Closing { from: 0.0, kept: 1.0, to };
            self.live.push(Round { id: spawn.id, shooter: spawn.shooter, from, velocity, tick: spawn.tick, life, end: None, item: spawn.item, left: false, offset: [0.0; 3], closing, flew: 0.0, last: None, cracked: false });
        }
        true
    }

    /// Something went off. A round's end names the round, which is then flown only as far as there, and
    /// drawn closing on it from where it is drawn now, so it does not jump: true when it was the end of
    /// a round held.
    pub fn shot(&mut self, shot: &ShotEvent) -> bool {
        if shot.weapon != WEAPON_BULLET {
            return false;
        }
        let Some(round) = self.live.iter_mut().find(|round| round.id == shot.shooter) else { return false };
        let at = [shot.x, shot.y, shot.z].map(|c| f64::from(c) / 100.0);
        let gone = (0..3).map(|k| (at[k] - round.from[k]).powi(2)).sum::<f64>().sqrt() as f32;
        round.end = Some((gone / (speed_of(round.velocity) * TICK_DT), at));
        round.closing = Closing { from: round.flew, kept: round.closing.at(round.flew), to: gone };
        true
    }

    /// The rounds whose firing server tick `tick` (which may be between two ticks) has reached, each
    /// once, that are still in the air there. One already past its range or its end by then is never
    /// listed: `fly` says it is gone, or struck.
    pub fn leaving(&mut self, tick: f64) -> &[Leaving] {
        self.leaving.clear();
        for round in &mut self.live {
            let n = (tick - f64::from(round.tick)) as f32;
            if n < 0.0 || round.left {
                continue;
            }
            round.left = true;
            if n >= round.life || round.end.is_some_and(|(end, _)| n >= end) {
                continue;
            }
            let speed = speed_of(round.velocity);
            self.leaving.push(Leaving { id: round.id, shooter: round.shooter, item: round.item, from: round.from, heading: round.velocity.map(|v| v / speed) });
        }
        &self.leaving
    }

    /// What the last `leaving` listed.
    pub fn last_leaving(&self) -> &[Leaving] {
        &self.leaving
    }

    /// Round `id` is drawn leaving from `muzzle`, metres, where its shooter's gun is drawn: it closes
    /// on its true line by where it ends.
    pub fn drawn_from(&mut self, id: u32, muzzle: [f64; 3]) {
        if let Some(round) = self.live.iter_mut().find(|round| round.id == id) {
            round.offset = std::array::from_fn(|k| muzzle[k] - round.from[k]);
        }
    }

    /// Flies every round to server tick `tick`, which may be between two ticks: those in the air,
    /// those that got to their end (struck), those out of range (gone), and where someone else's round
    /// went by the listener within `CRACK_DISTANCE`, once each, measured along its true line and never
    /// on its first frame. `ear` is where the listener's head is, metres, and who they are. One not
    /// yet fired at `tick` waits.
    pub fn fly(&mut self, tick: f64, ear: Option<([f64; 3], Option<u32>)>) -> &Flown {
        let flown = &mut self.flown;
        flown.flying.clear();
        flown.struck.clear();
        flown.gone.clear();
        flown.cracks.clear();
        flown.gone.append(&mut self.dropped);
        self.live.retain_mut(|round| {
            let n = (tick - f64::from(round.tick)) as f32;
            if n < 0.0 {
                return true;
            }
            if let Some((end, at)) = round.end
                && n >= end
            {
                flown.struck.push(Struck { id: round.id, shooter: round.shooter, item: round.item, at });
                return false;
            }
            if n >= round.life {
                flown.gone.push(round.id);
                return false;
            }
            let on = position(round, n);
            if let Some((head, own)) = ear
                && !round.cracked
                && Some(round.shooter) != own
                && let Some(last) = round.last
                && let Some(by) = passing(last, on, head)
            {
                round.cracked = true;
                flown.cracks.push(by);
            }
            round.last = Some(on);
            let [vx, vy, vz] = [round.velocity[0], round.velocity[1] - FALL * TICK_DT * n, round.velocity[2]];
            let speed = (vx * vx + vy * vy + vz * vz).sqrt();
            let flew = n * TICK_DT * speed_of(round.velocity);
            round.flew = flew;
            let keep = f64::from(round.closing.at(flew));
            flown.flying.push(Flying { id: round.id, shooter: round.shooter, position: std::array::from_fn(|k| on[k] + round.offset[k] * keep), heading: [vx / speed, vy / speed, vz / speed], flown: flew, speed });
            true
        });
        &self.flown
    }

    /// Forgets every round and every id told: a new session, whose server's ticks and ids start over.
    pub fn clear(&mut self) {
        self.live.clear();
        self.known.clear();
        self.dropped.clear();
        self.leaving.clear();
        self.flown = Flown::default();
    }
}

#[cfg(test)]
mod tests;
