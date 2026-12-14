//! The scopes of the guns held in the headset's hands ([QUEST.md#scopes](../../../docs/QUEST.md#scopes)):
//! the sniper rifle's, the AK5's red dot and the Carl Gustaf's sight. A scope is a lens at the back of the gun's own sight that
//! shows a picture of the world along the barrel, larger than the bare eye sees it, with a crosshair
//! over it; the world round the lens stays as it is. The picture is drawn by the engine's scope pass
//! (`vkengine::engine::Scene::scope`) from a camera at the gun's muzzle, only while an eye is behind
//! the lens.
//!
//! The crosshair's line is tipped a little under the barrel's, so that it meets the round, which
//! leaves the muzzle below the scope and then drops, at the range the scope is zeroed to.

use crate::hands::Gun;
use shared::consts::{BULLET_GRAVITY_SCALE, BULLET_SPEED, GRAVITY};
use shared::items::{ITEM_AK5, ITEM_CARL_GUSTAF, ITEM_SNIPER};
use shared::quat::from_axes;
use vkengine::engine::{Eye, Scope};
use vkengine::hud::Sheet;

/// A gun's scope: where its lens is and what it shows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sight {
    /// Where the back of the sight is from the muzzle, as `build_character.py` models the gun: metres
    /// back along the barrel, over its line, and to the gun's left of it.
    pub back: f32,
    pub up: f32,
    pub left: f32,
    /// The lens's radius, metres: the inside of the sight's tube.
    pub radius: f32,
    /// How many times larger than the bare eye sees it the lens shows a thing.
    pub zoom: f32,
    /// How far off the crosshair's middle and the round meet, metres.
    pub zero: f32,
    /// Whether what it fires drops as a bullet does; a rocket flies straight.
    pub drops: bool,
    /// The ranges the crosshair has a mark under its middle for, metres: where a round has dropped to
    /// by then.
    pub marks: &'static [f32],
    /// Whether the crosshair is a lit dot alone, as a red dot's is.
    pub dot: bool,
}

/// The sniper rifle's scope: four times, zeroed at 100 m.
const SNIPER: Sight = Sight { back: 0.94, up: 0.09, left: 0.0, radius: 0.037, zoom: 4.0, zero: 100.0, drops: true, marks: &[200.0, 300.0, 400.0], dot: false };
/// The AK5's red dot: twice, zeroed at 50 m.
const AK5: Sight = Sight { back: 0.635, up: 0.085, left: 0.0, radius: 0.025, zoom: 2.0, zero: 50.0, drops: true, marks: &[], dot: true };
/// The Carl Gustaf's sight, on the left of its tube: twice, with a dot, laid on where the rocket is
/// 100 m out.
const CARL_GUSTAF: Sight = Sight { back: 0.37, up: 0.05, left: 0.115, radius: 0.028, zoom: 2.0, zero: 100.0, drops: false, marks: &[], dot: true };

/// The scope of item `item` (`ITEM_*`), if it has one.
pub fn sight_of(item: u8) -> Option<&'static Sight> {
    match item {
        ITEM_SNIPER => Some(&SNIPER),
        ITEM_AK5 => Some(&AK5),
        ITEM_CARL_GUSTAF => Some(&CARL_GUSTAF),
        _ => None,
    }
}

/// How far behind the lens an eye looks through it, metres, at the nearest and the furthest.
const EYE_BACK: [f32; 2] = [0.02, 0.5];
/// How far off the scope's line an eye may be for each metre it is behind the lens, on top of the
/// lens's own radius: past that it sees the lens too much from the side.
const EYE_WIDE: f32 = 0.45;
/// The distances behind the lens between which the picture keeps its magnification true, metres:
/// nearer or further the eye is taken as at the nearer end.
const EYE_TRUE: [f32; 2] = [0.05, 0.5];
/// How far behind the back of the sight's tube the lens is drawn, metres, so it is not in its wall.
const PROUD: f32 = 0.002;
/// How far ahead of the muzzle the scope's camera is, metres: nothing of the gun is in its picture.
const AHEAD: f32 = 0.05;

/// How wide a crosshair's fine lines are, metres: a hair, about a pixel of the headset's with the
/// eye a hand's breadth behind the lens. Its posts are four times that.
const HAIR: f32 = 0.0001;
/// How wide a red dot's dot is, metres.
const DOT: f32 = 0.0016;

/// How far a round has dropped `far` metres from the muzzle, metres.
fn drop(far: f32) -> f32 {
    let flight = far / BULLET_SPEED;
    0.5 * GRAVITY * BULLET_GRAVITY_SCALE * flight * flight
}

/// What an eye sees through a scope: the engine's camera for it (its place from the figure's origin,
/// as the gun's is), the tangent of half the angle its picture spans, and how far off the scope's
/// line the eye is, metres.
#[derive(Clone, Copy, Debug)]
pub struct Through {
    pub scope: Scope,
    pub half: f32,
    pub off: f32,
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

impl Sight {
    /// How far what the gun fires has dropped `far` metres from the muzzle, metres.
    fn fallen(&self, far: f32) -> f32 {
        if self.drops { drop(far) } else { 0.0 }
    }

    /// How far under the barrel's line the crosshair's is tipped, radians.
    pub fn tip(&self) -> f32 {
        ((self.fallen(self.zero) + self.up) / self.zero).atan()
    }

    /// How far under the crosshair's middle a round is `far` metres out, radians: nothing at the
    /// range it is zeroed to.
    pub fn under(&self, far: f32) -> f32 {
        ((self.fallen(far) + self.up) / far).atan() - self.tip()
    }

    /// Where the scope's own line is over the muzzle, from the figure's origin: over the barrel and
    /// to its left.
    fn beside(&self, gun: &Gun) -> [f32; 3] {
        let right = cross(gun.along, gun.up);
        std::array::from_fn(|k| gun.muzzle[k] + gun.up[k] * self.up - right[k] * self.left)
    }

    /// Where the middle of the lens on `gun` is, from the figure's origin as the gun is, and how it
    /// is turned: a unit quaternion that takes +x to its right as the shooter sees it, +y to its top
    /// and +z out of its face, back towards the eye.
    pub fn lens(&self, gun: &Gun) -> ([f32; 3], [f32; 4]) {
        let (right, beside) = (cross(gun.along, gun.up), self.beside(gun));
        let middle = std::array::from_fn(|k| beside[k] - gun.along[k] * (self.back + PROUD));
        (middle, from_axes(right, gun.up, gun.along.map(|c| -c)))
    }

    /// What an eye at `eye` (from the figure's origin) sees through the scope on `gun`, if it is
    /// behind the lens and near enough its line to look into it. The picture spans the angle the
    /// lens does from the eye, divided by the magnification, so what is in it is that many times
    /// its size beside the lens however far back the eye is.
    pub fn through(&self, gun: &Gun, eye: [f32; 3]) -> Option<Through> {
        let (middle, _) = self.lens(gun);
        let from: [f32; 3] = std::array::from_fn(|k| eye[k] - middle[k]);
        let back = -dot(from, gun.along);
        let off = (0..3).map(|k| (from[k] + gun.along[k] * back).powi(2)).sum::<f32>().sqrt();
        if !(EYE_BACK[0]..=EYE_BACK[1]).contains(&back) || off > self.radius + back * EYE_WIDE {
            return None;
        }
        let half = ((self.radius / back.clamp(EYE_TRUE[0], EYE_TRUE[1])).atan() / self.zoom).tan();
        // The camera looks from the scope's line, over the muzzle, at where the round is at the
        // zero: along the barrel's line tipped down, and turned in from a sight beside the barrel.
        let beside = self.beside(gun);
        let position: [f32; 3] = std::array::from_fn(|k| beside[k] + gun.along[k] * AHEAD);
        let to: [f32; 3] = std::array::from_fn(|k| gun.muzzle[k] + gun.along[k] * self.zero - gun.up[k] * self.fallen(self.zero) - position[k]);
        let length = dot(to, to).sqrt();
        let ahead = to.map(|c| c / length);
        let side = cross(ahead, gun.up);
        let side = side.map(|c| c / dot(side, side).sqrt());
        let top = cross(side, ahead);
        let orientation = from_axes(side, top, ahead.map(|c| -c));
        Some(Through { scope: Scope { eye: Eye { position, orientation, left: -half, right: half, up: half, down: -half }, zoom: self.zoom }, half, off })
    }

    /// Draws the lens on `sheet`, a panel hung at `lens`: the glass, and over it the crosshair for a
    /// picture that spans `half` (`Through::half`) when an eye looks through it, and its rim.
    pub fn draw(&self, half: Option<f32>, sheet: &mut Sheet) {
        let r = self.radius;
        sheet.lens([0.0, 0.0], r * 2.0, [1.0; 4]);
        if let Some(half) = half {
            let (thin, thick) = (HAIR, HAIR * 4.0);
            let ink = [0.0, 0.0, 0.0, 0.95];
            if self.dot {
                sheet.dot([0.0, 0.0], DOT, [1.0, 0.03, 0.01, 1.0]);
            } else {
                // Fine lines that cross in the middle, and posts in from the rim on three sides.
                sheet.line([-r, 0.0], [r, 0.0], thin, ink);
                sheet.line([0.0, -r], [0.0, r], thin, ink);
                for (x, y) in [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0)] {
                    sheet.line([x * r, y * r], [x * r * 0.5, y * r * 0.5], thick, ink);
                }
            }
            // A mark across the line under the middle for each range: where the round is by then.
            for (at, &far) in self.marks.iter().enumerate() {
                let y = -self.under(far).tan() / half * r;
                let wide = r * (0.1 - 0.02 * at as f32);
                if y.abs() < r * 0.4 {
                    sheet.line([-wide, y], [wide, y], thin, ink);
                }
            }
        }
        sheet.ring([0.0, 0.0], r * 2.0 + 0.004, 0.003, [0.004, 0.004, 0.004, 1.0]);
    }
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::items::ITEM_SHOTGUN;
    use shared::quat::rotate;
    use vkengine::hud::Fill;

    /// A gun held level, pointing along -z, its muzzle 0.8 m ahead of the figure's origin.
    fn level() -> Gun {
        Gun { muzzle: [0.0, 1.5, -0.8], along: [0.0, 0.0, -1.0], up: [0.0, 1.0, 0.0] }
    }

    #[test]
    fn the_sniper_has_a_scope_of_four_times_and_the_ak_one_of_two() {
        assert_eq!(sight_of(ITEM_SNIPER).map(|sight| sight.zoom), Some(4.0));
        assert_eq!(sight_of(ITEM_AK5).map(|sight| sight.zoom), Some(2.0));
        assert!(sight_of(ITEM_SHOTGUN).is_none());
    }

    #[test]
    fn the_lens_is_behind_the_muzzle_over_the_barrel_and_faces_back_along_it() {
        let (gun, sight) = (level(), sight_of(ITEM_SNIPER).unwrap());
        let (middle, turned) = sight.lens(&gun);
        assert!((middle[2] - (-0.8 + 0.94 + PROUD)).abs() < 1e-5 && (middle[1] - 1.59).abs() < 1e-5 && middle[0].abs() < 1e-6, "{middle:?}");
        let face = rotate(turned, [0.0, 0.0, 1.0]);
        assert!((face[2] - 1.0).abs() < 1e-5, "towards the eye: {face:?}");
        // To the shooter behind it, its right is their right and its top is up.
        assert!((rotate(turned, [1.0, 0.0, 0.0])[0] - 1.0).abs() < 1e-5 && (rotate(turned, [0.0, 1.0, 0.0])[1] - 1.0).abs() < 1e-5);
    }

    #[test]
    fn an_eye_behind_the_lens_looks_through_it_and_one_beside_or_far_behind_does_not() {
        let (gun, sight) = (level(), sight_of(ITEM_SNIPER).unwrap());
        let (middle, _) = sight.lens(&gun);
        let behind = |back: f32, side: f32| [middle[0] + side, middle[1], middle[2] + back];
        assert!(sight.through(&gun, behind(0.08, 0.0)).is_some());
        assert!(sight.through(&gun, behind(0.2, 0.05)).is_some(), "a little off its line");
        assert!(sight.through(&gun, behind(0.08, 0.2)).is_none(), "beside it");
        assert!(sight.through(&gun, behind(0.9, 0.0)).is_none(), "at arm's length and more");
        assert!(sight.through(&gun, behind(-0.2, 0.0)).is_none(), "ahead of it");
        assert!(sight.through(&gun, [0.0, 1.9, 0.0]).is_none(), "with the gun at the hip");
    }

    #[test]
    fn a_scope_shows_a_thing_as_many_times_its_size_whatever_the_eyes_distance() {
        for item in [ITEM_SNIPER, ITEM_AK5, ITEM_CARL_GUSTAF] {
            let (gun, sight) = (level(), sight_of(item).unwrap());
            let (middle, _) = sight.lens(&gun);
            for back in [0.06, 0.1, 0.25, 0.45] {
                let seen = sight.through(&gun, [middle[0], middle[1], middle[2] + back]).unwrap();
                // The angle the lens spans at the eye, over the angle of the world it shows.
                let magnified = (sight.radius / back).atan() / seen.half.atan();
                assert!((magnified - sight.zoom).abs() < 1e-3, "item {item} from {back} m: {magnified}");
                assert_eq!(seen.scope.zoom, sight.zoom);
            }
        }
    }

    #[test]
    fn the_crosshair_meets_the_round_at_the_range_the_scope_is_zeroed_to() {
        let (gun, sight) = (level(), sight_of(ITEM_SNIPER).unwrap());
        let (middle, _) = sight.lens(&gun);
        let seen = sight.through(&gun, [middle[0], middle[1], middle[2] + 0.1]).unwrap().scope.eye;
        let line = rotate(seen.orientation, [0.0, 0.0, -1.0]);
        // The camera is over the muzzle, and nothing of the gun is ahead of it.
        assert!(seen.position[2] < gun.muzzle[2] && (seen.position[1] - gun.muzzle[1] - sight.up).abs() < 1e-5);
        // Where the crosshair's line is at the zero, and where a round fired level is by then.
        let reach = (sight.zero - AHEAD) / -line[2];
        let crosshair = seen.position[1] + line[1] * reach;
        let round = gun.muzzle[1] - drop(sight.zero);
        assert!((crosshair - round).abs() < 0.01, "crosshair {crosshair}, round {round}");
        assert!(sight.under(sight.zero).abs() < 1e-6);
        // Nearer it is a little over the crosshair, further under it, more and more.
        assert!(sight.under(50.0) < 0.0 && sight.under(200.0) > 0.0 && sight.under(400.0) > sight.under(300.0));
    }

    #[test]
    fn the_carl_gustafs_sight_is_on_its_left_and_laid_on_where_its_rocket_goes() {
        let (gun, sight) = (level(), sight_of(ITEM_CARL_GUSTAF).unwrap());
        let (middle, _) = sight.lens(&gun);
        // The gun points along -z with its top up, so its left is -x.
        assert!((middle[0] + sight.left).abs() < 1e-5 && middle[0] < -0.1, "{middle:?}");
        let seen = sight.through(&gun, [middle[0], middle[1], middle[2] + 0.1]).unwrap().scope.eye;
        let line = rotate(seen.orientation, [0.0, 0.0, -1.0]);
        let reach = (sight.zero - AHEAD) / -line[2];
        let at = [seen.position[0] + line[0] * reach, seen.position[1] + line[1] * reach];
        // A rocket flies straight along the barrel: the dot is on it there, from the side and above.
        assert!((at[0] - gun.muzzle[0]).abs() < 0.01 && (at[1] - gun.muzzle[1]).abs() < 0.01, "{at:?}");
        // Its picture stands upright: its right is level.
        assert!(rotate(seen.orientation, [1.0, 0.0, 0.0])[1].abs() < 1e-4);
    }

    #[test]
    fn a_lens_nobody_looks_through_is_glass_and_a_rim_with_no_crosshair() {
        let sight = sight_of(ITEM_SNIPER).unwrap();
        let (mut dark, mut seen) = (Sheet::default(), Sheet::default());
        sight.draw(None, &mut dark);
        assert_eq!(dark.lines.len(), 2);
        assert_eq!(dark.lines[0].fill, Fill::Scope);
        assert!((dark.lines[0].radius - sight.radius).abs() < 1e-6);
        // Looked through: the two lines, three posts, and the marks for the ranges that are in it.
        sight.draw(Some(0.02), &mut seen);
        assert!(seen.lines.len() >= 2 + 5 + 2, "{}", seen.lines.len());
        let marks: Vec<f32> = seen.lines.iter().filter(|line| line.from[1] == line.to[1] && line.from[1] < 0.0).map(|line| line.from[1]).collect();
        assert!(marks.windows(2).all(|pair| pair[1] < pair[0]), "each further range lower: {marks:?}");
        // The red dot's is a dot alone.
        let mut dotted = Sheet::default();
        sight_of(ITEM_AK5).unwrap().draw(Some(0.05), &mut dotted);
        assert_eq!(dotted.lines.len(), 3);
    }
}
