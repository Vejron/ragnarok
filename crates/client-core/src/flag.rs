//! The flags of a battle's places (GAME-MODES.md#the-battle), as both clients draw them: which side's flies from
//! each pole and how high, from what the server's `front` says, and how the cloth hangs on the wind, a chain of
//! flat strips hinged edge to edge. The strips and the pole are nodes of `battle.glb`
//! (`tools/vehicles/build_battle.py`), whose measures are here too.

use shared::consts::TICK_RATE;

/// How many strips a flag is cut into, from its hoist out.
pub const STRIPS: usize = 8;
/// A flag's length and height, and its pole's height, metres.
pub const LENGTH: f32 = 3.0;
pub const HEIGHT: f32 = 1.575;
pub const POLE: f32 = 8.0;
/// Where the middle of a flag is over the pole's foot, lowered and right up, metres.
const LOW: f32 = 1.6;
const HIGH: f32 = POLE - 0.12 - HEIGHT / 2.0;
/// How far from the pole's middle the cloth starts, metres.
const HOIST: f32 = 0.06;
/// How fast a flag is run up or down at most, shares of the way a second: faster than any point is taken, so
/// that it only smooths what comes twice a second.
const HAUL: f32 = 0.35;
/// How far the cloth swings either side of the wind at its hoist and at its end, radians, in a wind of
/// `shared::wind::SPEED`.
const SWING: [f32; 2] = [0.12, 0.5];
/// How long a ripple is, in strips, and how many pass a second.
const RIPPLE: f32 = 6.5;
const RIPPLES: f64 = 0.8;

/// The flag on a pole: whose it is (0 for a bare pole) and how far up, 0 to 1.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Flown {
    pub team: u8,
    pub up: f32,
}

/// What flies at a place held by `owner` (0 for nobody) that `taker` is `progress` (0 to 1) of the way to taking:
/// a holder's flag comes down over the first half and the taker's goes up over the second, and on ground
/// nobody holds the taker's goes up all the while.
pub fn flown(owner: u8, taker: u8, progress: f32) -> Flown {
    let progress = progress.clamp(0.0, 1.0);
    match (owner, taker) {
        (0, 0) => Flown::default(),
        (0, _) => Flown { team: taker, up: progress },
        _ if taker == 0 || taker == owner => Flown { team: owner, up: 1.0 },
        _ if progress < 0.5 => Flown { team: owner, up: 1.0 - 2.0 * progress },
        _ => Flown { team: taker, up: 2.0 * progress - 1.0 },
    }
}

impl Flown {
    /// It hauled for `seconds` towards `to`: down to the foot before another side's is run up.
    fn hauled(self, to: Flown, seconds: f32) -> Flown {
        let mut way = HAUL * seconds;
        let mut now = self;
        if now.team != to.team {
            if now.team != 0 && now.up > way {
                return Flown { up: now.up - way, ..now };
            }
            way -= if now.team == 0 { 0.0 } else { now.up };
            now = Flown { team: to.team, up: 0.0 };
        }
        Flown { up: now.up + (to.up - now.up).clamp(-way, way), ..now }
    }
}

/// The flags of a battle, one a place, as they are hauled up and down.
#[derive(Clone, Debug, Default)]
pub struct Flags {
    flown: Vec<Flown>,
    wanted: Vec<Flown>,
}

impl Flags {
    /// What the server last said flies at each place. What is new to this client is up at once.
    pub fn told(&mut self, wanted: impl Iterator<Item = Flown>) {
        self.wanted = wanted.collect();
        if self.flown.len() != self.wanted.len() {
            self.flown.clone_from(&self.wanted);
        }
    }

    /// Hauls them for `seconds`.
    pub fn haul(&mut self, seconds: f32) {
        for (flown, &wanted) in self.flown.iter_mut().zip(&self.wanted) {
            *flown = flown.hauled(wanted, seconds);
        }
    }

    pub fn flown(&self) -> &[Flown] {
        &self.flown
    }
}

/// Where a flag or a strip of one hangs: its hinge, metres, and how it is turned about +Y, radians.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Hung {
    pub at: [f64; 3],
    pub yaw: f32,
}

impl Hung {
    /// Its turn as a unit quaternion, x, y, z, w.
    pub fn turn(&self) -> [f32; 4] {
        let (sin, cos) = (self.yaw / 2.0).sin_cos();
        [0.0, sin, 0.0, cos]
    }

    /// The far end of a strip hung here.
    fn end(&self, length: f32) -> [f64; 3] {
        let (sin, cos) = self.yaw.sin_cos();
        [self.at[0] + f64::from(cos * length), self.at[1], self.at[2] - f64::from(sin * length)]
    }
}

/// A flag `up` its pole (0 to 1), whose foot is at `foot`, streaming flat on the wind at server tick `tick`.
pub fn flat(foot: [f64; 3], up: f32, tick: f64) -> Hung {
    let [x, z] = shared::wind::wind(whole(tick));
    let at = [foot[0] + f64::from(x * HOIST), foot[1] + f64::from(LOW + (HIGH - LOW) * up), foot[2] + f64::from(z * HOIST)];
    Hung { at, yaw: (-z).atan2(x) }
}

/// The same flag as its strips, rippling: each hangs from the end of the one before.
pub fn strips(foot: [f64; 3], up: f32, tick: f64) -> [Hung; STRIPS] {
    let stream = flat(foot, up, tick);
    let force = shared::wind::speed(whole(tick)) / shared::wind::SPEED;
    // No two poles ripple in step.
    let step = (foot[0] * 0.37 + foot[2] * 0.61).rem_euclid(1.0);
    // A slight unevenness, or the ripples would be a machine's.
    let turns = tick.rem_euclid(f64::from(shared::wind::LOOP_TICKS)) / f64::from(TICK_RATE) * RIPPLES + step;
    let mut at = stream.at;
    std::array::from_fn(|n| {
        let out = n as f32 / (STRIPS - 1) as f32;
        let phase = (turns - f64::from(n as f32 / RIPPLE)).rem_euclid(1.0) as f32 * std::f32::consts::TAU;
        let slow = ((turns * 0.37 - f64::from(n as f32 / RIPPLE) * 0.6).rem_euclid(1.0) as f32 * std::f32::consts::TAU).sin();
        let swing = (SWING[0] + (SWING[1] - SWING[0]) * out) * force;
        let hung = Hung { at, yaw: stream.yaw + swing * (0.75 * phase.sin() + 0.25 * slow) };
        at = hung.end(LENGTH / STRIPS as f32);
        hung
    })
}

/// The tick the wind is asked for at `tick`, which may lie before the server's first.
fn whole(tick: f64) -> u32 {
    tick.rem_euclid(f64::from(shared::wind::LOOP_TICKS)) as u32
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::consts::{TEAM_BLUE, TEAM_RED};

    #[test]
    fn a_flag_comes_down_as_its_place_is_taken_and_the_takers_goes_up() {
        assert_eq!(flown(0, 0, 0.0).team, 0, "a bare pole");
        assert_eq!(flown(0, TEAM_RED, 0.3), Flown { team: TEAM_RED, up: 0.3 });
        assert_eq!(flown(TEAM_BLUE, 0, 0.0), Flown { team: TEAM_BLUE, up: 1.0 });
        assert_eq!(flown(TEAM_BLUE, TEAM_RED, 0.25), Flown { team: TEAM_BLUE, up: 0.5 });
        assert_eq!(flown(TEAM_BLUE, TEAM_RED, 0.75), Flown { team: TEAM_RED, up: 0.5 });
        assert_eq!(flown(TEAM_BLUE, TEAM_RED, 1.0), flown(TEAM_RED, 0, 0.0), "nothing jumps as it changes hands");
    }

    #[test]
    fn a_flag_is_hauled_smoothly_and_lowered_before_the_other_sides_is_run_up() {
        let mut flags = Flags::default();
        flags.told([Flown { team: TEAM_BLUE, up: 1.0 }].into_iter());
        assert_eq!(flags.flown()[0].up, 1.0, "up already for who comes late");
        flags.told([Flown { team: TEAM_RED, up: 1.0 }].into_iter());
        let (mut last, mut changed) = (flags.flown()[0], 0);
        for _ in 0..1200 {
            flags.haul(1.0 / 90.0);
            let now = flags.flown()[0];
            if now.team != last.team {
                changed += 1;
                assert!(last.up < 0.01 && now.up < 0.01, "{last:?} then {now:?}");
            } else {
                assert!((now.up - last.up).abs() < 0.01);
            }
            last = now;
        }
        assert_eq!((changed, last), (1, Flown { team: TEAM_RED, up: 1.0 }));
        // One that loses its hold on open ground comes down to a bare pole.
        flags.told([Flown::default()].into_iter());
        flags.haul(10.0);
        assert_eq!(flags.flown()[0], Flown::default());
    }

    #[test]
    fn the_strips_share_their_edges_and_stream_along_the_wind() {
        for tick in (0..20_000).step_by(37) {
            let foot = [1_200.0, 14.0, -800.0];
            let hung = strips(foot, 1.0, f64::from(tick) + 0.5);
            for pair in hung.windows(2) {
                let end = pair[0].end(LENGTH / STRIPS as f32);
                assert!((0..3).all(|k| (end[k] - pair[1].at[k]).abs() < 1e-6), "{pair:?}");
                assert!((pair[0].yaw - pair[1].yaw).abs() < 0.8, "it folds sharply: {pair:?}");
            }
            let end = hung[STRIPS - 1].end(LENGTH / STRIPS as f32);
            let [x, z] = shared::wind::wind(tick);
            let along = (end[0] - foot[0]) as f32 * x + (end[2] - foot[2]) as f32 * z;
            assert!(along > 0.8 * LENGTH, "{along} m down the wind at {tick}");
            assert!(hung[0].at[1] + f64::from(HEIGHT) / 2.0 < foot[1] + f64::from(POLE));
        }
    }
}
