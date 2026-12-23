//! How an aeroplane's wheels fold away in flight, for a kind whose legs do (`KindLook::gear`): each leg of its
//! model, `gear_L` and `gear_R`, turns about its hinge at the wing's root, up while the plane is well clear of
//! the ground and down again for a landing. It is only drawn: the physics has its wheels out all the time.
//! The browser's `render/plane.ts` and the Quest's `spin.rs` draw from this.

/// How a kind's legs fold.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gear {
    /// What the left leg turns about to fold, a unit vector in the hull frame through its node's origin, and
    /// how far, radians. The right leg's turn is its mirror image.
    pub axis: [f32; 3],
    pub angle: f32,
    /// The legs are up while the hull's middle is more than this over what is under it, metres.
    pub over: f32,
    /// How long they take to fold, seconds.
    pub seconds: f32,
}

/// The Spitfire's: outwards into its wings. The hinge and the turn are `tools/vehicles/build_spitfire.py`'s,
/// which prints them.
pub const SPITFIRE_GEAR: Gear = Gear { axis: [-0.235, 0.2795, -0.931], angle: 1.5676, over: 10.0, seconds: 1.6 };

impl Gear {
    /// How far its legs are drawn towards, 0 down and 1 folded, `height` metres over what is under it.
    pub fn told(&self, height: f32) -> f32 {
        if height > self.over { 1.0 } else { 0.0 }
    }

    /// How far they are drawn folded, `seconds` on from `drawn`, on their way to what `height` tells them.
    pub fn follow(&self, drawn: f32, height: f32, seconds: f32) -> f32 {
        crate::spin::follow(drawn, self.told(height), 1.0 / self.seconds, 1.0 / self.seconds, seconds)
    }

    /// The turn of the left leg, or the right one, about its hinge while `folded` of the way up: x, y, z, w.
    pub fn turn(&self, left: bool, folded: f32) -> [f32; 4] {
        let [x, y, z] = self.axis;
        let axis = if left { [x, y, z] } else { [x, -y, -z] };
        let length = axis.iter().map(|c| c * c).sum::<f32>().sqrt();
        let (sin, cos) = (self.angle * folded * 0.5).sin_cos();
        [axis[0] / length * sin, axis[1] / length * sin, axis[2] / length * sin, cos]
    }
}
