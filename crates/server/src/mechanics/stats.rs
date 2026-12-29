//! What signed-in players do, counted for their statistics (ACCOUNTS.md): their kills by what they
//! killed, the vehicles they destroyed by kind, their deaths. Read off the tick's `Died` and `Damaged`
//! events, and only for a killer with an `Account`, so a room of anonymous players and bots pays one
//! component check an event. What has changed is handed to `World::saves` now and then and when the
//! player leaves; `Game` sends it on to the writer.

use super::{BusDriver, Civilian, Medic, Mechanic, Officer, Zombie};
use crate::accounts::{Save, Stats, now};
use crate::entities::Component;
use crate::game::{Bot, Damaged, Died, Player, Vehicle, World};
use shared::consts::TICK_RATE;
use shared::protocol::*;

/// How often a signed-in player's statistics are written down while they play, ticks (5 minutes).
pub const SAVE_EVERY: u32 = 300 * TICK_RATE;

/// A signed-in player: their account and their statistics so far, on their `Player` entity.
#[derive(Component, Clone, Debug)]
pub struct Account {
    pub id: String,
    pub stats: Stats,
    /// Kills in this life.
    pub streak: u32,
    /// The tick play time has been counted up to.
    pub counted: u32,
    /// Changed since last written down.
    pub dirty: bool,
}

impl Account {
    pub fn new(id: String, mut stats: Stats, tick: u32) -> Self {
        let now = now();
        if stats.first_seen == 0 {
            stats.first_seen = now;
        }
        stats.last_seen = now;
        Self { id, stats, streak: 0, counted: tick, dirty: true }
    }

    /// The statistics as they stand at `tick`, play time included, to write down.
    pub fn save(&mut self, tick: u32) -> Save {
        self.stats.play_seconds += u64::from(tick.saturating_sub(self.counted)) / u64::from(TICK_RATE);
        self.counted = tick - tick.saturating_sub(self.counted) % TICK_RATE;
        self.stats.last_seen = now();
        self.dirty = false;
        (self.id.clone(), self.stats.clone())
    }
}

/// What a death counts as in a killer's statistics.
fn victim_class(world: &World, id: u32) -> &'static str {
    let entities = &world.entities;
    // An officer has a bot's mind too, so the services come first.
    if entities.has::<Officer>(id) {
        "police"
    } else if entities.has::<Medic>(id) {
        "medic"
    } else if entities.has::<Civilian>(id) || entities.has::<BusDriver>(id) {
        "civilian"
    } else if entities.has::<Zombie>(id) {
        "zombie"
    } else if entities.has::<Bot>(id) {
        "bot"
    } else if entities.has::<Player>(id) {
        "player"
    } else {
        "animal"
    }
}

/// What a kill by `weapon` (`WEAPON_*`) is counted under. Kept by name, so the files read the same
/// whatever the numbers become.
fn weapon_name(weapon: u8) -> &'static str {
    match weapon {
        WEAPON_RIFLE => "rifle",
        WEAPON_SHELL => "shell",
        WEAPON_ROCKET => "rocket",
        WEAPON_WRECK => "wreck",
        WEAPON_REVOLVER => "revolver",
        WEAPON_GRENADE => "grenade",
        WEAPON_AUTOCANNON => "autocannon",
        WEAPON_SNIPER => "sniper",
        WEAPON_K98 => "K98",
        WEAPON_MG => "machine gun",
        WEAPON_BOMB => "bomb",
        WEAPON_ROADKILL => "run over",
        WEAPON_SHOTGUN | WEAPON_PELLET => "shotgun",
        WEAPON_BULLET => "bullet",
        WEAPON_MORTAR => "mortar",
        WEAPON_DRONE => "drone",
        WEAPON_EGG => "egg",
        WEAPON_LOITER => "loitering drone",
        WEAPON_RUBBLE => "rubble",
        WEAPON_AP => "AP shell",
        WEAPON_LASER => "laser",
        WEAPON_CLAW => "claws",
        WEAPON_MISSILE => "missile",
        WEAPON_GMLRS => "HIMARS rocket",
        WEAPON_TITAN => "titan",
        WEAPON_TEAR => "torn apart",
        WEAPON_ROTARY => "rotary cannon",
        WEAPON_BLASTER => "blaster",
        WEAPON_TORPEDO => "torpedo",
        WEAPON_FALL => "fall",
        _ => "other",
    }
}

fn bump(map: &mut std::collections::BTreeMap<String, u32>, key: &str) {
    *map.entry(key.to_string()).or_default() += 1;
}

/// Adds to player `id`'s statistics as `add` does, if they are signed in: for what no event says who did, as a
/// tree felled or a point taken.
pub fn credit(world: &mut World, id: u32, add: impl FnOnce(&mut Stats)) {
    if let Some(mut account) = world.entities.get_mut::<Account>(id) {
        add(&mut account.stats);
        account.dirty = true;
    }
}

pub struct Statistics;

impl Mechanic for Statistics {
    fn on_leave(&mut self, world: &mut World, id: u32) {
        let tick = world.tick;
        if let Some(mut account) = world.entities.get_mut::<Account>(id) {
            let save = account.save(tick);
            world.saves.push(save);
        }
    }

    fn react(&mut self, world: &mut World) {
        let deaths: Vec<Died> = world.happened::<Died>().copied().filter(|death| death.killer.is_some_and(|id| world.entities.has::<Account>(id)) || world.entities.has::<Account>(death.victim)).collect();
        for death in deaths {
            if let Some(killer) = death.killer.filter(|&id| world.entities.has::<Account>(id)) {
                let class = victim_class(world, death.victim);
                let mut account = world.entities.get_mut::<Account>(killer).expect("checked");
                let account = &mut *account;
                bump(&mut account.stats.kills, class);
                bump(&mut account.stats.weapons, weapon_name(death.weapon));
                account.stats.headshots += u32::from(death.style == DEATH_HEAD);
                account.stats.roadkills += u32::from(death.weapon == WEAPON_ROADKILL);
                account.streak += 1;
                account.stats.best_streak = account.stats.best_streak.max(account.streak);
                account.dirty = true;
            }
            if let Some(mut account) = world.entities.get_mut::<Account>(death.victim) {
                account.stats.deaths += 1;
                account.streak = 0;
                account.dirty = true;
            }
        }
        // A vehicle's last health taken, by someone signed in who was not riding in it.
        let wrecks: Vec<(u32, u32)> = world
            .happened::<Damaged>()
            .filter(|hit| hit.killed)
            .filter_map(|hit| hit.attacker.filter(|by| !hit.aboard.contains(by)).map(|by| (by, hit.victim)))
            .filter(|&(by, _)| world.entities.has::<Account>(by))
            .collect();
        for (by, vid) in wrecks {
            let Some(kind) = world.entities.get::<Vehicle>(vid).map(|vehicle| vehicle.kind) else { continue };
            let mut account = world.entities.get_mut::<Account>(by).expect("checked");
            bump(&mut account.stats.vehicles, shared::vehicles::vehicle_def(kind).name);
            account.dirty = true;
        }
        if world.tick.is_multiple_of(SAVE_EVERY) {
            let tick = world.tick;
            let due = world.entities.ids_where::<Account>(|_, account| account.dirty);
            for id in due {
                let save = world.entities.of_mut::<Account>(id).save(tick);
                world.saves.push(save);
            }
        }
    }

    #[cfg(test)]
    fn inside(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
}

#[cfg(test)]
mod tests;
