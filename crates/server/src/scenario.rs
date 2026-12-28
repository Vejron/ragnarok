//! Scenarios: what happens in a world, read from its `scenario.json` (see BOTS.md). A scenario has
//! named areas, squads of bots and triggers. A trigger fires when all of its conditions come true
//! (someone enters an area, a squad is cleared, time has passed, another trigger is done), and then
//! does its actions: spawns or removes a squad, tells everyone something, sets the objective, or
//! ends the scenario won or lost. After the end it starts again from the top.
//!
//! The file names things; `Scenario` holds them as indices, checked once when it is read, so a
//! typo stops the server with a message instead of a trigger that never fires.

use crate::game::{Bot, Game, Player, Seats, Temper, Vehicle, World, Wreck};
use crate::entities::With;
use crate::mechanics::{position_of, remove_vehicle};
use anyhow::{Context, Result, bail};
use serde::Deserialize;
use shared::consts::{DELIVERY_JOBS, TICK_RATE};
use shared::items::{HOTBAR_SLOTS, ITEM_COUNT, ITEM_NONE, def};
use shared::protocol::ItemSlot;
use shared::protocol::{NOTICE_LOST, NOTICE_OBJECTIVE, NOTICE_SAY, NOTICE_WON};
use shared::airfield::{Field, HEART};
use shared::day::Day;
use shared::world::{Airfield, WorldFile};
use std::collections::BTreeMap;
use std::path::Path;

mod horde;

use crate::battle::{Army, Battle, KINDS, OPENS_AT, Place, garrisoned};

/// Longest text a notice may carry, characters.
const MAX_TEXT: usize = 200;
/// How long the name of a side in a battle may be, characters: it has to fit on a button.
const MAX_SIDE_NAME: usize = 32;

// The file, as written.

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FileSpec {
    #[serde(default)]
    areas: BTreeMap<String, AreaSpec>,
    #[serde(default)]
    squads: BTreeMap<String, SquadSpec>,
    #[serde(default)]
    triggers: Vec<TriggerSpec>,
    /// Seconds from the end until it starts again.
    #[serde(default = "restart")]
    restart: f32,
    /// Where the backpack starts, in a world with the backpack mode (GAME-MODES.md#the-backpack).
    #[serde(default)]
    backpack: Option<SpotSpec>,
    /// The delivery mode's board (GAME-MODES.md#deliveries).
    #[serde(default)]
    deliveries: Option<DeliveriesSpec>,
    /// Zombies that rise in hordes at night (GAME-MODES.md#zombies).
    #[serde(default)]
    zombies: Option<ZombiesSpec>,
    /// Cars that drive the world's roads (TRAFFIC.md).
    #[serde(default)]
    traffic: Option<TrafficSpec>,
    /// Police and ambulances on those roads (TRAFFIC.md#emergency-services).
    #[serde(default)]
    emergency: Option<EmergencySpec>,
    /// Two armies fighting for each other's base (GAME-MODES.md#the-battle).
    #[serde(default)]
    battle: Option<BattleSpec>,
    /// Two armies fighting over the checkpoints between their airfields (GAME-MODES.md#the-front).
    #[serde(default)]
    front: Option<FrontSpec>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BattleSpec {
    /// What blue and red are called, if not that.
    #[serde(default)]
    sides: Option<[String; 2]>,
    blue: PlaceSpec,
    red: PlaceSpec,
    /// The points between them, from blue's base to red's.
    points: Vec<PlaceSpec>,
    #[serde(default)]
    army: ArmySpec,
    #[serde(default = "battle_minutes")]
    minutes: f32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FrontSpec {
    /// What blue and red are called, if not that.
    #[serde(default)]
    sides: Option<[String; 2]>,
    blue: HalfSpec,
    red: HalfSpec,
    /// What waits at each airfield, besides the aircraft on its stands and those who man the checkpoints.
    army: ArmySpec,
    #[serde(default = "front_minutes")]
    minutes: f32,
    /// What part of a day it lasts from and to, 0 to 1 from midnight.
    day: [f32; 2],
}

/// What a side of a front has at the start.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct HalfSpec {
    /// Its airfield, by its number in the world's `area.json`, and what it is called.
    airfield: usize,
    name: String,
    checkpoints: Vec<PlaceSpec>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PlaceSpec {
    name: String,
    lat: f64,
    lon: f64,
    radius: f32,
}

/// What each side has.
#[derive(Deserialize)]
#[serde(deny_unknown_fields, default)]
struct ArmySpec {
    /// The vehicles of each platoon, by the names in `battle::KINDS`.
    platoons: Vec<Vec<String>>,
    planes: usize,
    infantry: usize,
    /// Drone operators.
    drones: usize,
    /// Ambulances, each a platoon of its own.
    ambulances: usize,
    /// Helicopters, each with a squad of riflemen.
    helicopters: usize,
}

impl Default for ArmySpec {
    fn default() -> Self {
        let platoons: [&[&str]; 6] = [&["tank", "tank", "strf"], &["tank", "tank", "pbv"], &["tank", "tank", "strf"], &["strf", "pbv", "rg32"], &["strf", "pbv", "rg32"], &["amv", "amv"]];
        Self { platoons: platoons.map(|platoon| platoon.iter().map(|&name| name.to_owned()).collect()).to_vec(), planes: 3, infantry: 3, drones: 2, ambulances: 1, helicopters: 1 }
    }
}

fn battle_minutes() -> f32 {
    20.0
}

fn front_minutes() -> f32 {
    40.0
}

/// How wide the circle of an airfield is that has to be held to take it, metres from its middle: its apron and the buildings behind it.
const AIRFIELD_RADIUS: f32 = 88.0;

/// The army written in `spec`.
fn army(spec: &ArmySpec) -> Result<Army> {
    let kind = |name: &String| KINDS.iter().find(|(known, _)| known == name).map(|&(_, kind)| kind).with_context(|| format!("no vehicle {name:?} for a platoon: {}", KINDS.map(|(known, _)| known).join(", ")));
    let platoons = spec.platoons.iter().map(|names| names.iter().map(kind).collect::<Result<Vec<u8>>>()).collect::<Result<Vec<_>>>()?;
    if platoons.len() > 8 || platoons.iter().any(|platoon| platoon.is_empty() || platoon.len() > 5) {
        bail!("an army has up to 8 platoons, of 1 to 5 vehicles");
    }
    // They stay far behind, where the others of a platoon would not go.
    if platoons.iter().any(|platoon| platoon.iter().any(|&kind| crate::mechanics::lobs(kind)) && !platoon.iter().all(|&kind| crate::mechanics::lobs(kind))) {
        bail!("mortar carriers go in a platoon of their own");
    }
    Ok(Army { platoons, planes: spec.planes, infantry: spec.infantry, drones: spec.drones, ambulances: spec.ambulances, helicopters: spec.helicopters })
}

/// What the sides are called, if they have names of their own.
fn named(battle: &mut Battle, sides: Option<&[String; 2]>) -> Result<()> {
    let Some(names) = sides else { return Ok(()) };
    if let Some(name) = names.iter().find(|name| name.trim().is_empty() || name.chars().count() > MAX_SIDE_NAME) {
        bail!("a side is called {name:?}, not 1 to {MAX_SIDE_NAME} characters");
    }
    battle.names = names.clone();
    Ok(())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EmergencySpec {
    /// How many police cars are out on patrol when nothing is going on, `fleet::CARS` at the most.
    patrols: usize,
    /// Whether the world has police, who come for a player who hurts people, and ambulances, which
    /// come for the casualties.
    police: bool,
    ambulance: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TrafficSpec {
    /// How many cars there are for each kilometre of lane that traffic drives.
    per_km: f32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DeliveriesSpec {
    /// Jobs on the board at once.
    #[serde(default = "delivery_jobs")]
    jobs: u32,
}

fn delivery_jobs() -> u32 {
    DELIVERY_JOBS
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ZombiesSpec {
    /// The areas they rise in, by name: each horde in one of them, picked at random.
    areas: Vec<String>,
    /// The most up at once.
    #[serde(default = "zombie_max")]
    max: u32,
    /// How many rise together.
    #[serde(default = "horde_size")]
    horde: u32,
    /// Seconds between hordes.
    #[serde(default = "horde_every")]
    every: f32,
    /// Whether they rise by day as well. Without it, those still up at dawn fall where they stand.
    #[serde(default)]
    day: bool,
}

fn zombie_max() -> u32 {
    30
}

fn horde_size() -> u32 {
    6
}

fn horde_every() -> f32 {
    45.0
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AreaSpec {
    lat: f64,
    lon: f64,
    radius: f32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SquadSpec {
    #[serde(default = "one")]
    team: u8,
    #[serde(default = "half")]
    skill: f32,
    /// Item names, one a slot; none is the standard loadout.
    #[serde(default)]
    loadout: Option<Vec<String>>,
    /// Whether its bots come back at home after dying, as placed bots do. Then it is never cleared
    /// unless they are all dead at once.
    #[serde(default)]
    respawn: bool,
    /// What kind of soldiers they are; none rolls a temper for each bot.
    #[serde(default)]
    temper: Option<TemperSpec>,
    #[serde(default)]
    bots: Vec<BotSpec>,
    /// Tanks, each with a crew of two of the squad's bots. A tank's route is driven, and with none
    /// it drives along the nearest road.
    #[serde(default)]
    tanks: Vec<BotSpec>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TemperSpec {
    #[serde(default = "half")]
    courage: f32,
    #[serde(default = "half")]
    aggression: f32,
    #[serde(default = "half")]
    patience: f32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BotSpec {
    lat: f64,
    lon: f64,
    #[serde(default)]
    route: Vec<SpotSpec>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SpotSpec {
    lat: f64,
    lon: f64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TriggerSpec {
    #[serde(default)]
    name: Option<String>,
    when: WhenSpec,
    /// Seconds between its conditions coming true and its actions.
    #[serde(default)]
    wait: f32,
    /// How many times it may fire; 0 is no limit.
    #[serde(default = "one_u32")]
    times: u32,
    #[serde(rename = "do")]
    actions: Vec<ActionSpec>,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct WhenSpec {
    #[serde(default)]
    start: bool,
    /// Seconds since the scenario started.
    #[serde(default)]
    after: Option<f32>,
    /// An area someone is in: a person, or with `by`, one of that squad.
    #[serde(default)]
    enter: Option<String>,
    #[serde(default)]
    by: Option<String>,
    /// A squad that has been spawned and has no one left standing.
    #[serde(default)]
    cleared: Option<String>,
    /// A trigger that has fired all its times (or, with no limit, at least once).
    #[serde(default)]
    done: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "lowercase")]
enum ActionSpec {
    Spawn(String),
    Remove(String),
    Say(String),
    Objective(String),
    Win(String),
    Lose(String),
}

fn one() -> u8 {
    1
}

fn one_u32() -> u32 {
    1
}

fn half() -> f32 {
    0.5
}

fn restart() -> f32 {
    20.0
}

// The scenario, checked.

/// A circle on the map, metres.
struct Area {
    at: [f32; 2],
    radius: f32,
}

struct Squad {
    name: String,
    team: u8,
    skill: f32,
    loadout: Option<[ItemSlot; HOTBAR_SLOTS]>,
    respawn: bool,
    temper: Option<Temper>,
    /// Each bot's home and route, `[x, z]` metres, and each tank's.
    bots: Vec<([f32; 2], Vec<[f32; 2]>)>,
    tanks: Vec<([f32; 2], Vec<[f32; 2]>)>,
}

#[derive(Debug, PartialEq)]
enum Condition {
    Start,
    After(u32),
    Enter { area: usize, by: Option<usize> },
    Cleared(usize),
    Done(usize),
}

#[derive(Debug, PartialEq)]
enum Action {
    Spawn(usize),
    Remove(usize),
    Say(String),
    Objective(String),
    Win(String),
    Lose(String),
}

struct Trigger {
    name: Option<String>,
    when: Vec<Condition>,
    wait: u32,
    times: u32,
    actions: Vec<Action>,
}

/// Where a run of the scenario has got to. A fresh one is the start.
#[derive(Default)]
struct Progress {
    /// Ticks since it started.
    ticks: u32,
    /// For each trigger: how often it has fired, whether its conditions held last tick, and the
    /// ticks left before its actions when it is waiting to fire.
    fired: Vec<u32>,
    held: Vec<bool>,
    waiting: Vec<Option<u32>>,
    /// For each squad: its bots, its tanks with the crew each came with, and whether it has ever
    /// been spawned.
    members: Vec<Vec<u32>>,
    tanks: Vec<Vec<(u32, [u32; 2])>>,
    spawned: Vec<bool>,
    objective: String,
    /// Ticks left until it starts again, once it has ended.
    ended: Option<u32>,
    /// The zombies up or lying dead, and ticks until the next horde rises.
    zombies: Vec<u32>,
    next_horde: u32,
    /// Where zombies of a horde are still to come up, `[x, z]` metres, and the tick each does.
    graves: Vec<([f32; 2], u32)>,
}

pub struct Scenario {
    areas: Vec<Area>,
    /// Zombies' hordes, if they rise in this world.
    zombies: Option<horde::Horde>,
    squads: Vec<Squad>,
    triggers: Vec<Trigger>,
    restart: u32,
    progress: Progress,
    /// Where the backpack starts, metres `[x, z]`, in a world with the backpack mode.
    backpack: Option<[f32; 2]>,
    /// Jobs on the delivery board at once, in a world with the delivery mode.
    deliveries: Option<u32>,
    /// How many cars of traffic there are for each kilometre of lane they drive; 0 for none.
    traffic: f32,
    /// The world's emergency services: its patrols, and whether it has police and ambulances.
    emergency: (usize, bool, bool),
    /// The battle fought in the world, until the game takes it.
    battle: Option<(Battle, Army)>,
    /// Its day, if that is another than the usual.
    day: Day,
}

fn ticks(seconds: f32) -> u32 {
    (seconds.max(0.0) * TICK_RATE as f32).round() as u32
}

/// The hotbar for `names`, a slot each, every gun loaded and every stack full.
fn loadout(names: &[String]) -> Result<[ItemSlot; HOTBAR_SLOTS]> {
    if names.len() > HOTBAR_SLOTS {
        bail!("a loadout has at most {HOTBAR_SLOTS} items, not {}", names.len());
    }
    let mut hotbar = [ItemSlot { item: ITEM_NONE, count: 0, ammo: 0 }; HOTBAR_SLOTS];
    for (slot, name) in hotbar.iter_mut().zip(names) {
        let Some((item, d)) = (ITEM_NONE + 1..ITEM_COUNT).filter_map(|item| def(item).map(|d| (item, d))).find(|(_, d)| d.name.eq_ignore_ascii_case(name)) else {
            let known: Vec<_> = (ITEM_NONE + 1..ITEM_COUNT).filter_map(|item| def(item).map(|d| d.name.to_lowercase())).collect();
            bail!("no item called {name:?}; there are {}", known.join(", "));
        };
        *slot = ItemSlot { item, count: d.stack.max(1), ammo: d.mag };
    }
    Ok(hotbar)
}

fn short(text: String) -> Result<String> {
    if text.chars().count() > MAX_TEXT {
        bail!("{text:?} is longer than {MAX_TEXT} characters");
    }
    Ok(text)
}

/// The scenario in the world's `scenario.json` at `path`, or `None` when there is none.
pub fn load(path: &Path, map: &WorldFile) -> Result<Option<Scenario>> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error).with_context(|| format!("reading {}", path.display())),
    };
    let scenario = read(&text, map).with_context(|| format!("in {}", path.display()))?;
    tracing::info!(path = %path.display(), areas = scenario.areas.len(), squads = scenario.squads.len(), triggers = scenario.triggers.len(), "scenario loaded");
    Ok(Some(scenario))
}

/// The scenario written in `text`, on `map`.
pub fn read(text: &str, map: &WorldFile) -> Result<Scenario> {
    Scenario::parse(text, &map.airfields, |lat, lon| {
        let [x, z] = map.frame.project(lat, lon);
        map.is_inside((x * 100.0).round() as i32, (z * 100.0).round() as i32).then_some([x as f32, z as f32])
    })
}

impl Scenario {
    /// The scenario written in `text`, placed on the map by `locate` (latitude, longitude to `[x, z]`
    /// metres, `None` outside the world) and between its `airfields`.
    pub fn parse(text: &str, airfields: &[Airfield], locate: impl Fn(f64, f64) -> Option<[f32; 2]>) -> Result<Self> {
        let file: FileSpec = serde_json::from_str(text)?;
        let place = |what: &str, lat: f64, lon: f64| locate(lat, lon).with_context(|| format!("{what} at {lat}, {lon} is outside the world"));
        let area_names: Vec<String> = file.areas.keys().cloned().collect();
        let squad_names: Vec<String> = file.squads.keys().cloned().collect();
        let trigger_names: Vec<String> = file.triggers.iter().filter_map(|t| t.name.clone()).collect();
        let find = |kind: &str, names: &[String], name: &str| {
            names.iter().position(|n| n == name).with_context(|| format!("there is no {kind} called {name:?}"))
        };
        for (n, name) in trigger_names.iter().enumerate() {
            if trigger_names[..n].contains(name) {
                bail!("two triggers are called {name:?}");
            }
        }

        // A battle has the world to itself: its armies would fight whatever else is about.
        let alone = file.squads.is_empty() && file.triggers.is_empty() && file.zombies.is_none() && file.traffic.is_none() && file.emergency.is_none() && file.deliveries.is_none() && file.backpack.is_none();
        if (file.battle.is_some() || file.front.is_some()) && !alone || file.battle.is_some() && file.front.is_some() {
            bail!("a battle or a front goes with none of the other, squads, triggers, zombies, traffic, emergency, deliveries and backpack");
        }
        let spot = |p: &PlaceSpec| {
            if !(15.0..=200.0).contains(&p.radius) {
                bail!("{:?} has a radius of {} m, not 15 to 200", p.name, p.radius);
            }
            Ok(Place { name: short(p.name.clone())?, at: place(&format!("{:?}", p.name), p.lat, p.lon)?, radius: p.radius })
        };
        let lasts = |minutes: f32| if minutes > 0.0 && minutes <= 120.0 { Ok(minutes) } else { bail!("a battle lasts up to 120 minutes, not {minutes}") };
        let line = file.battle.as_ref().map(|b| {
            if b.points.is_empty() || b.points.len() > 9 {
                bail!("a battle has 1 to 9 points between its bases, not {}", b.points.len());
            }
            let army = army(&b.army)?;
            if army.soldiers() == 0 || 2 * army.soldiers() > crate::game::MAX_BOTS {
                bail!("an army of {} soldiers: there is room for 1 to {} a side", army.soldiers(), crate::game::MAX_BOTS / 2);
            }
            let mut battle = Battle::new([spot(&b.blue)?, spot(&b.red)?], b.points.iter().map(spot).collect::<Result<_>>()?, lasts(b.minutes)?);
            named(&mut battle, b.sides.as_ref())?;
            Ok((battle, army))
        }).transpose().context("battle")?;
        let front = file.front.as_ref().map(|f| {
            let halves = [&f.blue, &f.red];
            let base = |half: &HalfSpec| {
                let field = airfields.get(half.airfield).map(Field::of).with_context(|| format!("{:?} is airfield {} of a world with {}", half.name, half.airfield, airfields.len()))?;
                Ok::<_, anyhow::Error>(Place { name: short(half.name.clone())?, at: field.world(HEART), radius: AIRFIELD_RADIUS })
            };
            if f.blue.airfield == f.red.airfield {
                bail!("each side needs an airfield of its own");
            }
            if let Some(half) = halves.iter().find(|half| !(OPENS_AT..=8).contains(&half.checkpoints.len())) {
                bail!("a side has {OPENS_AT} to 8 checkpoints at the start, not {}", half.checkpoints.len());
            }
            let army = army(&f.army)?;
            if army.planes > 0 {
                bail!("the aircraft of a front are those its airfields have stands for: \"planes\" is for a battle");
            }
            let soldiers = garrisoned(&army, f.blue.checkpoints.len().max(f.red.checkpoints.len()));
            if 2 * soldiers > crate::game::MAX_BOTS {
                bail!("{soldiers} soldiers a side with those who man the checkpoints: there is room for {}", crate::game::MAX_BOTS / 2);
            }
            let [starts, ends] = f.day;
            if !(0.0..1.0).contains(&starts) || !(starts..=1.0).contains(&ends) || ends == starts {
                bail!("a front lasts from one part of a day to a later one, not {starts} to {ends}");
            }
            let minutes = lasts(f.minutes)?;
            let checkpoints = |half: &HalfSpec| half.checkpoints.iter().map(spot).collect::<Result<Vec<Place>>>();
            let mut battle = Battle::front_between([base(&f.blue)?, base(&f.red)?], [checkpoints(&f.blue)?, checkpoints(&f.red)?], minutes);
            named(&mut battle, f.sides.as_ref())?;
            Ok((battle, army, Day::between(f.day, minutes * 60.0)))
        }).transpose().context("front")?;
        let day = front.as_ref().map_or(Day::USUAL, |&(.., day)| day);
        let battle = line.or(front.map(|(battle, army, _)| (battle, army)));
        let areas = file
            .areas
            .iter()
            .map(|(name, a)| Ok(Area { at: place(&format!("area {name:?}"), a.lat, a.lon)?, radius: a.radius }))
            .collect::<Result<_>>()?;
        let squads = file
            .squads
            .into_iter()
            .map(|(name, s)| {
                let spots = |what: String, specs: &[BotSpec]| {
                    specs
                        .iter()
                        .map(|b| Ok((place(&what, b.lat, b.lon)?, b.route.iter().map(|p| place(&format!("a waypoint of {what}"), p.lat, p.lon)).collect::<Result<_>>()?)))
                        .collect::<Result<Vec<_>>>()
                };
                let bots = spots(format!("a bot of squad {name:?}"), &s.bots)?;
                let tanks = spots(format!("a tank of squad {name:?}"), &s.tanks)?;
                if bots.is_empty() && tanks.is_empty() {
                    bail!("squad {name:?} has no bots and no tanks");
                }
                let loadout = s.loadout.as_deref().map(loadout).transpose().with_context(|| format!("squad {name:?}"))?;
                let temper = s.temper.map(|t| Temper { courage: t.courage.clamp(0.0, 1.0), aggression: t.aggression.clamp(0.0, 1.0), patience: t.patience.clamp(0.0, 1.0) });
                if s.team == crate::mechanics::TEAM_SERVICES {
                    bail!("squad {name}: team {} is the emergency services'", s.team);
                }
                Ok(Squad { name, team: s.team, skill: s.skill.clamp(0.0, 1.0), loadout, respawn: s.respawn, temper, bots, tanks })
            })
            .collect::<Result<_>>()?;

        // Indices into the triggers that have a name.
        let named: Vec<usize> = file.triggers.iter().enumerate().filter(|(_, t)| t.name.is_some()).map(|(i, _)| i).collect();
        let mut triggers = Vec::new();
        for (n, t) in file.triggers.into_iter().enumerate() {
            let what = t.name.clone().map_or_else(|| format!("trigger {}", n + 1), |name| format!("trigger {name:?}"));
            let w = t.when;
            let mut when = Vec::new();
            if w.start {
                when.push(Condition::Start);
            }
            if let Some(seconds) = w.after {
                when.push(Condition::After(ticks(seconds)));
            }
            let by = w.by.as_deref().map(|name| find("squad", &squad_names, name)).transpose().with_context(|| what.clone())?;
            match &w.enter {
                Some(area) => when.push(Condition::Enter { area: find("area", &area_names, area).with_context(|| what.clone())?, by }),
                None if by.is_some() => bail!("{what}: \"by\" goes with \"enter\""),
                None => {}
            }
            if let Some(squad) = &w.cleared {
                when.push(Condition::Cleared(find("squad", &squad_names, squad).with_context(|| what.clone())?));
            }
            if let Some(trigger) = &w.done {
                when.push(Condition::Done(named[find("trigger", &trigger_names, trigger).with_context(|| what.clone())?]));
            }
            if when.is_empty() {
                bail!("{what}: \"when\" needs at least one of start, after, enter, cleared and done");
            }
            let actions = t
                .actions
                .into_iter()
                .map(|a| {
                    Ok(match a {
                        ActionSpec::Spawn(squad) => Action::Spawn(find("squad", &squad_names, &squad)?),
                        ActionSpec::Remove(squad) => Action::Remove(find("squad", &squad_names, &squad)?),
                        ActionSpec::Say(s) => Action::Say(short(s)?),
                        ActionSpec::Objective(s) => Action::Objective(short(s)?),
                        ActionSpec::Win(s) => Action::Win(short(s)?),
                        ActionSpec::Lose(s) => Action::Lose(short(s)?),
                    })
                })
                .collect::<Result<_>>()
                .with_context(|| what.clone())?;
            triggers.push(Trigger { name: t.name, when, wait: ticks(t.wait), times: t.times, actions });
        }
        let backpack = file.backpack.as_ref().map(|spot| place("the backpack", spot.lat, spot.lon)).transpose()?;
        let zombies = file
            .zombies
            .map(|z| {
                let areas = z.areas.iter().map(|name| find("area", &area_names, name)).collect::<Result<Vec<_>>>().context("zombies")?;
                if areas.is_empty() {
                    bail!("zombies: name at least one area for them to rise in");
                }
                Ok(horde::Horde { areas, max: z.max, size: z.horde.max(1), every: ticks(z.every).max(1), day: z.day })
            })
            .transpose()?;
        let mut scenario = Self { areas, zombies, squads, triggers, restart: ticks(file.restart), progress: Progress::default(), backpack, deliveries: file.deliveries.map(|d| d.jobs.max(1)), traffic: file.traffic.map_or(0.0, |t| t.per_km.max(0.0)), emergency: file.emergency.map_or((0, false, false), |e| (e.patrols, e.police, e.ambulance)), battle, day };
        scenario.progress = scenario.fresh();
        Ok(scenario)
    }

    fn fresh(&self) -> Progress {
        let (t, s) = (self.triggers.len(), self.squads.len());
        Progress { fired: vec![0; t], held: vec![false; t], waiting: vec![None; t], members: vec![Vec::new(); s], tanks: vec![Vec::new(); s], spawned: vec![false; s], ..Default::default() }
    }

    /// Where the backpack starts, metres `[x, z]`, if the world has one (GAME-MODES.md#the-backpack).
    pub fn backpack(&self) -> Option<[f32; 2]> {
        self.backpack
    }

    /// How many jobs the delivery board holds, if the world has the delivery mode (GAME-MODES.md#deliveries).
    pub fn deliveries(&self) -> Option<u32> {
        self.deliveries
    }

    /// How many cars of traffic the world has for each kilometre of lane they drive (TRAFFIC.md);
    /// 0 for none.
    pub fn traffic(&self) -> f32 {
        self.traffic
    }

    /// The world's emergency services (TRAFFIC.md#emergency-services): how many police cars patrol, and whether it
    /// has police and ambulances.
    pub fn emergency(&self) -> (usize, bool, bool) {
        self.emergency
    }

    /// How time passes in the world.
    pub fn day(&self) -> Day {
        self.day
    }

    /// The battle and what each side has, if the world has one, for the game to start: it is given once.
    pub fn take_battle(&mut self) -> Option<(Battle, Army)> {
        self.battle.take()
    }

    /// What everyone is meant to be doing now; empty when nothing.
    pub fn objective(&self) -> &str {
        &self.progress.objective
    }

    /// Whether it has ended, won or lost, and is waiting to start again.
    pub fn ended(&self) -> bool {
        self.progress.ended.is_some()
    }

    /// One tick: the bots that fell for good leave, the triggers whose conditions just came true
    /// start waiting, and those done waiting fire. Once it has ended it waits `restart`, then clears
    /// its bots away and starts again.
    pub fn tick(&mut self, game: &mut Game) {
        // Even once it has ended: a squad that does not respawn must not come back while it waits.
        self.clear_fallen(game);
        self.clear_tanks(game);
        self.haunt(game);
        if let Some(left) = &mut self.progress.ended {
            *left = left.saturating_sub(1);
            if *left == 0 {
                tracing::info!("scenario starts again");
                for id in self.progress.members.iter().flatten() {
                    game.remove_bot(*id);
                }
                for &(vid, _) in self.progress.tanks.iter().flatten() {
                    remove_vehicle(&mut game.world, vid);
                }
                for &id in &self.progress.zombies {
                    game.remove_zombie(id);
                }
                self.progress = self.fresh();
                game.notice(NOTICE_OBJECTIVE, "");
            }
            return;
        }
        for i in 0..self.triggers.len() {
            let trigger = &self.triggers[i];
            let holds = trigger.when.iter().all(|condition| self.holds(&game.world, condition));
            let rose = holds && !self.progress.held[i];
            self.progress.held[i] = holds;
            let more = trigger.times == 0 || self.progress.fired[i] < trigger.times;
            if rose && more && self.progress.waiting[i].is_none() {
                self.progress.waiting[i] = Some(trigger.wait);
            }
        }
        for i in 0..self.triggers.len() {
            match self.progress.waiting[i] {
                Some(0) => {
                    self.progress.waiting[i] = None;
                    self.progress.fired[i] += 1;
                    tracing::info!(trigger = self.triggers[i].name.as_deref().unwrap_or(""), n = i + 1, "scenario trigger fired");
                    for a in 0..self.triggers[i].actions.len() {
                        self.act(game, i, a);
                        if self.ended() {
                            return;
                        }
                    }
                }
                Some(left) => self.progress.waiting[i] = Some(left - 1),
                None => {}
            }
        }
        self.progress.ticks += 1;
    }

    /// Bots of squads that do not respawn leave once they would have: their bodies lie for as long
    /// as anyone's.
    fn clear_fallen(&mut self, game: &mut Game) {
        for (squad, members) in self.squads.iter().zip(&mut self.progress.members) {
            if squad.respawn {
                continue;
            }
            members.retain(|&id| {
                let stays = game.world.entities.has::<Player>(id) && (game.world.entities.alive(id) || game.world.entities.get::<crate::entities::Respawn>(id).is_some_and(|respawn| respawn.left > 1));
                if !stays {
                    game.remove_bot(id);
                }
                stays
            });
        }
    }

    /// A squad's tank goes once its crew have: when no one is in it, and, if it is a wreck, once it
    /// has burnt for as long as any wreck does.
    fn clear_tanks(&mut self, game: &mut Game) {
        for tanks in &mut self.progress.tanks {
            tanks.retain(|&(vid, crew)| {
                let world = &game.world;
                if !world.entities.has::<Vehicle>(vid) {
                    return false;
                }
                let crew_gone = crew.iter().all(|id| !world.entities.has::<Player>(*id));
                let empty = world.entities.get::<Seats>(vid).is_none_or(Seats::vacant);
                let burnt = !world.entities.dead(vid) || world.entities.get::<Wreck>(vid).is_none_or(|wreck| wreck.left <= 1);
                let goes = crew_gone && empty && burnt;
                if goes {
                    remove_vehicle(&mut game.world, vid);
                }
                !goes
            });
        }
    }

    fn holds(&self, world: &World, condition: &Condition) -> bool {
        let progress = &self.progress;
        match *condition {
            Condition::Start => true,
            Condition::After(ticks) => progress.ticks >= ticks,
            Condition::Enter { area, by } => {
                let Area { at, radius } = self.areas[area];
                let inside = |id: &u32| {
                    world.entities.has::<Player>(*id) && world.entities.alive(*id) && position_of(world, *id).is_some_and(|p| (p[0] - at[0]).hypot(p[2] - at[1]) <= radius)
                };
                match by {
                    Some(squad) => progress.members[squad].iter().any(inside),
                    None => world.entities.ids::<With<Player>>().iter().filter(|id| !world.entities.has::<Bot>(**id)).any(inside),
                }
            }
            Condition::Cleared(squad) => progress.spawned[squad] && !progress.members[squad].iter().any(|id| world.entities.has::<Player>(*id) && world.entities.alive(*id)),
            Condition::Done(trigger) => {
                let (times, fired) = (self.triggers[trigger].times, progress.fired[trigger]);
                fired >= times.max(1)
            }
        }
    }

    /// Does action `a` of trigger `t`.
    fn act(&mut self, game: &mut Game, t: usize, a: usize) {
        match &self.triggers[t].actions[a] {
            &Action::Spawn(s) => {
                let squad = &self.squads[s];
                let mut name = squad.name.clone();
                if let Some(first) = name.get_mut(..1) {
                    first.make_ascii_uppercase();
                }
                for (n, (home, route)) in squad.bots.iter().enumerate() {
                    let Some(id) = game.add_bot_as(format!("{name} {}", n + 1), *home, squad.team, route.clone()) else {
                        tracing::warn!(squad = squad.name, "MAX_BOTS reached, squad not all spawned");
                        break;
                    };
                    if let Some(mut bot) = game.world.entities.get_mut::<Bot>(id) {
                        bot.aim.skill = squad.skill;
                        bot.temper = squad.temper.unwrap_or(bot.temper);
                    }
                    if let (Some(hotbar), Some(mut player)) = (squad.loadout, game.world.entities.get_mut::<Player>(id)) {
                        player.hands.hotbar = hotbar;
                        player.hands.loadout = hotbar;
                    }
                    self.progress.members[s].push(id);
                }
                let mut n = squad.bots.len();
                for (at, route) in &squad.tanks {
                    let names = [format!("{name} {}", n + 1), format!("{name} {}", n + 2)];
                    let Some((vid, crew)) = game.add_crew(names, *at, squad.team, route.clone()) else {
                        tracing::warn!(squad = squad.name, "no room for a tank or its crew; not spawned");
                        continue;
                    };
                    n += 2;
                    for id in crew {
                        if let Some(mut bot) = game.world.entities.get_mut::<Bot>(id) {
                            bot.aim.skill = squad.skill;
                            bot.temper = squad.temper.unwrap_or(bot.temper);
                        }
                        if let (Some(hotbar), Some(mut player)) = (squad.loadout, game.world.entities.get_mut::<Player>(id)) {
                            player.hands.hotbar = hotbar;
                            player.hands.loadout = hotbar;
                        }
                    }
                    self.progress.members[s].extend(crew);
                    self.progress.tanks[s].push((vid, crew));
                }
                self.progress.spawned[s] = true;
            }
            &Action::Remove(s) => {
                for id in std::mem::take(&mut self.progress.members[s]) {
                    game.remove_bot(id);
                }
                for (vid, _) in std::mem::take(&mut self.progress.tanks[s]) {
                    remove_vehicle(&mut game.world, vid);
                }
            }
            Action::Say(text) => game.notice(NOTICE_SAY, text),
            Action::Objective(text) => {
                self.progress.objective = text.clone();
                game.notice(NOTICE_OBJECTIVE, text);
            }
            Action::Win(text) | Action::Lose(text) => {
                let kind = if matches!(self.triggers[t].actions[a], Action::Win(_)) { NOTICE_WON } else { NOTICE_LOST };
                tracing::info!(won = kind == NOTICE_WON, text, "scenario ended");
                game.notice(kind, text);
                self.progress.objective.clear();
                self.progress.ended = Some(self.restart.max(1));
            }
        }
    }
}

#[cfg(test)]
mod tests;
