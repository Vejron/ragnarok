//! What is heard of the vehicles and of what flies, as the browser makes it (`client_core::audible`):
//! each vehicle, projectile, siren and scrape reported as its presenter draws it, then heard once a
//! frame into records of numbers in this module's memory, which `client/src/vehicleaudio.ts` turns
//! into Web Audio writes.

use client_core::audible::{self, Ground, Vehicle};
use wasm_bindgen::prelude::*;

/// How many numbers a voice record holds: id, kind, flags (`audible::heard`), where it is heard
/// (three, the ear for the listener's own), rpm, load, engine, stutter, chop, chop level, chop tone,
/// squeal, squeal Hz, ground, ground Hz, the grit's rate, level, Hz, ring and length, hiss, grind, fire
/// and the crackle's level.
pub const VOICE: usize = 26;
/// How many numbers a held record holds: id, sound (0 motor, 1 whistle, 2 bomb, 3 siren, 4 air raid), flags,
/// where it is (three), Hz and level.
pub const HELD: usize = 8;
/// The most records of each a frame can write: the voices heard and those stopped, the held sounds
/// kept and those let go.
const MOST_VOICES: usize = audible::MAX_VOICES * 2;
const MOST_HELD: usize = (audible::flights::MAX_FLIGHTS + audible::flights::MAX_SIRENS + 2) * 2;

#[wasm_bindgen]
pub struct Audible {
    audible: audible::Audible,
    /// The records the last `hear` wrote; neither ever moves.
    voices: Vec<f64>,
    held: Vec<f64>,
    held_count: u32,
}

impl Default for Audible {
    fn default() -> Self {
        Audible { audible: audible::Audible::new(), voices: vec![0.0; VOICE * MOST_VOICES], held: vec![0.0; HELD * MOST_HELD], held_count: 0 }
    }
}

#[wasm_bindgen]
impl Audible {
    #[wasm_bindgen(constructor)]
    pub fn new() -> Audible {
        Audible::default()
    }

    /// Reports vehicle `id` of `kind` this frame, drawn at `(x, y, z)`, metres, going `(vx, vy, vz)`,
    /// m/s, smoothed; `speed` along its nose, m/s, `accel` along it, m/s², `climb`, m/s, and `yaw_rate`,
    /// rad/s; its driver's `throttle`, its tyres' worst `slip`, its `hp` of `max_hp`; its four wheels'
    /// wear packed a byte each, the front left lowest, 0 while all are whole; what is known of it
    /// (`audible::flag`); its nozzles firing (`THRUST_*`); a helicopter's `rotor` speed, NaN for none;
    /// what it rolls on (`ground`, an index into `looks::ground::Ground::ALL`), and its hull's
    /// `clearance` over the ground under it, metres, infinite with none under it.
    #[allow(clippy::too_many_arguments)]
    pub fn vehicle(
        &mut self,
        id: u32,
        kind: u8,
        x: f64,
        y: f64,
        z: f64,
        vx: f64,
        vy: f64,
        vz: f64,
        speed: f64,
        accel: f64,
        climb: f64,
        yaw_rate: f64,
        throttle: f64,
        slip: f64,
        hp: f64,
        max_hp: f64,
        wheels: u32,
        flags: u32,
        jets: u8,
        rotor: f64,
        ground: u8,
        clearance: f64,
    ) {
        self.audible.vehicle(Vehicle {
            id,
            kind,
            at: [x, y, z],
            velocity: [vx, vy, vz],
            speed,
            accel,
            climb,
            yaw_rate,
            throttle,
            slip,
            hp,
            max_hp,
            wheels: (wheels != 0).then(|| wheels.to_le_bytes()),
            flags,
            jets,
            rotor: (!rotor.is_nan()).then_some(rotor),
            ground: Ground::ALL.get(usize::from(ground)).copied().unwrap_or(Ground::Grass),
            clearance,
        });
    }

    /// Reports projectile `id` of `kind` (`PROJECTILE_*`) at `(x, y, z)`, metres, going `(vx, vy, vz)`,
    /// m/s, this frame.
    #[allow(clippy::too_many_arguments)]
    pub fn projectile(&mut self, id: u32, kind: u8, x: f64, y: f64, z: f64, vx: f64, vy: f64, vz: f64) {
        self.audible.projectile(id, kind, [x, y, z], [vx, vy, vz]);
    }

    /// Vehicle `id`, reported this frame, has its siren on.
    pub fn siren(&mut self, id: u32) {
        self.audible.siren(id);
    }

    /// Bombers are on their way to place `n` of the battle this frame, whose siren is up on the flagpole that stands
    /// at `(x, y, z)`, metres.
    #[wasm_bindgen(js_name = airRaid)]
    pub fn air_raid(&mut self, n: u8, x: f64, y: f64, z: f64) {
        self.audible.air_raid(n, [x, y, z]);
    }

    /// Vehicle `id` scrapes something: it grinds for a moment, running or not.
    pub fn scrape(&mut self, id: u32) {
        self.audible.scrape(id);
    }

    /// Hears what was reported since the last `hear`, `dt` seconds on, by a head at `(ex, ey, ez)`
    /// going `(vx, vy, vz)`, m/s (the seat's vehicle's velocity, or none on foot): how many voice
    /// records it wrote at `outPtr`, `VOICE` numbers each. `held` says how many held records it wrote
    /// at `heldPtr`.
    #[allow(clippy::too_many_arguments)]
    pub fn hear(&mut self, ex: f64, ey: f64, ez: f64, vx: f64, vy: f64, vz: f64, dt: f64) -> u32 {
        let ear = [ex, ey, ez];
        let heard = self.audible.hear(ear, [vx, vy, vz], dt);
        let mut voices = 0;
        for (voice, out) in heard.voices.iter().zip(self.voices.chunks_exact_mut(VOICE)) {
            let tune = &voice.tune;
            let at = tune.at.unwrap_or(ear);
            let grit = &tune.grit;
            out.copy_from_slice(&[
                f64::from(voice.id),
                f64::from(voice.kind),
                f64::from(voice.flags),
                at[0],
                at[1],
                at[2],
                f64::from(tune.rpm),
                f64::from(tune.load),
                f64::from(tune.engine),
                f64::from(tune.stutter),
                f64::from(tune.chop),
                f64::from(tune.chop_level),
                f64::from(tune.chop_tone),
                f64::from(tune.squeal),
                f64::from(tune.squeal_hz),
                f64::from(tune.ground),
                f64::from(tune.ground_hz),
                grit.rate,
                grit.level,
                grit.hz,
                grit.ring,
                grit.length,
                f64::from(tune.hiss),
                f64::from(tune.grind),
                f64::from(tune.fire),
                f64::from(voice.crackle),
            ]);
            voices += 1;
        }
        let mut held = 0;
        for (sound, out) in heard.held.iter().zip(self.held.chunks_exact_mut(HELD)) {
            let told = &sound.told;
            out.copy_from_slice(&[f64::from(sound.id), f64::from(sound.sound.index()), f64::from(sound.flags), told.at[0], told.at[1], told.at[2], f64::from(told.hz), f64::from(told.level)]);
            held += 1;
        }
        self.held_count = held;
        voices
    }

    /// How many held records the last `hear` wrote at `heldPtr`.
    pub fn held(&self) -> u32 {
        self.held_count
    }

    /// Where the voice records are in this module's memory, a byte offset. It never moves.
    #[wasm_bindgen(js_name = outPtr)]
    pub fn out_ptr(&self) -> usize {
        self.voices.as_ptr() as usize
    }

    /// Where the held records are in this module's memory, a byte offset. It never moves.
    #[wasm_bindgen(js_name = heldPtr)]
    pub fn held_ptr(&self) -> usize {
        self.held.as_ptr() as usize
    }

    /// Forgets vehicle `id`: it is gone, and its voice already stopped.
    pub fn forget(&mut self, id: u32) {
        self.audible.forget(id);
    }

    /// Forgets everything: every sound is stopped.
    pub fn clear(&mut self) {
        self.audible.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use client_core::audible::{flag, heard};
    use shared::consts::KIND_JEEP;
    use shared::protocol::PROJECTILE_ROCKET;

    fn jeep(audible: &mut Audible, id: u32, x: f64) {
        audible.vehicle(id, KIND_JEEP, x, 0.0, 0.0, 0.0, 0.0, -10.0, 10.0, 0.0, 0.0, 0.0, 0.6, 0.0, 100.0, 100.0, 0, flag::POWERED | flag::WHEELED | flag::TOUCHING, 0, f64::NAN, 0, 0.3);
    }

    #[test]
    fn a_jeep_is_heard_from_its_start_and_seven_are_six_voices_and_one_gone_is_stopped() {
        let mut audible = Audible::new();
        jeep(&mut audible, 1, 20.0);
        assert_eq!(audible.hear(0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0 / 60.0), 1);
        let record = &audible.voices[..VOICE];
        assert_eq!(record[..6], [1.0, f64::from(KIND_JEEP), f64::from(heard::START), 20.0, 0.0, 0.0]);
        assert!(record[6] > 500.0 && record[8] > 0.0, "it runs: {record:?}");
        jeep(&mut audible, 1, 20.0);
        assert_eq!(audible.hear(0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0 / 60.0), 1);
        assert_eq!(audible.voices[2], 0.0, "and goes on");
        for id in 1..=7 {
            jeep(&mut audible, id, 10.0 * f64::from(id));
        }
        assert_eq!(audible.hear(0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0 / 60.0), 6);
        assert_eq!(audible.hear(0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0 / 60.0), 6);
        assert!(audible.voices.chunks_exact(VOICE).take(6).all(|record| record[2] == f64::from(heard::STOP)));
    }

    #[test]
    fn the_browser_reads_the_records_and_flags_as_this_writes_them() {
        let browser = include_str!("../../../client/src/vehicleaudio.ts");
        let numbers = [("MOST_VOICES", MOST_VOICES), ("MOST_HELD", MOST_HELD)];
        for (name, value) in numbers {
            assert!(browser.contains(&format!("const {name} = {value}\n")), "vehicleaudio.ts's {name} is not {value}");
        }
        let heard = format!(
            "export const HEARD = {{ START: {}, STOP: {}, OWN: {}, CUT: {}, CUT_CHANGED: {}, BLIP: {}, DROP: {}, BURNING: {}, CRACKLE: {} }} as const\n",
            heard::START,
            heard::STOP,
            heard::OWN,
            heard::CUT,
            heard::CUT_CHANGED,
            heard::BLIP,
            heard::DROP,
            heard::BURNING,
            heard::CRACKLE
        );
        assert!(browser.contains(&heard), "vehicleaudio.ts's HEARD is not {heard}");
        let heard_as = format!(
            "export const HEARD_AS = {{ OWN: {}, POWERED: {}, WHEELED: {}, TOUCHING: {}, SUBMERGED: {}, CUT: {} }} as const\n",
            flag::OWN,
            flag::POWERED,
            flag::WHEELED,
            flag::TOUCHING,
            flag::SUBMERGED,
            flag::CUT
        );
        assert!(browser.contains(&heard_as), "vehicleaudio.ts's HEARD_AS is not {heard_as}");
        let numbers = [
            ("HEARING", audible::HEARING.to_string()),
            ("SPEED_OF_SOUND", audible::SPEED_OF_SOUND.to_string()),
            ("CUT_LEVEL", audible::CUT_LEVEL.to_string()),
            ("SIREN_LOW", audible::flights::SIREN_TONES[0].to_string()),
            ("WAIL_LOW", audible::flights::AIR_RAID_TONES[0].to_string()),
            ("HELD_SIREN", audible::flights::Sound::Siren.index().to_string()),
            ("HELD_AIR_RAID", audible::flights::Sound::AirRaid.index().to_string()),
        ];
        for (name, value) in numbers {
            assert!(browser.contains(&format!("const {name} = {value}\n")), "vehicleaudio.ts's {name} is not {value}");
        }
    }

    #[test]
    fn the_browser_numbers_each_ground_as_this_reads_it() {
        let browser = include_str!("../../../client/src/sim/groundsound.ts");
        let names: Vec<String> = Ground::ALL.iter().map(|ground| format!("'{}'", ground.name())).collect();
        let grounds = format!("export const GROUNDS: readonly Ground[] = [{}]\n", names.join(", "));
        assert!(browser.contains(&grounds), "groundsound.ts's GROUNDS is not {grounds}");
        let index: Vec<String> = Ground::ALL.iter().enumerate().map(|(k, ground)| format!("{}: {k}", ground.name())).collect();
        let index = format!("= {{ {} }}\n", index.join(", "));
        assert!(browser.contains(&index), "groundsound.ts's GROUND_INDEX is not {index}");
    }

    #[test]
    fn a_rocket_is_held_as_a_motor() {
        let mut audible = Audible::new();
        audible.projectile(9, PROJECTILE_ROCKET, 0.0, 10.0, -50.0, 0.0, 0.0, 100.0);
        assert_eq!(audible.hear(0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0 / 60.0), 0);
        assert_eq!(audible.held(), 1);
        assert_eq!(audible.held[..6], [9.0, 0.0, f64::from(heard::START), 0.0, 10.0, -50.0]);
        assert!(audible.held[6] > 1400.0 && audible.held[7] > 0.0, "closing, it is heard higher: {:?}", &audible.held[..HELD]);
    }
}
