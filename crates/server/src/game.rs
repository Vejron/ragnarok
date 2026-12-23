//! The authoritative game loop: one task owns the whole world and steps it at a fixed rate.
//! Sessions talk to it only through `Command`s in and `Outgoing` messages out.

use crate::entities::With;
use crate::jitter::JitterBuffer;
use crate::mechanics::{Mechanic, default_mechanics};
use sim::{CarControls, Character, Obj, Physics};
use crate::replication::{Everything, Own, Replica};
use crate::rng::Rng;
use crate::scenario::Scenario;
use anyhow::Result;
use bytes::Bytes;
use shared::carve::{Cut, Shell, Tri};
use shared::consts::*;
use shared::items::{HOTBAR_SLOTS, STANDARD_LOADOUT, def};
use shared::protocol::*;
use shared::quant::{from_cm, pack_quat, to_axis, to_cm, to_cm_i16, to_milli_i16, to_mrad};
use shared::world::{Building, ObjId, Tree, WorldFile};
use std::collections::{BTreeMap, HashMap};
use std::time::Duration;
use tokio::sync::{mpsc, oneshot};
use tokio::time::{MissedTickBehavior, interval};

/// One bot in this many carries an anti-tank weapon in the standard loadout (BOTS.md).
const ANTI_TANK_ONE_IN: u32 = 4;
/// A police officer shoots as well as this (`Aim::skill`), and has at least this much courage
/// (TRAFFIC.md#emergency-services).
const OFFICER_SKILL: f32 = 0.5;
const OFFICER_COURAGE: f32 = 0.7;

mod catch_up;
mod construct;
mod craters;
mod load;
mod regrowth;
pub use construct::{HALF_CUBE, cube_centre};
pub use craters::Strike;
pub(crate) mod feedback;
mod replicate;
mod snapshot;
mod state;

pub use crate::events::{Damaged, Died, Noise};
pub use state::*;

/// `object` as a `Destroyed` entry, grown back to `stage` (`GROWN_*`).
fn destroyed_entry(object: Obj, yaw: i16, force: u8, stage: u8) -> DestroyedObject {
    let (kind, id) = match object {
        Obj::Tree(id) => (OBJ_TREE, id),
        Obj::Building(id) => (OBJ_BUILDING, id),
        Obj::Line(id) => (OBJ_LINE, id),
    };
    DestroyedObject { kind, col: id.col, row: id.row, index: id.index, yaw, force, stage }
}

/// Player `id`'s `Profiles` entry: who they are, and which side.
fn profile_entry(world: &World, id: u32) -> ProfileEntry {
    let player = &world.entities.of::<Player>(id);
    ProfileEntry { id, name: player.name.clone(), color: player.color, team: player.team, bot: world.entities.has::<Bot>(id) || crate::mechanics::is_zombie(world, id) }
}

/// Building `id`'s damage `stage`, and where a blast marked it, as a `Damaged` entry.
fn damaged_entry(id: ObjId, stage: u8, mark: Option<[f32; 3]>) -> DamagedBuilding {
    DamagedBuilding { col: id.col, row: id.row, index: id.index, stage, mark: mark.map(|p| p.map(to_cm)) }
}

/// Building `id`'s cells `blasted` and `fell`, by a blast `at` (cm), as a `Carved` entry.
fn carved_entry(id: ObjId, point: [i32; 3], blasted: Vec<u32>, fell: Vec<u32>) -> CarvedBuilding {
    CarvedBuilding { col: id.col, row: id.row, index: id.index, point, blasted, fell }
}

/// A `Built` message: the cubes `placed`, `removed` and `fell`, as lattice places.
fn built_message(live: bool, placed: Vec<(shared::construct::Pos, shared::construct::Cube)>, removed: Vec<shared::construct::Pos>, fell: Vec<shared::construct::Pos>) -> Built {
    let at = |[x, y, z]: shared::construct::Pos| CubePos { x, y, z };
    Built {
        tag: S_BUILT,
        live,
        placed: placed.into_iter().map(|([x, y, z], cube)| BuiltCube { x, y, z, color: cube.colour, material: cube.material }).collect(),
        removed: removed.into_iter().map(at).collect(),
        fell: fell.into_iter().map(at).collect(),
    }
}

pub struct Game {
    pub world: World,
    mechanics: Vec<Box<dyn Mechanic>>,
    outboxes: BTreeMap<u32, mpsc::Sender<Outgoing>>,
    /// Each player's voice channel, for those on one. Voice signaling only goes between players on
    /// the same code.
    voices: BTreeMap<u32, [u8; crate::profile::VOICE_CODE_CHARS]>,
    /// What each player has been sent, to diff their next snapshot against.
    replicas: BTreeMap<u32, Replica>,
    /// Players whose outbox rejected a reliable message this tick. Reliable messages carry state
    /// that is never repeated (kills, destroyed, damaged), so a client that missed one is out of
    /// sync for good; it is disconnected and rejoins with the catch-up instead.
    stalled: Vec<u32>,
    world_hash: u32,
    /// The client build this server hands out, as `welcome` names it (`served_build` in `main.rs`),
    /// or 0 when it serves none: the client then skips the check.
    pub build: u32,
    /// The world's scenario, if it has one (see `scenario`).
    pub scenario: Option<Scenario>,
    /// Who runs the armies of the world's battle, if it has one (see `battle`).
    pub(crate) director: Option<crate::battle::Director>,
    /// Where signed-in players' statistics go to be written down (`accounts::Accounts::writer`), when
    /// accounts are kept.
    pub stats_writer: Option<mpsc::UnboundedSender<crate::accounts::Save>>,
}

/// Queues a reliable message, noting the player as stalled when the outbox is full. A closed one
/// needs no note: its session is ending and removes the player itself.
fn send_reliable(outbox: &mpsc::Sender<Outgoing>, id: u32, bytes: &Bytes, stalled: &mut Vec<u32>) {
    if let Err(mpsc::error::TrySendError::Full(_)) = outbox.try_send(Outgoing::Reliable(bytes.clone())) {
        stalled.push(id);
    }
}

impl Game {
    /// A game from its first entity on, as a test makes one.
    #[cfg(test)]
    pub fn new(map: WorldFile, world_hash: u32) -> Result<Self> {
        Self::starting_at(map, world_hash, 1)
    }

    /// A game whose first entity is `first_id`: what a reset builds, past every id the game before it
    /// gave out, so nothing a session of that game still says can be taken for one of this one's.
    pub fn starting_at(map: WorldFile, world_hash: u32, first_id: u32) -> Result<Self> {
        let mut game = Self {
            world: World {
                tick: 0,
                physics: Physics::new(&map)?,
                trees_by_id: map.tree_ids.iter().enumerate().filter(|&(index, _)| map.trees[index].solid).map(|(index, &id)| (id, index)).collect(),
                lines_by_id: shared::world::line_pieces(&map.lines).into_iter().map(|piece| (piece.id, piece)).collect(),
                buildings_by_id: map.building_ids.iter().enumerate().map(|(index, &id)| (id, index)).collect(),
                object_hp: HashMap::new(),
                destroyed: Vec::new(),
                felled: Default::default(),
                fresh: Default::default(),
                carves: HashMap::new(),
                strained: HashMap::new(),
                reshaped: Default::default(),
                rubble: Vec::new(),
                craters: Default::default(),
                dug_tiles: Default::default(),
                pristine: Vec::new(),
                construct: Default::default(),
                construct_dirty: Default::default(),
                backpack: None,
                battle: None,
                deliveries: None,
                bus_calls: Vec::new(),
                traffic_calls: Vec::new(),
                traffic: 0.0,
                fleet: Default::default(),
                emergency_calls: Vec::new(),
                saves: Vec::new(),
                map,
                entities: Default::default(),
                nav: Default::default(),
                next_id: first_id,
                // A test's world is the same every run, so a test that fails does so every time.
                rng: if cfg!(test) { Rng::from_seed(0x9e37_79b9_7f4a_7c15) } else { Rng::from_time() },
                shots: Vec::new(),
                armor_hits: Vec::new(),
                marks: Vec::new(),
                bullets: Vec::new(),
                hooks: Default::default(),
            },
            mechanics: default_mechanics(),
            outboxes: BTreeMap::new(),
            voices: BTreeMap::new(),
            stalled: Vec::new(),
            replicas: BTreeMap::new(),
            world_hash,
            build: 0,
            scenario: None,
            director: None,
            stats_writer: None,
        };
        let names: Vec<&str> = game.mechanics.iter().map(|mechanic| mechanic.name()).collect();
        tracing::debug!(mechanics = ?names, "room created");
        for mechanic in &game.mechanics {
            mechanic.hooks(&mut game.world.hooks);
        }
        for mechanic in &mut game.mechanics {
            mechanic.on_start(&mut game.world);
        }
        Ok(game)
    }

    pub fn handle(&mut self, command: Command) {
        match command {
            Command::Join { outbox, reply, profile } => {
                let _ = reply.send(self.join(outbox, profile));
            }
            Command::Leave(id) => self.leave(id),
            // The loop builds the game anew; there is nothing of it for the game itself to do.
            Command::Reset => {}
            Command::Stats { account, reply } => {
                let tick = self.world.tick;
                let live = self.world.entities.all::<crate::mechanics::Account>().find(|(_, held)| held.id == account).map(|(_, held)| held.clone().save(tick).1);
                let _ = reply.send(live);
            }
            Command::Rtc { from, to, kind, json } => {
                // Signaling is retried by WebRTC itself, so a full outbox just sheds it: unlike
                // game state it must not cost the receiver their session. It only goes between two
                // players on the same voice channel, so nobody else can open a connection to them.
                if from != to
                    && self.voices.get(&from).is_some_and(|code| self.voices.get(&to) == Some(code))
                    && let Some(outbox) = self.outboxes.get(&to)
                {
                    let _ = outbox.try_send(Outgoing::Reliable(encode(&Rtc { tag: S_RTC, peer: from, kind, json }).into()));
                }
            }
            Command::Hands(id, hands) => {
                if let Some(mut player) = self.world.entities.get_mut::<Player>(id) {
                    player.fists = Some(hands);
                    player.fists_age = 0;
                }
            }
            Command::Aim(id, aim) => {
                if let Some(mut player) = self.world.entities.get_mut::<Player>(id) {
                    player.barrel = Some(aim);
                    player.barrel_age = 0;
                }
            }
            Command::Phone(id, phone) => crate::mechanics::phone(&mut self.world, id, phone),
            Command::Input(id, baseline, frames) => {
                if let Some(mut player) = self.world.entities.get_mut::<Player>(id) {
                    player.inputs.push(&frames);
                }
                if let Some(replica) = self.replicas.get_mut(&id) {
                    replica.acknowledge(baseline);
                }
            }
        }
    }

    fn join(&mut self, outbox: mpsc::Sender<Outgoing>, profile: Profile) -> Option<u32> {
        // People are the players with a connection; bots have their own room (`MAX_BOTS`).
        if self.outboxes.len() >= MAX_PLAYERS {
            return None;
        }
        let id = self.world.alloc_id();
        let welcome = encode(&Welcome { tag: S_WELCOME, version: PROTOCOL_VERSION, id, tick_rate: TICK_RATE as u8, snapshot_every: SNAPSHOT_EVERY as u8, world_hash: self.world_hash, build: self.build, rules: sim::RULES });
        if outbox.try_send(Outgoing::Reliable(welcome.into())).is_err() {
            return None;
        }
        let voice = profile.voice;
        let account = profile.account;
        let loadout = profile.loadout.map_or_else(starting_hotbar, hotbar_of);
        let name = if profile.name.is_empty() { format!("Player {id}") } else { profile.name };
        // In a battle they are on a side, wear its outfit and come on in its base.
        let side = self.world.battle.as_ref().map(|_| self.side_for(profile.side));
        let color = side.map(crate::battle::outfit).or(profile.color).unwrap_or((id % PLAYER_COLOR_COUNT as u32) as u8);
        let spawns: Vec<[i32; 2]> = profile.spawns.into_iter().filter(|&point| crate::mechanics::spawn_usable(&self.world.map, point)).collect();
        let spawns = match (side, &self.world.battle) {
            (Some(side), Some(battle)) => crate::battle::entries(&self.world, &battle.bases[side]),
            _ => spawns,
        };
        let mut player = Player::new(name, color, side.map_or(TEAM_NONE, |side| crate::battle::SIDES[side]), spawns, loadout);
        player.ape = profile.ape;
        // Something to spend at a dealer before the first delivery.
        player.score.cash = STARTING_CASH;
        self.world.entities.spawn(id, player);
        self.world.entities.insert(id, soldier_life());
        if let Some((account, stats)) = account {
            self.world.entities.insert(id, crate::mechanics::Account::new(account, stats, self.world.tick));
        }
        for message in self.catch_up() {
            send_reliable(&outbox, id, &Bytes::from(message), &mut self.stalled);
        }
        let joiner = encode(&Profiles { tag: S_PROFILES, players: vec![profile_entry(&self.world, id)] });
        self.broadcast(joiner);
        // Everyone else learns the joiner's starting cash: scores are only ever sent whole.
        let scores = encode(&self.scores());
        self.broadcast(scores);
        self.outboxes.insert(id, outbox);
        self.replicas.insert(id, Replica::default());
        if let Some(code) = voice {
            self.join_voice(id, code);
        }
        for mechanic in &mut self.mechanics {
            mechanic.on_join(&mut self.world, id);
        }
        let player = &self.world.entities.of::<Player>(id);
        tracing::info!(id, name = %player.name, spawns = player.spawns.len(), players = self.world.entities.count::<Player>(), "player joined");
        Some(id)
    }

    fn leave(&mut self, id: u32) {
        if !self.world.entities.has::<Player>(id) {
            return;
        }
        // What they were driving and how fast, m/s, before leaving takes them out of it: a fast vehicle's
        // driver is put right by more for every late input.
        let driving = self.world.entities.get::<Player>(id).and_then(|player| player.seat).filter(|seat| seat.index == 0).map(|seat| seat.vehicle);
        let vehicle_kind = driving.and_then(|vid| self.world.entities.get::<Vehicle>(vid)).map(|vehicle| vehicle.kind);
        let vehicle_speed = driving.and_then(|vid| self.world.physics.car_pose(vid)).map(|pose| shared::vec3::length(pose.velocity).round());
        for mechanic in &mut self.mechanics {
            mechanic.on_leave(&mut self.world, id);
        }
        // How their inputs and snapshots fared, for telling a bad connection from a bad client.
        let (frames_dropped, underruns) = self.world.entities.get::<Player>(id).map_or((0, 0), |player| (player.inputs.dropped, player.inputs.underruns));
        let snapshots_skipped = self.replicas.get(&id).map_or(0, |replica| replica.skipped);
        self.world.entities.despawn(id);
        self.send_saves();
        self.outboxes.remove(&id);
        self.replicas.remove(&id);
        // The others on their channel close the connection on `leave`.
        self.voices.remove(&id);
        self.broadcast(encode(&Leave { tag: S_LEAVE, id }));
        tracing::info!(id, frames_dropped, underruns, snapshots_skipped, ?vehicle_kind, ?vehicle_speed, players = self.world.entities.count::<Player>(), "player left");
    }

    /// Takes every connected player out, saving what they have earned: dropping their outboxes ends
    /// their sessions, and their clients join again. Returns the first id nothing in this game has had.
    pub fn close(&mut self) -> u32 {
        for id in self.outboxes.keys().copied().collect::<Vec<_>>() {
            self.leave(id);
        }
        self.world.next_id
    }

    /// Puts `id` on voice channel `code` and introduces them and everyone already on it to each other
    /// (`RTC_JOIN`), so each pair can open a WebRTC connection. Sent reliably: a lost introduction
    /// would leave the pair deaf to each other for good.
    fn join_voice(&mut self, id: u32, code: [u8; crate::profile::VOICE_CODE_CHARS]) {
        let others: Vec<u32> = self.voices.iter().filter(|&(_, other)| *other == code).map(|(&other, _)| other).collect();
        self.voices.insert(id, code);
        let Some(outbox) = self.outboxes.get(&id) else { return };
        for other in others {
            let to_joiner = Bytes::from(encode(&Rtc { tag: S_RTC, peer: other, kind: RTC_JOIN, json: String::new() }));
            send_reliable(outbox, id, &to_joiner, &mut self.stalled);
            if let Some(theirs) = self.outboxes.get(&other) {
                let to_other = Bytes::from(encode(&Rtc { tag: S_RTC, peer: id, kind: RTC_JOIN, json: String::new() }));
                send_reliable(theirs, other, &to_other, &mut self.stalled);
            }
        }
    }

    /// The room's mechanic of type `M`, for a test that looks inside it.
    #[cfg(test)]
    pub fn mechanic<M: 'static>(&self) -> Option<&M> {
        self.mechanics.iter().find_map(|mechanic| mechanic.inside()?.downcast_ref::<M>())
    }

    /// Runs `with` on the room's mechanic of type `M` and its world, for a test that reaches into it.
    #[cfg(test)]
    pub fn with_mechanic<M: 'static, R>(&mut self, with: impl FnOnce(&mut M, &mut World) -> R) -> R {
        let mechanic = self.mechanics.iter_mut().find_map(|mechanic| mechanic.inside_mut()?.downcast_mut::<M>()).expect("the room runs it");
        with(mechanic, &mut self.world)
    }

    /// Which side of the battle someone who asked for `wanted` is on: that one, or the one with fewer people.
    fn side_for(&self, wanted: Option<u8>) -> usize {
        let people = |side: usize| self.outboxes.keys().filter(|&&id| self.world.entities.get::<Player>(id).is_some_and(|player| player.team == crate::battle::SIDES[side])).count();
        wanted.and_then(crate::battle::side_of).unwrap_or_else(|| usize::from(people(1) < people(0)))
    }

    /// Starts `battle` between two armies like `army`.
    pub fn start_battle(&mut self, battle: crate::battle::Battle, army: crate::battle::Army) {
        self.world.battle = Some(battle.clone());
        self.director = Some(crate::battle::Director::muster(self, &battle, army));
    }

    /// Tells everyone what has just changed in `battle`, where the sides `held` as many points as this: who
    /// took what, or who won, to each side in its own words.
    pub fn battle_news(&mut self, battle: &crate::battle::Battle, held: [usize; 2]) {
        use crate::battle::{Outcome, SIDES};
        const NAMES: [&str; 2] = ["Blue", "Red"];
        if let Some(side) = [0, 1].into_iter().find(|&side| battle.held[side] > held[side]) {
            self.notice(NOTICE_SAY, &format!("{} has taken {}", NAMES[side], battle.front(side).name));
        }
        let Some((outcome, _)) = battle.ended else { return self.send_front(battle) };
        let why = |winner: usize| {
            if battle.taking[winner] >= 1.0 { format!("{} has taken {}", NAMES[winner], battle.bases[1 - winner].name) } else { format!("Time is up: {} holds more of the line", NAMES[winner]) }
        };
        for (&id, outbox) in &self.outboxes {
            let side = self.world.entities.get::<Player>(id).and_then(|player| crate::battle::side_of(player.team));
            let (kind, text) = match outcome {
                Outcome::Draw => (NOTICE_SAY, "Time is up: a draw".to_owned()),
                Outcome::Won(winner) => (if side.is_some_and(|side| SIDES[side] == SIDES[winner]) { NOTICE_WON } else { NOTICE_LOST }, why(winner)),
            };
            send_reliable(outbox, id, &Bytes::from(encode(&Notice { tag: S_NOTICE, kind, text })), &mut self.stalled);
        }
        self.send_front(battle);
    }

    /// Tells everyone how `battle` stands, each side with where its own vehicles are.
    pub fn send_front(&mut self, battle: &crate::battle::Battle) {
        use crate::battle::{Enlisted, Outcome, Spotted, SIDES, side_of};
        let last = battle.points.len() + 1;
        let place = |n: usize| {
            let (place, owner) = match n {
                0 => (&battle.bases[0], Some(0)),
                _ if n == last => (&battle.bases[1], Some(1)),
                _ => (&battle.points[n - 1], battle.owner(n - 1)),
            };
            let taker = [0, 1].into_iter().filter(|&side| battle.target(side) == place && battle.taking[side] > 0.0).max_by(|&a, &b| battle.taking[a].total_cmp(&battle.taking[b]));
            FrontPlace {
                name: place.name.clone(),
                x: to_cm(place.at[0]),
                z: to_cm(place.at[1]),
                radius: (place.radius * 100.0) as u16,
                owner: owner.map_or(0, |side| SIDES[side]),
                taker: taker.map_or(0, |side| SIDES[side]),
                progress: taker.map_or(0, |side| (battle.taking[side] * 255.0) as u8),
                contested: [0, 1].into_iter().any(|side| battle.target(side) == place && battle.contested[side]),
            }
        };
        let places: Vec<FrontPlace> = (0..=last).map(place).collect();
        let fronts = [0, 1].map(|side| {
            let vehicles = self.world.entities.all::<Enlisted>().filter(|&(vid, enlisted)| enlisted.0 == SIDES[side] && !self.world.entities.dead(vid));
            let seen = self.world.entities.all::<Spotted>().filter(|&(vid, spotted)| spotted.marked(side, self.world.tick) && !self.world.entities.dead(vid));
            let where_is = |id: u32| {
                let [x, _, z] = self.world.physics.car_pose(id)?.position;
                Some(FrontVehicle { id, kind: self.world.entities.get::<Vehicle>(id)?.kind, x: to_cm(x), z: to_cm(z) })
            };
            let front = Front {
                tag: S_FRONT,
                places: places.clone(),
                left: battle.left.div_ceil(TICK_RATE) as u16,
                blue_kills: battle.kills[0] as u16,
                red_kills: battle.kills[1] as u16,
                outcome: match battle.ended {
                    Some((Outcome::Won(winner), _)) => SIDES[winner],
                    Some((Outcome::Draw, _)) => BATTLE_DRAW,
                    None => 0,
                },
                vehicles: vehicles.filter_map(|(id, _)| where_is(id)).collect(),
                seen: seen.filter_map(|(id, _)| where_is(id)).collect(),
            };
            Bytes::from(encode(&front))
        });
        for (&id, outbox) in &self.outboxes {
            if let Some(side) = self.world.entities.get::<Player>(id).and_then(|player| side_of(player.team)) {
                send_reliable(outbox, id, &fronts[side], &mut self.stalled);
            }
        }
    }

    /// Whether the battle is over and its result has been shown, so that the world is to be put back.
    fn battle_over(&self) -> bool {
        self.world.battle.as_ref().is_some_and(crate::battle::Battle::over)
    }

    /// Adds a bot living at `home` on `team` (`TEAM_BOTS` or above) that walks round `route`
    /// (`[x, z]`, metres; empty makes one up). It is a player with no connection: `Bots` writes its
    /// input, and everything else treats it as anyone else. `None` when there are `MAX_BOTS` already.
    pub fn add_bot(&mut self, home: [f32; 2], team: u8, route: Vec<[f32; 2]>) -> Option<u32> {
        let name = format!("Bot {}", self.bots() + 1);
        self.add_bot_as(name, home, team, route)
    }

    /// How many bots there are, not counting the police, who have a soldier's mind too but no place
    /// in `MAX_BOTS`.
    fn bots(&self) -> usize {
        self.world.entities.count::<Bot>() - self.world.entities.count::<crate::mechanics::Officer>()
    }

    /// `add_bot`, under `name`.
    pub fn add_bot_as(&mut self, name: String, home: [f32; 2], team: u8, route: Vec<[f32; 2]>) -> Option<u32> {
        if self.bots() >= MAX_BOTS {
            return None;
        }
        let id = self.world.alloc_id();
        let team = team.max(TEAM_BOTS);
        // One outfit per team, so a squad reads as one.
        let color = crate::battle::side_of(team).map_or(team.wrapping_mul(5) % PLAYER_COLOR_COUNT, crate::battle::outfit);
        // One in `ANTI_TANK_ONE_IN` carries a Carl Gustaf, for the tanks: by its id, so a squad's are
        // spread through it and nothing else's dice change.
        let hotbar = if (id + 1).is_multiple_of(ANTI_TANK_ONE_IN) { anti_tank_hotbar() } else { starting_hotbar() };
        self.world.entities.spawn(id, Player::new(name, color, team, vec![home.map(to_cm)], hotbar));
        let temper = Temper::rolled(|| self.world.rng.next_f64() as f32);
        self.world.entities.insert(id, (soldier_life(), Bot { temper, ..Bot::new(home, route) }));
        for mechanic in &mut self.mechanics {
            mechanic.on_join(&mut self.world, id);
        }
        // Scores are only ever sent whole, to joiners; a bot's starts at zero on every client anyway.
        self.broadcast(encode(&Profiles { tag: S_PROFILES, players: vec![profile_entry(&self.world, id)] }));
        tracing::info!(id, team, x = home[0], z = home[1], "bot added");
        Some(id)
    }

    /// Raises a zombie at `at` (`[x, z]`, metres) on `TEAM_ZOMBIES`: a player with no connection and
    /// empty hands, whose input `Zombies` writes (GAME-MODES.md#zombies). Each has a shambling pace of its own,
    /// and one in `ZOMBIE_RUNNER_ONE_IN` runs. `None` when there are `MAX_ZOMBIES` up already.
    pub fn add_zombie(&mut self, at: [f32; 2]) -> Option<u32> {
        use crate::mechanics::Zombie;
        if self.world.entities.count::<Zombie>() >= MAX_ZOMBIES {
            return None;
        }
        let id = self.world.alloc_id();
        let rng = &mut self.world.rng;
        let pace = (f64::from(ZOMBIE_PACE[0]) + rng.next_f64() * f64::from(ZOMBIE_PACE[1] - ZOMBIE_PACE[0])).round() as i8;
        let runner = rng.next_u64().is_multiple_of(u64::from(ZOMBIE_RUNNER_ONE_IN));
        let yaw = rng.next_f64() as f32 * std::f32::consts::TAU;
        self.world.entities.spawn(id, Player::new("Zombie".into(), 0, TEAM_ZOMBIES, vec![at.map(to_cm)], hotbar_of([shared::items::ITEM_NONE; HOTBAR_SLOTS])));
        self.world.entities.insert(id, (soldier_life(), Zombie::new(pace, runner, yaw)));
        for mechanic in &mut self.mechanics {
            mechanic.on_join(&mut self.world, id);
        }
        self.broadcast(encode(&Profiles { tag: S_PROFILES, players: vec![profile_entry(&self.world, id)] }));
        Some(id)
    }

    /// Answers what `Buses` asked for this tick: a driver for each fresh bus, and the dead ones gone.
    fn staff_buses(&mut self) {
        use crate::mechanics::{Bus, BusCall, BusDriver, seat};
        for call in std::mem::take(&mut self.world.bus_calls) {
            match call {
                BusCall::Hire(vid) => {
                    let Some(pose) = self.world.physics.car_pose(vid) else { continue };
                    let id = self.world.alloc_id();
                    let at = [pose.position[0], pose.position[2]];
                    // A civilian: on no team, with empty hands, and no coming back from the dead.
                    self.world.entities.spawn(id, Player::new("Bus driver".into(), 0, TEAM_NONE, vec![at.map(to_cm)], hotbar_of([shared::items::ITEM_NONE; HOTBAR_SLOTS])));
                    self.world.entities.insert(id, (soldier_life(), BusDriver));
                    self.world.entities.remove::<crate::entities::Respawn>(id);
                    for mechanic in &mut self.mechanics {
                        mechanic.on_join(&mut self.world, id);
                    }
                    self.broadcast(encode(&Profiles { tag: S_PROFILES, players: vec![profile_entry(&self.world, id)] }));
                    if seat(&mut self.world, id, vid, 0)
                        && let Some(mut bus) = self.world.entities.get_mut::<Bus>(vid)
                    {
                        bus.driver = Some(id);
                    } else {
                        // Someone took the seat first: the bus is theirs, and `Buses` sees it has no driver.
                        self.leave(id);
                    }
                }
                BusCall::Dismiss(id) => {
                    if self.world.entities.has::<BusDriver>(id) {
                        self.leave(id);
                    }
                }
            }
        }
    }

    /// Answers what `Traffic` and `Civilians` asked for this tick: drivers out of their cars made
    /// civilians, under the same id so that everyone sees the same person get out, and civilians gone.
    fn street(&mut self) {
        use crate::entities::Health;
        use crate::mechanics::{Civilian, TrafficCall, Wounds};
        for call in std::mem::take(&mut self.world.traffic_calls) {
            match call {
                TrafficCall::Afoot { driver: id, feet, yaw, hands_up, threat } => {
                    // What they took at the wheel goes with them.
                    let hp = self.world.entities.get::<Health>(id).map_or(PLAYER_MAX_HP, |health| health.hp);
                    let wounds = self.world.entities.get::<Wounds>(id).copied();
                    self.world.entities.despawn(id);
                    let rng = &mut self.world.rng;
                    // The colour they were drawn in at the wheel, where they had no profile: their id's.
                    let color = (id % u32::from(PLAYER_COLOR_COUNT)) as u8;
                    let slant = (rng.next_f64() as f32 * 2.0 - 1.0) * crate::mechanics::CIVILIAN_SLANT;
                    // A civilian: on no team, with empty hands, and no coming back from the dead.
                    self.world.entities.spawn(id, Player::new("Civilian".into(), color, TEAM_NONE, vec![[feet[0], feet[2]].map(to_cm)], hotbar_of([shared::items::ITEM_NONE; HOTBAR_SLOTS])));
                    self.world.entities.insert(id, (soldier_life(), Civilian::new(yaw, threat, hands_up, slant)));
                    self.world.entities.remove::<crate::entities::Respawn>(id);
                    for mechanic in &mut self.mechanics {
                        mechanic.on_join(&mut self.world, id);
                    }
                    // Beside the car's door, not at a spawn point.
                    if let Some(mut player) = self.world.entities.get_mut::<Player>(id) {
                        player.character.position = [feet[0], feet[1] + sim::STANDING_Y, feet[2]];
                        player.character.yaw = yaw;
                        player.surrendered = hands_up > 0;
                    }
                    if let Some(mut health) = self.world.entities.get_mut::<Health>(id) {
                        health.hp = hp;
                    }
                    if let Some(wounds) = wounds {
                        self.world.entities.insert(id, wounds);
                    }
                    self.broadcast(encode(&Profiles { tag: S_PROFILES, players: vec![profile_entry(&self.world, id)] }));
                }
                TrafficCall::Gone(id) => {
                    if self.world.entities.has::<Civilian>(id) {
                        self.leave(id);
                    }
                }
            }
        }
    }

    /// Answers what `Emergency` asked for this tick: medics out of their ambulance and officers out
    /// of their car, each a player with no connection, and those who are back aboard or gone.
    fn crew(&mut self) {
        use crate::mechanics::{EmergencyCall, Medic, Officer, TEAM_SERVICES, officer_loadout};
        for call in std::mem::take(&mut self.world.emergency_calls) {
            match call {
                EmergencyCall::Medic { id, feet, yaw, medic } => {
                    // The one who sat in the ambulance, if anyone was seen to: what they took goes with them.
                    let hp = self.crew_hp(id);
                    // Nobody's enemy, with empty hands, and no coming back from the dead.
                    self.world.entities.spawn(id, Player::new("Medic".into(), 0, TEAM_SERVICES, vec![[feet[0], feet[2]].map(to_cm)], hotbar_of([shared::items::ITEM_NONE; HOTBAR_SLOTS])));
                    self.world.entities.insert(id, (soldier_life(), *medic));
                    self.world.entities.remove::<crate::entities::Respawn>(id);
                    for mechanic in &mut self.mechanics {
                        mechanic.on_join(&mut self.world, id);
                    }
                    // Beside the ambulance's door, not at a spawn point.
                    if let Some(mut player) = self.world.entities.get_mut::<Player>(id) {
                        player.character.position = [feet[0], feet[1] + sim::STANDING_Y, feet[2]];
                        player.character.yaw = yaw;
                    }
                    self.crew_health(id, hp);
                    self.broadcast(encode(&Profiles { tag: S_PROFILES, players: vec![profile_entry(&self.world, id)] }));
                }
                EmergencyCall::Officer { id, feet, yaw, officer } => {
                    let hp = self.crew_hp(id);
                    // Armed, and after one person only; no coming back from the dead either.
                    self.world.entities.spawn(id, Player::new("Police".into(), 0, TEAM_SERVICES, vec![[feet[0], feet[2]].map(to_cm)], hotbar_of(officer_loadout(officer.heavy, officer.seat))));
                    // A soldier's mind too, for when it comes to shooting (`Officer::armed`): steady,
                    // a fair shot, and at home where they got out.
                    let temper = Temper::rolled(|| self.world.rng.next_f64() as f32);
                    let mut mind = Bot { temper: Temper { courage: temper.courage.max(OFFICER_COURAGE), ..temper }, yaw, ..Bot::new([feet[0], feet[2]], vec![[feet[0], feet[2]]]) };
                    mind.aim.skill = OFFICER_SKILL;
                    self.world.entities.insert(id, (soldier_life(), *officer, mind));
                    self.world.entities.remove::<crate::entities::Respawn>(id);
                    for mechanic in &mut self.mechanics {
                        mechanic.on_join(&mut self.world, id);
                    }
                    if let Some(mut player) = self.world.entities.get_mut::<Player>(id) {
                        player.character.position = [feet[0], feet[1] + sim::STANDING_Y, feet[2]];
                        player.character.yaw = yaw;
                    }
                    self.crew_health(id, hp);
                    self.broadcast(encode(&Profiles { tag: S_PROFILES, players: vec![profile_entry(&self.world, id)] }));
                }
                EmergencyCall::Gone(id) => {
                    if self.world.entities.has::<Medic>(id) || self.world.entities.has::<Officer>(id) {
                        self.leave(id);
                    }
                }
                EmergencyCall::Aboard { id, vehicle, seat, kind } => {
                    if !(self.world.entities.has::<Medic>(id) || self.world.entities.has::<Officer>(id)) {
                        continue;
                    }
                    // Out of the game as a player, without a word to the clients: the same person sits
                    // in the vehicle now, a driver of the traffic, and they keep drawing them.
                    let hp = self.world.entities.get::<crate::entities::Health>(id).map_or(PLAYER_MAX_HP, |health| health.hp);
                    for mechanic in &mut self.mechanics {
                        mechanic.on_leave(&mut self.world, id);
                    }
                    self.world.entities.despawn(id);
                    crate::mechanics::seat_crew(&mut self.world, id, vehicle, seat, kind, hp);
                }
            }
        }
    }

    /// What crew member `id`, who sat in their vehicle as a driver of the traffic does, has left,
    /// and them gone from their seat: they come out as a medic or an officer under the same id.
    fn crew_hp(&mut self, id: u32) -> Option<u8> {
        let hp = self.world.entities.get::<crate::entities::Health>(id).map(|health| health.hp);
        if self.world.entities.has::<crate::mechanics::Driver>(id) {
            self.world.entities.despawn(id);
        }
        hp
    }

    /// Crew member `id`, just out, keeps the health `hp` they had in their seat.
    fn crew_health(&mut self, id: u32, hp: Option<u8>) {
        if let (Some(hp), Some(mut health)) = (hp, self.world.entities.get_mut::<crate::entities::Health>(id)) {
            health.hp = hp;
        }
    }

    /// Takes zombie `id` out of the game, as if it had left. Anyone else is left alone.
    pub fn remove_zombie(&mut self, id: u32) {
        if crate::mechanics::is_zombie(&self.world, id) {
            self.leave(id);
        }
    }

    /// Parks a tank at `at` and puts a crew of two bots of `team` in it, named `names`: a driver
    /// who drives it round `route` (`[x, z]`, metres; empty is along the nearest road) and a
    /// gunner. Each lives beside where the tank stands, and gets back in when it comes back from
    /// dying. Returns the tank and its driver and gunner, or `None` when there is no room for two
    /// more bots or for the tank, or it does not fit there.
    pub fn add_crew(&mut self, names: [String; 2], at: [f32; 2], team: u8, route: Vec<[f32; 2]>) -> Option<(u32, [u32; 2])> {
        use crate::mechanics::{DRIVER, GUNNER, add_tank, nearest_waypoint, road_route, seat};
        if self.bots() + 2 > MAX_BOTS {
            return None;
        }
        let route = if route.is_empty() { road_route(&self.world.map, at) } else { route };
        let next = nearest_waypoint(&route, at);
        // Facing the first waypoint, or along the route when it starts right there.
        let toward = route.get(next).filter(|p| (p[0] - at[0]).hypot(p[1] - at[1]) > 3.0).or_else(|| route.get((next + 1) % route.len()));
        let yaw = toward.map_or(0.0, |p| (-(p[0] - at[0])).atan2(-(p[1] - at[1])));
        let vid = add_tank(&mut self.world, at, yaw)?;
        // Their homes: beside the tank, clear of its hull.
        let (sin, cos) = yaw.sin_cos();
        let home = [at[0] + cos * 4.0, at[1] - sin * 4.0];
        let [driver_name, gunner_name] = names;
        let mut crew = [0; 2];
        for (slot, (name, index)) in [(driver_name, DRIVER), (gunner_name, GUNNER)].into_iter().enumerate() {
            let id = self.add_bot_as(name, home, team, route.clone()).expect("room checked above");
            let mut bot = self.world.entities.get_mut::<Bot>(id).expect("just added");
            bot.crew = Some(Crew { vehicle: vid, seat: index });
            bot.next = next;
            bot.yaw = yaw;
            seat(&mut self.world, id, vid, index);
            crew[slot] = id;
        }
        tracing::info!(vid, driver = crew[0], gunner = crew[1], "tank crew added");
        Some((vid, crew))
    }

    /// Takes bot `id` out of the game, as if it had left. Anyone else is left alone.
    pub fn remove_bot(&mut self, id: u32) {
        if self.world.entities.has::<Bot>(id) {
            self.leave(id);
        }
    }

    /// Tells everyone something: a `Notice` of `kind` (`NOTICE_*`).
    pub fn notice(&mut self, kind: u8, text: &str) {
        self.broadcast(encode(&Notice { tag: S_NOTICE, kind, text: text.into() }));
    }

    /// A notice for player `id` alone.
    pub fn tell(&mut self, id: u32, kind: u8, text: &str) {
        if let Some(outbox) = self.outboxes.get(&id) {
            send_reliable(outbox, id, &Bytes::from(encode(&Notice { tag: S_NOTICE, kind, text: text.into() })), &mut self.stalled);
        }
    }

    /// One fixed simulation step.
    pub fn step(&mut self) {
        self.step_timed(None);
    }

    /// `step`, adding to `timed` when given (for the benches) what each mechanic's `on_tick` took, one
    /// entry a mechanic in order, then what came after them up to the snapshots, then the snapshots.
    pub(crate) fn step_timed(&mut self, mut timed: Option<&mut [std::time::Duration]>) {
        let count = self.mechanics.len();
        for id in self.world.entities.ids::<With<Player>>() {
            let mut player = self.world.entities.of_mut::<Player>(id);
            let consumed = player.inputs.pop();
            player.input = consumed.input;
            if consumed.fresh {
                player.ack = consumed.input.seq();
            }
        }
        for (index, mechanic) in self.mechanics.iter_mut().enumerate() {
            let started = timed.is_some().then(std::time::Instant::now);
            mechanic.on_tick(&mut self.world, TICK_DT);
            if let (Some(timed), Some(started)) = (timed.as_deref_mut(), started) {
                timed[index] += started.elapsed();
            }
        }
        let after = timed.is_some().then(std::time::Instant::now);
        self.staff_buses();
        self.street();
        self.crew();
        if let Some(mut scenario) = self.scenario.take() {
            scenario.tick(self);
            self.scenario = Some(scenario);
        }
        if let Some(mut director) = self.director.take() {
            director.tick(self);
            self.director = Some(director);
        }
        for mechanic in &mut self.mechanics {
            mechanic.react(&mut self.world);
        }
        self.broadcast_kills();
        self.send_hits();
        self.send_armor_hits();
        self.broadcast_destroyed();
        self.broadcast_damaged();
        self.broadcast_carved();
        self.broadcast_cratered();
        self.heal();
        self.broadcast_built();
        self.broadcast_gates();
        self.broadcast_washed();
        self.broadcast_ordered();
        self.broadcast_backpack();
        self.send_deliveries();
        for text in std::mem::take(&mut self.world.fresh.said) {
            self.notice(NOTICE_SAY, &text);
        }
        for (to, text) in std::mem::take(&mut self.world.fresh.told) {
            if let Some(outbox) = self.outboxes.get(&to) {
                send_reliable(outbox, to, &Bytes::from(encode(&Notice { tag: S_NOTICE, kind: NOTICE_SAY, text })), &mut self.stalled);
            }
        }
        self.drop_stalled();
        self.send_saves();
        crate::events::update(&mut self.world.entities.ecs);
        self.world.tick = self.world.tick.wrapping_add(1);
        crate::mechanics::record_trails(&mut self.world);
        if let (Some(timed), Some(after)) = (timed.as_deref_mut(), after) {
            timed[count] += after.elapsed();
        }
        if self.world.tick.is_multiple_of(SNAPSHOT_EVERY) {
            let started = timed.is_some().then(std::time::Instant::now);
            self.send_snapshots();
            if let (Some(timed), Some(started)) = (timed, started) {
                timed[count + 1] += started.elapsed();
            }
        }
    }

    /// Hands the statistics the tick asked to have written down to the writer, if there is one.
    fn send_saves(&mut self) {
        for save in self.world.saves.drain(..) {
            if let Some(writer) = &self.stats_writer {
                let _ = writer.send(save);
            }
        }
    }

    /// Queues `message` for everyone, reliably.
    fn broadcast(&mut self, message: Vec<u8>) {
        let bytes = Bytes::from(message);
        for (&to, outbox) in &self.outboxes {
            send_reliable(outbox, to, &bytes, &mut self.stalled);
        }
    }

    /// Disconnects players that missed a reliable message; dropping the outbox ends their session.
    fn drop_stalled(&mut self) {
        for id in std::mem::take(&mut self.stalled) {
            if self.outboxes.contains_key(&id) {
                tracing::warn!(id, "outbox full, dropping player");
                self.leave(id);
            }
        }
    }

    /// Tells everyone about the buildings and trees destroyed this tick, as one message.
    fn broadcast_destroyed(&mut self) {
        if self.world.fresh.destroyed.is_empty() {
            return;
        }
        let entries = self.world.fresh.destroyed.drain(..).map(|(object, yaw, force)| destroyed_entry(object, yaw, force, GROWN_LOG)).collect();
        self.broadcast(encode(&Destroyed { tag: S_DESTROYED, objects: entries }));
    }

    /// Tells everyone which cells blasts took out of buildings this tick, as one message.
    fn broadcast_carved(&mut self) {
        self.world.flush_buildings();
        if self.world.fresh.carved.is_empty() {
            return;
        }
        let entries = self.world.fresh.carved.drain(..).map(|(id, at, cut)| carved_entry(id, at, cut.blasted, cut.fell)).collect();
        self.broadcast(encode(&Carved { tag: S_CARVED, live: true, buildings: entries }));
    }

    /// Tells everyone which craters shells dug this tick, as one message.
    fn broadcast_cratered(&mut self) {
        if self.world.fresh.craters.is_empty() {
            return;
        }
        let craters = std::mem::take(&mut self.world.fresh.craters);
        self.broadcast(encode(&Cratered { tag: S_CRATERED, live: true, craters }));
    }

    /// Once every `HEAL_CHECK_TICKS`, heals the dug ground (DESTRUCTION.md#craters, "Healing") and grows back the
    /// felled trees and mends the broken fences and walls (DESTRUCTION.md#regrowth) that nobody can see and
    /// nothing stands on, and tells everyone what changed.
    fn heal(&mut self) {
        if !self.world.tick.is_multiple_of(HEAL_CHECK_TICKS) {
            return;
        }
        let (eyes, things) = self.watchers();
        // A vehicle left out of fuel goes home by the same rule: when nobody is near enough to see it go (VEHICLES.md#fuel).
        crate::mechanics::reclaim_stranded(&mut self.world, &eyes);
        if self.world.dug_tiles.is_empty() && !self.world.regrowing() {
            return;
        }
        let tiles = self.world.heal_craters(&eyes, &things);
        if !tiles.is_empty() {
            self.broadcast(encode(&Healed { tag: S_HEALED, tiles }));
        }
        let objects = self.world.regrow(&eyes, &things);
        if !objects.is_empty() {
            self.broadcast(encode(&Regrown { tag: S_REGROWN, objects }));
        }
    }

    /// Where the players at a screen look from, `(x, z)` metres: their soldier, and what they sit in or
    /// fly. Then where everything stands that the world healing would bury or grow through: every
    /// soldier, bots too, every vehicle, and every other thing placed in the world.
    fn watchers(&self) -> (Vec<[f32; 2]>, Vec<[f32; 2]>) {
        let world = &self.world;
        let flat = |p: [f32; 3]| [p[0], p[2]];
        let eyes: Vec<[f32; 2]> = self
            .outboxes
            .keys()
            .filter_map(|&id| world.entities.get::<Player>(id))
            .flat_map(|player| {
                let seat = player.seat.as_ref().and_then(|seat| world.physics.car_pose(seat.vehicle)).map(|pose| flat(pose.position));
                std::iter::once(flat(player.character.position)).chain(seat)
            })
            .collect();
        let mut things: Vec<[f32; 2]> = world.entities.all::<Player>().map(|(_, player)| flat(player.character.position)).collect();
        things.extend(world.entities.ids::<With<Vehicle>>().into_iter().filter_map(|id| world.physics.car_pose(id)).map(|pose| flat(pose.position)));
        things.extend(world.entities.all::<crate::entities::Transform>().map(|(_, t)| flat(t.position)));
        (eyes, things)
    }

    /// Gives the cubes that changed this tick their colliders, and tells everyone what changed, as one message.
    fn broadcast_built(&mut self) {
        self.world.flush_construct();
        if self.world.fresh.built.is_empty() {
            return;
        }
        let FreshBuilt { placed, removed, fell } = std::mem::take(&mut self.world.fresh.built);
        self.broadcast(encode(&built_message(true, placed, removed, fell)));
    }

    /// Tells everyone which gates were opened or shut this tick, as one message.
    fn broadcast_gates(&mut self) {
        if self.world.fresh.gates.is_empty() {
            return;
        }
        let gates = self.world.fresh.gates.drain(..).map(|(id, door, open)| GateState { col: id.col, row: id.row, index: id.index, door: door as u16, open }).collect();
        self.broadcast(encode(&Gates { tag: S_GATES, live: true, gates }));
    }

    /// Tells everyone which vehicles came out of a wash this tick, as one message.
    fn broadcast_washed(&mut self) {
        if self.world.fresh.washed.is_empty() {
            return;
        }
        let vehicles = std::mem::take(&mut self.world.fresh.washed);
        self.broadcast(encode(&Washed { tag: S_WASHED, vehicles }));
    }

    /// Tells everyone who bought what at a dealer this tick, and who sold what to one.
    fn broadcast_ordered(&mut self) {
        for ordered in std::mem::take(&mut self.world.fresh.ordered) {
            self.broadcast(encode(&ordered));
        }
        for sold in std::mem::take(&mut self.world.fresh.sold) {
            self.broadcast(encode(&sold));
        }
    }

    /// Tells everyone where the backpack's circle is, when its mechanic has something to say.
    fn broadcast_backpack(&mut self) {
        let Some(circle) = self.world.backpack.as_mut().and_then(|state| state.fresh.take()) else { return };
        self.broadcast(encode(&circle));
    }

    /// Tells everyone who delivered what, then each player whose phone changed what it shows now: in
    /// that order, so a job gone from a phone is known to have been delivered, not to have spoiled.
    fn send_deliveries(&mut self) {
        let Some(state) = self.world.deliveries.as_mut() else { return };
        let (phones, delivered) = (std::mem::take(&mut state.phones), std::mem::take(&mut state.delivered));
        for message in delivered {
            self.broadcast(encode(&message));
        }
        for (to, jobs) in phones {
            if let Some(outbox) = self.outboxes.get(&to) {
                send_reliable(outbox, to, &Bytes::from(encode(&jobs)), &mut self.stalled);
            }
        }
    }

    /// Tells everyone about the buildings hurt this tick, as one message.
    fn broadcast_damaged(&mut self) {
        if self.world.fresh.damaged.is_empty() {
            return;
        }
        let entries = self.world.fresh.damaged.drain(..).map(|(id, stage, mark)| damaged_entry(id, stage, mark)).collect();
        self.broadcast(encode(&shared::protocol::Damaged { tag: S_DAMAGED, buildings: entries }));
    }

    /// Tells each player about the hits they dealt or took this tick, amounts summed per kind.
    fn send_hits(&mut self) {
        let mut merged: Vec<(u32, Hit)> = Vec::new();
        for (to, hit) in feedback::hits(&self.world) {
            match merged.iter_mut().find(|(t, h)| *t == to && h.role == hit.role && h.kind == hit.kind && h.target == hit.target) {
                Some((_, sum)) => sum.amount = sum.amount.saturating_add(hit.amount),
                None => merged.push((to, hit)),
            }
        }
        for (to, hit) in merged {
            if let Some(outbox) = self.outboxes.get(&to) {
                send_reliable(outbox, to, &Bytes::from(encode(&hit)), &mut self.stalled);
            }
        }
    }

    /// Tells whoever fired each round that met a vehicle's armour this tick, and its crew, what it did.
    fn send_armor_hits(&mut self) {
        for hit in std::mem::take(&mut self.world.armor_hits) {
            let aboard: Vec<u32> = self.world.entities.get::<Seats>(hit.vehicle).map(|seats| seats.riders().collect()).unwrap_or_default();
            let [x, y, z] = hit.point.map(to_cm);
            let message = |role| Armor { tag: S_ARMOR, role, vehicle: hit.vehicle, result: hit.result, hurt: hit.inside.hurt, gone: hit.inside.gone, killed: hit.inside.killed, x, y, z };
            let to = hit.attacker.filter(|by| !aboard.contains(by)).map(|by| (by, HIT_DEALT)).into_iter().chain(aboard.iter().map(|&rider| (rider, HIT_TAKEN)));
            for (id, role) in to {
                if let Some(outbox) = self.outboxes.get(&id) {
                    send_reliable(outbox, id, &Bytes::from(encode(&message(role))), &mut self.stalled);
                }
            }
        }
    }

    /// Tells everyone about the kills mechanics recorded this tick.
    fn broadcast_kills(&mut self) {
        for kill in feedback::kills(&self.world) {
            self.broadcast(encode(&kill));
        }
    }

}


/// Runs the game loop until every command sender is gone. `rebuild` makes the game anew, its first
/// entity the id given, for a `Command::Reset`.
pub async fn run(mut game: Game, mut commands: mpsc::Receiver<Command>, rebuild: impl Fn(u32) -> Result<Game>) {
    let mut ticker = interval(Duration::from_secs_f64(1.0 / TICK_RATE as f64));
    ticker.set_missed_tick_behavior(MissedTickBehavior::Burst);
    let mut load = load::TickLoad::default();
    loop {
        // An empty room holds still until a command comes (a join), so its bots, scenario and
        // physics cost nothing while no one is there to see them.
        if game.outboxes.is_empty() {
            tracing::info!(tick = game.world.tick, "room empty, paused");
            // Whoever comes next finds a battle at its start, not one half fought with nobody there.
            if game.world.battle.is_some() && game.world.tick > 0 {
                game = reset(game, &rebuild);
            }
            while game.outboxes.is_empty() {
                match commands.recv().await {
                    Some(Command::Reset) => game = reset(game, &rebuild),
                    Some(command) => game.handle(command),
                    None => return,
                }
            }
            ticker.reset();
            load = load::TickLoad::default();
            tracing::info!(tick = game.world.tick, "room resumed");
        }
        ticker.tick().await;
        let mut resetting = false;
        loop {
            match commands.try_recv() {
                Ok(Command::Reset) => resetting = true,
                Ok(command) => game.handle(command),
                Err(mpsc::error::TryRecvError::Empty) => break,
                Err(mpsc::error::TryRecvError::Disconnected) => return,
            }
        }
        if resetting {
            game = reset(game, &rebuild);
            continue;
        }
        let started = std::time::Instant::now();
        game.step();
        if let Some(report) = load.took(started.elapsed()) {
            report.log(game.outboxes.len());
        }
        if game.battle_over() {
            game = reset(game, &rebuild);
        }
    }
}

/// Puts the world back as it was when the server started: everyone is taken out of `game` (their
/// clients join again by themselves), it is dropped, so that two worlds are never held at once, and a
/// new one is built in its place. The loop stands still meanwhile, with nobody in the room to notice.
/// A world that cannot be built ends the process, as one that cannot be at the start does.
fn reset(mut game: Game, rebuild: &impl Fn(u32) -> Result<Game>) -> Game {
    let started = std::time::Instant::now();
    let players = game.outboxes.len();
    let first_id = game.close();
    drop(game);
    match tokio::task::block_in_place(|| rebuild(first_id)) {
        Ok(game) => {
            tracing::info!(players, first_id, seconds = (started.elapsed().as_secs_f32() * 100.0).round() / 100.0, "world reset");
            game
        }
        Err(error) => {
            tracing::error!(%error, "the world could not be built again, exiting");
            std::process::exit(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::world::WORLD_VERSION;

    fn game() -> Game {
        let map = WorldFile { version: WORLD_VERSION, half_extent: 10_000, spawns: vec![[0, 0]], ..Default::default() };
        Game::new(map, 0).unwrap()
    }

    fn join(game: &mut Game) -> (u32, mpsc::Receiver<Outgoing>) {
        let (outbox, inbox) = mpsc::channel(256);
        let (reply, mut response) = oneshot::channel();
        game.handle(Command::Join { outbox, reply, profile: Default::default() });
        (response.try_recv().unwrap().unwrap(), inbox)
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_reset_takes_everyone_out_and_builds_the_game_anew_past_the_ids_it_gave() {
        let map = || WorldFile { version: WORLD_VERSION, half_extent: 10_000, spawns: vec![[0, 0]], ..Default::default() };
        let (commands, receiver) = mpsc::channel(64);
        let room = tokio::spawn(run(Game::new(map(), 0).unwrap(), receiver, move |first_id| Game::starting_at(map(), 0, first_id)));
        let join = async || {
            let (outbox, inbox) = mpsc::channel(256);
            let (reply, response) = oneshot::channel();
            commands.send(Command::Join { outbox, reply, profile: Default::default() }).await.unwrap();
            (response.await.unwrap().unwrap(), inbox)
        };
        let (first, mut inbox) = join().await;
        commands.send(Command::Reset).await.unwrap();
        // Their outbox is dropped with the game, which ends their session.
        while inbox.recv().await.is_some() {}
        // What that session still says of itself is nothing to the new game.
        commands.send(Command::Leave(first)).await.unwrap();
        let (second, mut inbox) = join().await;
        assert!(second > first, "{second} after {first}");
        let welcomed = inbox.recv().await.and_then(|out| if let Outgoing::Reliable(bytes) = out { decode::<Welcome>(&bytes) } else { None });
        assert_eq!(welcomed.map(|welcome| welcome.id), Some(second));
        drop(commands);
        room.await.unwrap();
    }

    fn join_channel(game: &mut Game, code: &str) -> (u32, mpsc::Receiver<Outgoing>) {
        let (outbox, inbox) = mpsc::channel(256);
        let (reply, mut response) = oneshot::channel();
        game.handle(Command::Join { outbox, reply, profile: Profile::from_query([("voice", code)]) });
        (response.try_recv().unwrap().unwrap(), inbox)
    }

    /// The `rtc` messages among what `inbox` holds.
    fn rtcs(inbox: &mut mpsc::Receiver<Outgoing>) -> Vec<Rtc> {
        drain(inbox).into_iter().filter_map(|out| if let Outgoing::Reliable(bytes) = out { decode::<Rtc>(&bytes).filter(|rtc| rtc.tag == S_RTC) } else { None }).collect()
    }

    fn drain(inbox: &mut mpsc::Receiver<Outgoing>) -> Vec<Outgoing> {
        std::iter::from_fn(|| inbox.try_recv().ok()).collect()
    }

    /// A 100 m square of ground 3 m up, samples 5 m apart.
    fn hilly_game() -> Game {
        let ground = shared::terrain::Ground { origin: -10_000, cell: 500, side: 41, heights: vec![300; 41 * 41] };
        let map = WorldFile { version: WORLD_VERSION, half_extent: 10_000, spawns: vec![[0, 0]], tile_size: 20_000, ground, ..Default::default() };
        Game::new(map, 0).unwrap()
    }

    /// The `Cratered` messages in `outgoing`, as `(live, craters)`.
    fn cratered(outgoing: Vec<Outgoing>) -> Vec<(bool, Vec<CraterEntry>)> {
        outgoing
            .into_iter()
            .filter_map(|out| match out {
                Outgoing::Reliable(bytes) if peek_tag(&bytes) == Some(S_CRATERED) => decode::<Cratered>(&bytes).map(|c| (c.live, c.craters)),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_shell_on_the_ground_digs_a_crater_everyone_is_told_of_and_a_joiner_catches_up_on() {
        let mut game = hilly_game();
        let (_, mut first) = join(&mut game);
        drain(&mut first);
        let ground = game.world.map.ground.clone();
        // In the air, on a roof's height, nothing happens.
        assert!(!game.world.dig_crater([0.0, 3.0 + CRATER_REACH + 1.0, 0.0], 5.0, 1.0, Strike::DOWN));
        assert_eq!(game.world.map.ground, ground);
        assert!(game.world.dig_crater([0.0, 3.2, 0.0], 5.6, 1.0, Strike::DOWN));
        assert_eq!(game.world.map.ground.height_at(0.0, 0.0), 2.0, "a metre down in the middle");
        assert_eq!(game.world.map.ground.height_at(20.0, 20.0), 3.0, "far away it is as it was");
        game.step();
        let told = cratered(drain(&mut first));
        assert_eq!(told.len(), 1);
        assert!(told[0].0, "news to the ones already here");
        assert_eq!(told[0].1, vec![CraterEntry { x: 0, z: 0, radius: 560, depth: 100, yaw: 0, dip: 255, contact: 221, solid: false, age: 0 }]);
        // Nothing is told twice.
        game.step();
        assert!(cratered(drain(&mut first)).is_empty());
        let (_, mut late) = join(&mut game);
        let caught_up = cratered(drain(&mut late));
        assert_eq!(caught_up.len(), 1);
        assert!(!caught_up[0].0, "state, not news");
        assert_eq!(caught_up[0].1.len(), 1);
    }

    /// The `Dug` tiles in `outgoing`.
    fn dug(outgoing: &[Outgoing]) -> Vec<DugTile> {
        outgoing
            .iter()
            .filter_map(|out| match out {
                Outgoing::Reliable(bytes) if peek_tag(bytes) == Some(S_DUG) => decode::<Dug>(bytes).map(|d| d.tiles),
                _ => None,
            })
            .flatten()
            .collect()
    }

    #[test]
    fn a_joiner_gets_the_ground_as_dug_after_more_craters_than_are_kept_and_marks_only_while_fresh() {
        let mut game = hilly_game();
        let mut seed = 7u32;
        let mut random = move || {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            (seed >> 8) as f32 / (1u32 << 24) as f32 * 180.0 - 90.0
        };
        for _ in 0..CRATER_MAX_KEPT + 300 {
            let (x, z) = (random(), random());
            game.world.dig_crater([x, game.world.map.ground.height_at(x, z), z], 3.5, 0.5, Strike::DOWN);
        }
        let (_, mut late) = join(&mut game);
        let told = drain(&mut late);
        // The one tile, laid on the pristine ground, is the server's ground sample for sample.
        let tiles = dug(&told);
        assert_eq!(tiles.len(), 1);
        let mut heights = game.world.pristine.clone();
        let (mut at, mut runs) = (0usize, tiles[0].runs.iter().copied());
        while let (Some(skip), Some(count)) = (runs.next(), runs.next()) {
            at += skip as usize;
            for _ in 0..count {
                heights[at] += runs.next().unwrap();
                at += 1;
            }
        }
        assert_eq!(heights, game.world.map.ground.heights);
        let marks = cratered(told);
        assert_eq!(marks.len(), 1);
        assert_eq!(marks[0].1.len(), CRATER_MAX_KEPT);
        // Long after, the holes are still sent but the marks have faded.
        game.world.tick += CRATER_FADE_SECONDS * TICK_RATE;
        let (_, mut later) = join(&mut game);
        let told = drain(&mut later);
        assert_eq!(dug(&told), tiles);
        assert!(cratered(told).is_empty());
    }

    #[test]
    fn a_crater_on_a_seam_marks_both_tiles_dug() {
        let ground = shared::terrain::Ground { origin: -10_000, cell: 500, side: 41, heights: vec![300; 41 * 41] };
        let map = WorldFile { version: WORLD_VERSION, half_extent: 10_000, spawns: vec![[0, 0]], tile_size: 10_000, ground, ..Default::default() };
        let mut game = Game::new(map, 0).unwrap();
        // On the seam x = 0 between tiles (0, 0) and (1, 0).
        assert!(game.world.dig_crater([0.0, 3.0, -30.0], 5.6, 1.0, Strike::DOWN));
        assert_eq!(game.world.dug_tiles.keys().copied().collect::<Vec<_>>(), vec![(0, 0), (1, 0)]);
        assert_eq!(game.world.dug_ground().iter().map(|t| (t.col, t.row)).collect::<Vec<_>>(), vec![(0, 0), (1, 0)]);
    }

    #[test]
    fn what_lies_on_the_ground_sinks_into_a_crater_dug_under_it_and_what_lies_on_a_roof_does_not() {
        let mut game = four_tile_game();
        let on_ground = game.world.add_pickup([1.0, 3.5, 0.0], 1, 1, false);
        let on_roof = game.world.add_pickup([-1.0, 9.0, 0.0], 1, 1, false);
        let out_of_reach = game.world.add_pickup([20.0, 3.5, 0.0], 1, 1, false);
        assert!(game.world.dig_crater([0.0, 3.0, 0.0], 5.6, 1.0, Strike::DOWN));
        let over = |game: &Game, id: u32| {
            let [x, y, z] = game.world.pickup_position(id).unwrap();
            (y, y - game.world.map.ground.height_at(x, z))
        };
        let (y, above) = over(&game, on_ground);
        assert!(y < 3.4 && (above - 0.5).abs() < 1e-4, "it lies as high over the crater as it did over the ground: {y}, {above}");
        assert_eq!(over(&game, on_roof).0, 9.0, "on a roof it stays");
        assert_eq!(over(&game, out_of_reach).0, 3.5, "out of the crater it stays");
    }

    /// A 200 m square of ground 3 m up, samples 5 m apart, cut into four tiles 100 m a side.
    fn four_tile_game() -> Game {
        let ground = shared::terrain::Ground { origin: -10_000, cell: 500, side: 41, heights: vec![300; 41 * 41] };
        let map = WorldFile { version: WORLD_VERSION, half_extent: 10_000, spawns: vec![[0, 0]], tile_size: 10_000, ground, ..Default::default() };
        Game::new(map, 0).unwrap()
    }

    /// How long a crater takes to be ready to heal, ticks.
    const HEAL_WAIT: u32 = CRATER_HEAL_SECONDS * TICK_RATE;
    /// Somewhere well out of sight of the four tiles.
    const FAR: [f32; 2] = [2_000.0, 2_000.0];

    #[test]
    fn a_crater_heals_back_to_the_imported_ground_after_its_wait_with_nobody_near() {
        let mut game = four_tile_game();
        let pristine = game.world.map.ground.clone();
        assert!(game.world.dig_crater([-50.0, 3.0, -50.0], 5.6, 1.0, Strike::DOWN));
        game.world.tick += HEAL_WAIT - 1;
        assert!(game.world.heal_craters(&[FAR], &[]).is_empty(), "not yet");
        game.world.tick += 1;
        assert_eq!(game.world.heal_craters(&[FAR], &[]), vec![HealedTile { col: 0, row: 0 }]);
        assert_eq!(game.world.map.ground, pristine);
        assert!(game.world.dug_tiles.is_empty());
        assert!(game.world.craters.is_empty(), "its marks are forgotten with it");
        assert!(game.world.dug_ground().is_empty());
    }

    #[test]
    fn a_crater_does_not_heal_while_a_player_could_see_it_or_something_stands_in_it() {
        let mut game = four_tile_game();
        assert!(game.world.dig_crater([-50.0, 3.0, -50.0], 5.6, 1.0, Strike::DOWN));
        game.world.tick += HEAL_WAIT;
        // A player 300 m off the tile's edge.
        assert!(game.world.heal_craters(&[[-50.0, 300.0]], &[]).is_empty());
        // A vehicle parked at its rim.
        assert!(game.world.heal_craters(&[FAR], &[[-46.0, -50.0]]).is_empty());
        // A cube built in it.
        let cube = shared::construct::cell_at([-50.0, 2.5, -50.0]);
        game.world.construct.place(cube, shared::construct::Cube { colour: 0, material: 0 });
        assert!(game.world.heal_craters(&[FAR], &[]).is_empty());
        game.world.construct.remove(cube);
        // Something on the same tile but away from the bowl, and something in another tile's crater.
        assert!(game.world.dig_crater([50.0, 3.0, 50.0], 5.6, 1.0, Strike::DOWN));
        assert_eq!(game.world.heal_craters(&[[-50.0, 600.0]], &[[-80.0, -80.0], [50.0, 50.0]]), vec![HealedTile { col: 0, row: 0 }], "out of sight, with nothing in it");
    }

    #[test]
    fn a_crater_on_a_seam_heals_both_tiles_together_or_not_at_all() {
        let mut game = four_tile_game();
        let pristine = game.world.map.ground.clone();
        // Over the seam x = 0 between tiles (0, 0) and (1, 0), then later one in (1, 0) alone.
        assert!(game.world.dig_crater([0.0, 3.0, -30.0], 5.6, 1.0, Strike::DOWN));
        game.world.tick += HEAL_WAIT / 2;
        assert!(game.world.dig_crater([50.0, 3.0, -50.0], 5.6, 1.0, Strike::DOWN));
        game.world.tick += HEAL_WAIT / 2;
        assert!(game.world.heal_craters(&[FAR], &[]).is_empty(), "tile (0, 0) waits for the crater it shares with (1, 0)");
        game.world.tick += HEAL_WAIT / 2;
        assert_eq!(game.world.heal_craters(&[FAR], &[]), vec![HealedTile { col: 0, row: 0 }, HealedTile { col: 1, row: 0 }]);
        assert_eq!(game.world.map.ground, pristine);
    }

    #[test]
    fn craters_apart_on_neighbouring_tiles_heal_each_on_its_own() {
        let mut game = four_tile_game();
        assert!(game.world.dig_crater([-50.0, 3.0, -50.0], 5.6, 1.0, Strike::DOWN));
        game.world.tick += HEAL_WAIT / 2;
        assert!(game.world.dig_crater([50.0, 3.0, -50.0], 5.6, 1.0, Strike::DOWN));
        game.world.tick += HEAL_WAIT / 2;
        assert_eq!(game.world.heal_craters(&[FAR], &[]), vec![HealedTile { col: 0, row: 0 }]);
        assert_eq!(game.world.map.ground.height_at(50.0, -50.0), 2.0, "the younger one is still there");
        assert_eq!(game.world.craters.len(), 1);
    }

    #[test]
    fn healed_ground_is_told_to_everyone_but_not_while_a_player_is_near() {
        let mut game = four_tile_game();
        let (id, mut player) = join(&mut game);
        assert!(game.world.dig_crater([-50.0, 3.0, -50.0], 5.6, 1.0, Strike::DOWN));
        game.world.tick = (game.world.tick + HEAL_WAIT).next_multiple_of(HEAL_CHECK_TICKS);
        drain(&mut player);
        game.heal();
        assert_eq!(game.world.dug_tiles.len(), 1, "the player stands beside it");
        game.world.entities.of_mut::<Player>(id).character.position = [2_000.0, 0.0, 2_000.0];
        game.heal();
        let healed: Vec<Healed> = drain(&mut player)
            .into_iter()
            .filter_map(|out| match out {
                Outgoing::Reliable(bytes) if peek_tag(&bytes) == Some(S_HEALED) => decode::<Healed>(&bytes),
                _ => None,
            })
            .collect();
        assert_eq!(healed.len(), 1);
        assert_eq!(healed[0].tiles, vec![HealedTile { col: 0, row: 0 }]);
        let (_, mut late) = join(&mut game);
        let caught_up = drain(&mut late);
        assert!(dug(&caught_up).is_empty() && cratered(caught_up).is_empty(), "a joiner hears of neither the hole nor its marks");
    }

    #[test]
    fn craters_pile_up_to_a_depth_and_no_further() {
        let mut game = hilly_game();
        for depth in [0.6, 1.4] {
            for _ in 0..20 {
                let here = [0.0, game.world.map.ground.height_at(0.0, 0.0), 0.0];
                assert!(game.world.dig_crater(here, 5.6, depth, Strike::DOWN), "everyone is told of each, for its marks");
            }
            let dug = 3.0 - game.world.map.ground.height_at(0.0, 0.0);
            assert!((dug - (1.5 * depth).min(CRATER_MAX_DEPTH)).abs() < 0.03, "{dug} m");
        }
        assert_eq!(game.world.fresh.craters.len(), 40);
    }

    #[test]
    fn a_burst_above_the_ground_or_on_a_vehicle_marks_a_crater_less_in_the_ground() {
        let mut game = hilly_game();
        let strike = Strike { dir: [1.0, -1.0, 0.0], direct: false, solid: false };
        assert!(game.world.dig_crater([0.0, 3.0, 0.0], 5.6, 1.0, strike));
        assert!(game.world.dig_crater([40.0, 3.0 + CRATER_REACH / 2.0, 0.0], 5.6, 1.0, strike));
        assert!(game.world.dig_crater([-40.0, 3.0, 0.0], 5.6, 1.0, Strike { direct: true, ..strike }));
        // Under the surface counts as in it.
        assert!(game.world.dig_crater([0.0, 2.5, 40.0], 5.6, 1.0, strike));
        let contact: Vec<u8> = game.world.craters.iter().map(|&(_, crater)| crater.contact).collect();
        assert_eq!(contact, vec![255, 128, 128, 255]);
        // The hole is the same however it was dug.
        let depth: Vec<i32> = game.world.craters.iter().map(|&(_, crater)| crater.depth).collect();
        assert_eq!(depth, vec![100; 4]);
    }

    #[test]
    fn join_sends_welcome_then_snapshots_with_acks() {
        let mut game = game();
        let (id, mut inbox) = join(&mut game);
        let Some(Outgoing::Reliable(welcome)) = drain(&mut inbox).into_iter().next() else { panic!("no welcome") };
        assert_eq!(decode::<Welcome>(&welcome).unwrap().id, id);

        game.handle(Command::Input(id, 0, vec![InputFrame { seq: 1, strafe: 0, forward: 127, yaw: 0, buttons: 0, pitch: 0, view: 0, slot: 0, collective: 0, hands: None }, InputFrame { seq: 2, strafe: 0, forward: 127, yaw: 0, buttons: 0, pitch: 0, view: 0, slot: 0, collective: 0, hands: None }]));
        game.step();
        game.step();
        let snapshots: Vec<Snapshot> = drain(&mut inbox)
            .into_iter()
            .filter_map(|out| match out {
                Outgoing::Datagram(bytes) => decode(&bytes),
                Outgoing::Reliable(_) => None,
            })
            .collect();
        let last = snapshots.last().expect("a snapshot every SNAPSHOT_EVERY ticks");
        assert_eq!(last.ack, 2, "both inputs acknowledged");
        // No snapshot was acknowledged, so each brings everything whole: the soldier among it.
        let scene = shared::replicated::apply(&[], &last.updates, &last.removed);
        let soldiers: Vec<_> = scene.iter().filter(|(_, e)| e.kind.as_ref().is_some_and(|kind| kind.kind == KIND_SOLDIER)).collect();
        assert_eq!(soldiers.len(), 1);
        assert!(soldiers[0].1.place.unwrap().z < 0, "walked towards -Z");
    }

    /// A `Profiles` entry as `(id, name, color, team, bot)`.
    type Told = (u32, String, u8, u8, u8);

    /// Every `Profiles` message sent.
    fn profiles(outgoing: Vec<Outgoing>) -> Vec<Vec<Told>> {
        outgoing
            .into_iter()
            .filter_map(|out| match out {
                Outgoing::Reliable(bytes) if peek_tag(&bytes) == Some(S_PROFILES) => decode::<Profiles>(&bytes).map(|profiles| profiles.players.into_iter().map(|p| (p.id, p.name, p.color, p.team, p.bot as u8)).collect()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_joiner_gets_everyones_profile_and_everyone_gets_theirs() {
        let mut game = game();
        let (first, mut first_inbox) = join(&mut game);
        let (outbox, mut inbox) = mpsc::channel(256);
        let (reply, mut response) = oneshot::channel();
        game.handle(Command::Join { outbox, reply, profile: Profile { name: "Åsa".into(), color: Some(5), ..Default::default() } });
        let second = response.try_recv().unwrap().unwrap();
        let first_colour = (first % PLAYER_COLOR_COUNT as u32) as u8;
        assert_eq!(profiles(drain(&mut inbox)), vec![vec![(first, format!("Player {first}"), first_colour, TEAM_NONE, 0), (second, "Åsa".into(), 5, TEAM_NONE, 0)]]);
        assert_eq!(profiles(drain(&mut first_inbox)).last(), Some(&vec![(second, "Åsa".into(), 5, TEAM_NONE, 0)]));
    }

    #[test]
    fn a_bot_is_announced_with_its_team() {
        let mut game = game();
        let (_, mut inbox) = join(&mut game);
        drain(&mut inbox);
        let bot = game.add_bot([0.0, 0.0], 3, vec![]).unwrap();
        assert_eq!(profiles(drain(&mut inbox)), vec![vec![(bot, "Bot 1".to_string(), (3 * 5) % PLAYER_COLOR_COUNT, 3, 1)]]);
        let (outbox, mut late) = mpsc::channel(256);
        let (reply, _response) = oneshot::channel();
        game.handle(Command::Join { outbox, reply, profile: Default::default() });
        assert!(profiles(drain(&mut late))[0].iter().any(|entry| entry.0 == bot && entry.3 == 3 && entry.4 == 1));
    }

    #[test]
    fn room_rejects_players_beyond_capacity() {
        let mut game = game();
        let inboxes: Vec<_> = (0..MAX_PLAYERS).map(|_| join(&mut game)).collect();
        let (outbox, _inbox) = mpsc::channel(4);
        let (reply, mut response) = oneshot::channel();
        game.handle(Command::Join { outbox, reply, profile: Default::default() });
        assert_eq!(response.try_recv().unwrap(), None);
        drop(inboxes);
    }

    #[test]
    fn a_player_whose_outbox_is_full_is_dropped_instead_of_missing_a_reliable() {
        let mut game = game();
        let (outbox, _inbox) = mpsc::channel(1);
        let (reply, mut response) = oneshot::channel();
        game.handle(Command::Join { outbox, reply, profile: Default::default() });
        let id = response.try_recv().unwrap().unwrap();
        // The welcome already fills the one slot, so the next reliable message cannot be queued.
        game.world.fresh.destroyed.push((Obj::Tree(Default::default()), 0, 0));
        game.step();
        assert!(!game.world.entities.has::<Player>(id));
    }

    #[test]
    fn snapshots_leave_a_stalled_session_room_for_what_must_arrive() {
        let mut game = game();
        // A session held up on a slow reliable write: nothing is drained however long this goes on.
        let (id, _inbox) = {
            let (outbox, inbox) = mpsc::channel(64);
            let (reply, mut response) = oneshot::channel();
            game.handle(Command::Join { outbox, reply, profile: Default::default() });
            (response.try_recv().unwrap().unwrap(), inbox)
        };
        for _ in 0..600 {
            game.step();
        }
        game.world.fresh.destroyed.push((Obj::Tree(Default::default()), 0, 0));
        game.step();
        assert!(game.world.entities.has::<Player>(id), "a harmless backlog of snapshots cost them their session");
    }

    #[test]
    fn a_crews_own_side_cannot_hurt_its_vehicle_but_the_other_side_can() {
        use crate::entities::Health;
        use crate::mechanics::{damage_vehicle, for_tests::add_vehicle, seat};
        let mut game = game();
        let (enemy, _inbox) = join(&mut game);
        let [rider, friend] = [0.0, 8.0].map(|x| game.add_bot([x, 0.0], 3, vec![]).unwrap());
        let vid = add_vehicle(&mut game.world, KIND_JEEP, [20.0, 1.0, 0.0], 0.0);
        assert!(seat(&mut game.world, rider, vid, 0));
        let full = game.world.entities.of::<Health>(vid).hp;
        damage_vehicle(&mut game.world, vid, 10, Some(friend));
        assert_eq!(game.world.entities.of::<Health>(vid).hp, full);
        damage_vehicle(&mut game.world, vid, 10, Some(enemy));
        assert_eq!(game.world.entities.of::<Health>(vid).hp, full - 10);
    }

    #[test]
    fn everyone_inside_dies_when_a_vehicle_goes_up_whoever_set_it_off() {
        use crate::mechanics::for_tests::{Harm, damage_entity};
        let mut game = game();
        let [rider, friend] = [0.0, 8.0].map(|x| game.add_bot([x, 0.0], 3, vec![]).unwrap());
        assert!(!damage_entity(&mut game.world, rider, Harm::new(PLAYER_MAX_HP, Some(friend), 0)));
        assert!(damage_entity(&mut game.world, rider, Harm::new(PLAYER_MAX_HP, Some(friend), 0).unsparing()));
    }

    #[test]
    fn rtc_is_relayed_with_the_sender_filled_in() {
        let mut game = game();
        let (a, _a) = join_channel(&mut game, "AB12");
        let (b, mut inbox_b) = join_channel(&mut game, "AB12");
        drain(&mut inbox_b);
        game.handle(Command::Rtc { from: a, to: b, kind: RTC_OFFER, json: "{}".into() });
        let Some(Outgoing::Reliable(bytes)) = drain(&mut inbox_b).into_iter().next() else { panic!("no rtc") };
        assert_eq!(decode::<Rtc>(&bytes), Some(Rtc { tag: S_RTC, peer: a, kind: RTC_OFFER, json: "{}".into() }));
        // Nobody to relay to, and to oneself, is a no-op.
        game.handle(Command::Rtc { from: a, to: 9999, kind: RTC_ICE, json: String::new() });
        game.handle(Command::Rtc { from: b, to: b, kind: RTC_ICE, json: String::new() });
        assert!(drain(&mut inbox_b).is_empty());
    }

    #[test]
    fn players_on_one_voice_channel_are_introduced_to_each_other_and_nobody_else() {
        let mut game = game();
        let (a, mut inbox_a) = join_channel(&mut game, "ab12");
        let (_, mut inbox_x) = join_channel(&mut game, "ZZZZ");
        let (_, mut inbox_none) = join(&mut game);
        assert!(rtcs(&mut inbox_a).is_empty(), "alone on a channel, and nobody else is on it");
        let (b, mut inbox_b) = join_channel(&mut game, "AB12");
        assert_eq!(rtcs(&mut inbox_b), vec![Rtc { tag: S_RTC, peer: a, kind: RTC_JOIN, json: String::new() }]);
        assert_eq!(rtcs(&mut inbox_a), vec![Rtc { tag: S_RTC, peer: b, kind: RTC_JOIN, json: String::new() }]);
        assert!(rtcs(&mut inbox_x).is_empty());
        assert!(rtcs(&mut inbox_none).is_empty());
    }

    #[test]
    fn rtc_is_not_relayed_off_the_channel() {
        let mut game = game();
        let (a, _a) = join_channel(&mut game, "AB12");
        let (x, mut inbox_x) = join_channel(&mut game, "ZZZZ");
        let (none, mut inbox_none) = join(&mut game);
        game.handle(Command::Rtc { from: a, to: x, kind: RTC_OFFER, json: "{}".into() });
        game.handle(Command::Rtc { from: a, to: none, kind: RTC_OFFER, json: "{}".into() });
        assert!(rtcs(&mut inbox_x).is_empty());
        assert!(rtcs(&mut inbox_none).is_empty());
        // After leaving, a channel mate's id is no way in either.
        let (b, mut inbox_b) = join_channel(&mut game, "AB12");
        game.handle(Command::Leave(a));
        drain(&mut inbox_b);
        game.handle(Command::Rtc { from: a, to: b, kind: RTC_OFFER, json: "{}".into() });
        assert!(rtcs(&mut inbox_b).is_empty());
    }

    #[test]
    fn leave_is_broadcast_to_the_others() {
        let mut game = game();
        let (first, _a) = join(&mut game);
        let (_, mut b) = join(&mut game);
        drain(&mut b);
        game.handle(Command::Leave(first));
        let Some(Outgoing::Reliable(leave)) = drain(&mut b).into_iter().next() else { panic!("no leave") };
        assert_eq!(decode::<Leave>(&leave), Some(Leave { tag: S_LEAVE, id: first }));
        assert_eq!(game.seen_people(KIND_SOLDIER).len(), 1);
    }

    /// Every building of the world (`RAGNAROK_WORLD`, else the committed city), whole, must pass the
    /// structure check, and a bite out of the middle of each must not bring more than a bite's worth
    /// down. Prints the cost of a check on the biggest.
    /// `RAGNAROK_WORLD=worlds/ersboda-alidhem/world.msgpack cargo test --release -p server -- --ignored --nocapture whole_buildings_hold`
    #[test]
    #[ignore]
    fn whole_buildings_hold() {
        let path = std::env::var_os("RAGNAROK_WORLD")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/world/world.msgpack"));
        let (map, _) = crate::read_world(&path).unwrap();
        // `RAGNAROK_BITE`: the blast's radius, centimetres.
        let bite: i32 = std::env::var("RAGNAROK_BITE").ok().and_then(|v| v.parse().ok()).unwrap_or(300);
        let (mut checked, mut failed, mut worst) = (0, 0, std::time::Duration::ZERO);
        let (mut bitten, mut crumbled, mut lost) = (0, 0, 0.0);
        for index in 0..map.buildings.len() {
            let Some((shell, _)) = sim::building_shell(&map, index) else { continue };
            let whole = shell.hold(&shell.untouched());
            let mut removed = shell.untouched();
            let start = std::time::Instant::now();
            let cut = shell.strain(&mut removed, &whole);
            worst = worst.max(start.elapsed());
            checked += 1;
            if !cut.is_empty() {
                failed += 1;
                println!("building {index}: {} of {} cells fail whole", cut.fell.len(), shell.solid_count());
            }
            // A rocket's bite at the middle of the wall's height, from the side.
            let (lo, size) = (shell.origin, shell.dims.map(|d| d as i32 * shell.cell));
            let mut removed = shell.untouched();
            let bite = shell.blast(&mut removed, [lo[0], lo[1] + size[1] / 3, lo[2] + size[2] / 2], bite);
            if !bite.blasted.is_empty() {
                bitten += 1;
                let more = shell.strain(&mut removed, &whole).fell.len();
                if more > 0 {
                    crumbled += 1;
                    lost += more as f64 / shell.solid_count() as f64;
                }
            }
        }
        println!("{checked} buildings checked whole, {failed} failed; slowest check {worst:?}; {bitten} bitten at one side, {crumbled} of them crumbled further, {:.1}% of their cells on average", 100.0 * lost / crumbled.max(1) as f64);
        assert_eq!(failed, 0);
    }

    /// A tank battle: a full room on the ground while shells, mortar rounds and bombs rain on a 300 m
    /// square, `SHELLS` of them a tick (default 2, so 120 a second) for `TICKS` ticks (default 1200), as
    /// the crater version of the world, then again with autocannon rounds (a third of the blast, and a
    /// crater a third the size) to tell what the big craters cost. `RAGNAROK_WORLD` picks the world (the committed city by default).
    /// `cargo test --release -p server -- --ignored --nocapture shelling`
    #[test]
    #[ignore]
    fn shelling_tick_cost() {
        use crate::mechanics::for_tests::Flying;
        use shared::protocol::{PROJECTILE_BOMB, PROJECTILE_CANNON, PROJECTILE_MORTAR, PROJECTILE_SHELL};
        use std::time::Instant;
        let env = |name: &str, default: usize| std::env::var(name).ok().and_then(|n| n.parse().ok()).unwrap_or(default);
        let (shells, ticks) = (env("SHELLS", 2), env("TICKS", 1200));
        let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../");
        let fixture = std::env::var_os("RAGNAROK_WORLD").map(std::path::PathBuf::from).unwrap_or_else(|| manifest.join("fixtures/world/world.msgpack"));
        let budget = Duration::from_secs_f64(1.0 / TICK_RATE as f64);
        for (label, kinds) in [("craters (shell, mortar, bomb)", [PROJECTILE_SHELL, PROJECTILE_MORTAR, PROJECTILE_BOMB]), ("small craters (autocannon)", [PROJECTILE_CANNON; 3])] {
            let (map, _) = crate::read_world(&fixture).expect("a world to shell");
            let mut game = Game::new(map, 0).unwrap();
            let mut inboxes = Vec::new();
            let mut ids = Vec::new();
            for _ in 0..MAX_PLAYERS - 1 {
                let (outbox, inbox) = mpsc::channel(8192);
                let (reply, mut response) = oneshot::channel();
                game.handle(Command::Join { outbox, reply, profile: Default::default() });
                ids.push(response.try_recv().unwrap().unwrap());
                inboxes.push(inbox);
            }
            // Where the battle is: around the world's middle spawn, on its ground.
            let centre = game.world.map.spawns.get(game.world.map.spawns.len() / 2).map_or([0.0, 0.0], |s| [s[0] as f32 / 100.0, s[1] as f32 / 100.0]);
            for (n, id) in ids.iter().enumerate() {
                let mut player = game.world.entities.get_mut::<Player>(*id).unwrap();
                let (x, z) = (centre[0] + (n % 8) as f32 * 30.0 - 120.0, centre[1] + (n / 8) as f32 * 30.0 - 120.0);
                player.character.position = [x, game.world.map.ground.height_at(x, z) + sim::STANDING_Y + 0.5, z];
            }
            let mut seed = 12345u32;
            let mut random = move || {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                (seed >> 8) as f32 / (1u32 << 24) as f32
            };
            let (mut total, mut worst, mut over, mut fired) = (Duration::ZERO, Duration::ZERO, 0usize, 0usize);
            let mut spikes = Vec::new();
            let (mut bytes, mut crater_bytes) = (0usize, 0usize);
            let mut per_tick = Vec::with_capacity(ticks);
            // What each part of the tick took, by mechanic and then after them and the snapshots: in the worst ticks, summed.
            let mut names: Vec<String> = game.mechanics.iter().map(|mechanic| mechanic.name().to_string()).collect();
            names.extend(["after the mechanics".to_string(), "snapshots".to_string()]);
            let mut in_spikes = vec![Duration::ZERO; names.len()];
            let mut parts = vec![Duration::ZERO; names.len()];
            let mut worst_parts = parts.clone();
            for t in 0..ticks {
                for _ in 0..shells {
                    let (x, z) = (centre[0] + (random() - 0.5) * 300.0, centre[1] + (random() - 0.5) * 300.0);
                    let y = game.world.map.ground.height_at(x, z) + 40.0;
                    let kind = kinds[fired % 3];
                    game.world.launch(Flying::new(kind, ids[fired % ids.len()], [x, y, z], [(random() - 0.5) * 10.0, -30.0, (random() - 0.5) * 10.0], 600));
                    fired += 1;
                }
                parts.iter_mut().for_each(|part| *part = Duration::ZERO);
                let started = Instant::now();
                game.step_timed(Some(&mut parts));
                let took = started.elapsed();
                per_tick.push(took);
                if took > budget / 2 {
                    in_spikes.iter_mut().zip(&parts).for_each(|(sum, part)| *sum += *part);
                }
                total += took;
                if took > worst {
                    worst = took;
                    worst_parts.clone_from(&parts);
                }
                if took > budget {
                    over += 1;
                }
                if took > budget / 2 {
                    spikes.push((t, took));
                }
                for inbox in &mut inboxes {
                    while let Ok(out) = inbox.try_recv() {
                        let (Outgoing::Reliable(b) | Outgoing::Datagram(b)) = &out;
                        bytes += b.len();
                        if matches!(out, Outgoing::Reliable(_)) && peek_tag(b) == Some(S_CRATERED) {
                            crater_bytes += b.len();
                        }
                    }
                }
            }
            per_tick.sort();
            let pick = |q: f64| per_tick[((per_tick.len() - 1) as f64 * q) as usize];
            println!("--- {label}: {fired} shots in {ticks} ticks, {} craters dug", game.world.craters.len());
            println!("tick: avg {:?}, p50 {:?}, p99 {:?}, worst {:?}; over the {budget:?} budget: {over}; over half of it: {}", total / ticks as u32, pick(0.5), pick(0.99), worst, spikes.len());
            let mut dearest: Vec<(&String, Duration)> = names.iter().zip(in_spikes.iter().copied()).filter(|(_, took)| !took.is_zero()).collect();
            dearest.sort_by_key(|&(_, took)| std::cmp::Reverse(took));
            println!("in the ticks over half the budget, summed: {:?}", &dearest[..5.min(dearest.len())]);
            let mut worst_of: Vec<(&String, Duration)> = names.iter().zip(worst_parts.iter().copied()).collect();
            worst_of.sort_by_key(|&(_, took)| std::cmp::Reverse(took));
            println!("the worst tick: {:?}", &worst_of[..5.min(worst_of.len())]);
            println!("sent to the room: {} KiB, {} B a player a second, of which {} B a player a second are `cratered`", bytes / 1024, bytes / ids.len() / (ticks / TICK_RATE as usize).max(1), crater_bytes / ids.len() / (ticks / TICK_RATE as usize).max(1));
            if label.starts_with("craters") {
                let started = Instant::now();
                let (outbox, mut inbox) = mpsc::channel(8192);
                let (reply, _response) = oneshot::channel();
                game.handle(Command::Join { outbox, reply, profile: Default::default() });
                let joined = started.elapsed();
                let catch_up: usize = std::iter::from_fn(|| inbox.try_recv().ok()).filter_map(|o| if let Outgoing::Reliable(b) = o { Some(b) } else { None }).filter(|b| peek_tag(b) == Some(S_CRATERED)).map(|b| b.len()).sum();
                println!("a joiner after all that: {joined:?}, {catch_up} B of craters in the catch-up");
            }
        }
    }

    /// What one crater costs on ground of each sampling: the bowl dug into the grid, the new heightfields
    /// built for the tiles it reaches, and the collider swap at the start of the next step.
    /// `cargo test --release -p server -- --ignored --nocapture crater_rebuild`
    #[test]
    #[ignore]
    fn crater_rebuild_cost() {
        use std::time::Instant;
        for (cell_cm, label) in [(500, "5 m"), (200, "2 m"), (100, "1 m")] {
            // A 1536 m square of rolling ground in 256 m tiles (6 × 6 of them).
            let (tile_cm, tiles) = (25_600, 6);
            let side = (tile_cm * tiles / cell_cm + 1) as usize;
            let origin = -(tile_cm * tiles) / 2;
            let heights = (0..side * side).map(|k| 1500 + (((k % side) as f32 * 0.05).sin() * 300.0 + ((k / side) as f32 * 0.04).cos() * 300.0) as i32).collect();
            let ground = shared::terrain::Ground { origin, cell: cell_cm, side: side as u32, heights };
            let map = WorldFile { version: WORLD_VERSION, half_extent: -origin, spawns: vec![[0, 0]], tile_size: tile_cm, ground, ..Default::default() };
            let mut game = Game::new(map, 0).unwrap();
            let (mut dig, mut swap, mut worst) = (Duration::ZERO, Duration::ZERO, Duration::ZERO);
            let n = 200;
            for k in 0..n {
                // Mostly inside tiles, a few on seams and corners.
                let (x, z) = (((k * 97) % 1400) as f32 - 700.0 + if k % 5 == 0 { 256.0 - ((k * 97) % 1400) as f32 % 256.0 } else { 0.0 }, ((k * 53) % 1400) as f32 - 700.0);
                let y = game.world.map.ground.height_at(x, z);
                let started = Instant::now();
                game.world.dig_crater([x, y, z], 8.8, 1.6, Strike::DOWN);
                dig += started.elapsed();
                let started = Instant::now();
                game.world.physics.step_cars(TICK_DT);
                let took = started.elapsed();
                swap += took;
                worst = worst.max(took);
            }
            assert!(!game.world.craters.is_empty());
            println!("{label} ground ({side}² samples, {} MiB): a crater digs and builds heightfields in {:?}, the swap takes {:?} (worst {worst:?})", side * side * 4 / (1 << 20), dig / n, swap / n);
        }
    }

    /// Not a regression test: a rough cost of one tick with a full room, to aim optimisation at. Players
    /// are stood on the ground: one buried in it makes the controller depenetrate, which costs five times as much.
    /// `cargo test --release -p server -- --ignored --nocapture full_room`
    #[test]
    #[ignore]
    fn full_room_tick_cost() {
        use std::time::Instant;
        // The committed city if it is there, so buildings and trees cost what they do in play.
        // `RAGNAROK_WORLD` picks another, as for the server (the dev world, or the big one).
        let fixture = std::env::var_os("RAGNAROK_WORLD")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/world/world.msgpack"));
        let map = match crate::read_world(&fixture) {
            Ok((map, _)) => map,
            Err(_) => WorldFile { version: WORLD_VERSION, half_extent: 200_000, spawns: vec![[0, 0]], ..Default::default() },
        };
        println!("world half extent {} m, {} buildings, {} trees", map.half_extent / 100, map.buildings.len(), map.trees.len());
        let mut game = Game::new(map, 0).unwrap();
        let mut inboxes = Vec::new();
        let mut ids = Vec::new();
        for _ in 0..MAX_PLAYERS {
            let (outbox, inbox) = mpsc::channel(4096);
            let (reply, mut response) = oneshot::channel();
            game.handle(Command::Join { outbox, reply, profile: Default::default() });
            ids.push(response.try_recv().unwrap().unwrap());
            inboxes.push(inbox);
        }
        // On the world's open ground (its spawn points, in groups of eight a few metres apart) when it has
        // some, so interest radii overlap without everyone seeing everyone; else in a grid.
        let spawns: Vec<[f32; 2]> = game.world.map.spawns.iter().map(|s| [s[0] as f32 / 100.0, s[1] as f32 / 100.0]).collect();
        println!("{} spawn points", spawns.len());
        for (n, id) in ids.iter().enumerate() {
            let mut player = game.world.entities.get_mut::<Player>(*id).unwrap();
            if spawns.is_empty() {
                player.character.position[0] = (n % 8) as f32 * 70.0 - 250.0;
                player.character.position[2] = (n / 8) as f32 * 70.0 - 250.0;
            } else {
                // `SPREAD=1`: one player per spawn point, as far apart as the world allows.
                let spread = std::env::var_os("SPREAD").is_some();
                let [sx, sz] = spawns[if spread { n * spawns.len() / MAX_PLAYERS } else { n / 8 * 7 } % spawns.len()];
                player.character.position[0] = sx + if spread { 0.0 } else { (n % 8) as f32 * 0.8 };
                player.character.position[2] = sz;
            }
            // `ON_ROADS=1`: each beside a road of its own, spread over the whole world, to have traffic near everyone.
            if std::env::var_os("ON_ROADS").is_some() && !game.world.map.roads.is_empty() {
                let roads: Vec<&shared::world::Road> = game.world.map.roads.iter().filter(|road| road.kind <= shared::world::ROAD_MINOR && road.lanes > 0).collect();
                let at = roads[n * roads.len() / MAX_PLAYERS].points[0];
                player.character.position[0] = at[0] as f32 / 100.0 + 6.0;
                player.character.position[2] = at[1] as f32 / 100.0;
            }
            let (x, z) = (player.character.position[0], player.character.position[2]);
            player.character.position[1] = game.world.map.ground.height_at(x, z) + sim::STANDING_Y + 0.5;
        }
        // `ARMIES=1`: the bots and crews are dealt to two sides that fight each other.
        let armies = std::env::var_os("ARMIES").is_some();
        let side = |n: usize| if armies { TEAM_BOTS + (n % 2) as u8 } else { TEAM_BOTS };
        // `BOTS=n`: that many bots as well, spread over the spawn points among the players, on made-up loops.
        let bots: usize = std::env::var("BOTS").ok().and_then(|n| n.parse().ok()).unwrap_or(0);
        for n in 0..bots {
            let at = if spawns.is_empty() { [(n % 8) as f32 * 70.0 - 245.0, (n / 8) as f32 * 70.0 - 245.0] } else { spawns[n * spawns.len() / bots.max(1) % spawns.len()] };
            game.add_bot(at, side(n), Vec::new()).expect("BOTS is at most MAX_BOTS");
        }
        // `TANKS=n`: that many tank crews as well, at the spawn points from the last back, driving along the roads.
        // `VEHICLES=n`: top the room up to n parked jeeps in a grid on the open ground, past `MAX_VEHICLES`
        // if need be, to see what a vehicle costs while nobody drives it.
        let vehicles: usize = std::env::var("VEHICLES").ok().and_then(|n| n.parse().ok()).unwrap_or(0);
        let mut parked = game.world.entities.count::<crate::game::Vehicle>();
        for n in 0..vehicles.saturating_sub(parked) {
            let (x, z) = ((n % 20) as f32 * 12.0 - 120.0, (n / 20) as f32 * 12.0 + 150.0);
            let y = game.world.map.ground.height_at(x, z) + 1.5;
            crate::mechanics::for_tests::add_vehicle(&mut game.world, KIND_JEEP, [x, y, z], 0.0);
            parked += 1;
        }
        println!("{parked} vehicles");
        let tanks: usize = std::env::var("TANKS").ok().and_then(|n| n.parse().ok()).unwrap_or(0);
        let mut crews = Vec::new();
        for &at in spawns.iter().rev() {
            if crews.len() == tanks {
                break;
            }
            if let Some((vid, _)) = game.add_crew(["Driver".into(), "Gunner".into()], at, side(crews.len()), Vec::new()) {
                crews.push((vid, game.world.physics.car_pose(vid).map(|pose| pose.position)));
            }
        }
        println!("{} people, {bots} bots, {} tanks", ids.len(), crews.len());
        // `TRAFFIC=n`: that many cars for each kilometre of driven lane (TRAFFIC.md), run for `SETTLE` seconds first (60
        // unless given) so that those near the players are shown and driving.
        game.world.traffic = std::env::var("TRAFFIC").ok().and_then(|n| n.parse().ok()).unwrap_or(0.0);
        if game.world.traffic > 0.0 {
            let settle: u32 = std::env::var("SETTLE").ok().and_then(|n| n.parse().ok()).unwrap_or(60);
            let started = Instant::now();
            game.step();
            println!("traffic laid out in {:?}", started.elapsed());
            for _ in 0..settle * TICK_RATE {
                game.step();
            }
            println!("{}", game.mechanic::<crate::mechanics::Traffic>().map(crate::mechanics::Traffic::report).unwrap_or_default());
        }
        let (mut step_total, mut step_max, mut snap_total) = (Duration::ZERO, Duration::ZERO, Duration::ZERO);
        let mut after_total = Duration::ZERO;
        let mut took_each: Vec<Duration> = Vec::new();
        let (mut datagram_bytes, mut datagrams) = (0usize, 0usize);
        let ticks = 600u32;
        let mut per_mechanic = vec![Duration::ZERO; game.mechanics.len()];
        // What each mechanic took in this tick, and in the worst tick so far.
        let (mut this_tick, mut worst_tick) = (per_mechanic.clone(), per_mechanic.clone());
        for t in 1..=ticks {
            for (n, id) in ids.iter().enumerate() {
                let fire = if (t as usize + n).is_multiple_of(30) { BUTTON_FIRE } else { 0 };
                let frame = InputFrame { seq: t, strafe: if n % 2 == 0 { 100 } else { -100 }, forward: 127, yaw: (t as i16 * 7 + n as i16 * 50) % 3000, buttons: BUTTON_RUN | fire, pitch: 0, view: t as u16, slot: 0, collective: 0, hands: None };
                game.handle(Command::Input(*id, t.saturating_sub(2), vec![frame]));
            }
            let started = Instant::now();
            for id in game.world.entities.ids::<With<Player>>() {
                let mut player = game.world.entities.of_mut::<Player>(id);
                let consumed = player.inputs.pop();
                player.input = consumed.input;
                if consumed.fresh {
                    player.ack = consumed.input.seq();
                }
            }
            for (index, mechanic) in game.mechanics.iter_mut().enumerate() {
                let at = Instant::now();
                mechanic.on_tick(&mut game.world, TICK_DT);
                this_tick[index] = at.elapsed();
                per_mechanic[index] += this_tick[index];
            }
            // What `step` does after the mechanics, but for sending: the reactions, the hits and kills
            // built from the events, and the trails.
            let at = Instant::now();
            for mechanic in &mut game.mechanics {
                mechanic.react(&mut game.world);
            }
            std::hint::black_box((feedback::hits(&game.world), feedback::kills(&game.world)));
            crate::events::update(&mut game.world.entities.ecs);
            game.world.tick = game.world.tick.wrapping_add(1);
            crate::mechanics::record_trails(&mut game.world);
            after_total += at.elapsed();
            let took = started.elapsed();
            step_total += took;
            took_each.push(took);
            if took > step_max {
                (step_max, worst_tick) = (took, this_tick.clone());
            }
            if t % SNAPSHOT_EVERY == 0 {
                let started = Instant::now();
                game.send_snapshots();
                snap_total += started.elapsed();
            }
            for inbox in &mut inboxes {
                while let Ok(out) = inbox.try_recv() {
                    if let Outgoing::Datagram(bytes) = out {
                        (datagram_bytes, datagrams) = (datagram_bytes + bytes.len(), datagrams + 1);
                    }
                }
            }
        }
        for (vid, start) in crews {
            let (Some(start), Some(pose)) = (start, game.world.physics.car_pose(vid)) else { continue };
            let gun = game.world.entities.get::<Mounts>(vid).and_then(Mounts::turret).map_or(0, |gun| gun.shots);
            println!("tank {vid}: drove {:.0} m, fired {gun}", (pose.position[0] - start[0]).hypot(pose.position[2] - start[2]));
        }
        let budget = Duration::from_secs_f64(1.0 / TICK_RATE as f64);
        let names: Vec<&str> = game.mechanics.iter().map(|mechanic| mechanic.name()).collect();
        println!("per mechanic per tick ({}): {:?}", names.join(", "), per_mechanic.iter().map(|d| *d / ticks).collect::<Vec<_>>());
        let mut worst: Vec<(&str, Duration)> = names.iter().copied().zip(worst_tick).collect();
        worst.sort_by_key(|&(_, took)| std::cmp::Reverse(took));
        println!("the worst tick's three dearest mechanics: {:?}", &worst[..3.min(worst.len())]);
        println!("after the mechanics (reactions, feedback, events, trails): {:?}", after_total / ticks);
        println!("tick: avg {:?}, worst {:?}; snapshots for the room: avg {:?} per call (every {SNAPSHOT_EVERY} ticks); budget {budget:?}", step_total / ticks, step_max, snap_total / (ticks / SNAPSHOT_EVERY));
        took_each.sort();
        println!("tick p99 without snapshots: {:?}", took_each[took_each.len() * 99 / 100]);
        println!("snapshot bytes: {} a player a snapshot, over {datagrams}", datagram_bytes / datagrams.max(1));
        if game.world.traffic > 0.0 {
            println!("{}", game.mechanic::<crate::mechanics::Traffic>().map(crate::mechanics::Traffic::report).unwrap_or_default());
        }
        // What reading the world for snapshots costs, once per snapshot.
        let runs = 200u32;
        let started = Instant::now();
        for _ in 0..runs {
            std::hint::black_box(game.replicated());
        }
        println!("reading the world as components: {:?}", started.elapsed() / runs);
    }

    /// Not a regression test: what a tick costs while two armies of fifty fight, each of `CREWS` tank
    /// crews (18) and the rest on foot, starting `APART` metres (160) from each other and making for the
    /// other's ground, watched by `PEOPLE` players (8). `PREPARED=0` leaves the walking grid
    /// to be built as they go. Nobody starts inside anything, which would cost
    /// more than the battle does. Runs `SECONDS` (30) of it.
    /// `RAGNAROK_WORLD=$PWD/worlds/holmsund/world.msgpack cargo test --release -p server -- --ignored --nocapture two_armies_tick_cost`
    #[test]
    #[ignore]
    fn two_armies_tick_cost() {
        use std::time::Instant;
        let setting = |name: &str, usual: usize| std::env::var(name).ok().map_or(usual, |n| n.parse().expect("a whole number"));
        let (crews, people, apart, seconds) = (setting("CREWS", 18), setting("PEOPLE", 8), setting("APART", 160) as f32, setting("SECONDS", 30));
        let path = std::env::var_os("RAGNAROK_WORLD")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/world/world.msgpack"));
        let (map, _) = crate::read_world(&path).expect("a world");
        let mut game = Game::new(map, 0).unwrap();
        let far = |a: [f32; 2], b: [f32; 2]| (a[0] - b[0]).hypot(a[1] - b[1]);
        let spawns: Vec<[f32; 2]> = game.world.map.spawns.iter().map(|s| [s[0] as f32 / 100.0, s[1] as f32 / 100.0]).collect();
        // The two spawn points whose distance is nearest the one asked for.
        let (a, b) = (0..spawns.len())
            .flat_map(|a| (0..a).map(move |b| (a, b)))
            .min_by(|&(a, b), &(c, d)| (far(spawns[a], spawns[b]) - apart).abs().total_cmp(&(far(spawns[c], spawns[d]) - apart).abs()))
            .expect("two spawn points");
        let bases = [spawns[a], spawns[b]];
        // Open spots round a point, nearest first, a grid of `step` metres.
        let spots = |game: &Game, at: [f32; 2], step: f32| -> Vec<[f32; 2]> {
            let mut found: Vec<[f32; 2]> = (-15..=15).flat_map(|x| (-15..=15).map(move |z| [at[0] + x as f32 * step, at[1] + z as f32 * step])).collect();
            found.retain(|&spot| crate::mechanics::spawn_usable(&game.world.map, spot.map(to_cm)));
            found.sort_by(|&p, &q| far(p, at).total_cmp(&far(q, at)));
            found
        };
        let mut tanks: Vec<(u32, [f32; 2])> = Vec::new();
        for (side, &base) in bases.iter().enumerate() {
            let team = TEAM_BOTS + side as u8;
            let route = vec![bases[1 - side], base];
            let mut placed = 0;
            for spot in spots(&game, base, 12.0) {
                if placed == crews {
                    break;
                }
                if tanks.iter().all(|&(_, tank)| far(tank, spot) > 11.0) && let Some((vid, _)) = game.add_crew(["Driver".into(), "Gunner".into()], spot, team, route.clone()) {
                    tanks.push((vid, spot));
                    placed += 1;
                }
            }
            assert_eq!(placed, crews, "room for every crew");
        }
        for (side, &base) in bases.iter().enumerate() {
            let clear: Vec<[f32; 2]> = spots(&game, base, 5.0).into_iter().filter(|&spot| tanks.iter().all(|&(_, tank)| far(tank, spot) > 8.0)).collect();
            for &spot in clear.iter().take(50 - 2 * crews) {
                game.add_bot(spot, TEAM_BOTS + side as u8, vec![bases[1 - side], base]).expect("room for every soldier");
            }
        }
        let middle = [(bases[0][0] + bases[1][0]) / 2.0, (bases[0][1] + bases[1][1]) / 2.0];
        let mut inboxes = Vec::new();
        for spot in spots(&game, middle, 7.0).into_iter().filter(|&spot| tanks.iter().all(|&(_, tank)| far(tank, spot) > 8.0)).take(people) {
            let (outbox, inbox) = mpsc::channel(4096);
            let (reply, mut response) = oneshot::channel();
            game.handle(Command::Join { outbox, reply, profile: Default::default() });
            let id = response.try_recv().unwrap().unwrap();
            let ground = game.world.map.ground.height_at(spot[0], spot[1]);
            game.world.entities.of_mut::<Player>(id).character = sim::Character { position: [spot[0], ground + sim::STANDING_Y + 0.1, spot[1]], ..Default::default() };
            inboxes.push(inbox);
        }
        // As a battle does before it starts: the ground they will walk on.
        let started = Instant::now();
        if setting("PREPARED", 1) == 1 {
            game.world.nav.prepare(&game.world.physics, &game.world.map, middle, far(bases[0], bases[1]) / 2.0 + 120.0);
            println!("grid prepared in {:?}", started.elapsed());
        }
        println!("{} bots, {} tanks, {} people, bases {:.0} m apart", game.bots(), tanks.len(), inboxes.len(), far(bases[0], bases[1]));
        let ticks = seconds * TICK_RATE as usize;
        let mut took = Vec::new();
        // Each mechanic, then what comes after them, then the snapshots.
        let mut total = vec![Duration::ZERO; game.mechanics.len() + 2];
        let mut slow = total.clone();
        let mut slow_ticks = 0u32;
        for _ in 0..ticks {
            let mut each = vec![Duration::ZERO; total.len()];
            let started = Instant::now();
            game.step_timed(Some(&mut each));
            let whole = started.elapsed();
            took.push(whole);
            total.iter_mut().zip(&each).for_each(|(sum, &one)| *sum += one);
            if whole > Duration::from_millis(10) {
                slow_ticks += 1;
                slow.iter_mut().zip(&each).for_each(|(sum, &one)| *sum += one);
            }
            for inbox in &mut inboxes {
                while inbox.try_recv().is_ok() {}
            }
        }
        let deaths = game.world.entities.all::<Player>().map(|(_, player)| player.score.deaths as u32).sum::<u32>();
        let dearest = |sums: &[Duration], over: u32| {
            let mut named: Vec<(&str, Duration)> = game.mechanics.iter().map(|mechanic| mechanic.name()).chain(["after them", "snapshots"]).zip(sums.iter().map(|&sum| sum / over.max(1))).collect();
            named.sort_by_key(|&(_, took)| std::cmp::Reverse(took));
            named.truncate(5);
            named
        };
        println!("dearest mechanics a tick: {:?}", dearest(&total, ticks as u32));
        println!("{slow_ticks} ticks over 10 ms, their dearest: {:?}", dearest(&slow, slow_ticks));
        println!("first second's worst {:?}", took[..TICK_RATE as usize].iter().max().unwrap());
        let mean = took.iter().sum::<Duration>() / ticks as u32;
        took.sort();
        println!("whole tick, snapshots and all: mean {mean:?}, p99 {:?}, worst {:?}; {deaths} deaths", took[ticks * 99 / 100], took[ticks - 1]);
    }

    /// Not a regression test: what the first bite of each building costs, which cuts it into cells
    /// (`World::cut_building`: unpacking them, the anchors, the inside, how it is held up), and the
    /// dearest ones with their grids.
    /// `RAGNAROK_WORLD=$PWD/worlds/umea/world.msgpack cargo test --release -p server -- --ignored --nocapture first_cut_cost`
    #[test]
    #[ignore]
    fn first_cut_cost() {
        use std::time::Instant;
        let path = std::env::var_os("RAGNAROK_WORLD")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/world/world.msgpack"));
        let (map, _) = crate::read_world(&path).expect("a world");
        let game = Game::new(map, 0).unwrap();
        let world = &game.world;
        let mut costs: Vec<(Duration, usize, [usize; 3])> = Vec::new();
        for (index, &id) in world.map.building_ids.iter().enumerate() {
            let started = Instant::now();
            let Some(carving) = std::hint::black_box(world.cut_building(id)) else { continue };
            costs.push((started.elapsed(), index, carving.shell.dims));
        }
        costs.sort_by_key(|&(took, _, _)| std::cmp::Reverse(took));
        let total: Duration = costs.iter().map(|&(took, _, _)| took).sum();
        println!("{} buildings: avg {:?}, worst {:?}", costs.len(), total / costs.len().max(1) as u32, costs.first().map(|c| c.0));
        for (took, index, dims) in costs.iter().take(8) {
            // Its cells unpacked, then what stands in its rooms added, and then how it is held up.
            let started = Instant::now();
            let bare = Shell::from_cells(&world.map.buildings[*index].cells);
            let cells = started.elapsed();
            let inside = &world.map.looks[*index].inside;
            let started = Instant::now();
            let found = shared::carve::furnished(world.map.buildings[*index].cells.origin, *dims, inside).len();
            let rooms = started.elapsed();
            println!("    unpacked {cells:?} ({}); {} inside triangles found {found} times in {rooms:?}", bare.is_some(), inside.len());
            let started = Instant::now();
            let (shell, _) = sim::building_shell(&world.map, *index).expect("cut once already");
            let unpacked = started.elapsed();
            let started = Instant::now();
            std::hint::black_box(shell.hold(&shell.untouched()));
            let held = started.elapsed();
            println!("  building {index}: {took:?} (cells {unpacked:?}, held {held:?}), {dims:?} cells ({} in its grid, {} standing)", dims[0] * dims[1] * dims[2], shell.standing(&shell.untouched()));
        }
    }

    /// Not a regression test: what shelling one big house costs the server, shot by shot, to aim
    /// optimisation at. The house with the most look triangles takes 40 bites the size a tank's
    /// shell takes, 20 ticks of structure checks between them.
    /// `RAGNAROK_WORLD=$PWD/worlds/umea/world.msgpack cargo test --release -p server -- --ignored --nocapture demolition_cost`
    /// (the path whole: tests run in the crate). `DEMOLITION_OUT=<file>` writes the cuts out for the client's `destruction.bench`.
    #[test]
    #[ignore]
    fn demolition_cost() {
        use std::time::Instant;
        let path = std::env::var_os("RAGNAROK_WORLD")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/world/world.msgpack"));
        let (map, _) = crate::read_world(&path).expect("a world to shell");
        let mut game = Game::new(map, 0).unwrap();
        let world = &mut game.world;
        let size = |i: usize| world.map.looks.get(i).map_or(0, |l| l.walls.len() + l.roof.len() + l.inside.len());
        // `HOUSE=n`: the n-th biggest house with a look instead (0, the default, is the biggest).
        let rank: usize = std::env::var("HOUSE").ok().and_then(|n| n.parse().ok()).unwrap_or(0);
        let mut houses: Vec<usize> = (0..world.map.buildings.len()).filter(|&i| size(i) > 0).collect();
        houses.sort_by_key(|&i| std::cmp::Reverse(size(i)));
        let index = houses[rank.min(houses.len() - 1)];
        let id = world.map.building_ids[index];
        let look = world.map.looks[index].clone();
        let b = &world.map.buildings[index];
        println!("building {index}: {} m tall, {} wall, {} roof, {} inside triangles", b.height / 100, look.walls.len(), look.roof.len(), look.inside.len());
        let mut rand = 12345u64;
        let mut next = move || {
            rand ^= rand << 13;
            rand ^= rand >> 7;
            rand ^= rand << 17;
            rand
        };
        // The bite a tank's HE shell takes of the wall it lands on.
        let bite = shared::consts::EXPLOSION_RADIUS * crate::mechanics::CARVE_REACH;
        let (mut carve_total, mut carve_max, mut settle_total, mut settle_max, mut solid_total) = (Duration::ZERO, Duration::ZERO, Duration::ZERO, Duration::ZERO, Duration::ZERO);
        let (mut standing_total, mut windows_total) = (Duration::ZERO, Duration::ZERO);
        // Cells the shells took out, cells left with nothing under them at once, cells the structure checks let go, and checks that let go of 100 or more.
        let (mut blasted, mut dropped, mut crumbled, mut big) = (0usize, 0usize, 0usize, 0usize);
        let whole = world.carving(id).map_or(0, |c| c.shell.standing(&c.removed));
        let shots = 60;
        // Every cut in order, for the client's bench to replay (`DEMOLITION_OUT`).
        let mut cuts = Vec::new();
        for shot in 0..shots {
            let t = look.walls[next() as usize % look.walls.len()];
            let at = [0, 1, 2].map(|a| (t[a] + t[a + 3] + t[a + 6]) as f32 / 300.0);
            let started = Instant::now();
            if let Some(cut) = world.carve(id, at, bite) {
                blasted += cut.blasted.len();
                dropped += cut.fell.len();
            }
            world.flush_buildings();
            let spent = started.elapsed();
            carve_total += spent;
            carve_max = carve_max.max(spent);
            if let Some(carving) = world.carves.get(&id) {
                let started = Instant::now();
                std::hint::black_box(sim::building_solid(&world.map, index, Some((&carving.shell, &carving.removed)), &carving.floor));
                solid_total += started.elapsed();
                // Of which the faces as they stand (the rest is the mesh made of them), and of those the windows cut out.
                let started = Instant::now();
                std::hint::black_box(shared::facade::standing(&look.walls, &look.roof, &look.windows, &look.inside, &look.shut, Some((&carving.shell, &carving.removed))));
                standing_total += started.elapsed();
                let started = Instant::now();
                std::hint::black_box(shared::facade::cut_windows(look.walls.iter().map(shared::facade::poly_of).collect(), &look.windows, !look.inside.is_empty(), &look.shut));
                windows_total += started.elapsed();
            }
            let mut worst = Duration::ZERO;
            // Five seconds between shots, about a tank's reload.
            for _ in 0..300 {
                world.tick = world.tick.wrapping_add(1);
                let before = world.fresh.carved.len();
                let started = Instant::now();
                world.settle();
                world.flush_buildings();
                worst = worst.max(started.elapsed());
                settle_total += started.elapsed();
                for (_, _, cut) in &world.fresh.carved[before..] {
                    crumbled += cut.fell.len();
                    if cut.fell.len() >= 100 {
                        big += 1;
                    }
                }
            }
            settle_max = settle_max.max(worst);
            for (cut_id, point, cut) in world.fresh.carved.drain(..) {
                cuts.push(serde_json::json!({ "col": cut_id.col, "row": cut_id.row, "index": cut_id.index, "point": point, "blasted": cut.blasted, "fell": cut.fell }));
            }
            world.fresh = Default::default();
            if shot % 10 == 9 {
                let standing = world.carves.get(&id).map_or(0, |c| c.shell.standing(&c.removed));
                println!("after {:2} shots: {:3}% standing; blasted {blasted}, dropped {dropped}, crumbled {crumbled} in checks ({big} of 100+); carve {:?}, settle worst tick {settle_max:?}", shot + 1, standing * 100 / whole.max(1), carve_total / (shot + 1));
            }
        }
        println!(
            "bite {bite:.1} m; carve avg {:?}, worst {carve_max:?}; collider alone {:?} (its faces {:?}, of which the windows cut out {:?}); settle worst tick {settle_max:?}",
            carve_total / shots,
            solid_total / shots,
            standing_total / shots,
            windows_total / shots
        );
        if let Some(out) = std::env::var_os("DEMOLITION_OUT") {
            std::fs::write(out, serde_json::to_string(&cuts).unwrap()).unwrap();
        }
    }

}
