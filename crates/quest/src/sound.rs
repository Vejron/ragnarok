//! What is heard: the browser's recorded shots, blasts and strikes (`client/public/sfx`, which
//! `scripts/quest-run.sh` puts beside the world) and its synthesised hit and hurt, each placed round
//! the head and mixed into the headset's speakers.
//!
//! A sound is placed once, when it starts (`placed`): how loud it is in each ear from how far off
//! and to which side it is, how much later it reaches the far ear, how late it arrives at the speed
//! of sound, and how much of its highs the air has left. The mixer (`Mixer`) runs on the audio
//! thread and only adds up what it is sent, so nothing in it waits or allocates.

use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, TryRecvError, sync_channel};
use std::sync::{Arc, Mutex};

use shared::items::{ITEM_AT_RIFLE, ITEM_CARL_GUSTAF, ITEM_FLARE, ITEM_REVOLVER, ITEM_SHOTGUN, ITEM_SNIPER};
use shared::protocol::*;

/// How many samples a second the mixer makes for each ear.
pub const RATE: u32 = 48_000;
/// The sounds heard at once at most; one more is not played.
const VOICES: usize = 24;
/// How much of the mix reaches the speakers.
const MASTER: f32 = 0.6;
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
    /// How loud it is in each ear.
    gain: [f32; 2],
    /// How much of the way to each new sample the ear's low-pass goes, 0 to 1.
    pole: f32,
    /// What each ear's low-pass holds.
    held: [f32; 2],
}

/// The mix above `KNEE` bent over, so that it nears 1 and never passes it.
fn limit(x: f32) -> f32 {
    let size = x.abs();
    if size <= KNEE { x } else { (KNEE + (1.0 - KNEE) * ((size - KNEE) / (1.0 - KNEE)).tanh()).copysign(x) }
}

/// What adds the voices up, on the audio thread.
pub struct Mixer {
    voices: Vec<Voice>,
    incoming: Receiver<Voice>,
    /// The loudest sample since it was last read, as an `f32`'s bits.
    peak: Arc<AtomicU32>,
}

impl Mixer {
    /// Fills `out`, left and right in turn, with the next of the mix.
    pub fn fill(&mut self, out: &mut [f32]) {
        loop {
            match self.incoming.try_recv() {
                Ok(voice) if self.voices.len() < VOICES => self.voices.push(voice),
                Ok(_) => {}
                Err(TryRecvError::Empty | TryRecvError::Disconnected) => break,
            }
        }
        out.fill(0.0);
        for voice in &mut self.voices {
            let last = voice.samples.len().saturating_sub(1) as f64;
            for frame in out.chunks_exact_mut(2) {
                for (ear, sample) in frame.iter_mut().enumerate() {
                    let at = voice.at[ear];
                    voice.at[ear] += voice.step;
                    if at < 0.0 || at >= last {
                        continue;
                    }
                    let (whole, part) = (at as usize, at.fract() as f32);
                    let raw = voice.samples[whole] * (1.0 - part) + voice.samples[whole + 1] * part;
                    voice.held[ear] += voice.pole * (raw - voice.held[ear]);
                    *sample += voice.held[ear] * voice.gain[ear];
                }
            }
        }
        self.voices.retain(|voice| voice.at.iter().any(|&at| at < voice.samples.len().saturating_sub(1) as f64));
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
    let to: [f32; 3] = std::array::from_fn(|k| (at[k] - ear.position[k]) as f32);
    let distance = to.iter().map(|c| c * c).sum::<f32>().sqrt();
    if distance > reach {
        return None;
    }
    // The browser's two panners: a loud sound halves each time its distance doubles past 12 m,
    // the rest fall away faster from 8 m and no further after 250 m.
    let level = if reach > HEARING { 12.0 / distance.max(12.0) } else { 8.0 / (8.0 + 1.6 * (distance.clamp(8.0, 250.0) - 8.0)) };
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
}

/// A sound being made, at `RATE`, and the chance its noise draws from.
struct Synth {
    samples: Vec<f32>,
    seed: u32,
}

impl Synth {
    fn new(seconds: f32) -> Self {
        Self { samples: vec![0.0; (seconds * RATE as f32) as usize], seed: 0x9e37_79b9 }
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
            let y = match wave {
                Wave::Sine => (phase * std::f32::consts::TAU).sin(),
                Wave::Square => if phase < 0.5 { 1.0 } else { -1.0 },
            };
            if let Some(sample) = self.samples.get_mut(first + i) {
                *sample += y * Self::swell(t, length, level);
            }
        }
    }

    fn clip(self) -> Clip {
        Clip { samples: self.samples.into(), rate: RATE }
    }
}

/// The sounds the browser makes without a recording, by name: a hit landed (`hit`), one that
/// killed (`kill`), harm taken at its hardest (`hurt`), a shotgun, and a tree struck, splitting and
/// landing at their loudest (`tree_hit`, `tree_crack` and `tree_thud`).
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
    vec![("hit", hit.clip()), ("kill", kill.clip()), ("hurt", hurt.clip()), ("shotgun", shotgun.clip()), ("tree_hit", tree_hit.clip()), ("tree_crack", tree_crack.clip()), ("tree_thud", tree_thud.clip())]
}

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
    send: SyncSender<Voice>,
    ear: Ear,
    /// The chance a variation and its pitch are drawn from.
    seed: u32,
    peak: Arc<AtomicU32>,
    /// How many sounds have been started.
    pub started: u32,
    /// Where a collapse was last heard, by `COLLAPSE_CELL` square, and until when none is heard there again.
    collapses: Vec<([i64; 2], std::time::Instant)>,
    #[cfg(target_os = "android")]
    _speakers: Option<ndk::audio::AudioStream>,
}

impl Sound {
    /// The sounds, with the recordings in `dir` read in the background, and the mixer that is to
    /// play them.
    pub fn new(dir: &Path) -> (Self, Mixer) {
        let bank: Arc<Mutex<Bank>> = Arc::new(Mutex::new(synthesised().into_iter().map(|(name, clip)| (name, vec![clip])).collect()));
        let (send, incoming) = sync_channel(VOICES * 2);
        let peak = Arc::new(AtomicU32::new(0));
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
                ear,
                seed: 0x2545_f491,
                peak: peak.clone(),
                started: 0,
                collapses: Vec::new(),
                #[cfg(target_os = "android")]
                _speakers: None,
            },
            Mixer { voices: Vec::with_capacity(VOICES), incoming, peak },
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

    /// Where the listener's head is now.
    pub fn listen(&mut self, ear: Ear) {
        self.ear = ear;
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
        let voice = Voice { samples: clip.samples, at: heard.late.map(|late| -f64::from(late * RATE as f32) * step), step, gain: heard.gain.map(|gain| gain * level), pole: pole(heard.cut.min(20_000.0)), held: [0.0; 2] };
        if self.send.try_send(voice).is_ok() {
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
    fn a_recorded_rifle_shot_decodes_to_a_couple_of_seconds_of_sound() {
        let clip = decode(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../client/public/sfx/rifle_1.m4a")).unwrap();
        let seconds = clip.samples.len() as f32 / clip.rate as f32;
        assert!(clip.rate == 48_000 && (1.5..3.0).contains(&seconds), "{} Hz, {seconds} s", clip.rate);
        let loudest = clip.samples.iter().fold(0.0f32, |most, s| most.max(s.abs()));
        assert!(loudest > 0.3 && loudest <= 1.0, "loudest {loudest}");
    }
}
