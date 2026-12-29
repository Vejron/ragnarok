//! How each vehicle kind is heard: its engine, how that engine's revs follow the throttle and the
//! wheels, and the filter on the noise its blades or tracks chop. Both clients read it: the Quest
//! through `client_core::audible`, the browser from `looks.generated.json` (`soundOf` in
//! `render/looks.ts`), and each makes the sound with its own synth, held to the other's by
//! `quest-engines.spec.ts`.

use shared::consts::*;
use shared::vehicles::*;

/// How an engine's revs follow the throttle and the wheels .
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

/// How an engine is built, for the sound it makes: each client's `EngineSynth` makes it (the browser's
/// `sound/enginesynth.ts`, the Quest's `synth.rs`).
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
/// formants, their pitch wavering and following the revs .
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

/// An engine: how its revs move and how it sounds .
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
    /// Top speed, m/s (the kind's own `MAX_SPEED` mostly), and the engine's loudness, 0..1.
    pub top: f32,
    pub level: f64,
    /// It runs on tracks, which clatter.
    pub tracks: bool,
}

/// The filter on the noise a kind's blades or tracks chop .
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

/// An engine with nothing of a piston engine's: what every engine below changes.
const NONE: SynthSpec = SynthSpec {
    cylinders: 0.0,
    stroke: 4,
    firing: None,
    imbalance: 0.0,
    jitter: 0.0,
    pulse: 1.0,
    knock: 0.0,
    pipe: 0.5,
    resonance: 0.0,
    body: 400.0,
    intake: 0.0,
    mech: 0.0,
    crackle: 0.0,
    whine: 0.0,
    whine_ratio: 1.0,
    roar: 0.0,
    roar_hz: 1000.0,
    gain: 1.0,
    howl: None,
};

/// The chopped noise's filter for a kind with no blades or tracks to speak of.
const PLAIN_CHOP: Chop = Chop { kind: ChopFilter::Lowpass, hz: 260.0 };

/// The sound of a kind with no engine: legs or a towed gun.
const SILENT: KindSound = KindSound { kind: 0, chop: PLAIN_CHOP, engine: None };

/// The Centurion's Rolls-Royce Meteor: a 27-litre petrol V12 off a Spitfire, deep, smooth and slow to
/// rev, through long pipes.
pub const METEOR_V12: SynthSpec = SynthSpec { cylinders: 12.0, imbalance: 0.3, jitter: 0.15, pulse: 3.5, pipe: 2.8, resonance: 0.62, body: 170.0, intake: 0.35, mech: 0.12, crackle: 0.45, whine: 0.05, whine_ratio: 9.0, gain: 1.3, ..NONE };

/// The Spitfire's Rolls-Royce Merlin, the same V12 with its supercharger, out through twelve short stubs: a
/// harder, higher note than a tank's, the supercharger's whine over it, and a crackle as the throttle shuts.
pub const MERLIN_V12: SynthSpec = SynthSpec { pulse: 2.8, pipe: 0.9, resonance: 0.5, body: 260.0, crackle: 0.6, whine: 0.16, whine_ratio: 14.0, ..METEOR_V12 };

/// The Pe-2's two Klimov V12s, one either side: the Merlin's note with a slow uneven beat in it, as one gains on
/// the other, and less of the supercharger.
pub const TWIN_V12: SynthSpec = SynthSpec { imbalance: 0.5, jitter: 0.25, pipe: 1.2, body: 210.0, whine: 0.08, gain: 1.4, ..MERLIN_V12 };

/// The Strv 103's six-cylinder diesel with its Boeing gas turbine whining over it: the two run
/// together.
pub const DIESEL_AND_TURBINE: SynthSpec = SynthSpec { cylinders: 6.0, imbalance: 0.22, jitter: 0.2, pulse: 2.5, knock: 0.6, pipe: 1.6, resonance: 0.5, body: 220.0, intake: 0.3, mech: 0.3, whine: 0.4, whine_ratio: 40.0, roar: 0.28, roar_hz: 2600.0, gain: 1.15, ..NONE };

/// A turbocharged V12 diesel, as a modern main battle tank has: deep and smooth, with a turbine's whine
/// over it.
pub const DIESEL_V12: SynthSpec = SynthSpec { cylinders: 12.0, imbalance: 0.2, jitter: 0.15, pulse: 2.8, knock: 0.35, pipe: 2.2, resonance: 0.55, body: 170.0, intake: 0.4, mech: 0.2, whine: 0.28, whine_ratio: 30.0, roar: 0.12, roar_hz: 2400.0, gain: 1.25, ..NONE };

/// A big turbocharged V8 diesel (the Strf 90's Scania): a heavy, lumpy beat with the turbo's whistle.
pub const DIESEL_V8: SynthSpec = SynthSpec { cylinders: 8.0, imbalance: 0.32, jitter: 0.2, pulse: 2.5, knock: 0.5, pipe: 1.8, resonance: 0.55, body: 200.0, intake: 0.4, mech: 0.25, whine: 0.16, whine_ratio: 22.0, roar: 0.08, roar_hz: 3000.0, gain: 1.15, ..NONE };

/// A six-cylinder truck diesel (the Pbv 302's Volvo, the AMV's Scania, the RG-32's Steyr): a steady clattering drone.
pub const DIESEL_SIX: SynthSpec = SynthSpec { cylinders: 6.0, imbalance: 0.25, jitter: 0.2, pulse: 2.4, knock: 0.55, pipe: 1.5, resonance: 0.5, body: 220.0, intake: 0.35, mech: 0.3, whine: 0.1, whine_ratio: 18.0, gain: 1.15, ..NONE };

/// A city bus's diesel, under the back seats: low and soft, with a turbo sigh.
pub const BUS_DIESEL: SynthSpec = SynthSpec { imbalance: 0.2, knock: 0.4, pipe: 2.4, body: 160.0, whine: 0.12, whine_ratio: 20.0, ..DIESEL_SIX };

/// An old saloon's petrol four: a plain, slightly uneven drone with an exhaust that has seen better
/// days.
pub const PETROL_FOUR: SynthSpec = SynthSpec { cylinders: 4.0, imbalance: 0.2, jitter: 0.15, pulse: 1.8, pipe: 1.2, resonance: 0.55, body: 330.0, intake: 0.45, mech: 0.25, crackle: 0.15, gain: 1.1, ..NONE };

/// A Saab's turbo four: a hard, even drone with the turbo's whistle and rush over it once it spools.
pub const TURBO_FOUR: SynthSpec = SynthSpec { imbalance: 0.12, jitter: 0.1, crackle: 0.05, whine: 0.22, whine_ratio: 24.0, roar: 0.1, roar_hz: 2800.0, ..PETROL_FOUR };

/// A van's flat four under the back floor: a chattering, off-beat thrum.
pub const BOXER_FOUR: SynthSpec = SynthSpec { cylinders: 4.0, imbalance: 0.4, jitter: 0.2, pulse: 1.6, pipe: 1.0, resonance: 0.6, body: 280.0, intake: 0.35, mech: 0.4, crackle: 0.05, gain: 1.1, ..NONE };

/// A jeep's petrol straight six: smooth, with a growl when it is pushed.
pub const PETROL_SIX: SynthSpec = SynthSpec { cylinders: 6.0, imbalance: 0.1, jitter: 0.1, pulse: 2.0, pipe: 1.6, resonance: 0.5, body: 300.0, intake: 0.5, mech: 0.2, crackle: 0.1, gain: 1.1, ..NONE };

/// A sports car's cross-plane V8: the uneven burble at idle, a hard bark revved, and crackles off the
/// throttle.
pub const PETROL_V8: SynthSpec = SynthSpec { cylinders: 8.0, imbalance: 0.45, jitter: 0.12, pulse: 1.6, pipe: 1.1, resonance: 0.65, intake: 0.6, mech: 0.2, crackle: 0.9, gain: 1.05, ..NONE };

/// A snowmobile's two-stroke twin with its tuned pipe: the high, angry "ring-ding".
pub const TWO_STROKE_TWIN: SynthSpec = SynthSpec { cylinders: 2.0, stroke: 2, firing: Some(&[0.0, 0.5]), imbalance: 0.15, jitter: 0.3, pipe: 0.9, resonance: 0.75, body: 600.0, intake: 0.5, mech: 0.05, crackle: 0.3, ..NONE };

/// A lawnmower-sized single two-stroke: a thin, buzzing rasp.
pub const TWO_STROKE_SINGLE: SynthSpec = SynthSpec { cylinders: 1.0, stroke: 2, jitter: 0.35, pulse: 0.8, resonance: 0.5, body: 700.0, intake: 0.4, mech: 0.05, gain: 0.95, ..NONE };

/// A loitering drone's pusher two-stroke, with its propeller's buzz.
pub const PUSHER_TWO_STROKE: SynthSpec = SynthSpec { jitter: 0.25, pipe: 0.35, resonance: 0.4, body: 900.0, roar: 0.1, roar_hz: 3000.0, ..TWO_STROKE_SINGLE };

/// A 1910s rotary: nine cylinders spinning with the propeller, no pipes, rattling, popping when the
/// blip switch cuts it.
pub const ROTARY_NINE: SynthSpec = SynthSpec { cylinders: 9.0, imbalance: 0.2, jitter: 0.25, pulse: 3.0, pipe: 0.4, resonance: 0.3, body: 500.0, intake: 0.2, mech: 0.5, crackle: 0.5, gain: 1.2, ..NONE };

/// A 1920s seven-cylinder radial: deeper and steadier than the rotary, with stub pipes.
pub const RADIAL_SEVEN: SynthSpec = SynthSpec { cylinders: 7.0, imbalance: 0.2, jitter: 0.2, pulse: 3.5, pipe: 0.7, resonance: 0.35, body: 380.0, intake: 0.25, mech: 0.35, crackle: 0.25, gain: 1.2, ..NONE };

/// A helicopter's turboshaft: a high whine over the roar of its exhaust.
pub const TURBOSHAFT: SynthSpec = SynthSpec { whine: 0.5, whine_ratio: 4.0, roar: 0.55, roar_hz: 1500.0, gain: 2.4, ..NONE };

/// The transport plane's two turboprops: more roar than whine, with their propellers beating under it.
pub const TURBOPROP: SynthSpec = SynthSpec { whine: 0.3, whine_ratio: 3.0, roar: 0.8, roar_hz: 1100.0, gain: 2.4, ..NONE };

/// A drone's four motors and their props: a thin whine with a breath of wash.
pub const DRONE_MOTORS: SynthSpec = SynthSpec { whine: 0.7, whine_ratio: 2.0, roar: 0.25, roar_hz: 4000.0, gain: 3.0, ..NONE };

/// A rocket motor: all roar.
pub const ROCKET: SynthSpec = SynthSpec { roar: 1.0, roar_hz: 2200.0, gain: 1.2, ..NONE };

/// A strong electric motor (the Roadster's): a clean whine climbing with the speed, and the gears'
/// hiss.
pub const ELECTRIC: SynthSpec = SynthSpec { whine: 0.9, whine_ratio: 5.0, roar: 0.05, roar_hz: 6000.0, gain: 4.0, ..NONE };

/// A golf cart's small motor: a faint whine.
pub const SMALL_ELECTRIC: SynthSpec = SynthSpec { whine: 0.5, whine_ratio: 8.0, gain: 4.0, ..NONE };

/// A submarine's electric motors: a low hum.
pub const SUB_MOTORS: SynthSpec = SynthSpec { whine: 0.6, whine_ratio: 6.0, gain: 4.0, ..NONE };

/// A big three-cylinder two-stroke outboard (the raft's): a high, raspy snarl through its leg's
/// exhaust.
pub const OUTBOARD: SynthSpec = SynthSpec { cylinders: 3.0, stroke: 2, imbalance: 0.15, jitter: 0.25, pulse: 1.2, pipe: 0.7, resonance: 0.6, body: 520.0, intake: 0.45, mech: 0.1, crackle: 0.2, roar: 0.12, roar_hz: 1800.0, gain: 1.05, ..NONE };

/// The Stridsbåt 90's two V8 diesels, sixteen cylinders between them, and the roar of their waterjets.
pub const TWIN_DIESEL_JETS: SynthSpec = SynthSpec { cylinders: 16.0, imbalance: 0.3, knock: 0.4, pipe: 2.0, body: 220.0, whine: 0.2, whine_ratio: 25.0, roar: 0.35, roar_hz: 1200.0, ..DIESEL_V8 };

/// An Ion's twin ion engines: a turbine's whine and rush under a howl that screams as it goes by, two
/// voices a semitone apart grinding through a hoarse, open formant, wavering as it goes.
pub const ION_ENGINES: SynthSpec = SynthSpec { whine: 0.25, whine_ratio: 60.0, roar: 0.25, roar_hz: 1800.0, gain: 2.6, howl: Some(Howl { level: 1.0, ratio: 32.0, detune: 1.06, formants: [1700.0, 3900.0], q: 6.0, breath: 0.5, waver: 5.5, depth: 0.015 }), ..NONE };

/// An Anvil's engines: the Ion's howl an octave and more down and darker, with more of the turbine's
/// rush under it.
pub const ANVIL_ENGINES: SynthSpec = SynthSpec { whine: 0.2, whine_ratio: 40.0, roar: 0.4, roar_hz: 900.0, gain: 2.8, howl: Some(Howl { level: 0.8, ratio: 20.0, detune: 1.04, formants: [900.0, 2400.0], q: 5.0, breath: 0.6, waver: 3.5, depth: 0.012 }), ..NONE };

/// Every vehicle kind's sound.
pub const KINDS: &[KindSound] = &[
    KindSound {
        kind: KIND_JEEP,
        chop: PLAIN_CHOP,
        engine: Some(Motor { name: Drive::Gears, synth: SynthSpec { pipe: 1.5, body: 300.0, crackle: 0.3, ..PETROL_V8 }, idle: 700.0, redline: 4500.0, spin: 0.8, shifts: &[0.0, 0.24, 0.48, 0.74], top: jeep::JEEP_MAX_SPEED, level: 0.4, tracks: false }),
    },
    // Slow to rev, through a five-speed Merritt-Brown box.
    KindSound {
        kind: KIND_TANK,
        chop: Chop { kind: ChopFilter::Bandpass, hz: 650.0 },
        engine: Some(Motor { name: Drive::Gears, synth: METEOR_V12, idle: 500.0, redline: 2550.0, spin: 2.6, shifts: &[0.0, 0.18, 0.38, 0.62], top: tank::TANK_MAX_SPEED, level: 0.55, tracks: true }),
    },
    // The turbine spools up slowly once the pilot is in, then holds its speed.
    // No wheels: its rotor blows the dust up when it is low.
    KindSound {
        kind: KIND_HELI,
        chop: PLAIN_CHOP,
        engine: Some(Motor { name: Drive::Rotor, synth: TURBOSHAFT, idle: 0.0, redline: 30000.0, spin: 3.0, shifts: &[0.0], top: 60.0, level: 0.45, tracks: false }),
    },
    // The GT/E's injected two-litre four, wound out hard: crackles off the throttle.
    KindSound {
        kind: KIND_SPORTS,
        chop: PLAIN_CHOP,
        engine: Some(Motor { name: Drive::Gears, synth: SynthSpec { pipe: 1.0, crackle: 0.6, ..PETROL_FOUR }, idle: 850.0, redline: 6500.0, spin: 0.5, shifts: &[0.0, 0.17, 0.34, 0.53, 0.75], top: sports::SPORTS_MAX_SPEED, level: 0.42, tracks: false }),
    },
    // The propeller beats low.
    KindSound {
        kind: KIND_PLANE,
        chop: Chop { kind: ChopFilter::Bandpass, hz: 220.0 },
        engine: Some(Motor { name: Drive::Rotary, synth: ROTARY_NINE, idle: 600.0, redline: 1350.0, spin: 1.2, shifts: &[0.0], top: 45.0, level: 0.5, tracks: false }),
    },
    // A car's wheel points, high under its hull, which only touch when it lies fallen.
    KindSound { kind: KIND_WALKER, ..SILENT },
    // Two forward gears; the turbine is heard over the diesel all the time.
    KindSound {
        kind: KIND_STRV,
        chop: Chop { kind: ChopFilter::Bandpass, hz: 650.0 },
        engine: Some(Motor { name: Drive::Gears, synth: DIESEL_AND_TURBINE, idle: 650.0, redline: 2400.0, spin: 1.6, shifts: &[0.0, 0.45], top: strv::STRV_MAX_SPEED, level: 0.5, tracks: true }),
    },
    // Its wheels mark the ground as a car's do while it is towed.
    KindSound { kind: KIND_MORTAR, ..SILENT },
    // An electric motor: a clean whine and its gears' hiss, no combustion, and one gear.
    // Nothing comes out of an electric motor.
    KindSound {
        kind: KIND_ROADSTER,
        chop: PLAIN_CHOP,
        engine: Some(Motor { name: Drive::Electric, synth: ELECTRIC, idle: 0.0, redline: 18000.0, spin: 0.5, shifts: &[0.0], top: roadster::ROADSTER_MAX_SPEED, level: 0.25, tracks: false }),
    },
    // A car's wheel points, which touch only when it lands.
    KindSound {
        kind: KIND_DRONE,
        chop: PLAIN_CHOP,
        engine: Some(Motor { name: Drive::Props, synth: DRONE_MOTORS, idle: 6000.0, redline: 12000.0, spin: 0.3, shifts: &[0.0], top: 30.0, level: 0.2, tracks: false }),
    },
    // A car's wheel points, high under its hull, which only touch when it lies fallen.
    KindSound { kind: KIND_HEN, ..SILENT },
    // A car's wheel points, which touch only when it comes down.
    KindSound {
        kind: KIND_LOITER,
        chop: PLAIN_CHOP,
        engine: Some(Motor { name: Drive::Flat, synth: PUSHER_TWO_STROKE, idle: 5000.0, redline: 7500.0, spin: 0.5, shifts: &[0.0], top: 45.0, level: 0.4, tracks: false }),
    },
    // Its wheels mark the ground as a car's do while it is towed.
    KindSound { kind: KIND_PAK, ..SILENT },
    // A car's wheel points, high under its hull, which only touch when it lies fallen.
    KindSound { kind: KIND_TUPP, ..SILENT },
    // A belt drive has no gears: the revs climb once and hold while the speed builds, over the track's clatter.
    KindSound {
        kind: KIND_SNOWMOBILE,
        chop: PLAIN_CHOP,
        engine: Some(Motor { name: Drive::Cvt, synth: TWO_STROKE_TWIN, idle: 1500.0, redline: 8200.0, spin: 0.35, shifts: &[0.0], top: snowmobile::SNOWMOBILE_MAX_SPEED, level: 0.4, tracks: true }),
    },
    // No wheels: she floats, and carves a wake.
    // A small DC motor and its reduction gear: a thin whine that climbs with the speed, and soft.
    KindSound {
        kind: KIND_GOLF_CART,
        chop: PLAIN_CHOP,
        engine: Some(Motor { name: Drive::Electric, synth: SMALL_ELECTRIC, idle: 0.0, redline: 4500.0, spin: 0.5, shifts: &[0.0], top: golf_cart::GOLF_CART_MAX_SPEED, level: 0.12, tracks: false }),
    },
    KindSound {
        kind: KIND_RG32,
        chop: PLAIN_CHOP,
        engine: Some(Motor { name: Drive::Gears, synth: DIESEL_SIX, idle: 700.0, redline: 3400.0, spin: 1.2, shifts: &[0.0, 0.2, 0.42, 0.68], top: rg32::RG32_MAX_SPEED, level: 0.42, tracks: false }),
    },
    // Electric motors under water: a low hum.
    // No wheels: it carves a wake while it runs on the surface.
    KindSound {
        kind: KIND_SUBMARINE,
        chop: PLAIN_CHOP,
        engine: Some(Motor { name: Drive::Marine, synth: SUB_MOTORS, idle: 0.0, redline: 1800.0, spin: 2.0, shifts: &[0.0], top: submarine::SUB_MAX_SPEED, level: 0.12, tracks: false }),
    },
    KindSound {
        kind: KIND_MISSILE,
        chop: Chop { kind: ChopFilter::Bandpass, hz: 900.0 },
        engine: Some(Motor { name: Drive::Flat, synth: ROCKET, idle: 0.0, redline: 6000.0, spin: 0.2, shifts: &[0.0], top: missile::MISSILE_SPEED, level: 0.5, tracks: false }),
    },
    KindSound {
        kind: KIND_GMLRS,
        chop: Chop { kind: ChopFilter::Bandpass, hz: 800.0 },
        engine: Some(Motor { name: Drive::Flat, synth: ROCKET, idle: 0.0, redline: 6000.0, spin: 0.2, shifts: &[0.0], top: gmlrs::GMLRS_SPEED, level: 0.6, tracks: false }),
    },
    // A radial turning slower than the Camel's rotary: a deeper drone, and the propeller beats low.
    KindSound {
        kind: KIND_SEAPLANE,
        chop: Chop { kind: ChopFilter::Bandpass, hz: 180.0 },
        engine: Some(Motor { name: Drive::Rotary, synth: RADIAL_SEVEN, idle: 550.0, redline: 1900.0, spin: 1.3, shifts: &[0.0], top: 38.0, level: 0.5, tracks: false }),
    },
    KindSound {
        kind: KIND_STRF,
        chop: Chop { kind: ChopFilter::Bandpass, hz: 720.0 },
        engine: Some(Motor { name: Drive::Gears, synth: DIESEL_V8, idle: 600.0, redline: 2300.0, spin: 1.6, shifts: &[0.0, 0.22, 0.45, 0.7], top: strf::STRF_MAX_SPEED, level: 0.5, tracks: true }),
    },
    // A tiny single-cylinder two-stroke, a lawnmower's: a thin buzz that is soon at its top and holds
    // there however fast the slope takes the sled.
    KindSound {
        kind: KIND_SNOWRACER,
        chop: PLAIN_CHOP,
        engine: Some(Motor { name: Drive::Cvt, synth: TWO_STROKE_SINGLE, idle: 2200.0, redline: 7000.0, spin: 0.3, shifts: &[0.0], top: snowracer::SNOWRACER_MAX_SPEED, level: 0.2, tracks: false }),
    },
    // A car's wheel points, far up under its torso, which only touch when it lies fallen. Its reactor is in its chest.
    KindSound { kind: KIND_TITAN, ..SILENT },
    // A big diesel at the back: a low drone, slow through its gears.
    KindSound {
        kind: KIND_BUS,
        chop: PLAIN_CHOP,
        engine: Some(Motor { name: Drive::Gears, synth: BUS_DIESEL, idle: 550.0, redline: 2100.0, spin: 1.8, shifts: &[0.0, 0.22, 0.48, 0.74], top: bus::BUS_MAX_SPEED, level: 0.4, tracks: false }),
    },
    KindSound {
        kind: KIND_PBV,
        chop: Chop { kind: ChopFilter::Bandpass, hz: 660.0 },
        engine: Some(Motor { name: Drive::Gears, synth: DIESEL_SIX, idle: 650.0, redline: 2600.0, spin: 1.4, shifts: &[0.0, 0.25, 0.5, 0.75], top: pbv::PBV_MAX_SPEED, level: 0.48, tracks: true }),
    },
    KindSound {
        kind: KIND_AMV,
        chop: Chop { kind: ChopFilter::Lowpass, hz: 300.0 },
        engine: Some(Motor { name: Drive::Gears, synth: SynthSpec { whine: 0.2, whine_ratio: 22.0, ..DIESEL_SIX }, idle: 600.0, redline: 2300.0, spin: 1.4, shifts: &[0.0, 0.2, 0.42, 0.68], top: amv::AMV_MAX_SPEED, level: 0.46, tracks: false }),
    },
    // A big truck's diesel under the cab.
    KindSound {
        kind: KIND_HIMARS,
        chop: Chop { kind: ChopFilter::Lowpass, hz: 320.0 },
        engine: Some(Motor { name: Drive::Gears, synth: DIESEL_SIX, idle: 650.0, redline: 2500.0, spin: 1.4, shifts: &[0.0, 0.2, 0.42, 0.68], top: himars::HIMARS_MAX_SPEED, level: 0.46, tracks: false }),
    },
    // No wheels: it carves a wake, and its waterjets throw spray. Its engines are under the after deck.
    KindSound {
        kind: KIND_CB90,
        chop: Chop { kind: ChopFilter::Bandpass, hz: 500.0 },
        engine: Some(Motor { name: Drive::Marine, synth: TWIN_DIESEL_JETS, idle: 600.0, redline: 2300.0, spin: 1.6, shifts: &[0.0], top: cb90::CB90_MAX_SPEED, level: 0.5, tracks: false }),
    },
    // A big three-cylinder two-stroke outboard: a high, angry snarl that climbs as the raft gets up on the plane.
    // No wheels: it carves a wake, and its propeller throws a rooster tail. Its motor is on the transom.
    KindSound {
        kind: KIND_RAFT,
        chop: PLAIN_CHOP,
        engine: Some(Motor { name: Drive::Marine, synth: OUTBOARD, idle: 900.0, redline: 5800.0, spin: 3.0, shifts: &[0.0], top: raft::RAFT_MAX_SPEED, level: 0.35, tracks: false }),
    },
    // Two small turbines, which wind the rotor up slowly and then hold its speed.
    // No wheels: its rotor blows the dust up when it is low.
    KindSound {
        kind: KIND_AIR_AMBULANCE,
        chop: PLAIN_CHOP,
        engine: Some(Motor { name: Drive::Rotor, synth: TURBOSHAFT, idle: 0.0, redline: 30000.0, spin: 3.0, shifts: &[0.0], top: 70.0, level: 0.4, tracks: false }),
    },
    // Locked into its two lowest gears: the engine screams at 30 km/h, as everyone in town hears.
    KindSound {
        kind: KIND_EPA,
        chop: PLAIN_CHOP,
        engine: Some(Motor { name: Drive::Gears, synth: PETROL_FOUR, idle: 800.0, redline: 4800.0, spin: 0.6, shifts: &[0.0, 0.45], top: epa::EPA_MAX_SPEED, level: 0.42, tracks: false }),
    },
    KindSound {
        kind: KIND_SAAB_900,
        chop: PLAIN_CHOP,
        engine: Some(Motor { name: Drive::Gears, synth: TURBO_FOUR, idle: 850.0, redline: 6000.0, spin: 0.55, shifts: &[0.0, 0.17, 0.34, 0.55, 0.78], top: saab_900::SAAB_900_MAX_SPEED, level: 0.42, tracks: false }),
    },
    KindSound {
        kind: KIND_SAAB_9000,
        chop: PLAIN_CHOP,
        engine: Some(Motor { name: Drive::Gears, synth: TURBO_FOUR, idle: 800.0, redline: 5800.0, spin: 0.55, shifts: &[0.0, 0.18, 0.36, 0.57, 0.8], top: saab_9000::SAAB_9000_MAX_SPEED, level: 0.4, tracks: false }),
    },
    KindSound {
        kind: KIND_VOLVO_240,
        chop: PLAIN_CHOP,
        engine: Some(Motor { name: Drive::Gears, synth: PETROL_FOUR, idle: 750.0, redline: 5200.0, spin: 0.7, shifts: &[0.0, 0.2, 0.42, 0.66], top: volvo_240::VOLVO_240_MAX_SPEED, level: 0.4, tracks: false }),
    },
    KindSound {
        kind: KIND_VOLVO_740,
        chop: PLAIN_CHOP,
        engine: Some(Motor { name: Drive::Gears, synth: PETROL_FOUR, idle: 750.0, redline: 5500.0, spin: 0.65, shifts: &[0.0, 0.19, 0.4, 0.62, 0.84], top: volvo_740::VOLVO_740_MAX_SPEED, level: 0.4, tracks: false }),
    },
    KindSound {
        kind: KIND_GTI,
        chop: PLAIN_CHOP,
        engine: Some(Motor { name: Drive::Gears, synth: PETROL_FOUR, idle: 900.0, redline: 7000.0, spin: 0.5, shifts: &[0.0, 0.16, 0.32, 0.52, 0.75], top: gti::GTI_MAX_SPEED, level: 0.42, tracks: false }),
    },
    KindSound {
        kind: KIND_TRANSPORTER,
        chop: PLAIN_CHOP,
        engine: Some(Motor { name: Drive::Gears, synth: BOXER_FOUR, idle: 800.0, redline: 4800.0, spin: 0.85, shifts: &[0.0, 0.22, 0.46, 0.72], top: transporter::TRANSPORTER_MAX_SPEED, level: 0.42, tracks: false }),
    },
    KindSound {
        kind: KIND_KADETT,
        chop: PLAIN_CHOP,
        engine: Some(Motor { name: Drive::Gears, synth: PETROL_FOUR, idle: 800.0, redline: 6000.0, spin: 0.6, shifts: &[0.0, 0.18, 0.38, 0.6, 0.82], top: kadett::KADETT_MAX_SPEED, level: 0.4, tracks: false }),
    },
    KindSound {
        kind: KIND_OMEGA,
        chop: PLAIN_CHOP,
        engine: Some(Motor { name: Drive::Gears, synth: PETROL_SIX, idle: 750.0, redline: 5800.0, spin: 0.6, shifts: &[0.0, 0.18, 0.38, 0.6, 0.82], top: omega::OMEGA_MAX_SPEED, level: 0.4, tracks: false }),
    },
    KindSound {
        kind: KIND_SIERRA,
        chop: PLAIN_CHOP,
        engine: Some(Motor { name: Drive::Gears, synth: PETROL_FOUR, idle: 800.0, redline: 5800.0, spin: 0.6, shifts: &[0.0, 0.18, 0.38, 0.6, 0.82], top: sierra::SIERRA_MAX_SPEED, level: 0.4, tracks: false }),
    },
    KindSound {
        kind: KIND_ESCORT,
        chop: PLAIN_CHOP,
        engine: Some(Motor { name: Drive::Gears, synth: PETROL_FOUR, idle: 850.0, redline: 5600.0, spin: 0.65, shifts: &[0.0, 0.2, 0.42, 0.66], top: escort::ESCORT_MAX_SPEED, level: 0.4, tracks: false }),
    },
    // The Volvo's four, revving a little higher to its higher top speed.
    KindSound {
        kind: KIND_POLICE_CAR,
        chop: PLAIN_CHOP,
        engine: Some(Motor { name: Drive::Gears, synth: PETROL_FOUR, idle: 750.0, redline: 5600.0, spin: 0.7, shifts: &[0.0, 0.2, 0.42, 0.66], top: police_car::POLICE_CAR_MAX_SPEED, level: 0.4, tracks: false }),
    },
    KindSound {
        kind: KIND_AMBULANCE,
        chop: PLAIN_CHOP,
        engine: Some(Motor { name: Drive::Gears, synth: BOXER_FOUR, idle: 800.0, redline: 4800.0, spin: 0.85, shifts: &[0.0, 0.22, 0.46, 0.72], top: ambulance::AMBULANCE_MAX_SPEED, level: 0.42, tracks: false }),
    },
    KindSound {
        kind: KIND_POLICE_VAN,
        chop: PLAIN_CHOP,
        engine: Some(Motor { name: Drive::Gears, synth: BOXER_FOUR, idle: 800.0, redline: 4800.0, spin: 0.85, shifts: &[0.0, 0.22, 0.46, 0.72], top: police_van::POLICE_VAN_MAX_SPEED, level: 0.42, tracks: false }),
    },
    // A turbocharged V12 diesel through a four-speed automatic: quick to rev and smooth.
    KindSound {
        kind: KIND_STRV122,
        chop: Chop { kind: ChopFilter::Bandpass, hz: 700.0 },
        engine: Some(Motor { name: Drive::Gears, synth: DIESEL_V12, idle: 550.0, redline: 2600.0, spin: 2.2, shifts: &[0.0, 0.2, 0.42, 0.68], top: strv122::STRV122_MAX_SPEED, level: 0.55, tracks: true }),
    },
    // A turbine-smooth electric drive: a clean whine and its gears' hiss, no combustion, and one gear.
    // Nothing comes out of it but its thrusters' air.
    KindSound {
        kind: KIND_SCANNER,
        chop: PLAIN_CHOP,
        engine: Some(Motor { name: Drive::Electric, synth: ELECTRIC, idle: 0.0, redline: 16000.0, spin: 0.5, shifts: &[0.0], top: scanner::SCANNER_MAX_SPEED, level: 0.25, tracks: false }),
    },
    // Two long blades: a deeper, slower beat than the gunship's.
    // No wheels: its rotor blows the dust up when it is low.
    KindSound {
        kind: KIND_HUEY,
        chop: Chop { kind: ChopFilter::Lowpass, hz: 200.0 },
        engine: Some(Motor { name: Drive::Rotor, synth: TURBOSHAFT, idle: 0.0, redline: 30000.0, spin: 2.4, shifts: &[0.0], top: 55.0, level: 0.5, tracks: false }),
    },
    // The howl idles low while it hovers and screams as the throttle opens and it gathers speed.
    // No wheels; the engines are at the back of the ball.
    KindSound {
        kind: KIND_ION,
        chop: PLAIN_CHOP,
        engine: Some(Motor { name: Drive::Ion, synth: ION_ENGINES, idle: 900.0, redline: 2600.0, spin: 1.0, shifts: &[0.0], top: ion::ION_TOP_SPEED, level: 0.6, tracks: false }),
    },
    // A deeper howl than the Ion's, rising as the throttle opens.
    // No wheels; the engines are in the nacelles, the reactor at the back of the spine.
    KindSound {
        kind: KIND_ANVIL,
        chop: PLAIN_CHOP,
        engine: Some(Motor { name: Drive::Ion, synth: ANVIL_ENGINES, idle: 700.0, redline: 2000.0, spin: 1.0, shifts: &[0.0], top: anvil::ANVIL_TOP_SPEED, level: 0.7, tracks: false }),
    },
    // The Anvil's howl, wound higher: two engines in its nacelles.
    KindSound {
        kind: KIND_SKUA,
        chop: PLAIN_CHOP,
        engine: Some(Motor { name: Drive::Ion, synth: ANVIL_ENGINES, idle: 800.0, redline: 2400.0, spin: 1.0, shifts: &[0.0], top: skua::SKUA_TOP_SPEED, level: 0.7, tracks: false }),
    },
    // On its legs its engines are shut: it is heard by its footfalls and its thrusters.
    KindSound { kind: KIND_SKUA_ROBOT, ..SILENT },
    // The propeller beats lower than the Camel's, under its engine's roar.
    KindSound {
        kind: KIND_SPITFIRE,
        chop: Chop { kind: ChopFilter::Bandpass, hz: 180.0 },
        engine: Some(Motor { name: Drive::Rotary, synth: MERLIN_V12, idle: 700.0, redline: 3000.0, spin: 1.6, shifts: &[0.0], top: 52.0, level: 0.6, tracks: false }),
    },
    // A passenger car's diesel in the nose, working hard. Its rubber tracks hum rather than clatter, but they are heard.
    KindSound {
        kind: KIND_BV206,
        chop: Chop { kind: ChopFilter::Bandpass, hz: 780.0 },
        engine: Some(Motor { name: Drive::Gears, synth: DIESEL_SIX, idle: 750.0, redline: 3400.0, spin: 1.1, shifts: &[0.0, 0.25, 0.5, 0.75], top: bv206::BV206_MAX_SPEED, level: 0.42, tracks: true }),
    },
    // Two V12s that never quite keep step, turning slower than the Spitfire's one and louder together, and two
    // propellers beating lower under them.
    KindSound {
        kind: KIND_PE2,
        chop: Chop { kind: ChopFilter::Bandpass, hz: 130.0 },
        engine: Some(Motor { name: Drive::Rotary, synth: TWIN_V12, idle: 600.0, redline: 2500.0, spin: 2.2, shifts: &[0.0], top: 48.0, level: 0.7, tracks: false }),
    },
    // A straight six that has pulled worse loads: revs freely, through four short gears.
    KindSound {
        kind: KIND_ARMY_JEEP,
        chop: PLAIN_CHOP,
        engine: Some(Motor { name: Drive::Gears, synth: SynthSpec { crackle: 0.2, ..PETROL_SIX }, idle: 650.0, redline: 4800.0, spin: 0.6, shifts: &[0.0, 0.2, 0.42, 0.7], top: army_jeep::ARMY_JEEP_MAX_SPEED, level: 0.4, tracks: false }),
    },
    // Two turbines at nearly the same speed whatever is asked of them, and sixteen blades beating low.
    KindSound {
        kind: KIND_CARGO_PLANE,
        chop: Chop { kind: ChopFilter::Bandpass, hz: 110.0 },
        engine: Some(Motor { name: Drive::Rotary, synth: TURBOPROP, idle: 16000.0, redline: 30000.0, spin: 2.8, shifts: &[0.0], top: 44.0, level: 0.75, tracks: false }),
    },
];
