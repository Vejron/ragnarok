//! A vehicle's gun's rounds in flight, as the browser draws them (`client_core::mounted`): each round's
//! arc cast against the client's physics once, inside the module, as it is fired; the server's word of
//! a hit taken; and every round flown each frame, written to one flat list of numbers in this module's
//! memory. `client/src/render/rounds.ts` draws them from it.

use client_core::mounted::{Ended, Flying};
use wasm_bindgen::prelude::*;

/// How many numbers a round is in `fly`'s answer: `[id, flags, x, y, z, vx, vy, vz, flown]`, where it
/// is (or stopped), metres, how fast it is going there, m/s, and how far it has flown, metres.
pub const ROUND: usize = 9;
/// `flags`: an Ion's bolt, not a bullet.
pub const BOLT: u32 = 1;
/// `flags`: it stopped in this frame, where it is.
pub const ENDED: u32 = 2;
/// `flags`: it sparks where it stopped.
pub const SPARKS: u32 = 4;

#[wasm_bindgen]
#[derive(Default)]
pub struct Mounted {
    mounted: client_core::mounted::Mounted,
    /// What the last `fly` wrote.
    out: Vec<f64>,
}

impl Mounted {
    fn write(out: &mut Vec<f64>, id: u32, flags: u32, position: [f64; 3], heading: [f32; 3], speed: f32, flown: f32) {
        out.extend_from_slice(&[f64::from(id), f64::from(flags)]);
        out.extend_from_slice(&position);
        out.extend(heading.map(|h| f64::from(h * speed)));
        out.push(f64::from(flown));
    }
}

#[wasm_bindgen]
impl Mounted {
    #[wasm_bindgen(constructor)]
    pub fn new() -> Mounted {
        Mounted::default()
    }

    /// Vehicle `vehicle`'s gun fired a round from `(x, y, z)`, metres, along the unit `(dx, dy, dz)`, that
    /// flies `range` metres unless it meets something in `sim`'s physics first; `weapon` is the gun's
    /// (`WEAPON_MG`, `WEAPON_BLASTER` for an Ion's bolt, `WEAPON_AUTOCANNON`, `Mounted::fire`). Its id, or
    /// 0 when it is not flown.
    #[allow(clippy::too_many_arguments)]
    pub fn fire(&mut self, sim: &crate::ClientSim, vehicle: u32, x: f64, y: f64, z: f64, dx: f32, dy: f32, dz: f32, range: f32, weapon: u8) -> u32 {
        self.mounted.fire(&sim.physics, vehicle, [x, y, z], [dx, dy, dz], range, weapon).unwrap_or(0)
    }

    /// The server says a round of `vehicle`'s hit at `(x, y, z)`, metres, where it `sparks`
    /// (`Mounted::struck`): false when the caller is to spark there now.
    pub fn struck(&mut self, vehicle: u32, x: f64, y: f64, z: f64, sparks: bool) -> bool {
        self.mounted.struck(vehicle, [x, y, z], sparks)
    }

    /// Flies every round on `seconds` after the frame before (`Mounted::fly`): how many it wrote, `ROUND`
    /// numbers each, those in the air first and then those that stopped, `outLen` numbers at `outPtr`,
    /// valid until the next call.
    pub fn fly(&mut self, seconds: f32) -> usize {
        let (flying, ended) = self.mounted.fly(seconds);
        let out = &mut self.out;
        out.clear();
        for &Flying { id, position, heading, flown, speed, bolt } in flying {
            Self::write(out, id, if bolt { BOLT } else { 0 }, position, heading, speed, flown);
        }
        for &Ended { id, position, heading, flown, speed, bolt, sparks } in ended {
            let flags = ENDED | if bolt { BOLT } else { 0 } | if sparks { SPARKS } else { 0 };
            Self::write(out, id, flags, position, heading, speed, flown);
        }
        flying.len() + ended.len()
    }

    /// Where the numbers the last `fly` wrote start in this module's memory, a byte offset.
    #[wasm_bindgen(js_name = outPtr)]
    pub fn out_ptr(&self) -> usize {
        self.out.as_ptr() as usize
    }

    /// How many numbers the last `fly` wrote.
    #[wasm_bindgen(js_name = outLen)]
    pub fn out_len(&self) -> usize {
        self.out.len()
    }

    /// Forgets every round: a new session.
    pub fn clear(&mut self) {
        self.mounted.clear();
        self.out.clear();
    }

    /// How many rounds are in the air.
    #[wasm_bindgen(getter)]
    pub fn count(&self) -> u32 {
        self.mounted.len() as u32
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::consts::BULLET_SPEED;
    use shared::protocol::{WEAPON_BLASTER, WEAPON_MG};
    use shared::world::{Manifest, WORLD_VERSION};

    /// A world 200 m square with no tile in it: a flat floor at y = 0.
    fn sim() -> crate::ClientSim {
        let manifest = Manifest { version: WORLD_VERSION, half_extent: 10_000, tile_size: 20_000, ..Default::default() };
        crate::ClientSim::new(&manifest.encode()).unwrap_or_else(|_| panic!("its manifest"))
    }

    #[test]
    fn rounds_are_fired_flown_and_ended_as_numbers() {
        let sim = sim();
        let mut mounted = Mounted::new();
        // One along -z that flies its whole range of 28 m, and a bolt down into the floor.
        let level = mounted.fire(&sim, 3, 0.0, 2.0, 0.0, 0.0, 0.0, -1.0, 28.0, WEAPON_MG);
        let down = mounted.fire(&sim, 3, 0.0, 2.0, 0.0, 0.0, -0.6, -0.8, 400.0, WEAPON_BLASTER);
        assert!(level != 0 && down != 0 && level != down);
        assert_eq!(mounted.count(), 2);
        assert_eq!(mounted.fly(0.005), 2);
        let v = mounted.out.clone();
        assert_eq!(mounted.out_len(), 2 * ROUND);
        assert_eq!(v[..2], [f64::from(level), 0.0]);
        assert_eq!(v[ROUND..ROUND + 2], [f64::from(down), f64::from(BOLT)]);
        assert!((v[4] + f64::from(BULLET_SPEED) * 0.005).abs() < 1e-3 && (v[7] + f64::from(BULLET_SPEED)).abs() < 0.1, "along -z at a bullet's speed: {v:?}");
        assert!((v[8] - f64::from(BULLET_SPEED) * 0.005).abs() < 1e-3);
        // The bolt is in the floor by now, and the other in the air.
        assert_eq!(mounted.fly(0.02), 2);
        let v = mounted.out.clone();
        assert_eq!(v[..2], [f64::from(level), 0.0]);
        assert_eq!(v[ROUND..ROUND + 2], [f64::from(down), f64::from(BOLT | ENDED | SPARKS)]);
        assert!(v[ROUND + 3].abs() < 0.05, "on the floor: {v:?}");
        // The other at the end of its range, with no spark.
        assert_eq!(mounted.fly(1.0), 1);
        assert_eq!(mounted.out[..2], [f64::from(level), f64::from(ENDED)]);
        assert!(!mounted.struck(3, 0.0, 2.0, -10.0, true));
        mounted.fire(&sim, 3, 0.0, 2.0, 0.0, 0.0, 0.0, -1.0, 28.0, WEAPON_MG);
        mounted.clear();
        assert_eq!((mounted.count(), mounted.fly(0.1), mounted.out_len()), (0, 0, 0));
        assert_eq!(mounted.out_ptr(), mounted.out.as_ptr() as usize);
    }
}
