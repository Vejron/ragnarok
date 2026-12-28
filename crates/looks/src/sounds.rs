//! The sounds both clients make without a recording, as recipes: each a few layers, a burst of noise
//! swept through a filter or a ping of a tone gliding in pitch, each dying away over its length. The
//! browser plays a recipe afresh each time through Web Audio (`VehicleSounds.recipe` in
//! `vehicleaudio.ts`); the Quest renders each once into a clip, a few ways for one with chance in it
//! (`synthesised` in `quest/src/sound.rs`).
//!
//! A layer's numbers that are drawn at chance are ranges, the least and the most, drawn evenly
//! between each time; a layer with both the same has none.

/// What a burst's filter lets through (the browser's `BiquadFilterType`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pass {
    Low,
    High,
    Band,
}

impl Pass {
    /// Its name in Web Audio.
    pub fn name(self) -> &'static str {
        match self {
            Pass::Low => "lowpass",
            Pass::High => "highpass",
            Pass::Band => "bandpass",
        }
    }
}

/// The shape of a ping's tone (the browser's `OscillatorType`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wave {
    Sine,
    Square,
    Saw,
    Triangle,
}

impl Wave {
    /// Its name in Web Audio.
    pub fn name(self) -> &'static str {
        match self {
            Wave::Sine => "sine",
            Wave::Square => "square",
            Wave::Saw => "sawtooth",
            Wave::Triangle => "triangle",
        }
    }
}

/// What a layer sounds: a burst of noise through a filter, or a ping of a tone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Burst(Pass),
    Ping(Wave),
}

/// One layer of a sound: its pitch, or its filter's, sweeping from `from` to `to` Hz, rising to `level`
/// in 4 ms and dying away over `length` seconds, starting `delay` seconds in. It sounds `count` times,
/// each `every` seconds after the one before, each drawn afresh.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layer {
    pub tone: Tone,
    pub from: [f32; 2],
    pub to: f32,
    pub length: [f32; 2],
    pub level: [f32; 2],
    pub delay: [f32; 2],
    pub count: u8,
    pub every: f32,
}

/// How much a step's pitches, lengths and levels are varied, either way, as a share: no two steps
/// sound the same.
const JITTER: f32 = 0.15;

/// A range of `x` varied by `JITTER` either way.
const fn jittered(x: f32) -> [f32; 2] {
    [x * (1.0 - JITTER), x * (1.0 + JITTER)]
}

/// A burst of noise through `pass`, sweeping from `from` to `to` Hz over `length` seconds, at `level`.
const fn burst(pass: Pass, from: f32, to: f32, length: f32, level: f32) -> Layer {
    Layer { tone: Tone::Burst(pass), from: [from; 2], to, length: [length; 2], level: [level; 2], delay: [0.0; 2], count: 1, every: 0.0 }
}

/// A ping of `wave`, gliding from `from` to `to` Hz over `length` seconds, at `level`.
const fn ping(wave: Wave, from: f32, to: f32, length: f32, level: f32) -> Layer {
    Layer { tone: Tone::Ping(wave), ..burst(Pass::Low, from, to, length, level) }
}

impl Layer {
    /// As it is, starting `delay` seconds in.
    const fn after(self, delay: f32) -> Self {
        Self { delay: [delay; 2], ..self }
    }

    /// As it is, starting at chance between `least` and `most` seconds in.
    const fn between(self, least: f32, most: f32) -> Self {
        Self { delay: [least, most], ..self }
    }

    /// As it is, its pitch starting at chance between `least` and `most` Hz.
    const fn pitched(self, least: f32, most: f32) -> Self {
        Self { from: [least, most], ..self }
    }

    /// As it is, its starting pitch varied by `JITTER`.
    const fn wavering(self) -> Self {
        Self { from: jittered(self.from[0]), ..self }
    }

    /// As it is, its starting pitch, length and level each varied by `JITTER`: a step's.
    const fn jittered(self) -> Self {
        Self { from: jittered(self.from[0]), length: jittered(self.length[0]), level: jittered(self.level[0]), ..self }
    }

    /// As it is, sounded `count` times, each `every` seconds after the one before.
    const fn times(self, count: u8, every: f32) -> Self {
        Self { count, every, ..self }
    }

    /// Whether anything of it is drawn at chance.
    pub fn chance(&self) -> bool {
        [self.from, self.length, self.level, self.delay].iter().any(|[least, most]| least != most)
    }

    /// When its last sounding has died away, seconds.
    pub fn end(&self) -> f32 {
        self.delay[1] + self.every * f32::from(self.count.saturating_sub(1)) + self.length[1]
    }
}

/// A sound: its name, how long a voice is held for it in the browser's mix, seconds, and its layers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Recipe {
    pub name: &'static str,
    pub seconds: f32,
    pub layers: &'static [Layer],
}

impl Recipe {
    /// Whether anything of it is drawn at chance: the Quest renders it a few ways.
    pub fn chance(&self) -> bool {
        self.layers.iter().any(Layer::chance)
    }

    /// When the last of it has died away at the longest, seconds: a voice may be let go before (a
    /// step's splash rings on past the step's), but a clip of it is this long.
    pub fn end(&self) -> f32 {
        self.layers.iter().map(Layer::end).fold(0.0, f32::max)
    }
}

use Pass::{Band, High, Low};
use Wave::{Saw, Sine, Square, Triangle};

/// A shotgun's tight-packed boom (a burst over the rifle's).
const SHOTGUN: &[Layer] = &[burst(Low, 2200.0, 200.0, 0.28, 0.9), burst(Low, 3200.0, 300.0, 0.14, 0.7), ping(Sine, 140.0, 50.0, 0.08, 0.5)];

/// A hit the player landed, heard in their own head: a bright tick.
const HIT: &[Layer] = &[ping(Square, 1900.0, 1500.0, 0.05, 0.16), burst(High, 3500.0, 2500.0, 0.04, 0.18)];
/// One that killed: the tick, and a low thump and a second tick under it.
const KILL: &[Layer] = &[HIT[0], HIT[1], ping(Sine, 160.0, 60.0, 0.28, 0.6).after(0.03), ping(Square, 1300.0, 1000.0, 0.08, 0.14).after(0.07)];
/// Harm taken at its hardest, heard in the player's own head: a dull thump.
const HURT: &[Layer] = &[ping(Sine, 130.0, 50.0, 0.22, 0.8), burst(Low, 1100.0, 250.0, 0.16, 0.55)];

/// An order called out over the radio, heard in the player's own head: the key's click and hiss, two soft
/// tones going up, and the key let go.
const ORDER: &[Layer] = &[burst(Band, 2100.0, 1500.0, 0.08, 0.16), ping(Sine, 880.0, 880.0, 0.14, 0.15).after(0.07), ping(Sine, 1175.0, 1175.0, 0.22, 0.15).after(0.2), burst(Band, 1900.0, 1300.0, 0.06, 0.1).after(0.42)];
/// The enemy called out: the same key, and three hard tones, each rising.
const ALARM: &[Layer] = &[burst(Band, 2100.0, 1500.0, 0.08, 0.16), ping(Square, 560.0, 880.0, 0.2, 0.09).after(0.07).times(3, 0.21), burst(Band, 1900.0, 1300.0, 0.06, 0.1).after(0.76)];

/// A vehicle striking a tree at its loudest: a dull wooden whump and a shiver of leaves.
const TREE_HIT: &[Layer] = &[ping(Sine, 140.0, 50.0, 0.25, 0.9), burst(Low, 900.0, 200.0, 0.22, 0.8), burst(High, 3000.0, 2000.0, 0.5, 0.2).after(0.03)];
/// A tree splitting at its foot: a crack, a groan, and four splinters.
const TREE_CRACK: &[Layer] = &[burst(Band, 1800.0, 500.0, 0.35, 0.8), ping(Square, 320.0, 90.0, 0.15, 0.3), ping(Square, 600.0, 200.0, 0.05, 0.15).pitched(600.0, 1500.0).between(0.0, 0.05).times(4, 0.07)];
/// A felled tree hitting the ground: a heavy thump and a rustle of leaves.
const TREE_THUD: &[Layer] = &[ping(Sine, 90.0, 35.0, 0.35, 0.9), burst(Low, 700.0, 150.0, 0.3, 0.6), burst(High, 3500.0, 2500.0, 0.6, 0.15).after(0.05)];
/// Something heavy landing at its loudest.
const THUD: &[Layer] = &[ping(Sine, 110.0, 45.0, 0.2, 0.7), burst(Low, 500.0, 120.0, 0.18, 0.5)];

/// A Titan's foot coming down: a boom felt more than heard, the crunch of the ground under it, a second
/// thump as the weight settles on it, and grit falling back.
const TITAN_STEP: &[Layer] = &[
    ping(Sine, 58.0, 24.0, 0.75, 1.0),
    burst(Low, 420.0, 60.0, 0.5, 0.8),
    burst(Band, 260.0, 120.0, 0.3, 0.4).after(0.02),
    ping(Sine, 44.0, 26.0, 0.5, 0.5).after(0.18),
    burst(High, 2600.0, 1800.0, 0.6, 0.07).after(0.12),
];

/// An Ion's or an Anvil's blaster bolt: a bright zap falling steeply, a voice an octave down chasing
/// it, a crack at the front and a low thrum under it.
const BLASTER: &[Layer] = &[ping(Saw, 1900.0, 170.0, 0.2, 0.5), ping(Square, 950.0, 95.0, 0.22, 0.25).after(0.008), ping(Sine, 3800.0, 600.0, 0.08, 0.3), burst(High, 5000.0, 3000.0, 0.03, 0.45), ping(Sine, 110.0, 55.0, 0.18, 0.5)];
/// A walker's laser.
const LASER: &[Layer] = &[ping(Saw, 2600.0, 260.0, 0.22, 0.4), ping(Square, 1300.0, 140.0, 0.26, 0.3).after(0.005), ping(Sine, 5200.0, 900.0, 0.1, 0.25), burst(High, 4000.0, 2000.0, 0.05, 0.3), ping(Sine, 120.0, 50.0, 0.3, 0.5).after(0.02)];
/// A rocket's motor lighting with a rush.
const LAUNCH_ROCKET: &[Layer] = &[burst(Band, 500.0, 2600.0, 0.45, 0.6), burst(Low, 900.0, 150.0, 0.25, 0.5), ping(Sine, 110.0, 45.0, 0.2, 0.45)];
/// A bomb let go from its rack with a clunk.
const LAUNCH_BOMB: &[Layer] = &[ping(Square, 420.0, 300.0, 0.07, 0.18), ping(Sine, 95.0, 45.0, 0.15, 0.35)];
/// A grenade's pin and the swish of the throw.
const LAUNCH_GRENADE: &[Layer] = &[ping(Triangle, 3200.0, 2600.0, 0.02, 0.12), burst(Band, 1600.0, 600.0, 0.18, 0.2).after(0.08)];
/// The snap of a round going by faster than sound.
const CRACK: &[Layer] = &[burst(High, 5500.0, 3000.0, 0.035, 0.45)];
/// A round glancing off armour: a ringing metallic ping with a short scrape of sparks under it.
const RICOCHET: &[Layer] = &[ping(Triangle, 2400.0, 1500.0, 0.5, 0.5), ping(Sine, 3700.0, 3000.0, 0.35, 0.3).after(0.01), burst(High, 3500.0, 2500.0, 0.12, 0.35)];
/// A bullet punching through armour: a hard clang with a dull thump behind it.
const PIERCE: &[Layer] = &[ping(Square, 1400.0, 700.0, 0.25, 0.15), ping(Sine, 220.0, 120.0, 0.3, 0.15).after(0.005), burst(Low, 3200.0, 900.0, 0.12, 0.3)];
/// A shell punching through: the same, deeper.
const PIERCE_BIG: &[Layer] = &[ping(Square, 520.0, 180.0, 0.35, 0.35), ping(Sine, 90.0, 40.0, 0.6, 0.4).after(0.005), burst(Low, 1800.0, 300.0, 0.3, 0.6)];
/// A turret ripped off its ring: a deep metallic bang and a long groan as it comes away.
const TURRET_OFF: &[Layer] = &[ping(Sine, 70.0, 28.0, 0.7, 1.0), burst(Low, 900.0, 120.0, 0.5, 0.9), ping(Saw, 220.0, 90.0, 0.6, 0.3).after(0.05), ping(Square, 1300.0, 600.0, 0.2, 0.2).after(0.03)];
/// A door closing, heard in the listener's own head.
const DOOR: &[Layer] = &[ping(Sine, 140.0, 60.0, 0.12, 0.5), burst(Band, 1800.0, 900.0, 0.05, 0.3).after(0.02)];

/// A collision that bumps: a thud.
const CRASH_BUMP: &[Layer] = &[burst(Low, 1000.0, 200.0, 0.16, 0.5), ping(Sine, 120.0, 42.0, 0.128, 0.4)];
/// One that crunches: the thud, longer and louder, and metal giving.
const CRASH_CRUNCH: &[Layer] = &[burst(Low, 1600.0, 200.0, 0.32, 0.8), ping(Sine, 120.0, 42.0, 0.256, 0.64), ping(Square, 190.0, 140.0, 0.2, 0.08), ping(Square, 251.0, 170.0, 0.18, 0.064).after(0.02)];
/// One that smashes: all of that, and glass breaking, five shards ringing at chance.
const CRASH_SMASH: &[Layer] = &[
    burst(Low, 2600.0, 200.0, 0.6, 1.0),
    ping(Sine, 120.0, 42.0, 0.48, 0.8),
    ping(Square, 190.0, 140.0, 0.2, 0.1),
    ping(Square, 251.0, 170.0, 0.18, 0.08).after(0.02),
    burst(High, 4500.0, 3000.0, 0.45, 0.3),
    ping(Sine, 2500.0, 2000.0, 0.09, 0.06).pitched(2500.0, 6500.0).between(0.03, 0.33).times(5, 0.0),
];

/// A gun being worked: the dry clicks and clacks of metal on metal and polymer, quiet and short.
const GUN_MAG_OUT: &[Layer] = &[ping(Square, 950.0, 620.0, 0.03, 0.05), burst(Band, 2600.0, 1400.0, 0.09, 0.22)];
const GUN_MAG_IN: &[Layer] = &[burst(Low, 2400.0, 700.0, 0.05, 0.35), ping(Square, 640.0, 420.0, 0.035, 0.07), burst(High, 4200.0, 2600.0, 0.03, 0.12).after(0.06)];
const GUN_RACK: &[Layer] = &[burst(High, 3600.0, 1500.0, 0.1, 0.22), ping(Square, 1250.0, 900.0, 0.02, 0.05)];
const GUN_RELEASE: &[Layer] = &[burst(Low, 2800.0, 600.0, 0.06, 0.4), ping(Sine, 320.0, 150.0, 0.05, 0.25)];
const GUN_SHELL: &[Layer] = &[ping(Triangle, 1500.0, 1000.0, 0.025, 0.08), burst(High, 4000.0, 2500.0, 0.035, 0.12)];
const GUN_PUMP: &[Layer] = &[burst(Band, 1800.0, 900.0, 0.07, 0.3), ping(Square, 700.0, 500.0, 0.03, 0.06)];
const GUN_CYLINDER_OUT: &[Layer] = &[ping(Square, 900.0, 700.0, 0.03, 0.06), burst(High, 3800.0, 2200.0, 0.05, 0.18)];
const GUN_CYLINDER_IN: &[Layer] = &[ping(Square, 1100.0, 700.0, 0.03, 0.06), GUN_CYLINDER_OUT[1]];
const GUN_DRY: &[Layer] = &[ping(Square, 1800.0, 1400.0, 0.015, 0.06), burst(High, 5200.0, 3500.0, 0.02, 0.12)];

/// A heel coming down, but in snow or wading.
const HEEL: Layer = burst(Low, 420.0, 110.0, 0.06, 0.7).jittered();
/// `count` grains crunching at `hz`, at chance over `spread` seconds: gravel, snow.
const fn crunch(hz: f32, count: u8, spread: f32, level: f32) -> Layer {
    burst(Band, hz, hz * 0.7, 0.014, level).jittered().between(0.0, spread).times(count, 0.0)
}
/// A foot coming down at its loudest on each footing: the heel's thump and what it lands on.
const STEP_TARMAC: &[Layer] = &[HEEL, burst(Band, 2600.0, 1800.0, 0.035, 0.35).jittered()];
const STEP_GRAVEL: &[Layer] = &[HEEL, crunch(3000.0, 5, 0.09, 0.45)];
const STEP_GRASS: &[Layer] = &[HEEL, burst(High, 3200.0, 2200.0, 0.09, 0.18).jittered()];
const STEP_SAND: &[Layer] = &[HEEL, burst(High, 4200.0, 3000.0, 0.07, 0.25).jittered()];
const STEP_MUD: &[Layer] = &[HEEL, burst(Low, 750.0, 200.0, 0.14, 0.6).jittered(), ping(Sine, 200.0, 90.0, 0.07, 0.25).wavering().after(0.03)];
const STEP_SNOW: &[Layer] = &[burst(Low, 300.0, 120.0, 0.08, 0.5).jittered(), crunch(1400.0, 6, 0.12, 0.4)];
const STEP_ICE: &[Layer] = &[HEEL, ping(Triangle, 2100.0, 1700.0, 0.03, 0.12).wavering()];
/// Stepping in water too shallow to wade: the heel in it, and the splash.
const STEP_WATER: &[Layer] = &[HEEL, SPLASHED[0], SPLASHED[1]];
/// Wading: the splash alone.
const SPLASHED: &[Layer] = &[burst(Band, 950.0, 380.0, 0.24, 0.8).jittered(), burst(High, 3200.0, 2400.0, 0.16, 0.25).jittered().after(0.02)];
/// A hollow floor.
const STEP_FLOOR: &[Layer] = &[HEEL, ping(Sine, 150.0, 105.0, 0.09, 0.45).wavering(), burst(Band, 850.0, 600.0, 0.04, 0.35).jittered()];
/// The kit on someone sprinting rattling.
const STEP_KIT: &[Layer] = &[burst(Band, 5200.0, 4200.0, 0.025, 0.12).jittered().between(0.02, 0.06)];

/// How long a voice is held for a step, seconds.
const STEP: f32 = 0.25;
/// For a gun being worked.
const HANDLED: f32 = 0.3;

/// Every recipe, by name. Levels are at their loudest: a client plays one quieter for a lighter step,
/// a smaller tree or a lighter landing.
pub const RECIPES: &[Recipe] = &[
    Recipe { name: "shotgun", seconds: 0.6, layers: SHOTGUN },
    Recipe { name: "hit", seconds: 0.5, layers: HIT },
    Recipe { name: "kill", seconds: 0.5, layers: KILL },
    Recipe { name: "hurt", seconds: 0.5, layers: HURT },
    Recipe { name: "order", seconds: 0.6, layers: ORDER },
    Recipe { name: "alarm", seconds: 0.9, layers: ALARM },
    Recipe { name: "tree_hit", seconds: 1.0, layers: TREE_HIT },
    Recipe { name: "tree_crack", seconds: 1.0, layers: TREE_CRACK },
    Recipe { name: "tree_thud", seconds: 1.2, layers: TREE_THUD },
    Recipe { name: "thud", seconds: 0.4, layers: THUD },
    Recipe { name: "titan_step", seconds: 1.0, layers: TITAN_STEP },
    Recipe { name: "blaster", seconds: 0.35, layers: BLASTER },
    Recipe { name: "laser", seconds: 0.8, layers: LASER },
    Recipe { name: "launch_rocket", seconds: 0.6, layers: LAUNCH_ROCKET },
    Recipe { name: "launch_bomb", seconds: 0.6, layers: LAUNCH_BOMB },
    Recipe { name: "launch_grenade", seconds: 0.6, layers: LAUNCH_GRENADE },
    Recipe { name: "crack", seconds: 0.08, layers: CRACK },
    Recipe { name: "ricochet", seconds: 0.9, layers: RICOCHET },
    Recipe { name: "pierce", seconds: 0.7, layers: PIERCE },
    Recipe { name: "pierce_big", seconds: 1.2, layers: PIERCE_BIG },
    Recipe { name: "turret_off", seconds: 1.4, layers: TURRET_OFF },
    Recipe { name: "door", seconds: 0.4, layers: DOOR },
    Recipe { name: "crash_bump", seconds: 0.76, layers: CRASH_BUMP },
    Recipe { name: "crash_crunch", seconds: 0.92, layers: CRASH_CRUNCH },
    Recipe { name: "crash_smash", seconds: 1.2, layers: CRASH_SMASH },
    Recipe { name: "gun_mag_out", seconds: HANDLED, layers: GUN_MAG_OUT },
    Recipe { name: "gun_mag_in", seconds: HANDLED, layers: GUN_MAG_IN },
    Recipe { name: "gun_rack", seconds: HANDLED, layers: GUN_RACK },
    Recipe { name: "gun_release", seconds: HANDLED, layers: GUN_RELEASE },
    Recipe { name: "gun_shell", seconds: HANDLED, layers: GUN_SHELL },
    Recipe { name: "gun_pump", seconds: HANDLED, layers: GUN_PUMP },
    Recipe { name: "gun_cylinder_out", seconds: HANDLED, layers: GUN_CYLINDER_OUT },
    Recipe { name: "gun_cylinder_in", seconds: HANDLED, layers: GUN_CYLINDER_IN },
    Recipe { name: "gun_dry", seconds: HANDLED, layers: GUN_DRY },
    Recipe { name: "step_tarmac", seconds: STEP, layers: STEP_TARMAC },
    Recipe { name: "step_gravel", seconds: STEP, layers: STEP_GRAVEL },
    Recipe { name: "step_grass", seconds: STEP, layers: STEP_GRASS },
    Recipe { name: "step_sand", seconds: STEP, layers: STEP_SAND },
    Recipe { name: "step_mud", seconds: STEP, layers: STEP_MUD },
    Recipe { name: "step_snow", seconds: STEP, layers: STEP_SNOW },
    Recipe { name: "step_ice", seconds: STEP, layers: STEP_ICE },
    Recipe { name: "step_water", seconds: STEP, layers: STEP_WATER },
    Recipe { name: "step_wade", seconds: STEP, layers: SPLASHED },
    Recipe { name: "step_floor", seconds: STEP, layers: STEP_FLOOR },
    Recipe { name: "step_kit", seconds: STEP, layers: STEP_KIT },
];

/// The recipe called `name`.
pub fn recipe(name: &str) -> Option<&'static Recipe> {
    RECIPES.iter().find(|recipe| recipe.name == name)
}

/// The crashes, a bump, a crunch and a smash, by how hard (`crash_size`).
pub const CRASHES: [&str; 3] = ["crash_bump", "crash_crunch", "crash_smash"];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_recipe_has_a_name_of_its_own_and_sounds_something() {
        for (i, recipe) in RECIPES.iter().enumerate() {
            assert!(RECIPES[..i].iter().all(|other| other.name != recipe.name), "{} twice", recipe.name);
            assert!(recipe.layers.iter().all(|layer| layer.count > 0 && layer.length[0] > 0.0 && layer.level[0] > 0.0), "{}", recipe.name);
            assert!(recipe.end() > 0.0 && recipe.end() < 1.5, "{}", recipe.name);
        }
        assert!(CRASHES.iter().all(|name| recipe(name).is_some()));
    }
}
