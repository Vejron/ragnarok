//! A turret and its gun as they are trained: where the two parts of a model that move on it
//! (`models::Parts`) are drawn for the `turret` component's yaw and pitch, as the browser's
//! `render/tank.ts` turns its `turret` node about +y and nods its `gun` node about +x.

use shared::quat::{NO_TURN, about_y, rotate, times};

/// A part moved on its model: what its shape, which is in the model's frame, is turned by, and
/// then moved by, metres, to be where it is trained.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Moved {
    pub turn: [f32; 4],
    pub offset: [f32; 3],
}

impl Moved {
    /// Where the part is in the world, and how it is turned there, on a model at `position`
    /// turned by `orientation`.
    pub fn on(&self, position: [f64; 3], orientation: [f32; 4]) -> ([f64; 3], [f32; 4]) {
        let offset = rotate(orientation, self.offset);
        (std::array::from_fn(|k| position[k] + f64::from(offset[k])), times(orientation, self.turn))
    }

    /// This move made on a part that `carrier` then carries: a roof gun trained on its mount, and
    /// the mount on a turret that is turned itself.
    pub fn on_top_of(&self, carrier: &Moved) -> Moved {
        let carried = rotate(carrier.turn, self.offset);
        Moved { turn: times(carrier.turn, self.turn), offset: std::array::from_fn(|k| carrier.offset[k] + carried[k]) }
    }
}

/// A turret turned `yaw` radians to the left and its gun raised `pitch` radians, in the model's frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lay {
    pub turret: Moved,
    pub gun: Moved,
    /// The rear car of a vehicle built of two, bent about the joint (`bent`).
    pub rear: Moved,
    /// The point the gun nods about, as trained, metres, and the way its barrel points.
    pub from: [f32; 3],
    pub along: [f32; 3],
}

impl Lay {
    /// For a turret that turns about `turret` and a gun that nods about `gun`, points of the
    /// model, metres. A model without a turret has a gun that only nods, and one without a gun
    /// node nods nothing.
    pub fn of(turret: Option<[f32; 3]>, gun: Option<[f32; 3]>, yaw: f32, pitch: f32) -> Self {
        let round = if turret.is_some() { about_y(yaw) } else { NO_TURN };
        let up = [(pitch * 0.5).sin(), 0.0, 0.0, (pitch * 0.5).cos()];
        let gun = gun.or(turret).unwrap_or_default();
        let ring = turret.unwrap_or(gun);
        // A point `v` of the turret goes to `ring + round (v - ring)`.
        let swung = rotate(round, ring);
        let turret = Moved { turn: round, offset: std::array::from_fn(|k| ring[k] - swung[k]) };
        // One of the gun nods about `gun` first: `ring + round (gun + up (v - gun) - ring)`.
        let nodded = rotate(up, gun);
        let carried = rotate(round, std::array::from_fn(|k| gun[k] - nodded[k] - ring[k]));
        let from = rotate(round, std::array::from_fn(|k| gun[k] - ring[k]));
        Self {
            turret,
            gun: Moved { turn: times(round, up), offset: std::array::from_fn(|k| ring[k] + carried[k]) },
            rear: Moved { turn: NO_TURN, offset: [0.0; 3] },
            from: std::array::from_fn(|k| ring[k] + from[k]),
            along: rotate(times(round, up), [0.0, 0.0, -1.0]),
        }
    }

    /// With the rear car of a vehicle built of two turned by `bend` against its front one about
    /// `joint`, a point of the model, metres; as it is for a vehicle with no such car.
    pub fn bent(self, joint: Option<[f32; 3]>, bend: Option<[f32; 4]>) -> Self {
        let Some((joint, bend)) = joint.zip(bend) else { return self };
        let swung = rotate(bend, joint);
        Self { rear: Moved { turn: bend, offset: std::array::from_fn(|k| joint[k] - swung[k]) }, ..self }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::FRAC_PI_2;

    fn near(a: [f32; 3], b: [f32; 3]) -> bool {
        a.iter().zip(&b).all(|(a, b)| (a - b).abs() < 1e-5)
    }

    /// Where a point of a part ends up in the model's frame.
    fn moved(part: &Moved, v: [f32; 3]) -> [f32; 3] {
        let turned = rotate(part.turn, v);
        std::array::from_fn(|k| turned[k] + part.offset[k])
    }

    #[test]
    fn a_turret_turned_a_quarter_to_the_left_swings_its_muzzle_round_its_ring_to_the_left() {
        // A ring 1 m up and 0.4 m ahead of the model's middle, the gun on it, a muzzle 3 m ahead.
        let ring = [0.0, 1.0, -0.4];
        let lay = Lay::of(Some(ring), Some(ring), FRAC_PI_2, 0.0);
        assert!(near(moved(&lay.turret, ring), ring), "the ring stays where it is");
        assert!(near(moved(&lay.gun, [0.0, 1.0, -3.4]), [-3.0, 1.0, -0.4]));
        assert!(near(lay.along, [-1.0, 0.0, 0.0]) && near(lay.from, ring));
    }

    #[test]
    fn a_gun_raised_lifts_its_muzzle_about_its_own_pivot_which_goes_round_with_the_turret() {
        // The gun nods about a point 1 m ahead of the ring.
        let (ring, gun) = ([0.0, 1.0, 0.0], [0.0, 1.0, -1.0]);
        let lay = Lay::of(Some(ring), Some(gun), FRAC_PI_2, FRAC_PI_2);
        // Its pivot has gone round to the left, and the muzzle 2 m along the barrel is over it.
        assert!(near(lay.from, [-1.0, 1.0, 0.0]), "{:?}", lay.from);
        assert!(near(moved(&lay.gun, [0.0, 1.0, -3.0]), [-1.0, 3.0, 0.0]));
        assert!(near(lay.along, [0.0, 1.0, 0.0]));
    }

    #[test]
    fn a_roof_gun_trained_on_a_turned_turret_goes_round_with_the_turret_too() {
        // A turret on a ring at the middle, a roof gun 1 m right of it that points ahead, its
        // muzzle 1 m ahead of its mount.
        let turret = Lay::of(Some([0.0; 3]), None, FRAC_PI_2, 0.0);
        let roof = Lay::of(Some([1.0, 0.0, 0.0]), Some([1.0, 0.0, 0.0]), FRAC_PI_2, 0.0);
        let gun = roof.gun.on_top_of(&turret.turret);
        // The gun turned left on its mount points left, and the turret's quarter turn left takes the
        // mount ahead of the ring and the muzzle round to point behind.
        assert!(near(moved(&gun, [1.0, 0.0, 0.0]), [0.0, 0.0, -1.0]), "{:?}", moved(&gun, [1.0, 0.0, 0.0]));
        assert!(near(moved(&gun, [1.0, 0.0, -1.0]), [0.0, 0.0, 0.0]), "{:?}", moved(&gun, [1.0, 0.0, -1.0]));
    }

    #[test]
    fn a_gun_with_no_turret_under_it_only_nods_and_a_part_rides_on_its_hull() {
        let lay = Lay::of(None, Some([0.0, 0.5, -1.0]), 1.0, 0.0);
        assert_eq!(lay.gun, Moved { turn: NO_TURN, offset: [0.0; 3] });
        // On a hull 10 m along +x that faces left, a turret's offset goes round with the hull.
        let part = Moved { turn: NO_TURN, offset: [0.0, 0.0, -1.0] };
        let (at, turn) = part.on([10.0, 0.0, 0.0], about_y(FRAC_PI_2));
        assert!((at[0] - 9.0).abs() < 1e-5 && at[2].abs() < 1e-5, "{at:?}");
        assert_eq!(turn, about_y(FRAC_PI_2));
    }
}
