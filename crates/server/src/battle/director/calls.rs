//! What the staff of a side calls out to its own (GAME-MODES.md#the-front): an attack before it sets out, so that whoever wants to can
//! climb aboard, the bombers, the mortars and the drone teams it sends, and what comes at it once one of its own has seen that. One
//! thing at a time, the enemy first. Where all of it is stands on everyone's map ([`Told`]).

use super::*;
use crate::mechanics::{Stage, Task};
use shared::protocol::{ALARM_ATTACK, ALARM_BOMBERS, FrontOrder, NOTICE_ALARM, NOTICE_ORDER, ORDER_ATTACK, ORDER_COUNTER, ORDER_DRONES, ORDER_HELP, ORDER_RAID, ORDER_SHELLING};
use staff::{Kind, Operation, Phase};

/// How far apart two calls to a side are at least, and how long one waits before it is no longer worth telling, seconds.
const APART: u32 = 10;
const STALE: u32 = 30;
/// A threat is called out again once it has been gone for this long, seconds.
const GONE: u32 = 60;

struct Call {
    /// Whether it is about the enemy, and so comes first.
    alarm: bool,
    text: String,
    /// Ticks it has waited.
    age: u32,
}

/// What the enemy is up to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Threat {
    /// They are at this place in force.
    At(usize),
    /// Their bombers are on their way to the airfield.
    Bombers,
}

/// What one side has been told, and what it is still to be.
#[derive(Default)]
pub(super) struct Calls {
    waiting: Vec<Call>,
    /// Ticks until the next.
    quiet: u32,
    /// What it has been warned of, with the ticks since that was last so.
    threats: Vec<(Threat, u32)>,
}

impl Calls {
    /// Half a second passes, with these `threats` there are now: the new ones among them.
    fn pass(&mut self, threats: &[Threat]) -> Vec<Threat> {
        self.quiet = self.quiet.saturating_sub(EVERY);
        self.waiting.iter_mut().for_each(|call| call.age += EVERY);
        self.waiting.retain(|call| call.age < STALE * TICK_RATE);
        self.threats.iter_mut().for_each(|(threat, ago)| *ago = if threats.contains(threat) { 0 } else { *ago + EVERY });
        self.threats.retain(|&(_, ago)| ago < GONE * TICK_RATE);
        let new: Vec<Threat> = threats.iter().copied().filter(|threat| self.threats.iter().all(|(known, _)| known != threat)).collect();
        self.threats.extend(new.iter().map(|&threat| (threat, 0)));
        new
    }

    /// What to call out now, if anything: the enemy before what is one's own, and then what has waited longest.
    fn next(&mut self) -> Option<Call> {
        if self.quiet > 0 {
            return None;
        }
        let first = (0..self.waiting.len()).max_by_key(|&n| (self.waiting[n].alarm, self.waiting[n].age))?;
        self.quiet = APART * TICK_RATE;
        Some(self.waiting.remove(first))
    }
}

impl Director {
    /// Has `text` called out to `side` when it is its turn, an `alarm` if it is about the enemy.
    pub(super) fn call(&mut self, side: usize, alarm: bool, text: String) {
        if let Some(front) = &mut self.front {
            front.calls[side].waiting.push(Call { alarm, text, age: 0 });
        }
    }

    /// Half a second of the calls to `side`.
    pub(super) fn call_out(&mut self, game: &mut Game, battle: &Battle, side: usize) {
        let threats = self.threats(&game.world, battle, side);
        let Some(front) = &mut self.front else { return };
        for threat in front.calls[side].pass(&threats) {
            let text = match threat {
                Threat::At(n) => format!("{} is under attack", battle.place(n).name),
                Threat::Bombers => format!("Bombers are on their way to {}: take cover", battle.bases[side].name),
            };
            self.call(side, true, text);
        }
        if let Some(call) = self.front.as_mut().and_then(|front| front.calls[side].next()) {
            tracing::debug!(side, call.alarm, call.text, "called out");
            game.tell_side(side, if call.alarm { NOTICE_ALARM } else { NOTICE_ORDER }, &call.text);
        }
    }

    /// What the enemy is up to that `side` knows of.
    fn threats(&self, world: &World, battle: &Battle, side: usize) -> Vec<Threat> {
        let Some(front) = &self.front else { return Vec::new() };
        let mut threats: Vec<Threat> = front.desks[side].attacked.iter().map(|&(n, _)| Threat::At(n)).collect();
        // The airfield hears of bombers once they are in the air.
        let comes = |&u: &usize| self.pilot(world, 1 - side, u).is_some_and(|(_, mission)| matches!(mission.task, Task::Bombs(_)) && mission.stage == Stage::Flies);
        let raids = |operation: &Operation| operation.kind == Kind::Raid && battle.is_base(operation.place) && operation.aircraft.iter().any(comes);
        if front.desks[1 - side].operations.iter().any(raids) {
            threats.push(Threat::Bombers);
        }
        threats
    }

    /// Where whoever wants to go along with `platoons` of `side` finds them: its airfield if one of them is there, or the place they wait at.
    pub(super) fn climbs_aboard(&self, world: &World, battle: &Battle, side: usize, platoons: &[usize]) -> String {
        let away = |&&p: &&usize| self.platoons[side][p].reserve;
        let home = platoons.iter().any(|p| !away(&p));
        let at = platoons.iter().filter(|_| !home).flat_map(|&p| &self.platoons[side][p].units).find_map(|&u| flat(world, self.units[side][u].vid));
        let n = at.and_then(|at| battle.nearest_held(side, at));
        n.map_or(&battle.bases[side], |n| battle.place(n)).name.clone()
    }

    /// What each side is told with the front: its own orders, and what threatens its places. Of its own bombers both know where they go.
    pub(super) fn told(&self, world: &World, battle: &Battle) -> [Told; 2] {
        [0, 1].map(|side| {
            let Some(front) = &self.front else { return Told::default() };
            let mut alarms = vec![0; battle.points.len() + 2];
            for of in [side, 1 - side] {
                for threat in self.threats(world, battle, of) {
                    match threat {
                        Threat::At(n) if of == side => alarms[n] |= ALARM_ATTACK,
                        Threat::Bombers => alarms[of * (battle.points.len() + 1)] |= ALARM_BOMBERS,
                        Threat::At(_) => {}
                    }
                }
            }
            let operations = &front.desks[side].operations;
            let next = operations.iter().filter(|operation| operation.left() > 0).min_by_key(|operation| operation.left()).map(|operation| {
                let what = if operation.kind == Kind::Attack { "Attack" } else { "Counterattack" };
                format!("{what} on {} sets out in {} s", battle.place(operation.place).name, operation.left())
            });
            Told { orders: operations.iter().flat_map(|operation| self.orders(world, side, operation)).collect(), next: next.unwrap_or_default(), alarms, drop: self.drop_told(world, side) }
        })
    }

    /// Those of `side` who carry out `operation`, as its map shows them: a platoon each, or the first of the aircraft.
    fn orders(&self, world: &World, side: usize, operation: &Operation) -> Vec<FrontOrder> {
        let (kind, parts) = match operation.kind {
            // Those who have taken the place are there.
            Kind::Attack | Kind::Counter if operation.phase == Phase::There => return Vec::new(),
            Kind::Attack => (ORDER_ATTACK, operation.platoons.len()),
            Kind::Counter => (ORDER_COUNTER, operation.platoons.len()),
            Kind::Help => (ORDER_HELP, operation.platoons.len()),
            Kind::Shelling => (ORDER_SHELLING, 1),
            Kind::Drones => (ORDER_DRONES, 1),
            Kind::Raid => (ORDER_RAID, 1),
        };
        let about = |units: &[usize]| units.iter().map(|&u| self.units[side][u].vid).filter(|&vid| !world.entities.dead(vid)).find_map(|vid| flat(world, vid));
        let platoons = operation.platoons.iter().map(|&p| about(&self.platoons[side][p].units));
        let aircraft = (!operation.aircraft.is_empty() && operation.platoons.is_empty()).then(|| about(&operation.aircraft));
        platoons.chain(aircraft).take(parts).flatten().map(|[x, z]| FrontOrder { kind, place: operation.place as u8, x: to_cm(x), z: to_cm(z), left: operation.left() }).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_thing_at_a_time_is_called_out_the_enemy_first_and_nothing_that_is_old() {
        let mut calls = Calls::default();
        let mut told = Vec::new();
        for n in 0..2 * 60 {
            calls.pass(&[]);
            // An attack, a raid and a shelling one after the other, and then the enemy.
            if let Some((alarm, text)) = [(false, "attack"), (false, "raid"), (false, "shelling"), (false, "team"), (true, "enemy")].get(n) {
                calls.waiting.push(Call { alarm: *alarm, text: (*text).to_owned(), age: 0 });
            }
            if let Some(call) = calls.next() {
                told.push((n / 2, call.text));
            }
        }
        assert_eq!(told, [(0, "attack"), (10, "enemy"), (20, "raid"), (30, "shelling")].map(|(at, text)| (at, text.to_owned())));
    }
}
