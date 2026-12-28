//! One game session as a frame loop drives it: inputs out every tick, messages in every frame, the
//! local soldier predicted and put right by each snapshot. What `client/src/game.ts` does for the
//! network and the prediction on foot; drawing and sound read from it.
//!
//! Times are seconds on the client's own monotonic clock, passed in, so a test can run it on its own.

use crate::clock::{RttEstimator, ServerClock};
use crate::drive::{Bent, Driven, Driver, Feet, Neighbour};
use crate::health::{ConnectionHealth, Trouble};
use crate::messages::{ServerMessage, encode_aim, encode_hands, encode_input, encode_ping};
use crate::predict::{Loadout, Predictor};
use crate::entities::Entities;
use crate::session::{Incoming, Session};
use crate::world::World;
use shared::consts::*;
use shared::day::Day;
use shared::items::{HOTBAR_SLOTS, ITEM_NONE};
use shared::protocol::*;
use shared::quant::{from_axis, from_cm, from_cm_i16, from_mrad, to_axis, to_cm_i16, to_mrad, to_tenth_mrad, unpack_quat};
use shared::replicated::{Replicated, Vitals};
use shared::terrain::Bowl;
use shared::vehicles::{Step, vehicle_def};
use shared::world::ObjId;
use sim::{CarMotion, Character, Hand, Obj};
use std::collections::{BTreeSet, VecDeque};

/// Seconds between pings.
const PING_EVERY: f64 = 1.0;
/// Seconds between health checks.
const CHECK_EVERY: f64 = 1.0;

/// A gun held in the player's own hands, as one in a headset holds it: where its muzzle is from the
/// middle of their capsule, metres along the world's axes, and the way its barrel points (radians,
/// yaw 0 faces -Z, + pitch is up). With a grenade in hand it is the hand: where it is, the way it
/// moves, and `speed`, how fast, m/s, which a grenade thrown then leaves it at.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Barrel {
    pub muzzle: [f32; 3],
    pub yaw: f32,
    pub pitch: f32,
    pub speed: f32,
}

/// What the player asks for this tick, in the game's own units: the stick axes (-1..=1), where they
/// look (radians, yaw 0 faces -Z, + pitch is up), the `BUTTON_*` bits, the hotbar slot, a
/// helicopter's collective (0..=255), and the gun in their own hands if they hold one so (`Barrel`):
/// with none they aim by their look.
#[derive(Clone, Copy, Debug, Default)]
pub struct Intent {
    pub barrel: Option<Barrel>,
    pub strafe: f32,
    pub forward: f32,
    pub yaw: f32,
    pub pitch: f32,
    pub buttons: u32,
    pub slot: u8,
    pub collective: u8,
    /// Where the pilot of a Titan wants its fists (`titan::fists_from_hands`).
    pub hands: Option<ClientHands>,
    /// Where an ape's left and right hands are (APE.md), metres from the middle of its capsule along
    /// the world's axes: what moves it. `None` from a soldier.
    pub reach: Option<[[f32; 3]; 2]>,
}

/// Where the session stands.
#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    /// No session yet, or one waiting for `welcome`.
    Joining,
    Playing,
    /// The session has closed, and why: the caller connects again (`Link` does).
    Lost(String),
    /// The server runs another protocol, world or rules than this client, and which: connecting again
    /// cannot help.
    Outdated(String),
    /// It is out of step (`health::Trouble`): the caller rejoins, or gives up (`Link` does).
    Trouble(Trouble),
}

pub struct Client {
    pub world: World,
    /// The session, while there is one.
    session: Option<Session>,
    /// The snapshots rebuilt so far and every entity in them, drawn from by `others`.
    pub entities: Entities,
    pub clock: ServerClock,
    /// How the server's days go, by that clock.
    pub day: Day,
    pub rtt: RttEstimator,
    pub health: ConnectionHealth,
    pub predictor: Predictor,
    /// The vehicle the player drives, predicted while they are in its driver's seat.
    pub driver: Driver,
    /// The newest snapshot's word on the driven vehicle, not yet taken up: the input it
    /// acknowledges, its tick, the vehicle and every other vehicle in it. Driving the unacknowledged
    /// inputs again steps the whole physics once each, so a backlog of snapshots is one such replay,
    /// not one each.
    waiting: Option<(u32, u32, Driven, Vec<Neighbour>)>,
    /// Our own entity, once welcomed.
    pub local_id: Option<u32>,
    /// Our own entity as the newest snapshot has it.
    pub own: Option<Replicated>,
    pub status: Status,
    /// Messages for drawing and sound (kills, hits, craters…), oldest first, for the frame loop to take.
    pub events: Vec<ServerMessage>,
    /// Sessions forgotten so far. When it has changed, everything earlier sessions said was gone
    /// from the world is to be forgotten before `events` is read: the next catch-up says it again.
    pub forgotten: u32,
    /// The gun rounds fired since the frame loop last took them, each told once: where one left, how
    /// fast and on which tick (`BulletSpawn`). `entities.rounds` flies them.
    pub rounds: Vec<BulletSpawn>,
    /// What went off since the frame loop last took them, oldest first (`ShotEvent`): a blast, a
    /// crash, where a round this client is not flying ended. Each with the tick of the snapshot that
    /// told of it, which is when it is to be seen. The ends of the rounds `entities.rounds` flies are
    /// not here: it strikes them where they end.
    pub shots: Vec<(u32, ShotEvent)>,
    seq: u32,
    recent: VecDeque<InputFrame>,
    last_ping: f64,
    last_check: f64,
    /// The tile the soldier was last in, so tiles are streamed only when it changes.
    tile: Option<(u16, u16)>,
}

/// A share of the whole as the wire carries it in a byte, 0..=255, as 0..=1.
fn share(byte: u8) -> f32 {
    f32::from(byte) / 255.0
}

impl Client {
    /// A client with no session yet: `joined` gives it one.
    pub fn new(world: World, now: f64) -> Self {
        Self {
            world,
            session: None,
            entities: Entities::default(),
            clock: ServerClock::default(),
            day: Day::default(),
            rtt: RttEstimator::default(),
            health: ConnectionHealth::default(),
            predictor: Predictor::new(Character::default()),
            driver: Driver::default(),
            waiting: None,
            local_id: None,
            own: None,
            status: Status::Joining,
            events: Vec::new(),
            forgotten: 0,
            rounds: Vec::new(),
            shots: Vec::new(),
            seq: 0,
            recent: VecDeque::new(),
            last_ping: f64::NEG_INFINITY,
            last_check: now,
            tile: None,
        }
    }

    /// A session has opened: the client waits for its `welcome`.
    pub fn joined(&mut self, session: Session, now: f64) {
        self.disconnected();
        self.session = Some(session);
        self.health.connected(now);
        self.last_check = now;
    }

    /// The session, while there is one.
    pub fn session(&mut self) -> Option<&mut Session> {
        self.session.as_mut()
    }

    /// Forgets the session and everything it said, as the browser's `onDisconnect` does, and gives the
    /// session back for the caller to say `bye` on and close. The predicted soldier stays where they
    /// were until the next session's first snapshot.
    pub fn disconnected(&mut self) -> Option<Session> {
        self.health.disconnected();
        self.local_id = None;
        self.own = None;
        self.entities.reset();
        self.clock.reset();
        self.rtt = RttEstimator::default();
        self.recent.clear();
        self.predictor.clear_pending();
        self.waiting = None;
        self.driver.leave(&mut self.world.physics);
        self.driver.clear_pending();
        for id in self.world.physics.obstacle_ids() {
            self.world.physics.remove_obstacle(id);
        }
        // The next session's catch-up is everything there is to know.
        self.world.forget();
        self.events.clear();
        self.rounds.clear();
        self.shots.clear();
        self.forgotten += 1;
        self.world.physics.refresh();
        self.tile = None;
        self.status = Status::Joining;
        self.session.take()
    }

    /// Whether the soldier is dead and not yet a ghost: lying where they fell.
    pub fn dead(&self) -> bool {
        self.own.as_ref().and_then(|own| own.flags.as_ref()).is_some_and(|f| f.flags & FLAG_DEAD != 0 && f.stance != STANCE_GHOST && f.stance != STANCE_FORM)
    }

    /// Whether the soldier is a ghost, flying about until it takes shape.
    pub fn ghost(&self) -> bool {
        self.own.as_ref().and_then(|own| own.flags.as_ref()).is_some_and(|f| f.stance == STANCE_GHOST)
    }

    /// The soldier's own health and what else only they are told (`Vitals`), once the server has said.
    pub fn vitals(&self) -> Option<&Vitals> {
        self.own.as_ref()?.vitals.as_ref()
    }

    /// Whether the soldier is alive (or a ghost, which flies) and on foot, so their inputs move them here.
    fn walks(&self) -> bool {
        let Some(own) = &self.own else { return false };
        let ghost = own.flags.as_ref().is_some_and(|f| f.stance == STANCE_GHOST);
        let alive = own.flags.as_ref().is_some_and(|f| f.flags & FLAG_DEAD == 0);
        (alive || ghost) && own.seated.is_none() && own.lifted.is_none() && own.held.is_none() && own.gripped.is_none()
    }

    /// What the soldier has about them as our own entity says: the item in each hotbar slot, and
    /// whether they carry the backpack. What an input moves them by depends on it.
    fn loadout(&self) -> Loadout {
        let own = self.own.as_ref();
        Loadout {
            items: own.and_then(|own| own.hotbar.as_ref()).map_or([ITEM_NONE; HOTBAR_SLOTS], |hotbar| hotbar.slots.map(|slot| slot.item)),
            carrying: own.and_then(|own| own.carry.as_ref()).is_some_and(|carry| carry.what & CARRY_BACKPACK != 0),
        }
    }

    /// One tick of the player's intent: stepped here at once when on foot or at the wheel, and sent.
    pub fn tick(&mut self, intent: Intent, now: f64) {
        self.settle(now);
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
            hands: intent.reach.map(shared::ape::to_wire),
        };
        let tick = self.clock.synced().then(|| self.clock.tick_at(now).floor()).filter(|tick| *tick > 0.0).map(|tick| tick as u32);
        self.predictor.loadout = self.loadout();
        if self.walks() {
            self.predictor.apply(&mut self.world.physics, frame, tick);
        } else {
            self.predictor.record(frame, tick);
        }
        self.driver.hands(&mut self.world.physics, intent.hands.map_or([Hand::default(); 2], |hands| Hand::asked(&hands)));
        self.driver.apply(&mut self.world.physics, frame);
        if self.local_id.is_none() {
            return;
        }
        self.recent.push_back(frame);
        if self.recent.len() > INPUT_REDUNDANCY {
            self.recent.pop_front();
        }
        let frames: Vec<InputFrame> = self.recent.iter().copied().collect();
        let Some(session) = &self.session else { return };
        session.send(&encode_input(&frames, self.entities.replica.baseline()));
        if let Some(Barrel { muzzle, yaw, pitch, speed }) = intent.barrel {
            let [x, y, z] = muzzle.map(to_cm_i16);
            let speed = (speed * 100.0).round().clamp(0.0, f32::from(u16::MAX)) as u16;
            session.send(&encode_aim(ClientAim { x, y, z, yaw: to_tenth_mrad(yaw), pitch: to_tenth_mrad(pitch), speed, ..ClientAim::default() }));
        }
        if let Some(hands) = intent.hands {
            session.send(&encode_hands(hands));
        }
        self.health.sent(frame.seq, now);
        if now - self.last_ping >= PING_EVERY {
            self.last_ping = now;
            session.send(&encode_ping(self.rtt.next(now)));
        }
    }

    /// Takes in everything that has arrived and checks the session's health. Returns where it stands.
    pub fn pump(&mut self, now: f64) -> &Status {
        let arrived = self.session.as_mut().map(Session::poll).unwrap_or_default();
        for incoming in arrived {
            match incoming {
                Incoming::Message(message) => {
                    self.health.heard(now);
                    self.receive(message, now);
                }
                Incoming::Closed(reason) => {
                    self.health.disconnected();
                    // What stopped it for good is not hidden by the close that follows it.
                    if !matches!(self.status, Status::Outdated(_)) {
                        self.status = Status::Lost(reason);
                    }
                }
            }
        }
        self.settle(now);
        if matches!(self.status, Status::Joining | Status::Playing) && now - self.last_check >= CHECK_EVERY {
            self.last_check = now;
            match self.health.check(now) {
                // The prediction starts afresh from the next snapshot, with nothing kept of what it
                // had made, and the session goes on.
                Some(Trouble::Reseed(reason, _)) => {
                    let summary = self.health.summary(now);
                    tracing::warn!(%reason, ?summary, speed = self.driver.speed(), "out of step: reseeding the prediction");
                    self.driver.leave(&mut self.world.physics);
                }
                Some(trouble) => self.status = Status::Trouble(trouble),
                None => {}
            }
        }
        &self.status
    }

    /// Handles one message from the server.
    pub fn receive(&mut self, message: ServerMessage, now: f64) {
        match message {
            ServerMessage::Welcome(welcome) => {
                if welcome.version != PROTOCOL_VERSION {
                    self.status = Status::Outdated(format!("the server speaks protocol {}, this client {PROTOCOL_VERSION}", welcome.version));
                } else if welcome.rules != sim::RULES {
                    self.status = Status::Outdated("the server runs other rules than this client was built with".into());
                } else if welcome.world_hash != self.world.hash {
                    self.status = Status::Outdated("the server runs another world".into());
                } else {
                    // Inputs made before joining were never sent: they must not be stepped again.
                    self.predictor.clear_pending();
                    self.driver.clear_pending();
                    self.recent.clear();
                    self.local_id = Some(welcome.id);
                    self.entities.forget_baselines();
                    self.clock.reset();
                    self.day = Day { start: welcome.day_start, seconds: welcome.day_seconds };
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
                        OBJ_GRAVE => Obj::Grave(id),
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
            ServerMessage::Cratered(cratered) => {
                // A joiner's craters are marked only: their ground comes in `Dug`.
                for crater in cratered.craters.iter().filter(|_| cratered.live) {
                    self.world.crater(Bowl::from(crater));
                }
                self.events.push(ServerMessage::Cratered(cratered));
            }
            ServerMessage::Dug(dug) => {
                for tile in &dug.tiles {
                    self.world.dug(tile.col, tile.row, tile.runs.clone());
                }
                self.events.push(ServerMessage::Dug(dug));
            }
            ServerMessage::Healed(healed) => {
                for tile in &healed.tiles {
                    self.world.healed(tile.col, tile.row);
                }
                self.events.push(ServerMessage::Healed(healed));
            }
            other => self.events.push(other),
        }
    }

    fn on_snapshot(&mut self, snapshot: &Snapshot, now: f64) {
        let Some(local) = self.local_id else { return };
        // The rounds and shots are heard whatever becomes of the rest of the snapshot: a round is
        // listed in a few snapshots running, in case one is lost, but a shot is told once.
        let (rounds, shots, tick) = (&mut self.rounds, &mut self.shots, snapshot.tick);
        self.entities.rounds.hear(snapshot, |round| rounds.push(*round), |shot| shots.push((tick, *shot)));
        let rebuilt = self.entities.take(snapshot);
        self.health.snapshot(now, rebuilt.is_some(), snapshot.ack);
        let Some(rebuilt) = rebuilt else { return };
        let scene = rebuilt.scene.clone();
        self.clock.observe(snapshot.tick, now);
        self.own = scene.binary_search_by_key(&local, |(id, _)| *id).ok().map(|at| scene[at].1.clone());

        // Vehicles are solid to the predicted soldier, where the newest snapshot has them. Those
        // round the one the player drives may be simulated beside it, as they move.
        let physics = &mut self.world.physics;
        let mut seen = Vec::new();
        let ours = self.own.as_ref().and_then(|own| own.seated.as_ref()).map(|seated| seated.vehicle);
        let driven: BTreeSet<u32> = scene.iter().filter_map(|(_, entity)| entity.seated.as_ref().filter(|seated| seated.seat == 0).map(|seated| seated.vehicle)).collect();
        let mut others = Vec::new();
        for (id, entity) in &scene {
            let (Some(place), Some(orientation)) = (entity.place, entity.orientation) else { continue };
            let at = [place.x, place.y, place.z].map(from_cm);
            // How fast it went between its two newest snapshots, over the ground.
            let [vx, vz] = self.entities.store.latest_velocity(*id).unwrap_or([0.0; 2]).map(|v| v as f32);
            let velocity = [vx, 0.0, vz];
            let damage = entity.damage.as_ref().map_or([0; DAMAGE_SLOTS], |damage| damage.parts);
            let turret = damage[DAMAGE_TURRET] != TURRET_GONE;
            let kind = entity.kind.as_ref().map_or(0, |kind| kind.kind);
            let rotation = unpack_quat([orientation.qx, orientation.qy, orientation.qz]);
            physics.set_obstacle(*id, kind, at, rotation, velocity, turret);
            let bend = entity.bend.map(|bend| unpack_quat([bend.qx, bend.qy, bend.qz]));
            if let Some(turn) = bend {
                physics.bend_car(*id, turn, [0.0; 3]);
            }
            seen.push(*id);
            if ours != Some(*id) {
                let steer = entity.steer.as_ref();
                others.push(Neighbour {
                    id: *id,
                    kind,
                    position: at,
                    rotation,
                    velocity: [velocity[0], velocity[2]],
                    steer: steer.map_or(0.0, |steer| from_axis(steer.steer)),
                    throttle: steer.map_or(0.0, |steer| from_axis(steer.throttle)),
                    driven: driven.contains(id),
                    hp: entity.health.as_ref().map_or(0, |health| health.hp),
                    damage,
                    turret,
                    bend,
                });
            }
        }
        for id in physics.obstacle_ids() {
            if !seen.contains(&id) {
                physics.remove_obstacle(id);
            }
        }
        physics.refresh();

        match self.driven(&scene) {
            Some(vehicle) => {
                self.driver.acknowledge(&mut self.world.physics, snapshot.ack);
                self.waiting = Some((snapshot.ack, snapshot.tick, vehicle, others));
            }
            None => {
                self.waiting = None;
                self.driver.leave(&mut self.world.physics);
                self.driver.acknowledge(&mut self.world.physics, snapshot.ack);
            }
        }
        if self.walks() {
            self.reconcile(snapshot.ack, snapshot.ride, snapshot.tick, now);
        } else {
            self.predictor.acknowledge(snapshot.ack);
        }
    }

    /// The vehicle our soldier drives as `scene` has it: the one whose driver's seat they are in,
    /// once it is in view with its exact motion (`drive`, which only its driver is sent). Nothing
    /// for a towed kind, which goes where what tows it does.
    fn driven(&self, scene: &[(u32, Replicated)]) -> Option<Driven> {
        let seated = self.own.as_ref()?.seated.as_ref().filter(|seated| seated.seat == 0)?;
        let entity = scene.binary_search_by_key(&seated.vehicle, |(id, _)| *id).ok().map(|at| &scene[at].1)?;
        let (place, orientation, kind, drive) = (entity.place?, entity.orientation?, entity.kind.as_ref()?.kind, entity.drive.as_ref()?);
        if vehicle_def(kind).body.towed {
            return None;
        }
        let position = [place.x, place.y, place.z].map(from_cm);
        let damage = entity.damage.as_ref().map_or([0; DAMAGE_SLOTS], |damage| damage.parts);
        Some(Driven {
            id: seated.vehicle,
            kind,
            position,
            rotation: unpack_quat([orientation.qx, orientation.qy, orientation.qz]),
            motion: CarMotion {
                linvel: [drive.vx, drive.vy, drive.vz].map(from_cm_i16),
                angvel: [drive.wx, drive.wy, drive.wz].map(from_mrad),
                steer: from_mrad(drive.steer),
                spin: from_mrad(drive.spin),
            },
            // The wire carries a share of a full tank.
            tank: entity.thrust.as_ref().map(|thrust| share(thrust.air) * SCANNER_AIR),
            hp: entity.health.as_ref().map_or(0, |health| health.hp),
            damage,
            turret: damage[DAMAGE_TURRET] != TURRET_GONE,
            // A Titan stands on its feet, so its replay starts from where the server has those too.
            feet: entity.titan.as_ref().map(|titan| Feet {
                at: [[titan.flx, titan.fly, titan.flz], [titan.frx, titan.fry, titan.frz]].map(|foot| std::array::from_fn(|k| position[k] + from_cm_i16(foot[k]))),
                step: Step::from_byte(titan.step),
                weight: share(titan.weight),
            }),
            fists: entity.titan.as_ref().map(|titan| [[titan.lx, titan.ly, titan.lz], [titan.rx, titan.ry, titan.rz]].map(|fist| fist.map(from_cm_i16))),
            bent: entity.bend.zip(entity.swing.as_ref()).map(|(bend, swing)| Bent {
                turn: unpack_quat([bend.qx, bend.qy, bend.qz]),
                swing: [swing.wx, swing.wy, swing.wz].map(from_mrad),
            }),
        })
    }

    /// Takes up the newest snapshot's word on the driven vehicle, if one waits: the vehicle is put
    /// where the server has it and driven on by the inputs not yet acknowledged.
    fn settle(&mut self, now: f64) {
        let Some((ack, tick, vehicle, others)) = self.waiting.take() else { return };
        let [x, _, z] = vehicle.position;
        self.stream(x, z);
        self.driver.reconcile(&mut self.world.physics, ack, &vehicle, Some(tick), &others);
        self.health.corrected(self.driver.last_correction, now, self.driver.speed());
    }

    /// Brings in the tiles round `(x, z)` when that is in another tile than the last time.
    fn stream(&mut self, x: f32, z: f32) {
        let tile = self.world.tile_at(x, z);
        if tile != self.tile {
            self.tile = tile;
            if let Err(error) = self.world.stream_around(x, z) {
                tracing::warn!(%error, "streaming the world");
            }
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
            ape: own.reach.as_ref().map(|reach| sim::Ape { reach: [[reach.lx, reach.ly, reach.lz].map(from_cm_i16), [reach.rx, reach.ry, reach.rz].map(from_cm_i16)], touching: reach.flags }),
        };
        let [x, _, z] = authoritative.position;
        self.stream(x, z);
        self.predictor.loadout = self.loadout();
        self.predictor.reconcile(&mut self.world.physics, ack, authoritative, Some(tick));
        // How fast the soldier goes, m/s, so that a fall or a ski run put right by its travel is not out of step.
        let (state, previous) = (self.predictor.state.position, self.predictor.previous.position);
        let walked = (0..3).map(|k| (state[k] - previous[k]).powi(2)).sum::<f32>().sqrt() / TICK_DT;
        self.health.corrected(self.predictor.last_correction, now, walked);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::DirSource;
    use std::path::PathBuf;

    fn client() -> Client {
        let dir = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/world"));
        Client::new(World::open(Box::new(DirSource(dir))).expect("the fixture world"), 0.0)
    }

    fn welcome(client: &Client) -> Welcome {
        Welcome { tag: S_WELCOME, version: PROTOCOL_VERSION, id: 7, tick_rate: TICK_RATE as u8, snapshot_every: SNAPSHOT_EVERY as u8, world_hash: client.world.hash, build: 0, rules: sim::RULES, day_start: 250, day_seconds: 4528 }
    }

    #[test]
    fn a_welcome_from_a_server_with_this_clients_rules_and_world_starts_the_game() {
        let mut client = client();
        let welcome = welcome(&client);
        client.receive(ServerMessage::Welcome(welcome), 0.0);
        assert_eq!(client.status, Status::Playing);
        assert_eq!(client.local_id, Some(7));
    }

    #[test]
    fn a_welcome_naming_other_rules_another_world_or_another_protocol_stops_the_client() {
        for change in [|w: &mut Welcome| w.rules ^= 1, |w: &mut Welcome| w.world_hash ^= 1, |w: &mut Welcome| w.version += 1] {
            let mut client = client();
            let mut welcome = welcome(&client);
            change(&mut welcome);
            client.receive(ServerMessage::Welcome(welcome), 0.0);
            assert!(matches!(client.status, Status::Outdated(_)), "{:?}", client.status);
            assert_eq!(client.local_id, None);
        }
    }
}
