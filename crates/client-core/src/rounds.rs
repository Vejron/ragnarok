//! Gun rounds in flight. The server says once where a round left, how fast and on which tick
//! (`BulletSpawn`), and later, if it struck something, where it ended (a `ShotEvent` of
//! `WEAPON_BULLET`). Between the two a client flies it itself: this is the browser's
//! `sim/ballistics.ts` and the rounds' half of its `events.ts`.

use shared::consts::{BULLET_GRAVITY_SCALE, GRAVITY, TICK_DT, TICK_RATE};
use shared::items;
use shared::protocol::{BulletSpawn, ShotEvent, WEAPON_BULLET};

/// How fast a round's fall grows, m/s².
const FALL: f32 = GRAVITY * BULLET_GRAVITY_SCALE;

/// The rounds flown at once at most. A round past its gun's range is dropped, so this is only
/// reached in a fight far bigger than a frame has bodies to draw.
const MOST: usize = 512;

/// A round in flight.
#[derive(Clone, Copy, Debug)]
struct Round {
    id: u32,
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
    /// Whether the caller has been told it left.
    left: bool,
}

/// A round as a frame draws it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flying {
    /// Where it is, metres.
    pub position: [f64; 3],
    /// The way it is going, a unit vector.
    pub heading: [f32; 3],
    /// How far it has flown, metres.
    pub flown: f32,
}

/// Where a round is `n` ticks after it was fired, metres: as the server steps it, a tick moves it
/// `v * dt` and then `v.y` loses `FALL * dt`. `n` may be between two ticks.
fn position(round: &Round, n: f32) -> [f64; 3] {
    let t = n * TICK_DT;
    let drop = 0.5 * FALL * TICK_DT * TICK_DT * n * (n + 1.0);
    let [vx, vy, vz] = round.velocity;
    [round.from[0] + f64::from(vx * t), round.from[1] + f64::from(vy * t - drop), round.from[2] + f64::from(vz * t)]
}

/// Every round in flight.
#[derive(Default)]
pub struct Rounds {
    live: Vec<Round>,
}

impl Rounds {
    /// A round has left a gun. The caller tells each one once (`Client::rounds` does).
    pub fn fired(&mut self, spawn: &BulletSpawn) {
        let velocity = [spawn.vx, spawn.vy, spawn.vz].map(|v| f32::from(v) / 100.0);
        let speed = velocity.iter().map(|v| v * v).sum::<f32>().sqrt();
        let range = items::def(spawn.item).map_or(0.0, |item| item.range);
        if speed <= 0.0 || self.live.len() >= MOST {
            return;
        }
        let from = [spawn.x, spawn.y, spawn.z].map(|c| f64::from(c) / 100.0);
        self.live.push(Round { id: spawn.id, from, velocity, tick: spawn.tick, life: (range / speed * TICK_RATE as f32).ceil(), end: None, item: spawn.item, left: false });
    }

    /// Something went off. A round's end names the round, which is then flown only as far as there.
    pub fn shot(&mut self, shot: &ShotEvent) {
        if shot.weapon != WEAPON_BULLET {
            return;
        }
        if let Some(round) = self.live.iter_mut().find(|round| round.id == shot.shooter) {
            let at = [shot.x, shot.y, shot.z].map(|c| f64::from(c) / 100.0);
            let gone = (0..3).map(|k| (at[k] - round.from[k]).powi(2)).sum::<f64>().sqrt() as f32;
            let speed = round.velocity.iter().map(|v| v * v).sum::<f32>().sqrt();
            round.end = Some((gone / (speed * TICK_DT), at));
        }
    }

    /// The rounds in the air at server tick `tick`, which may be between two ticks. `left` is told
    /// where each left its gun, the way it went and the `ITEM_*` that fired it, once, when `tick` first reaches its firing.
    /// Those that have got to where they struck are dropped and `struck` is told where; those out of
    /// range are dropped silently. One not yet fired at `tick` waits.
    pub fn fly(&mut self, tick: f64, mut left: impl FnMut([f64; 3], [f32; 3], u8), mut struck: impl FnMut([f64; 3])) -> Vec<Flying> {
        let mut flying = Vec::new();
        self.live.retain_mut(|round| {
            let n = (tick - f64::from(round.tick)) as f32;
            if n >= 0.0 && !round.left {
                round.left = true;
                let speed = round.velocity.iter().map(|v| v * v).sum::<f32>().sqrt();
                left(round.from, round.velocity.map(|v| v / speed), round.item);
            }
            if let Some((end, at)) = round.end
                && n >= end
            {
                struck(at);
                return false;
            }
            if n >= round.life {
                return false;
            }
            if n >= 0.0 {
                let [vx, vy, vz] = [round.velocity[0], round.velocity[1] - FALL * TICK_DT * n, round.velocity[2]];
                let speed = (vx * vx + vy * vy + vz * vz).sqrt();
                let flown = n * TICK_DT * round.velocity.iter().map(|v| v * v).sum::<f32>().sqrt();
                flying.push(Flying { position: position(round, n), heading: [vx / speed, vy / speed, vz / speed], flown });
            }
            true
        });
        flying
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::items::ITEM_AK5;

    /// A rifle round fired level along -z from 1.5 m up at 300 m/s, on tick 100.
    fn spawn(id: u32) -> BulletSpawn {
        BulletSpawn { id, shooter: 7, item: ITEM_AK5, x: 0, y: 150, z: 0, vx: 0, vy: 0, vz: -30000, tick: 100 }
    }

    #[test]
    fn a_round_flies_from_where_it_left_along_its_velocity_and_falls() {
        let mut rounds = Rounds::default();
        rounds.fired(&spawn(1));
        assert!(rounds.fly(99.0, |_, _, _| panic!("it has not left"), |_| panic!("nothing was struck")).is_empty(), "it has not been fired yet");
        let at = rounds.fly(106.0, |_, _, _| {}, |_| panic!("nothing was struck"));
        let [x, y, z] = at[0].position;
        let gone = 300.0 * 6.0 * f64::from(TICK_DT);
        assert!(x.abs() < 1e-6 && (z + gone).abs() < 1e-3, "it has gone {gone} m along -z: {x}, {z}");
        // Six ticks of falling, as the server steps it.
        let drop = 0.5 * f64::from(FALL * TICK_DT * TICK_DT) * 6.0 * 7.0;
        assert!((y - (1.5 - drop)).abs() < 1e-4, "it has fallen {drop} m: {y}");
        assert!(at[0].heading[2] < -0.99 && at[0].heading[1] < 0.0, "it heads the way it goes, a little down: {:?}", at[0].heading);
        assert!((at[0].flown - gone as f32).abs() < 1e-3);
    }

    #[test]
    fn a_round_that_struck_something_is_flown_as_far_as_there_and_no_further() {
        let mut rounds = Rounds::default();
        rounds.fired(&spawn(1));
        // It struck 30 m out, which is 6 ticks at 60 Hz and 300 m/s.
        rounds.shot(&ShotEvent { shooter: 1, weapon: WEAPON_BULLET, x: 0, y: 150, z: -3000, yaw: 0, dip: 0 });
        let ticks = f64::from(30.0 / (300.0 * TICK_DT));
        let mut struck = Vec::new();
        assert_eq!(rounds.fly(100.0 + ticks - 1.0, |_, _, _| {}, |at| struck.push(at)).len(), 1, "it is still on its way");
        assert!(struck.is_empty());
        assert!(rounds.fly(100.0 + ticks + 0.01, |_, _, _| {}, |at| struck.push(at)).is_empty(), "it has arrived");
        assert_eq!(struck, vec![[0.0, 1.5, -30.0]]);
        assert!(rounds.fly(100.0 + ticks + 1.0, |_, _, _| {}, |at| struck.push(at)).is_empty());
        assert_eq!(struck.len(), 1, "it strikes once");
    }

    #[test]
    fn a_round_that_strikes_nothing_is_gone_when_its_guns_range_runs_out() {
        let mut rounds = Rounds::default();
        rounds.fired(&spawn(1));
        let range = items::def(ITEM_AK5).unwrap().range;
        let life = f64::from(range / 300.0 * TICK_RATE as f32);
        assert_eq!(rounds.fly(100.0 + life - 2.0, |_, _, _| {}, |_| panic!("nothing was struck")).len(), 1);
        assert!(rounds.fly(100.0 + life + 1.0, |_, _, _| {}, |_| panic!("nothing was struck")).is_empty());
    }

    #[test]
    fn a_round_is_said_to_leave_its_gun_once_when_its_firing_is_reached() {
        let mut rounds = Rounds::default();
        rounds.fired(&spawn(1));
        let mut left = Vec::new();
        for tick in [99.0, 100.5, 101.5, 102.5] {
            rounds.fly(tick, |from, heading, _| left.push((from, heading)), |_| {});
        }
        assert_eq!(left, vec![([0.0, 1.5, 0.0], [0.0, 0.0, -1.0])]);
    }

    #[test]
    fn another_weapons_end_ends_no_round() {
        let mut rounds = Rounds::default();
        rounds.fired(&spawn(1));
        rounds.shot(&ShotEvent { shooter: 1, weapon: shared::protocol::WEAPON_GRENADE, x: 0, y: 150, z: -300, yaw: 0, dip: 0 });
        assert_eq!(rounds.fly(110.0, |_, _, _| {}, |_| panic!("nothing was struck")).len(), 1);
    }
}
