//! A vehicle's lamps, which its driver switches (`FLAG_LAMP`, HEADLIGHTS.md), as the browser's
//! `entities/presenters/headlights.ts` shows them: at full strength once the sun is down and a share
//! of it by day, fading in and out, and gone once the vehicle is wrecked or a car's front lamps are
//! smashed. Each is a beam of the engine's (`vkengine::lamps`):
//!
//! - a car's headlights, from the middle of the front `lamp` surfaces of its model, along its nose;
//! - a gunship's searchlight, from the end of its nose gun, along the gun;
//! - any other helicopter's searchlight, fixed under its nose;
//! - a Titan's searchlight, from under its visor, the way its head faces;
//! - anything else's headlights, from the middle of the front of its hull.

use shared::consts::{KIND_HELI, KIND_HEN, KIND_LOITER, KIND_MISSILE, KIND_MORTAR, KIND_PAK, KIND_SHIP_GUN};
use shared::vehicles::heli::HELI_GUN_LENGTH;
use shared::vehicles::titan::{TITAN_EYE, TITAN_HEAD_PIVOT};
use shared::vehicles::vehicle_def;
use std::collections::HashMap;
use vkengine::lamps::{Beam, Lamp};
use vkengine::maths::rotate;

/// How a kind of lamp shines: its colour (sRGB), its strength at full dark (the browser's
/// `intensity`), how far it reaches, metres, its half-angle, radians, and the share of that over
/// which its edge softens.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Style {
    pub colour: u32,
    pub strength: f32,
    pub reach: f32,
    pub angle: f32,
    pub soft: f32,
}

/// Headlights: warm white, as old halogen lamps.
pub const HEADLIGHTS: Style = Style { colour: 0xfff1d6, strength: 5.0, reach: 40.0, angle: 0.5, soft: 0.5 };
/// A helicopter's searchlight: twice the headlights' reach, in a narrower beam.
pub const SEARCHLIGHT: Style = Style { colour: 0xfff1d6, strength: 5.0, reach: 80.0, angle: 0.25, soft: 0.4 };
/// A Titan's searchlight: cold white, from fifty metres up, so far-reaching, narrow and strong.
pub const TITAN_LIGHT: Style = Style { colour: 0xeef4ff, strength: 9.0, reach: 320.0, angle: 0.17, soft: 0.35 };

/// The share of their strength lamps have by day, so ones switched on at noon are seen to be on.
const BY_DAY: f32 = 0.15;
/// Seconds the lamps take to come on or go off.
const FADE: f32 = 0.25;
/// How far a beam is dipped below the nose, a rise over a run of 1: headlights, and a searchlight
/// fixed under a helicopter's nose (the air ambulance's and the police helicopter's lie between
/// 0.25 and 0.3).
const DIP: f32 = 0.08;
const SEARCH_DIP: f32 = 0.25;
/// How far ahead of the front lamps' middle a car's beam starts, metres, so it does not light the
/// bonnet over it (`BEAM_AHEAD` in `render/car.ts`).
const BEAM_AHEAD: f32 = 0.15;
/// Where a vehicle without lamps of its own in its model shines from: the middle of the front of
/// its hull, this share of its half-height over its middle, this far ahead of it, metres.
const HULL_RISE: f32 = 0.3;
const HULL_AHEAD: f32 = 0.1;
/// Where a searchlight fixed under a helicopter's nose is: this share of its half-height under its
/// middle and of its half-length ahead of it.
const NOSE_UNDER: f32 = 0.5;
const NOSE_AHEAD: f32 = 0.9;
/// A gunship's searchlight starts this far past the end of its gun, metres.
const PAST_GUN: f32 = 0.2;
/// A Titan's lamp is this far ahead of the pilot's eye and below it, metres, out of their view.
const TITAN_LAMP_AHEAD: f32 = 0.9;
const TITAN_LAMP_BELOW: f32 = 0.4;
/// How many times over its colour a car's lamp gives off as light when it is on: the white lamps
/// burn white, the red ones glow.
pub const LAMP_GLOW: f32 = 3.0;
pub const RED_GLOW: f32 = 1.5;

/// Whether vehicles of `kind` have lamps: not the towed and fixed guns, munitions in flight or the hen.
pub fn has_lamps(kind: u8) -> bool {
    ![KIND_MORTAR, KIND_PAK, KIND_SHIP_GUN, KIND_MISSILE, KIND_LOITER, KIND_HEN].contains(&kind)
}

/// Where the lamps of a vehicle of `kind` shine from and the way they point, in its model's frame
/// (metres about the model's origin, the nose towards -z), and how. `centre` is how far over the
/// model's origin its middle is, metres; `headlight` the middle of the front lamps of its model, if
/// it has them (`front_lamps`); `gun` where its gun nods about and the way it points, as trained
/// (`turret::Lay`). A Titan's is its head's (`titan`).
pub fn mounted(kind: u8, centre: f32, headlight: Option<[f32; 3]>, gun: Option<([f32; 3], [f32; 3])>) -> ([f32; 3], [f32; 3], Style) {
    let [_, half_y, half_z] = vehicle_def(kind).half_extents();
    let dipped = |dip: f32| {
        let length = (1.0 + dip * dip).sqrt();
        [0.0, -dip / length, -1.0 / length]
    };
    if vehicle_def(kind).spec.rotor.is_some() {
        if let (KIND_HELI, Some((from, along))) = (kind, gun) {
            let past = HELI_GUN_LENGTH + PAST_GUN;
            return (std::array::from_fn(|k| from[k] + along[k] * past), along, SEARCHLIGHT);
        }
        return ([0.0, centre - NOSE_UNDER * half_y, -NOSE_AHEAD * half_z], dipped(SEARCH_DIP), SEARCHLIGHT);
    }
    match headlight {
        Some(at) => (at, dipped(DIP), HEADLIGHTS),
        None => ([0.0, centre + HULL_RISE * half_y, -half_z - HULL_AHEAD], dipped(DIP), HEADLIGHTS),
    }
}

/// Where a Titan's searchlight shines from and the way it points, in its hull's frame, its head
/// turned by `head` (a unit quaternion) about `TITAN_HEAD_PIVOT`: from a little ahead of the pilot's
/// eye and below it, the way the head faces.
pub fn titan(head: [f32; 4]) -> ([f32; 3], [f32; 3], Style) {
    let from = [TITAN_EYE[0] - TITAN_HEAD_PIVOT[0], TITAN_EYE[1] - TITAN_HEAD_PIVOT[1] - TITAN_LAMP_BELOW, TITAN_EYE[2] - TITAN_HEAD_PIVOT[2] - TITAN_LAMP_AHEAD];
    let turned = rotate(head, from);
    (std::array::from_fn(|k| TITAN_HEAD_PIVOT[k] + turned[k]), rotate(head, [0.0, 0.0, -1.0]), TITAN_LIGHT)
}

/// The middle of the front lamps of a model (the vertices of its `lamp` surfaces ahead of its
/// origin), moved to just ahead of the foremost of them: where a car's headlights shine from
/// (`frontLamps` in `render/car.ts`). `None` for a model without lamps at the front.
pub fn front_lamps(lamps: &[[f32; 3]]) -> Option<[f32; 3]> {
    let ahead: Vec<&[f32; 3]> = lamps.iter().filter(|p| p[2] < 0.0).collect();
    if ahead.is_empty() {
        return None;
    }
    let mean = |k: usize| ahead.iter().map(|p| p[k]).sum::<f32>() / ahead.len() as f32;
    let front = ahead.iter().map(|p| p[2]).fold(f32::MAX, f32::min);
    Some([mean(0), mean(1), front - BEAM_AHEAD])
}

/// The lamp of a vehicle whose model's origin is at `position`, turned by `orientation`, shining
/// from `at` along `way` (both in its model's frame) as `style` does, at `level` of its full strength.
pub fn lamp(position: [f64; 3], orientation: [f32; 4], (at, way, style): ([f32; 3], [f32; 3], Style), level: f32) -> Lamp {
    let turned = rotate(orientation, at);
    let at = std::array::from_fn(|k| position[k] + f64::from(turned[k]));
    Lamp::browser(at, style.colour, style.strength * level, style.reach).along(Beam { way: rotate(orientation, way), angle: style.angle, soft: style.soft })
}

/// A fire's light round a burning vehicle (the browser's `smoke.ts`): its colour, sRGB, strength,
/// reach, metres, and how high over where it burns out of, metres.
const FIRE_LIGHT: u32 = 0xff7a24;
const FIRE_STRENGTH: f32 = 2.2;
const FIRE_REACH: f32 = 16.0;
const FIRE_RISE: f64 = 0.8;

/// The light of the fire burning out of vehicle `id` at `at` (metres in the world), `now` seconds
/// into the game: it flickers, each vehicle's fire in its own time.
pub fn fire(id: u32, at: [f64; 3], now: f64) -> Lamp {
    let (ms, id) = (now * 1000.0, f64::from(id));
    let flicker = 0.7 + 0.3 * (ms * 0.021 + id * 1.7).sin() * (ms * 0.0073 + id).sin();
    Lamp::browser([at[0], at[1] + FIRE_RISE, at[2]], FIRE_LIGHT, FIRE_STRENGTH * flicker as f32, FIRE_REACH)
}

/// How far on each vehicle's lamps are.
#[derive(Default)]
pub struct Headlights {
    /// Each vehicle's, 0 to 1 of the full strength; one whose lamps are off is not kept.
    level: HashMap<u32, f32>,
}

impl Headlights {
    /// How far on vehicle `id`'s lamps are after `seconds` more, when `on` says whether they are
    /// switched on and whole, and `night` how dark it is, 0 to 1 (`ambience::night_at`): fading
    /// towards their full strength at night and `BY_DAY` of it by day, or towards nothing.
    pub fn step(&mut self, id: u32, on: bool, night: f32, seconds: f32) -> f32 {
        let target = if on { BY_DAY + (1.0 - BY_DAY) * night.clamp(0.0, 1.0) } else { 0.0 };
        let last = self.level.get(&id).copied().unwrap_or(0.0);
        let step = seconds / FADE;
        let level = if target > last { (last + step).min(target) } else { (last - step).max(target) };
        if level <= 0.0 {
            self.level.remove(&id);
        } else {
            self.level.insert(id, level);
        }
        level
    }

    /// Lets go of the vehicles `seen` says are no longer about.
    pub fn keep(&mut self, seen: impl Fn(u32) -> bool) {
        self.level.retain(|&id, _| seen(id));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::consts::{KIND_AIR_AMBULANCE, KIND_TANK, KIND_TITAN, KIND_VOLVO_240};

    fn near(a: [f32; 3], b: [f32; 3]) -> bool {
        (0..3).all(|k| (a[k] - b[k]).abs() < 1e-4)
    }

    #[test]
    fn lamps_come_on_over_a_quarter_second_to_a_share_by_day_and_all_at_night_and_go_off_again() {
        let mut lights = Headlights::default();
        assert!((lights.step(1, true, 1.0, 0.1) - 0.1 / FADE).abs() < 1e-6, "coming on");
        assert!((lights.step(1, true, 0.0, 1.0) - BY_DAY).abs() < 1e-6, "a share by day");
        assert!((lights.step(1, true, 1.0, 1.0) - 1.0).abs() < 1e-6, "all at night");
        assert!((lights.step(1, false, 1.0, 0.125) - 0.5).abs() < 1e-6, "fading out");
        assert_eq!(lights.step(1, false, 1.0, 1.0), 0.0);
        assert!(lights.level.is_empty(), "off is not kept");
        lights.step(2, true, 1.0, 1.0);
        lights.keep(|id| id != 2);
        assert!(lights.level.is_empty(), "gone from view, let go");
    }

    #[test]
    fn a_cars_lamps_shine_from_just_ahead_of_its_front_lamps_dipped_toward_the_road() {
        // Two front lamps and a rear one, which is left out.
        let at = front_lamps(&[[-0.6, 0.7, -2.0], [0.6, 0.7, -2.1], [0.0, 0.8, 2.0]]).unwrap();
        assert!(near(at, [0.0, 0.7, -2.1 - BEAM_AHEAD]), "{at:?}");
        assert_eq!(front_lamps(&[[0.0, 0.8, 2.0]]), None);
        let (from, way, style) = mounted(KIND_VOLVO_240, 0.5, Some(at), None);
        assert_eq!((from, style), (at, HEADLIGHTS));
        assert!(way[1] < 0.0 && way[2] < 0.0 && (way[1] / way[2] - DIP).abs() < 1e-5, "{way:?}");
    }

    #[test]
    fn every_cars_model_has_front_lamps_on_its_nose() {
        for file in ["volvo_240", "saab_900", "jeep", "bus", "police_car", "golf_cart", "snowmobile"] {
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../client/public/models/{file}.glb"));
            let bytes = std::fs::read(&path).unwrap();
            let model = vkengine::models::Model::read(&bytes).unwrap();
            let lamps = model.part(|_| true, |material| material == crate::wear::LAMP).unwrap();
            let at = front_lamps(&lamps.vertices.iter().map(|vertex| vertex.position).collect::<Vec<_>>()).unwrap_or_else(|| panic!("{file} has no front lamps"));
            let (low, high) = lamps.vertices.iter().fold((f32::MAX, f32::MIN), |(low, high), vertex| (low.min(vertex.position[2]), high.max(vertex.position[2])));
            assert!(at[0].abs() < 0.05 && at[1].abs() < 2.0 && at[2] < low && at[2] < -0.5, "{file}: {at:?} ahead of {low}..{high}");
        }
    }

    #[test]
    fn a_tank_shines_from_the_front_of_its_hull_and_a_helicopter_from_under_its_nose_or_its_gun() {
        let [_, half_y, half_z] = vehicle_def(KIND_TANK).half_extents();
        let (from, _, style) = mounted(KIND_TANK, 1.0, None, None);
        assert!(near(from, [0.0, 1.0 + HULL_RISE * half_y, -half_z - HULL_AHEAD]), "{from:?}");
        assert_eq!(style, HEADLIGHTS);
        let (from, way, style) = mounted(KIND_AIR_AMBULANCE, 1.0, None, None);
        assert_eq!(style, SEARCHLIGHT);
        assert!(from[1] < 1.0 && from[2] < 0.0 && way[1] < -0.2, "under the nose, dipped: {from:?} {way:?}");
        let along = [0.0, -0.6, -0.8];
        let (from, way, _) = mounted(KIND_HELI, 1.0, None, Some(([0.0, 0.5, -3.0], along)));
        assert_eq!(way, along);
        assert!(near(from, [0.0, 0.5 - 0.6 * 1.5, -3.0 - 0.8 * 1.5]), "past the end of the gun: {from:?}");
    }

    #[test]
    fn a_titans_searchlight_is_below_its_eye_and_turns_with_its_head() {
        let (from, way, style) = titan(shared::quat::NO_TURN);
        assert_eq!(style, TITAN_LIGHT);
        assert!(near(from, [TITAN_EYE[0], TITAN_EYE[1] - TITAN_LAMP_BELOW, TITAN_EYE[2] - TITAN_LAMP_AHEAD]), "{from:?}");
        assert!(near(way, [0.0, 0.0, -1.0]));
        // Its head turned a quarter to the left looks along -x.
        let left = std::f32::consts::FRAC_PI_4;
        let (_, way, _) = titan([0.0, left.sin(), 0.0, left.cos()]);
        assert!(near(way, [-1.0, 0.0, 0.0]), "{way:?}");
    }

    #[test]
    fn a_lamp_is_placed_and_pointed_as_its_vehicle_is_turned_and_dims_with_its_level() {
        let left = std::f32::consts::FRAC_PI_4;
        let turned = [0.0, left.sin(), 0.0, left.cos()];
        let lamp = lamp([10.0, 0.0, 0.0], turned, ([0.0, 1.0, -2.0], [0.0, 0.0, -1.0], HEADLIGHTS), 0.5);
        assert!((lamp.at[0] - 8.0).abs() < 1e-4 && (lamp.at[1] - 1.0).abs() < 1e-4 && lamp.at[2].abs() < 1e-4, "{:?}", lamp.at);
        let beam = lamp.beam.unwrap();
        assert!(near(beam.way, [-1.0, 0.0, 0.0]), "{:?}", beam.way);
        let full = Lamp::browser([0.0; 3], HEADLIGHTS.colour, HEADLIGHTS.strength, HEADLIGHTS.reach);
        assert!((lamp.colour[0] - full.colour[0] * 0.5).abs() < 1e-6);
        assert!(has_lamps(KIND_TANK) && !has_lamps(KIND_MORTAR) && has_lamps(KIND_TITAN));
    }
}
