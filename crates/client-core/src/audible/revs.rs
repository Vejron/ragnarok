//! What a vehicle sounds like, as numbers, for both clients: each kind's engine, from the table the
//! browser's `kinds/` write (`engines.generated.rs`, by `client/src/__tests__/quest-engines.spec.ts`),
//! the revs it turns at (`Revs`), and how loud and how high each other layer of its sound is
//! (`mix_of`).

use serde::Deserialize;

/// What is under the wheels, as it is heard (`looks::ground`).
pub use looks::ground::Ground;

/// How an engine's revs follow the throttle and the wheels (`Motor.name` in the browser's `kinds/`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Drive {
    /// Pistons through an automatic gearbox.
    Gears,
    /// A belt drive (a snowmobile).
    Cvt,
    /// A motor on one gear, its revs in step with the wheels.
    Electric,
    /// A boat's engine: the throttle sets its revs.
    Marine,
    /// A plane's engine and propeller.
    Rotary,
    /// A helicopter's governed turbine.
    Rotor,
    /// A drone's four motors.
    Props,
    /// Flat out all the time.
    Flat,
    /// An Ion's ion engines.
    Ion,
}

/// How an engine is built, for the sound it makes (`SynthSpec` in the browser, each kind's in
/// `kinds/engines.ts`); the Quest's `synth::EngineSynth` makes it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SynthSpec {
    /// Cylinders that fire, 0 for an engine with no pistons (a turbine, a motor, a rocket).
    pub cylinders: f64,
    /// A four-stroke fires each cylinder every other turn of the crank; a two-stroke every turn.
    pub stroke: u8,
    /// Where in its cycle each cylinder fires, as fractions 0..1 of the cycle; evenly spaced when
    /// left out.
    pub firing: Option<&'static [f64]>,
    /// How unevenly the cylinders burn, 0..1, and how much each firing differs from the last.
    pub imbalance: f64,
    pub jitter: f64,
    /// How long a firing's pulse rings in the pipe, milliseconds.
    pub pulse: f64,
    /// A diesel's hard knock on top of each firing, 0..1.
    pub knock: f64,
    /// The exhaust pipe's length, metres, and how strongly it rings, 0..0.95.
    pub pipe: f64,
    pub resonance: f64,
    /// Cutoff of the exhaust's muffling at idle, Hz.
    pub body: f64,
    /// The roar of air drawn in, the valve train's ticking, and pops off the throttle, 0..1.
    pub intake: f64,
    pub mech: f64,
    pub crackle: f64,
    /// A whine at `whine_ratio` times the crank's turns a second, 0..1.
    pub whine: f64,
    pub whine_ratio: f64,
    /// Broadband roar, 0..1, low-passed at `roar_hz` at full power.
    pub roar: f64,
    pub roar_hz: f64,
    /// Overall loudness before the voice's own level.
    pub gain: f64,
    /// A howl over everything else: an Ion's scream.
    pub howl: Option<Howl>,
}

/// Two sawtooth voices a little apart in pitch, with a breath of noise, sung through two resonant
/// formants, their pitch wavering and following the revs (`Howl` in the browser).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Howl {
    pub level: f64,
    /// Its pitch, as times the crank's turns a second, and the second voice's above the first.
    pub ratio: f64,
    pub detune: f64,
    /// The two formants' middles at the redline, Hz, and how sharply they ring.
    pub formants: [f64; 2],
    pub q: f64,
    pub breath: f64,
    /// How fast its pitch wavers, Hz, and how far, as a share of its pitch.
    pub waver: f64,
    pub depth: f64,
}

/// The crunch under a wheel, a track or a hull (`Grit` in the browser): grains a second, how loud,
/// where their tone sits, Hz, how sharp it is and how long each lasts, milliseconds.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
pub struct Grit {
    pub rate: f64,
    pub level: f64,
    pub hz: f64,
    pub ring: f64,
    pub length: f64,
}

impl Grit {
    /// None at all (`SILENT_GRIT`).
    pub const SILENT: Grit = Grit { rate: 0.0, level: 0.0, hz: 1000.0, ring: 0.6, length: 4.0 };
}

/// An engine: how its revs move and how it sounds (`Motor`).
#[derive(Clone, Copy, Debug)]
pub struct Motor {
    pub name: Drive,
    pub synth: SynthSpec,
    /// Revs at idle and at the redline, rpm.
    pub idle: f64,
    pub redline: f64,
    /// Seconds it takes to rev from idle to the redline out of gear.
    pub spin: f64,
    /// Where each gear starts as a share of `top`.
    pub shifts: &'static [f64],
    /// Top speed, m/s, and the engine's loudness, 0..1.
    pub top: f64,
    pub level: f64,
    /// It runs on tracks, which clatter.
    pub tracks: bool,
}

/// The filter on the noise a kind's blades or tracks chop (`KindSound.chop`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Chop {
    /// `lowpass` or `bandpass`.
    pub kind: ChopFilter,
    /// Its cut-off or middle, Hz.
    pub hz: f64,
}

/// The kind of filter a chop goes through.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChopFilter {
    Lowpass,
    Bandpass,
}

/// How a kind is heard: its chop and its engine, if it has one.
#[derive(Clone, Copy, Debug)]
pub struct KindSound {
    pub kind: u8,
    pub chop: Chop,
    pub engine: Option<Motor>,
}

/// Where each kind's row is in the table, or `u8::MAX` for a kind with none.
const ROWS: [u8; 256] = {
    let mut rows = [u8::MAX; 256];
    let mut n = 0;
    while n < super::table::KINDS.len() {
        rows[super::table::KINDS[n].kind as usize] = n as u8;
        n += 1;
    }
    rows
};

/// How `kind` is heard; a kind the browser has no sound for is a jeep, as its `kindView` says.
pub fn sound_of(kind: u8) -> &'static KindSound {
    let row = match ROWS[usize::from(kind)] {
        u8::MAX => ROWS[usize::from(shared::consts::KIND_JEEP)],
        row => row,
    };
    &super::table::KINDS[usize::from(row)]
}

/// `kind`'s engine, if it has one.
pub fn motor_of(kind: u8) -> Option<&'static Motor> {
    sound_of(kind).engine.as_ref()
}

/// Revs just after an upshift, as a share of the range above idle.
const AFTER_SHIFT: f64 = 0.45;
/// Seconds the throttle is lifted for a shift.
const SHIFT_TIME: f64 = 0.22;
/// Below this share of first gear the clutch still slips.
const LAUNCH: f64 = 0.35;
/// A tyre slipping this much spins free of the ground.
const SPINNING: f64 = 0.45;
/// How long the rev limiter cuts the sparks, and how often, seconds.
const LIMITER_CUT: f64 = 0.04;
const LIMITER_EVERY: f64 = 0.11;

fn clamp(value: f64) -> f64 {
    value.clamp(0.0, 1.0)
}

/// How a vehicle is moving and what state it is in (`SoundInput`).
#[derive(Clone, Copy, Debug)]
#[cfg_attr(test, derive(Deserialize))]
#[cfg_attr(test, serde(rename_all = "camelCase"))]
pub struct SoundInput {
    /// Speed along the nose, m/s, signed; acceleration along it, m/s²; rate of climb, m/s.
    pub speed: f64,
    pub accel: f64,
    pub climb: f64,
    /// How hard the driver works the engine, -1..1 (`Steer.throttle`).
    pub throttle: f64,
    /// Someone drives it and it is not wrecked.
    pub powered: bool,
    pub hp: f64,
    pub max_hp: f64,
    /// Worst tyre slip, 0..1.
    pub slip: f64,
    pub ground: Ground,
    /// On its wheels or tracks, or floating: not flying.
    pub grounded: bool,
    /// Wholly under the water.
    #[cfg_attr(test, serde(default))]
    pub submerged: bool,
    /// A tracked vehicle turning, rad/s.
    pub yaw_rate: f64,
    /// Per-wheel damage (FL, FR, RL, RR), or none while it is whole.
    pub wheels: Option<[f64; 4]>,
    /// A plane's blip switch is cutting the engine.
    #[cfg_attr(test, serde(default))]
    pub cut: bool,
    /// A Sentinel's nozzles firing (`THRUST_*`).
    #[cfg_attr(test, serde(default))]
    pub jets: u8,
    /// A helicopter's rotor speed, a share of its governed speed.
    #[cfg_attr(test, serde(default))]
    pub rotor: Option<f64>,
}

/// Where an engine's revs are: rpm, how hard it pulls, 0..1, and its gear.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RevState {
    pub rpm: f64,
    pub load: f64,
    pub gear: usize,
}

/// The share of the engine a driver asks for: pulling against the way it rolls is the brake.
pub fn gas_of(throttle: f64, speed: f64) -> f64 {
    if speed.abs() > 1.0 && throttle * speed < 0.0 {
        return 0.0;
    }
    clamp(throttle.abs())
}

/// One engine's revs, followed from frame to frame (`Revs`).
#[derive(Clone, Copy, Debug, Default)]
pub struct Revs {
    pub rpm: f64,
    pub gear: usize,
    shifting: f64,
    limiter: f64,
}

impl Revs {
    /// Steps the revs `dt` seconds on for `motor` moving as `input` says.
    pub fn step(&mut self, motor: &Motor, input: &SoundInput, dt: f64) -> RevState {
        let (idle, redline) = (motor.idle, motor.redline);
        let range = redline - idle;
        if !input.powered || input.hp <= 0.0 {
            self.rpm *= (-dt / 0.4).exp();
            self.shifting = 0.0;
            return RevState { rpm: self.rpm, load: 0.0, gear: self.gear };
        }
        if self.rpm < idle * 0.5 && motor.name != Drive::Electric {
            self.rpm = idle;
        }
        let frac = clamp(input.speed.abs() / motor.top);
        let mut gas = gas_of(input.throttle, input.speed);
        let climbing = if input.grounded { (input.climb / 6.0).clamp(0.0, 0.3) } else { 0.0 };
        let mut target;
        let mut follow = range / motor.spin;
        let mut load = gas;
        match motor.name {
            Drive::Gears => {
                let shifts = &motor.shifts;
                let start = |gear: usize| shifts.get(gear).copied().unwrap_or(1.0);
                if self.gear + 1 < shifts.len() && frac >= start(self.gear + 1) {
                    self.gear += 1;
                    self.shifting = SHIFT_TIME;
                } else if self.gear > 0 && frac < start(self.gear) - 0.03 {
                    self.gear -= 1;
                }
                let low = start(self.gear);
                let along = clamp((frac - low) / (start(self.gear + 1) - low));
                let from = if self.gear == 0 { 0.0 } else { AFTER_SHIFT };
                let coupled = idle + range * (from + (1.0 - from) * along);
                let free = idle + range * gas;
                let launching = self.gear == 0 && frac < start(1) * LAUNCH;
                let loose = !input.grounded || input.slip > SPINNING;
                if loose {
                    target = coupled.max(free);
                } else if launching {
                    target = coupled.max(idle + range * gas * 0.55);
                } else {
                    target = coupled;
                    follow *= 4.0;
                }
                load = clamp(gas + climbing);
            }
            Drive::Cvt => {
                let engage = idle + range * 0.5;
                target = if gas > 0.08 { engage + (redline - engage) * clamp(0.45 * gas + 0.55 * frac * gas + if input.slip > SPINNING { 0.3 } else { 0.0 }) } else { idle + range * 0.1 * frac };
                load = clamp(gas + climbing);
            }
            Drive::Electric => {
                target = redline * frac;
                if !input.grounded || input.slip > SPINNING {
                    target = target.max(redline * gas * 0.6);
                }
                follow *= 3.0;
            }
            Drive::Marine => {
                target = idle + range * (0.08 + 0.92 * gas) * (0.85 + 0.15 * frac);
            }
            Drive::Rotary => {
                gas = clamp(0.55 + 0.45 * input.throttle);
                let air = clamp(input.speed.abs() / motor.top);
                target = idle + range * (0.2 + 0.5 * gas + 0.3 * air);
                load = if input.cut { 0.0 } else { clamp(gas + input.climb / 20.0) };
                if input.cut {
                    target = idle + (target - idle) * 0.8;
                }
            }
            Drive::Rotor => {
                load = clamp(0.45 + 0.4 * input.throttle + input.speed.abs() / 60.0 + input.climb.max(0.0) / 12.0);
                target = redline * (0.92 + 0.08 * load);
            }
            Drive::Props => {
                load = clamp(0.3 + input.climb.abs() / 10.0 + input.speed.abs() / 30.0 + 0.2 * gas);
                target = idle + range * load;
                follow *= 3.0;
            }
            Drive::Flat => {
                target = redline * (0.9 + 0.1 * frac);
                load = 1.0;
            }
            Drive::Ion => {
                let set = clamp(input.throttle);
                target = idle + range * (0.25 * set + 0.75 * clamp(input.speed.abs() / motor.top)) + range * 0.15 * clamp(input.climb.abs() / 10.0);
                load = clamp(0.35 + 0.65 * set + input.climb.abs() / 15.0 + input.accel.abs() / 30.0);
            }
        }
        target = target.min(redline);
        if self.shifting > 0.0 {
            self.shifting = (self.shifting - dt).max(0.0);
            load = 0.0;
        }
        let step = follow * dt;
        self.rpm += (target - self.rpm).clamp(-step * 1.3, step * (0.35 + 0.65 * gas.max(0.3)));
        let limited = !matches!(motor.name, Drive::Electric | Drive::Marine | Drive::Rotor | Drive::Flat | Drive::Ion);
        if gas > 0.6 && self.rpm >= redline * 0.985 && limited {
            self.limiter += dt;
            if self.limiter % LIMITER_EVERY < LIMITER_CUT {
                load = 0.0;
                self.rpm -= range * 0.03;
            }
        } else {
            self.limiter = 0.0;
        }
        RevState { rpm: self.rpm, load, gear: self.gear }
    }
}

/// How each layer of a vehicle's sound is heard (`SoundMix`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SoundMix {
    /// The engine's revs, rpm, and how hard it pulls, 0..1, for the synth, and its layer's level.
    pub rpm: f64,
    pub load: f64,
    pub engine: f64,
    /// Beats a second of the blades or the tracks, how loud, and the tone as a share of the kind's.
    pub chop: f64,
    pub chop_level: f64,
    pub chop_tone: f64,
    /// Chance a second the engine drops out for an instant.
    pub stutter: f64,
    /// Tyre squeal, level and centre, Hz.
    pub squeal: f64,
    pub squeal_hz: f64,
    /// The ground's rolling roar, level and cut-off, Hz.
    pub ground: f64,
    pub ground_hz: f64,
    /// The crunch of what it rolls over.
    pub grit: Grit,
    /// A nearly dead engine's hiss, and a bent or lost wheel's rattle.
    pub hiss: f64,
    pub rattle: f64,
    /// A wreck burns; a plane's ignition is cut.
    pub fire: bool,
    pub cut: bool,
}

/// How `ground` is heard rolling under a vehicle (`Rolling`).
#[derive(Clone, Copy, Debug)]
pub struct Rolling {
    pub roll: f64,
    pub roll_hz: f64,
    pub grit: Grit,
    pub squeal: f64,
    pub clank: f64,
    pub clank_hz: f64,
}

/// How `ground` is heard under a vehicle going `speed` m/s with its worst tyre at `slip`; a
/// `tracked` one crunches lower and louder (`rolling`).
pub fn rolling(ground: Ground, speed: f64, slip: f64, tracked: bool) -> Rolling {
    let s = speed.abs();
    let pace = clamp(s / 20.0);
    let churn = 1.0 + 2.0 * clamp(slip);
    let grit = |rate: f64, level: f64, hz: f64, ring: f64, length: f64| Grit { rate, level, hz, ring, length };
    let out = match ground {
        Ground::Tarmac => Rolling { roll: 0.14 * clamp(s / 30.0), roll_hz: 320.0 + 8.0 * s, grit: Grit::SILENT, squeal: 1.0, clank: 1.0, clank_hz: 1.25 },
        Ground::Gravel => Rolling { roll: 0.35 * pace, roll_hz: 650.0 + 25.0 * s, grit: grit(((40.0 + 28.0 * s) * churn).min(900.0), 0.45 * clamp(s / 6.0), 2600.0, 0.6, 3.0), squeal: 0.3, clank: 0.85, clank_hz: 1.0 },
        Ground::Grass => Rolling { roll: 0.22 * pace, roll_hz: 480.0 + 18.0 * s, grit: grit((15.0 + 8.0 * s) * churn, 0.16 * clamp(s / 6.0), 1700.0, 0.3, 6.0), squeal: 0.12, clank: 0.6, clank_hz: 0.7 },
        Ground::Sand => Rolling { roll: 0.28 * pace, roll_hz: 900.0 + 20.0 * s, grit: grit(((120.0 + 30.0 * s) * churn).min(1200.0), 0.22 * clamp(s / 6.0), 4200.0, 0.4, 2.5), squeal: 0.15, clank: 0.55, clank_hz: 0.75 },
        Ground::Mud => Rolling { roll: 0.2 * pace, roll_hz: 300.0 + 10.0 * s, grit: grit((5.0 + 4.0 * s) * churn, 0.55 * clamp(s / 4.0 + slip), 420.0, 1.2, 26.0), squeal: 0.0, clank: 0.45, clank_hz: 0.55 },
        Ground::Snow => Rolling { roll: 0.2 * pace, roll_hz: 600.0 + 15.0 * s, grit: grit((25.0 + 12.0 * s) * churn, 0.38 * clamp(s / 5.0), 1300.0, 1.4, 9.0), squeal: 0.05, clank: 0.5, clank_hz: 0.65 },
        Ground::Ice => Rolling { roll: 0.09 * clamp(s / 20.0), roll_hz: 1800.0, grit: Grit::SILENT, squeal: 0.0, clank: 0.9, clank_hz: 1.15 },
        Ground::Water => Rolling { roll: 0.3 * clamp(s / 12.0), roll_hz: 450.0 + 25.0 * s, grit: grit(1.5 + 0.25 * s, 0.3 * clamp(s / 6.0), 320.0, 0.3, 60.0), squeal: 0.0, clank: 0.0, clank_hz: 1.0 },
    };
    if tracked && out.grit.level > 0.0 {
        return Rolling { grit: Grit { level: (out.grit.level * 1.3).min(1.0), hz: out.grit.hz * 0.8, ..out.grit }, ..out };
    }
    out
}

/// Squeal level for `slip` on `ground` at `speed`.
pub fn squeal_gain(slip: f64, ground: Ground, speed: f64) -> f64 {
    let hard = clamp((slip - 0.15) / 0.6);
    hard * rolling(ground, speed, slip, false).squeal * clamp(speed.abs() / 6.0)
}

/// Whether a vehicle with this engine rolls on wheels or tracks, which squeal and rumble.
fn rolls(drive: Drive) -> bool {
    matches!(drive, Drive::Gears | Drive::Cvt | Drive::Electric | Drive::Rotary)
}

/// What a vehicle with `engine` (none for one without) sounds like, moving as `input` says with
/// its engine at `revs` (`mixOf`).
pub fn mix_of(input: &SoundInput, engine: Option<&Motor>, revs: RevState) -> SoundMix {
    let alive = input.hp > 0.0;
    let quiet = SoundMix {
        rpm: revs.rpm,
        load: 0.0,
        engine: 0.0,
        chop: 0.0,
        chop_level: 0.0,
        chop_tone: 1.0,
        stutter: 0.0,
        squeal: 0.0,
        squeal_hz: 1200.0,
        ground: 0.0,
        ground_hz: 600.0,
        grit: Grit::SILENT,
        hiss: 0.0,
        rattle: 0.0,
        fire: !alive,
        cut: false,
    };
    let Some(engine) = engine.filter(|_| alive) else { return quiet };
    let wheels = input.wheels.unwrap_or_default();
    let lost = if input.wheels.is_some() { wheels.iter().filter(|&&wear| wear >= 255.0).count() } else { 0 } as f64;
    let bent = if input.wheels.is_some() { wheels.iter().filter(|&&wear| (128.0..255.0).contains(&wear)).count() } else { 0 } as f64;
    let mut mix = quiet;
    let moving = input.speed.abs();
    let rolling_now = if input.grounded { clamp(moving / 10.0) } else { 0.0 };
    mix.rattle = (lost * 0.4 * rolling_now + bent * 0.1 * rolling_now).min(0.8);
    let tracked = engine.tracks;
    let under = rolling(input.ground, input.speed, input.slip, tracked);
    if rolls(engine.name) && input.grounded {
        mix.squeal = squeal_gain(input.slip, input.ground, input.speed);
        mix.squeal_hz = 900.0 + 700.0 * clamp(input.slip) + 4.0 * moving;
        mix.ground = under.roll;
        mix.ground_hz = under.roll_hz;
        mix.grit = under.grit;
    }
    if !rolls(engine.name) && input.ground == Ground::Water {
        mix.ground = under.roll;
        mix.ground_hz = under.roll_hz;
        mix.grit = under.grit;
    }
    if input.submerged {
        mix.squeal = 0.0;
        mix.grit = Grit::SILENT;
        mix.ground = 0.25 * clamp(moving / 8.0);
        mix.ground_hz = 180.0 + 10.0 * moving;
    }
    if tracked && input.grounded {
        mix.chop = 5.0 + 1.5 * moving;
        mix.chop_level = 0.9 * clamp(moving / 4.0) * under.clank;
        mix.chop_tone = under.clank_hz;
        if moving < 3.0 && input.yaw_rate.abs() > 0.25 && input.ground != Ground::Water {
            mix.squeal = mix.squeal.max(0.35 * clamp((input.yaw_rate.abs() - 0.25) / 0.5) * under.squeal + 0.08);
            mix.squeal_hz = 1900.0;
        }
    }
    if matches!(engine.name, Drive::Rotary | Drive::Ion) && !input.grounded {
        mix.ground = 0.6 * clamp(moving / engine.top).powf(1.5);
        mix.ground_hz = 250.0 + 30.0 * moving;
        mix.grit = Grit::SILENT;
    }
    if engine.name == Drive::Rotor
        && let Some(rotor) = input.rotor
    {
        mix.chop = rotor * (9.0 + 6.0 * if input.powered { revs.load } else { 0.3 });
        mix.chop_level = clamp(rotor * 1.2);
        mix.chop_tone = 1.0;
    }
    if !input.powered {
        return mix;
    }
    mix.rpm = revs.rpm;
    mix.load = revs.load;
    mix.engine = engine.level;
    mix.cut = input.cut && engine.name == Drive::Rotary;
    if engine.name == Drive::Rotor {
        mix.chop = input.rotor.unwrap_or(revs.rpm / engine.redline) * (9.0 + 6.0 * revs.load);
        mix.chop_level = 1.0;
        mix.chop_tone = 1.0;
    }
    if engine.name == Drive::Rotary {
        mix.chop = 2.0 * revs.rpm / 60.0;
        mix.chop_level = 0.3;
        mix.chop_tone = 1.0;
    }
    let health = if input.max_hp > 0.0 { input.hp / input.max_hp } else { 1.0 };
    if health < 0.4 {
        mix.stutter = (0.4 - health) / 0.4 * 6.0;
    }
    if health < 0.15 {
        mix.hiss = 0.12 * (1.0 - health / 0.15);
    }
    if input.jets != 0 {
        mix.hiss = mix.hiss.max(if input.jets == 3 { 0.5 } else { 0.35 });
    }
    mix
}
