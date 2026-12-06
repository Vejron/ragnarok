//! Everyone and everything else in the game as it is drawn: each entity's place and facing a little
//! behind the newest snapshot, blended between the two snapshots round that moment, as the browser's
//! presenters do (NETWORKING.md, "Interpolation").

use crate::replica::Replica;
use shared::consts::{BULLET_GRAVITY_SCALE, BULLET_SPEED, GRAVITY, KIND_TITAN, TICK_RATE, TITAN_EYE};
use shared::quant::{from_cm, from_mrad, unpack_quat};
use shared::quat::{about_y, blended, rotate};
use shared::replicated::Replicated;
use shared::mounts::{Aim, Fire, Muzzle};
use shared::vehicles::{seat_head, vehicle_def};

/// One entity to draw.
#[derive(Clone, Debug)]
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
    /// stride keeps pace with. Nothing for one the older snapshot does not have.
    pub velocity: [f32; 2],
    /// Everything the newer of the two snapshots says of it.
    pub entity: &'a Replicated,
    /// What the older says of it, if it has it, and how far from the older to the newer it is
    /// drawn, 0 to 1: for what is blended besides its place (a Titan's limbs).
    pub was: Option<&'a Replicated>,
    pub share: f32,
}

/// An entity's turn in one snapshot: its chassis' quaternion if it has one, else its heading about +y.
fn turn(entity: &Replicated) -> [f32; 4] {
    if let Some(orientation) = entity.orientation {
        return unpack_quat([orientation.qx, orientation.qy, orientation.qz]);
    }
    about_y(entity.heading.map_or(0.0, |heading| from_mrad(heading.yaw)))
}

/// The entities to draw at server tick `tick` (the clock's tick less its interpolation delay), all
/// but `own`: those with a place and a kind that are not riding in something, a shot in flight or a
/// thing lying to be picked up. One that the older snapshot does not have is where the newer has it.
pub fn shown(replica: &Replica, tick: f64, own: Option<u32>) -> Vec<Shown<'_>> {
    let Some((from, to, share, apart)) = replica.around(tick) else { return Vec::new() };
    let seconds = f64::from(apart) / f64::from(TICK_RATE);
    let mut out = Vec::new();
    for (id, entity) in to {
        let (Some(place), Some(kind)) = (entity.place, entity.kind.as_ref()) else { continue };
        if Some(*id) == own || entity.seated.is_some() || entity.projectile.is_some() || entity.pickup.is_some() {
            continue;
        }
        let now = [place.x, place.y, place.z].map(|c| f64::from(from_cm(c)));
        let was = from.binary_search_by_key(id, |(id, _)| *id).ok().map(|at| &from[at].1).filter(|was| was.place.is_some());
        let (position, velocity) = match was.and_then(|was| was.place) {
            Some(was) => {
                let was = [was.x, was.y, was.z].map(|c| f64::from(from_cm(c)));
                let velocity = if seconds > 0.0 { [((now[0] - was[0]) / seconds) as f32, ((now[2] - was[2]) / seconds) as f32] } else { [0.0; 2] };
                (std::array::from_fn(|k| was[k] + (now[k] - was[k]) * f64::from(share)), velocity)
            }
            None => (now, [0.0; 2]),
        };
        let orientation = was.map_or(turn(entity), |was| blended(turn(was), turn(entity), share));
        out.push(Shown { id: *id, kind: kind.kind, position, orientation, velocity, entity, was, share });
    }
    out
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
    /// middle of a hull without a turret.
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

/// How far ahead of `TITAN_EYE` a Titan's pilot looks out from, metres: out of the visor, clear of
/// the head's own plates.
pub const COCKPIT_AHEAD: f32 = 0.7;

/// A turret a kind's crew trains by looking (`Aim::Turret`).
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
}

/// The turret of a `kind` that has one.
pub fn trained(kind: u8) -> Option<Trained> {
    vehicle_def(kind).mounts.iter().find_map(|mount| match (mount.aim, mount.muzzle) {
        (Aim::Turret { .. }, Muzzle::One(pivot) | Muzzle::Twin { pivot, .. }) => {
            let arc = match mount.fire {
                Fire::Shell { speed, .. } => Some((speed, GRAVITY)),
                Fire::Bullet { .. } => Some((BULLET_SPEED, GRAVITY * BULLET_GRAVITY_SCALE)),
                _ => None,
            };
            Some(Trained { seat: mount.seat, stand_in: mount.stand_in, pivot, arc })
        }
        _ => None,
    })
}

/// The seat `own` rides in at server tick `tick`, with the vehicle where `shown` draws it, so that
/// whoever looks out from the seat moves with the hull they see. `driven` is the vehicle they
/// drive as their own prediction has it (its id, its chassis centre and its turn), which is then
/// where that hull is. Nothing while on foot, or while the vehicle is not in the snapshots round
/// `tick`.
pub fn seat(replica: &Replica, tick: f64, own: Option<u32>, driven: Option<(u32, [f32; 3], [f32; 4])>) -> Option<Seat> {
    let (_, to, ..) = replica.around(tick)?;
    let own = own?;
    let seated = to.binary_search_by_key(&own, |(id, _)| *id).ok().and_then(|at| to[at].1.seated.as_ref())?;
    let mut hull = shown(replica, tick, Some(own)).into_iter().find(|shown| shown.id == seated.vehicle)?;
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
    let head = cockpit.or_else(|| seat_head(hull.kind, usize::from(seated.seat), 0.0)).unwrap_or_else(sealed);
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
    /// The way it is going, a unit vector, or nothing for one the older snapshot does not have
    /// or that lies still.
    pub heading: Option<[f32; 3]>,
}

/// The shots in flight at server tick `tick`, blended between the two snapshots round it as
/// `shown` blends everything else.
pub fn in_flight(replica: &Replica, tick: f64) -> Vec<InFlight> {
    let Some((from, to, share, _)) = replica.around(tick) else { return Vec::new() };
    let mut out = Vec::new();
    for (id, entity) in to {
        let (Some(place), Some(projectile)) = (entity.place, entity.projectile.as_ref()) else { continue };
        let now = [place.x, place.y, place.z].map(|c| f64::from(from_cm(c)));
        let was = from.binary_search_by_key(id, |(id, _)| *id).ok().and_then(|at| from[at].1.place).map(|was| [was.x, was.y, was.z].map(|c| f64::from(from_cm(c))));
        let (position, heading) = match was {
            Some(was) => {
                let moved: [f64; 3] = std::array::from_fn(|k| now[k] - was[k]);
                let length = moved.iter().map(|c| c * c).sum::<f64>().sqrt();
                (std::array::from_fn(|k| was[k] + moved[k] * f64::from(share)), (length > 1e-3).then(|| moved.map(|c| (c / length) as f32)))
            }
            None => (now, None),
        };
        out.push(InFlight { id: *id, kind: projectile.kind, position, heading });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::consts::{KIND_JEEP, KIND_SOLDIER, KIND_TANK};
    use shared::protocol::PROJECTILE_ROCKET;
    use shared::replicated::{Heading, Kind, Orientation, Place, Projectile, Seated, diff};

    fn soldier(x: i32, yaw: i16) -> Replicated {
        Replicated { place: Some(Place { x, y: 100, z: -50 }), heading: Some(Heading { yaw }), kind: Some(Kind { kind: KIND_SOLDIER }), ..Default::default() }
    }

    fn replica(scenes: &[(u32, Vec<(u32, Replicated)>)]) -> Replica {
        let mut replica = Replica::default();
        for (tick, scene) in scenes {
            let (updates, removed) = diff::<Replicated, Replicated>(&[], scene);
            replica.receive(*tick, 0, &updates, &removed).unwrap();
        }
        replica
    }

    #[test]
    fn a_soldier_is_drawn_between_where_two_snapshots_have_them_and_turned_between_their_headings() {
        let replica = replica(&[(10, vec![(7, soldier(0, 0))]), (12, vec![(7, soldier(200, 1000))])]);
        let seen = shown(&replica, 11.0, None);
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
        let [_, y, _, w] = shown(&replica, 11.0, None)[0].orientation;
        let yaw = 2.0 * y.atan2(w);
        assert!((yaw.abs() - std::f32::consts::PI).abs() < 0.01, "{yaw}");
    }

    #[test]
    fn our_own_soldier_riders_and_things_without_a_kind_are_left_out_and_a_newcomer_is_where_it_is() {
        let rider = Replicated { seated: Some(Seated::default()), ..soldier(0, 0) };
        let nameless = Replicated { kind: None, ..soldier(0, 0) };
        let jeep = Replicated { place: Some(Place { x: 500, y: 0, z: 0 }), orientation: Some(Orientation { qx: 0, qy: 23170, qz: 0 }), kind: Some(Kind { kind: KIND_JEEP }), ..Default::default() };
        let replica = replica(&[(10, vec![(1, soldier(0, 0))]), (12, vec![(1, soldier(100, 0)), (2, rider), (3, nameless), (4, jeep)])]);
        let seen = shown(&replica, 11.0, Some(1));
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
        let seat = seat(&replica, 11.0, Some(1), None).expect("a seat");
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
        assert_eq!(super::seat(&replica, 11.0, Some(7), None), None);
        // Sealed in a tank they look out from over its turret, whichever seat they are in.
        let tank = Replicated { place: Some(Place { x: 0, y: 0, z: 0 }), orientation: Some(Orientation { qx: 0, qy: 0, qz: 0 }), kind: Some(Kind { kind: KIND_TANK }), ..Default::default() };
        let crew = Replicated { place: None, seated: Some(Seated { vehicle: 4, seat: 0, ..Default::default() }), ..soldier(0, 0) };
        let sealed = super::tests::replica(&[(10, vec![(1, crew.clone()), (4, tank.clone())]), (12, vec![(1, crew), (4, tank)])]);
        let turret = trained(KIND_TANK).expect("a turret");
        assert_eq!((turret.seat, turret.stand_in, turret.arc), (1, Some(0), Some((shared::consts::SHELL_SPEED, GRAVITY))));
        let head = super::seat(&sealed, 11.0, Some(1), None).expect("a seat").head;
        let expected = [turret.pivot[0], turret.pivot[1] + SEALED_HEAD, turret.pivot[2]].map(f64::from);
        for k in 0..3 {
            assert!((head[k] - expected[k]).abs() < 1e-3, "{head:?} for {expected:?}");
        }
        assert_eq!(trained(KIND_JEEP), None);
        // At the wheel of a hull their own prediction has 2 m further along +x, they are 2 m further too.
        let ahead = super::seat(&replica, 11.0, Some(1), Some((4, [7.0, 0.0, 0.0], seat.orientation))).expect("a seat");
        assert!((ahead.head[0] - seat.head[0] - 2.0).abs() < 1e-3, "{:?}", ahead.head);
    }

    #[test]
    fn a_shot_in_flight_is_between_its_two_places_heading_from_one_to_the_other_and_is_no_entity_to_stand() {
        let rocket = |z: i32| Replicated { place: Some(Place { x: 0, y: 300, z }), projectile: Some(Projectile { kind: PROJECTILE_ROCKET }), ..Default::default() };
        let replica = replica(&[(10, vec![(1, soldier(0, 0)), (9, rocket(0))]), (12, vec![(1, soldier(0, 0)), (9, rocket(-400))])]);
        let flying = in_flight(&replica, 11.0);
        assert_eq!(flying, vec![InFlight { id: 9, kind: PROJECTILE_ROCKET, position: [0.0, 3.0, -2.0], heading: Some([0.0, 0.0, -1.0]) }]);
        assert_eq!(shown(&replica, 11.0, None).iter().map(|shown| shown.id).collect::<Vec<_>>(), vec![1]);
    }
}
