//! The pieces that come off a vehicle other than a car's own wear (`wear.rs`): a turret, a wing (an
//! Anvil's half of its crossbar with its nacelle), a walker's leg, a rotor or a propeller, shot off by
//! itself or blown clear as the vehicle goes up (`looks::wear::WRECK_PIECES`), as the browser's
//! `entities/presenters/wear.ts` throws them, and every part of a folding machine as it goes up. Each is
//! thrown once, the first frame it is off, and drawn again once it is back; a vehicle first seen with a
//! piece off throws nothing.

use std::collections::HashMap;

use looks::wear::{WRECK_OUT, WRECK_PIECES, WRECK_UP};

/// A folding machine's parts (`client_core::fold::Rig::nodes`) are pieces counted on from after
/// `WRECK_PIECES`: part `n` is piece `FOLDED + n`.
pub const FOLDED: usize = WRECK_PIECES.len();

/// What became of a piece this frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Off {
    /// It is on: draw it.
    On,
    /// It came off just now: throw it.
    Thrown,
    /// It came off before: it is gone.
    Gone,
}

/// The pieces off one vehicle.
#[derive(Default)]
struct Vehicle {
    /// Which pieces are off, a bit each: those of `WRECK_PIECES`, then a folding machine's parts.
    off: u64,
    /// Seen since the last sweep.
    seen: bool,
    /// First seen this frame: what is off already is not thrown.
    fresh: bool,
}

/// The pieces off every vehicle in sight.
#[derive(Default)]
pub struct Shed {
    vehicles: HashMap<u32, Vehicle>,
    /// The dice the throws are scattered by: the same every run.
    dice: u32,
}

impl Shed {
    fn roll(&mut self, low: f32, high: f32) -> f32 {
        self.dice = self.dice.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        low + (self.dice >> 8) as f32 / 16_777_216.0 * (high - low)
    }

    /// Piece `piece` (of `WRECK_PIECES`, or after them a folding machine's part, `FOLDED`) of vehicle
    /// `id` is `off` or on this frame: what becomes of it.
    pub fn piece(&mut self, id: u32, piece: usize, off: bool) -> Off {
        let vehicle = self.vehicles.entry(id).or_insert_with(|| Vehicle { fresh: true, ..Vehicle::default() });
        vehicle.seen = true;
        let bit = 1_u64 << piece;
        if !off {
            vehicle.off &= !bit;
            return Off::On;
        }
        let first = vehicle.off & bit == 0;
        vehicle.off |= bit;
        if first && !vehicle.fresh { Off::Thrown } else { Off::Gone }
    }

    /// How a piece `out` (metres in the world, from the vehicle's middle to the piece's) is thrown as
    /// its vehicle, going at `velocity`, goes up: out from the middle and up (`WRECK_OUT`,
    /// `WRECK_UP`), a piece over the middle whichever way chance has it.
    pub fn blown(&mut self, out: [f32; 3], velocity: [f32; 3]) -> [f32; 3] {
        let mut way = [out[0], out[2]];
        if way[0].hypot(way[1]) < 0.5 {
            way = [self.roll(-1.0, 1.0), self.roll(-1.0, 1.0)];
        }
        let length = way[0].hypot(way[1]).max(1e-3);
        let speed = self.roll(WRECK_OUT[0], WRECK_OUT[1]) / length;
        let up = self.roll(WRECK_UP[0], WRECK_UP[1]);
        [velocity[0] + way[0] * speed, velocity[1] + up, velocity[2] + way[1] * speed]
    }

    /// How a piece shot off by itself is thrown from a vehicle going at `velocity`: a little either
    /// way and up, as the browser's `torn`.
    pub fn torn(&mut self, velocity: [f32; 3]) -> [f32; 3] {
        [velocity[0] + self.roll(-3.0, 3.0), velocity[1] + self.roll(3.0, 6.0), velocity[2] + self.roll(-3.0, 3.0)]
    }

    /// Forgets those not seen since the last sweep; those seen are no longer fresh.
    pub fn sweep(&mut self) {
        self.vehicles.retain(|_, vehicle| {
            vehicle.fresh = false;
            std::mem::take(&mut vehicle.seen)
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_piece_is_thrown_once_when_it_comes_off_and_drawn_again_once_it_is_back() {
        let mut shed = Shed::default();
        assert_eq!(shed.piece(1, 0, false), Off::On);
        shed.sweep();
        assert_eq!(shed.piece(1, 0, true), Off::Thrown);
        assert_eq!(shed.piece(1, 1, true), Off::Thrown, "each piece by itself");
        shed.sweep();
        assert_eq!(shed.piece(1, 0, true), Off::Gone);
        assert_eq!(shed.piece(1, 0, false), Off::On, "renewed");
    }

    #[test]
    fn every_part_of_a_folding_machine_is_a_piece_of_its_own() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../client/public/models/skua.glb");
        let rig = client_core::fold::Rig::read(&std::fs::read(path).unwrap()).unwrap();
        assert!(FOLDED + rig.nodes.len() <= 64, "{} parts", rig.nodes.len());
        let mut shed = Shed::default();
        shed.sweep();
        assert_eq!(shed.piece(1, 1, false), Off::On);
        shed.sweep();
        for part in 0..rig.nodes.len() {
            assert_eq!(shed.piece(1, FOLDED + part, true), Off::Thrown, "part {part}");
        }
        assert_eq!(shed.piece(1, 1, false), Off::On, "apart from a wing of `WRECK_PIECES`");
    }

    #[test]
    fn a_vehicle_first_seen_with_a_piece_off_throws_nothing() {
        let mut shed = Shed::default();
        assert_eq!(shed.piece(2, 3, true), Off::Gone);
        shed.sweep();
        assert_eq!(shed.piece(2, 3, true), Off::Gone);
        assert_eq!(shed.piece(2, 4, true), Off::Thrown, "but what comes off after");
    }

    #[test]
    fn a_piece_blown_clear_goes_out_from_the_middle_and_up_and_one_over_the_middle_goes_somewhere() {
        let mut shed = Shed::default();
        let [x, y, z] = shed.blown([3.0, 0.0, 0.0], [0.0; 3]);
        assert!((WRECK_OUT[0] - 1e-3..=WRECK_OUT[1] + 1e-3).contains(&x) && z.abs() < 1e-3, "{x} {z}");
        assert!((WRECK_UP[0]..=WRECK_UP[1]).contains(&y));
        let [x, _, z] = shed.blown([0.0, 2.0, 0.0], [0.0; 3]);
        assert!(x.hypot(z) >= WRECK_OUT[0] - 1e-3);
    }
}
