//! One game session as a frame loop drives it: inputs out every tick, messages in every frame, the
//! local soldier predicted and put right by each snapshot. What `client/src/game.ts` does for the
//! network and the prediction on foot; drawing and sound read from it.
//!
//! Times are seconds on the client's own monotonic clock, passed in, so a test can run it on its own.

use crate::clock::{RttEstimator, ServerClock};
use crate::health::{ConnectionHealth, Trouble};
use crate::messages::{ServerMessage, encode_input, encode_ping};
use crate::predict::Predictor;
use crate::replica::Replica;
use crate::session::{Incoming, Session};
use crate::world::World;
use shared::consts::*;
use shared::items::{aim_speed_scale, fills_hands, hotbar_index};
use shared::protocol::*;
use shared::quant::{from_cm, from_cm_i16, from_mrad, from_unit, to_axis, to_mrad};
use shared::replicated::Replicated;
use shared::world::ObjId;
use sim::{Character, Obj};
use std::collections::{BTreeMap, VecDeque};

/// Seconds between pings.
const PING_EVERY: f64 = 1.0;
/// Seconds between health checks.
const CHECK_EVERY: f64 = 1.0;

/// What the player asks for this tick, in the game's own units: the stick axes (-1..=1), where they
/// look (radians, yaw 0 faces -Z, + pitch is up), the `BUTTON_*` bits, the hotbar slot and a
/// helicopter's collective (0..=255).
#[derive(Clone, Copy, Debug, Default)]
pub struct Intent {
    pub strafe: f32,
    pub forward: f32,
    pub yaw: f32,
    pub pitch: f32,
    pub buttons: u32,
    pub slot: u8,
    pub collective: u8,
}

/// Where the session stands.
#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    /// Connected, waiting for `welcome`.
    Joining,
    Playing,
    /// It has ended: closed, refused, or unable to play (another world, another protocol), and why.
    Ended(String),
    /// It is out of step (`health::Trouble`): the caller rejoins, or gives up.
    Trouble(Trouble),
}

pub struct Client {
    pub world: World,
    session: Session,
    pub replica: Replica,
    pub clock: ServerClock,
    pub rtt: RttEstimator,
    pub health: ConnectionHealth,
    pub predictor: Predictor,
    /// Our own entity, once welcomed.
    pub local_id: Option<u32>,
    /// Our own entity as the newest snapshot has it.
    pub own: Option<Replicated>,
    pub status: Status,
    /// Messages for drawing and sound (kills, hits, craters…), oldest first, for the frame loop to take.
    pub events: Vec<ServerMessage>,
    seq: u32,
    recent: VecDeque<InputFrame>,
    last_ping: f64,
    last_check: f64,
    /// Where each vehicle was in the newest snapshot, to give the predicting physics its velocity.
    poses: BTreeMap<u32, (u32, [f32; 3])>,
    /// The tile the soldier was last in, so tiles are streamed only when it changes.
    tile: Option<(u16, u16)>,
}

/// A unit quaternion's `w` from its other three, `w >= 0`, as the wire leaves it out.
fn quaternion(qx: i16, qy: i16, qz: i16) -> [f32; 4] {
    let [x, y, z] = [qx, qy, qz].map(from_unit);
    [x, y, z, (1.0 - x * x - y * y - z * z).max(0.0).sqrt()]
}

impl Client {
    pub fn new(world: World, session: Session, now: f64) -> Self {
        let mut health = ConnectionHealth::default();
        health.connected(now);
        Self {
            world,
            session,
            replica: Replica::default(),
            clock: ServerClock::default(),
            rtt: RttEstimator::default(),
            health,
            predictor: Predictor::new(Character::default()),
            local_id: None,
            own: None,
            status: Status::Joining,
            events: Vec::new(),
            seq: 0,
            recent: VecDeque::new(),
            last_ping: f64::NEG_INFINITY,
            last_check: now,
            poses: BTreeMap::new(),
            tile: None,
        }
    }

    pub fn session(&mut self) -> &mut Session {
        &mut self.session
    }

    /// Whether the soldier is alive (or a ghost, which flies) and on foot, so their inputs move them here.
    fn walks(&self) -> bool {
        let Some(own) = &self.own else { return false };
        let ghost = own.flags.as_ref().is_some_and(|f| f.stance == STANCE_GHOST);
        let alive = own.flags.as_ref().is_some_and(|f| f.flags & FLAG_DEAD == 0);
        (alive || ghost) && own.seated.is_none() && own.lifted.is_none() && own.held.is_none()
    }

    /// The item in the hotbar slot `slot`, as our own entity's hotbar has it.
    fn item_in(&self, slot: u8) -> u8 {
        let hotbar = self.own.as_ref().and_then(|own| own.hotbar.as_ref());
        hotbar.zip(hotbar_index(slot)).map_or(0, |(hotbar, i)| hotbar.slots[i].item)
    }

    /// One tick of the player's intent: stepped here at once when on foot, and sent.
    pub fn tick(&mut self, intent: Intent, now: f64) {
        self.seq += 1;
        let view = if self.clock.synced() { (self.clock.tick_at(now) - self.clock.interp_delay()).floor().max(0.0) as u32 & 0xffff } else { 0 };
        let frame = InputFrame {
            seq: self.seq,
            strafe: to_axis(intent.strafe),
            forward: to_axis(intent.forward),
            yaw: to_mrad(intent.yaw),
            buttons: intent.buttons,
            pitch: to_mrad(intent.pitch),
            view: view as u16,
            slot: intent.slot,
            collective: intent.collective,
        };
        let tick = self.clock.synced().then(|| self.clock.tick_at(now).floor()).filter(|tick| *tick > 0.0).map(|tick| tick as u32);
        let item = self.item_in(frame.slot);
        let carrying = self.own.as_ref().and_then(|own| own.carry.as_ref()).is_some_and(|carry| carry.what & CARRY_BACKPACK != 0);
        let speed_scale = aim_speed_scale(item, frame.buttons) * if carrying { BACKPACK_SPEED } else { 1.0 };
        let armed = fills_hands(item);
        if self.walks() {
            self.predictor.apply(&mut self.world.physics, frame, tick, speed_scale, armed);
        } else {
            self.predictor.record(frame, tick, speed_scale, armed);
        }
        if self.local_id.is_none() {
            return;
        }
        self.recent.push_back(frame);
        if self.recent.len() > INPUT_REDUNDANCY {
            self.recent.pop_front();
        }
        let frames: Vec<InputFrame> = self.recent.iter().copied().collect();
        self.session.send(&encode_input(&frames, self.replica.baseline()));
        self.health.sent(frame.seq, now);
        if now - self.last_ping >= PING_EVERY {
            self.last_ping = now;
            self.session.send(&encode_ping(self.rtt.next(now)));
        }
    }

    /// Takes in everything that has arrived and checks the session's health. Returns where it stands.
    pub fn pump(&mut self, now: f64) -> &Status {
        for incoming in self.session.poll() {
            match incoming {
                Incoming::Message(message) => {
                    self.health.heard(now);
                    self.receive(message, now);
                }
                Incoming::Closed(reason) => {
                    self.health.disconnected();
                    self.status = Status::Ended(reason);
                }
            }
        }
        if matches!(self.status, Status::Joining | Status::Playing) && now - self.last_check >= CHECK_EVERY {
            self.last_check = now;
            if let Some(trouble) = self.health.check(now) {
                self.status = Status::Trouble(trouble);
            }
        }
        &self.status
    }

    /// Handles one message from the server.
    pub fn receive(&mut self, message: ServerMessage, now: f64) {
        match message {
            ServerMessage::Welcome(welcome) => {
                if welcome.version != PROTOCOL_VERSION {
                    self.status = Status::Ended(format!("the server speaks protocol {}, this client {PROTOCOL_VERSION}", welcome.version));
                } else if welcome.world_hash != self.world.hash {
                    self.status = Status::Ended("the server runs another world".into());
                } else {
                    self.local_id = Some(welcome.id);
                    self.replica.reset();
                    self.clock.reset();
                    self.health.welcomed(now);
                    self.status = Status::Playing;
                }
            }
            ServerMessage::Snapshot(snapshot) => self.on_snapshot(&snapshot, now),
            ServerMessage::Pong(pong) => self.rtt.pong(pong.nonce, now),
            ServerMessage::Destroyed(destroyed) => {
                for object in &destroyed.objects {
                    let id = ObjId { col: object.col, row: object.row, index: object.index };
                    let obj = match object.kind {
                        OBJ_TREE => Obj::Tree(id),
                        OBJ_BUILDING => Obj::Building(id),
                        _ => Obj::Line(id),
                    };
                    self.world.destroy(obj);
                }
                self.events.push(ServerMessage::Destroyed(destroyed));
            }
            ServerMessage::Carved(carved) => {
                for building in &carved.buildings {
                    self.world.carve(building.col, building.row, building.index, building.blasted.iter().chain(&building.fell).copied());
                }
                self.events.push(ServerMessage::Carved(carved));
            }
            other => self.events.push(other),
        }
    }

    fn on_snapshot(&mut self, snapshot: &Snapshot, now: f64) {
        let Some(local) = self.local_id else { return };
        let rebuilt = self.replica.receive(snapshot.tick, snapshot.baseline, &snapshot.updates, &snapshot.removed);
        self.health.snapshot(now, rebuilt.is_some(), snapshot.ack);
        let Some(rebuilt) = rebuilt else { return };
        let scene = rebuilt.scene.clone();
        self.clock.observe(snapshot.tick, now);
        self.own = scene.binary_search_by_key(&local, |(id, _)| *id).ok().map(|at| scene[at].1.clone());

        // Vehicles are solid to the predicted soldier, where the newest snapshot has them.
        let physics = &mut self.world.physics;
        let mut seen = Vec::new();
        for (id, entity) in &scene {
            let (Some(place), Some(orientation)) = (entity.place, entity.orientation) else { continue };
            let at = [place.x, place.y, place.z].map(from_cm);
            let velocity = match self.poses.get(id) {
                Some(&(tick, was)) if snapshot.tick > tick => {
                    let dt = (snapshot.tick - tick) as f32 * TICK_DT;
                    [(at[0] - was[0]) / dt, 0.0, (at[2] - was[2]) / dt]
                }
                _ => [0.0; 3],
            };
            self.poses.insert(*id, (snapshot.tick, at));
            let turret = entity.damage.as_ref().is_none_or(|damage| damage.parts[DAMAGE_TURRET] != TURRET_GONE);
            let kind = entity.kind.as_ref().map_or(0, |kind| kind.kind);
            physics.set_obstacle(*id, kind, at, quaternion(orientation.qx, orientation.qy, orientation.qz), velocity, turret);
            seen.push(*id);
        }
        for id in physics.obstacle_ids() {
            if !seen.contains(&id) {
                physics.remove_obstacle(id);
                self.poses.remove(&id);
            }
        }
        physics.refresh();

        if self.walks() {
            self.reconcile(snapshot.ack, snapshot.ride, snapshot.tick, now);
        } else {
            self.predictor.acknowledge(snapshot.ack);
        }
    }

    /// Puts the predicted soldier where our own entity says they are, as of input `ack`.
    fn reconcile(&mut self, ack: u32, ride: u32, tick: u32, now: f64) {
        let Some(own) = &self.own else { return };
        let (Some(place), Some(flags)) = (own.place, own.flags.as_ref()) else { return };
        let lost = own.limbs.as_ref().map_or(0, |limbs| limbs.lost) & LIMB_ALL;
        let vitals = own.vitals.as_ref();
        let authoritative = Character {
            position: [place.x, place.y, place.z].map(from_cm),
            yaw: own.heading.map_or(0.0, |heading| from_mrad(heading.yaw)),
            vy: own.motion.map_or(0.0, |motion| from_cm_i16(motion.vy)),
            grounded: flags.flags & FLAG_GROUNDED != 0,
            knock: own.motion.map_or([0.0; 2], |motion| [from_cm_i16(motion.knock_x), from_cm_i16(motion.knock_z)]),
            ride,
            // Knocked down, a soldier with no legs is still lying as they were.
            prone: flags.stance == STANCE_PRONE || (flags.stance == STANCE_DOWN && lost & LIMB_LEGS == LIMB_LEGS),
            chute: flags.stance == STANCE_CHUTE,
            spent: vitals.map_or(0, |vitals| vitals.spent),
            winded: vitals.is_some_and(|vitals| vitals.winded == 1),
            lost,
            down: vitals.map_or(0, |vitals| vitals.down),
            skis: own.carry.as_ref().is_some_and(|carry| carry.what & CARRY_SKIS != 0),
            ski_strain: vitals.map_or(0, |vitals| vitals.strain),
            swimming: flags.stance == STANCE_SWIM || flags.stance == STANCE_DIVE,
            ghost: flags.stance == STANCE_GHOST,
        };
        let [x, _, z] = authoritative.position;
        let tile = self.world.tile_at(x, z);
        if tile != self.tile {
            self.tile = tile;
            if let Err(error) = self.world.stream_around(x, z) {
                tracing::warn!(%error, "streaming the world");
            }
        }
        self.predictor.reconcile(&mut self.world.physics, ack, authoritative, tick);
        self.health.corrected(self.predictor.last_correction, now);
    }
}
