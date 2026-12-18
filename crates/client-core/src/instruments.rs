//! The instruments a pilot or a driver reads, drawn as a panel (`looks::panel`) that both clients hang
//! over the dash in the same place and draw the same way: the faces printed on the dials, the figures
//! in their windows and the small screen between them. The needles, the stick and the levers stay
//! parts of the model, moved by each client (`shared::cockpit::needle`), so the scale printed here is
//! the one a needle reads against.
//!
//! A cockpit's dash (`shared::cockpit`) has the speed dial on the left, the height dial on the right
//! and between them a screen with the craft's attitude, its heading, how fast it climbs and how far
//! its lever stands. A car's speedometer has its face and the speed in figures under it. Everything is
//! laid out in metres on the panel's face, +x right and +y up it, and the panel is placed in the hull
//! frame (+x right, +y up, -z ahead): a client turns it by the hull's pose to hang it in the world.

use looks::panel::{Align, Sheet, rgb};
use shared::cockpit::{CAR_DIAL_TOP, Cockpit, DIAL_RADIUS, DIALS_FROM_EYE, HEIGHT_DIAL_TOP, SPEED_DIAL_TOP, needle};
use shared::quat::{from_axes, rotate};
use std::f32::consts::{PI, TAU};

/// What a cockpit's instruments read.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Readings {
    /// How fast the craft goes, m/s.
    pub speed: f32,
    /// How high it is over the ground or the water under it, metres.
    pub height: f32,
    /// How fast it rises, m/s: falling is less than 0.
    pub climb: f32,
    /// Which way its nose points over the ground, radians clockwise from north (the world's -z).
    pub heading: f32,
    /// How far its nose is raised over level, radians, and how far it is banked, radians, right wing
    /// down more than 0.
    pub pitch: f32,
    pub roll: f32,
    /// Where the lever it flies with stands, 0 ..= 1: an aeroplane's throttle, a helicopter's
    /// collective.
    pub power: f32,
}

impl Readings {
    /// The readings of a craft turned by `orientation` (a unit quaternion x, y, z, w from the hull
    /// frame to the world's) going at `speed`, m/s, rising at `climb`, m/s, `height` over what is under
    /// it, with its lever at `power`.
    pub fn of(orientation: [f32; 4], speed: f32, climb: f32, height: f32, power: f32) -> Self {
        let ahead = rotate(orientation, [0.0, 0.0, -1.0]);
        let right = rotate(orientation, [1.0, 0.0, 0.0]);
        let up = rotate(orientation, [0.0, 1.0, 0.0]);
        // North is -z and east +x: clockwise from north is towards east.
        let heading = ahead[0].atan2(-ahead[2]).rem_euclid(TAU);
        let pitch = ahead[1].clamp(-1.0, 1.0).asin();
        let roll = (-right[1]).atan2(up[1]);
        Readings { speed, height: height.max(0.0), climb, heading, pitch, roll, power: power.clamp(0.0, 1.0) }
    }
}

/// What the dials say in figures, each in the window under its needle: "212" km/h and "84" m.
pub fn figures(readings: Readings) -> [String; 2] {
    [format!("{:.0}", readings.speed * 3.6), format!("{:.0}", readings.height.max(0.0))]
}

/// Where a panel hangs in the hull frame: its middle, metres, and how it is turned (a unit quaternion
/// x, y, z, w that takes its +x to its right, +y to its up and +z out of its face).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed {
    pub middle: [f32; 3],
    pub orientation: [f32; 4],
}

impl Placed {
    /// Where it hangs in the world for a hull at `position` turned by `orientation`.
    pub fn on(&self, position: [f64; 3], orientation: [f32; 4]) -> ([f64; 3], [f32; 4]) {
        let at = rotate(orientation, self.middle);
        (std::array::from_fn(|k| position[k] + f64::from(at[k])), shared::quat::times(orientation, self.orientation))
    }
}

/// How far the dash's panel stands proud of the dials' middles, metres: in front of the faces (4 mm
/// proud), behind the needles (10 mm).
pub const DASH_PROUD: f32 = 0.005;
/// How far a car's speedometer's panel stands proud of its needle's pivot, metres, back towards the
/// driver: in front of its face (4 mm behind the pivot), behind the needle.
pub const SPEEDO_PROUD: f32 = -0.002;
/// The radius of a car's speedometer's face, metres (`tools/vehicles/build_car.py`'s 7.5 cm octagon).
pub const SPEEDO_RADIUS: f32 = 0.0375;

/// The way out of the dash's face, towards the pilot's eye.
pub fn dash_normal() -> [f32; 3] {
    let [_, down, ahead] = DIALS_FROM_EYE[0];
    let length = down.hypot(ahead);
    [0.0, -down / length, -ahead / length]
}

/// The way up the dash's face.
pub fn dash_up() -> [f32; 3] {
    let [_, y, z] = dash_normal();
    [0.0, z, -y]
}

/// Where the dash's panel hangs in `cockpit`'s hull: on the dials' plane, between them.
pub fn dash_placed(cockpit: &Cockpit) -> Placed {
    let normal = dash_normal();
    let middle = std::array::from_fn(|k| (cockpit.dials[0][k] + cockpit.dials[1][k]) * 0.5 + normal[k] * DASH_PROUD);
    Placed { middle, orientation: from_axes([1.0, 0.0, 0.0], dash_up(), normal) }
}

/// Where a car's speedometer's panel hangs, for a needle whose pivot is at `pivot` in the hull: on
/// its face, which looks back along the car (+z).
pub fn speedo_placed(pivot: [f32; 3]) -> Placed {
    Placed { middle: [pivot[0], pivot[1], pivot[2] + SPEEDO_PROUD], orientation: [0.0, 0.0, 0.0, 1.0] }
}

/// The ink printed on the dials' cream faces, and the windows their figures show in.
const INK: u32 = 0x16181b;
const WINDOW: u32 = 0x0d0f11;
const WINDOW_FIGURES: u32 = 0xf2efe6;
/// The marks at the top of a scale, where it reads too fast or too high.
const REDLINE: u32 = 0xc8321e;
/// The screen: its glass, its lines and words, the craft's symbol, the ground's line and the climb.
const GLASS: u32 = 0x0a0e10;
const SCREEN: u32 = 0x7cf2a0;
const SYMBOL: u32 = 0xffb02e;
const HORIZON: u32 = 0xe8f4ff;
const CLIMB: u32 = 0x5ad2ff;

/// The middles of the two dials on the dash's panel.
fn dial_middles() -> [[f32; 2]; 2] {
    DIALS_FROM_EYE.map(|dial| [dial[0], 0.0])
}

/// The way, on a dial's face, a needle points reading `share` of its scale: clockwise from up.
fn way(share: f32) -> [f32; 2] {
    let angle = needle(share);
    [angle.sin(), angle.cos()]
}

/// A dial's printed face about `middle`, `radius` its face's: a mark at every `minor` of its scale
/// from 0 to `top`, a longer one at every `major` with its figure (in `unit`s of the scale), the last
/// `red` of the scale in red, and its unit's name under the hub.
#[allow(clippy::too_many_arguments)]
fn face(sheet: &mut Sheet, middle: [f32; 2], radius: f32, top: f32, minor: f32, major: f32, unit: f32, red: f32, name: &str) {
    let ink = rgb(INK, 1.0);
    let steps = (top / minor).round() as u32;
    let every = (major / minor).round() as u32;
    for step in 0..=steps {
        let share = step as f32 / steps as f32;
        let [x, y] = way(share);
        let long = step % every == 0;
        let inner = if long { 0.74 } else { 0.84 };
        let width = radius * if long { 0.035 } else { 0.02 };
        let colour = if share > 1.0 - red / top + 1e-4 { rgb(REDLINE, 1.0) } else { ink };
        sheet.line([middle[0] + x * radius * inner, middle[1] + y * radius * inner], [middle[0] + x * radius * 0.93, middle[1] + y * radius * 0.93], width, colour);
        if long {
            let height = radius * 0.13;
            let at = [middle[0] + x * radius * 0.56, middle[1] + y * radius * 0.56 - height * 0.5];
            sheet.text(at, height, ink, &format!("{:.0}", step as f32 * minor / unit), Align::Centre);
        }
    }
    sheet.text([middle[0], middle[1] - radius * 0.3], radius * 0.1, ink, name, Align::Centre);
}

/// A dark window under a dial's hub, `radius` its face's, showing `figure` in light figures.
fn window(sheet: &mut Sheet, middle: [f32; 2], radius: f32, figure: &str) {
    let centre = [middle[0], middle[1] - radius * 0.62];
    let size = [radius * 0.62, radius * 0.22];
    sheet.plate(centre, size, radius * 0.03, 0.0, rgb(WINDOW, 1.0));
    let height = size[1] * 0.62;
    sheet.text([centre[0], centre[1] - height * 0.5], height, rgb(WINDOW_FIGURES, 1.0), figure, Align::Centre);
}

/// The dash's screen: how wide and high it is, metres, about the panel's middle.
pub const SCREEN_SIZE: [f32; 2] = [0.15, 0.13];
/// The attitude's circle on the screen: its middle and its radius, metres.
const ATTITUDE_AT: [f32; 2] = [0.0, 0.012];
const ATTITUDE_RADIUS: f32 = 0.042;
/// How far the horizon moves on the screen for each radian the nose rises, metres: 30° from the
/// middle to the circle's rim.
const PITCH_SCALE: f32 = ATTITUDE_RADIUS / (PI / 6.0);
/// The heading's tape: the height of its middle, its half width, metres, and the degrees across it.
const TAPE_AT: f32 = -0.046;
const TAPE_HALF: f32 = 0.06;
const TAPE_DEGREES: f32 = 80.0;
/// The climb's scale: the rise in m/s at its ends, either way.
const CLIMB_TOP: f32 = 10.0;

/// The part of the segment from `a` to `b` inside the circle about `centre` of `radius`, if any.
fn inside_circle(a: [f32; 2], b: [f32; 2], centre: [f32; 2], radius: f32) -> Option<([f32; 2], [f32; 2])> {
    let d = [b[0] - a[0], b[1] - a[1]];
    let f = [a[0] - centre[0], a[1] - centre[1]];
    let (qa, qb, qc) = (d[0] * d[0] + d[1] * d[1], 2.0 * (f[0] * d[0] + f[1] * d[1]), f[0] * f[0] + f[1] * f[1] - radius * radius);
    let disc = qb * qb - 4.0 * qa * qc;
    if qa < 1e-12 || disc <= 0.0 {
        return None;
    }
    let root = disc.sqrt();
    let (t0, t1) = (((-qb - root) / (2.0 * qa)).max(0.0), ((-qb + root) / (2.0 * qa)).min(1.0));
    (t1 > t0).then(|| ([a[0] + d[0] * t0, a[1] + d[1] * t0], [a[0] + d[0] * t1, a[1] + d[1] * t1]))
}

/// The attitude: the horizon and the pitch's ladder turned by the bank and moved by the pitch, inside
/// their circle, the bank's scale over it with its pointer, and the craft's symbol fixed in the middle.
fn attitude(sheet: &mut Sheet, readings: Readings) {
    let [cx, cy] = ATTITUDE_AT;
    let r = ATTITUDE_RADIUS;
    // Banked right, the world's horizon turns the other way about the craft, up on the right.
    let (sin, cos) = readings.roll.sin_cos();
    let along = [cos, sin];
    let up = [-sin, cos];
    let line = |sheet: &mut Sheet, rise: f32, half: f32, width: f32, colour: [f32; 4]| {
        let offset = (rise - readings.pitch) * PITCH_SCALE;
        let mid = [cx + up[0] * offset, cy + up[1] * offset];
        let a = [mid[0] - along[0] * half, mid[1] - along[1] * half];
        let b = [mid[0] + along[0] * half, mid[1] + along[1] * half];
        if let Some((a, b)) = inside_circle(a, b, ATTITUDE_AT, r * 0.97) {
            sheet.line(a, b, width, colour);
        }
    };
    line(sheet, 0.0, r * 2.0, 0.0016, rgb(HORIZON, 1.0));
    for degrees in [-30.0_f32, -20.0, -10.0, 10.0, 20.0, 30.0] {
        let half = if degrees.abs() > 15.0 { 0.016 } else { 0.011 };
        line(sheet, degrees.to_radians(), half, 0.0008, rgb(SCREEN, if degrees < 0.0 { 0.55 } else { 1.0 }));
    }
    sheet.ring(ATTITUDE_AT, r * 2.0, 0.0008, rgb(SCREEN, 0.5));
    // The bank's scale over the circle, a mark at 0, 10, 20, 30, 45 and 60° each way, and the pointer
    // at the bank, which turns with the horizon.
    for degrees in [-60.0_f32, -45.0, -30.0, -20.0, -10.0, 0.0, 10.0, 20.0, 30.0, 45.0, 60.0] {
        let angle = degrees.to_radians();
        let w = [angle.sin(), angle.cos()];
        let long = degrees.abs() % 30.0 < 1e-3;
        let inner = r * if long { 1.06 } else { 1.09 };
        sheet.line([cx + w[0] * inner, cy + w[1] * inner], [cx + w[0] * r * 1.15, cy + w[1] * r * 1.15], 0.0008, rgb(SCREEN, 1.0));
    }
    let pointer = [-sin, cos];
    sheet.line([cx + pointer[0] * r * 0.92, cy + pointer[1] * r * 0.92], [cx + pointer[0] * r * 1.03, cy + pointer[1] * r * 1.03], 0.0018, rgb(HORIZON, 1.0));
    // The craft: wings and a dot, still, as the world turns about it.
    let symbol = rgb(SYMBOL, 1.0);
    sheet.line([cx - r * 0.55, cy], [cx - r * 0.2, cy], 0.0018, symbol);
    sheet.line([cx - r * 0.2, cy], [cx - r * 0.2, cy - r * 0.1], 0.0018, symbol);
    sheet.line([cx + r * 0.2, cy], [cx + r * 0.55, cy], 0.0018, symbol);
    sheet.line([cx + r * 0.2, cy], [cx + r * 0.2, cy - r * 0.1], 0.0018, symbol);
    sheet.dot([cx, cy], 0.0026, symbol);
}

/// The name a heading is written under on the tape, every 30°: the four quarters by their letters,
/// the rest in tens of degrees.
fn heading_name(degrees: u32) -> String {
    match degrees % 360 {
        0 => "N".into(),
        90 => "E".into(),
        180 => "S".into(),
        270 => "W".into(),
        d => format!("{}", d / 10),
    }
}

/// The heading's tape: a mark every 5°, longer every 10°, a name every 30°, the heading under the
/// pointer in the middle.
fn heading(sheet: &mut Sheet, readings: Readings) {
    let degrees = readings.heading.to_degrees().rem_euclid(360.0);
    let scale = 2.0 * TAPE_HALF / TAPE_DEGREES;
    let colour = rgb(SCREEN, 1.0);
    let first = ((degrees - TAPE_DEGREES * 0.5) / 5.0).ceil() as i32;
    let last = ((degrees + TAPE_DEGREES * 0.5) / 5.0).floor() as i32;
    for step in first..=last {
        let mark = step as f32 * 5.0;
        let x = (mark - degrees) * scale;
        // Faded towards the tape's ends.
        let fade = 1.0 - (x.abs() / TAPE_HALF).powi(4);
        let named = step.rem_euclid(6) == 0;
        let length = if named { 0.007 } else if step.rem_euclid(2) == 0 { 0.005 } else { 0.003 };
        sheet.line([x, TAPE_AT], [x, TAPE_AT + length], 0.0007, [colour[0], colour[1], colour[2], fade]);
        if named {
            sheet.text([x, TAPE_AT - 0.0085], 0.0055, [colour[0], colour[1], colour[2], fade], &heading_name((mark.rem_euclid(360.0)) as u32), Align::Centre);
        }
    }
    sheet.line([-TAPE_HALF, TAPE_AT], [TAPE_HALF, TAPE_AT], 0.0006, rgb(SCREEN, 0.5));
    sheet.line([0.0, TAPE_AT - 0.001], [0.0, TAPE_AT + 0.009], 0.0016, rgb(SYMBOL, 1.0));
}

/// The climb, a bar up or down from the middle of a scale at the screen's right edge, and the lever
/// the craft flies with, a bar filled from the bottom at its left edge.
fn bars(sheet: &mut Sheet, readings: Readings) {
    let (low, high) = (TAPE_AT + 0.014, SCREEN_SIZE[1] * 0.5 - 0.008);
    let middle = (low + high) * 0.5;
    let half = (high - low) * 0.5;
    let x = SCREEN_SIZE[0] * 0.5 - 0.008;
    sheet.line([x, low], [x, high], 0.0006, rgb(SCREEN, 0.5));
    for k in [-1.0, -0.5, 0.0, 0.5, 1.0] {
        sheet.line([x - 0.002, middle + k * half], [x, middle + k * half], 0.0006, rgb(SCREEN, 1.0));
    }
    let rise = (readings.climb / CLIMB_TOP).clamp(-1.0, 1.0) * half;
    if rise.abs() > 1e-4 {
        sheet.line([x + 0.0015, middle], [x + 0.0015, middle + rise], 0.0022, rgb(CLIMB, 1.0));
    }
    let x = -SCREEN_SIZE[0] * 0.5 + 0.007;
    sheet.line([x, low], [x, high], 0.003, rgb(SCREEN, 0.2));
    if readings.power > 0.0 {
        sheet.line([x, low], [x, low + (high - low) * readings.power], 0.003, rgb(SCREEN, 1.0));
    }
}

/// What a cockpit's dash shows reading `readings`, written onto `sheet` (cleared first): it hangs at
/// `dash_placed`.
pub fn dash(sheet: &mut Sheet, readings: Readings) {
    sheet.clear();
    let [speed, height] = dial_middles();
    let [speed_figure, height_figure] = figures(readings);
    face(sheet, speed, DIAL_RADIUS, SPEED_DIAL_TOP * 3.6, 10.0, 50.0, 1.0, 50.0, "km/h");
    window(sheet, speed, DIAL_RADIUS, &speed_figure);
    face(sheet, height, DIAL_RADIUS, HEIGHT_DIAL_TOP, 20.0, 100.0, 1.0, 0.0, "m");
    window(sheet, height, DIAL_RADIUS, &height_figure);
    sheet.plate([0.0, 0.0], SCREEN_SIZE, 0.006, 0.0, rgb(GLASS, 1.0));
    attitude(sheet, readings);
    heading(sheet, readings);
    bars(sheet, readings);
}

/// What a car's speedometer shows going at `speed`, m/s, written onto `sheet` (cleared first): its
/// face, and the speed in figures under it. It hangs at `speedo_placed`.
pub fn speedo(sheet: &mut Sheet, speed: f32) {
    sheet.clear();
    let top = CAR_DIAL_TOP * 3.6;
    face(sheet, [0.0, 0.0], SPEEDO_RADIUS, top, 10.0, 40.0, 1.0, 0.0, "");
    let height = 0.009;
    sheet.text([0.0, -0.043], height, rgb(INK, 1.0), &format!("{:.0} km/h", speed * 3.6), Align::Centre);
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::consts::{KIND_HELI, KIND_PLANE};
    use std::f32::consts::{FRAC_PI_2, SQRT_2};

    fn near(a: f32, b: f32, within: f32) -> bool {
        (a - b).abs() < within
    }

    #[test]
    fn a_level_craft_flying_north_reads_no_heading_pitch_or_bank_and_one_banked_right_reads_its_bank() {
        let level = Readings::of([0.0, 0.0, 0.0, 1.0], 50.0, 0.0, 100.0, 0.5);
        assert!(near(level.heading, 0.0, 1e-5) && near(level.pitch, 0.0, 1e-5) && near(level.roll, 0.0, 1e-5), "{level:?}");
        // Turned a quarter to the right about up: nose east.
        let east = Readings::of([0.0, (-FRAC_PI_2 * 0.5).sin(), 0.0, (-FRAC_PI_2 * 0.5).cos()], 0.0, 0.0, 0.0, 0.0);
        assert!(near(east.heading, FRAC_PI_2, 1e-4), "{east:?}");
        // Rolled 30° right: about -z (ahead), the right wing goes down.
        let half = 15.0_f32.to_radians();
        let banked = Readings::of([0.0, 0.0, -half.sin(), half.cos()], 0.0, 0.0, 0.0, 0.0);
        assert!(near(banked.roll, 30.0_f32.to_radians(), 1e-4), "{banked:?}");
        // Nose up 10°: about +x.
        let half = 5.0_f32.to_radians();
        let climbing = Readings::of([half.sin(), 0.0, 0.0, half.cos()], 0.0, 0.0, 0.0, 0.0);
        assert!(near(climbing.pitch, 10.0_f32.to_radians(), 1e-4), "{climbing:?}");
    }

    #[test]
    fn a_dials_printed_scale_is_where_its_needle_points() {
        // Half the scale is straight up the face, and its ends 135° either side, down to the left and
        // down to the right.
        let corner = SQRT_2 * 0.5;
        assert!(near(way(0.5)[0], 0.0, 1e-5) && near(way(0.5)[1], 1.0, 1e-5));
        assert!(near(way(0.0)[0], -corner, 1e-5) && near(way(0.0)[1], -corner, 1e-5));
        assert!(near(way(1.0)[0], corner, 1e-5) && near(way(1.0)[1], -corner, 1e-5));
        // The speed dial's mark for 150 km/h stands straight up over its middle.
        let mut sheet = Sheet::default();
        dash(&mut sheet, Readings::default());
        let [speed, _] = dial_middles();
        assert!(
            sheet.lines.iter().any(|line| near(line.from[0], speed[0], 1e-5) && near(line.to[0], speed[0], 1e-5) && line.to[1] > line.from[1] && near(line.to[1], DIAL_RADIUS * 0.93, 1e-5)),
            "a mark straight up the speed dial"
        );
    }

    #[test]
    fn the_dash_prints_both_scales_and_the_figures_and_keeps_everything_on_its_plate() {
        let mut sheet = Sheet::default();
        let readings = Readings { speed: 212.0 / 3.6, height: 84.0, climb: 3.0, heading: 0.4, pitch: 0.1, roll: -0.3, power: 0.7 };
        dash(&mut sheet, readings);
        for figure in ["0", "150", "300", "km/h", "100", "500", "212", "84", "N", "3"] {
            assert!(sheet.said().lines().any(|said| said == figure), "{figure} in {:?}", sheet.said());
        }
        // The dash's plate is 54 cm by 20 cm about the panel's middle.
        for line in &sheet.lines {
            for end in [line.from, line.to] {
                assert!(end[0].abs() + line.radius < 0.27 && end[1].abs() + line.radius + line.breadth < 0.1, "{line:?}");
            }
        }
    }

    #[test]
    fn the_horizon_and_ladder_stay_inside_their_circle_however_the_craft_is_turned() {
        for (pitch, roll) in [(0.0, 0.0), (1.2, 0.0), (-1.4, 2.0), (0.3, -3.0), (0.0, PI)] {
            let mut sheet = Sheet::default();
            attitude(&mut sheet, Readings { pitch, roll, ..Readings::default() });
            for line in sheet.lines.iter().filter(|line| line.colour[..3] == rgb(HORIZON, 1.0)[..3] && line.radius < 0.0009) {
                for end in [line.from, line.to] {
                    assert!((end[0] - ATTITUDE_AT[0]).hypot(end[1] - ATTITUDE_AT[1]) <= ATTITUDE_RADIUS + 1e-5, "{pitch} {roll} {line:?}");
                }
            }
        }
    }

    #[test]
    fn the_heading_tape_names_the_heading_under_its_pointer_and_wraps_round_north() {
        let mut sheet = Sheet::default();
        heading(&mut sheet, Readings { heading: 355.0_f32.to_radians(), ..Readings::default() });
        assert!(sheet.said().lines().any(|said| said == "N"), "{:?}", sheet.said());
        assert!(sheet.said().lines().any(|said| said == "33"), "{:?}", sheet.said());
        let mut sheet = Sheet::default();
        heading(&mut sheet, Readings { heading: FRAC_PI_2, ..Readings::default() });
        assert!(sheet.said().lines().any(|said| said == "E"));
        assert!(!sheet.said().lines().any(|said| said == "W"));
    }

    #[test]
    fn the_dash_hangs_between_the_dials_just_proud_of_their_faces_facing_the_pilot() {
        for kind in [KIND_HELI, KIND_PLANE] {
            let cockpit = shared::cockpit::cockpit(kind).unwrap();
            let placed = dash_placed(&cockpit);
            let out = rotate(placed.orientation, [0.0, 0.0, 1.0]);
            let to_eye: [f32; 3] = std::array::from_fn(|k| cockpit.eye[k] - placed.middle[k]);
            assert!(out.iter().zip(to_eye).map(|(a, b)| a * b).sum::<f32>() > 0.0, "it faces the eye");
            let right = rotate(placed.orientation, [1.0, 0.0, 0.0]);
            assert!(near(right[0], 1.0, 1e-5));
            let speed_dial = rotate(placed.orientation, [dial_middles()[0][0], 0.0, -DASH_PROUD]);
            assert!((0..3).all(|k| near(placed.middle[k] + speed_dial[k], cockpit.dials[0][k], 1e-5)), "the panel's speed dial is the cockpit's");
        }
    }

    #[test]
    fn the_blender_scripts_build_the_screens_bezel_round_the_screen() {
        let source = include_str!("../../../tools/vehicles/common.py");
        let line = source.lines().find(|line| line.starts_with("SCREEN_SIZE = ")).expect("common.py's SCREEN_SIZE");
        assert_eq!(line, format!("SCREEN_SIZE = ({}, {})", SCREEN_SIZE[0], SCREEN_SIZE[1]));
    }

    #[test]
    fn a_cars_speedometer_prints_its_scale_to_160_and_its_speed_in_figures() {
        let mut sheet = Sheet::default();
        speedo(&mut sheet, 25.0);
        for figure in ["0", "80", "160", "90 km/h"] {
            assert!(sheet.said().lines().any(|said| said == figure), "{figure} in {:?}", sheet.said());
        }
        for line in sheet.lines.iter().filter(|line| line.fill == looks::panel::Fill::Solid) {
            assert!(line.to[0].hypot(line.to[1]) < SPEEDO_RADIUS, "on its face: {line:?}");
        }
    }
}
