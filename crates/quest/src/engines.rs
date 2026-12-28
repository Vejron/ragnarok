//! The vehicles and what flies, heard: how each vehicle moves, taken from where it is drawn frame by
//! frame (the browser's `VehicleFx` in `render/tyres.ts`), handed with what flies and the sirens to
//! `client_core::audible`, which decides what is heard and how, as it does for the browser; and what it
//! says sent to the mixer: each vehicle's voice run (`hum`), tuned and stopped, and each held sound
//! (`flights::Held`) held and let go.

use client_core::audible::{Audible, Follow, Ground, Vehicle, flag, heard};
use crate::sound::Sound;
use shared::quat::rotate;
use std::collections::HashMap;
use std::f64::consts::{PI, TAU};

/// How quickly the smoothed speed, acceleration and turn follow, per second (`SMOOTHING`).
const SMOOTHING: f64 = 12.0;
/// Faster than this between two frames is a jump (a respawn, a snapshot after a gap), not speed, m/s.
const JUMP: f64 = 150.0;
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
    /// How hard its driver works it, -1..1 (`Steer.throttle`), and its drawn tyres' worst slip, 0..1.
    pub throttle: f32,
    pub slip: f32,
    /// Someone drives it and it is not wrecked.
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
    /// What it rolls on, or the water it floats in.
    pub ground: Ground,
    /// It has wheels or tracks, and one touches the ground (`Tyres::touching`).
    pub wheeled: bool,
    pub touching: bool,
    /// Its hull's underside over the ground under it, metres; infinite with none under it.
    pub clearance: f32,
    /// It is wholly under the water.
    pub submerged: bool,
    /// The listener sits in it.
    pub own: bool,
}

/// What is followed of one vehicle's motion from frame to frame.
#[derive(Default)]
struct Followed {
    last: Option<[f64; 3]>,
    velocity: [f64; 3],
    speed: f64,
    accel: f64,
    heading: Option<f64>,
    turning: f64,
    seen: bool,
    /// The highest speed it had of late, m/s, and how long since it last went that fast, seconds:
    /// how hard a crash was.
    peak: f64,
    held: f64,
}

/// Every vehicle's motion, and what is heard.
#[derive(Default)]
pub struct Engines {
    followed: HashMap<u32, Followed>,
    audible: Audible,
    /// How the head moves, for the Doppler shift: the Quest's ear is the head itself.
    head: Follow,
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

impl Engines {
    /// The highest speed vehicle `id` had over the last few tenths of a second, m/s: how hard a
    /// crash it has just had was (the browser's `impactSpeed`). Nothing is known of one not seen.
    pub fn impact_speed(&self, id: u32) -> f32 {
        self.followed.get(&id).map_or(0.0, |followed| followed.peak as f32)
    }

    /// Projectile `id` of `kind` (`PROJECTILE_*`) is at `at` going `velocity`, m/s, this frame.
    pub fn projectile(&mut self, id: u32, kind: u8, at: [f64; 3], velocity: [f64; 3]) {
        self.audible.projectile(id, kind, at, velocity);
    }

    /// Vehicle `id`, seen this frame, has its siren on.
    pub fn siren(&mut self, id: u32) {
        self.audible.siren(id);
    }

    /// Bombers are on their way to place `n` of the battle this frame, whose siren is up on the flagpole that stands at `foot`.
    pub fn air_raid(&mut self, n: u8, foot: [f64; 3]) {
        self.audible.air_raid(n, foot);
    }

    /// Vehicle `id` scrapes something: it grinds for a moment, running or not.
    pub fn scrape(&mut self, id: u32) {
        self.audible.scrape(id);
    }

    /// Nothing is heard this frame (there is no sound): what was reported for it is let go.
    pub fn unheard(&mut self) {
        self.audible.clear();
        self.head = Follow::default();
    }

    /// Hears `seen`, every vehicle drawn this frame, `dt` seconds after the last, with what flies and
    /// the sirens reported since: the nearest few run in the mixer as they move, and those no longer
    /// heard fade out.
    pub fn hear(&mut self, sound: &mut Sound, seen: &[Seen], dt: f32) {
        let dt = f64::from(dt).max(1e-4);
        for followed in self.followed.values_mut() {
            followed.seen = false;
        }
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
            let flags = [
                (vehicle.own, flag::OWN),
                (vehicle.powered, flag::POWERED),
                (vehicle.wheeled, flag::WHEELED),
                (vehicle.touching, flag::TOUCHING),
                (vehicle.submerged, flag::SUBMERGED),
                (vehicle.cut, flag::CUT),
            ]
            .iter()
            .filter(|(on, _)| *on)
            .fold(0, |flags, (_, flag)| flags | flag);
            self.audible.vehicle(Vehicle {
                id: vehicle.id,
                kind: vehicle.kind,
                at: vehicle.position,
                velocity: followed.velocity,
                speed: followed.speed,
                accel: followed.accel,
                climb: followed.velocity[1],
                yaw_rate: followed.turning,
                throttle: f64::from(vehicle.throttle),
                slip: f64::from(vehicle.slip.max(0.0)),
                hp: f64::from(vehicle.hp),
                max_hp: f64::from(vehicle.max_hp),
                wheels: vehicle.wheels,
                flags,
                jets: vehicle.jets,
                rotor: vehicle.rotor.map(f64::from),
                ground: vehicle.ground,
                clearance: f64::from(vehicle.clearance),
            });
        }
        self.followed.retain(|_, followed| followed.seen);
        let ear = sound.ear().position;
        let heard = self.audible.hear(ear, self.head.follow(ear, dt), dt);
        for voice in heard.voices {
            if voice.flags & heard::STOP != 0 {
                sound.stop(voice.id);
            } else if voice.flags & heard::START != 0 {
                sound.run(voice.id, client_core::audible::sound_of(voice.kind), voice.tune);
            } else {
                sound.tune(voice.id, voice.tune);
            }
        }
        for held in heard.held {
            if held.flags & heard::STOP != 0 {
                sound.release(held.id);
            } else {
                sound.hold(held.id, held.sound, held.told);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sound::Ear;
    use shared::consts::KIND_JEEP;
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
            wheeled: true,
            touching: true,
            clearance: 0.3,
            submerged: false,
            own: false,
        }
    }

    #[test]
    fn the_nearest_running_vehicles_are_heard_and_their_motion_followed_from_where_they_are_drawn() {
        let (mut sound, mut mixer) = Sound::new(std::path::Path::new("/nowhere"));
        sound.listen(Ear { position: [0.0; 3], right: [1.0, 0.0, 0.0], ahead: [0.0, 0.0, -1.0] });
        let mut engines = Engines::default();
        // Nine jeeps 10 m apart going along -z at 18 m/s, the furthest the listener's own.
        let mut seen: Vec<Seen> = (0..9).map(|n| jeep(n, -10.0 * f64::from(n) - 5.0)).collect();
        seen[8].own = true;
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
        assert!(engines.followed[&3].speed > 15.0, "going 18 m/s: {}", engines.followed[&3].speed);
        assert!((engines.impact_speed(3) - 18.0).abs() < 1.0, "{}", engines.impact_speed(3));
        assert!(out.iter().any(|s| s.abs() > 0.01), "and heard");
    }
}
