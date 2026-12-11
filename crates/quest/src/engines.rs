//! The vehicles heard: how each one in earshot moves, taken from where it is drawn frame by frame
//! (the browser's `VehicleFx` in `render/tyres.ts`), what that makes its engine and the rest of its
//! sound do (`revs`), and the nearest few, with the listener's own first, kept running in the mixer
//! (`hum`), each told every frame how it runs and where it is (`VehicleSounds.engine` and `end`, and
//! `Voice.apply`, in `vehicleaudio.ts`).

use crate::hum::Tune;
use crate::revs::{Ground, Revs, SoundInput, Table, mix_of};
use crate::sound::{RUNNING, Sound};
use shared::quat::rotate;
use std::collections::HashMap;
use std::f64::consts::{PI, TAU};

/// How far off a vehicle is heard, metres (`HEARING`).
pub const HEARING: f64 = 160.0;
const SPEED_OF_SOUND: f64 = 343.0;
/// How quickly the smoothed speed, acceleration and turn follow, per second (`SMOOTHING`).
const SMOOTHING: f64 = 12.0;
/// Faster than this between two frames is a jump (a respawn, a snapshot after a gap), not speed, m/s.
const JUMP: f64 = 150.0;
/// What of a plane's engine is heard while its blip switch cuts it, and how often it fires a
/// cylinder or two all the same, seconds (`CUT_LEVEL`, `BLIP_EVERY`).
const CUT_LEVEL: f32 = 0.05;
const BLIP_EVERY: f64 = 0.2;
/// How long a hurt engine takes to catch again after it drops out, seconds.
const CATCH: f64 = 0.15;
/// How long a vehicle's highest speed is held as how hard it crashes, seconds.
const PEAK_HELD: f64 = 0.3;

/// A vehicle as it is drawn this frame, and what the server says of it.
#[derive(Clone, Copy, Debug)]
pub struct Seen {
    pub id: u32,
    pub kind: u8,
    /// Where it is, metres, and how it is turned.
    pub position: [f64; 3],
    pub orientation: [f32; 4],
    /// How hard its driver works it, -1..1 (`Steer.throttle`), and its worst tyre's slip, 0..1.
    pub throttle: f32,
    pub slip: f32,
    /// Someone drives it, it is not wrecked and it has fuel.
    pub powered: bool,
    pub hp: f32,
    pub max_hp: f32,
    /// Its wheels' wear (FL, FR, RL, RR) while it is hurt at all.
    pub wheels: Option<[u8; 4]>,
    /// A plane's blip switch cuts it; a Sentinel's nozzles fire (`THRUST_*`); a helicopter's rotor
    /// turns at this share of its governed speed.
    pub cut: bool,
    pub jets: u8,
    pub rotor: Option<f32>,
    /// What it rolls on, whether it touches the ground or floats, and whether it is under water.
    pub ground: Ground,
    pub grounded: bool,
    pub submerged: bool,
    /// The listener sits in it.
    pub own: bool,
}

/// What is followed of one vehicle from frame to frame.
#[derive(Default)]
struct Followed {
    last: Option<[f64; 3]>,
    velocity: [f64; 3],
    speed: f64,
    accel: f64,
    heading: Option<f64>,
    turning: f64,
    revs: Revs,
    /// What of its engine is let through, the blip switch's state and when it next fires.
    stutter: f32,
    cut: bool,
    next_blip: f64,
    /// When a hurt engine last dropped out, to catch again from.
    dropped: Option<f64>,
    /// The crackle of a burning wreck.
    fire: f32,
    /// How much higher it is heard than it runs, from its coming closer or going away.
    doppler: f64,
    /// It runs in the mixer, and whether it was heard as the listener's own.
    running: Option<bool>,
    seen: bool,
    /// The highest speed it had of late, m/s, and how long since it last went that fast, seconds:
    /// how hard a crash was.
    peak: f64,
    held: f64,
}

/// Every vehicle heard, and the listener's own motion for the Doppler shift.
pub struct Engines {
    followed: HashMap<u32, Followed>,
    listener: Option<[f64; 3]>,
    listener_velocity: [f64; 3],
    clock: f64,
    seed: u32,
}

impl Default for Engines {
    fn default() -> Self {
        Self { followed: HashMap::new(), listener: None, listener_velocity: [0.0; 3], clock: 0.0, seed: 0x9e37_79b9 }
    }
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

impl Engines {
    /// The highest speed vehicle `id` had over the last few tenths of a second, m/s: how hard a
    /// crash it has just had was (the browser's `impactSpeed`). Nothing is known of one not heard.
    pub fn impact_speed(&self, id: u32) -> f32 {
        self.followed.get(&id).map_or(0.0, |followed| followed.peak as f32)
    }

    /// 0..1, for the engine's stutters and the fire's crackle.
    fn chance(&mut self) -> f64 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        f64::from(self.seed) / f64::from(u32::MAX)
    }

    /// Hears `seen`, every vehicle drawn this frame, `dt` seconds after the last: the nearest few in
    /// earshot run in the mixer as they move, and those no longer heard fade out.
    pub fn hear(&mut self, sound: &mut Sound, seen: &[Seen], dt: f32) {
        let dt = f64::from(dt).max(1e-4);
        self.clock += dt;
        let ear = sound.ear().position;
        if let Some(last) = self.listener {
            let raw: [f64; 3] = std::array::from_fn(|k| (ear[k] - last[k]) / dt);
            if dot(raw, raw).sqrt() < JUMP {
                let blend = (dt * SMOOTHING).min(1.0);
                self.listener_velocity = std::array::from_fn(|k| self.listener_velocity[k] + (raw[k] - self.listener_velocity[k]) * blend);
            }
        }
        self.listener = Some(ear);
        for followed in self.followed.values_mut() {
            followed.seen = false;
        }
        // Each in earshot, with how far off it is and its Doppler shift.
        let mut heard: Vec<(u32, f64, SoundInput, f64, &Seen)> = Vec::new();
        for vehicle in seen {
            let followed = self.followed.entry(vehicle.id).or_default();
            followed.seen = true;
            let forward = rotate(vehicle.orientation, [0.0, 0.0, -1.0]).map(f64::from);
            if let Some(last) = followed.last {
                let raw: [f64; 3] = std::array::from_fn(|k| (vehicle.position[k] - last[k]) / dt);
                if dot(raw, raw).sqrt() < JUMP {
                    let blend = (dt * SMOOTHING).min(1.0);
                    let along = dot(raw, forward);
                    followed.accel += ((along - followed.speed) / dt - followed.accel) * blend;
                    followed.speed += (along - followed.speed) * blend;
                    followed.velocity = std::array::from_fn(|k| followed.velocity[k] + (raw[k] - followed.velocity[k]) * blend);
                    let speed = dot(followed.velocity, followed.velocity).sqrt();
                    followed.held += dt;
                    if speed >= followed.peak || followed.held > PEAK_HELD {
                        (followed.peak, followed.held) = (speed, 0.0);
                    }
                    let heading = (-forward[0]).atan2(-forward[2]);
                    if let Some(was) = followed.heading {
                        let turned = (heading - was + PI).rem_euclid(TAU) - PI;
                        followed.turning += (turned / dt - followed.turning) * blend;
                    }
                    followed.heading = Some(heading);
                }
            }
            followed.last = Some(vehicle.position);
            let input = SoundInput {
                speed: followed.speed,
                accel: followed.accel,
                climb: followed.velocity[1],
                throttle: f64::from(vehicle.throttle),
                powered: vehicle.powered,
                hp: f64::from(vehicle.hp),
                max_hp: f64::from(vehicle.max_hp),
                slip: f64::from(vehicle.slip.max(0.0)),
                ground: vehicle.ground,
                grounded: vehicle.grounded || vehicle.ground == Ground::Water,
                submerged: vehicle.submerged,
                yaw_rate: followed.turning,
                wheels: vehicle.wheels.map(|wheels| wheels.map(f64::from)),
                cut: vehicle.cut,
                jets: vehicle.jets,
                rotor: vehicle.rotor.map(f64::from),
            };
            // A vehicle neither running nor wrecked makes no sound.
            if !input.powered && input.hp > 0.0 {
                continue;
            }
            let to: [f64; 3] = std::array::from_fn(|k| vehicle.position[k] - ear[k]);
            let distance = if vehicle.own { 0.0 } else { dot(to, to).sqrt() };
            if distance > HEARING {
                continue;
            }
            let doppler = if vehicle.own || distance <= 1.0 {
                1.0
            } else {
                let away = to.map(|c| -c / distance);
                let closing = dot(std::array::from_fn(|k| followed.velocity[k] - self.listener_velocity[k]), away);
                (SPEED_OF_SOUND / (SPEED_OF_SOUND - closing.min(250.0))).clamp(0.8, 1.25)
            };
            heard.push((vehicle.id, distance, input, doppler, vehicle));
        }
        heard.sort_by(|a, b| b.4.own.cmp(&a.4.own).then(a.1.total_cmp(&b.1)));
        let table = Table::get();
        let mut chosen = Vec::with_capacity(RUNNING);
        for (index, &(id, _, input, doppler, vehicle)) in heard.iter().enumerate() {
            let Some(kind) = table.of(vehicle.kind) else { continue };
            let motor = kind.engine.as_ref();
            let state = {
                let followed = self.followed.get_mut(&id).expect("followed above");
                motor.map_or_else(Default::default, |motor| followed.revs.step(motor, &input, dt))
            };
            // Every engine in earshot keeps its revs turning; only the nearest few are heard.
            if index >= RUNNING {
                continue;
            }
            let mix = mix_of(&input, motor, state);
            let (a, b, c) = (self.chance(), self.chance(), self.chance());
            let clock = self.clock;
            let followed = self.followed.get_mut(&id).expect("followed above");
            followed.doppler = doppler;
            // The blip switch cuts the engine at once and it catches as quickly; held in, it still
            // fires a cylinder or two now and then. A badly hurt one drops out for an instant.
            if mix.cut != followed.cut {
                followed.cut = mix.cut;
                followed.stutter = if mix.cut { CUT_LEVEL } else { 1.0 };
                followed.next_blip = clock + BLIP_EVERY;
            } else if mix.cut {
                followed.stutter = if clock >= followed.next_blip {
                    followed.next_blip = clock + BLIP_EVERY + a * 0.12;
                    0.75
                } else {
                    CUT_LEVEL
                };
            } else {
                if mix.stutter > 0.0 && a < mix.stutter * dt {
                    followed.dropped = Some(clock);
                }
                followed.stutter = followed.dropped.map_or(1.0, |at| (0.1 + 0.9 * ((clock - at) / CATCH).min(1.0)) as f32);
            }
            // A wreck burns: a low rumble with crackles on it.
            followed.fire = if mix.fire {
                if b < dt * 26.0 { (0.1 + c * 0.25) as f32 } else { 0.03 + (followed.fire - 0.03) * (-dt / 0.025).exp() as f32 }
            } else {
                followed.fire * (-dt / 0.1).exp() as f32
            };
            let tune = Tune {
                rpm: (mix.rpm * doppler) as f32,
                load: mix.load as f32,
                engine: mix.engine as f32,
                stutter: followed.stutter,
                chop: (mix.chop * doppler).max(1.0) as f32,
                chop_level: mix.chop_level as f32,
                chop_tone: mix.chop_tone as f32,
                squeal: mix.squeal as f32,
                squeal_hz: mix.squeal_hz as f32,
                ground: mix.ground as f32,
                ground_hz: mix.ground_hz as f32,
                grit: mix.grit,
                hiss: mix.hiss as f32,
                grind: (mix.rattle * 0.25) as f32,
                fire: followed.fire,
                at: (!vehicle.own).then_some(vehicle.position),
            };
            // One got into or out of is made again: heard in the seat, or where it is.
            match followed.running {
                Some(own) if own == vehicle.own => sound.tune(id, tune),
                _ => {
                    sound.run(id, kind, tune);
                    followed.running = Some(vehicle.own);
                }
            }
            chosen.push(id);
        }
        for (id, followed) in &mut self.followed {
            if followed.running.is_some() && !chosen.contains(id) {
                sound.stop(*id);
                followed.running = None;
            }
        }
        self.followed.retain(|_, followed| followed.seen);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sound::Ear;
    use shared::consts::{KIND_HELI, KIND_JEEP};
    use shared::quat::NO_TURN;

    fn jeep(id: u32, z: f64) -> Seen {
        Seen {
            id,
            kind: KIND_JEEP,
            position: [0.0, 0.0, z],
            orientation: NO_TURN,
            throttle: 1.0,
            slip: 0.0,
            powered: true,
            hp: 100.0,
            max_hp: 100.0,
            wheels: None,
            cut: false,
            jets: 0,
            rotor: None,
            ground: Ground::Tarmac,
            grounded: true,
            submerged: false,
            own: false,
        }
    }

    #[test]
    fn the_nearest_running_vehicles_are_heard_the_listeners_own_first_and_a_parked_one_not_at_all() {
        let (mut sound, mut mixer) = Sound::new(std::path::Path::new("/nowhere"));
        sound.listen(Ear { position: [0.0; 3], right: [1.0, 0.0, 0.0], ahead: [0.0, 0.0, -1.0] });
        let mut engines = Engines::default();
        // Nine jeeps 10 m apart going along -z, the furthest the listener's own; one parked; one out of earshot.
        let mut seen: Vec<Seen> = (0..9).map(|n| jeep(n, -10.0 * f64::from(n) - 5.0)).collect();
        seen[8].own = true;
        seen.push(Seen { powered: false, ..jeep(20, -3.0) });
        seen.push(jeep(21, -400.0));
        let mut out = vec![0.0; 2048];
        for frame in 0..60 {
            for vehicle in &mut seen {
                vehicle.position[2] -= 0.2;
            }
            engines.hear(&mut sound, &seen, 1.0 / 90.0);
            if frame % 2 == 0 {
                mixer.fill(&mut out);
            }
        }
        let mut running: Vec<u32> = engines.followed.iter().filter(|(_, followed)| followed.running.is_some()).map(|(id, _)| *id).collect();
        running.sort_unstable();
        assert_eq!(running, [0, 1, 2, 3, 4, 8], "its own and the five nearest");
        assert!(engines.followed[&3].speed > 15.0, "going 18 m/s: {}", engines.followed[&3].speed);
        assert!(out.iter().any(|s| s.abs() > 0.01), "and heard");
        // The listener gets out: their jeep is heard where it is now, and is one of the six no more.
        seen[8].own = false;
        engines.hear(&mut sound, &seen, 1.0 / 90.0);
        assert_eq!(engines.followed[&8].running, None);
    }

    #[test]
    fn a_vehicle_coming_closer_is_heard_higher_and_one_going_away_lower() {
        let (mut sound, _mixer) = Sound::new(std::path::Path::new("/nowhere"));
        sound.listen(Ear { position: [0.0; 3], right: [1.0, 0.0, 0.0], ahead: [0.0, 0.0, -1.0] });
        let mut engines = Engines::default();
        let mut heli = Seen { kind: KIND_HELI, rotor: Some(1.0), grounded: false, ..jeep(1, -100.0) };
        // Flying at 40 m/s along -z: towards the listener from behind it, it is coming closer.
        heli.position[2] = 100.0;
        for _ in 0..60 {
            heli.position[2] -= 40.0 / 90.0;
            engines.hear(&mut sound, &[heli], 1.0 / 90.0);
        }
        let closing = engines.followed[&1].doppler;
        // Flown on past the listener, it goes away.
        for _ in 0..360 {
            heli.position[2] -= 40.0 / 90.0;
            engines.hear(&mut sound, &[heli], 1.0 / 90.0);
        }
        let going = engines.followed[&1].doppler;
        assert!(closing > 1.08 && going < 0.93, "closing {closing}, going {going}");
    }
}
