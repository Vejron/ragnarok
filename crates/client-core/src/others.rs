//! Everyone and everything else in the game as it is drawn: each entity's place and facing a little
//! behind the newest snapshot, blended between the two snapshots round that moment, as the browser's
//! presenters do (NETWORKING.md, "Interpolation").

use crate::replica::Replica;
use shared::consts::{BULLET_GRAVITY_SCALE, BULLET_SPEED, GRAVITY, KIND_SUBMARINE, KIND_TITAN, TICK_RATE, TITAN_EYE};
use shared::quant::{from_cm, from_mrad, unpack_quat};
use shared::quat::{about_y, blended, rotate};
use shared::protocol::is_drone;
use std::f32::consts::{PI, TAU};
use shared::replicated::Replicated;
use shared::mounts::{Aim, Fire, Muzzle, Show};
use shared::vehicles::submarine::{SUB_HATCH, SUB_MAST_HEIGHT, SUB_SAIL_Z};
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

impl Shown<'_> {
    /// How its turret is trained, radians (yaw to the left of its hull, pitch up), blended between
    /// the two snapshots round the moment drawn the short way round; level and ahead without one.
    pub fn turret(&self) -> (f32, f32) {
        let trained = |entity: &Replicated| entity.turret.as_ref().map(|turret| (turret.yaw, turret.pitch));
        self.trained(trained)
    }

    /// How its roof gun is trained on what it sits on, radians, blended as `turret` is.
    pub fn pintle(&self) -> (f32, f32) {
        let trained = |entity: &Replicated| entity.pintle.as_ref().map(|pintle| (pintle.yaw, pintle.pitch));
        self.trained(trained)
    }

    /// A yaw and pitch that `of` reads from a snapshot, milliradians, blended between the two.
    fn trained(&self, of: impl Fn(&Replicated) -> Option<(i16, i16)>) -> (f32, f32) {
        let Some((yaw, pitch)) = of(self.entity).map(|(yaw, pitch)| (from_mrad(yaw), from_mrad(pitch))) else { return (0.0, 0.0) };
        match self.was.and_then(of) {
            Some((from, rise)) => {
                let (from, rise) = (from_mrad(from), from_mrad(rise));
                let turn = (yaw - from + PI).rem_euclid(TAU) - PI;
                (from + turn * self.share, rise + (pitch - rise) * self.share)
            }
            None => (yaw, pitch),
        }
    }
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
}

/// Everyone but `own` who rides in something at server tick `tick`, as the newer of the two
/// snapshots round it has them: they are drawn in the seat of the vehicle as it is drawn.
pub fn riders(replica: &Replica, tick: f64, own: Option<u32>) -> Vec<Rider> {
    let Some((_, to, ..)) = replica.around(tick) else { return Vec::new() };
    to.iter()
        .filter(|(id, entity)| Some(*id) != own && entity.place.is_none())
        .filter_map(|(id, entity)| {
            let seated = entity.seated.as_ref()?;
            Some(Rider { id: *id, kind: entity.kind.as_ref()?.kind, vehicle: seated.vehicle, seat: seated.seat, held: entity.flags.as_ref().map_or(0, |flags| flags.held) })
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
/// a technical's, a helicopter's chin gun), a mortar's tube (`Aim::Lob`) or a roof gun.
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
        (Aim::Turret { .. } | Aim::Mount { .. } | Aim::Lob { .. }, Muzzle::One(pivot) | Muzzle::Twin { pivot, .. }) => {
            Some(Trained { seat: mount.seat, stand_in: mount.stand_in, pivot, arc: arc(mount.fire), sighted: matches!(mount.aim, Aim::Turret { .. }) })
        }
        _ => None,
    })
}

/// The roof gun of a `kind` that has one (`Show::Pintle`), trained by looking from its seat: its
/// pivot is the ring it goes round on, a turret's or, on a Stridsbåt 90, its cradle on the hull.
pub fn roof_gun(kind: u8) -> Option<Trained> {
    vehicle_def(kind).mounts.iter().find(|mount| mount.show == Show::Pintle).map(|mount| {
        let pivot = match mount.muzzle {
            Muzzle::Pintle { ring, .. } => ring,
            Muzzle::One(pivot) | Muzzle::Twin { pivot, .. } => pivot,
            _ => [0.0; 3],
        };
        Trained { seat: mount.seat, stand_in: mount.stand_in, pivot, arc: arc(mount.fire), sighted: false }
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
    // A drone or a missile is flown from the camera in its nose, taken as its middle.
    let nose = is_drone(hull.kind).then_some([0.0; 3]);
    // Whoever sits on a turning mount (a roof gun's, a technical's) turns with its turret.
    // A submarine's crew look out from its sail.
    let sail = (hull.kind == KIND_SUBMARINE).then(|| conning(seated.seat));
    let head = cockpit.or(nose).or(sail).or_else(|| seat_head(hull.kind, usize::from(seated.seat), hull.turret().0)).unwrap_or_else(sealed);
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
    use shared::consts::{KIND_JEEP, KIND_MISSILE, KIND_SOLDIER, KIND_TANK};
    use shared::protocol::PROJECTILE_ROCKET;
    use shared::replicated::{Heading, Kind, Orientation, Pintle, Place, Projectile, Seated, Turret, diff};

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
        let sealed = super::tests::replica(&[(10, vec![(1, crew.clone()), (4, tank.clone())]), (12, vec![(1, crew), (4, tank.clone())])]);
        let turret = trained(KIND_TANK).expect("a turret");
        assert_eq!((turret.seat, turret.stand_in, turret.arc), (1, Some(0), Some((shared::consts::SHELL_SPEED, GRAVITY))));
        let head = super::seat(&sealed, 11.0, Some(1), None).expect("a seat").head;
        let expected = [turret.pivot[0], turret.pivot[1] + SEALED_HEAD, turret.pivot[2]].map(f64::from);
        for k in 0..3 {
            assert!((head[k] - expected[k]).abs() < 1e-3, "{head:?} for {expected:?}");
        }
        assert_eq!(trained(KIND_JEEP), None);
        assert!(turret.sighted);
        // A technical's gunner trains its gun from where they stand, with no sight.
        let gun = trained(shared::consts::KIND_TECHNICAL).expect("a gun");
        assert_eq!((gun.seat, gun.sighted), (shared::vehicles::technical::TECHNICAL_MG_SEAT, false));
        // Its roof gun is worked from the seat on the roof and fires bullets.
        let roof = roof_gun(KIND_TANK).expect("a roof gun");
        assert_eq!((roof.seat, roof.pivot, roof.arc), (shared::vehicles::tank::TANK_MG_SEAT, shared::vehicles::tank::TANK_TURRET_PIVOT, Some((BULLET_SPEED, GRAVITY * BULLET_GRAVITY_SCALE))));
        assert_eq!(roof_gun(KIND_JEEP), None);
        // On the tank's roof gun they sit outside, and turn with its turret: a quarter turn left puts
        // the head that sat 0.85 m behind the pivot 0.85 m right of it.
        let turned = Replicated { turret: Some(Turret { yaw: 1571, ..Default::default() }), ..tank.clone() };
        let gunner = Replicated { place: None, seated: Some(Seated { vehicle: 4, seat: shared::vehicles::tank::TANK_MG_SEAT as u8, ..Default::default() }), ..soldier(0, 0) };
        let roof = super::tests::replica(&[(10, vec![(1, gunner.clone()), (4, turned.clone())]), (12, vec![(1, gunner), (4, turned)])]);
        let head = super::seat(&roof, 11.0, Some(1), None).expect("a seat").head;
        let expected = seat_head(KIND_TANK, shared::vehicles::tank::TANK_MG_SEAT, std::f32::consts::FRAC_PI_2).unwrap().map(f64::from);
        for k in 0..3 {
            assert!((head[k] - expected[k]).abs() < 1e-2, "{head:?} for {expected:?}");
        }
        assert!(head[0] > 0.8, "{head:?}");
        // At the wheel of a hull their own prediction has 2 m further along +x, they are 2 m further too.
        let ahead = super::seat(&replica, 11.0, Some(1), Some((4, [7.0, 0.0, 0.0], seat.orientation))).expect("a seat");
        assert!((ahead.head[0] - seat.head[0] - 2.0).abs() < 1e-3, "{:?}", ahead.head);
        // Flying a missile, as a Titan's pilot or a submarine's officer does, they look out of its nose.
        let missile = Replicated { place: Some(Place { x: 0, y: 12000, z: 0 }), orientation: Some(Orientation { qx: 0, qy: 0, qz: 0 }), kind: Some(Kind { kind: KIND_MISSILE }), ..Default::default() };
        let flier = Replicated { place: None, seated: Some(Seated { vehicle: 4, seat: 0, ..Default::default() }), ..soldier(0, 0) };
        let flown = super::tests::replica(&[(10, vec![(1, flier.clone()), (4, missile.clone())]), (12, vec![(1, flier), (4, missile)])]);
        assert_eq!(super::seat(&flown, 11.0, Some(1), None).expect("a seat").head, [0.0, 120.0, 0.0]);
        // In a submarine its captain stands on the bridge atop the sail, and its officer looks
        // through the periscope's head over it.
        let sub = Replicated { place: Some(Place { x: 0, y: 0, z: 0 }), orientation: Some(Orientation { qx: 0, qy: 0, qz: 0 }), kind: Some(Kind { kind: KIND_SUBMARINE }), ..Default::default() };
        for (seat, eye) in [(0, SUB_HATCH[1] + BRIDGE_HEAD), (1, SUB_MAST_HEIGHT + PERISCOPE_EYE_UP)] {
            let crew = Replicated { place: None, seated: Some(Seated { vehicle: 4, seat, ..Default::default() }), ..soldier(0, 0) };
            let sealed = super::tests::replica(&[(10, vec![(1, crew.clone()), (4, sub.clone())]), (12, vec![(1, crew), (4, sub.clone())])]);
            let head = super::seat(&sealed, 11.0, Some(1), None).expect("a seat").head;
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
        let (yaw, pitch) = shown(&replica, 11.0, None)[0].turret();
        assert!((yaw.abs() - std::f32::consts::PI).abs() < 0.01 && (pitch - 0.05).abs() < 1e-3, "{yaw} {pitch}");
        // The roof gun swings from 1.5 rad left to 1.5 rad right through ahead, not behind.
        let (yaw, pitch) = shown(&replica, 11.0, None)[0].pintle();
        assert!(yaw.abs() < 0.01 && (pitch + 0.05).abs() < 1e-3, "{yaw} {pitch}");
    }

    #[test]
    fn those_riding_with_no_place_of_their_own_are_riders_in_their_seats_and_we_are_not() {
        let jeep = Replicated { place: Some(Place { x: 500, y: 0, z: 0 }), orientation: Some(Orientation { qx: 0, qy: 0, qz: 0 }), kind: Some(Kind { kind: KIND_JEEP }), ..Default::default() };
        let rider = |seat: u8| Replicated { place: None, seated: Some(Seated { vehicle: 4, seat, ..Default::default() }), ..soldier(0, 0) };
        let replica = replica(&[(10, vec![(1, rider(0)), (2, rider(1)), (4, jeep.clone())]), (12, vec![(1, rider(0)), (2, rider(1)), (4, jeep), (7, soldier(0, 0))])]);
        assert_eq!(riders(&replica, 11.0, Some(1)), vec![Rider { id: 2, kind: KIND_SOLDIER, vehicle: 4, seat: 1, held: 0 }]);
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
