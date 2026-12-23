//! How a soldier's body is swept over the terrain and along the walls of buildings. Most of what moving soldiers costs is this one query,
//! and Parry's own runs its general solver (GJK) on every triangle near: this one first
//! rules out the triangles the body cannot reach, and works out by plain geometry where it meets the
//! face of one, which is how a soldier stands and walks. Only for an edge or a corner is Parry asked.
//! The answers are Parry's, but for a body gliding along flat ground, which Parry now and then stops for nothing.

use rapier3d::parry::query::details::cast_shapes_composite_shape_shape;
use rapier3d::parry::query::{ClosestPoints, Contact, DefaultQueryDispatcher, NonlinearRigidMotion, QueryDispatcher, ShapeCastOptions, ShapeCastStatus, ShapeDistance, ShapeIntersection, Unsupported};
use rapier3d::parry::shape::{HeightField, Triangle};
use rapier3d::prelude::*;

/// Past this many cells a sweep is left to Parry, which follows the way cell by cell.
const MOST_CELLS: isize = 64;
/// How near two times of impact are the same, metres of the way: a neighbouring triangle in the same plane
/// is no nearer than the one already met.
const SAME: f32 = 1e-5;
/// How clear of a triangle's side the body must pass for it to be ruled out, metres.
const CLEAR: f32 = 1e-4;

/// Parry's queries, with this file's for a ball or a capsule swept over a heightfield or along a mesh.
pub(crate) struct Sweep;

/// A ball, or a capsule: everything within `radius` of the line between `ends`.
struct Round {
    ends: [Vector; 2],
    radius: f32,
}

impl Round {
    /// `shape` at `pose`, if it is one.
    fn of(pose: &Pose, shape: &dyn Shape) -> Option<Self> {
        if let Some(ball) = shape.as_ball() {
            return Some(Self { ends: [pose.translation; 2], radius: ball.radius });
        }
        shape.as_capsule().map(|capsule| Self { ends: [capsule.segment.a, capsule.segment.b].map(|end| pose.transform_point(end)), radius: capsule.radius })
    }
}

/// How a swept body meets one triangle.
enum Met {
    /// Not within the way it goes, or it is on its way off it.
    Not,
    /// On its face.
    Face(ShapeCastHit),
    /// Perhaps, on an edge or a corner.
    Perhaps,
}

/// How `round`, `shape` at `pose`, going along `way` for no longer than `within`, meets `triangle`.
fn meet(triangle: &Triangle, round: &Round, pose: &Pose, way: Vector, within: f32, target: f32) -> Met {
    let corners = [triangle.a, triangle.b, triangle.c];
    let reach = round.radius + target;
    let cross = (corners[1] - corners[0]).cross(corners[2] - corners[0]);
    let Some(normal) = cross.try_normalize() else { return Met::Perhaps };
    // The side of it the body is on.
    let normal = if normal.dot((round.ends[0] + round.ends[1]) * 0.5 - corners[0]) < 0.0 { -normal } else { normal };
    let over = round.ends.map(|end| normal.dot(end - corners[0]));
    let (low, height) = if over[0] <= over[1] { (round.ends[0], over[0]) } else { (round.ends[1], over[1]) };
    if height > 0.0 {
        let (gap, closing) = (height - reach, -normal.dot(way));
        if gap > 0.0 && gap - closing * within >= -SAME {
            return Met::Not;
        }
        let time = if gap > 0.0 { gap / closing } else { 0.0 };
        // The point of the face under the end nearest it, as they meet.
        let foot = low + way * time - normal * (height - closing * time);
        if holds(&corners, normal, foot) {
            if closing <= 0.0 {
                return Met::Not;
            }
            let status = if gap < 0.0 { ShapeCastStatus::PenetratingOrWithinTargetDist } else { ShapeCastStatus::Converged };
            return Met::Face(ShapeCastHit {
                time_of_impact: time,
                witness1: foot,
                witness2: pose.inverse_transform_point(low - normal * round.radius),
                normal1: normal,
                normal2: pose.rotation.inverse() * -normal,
                status,
                subshape1: 0,
                subshape2: 0,
            });
        }
    }
    // Past one of its sides, seen from above, all the way.
    for (n, &from) in corners.iter().enumerate() {
        let (to, other) = (corners[(n + 1) % 3], corners[(n + 2) % 3]);
        let (x, z) = (to.z - from.z, from.x - to.x);
        let length = x.hypot(z);
        if length < 1e-6 {
            continue;
        }
        let sign = if x * (other.x - from.x) + z * (other.z - from.z) > 0.0 { -1.0 } else { 1.0 };
        let (x, z) = (x * sign / length, z * sign / length);
        let off = round.ends.map(|end| x * (end.x - from.x) + z * (end.z - from.z));
        let gap = off[0].min(off[1]) - reach;
        if gap > CLEAR && gap + (x * way.x + z * way.z) * within > CLEAR {
            return Met::Not;
        }
    }
    Met::Perhaps
}

/// Whether `point`, in the plane of the triangle with these `corners` and `normal`, is inside it.
fn holds(corners: &[Vector; 3], normal: Vector, point: Vector) -> bool {
    let side = |n: usize| normal.dot((corners[(n + 1) % 3] - corners[n]).cross(point - corners[n]));
    let sides = [side(0), side(1), side(2)];
    sides.iter().all(|&side| side >= 0.0) || sides.iter().all(|&side| side <= 0.0)
}

/// The first of `ground` that `shape` at `pose` meets going along `way`; `None` if that is further than is
/// worth looking for here.
fn over_ground(ground: &HeightField, pose: &Pose, way: Vector, shape: &dyn Shape, round: &Round, options: ShapeCastOptions) -> Option<Option<ShapeCastHit>> {
    let reach = Vector::splat(round.radius + options.target_distance);
    let gone = way * options.max_time_of_impact;
    let (low, high) = (round.ends[0].min(round.ends[1]), round.ends[0].max(round.ends[1]));
    let (low, high) = (low.min(low + gone) - reach, high.max(high + gone) + reach);
    let (rows, columns) = ground.num_cells_ij();
    let (x0, z0) = (ground.x_at(0), ground.z_at(0));
    let (width, depth) = (ground.x_at(1) - x0, ground.z_at(1) - z0);
    let cells = |from: f32, to: f32, start: f32, size: f32, count: usize| (((from - start) / size).floor().max(0.0) as isize, ((to - start) / size).floor().min(count as f32 - 1.0) as isize);
    let (j0, j1) = cells(low.x, high.x, x0, width, columns);
    let (i0, i1) = cells(low.z, high.z, z0, depth, rows);
    if i1 < i0 || j1 < j0 {
        return Some(None);
    }
    if (i1 - i0 + 1).saturating_mul(j1 - j0 + 1) > MOST_CELLS {
        return None;
    }
    // The cell under its middle first, as what it stands on rules out most of the others.
    let middle = (round.ends[0] + round.ends[1]) * 0.5;
    let under = ((((middle.z - z0) / depth) as isize).clamp(i0, i1), (((middle.x - x0) / width) as isize).clamp(j0, j1));
    let others = (i0..=i1).flat_map(|i| (j0..=j1).map(move |j| (i, j))).filter(|&cell| cell != under);
    let heights = ground.heights();
    let mut first: Option<ShapeCastHit> = None;
    for (i, j) in std::iter::once(under).chain(others) {
        let (i, j) = (i as usize, j as usize);
        let corners = [heights[(i, j)], heights[(i + 1, j)], heights[(i, j + 1)], heights[(i + 1, j + 1)]].map(|height| height * ground.scale().y);
        if corners.iter().all(|&height| height < low.y) || corners.iter().all(|&height| height > high.y) {
            continue;
        }
        let (left, right) = ground.triangles_at(i, j);
        for triangle in [left, right].into_iter().flatten() {
            let within = first.map_or(options.max_time_of_impact, |hit| hit.time_of_impact);
            let hit = match meet(&triangle, round, pose, way, within, options.target_distance) {
                Met::Not => None,
                Met::Face(hit) => Some(hit),
                Met::Perhaps => DefaultQueryDispatcher.cast_shapes(pose, way, &triangle, shape, options).ok().flatten(),
            };
            if let Some(hit) = hit.filter(|hit| first.is_none_or(|first| hit.time_of_impact < first.time_of_impact)) {
                first = Some(hit);
                if hit.time_of_impact <= 0.0 {
                    return Some(first);
                }
            }
        }
    }
    Some(first)
}

impl QueryDispatcher for Sweep {
    fn cast_shapes(&self, pos12: &Pose, local_vel12: Vector, g1: &dyn Shape, g2: &dyn Shape, options: ShapeCastOptions) -> Result<Option<ShapeCastHit>, Unsupported> {
        // The controller's sweeps go on past what they start against; one that stops there is another question.
        if let (Some(ground), Some(round), false) = (g1.as_heightfield(), Round::of(pos12, g2), options.stop_at_penetration)
            && let Some(first) = over_ground(ground, pos12, local_vel12, g2, &round, options)
        {
            return Ok(first);
        }
        if let (Some(triangle), Some(round), false) = (g1.as_triangle(), Round::of(pos12, g2), options.stop_at_penetration) {
            match meet(triangle, &round, pos12, local_vel12, options.max_time_of_impact, options.target_distance) {
                Met::Not => return Ok(None),
                Met::Face(hit) => return Ok(Some(hit)),
                Met::Perhaps => {}
            }
        }
        // The walls of a building, a triangle at a time, each to come back here.
        if let Some(walls) = g1.as_trimesh() {
            return Ok(cast_shapes_composite_shape_shape(self, pos12, local_vel12, walls, g2, options));
        }
        DefaultQueryDispatcher.cast_shapes(pos12, local_vel12, g1, g2, options)
    }

    fn intersection_test(&self, pos12: &Pose, g1: &dyn Shape, g2: &dyn Shape) -> Result<ShapeIntersection, Unsupported> {
        DefaultQueryDispatcher.intersection_test(pos12, g1, g2)
    }

    fn distance(&self, pos12: &Pose, g1: &dyn Shape, g2: &dyn Shape) -> Result<ShapeDistance, Unsupported> {
        DefaultQueryDispatcher.distance(pos12, g1, g2)
    }

    fn contact(&self, pos12: &Pose, g1: &dyn Shape, g2: &dyn Shape, prediction: f32) -> Result<Option<Contact>, Unsupported> {
        DefaultQueryDispatcher.contact(pos12, g1, g2, prediction)
    }

    fn closest_points(&self, pos12: &Pose, g1: &dyn Shape, g2: &dyn Shape, max_dist: f32) -> Result<ClosestPoints, Unsupported> {
        DefaultQueryDispatcher.closest_points(pos12, g1, g2, max_dist)
    }

    fn cast_shapes_nonlinear(&self, motion1: &NonlinearRigidMotion, g1: &dyn Shape, motion2: &NonlinearRigidMotion, g2: &dyn Shape, start_time: f32, end_time: f32, stop_at_penetration: bool) -> Result<Option<ShapeCastHit>, Unsupported> {
        DefaultQueryDispatcher.cast_shapes_nonlinear(motion1, g1, motion2, g2, start_time, end_time, stop_at_penetration)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rapier3d::parry::bounding_volume::BoundingVolume;
    use rapier3d::parry::utils::Array2;
    use shared::consts::{CAPSULE_HALF_HEIGHT, CAPSULE_RADIUS, CONTROLLER_OFFSET, PRONE_RADIUS};

    /// How far `shape` at `pose` is from the nearest of `triangles`, metres, up to half a metre; less than nothing inside it.
    fn apart(triangles: &[Triangle], shape: &dyn Shape, pose: &Pose) -> f32 {
        let near = shape.compute_aabb(pose).loosened(0.5);
        let gap = |triangle: &Triangle| DefaultQueryDispatcher.contact(pose, triangle, shape, 1.0).unwrap().map_or(0.5, |contact| contact.dist);
        triangles.iter().filter(|triangle| triangle.local_aabb().intersects(&near)).map(gap).fold(0.5, f32::min)
    }

    /// Sweeps a standing and a lying body over `surface`, made of `triangles`, from 1,500 places `random` picks,
    /// their feet as far over it as the ground, or up to `high` metres up. How many of them met it.
    fn sweep_over(surface: &dyn Shape, triangles: &[Triangle], high: Option<f32>, random: &mut impl FnMut(f32, f32) -> f32) -> usize {
        let bodies = [(SharedShape::capsule_y(CAPSULE_HALF_HEIGHT, CAPSULE_RADIUS), CAPSULE_HALF_HEIGHT + CAPSULE_RADIUS), (SharedShape::ball(PRONE_RADIUS), PRONE_RADIUS)];
        let mut met = 0;
        for n in 0..1_500 {
            let (shape, tall) = &bodies[n % 2];
            // Over its edge too.
            let (x, z) = (random(-8.5, 8.5), random(-8.5, 8.5));
            let feet = high.map_or_else(
                || surface.cast_local_ray(&Ray::new(Vector::new(x, 10.0, z), -Vector::Y), 100.0, true).map_or(0.0, |down| 10.0 - down),
                |high| random(-0.5, high),
            );
            let pose = Pose::from_translation(Vector::new(x, feet + tall + if n % 5 < 2 { CONTROLLER_OFFSET } else { random(-0.05, 0.3) }, z));
            let turn = random(0.0, std::f32::consts::TAU);
            let way = [-Vector::Y, Vector::new(turn.cos(), 0.0, turn.sin()), Vector::new(turn.cos(), random(-1.0, 1.0), turn.sin()).normalize()][n % 3];
            let options = ShapeCastOptions { max_time_of_impact: random(0.0, 0.6), target_distance: CONTROLLER_OFFSET, stop_at_penetration: false, compute_impact_geometry_on_penetration: true };
            let ours = Sweep.cast_shapes(&pose, way, surface, &**shape, options).unwrap();
            let parrys = DefaultQueryDispatcher.cast_shapes(&pose, way, surface, &**shape, options).unwrap();
            met += usize::from(ours.is_some());
            let case = format!("from {pose:?} along {way:?} for {}: {ours:?}, and Parry {parrys:?}", options.max_time_of_impact);
            let time = |hit: Option<ShapeCastHit>| hit.map_or(options.max_time_of_impact, |hit| hit.time_of_impact);
            let at = |time: f32| apart(triangles, &**shape, &(Pose::from_translation(way * time) * pose));
            let same = (time(ours) - time(parrys)).abs() < 3e-3;
            assert!(ours.is_none() || same || at(time(ours)) < CONTROLLER_OFFSET + 1e-3, "stopped short, {case}");
            // Nor did it come nearer on the way, unless it began deep in it, where Parry lets it too.
            let nearest = (0..=20).map(|n| at(time(ours) * n as f32 / 20.0)).fold(f32::MAX, f32::min);
            assert!(nearest > at(0.0).min(CONTROLLER_OFFSET) - 1e-3 || same, "went {nearest} m near, {case}");
        }
        met
    }

    /// Numbers between two others, the same ones every run.
    fn dice() -> impl FnMut(f32, f32) -> f32 {
        let mut seed = 12345u32;
        move |least, most| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            least + (most - least) * (seed >> 8) as f32 / (1u32 << 24) as f32
        }
    }

    #[test]
    fn a_body_swept_over_the_ground_stops_where_it_meets_it_and_nowhere_short_of_it() {
        const SIDE: usize = 17;
        let mut random = dice();
        let mut met = 0;
        for rough in [0.0, 0.05, 0.4, 1.5] {
            let heights = (0..SIDE * SIDE).map(|_| random(-rough, rough)).collect();
            let ground = HeightField::new(Array2::new(SIDE, SIDE, heights), Vector::new(16.0, 1.0, 16.0));
            met += sweep_over(&ground, &ground.triangles().collect::<Vec<_>>(), None, &mut random);
        }
        assert!(met > 2_000, "{met}");
    }

    #[test]
    fn a_body_swept_along_walls_and_under_floors_stops_where_it_meets_them_and_nowhere_short_of_them() {
        let mut random = dice();
        let (mut vertices, mut triangles) = (Vec::new(), Vec::new());
        // Sheets with no thickness, as a building's walls are: upright ones turned every way, and slanting ones over them.
        for n in 0..60 {
            let (x, z, turn) = (random(-8.0, 8.0), random(-8.0, 8.0), random(0.0, std::f32::consts::TAU));
            let along = Vector::new(turn.cos(), 0.0, turn.sin()) * random(0.2, 3.0);
            let up = if n % 3 == 0 { Vector::new(-turn.sin() * 2.0, random(-0.5, 0.5), turn.cos() * 2.0) } else { Vector::Y * random(0.3, 3.0) };
            let (from, first) = (Vector::new(x, if n % 3 == 0 { random(0.0, 3.0) } else { 0.0 }, z), vertices.len() as u32);
            vertices.extend([from, from + along, from + along + up, from + up]);
            triangles.extend([[first, first + 1, first + 2], [first, first + 2, first + 3]]);
        }
        let walls = TriMesh::new(vertices, triangles).unwrap();
        let met = (0..4).map(|_| sweep_over(&walls, &walls.triangles().collect::<Vec<_>>(), Some(3.0), &mut random)).sum::<usize>();
        assert!(met > 500, "{met}");
    }
}
