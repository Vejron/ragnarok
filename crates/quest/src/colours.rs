//! What a battle's sides are known by (GAME-MODES.md#the-battle), as the browser's `render/flags.ts` and
//! `presenters/emblems.ts` draw it: the flags on the poles of its places (`client_core::flag`), and each
//! army's emblem on its vehicles (`looks::emblems`). All of it is `battle.glb`, one picture for the lot.

use crate::turret::{Lay, Moved};
use anyhow::{Context, Result};
use client_core::flag::{self, Flags, STRIPS};
use looks::emblems::Laid;
use shared::consts::{TEAM_BLUE, TEAM_RED};
use shared::protocol::{ALARM_BOMBERS, Front};
use std::path::Path;
use vkengine::engine::{Body, Engine, Finish, ShapeId};
use vkengine::models::Model;

/// Poles further than this from the eye are not drawn, metres; from `FLAT_FROM` on a flag is one flat piece.
const REACH: f64 = 1500.0;
const FLAT_FROM: f64 = 250.0;
/// Emblems further than this from the eye are a pixel or two, and are not drawn, metres.
const EMBLEM_REACH: f64 = 150.0;
/// A battle not heard of for this long is over, seconds (`wrist.rs`).
const STALE: f64 = 5.0;

/// The sides, and what their nodes in `battle.glb` are named by.
const SIDES: [(u8, &str); 2] = [(TEAM_BLUE, "blue"), (TEAM_RED, "red")];

/// A side's flag, whole and in strips, and its emblem.
#[derive(Clone, Copy)]
struct Side {
    flag: ShapeId,
    strips: [ShapeId; STRIPS],
    emblem: ShapeId,
}

/// The shapes of `battle.glb`, in the engine.
pub struct Colours {
    pole: ShapeId,
    sides: [Side; 2],
}

impl Colours {
    /// Reads them from `dir`, their picture put in the layers of pictures from `first` on.
    pub fn load(engine: &mut Engine, dir: &Path, first: u32) -> Result<Self> {
        let path = dir.join("battle.glb");
        let bytes = std::fs::read(&path).with_context(|| format!("reading {}", path.display()))?;
        let model = Model::read(&bytes)?;
        engine.put_pictures(first, &model.pictures()?)?;
        let model = model.painted_from(u16::try_from(first)?);
        let mut shape = |name: &str| -> Result<ShapeId> { engine.add_shape(&model.shape(|node| node == name).with_context(|| format!("{name} of battle.glb"))?) };
        let mut side = |name: &str| -> Result<Side> {
            let strips = (0..STRIPS).map(|n| shape(&format!("flag_{name}_{n}"))).collect::<Result<Vec<_>>>()?;
            Ok(Side { flag: shape(&format!("flag_{name}"))?, strips: strips.try_into().expect("as many as asked for"), emblem: shape(&format!("emblem_{name}"))? })
        };
        let sides = [side(SIDES[0].1)?, side(SIDES[1].1)?];
        Ok(Self { pole: shape("pole")?, sides })
    }

    fn side(&self, team: u8) -> Option<&Side> {
        SIDES.iter().position(|&(of, _)| of == team).map(|index| &self.sides[index])
    }

    /// The emblems of side `team` on a vehicle of `kind` at `position` turned by `orientation`, `away` metres from
    /// the eye, its turret trained as `lay` has it (none for one that has lost it); `on` says whether a wing,
    /// by its node, is still there.
    #[allow(clippy::too_many_arguments)]
    pub fn emblems(&self, team: u8, kind: u8, position: [f64; 3], orientation: [f32; 4], away: f64, lay: Option<&Lay>, on: impl Fn(&str) -> bool, bodies: &mut Vec<Body>) {
        let Some(side) = self.side(team).filter(|_| away < EMBLEM_REACH) else { return };
        for laid in looks::emblems::emblems(kind) {
            let placed = match laid.node {
                None => Some(still(&laid)),
                Some("turret") => lay.map(|lay| still(&laid).on_top_of(&lay.turret)),
                Some(node) => on(node).then(|| still(&laid)),
            };
            let Some(placed) = placed else { continue };
            let (position, orientation) = placed.on(position, orientation);
            bodies.push(Body { shape: side.emblem, position, orientation, scale: laid.size, glow: 0.0, finish: Finish::FIGURE });
        }
    }
}

/// An emblem where it is on its model at rest.
fn still(laid: &Laid) -> Moved {
    Moved { turn: laid.turn, offset: laid.at }
}

/// The flags of the battle there is.
#[derive(Default)]
pub struct Flying {
    flags: Flags,
    /// Where each pole stands, `[x, z]` metres.
    poles: Vec<[f64; 2]>,
    /// The places that bombers are on their way to.
    raided: Vec<u8>,
    heard: f64,
}

impl Flying {
    /// What the server says of the battle at `now`, seconds.
    pub fn told(&mut self, front: &Front, now: f64) {
        self.heard = now;
        self.flags.told(front.places.iter().map(|place| flag::flown(place.owner, place.taker, f32::from(place.progress) / 255.0)));
        self.poles = front.places.iter().map(|place| [place.pole_x, place.pole_z].map(|cm| f64::from(cm) / 100.0)).collect();
        self.raided = (0..).zip(&front.places).filter(|(_, place)| place.alarm & ALARM_BOMBERS != 0).map(|(n, _)| n).collect();
    }

    /// The places that bombers are on their way to, whose sirens wail, and where the flagpole of each stands, `[x, z]` metres.
    pub fn raided(&self) -> impl Iterator<Item = (u8, [f64; 2])> {
        self.raided.iter().map(|&n| (n, self.poles[usize::from(n)]))
    }

    /// Draws them `seconds` on at `now`, seen from `eye` at server tick `tick`, each pole on the ground `ground`
    /// gives there, or not at all where there is none yet.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(&mut self, colours: &Colours, eye: [f64; 3], tick: f64, now: f64, seconds: f32, ground: impl Fn(f64, f64) -> Option<f64>, bodies: &mut Vec<Body>) {
        if now - self.heard > STALE {
            *self = Self::default();
            return;
        }
        self.flags.haul(seconds);
        for (flown, &[x, z]) in self.flags.flown().iter().zip(&self.poles) {
            let away = (x - eye[0]).hypot(z - eye[2]);
            let Some(y) = (away < REACH).then(|| ground(x, z)).flatten() else { continue };
            let foot = [x, y, z];
            let mut put = |shape: ShapeId, position: [f64; 3], orientation: [f32; 4]| bodies.push(Body { shape, position, orientation, scale: 1.0, glow: 0.0, finish: Finish::PLAIN });
            put(colours.pole, foot, [0.0, 0.0, 0.0, 1.0]);
            let Some(side) = colours.side(flown.team) else { continue };
            if away < FLAT_FROM {
                for (&strip, hung) in side.strips.iter().zip(flag::strips(foot, flown.up, tick)) {
                    put(strip, hung.at, hung.turn());
                }
            } else {
                let hung = flag::flat(foot, flown.up, tick);
                put(side.flag, hung.at, hung.turn());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hull::Surface;
    use shared::quat::{rotate, times};
    use vkengine::models::PICTURED;

    fn read(file: &str) -> Vec<u8> {
        std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../client/public/models/{file}.glb"))).unwrap()
    }

    #[test]
    fn the_flags_and_emblems_are_painted_from_one_layer_and_as_large_as_they_are_hung() {
        let bytes = read("battle");
        let model = Model::read(&bytes).unwrap();
        assert_eq!(model.pictures().unwrap().len(), 1);
        for (_, side) in SIDES {
            let extent = |name: &str| {
                let shape = model.shape(|node| node == name).unwrap();
                assert!(shape.vertices.iter().all(|v| v.extra[3] == PICTURED), "{name}");
                [0, 1].map(|k| shape.vertices.iter().map(|v| v.position[k]).fold(f32::MIN, f32::max) - shape.vertices.iter().map(|v| v.position[k]).fold(f32::MAX, f32::min))
            };
            let near = |[a, b]: [f32; 2], [c, d]: [f32; 2]| (a - c).abs() < 1e-3 && (b - d).abs() < 1e-3;
            assert!(near(extent(&format!("flag_{side}")), [flag::LENGTH, flag::HEIGHT]));
            for n in 0..STRIPS {
                // Each strip runs a little in under its neighbours, so that no light shows between them.
                let [length, height] = extent(&format!("flag_{side}_{n}"));
                let lap = length - flag::LENGTH / STRIPS as f32;
                assert!((0.002..0.02).contains(&lap) && (height - flag::HEIGHT).abs() < 1e-3, "{side} {n}: {lap}");
            }
            assert!(near(extent(&format!("emblem_{side}")), [1.0, 1.0]));
        }
    }

    #[test]
    fn every_emblem_lies_flat_on_its_vehicle_clear_of_the_plate() {
        for (kind, _) in looks::emblems::EMBLEMS {
            let bytes = read(crate::models::file_of(kind).expect("a model"));
            let model = Model::read(&bytes).unwrap();
            for laid in looks::emblems::emblems(kind) {
                let moves = |path: &[&str]| path.iter().any(|name| ["turret", "wing_L", "wing_R"].contains(name));
                let plate = Surface::of(&model.part(|path| laid.node.map_or(!moves(path), |node| path.contains(&node)), |_| true).unwrap());
                let out = rotate(laid.turn, [0.0, 0.0, 1.0]);
                for (across, up) in (0..16).map(|n| (n as f32 * std::f32::consts::TAU / 16.0).sin_cos()).chain([(0.0, 0.0)]) {
                    let on = rotate(laid.turn, [across * laid.size / 2.0, up * laid.size / 2.0, 0.0]);
                    let from: [f32; 3] = std::array::from_fn(|k| laid.at[k] + on[k] + out[k] * 0.5);
                    let (reach, _) = plate.ray(from, out.map(|c| -c), 2.0).unwrap_or_else(|| panic!("nothing under the emblem of {kind} at {from:?}"));
                    let clear = reach - 0.5;
                    assert!((0.001..0.03).contains(&clear), "{kind}: {clear} m over {:?} at {from:?}", laid.node);
                }
            }
        }
    }

    #[test]
    fn a_turrets_emblem_turns_with_it() {
        let laid = looks::emblems::emblems(shared::consts::KIND_TANK).next().unwrap();
        let pivot = [0.0, 0.8, 0.3];
        let lay = Lay::of(Some(pivot), None, 1.0, 0.0);
        let moved = still(&laid).on_top_of(&lay.turret);
        let from_pivot = |at: [f32; 3]| (0..3).map(|k| (at[k] - pivot[k]).powi(2)).sum::<f32>().sqrt();
        assert!((from_pivot(moved.offset) - from_pivot(laid.at)).abs() < 1e-4);
        let out = rotate(moved.turn, [0.0, 0.0, 1.0]);
        let want = rotate(lay.turret.turn, rotate(laid.turn, [0.0, 0.0, 1.0]));
        assert!((0..3).all(|k| (out[k] - want[k]).abs() < 1e-5));
        assert_eq!(moved.turn, times(lay.turret.turn, laid.turn));
    }
}
