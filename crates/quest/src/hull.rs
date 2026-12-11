//! Where rounds have struck vehicles (the browser's `hullmarks.ts`, HULL-DAMAGE.md): the server says
//! where in a vehicle's own frame a round met it and which way it went (`S_MARKS`), and the mark is
//! put on the model's own surface there, on the part it struck (the hull, the turret or the gun, so
//! that it turns with the turret), as a scar its shader draws (`vkengine::engine::Scar`): a hole
//! pressed in, black at its middle and ringed with blued steel, glowing as it cools; a scuff, a
//! scorched dent; a glance, a gouge to bare metal; a bullet's chip in the paint. The holes are where
//! a hurt vehicle smokes from. A blast that goes off by a vehicle leaves soot on its nearest face
//! (the browser's `scorchNear`), as the server marks only what a blast struck. A vehicle put back
//! as new loses its marks.

use crate::turret::Lay;
use shared::protocol::{HullMark, MARK_GLANCE, MARK_HEAVY, MARK_PIERCED, MARK_SCUFF, MARK_VITAL};
use shared::quat::rotate;
use std::collections::HashMap;
use vkengine::engine::{MeshData, SCAR_DENT, SCAR_GOUGE, SCAR_HOLE, SCAR_HOT, SCAR_SOOT, Scar, Scars};

/// The parts a mark can be on: the hull (all that does not move), the turret and the gun.
pub const HULL: usize = 0;
pub const TURRET: usize = 1;
pub const GUN: usize = 2;

/// A ray along a round's path starts this far before the server's point and looks this far past it,
/// metres: the server's point is on its boxes and drums, which are only near the model.
const BEFORE: f32 = 0.8;
const PAST: f32 = 0.8;
/// A crash's dent is looked for this far outside the side it is on, and as far in, metres.
const DENT_BEFORE: f32 = 1.0;
/// Marks of shells kept on one vehicle, and of bullets, kept apart so that a machine gun's hail never
/// wipes out a shell's dent: the oldest of each is forgotten.
const HEAVY_MARKS: usize = 18;
const LIGHT_MARKS: usize = 6;

/// What one kind of mark is drawn as, for a round of calibre 1 on a vehicle of size 1: its reach and
/// its dent's depth, metres, and its `SCAR_*` style.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub reach: f32,
    pub depth: f32,
    pub style: u32,
}

/// A hole through the plate.
pub const HOLE: Look = Look { reach: 0.3, depth: 0.12, style: SCAR_DENT | SCAR_HOLE | SCAR_SOOT | SCAR_HOT };
/// A scorched dent where the plate stopped a shell.
pub const SCUFF: Look = Look { reach: 0.34, depth: 0.16, style: SCAR_DENT | SCAR_SOOT | SCAR_HOT };
/// A gouge where a round glanced off.
pub const GLANCE: Look = Look { reach: 0.22, depth: 0.02, style: SCAR_GOUGE | SCAR_SOOT | SCAR_HOT };
/// A blast's soot beside it.
pub const SOOT: Look = Look { reach: 0.9, depth: 0.0, style: SCAR_SOOT };
/// A bullet's chip in the paint.
pub const CHIP: Look = Look { reach: 0.05, depth: 0.004, style: SCAR_GOUGE | SCAR_DENT };

/// A part's triangles, in the model's frame, metres: what a round's path is followed into.
#[derive(Clone, Debug, Default)]
pub struct Surface {
    triangles: Vec<[[f32; 3]; 3]>,
}

impl Surface {
    pub fn of(mesh: &MeshData) -> Self {
        let corner = |index: u32| mesh.vertices[index as usize].position;
        Self { triangles: mesh.indices.chunks_exact(3).map(|t| [corner(t[0]), corner(t[1]), corner(t[2])]).collect() }
    }

    /// How far along `way` (unit) from `from` the ray first meets a triangle, within `far`, metres,
    /// and the face's unit normal there turned against the ray.
    pub fn ray(&self, from: [f32; 3], way: [f32; 3], far: f32) -> Option<(f32, [f32; 3])> {
        let mut best: Option<(f32, [f32; 3])> = None;
        for [a, b, c] in &self.triangles {
            let (e1, e2) = (sub(*b, *a), sub(*c, *a));
            let p = cross(way, e2);
            let det = dot(e1, p);
            if det.abs() < 1e-9 {
                continue;
            }
            let s = sub(from, *a);
            let u = dot(s, p) / det;
            if !(0.0..=1.0).contains(&u) {
                continue;
            }
            let q = cross(s, e1);
            let v = dot(way, q) / det;
            if v < 0.0 || u + v > 1.0 {
                continue;
            }
            let t = dot(e2, q) / det;
            if t < 0.0 || t > far || best.is_some_and(|(nearest, _)| nearest <= t) {
                continue;
            }
            let n = cross(e1, e2);
            let length = dot(n, n).sqrt().max(1e-12);
            let n = n.map(|k| k / length);
            best = Some((t, if dot(n, way) > 0.0 { n.map(|k| -k) } else { n }));
        }
        best
    }
}

/// The surfaces of a kind's parts a mark can be on, by `HULL`, `TURRET` and `GUN`.
#[derive(Clone, Debug, Default)]
pub struct Surfaces {
    pub parts: [Option<Surface>; 3],
}

/// One mark: the part it is on, its scar there, and whether it is a hole and its round hurt a part
/// inside.
#[derive(Clone, Copy, Debug)]
struct Mark {
    on: usize,
    scar: Scar,
    vital: bool,
    hole: bool,
    /// A bullet's, kept apart from shells'.
    light: bool,
    /// How many marks its vehicle had before it.
    order: usize,
}

#[derive(Default)]
struct Marked {
    heavy: Vec<Mark>,
    light: Vec<Mark>,
    /// How many of each have been made, for which to overwrite next.
    made: [usize; 2],
    /// Whether it was a wreck when last seen: one that comes back as new loses its marks.
    wrecked: bool,
}

impl Marked {
    /// Keeps `mark` in its ring, over the oldest there once the ring is full.
    fn keep(&mut self, mark: Mark) {
        let ring = usize::from(mark.light);
        let (list, most) = if ring == 1 { (&mut self.light, LIGHT_MARKS) } else { (&mut self.heavy, HEAVY_MARKS) };
        if list.len() < most {
            list.push(mark);
        } else {
            list[self.made[ring] % most] = mark;
        }
        self.made[ring] += 1;
    }
}

/// A blow that landed on a vehicle, for its rocking (`flinch.rs`): where, in its model's frame, the
/// way it went, unit, and how hard, 1 for a shell through it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Blow {
    pub at: [f32; 3],
    pub way: [f32; 3],
    pub strength: f32,
    /// How a round's blow is heard: it glanced off, or it went through, a shell (`big`) or a
    /// bullet. A blast's is heard as the blast.
    pub heard: Option<Struck>,
}

/// How a round meeting armour is heard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Struck {
    Glance,
    Pierce { big: bool },
}

/// What a vehicle's turret and gun are trained to, for a mark on them and the smoke out of it.
pub type Trained<'a> = Option<&'a Lay>;

/// The marks on every vehicle drawn, and those the server has told of that wait to be put on one.
#[derive(Default)]
pub struct HullMarks {
    pending: Vec<HullMark>,
    vehicles: HashMap<u32, Marked>,
}

impl HullMarks {
    /// Keeps the marks of `S_MARKS` until their vehicles are next drawn.
    pub fn told(&mut self, marks: &[HullMark]) {
        self.pending.extend_from_slice(marks);
    }

    /// Puts the marks told of vehicle `id` on it, a vehicle `size` big (`size`), whose model's origin
    /// is `centre` metres under its place, and whose turret and gun are trained as `lay` has them.
    /// A kind with no surfaces to put them on keeps none.
    pub fn place(&mut self, id: u32, size: f32, centre: f32, surfaces: &Surfaces, lay: Trained) -> Vec<Blow> {
        let marked = self.vehicles.entry(id).or_default();
        let (told, rest) = self.pending.drain(..).partition::<Vec<_>, _>(|mark| mark.vehicle == id);
        self.pending = rest;
        let mut blows = Vec::new();
        for mark in &told {
            if let Some((mut mark, blow)) = locate(mark, size, centre, surfaces, lay) {
                mark.order = marked.made[0] + marked.made[1];
                marked.keep(mark);
                blows.push(blow);
            }
        }
        blows
    }

    /// A blast that harms out to `radius` metres went off at `at` (`blast`), in the model's frame of vehicle
    /// `id` (a vehicle `size` big, its model's origin `centre` metres under its place), whose
    /// turret and gun are trained as `lay` has them: the face of it nearest the blast, along the
    /// line to its middle, is sooted, more and wider the nearer it was. Nothing if no face was
    /// within nine tenths of the radius.
    pub fn scorch(&mut self, id: u32, (at, radius): ([f32; 3], f32), size: f32, centre: f32, surfaces: &Surfaces, lay: Trained) -> Option<Blow> {
        let toward = sub([0.0, centre, 0.0], at);
        let length = dot(toward, toward).sqrt();
        if length < 1e-3 {
            return None;
        }
        let way = toward.map(|k| k / length);
        let Met { distance, on, point, normal, .. } = first(surfaces, lay, at, way, radius)?;
        if distance > radius * 0.9 {
            return None;
        }
        let share = 1.0 - distance / radius;
        let scale = radius / 7.0 * (0.6 + 0.6 * share) * size.sqrt();
        let marked = self.vehicles.entry(id).or_default();
        let scar = Scar {
            at: point,
            reach: SOOT.reach * scale,
            // Soot has no way it came: it spreads round the face.
            way: normal.map(|k| -k),
            seed: (at[0] * 13.1 + at[2] * 7.7).rem_euclid(1.0),
            style: SOOT.style as f32,
            age: 0.0,
            depth: 0.0,
            unused: 0.0,
        };
        let order = marked.made[0] + marked.made[1];
        marked.keep(Mark { on, scar, vital: false, hole: false, light: false, order });
        // It rocks the vehicle half as hard as a shell through it, at the nearest.
        Some(Blow { at: std::array::from_fn(|k| at[k] + way[k] * distance), way, strength: 0.5 * share, heard: None })
    }

    /// A crash pressed vehicle `id` in where its side meets a ray along `way` (unit, inwards, the
    /// model's frame) through `at`, `depth` metres deep over `reach` metres round (`wear::Dent`): a
    /// dent its shader shades, kept with the shells' marks. Nothing where the ray meets no hull.
    pub fn dent(&mut self, id: u32, at: [f32; 3], way: [f32; 3], reach: f32, depth: f32, surfaces: &Surfaces) {
        let from = std::array::from_fn(|k| at[k] - way[k] * DENT_BEFORE);
        let Some(Met { on, point, .. }) = first(surfaces, None, from, way, DENT_BEFORE * 2.0) else { return };
        let marked = self.vehicles.entry(id).or_default();
        let scar = Scar { at: point, reach, way, seed: (point[0] * 5.3 + point[2] * 3.1).rem_euclid(1.0), style: SCAR_DENT as f32, age: 0.0, depth, unused: 0.0 };
        let order = marked.made[0] + marked.made[1];
        marked.keep(Mark { on, scar, vital: false, hole: false, light: false, order });
    }

    /// Ages every mark by `seconds`, forgets the vehicles `kept` no longer says are drawn, and drops
    /// the marks told of vehicles that were not.
    pub fn advance(&mut self, seconds: f32, kept: impl Fn(u32) -> bool) {
        self.pending.clear();
        self.vehicles.retain(|&id, _| kept(id));
        for marked in self.vehicles.values_mut() {
            for mark in marked.heavy.iter_mut().chain(&mut marked.light) {
                mark.scar.age += seconds;
            }
        }
    }

    /// Notes whether vehicle `id` is a wreck: one put back as new loses its marks.
    pub fn wrecked(&mut self, id: u32, wrecked: bool) {
        if let Some(marked) = self.vehicles.get_mut(&id) {
            if marked.wrecked && !wrecked {
                *marked = Marked::default();
            }
            marked.wrecked = wrecked;
        }
    }

    /// Appends the scars on part `on` of vehicle `id` to `out`, and says which of `out` they are,
    /// with `grime` all over.
    pub fn scars(&self, id: u32, on: usize, grime: f32, out: &mut Vec<Scar>) -> Scars {
        self.scars_about(id, on, grime, [0.0; 3], out)
    }

    /// As `scars`, for a piece of the part drawn about `about` (metres in the part's frame): a
    /// car's door, about its hinge.
    pub fn scars_about(&self, id: u32, on: usize, grime: f32, about: [f32; 3], out: &mut Vec<Scar>) -> Scars {
        let first = out.len() as u32;
        if let Some(marked) = self.vehicles.get(&id) {
            out.extend(marked.light.iter().chain(&marked.heavy).filter(|mark| mark.on == on).map(|mark| Scar { at: sub(mark.scar.at, about), ..mark.scar }));
        }
        Scars { first, count: out.len() as u32 - first, grime }
    }

    /// Where vehicle `id` smokes from, in its model, metres, as its turret and gun are trained by
    /// `lay`: its newest hole whose round hurt something inside, or its newest hole.
    pub fn vent(&self, id: u32, lay: Trained) -> Option<[f32; 3]> {
        let marked = self.vehicles.get(&id)?;
        let newest = |vital: bool| marked.heavy.iter().chain(&marked.light).filter(|mark| mark.hole && (!vital || mark.vital)).max_by_key(|mark| mark.order);
        let mark = newest(true).or_else(|| newest(false))?;
        let at = mark.scar.at;
        Some(match (mark.on, lay) {
            (TURRET, Some(lay)) => moved(lay.turret, at),
            (GUN, Some(lay)) => moved(lay.gun, at),
            _ => at,
        })
    }
}

/// A point of a part's shape moved as the part is.
fn moved(part: crate::turret::Moved, at: [f32; 3]) -> [f32; 3] {
    let turned = rotate(part.turn, at);
    std::array::from_fn(|k| turned[k] + part.offset[k])
}

/// How big a vehicle of half extents `half` is, as against a tank: its marks scale by it.
pub fn size(half: [f32; 3]) -> f32 {
    ((half[0] * half[0] + half[1] * half[1] + half[2] * half[2]).sqrt() / 4.2).clamp(0.5, 3.0)
}

/// What `mark` left, put on the part of `surfaces` its path met first: a scar in that part's frame,
/// and its blow in the model's, or none where it met no part.
fn locate(mark: &HullMark, size: f32, centre: f32, surfaces: &Surfaces, lay: Trained) -> Option<(Mark, Blow)> {
    let style = mark.style & !(MARK_VITAL | MARK_HEAVY);
    let big = style == MARK_PIERCED;
    let heavy = big || mark.style & MARK_HEAVY != 0;
    let hole = style != MARK_GLANCE && style != MARK_SCUFF;
    let calibre = if hole { if big { 1.2 } else { 0.4 } } else if heavy { 1.0 } else { 0.8 };
    let look = match style {
        MARK_GLANCE if heavy => GLANCE,
        MARK_SCUFF if heavy => SCUFF,
        MARK_GLANCE | MARK_SCUFF => CHIP,
        _ => HOLE,
    };
    // In the model's frame: the server's is the entity's, whose place is `centre` over the model's origin.
    let at = [f32::from(mark.x) / 100.0, f32::from(mark.y) / 100.0 + centre, f32::from(mark.z) / 100.0];
    let way = [mark.dx, mark.dy, mark.dz].map(f32::from);
    let length = dot(way, way).sqrt();
    if length < 1e-3 {
        return None;
    }
    let way = way.map(|k| k / length);
    let from: [f32; 3] = std::array::from_fn(|k| at[k] - way[k] * BEFORE);
    let Met { distance, on, point: at, way: along, .. } = first(surfaces, lay, from, way, BEFORE + PAST)?;
    let blow = Blow { at: std::array::from_fn(|k| from[k] + way[k] * distance), way, strength: crate::flinch::strength(hole, big, heavy, style == MARK_SCUFF), heard: Some(if hole { Struck::Pierce { big } } else { Struck::Glance }) };
    let way = along;
    let scale = calibre * size;
    let scar = Scar {
        at,
        reach: look.reach * scale,
        way,
        seed: f32::from(mark.x.wrapping_mul(31).wrapping_add(mark.z)).rem_euclid(997.0) / 997.0,
        style: look.style as f32,
        age: 0.0,
        depth: look.depth * scale,
        unused: 0.0,
    };
    Some((Mark { on, scar, vital: hole && mark.style & MARK_VITAL != 0, hole, light: !heavy, order: 0 }, blow))
}

/// Where a ray met a part: how far along it, metres, which part, and the point, the face's normal
/// and the ray's way, in that part's frame.
#[derive(Clone, Copy, Debug)]
struct Met {
    distance: f32,
    on: usize,
    point: [f32; 3],
    normal: [f32; 3],
    way: [f32; 3],
}

/// Where a ray from `from` along the unit `way`, in the model's frame, first meets one of the parts
/// of `surfaces` within `far` metres, each part met in its own frame, the turret's and the gun's as
/// `lay` trains them.
fn first(surfaces: &Surfaces, lay: Trained, from: [f32; 3], way: [f32; 3], far: f32) -> Option<Met> {
    let mut best: Option<Met> = None;
    for (on, surface) in surfaces.parts.iter().enumerate() {
        let Some(surface) = surface else { continue };
        let part = match (on, lay) {
            (HULL, _) => None,
            (TURRET, Some(lay)) => Some(lay.turret),
            (GUN, Some(lay)) => Some(lay.gun),
            _ => continue,
        };
        let unturn = |v: [f32; 3]| part.map_or(v, |part| rotate([-part.turn[0], -part.turn[1], -part.turn[2], part.turn[3]], v));
        let local_from = part.map_or(from, |part| unturn(sub(from, part.offset)));
        let local_way = unturn(way);
        if let Some((t, normal)) = surface.ray(local_from, local_way, far)
            && best.is_none_or(|met| t < met.distance)
        {
            let point = std::array::from_fn(|k| local_from[k] + local_way[k] * t);
            best = Some(Met { distance: t, on, point, normal, way: local_way });
        }
    }
    best
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|k| a[k] - b[k])
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::turret::Moved;
    use shared::protocol::MARK_HOLE;
    use vkengine::arena::Vertex;

    /// A box of half extents `half` about `middle`, as a part's surface.
    fn cube(middle: [f32; 3], half: f32) -> Surface {
        let mut mesh = MeshData::default();
        for (axis, sign) in [(0, 1.0), (0, -1.0), (1, 1.0), (1, -1.0), (2, 1.0), (2, -1.0)] {
            let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
            let first = mesh.vertices.len() as u32;
            for (a, b) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                let mut p = middle;
                p[axis] += sign * half;
                p[u] += a * half;
                p[v] += b * half;
                mesh.vertices.push(Vertex { position: p, normal: [0; 4], colour: [0; 4], extra: [0; 4] });
            }
            mesh.indices.extend([first, first + 1, first + 2, first, first + 2, first + 3]);
        }
        Surface::of(&mesh)
    }

    fn told(style: u8, at: [f32; 3], way: [i8; 3]) -> HullMark {
        let [x, y, z] = at.map(|k| (k * 100.0) as i16);
        HullMark { vehicle: 7, style, x, y, z, dx: way[0], dy: way[1], dz: way[2] }
    }

    #[test]
    fn a_round_marks_the_models_own_surface_where_its_path_meets_it_on_the_part_it_struck() {
        // A hull 1 m about its middle, and a turret on top of it turned half round.
        let surfaces = Surfaces { parts: [Some(cube([0.0, 0.0, 0.0], 1.0)), Some(cube([0.0, 1.5, 0.0], 0.5)), None] };
        let lay = Lay { turret: Moved { turn: shared::quat::about_y(std::f32::consts::PI), offset: [0.0, 0.0, 0.0] }, gun: Moved { turn: shared::quat::NO_TURN, offset: [0.0; 3] }, from: [0.0; 3], along: [0.0, 0.0, -1.0] };
        let mut marks = HullMarks::default();
        // The server's point on its box, 30 cm short of the side, and a shell going in along -x.
        marks.told(&[told(MARK_PIERCED, [1.3, 0.2, 0.1], [-127, 0, 0]), told(MARK_HOLE, [0.4, 1.6, 0.2], [-127, 0, 0])]);
        marks.place(7, 1.0, 0.0, &surfaces, Some(&lay));
        let mut out = Vec::new();
        let hull = marks.scars(7, HULL, 0.0, &mut out);
        assert_eq!(hull.count, 1);
        assert!((out[0].at[0] - 1.0).abs() < 1e-4 && (out[0].at[2] - 0.1).abs() < 1e-4, "on the side at x 1: {:?}", out[0].at);
        assert!((out[0].reach - HOLE.reach * 1.2).abs() < 1e-5, "a shell's hole");
        // The turret's mark is in its own frame: turned half round, its +x face is the world's -x... and
        // the round came in at the world's +x face, which is the turret's -x.
        let turret = marks.scars(7, TURRET, 0.0, &mut out);
        assert_eq!((turret.first, turret.count), (1, 1));
        assert!((out[1].at[0] + 0.5).abs() < 1e-4 && (out[1].at[2] + 0.2).abs() < 1e-4, "{:?}", out[1].at);
        // It smokes from the newest hole, as the turret is trained.
        let vent = marks.vent(7, Some(&lay)).unwrap();
        assert!((vent[0] - 0.5).abs() < 1e-4 && (vent[1] - 1.6).abs() < 1e-4, "{vent:?}");
        // A round whose path meets nothing leaves nothing, and those told of no vehicle drawn are dropped.
        marks.told(&[told(MARK_HOLE, [5.0, 5.0, 5.0], [-127, 0, 0])]);
        marks.place(7, 1.0, 0.0, &surfaces, Some(&lay));
        assert_eq!(marks.scars(7, HULL, 0.0, &mut Vec::new()).count, 1);
    }

    #[test]
    fn bullets_chip_the_paint_without_wiping_out_a_shells_dent_and_a_wreck_put_back_is_clean() {
        let surfaces = Surfaces { parts: [Some(cube([0.0; 3], 1.0)), None, None] };
        let mut marks = HullMarks::default();
        marks.told(&[told(MARK_SCUFF | MARK_HEAVY, [1.2, 0.0, 0.0], [-127, 0, 0])]);
        marks.place(7, 1.0, 0.0, &surfaces, None);
        for k in 0..40 {
            marks.told(&[told(MARK_GLANCE, [1.2, -0.5 + k as f32 * 0.02, 0.3], [-127, 0, 0])]);
            marks.place(7, 1.0, 0.0, &surfaces, None);
        }
        let mut out = Vec::new();
        let scars = marks.scars(7, HULL, 0.0, &mut out);
        assert_eq!(scars.count as usize, LIGHT_MARKS + 1, "the newest chips and the shell's dent");
        assert!(out.iter().any(|scar| scar.style == SCUFF.style as f32 && (scar.reach - SCUFF.reach).abs() < 1e-5));
        // A scar ages, and its vehicle being put back as new takes its marks away.
        marks.advance(2.0, |_| true);
        marks.wrecked(7, true);
        assert_eq!(marks.scars(7, HULL, 0.0, &mut out).count as usize, LIGHT_MARKS + 1);
        marks.wrecked(7, false);
        assert_eq!(marks.scars(7, HULL, 0.0, &mut out).count, 0);
        // One no longer drawn is forgotten.
        marks.told(&[told(MARK_SCUFF | MARK_HEAVY, [1.2, 0.0, 0.0], [-127, 0, 0])]);
        marks.place(7, 1.0, 0.0, &surfaces, None);
        marks.advance(0.1, |id| id != 7);
        assert_eq!(marks.scars(7, HULL, 0.0, &mut out).count, 0);
    }

    #[test]
    fn a_blast_beside_a_vehicle_soots_its_nearest_face_wider_the_nearer_it_was_and_one_too_far_does_not() {
        let surfaces = Surfaces { parts: [Some(cube([0.0, 0.0, 0.0], 1.0)), None, None] };
        let mut marks = HullMarks::default();
        // A shell 1.5 m off the hull's +x side, and another 3 m off its -z end.
        marks.scorch(7, ([2.5, 0.0, 0.0], 4.0), 1.0, 0.0, &surfaces, None);
        marks.scorch(7, ([0.0, 0.0, -4.0], 4.0), 1.0, 0.0, &surfaces, None);
        // A grenade 3 m off, past nine tenths of its 3 m radius.
        marks.scorch(7, ([4.0, 0.0, 0.0], 3.0), 1.0, 0.0, &surfaces, None);
        let mut out = Vec::new();
        let hull = marks.scars(7, HULL, 0.0, &mut out);
        assert_eq!(hull.count, 2);
        let (side, end) = (out[0], out[1]);
        assert!((side.at[0] - 1.0).abs() < 1e-5 && side.at[1].abs() < 1e-5, "on the +x face: {:?}", side.at);
        assert!((end.at[2] + 1.0).abs() < 1e-5, "on the -z face: {:?}", end.at);
        assert_eq!(side.style, SOOT.style as f32);
        assert!(side.reach > end.reach, "the nearer blast's is wider");
        assert_eq!(side.way, [-1.0, 0.0, 0.0], "spread into the face");
        assert_eq!(marks.vent(7, None), None, "soot does not smoke");
    }

    #[test]
    fn a_crash_dent_is_pressed_into_the_side_it_struck_and_none_is_made_in_thin_air() {
        let surfaces = Surfaces { parts: [Some(cube([0.0, 0.0, 0.0], 1.0)), None, None] };
        let mut marks = HullMarks::default();
        // The side's middle, 30 cm off the hull, pressed in along -x.
        marks.dent(7, [1.3, 0.2, 0.0], [-1.0, 0.0, 0.0], 0.9, 0.2, &surfaces);
        marks.dent(7, [5.0, 0.0, 0.0], [-1.0, 0.0, 0.0], 0.9, 0.2, &surfaces);
        let mut out = Vec::new();
        assert_eq!(marks.scars(7, HULL, 0.0, &mut out).count, 1);
        assert!((out[0].at[0] - 1.0).abs() < 1e-5 && (out[0].at[1] - 0.2).abs() < 1e-5, "{:?}", out[0].at);
        assert_eq!((out[0].style, out[0].depth, out[0].reach), (SCAR_DENT as f32, 0.2, 0.9));
        // A door drawn about its hinge wears it about the hinge.
        let mut about = Vec::new();
        marks.scars_about(7, HULL, 0.0, [1.0, 0.0, -0.5], &mut about);
        assert!((about[0].at[2] - 0.5).abs() < 1e-5 && about[0].at[0].abs() < 1e-5);
    }
}