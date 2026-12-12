//! What a synthetic player does each tick, from what its snapshots show it: where it is, who is
//! near, and what there is to drive. Nothing here knows the world's ground or buildings, so a player
//! walks into things, and turns away when it has stopped getting anywhere.
//!
//! Its chance comes from a seed, so a run with the same seed asks the same of the server.

use shared::consts::*;
use std::f32::consts::{PI, TAU};

/// What a player is in the game to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// Runs about and fires its rifle at whoever is nearest, in bursts.
    Rifleman,
    /// Throws grenades at them, and takes to its rifle when they are gone.
    Grenadier,
    /// Launches rockets at the nearest vehicle, or soldier, or the ground ahead, and then its rifle.
    Rocketeer,
    /// Walks to the nearest vehicle with a seat free, gets in, and drives it about. A rifleman
    /// while there is none.
    Driver,
}

impl Role {
    /// The hotbar it joins with, for the profile's `loadout=`: its weapon in the first slot and a
    /// rifle in the second. `None` for the standard one, whose first slot is the rifle.
    pub fn loadout(self) -> Option<&'static str> {
        match self {
            Role::Rifleman | Role::Driver => None,
            Role::Grenadier => Some("3,2,0,0,0"),
            Role::Rocketeer => Some("12,2,0,0,0"),
        }
    }

    /// The hotbar slot its rifle is in.
    fn rifle_slot(self) -> u8 {
        u8::from(self.loadout().is_some())
    }
}

/// A small generator of chance from a seed (splitmix64).
#[derive(Clone, Debug)]
pub struct Chance(u64);

impl Chance {
    pub fn new(seed: u64) -> Self {
        Self(seed)
    }

    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// A number from 0 up to 1.
    pub fn unit(&mut self) -> f32 {
        (self.next() >> 40) as f32 / (1u64 << 24) as f32
    }

    /// A number from `low` up to `high`.
    pub fn between(&mut self, low: f32, high: f32) -> f32 {
        low + (high - low) * self.unit()
    }
}

/// The player itself, as its newest snapshot has it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Me {
    /// Where it is, metres: its own middle on foot, its vehicle's in a seat.
    pub at: [f32; 3],
    /// Coming down under its parachute, when it can do nothing.
    pub falling: bool,
    /// Lying dead, not yet a ghost.
    pub dead: bool,
    pub ghost: bool,
    /// The vehicle it sits in and its seat (0 drives), and which way that vehicle points, radians
    /// (0 faces -z, growing to the left).
    pub seat: Option<(u32, u8, f32)>,
    /// What each slot of its hotbar has left: things of its kind, and rounds in the one in hand.
    pub slots: [(u8, u8); 2],
}

/// Something to drive.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hull {
    pub id: u32,
    pub at: [f32; 3],
    /// Whether a seat of it is empty.
    pub free: bool,
}

/// What a player goes by this tick.
#[derive(Clone, Copy, Debug)]
pub struct View<'a> {
    pub me: Me,
    /// The living soldiers on foot it has been told of, itself left out, metres.
    pub others: &'a [[f32; 3]],
    /// The vehicles it has been told of that are not wrecks.
    pub hulls: &'a [Hull],
}

/// One tick's input, as the game takes it (`InputFrame`), before it is quantised.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Act {
    pub forward: f32,
    pub strafe: f32,
    pub yaw: f32,
    pub pitch: f32,
    pub buttons: u32,
    pub slot: u8,
}

/// How far off a soldier is still shot at, metres.
const RIFLE_REACH: f32 = 150.0;
/// How far a driver goes for a vehicle, metres: within what its snapshots show.
const HULL_REACH: f32 = 280.0;
/// How near a vehicle's middle a player stops and asks for a seat, metres: inside `ENTER_RADIUS`.
const BOARD_WITHIN: f32 = ENTER_RADIUS - 0.8;
/// How long a driver tries for one vehicle before it leaves it be, ticks: it may be behind a wall,
/// or too long to be reached from its end.
const SEEK_TICKS: u32 = 25 * TICK_RATE;
/// How long a vehicle given up on is left be, ticks.
const SHUN_TICKS: u32 = 60 * TICK_RATE;
/// How long a driver keeps a vehicle before getting out, and stays on foot before finding another, ticks.
const DRIVE_TICKS: u32 = 45 * TICK_RATE;
const AFOOT_TICKS: u32 = 5 * TICK_RATE;
/// How often a player checks that it is getting anywhere, ticks, and how far it must have gone
/// since the last check to count as moving, metres, on foot and at the wheel.
const STUCK_EVERY: u32 = 2 * TICK_RATE;
const STUCK_WALK: f32 = 0.5;
const STUCK_DRIVE: f32 = 1.5;
/// How long a stuck driver backs off, and a stuck walker goes sideways, ticks.
const BACK_OFF_TICKS: u32 = 90;
const SIDESTEP_TICKS: u32 = 60;

/// The yaw that faces from `from` to `to` (x and z, metres): 0 faces -z, growing to the left.
pub fn facing(from: [f32; 2], to: [f32; 2]) -> f32 {
    (from[0] - to[0]).atan2(from[1] - to[1])
}

/// `angle` brought within half a turn of nought.
fn wrapped(angle: f32) -> f32 {
    (angle + PI).rem_euclid(TAU) - PI
}

fn flat(at: [f32; 3]) -> [f32; 2] {
    [at[0], at[2]]
}

fn apart(a: [f32; 2], b: [f32; 2]) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// One player's mind: its role, and what it is in the middle of.
#[derive(Clone, Debug)]
pub struct Brain {
    pub role: Role,
    chance: Chance,
    /// Ticks it has decided for.
    tick: u32,
    /// The middle of the ground it keeps to, metres x and z: where it was told to start, or where
    /// it first landed.
    home: Option<[f32; 2]>,
    /// How far from `home` it lets itself go on foot, metres.
    spread: f32,
    /// Going back towards `home`, having gone too far.
    homing: bool,
    /// The way it wanders, a yaw, and the tick it picks another.
    course: f32,
    turn_at: u32,
    /// Where it was at the last check of whether it moves, and the tick it stops backing off or
    /// stepping aside for having been stuck, with the side it goes to.
    was: [f32; 2],
    unstuck_at: u32,
    side: f32,
    /// The vehicle it is walking to and since when, and those it has given up on, until when.
    seeking: Option<(u32, u32)>,
    shunned: Vec<(u32, u32)>,
    /// The tick it sat down, while it sits, and the tick until which it stays on foot.
    seated_at: Option<u32>,
    afoot_until: u32,
}

impl Brain {
    /// A player of `role` that keeps within `spread` metres of `home`, its chance from `seed`.
    pub fn new(role: Role, home: Option<[f32; 2]>, spread: f32, seed: u64) -> Self {
        let mut chance = Chance::new(seed);
        let course = chance.between(-PI, PI);
        Self { role, chance, tick: 0, home, spread, homing: false, course, turn_at: 0, was: [0.0; 2], unstuck_at: 0, side: 1.0, seeking: None, shunned: Vec::new(), seated_at: None, afoot_until: 0 }
    }

    /// The tick's input.
    pub fn decide(&mut self, view: &View) -> Act {
        self.tick += 1;
        let tick = self.tick;
        let me = view.me;
        if me.dead || me.falling {
            self.seated_at = None;
            return Act::default();
        }
        // A ghost drops back in at its spawn as soon as the game lets it: the press is ignored until then.
        if me.ghost {
            self.seated_at = None;
            return Act { buttons: if tick.is_multiple_of(30) { BUTTON_CHUTE } else { 0 }, ..Act::default() };
        }
        let here = flat(me.at);
        let home = *self.home.get_or_insert(here);
        if tick >= self.turn_at {
            self.course = wrapped(self.course + self.chance.between(-1.6, 1.6));
            self.turn_at = tick + (self.chance.between(2.0, 6.0) * TICK_RATE as f32) as u32;
        }
        let moved = apart(here, self.was);
        let checking = tick.is_multiple_of(STUCK_EVERY);
        if checking {
            self.was = here;
        }
        match me.seat {
            Some((_, 0, heading)) => {
                let since = *self.seated_at.get_or_insert(tick);
                self.seeking = None;
                if checking && moved < STUCK_DRIVE && tick >= self.unstuck_at && tick - since > STUCK_EVERY {
                    self.unstuck_at = tick + BACK_OFF_TICKS;
                    self.side = if self.chance.unit() < 0.5 { -1.0 } else { 1.0 };
                }
                self.drive(here, home, heading, tick - since)
            }
            Some(_) => {
                let since = *self.seated_at.get_or_insert(tick);
                self.seeking = None;
                self.ride(view, tick - since)
            }
            None => {
                if self.seated_at.take().is_some() {
                    self.afoot_until = tick + AFOOT_TICKS;
                }
                if checking && moved < STUCK_WALK && tick >= self.unstuck_at {
                    self.unstuck_at = tick + SIDESTEP_TICKS;
                    self.side = if self.chance.unit() < 0.5 { -1.0 } else { 1.0 };
                }
                let hull = if self.role == Role::Driver && tick >= self.afoot_until { self.wanted(view, here) } else { None };
                match hull {
                    Some(hull) => self.board(here, hull),
                    None => {
                        self.seeking = None;
                        self.fight(view, here, home)
                    }
                }
            }
        }
    }

    /// The nearest vehicle with a seat free that it has not given up on.
    fn wanted(&mut self, view: &View, here: [f32; 2]) -> Option<Hull> {
        let tick = self.tick;
        self.shunned.retain(|&(_, until)| until > tick);
        if let Some((id, since)) = self.seeking
            && tick - since > SEEK_TICKS
        {
            self.shunned.push((id, tick + SHUN_TICKS));
            self.seeking = None;
        }
        let hull = view.hulls.iter().filter(|hull| hull.free && !self.shunned.iter().any(|&(id, _)| id == hull.id)).map(|hull| (apart(here, flat(hull.at)), *hull)).filter(|(far, _)| *far < HULL_REACH).min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, hull)| hull)?;
        if self.seeking.is_none_or(|(id, _)| id != hull.id) {
            self.seeking = Some((hull.id, tick));
        }
        Some(hull)
    }

    /// Runs to `hull`, and asks for a seat once beside it: a press of a tick, now and then, as a
    /// held one would get it straight out again.
    fn board(&mut self, here: [f32; 2], hull: Hull) -> Act {
        let to = flat(hull.at);
        let far = apart(here, to);
        let yaw = facing(here, to);
        if far < BOARD_WITHIN {
            return Act { yaw, buttons: if self.tick.is_multiple_of(45) { BUTTON_USE } else { 0 }, ..Act::default() };
        }
        let mut act = Act { forward: 1.0, yaw, buttons: BUTTON_RUN, ..Act::default() };
        // Up against something: round it, with a hop.
        if self.tick < self.unstuck_at {
            act.strafe = self.side;
            act.forward = 0.2;
            act.buttons |= if self.tick.is_multiple_of(20) { BUTTON_JUMP } else { 0 };
        }
        act
    }

    /// At the wheel: the throttle down, steering the way it wanders, or home when it has gone far.
    /// `forward` is the throttle and `strafe` the steering, to the right.
    fn drive(&mut self, here: [f32; 2], home: [f32; 2], heading: f32, seated: u32) -> Act {
        let tick = self.tick;
        if seated > DRIVE_TICKS && tick.is_multiple_of(45) {
            return Act { buttons: BUTTON_USE, ..Act::default() };
        }
        if tick < self.unstuck_at {
            return Act { forward: -1.0, strafe: self.side, ..Act::default() };
        }
        let roam = (self.spread * 1.5).max(60.0);
        let want = if apart(here, home) > roam { facing(here, home) } else { self.course };
        // A yaw grows to the left, and the wheel turns to the right.
        let steer = (-wrapped(want - heading) * 1.5).clamp(-1.0, 1.0);
        let mut buttons = 0;
        // A handbrake turn every ten seconds, and the siren, on what has one, every fifteen.
        if tick % (10 * TICK_RATE) < 20 {
            buttons |= BUTTON_JUMP;
        }
        if tick.is_multiple_of(15 * TICK_RATE) {
            buttons |= BUTTON_SIREN;
        }
        Act { forward: 1.0, strafe: steer, buttons, ..Act::default() }
    }

    /// In a seat that does not drive: trains what gun it may have on whoever is nearest and fires it,
    /// moves to the next seat after a while, and gets out after a longer one.
    fn ride(&mut self, view: &View, seated: u32) -> Act {
        let tick = self.tick;
        if seated > DRIVE_TICKS && tick.is_multiple_of(45) {
            return Act { buttons: BUTTON_USE, ..Act::default() };
        }
        if seated > DRIVE_TICKS / 2 && tick.is_multiple_of(10 * TICK_RATE) {
            return Act { buttons: BUTTON_RELOAD, ..Act::default() };
        }
        let (yaw, pitch) = self.aim(view, view.me.at, RIFLE_REACH * 2.0).unwrap_or((self.course, 0.0));
        Act { yaw, pitch, buttons: if tick % 150 < 90 { BUTTON_FIRE } else { 0 }, ..Act::default() }
    }

    /// The yaw and pitch from `from` at the nearest soldier within `reach` metres.
    fn aim(&self, view: &View, from: [f32; 3], reach: f32) -> Option<(f32, f32)> {
        let (far, at) = view.others.iter().map(|at| (apart(flat(from), flat(*at)), *at)).min_by(|a, b| a.0.total_cmp(&b.0))?;
        (far < reach).then(|| (facing(flat(from), flat(at)), (at[1] - from[1]).atan2(far.max(0.1))))
    }

    /// On foot: wanders within its ground, looks at the nearest soldier and uses its weapon.
    fn fight(&mut self, view: &View, here: [f32; 2], home: [f32; 2]) -> Act {
        let tick = self.tick;
        let me = view.me;
        // Too far out it runs back, looking where it goes, until it is well inside again.
        let out = apart(here, home);
        if out > self.spread {
            self.homing = true;
        } else if out < self.spread * 0.5 {
            self.homing = false;
        }
        if self.homing {
            let mut act = Act { forward: 1.0, yaw: facing(here, home), buttons: BUTTON_RUN, ..Act::default() };
            if tick < self.unstuck_at {
                act.strafe = self.side;
                act.buttons |= if tick.is_multiple_of(20) { BUTTON_JUMP } else { 0 };
            }
            return act;
        }
        // Its own weapon while it has any of it, and its rifle after.
        let own = (me.slots[0].0 > 0 || me.slots[0].1 > 0) && self.role.loadout().is_some();
        let weapon = if own { self.role } else { Role::Rifleman };
        let slot = if own { 0 } else { self.role.rifle_slot() };
        let rounds = me.slots[usize::from(slot)].1;
        let soldier = self.aim(view, me.at, RIFLE_REACH);
        let hull = view.hulls.iter().map(|hull| (apart(here, flat(hull.at)), hull.at)).filter(|(far, _)| (15.0..RIFLE_REACH).contains(far)).min_by(|a, b| a.0.total_cmp(&b.0)).map(|(far, at)| (facing(here, flat(at)), (at[1] - me.at[1]).atan2(far)));
        let (yaw, pitch, buttons) = match weapon {
            // A rifle is fired in bursts of a second and a half, and reloaded when it is empty.
            Role::Rifleman | Role::Driver => {
                let (yaw, pitch) = soldier.unwrap_or((self.course, 0.0));
                let buttons = match rounds {
                    0 if tick.is_multiple_of(30) => BUTTON_RELOAD,
                    0 => 0,
                    _ if tick % 150 < 90 => BUTTON_FIRE,
                    _ => 0,
                };
                (yaw, pitch, buttons)
            }
            // A grenade is thrown by a press, upwards of level so that it lands well ahead.
            Role::Grenadier => {
                let (yaw, _) = soldier.unwrap_or((self.course, 0.0));
                (yaw, 0.4, if tick % 60 < 30 { BUTTON_FIRE } else { 0 })
            }
            // A rocket goes at a vehicle before a soldier, and into the ground ahead with neither
            // in sight; the launcher is loaded again in the half second after each.
            Role::Rocketeer => {
                let (yaw, pitch) = hull.or(soldier).unwrap_or((self.course, -0.06));
                (yaw, pitch, if tick % 60 < 30 { BUTTON_FIRE } else { BUTTON_RELOAD })
            }
        };
        // It goes the way it wanders while it looks where it aims: `strafe` is to the right, and a
        // yaw grows to the left.
        let off = wrapped(self.course - yaw);
        let (mut forward, mut strafe) = (off.cos(), -off.sin());
        let mut buttons = buttons | if tick % (8 * TICK_RATE) < 3 * TICK_RATE { BUTTON_RUN } else { 0 };
        if tick < self.unstuck_at {
            (forward, strafe) = (-forward, self.side);
            buttons |= if tick.is_multiple_of(20) { BUTTON_JUMP } else { 0 };
        } else if tick.is_multiple_of(7 * TICK_RATE) {
            buttons |= BUTTON_JUMP;
        }
        Act { forward, strafe, yaw, pitch, buttons, slot }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ARMED: [(u8, u8); 2] = [(1, 30), (1, 30)];

    fn afoot(at: [f32; 3]) -> Me {
        Me { at, slots: ARMED, ..Me::default() }
    }

    /// The buttons a brain presses over `ticks` ticks of the same view, all of them together.
    fn pressed(brain: &mut Brain, view: &View, ticks: u32) -> u32 {
        (0..ticks).fold(0, |buttons, _| buttons | brain.decide(view).buttons)
    }

    #[test]
    fn facing_is_nought_to_the_north_and_grows_to_the_left() {
        assert!(facing([0.0, 0.0], [0.0, -10.0]).abs() < 1e-6);
        assert!((facing([0.0, 0.0], [-10.0, 0.0]) - PI / 2.0).abs() < 1e-6, "west is a quarter turn to the left");
        assert!((facing([0.0, 0.0], [10.0, 0.0]) + PI / 2.0).abs() < 1e-6);
    }

    #[test]
    fn a_rifleman_turns_to_the_nearest_soldier_and_fires_in_bursts() {
        let mut brain = Brain::new(Role::Rifleman, Some([0.0, 0.0]), 100.0, 1);
        let others = [[40.0, 1.0, 0.0], [0.0, 1.0, -20.0]];
        let view = View { me: afoot([0.0, 1.0, 0.0]), others: &others, hulls: &[] };
        let act = brain.decide(&view);
        assert!(act.yaw.abs() < 1e-6, "the one 20 m north is nearer than the one 40 m east");
        assert_eq!(act.buttons & BUTTON_FIRE, BUTTON_FIRE);
        assert_eq!(act.slot, 0);
        let fired = (0..300).filter(|_| brain.decide(&view).buttons & BUTTON_FIRE != 0).count();
        assert!((150..200).contains(&fired), "{fired} ticks of 300 with the trigger held");
    }

    #[test]
    fn an_empty_rifle_is_reloaded_and_not_fired() {
        let mut brain = Brain::new(Role::Rifleman, Some([0.0, 0.0]), 100.0, 1);
        let view = View { me: Me { slots: [(1, 0), (1, 30)], ..afoot([0.0, 1.0, 0.0]) }, others: &[], hulls: &[] };
        let buttons = pressed(&mut brain, &view, 120);
        assert_eq!(buttons & BUTTON_FIRE, 0);
        assert_eq!(buttons & BUTTON_RELOAD, BUTTON_RELOAD);
    }

    #[test]
    fn a_grenadier_out_of_grenades_takes_to_the_rifle_in_its_second_slot() {
        let mut brain = Brain::new(Role::Grenadier, Some([0.0, 0.0]), 100.0, 1);
        let with = View { me: Me { slots: [(3, 0), (1, 30)], ..afoot([0.0, 1.0, 0.0]) }, others: &[], hulls: &[] };
        let act = brain.decide(&with);
        assert_eq!((act.slot, act.pitch), (0, 0.4));
        let without = View { me: Me { slots: [(0, 0), (1, 30)], ..afoot([0.0, 1.0, 0.0]) }, others: &[], hulls: &[] };
        assert_eq!(brain.decide(&without).slot, 1);
    }

    #[test]
    fn a_driver_runs_to_the_nearest_free_vehicle_and_asks_for_a_seat_beside_it() {
        let mut brain = Brain::new(Role::Driver, Some([0.0, 0.0]), 100.0, 1);
        let hulls = [Hull { id: 5, at: [0.0, 1.0, -8.0], free: false }, Hull { id: 6, at: [-30.0, 1.0, 0.0], free: true }];
        let far = View { me: afoot([0.0, 1.0, 0.0]), others: &[], hulls: &hulls };
        let act = brain.decide(&far);
        assert!((act.yaw - PI / 2.0).abs() < 1e-6, "the full one nearer by is passed over");
        assert_eq!((act.forward, act.buttons & BUTTON_USE), (1.0, 0));
        let beside = View { me: afoot([-28.0, 1.0, 0.0]), others: &[], hulls: &hulls };
        let act = brain.decide(&beside);
        assert_eq!(act.forward, 0.0);
        assert_eq!(pressed(&mut brain, &beside, 60) & BUTTON_USE, BUTTON_USE);
    }

    #[test]
    fn a_driver_gives_up_on_a_vehicle_it_cannot_get_into() {
        let mut brain = Brain::new(Role::Driver, Some([0.0, 0.0]), 100.0, 1);
        let hulls = [Hull { id: 6, at: [-30.0, 1.0, 0.0], free: true }];
        let view = View { me: afoot([0.0, 1.0, 0.0]), others: &[], hulls: &hulls };
        for _ in 0..SEEK_TICKS + 2 {
            brain.decide(&view);
        }
        assert!(brain.seeking.is_none() && brain.shunned.iter().any(|&(id, _)| id == 6));
    }

    #[test]
    fn at_the_wheel_the_throttle_is_down_and_the_wheel_turns_towards_home_from_far_out() {
        let mut brain = Brain::new(Role::Driver, Some([0.0, 0.0]), 100.0, 1);
        // 500 m east of home, pointing north: home is a quarter turn to the left.
        let view = View { me: Me { seat: Some((6, 0, 0.0)), ..afoot([500.0, 1.0, 0.0]) }, others: &[], hulls: &[] };
        let act = brain.decide(&view);
        assert_eq!(act.forward, 1.0);
        assert_eq!(act.strafe, -1.0, "the wheel is hard over to the left");
    }

    #[test]
    fn a_driver_that_gets_nowhere_backs_off() {
        let mut brain = Brain::new(Role::Driver, Some([0.0, 0.0]), 100.0, 1);
        let view = View { me: Me { seat: Some((6, 0, 0.0)), ..afoot([10.0, 1.0, 0.0]) }, others: &[], hulls: &[] };
        let backed = (0..3 * STUCK_EVERY).filter(|_| brain.decide(&view).forward < 0.0).count();
        assert!(backed > 0);
    }

    #[test]
    fn a_ghost_drops_back_in_and_the_dead_and_the_falling_do_nothing() {
        let mut brain = Brain::new(Role::Rifleman, None, 100.0, 1);
        let ghost = View { me: Me { ghost: true, ..afoot([0.0; 3]) }, others: &[], hulls: &[] };
        assert_eq!(pressed(&mut brain, &ghost, 60), BUTTON_CHUTE);
        let dead = View { me: Me { dead: true, ..afoot([0.0; 3]) }, others: &[], hulls: &[] };
        assert_eq!(pressed(&mut brain, &dead, 60), 0);
        let falling = View { me: Me { falling: true, ..afoot([0.0; 3]) }, others: &[], hulls: &[] };
        assert_eq!(pressed(&mut brain, &falling, 60), 0);
    }

    #[test]
    fn a_player_far_from_home_runs_back_to_it() {
        let mut brain = Brain::new(Role::Rifleman, Some([0.0, 0.0]), 50.0, 1);
        let view = View { me: afoot([0.0, 1.0, 80.0]), others: &[], hulls: &[] };
        let act = brain.decide(&view);
        assert!(act.yaw.abs() < 1e-6 && act.forward == 1.0, "home is north of it");
    }

    #[test]
    fn the_same_seed_decides_the_same() {
        let view = View { me: afoot([3.0, 1.0, 4.0]), others: &[[9.0, 1.0, 9.0]], hulls: &[] };
        let run = |seed| {
            let mut brain = Brain::new(Role::Rocketeer, None, 100.0, seed);
            (0..600).map(|_| brain.decide(&view)).collect::<Vec<_>>()
        };
        assert_eq!(run(7), run(7));
        assert_ne!(run(7), run(8));
    }
}
