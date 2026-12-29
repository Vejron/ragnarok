//! How an aeroplane's wheels fold away in flight, for a kind whose legs do (`KindLook::gear`): each part of its
//! model that folds, a leg or a door over one, turns about its hinge, up while the plane is well clear of the
//! ground and down again for a landing. It is only drawn: the physics has its wheels out all the time. The
//! browser's `render/plane.ts` and the Quest's `spin.rs` draw from this.
//!
//! The transport plane's ramp opens the same way (`KindLook::ramp`), as far as the server says it is open.

/// How a kind's wheels fold.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gear {
    /// What of its model folds.
    pub folds: &'static [Fold],
    /// The wheels are up while the hull's middle is more than this over what is under it, metres.
    pub over: f32,
    /// How long they take to fold, seconds.
    pub seconds: f32,
}

/// One part that folds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fold {
    /// Its node in the model, whose origin is on its hinge.
    pub node: &'static str,
    /// What it turns about to fold, a unit vector in the hull frame through its hinge, and how far, radians.
    pub axis: [f32; 3],
    pub angle: f32,
    /// When it turns, as shares of the whole fold: a door shuts only once the wheel is through it.
    pub from: f32,
    pub to: f32,
}

/// A part that turns all the while the wheels fold.
const fn leg(node: &'static str, axis: [f32; 3], angle: f32) -> Fold {
    Fold { node, axis, angle, from: 0.0, to: 1.0 }
}

/// A leg with doors to shut behind it, and one of those doors, hinged along the hull: `angle` is its turn about
/// straight ahead, + the way a screw goes in.
const fn first(node: &'static str, axis: [f32; 3], angle: f32) -> Fold {
    Fold { node, axis, angle, from: 0.0, to: 0.72 }
}
const fn door(node: &'static str, angle: f32) -> Fold {
    Fold { node, axis: [0.0, 0.0, -1.0], angle, from: 0.68, to: 1.0 }
}

/// The Spitfire's: each leg outwards into its wing. The hinges and the turns are
/// `tools/vehicles/build_spitfire.py`'s, which prints them.
pub const SPITFIRE_GEAR: Gear = Gear {
    folds: &[leg("gear_L", [-0.235, 0.2795, -0.931], 1.5676), leg("gear_R", [-0.235, -0.2795, 0.931], 1.5676)],
    over: 10.0,
    seconds: 1.6,
};

/// The Pe-2's: the main legs back into the engines' nacelles and the tail wheel forward into the tail, and then the
/// two doors under each. The hinges and the turns are `tools/vehicles/build_pe2.py`'s, which prints them.
pub const PE2_GEAR: Gear = Gear {
    folds: &[
        first("gear_L", [1.0, 0.0, 0.0], -1.4485),
        door("gear_L_out", 1.7453),
        door("gear_L_in", -1.7453),
        first("gear_R", [1.0, 0.0, 0.0], -1.4485),
        door("gear_R_in", 1.7453),
        door("gear_R_out", -1.7453),
        first("gear_tail", [1.0, 0.0, 0.0], -std::f32::consts::FRAC_PI_2),
        door("gear_tail_L", 1.7453),
        door("gear_tail_R", -1.7453),
    ],
    over: 10.0,
    seconds: 3.0,
};

/// The transport plane's: the wheels in its nose forward into it, and either side's two pairs straight up into the
/// fairing over them, the front one on an arm hinged ahead of it and the rear one on an arm hinged behind. Then the
/// doors under them close. The hinges and the turns are `tools/vehicles/build_cargo_plane.py`'s, which prints them.
pub const CARGO_PLANE_GEAR: Gear = Gear {
    folds: &[
        first("gear_nose", [1.0, 0.0, 0.0], 1.5986),
        door("gear_nose_L", 1.7104),
        door("gear_nose_R", -1.7104),
        first("gear_L", [1.0, 0.0, 0.0], -1.3457),
        first("gear_L2", [1.0, 0.0, 0.0], 1.3457),
        door("gear_L_door", -0.8029),
        first("gear_R", [1.0, 0.0, 0.0], -1.3457),
        first("gear_R2", [1.0, 0.0, 0.0], 1.3457),
        door("gear_R_door", 0.8029),
    ],
    over: 12.0,
    seconds: 4.0,
};

/// The transport plane's ramp: the lower half down on its hinge at the hold's floor until it lies a little below
/// level behind it, and the upper half up inside the tail. The builder prints these too.
pub const CARGO_PLANE_RAMP: &[Fold] = &[leg("ramp", [1.0, 0.0, 0.0], 0.485), leg("ramp_upper", [1.0, 0.0, 0.0], 0.505)];

impl Gear {
    /// How far its wheels are drawn towards, 0 down and 1 folded, `height` metres over what is under it.
    pub fn told(&self, height: f32) -> f32 {
        if height > self.over { 1.0 } else { 0.0 }
    }

    /// How far they are drawn folded, `seconds` on from `drawn`, on their way to what `height` tells them.
    pub fn follow(&self, drawn: f32, height: f32, seconds: f32) -> f32 {
        crate::spin::follow(drawn, self.told(height), 1.0 / self.seconds, 1.0 / self.seconds, seconds)
    }
}

impl Fold {
    /// Its turn about its hinge while the wheels are `folded` of the way up, or the ramp of the way open: x, y, z, w.
    pub fn turn(&self, folded: f32) -> [f32; 4] {
        let share = ((folded - self.from) / (self.to - self.from)).clamp(0.0, 1.0);
        let length = self.axis.iter().map(|c| c * c).sum::<f32>().sqrt();
        let (sin, cos) = (self.angle * share * 0.5).sin_cos();
        [self.axis[0] / length * sin, self.axis[1] / length * sin, self.axis[2] / length * sin, cos]
    }
}
