//! What is heard: the browser's recorded shots, blasts and strikes (`client/public/sfx`, which
//! `scripts/quest-run.sh` puts beside the world) and its synthesised hit and hurt, each placed round
//! the head and mixed into the headset's speakers.
//!
//! A sound is placed where it was made (`placed`): how loud it is in each ear from how far off and
//! to which side it is, how much later it reaches the far ear, how late it arrives at the speed of
//! sound, and how much of its highs the air has left. How late is fixed when it starts; how loud and
//! how dull follow the head as it turns, since the mixer is told where the head is (`listen`) and
//! places every sound again each time it fills the speakers. A vehicle's sound keeps running
//! (`hum::Running`), told each frame how it runs and where it is (`run`, `tune`, `stop`). The mixer
//! (`Mixer`) runs on the audio thread and only adds up what it is sent, so nothing in it waits or
//! allocates: a vehicle's voice is made on the game thread and handed back to it to be let go.

use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, TryRecvError, sync_channel};
use std::sync::{Arc, Mutex};

use crate::hum::{Running, Tune};
use shared::items::{ITEM_AT_RIFLE, ITEM_CARL_GUSTAF, ITEM_FLARE, ITEM_REVOLVER, ITEM_SHOTGUN, ITEM_SNIPER};
use shared::protocol::*;

/// How many samples a second the mixer makes for each ear.
pub const RATE: u32 = 48_000;
/// The sounds heard at once at most; one more is not played.
const VOICES: usize = 24;
/// The vehicles heard at once at most, and room for as many more fading out.
pub const RUNNING: usize = 6;
/// How much of the mix reaches the speakers.
const MASTER: f32 = 0.6;
/// How loud others' voices on the voice channel are, before `MASTER`: about as loud as the
/// browser, which plays them at full volume past its compressor.
const VOICE_LEVEL: f32 = 1.5;
/// The level above which the mix is bent over instead of clipped.
const KNEE: f32 = 0.7;
/// How fast sound travels, m/s.
const SPEED_OF_SOUND: f32 = 343.0;
/// How much later a sound from straight to one side reaches the far ear, seconds.
const EAR_LAG: f32 = 0.00065;
/// How far off a sound is fully to one side; nearer, it draws in towards the middle, metres.
const BESIDE: f32 = 1.0;
/// How much of its highs a sound from straight behind keeps.
const BEHIND: f32 = 0.6;
/// How far an ordinary sound and a round's strike are heard, metres.
const HEARING: f32 = 160.0;
const IMPACT_HEARING: f32 = 60.0;
/// How far a step and a gun being worked are heard, metres, and how many voices each leaves free
/// (`STEP_SPARE`; the browser leaves two for a gun worked).
const STEP_HEARING: f32 = 40.0;
const STEP_SPARE: usize = 5;
const HANDLING_REACH: f32 = 35.0;
const HANDLING_SPARE: usize = 2;
/// How far a gun, a small blast and a big one are heard, metres.
const GUN_REACH: f32 = 800.0;
const BLAST_REACH: f32 = 1100.0;
const BOOM_REACH: f32 = 1600.0;
/// A piece of a building this wide across or more is heard as a collapse, metres; from any one
/// square this many metres a side, once in this long.
const DEBRIS_BIG: f32 = 2.0;
const COLLAPSE_CELL: f64 = 12.0;
const COLLAPSE_EVERY: std::time::Duration = std::time::Duration::from_millis(600);

/// Each recording's name and how many variations it has, files `<name>_<n>.m4a`, n from 1: the
/// browser's `SAMPLES`.
const RECORDED: [(&str, u32); 14] =
    [("rifle", 4), ("revolver", 2), ("sniper", 2), ("mg", 2), ("cannon", 2), ("blast", 4), ("boom", 2), ("splash_small", 4), ("splash_big", 3), ("glass", 4), ("debris", 4), ("collapse", 2), ("hit_dirt", 3), ("hit_stone", 3)];

/// What stands between the listener and the world outside: nothing, a vehicle's closed cabin, or
/// water. What is heard in their own head or seat (their own engine, their hits and hurts, a door)
/// is never dulled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Muffle {
    None,
    Cabin,
    Water,
}

impl Muffle {
    /// The cut-off of its low-pass, Hz, and how much of the world's loudness it lets through (the
    /// browser's `MUFFLES` in `audio.ts`).
    fn dulls(self) -> (f32, f32) {
        match self {
            Muffle::None => (20_000.0, 1.0),
            Muffle::Cabin => (1_400.0, 0.7),
            Muffle::Water => (380.0, 0.4),
        }
    }

    /// What a listener hears the world through: water once their head is under it; a cabin while
    /// they are alive in seat `seat` of a `kind`, unless its crew sit in the open or the seat is on
    /// its turning mount (a tank's roof gunner, a technical's) or it is a drone flown from afar;
    /// otherwise nothing.
    pub fn of(seat: Option<(u8, u8)>, alive: bool, underwater: bool) -> Muffle {
        let shut = |(kind, seat): (u8, u8)| {
            let def = shared::vehicles::vehicle_def(kind);
            def.crew != shared::vehicles::Exposure::Open && def.drone.is_none() && def.mount_seat.is_none_or(|mount| mount.seat != usize::from(seat))
        };
        if underwater {
            Muffle::Water
        } else if alive && seat.is_some_and(shut) {
            Muffle::Cabin
        } else {
            Muffle::None
        }
    }
}

/// Seconds a change of muffle takes to settle, as a time constant.
const MUFFLE_EASE: f32 = 0.12;

/// The low-pass the world outside is heard through, both ears: a second-order Butterworth whose
/// cut-off and level ease towards the muffle's, block by block.
struct Dulling {
    hz: f32,
    level: f32,
    /// What it eases towards.
    aim: (f32, f32),
    /// Each ear's two delays (transposed direct form II).
    held: [[f32; 2]; 2],
}

impl Dulling {
    fn new() -> Self {
        let (hz, level) = Muffle::None.dulls();
        Self { hz, level, aim: (hz, level), held: [[0.0; 2]; 2] }
    }

    /// Dulls `world`, left and right in turn, and adds it to `out`.
    fn add(&mut self, world: &[f32], out: &mut [f32]) {
        let frames = world.len() / 2;
        let share = 1.0 - (-(frames as f32) / (MUFFLE_EASE * RATE as f32)).exp();
        // The cut-off eases on a log scale, as the ear hears pitch.
        self.hz = (self.hz.ln() + (self.aim.0.ln() - self.hz.ln()) * share).exp();
        let (from, to) = (self.level, self.level + (self.aim.1 - self.level) * share);
        self.level = to;
        let w = std::f32::consts::TAU * self.hz / RATE as f32;
        let alpha = w.sin() * std::f32::consts::FRAC_1_SQRT_2;
        let cos = w.cos();
        let a0 = 1.0 + alpha;
        let (b0, b1) = ((1.0 - cos) / 2.0 / a0, (1.0 - cos) / a0);
        let (a1, a2) = (-2.0 * cos / a0, (1.0 - alpha) / a0);
        for (n, (frame, into)) in world.chunks_exact(2).zip(out.chunks_exact_mut(2)).enumerate() {
            let level = from + (to - from) * (n as f32 / frames as f32);
            for ear in 0..2 {
                let x = frame[ear];
                let [z1, z2] = &mut self.held[ear];
                let y = b0 * x + *z1;
                *z1 = b1 * x - a1 * y + *z2;
                *z2 = b0 * x - a2 * y;
                into[ear] += y * level;
            }
        }
    }
}

/// What is launched, as it is heard leaving.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Launch {
    Rocket,
    Bomb,
    Grenade,
}

/// A sound as it was recorded or made: one channel, and how many samples a second.
#[derive(Clone)]
pub struct Clip {
    pub samples: Arc<[f32]>,
    pub rate: u32,
}

/// A sound being heard.
struct Voice {
    samples: Arc<[f32]>,
    /// Where each ear is in the samples; before 0 the sound has not reached it yet.
    at: [f64; 2],
    /// How many of the samples one of the mixer's goes through.
    step: f64,
    /// Where it was made, nothing for one in the listener's own head; how loud it was made, and how
    /// far it carries, metres.
    from: Option<[f64; 3]>,
    level: f32,
    reach: f32,
    /// How loud it is in each ear now, and should be as the head is now.
    gain: [f32; 2],
    aim: [f32; 2],
    /// How much of the way to each new sample the ear's low-pass goes, 0 to 1.
    pole: f32,
    /// What each ear's low-pass holds.
    held: [f32; 2],
    /// How much of it is sent to the echo off the land, against how loud it was made: 0 for all
    /// but the loud sounds (`echo::level`).
    echo: f32,
    /// How many voices must be left free for it to start: a quiet sound (a step, a gun worked)
    /// gives way to everything else.
    spare: usize,
}

impl Voice {
    /// Places it again for the head at `ear`: how loud in each ear and how dull.
    fn place(&mut self, ear: &Ear) {
        let Some(from) = self.from else { return };
        match placed(ear, from, self.reach) {
            Some(heard) => {
                self.aim = heard.gain.map(|gain| gain * self.level);
                self.pole = pole(heard.cut.min(20_000.0));
            }
            None => self.aim = [0.0; 2],
        }
    }
}

/// What the game tells the mixer.
enum Message {
    /// A sound starts.
    Start(Voice),
    /// The head is here now.
    Ear(Ear),
    /// A vehicle's sound starts running, and how it runs now; it fades out once stopped.
    Run(Box<Running>),
    Tune(u32, Tune),
    Stop(u32),
    /// What the world outside is heard through now.
    Muffle(Muffle),
    /// A sound that lasts while its source does starts, or is told how it sounds now; or is let go.
    Hold(u32, crate::flights::Kind, crate::flights::Told),
    Release(u32),
    /// What the ambience's beds should be now.
    Ambience(crate::ambience::Told),
}

/// How many held sounds (`crate::flights`) the mixer makes at once, fading ones too.
const HELD: usize = 16;

/// How loud a running sound is in each ear for the head at `ear`, and the cut-off of its low-pass, Hz.
fn heard_running(ear: &Ear, at: Option<[f64; 3]>) -> ([f32; 2], f32) {
    match at {
        None => ([1.0; 2], 20_000.0),
        Some(at) => placed(ear, at, HEARING).map_or(([0.0; 2], 20_000.0), |heard| (heard.gain, heard.cut)),
    }
}

/// The mix above `KNEE` bent over, so that it nears 1 and never passes it.
fn limit(x: f32) -> f32 {
    let size = x.abs();
    if size <= KNEE { x } else { (KNEE + (1.0 - KNEE) * ((size - KNEE) / (1.0 - KNEE)).tanh()).copysign(x) }
}

/// What adds the voices up, on the audio thread.
pub struct Mixer {
    voices: Vec<Voice>,
    /// Boxed, so a voice passes between the threads as a pointer, never copied or made anew here.
    #[allow(clippy::vec_box)]
    running: Vec<Box<Running>>,
    incoming: Receiver<Message>,
    /// Where a vehicle's voice goes back to the game once it is over, to be let go there.
    spent: SyncSender<Box<Running>>,
    ear: Ear,
    /// The loudest sample since it was last read, as an `f32`'s bits.
    peak: Arc<AtomicU32>,
    /// Whether it is hushed ([`Sound::hush`]).
    hushed: Arc<AtomicBool>,
    /// What is heard from the world outside, before it is dulled into the mix.
    world: Vec<f32>,
    muffle: Dulling,
    /// The sounds held while their sources last: things in flight and sirens.
    held: Vec<crate::flights::Held>,
    /// What the loud sounds send to the echo, one sample a frame, and the echo.
    sent: Vec<f32>,
    echo: crate::echo::Echo,
    /// The ambience's beds: wind, leaves, water and crickets.
    beds: crate::ambience::Beds,
    /// Others' voices on the voice channel (`crate::voice`).
    heard: Arc<crate::voice::Heard>,
}

impl Mixer {
    /// Fills `out`, left and right in turn, with the next of the mix: silence while it is hushed,
    /// and what was playing when it was hushed is dropped.
    pub fn fill(&mut self, out: &mut [f32]) {
        if self.hushed.load(Ordering::Relaxed) {
            self.voices.clear();
            self.held.clear();
            for running in self.running.drain(..) {
                let _ = self.spent.try_send(running);
            }
            loop {
                match self.incoming.try_recv() {
                    Ok(Message::Ear(ear)) => self.ear = ear,
                    Ok(Message::Muffle(muffle)) => self.muffle.aim = muffle.dulls(),
                    Ok(Message::Ambience(told)) => self.beds.tell(told),
                    Ok(Message::Run(running)) => {
                        let _ = self.spent.try_send(running);
                    }
                    Ok(_) => {}
                    Err(_) => break,
                }
            }
            self.muffle.held = [[0.0; 2]; 2];
            self.echo.clear();
            out.fill(0.0);
            return;
        }
        loop {
            match self.incoming.try_recv() {
                Ok(Message::Start(voice)) if self.voices.len() + voice.spare < VOICES => self.voices.push(voice),
                Ok(Message::Start(_)) => {}
                Ok(Message::Ear(ear)) => self.ear = ear,
                Ok(Message::Run(mut running)) => {
                    // One already running under the id is let go: the new one takes its place.
                    if let Some(at) = self.running.iter().position(|old| old.id == running.id) {
                        let _ = self.spent.try_send(self.running.swap_remove(at));
                    }
                    if self.running.len() < RUNNING * 2 {
                        let (gain, cut) = heard_running(&self.ear, running.told.at);
                        (running.gain, running.aim, running.cut) = (gain, gain, cut);
                        self.running.push(running);
                    } else {
                        let _ = self.spent.try_send(running);
                    }
                }
                Ok(Message::Tune(id, tune)) => {
                    if let Some(running) = self.running.iter_mut().find(|running| running.id == id && running.fading.is_none()) {
                        running.told = tune;
                    }
                }
                Ok(Message::Stop(id)) => {
                    for running in self.running.iter_mut().filter(|running| running.id == id && running.fading.is_none()) {
                        running.fading = Some(1.0);
                    }
                }
                Ok(Message::Muffle(muffle)) => self.muffle.aim = muffle.dulls(),
                Ok(Message::Hold(id, kind, told)) => {
                    if let Some(held) = self.held.iter_mut().find(|held| held.id == id && held.fading.is_none()) {
                        held.told = told;
                    } else if self.held.len() < HELD {
                        self.held.push(crate::flights::Held::new(id, kind, told, &self.ear));
                    }
                }
                Ok(Message::Release(id)) => {
                    for held in self.held.iter_mut().filter(|held| held.id == id && held.fading.is_none()) {
                        held.fading = Some(0.0);
                    }
                }
                Ok(Message::Ambience(told)) => self.beds.tell(told),
                Err(TryRecvError::Empty | TryRecvError::Disconnected) => break,
            }
        }
        out.fill(0.0);
        // Grows to the longest block asked for once, and is not made again.
        self.world.resize(out.len(), 0.0);
        let world = &mut self.world[..out.len()];
        world.fill(0.0);
        self.sent.resize(out.len() / 2, 0.0);
        let sent = &mut self.sent[..out.len() / 2];
        sent.fill(0.0);
        let glide = 1.0 - (-1.0 / (0.005 * RATE as f32)).exp();
        for voice in &mut self.voices {
            voice.place(&self.ear);
            let last = voice.samples.len().saturating_sub(1) as f64;
            let into: &mut [f32] = if voice.from.is_some() { &mut *world } else { &mut *out };
            for (frame, send) in into.chunks_exact_mut(2).zip(sent.iter_mut()) {
                for (ear, sample) in frame.iter_mut().enumerate() {
                    let at = voice.at[ear];
                    voice.at[ear] += voice.step;
                    voice.gain[ear] += (voice.aim[ear] - voice.gain[ear]) * glide;
                    if at < 0.0 || at >= last {
                        continue;
                    }
                    let (whole, part) = (at as usize, at.fract() as f32);
                    let raw = voice.samples[whole] * (1.0 - part) + voice.samples[whole + 1] * part;
                    voice.held[ear] += voice.pole * (raw - voice.held[ear]);
                    *sample += voice.held[ear] * voice.gain[ear];
                    // The echo is sent the sound as the air has dulled it, before the ears place it.
                    if ear == 0 {
                        *send += voice.held[0] * voice.level * voice.echo;
                    }
                }
            }
        }
        self.voices.retain(|voice| voice.at.iter().any(|&at| at < voice.samples.len().saturating_sub(1) as f64));
        for running in &mut self.running {
            (running.aim, running.cut) = heard_running(&self.ear, running.told.at);
            running.add(if running.told.at.is_some() { &mut *world } else { &mut *out });
        }
        for held in &mut self.held {
            held.add(&self.ear, world);
        }
        self.held.retain(|held| !held.done());
        self.echo.add(sent, world);
        self.beds.add(world);
        self.muffle.add(world, out);
        // Voices on the channel are in one's own head, never dulled, as the browser plays them.
        self.heard.add(out, VOICE_LEVEL);
        let mut at = 0;
        while at < self.running.len() {
            if self.running[at].done() {
                let _ = self.spent.try_send(self.running.swap_remove(at));
            } else {
                at += 1;
            }
        }
        let mut peak = f32::from_bits(self.peak.load(Ordering::Relaxed));
        for sample in out.iter_mut() {
            *sample = limit(*sample * MASTER);
            peak = peak.max(sample.abs());
        }
        self.peak.store(peak.to_bits(), Ordering::Relaxed);
    }
}

/// Where the listener's head is, metres, and the unit vectors to its right and ahead of it.
#[derive(Clone, Copy, Debug)]
pub struct Ear {
    pub position: [f64; 3],
    pub right: [f32; 3],
    pub ahead: [f32; 3],
}

/// How a sound from a place is heard.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed {
    /// How loud it is in the left and the right ear.
    pub gain: [f32; 2],
    /// How long after it is made it reaches each ear, seconds.
    pub late: [f32; 2],
    /// The cut-off of the low-pass the air and the head leave it, Hz.
    pub cut: f32,
}

/// The highs air leaves of a sound from `distance` metres off: the cut-off of its low-pass, Hz.
fn air_cut(distance: f32) -> f32 {
    (18_000.0 / (1.0 + distance / 50.0)).max(350.0)
}

/// How a sound made at `at` is heard by `ear`, or nothing beyond `reach` metres. A `loud` one (a
/// gun, a blast) carries much further than the rest.
pub fn placed(ear: &Ear, at: [f64; 3], reach: f32) -> Option<Placed> {
    placed_as(ear, at, reach, reach > HEARING)
}

/// As `placed`, falling away as a `loud` sound does or as the rest do whatever its reach.
pub fn placed_as(ear: &Ear, at: [f64; 3], reach: f32, loud: bool) -> Option<Placed> {
    let to: [f32; 3] = std::array::from_fn(|k| (at[k] - ear.position[k]) as f32);
    let distance = to.iter().map(|c| c * c).sum::<f32>().sqrt();
    if distance > reach {
        return None;
    }
    // The browser's two panners: a loud sound halves each time its distance doubles past 12 m,
    // the rest fall away faster from 8 m and no further after 250 m.
    let level = if loud { 12.0 / distance.max(12.0) } else { 8.0 / (8.0 + 1.6 * (distance.clamp(8.0, 250.0) - 8.0)) };
    let along = |axis: [f32; 3]| if distance > 1e-4 { (0..3).map(|k| to[k] * axis[k]).sum::<f32>() / distance } else { 0.0 };
    let side = along(ear.right) * (distance / BESIDE).min(1.0);
    let behind = (-along(ear.ahead)).max(0.0);
    // Equal power: as loud in all whichever way it lies.
    let turn = (side + 1.0) * std::f32::consts::FRAC_PI_4;
    let flight = distance / SPEED_OF_SOUND;
    Some(Placed { gain: [level * turn.cos(), level * turn.sin()].map(|g| g * std::f32::consts::SQRT_2), late: [flight + EAR_LAG * side.max(0.0), flight + EAR_LAG * (-side).max(0.0)], cut: air_cut(distance) * (1.0 - (1.0 - BEHIND) * behind) })
}

/// How much of the way to each new sample a one-pole low-pass at `hz` goes.
fn pole(hz: f32) -> f32 {
    1.0 - (-std::f32::consts::TAU * hz / RATE as f32).exp()
}

/// What a filter of a synthesised sound lets through.
#[derive(Clone, Copy)]
enum Pass {
    Low,
    High,
    Band,
}

/// The shape of a tone.
#[derive(Clone, Copy)]
enum Wave {
    Sine,
    Square,
    Saw,
    Triangle,
}

/// A sound being made, at `RATE`, and the chance its noise draws from.
struct Synth {
    samples: Vec<f32>,
    seed: u32,
}

impl Synth {
    fn new(seconds: f32) -> Self {
        Self::seeded(seconds, 0)
    }

    /// As `new`, its chance drawn from `seed`: each variation of a sound made from it differs.
    fn seeded(seconds: f32, seed: u32) -> Self {
        Self { samples: vec![0.0; (seconds * RATE as f32) as usize], seed: 0x9e37_79b9 ^ seed.wrapping_mul(0x85eb_ca6b) }
    }

    /// The next of the chance, 0 to 1.
    fn chance(&mut self) -> f32 {
        self.noise() * 0.5 + 0.5
    }

    /// A share to vary a pitch, a length or a level by, 0.85 to 1.15, so no two steps are the same.
    fn jitter(&mut self) -> f32 {
        0.85 + self.chance() * 0.3
    }

    /// The next of the noise, -1 to 1.
    fn noise(&mut self) -> f32 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        self.seed as f32 / u32::MAX as f32 * 2.0 - 1.0
    }

    /// How loud a burst or a ping is `t` seconds into its `length`: up to `level` in 4 ms, then
    /// dying away.
    fn swell(t: f32, length: f32, level: f32) -> f32 {
        const ATTACK: f32 = 0.004;
        if t < ATTACK { level * t / ATTACK } else { level * (1e-4 / level).powf(((t - ATTACK) / (length - ATTACK)).min(1.0)) }
    }

    /// A burst of filtered noise that sweeps from `from` to `to` Hz and dies away over `length`
    /// seconds, starting `delay` seconds in (the browser's `burst`).
    fn burst(&mut self, pass: Pass, from: f32, to: f32, length: f32, level: f32, delay: f32) {
        let first = (delay * RATE as f32) as usize;
        let (mut x1, mut x2, mut y1, mut y2) = (0.0f32, 0.0, 0.0, 0.0);
        let (mut b, mut a) = ([0.0f32; 3], [0.0f32; 2]);
        for i in 0..(length * RATE as f32) as usize {
            let t = i as f32 / RATE as f32;
            // The filter is set afresh every third of a millisecond as it sweeps.
            if i % 16 == 0 {
                let hz = (from * (to.max(20.0) / from).powf(t / length)).min(RATE as f32 * 0.45);
                let w = std::f32::consts::TAU * hz / RATE as f32;
                let (sin, cos) = w.sin_cos();
                let alpha = sin / 2.0;
                let a0 = 1.0 + alpha;
                b = match pass {
                    Pass::Low => [(1.0 - cos) / 2.0, 1.0 - cos, (1.0 - cos) / 2.0],
                    Pass::High => [(1.0 + cos) / 2.0, -(1.0 + cos), (1.0 + cos) / 2.0],
                    Pass::Band => [alpha, 0.0, -alpha],
                }
                .map(|c| c / a0);
                a = [-2.0 * cos / a0, (1.0 - alpha) / a0];
            }
            let x = self.noise();
            let y = b[0] * x + b[1] * x1 + b[2] * x2 - a[0] * y1 - a[1] * y2;
            (x2, x1, y2, y1) = (x1, x, y1, y);
            if let Some(sample) = self.samples.get_mut(first + i) {
                *sample += y * Self::swell(t, length, level);
            }
        }
    }

    /// A tone that glides from `from` to `to` Hz and dies away over `length` seconds, starting
    /// `delay` seconds in (the browser's `ping`).
    fn ping(&mut self, wave: Wave, from: f32, to: f32, length: f32, level: f32, delay: f32) {
        let first = (delay * RATE as f32) as usize;
        let mut phase = 0.0f32;
        for i in 0..(length * RATE as f32) as usize {
            let t = i as f32 / RATE as f32;
            phase = (phase + from * (to.max(20.0) / from).powf(t / length) / RATE as f32).fract();
            if let Some(sample) = self.samples.get_mut(first + i) {
                *sample += Self::wave(wave, phase) * Self::swell(t, length, level);
            }
        }
    }

    /// A note (the browser ambience's `note`): a `wave` gliding from `from` to `to` Hz over `length`
    /// seconds, rising to `level` over `attack` and falling away, both as the browser's exponential
    /// ramps do, starting `delay` seconds in.
    #[allow(clippy::too_many_arguments)]
    fn note(&mut self, wave: Wave, from: f32, to: f32, length: f32, level: f32, delay: f32, attack: f32) {
        const FLOOR: f32 = 1e-4;
        let first = (delay * RATE as f32) as usize;
        let mut phase = 0.0f32;
        for i in 0..(length * RATE as f32) as usize {
            let t = i as f32 / RATE as f32;
            phase = (phase + from * (to.max(20.0) / from).powf(t / length) / RATE as f32).fract();
            let gain = if t < attack { FLOOR * (level / FLOOR).powf(t / attack) } else { level * (FLOOR / level).powf((t - attack) / (length - attack)) };
            if let Some(sample) = self.samples.get_mut(first + i) {
                *sample += Self::wave(wave, phase) * gain;
            }
        }
    }

    /// One of `wave` at `phase` through its cycle, 0 to 1.
    fn wave(wave: Wave, phase: f32) -> f32 {
        match wave {
            Wave::Sine => (phase * std::f32::consts::TAU).sin(),
            Wave::Square => if phase < 0.5 { 1.0 } else { -1.0 },
            Wave::Saw => phase * 2.0 - 1.0,
            Wave::Triangle => 1.0 - 4.0 * (phase - 0.5).abs(),
        }
    }

    /// Everything made so far through a filter that lets `pass` through at `hz`, with a Q of `q`;
    /// a band-pass lets its middle through whole.
    fn filtered(mut self, pass: Pass, hz: f32, q: f32) -> Self {
        let (mut svf, f) = (crate::hum::Svf::default(), crate::hum::tuning(hz, RATE as f32));
        for sample in &mut self.samples {
            let (low, band, high) = svf.run(*sample, f, 1.0 / q);
            *sample = match pass {
                Pass::Low => low,
                Pass::Band => band / q,
                Pass::High => high,
            };
        }
        self
    }

    fn clip(self) -> Clip {
        Clip { samples: self.samples.into(), rate: RATE }
    }

    /// As `clip`, without the silence at its end.
    fn trimmed(mut self) -> Clip {
        let end = self.samples.iter().rposition(|&sample| sample.abs() > 1e-5).map_or(0, |last| last + 1);
        self.samples.truncate(end.max(1));
        self.clip()
    }
}

/// How many ways each call of the ambience is made: one is drawn at chance each time.
const BIRDS: u32 = 8;
const GULLS: u32 = 4;
const OWLS: u32 = 3;

/// The ambience's calls, each made a few ways (the browser's `bird`, `gull` and `owl`, made anew
/// at chance each time): a songbird's falling trill ending in a flourish, its two-note whistle again
/// and again, or its warble; a gull's few harsh falling cries; and a tawny owl's long "hoo", a
/// pause, a short "hu" and a long wavering "hoooo".
fn calls() -> Vec<(&'static str, Clip)> {
    use crate::ambience::Call;
    let mut made = Vec::new();
    for way in 0..BIRDS {
        let mut bird = Synth::seeded(2.4, 200 + way);
        let level = 0.05 + bird.chance() * 0.05;
        // The browser's songs come four times in ten a trill, three and a half a whistle and the rest a warble.
        match way * 20 / BIRDS {
            0..8 => {
                let mut f = 3800.0 + bird.chance() * 1800.0;
                let notes = 6 + (bird.chance() * 7.0) as usize;
                for i in 0..notes {
                    bird.note(Wave::Sine, f * 1.06, f, 0.055, level, i as f32 * 0.075, 0.008);
                    f *= 0.965;
                }
                let end = notes as f32 * 0.075;
                bird.note(Wave::Sine, f * 1.1, f * 1.45, 0.12, level * 1.2, end, 0.008);
                bird.note(Wave::Sine, f * 1.5, f * 0.9, 0.09, level, end + 0.13, 0.008);
            }
            8..15 => {
                let high = 4800.0 + bird.chance() * 900.0;
                let low = high * (0.66 + bird.chance() * 0.1);
                for i in 0..2 + (bird.chance() * 3.0) as usize {
                    let at = i as f32 * 0.36;
                    bird.note(Wave::Sine, high, high * 0.97, 0.13, level, at, 0.008);
                    bird.note(Wave::Sine, low * 1.02, low, 0.14, level * 0.9, at + 0.17, 0.008);
                }
            }
            _ => {
                let mut at = 0.0;
                for _ in 0..8 + (bird.chance() * 9.0) as usize {
                    let length = 0.04 + bird.chance() * 0.06;
                    let from = 2200.0 + bird.chance() * 4300.0;
                    let (to, loud) = (from * (0.8 + bird.chance() * 0.45), level * (0.6 + bird.chance() * 0.5));
                    bird.note(Wave::Sine, from, to, length, loud, at, 0.008);
                    at += length + bird.chance() * 0.03;
                }
            }
        }
        made.push((Call::Bird.name(), bird.trimmed()));
    }
    for way in 0..GULLS {
        let mut gull = Synth::seeded(1.7, 300 + way);
        let pitch = 1200.0 + gull.chance() * 300.0;
        for i in 0..2 + (gull.chance() * 3.0) as usize {
            gull.note(Wave::Saw, pitch * 1.05, pitch * 0.7, 0.32, 0.12, i as f32 * 0.42, 0.03);
        }
        made.push((Call::Gull.name(), gull.filtered(Pass::Band, 1500.0, 2.0).trimmed()));
    }
    for way in 0..OWLS {
        let mut owl = Synth::seeded(3.0, 400 + way);
        let pitch = 380.0 + owl.chance() * 60.0;
        owl.note(Wave::Triangle, pitch, pitch * 0.95, 0.45, 0.16, 0.0, 0.08);
        owl.note(Wave::Triangle, pitch * 1.05, pitch, 0.16, 0.1, 1.4, 0.03);
        // The long "hoooo", its pitch wavering nine times a second by 14 Hz.
        let (start, mut phase) = ((1.7 * RATE as f32) as usize, 0.0f32);
        for i in 0..(1.1 * RATE as f32) as usize {
            let t = i as f32 / RATE as f32;
            phase = (phase + (pitch * 0.98 + 14.0 * (std::f32::consts::TAU * 9.0 * t).sin()) / RATE as f32).fract();
            let gain = if t < 0.12 { 1e-4 * (0.14f32 / 1e-4).powf(t / 0.12) } else { 0.14 * (1e-4f32 / 0.14).powf((t - 0.12) / (1.1 - 0.12)) };
            if let Some(sample) = owl.samples.get_mut(start + i) {
                *sample += Synth::wave(Wave::Triangle, phase) * gain;
            }
        }
        made.push((Call::Owl.name(), owl.filtered(Pass::Low, 900.0, std::f32::consts::FRAC_1_SQRT_2).trimmed()));
    }
    made
}

/// The sounds the browser makes without a recording, by name: a hit landed (`hit`), one that
/// killed (`kill`), harm taken at its hardest (`hurt`), a shotgun, a tree struck, splitting and
/// landing at their loudest (`tree_hit`, `tree_crack` and `tree_thud`), and something heavy landing
/// at its loudest (`thud`, the browser's `VehicleSounds.thud`).
fn synthesised() -> Vec<(&'static str, Clip)> {
    let mut hit = Synth::new(0.1);
    hit.ping(Wave::Square, 1900.0, 1500.0, 0.05, 0.16, 0.0);
    hit.burst(Pass::High, 3500.0, 2500.0, 0.04, 0.18, 0.0);
    let mut kill = Synth::new(0.35);
    kill.ping(Wave::Square, 1900.0, 1500.0, 0.05, 0.16, 0.0);
    kill.burst(Pass::High, 3500.0, 2500.0, 0.04, 0.18, 0.0);
    kill.ping(Wave::Sine, 160.0, 60.0, 0.28, 0.6, 0.03);
    kill.ping(Wave::Square, 1300.0, 1000.0, 0.08, 0.14, 0.07);
    let mut hurt = Synth::new(0.25);
    hurt.ping(Wave::Sine, 130.0, 50.0, 0.22, 0.8, 0.0);
    hurt.burst(Pass::Low, 1100.0, 250.0, 0.16, 0.55, 0.0);
    let mut shotgun = Synth::new(0.3);
    shotgun.burst(Pass::Low, 2200.0, 200.0, 0.28, 0.9, 0.0);
    shotgun.burst(Pass::Low, 3200.0, 300.0, 0.14, 0.7, 0.0);
    shotgun.ping(Wave::Sine, 140.0, 50.0, 0.08, 0.5, 0.0);
    let mut tree_hit = Synth::new(0.55);
    tree_hit.ping(Wave::Sine, 140.0, 50.0, 0.25, 0.9, 0.0);
    tree_hit.burst(Pass::Low, 900.0, 200.0, 0.22, 0.8, 0.0);
    tree_hit.burst(Pass::High, 3000.0, 2000.0, 0.5, 0.2, 0.03);
    let mut tree_crack = Synth::new(0.5);
    tree_crack.burst(Pass::Band, 1800.0, 500.0, 0.35, 0.8, 0.0);
    tree_crack.ping(Wave::Square, 320.0, 90.0, 0.15, 0.3, 0.0);
    // The browser's four splinters fall at chance; here at fixed moments, the same each time.
    for (i, (hz, late)) in [(900.0, 0.02), (1250.0, 0.04), (700.0, 0.03), (1450.0, 0.01)].into_iter().enumerate() {
        tree_crack.ping(Wave::Square, hz, 200.0, 0.05, 0.15, i as f32 * 0.07 + late);
    }
    let mut tree_thud = Synth::new(0.7);
    tree_thud.ping(Wave::Sine, 90.0, 35.0, 0.35, 0.9, 0.0);
    tree_thud.burst(Pass::Low, 700.0, 150.0, 0.3, 0.6, 0.0);
    tree_thud.burst(Pass::High, 3500.0, 2500.0, 0.6, 0.15, 0.05);
    let mut thud = Synth::new(0.4);
    thud.ping(Wave::Sine, 110.0, 45.0, 0.2, 0.7, 0.0);
    thud.burst(Pass::Low, 500.0, 120.0, 0.18, 0.5, 0.0);
    let mut made = vec![("hit", hit.clip()), ("kill", kill.clip()), ("hurt", hurt.clip()), ("shotgun", shotgun.clip()), ("tree_hit", tree_hit.clip()), ("tree_crack", tree_crack.clip()), ("tree_thud", tree_thud.clip()), ("thud", thud.clip())];
    made.extend(machines());
    made.extend(steps());
    made.extend(calls());
    made.extend(crate::handling::Handling::ALL.into_iter().map(|sound| (sound.name(), handling(sound).clip())));
    made
}

/// How many ways each footing's step is made: one is drawn at chance each time.
const STEP_WAYS: u32 = 4;

/// A foot coming down at its loudest, each footing a few ways (the browser's `step`, which is made
/// anew each time at chance): the heel's thump and what it lands on, a scuff on tarmac, gravel's
/// crunch, snow's squeak, a squelch, a splash, a hollow floor; and the kit rattling on a sprint
/// (`step_kit`). How hard the foot came down is how loud it is played.
fn steps() -> Vec<(&'static str, Clip)> {
    use crate::revs::Ground;
    use crate::steps::Footing;
    let footings = [Ground::Tarmac, Ground::Gravel, Ground::Grass, Ground::Sand, Ground::Mud, Ground::Snow, Ground::Ice, Ground::Water].map(Footing::Ground).into_iter().chain([Footing::Floor]);
    let mut made = Vec::new();
    for (k, footing) in footings.enumerate() {
        for way in 0..STEP_WAYS {
            let mut step = Synth::seeded(0.25, k as u32 * STEP_WAYS + way + 1);
            let burst = |step: &mut Synth, pass: Pass, from: f32, to: f32, length: f32, gain: f32, delay: f32| {
                let (from, length, gain) = (from * step.jitter(), length * step.jitter(), gain * step.jitter());
                step.burst(pass, from, to, length, gain, delay);
            };
            // The heel.
            if !matches!(footing, Footing::Ground(Ground::Water | Ground::Snow)) {
                burst(&mut step, Pass::Low, 420.0, 110.0, 0.06, 0.7, 0.0);
            }
            let crunch = |step: &mut Synth, hz: f32, count: usize, spread: f32, gain: f32| {
                for _ in 0..count {
                    let late = step.chance() * spread;
                    let (from, length, level) = (hz * step.jitter(), 0.014 * step.jitter(), gain * step.jitter());
                    step.burst(Pass::Band, from, hz * 0.7, length, level, late);
                }
            };
            match footing {
                Footing::Ground(Ground::Tarmac) => burst(&mut step, Pass::Band, 2600.0, 1800.0, 0.035, 0.35, 0.0),
                Footing::Ground(Ground::Gravel) => crunch(&mut step, 3000.0, 5, 0.09, 0.45),
                Footing::Ground(Ground::Grass) => burst(&mut step, Pass::High, 3200.0, 2200.0, 0.09, 0.18, 0.0),
                Footing::Ground(Ground::Sand) => burst(&mut step, Pass::High, 4200.0, 3000.0, 0.07, 0.25, 0.0),
                Footing::Ground(Ground::Mud) => {
                    burst(&mut step, Pass::Low, 750.0, 200.0, 0.14, 0.6, 0.0);
                    let from = 200.0 * step.jitter();
                    step.ping(Wave::Sine, from, 90.0, 0.07, 0.25, 0.03);
                }
                Footing::Ground(Ground::Snow) => {
                    burst(&mut step, Pass::Low, 300.0, 120.0, 0.08, 0.5, 0.0);
                    crunch(&mut step, 1400.0, 6, 0.12, 0.4);
                }
                Footing::Ground(Ground::Ice) => {
                    let from = 2100.0 * step.jitter();
                    step.ping(Wave::Triangle, from, 1700.0, 0.03, 0.12, 0.0);
                }
                Footing::Ground(Ground::Water) | Footing::Wade => {
                    burst(&mut step, Pass::Band, 950.0, 380.0, 0.24, 0.8, 0.0);
                    burst(&mut step, Pass::High, 3200.0, 2400.0, 0.16, 0.25, 0.02);
                }
                Footing::Floor => {
                    let from = 150.0 * step.jitter();
                    step.ping(Wave::Sine, from, 105.0, 0.09, 0.45, 0.0);
                    burst(&mut step, Pass::Band, 850.0, 600.0, 0.04, 0.35, 0.0);
                }
            }
            made.push((footing.name(), step.clip()));
        }
    }
    for way in 0..STEP_WAYS {
        let mut kit = Synth::seeded(0.06, 100 + way);
        let (from, length, level) = (5200.0 * kit.jitter(), 0.025 * kit.jitter(), 0.12 * kit.jitter());
        kit.burst(Pass::Band, from, 4200.0, length, level, 0.0);
        made.push(("step_kit", kit.clip()));
    }
    made
}

/// A gun being worked (the browser's `handling`): the dry clicks and clacks of metal on metal and
/// polymer, quiet and short.
fn handling(sound: crate::handling::Handling) -> Synth {
    use crate::handling::Handling;
    let mut made = Synth::new(0.3);
    match sound {
        Handling::MagOut => {
            made.ping(Wave::Square, 950.0, 620.0, 0.03, 0.05, 0.0);
            made.burst(Pass::Band, 2600.0, 1400.0, 0.09, 0.22, 0.0);
        }
        Handling::MagIn => {
            made.burst(Pass::Low, 2400.0, 700.0, 0.05, 0.35, 0.0);
            made.ping(Wave::Square, 640.0, 420.0, 0.035, 0.07, 0.0);
            made.burst(Pass::High, 4200.0, 2600.0, 0.03, 0.12, 0.06);
        }
        Handling::Rack => {
            made.burst(Pass::High, 3600.0, 1500.0, 0.1, 0.22, 0.0);
            made.ping(Wave::Square, 1250.0, 900.0, 0.02, 0.05, 0.0);
        }
        Handling::Release => {
            made.burst(Pass::Low, 2800.0, 600.0, 0.06, 0.4, 0.0);
            made.ping(Wave::Sine, 320.0, 150.0, 0.05, 0.25, 0.0);
        }
        Handling::Shell => {
            made.ping(Wave::Triangle, 1500.0, 1000.0, 0.025, 0.08, 0.0);
            made.burst(Pass::High, 4000.0, 2500.0, 0.035, 0.12, 0.0);
        }
        Handling::Pump => {
            made.burst(Pass::Band, 1800.0, 900.0, 0.07, 0.3, 0.0);
            made.ping(Wave::Square, 700.0, 500.0, 0.03, 0.06, 0.0);
        }
        Handling::CylinderOut | Handling::CylinderIn => {
            made.ping(Wave::Square, if sound == Handling::CylinderIn { 1100.0 } else { 900.0 }, 700.0, 0.03, 0.06, 0.0);
            made.burst(Pass::High, 3800.0, 2200.0, 0.05, 0.18, 0.0);
        }
        Handling::Dry => {
            made.ping(Wave::Square, 1800.0, 1400.0, 0.015, 0.06, 0.0);
            made.burst(Pass::High, 5200.0, 3500.0, 0.02, 0.12, 0.0);
        }
    }
    made
}

/// The browser's synthesised sounds of guns and machines: an Ion's or an Anvil's blaster bolt
/// (`blaster`), a walker's laser (`laser`), a rocket's motor lighting, a bomb let go and a grenade
/// thrown (`launch_*`), the snap of a round going by (`crack`), a round glancing off armour
/// (`ricochet`), one punching through it, a bullet or a shell (`pierce`, `pierce_big`), a turret
/// torn off its ring (`turret_off`), a door closing (`door`), and a collision that bumps, crunches
/// or smashes (`crash_*`, the browser's `crash` at each of its three sizes).
fn machines() -> Vec<(&'static str, Clip)> {
    let mut blaster = Synth::new(0.25);
    blaster.ping(Wave::Saw, 1900.0, 170.0, 0.2, 0.5, 0.0);
    blaster.ping(Wave::Square, 950.0, 95.0, 0.22, 0.25, 0.008);
    blaster.ping(Wave::Sine, 3800.0, 600.0, 0.08, 0.3, 0.0);
    blaster.burst(Pass::High, 5000.0, 3000.0, 0.03, 0.45, 0.0);
    blaster.ping(Wave::Sine, 110.0, 55.0, 0.18, 0.5, 0.0);
    let mut laser = Synth::new(0.33);
    laser.ping(Wave::Saw, 2600.0, 260.0, 0.22, 0.4, 0.0);
    laser.ping(Wave::Square, 1300.0, 140.0, 0.26, 0.3, 0.005);
    laser.ping(Wave::Sine, 5200.0, 900.0, 0.1, 0.25, 0.0);
    laser.burst(Pass::High, 4000.0, 2000.0, 0.05, 0.3, 0.0);
    laser.ping(Wave::Sine, 120.0, 50.0, 0.3, 0.5, 0.02);
    let mut rocket = Synth::new(0.45);
    rocket.burst(Pass::Band, 500.0, 2600.0, 0.45, 0.6, 0.0);
    rocket.burst(Pass::Low, 900.0, 150.0, 0.25, 0.5, 0.0);
    rocket.ping(Wave::Sine, 110.0, 45.0, 0.2, 0.45, 0.0);
    let mut bomb = Synth::new(0.15);
    bomb.ping(Wave::Square, 420.0, 300.0, 0.07, 0.18, 0.0);
    bomb.ping(Wave::Sine, 95.0, 45.0, 0.15, 0.35, 0.0);
    let mut grenade = Synth::new(0.26);
    grenade.ping(Wave::Triangle, 3200.0, 2600.0, 0.02, 0.12, 0.0);
    grenade.burst(Pass::Band, 1600.0, 600.0, 0.18, 0.2, 0.08);
    let mut crack = Synth::new(0.04);
    crack.burst(Pass::High, 5500.0, 3000.0, 0.035, 0.45, 0.0);
    let mut ricochet = Synth::new(0.5);
    ricochet.ping(Wave::Triangle, 2400.0, 1500.0, 0.5, 0.5, 0.0);
    ricochet.ping(Wave::Sine, 3700.0, 3000.0, 0.35, 0.3, 0.01);
    ricochet.burst(Pass::High, 3500.0, 2500.0, 0.12, 0.35, 0.0);
    let mut pierce = Synth::new(0.31);
    pierce.ping(Wave::Square, 1400.0, 700.0, 0.25, 0.15, 0.0);
    pierce.ping(Wave::Sine, 220.0, 120.0, 0.3, 0.15, 0.005);
    pierce.burst(Pass::Low, 3200.0, 900.0, 0.12, 0.3, 0.0);
    let mut pierce_big = Synth::new(0.61);
    pierce_big.ping(Wave::Square, 520.0, 180.0, 0.35, 0.35, 0.0);
    pierce_big.ping(Wave::Sine, 90.0, 40.0, 0.6, 0.4, 0.005);
    pierce_big.burst(Pass::Low, 1800.0, 300.0, 0.3, 0.6, 0.0);
    let mut turret_off = Synth::new(0.7);
    turret_off.ping(Wave::Sine, 70.0, 28.0, 0.7, 1.0, 0.0);
    turret_off.burst(Pass::Low, 900.0, 120.0, 0.5, 0.9, 0.0);
    turret_off.ping(Wave::Saw, 220.0, 90.0, 0.6, 0.3, 0.05);
    turret_off.ping(Wave::Square, 1300.0, 600.0, 0.2, 0.2, 0.03);
    let mut door = Synth::new(0.12);
    door.ping(Wave::Sine, 140.0, 60.0, 0.12, 0.5, 0.0);
    door.burst(Pass::Band, 1800.0, 900.0, 0.05, 0.3, 0.02);
    let mut made = vec![
        ("blaster", blaster.clip()),
        ("laser", laser.clip()),
        ("launch_rocket", rocket.clip()),
        ("launch_bomb", bomb.clip()),
        ("launch_grenade", grenade.clip()),
        ("crack", crack.clip()),
        ("ricochet", ricochet.clip()),
        ("pierce", pierce.clip()),
        ("pierce_big", pierce_big.clip()),
        ("turret_off", turret_off.clip()),
        ("door", door.clip()),
        ("heartbeat", heartbeat().clip()),
    ];
    for (size, name) in CRASHES.into_iter().enumerate() {
        let (level, length) = ([0.5, 0.8, 1.0][size], [0.16, 0.32, 0.6][size]);
        let mut crash = Synth::new(if size == 2 { 0.6 } else { length });
        crash.burst(Pass::Low, [1000.0, 1600.0, 2600.0][size], 200.0, length, level, 0.0);
        crash.ping(Wave::Sine, 120.0, 42.0, length * 0.8, level * 0.8, 0.0);
        if size >= 1 {
            crash.ping(Wave::Square, 190.0, 140.0, 0.2, 0.1 * level, 0.0);
            crash.ping(Wave::Square, 251.0, 170.0, 0.18, 0.08 * level, 0.02);
        }
        if size == 2 {
            crash.burst(Pass::High, 4500.0, 3000.0, 0.45, 0.3, 0.0);
            // The browser's five shards of glass ring at chance; here at fixed pitches and moments.
            for (hz, late) in [(3100.0, 0.05), (5900.0, 0.12), (4300.0, 0.19), (2700.0, 0.26), (6200.0, 0.31)] {
                crash.ping(Wave::Sine, hz, 2000.0, 0.09, 0.06, late);
            }
        }
        made.push((name, crash.clip()));
    }
    made
}

/// A heartbeat, heard from inside: a low lub and a softer dub a quarter of a second after it, each a
/// falling tone with a dull thump in it.
fn heartbeat() -> Synth {
    let mut beat = Synth::new(0.5);
    for (delay, from, level) in [(0.0, 95.0, 0.8), (0.26, 115.0, 0.55)] {
        beat.ping(Wave::Sine, from, from * 0.6, 0.14, level, delay);
        beat.burst(Pass::Low, 240.0, 70.0, 0.09, level * 0.5, delay);
    }
    beat
}

/// A splash this big round or bigger, metres, is a heavy one: a vehicle going in, a shell's column.
const SPLASH_BIG: f32 = 0.8;

/// A collision's sound at each of its sizes: a bump, a crunch, and a smash with glass in it.
const CRASHES: [&str; 3] = ["crash_bump", "crash_crunch", "crash_smash"];
/// How hard a collision is, by the speed it had just before, m/s: under the first a bump, under
/// the second a crunch, and above it a smash (the browser's `crashSize`).
const CRASH_SPEEDS: [f32; 2] = [8.0, 16.0];
/// How far apart a machine gun's rounds are heard, seconds.
const MG_SPACING: f32 = 1.0 / 12.0;

/// The sound in the file at `path` (AAC in an MP4), its channels added into one.
pub fn decode(path: &Path) -> anyhow::Result<Clip> {
    use symphonia::core::audio::SampleBuffer;
    use symphonia::core::codecs::{CODEC_TYPE_NULL, DecoderOptions};
    use symphonia::core::formats::FormatOptions;
    use symphonia::core::io::MediaSourceStream;
    use symphonia::core::meta::MetadataOptions;
    use symphonia::core::probe::Hint;

    let stream = MediaSourceStream::new(Box::new(std::fs::File::open(path)?), Default::default());
    let mut format = symphonia::default::get_probe().format(Hint::new().with_extension("m4a"), stream, &FormatOptions::default(), &MetadataOptions::default())?.format;
    let track = format.tracks().iter().find(|track| track.codec_params.codec != CODEC_TYPE_NULL).ok_or_else(|| anyhow::anyhow!("no sound in {}", path.display()))?;
    let (id, rate) = (track.id, track.codec_params.sample_rate.unwrap_or(RATE));
    let mut decoder = symphonia::default::get_codecs().make(&track.codec_params, &DecoderOptions::default())?;
    let mut samples = Vec::new();
    while let Ok(packet) = format.next_packet() {
        if packet.track_id() != id {
            continue;
        }
        let decoded = decoder.decode(&packet)?;
        let channels = decoded.spec().channels.count().max(1);
        let mut buffer = SampleBuffer::<f32>::new(decoded.capacity() as u64, *decoded.spec());
        buffer.copy_interleaved_ref(decoded);
        samples.extend(buffer.samples().chunks_exact(channels).map(|frame| frame.iter().sum::<f32>() / channels as f32));
    }
    anyhow::ensure!(!samples.is_empty(), "nothing decoded of {}", path.display());
    Ok(Clip { samples: samples.into(), rate })
}

/// Every variation of each sound, by its name.
type Bank = HashMap<&'static str, Vec<Clip>>;

/// What the listener hears. Sounds are started from the thread that draws.
pub struct Sound {
    /// The recordings come in from another thread as they are decoded.
    bank: Arc<Mutex<Bank>>,
    send: SyncSender<Message>,
    /// Vehicles' voices the mixer is done with, let go here.
    spent: Receiver<Box<Running>>,
    ear: Ear,
    /// The chance a variation and its pitch are drawn from.
    seed: u32,
    peak: Arc<AtomicU32>,
    hushed: Arc<AtomicBool>,
    /// How many sounds have been started.
    pub started: u32,
    /// Others' voices on the voice channel, for the voice chat to give and the mixer to add in.
    pub heard: Arc<crate::voice::Heard>,
    /// What the world outside was last said to be heard through.
    muffled: Muffle,
    /// Where a collapse was last heard, by `COLLAPSE_CELL` square, and until when none is heard there again.
    collapses: Vec<([i64; 2], std::time::Instant)>,
    #[cfg(target_os = "android")]
    _speakers: Option<ndk::audio::AudioStream>,
}

impl Sound {
    /// The sounds, with the recordings in `dir` read in the background, and the mixer that is to
    /// play them.
    pub fn new(dir: &Path) -> (Self, Mixer) {
        // A name made more than once is made that many ways.
        let mut made = Bank::new();
        for (name, clip) in synthesised() {
            made.entry(name).or_default().push(clip);
        }
        let bank: Arc<Mutex<Bank>> = Arc::new(Mutex::new(made));
        let (send, incoming) = sync_channel(VOICES * 2 + RUNNING * 8);
        let (giving_back, spent) = sync_channel(RUNNING * 4);
        let peak = Arc::new(AtomicU32::new(0));
        let hushed = Arc::new(AtomicBool::new(false));
        let heard = Arc::new(crate::voice::Heard::default());
        let (filling, dir) = (bank.clone(), dir.to_path_buf());
        std::thread::spawn(move || {
            let mut read = 0;
            for (name, count) in RECORDED {
                for n in 1..=count {
                    match decode(&dir.join(format!("{name}_{n}.m4a"))) {
                        Ok(clip) => {
                            filling.lock().unwrap().entry(name).or_default().push(clip);
                            read += 1;
                        }
                        Err(error) => log::warn!("sound: {name}_{n} is not heard: {error:#}"),
                    }
                }
            }
            log::info!("sound: {read} recordings read from {}", dir.display());
        });
        let ear = Ear { position: [0.0; 3], right: [1.0, 0.0, 0.0], ahead: [0.0, 0.0, -1.0] };
        (
            Self {
                bank,
                send,
                spent,
                ear,
                seed: 0x2545_f491,
                peak: peak.clone(),
                hushed: hushed.clone(),
                started: 0,
                heard: heard.clone(),
                muffled: Muffle::None,
                collapses: Vec::new(),
                #[cfg(target_os = "android")]
                _speakers: None,
            },
            Mixer {
                voices: Vec::with_capacity(VOICES),
                running: Vec::with_capacity(RUNNING * 2),
                incoming,
                spent: giving_back,
                ear,
                peak,
                hushed,
                world: Vec::with_capacity(4096),
                muffle: Dulling::new(),
                held: Vec::with_capacity(HELD),
                sent: Vec::with_capacity(2048),
                echo: crate::echo::Echo::new(),
                beds: crate::ambience::Beds::new(RATE),
                heard,
            },
        )
    }

    /// The sounds, playing through the headset's speakers.
    #[cfg(target_os = "android")]
    pub fn speaking(dir: &Path) -> Self {
        use ndk::audio::{AudioCallbackResult, AudioDirection, AudioFormat, AudioPerformanceMode, AudioStreamBuilder};
        let (mut sound, mut mixer) = Self::new(dir);
        let opened = AudioStreamBuilder::new().and_then(|builder| {
            builder
                .direction(AudioDirection::Output)
                .format(AudioFormat::PCM_Float)
                .channel_count(2)
                .sample_rate(RATE as i32)
                .performance_mode(AudioPerformanceMode::LowLatency)
                .data_callback(Box::new(move |_, data, frames| {
                    // The stream was asked for two floats a frame, and gives room for `frames` of them.
                    mixer.fill(unsafe { std::slice::from_raw_parts_mut(data.cast::<f32>(), frames as usize * 2) });
                    AudioCallbackResult::Continue
                }))
                .error_callback(Box::new(|_, error| log::warn!("sound: the speakers stopped: {error:?}")))
                .open_stream()
        });
        match opened.and_then(|stream| stream.request_start().map(|()| stream)) {
            Ok(stream) => {
                log::info!("sound: speaking at {} Hz, {} frames a burst", stream.sample_rate(), stream.frames_per_burst());
                sound._speakers = Some(stream);
            }
            Err(error) => log::warn!("sound: no speakers: {error:?}"),
        }
        sound
    }

    /// The sounds where there are no speakers to play them through (the Mac, which only checks
    /// that the app builds).
    #[cfg(not(target_os = "android"))]
    pub fn speaking(dir: &Path) -> Self {
        Self::new(dir).0
    }

    /// Where the listener's head is now: what is playing is placed round it again.
    pub fn listen(&mut self, ear: Ear) {
        self.ear = ear;
        let _ = self.send.try_send(Message::Ear(ear));
        while self.spent.try_recv().is_ok() {}
    }

    /// Holds sound `id` of `kind` as `told`, starting it if it is not yet heard.
    pub fn hold(&mut self, id: u32, kind: crate::flights::Kind, told: crate::flights::Told) {
        if !self.hushed.load(Ordering::Relaxed) {
            let _ = self.send.try_send(Message::Hold(id, kind, told));
        }
    }

    /// Lets held sound `id` fade away.
    pub fn release(&mut self, id: u32) {
        let _ = self.send.try_send(Message::Release(id));
    }

    /// Dulls the world outside for a listener in a closed cabin or under water, easing into it.
    pub fn muffle(&mut self, muffle: Muffle) {
        if muffle != self.muffled && self.send.try_send(Message::Muffle(muffle)).is_ok() {
            self.muffled = muffle;
        }
    }

    /// Where the listener's head was last told to be.
    pub fn ear(&self) -> Ear {
        self.ear
    }

    /// Starts vehicle `id`'s sound running, as `tune` says; one of its kind heard as `kind` says.
    pub fn run(&mut self, id: u32, kind: &crate::revs::KindSound, tune: Tune) {
        let mut running = Running::new(id, kind, RATE as f32);
        running.told = tune;
        let _ = self.send.try_send(Message::Run(running));
    }

    /// Tells vehicle `id`'s running sound how it runs now and where it is.
    pub fn tune(&mut self, id: u32, tune: Tune) {
        let _ = self.send.try_send(Message::Tune(id, tune));
    }

    /// Fades vehicle `id`'s sound out.
    pub fn stop(&mut self, id: u32) {
        let _ = self.send.try_send(Message::Stop(id));
    }

    /// Hushes every sound, those playing and those started meanwhile, while the headset is off the
    /// head, or lets them be heard again. The speakers are paused meanwhile.
    pub fn hush(&mut self, hushed: bool) {
        let changed = self.hushed.swap(hushed, Ordering::Relaxed) != hushed;
        #[cfg(target_os = "android")]
        if changed && let Some(speakers) = &self._speakers {
            let done = if hushed { speakers.request_pause() } else { speakers.request_start() };
            if let Err(error) = done {
                log::warn!("sound: the speakers could not be {}: {error:?}", if hushed { "paused" } else { "started again" });
            }
        }
        #[cfg(not(target_os = "android"))]
        let _ = changed;
    }

    /// The loudest the mix has been since this was last asked, 0 to 1.
    pub fn peak(&self) -> f32 {
        f32::from_bits(self.peak.swap(0, Ordering::Relaxed))
    }

    /// The next of the chance, 0 to 1.
    fn chance(&mut self) -> f32 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        self.seed as f32 / u32::MAX as f32
    }

    /// Plays a variation of `name` at `at` (nothing: in the listener's own head) at `level`,
    /// `rate` times as fast, if it is within `reach` metres. Returns whether there was one to play.
    fn play(&mut self, name: &str, at: Option<[f64; 3]>, level: f32, rate: f32, reach: f32) -> bool {
        self.play_after(name, at, level, rate, reach, 0.0)
    }

    /// As `play`, `delay` seconds from now.
    fn play_after(&mut self, name: &str, at: Option<[f64; 3]>, level: f32, rate: f32, reach: f32, delay: f32) -> bool {
        self.start(name, at, level, rate, reach, delay, 0)
    }

    /// As `play_after`, if `spare` voices are left free once it plays.
    #[allow(clippy::too_many_arguments)]
    fn start(&mut self, name: &str, at: Option<[f64; 3]>, level: f32, rate: f32, reach: f32, delay: f32, spare: usize) -> bool {
        if self.hushed.load(Ordering::Relaxed) {
            return true;
        }
        let pick = self.chance();
        let clip = match self.bank.lock().unwrap().get(name) {
            Some(clips) if !clips.is_empty() => clips[((pick * clips.len() as f32) as usize).min(clips.len() - 1)].clone(),
            _ => return false,
        };
        let heard = match at {
            Some(at) => match placed(&self.ear, at, reach) {
                Some(heard) => heard,
                None => return true,
            },
            None => Placed { gain: [1.0; 2], late: [0.0; 2], cut: 20_000.0 },
        };
        let step = f64::from(clip.rate) / f64::from(RATE) * f64::from(rate * (0.95 + self.chance() * 0.1));
        let gain = heard.gain.map(|gain| gain * level);
        // A loud sound, one heard past `HEARING`, is heard partly as its echo off the land.
        let echo = match at {
            Some(at) if reach > HEARING => {
                let distance = (0..3).map(|k| (at[k] - self.ear.position[k]).powi(2)).sum::<f64>().sqrt();
                crate::echo::level(distance as f32)
            }
            _ => 0.0,
        };
        let voice = Voice { samples: clip.samples, at: heard.late.map(|late| -f64::from((late + delay) * RATE as f32) * step), step, from: at, level, reach, gain, aim: gain, pole: pole(heard.cut.min(20_000.0)), held: [0.0; 2], echo, spare };
        if self.send.try_send(Message::Start(voice)).is_ok() {
            self.started += 1;
        }
        true
    }

    /// A gun holding `item` fired at `at`.
    pub fn gunshot(&mut self, at: [f64; 3], item: u8) {
        let (name, level) = match item {
            ITEM_REVOLVER | ITEM_FLARE => ("revolver", 0.85),
            ITEM_SNIPER | ITEM_CARL_GUSTAF | ITEM_AT_RIFLE => ("sniper", 1.0),
            ITEM_SHOTGUN => ("shotgun", 1.0),
            _ => ("rifle", 0.85),
        };
        self.play(name, Some(at), level, 1.0, GUN_REACH);
    }

    /// A round struck at `at`: earth if `soft`, or stone.
    pub fn impact(&mut self, at: [f64; 3], soft: bool) {
        self.play(if soft { "hit_dirt" } else { "hit_stone" }, Some(at), 0.5, 1.0, IMPACT_HEARING);
    }

    /// What `weapon` fired went off at `at`: a small blast, or an explosion (the browser's
    /// `BLAST_OF`).
    pub fn blast(&mut self, at: [f64; 3], weapon: u8) {
        if matches!(weapon, WEAPON_ROCKET | WEAPON_GRENADE | WEAPON_AP | WEAPON_BALL | WEAPON_DRONE | WEAPON_AUTOCANNON) {
            self.play("blast", Some(at), 0.9, 1.0, BLAST_REACH);
        } else {
            self.play("boom", Some(at), 1.0, 1.0, BOOM_REACH);
        }
    }

    /// A felled tree is struck, splits or lands: louder for a bigger tree (`size`, metres), as the
    /// browser's `treeHit`, `treeCrack` and `treeThud`.
    pub fn tree(&mut self, noise: vkengine::falling::Noise) {
        use vkengine::falling::Phase;
        let (name, least) = match noise.phase {
            Phase::Hit => ("tree_hit", 0.3),
            Phase::Crack => ("tree_crack", 0.4),
            Phase::Thud => ("tree_thud", 0.4),
        };
        self.play(name, Some(noise.at), (least + noise.size / 25.0).min(1.0), 1.0, HEARING);
    }

    /// Something heavy landed at `at` after falling at `fall` m/s: nothing under 3 m/s, and louder
    /// up to 15 (the browser's `landingThud`). A Titan's foot comes down as from 12 m/s.
    pub fn thud(&mut self, at: [f64; 3], fall: f32) {
        if fall >= 3.0 {
            self.play("thud", Some(at), ((fall - 3.0) / 12.0).clamp(0.0, 1.0) * 0.8 + 0.2, 1.0, HEARING);
        }
    }

    /// Something went off at `at` as a vehicle blowing up does: a Titan come down hard out of the air.
    pub fn boom(&mut self, at: [f64; 3]) {
        self.play("boom", Some(at), 1.0, 1.0, BOOM_REACH);
    }

    /// Window glass broke at `at`, `panes` of them at once: louder for more (the browser's `glass`).
    pub fn glass(&mut self, at: [f64; 3], panes: usize) {
        self.play("glass", Some(at), (0.45 + 0.12 * panes as f32).min(1.0), 1.0, HEARING);
    }

    /// A piece of a building `size` metres across landed at `at`: rubble, or for a big one (2 m
    /// and more) a collapse, heard once a second or so from any one place (the browser's `debris`).
    pub fn debris(&mut self, at: [f64; 3], size: f32) {
        let big = size >= DEBRIS_BIG;
        if big {
            let now = std::time::Instant::now();
            let cell = [(at[0] / COLLAPSE_CELL).round() as i64, (at[2] / COLLAPSE_CELL).round() as i64];
            self.collapses.retain(|(_, until)| *until > now);
            if self.collapses.iter().any(|(at, _)| *at == cell) {
                return;
            }
            self.collapses.push((cell, now + COLLAPSE_EVERY));
        }
        let level = (0.3 + size * 0.12).min(1.0);
        self.play(if big { "collapse" } else { "debris" }, Some(at), level, if big { 0.9 } else { 1.0 }, HEARING);
    }

    /// A vehicle's gun fired at `at`, `rounds` of it since the frame before, as `bang` says.
    pub fn gun(&mut self, at: [f64; 3], bang: crate::guns::Bang, rounds: u8) {
        use crate::guns::Bang;
        match bang {
            // A tank's or helicopter's gun: louder, deeper and further heard for a heavy one.
            Bang::Cannon { heavy } => {
                self.play("cannon", Some(at), if heavy { 1.0 } else { 0.7 }, if heavy { 1.0 } else { 1.35 }, if heavy { BOOM_REACH } else { BLAST_REACH });
            }
            // A crack and a thump each round, a twelfth of a second apart; a plane's ring gun
            // (`rear`) lighter and higher than the rest.
            Bang::MachineGun { rear } => {
                for round in 0..rounds {
                    self.play_after("mg", Some(at), if rear { 0.55 } else { 0.75 }, if rear { 1.25 } else { 1.0 }, GUN_REACH, f32::from(round) * MG_SPACING);
                }
            }
            Bang::Blaster => {
                self.play("blaster", Some(at), 1.0, 1.0, GUN_REACH);
            }
            Bang::Laser => {
                self.play("laser", Some(at), 1.0, 1.0, HEARING);
            }
        }
    }

    /// Something launched from `at`: a rocket's motor lighting, a bomb let go from its rack, or a
    /// grenade thrown.
    pub fn launch(&mut self, at: [f64; 3], what: Launch) {
        let name = match what {
            Launch::Rocket => "launch_rocket",
            Launch::Bomb => "launch_bomb",
            Launch::Grenade => "launch_grenade",
        };
        self.play(name, Some(at), 1.0, 1.0, HEARING);
    }

    /// Someone else's round going by close to the listener, at `at`: the snap of it.
    pub fn crack(&mut self, at: [f64; 3]) {
        self.play("crack", Some(at), 1.0, 1.0, HEARING);
    }

    /// A round glancing off armour at `at`: a ringing ping.
    pub fn ricochet(&mut self, at: [f64; 3]) {
        self.play("ricochet", Some(at), 1.0, 1.0, HEARING);
    }

    /// A round punching through armour at `at`: a clang, deeper for a shell (`big`).
    pub fn pierce(&mut self, at: [f64; 3], big: bool) {
        self.play(if big { "pierce_big" } else { "pierce" }, Some(at), 1.0, 1.0, HEARING);
    }

    /// A turret ripped off its ring at `at`: a deep bang and a groan.
    pub fn turret_off(&mut self, at: [f64; 3]) {
        self.play("turret_off", Some(at), 1.0, 1.0, HEARING);
    }

    /// A vehicle collided at `at` going `speed` m/s just before: a bump, a crunch or a smash.
    pub fn crash(&mut self, at: [f64; 3], speed: f32) {
        let size = CRASH_SPEEDS.iter().filter(|&&least| speed >= least).count();
        self.play(CRASHES[size], Some(at), 1.0, 1.0, HEARING);
    }

    /// A door closing as the listener gets in or out, heard in their own head.
    pub fn door(&mut self) {
        self.play("door", None, 1.0, 1.0, HEARING);
    }

    /// Something going into the water at `at`, on its surface: `size` about how big round it is,
    /// metres, and `speed` how hard it came down, m/s. A big one (a vehicle, a shell's column) is
    /// heavy and deep; a small one gives way like a step.
    pub fn splash(&mut self, at: [f64; 3], size: f32, speed: f32) {
        let big = size >= SPLASH_BIG;
        let level = if big { 1.0 } else { (0.55 + size * 0.5 + speed * 0.03).min(1.0) };
        // Bigger is deeper.
        let rate = if big { (1.05 - size * 0.08).max(0.6) } else { (1.25 - size * 0.4).max(0.8) };
        self.play(if big { "splash_big" } else { "splash_small" }, Some(at), level, rate, HEARING);
    }

    /// A foot coming down at `at` (nothing: the listener's own) on `footing`, `weight` 0 a
    /// crawl's shuffle to 1 a sprint (the browser's `step`): heard only close by, and giving way
    /// to everything else. At a sprint the kit on them rattles.
    pub fn step(&mut self, at: Option<[f64; 3]>, footing: crate::steps::Footing, weight: f32) {
        let level = 0.12 + 0.3 * weight;
        self.start(footing.name(), at, level, 1.0, STEP_HEARING, 0.0, STEP_SPARE);
        if weight > 0.8 {
            let late = 0.02 + self.chance() * 0.04;
            self.start("step_kit", at, level, 1.0, STEP_HEARING, late, STEP_SPARE);
        }
    }

    /// A gun being worked at `at` (nothing: the listener's own, in their head).
    pub fn handling(&mut self, at: Option<[f64; 3]>, sound: crate::handling::Handling) {
        self.start(sound.name(), at, 1.0, 1.0, HANDLING_REACH, 0.0, HANDLING_SPARE);
    }

    /// Tells the ambience's beds what they should be now.
    pub fn ambience(&mut self, told: crate::ambience::Told) {
        let _ = self.send.try_send(Message::Ambience(told));
    }

    /// A bird, a gull or an owl calls from `at`, `delay` seconds from now; quieter under a roof.
    pub fn call(&mut self, heard: crate::ambience::Heard, indoors: bool) {
        let level = crate::ambience::CALL_LOUDER * if indoors { 0.7 } else { 1.0 };
        self.start(heard.call.name(), Some(heard.at), level, 1.0, HEARING, heard.delay, STEP_SPARE);
    }

    /// One's own heart beating, `level` 0 to 1, near death.
    pub fn heartbeat(&mut self, level: f32) {
        self.play("heartbeat", None, level, 1.0, HEARING);
    }

    /// A hit the listener landed, heard in their own head: a bright tick, with a low thump under
    /// it if it killed.
    pub fn hit(&mut self, kill: bool) {
        self.play(if kill { "kill" } else { "hit" }, None, 1.0, 1.0, HEARING);
    }

    /// `amount` hp of harm taken, heard in the listener's own head: a dull thump, harder the more
    /// it hurt.
    pub fn hurt(&mut self, amount: f32) {
        self.play("hurt", None, (0.35 + amount / 50.0).min(1.0), 1.0, HEARING);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_sound_of_a_gun_or_a_machine_is_made_and_a_crash_is_heard_harder_the_faster_it_was() {
        let (sound, _) = Sound::new(std::path::Path::new("/nowhere"));
        let bank = sound.bank.lock().unwrap();
        let loudest = |name: &str| bank[name][0].samples.iter().fold(0.0f32, |most, s| most.max(s.abs()));
        for name in ["blaster", "laser", "launch_rocket", "launch_bomb", "launch_grenade", "crack", "ricochet", "pierce", "pierce_big", "turret_off", "door", "heartbeat"].into_iter().chain(CRASHES) {
            let peak = loudest(name);
            assert!(peak > 0.05 && peak < 2.0, "{name} peaks at {peak}");
        }
        assert!(loudest("crash_bump") < loudest("crash_crunch") && loudest("crash_crunch") < loudest("crash_smash"));
        // Each footing's step is made a few ways, and each sound of a gun worked once.
        for name in ["step_tarmac", "step_gravel", "step_grass", "step_sand", "step_mud", "step_snow", "step_ice", "step_water", "step_floor", "step_kit"] {
            assert_eq!(bank[name].len(), STEP_WAYS as usize, "{name}");
            assert!(bank[name][0].samples != bank[name][1].samples, "{name}'s ways differ");
            let peak = loudest(name);
            assert!(peak > 0.01 && peak < 2.0, "{name} peaks at {peak}");
        }
        for (name, ways) in [("call_bird", BIRDS), ("call_gull", GULLS), ("call_owl", OWLS)] {
            assert_eq!(bank[name].len(), ways as usize, "{name}");
            let peak = loudest(name);
            assert!(peak > 0.03 && peak < 0.5, "{name} peaks at {peak}");
        }
        for sound in crate::handling::Handling::ALL {
            let peak = loudest(sound.name());
            assert!(peak > 0.01 && peak < 2.0, "{} peaks at {peak}", sound.name());
        }
        let size = |speed: f32| CRASH_SPEEDS.iter().filter(|&&least| speed >= least).count();
        assert_eq!([size(3.0), size(10.0), size(25.0)], [0, 1, 2]);
    }

    #[test]
    fn a_hushed_mix_is_silent_and_forgets_what_was_playing() {
        let (mut sound, mut mixer) = super::Sound::new(std::path::Path::new("/nowhere"));
        let mut out = vec![0.0f32; 512];
        assert!(sound.play("hurt", None, 1.0, 1.0, 100.0));
        sound.hush(true);
        mixer.fill(&mut out);
        assert!(out.iter().all(|&sample| sample == 0.0));
        assert!(sound.play("hurt", None, 1.0, 1.0, 100.0), "a sound started while hushed is let go quietly");
        sound.hush(false);
        mixer.fill(&mut out);
        assert!(out.iter().all(|&sample| sample == 0.0), "nothing from before comes back");
        assert!(sound.play("hurt", None, 1.0, 1.0, 100.0));
        mixer.fill(&mut out);
        assert!(out.iter().any(|&sample| sample != 0.0), "and a new sound is heard");
    }

    use super::*;

    /// A listener at the origin facing -z, as the play area is laid out.
    const EAR: Ear = Ear { position: [0.0; 3], right: [1.0, 0.0, 0.0], ahead: [0.0, 0.0, -1.0] };

    #[test]
    fn a_sound_to_the_right_is_louder_and_sooner_in_the_right_ear_and_one_ahead_is_even() {
        let right = placed(&EAR, [20.0, 0.0, 0.0], GUN_REACH).unwrap();
        assert!(right.gain[1] > right.gain[0] * 10.0 && right.late[0] > right.late[1], "{right:?}");
        assert!((right.late[0] - right.late[1] - EAR_LAG).abs() < 1e-6, "the far ear hears it {EAR_LAG} s later");
        let ahead = placed(&EAR, [0.0, 0.0, -20.0], GUN_REACH).unwrap();
        assert!((ahead.gain[0] - ahead.gain[1]).abs() < 1e-6 && ahead.late[0] == ahead.late[1], "{ahead:?}");
        let behind = placed(&EAR, [0.0, 0.0, 20.0], GUN_REACH).unwrap();
        assert!(behind.cut < ahead.cut && behind.gain == ahead.gain, "one behind is duller and as loud");
    }

    #[test]
    fn a_sound_further_off_is_quieter_duller_and_later_and_past_its_reach_is_not_heard() {
        let near = placed(&EAR, [0.0, 0.0, -24.0], GUN_REACH).unwrap();
        let far = placed(&EAR, [0.0, 0.0, -343.0], GUN_REACH).unwrap();
        assert!(far.gain[0] < near.gain[0] * 0.1 && far.cut < near.cut, "{near:?} {far:?}");
        assert!((far.late[0] - 1.0).abs() < 1e-3, "343 m takes a second");
        assert_eq!(placed(&EAR, [0.0, 0.0, -900.0], GUN_REACH), None);
        assert!(placed(&EAR, [0.0, 0.0, -70.0], IMPACT_HEARING).is_none());
        // The gun in the listener's own hand is in the middle, not all in one ear.
        let own = placed(&EAR, [0.3, -0.2, -0.4], GUN_REACH).unwrap();
        assert!(own.gain[1] > own.gain[0] && own.gain[0] > own.gain[1] * 0.4, "{own:?}");
    }

    #[test]
    fn the_mixer_plays_a_sound_through_once_and_the_mix_never_leaves_the_speakers_range() {
        let (mut sound, mut mixer) = Sound::new(Path::new("/nowhere"));
        // Ten at once, each as loud as a sound gets, would clip unbent.
        for _ in 0..10 {
            sound.hurt(100.0);
        }
        let mut out = vec![0.0f32; RATE as usize];
        mixer.fill(&mut out);
        assert!(sound.started == 10 && mixer.voices.is_empty(), "a quarter of a second of sound is over within the second");
        let peak = sound.peak();
        assert!(peak > 0.7 && peak <= 1.0 && out.iter().all(|s| s.abs() <= 1.0), "peak {peak}");
        assert!(out[RATE as usize * 3 / 4..].iter().all(|&s| s == 0.0), "and silent once it is over");
        mixer.fill(&mut out);
        assert!(out.iter().all(|&s| s == 0.0) && sound.peak() == 0.0);
    }

    #[test]
    fn a_sound_from_far_off_starts_late_and_no_more_voices_are_mixed_than_there_is_room_for() {
        let (mut sound, mut mixer) = Sound::new(Path::new("/nowhere"));
        sound.listen(EAR);
        // The synthesised shotgun stands in for a recording here; 171.5 m off it is heard half a second on.
        sound.gunshot([0.0, 0.0, -171.5], ITEM_SHOTGUN);
        let mut out = vec![0.0f32; RATE as usize * 2];
        mixer.fill(&mut out);
        let first = out.iter().position(|&s| s != 0.0).unwrap() / 2;
        assert!((first as f32 / RATE as f32 - 0.5).abs() < 0.01, "first heard at sample {first}");
        for _ in 0..VOICES * 2 {
            sound.hit(false);
        }
        mixer.fill(&mut out[..64]);
        assert_eq!(mixer.voices.len(), VOICES);
    }

    #[test]
    fn a_closed_seat_is_a_cabin_but_an_open_one_or_the_roof_gun_is_not_and_water_dulls_most() {
        use shared::consts::{KIND_JEEP, KIND_MISSILE, KIND_TANK, TANK_MG_SEAT};
        assert_eq!(Muffle::of(Some((KIND_TANK, 0)), true, false), Muffle::Cabin);
        assert_eq!(Muffle::of(Some((KIND_TANK, TANK_MG_SEAT as u8)), true, false), Muffle::None, "the roof gunner is out in the air");
        assert_eq!(Muffle::of(Some((KIND_JEEP, 0)), true, false), Muffle::None);
        assert_eq!(Muffle::of(Some((KIND_MISSILE, 0)), true, false), Muffle::None, "a missile is flown from afar");
        assert_eq!(Muffle::of(Some((KIND_TANK, 0)), false, false), Muffle::None, "the dead hear it all");
        assert_eq!(Muffle::of(None, true, true), Muffle::Water);
        let (cabin, water) = (Muffle::Cabin.dulls(), Muffle::Water.dulls());
        assert!(water.0 < cabin.0 && water.1 < cabin.1);
    }

    #[test]
    fn under_water_the_world_is_quieter_and_duller_and_what_is_in_ones_own_head_is_not() {
        // How loud a mix is, and how much of it is in its quickest changes.
        let measure = |out: &[f32]| {
            let loud: f32 = out.iter().map(|s| s * s).sum();
            let quick: f32 = out.chunks_exact(2).collect::<Vec<_>>().windows(2).map(|w| (w[1][0] - w[0][0]).powi(2)).sum();
            (loud, quick / loud.max(1e-12))
        };
        let heard = |muffle: Muffle, own: bool| {
            let (mut sound, mut mixer) = Sound::new(Path::new("/nowhere"));
            sound.listen(EAR);
            sound.muffle(muffle);
            // A second of quiet for the muffle to settle.
            mixer.fill(&mut vec![0.0f32; RATE as usize * 2]);
            if own {
                sound.hit(false);
            } else {
                sound.gunshot([0.0, 0.0, -5.0], ITEM_SHOTGUN);
            }
            let mut out = vec![0.0f32; RATE as usize];
            mixer.fill(&mut out);
            measure(&out)
        };
        let (dry, wet) = (heard(Muffle::None, false), heard(Muffle::Water, false));
        assert!(wet.0 < dry.0 * 0.4 * 0.4 && wet.1 < dry.1 * 0.2, "in the air {dry:?}, under water {wet:?}");
        assert_eq!(heard(Muffle::None, true), heard(Muffle::Water, true));
    }

    #[test]
    fn a_recorded_rifle_shot_decodes_to_a_couple_of_seconds_of_sound() {
        let clip = decode(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../client/public/sfx/rifle_1.m4a")).unwrap();
        let seconds = clip.samples.len() as f32 / clip.rate as f32;
        assert!(clip.rate == 48_000 && (1.5..3.0).contains(&seconds), "{} Hz, {seconds} s", clip.rate);
        let loudest = clip.samples.iter().fold(0.0f32, |most, s| most.max(s.abs()));
        assert!(loudest > 0.3 && loudest <= 1.0, "loudest {loudest}");
    }
}
