//! Everyone and everything else in the game as it is drawn: each entity a little behind the newest
//! snapshot, as `entities::EntityStore::sample` blends it between the two snapshots round that moment
//! for both clients (NETWORKING.md, "Interpolation"), read as the Quest draws it.

use crate::entities::{EntityStore, Sampled};
use crate::titan::Limbs;
use shared::consts::{BULLET_GRAVITY_SCALE, BULLET_SPEED, GRAVITY, KIND_SUBMARINE, KIND_TITAN, TICK_RATE, TITAN_EYE};
use shared::quant::from_mrad;
use shared::quat::{about_y, rotate, times};
use shared::protocol::is_drone;
use shared::replicated::{Bend, Heading, Orientation, Pintle, Place, Replicated, Turret};
use shared::mounts::{Aim, Fire, Muzzle, Show};
use shared::vehicles::submarine::{SUB_HATCH, SUB_MAST_HEIGHT, SUB_SAIL_Z};
use shared::vehicles::{seat_head, vehicle_def};

/// One entity to draw.
#[derive(Clone, Copy)]
pub struct Shown<'a> {
    pub id: u32,
    /// `KIND_*`: which model it is.
    pub kind: u8,
    /// Where it is, metres: a soldier's capsule centre, a vehicle's chassis centre.
    pub position: [f64; 3],
    /// How it is turned, a unit quaternion x, y, z, w: a vehicle's chassis, or a soldier's heading
    /// about +y.
    pub orientation: [f32; 4],
    /// How fast it moves over the ground between the two snapshots, x and z, m/s: what a soldier's
    /// stride keeps pace with. Still outside them.
    pub velocity: [f32; 2],
    /// What the snapshot nearer the moment drawn says of it: what does not blend (its kind, flags,
    /// seat, health and so on).
    pub entity: &'a Replicated,
    /// It as the store drew it, for what is blended besides its place (its turret, a Titan's limbs).
    drawn: Sampled<'a>,
}

/// Where a sampled entity is drawn, metres, if it has a place.
fn position(drawn: &Sampled) -> Option<[f64; 3]> {
    drawn.component::<Place>().map(|place| [place[0], place[1], place[2]])
}

/// The entities to draw as the store's last `sample` drew them, all but `own`: those with a place and
/// a kind that are not riding in something, a shot in flight or a thing lying to be picked up.
pub fn shown(store: &EntityStore, own: Option<u32>) -> Vec<Shown<'_>> {
    store.sampled().filter_map(|drawn| shown_one(drawn).filter(|shown| Some(shown.id) != own)).collect()
}

/// Entity `drawn` to draw, if it is one `shown` lists.
fn shown_one(drawn: Sampled<'_>) -> Option<Shown<'_>> {
    let entity = drawn.entity;
    let (Some(position), Some(kind)) = (position(&drawn), entity.kind.as_ref()) else { return None };
    if entity.seated.is_some() || entity.projectile.is_some() || entity.pickup.is_some() {
        return None;
    }
    let orientation = match drawn.component::<Orientation>() {
        Some(q) => [q[0], q[1], q[2], q[3]].map(|c| c as f32),
        None => about_y(drawn.field::<Heading>("yaw").unwrap_or(0.0) as f32),
    };
    let velocity = drawn.velocity.map_or([0.0; 2], |[x, _, z]| [x as f32, z as f32]);
    Some(Shown { id: drawn.id, kind: kind.kind, position, orientation, velocity, entity, drawn })
}

impl Shown<'_> {
    /// How its turret is trained, radians (yaw to the left of its hull, pitch up), blended between
    /// the two snapshots round the moment drawn the short way round; level and ahead without one.
    pub fn turret(&self) -> (f32, f32) {
        let (yaw, pitch) = (self.drawn.field::<Turret>("yaw"), self.drawn.field::<Turret>("pitch"));
        (yaw.unwrap_or(0.0) as f32, pitch.unwrap_or(0.0) as f32)
    }

    /// How its roof gun is trained on what it sits on, radians, blended as `turret` is.
    pub fn pintle(&self) -> (f32, f32) {
        let (yaw, pitch) = (self.drawn.field::<Pintle>("yaw"), self.drawn.field::<Pintle>("pitch"));
        (yaw.unwrap_or(0.0) as f32, pitch.unwrap_or(0.0) as f32)
    }

    /// How the rear car of a vehicle built of two is turned against its front one, a unit quaternion,
    /// blended between the two snapshots round the moment drawn; `None` for one that is all one body.
    pub fn bend(&self) -> Option<[f32; 4]> {
        self.drawn.component::<Bend>().map(|q| [q[0], q[1], q[2], q[3]].map(|c| c as f32))
    }

    /// A Titan's limbs, blended between the two snapshots round the moment drawn, the stepping foot's
    /// lift with them; nothing for one the server has said nothing of them for (`Sampled::limbs`).
    pub fn limbs(&self) -> Option<Limbs> {
        self.drawn.limbs()
    }
}

/// Where the middle of the rear car of a vehicle of `kind` built of two is, metres, and how it is
/// turned, the vehicle drawn at `position` turned by `orientation` and bent by `bend`: `None` for one
/// that is all one body.
pub fn rear_of(kind: u8, position: [f64; 3], orientation: [f32; 4], bend: Option<[f32; 4]>) -> Option<([f64; 3], [f32; 4])> {
    let (rear, bend) = vehicle_def(kind).spec.rear.as_ref().zip(bend)?;
    let at = rotate(orientation, rear.bent(bend, rear.at));
    Some((std::array::from_fn(|k| position[k] + f64::from(at[k])), times(orientation, bend)))
}

/// The hull frame that carries `local`, a point in it with the vehicle straight: where its origin is, metres,
/// and how it is turned. That of a vehicle of `kind` drawn at `position` turned by `orientation` and
/// bent by `bend`, but for a point behind the joint of one built of two, which its rear car carries.
pub fn carrier(kind: u8, position: [f64; 3], orientation: [f32; 4], bend: Option<[f32; 4]>, local: [f32; 3]) -> ([f64; 3], [f32; 4]) {
    let Some(rear) = vehicle_def(kind).spec.rear.filter(|rear| local[2] > rear.joint[2]) else { return (position, orientation) };
    let Some((middle, turn)) = rear_of(kind, position, orientation, bend) else { return (position, orientation) };
    let at = rotate(turn, rear.at);
    (std::array::from_fn(|k| middle[k] - f64::from(at[k])), turn)
}

/// Someone else riding in a vehicle, with no place of their own: whoever is in seat `seat` of
/// `vehicle`, of `kind` (a soldier's or an ape's), holding `held` (`ITEM_*`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rider {
    pub id: u32,
    pub kind: u8,
    pub vehicle: u32,
    pub seat: u8,
    pub held: u8,
    /// Where they look, radians about +y (none said: the way the vehicle heads), and up.
    pub yaw: Option<f32>,
    pub pitch: f32,
    /// How far through getting in or out by their seat's door, 0 to 1; 0 sitting still.
    pub step: f32,
    /// The limbs their body has lost (`LIMB_*`).
    pub limbs: u8,
    /// Their last hit as `struck` replicates it: its count, the part (`PART_*`), how much it took and
    /// from where, radians.
    pub struck: Option<(f64, u8, f64, f64)>,
}

/// Everyone but `own` who rides in something as the store's last `sample` drew them, as the snapshot
/// nearer the moment drawn has them: they are drawn in the seat of the vehicle as it is drawn.
pub fn riders(store: &EntityStore, own: Option<u32>) -> Vec<Rider> {
    store
        .sampled()
        .filter(|drawn| Some(drawn.id) != own && drawn.entity.place.is_none())
        .filter_map(|drawn| {
            let entity = drawn.entity;
            let seated = entity.seated.as_ref()?;
            Some(Rider {
                id: drawn.id,
                kind: entity.kind.as_ref()?.kind,
                vehicle: seated.vehicle,
                seat: seated.seat,
                held: entity.flags.as_ref().map_or(0, |flags| flags.held),
                yaw: entity.heading.as_ref().map(|heading| from_mrad(heading.yaw)),
                pitch: entity.look.as_ref().map_or(0.0, |look| from_mrad(look.pitch)),
                step: f32::from(seated.step) / 255.0,
                limbs: entity.limbs.as_ref().map_or(0, |limbs| limbs.lost),
                struck: entity.struck.as_ref().map(|struck| (f64::from(struck.count), struck.part, f64::from(struck.amount), f64::from(from_mrad(struck.yaw)))),
            })
        })
        .collect()
}

/// Where our own soldier sits, while they ride in something.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seat {
    /// The vehicle's entity and its `KIND_*`.
    pub vehicle: u32,
    pub kind: u8,
    /// Which of its seats; seat 0 drives.
    pub seat: u8,
    /// Where the seat puts its occupant's head in the world, metres. A sealed crew's heads are
    /// not given (`seat_head`): theirs is `SEALED_HEAD` over the turret's pivot, or over the
    /// middle of a hull without a turret, but for a submarine's (`conning`).
    pub head: [f64; 3],
    /// The way the hull heads, radians about +y: 0 faces -z and it grows to the left.
    pub heading: f32,
    /// How the hull is turned, a unit quaternion (x, y, z, w): its heading, and how it leans and
    /// pitches on the ground under it.
    pub orientation: [f32; 4],
}

/// How far over the middle of its hull the head of someone sealed in a vehicle is taken to be,
/// metres, or over the pivot of its turret where it has one: out of the roof, by the gun's sight.
pub const SEALED_HEAD: f32 = 1.0;

/// How far over the top of a submarine's sail its captain's head is, metres: they stand in its
/// hatch (`SUB_HATCH`), on the bridge, and go under with it when it dives.
pub const BRIDGE_HEAD: f32 = 0.5;

/// How far over the head of a submarine's periscope its officer's eye is, metres, clear of its own
/// lens: the browser's `PERISCOPE_EYE_UP` in `cameras.ts`.
pub const PERISCOPE_EYE_UP: f32 = 0.15;

/// Where in its hull a submarine's crew in seat `seat` look out from, metres: its captain (seat 0)
/// from its bridge, its weapons officer through the periscope's head.
pub fn conning(seat: u8) -> [f32; 3] {
    match seat {
        0 => [SUB_HATCH[0], SUB_HATCH[1] + BRIDGE_HEAD, SUB_HATCH[2]],
        _ => [0.0, SUB_MAST_HEIGHT + PERISCOPE_EYE_UP, SUB_SAIL_Z],
    }
}

/// How far ahead of `TITAN_EYE` a Titan's pilot looks out from, metres: out of the visor, clear of
/// the head's own plates.
pub const COCKPIT_AHEAD: f32 = 0.7;

/// A gun a kind's crew trains by looking: a turret (`Aim::Turret`), a gun on a mount (`Aim::Mount`,
/// an RG-32's, a helicopter's chin gun), a mortar's tube (`Aim::Lob`), a launcher's
/// pack (`Aim::Launcher`) or a roof gun.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Trained {
    /// The seat that aims and fires it, and the seat that does while that one is empty.
    pub seat: usize,
    pub stand_in: Option<usize>,
    /// The point in the hull's frame it turns about, metres: its sight's eye is `SIGHT_EYE_UP`
    /// over this.
    pub pivot: [f32; 3],
    /// How fast its round leaves, m/s, and how hard it falls, m/s², for one that flies an arc; a
    /// rocket or a beam goes straight.
    pub arc: Option<(f32, f32)>,
    /// Whether it is laid from a sight over its pivot (a stabilised turret's, whose crew is inside),
    /// not from its gunner's own eye.
    pub sighted: bool,
}

/// How fast a round of `fire` leaves, m/s, and how hard it falls, m/s², if it flies an arc.
fn arc(fire: Fire) -> Option<(f32, f32)> {
    match fire {
        Fire::Shell { speed, .. } => Some((speed, GRAVITY)),
        Fire::Bullet { .. } => Some((BULLET_SPEED, GRAVITY * BULLET_GRAVITY_SCALE)),
        _ => None,
    }
}

/// The gun of a `kind` that the `turret` component shows trained, if it is one its crew trains by
/// looking.
pub fn trained(kind: u8) -> Option<Trained> {
    vehicle_def(kind).mounts.iter().filter(|mount| mount.show == Show::Turret).find_map(|mount| match (mount.aim, mount.muzzle) {
        (Aim::Turret { .. } | Aim::Mount { .. } | Aim::Lob { .. }, Muzzle::One(pivot) | Muzzle::Twin { pivot, .. } | Muzzle::Arm { pivot, .. }) => {
            Some(Trained { seat: mount.seat, stand_in: mount.stand_in, pivot, arc: arc(mount.fire), sighted: matches!(mount.aim, Aim::Turret { .. }) })
        }
        (Aim::Launcher { .. }, Muzzle::Pack { ring, .. }) => Some(Trained { seat: mount.seat, stand_in: mount.stand_in, pivot: ring, arc: None, sighted: false }),
        _ => None,
    })
}

/// The roof gun of a `kind` that has one (`Show::Pintle`), trained by looking from its seat: its
/// pivot is the ring it goes round on, a turret's or, on a Stridsbåt 90, its cradle on the hull.
pub fn roof_gun(kind: u8) -> Option<Trained> {
    vehicle_def(kind).mounts.iter().find(|mount| mount.show == Show::Pintle).map(|mount| {
        let pivot = match mount.muzzle {
            Muzzle::Pintle { ring, .. } => ring,
            Muzzle::One(pivot) | Muzzle::Twin { pivot, .. } | Muzzle::Arm { pivot, .. } => pivot,
            _ => [0.0; 3],
        };
        Trained { seat: mount.seat, stand_in: mount.stand_in, pivot, arc: arc(mount.fire), sighted: false }
    })
}

/// The seat `own` rides in as the store's last `sample` drew them, with the vehicle where `shown`
/// draws it, so that whoever looks out from the seat moves with the hull they see. `driven` is the
/// vehicle they drive as their own prediction has it (its id, its chassis centre and its turn), which
/// is then where that hull is. Nothing while on foot, or while the vehicle is not drawn.
pub fn seat(store: &EntityStore, own: Option<u32>, driven: Option<(u32, [f32; 3], [f32; 4])>) -> Option<Seat> {
    let seated = store.sampled_one(own?)?.entity.seated.as_ref()?;
    let mut hull = store.sampled_one(seated.vehicle).and_then(shown_one)?;
    if let Some((_, position, orientation)) = driven.filter(|(id, ..)| *id == hull.id) {
        hull.position = position.map(f64::from);
        hull.orientation = orientation;
    }
    let sealed = || {
        let [x, y, z] = trained(hull.kind).map_or([0.0; 3], |turret| turret.pivot);
        [x, y + SEALED_HEAD, z]
    };
    // A Titan's pilot looks out of its visor.
    let cockpit = (hull.kind == KIND_TITAN).then_some([TITAN_EYE[0], TITAN_EYE[1], TITAN_EYE[2] - COCKPIT_AHEAD]);
    // A drone or a missile is flown from the camera in its nose, taken as its middle.
    let nose = is_drone(hull.kind).then_some([0.0; 3]);
    // Whoever sits on a turning mount (a roof gun's, an RG-32's) turns with its turret.
    // A submarine's crew look out from its sail.
    let sail = (hull.kind == KIND_SUBMARINE).then(|| conning(seated.seat));
    let head = cockpit.or(nose).or(sail).or_else(|| seat_head(hull.kind, usize::from(seated.seat), hull.turret().0)).unwrap_or_else(sealed);
    (hull.position, hull.orientation) = carrier(hull.kind, hull.position, hull.orientation, hull.bend(), head);
    let head = rotate(hull.orientation, head);
    let ahead = rotate(hull.orientation, [0.0, 0.0, -1.0]);
    Some(Seat {
        vehicle: seated.vehicle,
        kind: hull.kind,
        seat: seated.seat,
        head: std::array::from_fn(|k| hull.position[k] + f64::from(head[k])),
        heading: (-ahead[0]).atan2(-ahead[2]),
        orientation: hull.orientation,
    })
}

/// A rocket, shell, grenade or other shot the server flies itself, to draw. (Gun rounds are not
/// among them: `rounds` flies those.)
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InFlight {
    pub id: u32,
    /// `PROJECTILE_*`: what it is.
    pub kind: u8,
    /// Where it is, metres.
    pub position: [f64; 3],
    /// The way it is going, a unit vector: between the two snapshots round the moment drawn, or, held
    /// at its newest as it ends, as it went between its last two. Nothing for one seen in one
    /// snapshot alone (just fired) or that lies still.
    pub heading: Option<[f32; 3]>,
    /// How fast it is going, m/s, as `heading` has it; 0 with no heading.
    pub speed: f32,
}

/// How fast a shot must go to be said to head anywhere, m/s: a millimetre a tick.
const HEADING_SPEED: f64 = 0.001 * TICK_RATE as f64;

/// The shots in flight as the store's last `sample` drew them, blended between the two snapshots
/// round the moment drawn as everything else is. One is not drawn before the moment it was first seen.
/// One held at its newest snapshot keeps the way it went between its last two: a shot that has
/// struck is held there until the picture reaches the moment it went, and keeps its streak.
pub fn in_flight(store: &EntityStore) -> Vec<InFlight> {
    store
        .sampled()
        .filter_map(|drawn| {
            let projectile = drawn.entity.projectile.as_ref()?;
            let position = position(&drawn)?;
            let velocity = drawn.velocity.or_else(|| store.newest_velocity(drawn.id)).unwrap_or([0.0; 3]);
            let speed = velocity.iter().map(|c| c * c).sum::<f64>().sqrt();
            let heading = (speed > HEADING_SPEED).then(|| velocity.map(|c| (c / speed) as f32));
            Some(InFlight { id: drawn.id, kind: projectile.kind, position, heading, speed: if heading.is_some() { speed as f32 } else { 0.0 } })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::consts::{KIND_JEEP, KIND_MISSILE, KIND_SOLDIER, KIND_TANK};
    use shared::protocol::PROJECTILE_ROCKET;
    use shared::replicated::{Kind, Projectile, Seated, Titan};

    fn soldier(x: i32, yaw: i16) -> Replicated {
        Replicated { place: Some(Place { x, y: 100, z: -50 }), heading: Some(Heading { yaw }), kind: Some(Kind { kind: KIND_SOLDIER }), ..Default::default() }
    }

    /// A store told of `scenes` in turn, each the newest so far, and drawn at server tick 11.
    fn replica(scenes: &[(u32, Vec<(u32, Replicated)>)]) -> EntityStore {
        let mut store = EntityStore::default();
        for (tick, scene) in scenes {
            store.push(*tick, scene, true);
        }
        store.sample(11.0);
        store
    }

    #[test]
    fn a_soldier_is_drawn_between_where_two_snapshots_have_them_and_turned_between_their_headings() {
        let replica = replica(&[(10, vec![(7, soldier(0, 0))]), (12, vec![(7, soldier(200, 1000))])]);
        let seen = shown(&replica, None);
        assert_eq!(seen.len(), 1);
        assert!((seen[0].position[0] - 1.0).abs() < 1e-6 && (seen[0].position[1] - 1.0).abs() < 1e-6, "{:?}", seen[0].position);
        // Two metres along +x in two ticks.
        assert!((seen[0].velocity[0] - 60.0).abs() < 1e-3 && seen[0].velocity[1] == 0.0, "{:?}", seen[0].velocity);
        // Half of one radian about +y.
        let [_, y, _, w] = seen[0].orientation;
        assert!((2.0 * y.atan2(w) - 0.5).abs() < 1e-3, "{:?}", seen[0].orientation);
    }

    #[test]
    fn a_turn_past_half_a_circle_goes_the_short_way() {
        // From 3 radians to -3 radians is 0.28 of a radian on through the back, not 6 the other way.
        let replica = replica(&[(10, vec![(7, soldier(0, 3000))]), (12, vec![(7, soldier(0, -3000))])]);
        let [_, y, _, w] = shown(&replica, None)[0].orientation;
        let yaw = 2.0 * y.atan2(w);
        assert!((yaw.abs() - std::f32::consts::PI).abs() < 0.01, "{yaw}");
    }

    #[test]
    fn our_own_soldier_riders_and_things_without_a_kind_are_left_out_and_a_newcomer_is_where_it_is() {
        let rider = Replicated { seated: Some(Seated::default()), ..soldier(0, 0) };
        let nameless = Replicated { kind: None, ..soldier(0, 0) };
        let jeep = Replicated { place: Some(Place { x: 500, y: 0, z: 0 }), orientation: Some(Orientation { qx: 0, qy: 23170, qz: 0 }), kind: Some(Kind { kind: KIND_JEEP }), ..Default::default() };
        let replica = replica(&[(10, vec![(1, soldier(0, 0))]), (12, vec![(1, soldier(100, 0)), (2, rider), (3, nameless), (4, jeep)])]);
        let seen = shown(&replica, Some(1));
        assert_eq!(seen.iter().map(|shown| shown.id).collect::<Vec<_>>(), vec![4]);
        assert_eq!(seen[0].kind, KIND_JEEP);
        assert!((seen[0].position[0] - 5.0).abs() < 1e-6);
        // A quarter turn about +y, as the chassis has it.
        let half = std::f32::consts::FRAC_1_SQRT_2;
        assert!((seen[0].orientation[1] - half).abs() < 1e-3 && (seen[0].orientation[3] - half).abs() < 1e-3);
    }

    #[test]
    fn a_rider_looks_out_from_their_seat_in_the_hull_as_it_is_drawn_and_one_on_foot_has_no_seat() {
        // A jeep 5 m along +x, a quarter turn to the left, with us in its right front seat.
        let jeep = Replicated { place: Some(Place { x: 500, y: 0, z: 0 }), orientation: Some(Orientation { qx: 0, qy: 23170, qz: 0 }), kind: Some(Kind { kind: KIND_JEEP }), ..Default::default() };
        let rider = Replicated { place: None, seated: Some(Seated { vehicle: 4, seat: 1, ..Default::default() }), ..soldier(0, 0) };
        let replica = replica(&[(10, vec![(1, rider.clone()), (4, jeep.clone())]), (12, vec![(1, rider), (4, jeep), (7, soldier(0, 0))])]);
        let seat = seat(&replica, Some(1), None).expect("a seat");
        assert_eq!((seat.vehicle, seat.kind, seat.seat), (4, KIND_JEEP, 1));
        // The seat's head is 0.4 m right, 0.62 m up and 0.3 m ahead in the hull, and the hull's
        // right is the world's -z and its ahead the world's -x.
        let [right, up, back] = seat_head(KIND_JEEP, 1, 0.0).unwrap();
        let expected = [5.0 + f64::from(back), f64::from(up), f64::from(-right)];
        for k in 0..3 {
            assert!((seat.head[k] - expected[k]).abs() < 1e-3, "{:?} for {expected:?}", seat.head);
        }
        assert!((seat.heading - std::f32::consts::FRAC_PI_2).abs() < 1e-3, "{}", seat.heading);
        let quarter = std::f32::consts::FRAC_1_SQRT_2;
        for (got, expected) in seat.orientation.iter().zip([0.0, quarter, 0.0, quarter]) {
            assert!((got - expected).abs() < 1e-3, "{:?}", seat.orientation);
        }
        assert_eq!(super::seat(&replica, Some(7), None), None);
        // Sealed in a tank they look out from over its turret, whichever seat they are in.
        let tank = Replicated { place: Some(Place { x: 0, y: 0, z: 0 }), orientation: Some(Orientation { qx: 0, qy: 0, qz: 0 }), kind: Some(Kind { kind: KIND_TANK }), ..Default::default() };
        let crew = Replicated { place: None, seated: Some(Seated { vehicle: 4, seat: 0, ..Default::default() }), ..soldier(0, 0) };
        let sealed = super::tests::replica(&[(10, vec![(1, crew.clone()), (4, tank.clone())]), (12, vec![(1, crew), (4, tank.clone())])]);
        let turret = trained(KIND_TANK).expect("a turret");
        assert_eq!((turret.seat, turret.stand_in, turret.arc), (1, Some(0), Some((shared::consts::SHELL_SPEED, GRAVITY))));
        let head = super::seat(&sealed, Some(1), None).expect("a seat").head;
        let expected = [turret.pivot[0], turret.pivot[1] + SEALED_HEAD, turret.pivot[2]].map(f64::from);
        for k in 0..3 {
            assert!((head[k] - expected[k]).abs() < 1e-3, "{head:?} for {expected:?}");
        }
        // In the ward of a Bv 206 bent a quarter to the right, they are carried by the rear car, which is
        // out to the right of the front one and faces left of it.
        let bent = Replicated { kind: Some(Kind { kind: shared::consts::KIND_BV206 }), bend: Some(shared::replicated::Bend { qx: 0, qy: 23170, qz: 0 }), ..tank.clone() };
        let medic = Replicated { place: None, seated: Some(Seated { vehicle: 4, seat: 2, ..Default::default() }), ..soldier(0, 0) };
        let ward = super::tests::replica(&[(10, vec![(1, medic.clone()), (4, bent.clone())]), (12, vec![(1, medic), (4, bent)])]);
        let ward = super::seat(&ward, Some(1), None).expect("a seat");
        // The seat is so far behind the joint and to the left, which is out to the right and behind.
        let ([x, y, z], joint) = (seat_head(shared::consts::KIND_BV206, 2, 0.0).unwrap(), shared::consts::BV206_JOINT);
        let expected = [z - joint[2], y, joint[2] - x].map(f64::from);
        assert!((0..3).all(|k| (ward.head[k] - expected[k]).abs() < 0.01), "{:?} for {expected:?}", ward.head);
        assert!((ward.heading - std::f32::consts::FRAC_PI_2).abs() < 1e-3, "{}", ward.heading);
        assert_eq!(trained(KIND_JEEP), None);
        assert!(turret.sighted);
        // An RG-32's gunner trains its gun from where they stand, with no sight.
        let gun = trained(shared::consts::KIND_RG32).expect("a gun");
        assert_eq!((gun.seat, gun.sighted), (shared::vehicles::rg32::RG32_MG_SEAT, false));
        // Its roof gun is worked from the seat on the roof and fires bullets.
        let roof = roof_gun(KIND_TANK).expect("a roof gun");
        assert_eq!((roof.seat, roof.pivot, roof.arc), (shared::vehicles::tank::TANK_MG_SEAT, shared::vehicles::tank::TANK_TURRET_PIVOT, Some((BULLET_SPEED, GRAVITY * BULLET_GRAVITY_SCALE))));
        assert_eq!(roof_gun(KIND_JEEP), None);
        // On the tank's roof gun they sit outside, and turn with its turret: a quarter turn left puts
        // the head that sat 0.63 m behind the pivot 0.63 m right of it.
        let turned = Replicated { turret: Some(Turret { yaw: 1571, ..Default::default() }), ..tank.clone() };
        let gunner = Replicated { place: None, seated: Some(Seated { vehicle: 4, seat: shared::vehicles::tank::TANK_MG_SEAT as u8, ..Default::default() }), ..soldier(0, 0) };
        let roof = super::tests::replica(&[(10, vec![(1, gunner.clone()), (4, turned.clone())]), (12, vec![(1, gunner), (4, turned)])]);
        let head = super::seat(&roof, Some(1), None).expect("a seat").head;
        let expected = seat_head(KIND_TANK, shared::vehicles::tank::TANK_MG_SEAT, std::f32::consts::FRAC_PI_2).unwrap().map(f64::from);
        for k in 0..3 {
            assert!((head[k] - expected[k]).abs() < 1e-2, "{head:?} for {expected:?}");
        }
        assert!(head[0] > 0.6, "{head:?}");
        // At the wheel of a hull their own prediction has 2 m further along +x, they are 2 m further too.
        let ahead = super::seat(&replica, Some(1), Some((4, [7.0, 0.0, 0.0], seat.orientation))).expect("a seat");
        assert!((ahead.head[0] - seat.head[0] - 2.0).abs() < 1e-3, "{:?}", ahead.head);
        // Flying a missile, as a Titan's pilot or a submarine's officer does, they look out of its nose.
        let missile = Replicated { place: Some(Place { x: 0, y: 12000, z: 0 }), orientation: Some(Orientation { qx: 0, qy: 0, qz: 0 }), kind: Some(Kind { kind: KIND_MISSILE }), ..Default::default() };
        let flier = Replicated { place: None, seated: Some(Seated { vehicle: 4, seat: 0, ..Default::default() }), ..soldier(0, 0) };
        let flown = super::tests::replica(&[(10, vec![(1, flier.clone()), (4, missile.clone())]), (12, vec![(1, flier), (4, missile)])]);
        assert_eq!(super::seat(&flown, Some(1), None).expect("a seat").head, [0.0, 120.0, 0.0]);
        // In a submarine its captain stands on the bridge atop the sail, and its officer looks
        // through the periscope's head over it.
        let sub = Replicated { place: Some(Place { x: 0, y: 0, z: 0 }), orientation: Some(Orientation { qx: 0, qy: 0, qz: 0 }), kind: Some(Kind { kind: KIND_SUBMARINE }), ..Default::default() };
        for (seat, eye) in [(0, SUB_HATCH[1] + BRIDGE_HEAD), (1, SUB_MAST_HEIGHT + PERISCOPE_EYE_UP)] {
            let crew = Replicated { place: None, seated: Some(Seated { vehicle: 4, seat, ..Default::default() }), ..soldier(0, 0) };
            let sealed = super::tests::replica(&[(10, vec![(1, crew.clone()), (4, sub.clone())]), (12, vec![(1, crew), (4, sub.clone())])]);
            let head = super::seat(&sealed, Some(1), None).expect("a seat").head;
            assert!((head[1] - f64::from(eye)).abs() < 1e-3 && (head[2] - f64::from(SUB_SAIL_Z)).abs() < 1e-3, "seat {seat}: {head:?}");
        }
    }

    #[test]
    fn a_turret_and_its_roof_gun_are_trained_between_two_snapshots_the_short_way_round() {
        let tank = |yaw: i16, pitch: i16| Replicated {
            place: Some(Place { x: 0, y: 0, z: 0 }),
            kind: Some(Kind { kind: KIND_TANK }),
            turret: Some(Turret { yaw, pitch, ..Default::default() }),
            pintle: Some(Pintle { yaw: yaw / 2, pitch: -pitch, ..Default::default() }),
            ..Default::default()
        };
        let replica = replica(&[(10, vec![(4, tank(3000, 0))]), (12, vec![(4, tank(-3000, 100))])]);
        let (yaw, pitch) = shown(&replica, None)[0].turret();
        assert!((yaw.abs() - std::f32::consts::PI).abs() < 0.01 && (pitch - 0.05).abs() < 1e-3, "{yaw} {pitch}");
        // The roof gun swings from 1.5 rad left to 1.5 rad right through ahead, not behind.
        let (yaw, pitch) = shown(&replica, None)[0].pintle();
        assert!(yaw.abs() < 0.01 && (pitch + 0.05).abs() < 1e-3, "{yaw} {pitch}");
    }

    #[test]
    fn those_riding_with_no_place_of_their_own_are_riders_in_their_seats_and_we_are_not() {
        let jeep = Replicated { place: Some(Place { x: 500, y: 0, z: 0 }), orientation: Some(Orientation { qx: 0, qy: 0, qz: 0 }), kind: Some(Kind { kind: KIND_JEEP }), ..Default::default() };
        let rider = |seat: u8| Replicated { place: None, seated: Some(Seated { vehicle: 4, seat, ..Default::default() }), ..soldier(0, 0) };
        let replica = replica(&[(10, vec![(1, rider(0)), (2, rider(1)), (4, jeep.clone())]), (12, vec![(1, rider(0)), (2, rider(1)), (4, jeep), (7, soldier(0, 0))])]);
        assert_eq!(riders(&replica, Some(1)), vec![Rider { id: 2, kind: KIND_SOLDIER, vehicle: 4, seat: 1, held: 0, yaw: Some(0.0), pitch: 0.0, step: 0.0, limbs: 0, struck: None }]);
    }

    #[test]
    fn a_shot_in_flight_is_between_its_two_places_heading_and_going_from_one_to_the_other_and_is_no_entity_to_stand() {
        let rocket = |z: i32| Replicated { place: Some(Place { x: 0, y: 300, z }), projectile: Some(Projectile { kind: PROJECTILE_ROCKET }), ..Default::default() };
        let replica = replica(&[(10, vec![(1, soldier(0, 0)), (9, rocket(0))]), (12, vec![(1, soldier(0, 0)), (9, rocket(-400))])]);
        let flying = in_flight(&replica);
        // Four metres in the two ticks between the snapshots is 120 m/s.
        assert!(flying.len() == 1 && (flying[0].speed - 120.0).abs() < 1e-3, "{flying:?}");
        assert_eq!(flying, vec![InFlight { id: 9, kind: PROJECTILE_ROCKET, position: [0.0, 3.0, -2.0], heading: Some([0.0, 0.0, -1.0]), speed: flying[0].speed }]);
        assert_eq!(shown(&replica, None).iter().map(|shown| shown.id).collect::<Vec<_>>(), vec![1]);
    }

    #[test]
    fn one_the_newest_snapshot_no_longer_has_is_drawn_until_the_picture_reaches_the_moment_it_went() {
        let mut store = replica(&[(10, vec![(1, soldier(0, 0)), (7, soldier(300, 0))]), (12, vec![(1, soldier(100, 0))])]);
        let seen = shown(&store, None);
        assert_eq!(seen.iter().map(|shown| shown.id).collect::<Vec<_>>(), vec![1, 7]);
        // Where the last snapshot that had it says, and still.
        assert_eq!((seen[1].position[0], seen[1].velocity), (3.0, [0.0; 2]));
        store.sample(12.0);
        assert_eq!(shown(&store, None).iter().map(|shown| shown.id).collect::<Vec<_>>(), vec![1]);
    }

    #[test]
    fn a_shot_is_not_drawn_before_the_moment_it_was_first_seen_but_a_newcomer_on_foot_is() {
        let rocket = Replicated { place: Some(Place { x: 0, y: 300, z: 0 }), projectile: Some(Projectile { kind: PROJECTILE_ROCKET }), ..Default::default() };
        let mut store = replica(&[(10, vec![(1, soldier(0, 0))]), (12, vec![(1, soldier(0, 0)), (7, soldier(500, 0)), (9, rocket)])]);
        assert_eq!(in_flight(&store), vec![]);
        assert_eq!(shown(&store, None).iter().map(|shown| shown.id).collect::<Vec<_>>(), vec![1, 7]);
        store.sample(12.0);
        assert_eq!(in_flight(&store), vec![InFlight { id: 9, kind: PROJECTILE_ROCKET, position: [0.0, 3.0, 0.0], heading: None, speed: 0.0 }]);
    }

    #[test]
    fn a_shot_held_where_it_was_last_seen_as_it_ends_keeps_the_way_it_was_going() {
        let rocket = |z: i32| Replicated { place: Some(Place { x: 0, y: 300, z }), projectile: Some(Projectile { kind: PROJECTILE_ROCKET }), ..Default::default() };
        let mut store = EntityStore::default();
        store.push(10, &vec![(9, rocket(0))], true);
        store.push(12, &vec![(9, rocket(-400))], true);
        // It struck: the next snapshot no longer has it, and it is drawn where it was until tick 14.
        store.push(14, &vec![], true);
        store.sample(13.0);
        let flying = in_flight(&store);
        assert_eq!(flying.len(), 1);
        assert_eq!((flying[0].position, flying[0].heading), ([0.0, 3.0, -4.0], Some([0.0, 0.0, -1.0])));
        assert!((flying[0].speed - 120.0).abs() < 1e-3, "{flying:?}");
    }

    #[test]
    fn a_titans_limbs_and_its_stepping_foots_lift_are_blended_between_two_snapshots_and_its_step_is_the_nearer_ones() {
        let titan = |lx: i16, step: u8| Replicated {
            place: Some(Place { x: 0, y: 0, z: 0 }),
            orientation: Some(Orientation { qx: 0, qy: 0, qz: 0 }),
            kind: Some(Kind { kind: KIND_TITAN }),
            titan: Some(Titan { lx, step, head_yaw: if step == 0 { 0 } else { 400 }, ..Default::default() }),
            ..Default::default()
        };
        let mut store = replica(&[(10, vec![(4, titan(0, 0))]), (12, vec![(4, titan(200, 20))])]);
        let limbs = shown(&store, None)[0].limbs().expect("limbs");
        assert!((limbs.fists[0][0] - 1.0).abs() < 1e-6 && (limbs.head[0] - 0.2).abs() < 1e-6, "{limbs:?}");
        // At the middle the later snapshot is the nearer.
        assert_eq!(limbs.step, shared::vehicles::Step::from_byte(20));
        // The left foot, planted at the first and 19/99 through its step at the second, is half as
        // high as the second lifts it, and rises on through the frames between rather than at once.
        let high = shared::consts::TITAN_STEP_LIFT * (std::f32::consts::PI * 19.0 / 99.0).sin();
        assert!((limbs.soles[0][1] - high / 2.0).abs() < 1e-4, "{:?} for {high}", limbs.soles);
        store.sample(10.5);
        let early = shown(&store, None)[0].limbs().expect("limbs").soles[0][1];
        assert!((early - high / 4.0).abs() < 1e-4, "{early} for {high}");
        assert_eq!(shown(&replica(&[(10, vec![(4, soldier(0, 0))])]), None)[0].limbs(), None);
    }
}
