//! One synthetic player: a real session to the server, the replica that rebuilds its snapshots, and
//! the inputs its role makes of them, sent sixty times a second as a client sends them. It keeps no
//! world and predicts nothing: the server moves it, and the snapshots say where to.

use crate::roles::{Act, Brain, Hull, Me, Role, View};
use client_core::messages::{ServerMessage, encode_input, encode_ping};
use client_core::replica::Replica;
use client_core::session::{Incoming, Server, Session};
use shared::consts::*;
use shared::items::HOTBAR_SLOTS;
use shared::protocol::{FLAG_DEAD, FLAG_WRECKED, InputFrame, Snapshot, encode};
use shared::quant::{from_cm, to_axis, to_mrad, unpack_quat};
use shared::replicated::{Replicated, Scene};
use shared::vehicles::vehicle_def;
use std::collections::{HashMap, VecDeque};
use std::time::{Duration, Instant};

/// How long a player whose session ended, or would not open, waits before it tries again.
const RETRY_AFTER: Duration = Duration::from_secs(1);
/// How often it pings: the server drops a session that says nothing for ten seconds, and the answer
/// times the trip there and back.
const PING_EVERY: Duration = Duration::from_secs(1);
/// How far behind the newest snapshot a client draws the others, ticks, which each input names
/// (`InputFrame::view`) for the server to wind its targets back by.
const VIEW_BEHIND: u32 = 4;

/// What one player saw of its sessions and did in the game.
#[derive(Clone, Debug, Default)]
pub struct Tally {
    /// Its name in the game and its role, and where it stood when last seen, for a run told in full.
    pub name: String,
    pub last: String,
    /// How long its sessions that got snapshots lasted in all, seconds.
    pub listened: f64,
    /// Welcomes it got: one for a session that held, more when it had to join again.
    pub joins: u32,
    /// Why each session that ended before the player left did so.
    pub drops: Vec<String>,
    /// Tries at a session that did not open.
    pub refused: u32,
    /// Whether it was in the game when the run ended.
    pub playing: bool,
    /// Snapshots it got, those of them it could not rebuild (their baseline gone), and what they
    /// came to, bytes as the server encodes them.
    pub snapshots: u64,
    pub unrebuilt: u64,
    pub bytes_down: u64,
    /// Datagrams it sent, and their bytes.
    pub datagrams_up: u64,
    pub bytes_up: u64,
    /// The time between each snapshot and the one before it, milliseconds.
    pub gaps_ms: Vec<f32>,
    /// Each ping's trip there and back, milliseconds.
    pub rtts_ms: Vec<f32>,
    /// The server's ticks a second over each of its sessions that lasted, by its snapshots' ticks.
    pub tick_rates: Vec<f64>,
    /// The first and the newest tick its snapshots have named in its current session.
    pub first_tick: u32,
    pub last_tick: u32,
    /// Its own shots the server told of: rounds that fly, and strikes and blasts.
    pub rounds: u64,
    pub strikes: u64,
    pub kills: u32,
    pub deaths: u32,
    /// Ticks it sat at a wheel, and how far its vehicles went meanwhile, metres.
    pub drove_ticks: u64,
    pub drove_m: f64,
    /// Ticks it sat in any other seat.
    pub rode_ticks: u64,
    /// How far it went on foot, metres.
    pub walked_m: f64,
    /// What it saw happen to the world while it played: buildings carved, craters dug, and
    /// buildings, trees and lines brought down. Everyone is told of each, so players agree on these.
    pub carved: u64,
    pub craters: u64,
    pub destroyed: u64,
    /// What its last welcome's catch-up said had already happened to the world: buildings carved,
    /// craters, and things brought down. All nought in a world as it starts.
    pub caught_up: [u64; 3],
}

/// A player and its session.
pub struct Player {
    server: Server,
    query: String,
    brain: Brain,
    session: Option<Session>,
    replica: Replica,
    local_id: Option<u32>,
    seq: u32,
    recent: VecDeque<InputFrame>,
    /// When each ping not yet answered was sent, by its nonce.
    pings: HashMap<u32, Instant>,
    nonce: u32,
    pinged: Instant,
    /// When the session's newest snapshot came, and its first with its tick, to time the server by.
    heard: Option<Instant>,
    began: Option<(Instant, u32)>,
    /// True from a welcome until its catch-up's list of what is down has come: that one is how the
    /// world stood, not something that happened.
    catching_up: bool,
    /// Where it was last tick, and whether at a wheel, to add up how far it goes.
    was: Option<([f32; 3], bool)>,
    pub tally: Tally,
}

/// The entity `id` of `scene`, which is in id order.
fn entity(scene: &Scene, id: u32) -> Option<&Replicated> {
    scene.binary_search_by_key(&id, |(id, _)| *id).ok().map(|at| &scene[at].1)
}

fn place(entity: &Replicated) -> Option<[f32; 3]> {
    entity.place.as_ref().map(|place| [place.x, place.y, place.z].map(from_cm))
}

/// An entity's `FLAG_*` bits and its `STANCE_*`, nought of both for one that says neither.
fn flags(entity: &Replicated) -> (u8, u8) {
    entity.flags.as_ref().map_or((0, 0), |flags| (flags.flags, flags.stance))
}

/// The way a vehicle points, radians (0 faces -z, growing to the left), from its chassis's turn.
fn heading(entity: &Replicated) -> f32 {
    let Some(orientation) = &entity.orientation else { return 0.0 };
    let [x, y, z, w] = unpack_quat([orientation.qx, orientation.qy, orientation.qz]);
    // Its nose is -z turned by the quaternion.
    let (nose_x, nose_z) = (-2.0 * (x * z + w * y), -(1.0 - 2.0 * (x * x + y * y)));
    (-nose_x).atan2(-nose_z)
}

/// What `scene` shows player `own`: itself, the living soldiers on foot round it, and what there is
/// to drive. `None` while the scene does not have it.
fn seen(scene: &Scene, own: u32) -> Option<(Me, Vec<[f32; 3]>, Vec<Hull>)> {
    let mine = entity(scene, own)?;
    let (bits, stance) = flags(mine);
    let seat = mine.seated.as_ref().and_then(|seated| entity(scene, seated.vehicle).map(|vehicle| (seated, vehicle)));
    let at = match seat {
        Some((_, vehicle)) => place(vehicle),
        None => place(mine),
    }?;
    let mut slots = [(0, 0); 2];
    if let Some(hotbar) = &mine.hotbar {
        for (slot, held) in slots.iter_mut().zip(&hotbar.slots[..2.min(HOTBAR_SLOTS)]) {
            *slot = if held.item == 0 { (0, 0) } else { (held.count, held.ammo) };
        }
    }
    let ghost = stance == STANCE_GHOST || stance == STANCE_FORM;
    let me = Me {
        at,
        falling: stance == STANCE_CHUTE,
        dead: bits & FLAG_DEAD != 0 && !ghost,
        ghost,
        seat: seat.map(|(seated, vehicle)| (seated.vehicle, seated.seat, heading(vehicle))),
        slots,
    };
    let mut riders: HashMap<u32, usize> = HashMap::new();
    for (_, entity) in scene {
        if let Some(seated) = &entity.seated {
            *riders.entry(seated.vehicle).or_default() += 1;
        }
    }
    let (mut others, mut hulls) = (Vec::new(), Vec::new());
    for (id, entity) in scene {
        let (Some(at), Some(kind)) = (place(entity), entity.kind.as_ref().map(|kind| kind.kind)) else { continue };
        if *id == own || entity.projectile.is_some() || entity.pickup.is_some() {
            continue;
        }
        let (bits, stance) = flags(entity);
        if entity.orientation.is_some() {
            let def = vehicle_def(kind);
            let whole = bits & FLAG_WRECKED == 0 && entity.health.as_ref().is_none_or(|health| health.hp > 0);
            if def.kind == kind && def.seats > 0 && whole {
                hulls.push(Hull { id: *id, at, free: riders.get(id).copied().unwrap_or(0) < def.seats });
            }
        } else if kind == KIND_SOLDIER && entity.seated.is_none() && bits & FLAG_DEAD == 0 && stance != STANCE_GHOST {
            others.push(at);
        }
    }
    Some((me, others, hulls))
}

impl Player {
    /// Player number `index` of the run, of `role`, for `server`. It starts at `home` (metres x and z)
    /// when given, and keeps within `spread` metres of where it started; its chance is from `seed`.
    pub fn new(index: usize, role: Role, server: Server, home: Option<[f32; 2]>, spread: f32, seed: u64) -> Self {
        let mut query = format!("name=Load{index:02}");
        if let Some([x, z]) = home {
            query += &format!("&spawn={:.0},{:.0}", x * 100.0, z * 100.0);
        }
        if let Some(loadout) = role.loadout() {
            query += &format!("&loadout={loadout}");
        }
        let now = Instant::now();
        Self {
            server,
            query,
            brain: Brain::new(role, home, spread, seed),
            session: None,
            replica: Replica::default(),
            local_id: None,
            seq: 0,
            recent: VecDeque::new(),
            pings: HashMap::new(),
            nonce: 0,
            pinged: now,
            heard: None,
            began: None,
            catching_up: false,
            was: None,
            tally: Tally { name: format!("Load{index:02} {role:?}"), ..Tally::default() },
        }
    }

    /// Plays until `until`, a tick of input every sixtieth of a second, joining again whenever its
    /// session ends, and leaves. Gives what it saw.
    pub async fn play(mut self, until: Instant) -> Tally {
        let mut ticker = tokio::time::interval(Duration::from_secs_f64(1.0 / f64::from(TICK_RATE)));
        let mut retry = Instant::now();
        loop {
            ticker.tick().await;
            let now = Instant::now();
            if now >= until {
                break;
            }
            if self.session.is_none() {
                if now < retry {
                    continue;
                }
                match self.connect().await {
                    Ok(session) => self.session = Some(session),
                    Err(_) => {
                        self.tally.refused += 1;
                        retry = Instant::now() + RETRY_AFTER;
                    }
                }
                ticker.reset();
                continue;
            }
            if let Some(reason) = self.step(now) {
                self.closed();
                self.tally.drops.push(reason);
                retry = now + RETRY_AFTER;
            }
        }
        self.tally.playing = self.local_id.is_some();
        self.closed();
        if let Some(session) = self.session.take() {
            session.leave(BYE_LEAVING, WHY_NONE).await;
        }
        self.tally
    }

    async fn connect(&self) -> anyhow::Result<Session> {
        let endpoint = self.server.endpoint().await?;
        Session::connect(&endpoint, &self.query).await
    }

    /// Ends the session's account: the rate the server ticked at over it is noted, and what belongs
    /// to it forgotten.
    fn closed(&mut self) {
        if let (Some((began, first)), Some(heard)) = (self.began, self.heard) {
            let seconds = heard.duration_since(began).as_secs_f64();
            self.tally.listened += seconds;
            if seconds >= 5.0 {
                self.tally.tick_rates.push(f64::from(self.tally.last_tick.saturating_sub(first)) / seconds);
            }
        }
        if let Some(session) = &mut self.session
            && session.is_closed()
        {
            self.session = None;
        }
        self.local_id = None;
        self.replica.reset();
        self.recent.clear();
        self.pings.clear();
        (self.heard, self.began, self.was) = (None, None, None);
    }

    /// One tick: takes in what has arrived and sends the tick's input. Gives why the session ended,
    /// if it has.
    fn step(&mut self, now: Instant) -> Option<String> {
        let arrived = self.session.as_mut().map(Session::poll).unwrap_or_default();
        for incoming in arrived {
            match incoming {
                Incoming::Message(message) => self.receive(message, now),
                Incoming::Closed(reason) => return Some(reason),
            }
        }
        if now.duration_since(self.pinged) >= PING_EVERY {
            self.pinged = now;
            self.nonce += 1;
            self.pings.insert(self.nonce, now);
            self.send(&encode_ping(self.nonce));
        }
        // Inputs are for a player in the game: none before the welcome.
        let own = self.local_id?;
        let act = match self.replica.newest().and_then(|scene| seen(scene, own)) {
            Some((me, others, hulls)) => {
                self.travelled(&me);
                if self.seq.is_multiple_of(TICK_RATE) {
                    let state = if me.falling { "falling" } else if me.dead { "dead" } else if me.ghost { "a ghost" } else if me.seat.is_some() { "seated" } else { "on foot" };
                    self.tally.last = format!("{state} at {:.0}, {:.0}, {:.0}, with {} soldiers and {} vehicles ({} with a seat free) in sight", me.at[0], me.at[1], me.at[2], others.len(), hulls.len(), hulls.iter().filter(|hull| hull.free).count());
                }
                self.brain.decide(&View { me, others: &others, hulls: &hulls })
            }
            None => Act::default(),
        };
        self.seq += 1;
        let view = self.replica.baseline().saturating_sub(VIEW_BEHIND) & 0xffff;
        self.recent.push_back(InputFrame { seq: self.seq, strafe: to_axis(act.strafe), forward: to_axis(act.forward), yaw: to_mrad(act.yaw), buttons: act.buttons, pitch: to_mrad(act.pitch), view: view as u16, slot: act.slot, ..InputFrame::default() });
        if self.recent.len() > INPUT_REDUNDANCY {
            self.recent.pop_front();
        }
        let frames: Vec<InputFrame> = self.recent.iter().copied().collect();
        self.send(&encode_input(&frames, self.replica.baseline()));
        None
    }

    fn send(&mut self, bytes: &[u8]) {
        if let Some(session) = &self.session {
            session.send(bytes);
            self.tally.datagrams_up += 1;
            self.tally.bytes_up += bytes.len() as u64;
        }
    }

    /// Adds up how far the player has come since last tick, on foot or at a wheel. A jump of more
    /// than a tick could cover is a new life somewhere else, and is not counted.
    fn travelled(&mut self, me: &Me) {
        let driving = me.seat.is_some_and(|(_, seat, _)| seat == 0);
        match me.seat {
            Some((_, 0, _)) => self.tally.drove_ticks += 1,
            Some(_) => self.tally.rode_ticks += 1,
            None => {}
        }
        if let Some((was, drove)) = self.was {
            let went = f64::from((me.at[0] - was[0]).hypot(me.at[2] - was[2]));
            if went < 5.0 && !me.ghost && !me.falling {
                match (drove && driving, me.seat.is_none()) {
                    (true, _) => self.tally.drove_m += went,
                    (false, true) => self.tally.walked_m += went,
                    _ => {}
                }
            }
        }
        self.was = Some((me.at, driving));
    }

    fn receive(&mut self, message: ServerMessage, now: Instant) {
        match message {
            ServerMessage::Welcome(welcome) => {
                if welcome.version != PROTOCOL_VERSION {
                    return;
                }
                self.local_id = Some(welcome.id);
                self.replica.reset();
                self.recent.clear();
                self.catching_up = true;
                self.tally.joins += 1;
                self.tally.caught_up = [0; 3];
            }
            ServerMessage::Snapshot(snapshot) => self.snapshot(&snapshot, now),
            ServerMessage::Pong(pong) => {
                if let Some(sent) = self.pings.remove(&pong.nonce) {
                    self.tally.rtts_ms.push(now.duration_since(sent).as_secs_f32() * 1000.0);
                }
            }
            ServerMessage::Kill(kill) => {
                if Some(kill.killer) == self.local_id && kill.killer != kill.victim {
                    self.tally.kills += 1;
                }
                if Some(kill.victim) == self.local_id {
                    self.tally.deaths += 1;
                }
            }
            ServerMessage::Carved(carved) => {
                let count = carved.buildings.len() as u64;
                if carved.live { self.tally.carved += count } else { self.tally.caught_up[0] += count }
            }
            ServerMessage::Cratered(cratered) => {
                let count = cratered.craters.len() as u64;
                if cratered.live { self.tally.craters += count } else { self.tally.caught_up[1] += count }
            }
            ServerMessage::Destroyed(destroyed) => {
                let count = destroyed.objects.len() as u64;
                if std::mem::take(&mut self.catching_up) { self.tally.caught_up[2] += count } else { self.tally.destroyed += count }
            }
            _ => {}
        }
    }

    fn snapshot(&mut self, snapshot: &Snapshot, now: Instant) {
        let Some(own) = self.local_id else { return };
        self.tally.snapshots += 1;
        self.tally.bytes_down += encode(snapshot).len() as u64;
        if let Some(heard) = self.heard {
            self.tally.gaps_ms.push(now.duration_since(heard).as_secs_f32() * 1000.0);
        }
        self.heard = Some(now);
        if self.began.is_none() {
            self.began = Some((now, snapshot.tick));
            self.tally.first_tick = snapshot.tick;
        }
        self.tally.last_tick = self.tally.last_tick.max(snapshot.tick);
        self.tally.rounds += snapshot.bullets.iter().filter(|round| round.shooter == own).count() as u64;
        self.tally.strikes += snapshot.shots.iter().filter(|shot| shot.shooter == own).count() as u64;
        if self.replica.receive(snapshot.tick, snapshot.baseline, &snapshot.updates, &snapshot.removed).is_none() {
            self.tally.unrebuilt += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::quant::pack_quat;
    use shared::replicated::{Flags, Hotbar, Kind, Orientation, Place, Seated};

    fn at(x: f32, z: f32) -> Option<Place> {
        Some(Place { x: (x * 100.0) as i32, y: 100, z: (z * 100.0) as i32 })
    }

    fn soldier(x: f32, z: f32) -> Replicated {
        Replicated { place: at(x, z), kind: Some(Kind { kind: KIND_SOLDIER }), flags: Some(Flags::default()), ..Default::default() }
    }

    /// A jeep at `x`, `z`, turned `yaw` to the left about the vertical.
    fn jeep(x: f32, z: f32, yaw: f32) -> Replicated {
        let [qx, qy, qz] = pack_quat([0.0, (yaw / 2.0).sin(), 0.0, (yaw / 2.0).cos()]);
        Replicated { place: at(x, z), kind: Some(Kind { kind: KIND_JEEP }), orientation: Some(Orientation { qx, qy, qz }), ..Default::default() }
    }

    #[test]
    fn a_scene_shows_a_player_itself_the_living_on_foot_and_what_can_be_driven() {
        let mut dead = soldier(9.0, 9.0);
        dead.flags = Some(Flags { flags: FLAG_DEAD, ..Flags::default() });
        let mut me = soldier(1.0, 2.0);
        me.hotbar = Some(Hotbar { slots: std::array::from_fn(|slot| shared::protocol::ItemSlot { item: 2, count: 1, ammo: 30 - slot as u8 }) });
        let mut wreck = jeep(50.0, 0.0, 0.0);
        wreck.flags = Some(Flags { flags: FLAG_WRECKED, ..Flags::default() });
        let scene: Scene = vec![(3, me), (4, soldier(5.0, 6.0)), (5, dead), (8, jeep(20.0, 0.0, 0.0)), (9, wreck)];
        let (me, others, hulls) = seen(&scene, 3).unwrap();
        assert_eq!((me.at, me.seat, me.slots), ([1.0, 1.0, 2.0], None, [(1, 30), (1, 29)]));
        assert_eq!(others, vec![[5.0, 1.0, 6.0]]);
        assert_eq!(hulls, vec![Hull { id: 8, at: [20.0, 1.0, 0.0], free: true }]);
        assert!(seen(&scene, 77).is_none());
    }

    #[test]
    fn a_seated_player_is_where_its_vehicle_is_and_knows_which_way_it_points() {
        let mut me = soldier(0.0, 0.0);
        me.place = None;
        me.seated = Some(Seated { vehicle: 8, seat: 0, step: 0 });
        let scene: Scene = vec![(3, me), (8, jeep(20.0, -4.0, 0.5))];
        let (me, _, hulls) = seen(&scene, 3).unwrap();
        let (vehicle, seat, heading) = me.seat.unwrap();
        assert_eq!((me.at, vehicle, seat), ([20.0, 1.0, -4.0], 8, 0));
        assert!((heading - 0.5).abs() < 1e-3, "{heading}");
        assert!(hulls[0].free, "a jeep seats more than its driver");
    }
}
