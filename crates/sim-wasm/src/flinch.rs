//! Vehicles rocking from the blows that land on them, as the browser draws them
//! (`client_core::flinch`): each blow handed in as it lands, in the vehicle's model's frame, and each
//! rocking vehicle's pose moved by it as it is drawn, written to seven numbers in this module's memory.
//! `client/src/render/rocking.ts` asks only for the vehicles it has struck and not yet seen come to rest.

use wasm_bindgen::prelude::*;

/// How many numbers `pose` writes: `[x, y, z, qx, qy, qz, qw]`, where the model is drawn, metres, and
/// how it is turned.
pub const POSE: usize = 7;

#[wasm_bindgen]
pub struct Flinch {
    flinch: client_core::flinch::Flinch,
    /// What the last `pose` that rocked wrote.
    out: Vec<f64>,
}

impl Default for Flinch {
    fn default() -> Self {
        Flinch { flinch: client_core::flinch::Flinch::default(), out: vec![0.0; POSE] }
    }
}

#[wasm_bindgen]
impl Flinch {
    #[wasm_bindgen(constructor)]
    pub fn new() -> Flinch {
        Flinch::default()
    }

    /// A blow on vehicle `id`, of `size` (1 a tank), at `(ax, ay, az)` in its model's frame, metres,
    /// from a round going along the unit `(wx, wy, wz)` in that frame, rocking it about `(px, py, pz)`,
    /// the point on the ground under it in that frame. `strength` is 1 for a shell through it
    /// (`looks::hull`'s `Hit::strength`).
    #[allow(clippy::too_many_arguments)]
    pub fn hit(&mut self, id: u32, size: f32, px: f32, py: f32, pz: f32, ax: f32, ay: f32, az: f32, wx: f32, wy: f32, wz: f32, strength: f32) {
        self.flinch.hit(id, size, [px, py, pz], [ax, ay, az], [wx, wy, wz], strength);
    }

    /// Vehicle `id`'s model drawn at `(x, y, z)`, metres, turned by `(qx, qy, qz, qw)`, as its rocking
    /// moves it after `seconds` more: true with the pose written to `POSE` numbers at `outPtr`, false
    /// once it is not rocking (never struck, or come to rest now and forgotten), when it is drawn as it is.
    #[allow(clippy::too_many_arguments)]
    pub fn pose(&mut self, id: u32, x: f64, y: f64, z: f64, qx: f32, qy: f32, qz: f32, qw: f32, seconds: f32) -> bool {
        let Some((at, turn)) = self.flinch.rocked(id, [x, y, z], [qx, qy, qz, qw], seconds) else { return false };
        self.out[..3].copy_from_slice(&at);
        for (out, q) in self.out[3..].iter_mut().zip(turn) {
            *out = f64::from(q);
        }
        true
    }

    /// Where the numbers the last rocking `pose` wrote are in this module's memory, a byte offset. It
    /// never moves.
    #[wasm_bindgen(js_name = outPtr)]
    pub fn out_ptr(&self) -> usize {
        self.out.as_ptr() as usize
    }

    /// Forgets vehicle `id`: it is gone.
    pub fn forget(&mut self, id: u32) {
        self.flinch.forget(id);
    }

    /// Forgets every vehicle: a new session.
    pub fn clear(&mut self) {
        self.flinch.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_struck_vehicle_is_posed_rocking_until_it_comes_to_rest_and_is_then_drawn_as_it_is() {
        let mut flinch = Flinch::new();
        assert!(!flinch.pose(1, 3.0, 1.0, 2.0, 0.0, 0.0, 0.0, 1.0, 1.0 / 60.0), "never struck");
        flinch.hit(1, 1.0, 0.0, -1.0, 0.0, -1.5, 1.0, 0.0, 1.0, 0.0, 0.0, 1.0);
        assert!(flinch.pose(1, 3.0, 1.0, 2.0, 0.0, 0.0, 0.0, 1.0, 1.0 / 60.0));
        let [x, _, _, _, _, qz, qw] = flinch.out[..] else { unreachable!() };
        assert!(x > 3.0 && qz < 0.0 && qw < 1.0, "shoved along +x and its top tipped that way: {:?}", flinch.out);
        let rocked = (0..600).take_while(|_| flinch.pose(1, 3.0, 1.0, 2.0, 0.0, 0.0, 0.0, 1.0, 1.0 / 60.0)).count();
        assert!(rocked > 10 && rocked < 300, "it comes to rest within a few seconds: {rocked} frames");
        flinch.hit(2, 1.0, 0.0, -1.0, 0.0, -1.5, 1.0, 0.0, 1.0, 0.0, 0.0, 1.0);
        flinch.forget(2);
        assert!(!flinch.pose(2, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 1.0 / 60.0), "forgotten");
    }
}
