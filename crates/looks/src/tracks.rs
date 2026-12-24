//! What a tracked kind's tracks look like: the links' shoes, the guide horns inside, and their colours.
//! The browser draws a texture of one link from these (`render/tracks.ts`) and scrolls it round the
//! wheels as the vehicle drives; its model's track parts carry how far along the loop each point is, in
//! links (`track` in `tools/vehicles/common.py`). The Quest draws a plain band.

/// How far from the eye a tracked vehicle's wheels are drawn as its model's coarse `wheel_far`, metres:
/// plain twelve-sided discs that do not turn, rather than the turning wheels with their tyres, bolts,
/// ribs and the sprocket's teeth, which are less than a pixel across from there
/// (`far_wheels` in `tools/vehicles/common.py`). The browser's `TankModel` and the Quest swap them
/// at this distance.
pub const FAR_WHEELS: f32 = 40.0;

/// How a kind's track links look.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tracks {
    /// Each shoe has a rubber pad on its tread, as on a modern tank; otherwise it is bare steel with a
    /// grouser across it, to bite into the ground.
    pub pads: bool,
    /// How many guide horns stand up on the inside of each link, between the road wheels' tyres: 1 in
    /// the middle, or 2 with the wheels running between them.
    pub guides: u8,
    /// The steel of the links, as sRGB.
    pub steel: u32,
    /// The rubber of the pads, as sRGB.
    pub rubber: u32,
    /// The dried mud and grime caked in the gaps and grooves, as sRGB.
    pub mud: u32,
}

/// Cast steel links, each with a grouser across it and one guide horn in the middle: a tank of the
/// fifties, as the Centurion and the Strv S.
pub const CAST_STEEL: Tracks = Tracks { pads: false, guides: 1, steel: 0x4d4943, rubber: 0x1f1f1d, mud: 0x5b4b37 };

/// Steel links with rubber pads on their shoes and a pair of guide horns: a modern tank or an infantry
/// fighting vehicle, as the Strv 122 and the Strf 90.
pub const PADDED: Tracks = Tracks { pads: true, guides: 2, steel: 0x45433f, rubber: 0x1d1d1b, mud: 0x56483a };

/// Light steel links with a grouser and twin guides: the Pbv 302.
pub const LIGHT_STEEL: Tracks = Tracks { pads: false, guides: 2, steel: 0x4a4741, rubber: 0x1f1f1d, mud: 0x5b4b37 };

/// A wide band of rubber moulded in one, its grousers and guides too: the Bv 206.
pub const RUBBER_BAND: Tracks = Tracks { pads: false, guides: 2, steel: 0x262624, rubber: 0x1c1c1a, mud: 0x4a3f31 };
