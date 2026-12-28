//! What the player reads of themselves, on the back of their left forearm (the browser's HUD,
//! `client/src/hud/`): a panel that shows when the wrist is turned to the eyes, as a watch is read,
//! and is gone when it is not. On it are the body and what is left of each part of it, the health,
//! what is in hand with its rounds or how many, the hotbar with the slot in hand framed, the kills
//! and deaths, and, dead, the count to rising and, a ghost, why it may not take shape. Over it stand
//! the last kills and news, and anything wrong with the link to the server; under it, in a battle, its
//! front and what it has cost each side. Beside it, towards the elbow, is
//! the map round the player (the browser's minimap), turned to the world as a map held to the
//! ground is, with the player's arrow, their allies, where others have just fired, the police
//! and ambulances about, and in a battle its places and what the player's side has going.
//!
//! It is all shapes, letters, icons and the map of `vkengine::hud`, laid out here afresh each frame.

use shared::consts::{BATTLE_DRAW, GHOST_BLOCK_ENEMY, GHOST_BLOCK_FRONT, GHOST_BLOCK_GROUND, GHOST_BLOCK_NONE, GHOST_BLOCK_SOON, HEAD_HP, KIND_AMBULANCE, KIND_APE, KIND_BV206, KIND_COMMANDER, KIND_POLICE_CAR, KIND_POLICE_VAN, KIND_SOLDIER, LIMB_HP, PLAYER_MAX_HP, TEAM_BLUE, TEAM_RED};
use shared::items::{self, ITEM_AK5, ITEM_AT_RIFLE, ITEM_BANDAGE, ITEM_BRICKS, ITEM_CARL_GUSTAF, ITEM_DISC_DRIVER, ITEM_DISC_PUTTER, ITEM_DRIVER, ITEM_DRONE, ITEM_FLARE, ITEM_GOLDEN_EGG, ITEM_GRENADE, ITEM_K98, ITEM_LOITER, ITEM_NONE, ITEM_PUTTER, ITEM_REVOLVER, ITEM_SHOTGUN, ITEM_SNIPER};
use client_core::messages::ServerMessage;
use shared::consts::TICK_DT;
use shared::vehicles::submarine::SUB_LAUNCH_DEPTH;
use shared::mounts::{Aim, Fire, Refill, Show};
use shared::protocol::{Front, FrontPlace, Toll, ItemSlot, ORDER_ATTACK, ORDER_COUNTER, ORDER_HELP, LIMB_ARM_L, LIMB_ARM_R, LIMB_BLEED_SHIFT, LIMB_LEG_L, LIMB_LEG_R, NOTICE_LOST, NOTICE_OBJECTIVE, NOTICE_WON, PINTLE_JAMMED, TURRET_ALT, TURRET_EMPTY, TURRET_JAMMED};
use shared::replicated::Replicated;
use shared::quant::from_cm;
use shared::quat::{rotate, times};
use shared::ranks::{RANKS, rank_of};
use shared::vehicles::vehicle_def;
use looks::ranks::{SLIDE_CORNER, SLIDE_WIDTH, insignia};
use std::collections::{HashMap, VecDeque};
use vkengine::hud::{Align, Line, Sheet, rgb};

/// The panel's width and height, metres.
pub const SIZE: [f32; 2] = [0.14, 0.09];
/// The map's width, metres, how far it stands from the panel, and how much of the world it shows
/// across, metres: no more than the map's tiles round the player reach (`vkengine::map`).
const MAP_WIDTH: f32 = 0.072;
const MAP_GAP: f32 = 0.006;
const MAP_METRES: f32 = 480.0;
/// How long a shot is marked on the map, seconds, how many are kept, and how near another shot by
/// the same shooter is to be the same mark, metres (`blips.ts`).
const SHOT_SECONDS: f64 = 4.0;
const MOST_SHOTS: usize = 24;
const SAME_MARK: f64 = 5.0;
/// Where the panel's middle is from the left controller's palm (OpenXR's grip pose), in the frame of
/// its aim pose (+x right, +y out of its top, -z where it points): out past the back of the hand and
/// back along the forearm, so that it and the map beside it lie over the forearm, metres.
const ON_ARM: [f32; 3] = [-0.05, 0.0, 0.06];
/// How the panel is turned in that frame: its right along the forearm towards the fingers (-z), its
/// up away from the thumb (-y) and its face out of the back of the hand (-x). A half turn about the
/// line between +x and -z.
const TURN: [f32; 4] = [std::f32::consts::FRAC_1_SQRT_2, 0.0, -std::f32::consts::FRAC_1_SQRT_2, 0.0];
/// How squarely the panel must face the eyes to begin to show, and to show whole: the cosines of the
/// angle between its face and the way to the eyes.
const FACING: [f32; 2] = [0.45, 0.75];
/// How long a kill is told over the panel, seconds (the last of it fading), and how many at once.
const FEED_SECONDS: f64 = 8.0;
const FEED_LINES: usize = 3;
/// The longest name told in the feed, characters.
const NAME_LONGEST: usize = 12;
/// The longest word on the link told over the panel, characters: as wide as the panel.
const LINK_LONGEST: usize = 44;
/// How long a beat of a bleeding stump's pulse is, seconds (`bodyMap` in the browser's `gauges.ts`).
const BLEED_PULSE: f64 = 0.9;
/// The shortest loading of a gun the wrist shows filling, seconds: a machine gun's turn between
/// rounds is over before it could be read.
const LOADING_SHOWN: f32 = 0.75;

/// The colours, as written (sRGB).
const PLATE: u32 = 0x0a0f16;
const TEXT: u32 = 0xe8f1f7;
const DIM: u32 = 0x8ea4b4;
const ACCENT: u32 = 0x5fd0ff;
const AMBER: u32 = 0xffb53a;
const RED: u32 = 0xff4a3d;
const GHOSTLY: u32 = 0xb8d8ff;
/// The map's marks (`blips.ts` and `hud/map.ts`): the player's arrow, an ally and a bot's shot where
/// there is no battle, whose marks wear their side's colour (`battle_colour`), a shot by nobody known, a
/// police car's and an ambulance's.
const ARROW: u32 = 0xff5a5f;
const ALLY: u32 = 0x2ec4b6;
const BOT: u32 = 0xe63946;
const UNKNOWN: u32 = 0xff9f1c;
const POLICE: u32 = 0x2456c8;
const AMBULANCE: u32 = 0xd62839;
/// A battle not heard of for this long is over, seconds: the server tells of one every second.
const FRONT_STALE: f64 = 5.0;
/// How far apart a battle's places stand under the panel, and its rows of them, metres.
const FRONT_STEP: f32 = 0.0095;
/// How long the ring round a place the enemy is on its way to takes to come and go, and how long of that it shows, seconds (`blinks`
/// in `front.ts`).
const BLINK: [f64; 2] = [0.9, 0.55];
/// The players' outfit colours, by the index a profile gives.
const OUTFITS: [u32; shared::consts::PLAYER_COLOR_COUNT as usize] = crate::menu::PLAYER_COLORS;

/// How the player is, as the wrist tells it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Life {
    Alive,
    /// Dead, and the whole seconds until they rise as a ghost, once known.
    Dead { rising: Option<u32> },
    /// A ghost: the whole seconds it has left as one, and why it may not take shape (`GHOST_BLOCK_*`).
    Ghost { left: u8, block: u8 },
}

/// What the wrist shows this frame, from the server's word on the player (`Vitals`, `Limbs`,
/// `Hotbar`) and the app's own.
#[derive(Clone, Copy, Debug)]
pub struct Seen<'a> {
    /// The torso's health, and the head's and each limb's in `LIMB_*` order (`Vitals::parts`).
    pub hp: u8,
    pub parts: [u8; 5],
    /// The limbs lost, and above `LIMB_BLEED_SHIFT` the stumps still bleeding (`Limbs::lost`).
    pub limbs: u8,
    /// How far a reload or a bandage has got, 0 to 1, or 0 when neither is going on.
    pub progress: f32,
    /// The hotbar, if it has been told, and the slot in hand.
    pub slots: Option<&'a [ItemSlot]>,
    pub selected: usize,
    pub life: Life,
    /// What is wrong with the link to the server, if anything.
    pub link: Option<&'a str>,
    /// The vehicle sat in: its name and what is left of its health, 0 to 1.
    pub vehicle: Option<(&'a str, f32)>,
    /// The gun the seat sat in works, if it works one.
    pub gun: Option<Gun>,
    /// The helicopter its pilot flies (the browser's COLLECTIVE and ROTOR).
    pub rotor: Option<Rotor>,
    /// How deep the submarine sat in is, metres of its middle under the water: whether its tubes
    /// fire from there (`SUB_LAUNCH_DEPTH`).
    pub depth: Option<f32>,
    /// What the map is drawn round, once the player is in the world.
    pub map: Option<Around<'a>>,
    /// The voice channel, if the player joined on one.
    pub voice: Option<Voice<'a>>,
}

/// How the voice chat stands (`crate::voice`), as the wrist tells of it over its panel.
#[derive(Clone, Copy, Debug)]
pub struct Voice<'a> {
    /// The channel's code.
    pub channel: &'a str,
    /// Connections up: the others who can be heard.
    pub heard: usize,
    /// The microphone is on.
    pub talking: bool,
    /// Whose voices are playing now.
    pub speaking: &'a [u32],
    /// Why nothing the player says can be sent, if nothing can: the microphone was refused.
    pub deaf: Option<&'a str>,
}

/// What the map is drawn round: where the player is in the world (x east, z south, metres), the way
/// they face there (a unit vector, x and z), where north lies on the panel (`north`), and everyone
/// and everything else the map might mark: each one's id, kind (`KIND_*`) and place, x and z.
#[derive(Clone, Copy, Debug)]
pub struct Around<'a> {
    pub at: [f64; 2],
    pub facing: [f32; 2],
    pub north: [f32; 2],
    pub others: &'a [(u32, u8, [f64; 2])],
}

/// A helicopter's lever and rotor, as its pilot's wrist tells of them.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rotor {
    /// Where the collective lever is, 0 (down) to 1 (full up).
    pub lever: f32,
    /// How fast the rotor turns, as a share of its governed speed.
    pub speed: f32,
    /// It turns too slowly to hold the helicopter up (`THRUST_LOW_ROTOR`).
    pub low: bool,
}

/// The gun of the seat the player sits in, as the wrist tells of it (the browser's seat gauges:
/// `ammo`, `range`, `heat` and the reload ring).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Gun {
    /// The round loaded, for a gun with two kinds: "AP" or "HE".
    pub round: Option<&'static str>,
    /// How far off what its sight is laid on is, or how far a mortar's dial sends its bombs, metres.
    pub range: Option<f32>,
    /// How hot its barrels are, 0 to 1, for one that heats, and whether they have jammed.
    pub heat: Option<f32>,
    pub jammed: bool,
    /// How far its loading has got since its last round, 0 to 1 (1 loaded), for one slow enough
    /// to show it.
    pub loaded: Option<f32>,
    /// How many rockets its launcher has left, for one flown from its tubes.
    pub rockets: Option<u8>,
}

/// The gun that seat `seat` of a `kind` works, as `entity` (the vehicle, in the newest snapshot)
/// shows it: `since` is how long ago it last fired, seconds, if it has since the player sat down,
/// and `sighted` how far off what its sight is laid on is, metres, if the player looks through
/// one. Nothing for a seat that works no turret or roof gun.
pub fn gun(kind: u8, seat: usize, entity: &Replicated, since: Option<f64>, sighted: Option<f32>) -> Option<Gun> {
    let mount = shared::vehicles::vehicle_def(kind).mounts.iter().find(|mount| mount.seat == seat && matches!(mount.show, Show::Turret | Show::Pintle))?;
    let byte = |value: u8| f32::from(value) / 255.0;
    let heat = |value: u8| (mount.heat > 0.0).then(|| byte(value));
    let mut gun = match mount.show {
        Show::Pintle => {
            let pintle = entity.pintle.as_ref()?;
            Gun { heat: heat(pintle.heat), jammed: pintle.flags & PINTLE_JAMMED != 0, ..Gun::default() }
        }
        _ => {
            let turret = entity.turret.as_ref()?;
            let round = match mount.fire {
                Fire::Shell { kind, alt, .. } if alt != kind => Some(if turret.flags & TURRET_ALT != 0 { "HE" } else { "AP" }),
                _ => None,
            };
            let range = match mount.aim {
                Aim::Lob { .. } => Some(f32::from(turret.range) / 10.0),
                _ => sighted.filter(|_| mount.sight),
            };
            // A gun loaded all at once that has fired its last round takes its whole reload.
            let ticks = match (turret.flags & TURRET_EMPTY != 0, mount.ammo.map(|ammo| ammo.refill)) {
                (true, Some(Refill::Reload(ticks))) => ticks,
                _ => mount.cooldown,
            };
            let seconds = ticks as f32 * TICK_DT;
            let loaded = (seconds >= LOADING_SHOWN).then(|| since.map_or(1.0, |since| (since as f32 / seconds).min(1.0)));
            let rockets = entity.arms.as_ref().filter(|_| matches!(mount.aim, Aim::Launcher { .. })).map(|arms| arms.bombs);
            Gun { round, range, heat: heat(turret.heat), jammed: turret.flags & TURRET_JAMMED != 0, loaded, rockets }
        }
    };
    gun.range = gun.range.filter(|range| *range > 0.0);
    Some(gun)
}

/// When the gun of the vehicle the player rides last fired, by its count of rounds.
#[derive(Default)]
pub struct Loads {
    /// The vehicle, its count as last seen and when it last changed, seconds (`None` before it has).
    last: Option<(u32, u8, Option<f64>)>,
}

impl Loads {
    /// How long ago the gun of `vehicle`, whose count is now `shots`, last fired, seconds; nothing
    /// if it has not since the player got in.
    pub fn since(&mut self, vehicle: u32, shots: u8, now: f64) -> Option<f64> {
        let at = match self.last {
            Some((was, count, at)) if was == vehicle => if count == shots { at } else { Some(now) },
            _ => None,
        };
        self.last = Some((vehicle, shots, at));
        at.map(|at| now - at)
    }
}

/// What a profile says of a player.
#[derive(Clone, Debug, Default)]
struct Profile {
    name: String,
    /// Their outfit's colour, an index into `OUTFITS`, their side (0 for none) and whether a bot.
    colour: u8,
    team: u8,
    bot: bool,
}

/// A shot marked on the map: who fired it, from where (x, z, metres) and when, seconds.
struct Shot {
    shooter: u32,
    at: [f64; 2],
    when: f64,
}

/// A kill told: who killed whom, whether the player was either, and when it was heard, seconds.
struct Told {
    line: String,
    mine: bool,
    at: f64,
}

/// The wrist: what it has heard of the game, and the panel it draws.
#[derive(Default)]
pub struct Wrist {
    /// Every player's profile, and their kills and deaths as the server last totalled them.
    profiles: HashMap<u32, Profile>,
    tallies: HashMap<u32, (u16, u16)>,
    feed: VecDeque<Told>,
    shots: VecDeque<Shot>,
    /// How the battle stands, and when the server last said.
    front: Option<(Front, f64)>,
    /// What it has cost each side, and the player's merit.
    toll: Option<Toll>,
    sheet: Sheet,
}

impl Wrist {
    /// The colour player `id` chose, sRGB, as the browser's `colorFor` has it: by their own id until
    /// the server has said.
    pub fn colour_of(&self, id: u32) -> u32 {
        let chosen = self.profiles.get(&id).map_or(id, |profile| u32::from(profile.colour));
        crate::menu::PLAYER_COLORS[chosen as usize % crate::menu::PLAYER_COLORS.len()]
    }

    /// Takes in what the server says of the players: their names, their tallies and their kills.
    /// `me` is the player's own id, once welcomed; `now` is in seconds.
    pub fn heard(&mut self, message: &ServerMessage, me: Option<u32>, now: f64) {
        match message {
            ServerMessage::Profiles(profiles) => {
                for player in &profiles.players {
                    self.profiles.insert(player.id, Profile { name: player.name.chars().take(NAME_LONGEST).collect(), colour: player.color, team: player.team, bot: player.bot });
                }
            }
            ServerMessage::Scores(scores) => {
                for score in &scores.scores {
                    self.tallies.insert(score.id, (score.kills, score.deaths));
                }
            }
            ServerMessage::Kill(kill) => {
                if kill.killer != 0 {
                    self.tallies.entry(kill.killer).or_default().0 = kill.killer_kills;
                }
                self.tallies.entry(kill.victim).or_default().1 = kill.victim_deaths;
                let name = |id: u32| self.profiles.get(&id).map_or_else(|| "?".into(), |profile| profile.name.clone());
                let line = if kill.killer == 0 || kill.killer == kill.victim { format!("{} died", name(kill.victim)) } else { format!("{} > {}", name(kill.killer), name(kill.victim)) };
                let mine = me.is_some_and(|me| me == kill.killer || me == kill.victim);
                self.tell(line, mine, now);
            }
            ServerMessage::Front(front) => self.front = Some((front.clone(), now)),
            ServerMessage::Toll(toll) => self.toll = Some(toll.clone()),
            // What the server says to everyone, or to the player alone, stands among the kills.
            ServerMessage::Notice(notice) if notice.kind != NOTICE_OBJECTIVE && !notice.text.is_empty() => {
                let text = match notice.kind {
                    NOTICE_WON => format!("VICTORY: {}", notice.text),
                    NOTICE_LOST => format!("DEFEAT: {}", notice.text),
                    _ => notice.text.clone(),
                };
                self.tell(text, true, now);
            }
            ServerMessage::Leave(leave) => {
                self.profiles.remove(&leave.id);
                self.tallies.remove(&leave.id);
            }
            _ => {}
        }
    }

    /// Adds `line` to the feed, in the colour of the player's own news if `mine`.
    fn tell(&mut self, line: String, mine: bool, now: f64) {
        if self.feed.len() == FEED_LINES {
            self.feed.pop_front();
        }
        self.feed.push_back(Told { line, mine, at: now });
    }

    /// The side the server put player `me` on, as their profile says.
    pub fn side_of(&self, me: u32) -> crate::menu::Side {
        self.profiles.get(&me).map_or(crate::menu::Side::Either, |profile| crate::menu::Side::of(profile.team))
    }

    /// A round or a shell that `shooter` (0 for nobody known) fired from `at` (x, z, metres) at
    /// `now`, seconds: marked on the map for a while, but for the player's own and their allies'.
    pub fn fired(&mut self, shooter: u32, at: [f64; 2], me: Option<u32>, now: f64) {
        if me.is_some_and(|me| me == shooter || allies(&self.profiles, me, shooter)) {
            return;
        }
        if let Some(shot) = self.shots.iter_mut().find(|shot| shot.shooter == shooter && (shot.at[0] - at[0]).hypot(shot.at[1] - at[1]) < SAME_MARK) {
            (shot.at, shot.when) = (at, now);
            return;
        }
        if self.shots.len() == MOST_SHOTS {
            self.shots.pop_front();
        }
        self.shots.push_back(Shot { shooter, at, when: now });
    }

    /// The panel's lines for what is `seen` at `now`, seconds, by the player `me`.
    pub fn sheet(&mut self, seen: &Seen, me: Option<u32>, now: f64) -> &[Line] {
        self.feed.retain(|told| now - told.at < FEED_SECONDS);
        let sheet = &mut self.sheet;
        sheet.clear();
        let [w, h] = SIZE;
        // The dead and ghosts have no hotbar: their panel is its top half.
        let alive = seen.life == Life::Alive;
        let (middle, size) = if alive { ([0.0, 0.0], SIZE) } else { ([0.0, h * 0.25], [w, h * 0.5]) };
        sheet.plate(middle, size, 0.008, 0.0, rgb(PLATE, 0.78));
        sheet.plate(middle, size, 0.008, 0.0007, rgb(ACCENT, 0.35));

        // Over the panel: anything wrong with the link, then the kills, the newest nearest.
        let mut over = 0;
        let mut told = |sheet: &mut Sheet, text: &str, colour: u32, alpha: f32| {
            let foot = h * 0.5 + 0.005 + over as f32 * 0.0068;
            let width = vkengine::hud::width_of(text, 0.0042);
            sheet.plate([0.0, foot + 0.0021], [width + 0.006, 0.0064], 0.0032, 0.0, rgb(PLATE, 0.6 * alpha));
            sheet.text([0.0, foot], 0.0042, rgb(colour, alpha), text, Align::Centre);
            over += 1;
        };
        if let Some(link) = seen.link {
            let shown: String = link.chars().take(LINK_LONGEST).collect();
            told(sheet, &shown, RED, 1.0);
        }
        if let Some(voice) = seen.voice {
            let names: Vec<&str> = voice.speaking.iter().filter_map(|id| self.profiles.get(id)).map(|profile| profile.name.as_str()).collect();
            let (line, colour) = if let Some(why) = voice.deaf {
                (format!("Voice {}: {why}", voice.channel), AMBER)
            } else if voice.talking {
                (format!("Talking on {}", voice.channel), ACCENT)
            } else if !names.is_empty() {
                (format!("{} on {}", names.join(", "), voice.channel), TEXT)
            } else {
                (format!("Voice {}: {} heard", voice.channel, voice.heard), DIM)
            };
            let shown: String = line.chars().take(LINK_LONGEST).collect();
            told(sheet, &shown, colour, 1.0);
        }
        for kill in self.feed.iter().rev() {
            told(sheet, &kill.line, if kill.mine { AMBER } else { TEXT }, ((FEED_SECONDS - (now - kill.at)) as f32).min(1.0));
        }

        self.front = self.front.take().filter(|(_, heard)| now - heard < FRONT_STALE);
        if self.front.is_none() {
            self.toll = None;
        }
        let foot = self.draw_front(now);
        self.draw_toll(foot);
        if let Some(around) = &seen.map {
            self.draw_map(around, me, now);
        }
        let sheet = &mut self.sheet;

        // The body, each part in the colour of what is left of it.
        let faded = if alive { 1.0 } else { 0.3 };
        let pulse = (0.5 - 0.5 * (now / BLEED_PULSE * std::f64::consts::TAU).cos()) as f32;
        let part = |share: f32| if alive { part_colour(share) } else { rgb(DIM, faded) };
        let x = -0.057;
        sheet.ring([x, 0.033], 0.0075, 0.0016, part(f32::from(seen.parts[0]) / f32::from(HEAD_HP)));
        sheet.line([x, 0.0275], [x, 0.0155], 0.003, part(f32::from(seen.hp) / f32::from(PLAYER_MAX_HP)));
        let limbs = [(LIMB_ARM_L, [x, 0.026], [x - 0.0075, 0.016]), (LIMB_ARM_R, [x, 0.026], [x + 0.0075, 0.016]), (LIMB_LEG_L, [x, 0.0155], [x - 0.005, 0.003]), (LIMB_LEG_R, [x, 0.0155], [x + 0.005, 0.003])];
        for (k, (bit, from, to)) in limbs.into_iter().enumerate() {
            let colour = if seen.limbs & bit == 0 {
                part(f32::from(seen.parts[k + 1]) / f32::from(LIMB_HP))
            } else if seen.limbs & (bit << LIMB_BLEED_SHIFT) != 0 {
                rgb(RED, 0.45 + 0.55 * pulse)
            } else {
                rgb(TEXT, 0.15)
            };
            sheet.line(from, to, 0.0026, colour);
        }

        let left = -0.045;
        let right = w * 0.5 - 0.006;
        match seen.life {
            Life::Alive => {}
            Life::Dead { rising } => {
                sheet.text([left, 0.018], 0.012, rgb(RED, 1.0), "Dead", Align::Left);
                if let Some(rising) = rising {
                    sheet.text([left, 0.005], 0.0045, rgb(DIM, 1.0), &format!("A ghost in {rising}"), Align::Left);
                }
                return &self.sheet.lines;
            }
            Life::Ghost { left: seconds, block } => {
                sheet.text([left, 0.018], 0.012, rgb(GHOSTLY, 1.0), "Ghost", Align::Left);
                sheet.text([right, 0.020], 0.0045, rgb(DIM, 1.0), &format!("{seconds} s"), Align::Right);
                let (why, colour) = match block {
                    GHOST_BLOCK_NONE => ("Y takes shape", ACCENT),
                    GHOST_BLOCK_SOON => ("Not yet", AMBER),
                    GHOST_BLOCK_ENEMY => ("An enemy is near", RED),
                    GHOST_BLOCK_GROUND => ("No ground to stand on", RED),
                    GHOST_BLOCK_FRONT => ("Not your side's ground", RED),
                    _ => ("", DIM),
                };
                sheet.text([left, 0.005], 0.0045, rgb(colour, 1.0), why, Align::Left);
                return &self.sheet.lines;
            }
        }

        // The health, and the tally under it.
        let share = f32::from(seen.hp) / f32::from(PLAYER_MAX_HP);
        let number = sheet.text([left, 0.019], 0.012, part_colour(share), &seen.hp.to_string(), Align::Left);
        sheet.text([left + number + 0.002, 0.019], 0.0045, rgb(DIM, 1.0), "HP", Align::Left);
        sheet.bar([left, 0.0125], 0.042, 0.0032, share, part_colour(share), rgb(TEXT, 0.12));
        let (kills, deaths) = me.and_then(|me| self.tallies.get(&me)).copied().unwrap_or_default();
        // In a battle the rank stands there, and the tally over it beside the health.
        if let Some(toll) = &self.toll {
            let rank = rank_of(toll.merit);
            let wide = draw_insignia(sheet, rank, [left, 0.0035], 0.0125);
            sheet.text([left + wide + 0.0015, 0.0045], 0.0032, rgb(TEXT, 1.0), RANKS[rank].name, Align::Left);
            sheet.text([left + wide + 0.0015, -0.001], 0.0032, rgb(DIM, 1.0), &format!("K {kills}  D {deaths}"), Align::Left);
        } else {
            sheet.text([left, 0.002], 0.0042, rgb(DIM, 1.0), &format!("K {kills}  D {deaths}"), Align::Left);
        }

        // What is in hand, or the vehicle sat in.
        let in_hand = seen.slots.and_then(|slots| slots.get(seen.selected)).copied().filter(|slot| slot.item != ITEM_NONE);
        if let Some((name, health)) = seen.vehicle {
            let name: String = name.chars().take(14).collect();
            sheet.text([right, 0.026], 0.0048, rgb(TEXT, 1.0), &name, Align::Right);
            sheet.bar([right - 0.05, 0.019], 0.05, 0.0032, health, part_colour(health), rgb(TEXT, 0.12));
            // A helicopter's lever, and its rotor's speed under it.
            if let Some(rotor) = seen.rotor {
                sheet.bar([right - 0.05, 0.0105], 0.05, 0.0024, rotor.lever, rgb(ACCENT, 1.0), rgb(TEXT, 0.12));
                sheet.text([right - 0.052, 0.009], 0.0038, rgb(DIM, 1.0), "Lever", Align::Right);
                let (colour, label) = if rotor.low { (RED, "Low rotor") } else { (TEXT, "Rotor") };
                sheet.bar([right - 0.05, 0.004], 0.05, 0.0024, rotor.speed.min(1.0), rgb(colour, 1.0), rgb(TEXT, 0.12));
                sheet.text([right - 0.052, 0.0025], 0.0038, rgb(if rotor.low { RED } else { DIM }, 1.0), label, Align::Right);
            }
            // A submarine's depth, and whether a missile can go from there.
            if let Some(depth) = seen.depth {
                sheet.text([right, 0.0095], 0.0048, rgb(TEXT, 1.0), &format!("{:.0} m deep", depth.max(0.0)), Align::Right);
                let (colour, words) = if depth <= SUB_LAUNCH_DEPTH { (ACCENT, "Launch depth") } else { (DIM, "Too deep to launch") };
                sheet.text([right, 0.0015], 0.0045, rgb(colour, 1.0), words, Align::Right);
            }
            // Its gun: the round loaded and the range, then a bar of its loading, or of its heat.
            if let Some(gun) = seen.gun.filter(|_| seen.rotor.is_none() && seen.depth.is_none()) {
                let words: Vec<String> = gun.round.map(str::to_owned).into_iter().chain(gun.range.map(|range| format!("{range:.0} m"))).chain(gun.rockets.map(|left| format!("{left} rocket{}", if left == 1 { "" } else { "s" }))).collect();
                if !words.is_empty() {
                    sheet.text([right, 0.0095], 0.0048, rgb(TEXT, 1.0), &words.join("  "), Align::Right);
                }
                if gun.jammed {
                    sheet.text([right, 0.0015], 0.0045, rgb(RED, 1.0), "Jammed", Align::Right);
                } else if let Some(loaded) = gun.loaded.filter(|loaded| *loaded < 1.0) {
                    sheet.bar([right - 0.05, 0.004], 0.05, 0.0024, loaded, rgb(ACCENT, 1.0), rgb(TEXT, 0.12));
                    sheet.text([right - 0.052, 0.0025], 0.0038, rgb(ACCENT, 1.0), "Loading", Align::Right);
                } else if let Some(heat) = gun.heat {
                    sheet.bar([right - 0.05, 0.004], 0.05, 0.0024, heat, part_colour(1.0 - heat), rgb(TEXT, 0.12));
                    sheet.text([right - 0.052, 0.0025], 0.0038, rgb(DIM, 1.0), "Heat", Align::Right);
                }
            }
        } else if let Some(slot) = in_hand {
            let def = items::def(slot.item);
            let mag = def.map_or(0, |def| def.mag);
            if mag > 0 {
                let colour = if slot.ammo == 0 {
                    RED
                } else if u32::from(slot.ammo) * 4 <= u32::from(mag) {
                    AMBER
                } else {
                    TEXT
                };
                let whole = sheet.text([right, 0.017], 0.005, rgb(DIM, 1.0), &format!("/{mag}"), Align::Right);
                sheet.text([right - whole - 0.0008, 0.017], 0.013, rgb(colour, 1.0), &slot.ammo.to_string(), Align::Right);
            } else if slot.count > 1 {
                sheet.text([right, 0.017], 0.013, rgb(TEXT, 1.0), &format!("×{}", slot.count), Align::Right);
            }
            let doing = match (seen.progress > 0.0, slot.item) {
                (true, ITEM_BANDAGE) => Some("Bandaging"),
                (true, _) if mag > 0 => Some("Reloading"),
                _ => None,
            };
            let name = doing.or(def.map(|def| def.name)).unwrap_or("");
            sheet.text([right, 0.0065], 0.0045, rgb(if doing.is_some() { ACCENT } else { DIM }, 1.0), name, Align::Right);
            if seen.progress > 0.0 {
                sheet.bar([right - 0.045, 0.0015], 0.045, 0.0022, seen.progress, rgb(ACCENT, 1.0), rgb(TEXT, 0.12));
            }
        }

        // The hotbar, under a hairline.
        sheet.line([-w * 0.5 + 0.006, -0.006], [w * 0.5 - 0.006, -0.006], 0.0004, rgb(TEXT, 0.1));
        let Some(slots) = seen.slots else { return &self.sheet.lines };
        let across = (w - 0.014) / slots.len().max(1) as f32;
        for (k, slot) in slots.iter().enumerate() {
            let x = -w * 0.5 + 0.007 + across * (k as f32 + 0.5);
            let held = k == seen.selected;
            if held {
                sheet.plate([x, -0.025], [across - 0.002, 0.03], 0.003, 0.0, rgb(ACCENT, 0.16));
                sheet.plate([x, -0.025], [across - 0.002, 0.03], 0.003, 0.0008, rgb(ACCENT, 0.9));
            } else {
                sheet.plate([x, -0.025], [across - 0.002, 0.03], 0.003, 0.0, rgb(TEXT, 0.05));
            }
            if slot.item == ITEM_NONE {
                sheet.line([x - 0.002, -0.025], [x + 0.002, -0.025], 0.0006, rgb(TEXT, 0.2));
                continue;
            }
            // A battle's next drone, on its way back.
            let awaited = slot.count == 0 && matches!(items::def(slot.item).map(|def| def.kind), Some(items::ItemKind::Drone(_)));
            // Its icon in its own colours, dimmed out of hand; its short name where it has none.
            if !sheet.icon(slot.item, [x, -0.0205], 0.0165, if awaited { [0.5, 0.5, 0.5, 0.6] } else if held { [1.0; 4] } else { [0.8, 0.8, 0.8, 0.9] }) {
                sheet.text([x, -0.022], 0.0036, rgb(if held { TEXT } else { DIM }, 1.0), short(slot.item), Align::Centre);
            }
            let mag = items::def(slot.item).map_or(0, |def| def.mag);
            let (count, colour) = if mag > 0 {
                (format!("{}/{mag}", slot.ammo), if slot.ammo == 0 { RED } else { TEXT })
            } else if awaited {
                (format!("{}s", slot.ammo), DIM)
            } else if slot.count > 1 {
                (format!("×{}", slot.count), TEXT)
            } else {
                (String::new(), TEXT)
            };
            sheet.text([x, -0.0365], 0.0034, rgb(colour, if held { 1.0 } else { 0.7 }), &count, Align::Centre);
        }
        &self.sheet.lines
    }
}

impl Wrist {
    /// The map beside the panel, towards the elbow, round `around`, with what it marks, for the
    /// player `me` at `now`, seconds.
    fn draw_map(&mut self, around: &Around, me: Option<u32>, now: f64) {
        self.shots.retain(|shot| now - shot.when < SHOT_SECONDS);
        let [w, _] = SIZE;
        let radius = MAP_WIDTH * 0.5;
        let centre = [-w * 0.5 - MAP_GAP - radius, 0.0];
        let n = around.north;
        let profiles = &self.profiles;
        let ally = |id: u32| me.is_some_and(|me| allies(profiles, me, id));
        let team = |id: u32| profiles.get(&id).map_or(0, |profile| profile.team);
        let mine = me.map_or(0, team);
        let sheet = &mut self.sheet;
        sheet.dot(centre, MAP_WIDTH + 0.003, rgb(PLATE, 0.78));
        sheet.map(centre, MAP_WIDTH, MAP_METRES, [around.at[0] as f32, around.at[1] as f32], n, [0.8, 0.8, 0.8, 1.0]);
        sheet.ring(centre, MAP_WIDTH + 0.0014, 0.0007, rgb(ACCENT, 0.35));
        // Where a way in the world (x, z) lies on the panel: east is north turned a quarter
        // clockwise, and the world's z runs south.
        let scale = MAP_WIDTH / MAP_METRES;
        let on_map = |dx: f64, dz: f64| -> [f32; 2] {
            let (dx, dz) = (dx as f32 * scale, dz as f32 * scale);
            [centre[0] + dx * n[1] - dz * n[0], centre[1] - dx * n[0] - dz * n[1]]
        };
        let inside = |p: [f32; 2], margin: f32| (p[0] - centre[0]).hypot(p[1] - centre[1]) < radius - margin;

        // The battle's places, each a ring as wide as it is in the colour of who holds it, or is taking
        // it, and one round it now and then while the enemy is on its way there, which off the map is a dot on its edge; what the
        // side has going, an arrow each; the side's own vehicles, and the enemy's that it has in sight, each in its own side's colour.
        if let Some((front, _)) = &self.front {
            let placed = |x: i32, z: i32| on_map(f64::from(from_cm(x)) - around.at[0], f64::from(from_cm(z)) - around.at[1]);
            let wide = |place: &FrontPlace| (2.0 * f32::from(place.radius) / 100.0 * scale).max(0.004);
            for place in &front.places {
                let p = placed(place.x, place.z);
                let across = wide(place);
                let alarm = place.alarm != 0 && blinks(now);
                if inside(p, across * 0.5) {
                    let of = if place.taker == 0 { place.owner } else { place.taker };
                    sheet.ring(p, across, 0.0009, rgb(side_colour(of), 1.0));
                    if alarm {
                        sheet.ring(p, across + 0.0036, 0.0011, rgb(AMBER, 1.0));
                    }
                } else if alarm {
                    let away = (p[0] - centre[0]).hypot(p[1] - centre[1]).max(1e-6);
                    sheet.dot([0, 1].map(|k| centre[k] + (p[k] - centre[k]) * (radius - 0.0025) / away), 0.004, rgb(AMBER, 1.0));
                }
            }
            for order in &front.orders {
                let Some(place) = front.places.get(usize::from(order.place)) else { continue };
                let (from, to) = (placed(order.x, order.z), placed(place.x, place.z));
                let far = (to[0] - from[0]).hypot(to[1] - from[1]);
                let edge = wide(place) * 0.5;
                if far <= edge {
                    continue;
                }
                let along = [0, 1].map(|k| (to[k] - from[k]) / far);
                let Some([start, end]) = across_disc(from, [0, 1].map(|k| to[k] - along[k] * edge), centre, radius - 0.0015) else { continue };
                // What goes there on the ground has a heavy arrow, fainter until it sets out, and what is flown or fired there a thin one.
                let on_ground = matches!(order.kind, ORDER_ATTACK | ORDER_COUNTER | ORDER_HELP);
                let (breadth, head) = if on_ground { (0.0011, 0.003) } else { (0.0006, 0.0022) };
                let colour = rgb(side_colour(mine), if order.left > 0 { 0.55 } else { 1.0 });
                sheet.line(start, end, breadth, colour);
                for turn in [0.6f32, -0.6] {
                    sheet.line(end, [end[0] - head * (along[0] * turn.cos() - along[1] * turn.sin()), end[1] - head * (along[0] * turn.sin() + along[1] * turn.cos())], breadth, colour);
                }
            }
            for (vehicles, side) in [(&front.vehicles, mine), (&front.seen, enemy_of(mine))] {
                for vehicle in vehicles {
                    let p = on_map(f64::from(from_cm(vehicle.x)) - around.at[0], f64::from(from_cm(vehicle.z)) - around.at[1]);
                    if !inside(p, 0.002) {
                        continue;
                    }
                    if vehicle.kind == KIND_BV206 {
                        // An ambulance: a red cross on white, edged in its side's colour.
                        for (size, colour) in [([0.0052, 0.0052], side_colour(side)), ([0.0036, 0.0036], 0xffffff), ([0.0028, 0.001], AMBULANCE), ([0.001, 0.0028], AMBULANCE)] {
                            sheet.plate(p, size, 0.0004, 0.0, rgb(colour, 1.0));
                        }
                    } else {
                        sheet.plate(p, [0.0036, 0.0028], 0.0006, 0.0, rgb(side_colour(side), 1.0));
                    }
                }
            }
        }

        // The police and ambulances about, allies, and where others have just fired.
        for &(id, kind, at) in around.others {
            let p = on_map(at[0] - around.at[0], at[1] - around.at[1]);
            if !inside(p, 0.002) {
                continue;
            }
            match kind {
                KIND_POLICE_CAR | KIND_POLICE_VAN | KIND_AMBULANCE => {
                    let colour = if kind == KIND_AMBULANCE { AMBULANCE } else { POLICE };
                    sheet.plate(p, [0.0036, 0.0036], 0.0006, 0.0, rgb(0xffffff, 1.0));
                    sheet.plate(p, [0.0026, 0.0026], 0.0004, 0.0, rgb(colour, 1.0));
                }
                KIND_SOLDIER | KIND_COMMANDER | KIND_APE if ally(id) => {
                    sheet.dot(p, 0.0034, rgb(0xffffff, 1.0));
                    sheet.dot(p, 0.0024, rgb(battle_colour(team(id)).unwrap_or(ALLY), 1.0));
                }
                _ => {}
            }
        }
        for shot in &self.shots {
            let p = on_map(shot.at[0] - around.at[0], shot.at[1] - around.at[1]);
            if !inside(p, 0.002) {
                continue;
            }
            let colour = match profiles.get(&shot.shooter) {
                _ if shot.shooter == 0 => UNKNOWN,
                Some(profile) => battle_colour(profile.team).unwrap_or(if profile.bot { BOT } else { OUTFITS[usize::from(profile.colour) % OUTFITS.len()] }),
                None => OUTFITS[shot.shooter as usize % OUTFITS.len()],
            };
            let strength = (1.0 - (now - shot.when) / SHOT_SECONDS) as f32;
            sheet.ring(p, 0.0034, 0.0008, rgb(colour, 0.25 + 0.75 * strength));
        }

        // North at the rim, and the player's arrow in the middle, pointing the way they face.
        let rim = [centre[0] + n[0] * (radius - 0.0055), centre[1] + n[1] * (radius - 0.0055)];
        sheet.dot(rim, 0.0062, rgb(PLATE, 0.7));
        sheet.text([rim[0], rim[1] - 0.0017], 0.0034, rgb(TEXT, 1.0), "N", Align::Centre);
        let ahead = on_map(f64::from(around.facing[0]), f64::from(around.facing[1]));
        let (fx, fy) = (ahead[0] - centre[0], ahead[1] - centre[1]);
        let length = fx.hypot(fy).max(1e-9);
        let (fx, fy) = (fx / length, fy / length);
        let point = |forward: f32, side: f32| [centre[0] + fx * forward - fy * side, centre[1] + fy * forward + fx * side];
        let (tip, left, right, notch) = (point(0.0042, 0.0), point(-0.0028, 0.0028), point(-0.0028, -0.0028), point(-0.0012, 0.0));
        for (width, colour) in [(0.0024, rgb(0x000000, 0.6)), (0.0012, rgb(battle_colour(mine).unwrap_or(ARROW), 1.0))] {
            for (a, b) in [(tip, left), (tip, right), (left, notch), (right, notch)] {
                sheet.line(a, b, width, colour);
            }
        }
    }
}

/// The colour of side `team` in a battle (`SIDE_COLORS` in `front.ts`), or of ground nobody holds.
fn side_colour(team: u8) -> u32 {
    match team {
        TEAM_BLUE => 0x3a86ff,
        TEAM_RED => 0xff5a5f,
        _ => 0x9aa5ad,
    }
}

/// The colour the marks of someone on `team` wear in a battle, whoever looks (`battleColorOf` in the
/// browser's `blips.ts`), or `None` for a team that is neither of its sides.
fn battle_colour(team: u8) -> Option<u32> {
    matches!(team, TEAM_BLUE | TEAM_RED).then(|| side_colour(team))
}

/// The side `team` fights in a battle (`enemyOf` in `front.ts`): 0 for a team that is neither.
fn enemy_of(team: u8) -> u8 {
    match team {
        TEAM_BLUE => TEAM_RED,
        TEAM_RED => TEAM_BLUE,
        _ => 0,
    }
}

/// Whether a ring that blinks shows at `now`, seconds.
fn blinks(now: f64) -> bool {
    now % BLINK[0] < BLINK[1]
}

/// The part of the way from `from` to `to` that is within `radius` of `centre`, if any is.
fn across_disc(from: [f32; 2], to: [f32; 2], centre: [f32; 2], radius: f32) -> Option<[[f32; 2]; 2]> {
    let way = [to[0] - from[0], to[1] - from[1]];
    let out = [from[0] - centre[0], from[1] - centre[1]];
    let (a, b, c) = (way[0] * way[0] + way[1] * way[1], out[0] * way[0] + out[1] * way[1], out[0] * out[0] + out[1] * out[1] - radius * radius);
    let root = (b * b - a * c).max(0.0).sqrt();
    let [first, last] = [((-b - root) / a).max(0.0), ((-b + root) / a).min(1.0)];
    (a > 0.0 && b * b > a * c && first < last).then(|| [first, last].map(|t| [from[0] + way[0] * t, from[1] + way[1] * t]))
}

/// The rows a battle's places stand in, each by their numbers: from blue's base to red's, or for a front, which has too many for one row,
/// each side's half in a row of its own from its base on, so that those that face each other across the border stand one over the other.
fn front_rows(places: &[FrontPlace]) -> Vec<Vec<usize>> {
    if places.windows(2).all(|pair| pair[0].home == pair[1].home) {
        return vec![(0..places.len()).collect()];
    }
    let [blue, mut red] = [TEAM_BLUE, TEAM_RED].map(|side| (0..places.len()).filter(|&n| places[n].home == side).collect::<Vec<_>>());
    // Red's base is the last of all.
    red.rotate_right(1);
    vec![blue, red]
}

impl Wrist {
    /// Under the panel, in a battle: its places ([`front_rows`]) in the colours of who holds
    /// them, those being fought over ringed, and those the enemy is on its way to now and then, with each side's kills at its end;
    /// under them the clock and what is being fought over, or who won; and which attack is about to set out. Gives where it ends, downwards.
    fn draw_front(&mut self, now: f64) -> f32 {
        let top = -SIZE[1] * 0.5 - 0.00375;
        let Some((front, _)) = &self.front else { return top };
        let sheet = &mut self.sheet;
        let rows = front_rows(&front.places);
        let half = rows.iter().map(Vec::len).max().unwrap_or(1).saturating_sub(1) as f32 * FRONT_STEP * 0.5;
        let next = if front.outcome == 0 { front.next.as_str() } else { "" };
        let height = 0.0175 + (rows.len() - 1) as f32 * FRONT_STEP + if next.is_empty() { 0.0 } else { 0.0048 };
        let width = (half * 2.0 + 0.036).max(vkengine::hud::width_of(next, 0.0036) + 0.008);
        sheet.plate([0.0, top - height * 0.5], [width, height], 0.004, 0.0, rgb(PLATE, 0.78));
        let mut foot = top - 0.00525;
        for (row, places) in rows.iter().enumerate() {
            foot = top - 0.00525 - row as f32 * FRONT_STEP;
            for (at, &n) in places.iter().enumerate() {
                let place = &front.places[n];
                let p = [at as f32 * FRONT_STEP - half, foot];
                let colour = rgb(side_colour(place.owner), 1.0);
                if n == 0 || n + 1 == front.places.len() { sheet.plate(p, [0.005, 0.005], 0.0008, 0.0, colour) } else { sheet.dot(p, 0.005, colour) }
                if place.contested || place.taker != 0 {
                    sheet.ring(p, 0.0072, 0.0008, rgb(if place.taker == 0 { AMBER } else { side_colour(place.taker) }, 1.0));
                } else if place.alarm != 0 && blinks(now) {
                    sheet.ring(p, 0.0076, 0.001, rgb(AMBER, 1.0));
                }
            }
            let mut kills = |x: f32, count: u16, align: Align| sheet.text([x, foot - 0.0017], 0.0042, rgb(TEXT, 1.0), &count.to_string(), align);
            if rows.len() == 1 {
                kills(-half - 0.006, front.blue_kills, Align::Right);
            }
            kills(half + 0.006, if row == 0 && rows.len() > 1 { front.blue_kills } else { front.red_kills }, Align::Left);
        }
        let line = match front.outcome {
            0 => {
                let fought = front.places.iter().filter(|place| place.contested || place.taker != 0).map(|place| place.name.as_str());
                let clock = format!("{}:{:02}", front.left / 60, front.left % 60);
                std::iter::once(clock.as_str()).chain(fought).collect::<Vec<_>>().join("  ")
            }
            BATTLE_DRAW => "Draw".into(),
            TEAM_BLUE => format!("{} won", front.blue),
            _ => format!("{} won", front.red),
        };
        let shown: String = line.chars().take(LINK_LONGEST).collect();
        sheet.text([0.0, foot - 0.0095], 0.0036, rgb(TEXT, 1.0), &shown, Align::Centre);
        sheet.text([0.0, foot - 0.0143], 0.0036, rgb(AMBER, 1.0), next, Align::Centre);
        top - height
    }
}

impl Wrist {
    /// Under the front, which ends at `foot`: what the battle has cost each side, by kind, and how much of the enemy's losses the
    /// player caused (`losses` in `hud/panels.ts`).
    fn draw_toll(&mut self, foot: f32) {
        let Some(toll) = &self.toll else { return };
        let sheet = &mut self.sheet;
        let row = 0.0054;
        let top = foot - 0.00125;
        let height = row * (toll.losses.len() + 1) as f32 + 0.003;
        sheet.plate([0.0, top - height * 0.5], [0.09, height], 0.004, 0.0, rgb(PLATE, 0.78));
        let columns = [0.011, 0.0225, 0.0415];
        let foot = |n: usize| top - 0.0015 - row * (n as f32 + 0.8);
        sheet.text([-0.0415, foot(0)], 0.0034, rgb(DIM, 1.0), "Lost", Align::Left);
        for (team, x) in [(TEAM_BLUE, columns[0]), (TEAM_RED, columns[1])] {
            sheet.dot([x - 0.0015, foot(0) + 0.0017], 0.0032, rgb(side_colour(team), 1.0));
        }
        sheet.text([columns[2], foot(0)], 0.0034, rgb(DIM, 1.0), "By you", Align::Right);
        for (n, loss) in toll.losses.iter().enumerate() {
            let name = if loss.kind == KIND_SOLDIER { "Men" } else { vehicle_def(loss.kind).name };
            sheet.text([-0.0415, foot(n + 1)], 0.0034, rgb(TEXT, 1.0), name, Align::Left);
            for (count, x, colour) in [(loss.blue, columns[0], TEXT), (loss.red, columns[1], TEXT), (loss.yours, columns[2], ACCENT)] {
                sheet.text([x, foot(n + 1)], 0.0034, rgb(if count == 0 { DIM } else { colour }, 1.0), &count.to_string(), Align::Right);
            }
        }
    }
}

/// The insignia of `rank`, `height` high, with their left and middle at `at`. Gives how wide they are.
fn draw_insignia(sheet: &mut Sheet, rank: usize, at: [f32; 2], height: f32) -> f32 {
    let insignia = insignia(rank);
    let width = height * SLIDE_WIDTH;
    let middle = [at[0] + width * 0.5, at[1]];
    sheet.plate(middle, [width, height], SLIDE_CORNER * height, 0.0, rgb(insignia.slide, 1.0));
    for stroke in insignia.strokes {
        let end = |p: [f32; 2]| [middle[0] + p[0] * height, middle[1] + p[1] * height];
        sheet.line(end(stroke.from), end(stroke.to), stroke.width * height, rgb(stroke.colour, 1.0));
    }
    width
}

/// Whether players `a` and `b` are on the same side by their `profiles` (`allies` in `profile.ts`).
fn allies(profiles: &HashMap<u32, Profile>, a: u32, b: u32) -> bool {
    let team = |id: u32| profiles.get(&id).map_or(0, |profile| profile.team);
    a != b && team(a) != 0 && team(a) == team(b)
}

/// Where north lies on a panel turned by `orientation` (a unit quaternion x, y, z, w taking its +x to
/// its right and +y to its up), a unit vector in its plane, for a map on it to be held to the world:
/// the world's east where the panel's right lies over the ground, worked out from its right and its
/// up together, so that it holds whichever of them lies flat.
pub fn north(orientation: [f32; 4]) -> [f32; 2] {
    let right = rotate(orientation, [1.0, 0.0, 0.0]);
    let up = rotate(orientation, [0.0, 1.0, 0.0]);
    // The ground's way under the panel's right, as its right says and as its up does (a quarter turn
    // clockwise from the up's way, seen from above).
    let (x, z) = (right[0] - up[2], right[2] + up[0]);
    let length = x.hypot(z);
    if length < 1e-6 {
        return [0.0, 1.0];
    }
    // That way is (north.y, -north.x) of the world's (x, z): east when north is up the panel.
    [-z / length, x / length]
}

/// An item's name short enough for its slot of the hotbar: seven characters at most.
pub fn short(item: u8) -> &'static str {
    match item {
        ITEM_REVOLVER => "Pistol",
        ITEM_AK5 => "AK5",
        ITEM_GRENADE => "Grenade",
        ITEM_BANDAGE => "Bandage",
        ITEM_SNIPER => "Sniper",
        ITEM_GOLDEN_EGG => "Egg",
        ITEM_SHOTGUN => "Shotgun",
        ITEM_DRONE => "FPV",
        ITEM_LOITER => "Loiter",
        ITEM_FLARE => "Flare",
        ITEM_BRICKS => "Bricks",
        ITEM_CARL_GUSTAF => "Gustaf",
        ITEM_AT_RIFLE => "AT gun",
        ITEM_DRIVER => "Driver",
        ITEM_PUTTER => "Putter",
        ITEM_DISC_DRIVER => "Disc D",
        ITEM_DISC_PUTTER => "Disc P",
        ITEM_K98 => "K98",
        _ => "?",
    }
}

/// The colour of a part of the body with `share` of its health left (`partColor` in the browser's
/// `gauges.ts`): white when whole, then yellow through orange to red as it goes.
fn part_colour(share: f32) -> [f32; 4] {
    let t = share.clamp(0.0, 1.0);
    if t >= 0.999 {
        return rgb(TEXT, 0.85);
    }
    // hsl(50t degrees, 95 %, 60 + 25t² %), as sRGB.
    let (hue, saturation, lightness) = (50.0 * t / 360.0, 0.95, 0.6 + 0.25 * t * t);
    let q = if lightness < 0.5 { lightness * (1.0 + saturation) } else { lightness + saturation - lightness * saturation };
    let p = 2.0 * lightness - q;
    let channel = |mut t: f32| {
        t = t.rem_euclid(1.0);
        if t < 1.0 / 6.0 {
            p + (q - p) * 6.0 * t
        } else if t < 0.5 {
            q
        } else if t < 2.0 / 3.0 {
            p + (q - p) * (2.0 / 3.0 - t) * 6.0
        } else {
            p
        }
    };
    let [r, g, b] = [channel(hue + 1.0 / 3.0), channel(hue), channel(hue - 1.0 / 3.0)].map(|c| c.powf(2.2));
    [r, g, b, 1.0]
}

/// Where the panel hangs for the left controller's palm at `palm` with its aim pose turned by
/// `aim`, and how much of it shows to eyes at `eye`, all about the same origin: its middle, metres,
/// how it is turned (a unit quaternion x, y, z, w), and 0 to 1.
pub fn hung(palm: [f32; 3], aim: [f32; 4], eye: [f32; 3]) -> ([f32; 3], [f32; 4], f32) {
    let orientation = times(aim, TURN);
    let out = rotate(aim, ON_ARM);
    let middle: [f32; 3] = std::array::from_fn(|k| palm[k] + out[k]);
    let face = rotate(orientation, [0.0, 0.0, 1.0]);
    let to_eye: [f32; 3] = std::array::from_fn(|k| eye[k] - middle[k]);
    let distance = (to_eye[0] * to_eye[0] + to_eye[1] * to_eye[1] + to_eye[2] * to_eye[2]).sqrt().max(1e-6);
    let facing = (face[0] * to_eye[0] + face[1] * to_eye[1] + face[2] * to_eye[2]) / distance;
    let t = ((facing - FACING[0]) / (FACING[1] - FACING[0])).clamp(0.0, 1.0);
    (middle, orientation, t * t * (3.0 - 2.0 * t))
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::protocol::{Kill, ProfileEntry, Profiles, S_KILL, S_PROFILES, S_SCORES, Score, Scores};
    use vkengine::hud::Fill;

    fn armed() -> [ItemSlot; 5] {
        [
            ItemSlot { item: ITEM_AK5, count: 1, ammo: 24 },
            ItemSlot { item: ITEM_REVOLVER, count: 1, ammo: 0 },
            ItemSlot { item: ITEM_GRENADE, count: 3, ammo: 0 },
            ItemSlot { item: ITEM_BANDAGE, count: 2, ammo: 0 },
            ItemSlot { item: ITEM_NONE, count: 0, ammo: 0 },
        ]
    }

    fn seen(slots: &[ItemSlot]) -> Seen<'_> {
        Seen { hp: 120, parts: [HEAD_HP, LIMB_HP, LIMB_HP, LIMB_HP, LIMB_HP], limbs: 0, progress: 0.0, slots: Some(slots), selected: 0, life: Life::Alive, link: None, vehicle: None, gun: None, rotor: None, depth: None, map: None, voice: None }
    }

    #[test]
    fn a_gunner_is_told_the_round_loaded_the_range_and_the_loading_and_a_roof_gunner_the_heat_and_a_jam() {
        use shared::consts::{KIND_JEEP, KIND_TANK};
        use shared::replicated::{Pintle, Turret};
        use shared::vehicles::tank::TANK_MG_SEAT;
        let tank = Replicated {
            turret: Some(Turret { flags: TURRET_ALT, ..Default::default() }),
            pintle: Some(Pintle { heat: 255, flags: PINTLE_JAMMED, ..Default::default() }),
            ..Default::default()
        };
        // The gunner, who fired a moment ago, loads high explosive and looks 420 m off.
        let gunner = gun(KIND_TANK, 1, &tank, Some(0.1), Some(420.0)).expect("the gun");
        assert_eq!((gunner.round, gunner.range, gunner.jammed), (Some("HE"), Some(420.0), false));
        assert!(gunner.loaded.is_some_and(|loaded| loaded > 0.0 && loaded < 0.5), "{gunner:?}");
        // Loaded once the reload is over, and before the gun has fired at all.
        assert_eq!(gun(KIND_TANK, 1, &tank, Some(600.0), None).unwrap().loaded, Some(1.0));
        assert_eq!(gun(KIND_TANK, 1, &tank, None, None).unwrap().loaded, Some(1.0));
        // The roof gunner's barrels are as hot as they get and have jammed; a machine gun shows no loading.
        let roof = gun(KIND_TANK, TANK_MG_SEAT, &tank, Some(0.1), Some(420.0)).expect("the roof gun");
        assert_eq!(roof, Gun { heat: Some(1.0), jammed: true, ..Gun::default() });
        assert_eq!(gun(KIND_JEEP, 1, &Replicated::default(), None, None), None);
    }

    #[test]
    fn a_himarss_gunner_is_told_the_rockets_left() {
        use shared::consts::KIND_HIMARS;
        use shared::replicated::{Arms, Turret};
        let himars = Replicated { turret: Some(Turret::default()), arms: Some(Arms { bombs: 4, ..Default::default() }), ..Default::default() };
        let gun = gun(KIND_HIMARS, 1, &himars, None, None).expect("the launcher");
        let slots = armed();
        let mut wrist = Wrist::default();
        wrist.sheet(&Seen { vehicle: Some(("HIMARS", 1.0)), gun: Some(gun), ..seen(&slots) }, None, 0.0);
        assert!(wrist.sheet.said().lines().any(|line| line == "4 rockets"));
    }

    #[test]
    fn the_time_since_a_gun_fired_counts_from_when_its_count_of_rounds_changed_in_the_same_vehicle() {
        let mut loads = Loads::default();
        assert_eq!(loads.since(4, 7, 1.0), None, "not since getting in");
        assert_eq!(loads.since(4, 7, 2.0), None);
        assert_eq!(loads.since(4, 8, 3.0), Some(0.0));
        assert_eq!(loads.since(4, 8, 4.5), Some(1.5));
        assert_eq!(loads.since(5, 8, 5.0), None, "another vehicle starts over");
    }

    #[test]
    fn a_vehicles_gun_is_told_under_its_name() {
        let slots = armed();
        let mut wrist = Wrist::default();
        let gun = Gun { round: Some("AP"), range: Some(415.4), loaded: Some(0.5), ..Gun::default() };
        wrist.sheet(&Seen { vehicle: Some(("T-55", 0.8)), gun: Some(gun), ..seen(&slots) }, None, 0.0);
        let said: Vec<&str> = wrist.sheet.said().lines().collect();
        for text in ["T-55", "AP  415 m", "Loading"] {
            assert!(said.contains(&text), "{text} in {said:?}");
        }
        wrist.sheet(&Seen { vehicle: Some(("T-55", 0.8)), gun: Some(Gun { heat: Some(0.4), jammed: true, ..Gun::default() }), ..seen(&slots) }, None, 0.0);
        assert!(wrist.sheet.said().lines().any(|line| line == "Jammed"));
    }

    #[test]
    fn the_wrist_shows_the_health_the_gun_in_hand_with_its_rounds_and_the_hotbar_by_its_icons_with_the_slot_in_hand_framed() {
        let slots = armed();
        let mut wrist = Wrist::default();
        let lines = wrist.sheet(&seen(&slots), Some(1), 0.0).to_vec();
        let said: Vec<&str> = wrist.sheet.said().lines().collect();
        for text in ["120", "HP", "/30", "24", "AK5", "24/30", "0/6", "×3", "×2", "K 0  D 0"] {
            assert!(said.contains(&text), "{text} in {said:?}");
        }
        let icons = lines.iter().filter(|line| matches!(line.fill, Fill::Picture(_))).count();
        assert_eq!(icons, 4, "one for each slot that holds something");
        // The slot in hand alone has a frame: a hollow plate.
        let frames: Vec<&Line> = lines.iter().filter(|line| line.hollow > 0.0 && line.breadth > 0.0 && line.from[1] < 0.0).collect();
        assert_eq!(frames.len(), 1);
        assert!(frames[0].from[0] < -0.03, "the first slot's");
    }

    #[test]
    fn a_reload_is_shown_with_how_far_it_has_got_and_a_bandage_as_bandaging() {
        let slots = armed();
        let mut wrist = Wrist::default();
        wrist.sheet(&Seen { progress: 0.5, ..seen(&slots) }, None, 0.0);
        assert!(wrist.sheet.said().lines().any(|line| line == "Reloading"));
        wrist.sheet(&Seen { progress: 0.5, selected: 3, ..seen(&slots) }, None, 0.0);
        assert!(wrist.sheet.said().lines().any(|line| line == "Bandaging"));
        assert!(!wrist.sheet.said().lines().any(|line| line == "/30"), "a bandage has no rounds");
    }

    #[test]
    fn kills_and_deaths_are_the_servers_totals_and_the_feed_names_who_killed_whom_for_a_while() {
        let mut wrist = Wrist::default();
        let profile = |id: u32, name: &str| ProfileEntry { id, name: name.into(), color: 0, team: 0, bot: false };
        wrist.heard(&ServerMessage::Profiles(Profiles { tag: S_PROFILES, players: vec![profile(1, "Quest"), profile(2, "Åsa")] }), Some(1), 0.0);
        wrist.heard(&ServerMessage::Scores(Scores { tag: S_SCORES, scores: vec![Score { id: 1, kills: 2, deaths: 5, held: 0, cash: 0, rank: 0 }] }), Some(1), 0.0);
        let kill = Kill { tag: S_KILL, killer: 1, victim: 2, weapon: 0, killer_kills: 3, victim_deaths: 1, style: 0, yaw: 0, power: 0 };
        wrist.heard(&ServerMessage::Kill(kill.clone()), Some(1), 1.0);
        let slots = armed();
        wrist.sheet(&seen(&slots), Some(1), 2.0);
        let said = wrist.sheet.said().to_owned();
        assert!(said.contains("K 3  D 5"), "{said}");
        assert!(said.contains("Quest > Åsa"), "{said}");
        wrist.sheet(&seen(&slots), Some(1), 1.0 + FEED_SECONDS);
        assert!(!wrist.sheet.said().contains("Åsa"), "the kill has been told long enough");
        wrist.heard(&ServerMessage::Kill(Kill { killer: 0, victim: 1, victim_deaths: 6, ..kill }), Some(1), 20.0);
        wrist.sheet(&seen(&slots), Some(1), 20.0);
        assert!(wrist.sheet.said().contains("Quest died") && wrist.sheet.said().contains("K 3  D 6"));
    }

    #[test]
    fn the_voice_channel_is_told_over_the_panel_who_is_speaking_on_it_and_when_one_is_talking() {
        let mut wrist = Wrist::default();
        wrist.heard(&ServerMessage::Profiles(Profiles { tag: S_PROFILES, players: vec![ProfileEntry { id: 2, name: "Åsa".into(), color: 0, team: 0, bot: false }] }), Some(1), 0.0);
        let slots = armed();
        let voice = Voice { channel: "AB12", heard: 1, talking: false, speaking: &[], deaf: None };
        wrist.sheet(&Seen { voice: Some(voice), ..seen(&slots) }, Some(1), 0.0);
        assert!(wrist.sheet.said().contains("Voice AB12: 1 heard"), "{}", wrist.sheet.said());
        wrist.sheet(&Seen { voice: Some(Voice { speaking: &[2], ..voice }), ..seen(&slots) }, Some(1), 0.0);
        assert!(wrist.sheet.said().contains("Åsa on AB12"));
        wrist.sheet(&Seen { voice: Some(Voice { talking: true, speaking: &[2], ..voice }), ..seen(&slots) }, Some(1), 0.0);
        assert!(wrist.sheet.said().contains("Talking on AB12"));
        wrist.sheet(&Seen { voice: Some(Voice { talking: true, deaf: Some("no microphone"), ..voice }), ..seen(&slots) }, Some(1), 0.0);
        assert!(wrist.sheet.said().contains("Voice AB12: no microphone"));
    }

    #[test]
    fn the_dead_are_told_when_they_rise_and_a_ghost_why_it_may_not_take_shape() {
        let slots = armed();
        let mut wrist = Wrist::default();
        wrist.sheet(&Seen { life: Life::Dead { rising: Some(3) }, ..seen(&slots) }, None, 0.0);
        assert_eq!(wrist.sheet.said(), "Dead\nA ghost in 3\n");
        wrist.sheet(&Seen { life: Life::Ghost { left: 40, block: GHOST_BLOCK_ENEMY }, ..seen(&slots) }, None, 0.0);
        assert_eq!(wrist.sheet.said(), "Ghost\n40 s\nAn enemy is near\n");
        wrist.sheet(&Seen { life: Life::Ghost { left: 40, block: GHOST_BLOCK_NONE }, link: Some("reconnecting"), ..seen(&slots) }, None, 0.0);
        assert_eq!(wrist.sheet.said(), "reconnecting\nGhost\n40 s\nY takes shape\n");
    }

    #[test]
    fn a_lost_limb_is_drawn_faint_and_a_bleeding_stump_pulses_red() {
        let slots = armed();
        let mut wrist = Wrist::default();
        let limbs = LIMB_ARM_L | LIMB_LEG_R | (LIMB_LEG_R << LIMB_BLEED_SHIFT);
        let lines = wrist.sheet(&Seen { limbs, ..seen(&slots) }, None, 0.0).to_vec();
        // The limbs are the four lines after the head's ring and the torso, in `LIMB_*` order.
        let ring = lines.iter().position(|line| line.hollow > 0.0 && line.breadth == 0.0).expect("the head");
        let [arm_l, arm_r, _, leg_r] = [&lines[ring + 2], &lines[ring + 3], &lines[ring + 4], &lines[ring + 5]];
        assert!(arm_l.colour[3] < 0.2, "lost");
        assert!(arm_r.colour[3] > 0.8, "whole");
        assert!(leg_r.colour[0] > leg_r.colour[1] * 4.0, "bleeding red");
        let later = wrist.sheet(&Seen { limbs, ..seen(&slots) }, None, BLEED_PULSE * 0.5).to_vec();
        assert!(later[ring + 5].colour[3] > leg_r.colour[3] + 0.3, "it pulses");
    }

    #[test]
    fn the_panel_lies_on_the_back_of_the_left_forearm_and_shows_only_when_turned_to_the_eyes() {
        // The controller held as a hand holds it out, pointing ahead (-z) with its top up: the back
        // of a left hand faces -x.
        let level = [0.0, 0.0, 0.0, 1.0];
        let palm = [0.0, 1.2, -0.3];
        let (middle, orientation, shown) = hung(palm, level, [-0.5, 1.2, -0.3]);
        assert!((middle[0] + 0.05).abs() < 1e-6 && (middle[2] + 0.24).abs() < 1e-6, "out of the back of the hand, towards the elbow: {middle:?}");
        let right = rotate(orientation, [1.0, 0.0, 0.0]);
        let up = rotate(orientation, [0.0, 1.0, 0.0]);
        assert!((right[2] + 1.0).abs() < 1e-6, "it reads along the forearm towards the fingers");
        assert!((up[1] + 1.0).abs() < 1e-6, "its top is away from the thumb");
        assert_eq!(shown, 1.0);
        assert_eq!(hung(palm, level, [0.5, 1.2, -0.3]).2, 0.0, "turned away it is gone");
        let (_, _, edge) = hung(palm, level, [-0.3, 1.2 + 0.3, -0.2]);
        assert!(edge > 0.0 && edge < 1.0, "seen aslant it is faint: {edge}");
    }

    #[test]
    fn the_map_lies_beside_the_panel_held_to_the_world_and_marks_allies_others_shots_and_the_police_but_not_enemies() {
        let mut wrist = Wrist::default();
        let profile = |id: u32, team: u8| ProfileEntry { id, name: format!("P{id}"), color: 0, team, bot: false };
        wrist.heard(&ServerMessage::Profiles(Profiles { tag: S_PROFILES, players: vec![profile(1, 1), profile(2, 1), profile(3, 2)] }), Some(1), 0.0);
        // North up the panel; the player faces north. The ally stands 100 m south, the enemy 100 m
        // west and a police car 100 m east; the enemy has fired from 100 m north, and the player and
        // the ally have fired too.
        let others = [(2, KIND_SOLDIER, [0.0, 100.0]), (3, KIND_SOLDIER, [-100.0, 0.0]), (9, KIND_POLICE_CAR, [100.0, 0.0])];
        wrist.fired(3, [0.0, -100.0], Some(1), 1.0);
        wrist.fired(3, [2.0, -101.0], Some(1), 1.5);
        wrist.fired(1, [0.0, 0.0], Some(1), 1.5);
        wrist.fired(2, [0.0, 100.0], Some(1), 1.5);
        let slots = armed();
        let around = Around { at: [0.0, 0.0], facing: [0.0, -1.0], north: [0.0, 1.0], others: &others };
        let lines = wrist.sheet(&Seen { map: Some(around), ..seen(&slots) }, Some(1), 2.0).to_vec();
        let map = lines.iter().find(|line| matches!(line.fill, Fill::Map { .. })).expect("the map");
        let centre = map.from;
        assert!(centre[0] + map.radius < -SIZE[0] * 0.5, "beside the panel, towards the elbow");
        assert_eq!(map.fill, Fill::Map { centre: [0.0, 0.0], right: [MAP_METRES / MAP_WIDTH, 0.0] }, "east to the right");
        let coloured = |colour: u32| lines.iter().filter(move |line| line.colour == rgb(colour, 1.0) && (line.from[0] - centre[0]).hypot(line.from[1] - centre[1]) < map.radius).collect::<Vec<_>>();
        let ally = coloured(ALLY);
        assert_eq!(ally.len(), 1, "the ally, not the enemy");
        assert!(ally[0].from[1] < centre[1] - 0.01, "south is down");
        let police = coloured(POLICE);
        assert!(police.len() == 1 && police[0].from[0] > centre[0] + 0.01, "east is right");
        let shots: Vec<&Line> = lines.iter().filter(|line| line.hollow > 0.0 && line.breadth == 0.0 && line.from[1] > centre[1] + 0.01 && line.from[0] < -SIZE[0] * 0.5).collect();
        assert_eq!(shots.len(), 1, "the enemy's two shots close together are one mark, and none for the player's own or the ally's: {shots:?}");
        let arrow = coloured(ARROW);
        let tip = arrow.iter().map(|line| line.from[1]).fold(f32::MIN, f32::max);
        assert!(tip > centre[1] + 0.003, "the arrow points north, the way the player faces");
        let later = wrist.sheet(&Seen { map: Some(around), ..seen(&slots) }, Some(1), 1.5 + SHOT_SECONDS).to_vec();
        assert!(!later.iter().any(|line| line.hollow > 0.0 && line.breadth == 0.0 && line.from[1] > centre[1] + 0.01 && line.from[0] < -SIZE[0] * 0.5), "the shot has been marked long enough");
    }

    #[test]
    fn a_battle_is_told_under_the_panel_and_its_places_and_vehicles_marked_on_the_map_until_it_is_not_heard_of() {
        let mut wrist = Wrist::default();
        let profile = |id: u32, team: u8| ProfileEntry { id, name: format!("P{id}"), color: 0, team, bot: true };
        let place = |name: &str, x: i32, owner: u8, taker: u8| shared::protocol::FrontPlace { name: name.into(), x, z: 0, pole_x: x, pole_z: 0, radius: 4_000, owner, taker, progress: 100, contested: false, home: 0, alarm: 0 };
        let front = Front {
            tag: shared::protocol::S_FRONT,
            blue: "Blue".into(),
            red: "Red".into(),
            places: vec![place("West", -100_000, TEAM_BLUE, 0), place("Bridge", 0, 0, TEAM_RED), place("East", 100_000, TEAM_RED, 0)],
            left: 754,
            blue_kills: 12,
            red_kills: 9,
            outcome: 0,
            vehicles: vec![shared::protocol::FrontVehicle { id: 5, kind: 2, x: 5_000, z: 0 }],
            seen: vec![shared::protocol::FrontVehicle { id: 6, kind: 2, x: -5_000, z: 0 }],
            orders: Vec::new(),
            next: String::new(),
        };
        wrist.heard(&ServerMessage::Front(front), Some(1), 10.0);
        let losses = vec![shared::protocol::Loss { kind: shared::consts::KIND_TANK, blue: 4, red: 6, yours: 2 }, shared::protocol::Loss { kind: KIND_SOLDIER, blue: 41, red: 57, yours: 9 }];
        wrist.heard(&ServerMessage::Toll(Toll { tag: shared::protocol::S_TOLL, losses, merit: RANKS[5].merit }), Some(1), 10.0);
        wrist.heard(&ServerMessage::Notice(shared::protocol::Notice { tag: shared::protocol::S_NOTICE, kind: NOTICE_WON, text: "Blue has taken East".into() }), Some(1), 10.0);
        let slots = armed();
        let around = Around { at: [0.0, 0.0], facing: [0.0, -1.0], north: [0.0, 1.0], others: &[] };
        // The player's own side's vehicle stands 50 m east and the enemy's 50 m west.
        let centre = -SIZE[0] * 0.5 - MAP_GAP - MAP_WIDTH * 0.5;
        let marked = |wrist: &mut Wrist, now: f64| {
            let lines = wrist.sheet(&Seen { map: Some(around), ..seen(&slots) }, Some(1), now).to_vec();
            let wears = |colour: u32, way: f32| lines.iter().any(|line| line.colour == rgb(colour, 1.0) && (0.005..0.01).contains(&((line.from[0] - centre) * way)));
            let ring = lines.iter().any(|line| line.colour == rgb(side_colour(TEAM_RED), 1.0) && line.hollow > 0.0 && line.from[0] < -SIZE[0] * 0.5);
            (ring, [TEAM_BLUE, TEAM_RED].map(|side| [wears(side_colour(side), 1.0), wears(side_colour(side), -1.0)]), wrist.sheet.said().to_owned())
        };
        // Blue's marks are blue and red's red, whichever side the player is on.
        for (team, vehicles) in [(TEAM_BLUE, [[true, false], [false, true]]), (TEAM_RED, [[false, true], [true, false]])] {
            wrist.heard(&ServerMessage::Profiles(Profiles { tag: S_PROFILES, players: vec![profile(1, team)] }), Some(1), 10.0);
            let (ring, told, _) = marked(&mut wrist, 10.5);
            assert!(ring);
            assert_eq!(told, vehicles, "on team {team}");
        }
        let (_, _, said) = marked(&mut wrist, 10.5);
        assert!(said.contains("12:34  Bridge") && said.contains("VICTORY: Blue has taken East"), "{said}");
        assert!(said.contains("Tank\n4\n6\n2\n") && said.contains("Men\n41\n57\n9\n") && said.contains(RANKS[5].name), "{said}");
        let (_, vehicles, said) = marked(&mut wrist, 16.0);
        assert!(vehicles == [[false; 2]; 2] && !said.contains("Bridge") && !said.contains("Men") && !said.contains(RANKS[5].name), "{said}");
    }

    #[test]
    fn a_front_stands_in_two_rows_with_what_faces_each_other_one_over_the_other_and_its_orders_are_arrows_on_the_map() {
        let place = |x: i32, home: u8| FrontPlace { name: format!("P{x}"), x: x * 100, z: 0, pole_x: 0, pole_z: 0, radius: 3_000, owner: home, taker: 0, progress: 0, contested: false, home, alarm: 0 };
        let places: Vec<FrontPlace> = (0..14).map(|n| place(n * 100 - 650, if n < 7 { TEAM_BLUE } else { TEAM_RED })).collect();
        assert_eq!(front_rows(&places), [vec![0, 1, 2, 3, 4, 5, 6], vec![13, 7, 8, 9, 10, 11, 12]]);
        assert_eq!(front_rows(&places[..5]), [vec![0, 1, 2, 3, 4]]);
        // From beside the map across it, and past it.
        let way = across_disc([-3.0, 0.0], [3.0, 0.0], [0.0, 0.0], 1.0).unwrap();
        assert!((way[0][0] + 1.0).abs() < 1e-5 && (way[1][0] - 1.0).abs() < 1e-5);
        assert_eq!(across_disc([-0.5, 0.0], [0.5, 0.0], [0.0, 0.0], 1.0), Some([[-0.5, 0.0], [0.5, 0.0]]));
        assert!(across_disc([-3.0, 2.0], [3.0, 2.0], [0.0, 0.0], 1.0).is_none() && across_disc([2.0, 0.0], [3.0, 0.0], [0.0, 0.0], 1.0).is_none());
    }

    #[test]
    fn north_on_the_panel_is_where_the_world_lies_whether_the_panel_stands_lies_or_is_turned() {
        let close = |a: [f32; 2], b: [f32; 2]| (a[0] - b[0]).abs() < 1e-5 && (a[1] - b[1]).abs() < 1e-5;
        // Standing, its face to the south: its right is east, so north is up it.
        assert!(close(north([0.0, 0.0, 0.0, 1.0]), [0.0, 1.0]));
        // Lying face up, its top to the north.
        let back = std::f32::consts::FRAC_PI_4;
        assert!(close(north([-back.sin(), 0.0, 0.0, back.cos()]), [0.0, 1.0]));
        // Turned a quarter to the left: its right points north.
        assert!(close(north([0.0, back.sin(), 0.0, back.cos()]), [1.0, 0.0]));
    }
}
