//! The prizes a soldier carries on their back and drops when they die: the backpack (GAME-MODES.md#the-backpack) and a
//! delivery's parcel (GAME-MODES.md#deliveries). Their models (`backpack.glb`, `parcel.glb`, built by
//! `tools/vehicles/build_prizes.py`) are at the size they are worn; lying on the ground to be picked up,
//! each is drawn larger, so it catches the eye.

use shared::consts::{KIND_BACKPACK, KIND_PARCEL};

/// How a prize lying on the ground is drawn: its kind, how far over the ground its bottom is, metres, and
/// how many times its worn size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lying {
    pub kind: u8,
    pub lift: f32,
    pub scale: f32,
}

/// Each prize that lies about.
pub const LYING: [Lying; 2] = [Lying { kind: KIND_BACKPACK, lift: 0.15, scale: 1.6 }, Lying { kind: KIND_PARCEL, lift: 0.15, scale: 1.4 }];

/// How a prize of kind `kind` is drawn lying on the ground, or `None` for a kind that is not a prize.
pub fn lying(kind: u8) -> Option<Lying> {
    LYING.iter().find(|lying| lying.kind == kind).copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dropped_prize_lies_raised_and_larger_than_worn() {
        for kind in [KIND_BACKPACK, KIND_PARCEL] {
            let lying = lying(kind).unwrap();
            assert!(lying.scale > 1.0 && lying.lift > 0.0, "{kind}");
        }
        assert_eq!(lying(shared::consts::KIND_TANK), None);
    }
}
