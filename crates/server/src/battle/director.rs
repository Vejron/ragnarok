//! Who the armies are and what they do: brings them on, gives every crew and soldier its orders, lets
//! people take bots' places, and sees that crews and their vehicles find each other again.

use super::{Battle, Enlisted, Place, SIDES, count, side_of};
use crate::entities::{Respawn, With};
use crate::game::{Bot, Crew, Died, Game, Mounts, Player, Seats, Vehicle, World};
use crate::mechanics::{DRIVER, Graph, alight, gunner_seat, human, park, position_of, road_graph, road_way, seat, spawn_usable, take_home};
use shared::consts::{BLUE_COLOR, KIND_PBV, KIND_PLANE, KIND_TANK, KIND_TECHNICAL, RED_COLOR, TICK_RATE};
use shared::protocol::NOTICE_SAY;
use shared::quant::to_cm;
use shared::vec3;

/// What each side has. Two bots crew a vehicle, and two more ride in the back of a troop carrier.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Army {
    pub tanks: usize,
    pub pbvs: usize,
    pub technicals: usize,
    /// Planes flown by bots; one more stands in the base for people.
    pub planes: usize,
    /// Soldiers on foot.
    pub infantry: usize,
}

/// A time from `least` to `most` seconds, in ticks.
fn between(rng: &mut crate::rng::Rng, [least, most]: [f32; 2]) -> u32 {
    ((least + (most - least) * rng.next_f64() as f32) * TICK_RATE as f32) as u32
}

impl Army {
    /// How many soldiers it is, crews and all.
    pub fn soldiers(&self) -> usize {
        2 * (self.tanks + self.pbvs + self.technicals) + 2 * self.pbvs + self.planes + self.infantry
    }
}

/// What a side is doing, for how fast its bots and vehicles come back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Posture {
    /// Two thirds go on and a third hold what was taken last.
    Even,
    /// Everyone goes on, and what is lost is made good at once.
    Offensive,
    /// The other side is on the offensive: half hold what was taken last.
    Defensive,
    /// Every point lost, and not on the offensive: everyone holds the base, and what is lost is slow to come back.
    AtBay,
}

impl Posture {
    /// How long a fallen bot is out of it, seconds.
    fn soldier_back(self) -> u32 {
        match self {
            Posture::Even => 10,
            Posture::Offensive => 6,
            Posture::Defensive => 16,
            Posture::AtBay => 40,
        }
    }

    /// How long a vehicle is, seconds: at least the time its wreck burns.
    fn vehicle_back(self) -> u32 {
        match self {
            Posture::Even => 30,
            Posture::Offensive => 12,
            Posture::Defensive => 45,
            Posture::AtBay => 75,
        }
    }

    /// How good a shot its soldiers are: those who attack have the heart for it.
    fn skill(self) -> f32 {
        match self {
            Posture::Even => 0.45,
            Posture::Offensive => 0.65,
            Posture::Defensive | Posture::AtBay => 0.3,
        }
    }

    /// How often those who have come back set out, seconds, at least and at most.
    fn forms_up(self) -> [f32; 2] {
        match self {
            Posture::Offensive => [22.0, 32.0],
            _ => [35.0, 55.0],
        }
    }
}

/// How long a crew waits at the base for its vehicle, or a driver for its gunner, seconds.
const WAIT: u32 = 45;
/// Within this of its vehicle a crewman climbs in, metres, and from this far it walks back to it.
const BESIDE: f32 = 50.0;
const WALK_BACK: f32 = 600.0;
const WAIT_FOR_GUNNER: u32 = 12;
/// How long a vehicle may stand empty away from the base before it is taken home, seconds, and how
/// far from any player it must be, metres.
const ABANDONED: u32 = 20;
const UNSEEN: f32 = 60.0;
/// The orders are gone over every this many ticks.
const EVERY: u32 = 30;
/// Within this of the base a vehicle, or a soldier, counts as there, metres past its edge.
const HOME: f32 = 25.0;
/// The troops get out once their carrier is this near the edge of where they are going, metres.
const DISMOUNT: f32 = 15.0;
/// How far apart the points of a route are, metres: driven, and on foot, where each leg is searched.
const LEG: f32 = 12.0;
const LEG_ON_FOOT: f32 = 36.0;
/// How far apart vehicles, and soldiers, are set out in the base, metres.
const PARKING: f32 = 9.0;
const RANKS: f32 = 3.0;
/// How far past the edge of a point enemies keep a side's losses from coming back there, metres.
const TOO_HOT: f32 = 30.0;
/// How much room a vehicle needs to come back, metres from the next vehicle and from anyone on foot.
const CLEAR_OF_VEHICLES: f32 = 8.0;
const CLEAR_OF_PEOPLE: f32 = 5.0;
/// The first offensive starts this long into the battle, one lasts this long, and it is this long from
/// the end of one to the start of the next, seconds, at least and at most. Two equal armies that
/// both went forward all the time would stand at the same point all day.
const FIRST_OFFENSIVE: f32 = 200.0;
const OFFENSIVE: [f32; 2] = [270.0, 340.0];
/// A point taken on the offensive keeps it going for at least this long more, seconds, so that it can roll on.
const ROLLS_ON: f32 = 200.0;
const LULL: [f32; 2] = [15.0, 35.0];
/// How often the side that did not have the last offensive has the next.
const TURNS: f64 = 0.65;
/// Those who have come back form up where they did and set out together, for this long at a time, seconds:
/// one by one they would be shot one by one.
const SETS_OUT: f32 = 8.0;
/// Racks are filled within this of the base's edge, metres, and planes start this high over the ground
/// at this speed, metres and m/s.
const REARMS: f32 = 250.0;
const SENT_UP_AT: (f32, f32) = (80.0, 42.0);
/// The ground made ready for walking round each place before it starts, metres past its edge.
const PREPARED: f32 = 50.0;

/// A vehicle of an army.
struct Unit {
    vid: u32,
    kind: u8,
    /// Ticks it has stood empty away from the base, and until it may set out again.
    empty: u32,
    held: u32,
    /// Ticks its driver has waited for a gunner.
    waited: u32,
}

impl Unit {
    fn flies(&self) -> bool {
        self.kind == KIND_PLANE
    }
}

/// One of the places in an army that a bot fills while no person does.
struct Post {
    name: String,
    home: [f32; 2],
    /// The unit it belongs to, and its seat there.
    unit: Option<(usize, usize)>,
    /// Who fills it.
    bot: Option<u32>,
    /// The place it was last sent to, and whether by vehicle, until it needs sending again.
    sent: Option<(Place, bool)>,
    /// Ticks it has waited at the base for its vehicle.
    waited: u32,
    /// Whether its man fell in the enemy's offensive that is on.
    fell: bool,
}

pub struct Director {
    army: Army,
    roads: Graph,
    units: [Vec<Unit>; 2],
    /// The first are filled first.
    posts: [Vec<Post>; 2],
    /// Where each side's losses come back: the furthest place it holds with no enemy near.
    rally: [Place; 2],
    /// The side on the offensive, if one is, the side that was last, and the ticks until that changes.
    offensive: Option<usize>,
    /// Which sides have only their base left.
    at_bay: [bool; 2],
    last: usize,
    turn: u32,
    /// Ticks until each side's next wave has set out.
    wave: [u32; 2],
}

fn far(a: [f32; 2], b: [f32; 2]) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// Where player or vehicle `id` is on the map.
fn flat(world: &World, id: u32) -> Option<[f32; 2]> {
    let at = world.physics.car_pose(id).map(|pose| pose.position).or_else(|| position_of(world, id))?;
    Some([at[0], at[2]])
}

/// Open ground in the circle, a grid of `step` metres, nearest its middle first.
pub(super) fn spots(world: &World, place: &Place, step: f32) -> Vec<[f32; 2]> {
    let n = (place.radius / step).floor() as i32;
    let mut found: Vec<[f32; 2]> = (-n..=n)
        .flat_map(|i| (-n..=n).map(move |j| [i as f32 * step, j as f32 * step]))
        .map(|[x, z]| [place.at[0] + x, place.at[1] + z])
        .filter(|&spot| place.holds(spot) && spawn_usable(&world.map, spot.map(to_cm)))
        .collect();
    found.sort_by(|&a, &b| far(a, place.at).total_cmp(&far(b, place.at)));
    found
}

/// The `n`-th of many places to stand in the circle, spread through it.
fn stand(world: &World, place: &Place, n: usize) -> [f32; 2] {
    // The golden angle, which never lines two up.
    let turn = |k: usize| k as f32 * 2.399_963;
    (n..n + 24)
        .map(|k| {
            let out = place.radius * 0.75 * ((k % 24) as f32 / 24.0).sqrt();
            [place.at[0] + out * turn(k).cos(), place.at[1] + out * turn(k).sin()]
        })
        .find(|&spot| spawn_usable(&world.map, spot.map(to_cm)))
        .unwrap_or(place.at)
}

impl Director {
    /// Brings the armies of `battle` on.
    pub fn muster(game: &mut Game, battle: &Battle, army: Army) -> Self {
        for place in battle.bases.iter().chain(&battle.points) {
            game.world.nav.prepare(&game.world.physics, &game.world.map, place.at, place.radius + PREPARED);
        }
        let mut director = Self { army, roads: road_graph(&game.world), units: [Vec::new(), Vec::new()], posts: [Vec::new(), Vec::new()], rally: battle.bases.clone(), offensive: None, at_bay: [false; 2], last: usize::from(game.world.rng.next_f64() < 0.5), turn: (FIRST_OFFENSIVE * TICK_RATE as f32) as u32, wave: [(SETS_OUT * TICK_RATE as f32) as u32; 2] };
        for side in [0, 1] {
            director.enlist(game, battle, side);
        }
        director.fill(game);
        // They start in their vehicles, but for the pilots, who are sent up as they are told where to go.
        for side in [0, 1] {
            for post in &director.posts[side] {
                if let (Some(id), Some((unit, index))) = (post.bot, post.unit)
                    && !director.units[side][unit].flies()
                {
                    let vid = director.units[side][unit].vid;
                    seat(&mut game.world, id, vid, index);
                    if let Some(mut bot) = game.world.entities.get_mut::<Bot>(id) {
                        bot.crew = Some(Crew { vehicle: vid, seat: index });
                    }
                }
            }
        }
        director
    }

    /// Parks `side`'s vehicles in its base and lists its posts.
    fn enlist(&mut self, game: &mut Game, battle: &Battle, side: usize) {
        let base = &battle.bases[side];
        let (enemy, team) = (battle.bases[1 - side].at, SIDES[side]);
        let yaw = (-(enemy[0] - base.at[0])).atan2(-(enemy[1] - base.at[1]));
        let mut ground = spots(&game.world, base, PARKING).into_iter();
        let mut stood: Vec<[f32; 2]> = Vec::new();
        // A tank, a carrier, a technical in turn, so that each kind is spread through the line.
        let wants = [(KIND_TANK, self.army.tanks, "Tank"), (KIND_PBV, self.army.pbvs, "Pbv"), (KIND_TECHNICAL, self.army.technicals, "Technical")];
        let most = wants.iter().map(|want| want.1).max().unwrap_or(0);
        let (mut crews, mut troops) = (Vec::new(), Vec::new());
        for n in 0..most {
            for &(kind, _, name) in wants.iter().filter(|want| n < want.1) {
                let Some((vid, spot)) = ground.by_ref().find_map(|spot| Some((park(&mut game.world, kind, spot, yaw)?, spot))) else {
                    tracing::warn!(side, name, "no room in the base for every vehicle");
                    continue;
                };
                game.world.entities.insert(vid, Enlisted(team));
                stood.push(spot);
                let unit = self.units[side].len();
                self.units[side].push(Unit { vid, kind, empty: 0, held: 0, waited: 0 });
                let (sin, cos) = yaw.sin_cos();
                // Beside it, clear of its hull.
                let home = |out: f32, back: f32| [spot[0] + cos * out + sin * back, spot[1] - sin * out + cos * back];
                let post = |what: &str, index: usize, home: [f32; 2]| Post { name: format!("{name} {} {what}", n + 1), home, unit: Some((unit, index)), bot: None, sent: None, waited: 0, fell: false };
                crews.push(post("driver", DRIVER, home(3.6, 0.0)));
                crews.push(post("gunner", gunner_seat(kind).unwrap_or(1), home(3.6, 1.5)));
                if kind == KIND_PBV {
                    troops.push(post("rifle", 2, home(3.6, 3.0)));
                    troops.push(post("rifle", 3, home(3.6, 4.5)));
                }
            }
        }
        let mut pilots = Vec::new();
        for n in 0..=self.army.planes {
            let Some((vid, spot)) = ground.by_ref().find_map(|spot| Some((park(&mut game.world, KIND_PLANE, spot, yaw)?, spot))) else { break };
            game.world.entities.insert(vid, Enlisted(team));
            stood.push(spot);
            // The last is for whoever wants to fly it, and has no post.
            if n < self.army.planes {
                pilots.push(Post { name: format!("Pilot {}", n + 1), home: stand(&game.world, base, n), unit: Some((self.units[side].len(), DRIVER)), bot: None, sent: None, waited: 0, fell: false });
            }
            self.units[side].push(Unit { vid, kind: KIND_PLANE, empty: 0, held: 0, waited: 0 });
        }
        let clear: Vec<[f32; 2]> = spots(&game.world, base, RANKS).into_iter().filter(|&spot| stood.iter().all(|&at| far(at, spot) > 6.0)).take(self.army.infantry).collect();
        let foot = clear.into_iter().enumerate().map(|(n, home)| Post { name: format!("Rifleman {}", n + 1), home, unit: None, bot: None, sent: None, waited: 0, fell: false });
        self.posts[side] = crews.into_iter().chain(pilots).chain(troops).chain(foot).collect();
        tracing::info!(side, vehicles = self.units[side].len(), soldiers = self.posts[side].len(), "army mustered");
    }

    /// Keeps each side at strength: bots in the first posts, as many as there are more posts than people.
    fn fill(&mut self, game: &mut Game) {
        for side in [0, 1] {
            let people = game.world.entities.ids::<With<Player>>().into_iter().filter(|&id| human(&game.world, id) && game.world.entities.get::<Player>(id).is_some_and(|player| player.team == SIDES[side])).count();
            let bots = self.posts[side].len().saturating_sub(people);
            let (delay, skill) = (self.posture(side).soldier_back() * TICK_RATE, self.posture(side).skill());
            for (n, post) in self.posts[side].iter_mut().enumerate() {
                if post.bot.is_some_and(|id| !game.world.entities.has::<Bot>(id)) {
                    post.bot = None;
                }
                match post.bot {
                    Some(id) if n >= bots => {
                        game.remove_bot(id);
                        post.bot = None;
                    }
                    None if n < bots => {
                        let Some(id) = game.add_bot_as(post.name.clone(), post.home, SIDES[side], vec![post.home]) else { continue };
                        if let Some(mut respawn) = game.world.entities.get_mut::<Respawn>(id) {
                            respawn.delay = delay;
                        }
                        if let Some(mut bot) = game.world.entities.get_mut::<Bot>(id) {
                            (bot.march, bot.aim.skill) = (true, skill);
                        }
                        (post.bot, post.sent) = (Some(id), None);
                    }
                    _ => {}
                }
            }
        }
    }

    /// One tick: the dead are counted, the front moves, and now and then everyone is told where to go.
    pub fn tick(&mut self, game: &mut Game) {
        let Some(mut battle) = game.world.battle.take() else { return };
        let killers: Vec<(u32, Option<u32>)> = game.world.happened::<Died>().map(|died| (died.victim, died.killer)).collect();
        for (victim, killer) in killers {
            let side = |id: u32| game.world.entities.get::<Player>(id).and_then(|player| side_of(player.team));
            if let (Some(lost), Some(by)) = (side(victim), killer.and_then(side))
                && lost != by
                && battle.ended.is_none()
            {
                battle.kills[by] += 1;
            }
        }
        let before = (battle.held, battle.ended.is_some());
        battle.step(|place| count(&game.world, place));
        if (battle.held, battle.ended.is_some()) != before {
            game.battle_news(&battle, before.0);
            self.at_bay = [0, 1].map(|side| battle.at_bay(side));
            self.steady(&mut game.world);
            if self.offensive.is_some_and(|side| battle.held[side] > before.0[side]) {
                self.turn = self.turn.max((ROLLS_ON * TICK_RATE as f32) as u32);
            }
        }
        if game.world.tick.is_multiple_of(TICK_RATE) {
            game.send_front(&battle);
        }
        game.world.battle = Some(battle.clone());
        if game.world.tick.is_multiple_of(EVERY) {
            self.fill(game);
            self.turn(game);
            for side in [0, 1] {
                self.command(&mut game.world, &battle, side);
                self.recover(&mut game.world, &battle, side);
                self.air(&mut game.world, &battle, side);
            }
        }
        for side in [0, 1] {
            self.order(&mut game.world, &battle, side);
        }
    }

    /// The planes: racks filled over the base, and a pilot with a plane whole and on the ground there
    /// started in the air over it. None of them lands, and one that has come down whole is fetched home.
    fn air(&mut self, world: &mut World, battle: &Battle, side: usize) {
        let base = &battle.bases[side];
        let ahead = battle.target(side).at;
        for u in 0..self.units[side].len() {
            let unit = &mut self.units[side][u];
            if !unit.flies() || world.entities.dead(unit.vid) {
                continue;
            }
            let Some(pose) = world.physics.car_pose(unit.vid) else { continue };
            let at = [pose.position[0], pose.position[2]];
            if far(at, base.at) < base.radius + REARMS
                && let Some(mut mounts) = world.entities.get_mut::<Mounts>(unit.vid)
            {
                let defs = mounts.defs;
                for (mount, def) in mounts.state.iter_mut().zip(defs) {
                    if let Some(ammo) = def.ammo {
                        mount.ammo = ammo.full;
                    }
                }
            }
            let Some(n) = self.posts[side].iter().position(|post| post.unit == Some((u, DRIVER))) else { continue };
            let Some(id) = self.posts[side][n].bot.filter(|&id| world.entities.alive(id)) else { continue };
            let aboard = world.entities.get::<Player>(id).is_some_and(|player| player.seat.is_some_and(|seat| seat.vehicle == unit.vid));
            // Down, but not wrecked: it will not get up again by itself.
            let down = aboard && vec3::length(pose.velocity) < 4.0;
            if aboard && !down {
                unit.waited = 0;
                // With no bombs left it goes by way of the base.
                let empty = world.entities.get::<Mounts>(unit.vid).is_some_and(|mounts| mounts.state.iter().zip(mounts.defs).any(|(mount, def)| def.ammo.is_some() && mount.ammo == 0));
                let over = if empty { base.at } else { ahead };
                if let Some(mut bot) = world.entities.get_mut::<Bot>(id).filter(|bot| bot.route.last() != Some(&over)) {
                    bot.route = vec![over];
                }
                continue;
            }
            if down {
                unit.waited += EVERY;
                if unit.waited < WAIT_FOR_GUNNER * TICK_RATE {
                    continue;
                }
                alight(world, id);
                if let Some(mut bot) = world.entities.get_mut::<Bot>(id) {
                    bot.crew = None;
                }
                take_home(world, unit.vid);
                unit.waited = 0;
                unit.held = Posture::Even.vehicle_back() * TICK_RATE;
            }
            let vacant = world.entities.get::<Seats>(unit.vid).is_some_and(Seats::vacant);
            if unit.held > 0 || !vacant {
                continue;
            }
            seat(world, id, unit.vid, DRIVER);
            let (dx, dz) = (ahead[0] - base.at[0], ahead[1] - base.at[1]);
            let (yaw, out) = ((-dx).atan2(-dz), dx.hypot(dz).max(1.0));
            // Side by side, so that those sent up at once do not meet.
            let aside = (u as f32 % 4.0 - 1.5) * 25.0;
            let (x, z) = (base.at[0] - dz / out * aside, base.at[1] + dx / out * aside);
            world.physics.set_car_dive(unit.vid, [x, world.map.ground.height_at(x, z) + SENT_UP_AT.0, z], yaw, 0.0, SENT_UP_AT.1);
            if let Some(mut bot) = world.entities.get_mut::<Bot>(id) {
                (bot.crew, bot.route, bot.sortie) = (Some(Crew { vehicle: unit.vid, seat: DRIVER }), vec![ahead], Default::default());
            }
        }
    }

    fn posture(&self, side: usize) -> Posture {
        match self.offensive {
            Some(on) if on == side => Posture::Offensive,
            _ if self.at_bay[side] => Posture::AtBay,
            None => Posture::Even,
            Some(_) => Posture::Defensive,
        }
    }

    /// Everyone may go back to the front again, as it has moved or an offensive has started or ended; and
    /// how fast the losses come back, and how they shoot, is as it now stands.
    fn steady(&mut self, world: &mut World) {
        for side in [0, 1] {
            let (delay, skill) = (self.posture(side).soldier_back() * TICK_RATE, self.posture(side).skill());
            for post in &mut self.posts[side] {
                post.fell = false;
                let Some(id) = post.bot else { continue };
                if let Some(mut respawn) = world.entities.get_mut::<Respawn>(id) {
                    respawn.delay = delay;
                }
                if let Some(mut bot) = world.entities.get_mut::<Bot>(id) {
                    bot.aim.skill = skill;
                }
            }
        }
    }

    /// Starts an offensive, or ends one, when it is time.
    fn turn(&mut self, game: &mut Game) {
        self.turn = self.turn.saturating_sub(EVERY);
        if self.turn > 0 {
            return;
        }
        self.offensive = match self.offensive {
            Some(_) => None,
            None => {
                self.last = if game.world.rng.next_f64() < TURNS { 1 - self.last } else { self.last };
                game.notice(NOTICE_SAY, &format!("{} goes on the offensive", ["Blue", "Red"][self.last]));
                Some(self.last)
            }
        };
        self.turn = between(&mut game.world.rng, if self.offensive.is_some() { OFFENSIVE } else { LULL });
        self.steady(&mut game.world);
    }

    /// Where `side`'s losses gather, and when those who have go: one place further back while it is on
    /// the defensive, since what comes back onto the point itself could never be driven off it.
    fn command(&mut self, world: &mut World, battle: &Battle, side: usize) {
        let quiet = |place: &&Place| count(world, &Place { radius: place.radius + TOO_HOT, ..(*place).clone() })[1 - side] == 0;
        let held = battle.held[side];
        let points: Vec<&Place> = if side == 0 { battle.points[..held].iter().rev().collect() } else { battle.points[battle.points.len() - held..].iter().collect() };
        let skipped = usize::from(self.posture(side) == Posture::Defensive);
        self.rally[side] = points.into_iter().skip(skipped).find(quiet).unwrap_or(&battle.bases[side]).clone();
        self.wave[side] = self.wave[side].saturating_sub(EVERY);
        if self.wave[side] == 0 {
            self.wave[side] = between(&mut world.rng, self.posture(side).forms_up());
        }
    }

    /// Sees that vehicle `unit` comes back in its side's rally, on ground nothing stands on.
    fn bring_back(world: &mut World, rally: &Place, vid: u32) {
        let clear = |spot: [f32; 2]| {
            let vehicles = world.entities.ids::<With<Vehicle>>().into_iter().filter(|&other| other != vid).filter_map(|other| flat(world, other));
            let people = world.entities.all::<Player>().filter(|(_, player)| player.seat.is_none()).map(|(_, player)| [player.character.position[0], player.character.position[2]]);
            vehicles.into_iter().all(|at| far(at, spot) > CLEAR_OF_VEHICLES) && people.into_iter().all(|at| far(at, spot) > CLEAR_OF_PEOPLE)
        };
        let Some((was, yaw)) = world.entities.get::<Vehicle>(vid).map(|vehicle| vehicle.home) else { return };
        if rally.holds([was[0], was[2]]) && clear([was[0], was[2]]) {
            return;
        }
        let Some([x, z]) = spots(world, rally, PARKING).into_iter().find(|&spot| clear(spot)) else { return };
        let over = was[1] - world.map.ground.height_at(was[0], was[2]);
        let home = ([x, world.map.ground.height_at(x, z) + over, z], yaw);
        world.entities.of_mut::<Vehicle>(vid).home = home;
    }

    /// Vehicles wrecked, or left standing by their crews: back at the rally, and held there a while. The fallen come
    /// back there too, or by their own vehicle where that stands out of the enemy's way: a driver whose
    /// gunner falls goes on, and need not turn back against the rest of the column.
    fn recover(&mut self, world: &mut World, battle: &Battle, side: usize) {
        let (rally, posture) = (self.rally[side].clone(), self.posture(side));
        for unit in &mut self.units[side] {
            unit.held = unit.held.saturating_sub(EVERY);
            let Some(at) = flat(world, unit.vid) else { continue };
            if world.entities.dead(unit.vid) {
                // It is put back where it started once it has burnt out (`Vehicles`), and waits out the rest there.
                unit.held = posture.vehicle_back() * TICK_RATE - shared::consts::WRECK_TICKS;
                unit.empty = 0;
                // Planes come back to the base alone, where there is room to take off.
                if !unit.flies() {
                    Self::bring_back(world, &rally, unit.vid);
                }
                continue;
            }
            let vacant = world.entities.get::<Seats>(unit.vid).is_some_and(Seats::vacant);
            let base = &battle.bases[side];
            if unit.flies() && far(at, base.at) < base.radius + HOME {
                unit.empty = 0;
                continue;
            }
            if !vacant || far(at, rally.at) < rally.radius + HOME {
                unit.empty = 0;
                continue;
            }
            unit.empty += EVERY;
            let watched = world.entities.all::<Player>().any(|(id, player)| human(world, id) && far([player.character.position[0], player.character.position[2]], at) < UNSEEN);
            if unit.empty >= ABANDONED * TICK_RATE && !watched {
                if !unit.flies() {
                    Self::bring_back(world, &rally, unit.vid);
                }
                take_home(world, unit.vid);
                unit.empty = 0;
            }
        }
        for n in 0..self.posts[side].len() {
            let post = &self.posts[side][n];
            let Some(id) = post.bot.filter(|&id| !world.entities.alive(id)) else { continue };
            let fell = posture == Posture::Defensive;
            let beside = post.unit.and_then(|(unit, index)| {
                let vid = self.units[side][unit].vid;
                let (home, facing) = world.entities.get::<Vehicle>(vid)?.home;
                // Where it stands, out in the field too, or where it will be put back.
                let (at, yaw) = if world.entities.dead(vid) { (home, facing) } else { world.physics.car_pose(vid).map(|pose| (pose.position, pose.yaw()))? };
                let [x, _, z] = at;
                let (sin, cos) = yaw.sin_cos();
                let (out, back) = (3.6, 1.5 * index as f32);
                Some([x + cos * out + sin * back, z - sin * out + cos * back])
            });
            let rally = if post.unit.is_some_and(|(unit, _)| self.units[side][unit].flies()) { &battle.bases[side] } else { &rally };
            // Not on a point the side has lost since, nor in the enemy's sight.
            let quiet = |at: [f32; 2]| rally.holds(at) || count(world, &Place { name: String::new(), at, radius: 2.0 * TOO_HOT })[1 - side] == 0;
            let home = beside.filter(|&at| quiet(at) && spawn_usable(&world.map, at.map(to_cm))).unwrap_or_else(|| stand(world, rally, n));
            if let Some(mut player) = world.entities.get_mut::<Player>(id) {
                player.spawns = vec![home.map(to_cm)];
            }
            (self.posts[side][n].home, self.posts[side][n].fell) = (home, fell);
        }
    }

    /// Where the `n`-th of `side` is to be, going on or holding what was taken last. On the defensive those who
    /// `fell` make ready at the place behind, so that a point can be worn down.
    fn post_at(&self, battle: &Battle, side: usize, n: usize, fell: bool) -> Place {
        let holds = match self.posture(side) {
            Posture::Even => n % 3 == 2,
            Posture::Offensive => false,
            Posture::Defensive => n.is_multiple_of(2),
            Posture::AtBay => return battle.bases[side].clone(),
        };
        if fell && self.posture(side) == Posture::Defensive {
            self.rally[side].clone()
        } else if holds && battle.held[side] > 0 {
            battle.front(side).clone()
        } else {
            battle.target(side).clone()
        }
    }

    fn order(&mut self, world: &mut World, battle: &Battle, side: usize) {
        let base = &self.rally[side].clone();
        let sets_out = (self.wave[side] as f32) <= SETS_OUT * TICK_RATE as f32;
        // A share of them each tick, since finding a way by road for all of them at once would be felt.
        for n in ((world.tick % EVERY) as usize..self.posts[side].len()).step_by(EVERY as usize) {
            // A crew, and the troops with it, goes where its vehicle does; each soldier on foot by itself.
            let post = &self.posts[side][n];
            let leader = post.unit.and_then(|(unit, _)| self.posts[side].iter().find(|post| post.unit == Some((unit, DRIVER)))).unwrap_or(post);
            let goal = self.post_at(battle, side, post.unit.map_or(n, |(unit, _)| unit), leader.fell);
            let post = &mut self.posts[side][n];
            let Some(id) = post.bot else { continue };
            if post.unit.is_some_and(|(unit, _)| self.units[side][unit].flies()) {
                continue;
            }
            if !world.entities.alive(id) {
                (post.sent, post.waited) = (None, 0);
                continue;
            }
            let Some(player) = world.entities.get::<Player>(id) else { continue };
            let (seated, Some(position)) = (player.seat.filter(|seat| !seat.remote), position_of(world, id)) else { continue };
            let here = [position[0], position[2]];
            if let (Some(seat), Some((unit, _))) = (seated, post.unit) {
                let vid = self.units[side][unit].vid;
                post.waited = 0;
                if seat.vehicle != vid {
                    continue;
                }
                if seat.index >= 2 && self.units[side][unit].kind == KIND_PBV {
                    // The troops: out at the edge of where they are going, not to climb back in this life.
                    if far(here, goal.at) < goal.radius + DISMOUNT && far(here, base.at) > base.radius {
                        alight(world, id);
                        if let Some(mut bot) = world.entities.get_mut::<Bot>(id) {
                            bot.crew = None;
                        }
                        post.sent = None;
                    }
                    continue;
                }
                if seat.index != DRIVER {
                    // Alone in it with nobody at the wheel: it takes the wheel.
                    let alone = world.entities.get::<Seats>(vid).is_some_and(|seats| seats.rider(DRIVER).is_none());
                    if alone && !world.entities.get::<Bot>(id).is_some_and(|bot| bot.sight.sees) && post.sent.is_none() {
                        alight(world, id);
                        crate::mechanics::seat(world, id, vid, DRIVER);
                        if let Some(mut bot) = world.entities.get_mut::<Bot>(id) {
                            bot.crew = Some(Crew { vehicle: vid, seat: DRIVER });
                        }
                    }
                    continue;
                }
                let home = far(here, base.at) < base.radius + HOME;
                let gunner = gunner_seat(self.units[side][unit].kind).is_some_and(|index| world.entities.get::<Seats>(vid).is_some_and(|seats| seats.rider(index).is_some()));
                let unit = &mut self.units[side][unit];
                if home && post.sent.is_none() && (unit.held > 0 || !sets_out || (!gunner && unit.waited < WAIT_FOR_GUNNER * TICK_RATE)) {
                    unit.waited += EVERY;
                    if let Some(mut bot) = world.entities.get_mut::<Bot>(id) {
                        bot.route.clear();
                    }
                    continue;
                }
                if gunner {
                    unit.waited = 0;
                }
                if post.sent.as_ref() != Some(&(goal.clone(), true)) {
                    let route = self.route(world, position, stand(world, &goal, n), LEG);
                    send(world, id, route);
                    self.posts[side][n].sent = Some((goal, true));
                }
                continue;
            }
            // On foot. A crewman goes back to the vehicle, unless it is too far or taken, and waits by it
            // while it is on its way back; the troops of a carrier only climb in where they come back.
            if let Some((unit, index)) = post.unit
                && post.waited < WAIT * TICK_RATE
                && let Some(vehicle) = world.entities.get::<Vehicle>(self.units[side][unit].vid).map(|vehicle| vehicle.home.0)
            {
                let vid = self.units[side][unit].vid;
                let stands = if world.entities.dead(vid) { Some([vehicle[0], vehicle[2]]) } else { flat(world, vid) };
                let taken = world.entities.get::<Seats>(vid).is_none_or(|seats| seats.rider(index).is_some() || seats.riders().any(|rider| human(world, rider)));
                let off = stands.map_or(f32::MAX, |at| far(here, at));
                let troops = index >= 2 && self.units[side][unit].kind == KIND_PBV;
                let climbs_in = !troops || post.sent.as_ref().is_none_or(|(place, _)| place.name.is_empty());
                if let Some(at) = stands.filter(|_| !taken && climbs_in && off < if troops { BESIDE } else { WALK_BACK }) {
                    // Nameless, as no place of the battle is.
                    let there = Place { name: String::new(), at: at.map(|v| (v / BESIDE).round() * BESIDE), radius: 0.0 };
                    let beside = off < BESIDE;
                    if beside {
                        post.waited += EVERY;
                    }
                    let waits = world.entities.dead(vid);
                    if post.sent.as_ref() != Some(&(there.clone(), beside)) {
                        let route = if beside { vec![[at[0] + 3.6, at[1]]] } else { self.route(world, position, at, LEG_ON_FOOT) };
                        send(world, id, route);
                        self.posts[side][n].sent = Some((there, beside));
                    }
                    if let Some(mut bot) = world.entities.get_mut::<Bot>(id) {
                        bot.crew = (beside && !waits).then_some(Crew { vehicle: vid, seat: index });
                    }
                    continue;
                }
            }
            // Come back to life, and not yet sent anywhere: it stays until the others go.
            if post.sent.is_none() && !sets_out && far(here, base.at) < base.radius {
                let stay = vec![post.home];
                if world.entities.get::<Bot>(id).is_some_and(|bot| bot.route != stay) {
                    send(world, id, stay);
                }
                continue;
            }
            if post.sent.as_ref() != Some(&(goal.clone(), false)) {
                let route = self.route(world, position, stand(world, &goal, n), LEG_ON_FOOT);
                send(world, id, route);
                if let Some(mut bot) = world.entities.get_mut::<Bot>(id) {
                    bot.crew = None;
                }
                self.posts[side][n].sent = Some((goal, false));
            }
        }
    }

    /// The way from `from` to `to`: by road, unless `to` is near enough to go straight there.
    fn route(&self, world: &World, from: [f32; 3], to: [f32; 2], apart: f32) -> Vec<[f32; 2]> {
        const STRAIGHT: f32 = 80.0;
        let here = [from[0], from[2]];
        let end = [to[0], world.map.ground.height_at(to[0], to[1]), to[1]];
        let mut way = if far(here, to) < STRAIGHT { Vec::new() } else { road_way(&self.roads, from, end, apart).unwrap_or_default() };
        way.push(to);
        way
    }
}

/// Sets bot `id` off down `route`.
fn send(world: &mut World, id: u32, route: Vec<[f32; 2]>) {
    let Some(mut bot) = world.entities.get_mut::<Bot>(id) else { return };
    (bot.route, bot.next, bot.pause_left) = (route, 0, 0);
    bot.walk = Default::default();
}

/// The outfit a side wears.
pub fn outfit(side: usize) -> u8 {
    [BLUE_COLOR, RED_COLOR][side]
}
