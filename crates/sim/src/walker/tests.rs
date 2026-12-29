use super::*;
use rapier3d::control::{CharacterAutostep, CharacterLength, KinematicCharacterController};
use rapier3d::parry::utils::Array2;
use shared::consts::*;

/// Rapier's controller set up as `walker`.
fn rapiers(walker: &Walker) -> KinematicCharacterController {
    KinematicCharacterController {
        offset: CharacterLength::Absolute(CONTROLLER_OFFSET),
        autostep: Some(CharacterAutostep { max_height: CharacterLength::Absolute(walker.step), min_width: CharacterLength::Absolute(walker.room), include_dynamic_bodies: false }),
        max_slope_climb_angle: walker.climbs,
        min_slope_slide_angle: walker.climbs,
        snap_to_ground: walker.snap.map(CharacterLength::Absolute),
        ..Default::default()
    }
}

/// Rolling ground, a house of thin walls with a floor and stairs, trunks, and boxes, some of them pushed about by the physics and
/// one moved by the game.
fn country(random: &mut impl FnMut(f32, f32) -> f32) -> (RigidBodySet, ColliderSet) {
    const SIDE: usize = 33;
    let (mut bodies, mut colliders) = (RigidBodySet::new(), ColliderSet::new());
    // Half of it flat, as the ground under a town is.
    let heights = (0..SIDE * SIDE).map(|n| if n % SIDE < SIDE / 2 { 0.0 } else { random(-0.6, 0.6) }).collect();
    colliders.insert(ColliderBuilder::heightfield(Array2::new(SIDE, SIDE, heights), Vector::new(64.0, 1.0, 64.0)));
    let (mut vertices, mut triangles) = (Vec::new(), Vec::new());
    let mut sheet = |corners: [[f32; 3]; 4]| {
        let first = vertices.len() as u32;
        vertices.extend(corners.map(Vector::from));
        triangles.extend([[first, first + 1, first + 2], [first, first + 2, first + 3]]);
    };
    for n in 0..24 {
        let (x, z, turn) = (random(-30.0, 30.0), random(-30.0, 30.0), random(0.0, std::f32::consts::TAU));
        let (dx, dz) = (turn.cos() * 3.0, turn.sin() * 3.0);
        match n % 3 {
            0 => sheet([[x, -1.0, z], [x + dx, -1.0, z + dz], [x + dx, 3.0, z + dz], [x, 3.0, z]]),
            1 => sheet([[x, 0.3, z], [x + dx, 0.3, z + dz], [x + dx - dz, 0.3, z + dz + dx], [x - dz, 0.3, z + dx]]),
            // A flight of stairs.
            _ => for step in 0..5 {
                let (low, far) = (step as f32 * 0.2, step as f32 * 0.1);
                let at = |along: f32, up: f32, aside: f32| [x + dx * along - dz * aside, up, z + dz * along + dx * aside];
                sheet([at(far, low, 0.0), at(far, low, 0.5), at(far, low + 0.2, 0.5), at(far, low + 0.2, 0.0)]);
                sheet([at(far, low + 0.2, 0.0), at(far, low + 0.2, 0.5), at(far + 0.1, low + 0.2, 0.5), at(far + 0.1, low + 0.2, 0.0)]);
            },
        }
    }
    colliders.insert(ColliderBuilder::trimesh(vertices, triangles).unwrap());
    for n in 0..30 {
        let at = Vector::new(random(-30.0, 30.0), random(0.0, 0.8), random(-30.0, 30.0));
        let body = match n % 3 {
            0 => {
                colliders.insert(ColliderBuilder::capsule_y(2.0, 0.2).translation(at));
                continue;
            }
            1 => RigidBodyBuilder::dynamic().translation(at),
            _ => RigidBodyBuilder::kinematic_position_based().translation(at),
        };
        let body = bodies.insert(body.rotation(Vector::new(0.0, random(0.0, 3.0), 0.0)));
        colliders.insert_with_parent(ColliderBuilder::cuboid(1.2, 0.5, 2.0), body, &mut bodies);
        if n % 3 == 2 {
            bodies[body].set_next_kinematic_translation(at + Vector::new(random(-0.1, 0.1), 0.0, random(-0.1, 0.1)));
        }
    }
    (bodies, colliders)
}

#[test]
fn a_body_goes_as_rapiers_controller_takes_it() {
    let mut seed = 4711u32;
    let mut random = move |least: f32, most: f32| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        least + (most - least) * (seed >> 8) as f32 / (1u32 << 24) as f32
    };
    let (mut steps, mut other, mut footing) = (0, 0, 0);
    for _ in 0..12 {
        let (mut bodies, mut colliders) = country(&mut random);
        let mut world = (PhysicsPipeline::new(), IslandManager::new(), DefaultBroadPhase::new(), NarrowPhase::new());
        let still = IntegrationParameters { dt: TICK_DT, ..Default::default() };
        let (pipeline, islands, broad, narrow) = (&mut world.0, &mut world.1, &mut world.2, &mut world.3);
        pipeline.step(Vector::ZERO, &still, islands, broad, narrow, &mut bodies, &mut colliders, &mut ImpulseJointSet::new(), &mut MultibodyJointSet::new(), &mut SoftBodySet::new(), &mut CCDSolver::new(), &(), &());
        let queries = broad.as_query_pipeline(&Sweep, &bodies, &colliders, QueryFilter::default());
        for n in 0..40 {
            let shape = if n % 4 == 3 { SharedShape::ball(PRONE_RADIUS) } else { SharedShape::capsule_y(CAPSULE_HALF_HEIGHT, CAPSULE_RADIUS) };
            let (turn, speed) = (random(0.0, std::f32::consts::TAU), random(0.0, 0.14));
            let mut at = Vector::new(random(-28.0, 28.0), random(1.0, 4.0), random(-28.0, 28.0));
            let (mut stands, mut falls) = (false, 0.0);
            for tick in 0..90 {
                falls = if stands { -GRAVITY * TICK_DT } else { falls - GRAVITY * TICK_DT };
                let turn = turn + (tick / 30) as f32;
                // Now and then they stand still, where what moves may push them.
                let speed = if tick % 30 > 24 { 0.0 } else { speed };
                let way = Vector::new(turn.cos() * speed, falls * TICK_DT, turn.sin() * speed);
                let (level, down) = (Vector::new(way.x, 0.0, way.z), Vector::new(0.0, way.y, 0.0));
                let walker = if stands { crate::SNAPPING } else { crate::WALKER };
                let theirs = rapiers(&walker).move_shape(TICK_DT, &queries, &*shape, &Pose::from_translation(at), level, |_| {}).translation;
                let then = rapiers(&crate::WALKER).move_shape(TICK_DT, &queries, &*shape, &Pose::from_translation(at + theirs), down, |_| {});
                let around = Around::new(&queries, &*shape, at, walker.reach(way, 1.7), CONTROLLER_OFFSET);
                let ours = walker.go(&around, at, level, TICK_DT);
                let fall = crate::WALKER.go(&around, at + ours, down, TICK_DT);
                let end = at + ours + fall;
                steps += 1;
                let apart = end.distance(at + theirs + then.translation);
                other += usize::from(apart > 5e-3);
                stands = around.stands(end);
                footing += usize::from(apart < 1e-4 && stands != then.grounded);
                at = end;
            }
        }
    }
    println!("{other} and {footing} of {steps}");
    assert!(other * 200 < steps, "{other} of {steps} steps came out elsewhere");
    assert!(footing * 1_000 < steps, "{footing} of {steps} times they do not agree on whether it stands");
}
