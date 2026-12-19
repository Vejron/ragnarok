//! Particles: smoke, dust, fire, sparks and glare, as soft billboards that face the eye.
//!
//! Built for the headset's GPU, a tiler with little to spare:
//!
//! - **Nothing is simulated.** A particle is written once, when it is born, as where and how fast it
//!   started and how it looks over its life ([`Record`]). Where it is at any moment is worked out
//!   from its age in the vertex shader (`particle_vs` in `shaders/effects.slang`): drag, gravity, the wind,
//!   bounces off a floor and the air's churning all have a closed form. A frame uploads only the
//!   records born since the last one, and never touches the others.
//! - **A frame's work is a list of four bytes a particle**: the live ones in sight, furthest first,
//!   so that each is laid over those behind it ([`Pool::order`]). The same closed form, here in
//!   Rust ([`place`]), gives the distances it sorts by.
//! - **One draw, in the eyes' own pass**, after everything solid: no pass of its own, nothing
//!   resolved or read back, the depth tested and never written. Smoke and light share a pipeline:
//!   the colour is multiplied by its opacity in the shader, and a particle that only adds light
//!   writes no opacity at all.
//! - **Few pixels, cheaply shaded.** A particle is an octagon, not a square, which is a sixth fewer
//!   pixels of nothing; its shape is worked out, not read from a texture; and what lights it (the
//!   sun through the shadow map, the sky, the haze) is looked up once a particle in the vertex
//!   shader. A pixel of smoke is rounded like a ball against the sun with a dot product.
//!
//! A slot is not handed to a new particle until every frame that could draw the old one is done
//! ([`RETIRE`]), so the GPU never reads a record while it is written.

use crate::engine::IN_FLIGHT;

/// The particles alive at once at most. When the pool is full new ones are dropped.
pub const CAPACITY: usize = 4096;

/// A particle as the GPU reads it (`Particle` in `shaders/frame.slang`), eight rows of four floats:
///
/// 0. Where it was born, metres about the pool's anchor; when, seconds by the pool's clock.
/// 1. How fast it was going, m/s; how long it lives, seconds.
/// 2. Its width at birth and at death, metres; how fast it falls faster, m/s²; the share of its
///    speed it loses a second.
/// 3. Its colour at birth, linear; its opacity.
/// 4. Its colour at death, linear; how many times its colour it gives off as light of its own.
/// 5. How it is turned at birth, radians, and how fast it turns, radians a second; how much longer
///    it is drawn along its way, metres for each m/s; how fast the air's churning carries it, m/s.
/// 6. Its shape (0 round, 1 a puff, 2 a glare); 1 if it keeps its opacity through the first half of
///    its life; 1 if it adds its light to what is behind it; the share of the wind that carries it.
/// 7. The height of the floor it bounces on, metres about the anchor, or `NO_FLOOR`; a number from
///    0 to 1 of its own.
pub type Record = [[f32; 4]; 8];

/// How many frames a dead particle's slot waits before a new one takes it: every frame recorded
/// while it lived is done by then.
const RETIRE: u64 = IN_FLIGHT as u64 + 1;
/// The floor of a particle that has none.
const NO_FLOOR: f32 = -1e30;
/// The share of its speed a particle keeps upwards when it bounces, and along the ground.
const RESTITUTION: f32 = 0.35;
const SKID: f32 = 0.6;
/// How many times a particle bounces before it lies still.
const BOUNCES: usize = 3;
/// A particle narrower than this share of its distance from the eye is under two pixels, and left out.
const SPECK: f32 = 0.0015;

/// A particle's outline.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    /// A soft-edged disc: a spark, a stone, a drop.
    Round,
    /// A billow with a ragged edge: smoke, dust, flame.
    Puff,
    /// Light with no edge at all, brightest at its heart.
    Glare,
}

/// How a particle moves and looks over its life.
#[derive(Clone, Copy, Debug)]
pub struct Particle {
    /// Where it is born in the world, metres.
    pub position: [f64; 3],
    /// How fast it is going then, m/s.
    pub velocity: [f32; 3],
    /// How long it lives, seconds.
    pub life: f32,
    /// Its width at birth and at death, metres. It grows fast at first and then slower.
    pub size: [f32; 2],
    /// Its colour at birth and at death, 0xRRGGBB as painted (sRGB).
    pub colour: u32,
    pub colour_end: u32,
    /// Its opacity at birth, 0 to 1; it fades to nothing by the end.
    pub alpha: f32,
    /// Keeps that opacity through the first half of its life and thins away over the second:
    /// smoke that hangs.
    pub hold: bool,
    /// How fast it falls faster, m/s²; negative floats it up.
    pub gravity: f32,
    /// The share of its speed it loses a second.
    pub drag: f32,
    /// The height of the ground it bounces on, metres in the world: a stone. One that bounces has
    /// no drag, and is not carried by the wind.
    pub floor: Option<f64>,
    /// How fast it turns, radians a second.
    pub spin: f32,
    /// How much longer than wide it is drawn along its way, metres for each m/s: a spark.
    pub stretch: f32,
    /// How many times its colour it gives off as light of its own: fire, which neither the sun
    /// nor the night dims. Nothing for smoke and dust, which the day lights.
    pub glow: f32,
    /// Whether it adds its light to what is behind it and hides nothing: a flash, a spark.
    pub added: bool,
    /// How fast the air's churning carries it about, m/s, so that smoke rolls and curls.
    pub turbulence: f32,
    /// The share of the wind that carries it, 0 to 1. Only what has drag is carried.
    pub wind: f32,
    pub shape: Shape,
}

impl Particle {
    /// A white disc 10 cm wide that hangs where it is born for a second and fades.
    pub const PLAIN: Self = Self {
        position: [0.0; 3],
        velocity: [0.0; 3],
        life: 1.0,
        size: [0.1, 0.1],
        colour: 0xffffff,
        colour_end: 0xffffff,
        alpha: 1.0,
        hold: false,
        gravity: 0.0,
        drag: 0.0,
        floor: None,
        spin: 0.0,
        stretch: 0.0,
        glow: 0.0,
        added: false,
        turbulence: 0.0,
        wind: 0.0,
        shape: Shape::Round,
    };
}

/// A painted colour, 0xRRGGBB, as linear light: the shaders' own conversion.
fn linear(colour: u32) -> [f32; 3] {
    [16, 8, 0].map(|shift| (((colour >> shift) & 0xff) as f32 / 255.0).powf(2.2))
}

/// How far the air's churning has carried a particle of `seed` at `age` seconds, for each m/s of
/// its `turbulence`: a slow wander that starts from nothing.
fn churn(seed: f32, age: f32) -> [f32; 3] {
    let s = seed * 50.0;
    let wander = |t: f32| [(s + 1.7 * t).sin() + (2.3 * s + 0.9 * t).sin(), 0.6 * (1.3 * s + 1.3 * t).sin(), (1.9 * s + 1.1 * t).cos() + (0.7 * s + 0.7 * t).sin()];
    let (now, then) = (wander(age), wander(0.0));
    std::array::from_fn(|k| 0.5 * (now[k] - then[k]))
}

/// Where the particle of `record` is `age` seconds after its birth, metres about the pool's anchor,
/// in a `wind` of m/s. `particle_at` in `shaders/effects.slang` is this, line for line.
pub fn place(record: &Record, age: f32, wind: [f32; 3]) -> [f32; 3] {
    let [px, py, pz, _] = record[0];
    let [vx, vy, vz, _] = record[1];
    let (gravity, drag) = (record[2][2], record[2][3]);
    let floor = record[7][0];
    let mut at = [px + vx * age, py + vy * age - 0.5 * gravity * age * age, pz + vz * age];
    if floor > 0.5 * NO_FLOOR && gravity > 0.0 {
        // A stone: it flies to where it lands, then hops, each hop lower and shorter than the last.
        let mut up = (vy * vy + 2.0 * gravity * (py - floor).max(0.0)).sqrt();
        let landed = (vy + up) / gravity;
        if age >= landed {
            let (mut run, mut left, mut pace, mut y) = (landed, age - landed, 1.0, floor);
            for _ in 0..BOUNCES {
                up *= RESTITUTION;
                pace *= SKID;
                let hop = 2.0 * up / gravity;
                if left < hop {
                    y = floor + up * left - 0.5 * gravity * left * left;
                    run += pace * left;
                    break;
                }
                run += pace * hop;
                left -= hop;
            }
            at = [px + vx * run, y, pz + vz * run];
        }
    } else if drag > 0.0 {
        // What the air slows ends at the speed the wind and its own weight give it.
        let share = record[6][3];
        let ends = [wind[0] * share, wind[1] * share - gravity / drag, wind[2] * share];
        let gone = (1.0 - (-drag * age).exp()) / drag;
        at = [px + (vx - ends[0]) * gone + ends[0] * age, py + (vy - ends[1]) * gone + ends[1] * age, pz + (vz - ends[2]) * gone + ends[2] * age];
    }
    let carried = churn(record[7][1], age);
    std::array::from_fn(|k| at[k] + carried[k] * record[5][3])
}

/// Every particle alive, and what a frame needs of them.
pub struct Pool {
    /// Each slot's record, as the GPU has it or is about to.
    records: Vec<Record>,
    /// The slots of the living.
    live: Vec<u32>,
    free: Vec<u32>,
    /// The slots of the dead, and the frame each was found dead in.
    retired: std::collections::VecDeque<(u64, u32)>,
    /// The slots written since the GPU was last given them.
    fresh: Vec<u32>,
    /// Seconds since the pool was last empty, and how many frames it has ordered.
    clock: f64,
    frame: u64,
    /// Where in the world the records' places are measured from, metres. It moves to where the
    /// next particle is born whenever the pool is empty, so a float is exact enough anywhere.
    anchor: [f64; 3],
    /// The wind, m/s.
    pub wind: [f32; 3],
    /// The state of the dice.
    dice: u32,
    /// How far each live particle is from the eye, squared, with its slot: kept between frames.
    keys: Vec<(f32, u32)>,
    /// The light a muzzle or a blast throws round it as it flashes, which ages with the particles.
    pub flashes: crate::lamps::Flashes,
}

impl Default for Pool {
    fn default() -> Self {
        Self {
            records: vec![[[0.0; 4]; 8]; CAPACITY],
            live: Vec::with_capacity(CAPACITY),
            free: (0..CAPACITY as u32).rev().collect(),
            retired: Default::default(),
            fresh: Vec::new(),
            clock: 0.0,
            frame: 0,
            anchor: [0.0; 3],
            wind: [0.0; 3],
            dice: 0x9e37_79b9,
            keys: Vec::with_capacity(CAPACITY),
            flashes: Default::default(),
        }
    }
}

impl Pool {
    /// A number from `low` up to `high`, by the pool's own dice: the same every run.
    pub fn roll(&mut self, low: f32, high: f32) -> f32 {
        self.dice ^= self.dice << 13;
        self.dice ^= self.dice >> 17;
        self.dice ^= self.dice << 5;
        low + (self.dice >> 8) as f32 / 16_777_216.0 * (high - low)
    }

    /// How many particles are alive, as of the last frame ordered.
    pub fn alive(&self) -> usize {
        self.live.len()
    }

    /// A particle is born. It is dropped if the pool is full.
    pub fn spawn(&mut self, particle: &Particle) {
        if particle.life <= 0.0 {
            return;
        }
        let Some(slot) = self.free.pop() else { return };
        if self.live.is_empty() {
            self.anchor = particle.position;
            self.clock = 0.0;
        }
        let p = particle;
        let about: [f32; 3] = std::array::from_fn(|k| (p.position[k] - self.anchor[k]) as f32);
        let ([r0, g0, b0], [r1, g1, b1]) = (linear(p.colour), linear(p.colour_end));
        let shape = match p.shape {
            Shape::Round => 0.0,
            Shape::Puff => 1.0,
            Shape::Glare => 2.0,
        };
        let floor = p.floor.map_or(NO_FLOOR, |floor| (floor - self.anchor[1]) as f32);
        let (turn, seed) = (self.roll(0.0, std::f32::consts::TAU), self.roll(0.0, 1.0));
        self.records[slot as usize] = [
            [about[0], about[1], about[2], self.clock as f32],
            [p.velocity[0], p.velocity[1], p.velocity[2], p.life],
            [p.size[0], p.size[1], p.gravity, if p.floor.is_some() { 0.0 } else { p.drag }],
            [r0, g0, b0, p.alpha],
            [r1, g1, b1, p.glow],
            [turn, p.spin, p.stretch, p.turbulence],
            [shape, f32::from(u8::from(p.hold)), f32::from(u8::from(p.added)), p.wind],
            [floor, seed, 0.0, 0.0],
        ];
        self.live.push(slot);
        self.fresh.push(slot);
    }

    /// Time passes, `seconds` of it.
    pub fn advance(&mut self, seconds: f32) {
        self.clock += f64::from(seconds);
        self.flashes.advance(seconds);
    }

    /// `lamp` flashes beside the particles, gone in `life` seconds.
    pub fn flash(&mut self, lamp: crate::lamps::Lamp, life: f32) {
        self.flashes.flash(lamp, life);
    }

    /// Where the records' places are measured from about `origin`, metres, and the pool's clock,
    /// seconds: what the shader adds to a record to draw it (`Frame::puffs`).
    pub fn base(&self, origin: [f64; 3]) -> [f32; 4] {
        [(self.anchor[0] - origin[0]) as f32, (self.anchor[1] - origin[1]) as f32, (self.anchor[2] - origin[2]) as f32, self.clock as f32]
    }

    /// The slots written since this was last asked, each with its record, for the GPU's copy.
    pub fn written(&mut self) -> impl Iterator<Item = (u32, &Record)> {
        let records = &self.records;
        self.fresh.drain(..).map(|slot| (slot, &records[slot as usize]))
    }

    /// A frame: the slots to draw into `drawn`, the furthest from `eye` (metres in the world)
    /// first. The dead are let go, and what is too small to see from there is left out.
    pub fn order(&mut self, eye: [f64; 3], drawn: &mut Vec<u32>) {
        self.frame += 1;
        while let Some(&(frame, slot)) = self.retired.front()
            && frame + RETIRE <= self.frame
        {
            self.retired.pop_front();
            self.free.push(slot);
        }
        let from: [f32; 3] = std::array::from_fn(|k| (eye[k] - self.anchor[k]) as f32);
        let (now, frame, wind) = (self.clock as f32, self.frame, self.wind);
        let (records, retired, keys) = (&self.records, &mut self.retired, &mut self.keys);
        keys.clear();
        self.live.retain(|&slot| {
            let record = &records[slot as usize];
            let age = now - record[0][3];
            if age >= record[1][3] {
                retired.push_back((frame, slot));
                return false;
            }
            let at = place(record, age.max(0.0), wind);
            let away = (0..3).map(|k| (at[k] - from[k]).powi(2)).sum::<f32>();
            let width = record[2][0].max(record[2][1]);
            if width * width > SPECK * SPECK * away {
                keys.push((away, slot));
            }
            true
        });
        keys.sort_unstable_by(|a, b| b.0.total_cmp(&a.0));
        drawn.clear();
        drawn.extend(keys.iter().map(|&(_, slot)| slot));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(particle: Particle) -> Record {
        let mut pool = Pool::default();
        pool.spawn(&particle);
        pool.written().next().map(|(_, record)| *record).unwrap()
    }

    /// Where a particle is after `age` seconds when it is stepped a tenth of a millisecond at a time: the
    /// drag takes a share of its speed, gravity pulls it and the wind carries it.
    fn stepped(particle: &Particle, age: f32, wind: [f32; 3]) -> [f32; 3] {
        let (mut at, mut speed) = ([0.0f64; 3], particle.velocity.map(f64::from));
        let dt = 1e-4;
        for _ in 0..(f64::from(age) / dt).round() as usize {
            for k in 0..3 {
                let pull = if k == 1 { -f64::from(particle.gravity) } else { 0.0 };
                speed[k] += (pull - f64::from(particle.drag) * (speed[k] - f64::from(wind[k] * particle.wind))) * dt;
                at[k] += speed[k] * dt;
            }
        }
        at.map(|c| c as f32)
    }

    #[test]
    fn a_particle_the_air_slows_is_where_stepping_it_would_put_it() {
        let smoke = Particle { velocity: [3.0, 4.0, -2.0], gravity: -0.8, drag: 0.8, wind: 1.0, ..Particle::PLAIN };
        let wind = [1.2, 0.0, 0.5];
        for age in [0.1, 0.7, 2.5] {
            let (closed, walked) = (place(&record(smoke), age, wind), stepped(&smoke, age, wind));
            for k in 0..3 {
                assert!((closed[k] - walked[k]).abs() < 2e-3, "after {age} s: {closed:?} against {walked:?}");
            }
        }
    }

    #[test]
    fn a_particle_with_no_drag_flies_an_arc() {
        let spark = Particle { velocity: [5.0, 6.0, 0.0], gravity: 9.8, ..Particle::PLAIN };
        let at = place(&record(spark), 0.5, [9.0, 0.0, 9.0]);
        assert!((at[0] - 2.5).abs() < 1e-5 && (at[1] - (3.0 - 0.5 * 9.8 * 0.25)).abs() < 1e-5 && at[2] == 0.0, "{at:?}");
    }

    #[test]
    fn a_stone_lands_hops_lower_each_time_and_lies_still_on_the_floor() {
        let stone = Particle { position: [0.0, 1.0, 0.0], velocity: [4.0, 5.0, 0.0], gravity: 9.8, floor: Some(0.0), life: 10.0, ..Particle::PLAIN };
        let record = record(stone);
        // The anchor is the stone's own birthplace, a metre over the floor.
        let height = |age: f32| place(&record, age, [0.0; 3])[1] + 1.0;
        let landed = (5.0 + (25.0f32 + 2.0 * 9.8).sqrt()) / 9.8;
        assert!(height(landed - 0.05) > 0.0 && height(landed).abs() < 1e-3, "it lands after {landed} s");
        let mut peaks = Vec::new();
        let (mut top, mut rising) = (0.0f32, true);
        for step in 0..4000 {
            let (age, before) = (landed + step as f32 * 0.001, top);
            top = height(age);
            assert!(top > -1e-3, "it never goes under the floor: {top} at {age} s");
            if rising && top < before {
                peaks.push(before);
            }
            rising = top >= before;
        }
        assert_eq!(peaks.len(), BOUNCES, "it hops {BOUNCES} times: {peaks:?}");
        assert!(peaks.windows(2).all(|pair| pair[1] < pair[0] * 0.5), "each hop is lower: {peaks:?}");
        let (late, later) = (place(&record, 8.0, [0.0; 3]), place(&record, 9.0, [0.0; 3]));
        assert_eq!(late, later, "it lies still");
        assert!((late[1] + 1.0).abs() < 1e-6 && late[0] > 4.0 * landed, "on the floor, past where it landed: {late:?}");
    }

    #[test]
    fn the_churning_air_starts_a_particle_where_it_was_born() {
        let smoke = Particle { turbulence: 1.0, ..Particle::PLAIN };
        let record = record(smoke);
        assert_eq!(place(&record, 0.0, [0.0; 3]), [0.0; 3]);
        let carried = place(&record, 1.5, [0.0; 3]);
        assert!(carried.iter().any(|c| c.abs() > 0.05) && carried.iter().all(|c| c.abs() < 2.0), "it wanders, not far: {carried:?}");
    }

    #[test]
    fn a_frame_draws_the_living_furthest_first() {
        let mut pool = Pool::default();
        for (z, life) in [(-5.0, 1.0), (-20.0, 1.0), (-10.0, 0.2)] {
            pool.spawn(&Particle { position: [0.0, 0.0, z], life, size: [1.0, 1.0], ..Particle::PLAIN });
        }
        let mut drawn = Vec::new();
        pool.order([0.0; 3], &mut drawn);
        assert_eq!(drawn, vec![1, 2, 0]);
        pool.advance(0.5);
        pool.order([0.0; 3], &mut drawn);
        assert_eq!(drawn, vec![1, 0], "the one that lived 0.2 s is gone");
        assert_eq!(pool.alive(), 2);
    }

    #[test]
    fn a_particle_too_far_to_see_is_left_out_but_lives() {
        let mut pool = Pool::default();
        pool.spawn(&Particle { position: [0.0, 0.0, -500.0], size: [0.1, 0.02], ..Particle::PLAIN });
        let mut drawn = Vec::new();
        pool.order([0.0; 3], &mut drawn);
        assert!(drawn.is_empty() && pool.alive() == 1);
        pool.order([0.0, 0.0, -495.0], &mut drawn);
        assert_eq!(drawn.len(), 1);
    }

    #[test]
    fn a_dead_particles_slot_waits_for_the_frames_in_flight_before_it_is_taken_again() {
        let mut pool = Pool::default();
        for _ in 0..CAPACITY {
            pool.spawn(&Particle { life: 0.1, ..Particle::PLAIN });
        }
        pool.spawn(&Particle::PLAIN);
        assert_eq!(pool.written().count(), CAPACITY, "a full pool drops the next");
        let mut drawn = Vec::new();
        pool.advance(0.2);
        pool.order([0.0; 3], &mut drawn);
        assert_eq!(pool.alive(), 0);
        for _ in 0..RETIRE {
            pool.spawn(&Particle::PLAIN);
            assert_eq!(pool.written().count(), 0, "a frame that drew the dead may still be read");
            pool.order([0.0; 3], &mut drawn);
        }
        pool.spawn(&Particle::PLAIN);
        assert_eq!(pool.written().count(), 1);
    }

    #[test]
    fn an_empty_pool_measures_from_where_its_next_particle_is_born() {
        let mut pool = Pool::default();
        pool.spawn(&Particle { position: [90_000.0, 30.0, -70_000.0], ..Particle::PLAIN });
        pool.spawn(&Particle { position: [90_002.5, 30.0, -70_000.0], ..Particle::PLAIN });
        let records: Vec<Record> = pool.written().map(|(_, record)| *record).collect();
        assert_eq!(records[0][0][..3], [0.0, 0.0, 0.0]);
        assert_eq!(records[1][0][..3], [2.5, 0.0, 0.0]);
        assert_eq!(pool.base([90_000.0, 28.0, -70_010.0])[..3], [0.0, 2.0, 10.0]);
    }
}
