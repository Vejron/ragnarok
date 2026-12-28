//! The aircraft of a front (GAME-MODES.md#the-front), each on its stand at its side's airfield with its crew aboard until the staff gives its
//! pilot something to do. How they get to the strip, there and home again is the pilot's own business (`bots::airfield`).

use super::*;
use crate::mechanics::{Mission, Stage, Task};
use shared::airfield::{STANDS, STANDS_AT};

/// An aircraft is on its stand within this of it, metres.
const ON_IT: f32 = 12.0;

impl Director {
    /// Half a second of the aircraft of `side`'s airfield: whoever of the crew of one that is on its stand is not in it gets in, and one that has got stuck
    /// somewhere on the ground is brought home.
    pub(super) fn man_aircraft(&mut self, world: &mut World, side: usize) {
        let Some((number, field)) = self.front.as_ref().map(|front| front.fields[side]) else { return };
        for u in 0..self.units[side].len() {
            let unit = &self.units[side][u];
            let Some(stand) = unit.stand.filter(|_| !unit.hovers()) else { continue };
            let (vid, along) = (unit.vid, STANDS[stand].along);
            let Some(at) = flat(world, vid).filter(|_| !world.entities.dead(vid)) else { continue };
            let waits = far(at, field.world([along, STANDS_AT])) < ON_IT && self.units[side][u].held == 0 && world.physics.car_pose(vid).is_some_and(|pose| vec3::length(pose.velocity) < DISMOUNT);
            let crew: Vec<(u32, usize)> = self.posts[side].iter().filter_map(|post| post.unit.filter(|&(unit, _)| unit == u).zip(post.bot)).map(|((_, index), id)| (id, index)).filter(|&(id, _)| world.entities.alive(id)).collect();
            let mut lost = false;
            for (id, index) in crew {
                let aboard = world.entities.get::<Player>(id).and_then(|player| player.seat).is_some_and(|seat| seat.vehicle == vid);
                let taken = world.entities.get::<Seats>(vid).is_none_or(|seats| seats.rider(index).is_some());
                let climbs_in = !aboard && waits && !taken && seat(world, id, vid, index);
                let Some(mut bot) = world.entities.get_mut::<Bot>(id) else { continue };
                if climbs_in {
                    bot.crew = Some(Crew { vehicle: vid, seat: index });
                }
                if !aboard && !climbs_in {
                    bot.mission = None;
                } else if index == DRIVER && bot.mission.is_none() {
                    bot.mission = Some(Mission::at(number, along));
                }
                lost |= bot.mission.is_some_and(|mission| mission.stage == Stage::Lost);
                let idle = bot.mission.is_none_or(|mission| mission.stage == Stage::Stands && mission.task == Task::None);
                if idle && waits {
                    garrison::at_rest(world, id);
                }
            }
            if lost {
                let riders: Vec<u32> = world.entities.get::<Seats>(vid).map(|seats| seats.riders().filter(|&id| world.entities.has::<Bot>(id)).collect()).unwrap_or_default();
                for id in riders {
                    alight(world, id);
                    if let Some(mut bot) = world.entities.get_mut::<Bot>(id) {
                        (bot.crew, bot.mission) = (None, None);
                    }
                }
                take_home(world, vid);
                self.units[side][u].held = Posture::Front.vehicle_back() * TICK_RATE;
            }
        }
    }

    /// The bot that flies aircraft `u` of `side`, and what it is about.
    pub(super) fn pilot(&self, world: &World, side: usize, u: usize) -> Option<(u32, Mission)> {
        let id = self.driver(world, side, u)?;
        Some((id, world.entities.get::<Bot>(id)?.mission?))
    }

    /// The aircraft of `kind` that `side` has waiting on their stands, crewed and with nothing to do.
    pub(super) fn on_the_stands(&self, world: &World, side: usize, kind: u8) -> Vec<usize> {
        let waits = |&u: &usize| self.units[side][u].kind == kind && self.pilot(world, side, u).is_some_and(|(_, mission)| mission.stage == Stage::Stands && mission.task == Task::None);
        (0..self.units[side].len()).filter(waits).collect()
    }

    /// Gives the pilots of those `aircraft` of `side` their `task`.
    pub(super) fn send_up(&self, world: &mut World, side: usize, aircraft: &[usize], task: Task) {
        for &u in aircraft {
            let Some((id, mission)) = self.pilot(world, side, u) else { continue };
            awake(world, self.units[side][u].vid);
            if let Some(mut bot) = world.entities.get_mut::<Bot>(id) {
                bot.mission = Some(mission.sent(task));
            }
        }
    }

    /// Those of `aircraft` that are still about what they were sent to do come home.
    pub(super) fn call_back(&self, world: &mut World, side: usize, aircraft: &[usize]) {
        for &u in aircraft {
            if let Some((id, mission)) = self.pilot(world, side, u).filter(|(_, mission)| matches!(mission.stage, Stage::Stands | Stage::Flies))
                && let Some(mut bot) = world.entities.get_mut::<Bot>(id)
            {
                bot.mission = Some(mission.sent(Task::None));
            }
        }
    }
}
