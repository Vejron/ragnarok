//! A Titan as the browser draws it (`client_core::titan::Animated`): one `TitanFrames` for each Titan
//! drawn, which reads its limbs from everyone else as last sampled (`Others`) inside the module and
//! writes each frame's parts, fists, gun, nozzles, soles, footfalls, barrels, head and searchlight to one
//! flat list of numbers in this module's memory, which `client/src/render/titan.ts` places its model's nodes
//! from. And its fists under mouse and keyboard (`client_core::titan::Guard`), as `TitanGuard`.

use crate::others::Others;
use client_core::titan::{Animated, Frame, Gaze, Guard, Limbs, head_turn};
use shared::replicated::{Component, Titan};
use wasm_bindgen::prelude::*;

/// Where each thing a frame says starts in `TitanFrames`' numbers, as `render/titan.ts` reads them.
/// Every part (`client_core::titan::Part`, in `Posed`'s order: the torso, the head, then the left arm
/// and leg's shoulder armour, upper arm, forearm, fist, thigh, shin and foot, then the right's), each where
/// it is and how it is turned in the hull's frame, x, y, z and x, y, z, w.
pub const PARTS: usize = 0;
/// How many numbers each part takes.
pub const PART: usize = 7;
/// The middle of each fist (left, right), x, y, z in the hull's frame, metres, where the arm reaches.
pub const FISTS: usize = 112;
/// The gun's line: the point on it abreast of its fist and the way it points, x, y, z and x, y, z in the
/// hull's frame.
pub const GUN: usize = 118;
/// Its thrusters' nozzles, on its back (left, right) and behind its calves (left, right): the middle of each
/// one's mouth and the way its flame goes, x, y, z and x, y, z in the hull's frame.
pub const NOZZLES: usize = 124;
/// How many nozzles it has.
pub const NOZZLE_COUNT: usize = 4;
/// The underside of each foot from the middle of the hull, x, y, z along the world's axes, metres.
pub const SOLES: usize = 148;
/// Whether each hand is closed, 1 or 0.
pub const CLOSED: usize = 154;
/// Whether each foot came down this frame, 1 or 0.
pub const FEET_DOWN: usize = 156;
/// How fast it was coming down when it landed out of the air this frame, m/s; NaN when it did not.
pub const LANDED: usize = 158;
/// How far the gun's barrels are turned about its line, radians.
pub const BARRELS: usize = 159;
/// How its head is turned from the hull, yaw and pitch, radians.
pub const HEAD: usize = 160;
/// Where its searchlight shines from and the way it points, x, y, z and x, y, z in the hull's frame.
pub const LAMP: usize = 162;
/// How many numbers a frame is.
pub const LEN: usize = 168;

/// What a frame's gaze says: none, slewed as the server would turn the head, or there at once.
const GAZE_SLEW: u8 = 1;
const GAZE_SNAP: u8 = 2;

fn gaze(mode: u8, yaw: f32, pitch: f32) -> Option<Gaze> {
    (mode == GAZE_SLEW || mode == GAZE_SNAP).then_some(Gaze { turn: [yaw, pitch], snap: mode == GAZE_SNAP })
}

/// One Titan as it is drawn from frame to frame.
#[wasm_bindgen]
pub struct TitanFrames {
    animated: Animated,
    /// The last frame's numbers (`LEN` of them), never reallocated, so `outPtr` holds.
    out: Vec<f32>,
}

impl Default for TitanFrames {
    fn default() -> Self {
        TitanFrames { animated: Animated::default(), out: vec![0.0; LEN] }
    }
}

impl TitanFrames {
    fn write(&mut self, frame: &Frame) {
        let out = &mut self.out;
        for (index, placed) in frame.posed.parts.iter().enumerate() {
            let at = PARTS + index * PART;
            out[at..at + 3].copy_from_slice(&placed.at);
            out[at + 3..at + 7].copy_from_slice(&placed.turn);
        }
        for side in 0..2 {
            out[FISTS + side * 3..FISTS + side * 3 + 3].copy_from_slice(&frame.fists[side]);
            out[SOLES + side * 3..SOLES + side * 3 + 3].copy_from_slice(&frame.soles[side]);
            out[CLOSED + side] = if frame.closed[side] { 1.0 } else { 0.0 };
            out[FEET_DOWN + side] = if frame.stomp.feet[side] { 1.0 } else { 0.0 };
        }
        for (at, (from, way)) in std::iter::once((GUN, frame.gun)).chain((0..NOZZLE_COUNT).map(|k| (NOZZLES + k * 6, frame.nozzles[k]))) {
            out[at..at + 3].copy_from_slice(&from);
            out[at + 3..at + 6].copy_from_slice(&way);
        }
        out[LANDED] = frame.stomp.landed.unwrap_or(f32::NAN);
        out[BARRELS] = frame.barrels;
        out[HEAD..HEAD + 2].copy_from_slice(&frame.head);
        out[LAMP..LAMP + 3].copy_from_slice(&frame.lamp.0);
        out[LAMP + 3..LAMP + 6].copy_from_slice(&frame.lamp.1);
    }

    #[allow(clippy::too_many_arguments)]
    fn step(&mut self, limbs: Option<&Limbs>, x: f64, y: f64, z: f64, rotation: [f32; 4], seconds: f32, gaze: Option<Gaze>) {
        let frame = self.animated.frame(limbs, [x, y, z], rotation, seconds, gaze);
        self.write(&frame);
    }
}

#[wasm_bindgen]
impl TitanFrames {
    #[wasm_bindgen(constructor)]
    pub fn new() -> TitanFrames {
        TitanFrames::default()
    }

    /// A frame `seconds` after the one before of Titan `id`, its hull at `x`, `y`, `z` and turned by
    /// `qx`..`qw`, its limbs as `others`' last `sampleAll` drew them (hanging, for one not drawn or
    /// not told of), its own pilot's look `gaze` (0 none, 1 slewed as the server turns the head, 2
    /// there at once) turning the head by `gaze_yaw` and `gaze_pitch` (`titanHeadTurn`). What it says
    /// is `LEN` numbers at `outPtr`.
    #[wasm_bindgen(js_name = frameOf)]
    #[allow(clippy::too_many_arguments)]
    pub fn frame_of(&mut self, others: &Others, id: u32, x: f64, y: f64, z: f64, qx: f32, qy: f32, qz: f32, qw: f32, seconds: f32, gaze_mode: u8, gaze_yaw: f32, gaze_pitch: f32) {
        let limbs = others.store().limbs(id);
        self.step(limbs.as_ref(), x, y, z, [qx, qy, qz, qw], seconds, gaze(gaze_mode, gaze_yaw, gaze_pitch));
    }

    /// As `frameOf`, with its limbs as a `titan` component's fields in the game's units, in wire order
    /// (`limbs_of`), or hanging for none: for the specs.
    #[allow(clippy::too_many_arguments)]
    pub fn frame(&mut self, limbs: &[f32], x: f64, y: f64, z: f64, qx: f32, qy: f32, qz: f32, qw: f32, seconds: f32, gaze_mode: u8, gaze_yaw: f32, gaze_pitch: f32) {
        let limbs = limbs_of(limbs);
        self.step(limbs.as_ref(), x, y, z, [qx, qy, qz, qw], seconds, gaze(gaze_mode, gaze_yaw, gaze_pitch));
    }

    /// Where the last frame's numbers start in this module's memory, a byte offset. It does not move.
    #[wasm_bindgen(js_name = outPtr)]
    pub fn out_ptr(&self) -> usize {
        self.out.as_ptr() as usize
    }

    /// `rounds` left its gun since the frame before (`Animated::kick`).
    pub fn kick(&mut self, rounds: u32) {
        self.animated.kick(rounds);
    }

    /// A round struck arm `arm` (0 left), by the shoulder if `upper`, going along `wx`, `wy`, `wz` (a
    /// unit vector in the hull's frame), with `strength` (`Animated::knock`).
    pub fn knock(&mut self, arm: u8, upper: bool, wx: f32, wy: f32, wz: f32, strength: f32) {
        self.animated.knock(usize::from(arm.min(1)), upper, [wx, wy, wz], strength);
    }
}

/// A Titan's limbs from the fields of its `titan` component in the game's units, in wire order (as a
/// snapshot drawn by itself has them, the stepping foot lifted), or nothing for an empty list.
fn limbs_of(fields: &[f32]) -> Option<Limbs> {
    (fields.len() >= Titan::FIELDS.len()).then(|| {
        let field = |name: &str| Titan::FIELDS.iter().position(|(field, ..)| *field == name).map_or(0.0, |at| fields[at]);
        let step = field("step") as u8;
        Limbs::drawn(field, (step, step, 0.0))
    })
}

/// How a Titan's head is turned from its hull, `[yaw, pitch]` in radians, to follow its pilot's look
/// along `yaw` and `pitch` in the world from a hull turned by `qx`..`qw`, within what its neck allows
/// (`client_core::titan::head_turn`).
#[wasm_bindgen(js_name = titanHeadTurn)]
pub fn titan_head_turn(yaw: f32, pitch: f32, qx: f32, qy: f32, qz: f32, qw: f32) -> Vec<f32> {
    head_turn(yaw, pitch, [qx, qy, qz, qw]).to_vec()
}

/// A Titan's fists under mouse and keyboard (`client_core::titan::Guard`).
#[wasm_bindgen]
#[derive(Default)]
pub struct TitanGuard {
    guard: Guard,
}

#[wasm_bindgen]
impl TitanGuard {
    #[wasm_bindgen(constructor)]
    pub fn new() -> TitanGuard {
        TitanGuard::default()
    }

    /// Back to the guard, for a pilot who has just climbed in.
    pub fn reset(&mut self) {
        self.guard.reset();
    }

    /// One tick: what the pilot's `buttons` and the point `ax`, `ay`, `az` in the world the middle of
    /// the screen is on ask of the fists of a Titan whose hull is at `x`, `y`, `z` and turned by
    /// `qx`..`qw`, as `[lx, ly, lz, rx, ry, rz, flags]`, the fists in centimetres in the hull's frame:
    /// the `ClientHands` to send.
    #[allow(clippy::too_many_arguments)]
    pub fn step(&mut self, buttons: u32, ax: f64, ay: f64, az: f64, x: f64, y: f64, z: f64, qx: f32, qy: f32, qz: f32, qw: f32) -> Vec<i16> {
        let hands = self.guard.step(buttons, [ax, ay, az], [x, y, z], [qx, qy, qz, qw]);
        vec![hands.lx, hands.ly, hands.lz, hands.rx, hands.ry, hands.rz, i16::from(hands.flags)]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use client_core::titan::Part;
    use shared::consts::{KIND_TITAN, TITAN_FIST_REST, TITAN_RIDE_HEIGHT};
    use shared::protocol::{HANDS_REACH_LEFT, HANDS_REACH_RIGHT, S_SNAPSHOT, Snapshot, encode};
    use shared::replicated::{Kind, Orientation, Place, Replicated, diff};

    #[test]
    fn a_frame_writes_every_part_and_what_follows_them_where_the_browser_reads_them() {
        assert_eq!(PARTS + client_core::titan::PARTS * PART, FISTS);
        assert_eq!(NOZZLES + NOZZLE_COUNT * 6, SOLES);
        assert_eq!(LAMP + 6, LEN);
        let mut frames = TitanFrames::new();
        frames.frame(&[], 0.0, f64::from(TITAN_RIDE_HEIGHT), 0.0, 0.0, 0.0, 0.0, 1.0, 0.016, 0, 0.0, 0.0);
        let frame = Animated::default().frame(None, [0.0, f64::from(TITAN_RIDE_HEIGHT), 0.0], [0.0, 0.0, 0.0, 1.0], 0.016, None);
        // The right fist is the fourth of the right side's seven parts.
        assert_eq!(frame.posed.parts[12].part, Part::Fist(1));
        assert_eq!(frames.out[12 * PART..12 * PART + 3], frame.posed.parts[12].at);
        assert_eq!(frames.out[GUN + 3..GUN + 6], frame.gun.1);
        assert_eq!(frames.out[NOZZLES + 18..NOZZLES + 21], frame.nozzles[3].0);
        assert_eq!(frames.out[FISTS..FISTS + 3], frame.fists[0]);
        assert_eq!(frames.out[FISTS + 3..FISTS + 6], frame.fists[1]);
        assert!(frames.out[LANDED].is_nan());
        assert_eq!(frames.out.len(), LEN);
        assert_eq!(frames.out_ptr(), frames.out.as_ptr() as usize);
    }

    #[test]
    fn the_browser_names_the_gazes_modes_as_this_does() {
        let browser = include_str!("../../../client/src/render/titan.ts");
        let gaze = [("GAZE_SLEW", usize::from(GAZE_SLEW)), ("GAZE_SNAP", usize::from(GAZE_SNAP))];
        for (name, at) in gaze {
            assert!(browser.contains(&format!("\nconst {name} = {at}\n")), "render/titan.ts's {name} is not {at}");
        }
    }

    #[test]
    fn a_titans_limbs_in_wire_order_are_read_by_their_names() {
        let names: Vec<&str> = Titan::FIELDS.iter().map(|(name, ..)| *name).collect();
        let mut fields = vec![0.0; names.len()];
        let at = |name: &str| names.iter().position(|field| *field == name).unwrap();
        fields[at("rz")] = -20.0;
        fields[at("fry")] = -30.0;
        fields[at("flags")] = f32::from(shared::protocol::HANDS_GRIP_LEFT);
        fields[at("head_pitch")] = 0.25;
        let limbs = limbs_of(&fields).expect("limbs");
        assert_eq!((limbs.fists[1][2], limbs.soles[1][1], limbs.closed, limbs.head), (-20.0, -30.0, [true, false], [0.0, 0.25]));
        assert_eq!(limbs_of(&[]), None);
    }

    /// Everyone else, told of a Titan (9) whose right fist is at `rz` centimetres and a soldier (7).
    fn others(rz: i16) -> Others {
        let titan = Replicated {
            kind: Some(Kind { kind: KIND_TITAN }),
            place: Some(Place { x: 0, y: 3320, z: 0 }),
            orientation: Some(Orientation { qx: 0, qy: 0, qz: 0 }),
            titan: Some(Titan { lx: -1050, ly: -2100, lz: -300, rx: 800, ry: 0, rz, fly: -3320, fry: -3320, flx: -500, frx: 500, ..Default::default() }),
            ..Default::default()
        };
        let scene = vec![(7, Replicated { kind: Some(Kind { kind: 0 }), place: Some(Place { x: 100, y: 0, z: 0 }), ..Default::default() }), (9, titan)];
        let (updates, removed) = diff::<Replicated, Replicated>(&[], &scene);
        let mut others = Others::new();
        others.receive(&encode(&Snapshot { tag: S_SNAPSHOT, tick: 12, baseline: 0, ack: 0, ride: 0, updates, removed, shots: Vec::new(), bullets: Vec::new() }), None);
        others
    }

    #[test]
    fn a_titan_drawn_from_everyone_else_has_the_snapshots_fists_and_anything_else_hangs_its_arms() {
        let mut others = others(-2000);
        others.sample_all(12.0);
        let mut frames = TitanFrames::new();
        frames.frame_of(&others, 9, 0.0, 33.2, 0.0, 0.0, 0.0, 0.0, 1.0, 0.016, 0, 0.0, 0.0);
        assert!((frames.out[FISTS + 3] - 8.0).abs() < 1e-3 && (frames.out[FISTS + 5] + 20.0).abs() < 1e-3, "{:?}", &frames.out[FISTS..FISTS + 6]);
        // Sampled again as the same snapshot, whose numbers are then not written, it is still read.
        others.sample_all(12.5);
        frames.frame_of(&others, 9, 0.0, 33.2, 0.0, 0.0, 0.0, 0.0, 1.0, 0.016, 2, 0.5, 0.0);
        assert!((frames.out[FISTS + 5] + 20.0).abs() < 1e-3);
        assert_eq!(frames.out[HEAD], 0.5, "its own pilot's look, at once");
        // A soldier, or nobody drawn, hangs.
        frames.frame_of(&others, 7, 0.0, 33.2, 0.0, 0.0, 0.0, 0.0, 1.0, 0.016, 0, 0.0, 0.0);
        assert!((frames.out[FISTS + 5] - TITAN_FIST_REST[2]).abs() < 1e-3);
        frames.frame_of(&others, 70, 0.0, 33.2, 0.0, 0.0, 0.0, 0.0, 1.0, 0.016, 0, 0.0, 0.0);
        assert!((frames.out[FISTS + 5] - TITAN_FIST_REST[2]).abs() < 1e-3);
    }

    #[test]
    fn the_guard_says_where_both_fists_are_held_and_that_both_reach() {
        let hands = TitanGuard::new().step(0, 3.0, 28.0, -60.0, 0.0, 33.2, 0.0, 0.0, 0.0, 0.0, 1.0);
        assert_eq!(hands.len(), 7);
        assert_eq!(hands[6], i16::from(HANDS_REACH_LEFT | HANDS_REACH_RIGHT));
        assert!(hands[2] < -500 && hands[5] < -500, "{hands:?}");
        let turn = titan_head_turn(0.3, 0.1, 0.0, 0.0, 0.0, 1.0);
        assert!((turn[0] - 0.3).abs() < 1e-5 && (turn[1] - 0.1).abs() < 1e-5);
    }
}
