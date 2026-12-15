//! Everyone and everything else, as the browser draws them (`client_core::entities`): each snapshot
//! datagram handed over as the bytes that came, decoded, rebuilt on its baseline and kept per entity,
//! with what the game reads of it at once written to one flat list of numbers in this module's memory
//! (`news`); and every entity sampled at the render tick into another (`out`).
//! The hand guns' rounds in flight are held here too (`client_core::rounds`, in `Entities`), so that
//! no round crosses into JavaScript but as a frame's numbers in a third list (`rounds_out`).
//! `client/src/entities/others.ts` reads them all into the objects the game and its presenters use.

use client_core::entities::{Entities, Received};
use wasm_bindgen::prelude::*;

/// How many numbers a round leaving its gun is in `roundsLeaving`'s answer: `[id, shooter, item, x,
/// y, z, hx, hy, hz]`, where it left, metres, and the way it went, a unit vector.
pub const LEAVING: usize = 9;
/// How many numbers lead `flyRounds`' answer: `[flying, struck, gone, cracks]`, how many of each follow.
pub const ROUNDS_HEAD: usize = 4;
/// How many numbers a round in the air is in `flyRounds`' answer: `[id, x, y, z, hx, hy, hz]`, where it
/// is drawn, metres, and the way it is going, a unit vector.
pub const FLYING: usize = 7;
/// How many numbers a round that struck is in `flyRounds`' answer: `[id, shooter, item, x, y, z]`,
/// where it struck, metres. A round gone out of range is its id alone, and a crack where it went by
/// the listener its `[x, y, z]`, metres.
pub const STRUCK: usize = 6;

#[wasm_bindgen]
#[derive(Default)]
pub struct Others {
    entities: Entities,
    /// What the last `roundsLeaving` or `flyRounds` wrote.
    rounds_out: Vec<f64>,
}

impl Others {
    /// Every entity as the last `sample_all` drew it, for what is read of one inside the module (a
    /// Titan's limbs, `titan.rs`).
    pub(crate) fn store(&self) -> &client_core::entities::EntityStore {
        &self.entities.store
    }
}

#[wasm_bindgen]
impl Others {
    #[wasm_bindgen(constructor)]
    pub fn new() -> Others {
        Others::default()
    }

    /// Takes one snapshot datagram from the server as it came, for the local player `own` (none before
    /// the welcome): 1 when it was rebuilt and kept, 0 when it named a baseline not held and was
    /// dropped, -1 when it is malformed or no snapshot. For 1 and 0, what the game reads of it is
    /// `newsLen` numbers at `newsPtr` (`Entities::receive` says what they are), valid until the next
    /// call.
    pub fn receive(&mut self, bytes: &[u8], own: Option<u32>) -> i32 {
        match self.entities.receive(bytes, own) {
            Received::Rebuilt => 1,
            Received::Dropped => 0,
            Received::Not => -1,
        }
    }

    /// Where the numbers the last `receive` of a snapshot wrote start in this module's memory, a byte offset.
    #[wasm_bindgen(js_name = newsPtr)]
    pub fn news_ptr(&self) -> usize {
        self.entities.news().as_ptr() as usize
    }

    /// How many numbers the last `receive` of a snapshot wrote.
    #[wasm_bindgen(js_name = newsLen)]
    pub fn news_len(&self) -> usize {
        self.entities.news().len()
    }

    /// The tick of the newest snapshot rebuilt, to acknowledge with every input: 0 until there is one.
    #[wasm_bindgen(getter)]
    pub fn baseline(&self) -> u32 {
        self.entities.replica.baseline()
    }

    /// Samples every entity at render tick `tick` (`EntityStore::sample_all`): how many. What it wrote
    /// is `outLen` numbers at `outPtr` in this module's memory, valid until the next call.
    #[wasm_bindgen(js_name = sampleAll)]
    pub fn sample_all(&mut self, tick: f64) -> usize {
        self.entities.store.sample_all(tick)
    }

    /// Where the numbers the last `sample_all` wrote start in this module's memory, a byte offset.
    #[wasm_bindgen(js_name = outPtr)]
    pub fn out_ptr(&self) -> usize {
        self.entities.store.out().as_ptr() as usize
    }

    /// How many numbers the last `sample_all` wrote.
    #[wasm_bindgen(js_name = outLen)]
    pub fn out_len(&self) -> usize {
        self.entities.store.out().len()
    }

    /// Forgets entity `id` at once: a player who left.
    pub fn remove(&mut self, id: u32) {
        self.entities.store.remove(id);
    }

    /// The rounds whose firing render tick `tick` has reached, each once, that are still in the air
    /// (`Rounds::leaving`): how many. Each is `LEAVING` numbers, `roundsLen` of them at `roundsPtr`,
    /// valid until the next call.
    #[wasm_bindgen(js_name = roundsLeaving)]
    pub fn rounds_leaving(&mut self, tick: f64) -> usize {
        let out = &mut self.rounds_out;
        out.clear();
        let leaving = self.entities.rounds.leaving(tick);
        for round in leaving {
            out.extend_from_slice(&[f64::from(round.id), f64::from(round.shooter), f64::from(round.item)]);
            out.extend_from_slice(&round.from);
            out.extend(round.heading.map(f64::from));
        }
        leaving.len()
    }

    /// Flies every round to render tick `tick` (`Rounds::fly`), heard by a listener whose head is at
    /// `ear_x`, `ear_y`, `ear_z`, metres, and who is player `own`. `muzzles` is 3 numbers for each
    /// round the last `roundsLeaving` listed, in its order: where its shooter's gun is drawn, metres,
    /// which it is drawn leaving from, or NaN where they are not drawn. Writes `ROUNDS_HEAD` numbers,
    /// then each round in the air (`FLYING`), each that struck (`STRUCK`), the id of each gone and
    /// each crack (3), to `roundsPtr`; returns how many numbers, `roundsLen`.
    #[wasm_bindgen(js_name = flyRounds)]
    pub fn fly_rounds(&mut self, tick: f64, ear_x: f64, ear_y: f64, ear_z: f64, own: Option<u32>, muzzles: &[f64]) -> usize {
        let rounds = &mut self.entities.rounds;
        for k in 0..rounds.last_leaving().len().min(muzzles.len() / 3) {
            let muzzle = [muzzles[3 * k], muzzles[3 * k + 1], muzzles[3 * k + 2]];
            if !muzzle[0].is_nan() {
                let id = rounds.last_leaving()[k].id;
                rounds.drawn_from(id, muzzle);
            }
        }
        let flown = rounds.fly(tick, Some(([ear_x, ear_y, ear_z], own)));
        let out = &mut self.rounds_out;
        out.clear();
        out.extend_from_slice(&[flown.flying.len(), flown.struck.len(), flown.gone.len(), flown.cracks.len()].map(|n| n as f64));
        for round in &flown.flying {
            out.push(f64::from(round.id));
            out.extend_from_slice(&round.position);
            out.extend(round.heading.map(f64::from));
        }
        for round in &flown.struck {
            out.extend_from_slice(&[f64::from(round.id), f64::from(round.shooter), f64::from(round.item)]);
            out.extend_from_slice(&round.at);
        }
        out.extend(flown.gone.iter().map(|id| f64::from(*id)));
        for crack in &flown.cracks {
            out.extend_from_slice(crack);
        }
        out.len()
    }

    /// Where the numbers the last `roundsLeaving` or `flyRounds` wrote start in this module's memory, a byte offset.
    #[wasm_bindgen(js_name = roundsPtr)]
    pub fn rounds_ptr(&self) -> usize {
        self.rounds_out.as_ptr() as usize
    }

    /// How many numbers the last `roundsLeaving` or `flyRounds` wrote.
    #[wasm_bindgen(js_name = roundsLen)]
    pub fn rounds_len(&self) -> usize {
        self.rounds_out.len()
    }

    /// Where to draw shot `id` (a rocket, shell or bomb the server flies), which the picture has at
    /// `x`, `y`, `z`, metres, written to `out` (`Shells::drawn`). `hull` is the vehicle the player
    /// drives, as sampled with everyone else and as drawn now, each its centre and its turn
    /// (`[x, y, z, qx, qy, qz, qw]` twice), or empty while not driving.
    #[wasm_bindgen(js_name = carryShell)]
    pub fn carry_shell(&mut self, id: u32, x: f64, y: f64, z: f64, hull: &[f64], out: &mut [f64]) {
        let pose = |v: &[f64]| client_core::shells::Pose { position: [v[0], v[1], v[2]], rotation: [v[3], v[4], v[5], v[6]].map(|c| c as f32) };
        let hull = (hull.len() >= 14).then(|| client_core::shells::Hull { sampled: pose(&hull[..7]), drawn: pose(&hull[7..14]) });
        out[..3].copy_from_slice(&self.entities.shells.drawn(id, [x, y, z], hull));
    }

    /// Forgets shot `id`, no longer drawn.
    #[wasm_bindgen(js_name = shellGone)]
    pub fn shell_gone(&mut self, id: u32) {
        self.entities.shells.gone(id);
    }

    /// Forgets the baselines and the rounds in flight, for a new session's first snapshot, which names none.
    #[wasm_bindgen(js_name = forgetBaselines)]
    pub fn forget_baselines(&mut self) {
        self.entities.forget_baselines();
    }

    /// Forgets everything, for a new connection.
    pub fn reset(&mut self) {
        self.entities.reset();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::items::{ITEM_AK5, ITEM_SNIPER};
    use shared::protocol::{BulletSpawn, S_SNAPSHOT, ShotEvent, Snapshot, WEAPON_BULLET, encode};
    use shared::replicated::{Kind, Place, Replicated, diff};

    fn snapshot(tick: u32, baseline: u32) -> Vec<u8> {
        with_rounds(tick, baseline, Vec::new(), Vec::new())
    }

    fn with_rounds(tick: u32, baseline: u32, bullets: Vec<BulletSpawn>, shots: Vec<ShotEvent>) -> Vec<u8> {
        let scene = vec![(7, Replicated { kind: Some(Kind { kind: 0 }), place: Some(Place { x: 100, y: 0, z: 0 }), ..Default::default() })];
        let (updates, removed) = diff::<Replicated, Replicated>(&[], &scene);
        encode(&Snapshot { tag: S_SNAPSHOT, tick, baseline, ack: 3, ride: 0, updates, removed, shots, bullets })
    }

    /// What the last call wrote to `rounds_out`.
    fn numbers(others: &Others) -> Vec<f64> {
        others.rounds_out.clone()
    }

    #[test]
    fn a_snapshot_is_taken_dropped_or_refused_and_says_so() {
        let mut others = Others::new();
        assert_eq!(others.receive(&[0xc1], Some(7)), -1);
        assert_eq!(others.receive(&snapshot(12, 10), Some(7)), 0, "a baseline not held");
        assert_eq!((others.news_len(), others.baseline()), (9, 0));
        assert_eq!(others.receive(&snapshot(12, 0), Some(7)), 1);
        assert_eq!(others.baseline(), 12);
        assert_eq!(others.sample_all(12.0), 1);
        assert!(others.out_len() > 0);
        others.remove(7);
        assert_eq!(others.sample_all(12.0), 0);
        others.forget_baselines();
        assert_eq!(others.baseline(), 0);
        others.receive(&snapshot(14, 0), Some(7));
        others.reset();
        assert_eq!((others.baseline(), others.sample_all(14.0)), (0, 0));
    }

    #[test]
    fn rounds_are_left_flown_and_struck_as_numbers() {
        let mut others = Others::new();
        // Two rounds along -z at 300 m/s from 1.5 m up, fired on tick 100: a rifle's that strikes 15 m
        // out, and a sniper's with its shooter drawn half a metre to the right of where it left.
        let rifle = BulletSpawn { id: 4, shooter: 3, item: ITEM_AK5, x: 0, y: 150, z: 0, vx: 0, vy: 0, vz: -30000, tick: 100, reach: 0 };
        let sniper = BulletSpawn { id: 5, shooter: 9, item: ITEM_SNIPER, ..rifle };
        let end = ShotEvent { shooter: 4, weapon: WEAPON_BULLET, x: 0, y: 150, z: -1500, yaw: 0, dip: 0 };
        assert_eq!(others.receive(&with_rounds(100, 0, vec![rifle, sniper], vec![end]), Some(7)), 1);
        assert_eq!(others.rounds_leaving(99.0), 0);
        assert_eq!(others.rounds_leaving(100.0), 2);
        assert_eq!(numbers(&others), [4.0, 3.0, f64::from(ITEM_AK5), 0.0, 1.5, 0.0, 0.0, 0.0, -1.0, 5.0, 9.0, f64::from(ITEM_SNIPER), 0.0, 1.5, 0.0, 0.0, 0.0, -1.0]);
        assert_eq!(others.rounds_len(), 2 * LEAVING);
        let length = others.fly_rounds(100.0, 0.0, 1.6, 50.0, Some(7), &[f64::NAN, f64::NAN, f64::NAN, 0.5, 1.5, 0.0]);
        let v = numbers(&others);
        assert_eq!((length, v[..ROUNDS_HEAD].to_vec()), (ROUNDS_HEAD + 2 * FLYING, vec![2.0, 0.0, 0.0, 0.0]));
        assert_eq!(v[ROUNDS_HEAD..ROUNDS_HEAD + 4], [4.0, 0.0, 1.5, 0.0], "a round whose shooter is not drawn leaves from where it left");
        assert_eq!(v[ROUNDS_HEAD + FLYING..ROUNDS_HEAD + FLYING + 4], [5.0, 0.5, 1.5, 0.0], "the other from its shooter's muzzle");
        assert_eq!(v[ROUNDS_HEAD + 4..ROUNDS_HEAD + FLYING], [0.0, 0.0, -1.0]);
        // 15 m at 300 m/s is 3 ticks: the rifle's round has struck, and the sniper's is in the air.
        assert_eq!(others.rounds_leaving(103.5), 0);
        let length = others.fly_rounds(103.5, 0.0, 1.6, 50.0, Some(7), &[]);
        let v = numbers(&others);
        assert_eq!(v[..ROUNDS_HEAD], [1.0, 1.0, 0.0, 0.0]);
        assert_eq!(length, ROUNDS_HEAD + FLYING + STRUCK);
        assert_eq!(v[ROUNDS_HEAD + FLYING..], [4.0, 3.0, f64::from(ITEM_AK5), 0.0, 1.5, -15.0]);
        // Far past its range the sniper's is gone, by its id.
        others.fly_rounds(500.0, 0.0, 1.6, 50.0, Some(7), &[]);
        assert_eq!(numbers(&others), [0.0, 0.0, 1.0, 0.0, 5.0]);
        assert_eq!(others.rounds_ptr(), others.rounds_out.as_ptr() as usize);
    }
}
