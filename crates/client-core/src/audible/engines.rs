//! The vehicles heard: those running, wrecked or scraping in earshot, the listener's own first and
//! then the nearest `MAX_VOICES`, each with its revs stepped, its layers mixed (`revs::mix_of`), the
//! Doppler shift on its revs and beat, and its engine's cuts, blips, dropouts and a wreck's crackles
//! drawn at chance.

use super::revs::{RevState, mix_of, sound_of};
use super::{Audible, BLIP_EVERY, BLIP_LATE, BLIP_LEVEL, CATCH, CRACKLES, CUT_LEVEL, DROP_LEVEL, FIRE_EASE, FIRE_OUT, FIRE_SETTLE, HEARING, MAX_VOICES, Running, SCRAPE_GRIND, SPEED_OF_SOUND, Tune, Voice, dot, flag, heard};

impl Audible {
    /// Hears the vehicles reported this frame, writing a `Voice` for each heard and a stop for each
    /// voice no longer heard.
    pub(super) fn engines(&mut self, ear: [f64; 3], dt: f64) {
        // Each in earshot, with how far off it is: running, or a wreck burning, or scraping.
        self.order.clear();
        for (index, vehicle) in self.vehicles.iter().enumerate() {
            let scraping = self.scrapes.get(&vehicle.id).is_some_and(|&until| until > self.clock);
            if vehicle.flags & flag::POWERED == 0 && vehicle.hp > 0.0 && !scraping {
                continue;
            }
            let own = vehicle.flags & flag::OWN != 0;
            let to: [f64; 3] = std::array::from_fn(|k| vehicle.at[k] - ear[k]);
            let distance = if own { 0.0 } else { dot(to, to).sqrt() };
            if distance > HEARING {
                continue;
            }
            // The listener's own first, then the nearest; a stable sort keeps the order reported.
            self.order.push((if own { -1.0 } else { distance }, index));
        }
        self.order.sort_by(|a, b| a.0.total_cmp(&b.0));
        // Every engine in earshot keeps its revs turning over, so one coming into the nearest few is
        // heard where it is; one out of earshot starts again from idle.
        let vehicles = &self.vehicles;
        let order = &self.order;
        self.revs.retain(|id, _| order.iter().any(|&(_, index)| vehicles[index].id == *id));
        self.chosen.clear();
        for rank in 0..self.order.len() {
            let (distance, index) = self.order[rank];
            let vehicle = self.vehicles[index];
            let input = vehicle.input();
            let motor = sound_of(vehicle.kind).engine.as_ref();
            let revs = self.revs.entry(vehicle.id).or_default();
            let state = motor.map_or(RevState::default(), |motor| revs.step(motor, &input, dt));
            if rank >= MAX_VOICES {
                continue;
            }
            self.chosen.push(vehicle.id);
            let own = vehicle.flags & flag::OWN != 0;
            let doppler = if own || distance <= 1.0 { 1.0 } else {
                let closing = self.closing(ear, vehicle.at, vehicle.velocity, distance).min(250.0);
                (SPEED_OF_SOUND / (SPEED_OF_SOUND - closing)).clamp(0.8, 1.25)
            };
            let mix = mix_of(&input, motor, state);
            let scraping = self.scrapes.get(&vehicle.id).is_some_and(|&until| until > self.clock);
            let mut flags = if own { heard::OWN } else { 0 };
            // One got into or out of is made again: heard in the seat, or where it is. So is one that
            // has folded into its other kind, which has another engine.
            let mut running = match self.running.get(&vehicle.id) {
                Some(running) if running.own == own && running.kind == vehicle.kind => *running,
                _ => {
                    flags |= heard::START;
                    Running::new(own, vehicle.kind)
                }
            };
            // The blip switch cuts the engine at once and it catches as quickly; held in, it still
            // fires a cylinder or two now and then. A badly hurt one drops out for an instant.
            if mix.cut {
                flags |= heard::CUT;
            }
            if mix.cut != running.cut {
                flags |= heard::CUT_CHANGED;
                running.cut = mix.cut;
                running.stutter = if mix.cut { CUT_LEVEL } else { 1.0 };
                running.next_blip = self.clock + BLIP_EVERY;
            } else if mix.cut {
                running.stutter = CUT_LEVEL;
                if self.clock >= running.next_blip {
                    flags |= heard::BLIP;
                    running.stutter = BLIP_LEVEL;
                    running.next_blip = self.clock + BLIP_EVERY + self.chance() * BLIP_LATE;
                }
            } else {
                if mix.stutter > 0.0 && self.chance() < mix.stutter * dt {
                    flags |= heard::DROP;
                    running.dropped = Some(self.clock);
                }
                running.stutter = running.dropped.map_or(1.0, |at| (f64::from(DROP_LEVEL) + (1.0 - f64::from(DROP_LEVEL)) * ((self.clock - at) / CATCH).min(1.0)) as f32);
            }
            // A wreck burns: a low rumble with crackles on it.
            let mut crackle = 0.0;
            if mix.fire {
                flags |= heard::BURNING;
                if self.chance() < dt * CRACKLES {
                    flags |= heard::CRACKLE;
                    crackle = (0.1 + self.chance() * 0.25) as f32;
                    running.fire = crackle;
                } else {
                    running.fire = FIRE_SETTLE + (running.fire - FIRE_SETTLE) * (-dt / FIRE_EASE).exp() as f32;
                }
            } else {
                running.fire *= (-dt / FIRE_OUT).exp() as f32;
            }
            self.running.insert(vehicle.id, running);
            let tune = Tune {
                rpm: (mix.rpm * doppler) as f32,
                load: mix.load as f32,
                engine: mix.engine as f32,
                stutter: running.stutter,
                chop: (mix.chop * doppler).max(1.0) as f32,
                chop_level: mix.chop_level as f32,
                chop_tone: mix.chop_tone as f32,
                squeal: mix.squeal as f32,
                squeal_hz: mix.squeal_hz as f32,
                ground: mix.ground as f32,
                ground_hz: mix.ground_hz as f32,
                grit: mix.grit,
                hiss: mix.hiss as f32,
                grind: (mix.rattle * 0.25).max(if scraping { SCRAPE_GRIND } else { 0.0 }) as f32,
                fire: running.fire,
                at: (!own).then_some(vehicle.at),
            };
            self.voices.push(Voice { id: vehicle.id, kind: vehicle.kind, flags, tune, crackle });
        }
        // Those no longer among the nearest few fade out.
        let chosen = &self.chosen;
        let voices = &mut self.voices;
        self.running.retain(|&id, running| {
            let kept = chosen.contains(&id);
            if !kept {
                let flags = heard::STOP | if running.own { heard::OWN } else { 0 };
                voices.push(Voice { id, kind: 0, flags, tune: Tune::QUIET, crackle: 0.0 });
            }
            kept
        });
    }
}
